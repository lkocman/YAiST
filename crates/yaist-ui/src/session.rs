//! The backend behind every client: owns the registry, the agent and the
//! shared [`State`]. Clients send [`Cmd`]s and render the state.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde_json::{Map, Value};
use tokio::sync::{mpsc, oneshot};
use yaist_agent::{action_id, Agent, LlmClient, LlmConfig, TEXT_SIZE_TOOL};
use yaist_core::ask::{self, Question};
use yaist_core::log;
use yaist_core::snapshot::Readiness;
use yaist_core::{command, ActionSpec, Context, Registry, Risk};

use crate::state::{Asked, DemoBar, Entry, FinishedBanner, LlmStatus, ModuleView, Panel, Plan, PlanStatus, Preview, State, UpdateStatus, LOG_LINES};
use crate::text_size::{self, Change};

/// Where the output of changes is kept, under $XDG_STATE_HOME (or
/// ~/.local/state): one file per change, the newest [`LOGS_KEPT`].
const LOG_DIR: &str = "yaist/logs";
const LOGS_KEPT: usize = 100;

/// A new log file for a change, readable only by the user; older ones beyond
/// [`LOGS_KEPT`] are removed.
fn open_log(spec: &ActionSpec, command: &str) -> Option<(String, std::fs::File)> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let base = std::env::var_os("XDG_STATE_HOME")
        .filter(|d| !d.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::Path::new(&h).join(".local/state")))?;
    let dir = base.join(LOG_DIR);
    std::fs::create_dir_all(&dir).ok()?;
    let mut old: Vec<_> = std::fs::read_dir(&dir).ok()?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "log")).collect();
    if old.len() >= LOGS_KEPT {
        // The names start with the time, so they sort oldest first.
        old.sort();
        for p in &old[..old.len() + 1 - LOGS_KEPT] {
            let _ = std::fs::remove_file(p);
        }
    }
    let path = dir.join(format!("{}-{}.log", yaist_core::date::local_stamp(), spec.id));
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path).ok()?;
    let _ = writeln!(f, "# {command}\n");
    Some((path.display().to_string(), f))
}

/// How many tool-calling rounds one request may take before we stop it.
const MAX_ROUNDS: usize = 5;

/// A change confirmed in the demo: what its card says instead of running.
const DEMO_DONE: &str = "Demo: nothing changed on this computer. Outside the demo, YAiST would run the commands shown.";

pub enum Cmd {
    /// A line from the input prompt: a `/command` or plain language.
    Submit(String),
    /// A panel button or form: run (reads) or propose (changes) an action.
    Propose {
        action: &'static str,
        raw: Map<String, Value>,
    },
    Confirm(u64),
    Cancel(u64),
    /// Propose a failed change again, with the same arguments.
    Retry(u64),
    /// Reload a module's panel.
    Refresh(usize),
    /// Count available updates again.
    CheckUpdates,
    /// The user's answer to the running change's question.
    Answer {
        id: u64,
        value: String,
    },
    /// Tell the user what's new in the release an upgrade goes to.
    WhatsNew(yaist_modules::release_notes::Target),
    /// Show a made-up scene (see [`crate::demo`]), as `/demo` does but
    /// without the command line, for screenshots.
    Demo(String),
    /// Change the GUI's text size (header buttons, Ctrl+Plus/Minus/0).
    TextSize(Change),
    /// Take the finished banner away.
    DismissFinished,
}

#[derive(Clone)]
struct Shared {
    reg: Arc<Registry>,
    ctx: Arc<Context>,
    state: Arc<Mutex<State>>,
    notify: Arc<dyn Fn() + Send + Sync>,
    /// Headless sessions (`yaist ask`) load no panels: a panel load can ask
    /// polkit, and nobody is looking at it.
    panels: bool,
    update_check: Arc<std::sync::atomic::AtomicBool>,
    /// Questions waiting for an answer, by id.
    questions: Arc<Mutex<HashMap<u64, oneshot::Sender<String>>>>,
    next_question: Arc<std::sync::atomic::AtomicU64>,
    /// What the conversation is doing ("Thinking…") and which change runs;
    /// the state shows the first, else the second.
    activity: Arc<Mutex<(Option<String>, Option<String>)>>,
    /// A demo scene set the snapshot readiness: keep it.
    snapshots_pinned: Arc<std::sync::atomic::AtomicBool>,
}

/// Takes a question off the screen when it is answered or given up.
struct OpenQuestion {
    sh: Shared,
    id: u64,
}

impl Drop for OpenQuestion {
    fn drop(&mut self) {
        self.sh.questions.lock().unwrap_or_else(|e| e.into_inner()).remove(&self.id);
        let id = self.id;
        self.sh.update(|s| {
            if s.question.as_ref().is_some_and(|q| q.id == id) {
                s.question = None;
            }
        });
    }
}

impl Shared {
    /// Reads again whether snapshots are set up (cheap: no root, no
    /// commands), e.g. after snapshots.set_up ran.
    fn reread_snapshots(&self) {
        if self.snapshots_pinned.load(std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        let r = Readiness::detect(self.ctx.distro.transactional);
        if self.state.lock().map(|s| s.snapshots != r).unwrap_or(true) {
            self.update(|s| s.snapshots = r);
        }
    }

    fn update<R>(&self, f: impl FnOnce(&mut State) -> R) -> R {
        let r = f(&mut self.state.lock().unwrap_or_else(|e| e.into_inner()));
        (self.notify)();
        r
    }

    fn push(&self, entry: Entry) {
        self.update(|s| s.conversation.push(entry));
    }

    /// What the conversation is doing, e.g. "Thinking…".
    fn busy(&self, what: Option<String>) {
        self.set_activity(|a| a.0 = what);
    }

    /// The change running alongside the conversation.
    fn running(&self, what: Option<String>) {
        self.set_activity(|a| a.1 = what);
    }

    /// The change running now ("Upgrade to Leap 16.1…"), if any.
    fn running_change(&self) -> Option<String> {
        self.activity.lock().unwrap_or_else(|e| e.into_inner()).1.clone()
    }

    fn set_activity(&self, f: impl FnOnce(&mut (Option<String>, Option<String>))) {
        let shown = {
            let mut a = self.activity.lock().unwrap_or_else(|e| e.into_inner());
            f(&mut a);
            a.0.clone().or_else(|| a.1.clone())
        };
        self.update(|s| s.busy = shown);
    }

    fn refresh(&self, index: usize) {
        if !self.panels {
            return;
        }
        self.reread_snapshots();
        let sh = self.clone();
        tokio::spawn(async move {
            let Some(spec) = sh.reg.modules.get(index).copied() else { return };
            sh.update(|s| s.modules[index].panel = Panel::Loading);
            let result = match sh.reg.get(spec.overview).map(|a| a.validate(&Map::new())) {
                Some(Ok(args)) => sh.reg.run(sh.ctx.clone(), spec.overview, args).await,
                Some(Err(e)) => Err(e),
                None => Err(anyhow::anyhow!("module {} has no overview action", spec.id)),
            };
            sh.update(|s| {
                s.modules[index].panel = match result {
                    Ok(out) => Panel::Ready(out),
                    Err(e) => Panel::Failed(format!("{e:#}")),
                }
            });
        });
    }

    /// Counts available updates in the background (skipped when one check
    /// is already running, and in headless sessions).
    fn check_updates(&self) {
        if !self.panels {
            return;
        }
        // Started offline: whether a newer Leap is out wasn't known yet.
        // Every update check (Recheck too) asks again until it is.
        if self.release_unknown() {
            self.check_release();
        }
        if self.update_check.swap(true, std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        let sh = self.clone();
        tokio::spawn(async move {
            sh.update(|s| {
                if !matches!(s.updates, UpdateStatus::Known { .. }) {
                    s.updates = UpdateStatus::Checking;
                }
            });
            let status = match yaist_modules::update_counts(&sh.ctx).await {
                Ok(c) => UpdateStatus::Known {
                    packages: c.packages,
                    security: c.security,
                    flatpaks: c.flatpaks,
                    flatpak_tracked: c.flatpak_tracked,
                    reboot: c.reboot,
                    checked: Instant::now(),
                },
                Err(e) => UpdateStatus::Failed(format!("{e:#}")),
            };
            sh.update(|s| s.updates = status);
            sh.update_check.store(false, std::sync::atomic::Ordering::SeqCst);
        });
    }

    /// Asks get.opensuse.org whether a newer release of this Leap is out, for
    /// the new-release banner (headless sessions and other distributions
    /// skip it; offline, the banner just stays away).
    /// No answer yet on newer releases (offline at start, or still asking).
    fn release_unknown(&self) -> bool {
        self.state.lock().map(|s| s.release.is_none()).unwrap_or(false)
    }

    fn check_release(&self) {
        if !self.panels {
            return;
        }
        let sh = self.clone();
        tokio::spawn(async move {
            if let Some(Ok(l)) = yaist_modules::latest_release(&sh.ctx.distro).await {
                sh.update(|s| s.release = Some(l));
            }
        });
    }

    /// Lists what the system update on plan `id` would bring, onto its card:
    /// a read of the cached metadata as the user, no password.
    fn preview_update(&self, id: u64) {
        let set = move |sh: &Shared, preview: Preview| {
            sh.update(|s| {
                if let Some(p) = s.plan_mut(id) {
                    p.preview = preview;
                }
            })
        };
        set(self, Preview::Checking);
        let sh = self.clone();
        tokio::spawn(async move {
            let preview = match yaist_modules::update_preview(&sh.ctx).await {
                Ok(u) => Preview::Updates(Arc::new(u)),
                Err(e) => Preview::Failed(format!("{e:#}")),
            };
            set(&sh, preview);
        });
    }

    /// Puts questions from a running change in front of the user, one at a
    /// time, and notes each answer in the conversation.
    fn asker(&self) -> ask::Asker {
        let sh = self.clone();
        Arc::new(move |q: Question| {
            let sh = sh.clone();
            let deadline = ask::deadline();
            Box::pin(async move {
                let id = sh.next_question.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let (tx, rx) = oneshot::channel();
                sh.questions.lock().unwrap_or_else(|e| e.into_inner()).insert(id, tx);
                sh.update(|s| s.question = Some(Asked { id, question: q.clone(), deadline }));
                // A question that stops waiting (ask::ask_within) drops this
                // future: the dialog goes away all the same.
                let open = OpenQuestion { sh: sh.clone(), id };
                let answer = rx.await.ok();
                drop(open);
                let chosen = answer.as_ref().and_then(|a| q.choices.iter().find(|c| &c.value == a));
                if let Some(c) = chosen {
                    sh.push(Entry::Notice(format!("{}: {}", q.title, c.label)));
                }
                answer
            })
        })
    }

    /// Appends what a running change prints to its plan card, and to its
    /// log file.
    fn logger(&self, id: u64, file: Option<Arc<Mutex<std::fs::File>>>) -> log::Logger {
        let sh = self.clone();
        Arc::new(move |line: String| {
            if let Some(f) = &file {
                use std::io::Write;
                let _ = writeln!(f.lock().unwrap_or_else(|e| e.into_inner()), "{line}");
            }
            sh.update(|s| {
                if let Some(p) = s.plan_mut(id) {
                    let log = Arc::make_mut(&mut p.log);
                    if log.len() >= LOG_LINES {
                        log.drain(..log.len() + 1 - LOG_LINES);
                    }
                    log.push(line);
                }
            })
        })
    }

    /// Changes the text size and keeps it for the next start; the new size,
    /// or `None` when this client has no text size of its own.
    fn text_size(&self, change: Change) -> Option<f32> {
        let z = self.update(|s| {
            let z = change.apply(s.text_size?);
            s.text_size = Some(z);
            Some(z)
        })?;
        text_size::save(z);
        Some(z)
    }

    fn answer(&self, id: u64, value: String) {
        if let Some(tx) = self.questions.lock().unwrap_or_else(|e| e.into_inner()).remove(&id) {
            let _ = tx.send(value);
        }
    }

    /// Brings a module's panel forward, as after an action from the conversation.
    /// Shows a module like a click in the sidebar does: its panel loads
    /// unless reading it needs the administrator password, which waits for
    /// its Show button. For the demo, which must never ask for a password.
    fn show_module(&self, module: &str) {
        let Some((i, needs_admin)) = self.update(|s| {
            let i = s.module_index(module)?;
            s.selected = i;
            Some((i, matches!(s.modules[i].panel, Panel::Locked)))
        }) else {
            return;
        };
        let needs_admin = needs_admin || self.reg.modules.get(i).is_some_and(|m| m.overview_needs_admin);
        if !needs_admin {
            self.refresh(i);
        }
    }

    fn focus_module(&self, module: &str) {
        if let Some(i) = self.update(|s| {
            let i = s.module_index(module)?;
            s.selected = i;
            Some(i)
        }) {
            self.refresh(i);
        }
    }
}

pub struct Session {
    state: Arc<Mutex<State>>,
    tx: mpsc::UnboundedSender<Cmd>,
    pub registry: Arc<Registry>,
    _runtime: tokio::runtime::Runtime,
}

impl Session {
    /// Starts the backend. `notify` is called whenever the state changes, so a
    /// GUI can schedule a repaint.
    pub fn start(notify: impl Fn() + Send + Sync + 'static) -> Self {
        Self::start_with(notify, true, false)
    }

    /// A session for a client that can change its text size (the GUI).
    pub fn start_zoomable(notify: impl Fn() + Send + Sync + 'static) -> Self {
        Self::start_with(notify, true, true)
    }

    /// A session without panels, for scripted use.
    pub fn start_headless() -> Self {
        Self::start_with(|| {}, false, false)
    }

    fn start_with(notify: impl Fn() + Send + Sync + 'static, panels: bool, zoom: bool) -> Self {
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().expect("tokio runtime");
        let reg = Arc::new(yaist_modules::registry());
        let ctx = Arc::new(Context::new());
        let llm = LlmClient::new(LlmConfig::from_env());

        let modules = reg
            .modules
            .iter()
            .map(|m| ModuleView {
                spec: *m,
                panel: if m.overview_needs_admin { Panel::Locked } else { Panel::Loading },
                actions: reg.module_actions(m.id).into_iter().filter(|a| a.id != m.overview && !m.row_actions.contains(&a.id)).collect(),
                row_actions: m.row_actions.iter().filter_map(|id| reg.get(id).copied()).collect(),
            })
            .collect();
        let distro_name = if ctx.distro.pretty.is_empty() { "this system".to_owned() } else { ctx.distro.pretty.clone() };
        let mut conversation = vec![Entry::Notice(format!("YAiST on {distro_name}. Type help if you're not sure what to ask."))];
        if !ctx.distro.is_opensuse() {
            conversation
                .push(Entry::Error(format!("This doesn't look like openSUSE ({}); package and repository modules may not work.", ctx.distro.id)));
        }
        // Only for a model on this computer; a server elsewhere has its own hardware.
        if is_local(&llm.config.url) {
            if let Some(why) = yaist_modules::below_minimum() {
                conversation.push(Entry::Notice(why));
            }
        }
        let state = Arc::new(Mutex::new(State {
            distro: ctx.distro.clone(),
            modules,
            selected: 0,
            conversation,
            busy: None,
            llm: LlmStatus::Checking,
            llm_url: llm.config.url.clone(),
            updates: UpdateStatus::Checking,
            release: None,
            snapshots: Readiness::detect(ctx.distro.transactional),
            question: None,
            text_size: zoom.then(text_size::load),
            demo: None,
            finished: None,
        }));

        let sh = Shared {
            reg: reg.clone(),
            ctx: ctx.clone(),
            state: state.clone(),
            notify: Arc::new(notify),
            panels,
            update_check: Default::default(),
            questions: Default::default(),
            next_question: Arc::new(1.into()),
            activity: Default::default(),
            snapshots_pinned: Default::default(),
        };
        let (tx, mut rx) = mpsc::unbounded_channel::<Cmd>();
        let (job_tx, job_rx) = mpsc::unbounded_channel::<Cmd>();

        // Panel loads run alongside whatever the agent is doing, and answers
        // reach the change that waits for them; everything else is handled
        // in order.
        let dispatch_sh = sh.clone();
        runtime.spawn(async move {
            while let Some(cmd) = rx.recv().await {
                match cmd {
                    Cmd::Refresh(i) => dispatch_sh.refresh(i),
                    Cmd::CheckUpdates => dispatch_sh.check_updates(),
                    Cmd::Answer { id, value } => dispatch_sh.answer(id, value),
                    Cmd::TextSize(change) => {
                        dispatch_sh.text_size(change);
                    }
                    other => {
                        let _ = job_tx.send(other);
                    }
                }
            }
        });

        let agent = Agent::new(&reg, &ctx.distro, llm.clone());
        let agent = if zoom { agent.with_text_size() } else { agent };
        let warm = agent.warmer();
        let (done_tx, done_rx) = mpsc::unbounded_channel();
        let jobs = Jobs {
            sh: sh.clone(),
            agent,
            pending: VecDeque::new(),
            call_ids: HashMap::new(),
            next_id: 1,
            running: None,
            done_tx,
            demo: Demo::default(),
        };
        runtime.spawn(jobs.run(job_rx, done_rx));
        runtime.spawn(watch_llm(sh.clone(), llm, warm));
        // Updates: now, then every 30 minutes; newer releases once a day,
        // and every 3 minutes until the first answer, so that a network
        // that comes up later (Wi-Fi turned on) brings the banner soon.
        let updates_sh = sh.clone();
        runtime.spawn(async move {
            let mut round = 0u32;
            loop {
                // check_updates also asks about releases while unknown.
                if round.is_multiple_of(10) {
                    updates_sh.check_updates();
                } else if updates_sh.release_unknown() {
                    updates_sh.check_release();
                }
                if round > 0 && round.is_multiple_of(10 * 48) && !updates_sh.release_unknown() {
                    updates_sh.check_release();
                }
                round = round.wrapping_add(1);
                tokio::time::sleep(Duration::from_secs(3 * 60)).await;
            }
        });

        let _ = tx.send(Cmd::Refresh(0));
        Self { state, tx, registry: reg, _runtime: runtime }
    }

    pub fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn send(&self, cmd: Cmd) {
        let _ = self.tx.send(cmd);
    }

    /// Selects a module, loading its panel the first time; panels that need
    /// the administrator password wait for Cmd::Refresh.
    pub fn select(&self, index: usize) {
        let load = {
            let mut s = self.state();
            if index >= s.modules.len() {
                return;
            }
            s.selected = index;
            !matches!(s.modules[index].panel, Panel::Ready(_) | Panel::Locked)
        };
        if load {
            self.send(Cmd::Refresh(index));
        }
    }
}

/// Whether the model server runs on this computer.
fn is_local(url: &str) -> bool {
    let authority = url.split_once("://").map_or(url, |(_, rest)| rest).split('/').next().unwrap_or("");
    let host = match authority.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or(""),
        None => authority.split(':').next().unwrap_or(""),
    };
    matches!(host, "127.0.0.1" | "localhost" | "::1")
}

async fn watch_llm(sh: Shared, llm: LlmClient, warm: impl std::future::Future<Output = anyhow::Result<()>> + Send + 'static) {
    let mut warm = Some(warm);
    loop {
        let status = match llm.model_info().await {
            Ok(m) => LlmStatus::Ready { name: m.name, cpu: m.cpu },
            // A change (an upgrade, zypper and rpm) can keep the processor so
            // busy that the server misses the 3-second check, in CPU mode
            // above all: that isn't "offline", so the badge stays.
            Err(_) if sh.running_change().is_some() && matches!(sh.state.lock().map(|s| s.llm.clone()), Ok(LlmStatus::Ready { .. })) => {
                tokio::time::sleep(Duration::from_secs(15)).await;
                continue;
            }
            Err(_) => LlmStatus::Offline,
        };
        let ready = matches!(status, LlmStatus::Ready { .. });
        let changed = sh.state.lock().map(|s| s.llm != status).unwrap_or(true);
        if ready {
            if let Some(w) = warm.take() {
                // Warm the prompt cache before reporting ready, so the first
                // request is as fast as the rest.
                sh.update(|s| s.llm = LlmStatus::Checking);
                let _ = w.await;
            }
        }
        if changed || ready {
            sh.update(|s| s.llm = status);
        }
        tokio::time::sleep(Duration::from_secs(if ready { 15 } else { 3 })).await;
    }
}

/// Before asking the assistant while `change` runs in CPU mode.
fn busy_note(change: &str) -> String {
    format!(
        "{change} is still running, and in CPU mode the assistant shares the processor with it: an answer may take minutes, \
or not come until it is done. Best wait for it to finish; the panels and /commands work meanwhile."
    )
}

/// Why the assistant gave no answer, in words: the server down, a change
/// keeping the processor busy (it goes on), or a request that took too long.
fn no_answer(error: &str, waited: Duration, running: Option<&str>, cpu: bool) -> String {
    let after = format!("after {:.0} s", waited.as_secs_f32());
    let timed_out = error.contains("timed out") || error.contains("timeout");
    match running {
        Some(change) if timed_out || cpu => format!(
            "The assistant didn't answer ({after}): {change} keeps the processor busy{}. {change} goes on, nothing is lost; \
ask again once it is done. The panels and /commands work meanwhile.",
            if cpu { ", and in CPU mode the model runs on the processor too" } else { "" }
        ),
        _ if timed_out => format!(
            "The assistant took too long to answer ({after}){}. Ask again, or with fewer words; the panels and /commands work meanwhile.",
            if cpu { ": in CPU mode a long request can take that long" } else { "" }
        ),
        _ => format!(
            "The local model is not reachable ({error}, {after}). Start it with {}; the panels and /commands work without it.",
            crate::llm_start_hint()
        ),
    }
}

struct Jobs {
    sh: Shared,
    agent: Agent,
    /// Plans waiting for the user, oldest first.
    pending: VecDeque<u64>,
    /// Plan → the agent's tool call it answers.
    call_ids: HashMap<u64, String>,
    next_id: u64,
    /// The change running in the background, if any: one at a time, as
    /// zypper and friends take a lock anyway.
    running: Option<(u64, ActionSpec)>,
    done_tx: mpsc::UnboundedSender<Finished>,
    demo: Demo,
}

/// The demo, while it is on (see [`crate::demo`]).
#[derive(Default)]
struct Demo {
    /// Changes don't run: confirming one only says what would happen.
    on: bool,
    /// The stop of [`crate::demo::TOUR`] shown, when the demo walks through.
    stop: Option<usize>,
    /// Plays by itself (`/demo` does, unless paused).
    playing: bool,
    /// Starts again after the last stop (`YAIST_DEMO_KIOSK`).
    looping: bool,
    /// The stop's entries still to come, one at a time while playing.
    queue: VecDeque<Entry>,
    /// The module to show once the stop is up.
    module: Option<&'static str>,
    /// When the next entry or the next stop comes.
    next_at: Option<tokio::time::Instant>,
}

/// A change that ran to its end, back from its task.
struct Finished {
    id: u64,
    spec: ActionSpec,
    result: anyhow::Result<yaist_core::Output>,
    executed: Vec<String>,
}

impl Jobs {
    /// Commands in order, except that a confirmed change runs in a task of
    /// its own: the conversation goes on while an upgrade takes its time.
    async fn run(mut self, mut rx: mpsc::UnboundedReceiver<Cmd>, mut done_rx: mpsc::UnboundedReceiver<Finished>) {
        // A conference kiosk: the demo plays from the start, and loops.
        if crate::demo::kiosk() {
            self.demo.looping = true;
            self.demo.playing = true;
            self.tour(0);
        }
        loop {
            let next_stop = self.demo.next_at;
            let cmd = tokio::select! {
                Some(f) = done_rx.recv() => {
                    self.finish(f);
                    continue;
                }
                _ = tokio::time::sleep_until(next_stop.unwrap_or_else(tokio::time::Instant::now)), if next_stop.is_some() => {
                    self.demo_tick();
                    continue;
                }
                cmd = rx.recv() => match cmd {
                    Some(c) => c,
                    None => break,
                },
            };
            // Someone is using the window: give them a stop's time.
            if !matches!(&cmd, Cmd::Submit(t) if t.starts_with("/demo")) {
                self.demo_hold();
            }
            match cmd {
                Cmd::Submit(text) => self.submit(text.trim()).await,
                Cmd::Propose { action, raw } => {
                    self.cancel_all();
                    match self.sh.reg.get(action).copied() {
                        Some(spec) => {
                            if let Ok(args) = spec.validate(&raw) {
                                self.sh.push(Entry::Command(command::format(&spec, &args)));
                            }
                            self.invoke(spec, raw, None).await;
                        }
                        None => self.sh.push(Entry::Error(format!("unknown action {action}"))),
                    }
                }
                Cmd::Confirm(id) => self.execute(id),
                Cmd::Cancel(id) => self.cancel(id),
                Cmd::Retry(id) => self.retry(id),
                Cmd::Refresh(i) => self.sh.refresh(i),
                Cmd::CheckUpdates => self.sh.check_updates(),
                Cmd::Answer { id, value } => self.sh.answer(id, value),
                Cmd::TextSize(change) => {
                    self.sh.text_size(change);
                }
                Cmd::WhatsNew(target) => self.whats_new(target).await,
                Cmd::DismissFinished => self.sh.update(|s| s.finished = None),
                Cmd::Demo(name) => {
                    self.cancel_all();
                    // For screenshots: the scene without the demo bar, still
                    // with changes kept from running.
                    self.demo.on = true;
                    self.show_scene(&name, None);
                    self.flush_stop();
                }
            }
        }
    }

    /// The release notes' entries for this system, then the model's summary
    /// of them when it runs. Links work either way.
    async fn whats_new(&mut self, target: yaist_modules::release_notes::Target) {
        use yaist_modules::release_notes;
        let started = Instant::now();
        let release = target.name();
        self.sh.push(Entry::User(format!("What's new in {release}?")));
        // Told before in this conversation: the same card (and its summary)
        // again, down here, rather than reading and summarising once more.
        let earlier = self.sh.update(|s| crate::told_before(&s.conversation, &release));
        if !earlier.is_empty() {
            for e in earlier {
                self.sh.push(e);
            }
            return;
        }
        self.sh.busy(Some("Reading the release notes…".into()));
        let notes = release_notes::load(&self.sh.ctx, &target).await;
        self.sh.push(Entry::Notes(notes.clone()));
        if notes.entries.is_empty() {
            self.sh.busy(None);
            return;
        }
        self.sh.busy(Some("Summarising…".into()));
        let (system, user) = release_notes::summary_prompt(&notes);
        let messages = [serde_json::json!({ "role": "system", "content": system }), serde_json::json!({ "role": "user", "content": user })];
        match self.agent.llm.chat_limited(&messages, &[], 500).await {
            Ok(reply) if !reply.content.is_empty() => {
                // So follow-up questions have it.
                self.agent.note(&format!("you told the user what's new in {release}: {}", reply.content));
                self.sh.push(Entry::Assistant { text: reply.content, elapsed: started.elapsed(), speed: reply.speed.map(|v| v.describe()) });
            }
            _ => self.sh.push(Entry::Notice(format!(
                "No summary, as the local model isn't running (start it with {}). The entries above are the ones that concern this system.",
                crate::llm_start_hint()
            ))),
        }
        self.sh.busy(None);
    }

    /// `/demo`: the demo, playing by itself; `/demo next|back|pause|play|exit`;
    /// `/demo <number>`, paused at that stop; or one scene by name.
    fn demo(&mut self, name: &str) {
        let last = crate::demo::TOUR.len() - 1;
        match name {
            "" => {
                self.demo.playing = true;
                return self.tour(0);
            }
            "next" => return self.tour(self.demo.stop.map_or(0, |i| (i + 1).min(last))),
            "back" => return self.tour(self.demo.stop.map_or(0, |i| i.saturating_sub(1))),
            "pause" => {
                self.demo.playing = false;
                self.flush_stop();
                self.demo.next_at = None;
                return self.update_bar();
            }
            "play" => {
                self.demo.playing = true;
                if self.demo.stop.is_none() {
                    return self.tour(0);
                }
                self.demo_hold();
                return self.update_bar();
            }
            "exit" | "stop" | "off" => return self.end_demo(),
            // A stop by its number, paused there (for presenters).
            n if n.parse::<usize>().is_ok_and(|n| n >= 1) => {
                self.demo.playing = false;
                return self.tour((n.parse::<usize>().unwrap_or(1) - 1).min(last));
            }
            _ => {}
        }
        let scenes = crate::demo::SCENES.join(", ");
        if crate::demo::scene(name, &self.sh.reg, &self.sh.ctx.distro, self.next_id).is_none() {
            self.sh.push(Entry::Error(format!("no demo scene {name:?}; /demo plays the demo, or pick one of {scenes}")));
            return;
        }
        self.demo.on = true;
        self.demo.stop = None;
        self.demo.playing = false;
        self.demo.next_at = None;
        self.sh.update(|s| s.demo = Some(DemoBar { title: name.to_owned(), step: None, playing: false, live: crate::demo::live(), ends_at: None }));
        self.show_scene(name, None);
        self.flush_stop();
    }

    /// The demo bar for the stop shown.
    fn update_bar(&mut self) {
        let Some(i) = self.demo.stop else { return };
        let bar = DemoBar {
            title: crate::demo::TOUR[i].title.to_owned(),
            step: Some((i, crate::demo::TOUR.len())),
            playing: self.demo.playing,
            live: crate::demo::live(),
            ends_at: self.demo_ends_at(i),
        };
        self.sh.update(|s| s.demo = Some(bar));
    }

    /// When the demo will be over, about: what is left of stop `i` (its
    /// cards to come, its reading time), then every stop after it. None
    /// while paused or looping.
    fn demo_ends_at(&self, i: usize) -> Option<std::time::Instant> {
        let next = self.demo.next_at?;
        if !self.demo.playing || self.demo.looping {
            return None;
        }
        let stop = &crate::demo::TOUR[i];
        let mut left = next.saturating_duration_since(tokio::time::Instant::now());
        if !self.demo.queue.is_empty() {
            left += crate::demo::ENTRY_GAP * (self.demo.queue.len() as u32 - 1) + crate::demo::hold(stop);
            if crate::demo::opens_report(stop) {
                left += crate::demo::BROWSER_SECS;
            }
        }
        left += crate::demo::TOUR[i + 1..].iter().map(crate::demo::stop_time).sum::<Duration>();
        Some(std::time::Instant::now() + left)
    }

    /// Shows stop `i` of the demo on a clean conversation: while playing,
    /// its entries come one by one, so people can follow.
    fn tour(&mut self, i: usize) {
        let Some(stop) = crate::demo::TOUR.get(i) else { return };
        self.cancel_all();
        self.agent.clear();
        self.demo.on = true;
        self.demo.stop = Some(i);
        self.demo.queue.clear();
        self.update_bar();
        self.sh.update(|s| s.conversation.clear());
        self.sh.push(Entry::Notice(format!("{}\n\n{}", stop.title, stop.pitch)));
        let module = (!stop.module.is_empty()).then_some(stop.module);
        if stop.scene.is_empty() {
            crate::demo::set_pretend(None);
            self.unpin_snapshots();
            self.demo.module = module;
        } else {
            self.show_scene(stop.scene, module);
        }
        if let Some(m) = self.demo.module {
            self.sh.show_module(m);
        }
        // The handbook stop: the handbook itself, for a moment, in a browser.
        if let Some(url) = crate::demo::opens_page(stop) {
            tokio::spawn(crate::demo::preview_in_browser(url, crate::demo::PAGE_SECS));
        }
        if self.demo.playing {
            // Words only: the time to read them; else the first card soon.
            let mut wait = if self.demo.queue.is_empty() { crate::demo::hold(stop) } else { crate::demo::ENTRY_GAP };
            if crate::demo::opens_page(stop).is_some() {
                wait += crate::demo::PAGE_SECS;
            }
            self.demo.next_at = Some(tokio::time::Instant::now() + wait);
            self.update_bar();
        } else {
            self.flush_stop();
        }
    }

    /// Queues scene `name`'s cards and picks its module (or `module`).
    fn show_scene(&mut self, name: &str, module: Option<&'static str>) {
        let Some(entries) = crate::demo::scene(name, &self.sh.reg, &self.sh.ctx.distro, self.next_id) else { return };
        crate::demo::set_pretend(Some(name));
        let mut module = module;
        // The snapshot state the scene pretends, kept until another scene.
        let pretend = crate::demo::snapshots_of(name);
        self.sh.snapshots_pinned.store(pretend.is_some(), std::sync::atomic::Ordering::SeqCst);
        if let Some((r, m)) = pretend {
            self.sh.update(|s| s.snapshots = r);
            module.get_or_insert(m);
        } else {
            self.sh.reread_snapshots();
        }
        if name.starts_with("selinux-") {
            module.get_or_insert("selinux");
        }
        for e in &entries {
            if let Entry::Plan(p) = e {
                self.next_id = self.next_id.max(p.id + 1);
                module.get_or_insert(p.spec.module());
            }
            // A result shows next to its module's panel.
            if let Entry::Result { action, .. } = e {
                module.get_or_insert(action.split_once('.').map_or(*action, |(m, _)| m));
            }
        }
        self.demo.queue = entries.into();
        self.demo.module = module;
        if let Some(m) = module {
            self.sh.show_module(m);
        }
    }

    /// Everything the stop still has, at once.
    fn flush_stop(&mut self) {
        while let Some(e) = self.demo.queue.pop_front() {
            self.sh.push(e);
        }
    }

    /// The demo's clock: the stop's next entry, else the next stop.
    fn demo_tick(&mut self) {
        let now = tokio::time::Instant::now();
        if let Some(e) = self.demo.queue.pop_front() {
            self.sh.push(e);
            let i = self.demo.stop.unwrap_or(0);
            let stop = &crate::demo::TOUR[i];
            let mut wait = if self.demo.queue.is_empty() { crate::demo::hold(stop) } else { crate::demo::ENTRY_GAP };
            // The report stops: the report YAiST would send, for a moment,
            // in a browser window of its own.
            if self.demo.queue.is_empty() && crate::demo::opens_report(stop) {
                self.preview_report();
                wait += crate::demo::BROWSER_SECS;
            }
            self.demo.next_at = Some(now + wait);
            self.update_bar();
            return;
        }
        // A change running (in a live demo): let it finish first.
        if self.running.is_some() {
            self.demo.next_at = Some(now + crate::demo::ENTRY_GAP);
            return;
        }
        let last = crate::demo::TOUR.len() - 1;
        match self.demo.stop {
            Some(i) if i < last => self.tour(i + 1),
            _ if self.demo.looping => self.tour(0),
            // The end: the last stop's words stay, and YAiST is itself again.
            _ => self.end_demo(),
        }
    }

    /// Opens the report the shown failed card suggests, prefilled, in a
    /// browser window for a few seconds (see demo::preview_in_browser).
    fn preview_report(&mut self) {
        let plan = self.sh.update(|s| {
            s.conversation.iter().rev().find_map(|e| match e {
                Entry::Plan(p) if matches!(p.status, PlanStatus::Failed(_)) => Some(p.clone()),
                _ => None,
            })
        });
        let Some(plan) = plan else { return };
        let target = if crate::report_suggestion(&plan).0 == "yaist" { "yaist" } else { "opensuse" };
        let Some(raw) = crate::report_args(&plan, target) else { return };
        let place = if target == "yaist" { "a YAiST issue on GitHub" } else { "an openSUSE Bugzilla report" };
        self.sh.push(Entry::Notice(format!(
            "This is the report YAiST prepares: {place}, filled in with what was asked, what ran and the error. It opens in a browser window for a few seconds, and nothing is sent."
        )));
        let ctx = self.sh.ctx.clone();
        tokio::spawn(async move {
            if let Ok(url) = yaist_modules::report::prefilled_link(&ctx, &raw).await {
                crate::demo::preview_in_browser(&url, crate::demo::BROWSER_SECS).await;
            }
        });
    }

    /// Someone uses the window while the demo plays: the next stop waits.
    fn demo_hold(&mut self) {
        if !self.demo.playing || !self.demo.queue.is_empty() {
            return;
        }
        if let Some(i) = self.demo.stop {
            self.demo.next_at = Some(tokio::time::Instant::now() + crate::demo::hold(&crate::demo::TOUR[i]));
            self.update_bar();
        }
    }

    /// Back to the real system: changes run again when confirmed.
    fn end_demo(&mut self) {
        let was_on = self.demo.on;
        self.flush_stop();
        self.demo = Demo::default();
        crate::demo::set_pretend(None);
        self.unpin_snapshots();
        self.sh.update(|s| s.demo = None);
        if was_on {
            self.sh.push(Entry::Notice("The demo is over. Enjoy using YAiST! From now on, confirmed changes run on this computer.".into()));
        }
    }

    fn unpin_snapshots(&self) {
        self.sh.snapshots_pinned.store(false, std::sync::atomic::Ordering::SeqCst);
        self.sh.reread_snapshots();
    }

    async fn submit(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        // Not a request: plan cards stay up.
        if let Some(arg) = text.strip_prefix("/zoom").filter(|r| r.is_empty() || r.starts_with(' ')) {
            self.sh.push(Entry::Command(text.to_owned()));
            let entry = match Change::parse(arg) {
                Ok(change) => Entry::Notice(self.text_size_said(change)),
                Err(e) => Entry::Error(format!("/zoom: {e}")),
            };
            self.sh.push(entry);
            return;
        }
        self.cancel_all();
        if text == "/clear" {
            self.end_demo();
            self.agent.clear();
            self.sh.update(|s| s.conversation.clear());
            return;
        }
        // The demo, or one of its scenes.
        if let Some(name) = text.strip_prefix("/demo").filter(|r| r.is_empty() || r.starts_with(' ')) {
            // Moving through the demo isn't worth a line in it.
            if !crate::demo::COMMANDS.contains(&name.trim()) {
                self.sh.push(Entry::Command(text.to_owned()));
            }
            self.demo(name.trim());
            return;
        }
        // Plain "help": how to use YAiST, in words; /help lists the commands.
        if crate::welcome::asks_for_help(text) {
            self.sh.push(Entry::User(text.to_owned()));
            self.sh.push(Entry::Notice(crate::welcome::help_text(&self.sh.ctx.distro)));
            return;
        }
        // Familiar tool commands (zypper in fish, snapper list) are
        // commands too, with or without the slash.
        if text.starts_with('/') || command::is_tool_command(text) {
            self.sh.push(Entry::Command(text.to_owned()));
            match command::parse(&self.sh.reg, text) {
                Ok(command::Parsed::Help(module)) => {
                    let mut help = command::help(&self.sh.reg, module.as_deref());
                    if module.is_none() {
                        help.push_str("\n\n/demo   what YAiST can do, step by step; nothing changes on this computer");
                        help.push_str("\n/zoom in|out|reset|150%   text size (also Ctrl+Plus, Ctrl+Minus, Ctrl+0)");
                    }
                    self.sh.push(Entry::Notice(help));
                }
                Ok(command::Parsed::Action { spec, raw }) => {
                    self.invoke(spec, raw, None).await;
                }
                Err(e) => self.sh.push(Entry::Error(e.to_string())),
            }
            return;
        }
        self.sh.push(Entry::User(text.to_owned()));
        self.agent_turn(text).await;
    }

    /// Changes the text size; what to tell the user.
    fn text_size_said(&self, change: Change) -> String {
        match self.sh.text_size(change) {
            Some(z) => format!("Text size {} (Ctrl+Plus, Ctrl+Minus, Ctrl+0 work too).", text_size::percent(z)),
            None => "The terminal sets the text size here: use its zoom (often Ctrl+Plus and Ctrl+Minus).".into(),
        }
    }

    /// Runs a read action now, or turns a change into a plan card. Returns the
    /// tool result for the agent when there is one already.
    async fn invoke(&mut self, spec: ActionSpec, raw: Map<String, Value>, call_id: Option<String>) -> Option<String> {
        let args = match spec.validate(&raw) {
            Ok(a) => a,
            Err(e) => {
                if call_id.is_some() {
                    return Some(format!("Error: {e}"));
                }
                self.sh.push(Entry::Error(e.to_string()));
                return None;
            }
        };
        let cmdline = command::format(&spec, &args);
        let shell = self.sh.reg.shell_for(spec.id, &args, &self.sh.ctx.distro);
        if spec.risk == Risk::Read {
            self.sh.busy(Some(format!("Running {}…", spec.title)));
            let result = self.sh.reg.run(self.sh.ctx.clone(), spec.id, args).await;
            self.sh.busy(None);
            return match (result, call_id.is_some()) {
                (Ok(out), true) => {
                    self.sh.push(Entry::AgentRan { command: cmdline, shell, ok: true });
                    Some(out.to_llm_text(40))
                }
                (Err(e), true) => {
                    self.sh.push(Entry::AgentRan { command: cmdline, shell, ok: false });
                    Some(format!("Error: {e:#}"))
                }
                (Ok(out), false) => {
                    // The model hears what the user saw: asked about it next
                    // ("what's the user name?"), it knows what they mean.
                    self.agent.note(&format!("the user ran {} ({}) themselves; it showed: {}", spec.title, spec.id, for_note(&out.to_llm_text(20))));
                    self.sh.push(Entry::Result { title: spec.title.to_owned(), action: spec.id, shell, output: out });
                    None
                }
                (Err(e), false) => {
                    self.sh.push(Entry::Error(format!("{}: {e:#}", spec.title)));
                    None
                }
            };
        }
        // Already in place (fish installed, SELinux enforcing): no card to
        // confirm, only a note, and the model hears the same.
        if self.sh.reg.has_done_check(spec.id) {
            self.sh.busy(Some(format!("Checking {}…", spec.title)));
            let done = self.sh.reg.check_done(self.sh.ctx.clone(), spec.id, &args).await;
            self.sh.busy(None);
            if let Some(why) = done {
                self.sh.push(Entry::Notice(format!("Nothing to do: {why}. ({cmdline})")));
                if call_id.is_none() {
                    self.agent.note(&format!("the user asked for {} ({}) themselves; nothing to do: {}", spec.title, spec.id, for_note(&why)));
                }
                return call_id.map(|_| format!("Nothing to do: {why}. No change was made and none is needed."));
            }
        }
        self.plan(spec, args, cmdline, shell, call_id);
        None
    }

    /// Puts a change up for the user to confirm.
    fn plan(&mut self, spec: ActionSpec, args: yaist_core::Args, command: String, shell: Vec<String>, call_id: Option<String>) {
        let id = self.next_id;
        self.next_id += 1;
        let from_agent = call_id.is_some();
        if let Some(c) = call_id {
            self.call_ids.insert(id, c);
        }
        self.pending.push_back(id);
        self.sh.push(Entry::Plan(Plan {
            id,
            spec,
            args,
            command,
            shell,
            executed: Vec::new(),
            log: Arc::default(),
            log_file: None,
            status: PlanStatus::Pending,
            from_agent,
            preview: Preview::None,
        }));
        self.sh.focus_module(spec.module());
        if spec.id == crate::UPDATE_ACTION {
            self.sh.preview_update(id);
        }
    }

    /// The same change once more, as a new card to confirm. The arguments are
    /// the validated ones of the failed plan (secrets included, which a form
    /// would show masked).
    fn retry(&mut self, id: u64) {
        let Some(p) = self.sh.update(|s| s.plan_mut(id).filter(|p| matches!(p.status, PlanStatus::Failed(_))).cloned()) else { return };
        self.cancel_all();
        self.sh.push(Entry::Command(p.command.clone()));
        self.plan(p.spec, p.args, p.command, p.shell, None);
    }

    async fn agent_turn(&mut self, text: &str) {
        let started = Instant::now();
        let cpu = matches!(self.sh.state.lock().map(|s| s.llm.clone()), Ok(LlmStatus::Ready { cpu: true, .. }));
        // A change keeps the processor busy (an upgrade for many minutes):
        // in CPU mode the model shares it, so say so before asking.
        if let (Some((_, spec)), true) = (self.running, cpu) {
            self.sh.push(Entry::Notice(busy_note(spec.title)));
        }
        self.agent.push_user(text);
        self.sh.busy(Some("Thinking…".into()));
        // Whether this turn showed its time yet: a turn of tools only (a
        // plan card, a read) gets a header with just the time at its end.
        let mut timed = false;
        let mut speed = None;
        for _ in 0..MAX_ROUNDS {
            let reply = match self.agent.step().await {
                Ok(r) => r,
                Err(e) => {
                    let running = self.running.map(|(_, spec)| spec.title);
                    self.sh.push(Entry::Error(no_answer(&format!("{e:#}"), started.elapsed(), running, cpu)));
                    break;
                }
            };
            speed = reply.speed.map(|v| v.describe()).or(speed);
            if !reply.content.is_empty() {
                self.sh.push(Entry::Assistant { text: reply.content.clone(), elapsed: started.elapsed(), speed: speed.clone() });
                timed = true;
            }
            if reply.tool_calls.is_empty() {
                break;
            }
            if !timed {
                self.sh.push(Entry::Assistant { text: String::new(), elapsed: started.elapsed(), speed: speed.clone() });
                timed = true;
            }
            let mut waiting = false;
            for call in reply.tool_calls {
                if call.name == TEXT_SIZE_TOOL {
                    let size = call.arguments.as_ref().ok().and_then(|a| a.get("size")).and_then(Value::as_str).unwrap_or("");
                    let result = match Change::parse(size) {
                        Ok(change) => {
                            let said = self.text_size_said(change);
                            self.sh.push(Entry::Notice(said.clone()));
                            said
                        }
                        Err(e) => format!("Error: {e}"),
                    };
                    self.agent.push_tool_result(&call.id, &result);
                    continue;
                }
                let Some(spec) = self.sh.reg.get(&action_id(&call.name)).copied() else {
                    self.agent.push_tool_result(&call.id, &format!("Error: there is no tool called {}", call.name));
                    continue;
                };
                let raw = match call.arguments {
                    Ok(m) => m,
                    Err(_) => {
                        self.agent.push_tool_result(&call.id, "Error: the arguments were not valid JSON");
                        continue;
                    }
                };
                match self.invoke(spec, raw, Some(call.id.clone())).await {
                    Some(result) => self.agent.push_tool_result(&call.id, &result),
                    None => waiting = true,
                }
            }
            // A plan card is up: the rest of the turn is the user's decision.
            if waiting {
                break;
            }
            self.sh.busy(Some("Thinking…".into()));
        }
        self.sh.busy(None);
    }

    /// Starts a confirmed change in the background; [`Self::finish`] takes
    /// its outcome.
    fn execute(&mut self, id: u64) {
        if let Some((_, running)) = self.running {
            if self.sh.update(|s| s.plan_mut(id).is_some_and(|p| p.status == PlanStatus::Pending)) {
                self.sh.push(Entry::Notice(format!("{} is still running; confirm this once it is done.", running.title)));
            }
            return;
        }
        // The demo: nothing changes on this computer (the one place that
        // runs changes, so this covers panels, retries and the assistant).
        if self.demo.on && !crate::demo::live() {
            let shown = self.sh.update(|s| {
                let p = s.plan_mut(id).filter(|p| p.status == PlanStatus::Pending)?;
                p.status = PlanStatus::Done(DEMO_DONE.into());
                Some(p.spec)
            });
            self.pending.retain(|&p| p != id);
            if let (Some(spec), Some(call)) = (shown, self.call_ids.remove(&id)) {
                self.agent.push_tool_result(&call, &format!("This is a demo: {} did not run, nothing changed.", spec.title));
            }
            return;
        }
        let Some((spec, args, command)) = self.sh.update(|s| {
            let p = s.plan_mut(id).filter(|p| p.status == PlanStatus::Pending)?;
            p.status = PlanStatus::Running;
            Some((p.spec, p.args.clone(), p.command.clone()))
        }) else {
            return;
        };
        self.pending.retain(|&p| p != id);
        // A new change: the last one's banner has had its time.
        self.sh.update(|s| s.finished = None);
        // The model's tool call is answered now, so the conversation can go
        // on; the outcome reaches it as a note (see finish).
        if let Some(call) = self.call_ids.remove(&id) {
            // Not "it is running now": small models turned that into "fish has
            // been installed and is now running" before the install finished.
            self.agent.push_tool_result(
                &call,
                "The user confirmed it and the change has started. It has not finished yet: do not say it is done. \
You will get a note with the outcome.",
            );
        }
        self.running = Some((id, spec));
        self.sh.running(Some(format!("{}…", spec.title)));
        let file = if self.sh.panels { open_log(&spec, &command) } else { None };
        let (path, file) = file.map(|(p, f)| (Some(p), Some(Arc::new(Mutex::new(f))))).unwrap_or_default();
        self.sh.update(|s| {
            if let Some(p) = s.plan_mut(id) {
                p.log_file = path;
            }
        });
        let (sh, done) = (self.sh.clone(), self.done_tx.clone());
        tokio::spawn(async move {
            let run = sh.reg.run_logged(sh.ctx.clone(), spec.id, args);
            // Headless sessions have nobody to ask; the change takes its defaults.
            let (result, executed) =
                if sh.panels { log::logging(sh.logger(id, file.clone()), ask::asking(sh.asker(), run)).await } else { run.await };
            if let Some(f) = &file {
                use std::io::Write;
                let mut f = f.lock().unwrap_or_else(|e| e.into_inner());
                let _ = writeln!(f, "\n# YAiST ran:");
                for c in &executed {
                    let _ = writeln!(f, "#   {c}");
                }
                let _ = match &result {
                    Ok(out) => writeln!(f, "# done: {}", out.headline()),
                    Err(e) => writeln!(f, "# failed: {e:#}"),
                };
            }
            let _ = done.send(Finished { id, spec, result, executed });
        });
    }

    fn finish(&mut self, f: Finished) {
        let Finished { id, spec, result, executed } = f;
        self.running = None;
        self.sh.running(None);
        let (status, note) = match result {
            Ok(out) => {
                let line = out.headline();
                (PlanStatus::Done(line.clone()), format!("Done: {line}"))
            }
            Err(e) => (PlanStatus::Failed(format!("{e:#}")), format!("Failed: {e:#}")),
        };
        let from_agent = self.sh.update(|s| {
            let p = s.plan_mut(id)?;
            p.status = status;
            p.executed = executed;
            Some(p.from_agent)
        });
        match from_agent {
            Some(true) => self.agent.note(&format!("the change you proposed, {} ({}), finished. {note}", spec.title, spec.id)),
            Some(false) => self.agent.note(&format!("the user's own change, {} ({}), finished. {}", spec.title, spec.id, for_note(&note))),
            None => {}
        }
        self.sh.focus_module(spec.module());
        // An upgrade replaced /etc/os-release: show the new release, and
        // ask again whether an even newer one is out.
        let worked = matches!(self.sh.update(|s| s.plan_mut(id).map(|p| p.status.clone())), Some(PlanStatus::Done(_)));
        if worked && spec.module() == "upgrade" {
            let distro = yaist_core::Distro::detect();
            self.sh.update(|s| {
                s.distro = distro;
                s.release = None;
            });
        }
        if let Some(banner) = self.finished_banner(&spec, id) {
            self.sh.update(|s| s.finished = Some(banner));
        }
        if matches!(spec.module(), "packages" | "repos" | "upgrade" | "snapshots") {
            self.sh.check_updates();
        }
    }

    /// The banner for a long change that finished, which may have scrolled
    /// out of sight while it ran.
    fn finished_banner(&self, spec: &ActionSpec, id: u64) -> Option<FinishedBanner> {
        if !matches!(spec.id, "upgrade.migrate" | "upgrade.to_sle" | "packages.update_system" | "packages.switch_to_opensuse") {
            return None;
        }
        let status = self.sh.update(|s| s.plan_mut(id).map(|p| p.status.clone()))?;
        Some(match status {
            PlanStatus::Done(line) => {
                let (title, reboot) = if spec.module() == "upgrade" {
                    let now = self.sh.update(|s| if s.distro.pretty.is_empty() { s.distro.id.clone() } else { s.distro.pretty.clone() });
                    (format!("Upgrade finished: {now}"), true)
                } else {
                    // A new snapshot waits, or zypp-boot-plugin says so.
                    let reboot = self.sh.ctx.distro.transactional || std::path::Path::new("/run/reboot-needed").exists();
                    (format!("{} finished", spec.title), reboot)
                };
                let mut detail = if reboot { format!("{line}. We suggest rebooting now, to start using it.") } else { line };
                // The old release's kernels usually go at that boot; if not,
                // the health check says so and offers to remove them.
                if spec.module() == "upgrade" {
                    detail.push_str(" After the reboot, Kernel and boot → Boot overview checks that the old release's kernels are gone.");
                }
                FinishedBanner { title, detail, ok: true, reboot }
            }
            PlanStatus::Failed(_) => FinishedBanner {
                title: format!("{} failed", spec.title),
                detail: "See its card in the conversation for what went wrong and what to do.".into(),
                ok: false,
                reboot: false,
            },
            _ => return None,
        })
    }

    fn cancel(&mut self, id: u64) {
        let was_pending = self.sh.update(|s| match s.plan_mut(id) {
            Some(p) if p.status == PlanStatus::Pending => {
                p.status = PlanStatus::Cancelled;
                true
            }
            _ => false,
        });
        if was_pending {
            self.pending.retain(|&p| p != id);
            if let Some(call) = self.call_ids.remove(&id) {
                self.agent.push_tool_result(&call, "The user cancelled this action. Do not retry it unless asked.");
            }
        }
    }

    /// A new request supersedes plans still waiting for an answer.
    fn cancel_all(&mut self) {
        for id in std::mem::take(&mut self.pending) {
            self.cancel(id);
        }
    }
}

/// Characters of a result the model hears about in a note: enough for a
/// password or an address, not a whole knowledge base theme.
const NOTE_CHARS: usize = 700;

fn for_note(text: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= NOTE_CHARS {
        return flat;
    }
    format!("{} …", flat.chars().take(NOTE_CHARS).collect::<String>())
}

#[cfg(test)]
mod tests {
    use super::*;
    use yaist_core::Output;

    #[test]
    fn local_model_servers() {
        assert!(is_local("http://127.0.0.1:8080"));
        assert!(is_local("http://localhost:8081/"));
        assert!(is_local("http://[::1]:8080"));
        assert!(!is_local("http://192.168.1.20:8080"));
        assert!(!is_local("https://models.example.org/v1"));
    }

    const SLOW: ActionSpec = ActionSpec { id: "test.slow", title: "Slow change", description: "", risk: Risk::Change, params: &[] };
    const READ: ActionSpec = ActionSpec { id: "test.read", title: "Quick read", description: "", risk: Risk::Read, params: &[] };
    /// A long change in name, quick here: its end gets the finished banner.
    const UPDATE_ALL: ActionSpec =
        ActionSpec { id: "packages.update_system", title: "Update system", description: "", risk: Risk::Change, params: &[] };

    /// Jobs over a registry with a change that runs until `release` fires.
    fn jobs() -> (mpsc::UnboundedSender<Cmd>, Arc<Mutex<State>>, Arc<tokio::sync::Notify>) {
        let release = Arc::new(tokio::sync::Notify::new());
        let mut reg = Registry::default();
        let r = release.clone();
        reg.action(SLOW, move |_, _| {
            let r = r.clone();
            async move {
                r.notified().await;
                Ok(Output::Done("slow done".into()))
            }
        });
        reg.action(READ, |_, _| async { Ok(Output::Text("read result".into())) });
        reg.action(UPDATE_ALL, |_, _| async { Ok(Output::Done("3 packages updated".into())) });
        let ctx = Context::new();
        let state = Arc::new(Mutex::new(State {
            distro: ctx.distro.clone(),
            modules: Vec::new(),
            selected: 0,
            conversation: Vec::new(),
            busy: None,
            llm: LlmStatus::Offline,
            llm_url: String::new(),
            updates: UpdateStatus::Checking,
            release: None,
            snapshots: Readiness::Ready,
            question: None,
            text_size: None,
            demo: None,
            finished: None,
        }));
        let reg = Arc::new(reg);
        let sh = Shared {
            reg: reg.clone(),
            ctx: Arc::new(ctx),
            state: state.clone(),
            notify: Arc::new(|| {}),
            panels: false,
            update_check: Default::default(),
            questions: Default::default(),
            next_question: Arc::new(1.into()),
            activity: Default::default(),
            snapshots_pinned: Default::default(),
        };
        let agent = Agent::new(&reg, &sh.ctx.distro, LlmClient::new(LlmConfig::from_env()));
        let (tx, rx) = mpsc::unbounded_channel();
        let (done_tx, done_rx) = mpsc::unbounded_channel();
        let jobs = Jobs { sh, agent, pending: VecDeque::new(), call_ids: HashMap::new(), next_id: 1, running: None, done_tx, demo: Demo::default() };
        tokio::spawn(jobs.run(rx, done_rx));
        (tx, state, release)
    }

    async fn until(state: &Arc<Mutex<State>>, what: &str, f: impl Fn(&State) -> bool) {
        for _ in 0..200 {
            if f(&state.lock().unwrap()) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("timed out waiting for {what}");
    }

    fn status(s: &State, id: u64) -> Option<PlanStatus> {
        s.conversation.iter().find_map(|e| match e {
            Entry::Plan(p) if p.id == id => Some(p.status.clone()),
            _ => None,
        })
    }

    #[tokio::test]
    async fn the_conversation_goes_on_while_a_change_runs() {
        let (tx, state, release) = jobs();
        let propose = |action| Cmd::Propose { action, raw: Map::new() };
        tx.send(propose(SLOW.id)).unwrap();
        tx.send(Cmd::Confirm(1)).unwrap();
        until(&state, "the change to run", |s| status(s, 1) == Some(PlanStatus::Running)).await;
        assert_eq!(state.lock().unwrap().busy.as_deref(), Some("Slow change…"));

        // A read runs right away, and a second change waits its turn.
        tx.send(propose(READ.id)).unwrap();
        until(&state, "the read", |s| s.conversation.iter().any(|e| matches!(e, Entry::Result { title, .. } if title == "Quick read"))).await;
        tx.send(propose(SLOW.id)).unwrap();
        tx.send(Cmd::Confirm(2)).unwrap();
        until(&state, "the notice", |s| s.conversation.iter().any(|e| matches!(e, Entry::Notice(n) if n.contains("still running")))).await;
        assert_eq!(status(&state.lock().unwrap(), 2), Some(PlanStatus::Pending));
        assert_eq!(status(&state.lock().unwrap(), 1), Some(PlanStatus::Running));

        release.notify_one();
        until(&state, "the change to finish", |s| status(s, 1) == Some(PlanStatus::Done("slow done".into()))).await;
        assert_eq!(state.lock().unwrap().busy, None);
        // Now the second one may run.
        tx.send(Cmd::Confirm(2)).unwrap();
        until(&state, "the second change to run", |s| status(s, 2) == Some(PlanStatus::Running)).await;
        release.notify_one();
        until(&state, "the second change to finish", |s| matches!(status(s, 2), Some(PlanStatus::Done(_)))).await;
    }

    #[tokio::test]
    async fn the_demo_runs_no_change() {
        let (tx, state, release) = jobs();
        let propose = |action| Cmd::Propose { action, raw: Map::new() };
        // Any scene name turns the demo on; this one shows nothing.
        tx.send(Cmd::Demo("nope".into())).unwrap();
        tx.send(propose(SLOW.id)).unwrap();
        tx.send(Cmd::Confirm(1)).unwrap();
        until(&state, "the demo's answer", |s| status(s, 1) == Some(PlanStatus::Done(DEMO_DONE.into()))).await;
        assert_eq!(state.lock().unwrap().busy, None);

        // Once the demo is over, changes run again.
        tx.send(Cmd::Submit("/demo exit".into())).unwrap();
        until(&state, "the demo to end", |s| s.conversation.iter().any(|e| matches!(e, Entry::Notice(n) if n.contains("demo is over")))).await;
        tx.send(propose(SLOW.id)).unwrap();
        tx.send(Cmd::Confirm(2)).unwrap();
        until(&state, "the change to run", |s| status(s, 2) == Some(PlanStatus::Running)).await;
        release.notify_one();
    }

    fn notices(s: &State) -> Vec<String> {
        s.conversation.iter().filter_map(|e| if let Entry::Notice(n) = e { Some(n.clone()) } else { None }).collect()
    }

    #[tokio::test(start_paused = true)]
    async fn the_demo_drives_itself_and_pauses() {
        let (tx, state, _release) = jobs();
        tx.send(Cmd::Submit("/demo".into())).unwrap();
        let first = crate::demo::TOUR[0].title;
        until(&state, "the first stop", |s| notices(s).iter().any(|n| n.starts_with(first))).await;
        assert!(state.lock().unwrap().demo.as_ref().is_some_and(|d| d.playing && d.step == Some((0, crate::demo::TOUR.len()))));

        // After the time to read it, the next stop comes by itself.
        tokio::time::sleep(crate::demo::hold(&crate::demo::TOUR[0]) + Duration::from_secs(2)).await;
        let second = crate::demo::TOUR[1].title;
        until(&state, "the second stop", |s| notices(s).iter().any(|n| n.starts_with(second))).await;

        // Paused, it stays.
        tx.send(Cmd::Submit("/demo pause".into())).unwrap();
        until(&state, "the pause", |s| s.demo.as_ref().is_some_and(|d| !d.playing)).await;
        tokio::time::sleep(Duration::from_secs(60)).await;
        assert_eq!(state.lock().unwrap().demo.as_ref().and_then(|d| d.step), Some((1, crate::demo::TOUR.len())));
        // No "/demo pause" line in the conversation.
        assert!(!state.lock().unwrap().conversation.iter().any(|e| matches!(e, Entry::Command(c) if c.starts_with("/demo"))));
    }

    #[test]
    fn no_answer_says_why() {
        let t = Duration::from_secs(180);
        let upgrade = no_answer("operation timed out", t, Some("Upgrade"), true);
        assert!(upgrade.contains("Upgrade goes on") && upgrade.contains("CPU mode") && !upgrade.contains("not reachable"), "{upgrade}");
        let slow = no_answer("error sending request: operation timed out", t, None, true);
        assert!(slow.contains("took too long") && slow.contains("CPU mode"), "{slow}");
        let down = no_answer("Connection refused", Duration::from_millis(20), None, false);
        assert!(down.contains("not reachable"), "{down}");
        assert!(busy_note("Upgrade to Leap 16.1").starts_with("Upgrade to Leap 16.1 is still running"));
    }

    /// The demo shows modules without loading panels that need the
    /// administrator password: no polkit prompt from /demo.
    #[tokio::test]
    async fn showing_a_module_leaves_password_panels_alone() {
        static READS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        const OPEN: ActionSpec = ActionSpec { id: "open.overview", title: "Open", description: "", risk: Risk::Read, params: &[] };
        const ADMIN: ActionSpec = ActionSpec { id: "admin.overview", title: "Admin", description: "", risk: Risk::Read, params: &[] };
        let mut reg = Registry::default();
        for (id, overview, needs_admin) in [("open", OPEN.id, false), ("admin", ADMIN.id, true)] {
            reg.module(yaist_core::ModuleSpec { id, title: id, tagline: "", overview, row_actions: &[], overview_needs_admin: needs_admin });
        }
        for spec in [OPEN, ADMIN] {
            reg.action(spec, move |_, _| async move {
                READS.fetch_add(if spec.id == ADMIN.id { 100 } else { 1 }, std::sync::atomic::Ordering::SeqCst);
                Ok(Output::Text("read".into()))
            });
        }
        let ctx = Context::new();
        let modules = reg
            .modules
            .iter()
            .map(|m| ModuleView {
                spec: *m,
                panel: if m.overview_needs_admin { Panel::Locked } else { Panel::Loading },
                actions: Vec::new(),
                row_actions: Vec::new(),
            })
            .collect();
        let state = Arc::new(Mutex::new(State {
            distro: ctx.distro.clone(),
            modules,
            selected: 0,
            conversation: Vec::new(),
            busy: None,
            llm: LlmStatus::Offline,
            llm_url: String::new(),
            updates: UpdateStatus::Checking,
            release: None,
            snapshots: Readiness::Ready,
            question: None,
            text_size: None,
            demo: None,
            finished: None,
        }));
        let sh = Shared {
            reg: Arc::new(reg),
            ctx: Arc::new(ctx),
            state: state.clone(),
            notify: Arc::new(|| {}),
            panels: true,
            update_check: Default::default(),
            questions: Default::default(),
            next_question: Arc::new(1.into()),
            activity: Default::default(),
            snapshots_pinned: Arc::new(true.into()),
        };
        sh.show_module("admin");
        assert_eq!(state.lock().unwrap().selected, 1);
        sh.show_module("open");
        until(&state, "the open panel", |s| matches!(s.modules[0].panel, Panel::Ready(_))).await;
        assert_eq!(READS.load(std::sync::atomic::Ordering::SeqCst), 1, "the password panel must not load");
        assert!(matches!(state.lock().unwrap().modules[1].panel, Panel::Locked));
    }

    #[tokio::test]
    async fn a_long_change_ends_with_a_banner() {
        let (tx, state, _release) = jobs();
        tx.send(Cmd::Propose { action: UPDATE_ALL.id, raw: Map::new() }).unwrap();
        tx.send(Cmd::Confirm(1)).unwrap();
        until(&state, "the banner", |s| s.finished.is_some()).await;
        let f = state.lock().unwrap().finished.clone().unwrap();
        assert!(f.ok && f.title == "Update system finished" && f.detail.starts_with("3 packages updated"), "{f:?}");
        tx.send(Cmd::DismissFinished).unwrap();
        until(&state, "the banner to go", |s| s.finished.is_none()).await;
        // A quick change gets none.
        tx.send(Cmd::Propose { action: SLOW.id, raw: Map::new() }).unwrap();
        assert_eq!(state.lock().unwrap().finished, None);
    }
}
