use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use egui::{vec2, Color32, CornerRadius, FontId, Frame, Margin, RichText, Stroke, Ui};
use serde_json::{Map, Value};
use yaist_core::snapshot::Readiness;
use yaist_core::{Output, ParamKind, Risk, Table};
use yaist_ui::complete::Completer;
use yaist_ui::release_notes;
use yaist_ui::welcome::{self, Start};
use yaist_ui::{
    reboot_notice, row_action_is_direct, row_actions_for, row_args, tone_of, update_summary, Asked, Cmd, DemoBar, Entry, FinishedBanner, Form,
    LlmStatus, ModuleView, Panel, Plan, PlanStatus, Preview, Session, UpdateLevel, UpdateStatus, CPU_MODE_BADGE, CPU_MODE_TIP, UPDATE_ACTION,
};

use crate::icons;
use crate::theme::{self, Tokens};
use crate::widgets::{self, Kind};

const SIDEBAR_W: f32 = 264.0;
const SIDEBAR_RAIL_W: f32 = 60.0;
/// The module page never gets narrower than this; the conversation gives way.
const MIN_PAGE_W: f32 = 440.0;
/// The app icon (SVG, sharp at any scale), shown next to the wordmark.
const APP_ICON: &[u8] = include_bytes!("../../../assets/icons/hicolor/scalable/apps/org.opensuse.yaist.svg");
const ROW_H: f32 = 40.0;
const SET_UP_ACTION: &str = "snapshots.set_up";

/// What the user did this frame; applied once drawing is done.
enum Act {
    Select(usize),
    Refresh(usize),
    Propose(&'static str, Map<String, Value>),
    Form(Form),
    Confirm(u64),
    Cancel(u64),
    Submit(String),
    CheckUpdates,
    Answer(u64, String),
    TextSize(yaist_ui::text_size::Change),
    Retry(u64),
    WhatsNew(release_notes::Target),
}

/// Proposes rolling back to snapshot `n` (a Dangerous plan, confirmed first).
fn rollback(n: u32) -> Act {
    let mut raw = Map::new();
    raw.insert("number".into(), Value::String(n.to_string()));
    Act::Propose("snapshots.rollback", raw)
}

/// What one frame draws, copied out of the shared state so the backend isn't
/// blocked while we lay out.
struct View {
    modules: Vec<ModuleView>,
    selected: usize,
    conversation: Vec<Entry>,
    busy: Option<String>,
    llm: LlmStatus,
    llm_url: String,
    distro: String,
    distro_info: yaist_core::Distro,
    pending: bool,
    updates: UpdateStatus,
    release: Option<yaist_ui::LatestRelease>,
    snapshots: Readiness,
    question: Option<Asked>,
    text_size: Option<f32>,
    demo: Option<DemoBar>,
    finished: Option<FinishedBanner>,
}

pub struct App {
    session: Session,
    input: String,
    /// Tab completion of /commands in the input.
    completer: Completer,
    /// A candidate was clicked: give the input its focus back, cursor last.
    focus_input_end: bool,
    form: Option<Form>,
    /// A row opened in its own dialog (double-click).
    detail: Option<Detail>,
    /// Modules whose table shows every column even in a narrow window.
    all_columns: std::collections::HashSet<&'static str>,
    acts: Vec<Act>,
    shot: Option<Shot>,
    /// Confirm the demo request's plan once it is up (`YAIST_DEMO_CONFIRM`).
    confirm_demo: bool,
    /// Where to click (`YAIST_DEMO_CLICK`), how often, and when.
    demo_click: Option<(egui::Pos2, usize, std::time::Instant)>,
    /// The choice picked in the open question: (question id, choice index).
    choice: (u64, usize),
    /// Running upgrades whose "what's new" offer was declined.
    no_notes: std::collections::HashSet<u64>,
    /// For the input field's pulse at start, and the greeting's rotation.
    opened: std::time::Instant,
    /// The greeting's requests on screen (module, round) and since when:
    /// a new set rises into place.
    greeting_since: Option<((&'static str, u64), std::time::Instant)>,
    /// The demo's conversation, scrolling down by itself: which stop, since
    /// when, how far it can scroll (from the last frame), and whether
    /// someone scrolled by hand (then it stops).
    demo_scroll: Option<DemoScroll>,
    /// The SELinux booleans dialog, open, with its filter.
    booleans: Option<String>,
    /// A knowledge base answer just arrived: the conversation is wide and
    /// marks it, until the next request or Narrower.
    reading: Option<Reading>,
    /// How many conversation entries there were last frame.
    seen: usize,
    /// `--compact`: only the conversation, in a small window. The flag is
    /// set when yaist-applet's icon is clicked again (close, unless busy).
    compact: Option<&'static AtomicBool>,
    /// Whether the left modules sidebar is collapsed to a narrow rail.
    sidebar_collapsed: bool,
}

/// A card on the Get involved page.
struct Card {
    icon: &'static str,
    title: &'static str,
    text: String,
    target: Target,
}

#[derive(Clone, Copy)]
enum Target {
    Url(&'static str),
    Action(&'static str),
}

struct Reading {
    /// The entry being read.
    index: usize,
    since: std::time::Instant,
    /// Scrolled to its start already (once; then the user scrolls).
    scrolled: bool,
}

/// How long a new answer's mark pulses.
const READING_PULSE_SECS: f32 = 2.4;

struct DemoScroll {
    stop: usize,
    since: std::time::Instant,
    max: f32,
    by_hand: bool,
}

/// The demo's conversation: a stop starts at its top, waits this long,
/// then scrolls to the bottom over DEMO_SCROLL_SECS.
const DEMO_SCROLL_WAIT: f32 = 2.0;
const DEMO_SCROLL_SECS: f32 = 10.0;

/// One table row with every column, and the actions for it.
struct Detail {
    /// The table's columns and just this row, for the row actions.
    table: Table,
    actions: Vec<yaist_core::ActionSpec>,
}

/// `YAIST_SCREENSHOT=file.ppm`: save one frame after `YAIST_SCREENSHOT_DELAY`
/// seconds and quit. `YAIST_MODULE` (number), `YAIST_DEMO` (a request) and
/// `YAIST_DEMO_SCENE` (made-up cards, see `yaist_ui::demo`) set the scene;
/// `YAIST_DEMO_CONFIRM=1` confirms the plan the request raises, to show what
/// follows, and `YAIST_DEMO_CLICK=x,y[,clicks[,seconds]]`
/// clicks there (2 for a double-click) after two seconds, or as many as given.
/// For docs and visual checks.
struct Shot {
    path: String,
    after: Duration,
    started: std::time::Instant,
    requested: bool,
    /// Filled by egui's screenshot callback.
    image: std::sync::Arc<std::sync::Mutex<Option<std::sync::Arc<egui::ColorImage>>>>,
}

impl App {
    pub fn new(session: Session, compact: Option<&'static AtomicBool>) -> Self {
        if let Some(i) = std::env::var("YAIST_MODULE").ok().and_then(|m| m.parse::<usize>().ok()) {
            session.select(i.saturating_sub(1));
        }
        if let Ok(demo) = std::env::var("YAIST_DEMO") {
            session.send(Cmd::Submit(demo));
        }
        if let Ok(name) = std::env::var("YAIST_DEMO_SCENE") {
            session.send(Cmd::Demo(name));
        }
        let shot = std::env::var("YAIST_SCREENSHOT").ok().map(|path| Shot {
            path,
            after: Duration::from_secs_f32(std::env::var("YAIST_SCREENSHOT_DELAY").ok().and_then(|d| d.parse().ok()).unwrap_or(4.0)),
            started: std::time::Instant::now(),
            requested: false,
            image: Default::default(),
        });
        let confirm_demo = std::env::var("YAIST_DEMO_CONFIRM").is_ok_and(|c| c == "1");
        let demo_click = std::env::var("YAIST_DEMO_CLICK").ok().and_then(|c| {
            let mut v = c.split(',').map(|n| n.trim().parse::<f32>());
            let (x, y) = (v.next()?.ok()?, v.next()?.ok()?);
            let clicks = v.next().and_then(|n| n.ok()).unwrap_or(1.0) as usize;
            let after = v.next().and_then(|n| n.ok()).unwrap_or(2.0);
            Some((egui::pos2(x, y), clicks, std::time::Instant::now() + Duration::from_secs_f32(after)))
        });
        // Typed into the input at start; a tab presses Tab (screenshots of
        // the completion).
        let (mut input, mut completer) = (String::new(), Completer::default());
        for ch in std::env::var("YAIST_DEMO_TYPE").unwrap_or_default().chars() {
            if ch == '\t' {
                completer.tab(&session.registry, &mut input, true);
            } else {
                input.push(ch);
            }
        }
        Self {
            session,
            input,
            completer,
            focus_input_end: false,
            form: None,
            detail: None,
            all_columns: Default::default(),
            acts: Vec::new(),
            shot,
            confirm_demo,
            demo_click,
            choice: (0, 0),
            no_notes: Default::default(),
            opened: std::time::Instant::now(),
            greeting_since: None,
            demo_scroll: None,
            booleans: None,
            reading: None,
            seen: 0,
            compact,
            sidebar_collapsed: false,
        }
    }

    /// The session owns the text size (it also takes /zoom and the agent's
    /// requests); the shortcuts go to it, and its size is applied here.
    fn text_size(&mut self, ctx: &egui::Context, v: &View) {
        use yaist_ui::text_size::Change;
        let Some(size) = v.text_size else { return };
        let shortcuts = [
            (egui::Key::Plus, Change::Bigger),
            (egui::Key::Equals, Change::Bigger),
            (egui::Key::Minus, Change::Smaller),
            (egui::Key::Num0, Change::Reset),
        ];
        for (key, change) in shortcuts {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, key)) {
                self.acts.push(Act::TextSize(change));
            }
        }
        if ctx.zoom_factor() != size {
            ctx.set_zoom_factor(size);
        }
    }

    fn screenshot(&mut self, ctx: &egui::Context) {
        if self.confirm_demo {
            let pending = self.session.state().pending_plan().map(|p| p.id);
            if let Some(id) = pending {
                self.session.send(Cmd::Confirm(id));
                self.confirm_demo = false;
            }
        }
        let Some(shot) = &mut self.shot else { return };
        ctx.request_repaint_after(Duration::from_millis(200));
        if !shot.requested && shot.started.elapsed() >= shot.after {
            let (slot, repaint) = (shot.image.clone(), ctx.clone());
            let callback = egui::ScreenshotCallback::new(move |img| {
                *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(img);
                repaint.request_repaint();
            });
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(callback));
            shot.requested = true;
        }
        let image = shot.image.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(img) = image {
            let mut ppm = format!("P6\n{} {}\n255\n", img.size[0], img.size[1]).into_bytes();
            for p in &img.pixels {
                ppm.extend_from_slice(&[p.r(), p.g(), p.b()]);
            }
            if let Err(e) = std::fs::write(&shot.path, ppm) {
                eprintln!("writing {}: {e}", shot.path);
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn view(&self) -> View {
        let s = self.session.state();
        View {
            modules: s.modules.clone(),
            selected: s.selected,
            conversation: s.conversation.clone(),
            busy: s.busy.clone(),
            llm: s.llm.clone(),
            llm_url: s.llm_url.clone(),
            distro: if s.distro.pretty.is_empty() { s.distro.id.clone() } else { s.distro.pretty.clone() },
            distro_info: s.distro.clone(),
            pending: s.pending_plan().is_some(),
            updates: s.updates.clone(),
            release: s.release.clone(),
            snapshots: s.snapshots.clone(),
            question: s.question.clone(),
            text_size: s.text_size,
            demo: s.demo.clone(),
            finished: s.finished.clone(),
        }
    }

    fn apply(&mut self) {
        for act in std::mem::take(&mut self.acts) {
            match act {
                Act::Select(i) => self.session.select(i),
                Act::Refresh(i) => self.session.send(Cmd::Refresh(i)),
                Act::Propose(action, raw) => self.session.send(Cmd::Propose { action, raw }),
                Act::Form(f) => self.form = Some(f),
                Act::Confirm(id) => self.session.send(Cmd::Confirm(id)),
                Act::Cancel(id) => self.session.send(Cmd::Cancel(id)),
                Act::Retry(id) => self.session.send(Cmd::Retry(id)),
                Act::Submit(text) => self.session.send(Cmd::Submit(text)),
                Act::CheckUpdates => self.session.send(Cmd::CheckUpdates),
                Act::Answer(id, value) => self.session.send(Cmd::Answer { id, value }),
                Act::TextSize(change) => self.session.send(Cmd::TextSize(change)),
                Act::WhatsNew(target) => self.session.send(Cmd::WhatsNew(target)),
            }
        }
    }
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        let Some((pos, clicks, at)) = self.demo_click else { return };
        ctx.request_repaint_after(Duration::from_millis(50));
        if std::time::Instant::now() < at {
            return;
        }
        // One click per frame, so egui sees a double-click as one.
        self.demo_click = (clicks > 1).then(|| (pos, clicks - 1, at));
        let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        raw_input.events.extend([egui::Event::PointerMoved(pos), button(true), button(false)]);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let t = Tokens::get(&ctx);
        let v = self.view();
        self.text_size(&ctx, &v);
        self.track_reading(&v);
        if v.busy.is_some() {
            ctx.request_repaint_after(Duration::from_millis(80));
        }
        if let Some(close) = self.compact {
            self.compact_ui(ui, &v, close);
            return;
        }

        egui::Panel::top("header").frame(Frame::new().fill(t.bg)).exact_size(theme::HEADER_H).resizable(false).show(ui, |ui| self.header(ui, &v));
        if let Some(demo) = &v.demo {
            egui::Panel::top("demo")
                .frame(Frame::new().fill(t.invert_bg).inner_margin(Margin::symmetric(22, 0)))
                .exact_size(DEMO_BAR_H)
                .resizable(false)
                .show(ui, |ui| self.demo_bar(ui, demo));
        }
        egui::Panel::bottom("footer")
            .frame(Frame::new().fill(t.bg).inner_margin(Margin::symmetric(20, 0)))
            .exact_size(theme::FOOTER_H)
            .resizable(false)
            .show(ui, |ui| footer(ui, &v));
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::B)) {
            self.sidebar_collapsed = !self.sidebar_collapsed;
        }
        let sidebar_w = if self.sidebar_collapsed { SIDEBAR_RAIL_W } else { SIDEBAR_W };
        egui::Panel::left("modules")
            .frame(Frame::new().fill(t.bg))
            .exact_size(sidebar_w)
            .resizable(false)
            .show(ui, |ui| self.sidebar(ui, &v, sidebar_w));
        // The module page keeps room to work in, also with big text: the
        // conversation gets narrower first.
        let widest = (ctx.content_rect().width() - sidebar_w - MIN_PAGE_W).clamp(300.0, 760.0);
        // The demo shows the conversation as wide as it goes, for an
        // audience; a panel of its own, so the usual width comes back after.
        if v.demo.as_ref().is_some_and(|d| d.step.is_some()) || self.reading.is_some() {
            egui::Panel::right("conversation-wide")
                .frame(Frame::new().fill(t.bg))
                .exact_size(widest)
                .resizable(false)
                .show(ui, |ui| self.conversation(ui, &v));
        } else {
            egui::Panel::right("conversation")
                .frame(Frame::new().fill(t.bg))
                .default_size(470.0_f32.min(widest))
                .size_range(300.0_f32.min(widest)..=widest)
                .resizable(true)
                .show(ui, |ui| self.conversation(ui, &v));
        }
        egui::CentralPanel::default()
            .frame(Frame::new().fill(t.bg).inner_margin(Margin { left: 28, right: 28, top: 22, bottom: 0 }))
            .show(ui, |ui| self.module_page(ui, &v));

        self.form_dialog(&ctx);
        self.detail_dialog(&ctx);
        self.booleans_dialog(&ctx);
        if let Some(q) = &v.question {
            self.question_dialog(&ctx, q);
        }
        widgets::window_edges(&ctx);
        self.apply();
        self.screenshot(&ctx);
    }
}

// ---- compact window (--compact) ------------------------------------------------------------------

impl App {
    /// Only the conversation, under a small header: the window yaist-applet
    /// opens from the panel.
    fn compact_ui(&mut self, ui: &mut Ui, v: &View, close: &AtomicBool) {
        let ctx = ui.ctx().clone();
        let t = Tokens::get(&ctx);
        // The icon was clicked again: close, but not in the middle of a
        // change, or with one waiting for an answer; come forward instead.
        if close.swap(false, Ordering::Relaxed) {
            if v.busy.is_none() && !v.pending && v.question.is_none() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(egui::UserAttentionType::Informational));
            }
        }
        egui::Panel::top("header")
            .frame(Frame::new().fill(t.bg))
            .exact_size(COMPACT_HEADER_H)
            .resizable(false)
            .show(ui, |ui| self.compact_header(ui, v));
        egui::CentralPanel::default().frame(Frame::new().fill(t.bg)).show(ui, |ui| self.conversation(ui, v));
        self.form_dialog(&ctx);
        if let Some(q) = &v.question {
            self.question_dialog(&ctx, q);
        }
        widgets::window_edges(&ctx);
        self.apply();
        self.screenshot(&ctx);
    }

    fn compact_header(&mut self, ui: &mut Ui, v: &View) {
        let t = Tokens::get(ui.ctx());
        widgets::title_bar_drag(ui);
        let r = ui.max_rect();
        ui.painter().hline(r.x_range(), r.bottom() - 0.5, t.hairline());
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(16.0);
            // No model badge: Open YAiST leaves no room for it. The model's
            // state shows on hover instead, and in the whole window.
            let model = match &v.llm {
                LlmStatus::Ready { name, cpu: true } => format!("Model: {name} (CPU mode, slower)"),
                LlmStatus::Ready { name, .. } => format!("Model: {name}"),
                LlmStatus::Checking => "Model: checking".to_owned(),
                LlmStatus::Offline => "Model: offline".to_owned(),
            };
            ui.add(egui::Image::from_bytes("bytes://yaist-icon.svg", APP_ICON).fit_to_exact_size(vec2(26.0, 26.0))).on_hover_text(&model);
            ui.add_space(12.0);
            ui.label(RichText::new("Ask YAiST").size(15.0).family(theme::semibold()).color(t.ink_strong)).on_hover_text(&model);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // Close only: Maximize would make it the whole of YAiST
                // without the modules; that's what Open YAiST is for.
                widgets::close_button(ui, COMPACT_HEADER_H);
                ui.add_space(10.0);
                if widgets::button_sized(ui, "Open YAiST", Kind::Secondary, 0.0, 26.0).on_hover_text("The whole of YAiST, with its modules").clicked()
                {
                    open_full_window();
                }
            });
        });
    }
}

const COMPACT_HEADER_H: f32 = 44.0;

/// Starts the whole of YAiST: this program without `--compact`.
fn open_full_window() {
    let exe = std::env::current_exe().unwrap_or_else(|_| "yaist-gui".into());
    if let Err(e) = std::process::Command::new(&exe).spawn() {
        eprintln!("yaist-gui: can't start {}: {e}", exe.display());
    }
}

// ---- header and footer ---------------------------------------------------------------------------

impl App {
    fn header(&mut self, ui: &mut Ui, v: &View) {
        let t = Tokens::get(ui.ctx());
        widgets::title_bar_drag(ui);
        let r = ui.max_rect();
        ui.painter().hline(r.x_range(), r.bottom() - 0.5, t.hairline());
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            // The icon carries the name, so no text label beside it.
            ui.add_space(22.0);
            ui.add(egui::Image::from_bytes("bytes://yaist-icon.svg", APP_ICON).fit_to_exact_size(vec2(35.0, 35.0))).on_hover_text(yaist_ui::NAME);
            ui.add_space(24.0);
            widgets::rule(ui, theme::HEADER_H);
            ui.add_space(18.0);
            widgets::tag(ui, "System", t.invert_bg, t.invert_fg);
            ui.add_space(12.0);
            match welcome::distribution_logo(welcome::LOGO_INLINE) {
                Some(uri) => {
                    ui.add(egui::Image::new(uri).max_height(20.0).tint(t.ink_strong)).on_hover_text(&v.distro);
                    ui.add_space(8.0);
                    widgets::hud(ui, &v.distro_info.version, t.muted);
                }
                None => {
                    widgets::hud(ui, &v.distro, t.muted);
                }
            }
            ui.add_space(16.0);
            self.update_badge(ui, v);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                widgets::window_buttons(ui, theme::HEADER_H);
                let dark = ui.ctx().theme() == egui::Theme::Dark;
                if widgets::theme_toggle(ui, dark, theme::HEADER_H).clicked() {
                    ui.ctx().set_theme(if dark { egui::ThemePreference::Light } else { egui::ThemePreference::Dark });
                }
                if let Some(size) = v.text_size {
                    widgets::rule(ui, theme::HEADER_H);
                    if let Some(change) = widgets::text_size_controls(ui, size, theme::HEADER_H) {
                        self.acts.push(Act::TextSize(change));
                    }
                }
                widgets::rule(ui, theme::HEADER_H);
                // With big text the left side takes the room; these go first.
                if ui.available_width() < 260.0 {
                    return;
                }
                ui.add_space(16.0);
                match &v.llm {
                    LlmStatus::Ready { name, cpu } => {
                        widgets::badge(ui, &format!("model · {name}"), t.good);
                        if *cpu {
                            ui.add_space(6.0);
                            widgets::badge(ui, CPU_MODE_BADGE, t.warn).on_hover_text(CPU_MODE_TIP);
                        }
                    }
                    LlmStatus::Checking => {
                        widgets::badge(ui, "model · checking", t.muted);
                    }
                    LlmStatus::Offline => {
                        widgets::badge(ui, "model · offline", t.warn);
                    }
                }
                if ui.available_width() > 100.0 {
                    ui.add_space(10.0);
                    widgets::hud(ui, "local ai", t.faint);
                }
            });
        });
    }
}

/// The demo bar's height, under the header.
const DEMO_BAR_H: f32 = 44.0;

impl App {
    /// While `/demo` is on: that nothing changes, where the demo is, and
    /// Back / Next / Exit.
    fn demo_bar(&mut self, ui: &mut Ui, demo: &DemoBar) {
        let t = Tokens::get(ui.ctx());
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            widgets::tag(ui, "Demo", t.brand, t.invert_fg);
            let note = if demo.live { "Changes run in this container" } else { "Nothing changes on this computer" };
            widgets::hud(ui, note, t.invert_fg);
            let title = match demo.step {
                Some((i, n)) => format!("{} / {} · {}", i + 1, n, demo.title),
                None => demo.title.clone(),
            };
            ui.label(RichText::new(title).size(14.0).strong().color(t.invert_fg));
            match (demo.ends_at, demo.step) {
                (Some(at), _) => {
                    widgets::hud(ui, &yaist_ui::demo::time_left(at), t.invert_fg);
                    ui.ctx().request_repaint_after(Duration::from_secs(1));
                }
                (None, Some(_)) if !demo.playing => {
                    widgets::hud(ui, "paused", t.invert_fg);
                }
                _ => {}
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::badge_button(ui, "Exit demo", None).clicked() {
                    self.acts.push(Act::Submit("/demo exit".into()));
                }
                if let Some((i, n)) = demo.step {
                    if i + 1 < n && widgets::badge_button(ui, "Next ›", None).clicked() {
                        self.acts.push(Act::Submit("/demo next".into()));
                    }
                    let (label, cmd) = if demo.playing { ("Pause", "/demo pause") } else { ("Play", "/demo play") };
                    if widgets::badge_button(ui, label, Some(t.brand)).clicked() {
                        self.acts.push(Act::Submit(cmd.into()));
                    }
                    if i > 0 && widgets::badge_button(ui, "‹ Back", None).clicked() {
                        self.acts.push(Act::Submit("/demo back".into()));
                    }
                }
            });
        });
    }
}

fn footer(ui: &mut Ui, v: &View) {
    let t = Tokens::get(ui.ctx());
    let r = ui.max_rect();
    ui.painter().hline(r.x_range(), r.top() + 0.5, t.hairline());
    ui.horizontal_centered(|ui| {
        widgets::hud(ui, "YAiST 0.1 · prototype · changes ask polkit", t.faint);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            widgets::hud(ui, &format!("llm · {}", v.llm_url.trim_start_matches("http://")), t.faint);
        });
    });
}

/// The YAiST wordmark, with the AI in Geeko green.
fn wordmark(ui: &mut Ui, size: f32) {
    let t = Tokens::get(ui.ctx());
    let mut job = egui::text::LayoutJob::default();
    for (text, accent) in yaist_ui::WORDMARK {
        let color = if accent { t.brand } else { t.ink_strong };
        job.append(text, 0.0, egui::TextFormat { font_id: FontId::new(size, theme::display()), color, ..Default::default() });
    }
    ui.label(job);
}

// ---- sidebar -------------------------------------------------------------------------------------

impl App {
    fn sidebar(&mut self, ui: &mut Ui, v: &View, sidebar_w: f32) {
        let t = Tokens::get(ui.ctx());
        let full = ui.max_rect();
        ui.painter().vline(full.right() - 0.5, full.y_range(), t.hairline());
        let width = sidebar_w - 1.0;
        if self.sidebar_collapsed {
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.add_space(((width - 28.0) / 2.0).max(0.0));
                if sidebar_toggle(ui, true).clicked() {
                    self.sidebar_collapsed = false;
                }
            });
            ui.add_space(12.0);
        } else {
            ui.add_space(22.0);
            ui.horizontal(|ui| {
                ui.add_space(22.0);
                widgets::eyebrow(ui, &format!("{:02}", v.modules.len()), "Modules");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(14.0);
                    if sidebar_toggle(ui, false).clicked() {
                        self.sidebar_collapsed = true;
                    }
                });
            });
            ui.add_space(14.0);
        }
        let top = ui.cursor().top();
        ui.painter().hline(full.left()..=full.left() + width, top, t.hairline());
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| self.module_list(ui, v, width));
    }

    fn module_list(&mut self, ui: &mut Ui, v: &View, width: f32) {
        let t = Tokens::get(ui.ctx());
        ui.spacing_mut().item_spacing.y = 0.0;
        let row_h = if self.sidebar_collapsed { 46.0 } else { 58.0 };
        for (i, m) in v.modules.iter().enumerate() {
            let (rect, resp) = ui.allocate_exact_size(vec2(width, row_h), egui::Sense::click());
            let selected = i == v.selected;
            let p = ui.painter();
            if selected || resp.hovered() {
                p.rect_filled(rect, CornerRadius::ZERO, t.sunken);
            }
            if selected {
                p.rect_filled(egui::Rect::from_min_size(rect.min, vec2(3.0, rect.height())), CornerRadius::ZERO, t.module(i));
            }
            p.hline(rect.x_range(), rect.bottom() - 0.5, t.hairline());
            let galley = widgets::caps(ui, &format!("{:02}", i), theme::HUD_SIZE, theme::mono_bold(), theme::HUD_SPACING, t.invert_fg);
            let tag_size = galley.size() + vec2(14.0, 8.0);
            if self.sidebar_collapsed {
                let tag = egui::Rect::from_center_size(rect.center(), tag_size);
                p.rect_filled(tag, CornerRadius::ZERO, t.module(i));
                p.galley_with_override_text_color(tag.center() - galley.size() / 2.0, galley, t.invert_fg);
                let resp = resp.on_hover_text(format!("{} — {}", m.spec.title, m.spec.tagline)).on_hover_cursor(egui::CursorIcon::PointingHand);
                if resp.clicked() {
                    self.acts.push(Act::Select(i));
                }
            } else {
                let tag = egui::Rect::from_min_size(rect.min + vec2(22.0, 10.0), tag_size);
                p.rect_filled(tag, CornerRadius::ZERO, t.module(i));
                p.galley_with_override_text_color(tag.center() - galley.size() / 2.0, galley, t.invert_fg);
                p.text(
                    egui::pos2(tag.right() + 12.0, tag.center().y),
                    egui::Align2::LEFT_CENTER,
                    m.spec.title,
                    FontId::new(15.0, theme::semibold()),
                    if selected { t.ink_strong } else { t.ink },
                );
                p.text(
                    egui::pos2(rect.left() + 22.0, rect.top() + 42.0),
                    egui::Align2::LEFT_CENTER,
                    m.spec.tagline,
                    FontId::new(12.0, egui::FontFamily::Proportional),
                    t.muted,
                );
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    self.acts.push(Act::Select(i));
                }
            }
        }
    }
}

/// Square chevron button that collapses or expands the modules sidebar.
fn sidebar_toggle(ui: &mut Ui, collapsed: bool) -> egui::Response {
    let t = Tokens::get(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(vec2(28.0, 28.0), egui::Sense::click());
    let hovered = resp.hovered();
    let (fill, stroke, ink) = if hovered { (t.invert_bg, Stroke::NONE, t.invert_fg) } else { (t.sunken, t.hairline(), t.muted) };
    let p = ui.painter();
    p.rect(rect, CornerRadius::ZERO, fill, stroke, egui::StrokeKind::Inside);
    let c = rect.center();
    let dir = if collapsed { 1.0 } else { -1.0 };
    let tip = c + vec2(2.5 * dir, 0.0);
    let top = c + vec2(-2.5 * dir, -4.5);
    let bot = c + vec2(-2.5 * dir, 4.5);
    let s = Stroke::new(1.5, ink);
    p.line_segment([top, tip], s);
    p.line_segment([tip, bot], s);
    resp.on_hover_text(if collapsed { "Expand sidebar (Ctrl+B)" } else { "Collapse sidebar (Ctrl+B)" })
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

// ---- module page ---------------------------------------------------------------------------------

impl App {
    fn module_page(&mut self, ui: &mut Ui, v: &View) {
        let m = &v.modules[v.selected];
        if m.spec.id == "welcome" {
            return self.welcome_page(ui, v);
        }
        if m.spec.id == "community" {
            return self.community_page(ui, v);
        }
        if m.spec.id == "upgrade" {
            return self.upgrade_page(ui, v);
        }
        // The whole page scrolls, the table's rows too: a table scrolling on
        // its own got only the height left under the buttons and banners,
        // which on a small screen or with big text is none.
        egui::ScrollArea::vertical().id_salt(("module-page", m.spec.id)).auto_shrink(false).show(ui, |ui| self.module_body(ui, v));
    }

    fn module_body(&mut self, ui: &mut Ui, v: &View) {
        let t = Tokens::get(ui.ctx());
        let i = v.selected;
        let m = &v.modules[i];
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            widgets::tag(ui, &format!("{:02}", i), t.module(i), t.invert_fg);
            widgets::eyebrow(ui, "module", m.spec.title);
            if let Panel::Ready(out) = &m.panel {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    widgets::hud(ui, &format!("{} items", yaist_ui::output_rows(out)), t.faint);
                });
            }
        });
        ui.add_space(12.0);
        ui.label(RichText::new(m.spec.title).font(FontId::new(32.0, theme::display())).color(t.ink_strong));
        ui.label(RichText::new(m.spec.tagline).size(14.0).color(t.muted));
        ui.add_space(16.0);

        // Snapshots lead with whether they are on at all; while they aren't,
        // turning them on is all the panel offers.
        let snapshots = m.spec.id == "snapshots";
        if snapshots {
            self.snapshot_switch(ui, &v.snapshots);
            ui.add_space(18.0);
            if !v.snapshots.can_roll_back() {
                return;
            }
        }
        // SELinux leads with its switch too (and Set up SELinux while it
        // isn't); the state is read from the system, cheaply, each frame.
        let selinux = m.spec.id == "selinux";
        if selinux {
            if yaist_ui::security_framework() == yaist_ui::SecurityFramework::AppArmor {
                // AppArmor runs: its card, and SELinux's buttons greyed below.
                self.apparmor_card(ui);
                ui.add_space(18.0);
            } else {
                let state = yaist_ui::selinux_state();
                self.selinux_switch(ui, &state);
                ui.add_space(18.0);
                // Not running: the switch says it all, and labels, ports and
                // denials have nothing to work on yet.
                if !matches!(state, yaist_ui::SelinuxState::Enforcing | yaist_ui::SelinuxState::Permissive { .. }) {
                    return;
                }
            }
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            // The switches above do that.
            let in_card = |id: &str| selinux && (id == yaist_ui::SELINUX_SET_UP.id || id == yaist_ui::USE_APPARMOR.id);
            let actions = m.actions.iter().filter(|a| !(snapshots && a.id == SET_UP_ACTION) && !in_card(a.id));
            // SELinux's while AppArmor runs, and the other way round: greyed,
            // saying why, after the usable ones; the first usable one leads.
            let unavailable = |id: &str| if selinux { yaist_ui::security_unavailable(id) } else { None };
            let mut actions: Vec<_> = actions.collect();
            actions.sort_by_key(|a| unavailable(a.id).is_some());
            for (k, a) in actions.into_iter().enumerate() {
                let kind = if k == 0 { Kind::Primary } else { Kind::Secondary };
                let booleans = selinux && a.id == "selinux.booleans";
                let label = if booleans { "Booleans…" } else { a.title };
                if let Some(why) = unavailable(a.id) {
                    widgets::button_unavailable(ui, label).on_hover_text(why);
                    continue;
                }
                let resp = widgets::button(ui, label, kind, 0.0).on_hover_text(a.description);
                if resp.clicked() && booleans {
                    // A dialog of their own: hundreds of switches few people need.
                    self.booleans = Some(String::new());
                } else if resp.clicked() {
                    if a.params.is_empty() {
                        self.acts.push(Act::Propose(a.id, Map::new()));
                    } else {
                        self.acts.push(Act::Form(Form::new(*a, &Map::new())));
                    }
                }
            }
            if widgets::button(ui, "Refresh", Kind::Secondary, 0.0).on_hover_text("Reload this panel").clicked() {
                self.acts.push(Act::Refresh(i));
            }
        });
        ui.add_space(18.0);
        if m.spec.id == "packages" {
            self.update_banner(ui, v, false);
            ui.add_space(18.0);
        }

        match &m.panel {
            Panel::Loading => {
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().size(14.0).color(t.muted));
                    widgets::hud(ui, "loading", t.muted);
                });
            }
            Panel::Locked => {
                ui.label(RichText::new("Reading this needs the administrator password, so it isn't loaded on every visit.").color(t.muted));
                if let Some(why) = yaist_ui::locked_reason(m.spec.id) {
                    ui.label(RichText::new(why).color(t.muted));
                }
                ui.add_space(8.0);
                if widgets::button(ui, &format!("Show {}", m.spec.title), Kind::Primary, 0.0).on_hover_text("Asks for your password").clicked() {
                    self.acts.push(Act::Refresh(v.selected));
                }
            }
            Panel::Failed(e) => {
                Frame::new().stroke(Stroke::new(1.0, t.bad)).inner_margin(Margin::symmetric(14, 12)).show(ui, |ui| {
                    ui.label(RichText::new(e).color(t.bad));
                });
            }
            // The updates list: under the banner's "Install all", a way to
            // pick; with nothing to update, the banner says it all.
            Panel::Ready(Output::Table(table)) if m.spec.id == "packages" => {
                if !table.rows.is_empty() {
                    // Patches on Leap; rolling releases have none, there the
                    // packages show what the update brings.
                    // Every update, RPM and Flatpak: on Leap patches to pick
                    // from, on rolling releases what the update brings.
                    let (title, detail) = if !v.distro_info.rolling {
                        (
                            "Or update one at a time",
                            "Each patch fixes one issue, with just the package updates it needs; security fixes first. Packages from other repositories and Flatpak apps follow.",
                        )
                    } else {
                        (
                            "What the update brings",
                            "A rolling release updates as a whole, to the next snapshot: install all updates rather than single packages. Flatpak apps are listed too.",
                        )
                    };
                    ui.label(RichText::new(title).family(theme::semibold()).size(15.0).color(t.ink_strong));
                    ui.label(RichText::new(detail).size(13.0).color(t.muted));
                    ui.add_space(8.0);
                    self.table(ui, m, table);
                }
            }
            Panel::Ready(Output::Table(table)) => self.table(ui, m, table),
            Panel::Ready(Output::Facts(facts)) => facts_grid(ui, facts, 16.0),
            Panel::Ready(Output::Text(s) | Output::Done(s)) => linked_text(ui, s, 14.0, t.ink),
        }
    }

    fn table(&mut self, ui: &mut Ui, m: &ModuleView, table: &Table) {
        let t = Tokens::get(ui.ctx());
        let full_w = ui.available_width();
        let row_actions = row_actions_for(&m.row_actions, table);
        // A lone row action that only reads (Read theme): the row is the
        // button, and the table keeps the room a button column would take.
        let click = yaist_ui::row_click_action(&row_actions, table);
        let row_actions = if click.is_some() { Vec::new() } else { row_actions };
        // In a narrow table only the first row action stays a button, the
        // rest go into the ··· menu, so the columns keep their room; in a
        // very narrow one all of them.
        let room_for = if full_w < 420.0 {
            0
        } else if full_w < 760.0 {
            1
        } else {
            2
        };
        let visible_actions = row_actions.len().min(room_for);
        let menu = row_actions.len() > visible_actions;
        let actions_w = if row_actions.is_empty() { 0.0 } else { visible_actions as f32 * 90.0 + if menu { 40.0 } else { 0.0 } + 8.0 };
        let cols_w = full_w - actions_w - 28.0;
        let longest = |c: usize| table.rows.iter().take(300).map(|r| r[c].chars().count()).max().unwrap_or(0).max(table.columns[c].title.len());
        let is_badge = |c: usize| yaist_ui::is_status_column(table.columns[c].key);
        let badge_w = |c: usize| longest(c) as f32 * 7.6 + 26.0;
        // A column is readable at about two dozen characters; when not all
        // of them fit, only the essential ones are shown (unless asked).
        let readable = |c: usize| if is_badge(c) { badge_w(c) } else { longest(c).clamp(6, 24) as f32 * 7.6 + 16.0 };
        // Columns for row actions only (`_offers`) are never drawn.
        let visible: Vec<usize> = (0..table.columns.len()).filter(|&c| !table.is_hidden(c)).collect();
        let fits = visible.iter().map(|&c| readable(c)).sum::<f32>() <= cols_w;
        let all = self.all_columns.contains(m.spec.id);
        let shown: Vec<usize> = visible.iter().copied().filter(|&c| fits || all || table.is_essential(c)).collect();
        let hidden = visible.len() - shown.len();
        // Badges get room for their longest label, the first column for its
        // content (it names the row); the rest share what is left by length.
        let first = shown[0];
        let badges: f32 = shown.iter().skip(1).filter(|&&c| is_badge(c)).map(|&c| badge_w(c)).sum();
        let flexible = shown.iter().skip(1).any(|&c| !is_badge(c));
        // Up to its content; with no other text column, all the room there is.
        let room = if flexible { cols_w * 0.45 } else { cols_w - badges };
        let first_w = if is_badge(first) { badge_w(first) } else { (longest(first).clamp(6, 40) as f32 * 7.6 + 16.0).min(room.max(120.0)) };
        let fixed: f32 = first_w + badges;
        let weight = |c: usize| longest(c).clamp(4, 40) as f32 + 1.0;
        let total: f32 = shown.iter().skip(1).filter(|&&c| !is_badge(c)).map(|&c| weight(c)).sum::<f32>().max(1.0);
        let widths: Vec<f32> = shown
            .iter()
            .map(|&c| {
                if c == first {
                    first_w
                } else if is_badge(c) {
                    badge_w(c)
                } else {
                    (cols_w - fixed).max(80.0) * weight(c) / total
                }
            })
            .collect();

        if hidden > 0 || (all && !fits) {
            let label = if hidden > 0 { format!("+ {hidden} columns") } else { "fewer columns".into() };
            ui.allocate_ui_with_layout(vec2(full_w, 22.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let toggle = ui.add(egui::Button::new(RichText::new(label).size(12.0).color(t.accent)).frame(false));
                if toggle.on_hover_text("Double-click a row to see all of its fields").clicked() {
                    if all {
                        self.all_columns.remove(m.spec.id);
                    } else {
                        self.all_columns.insert(m.spec.id);
                    }
                }
            });
        }
        let (head, _) = ui.allocate_exact_size(vec2(full_w, 34.0), egui::Sense::hover());
        let p = ui.painter();
        p.hline(head.x_range(), head.top() + 0.5, Stroke::new(1.0, t.line_strong));
        p.hline(head.x_range(), head.bottom() - 0.5, t.hairline());
        let mut x = head.left() + 14.0;
        for (&c, w) in shown.iter().zip(&widths) {
            let g = widgets::caps(ui, table.columns[c].title, theme::HUD_SIZE, theme::mono(), theme::HUD_SPACING, t.faint);
            ui.painter().galley(egui::pos2(x, head.center().y - g.size().y / 2.0), g, t.faint);
            x += w;
        }
        if table.rows.is_empty() {
            ui.add_space(18.0);
            widgets::hud(ui, "  nothing here", t.faint);
            return;
        }
        // The rows scroll with the page; only the ones in view are drawn.
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for row in &table.rows {
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), egui::Sense::click());
                if !ui.is_rect_visible(rect) {
                    continue;
                }
                if resp.contains_pointer() {
                    ui.painter().rect_filled(rect, CornerRadius::ZERO, t.sunken);
                }
                if let Some(a) = &click {
                    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                    let what = if yaist_ui::is_reading(a.id) { "opens in the conversation" } else { "shows the result in the conversation" };
                    if resp.on_hover_text(format!("{}: {what}", a.title)).clicked() {
                        self.row_action(a, table, row);
                    }
                } else if resp.double_clicked() {
                    let one = Table { columns: table.columns.clone(), rows: vec![row.clone()], essential: Vec::new() };
                    let actions = row_actions.iter().filter(|a| yaist_ui::row_action_fits(a, table, row)).copied().collect();
                    self.detail = Some(Detail { table: one, actions });
                }
                ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, t.hairline());
                let mut x = rect.left() + 14.0;
                for (&c, w) in shown.iter().zip(&widths) {
                    let value = &row[c];
                    let cell = egui::Rect::from_min_size(egui::pos2(x, rect.top()), vec2((w - 10.0).max(10.0), ROW_H));
                    x += w;
                    let mut cu = ui.new_child(egui::UiBuilder::new().max_rect(cell).layout(egui::Layout::left_to_right(egui::Align::Center)));
                    cu.set_clip_rect(cell.intersect(ui.clip_rect()));
                    if is_badge(c) && !value.is_empty() {
                        widgets::badge(&mut cu, value, t.tone(tone_of(value)));
                    } else {
                        let text =
                            if c == 0 { RichText::new(value).family(theme::medium()).color(t.ink_strong) } else { RichText::new(value).color(t.ink) };
                        cu.add(egui::Label::new(text).truncate().selectable(false));
                    }
                }
                if !row_actions.is_empty() {
                    let area = egui::Rect::from_min_max(egui::pos2(rect.right() - actions_w, rect.top()), rect.max - vec2(8.0, 0.0));
                    let mut au = ui.new_child(egui::UiBuilder::new().max_rect(area).layout(egui::Layout::right_to_left(egui::Align::Center)));
                    au.spacing_mut().item_spacing.x = 6.0;
                    // Only the actions this row has the values for (an update
                    // list mixes patches, packages and Flatpak apps).
                    let fit: Vec<&yaist_core::ActionSpec> = row_actions.iter().filter(|a| yaist_ui::row_action_fits(a, table, row)).collect();
                    let shown = visible_actions.min(fit.len());
                    if fit.len() > shown {
                        au.menu_button(RichText::new("···").color(t.muted), |ui| {
                            for a in &fit[shown..] {
                                if ui.button(a.title).clicked() {
                                    self.row_action(a, table, row);
                                    ui.close();
                                }
                            }
                        });
                    }
                    for a in fit[..shown].iter().rev() {
                        if widgets::button_sized(&mut au, a.title, Kind::Secondary, 84.0, 26.0).on_hover_text(a.description).clicked() {
                            self.row_action(a, table, row);
                        }
                    }
                }
            }
        });
    }

    /// One row with all its fields, for narrow windows and long values.
    fn detail_dialog(&mut self, ctx: &egui::Context) {
        let Some(d) = &self.detail else { return };
        let t = Tokens::get(ctx);
        let row = d.table.rows[0].clone();
        let modal = egui::Modal::new(egui::Id::unique("detail"))
            .frame(Frame::new().fill(t.bg).stroke(Stroke::new(1.0, t.line_strong)).shadow(theme::shadow(&t)).inner_margin(theme::PAD as i8));
        let mut chosen = None;
        let mut close = false;
        let resp = modal.show(ctx, |ui| {
            ui.set_width(520.0);
            ui.label(RichText::new(&row[0]).font(FontId::new(22.0, theme::display())).color(t.ink_strong));
            ui.add_space(12.0);
            egui::Grid::new("detail-fields").num_columns(2).spacing(vec2(18.0, 8.0)).show(ui, |ui| {
                for (col, value) in d.table.columns.iter().zip(&row).filter(|(c, _)| !c.key.starts_with('_')) {
                    widgets::hud(ui, col.title, t.faint);
                    if yaist_ui::is_status_column(col.key) && !value.is_empty() {
                        widgets::badge(ui, value, t.tone(tone_of(value)));
                    } else {
                        ui.add(egui::Label::new(RichText::new(if value.is_empty() { "–" } else { value }).color(t.ink)).wrap());
                    }
                    ui.end_row();
                }
            });
            ui.add_space(16.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                for a in &d.actions {
                    if widgets::button(ui, a.title, Kind::Secondary, 0.0).on_hover_text(a.description).clicked() {
                        chosen = Some(*a);
                    }
                }
                if widgets::button(ui, "Close", Kind::Primary, 0.0).clicked() {
                    close = true;
                }
            });
        });
        if let Some(a) = chosen {
            let table = d.table.clone();
            self.detail = None;
            self.row_action(&a, &table, &row);
        } else if close || resp.should_close() {
            self.detail = None;
        }
    }

    /// The start screen: greeting, starting points, questions to try, the
    /// system at a glance and community links.
    fn welcome_page(&mut self, ui: &mut Ui, v: &View) {
        let t = Tokens::get(ui.ctx());
        let d = &v.distro_info;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            // Artwork and text centred against each other, so neither leaves a gap.
            // A fixed-height row: centring inside the scroll area would use its
            // whole height.
            let art = welcome::welcome_art();
            let art_has_brand = art.as_ref().is_some_and(|(_, brand, _)| *brand);
            let hero_h = if art_has_brand { 180.0 } else { 220.0 };
            // A narrow page (big text, small window) leaves the artwork out
            // rather than squeezing the title.
            let with_art = ui.available_width() >= 560.0;
            ui.allocate_ui_with_layout(vec2(ui.available_width(), hero_h), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                match &art {
                    _ if !with_art => {}
                    Some((uri, _, credit)) => {
                        ui.vertical(|ui| {
                            let size = if credit.is_some() { vec2(240.0, 164.0) } else { vec2(240.0, 180.0) };
                            let img = ui.add(egui::Image::new(uri.clone()).fit_to_exact_size(size).maintain_aspect_ratio(true));
                            if let Some(credit) = credit {
                                img.on_hover_text(*credit);
                                ui.label(RichText::new(*credit).size(11.0).italics().color(t.faint));
                            }
                        });
                    }
                    None => {
                        let (rect, _) = ui.allocate_exact_size(vec2(240.0, 170.0), egui::Sense::hover());
                        crate::art::chameleon(ui.painter(), rect, &t);
                    }
                }
                if with_art {
                    ui.add_space(28.0);
                }
                ui.vertical(|ui| {
                    widgets::hud(ui, "Welcome to", t.muted);
                    ui.add_space(4.0);
                    // The openSUSE artwork carries the brand, so the title shows
                    // the release; with the drawn chameleon it shows both.
                    let name = if d.pretty.is_empty() { "openSUSE".to_owned() } else { d.pretty.clone() };
                    let (brand, release) = match name.split_once(' ') {
                        Some((b, r)) => (b.to_owned(), r.to_owned()),
                        None => (String::new(), name.clone()),
                    };
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        if let Some(uri) = welcome::distribution_logo(welcome::LOGO_SQUARE) {
                            ui.add(egui::Image::new(uri).fit_to_exact_size(vec2(40.0, 40.0))).on_hover_text(&v.distro);
                        }
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            let font = FontId::new(38.0, theme::display());
                            if !art_has_brand && !brand.is_empty() {
                                ui.label(RichText::new(&brand).font(font.clone()).color(t.accent));
                            }
                            ui.label(RichText::new(&release).font(font).color(t.ink_strong));
                        });
                    });
                    ui.add_space(8.0);
                    let (mode, explanation) = welcome::mode(d);
                    let support = welcome::support(d, yaist_core::date::today());
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        widgets::tag(ui, mode, t.invert_bg, t.invert_fg).on_hover_text(explanation);
                        match (&support, support.label()) {
                            (welcome::Support::EndOfLife { .. }, Some(label)) => {
                                let resp = widgets::tag(ui, label, t.bad, t.invert_fg).interact(egui::Sense::click());
                                if resp.on_hover_text("See upgrade options").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                    if let Some(i) = v.modules.iter().position(|m| m.spec.id == "upgrade") {
                                        self.acts.push(Act::Select(i));
                                    }
                                }
                            }
                            (_, Some(label)) => {
                                widgets::tag(ui, label, t.invert_bg, t.invert_fg);
                            }
                            _ => {}
                        }
                    });
                    ui.add_space(4.0);
                    let sentence = support.sentence();
                    if !sentence.is_empty() {
                        let colour = match support {
                            welcome::Support::EndOfLife { .. } => t.bad,
                            welcome::Support::Until { soon: true, .. } => t.warn,
                            _ => t.ink,
                        };
                        ui.label(RichText::new(sentence).size(13.0).color(colour));
                    }
                });
            });
            ui.add_space(18.0);
            if self.release_banner(ui, v) {
                ui.add_space(12.0);
            }
            self.update_banner(ui, v, true);
            ui.add_space(22.0);

            widgets::eyebrow(ui, "01", "Get started");
            ui.add_space(10.0);
            let items = welcome::start_items(d);
            let cols = if ui.available_width() > 720.0 { 3 } else { 2 };
            let card_w = (ui.available_width() / cols as f32).floor();
            for (row, chunk) in items.chunks(cols).enumerate() {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    for (k, item) in chunk.iter().enumerate() {
                        let n = row * cols + k + 1;
                        let (rect, resp) = ui.allocate_exact_size(vec2(card_w, 132.0), egui::Sense::click());
                        let p = ui.painter();
                        p.rect(rect, CornerRadius::ZERO, if resp.hovered() { t.sunken } else { t.bg }, t.hairline(), egui::StrokeKind::Inside);
                        let mut cu =
                            ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink(16.0)).layout(egui::Layout::top_down(egui::Align::Min)));
                        widgets::tag(&mut cu, &format!("{n:02}"), t.module(n), t.invert_fg);
                        cu.add_space(8.0);
                        cu.label(RichText::new(item.title).family(theme::semibold()).size(16.0).color(t.ink_strong));
                        cu.label(RichText::new(item.text).size(13.0).color(t.muted));
                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            self.start(item.start, v);
                        }
                    }
                });
            }
            ui.add_space(24.0);
        });
    }

    /// Header badge: solid and coloured while updates wait, so it is seen
    /// from every screen; opens Packages.
    fn update_badge(&mut self, ui: &mut Ui, v: &View) {
        let t = Tokens::get(ui.ctx());
        if v.updates.reboot_needed() {
            let resp = widgets::tag(ui, "reboot to apply", t.warn, t.invert_fg).interact(egui::Sense::click());
            if resp.on_hover_text("Installed changes wait for a reboot").clicked() {
                self.acts.push(Act::Propose(yaist_ui::REBOOT_ACTION, Map::new()));
            }
            ui.add_space(8.0);
        }
        let (level, badge, ..) = update_summary(&v.updates, v.distro_info.transactional);
        let resp = match level {
            UpdateLevel::Security => widgets::tag(ui, &badge, t.bad, t.invert_fg),
            UpdateLevel::Available => widgets::tag(ui, &badge, t.warn, t.invert_fg),
            UpdateLevel::UpToDate => widgets::badge(ui, &badge, t.good),
            UpdateLevel::Unknown => widgets::badge(ui, &badge, t.faint),
        };
        let resp = resp.interact(egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Open Packages");
        if resp.clicked() {
            if let Some(i) = v.modules.iter().position(|m| m.spec.id == "packages") {
                self.acts.push(Act::Select(i));
            }
        }
    }

    /// The new-release banner, like the update banner: a newer Leap is out,
    /// with the upgrade one click away (a plan card, confirmed first).
    /// Whether it was drawn.
    fn release_banner(&mut self, ui: &mut Ui, v: &View) -> bool {
        let Some((version, headline, detail)) = yaist_ui::release_notice(v.release.as_ref(), v.distro_info.transactional) else { return false };
        let t = Tokens::get(ui.ctx());
        let frame = Frame::new().fill(t.sunken).stroke(t.hairline()).inner_margin(Margin { left: 20, right: 16, top: 18, bottom: 18 });
        let resp = frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            widgets::hud(ui, "new release", t.good);
            ui.add_space(2.0);
            ui.label(RichText::new(&headline).font(FontId::new(24.0, theme::display())).color(t.ink_strong));
            ui.label(RichText::new(&detail).size(13.0).color(t.muted));
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if widgets::button(ui, &format!("Upgrade to {version}"), Kind::Primary, 180.0).clicked() {
                    self.acts.push(Act::Propose(yaist_ui::MIGRATE_ACTION, yaist_ui::migrate_args(&version)));
                }
                if widgets::button(ui, "What's new", Kind::Secondary, 0.0)
                    .on_hover_text("The release notes' entries for this system, with links")
                    .clicked()
                {
                    self.acts.push(Act::WhatsNew(release_notes::Target::Leap(version.clone())));
                }
            });
        });
        let r = resp.response.rect;
        ui.painter().rect_filled(egui::Rect::from_min_size(r.min, vec2(4.0, r.height())), CornerRadius::ZERO, t.good);
        true
    }

    /// The update banner: large and coloured when updates wait, a quiet line
    /// when the system is up to date.
    fn update_banner(&mut self, ui: &mut Ui, v: &View, with_list_button: bool) {
        let t = Tokens::get(ui.ctx());
        if let Some((headline, detail)) = reboot_notice(&v.updates, v.distro_info.transactional) {
            let frame = Frame::new().fill(t.sunken).stroke(t.hairline()).inner_margin(Margin { left: 20, right: 16, top: 16, bottom: 16 });
            let resp = frame.show(ui, |ui| {
                ui.set_width(ui.available_width());
                widgets::hud(ui, "pending", t.warn);
                ui.label(RichText::new(&headline).font(FontId::new(22.0, theme::display())).color(t.ink_strong));
                ui.label(RichText::new(&detail).size(13.0).color(t.muted));
                ui.add_space(10.0);
                if widgets::button(ui, "Reboot now", Kind::Danger, 140.0).clicked() {
                    self.acts.push(Act::Propose(yaist_ui::REBOOT_ACTION, Map::new()));
                }
            });
            let r = resp.response.rect;
            ui.painter().rect_filled(egui::Rect::from_min_size(r.min, vec2(4.0, r.height())), CornerRadius::ZERO, t.warn);
            ui.add_space(12.0);
        }
        let (level, _, headline, detail) = update_summary(&v.updates, v.distro_info.transactional);
        let colour = match level {
            UpdateLevel::Security => t.bad,
            UpdateLevel::Available => t.warn,
            UpdateLevel::UpToDate => t.good,
            UpdateLevel::Unknown => t.faint,
        };
        let big = matches!(level, UpdateLevel::Available | UpdateLevel::Security);
        let pad = if big { 18 } else { 12 };
        let frame = Frame::new().fill(t.sunken).stroke(t.hairline()).inner_margin(Margin { left: 20, right: 16, top: pad, bottom: pad });
        let resp = frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            if big {
                widgets::hud(ui, if level == UpdateLevel::Security { "security updates" } else { "updates" }, colour);
                ui.add_space(2.0);
                ui.label(RichText::new(&headline).font(FontId::new(24.0, theme::display())).color(t.ink_strong));
                ui.label(RichText::new(&detail).size(13.0).color(t.muted));
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if widgets::button(ui, "Install all updates", Kind::Primary, 180.0).clicked() {
                        self.acts.push(Act::Propose(UPDATE_ACTION, Map::new()));
                    }
                    // Leap's patches can be limited to security fixes.
                    let d = &v.distro_info;
                    if level == UpdateLevel::Security && !d.rolling && !d.transactional {
                        let b = widgets::button(ui, "Security updates only", Kind::Secondary, 0.0);
                        if b.on_hover_text("zypper patch --category security").clicked() {
                            self.acts.push(Act::Propose(yaist_ui::SECURITY_ACTION, Map::new()));
                        }
                    }
                    if with_list_button && widgets::button(ui, "See list", Kind::Secondary, 0.0).clicked() {
                        if let Some(i) = v.modules.iter().position(|m| m.spec.id == "packages") {
                            self.acts.push(Act::Select(i));
                        }
                    }
                });
            } else {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(&headline).family(theme::semibold()).size(15.0).color(t.ink_strong));
                        if !detail.is_empty() {
                            ui.label(RichText::new(&detail).size(13.0).color(t.muted));
                        }
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let can_check = !matches!(v.updates, UpdateStatus::Checking);
                        if can_check && widgets::button_sized(ui, "Check again", Kind::Secondary, 0.0, 28.0).clicked() {
                            self.acts.push(Act::CheckUpdates);
                        }
                    });
                });
            }
        });
        // A coloured rail down the left edge.
        let r = resp.response.rect;
        ui.painter().rect_filled(egui::Rect::from_min_size(r.min, vec2(4.0, r.height())), CornerRadius::ZERO, colour);
    }

    /// Upgrade and migration targets as large tiles, like the Community page.
    fn upgrade_page(&mut self, ui: &mut Ui, v: &View) {
        let t = Tokens::get(ui.ctx());
        let i = v.selected;
        let m = &v.modules[i];
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                widgets::tag(ui, &format!("{i:02}"), t.module(i), t.invert_fg);
                widgets::eyebrow(ui, "module", "Upgrade");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if widgets::button_sized(ui, "Refresh", Kind::Secondary, 0.0, 28.0).clicked() {
                        self.acts.push(Act::Refresh(i));
                    }
                });
            });
            ui.add_space(12.0);
            ui.label(RichText::new("Upgrade or migrate").font(FontId::new(32.0, theme::display())).color(t.ink_strong));
            let way_back = if v.snapshots.can_roll_back() { ", and a snapshot lets you roll back" } else { "" };
            ui.label(
                RichText::new(format!("You run {}. Repositories that may not work on the target are disabled first{way_back}.", v.distro))
                    .size(14.0)
                    .color(t.muted),
            );
            ui.add_space(18.0);
            self.snapshot_warning(ui, &v.snapshots);
            let table = match &m.panel {
                Panel::Ready(Output::Table(table)) => table.clone(),
                Panel::Ready(Output::Text(s)) => {
                    ui.label(RichText::new(s).color(t.ink));
                    return;
                }
                Panel::Failed(e) => {
                    ui.label(RichText::new(e).color(t.bad));
                    return;
                }
                _ => {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().size(14.0).color(t.muted));
                        widgets::hud(ui, "checking what this system can move to", t.muted);
                    });
                    return;
                }
            };
            let cols = if ui.available_width() > 760.0 { 2 } else { 1 };
            let w = (ui.available_width() / cols as f32).floor();
            let cell = |row: &[String], key: &str| table.cell(row, key).unwrap_or("").to_owned();
            for chunk in table.rows.chunks(cols) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    for row in chunk {
                        let (target, title, kind, status) = (cell(row, "target"), cell(row, "title"), cell(row, "kind"), cell(row, "status"));
                        let (description, notes) = (cell(row, "description"), cell(row, "notes"));
                        let available = status != "not available";
                        let colour = match kind.as_str() {
                            "upgrade" => t.module(0),
                            "migrate" => t.module(1),
                            _ => t.module(3),
                        };
                        let frame = Frame::new().fill(t.bg).stroke(t.hairline()).inner_margin(Margin::same(18));
                        let (rect, _) = ui.allocate_exact_size(vec2(w, 230.0), egui::Sense::hover());
                        let mut cu = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::top_down(egui::Align::Min)));
                        frame.show(&mut cu, |ui| {
                            ui.set_width(w - 36.0);
                            ui.set_height(194.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                widgets::tag(ui, &kind, colour, t.invert_fg);
                                widgets::badge(ui, &status, t.tone(tone_of(&status)));
                            });
                            ui.add_space(8.0);
                            ui.label(RichText::new(&title).font(FontId::new(22.0, theme::display())).color(if available {
                                t.ink_strong
                            } else {
                                t.muted
                            }));
                            ui.label(RichText::new(&description).size(13.5).color(t.ink));
                            if !notes.is_empty() {
                                ui.add_space(2.0);
                                ui.add(egui::Label::new(RichText::new(&notes).size(12.0).color(t.faint)).truncate());
                            }
                            ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                                let label = match (kind.as_str(), target.as_str()) {
                                    (_, "dup") => "Upgrade now".to_owned(),
                                    ("upgrade", _) => format!("Upgrade to {}", target.trim_start_matches("leap:")),
                                    ("support", _) => "Register and migrate".to_owned(),
                                    _ => "Migrate".to_owned(),
                                };
                                let kind_btn = if available { Kind::Primary } else { Kind::Secondary };
                                let resp = ui.add_enabled_ui(available, |ui| widgets::button(ui, &label, kind_btn, 180.0)).inner;
                                if resp.on_hover_text(&notes).clicked() {
                                    if target == "sle" {
                                        if let Some(spec) = self.session.registry.get("upgrade.to_sle").copied() {
                                            self.acts.push(Act::Form(Form::new(spec, &Map::new())));
                                        }
                                    } else {
                                        let mut raw = Map::new();
                                        raw.insert("target".into(), Value::String(target.clone()));
                                        self.acts.push(Act::Propose("upgrade.migrate", raw));
                                    }
                                }
                            });
                        });
                    }
                });
            }
        });
    }

    /// Get involved: onboarding into the openSUSE community, as cards with
    /// icons: suggestions for this computer, what's coming up (from
    /// calendar.opensuse.org, the module's overview), then the path from
    /// five-minute steps to building something.
    fn community_page(&mut self, ui: &mut Ui, v: &View) {
        let t = Tokens::get(ui.ctx());
        let i = v.selected;
        let panel = v.modules.get(i).map(|m| m.panel.clone());
        static FOR_YOU: std::sync::OnceLock<Vec<(&'static str, &'static str, String, &'static str)>> = std::sync::OnceLock::new();
        let for_you = FOR_YOU.get_or_init(welcome::for_this_system);
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                widgets::tag(ui, &format!("{i:02}"), t.module(i), t.invert_fg);
                widgets::eyebrow(ui, "module", "Get involved");
            });
            ui.add_space(12.0);
            ui.label(RichText::new("Join the people who make openSUSE").font(FontId::new(32.0, theme::display())).color(t.ink_strong));
            ui.label(
                RichText::new("openSUSE is made in the open, by people like you. Start small, meet people, then build something: here is the path.")
                    .size(14.0)
                    .color(t.muted),
            );
            ui.add_space(22.0);
            let cols = if ui.available_width() > 900.0 {
                3
            } else if ui.available_width() > 560.0 {
                2
            } else {
                1
            };
            let mut n = 0;
            let mut section = |ui: &mut Ui, title: &str, intro: &str| {
                n += 1;
                widgets::eyebrow(ui, &format!("{n:02}"), title);
                if !intro.is_empty() {
                    ui.add_space(2.0);
                    ui.label(RichText::new(intro).size(13.0).color(t.muted));
                }
                ui.add_space(10.0);
            };

            section(ui, "For you", "Based on how this computer uses openSUSE; nothing leaves it.");
            let cards: Vec<Card> =
                for_you.iter().map(|(icon, title, text, url)| Card { icon, title, text: text.clone(), target: Target::Url(url) }).collect();
            self.cards(ui, &cards, cols, t.accent);
            ui.add_space(24.0);

            section(ui, "Coming up", "From calendar.opensuse.org: events near and far, and the weekly meetings on Jitsi.");
            match panel {
                Some(Panel::Ready(Output::Table(table))) => self.event_cards(ui, &table, cols),
                Some(Panel::Ready(Output::Text(s))) => linked_text(ui, &s, 13.0, t.muted),
                Some(Panel::Failed(e)) => linked_text(ui, &e, 13.0, t.muted),
                _ => {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().size(14.0).color(t.muted));
                        widgets::hud(ui, "reading calendar.opensuse.org", t.muted);
                    });
                }
            }
            ui.add_space(24.0);

            for (g, (group, intro)) in welcome::GROUPS.iter().enumerate() {
                section(ui, group, intro);
                let cards: Vec<Card> = welcome::LINKS
                    .iter()
                    .filter(|l| l.group == *group)
                    .map(|l| Card {
                        icon: l.icon,
                        title: l.title,
                        text: l.text.to_owned(),
                        target: l.action().map_or(Target::Url(l.url), Target::Action),
                    })
                    .collect();
                // The reference links last and quieter.
                let colour = if g + 1 == welcome::GROUPS.len() { t.faint } else { t.module(g + 2) };
                self.cards(ui, &cards, cols, colour);
                ui.add_space(24.0);
            }
        });
    }

    /// Cards in a grid: an icon on a tile, the title and a line of text;
    /// a click opens the page or proposes the YAiST action.
    fn cards(&mut self, ui: &mut Ui, cards: &[Card], cols: usize, colour: Color32) {
        let t = Tokens::get(ui.ctx());
        let w = (ui.available_width() / cols as f32).floor();
        for row in cards.chunks(cols) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                for c in row {
                    let (rect, resp) = ui.allocate_exact_size(vec2(w, 96.0), egui::Sense::click());
                    let hovered = resp.hovered();
                    let p = ui.painter();
                    p.rect(rect, CornerRadius::ZERO, if hovered { t.sunken } else { t.bg }, t.hairline(), egui::StrokeKind::Inside);
                    let tile = egui::Rect::from_min_size(rect.min + vec2(16.0, 18.0), vec2(48.0, 48.0));
                    let brand = icons::is_brand(c.icon);
                    p.rect_filled(tile, CornerRadius::ZERO, if brand { t.sunken } else { colour });
                    if brand {
                        p.rect_stroke(tile, CornerRadius::ZERO, t.hairline(), egui::StrokeKind::Inside);
                    }
                    let inner = if brand { 40.0 } else { 26.0 };
                    if let Some(img) = icons::image(c.icon, vec2(inner, inner), t.invert_fg) {
                        img.paint_at(ui, egui::Rect::from_center_size(tile.center(), vec2(inner, inner)));
                    }
                    let arrow = match c.target {
                        Target::Url(_) => " ↗",
                        Target::Action(_) => "",
                    };
                    let x = tile.right() + 14.0;
                    let head = one_line(ui, &format!("{}{arrow}", c.title), FontId::new(15.0, theme::semibold()), rect.right() - x - 14.0);
                    ui.painter().galley(egui::pos2(x, rect.top() + 18.0), head, if hovered { t.accent } else { t.ink_strong });
                    let text =
                        ui.painter().layout(c.text.clone(), FontId::new(12.5, egui::FontFamily::Proportional), t.muted, rect.right() - x - 14.0);
                    ui.painter().galley(egui::pos2(x, rect.top() + 42.0), text, t.muted);
                    let hover = match c.target {
                        Target::Url(url) => url.to_owned(),
                        Target::Action(id) => self.session.registry.get(id).map_or_else(String::new, |a| a.description.to_owned()),
                    };
                    if resp.on_hover_text(hover).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        match c.target {
                            Target::Url(url) => ui.ctx().open_url(egui::OpenUrl::new_tab(url)),
                            Target::Action(id) => self.acts.push(Act::Propose(id, Map::new())),
                        }
                    }
                }
            });
        }
    }

    /// The calendar's rows as event cards: a date tile, the title, when and
    /// for whom, and Join (the Jitsi room) and Details.
    fn event_cards(&mut self, ui: &mut Ui, table: &Table, cols: usize) {
        let t = Tokens::get(ui.ctx());
        let col = |row: &[String], key: &str| table.cell(row, key).unwrap_or("").to_owned();
        let w = (ui.available_width() / cols as f32).floor();
        let title_width = w - 16.0 - 64.0 - 14.0 - 14.0;
        for row in table.rows.chunks(cols) {
            // As tall as the row's longest title needs (up to three lines).
            let tallest = row
                .iter()
                .map(|r| ui.painter().layout(col(r, "event"), FontId::new(15.0, theme::semibold()), t.ink_strong, title_width).size().y)
                .fold(0.0_f32, f32::max);
            let height = 126.0 + tallest;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                for r in row {
                    let (title, when, kind, link, join) = (col(r, "event"), col(r, "when"), col(r, "kind"), col(r, "link"), col(r, "join"));
                    let meeting = kind.contains("meeting");
                    let (rect, resp) = ui.allocate_exact_size(vec2(w, height), egui::Sense::click());
                    let hovered = resp.hovered();
                    let p = ui.painter();
                    p.rect(rect, CornerRadius::ZERO, if hovered { t.sunken } else { t.bg }, t.hairline(), egui::StrokeKind::Inside);
                    // The date tile: big day, short month, weekday.
                    let tile = egui::Rect::from_min_size(rect.min + vec2(16.0, 18.0), vec2(64.0, 72.0));
                    let fill = if meeting { t.module(3) } else { t.invert_bg };
                    p.rect_filled(tile, CornerRadius::ZERO, fill);
                    if let Ok(day) = col(r, "_day").parse::<i64>() {
                        let (d, month, weekday) = welcome::day_tile(day);
                        p.text(tile.center_top() + vec2(0.0, 8.0), egui::Align2::CENTER_TOP, d, FontId::new(28.0, theme::display()), t.invert_fg);
                        p.text(tile.center_top() + vec2(0.0, 42.0), egui::Align2::CENTER_TOP, month, FontId::new(11.0, theme::mono()), t.invert_fg);
                        p.text(
                            tile.center_top() + vec2(0.0, 56.0),
                            egui::Align2::CENTER_TOP,
                            &weekday[..3],
                            FontId::new(10.0, theme::mono()),
                            t.invert_fg,
                        );
                    }
                    let x = tile.right() + 14.0;
                    let width = rect.right() - x - 14.0;
                    let head = ui.painter().layout(
                        title.clone(),
                        FontId::new(15.0, theme::semibold()),
                        if hovered { t.accent } else { t.ink_strong },
                        width,
                    );
                    // Up to three lines of title, then when and for whom.
                    let head_h = head.size().y;
                    ui.painter().galley(egui::pos2(x, rect.top() + 16.0), head, t.ink_strong);
                    let when = when.split("; next").next().unwrap_or(&when).to_owned();
                    ui.painter().text(
                        egui::pos2(x, rect.top() + 20.0 + head_h),
                        egui::Align2::LEFT_TOP,
                        when,
                        FontId::new(12.5, egui::FontFamily::Proportional),
                        t.ink,
                    );
                    let note = kind.split_once("; ").map_or(if meeting { kind.clone() } else { "event".into() }, |(_, n)| n.to_owned());
                    let note = ui.painter().layout(note, FontId::new(12.0, egui::FontFamily::Proportional), t.muted, width);
                    ui.painter().galley(egui::pos2(x, rect.top() + 38.0 + head_h), note, t.muted);
                    // Join and Details along the bottom.
                    let bar = egui::Rect::from_min_max(egui::pos2(x, rect.bottom() - 40.0), egui::pos2(rect.right() - 14.0, rect.bottom() - 12.0));
                    let mut bu = ui.new_child(egui::UiBuilder::new().max_rect(bar).layout(egui::Layout::left_to_right(egui::Align::Center)));
                    bu.spacing_mut().item_spacing.x = 8.0;
                    if !join.is_empty() && widgets::button_sized(&mut bu, "Join ↗", Kind::Primary, 0.0, 26.0).on_hover_text(&join).clicked() {
                        bu.ctx().open_url(egui::OpenUrl::new_tab(&join));
                    }
                    if widgets::button_sized(&mut bu, "Details ↗", Kind::Secondary, 0.0, 26.0).on_hover_text(&link).clicked()
                        || resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
                    {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(&link));
                    }
                }
            });
        }
    }

    fn start(&mut self, start: Start, v: &View) {
        if let Some(i) = v.modules.iter().position(|m| m.spec.id == start.module()) {
            self.acts.push(Act::Select(i));
        }
        match start {
            Start::Module(_) => {}
            Start::Action(id) => {
                let Some(spec) = self.session.registry.get(id).copied() else { return };
                if spec.params.iter().any(|p| p.required) {
                    self.acts.push(Act::Form(Form::new(spec, &Map::new())));
                } else {
                    self.acts.push(Act::Propose(spec.id, Map::new()));
                }
            }
        }
    }

    /// The head of the Snapshots panel: a big switch showing whether
    /// snapshots are on. Off, clicking it (or the button) proposes setting
    /// them up; without btrfs there is no switch, only why not.
    fn snapshot_switch(&mut self, ui: &mut Ui, r: &Readiness) {
        let t = Tokens::get(ui.ctx());
        let (colour, stroke) = match r {
            Readiness::Ready | Readiness::Transactional => (t.good, t.hairline()),
            Readiness::CanSetUp { .. } => (t.warn, Stroke::new(1.5, t.warn)),
            Readiness::Unavailable(_) => (t.faint, t.hairline()),
        };
        Frame::new().fill(t.bg).stroke(stroke).inner_margin(Margin::same(18)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                let set_up = match r {
                    Readiness::Unavailable(_) => false,
                    on => {
                        let off = !on.can_roll_back();
                        let tip = if off { "Set up snapshots: you confirm it first" } else { "Snapshots are on" };
                        ui.add_enabled_ui(off, |ui| widgets::switch(ui, !off, t.good, 36.0)).inner.on_hover_text(tip).clicked()
                    }
                };
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        ui.label(RichText::new("Snapshots").font(FontId::new(22.0, theme::display())).color(t.ink_strong));
                        widgets::badge(ui, r.label(), colour);
                    });
                    ui.label(RichText::new(r.summary()).size(13.5).color(t.ink));
                });
                if set_up {
                    self.acts.push(Act::Propose(SET_UP_ACTION, Map::new()));
                }
            });
            if let Readiness::CanSetUp { .. } = r {
                ui.add_space(12.0);
                if widgets::button(ui, "Set up snapshots", Kind::Primary, 200.0)
                    .on_hover_text(self.session.registry.get(SET_UP_ACTION).map(|a| a.description).unwrap_or(""))
                    .clicked()
                {
                    self.acts.push(Act::Propose(SET_UP_ACTION, Map::new()));
                }
                ui.add_space(6.0);
                ui.label(
                    RichText::new("Installs snapper and its plugins, then configures it for /. Do this before any upgrade.")
                        .size(12.5)
                        .color(t.muted),
                );
            }
        });
    }

    /// The head of the SELinux panel: a big switch, on when enforcing.
    /// Turning it off is permissive until the next reboot, not a switch-off
    /// for good; turning it on is enforcing for good (config and the kernel
    /// option agree). Not set up: the switch only shows, Set up SELinux does.
    fn selinux_switch(&mut self, ui: &mut Ui, s: &yaist_ui::SelinuxState) {
        use yaist_ui::SelinuxState as S;
        let t = Tokens::get(ui.ctx());
        let (badge, colour, text): (&str, Color32, String) = match s {
            S::Enforcing => (
                "Enforcing",
                t.good,
                "SELinux blocks what its policy doesn't allow. Turning it off makes it permissive until the next reboot.".into(),
            ),
            S::Permissive { until_reboot: true } => (
                "Permissive",
                t.warn,
                "Only logging what it would block, until the next reboot, which brings enforcing back. Turn it on to enforce now.".into(),
            ),
            S::Permissive { until_reboot: false } => (
                "Permissive",
                t.warn,
                "Only logging what it would block, also after reboots. Check Recent denials, then turn it on: enforcing for good.".into(),
            ),
            S::AtNextBoot(mode) => (
                "Next boot",
                t.warn,
                format!("Starts {mode} at the next boot, which relabels every file and takes long: don't switch the computer off."),
            ),
            S::Off => ("Off", t.bad, "Installed but turned off. Turn it on: enforcing from the next boot, which relabels every file.".into()),
            S::NotSetUp(why) => ("Not set up", t.faint, why.replace("SELinux → Set up SELinux", "Set up SELinux (below)")),
        };
        let stroke = if matches!(s, S::Enforcing) { t.hairline() } else { Stroke::new(1.5, colour) };
        // What a click on the switch proposes: (mode, persistent).
        let click = match s {
            S::Enforcing => Some(("permissive", false)),
            S::Permissive { .. } | S::Off => Some(("enforcing", true)),
            S::AtNextBoot(_) | S::NotSetUp(_) => None,
        };
        Frame::new().fill(t.bg).stroke(stroke).inner_margin(Margin::same(18)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                let tip = match click {
                    Some(("permissive", _)) => "Permissive until the next reboot: you confirm it first",
                    Some(_) => "Enforcing, also after reboots: you confirm it first",
                    None => "",
                };
                let on = matches!(s, S::Enforcing);
                let clicked = ui.add_enabled_ui(click.is_some(), |ui| widgets::switch(ui, on, t.good, 36.0)).inner.on_hover_text(tip).clicked();
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        ui.label(RichText::new("SELinux").font(FontId::new(22.0, theme::display())).color(t.ink_strong));
                        widgets::badge(ui, badge, colour);
                    });
                    ui.label(RichText::new(&text).size(13.5).color(t.ink));
                });
                if let (true, Some((mode, persistent))) = (clicked, click) {
                    let mut raw = Map::new();
                    raw.insert("mode".into(), Value::String(mode.into()));
                    raw.insert("persistent".into(), Value::String(persistent.to_string()));
                    self.acts.push(Act::Propose("selinux.set_mode", raw));
                }
            });
            if let S::NotSetUp(_) = s {
                ui.add_space(12.0);
                if widgets::button(ui, yaist_ui::SELINUX_SET_UP.title, Kind::Primary, 200.0)
                    .on_hover_text(yaist_ui::SELINUX_SET_UP.description)
                    .clicked()
                {
                    self.acts.push(Act::Propose(yaist_ui::SELINUX_SET_UP.id, Map::new()));
                }
                ui.add_space(6.0);
                ui.label(
                    RichText::new("Takes a snapshot, installs the SELinux pattern, sets the kernel options and starts permissive at the next boot.")
                        .size(12.5)
                        .color(t.muted),
                );
            }
            // The other framework, for those who know they want it.
            if !matches!(s, S::AtNextBoot(_)) {
                ui.add_space(12.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let a = yaist_ui::USE_APPARMOR;
                    if widgets::button_sized(ui, "Switch to AppArmor…", Kind::Secondary, 0.0, 26.0).on_hover_text(a.description).clicked() {
                        self.acts.push(Act::Propose(a.id, Map::new()));
                    }
                    ui.label(RichText::new("Only if you know why you want it: SELinux's protection stops.").size(12.5).color(t.muted));
                });
            }
        });
    }

    /// The head of the SELinux and AppArmor panel while AppArmor runs: its
    /// profiles, and the way to SELinux.
    fn apparmor_card(&mut self, ui: &mut Ui) {
        let t = Tokens::get(ui.ctx());
        let (loaded, enforcing, complaining) = yaist_ui::apparmor_counts();
        Frame::new().fill(t.bg).stroke(t.hairline()).inner_margin(Margin::same(18)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                ui.label(RichText::new("AppArmor").font(FontId::new(22.0, theme::display())).color(t.ink_strong));
                widgets::badge(ui, "Active", t.good);
            });
            let profiles = if loaded == 0 {
                "No profiles are loaded: is apparmor.service enabled?".to_owned()
            } else {
                format!("{loaded} profiles loaded: {enforcing} enforcing, {complaining} only complaining.")
            };
            ui.label(
                RichText::new(format!("AppArmor protects this system. {profiles} SELinux's settings below are greyed out while AppArmor runs."))
                    .size(13.5)
                    .color(t.ink),
            );
            ui.add_space(12.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let a = yaist_ui::SELINUX_SET_UP;
                if widgets::button_sized(ui, "Switch to SELinux…", Kind::Secondary, 0.0, 26.0).on_hover_text(a.description).clicked() {
                    self.acts.push(Act::Propose(a.id, Map::new()));
                }
                ui.label(RichText::new("Relabels every file at the next boot, which takes long.").size(12.5).color(t.muted));
            });
        });
    }

    /// SELinux's booleans in a dialog: each with a switch that proposes the
    /// change (persistent), and a filter, since there are hundreds.
    fn booleans_dialog(&mut self, ctx: &egui::Context) {
        let Some(filter) = self.booleans.as_mut() else { return };
        let t = Tokens::get(ctx);
        let list = yaist_ui::selinux_booleans();
        let modal = egui::Modal::new(egui::Id::unique("selinux-booleans"))
            .frame(Frame::new().fill(t.bg).stroke(Stroke::new(1.0, t.line_strong)).shadow(theme::shadow(&t)).inner_margin(theme::PAD as i8));
        let (mut chosen, mut close) = (None, false);
        let resp = modal.show(ctx, |ui| {
            ui.set_width(560.0);
            ui.label(RichText::new("SELinux booleans").font(FontId::new(22.0, theme::display())).color(t.ink_strong));
            ui.label(
                RichText::new("Switches the policy offers for common needs, such as letting a web server make network connections. A change asks you to confirm and stays after reboots.")
                    .size(13.0)
                    .color(t.muted),
            );
            ui.add_space(10.0);
            ui.add(egui::TextEdit::singleline(filter).hint_text("Filter, e.g. httpd").desired_width(f32::INFINITY));
            ui.add_space(8.0);
            let shown: Vec<&(String, bool)> = list.iter().filter(|(n, _)| n.contains(filter.trim())).collect();
            egui::ScrollArea::vertical().max_height(420.0).auto_shrink([false, true]).show(ui, |ui| {
                if shown.is_empty() {
                    widgets::hud(ui, "no boolean matches", t.faint);
                }
                for (name, on) in shown {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        if widgets::switch(ui, *on, t.good, 30.0).on_hover_text(if *on { "Turn off" } else { "Turn on" }).clicked() {
                            chosen = Some((name.clone(), !on));
                        }
                        ui.label(RichText::new(name).family(theme::mono()).size(13.0).color(t.ink));
                    });
                }
            });
            ui.add_space(12.0);
            if widgets::button(ui, "Close", Kind::Primary, 0.0).clicked() {
                close = true;
            }
        });
        if let Some((name, value)) = chosen {
            let mut raw = Map::new();
            raw.insert("boolean".into(), Value::String(name));
            raw.insert("value".into(), Value::String(value.to_string()));
            raw.insert("persistent".into(), Value::String("true".into()));
            self.acts.push(Act::Propose("selinux.set_boolean", raw));
            // The plan card waits in the conversation, behind the dialog.
            close = true;
        }
        if close || resp.should_close() {
            self.booleans = None;
        }
    }

    /// Above the upgrade options when an upgrade couldn't be rolled back.
    fn snapshot_warning(&mut self, ui: &mut Ui, r: &Readiness) {
        if r.can_roll_back() {
            return;
        }
        let t = Tokens::get(ui.ctx());
        Frame::new().fill(t.bg).stroke(Stroke::new(1.5, t.warn)).inner_margin(Margin::same(16)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                widgets::badge(ui, "no snapshot", t.warn);
                ui.label(RichText::new("No way back if an upgrade goes wrong").family(theme::semibold()).size(15.0).color(t.ink_strong));
            });
            ui.add_space(4.0);
            ui.label(RichText::new(r.summary()).size(13.0).color(t.ink));
            ui.add_space(8.0);
            match r {
                Readiness::CanSetUp { .. } => {
                    if widgets::button(ui, "Set up snapshots first", Kind::Primary, 220.0)
                        .on_hover_text("Installs snapper and configures it, so the upgrade starts with a snapshot to roll back to")
                        .clicked()
                    {
                        self.acts.push(Act::Propose(SET_UP_ACTION, Map::new()));
                    }
                }
                _ => {
                    ui.label(
                        RichText::new("Back up your data before you upgrade; you'll be asked to confirm that you have.").size(12.5).color(t.warn),
                    );
                }
            }
        });
        ui.add_space(18.0);
    }

    /// The row actions listed for `action` in RESULT_ROW_ACTIONS that a
    /// result table can run straight from a row (every required parameter
    /// is a column).
    fn result_row_actions(&self, action: &str, table: &Table) -> Vec<yaist_core::ActionSpec> {
        let reg = &self.session.registry;
        let all: Vec<yaist_core::ActionSpec> =
            yaist_ui::RESULT_ROW_ACTIONS.iter().filter(|(from, _)| *from == action).filter_map(|(_, id)| reg.get(id).copied()).collect();
        yaist_ui::row_actions_for(&all, table).into_iter().filter(|a| !a.params.is_empty() && yaist_ui::row_action_is_direct(a, table)).collect()
    }

    fn row_action(&mut self, a: &yaist_core::ActionSpec, table: &Table, row: &[String]) {
        let raw = row_args(a, table, row);
        if row_action_is_direct(a, table) {
            self.acts.push(Act::Propose(a.id, raw));
        } else {
            self.acts.push(Act::Form(Form::new(*a, &raw)));
        }
    }
}

/// Text whose web links open in the browser (knowledge base threads, the
/// assistant's answers); each line wraps on its own.
/// The assistant's reply with its Markdown shown: bold, code, links,
/// lists, headings and code blocks (yaist_ui::markdown).
fn markdown_text(ui: &mut Ui, s: &str, size: f32, color: Color32) {
    use yaist_ui::markdown::Block;
    let t = Tokens::get(ui.ctx());
    for block in yaist_ui::markdown::parse(s) {
        match block {
            Block::Blank => ui.add_space(size * 0.5),
            Block::Paragraph(p) => md_pieces(ui, &p, size, color, false),
            Block::Heading(p) => {
                ui.add_space(4.0);
                md_pieces(ui, &p, size * 1.08, t.ink_strong, true);
            }
            Block::Item(marker, p) => {
                ui.horizontal_top(|ui| {
                    ui.add_space(4.0);
                    ui.label(RichText::new(format!("{marker} ")).size(size).color(t.muted));
                    ui.vertical(|ui| md_pieces(ui, &p, size, color, false));
                });
            }
            Block::Code(lines) => {
                Frame::new().fill(t.sunken).inner_margin(Margin::symmetric(10, 8)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(lines.join("\n")).family(theme::mono()).size(size * 0.9).color(t.ink));
                });
            }
        }
    }
}

/// A bar in the accent colour beside a new answer, pulsing at first, so the
/// eye finds where it arrived.
fn mark_reading(ui: &mut Ui, rect: egui::Rect, since: std::time::Instant) {
    let t = Tokens::get(ui.ctx());
    let age = since.elapsed().as_secs_f32();
    let alpha = if age < READING_PULSE_SECS {
        ui.ctx().request_repaint();
        0.35 + 0.65 * (age * std::f32::consts::PI * 1.25).sin().abs()
    } else {
        1.0
    };
    let bar = egui::Rect::from_min_max(egui::pos2(rect.left() - 12.0, rect.top()), egui::pos2(rect.left() - 9.0, rect.bottom()));
    ui.painter().rect_filled(bar, CornerRadius::ZERO, t.accent.gamma_multiply(alpha));
}

/// One line of formatted pieces, wrapping.
fn md_pieces(ui: &mut Ui, pieces: &[yaist_ui::markdown::Inline], size: f32, color: Color32, strong: bool) {
    use yaist_ui::markdown::Inline;
    let t = Tokens::get(ui.ctx());
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for piece in pieces {
            match piece {
                Inline::Text(s) if strong => {
                    ui.label(RichText::new(s).size(size).family(theme::semibold()).color(color));
                }
                Inline::Text(s) => {
                    ui.label(RichText::new(s).size(size).color(color));
                }
                Inline::Bold(s) => {
                    ui.label(RichText::new(s).size(size).family(theme::semibold()).color(t.ink_strong));
                }
                Inline::Code(s) => {
                    ui.label(RichText::new(s).size(size * 0.92).family(theme::mono()).background_color(t.sunken).color(t.ink_strong));
                }
                Inline::Link(label, url) => {
                    ui.hyperlink_to(RichText::new(label).size(size), url);
                }
            }
        }
    });
}

/// `text` on one line of `width`, ending in "…" when it doesn't fit.
fn one_line(ui: &Ui, text: &str, font: FontId, width: f32) -> std::sync::Arc<egui::Galley> {
    let mut job =
        egui::text::LayoutJob::single_section(text.to_owned(), egui::TextFormat { font_id: font, color: Color32::PLACEHOLDER, ..Default::default() });
    job.wrap = egui::text::TextWrapping { max_width: width, max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    ui.fonts_mut(|f| f.layout_job(job))
}

fn linked_text(ui: &mut Ui, s: &str, size: f32, color: Color32) {
    if !s.contains("http://") && !s.contains("https://") {
        ui.label(RichText::new(s).size(size).color(color));
        return;
    }
    for line in s.lines() {
        if line.trim().is_empty() {
            ui.add_space(size * 0.6);
            continue;
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for (part, link) in yaist_ui::split_links(line) {
                if link {
                    ui.hyperlink_to(RichText::new(part).size(size), part);
                } else {
                    ui.label(RichText::new(part).size(size).color(color));
                }
            }
        });
    }
}

fn facts_grid(ui: &mut Ui, facts: &[(String, String)], gap: f32) {
    let t = Tokens::get(ui.ctx());
    Frame::new().stroke(t.hairline()).inner_margin(Margin::symmetric(16, 14)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        egui::Grid::new(ui.next_auto_id()).num_columns(2).spacing(vec2(24.0, gap / 2.0 + 4.0)).show(ui, |ui| {
            for (k, val) in facts {
                ui.with_layout(egui::Layout::left_to_right(egui::Align::TOP), |ui| widgets::hud(ui, k, t.faint));
                if val.contains('\n') {
                    ui.label(RichText::new(val).monospace().size(12.0).color(t.ink));
                } else {
                    ui.label(RichText::new(val).color(t.ink_strong));
                }
                ui.end_row();
            }
        });
    });
}

// ---- conversation --------------------------------------------------------------------------------

impl App {
    /// Notices a knowledge base answer arriving (see [`Reading`]); any
    /// other new entry, a request included, ends reading.
    fn track_reading(&mut self, v: &View) {
        let n = v.conversation.len();
        if n < self.seen {
            self.reading = None;
        } else if n > self.seen {
            let newest = (self.seen..n).rev().find(|&i| matches!(&v.conversation[i], Entry::Result { action, .. } if yaist_ui::is_reading(action)));
            match newest {
                Some(index) if newest == Some(n - 1) => self.reading = Some(Reading { index, since: std::time::Instant::now(), scrolled: false }),
                _ => self.reading = None,
            }
        }
        self.seen = n;
    }

    fn conversation(&mut self, ui: &mut Ui, v: &View) {
        let t = Tokens::get(ui.ctx());
        let full = ui.max_rect();
        // Nothing asked yet: only the start notice (and maybe warnings).
        // The demo's stops are notices too, but no greeting above them.
        let fresh = v.conversation.iter().all(|e| matches!(e, Entry::Notice(_) | Entry::Error(_))) && self.input.is_empty() && v.demo.is_none();
        ui.painter().vline(full.left() + 0.5, full.y_range(), t.hairline());

        egui::Panel::top("conv-head").frame(Frame::new().inner_margin(Margin { left: 20, right: 16, top: 18, bottom: 12 })).show(ui, |ui| {
            ui.horizontal(|ui| {
                widgets::eyebrow(ui, "ai", "Conversation");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if widgets::button_sized(ui, "Clear", Kind::Secondary, 0.0, 26.0).clicked() {
                        self.acts.push(Act::Submit("/clear".into()));
                    }
                    if self.reading.is_some()
                        && self.compact.is_none()
                        && widgets::button_sized(ui, "Narrower", Kind::Secondary, 0.0, 26.0)
                            .on_hover_text("Back to the usual width; the next request does that too")
                            .clicked()
                    {
                        self.reading = None;
                    }
                });
            });
        });

        // A long change finished (an upgrade): say so where nobody misses
        // it, with Reboot when it needs one.
        if let Some(f) = &v.finished {
            let fill = if f.ok { t.good } else { t.bad };
            egui::Panel::top("finished").frame(Frame::new().fill(fill).inner_margin(Margin { left: 20, right: 16, top: 12, bottom: 12 })).show(
                ui,
                |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&f.title).size(15.0).family(theme::semibold()).color(t.invert_fg));
                            ui.label(RichText::new(&f.detail).size(13.0).color(t.invert_fg));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if widgets::badge_button(ui, "✕", None).on_hover_text("Dismiss").clicked() {
                                self.session.send(Cmd::DismissFinished);
                            }
                            if f.reboot && widgets::badge_button(ui, "Reboot now", None).clicked() {
                                self.acts.push(Act::Propose(yaist_ui::REBOOT_ACTION, Map::new()));
                            }
                        });
                    });
                },
            );
        }

        egui::Panel::bottom("conv-input").frame(Frame::new().inner_margin(Margin { left: 20, right: 16, top: 10, bottom: 16 })).show(ui, |ui| {
            if let Some(what) = &v.busy {
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().size(12.0).color(t.accent));
                    widgets::hud(ui, what, t.muted);
                });
                ui.add_space(6.0);
            } else if v.pending {
                widgets::hud(ui, "a change is waiting for you above", t.warn);
                ui.add_space(6.0);
            }
            // Tab's candidates, once Tab could add nothing more.
            if let Some((words, pick)) = self.completer.shown(&self.input) {
                let mut clicked = None;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    for (i, w) in words.iter().enumerate() {
                        if widgets::candidate(ui, w, Some(i) == pick).clicked() {
                            clicked = Some(i);
                        }
                    }
                });
                if let Some(i) = clicked {
                    self.completer.pick(i, &mut self.input);
                    self.focus_input_end = true;
                }
                ui.add_space(6.0);
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let (send_w, h) = (84.0, theme::CONTROL_H + 6.0);
                let (field, _) = ui.allocate_exact_size(vec2(ui.available_width() - send_w - 8.0, h), egui::Sense::hover());
                // Until the first request: an accent outline, pulsing three
                // times at start, so the conversation is noticed.
                let stroke = if fresh {
                    let age = self.opened.elapsed().as_secs_f32();
                    if age < 3.0 {
                        ui.ctx().request_repaint();
                        let a = (age * std::f32::consts::PI).sin().abs();
                        Stroke::new(1.0 + 2.0 * a, t.accent.gamma_multiply(0.45 + 0.55 * a))
                    } else {
                        Stroke::new(1.5, t.accent)
                    }
                } else {
                    Stroke::new(1.0, t.line_strong)
                };
                ui.painter().rect(field, CornerRadius::ZERO, t.sunken, stroke, egui::StrokeKind::Inside);
                let mut fu = ui.new_child(
                    egui::UiBuilder::new().max_rect(field.shrink2(vec2(12.0, 0.0))).layout(egui::Layout::left_to_right(egui::Align::Center)),
                );
                // On a /command, Tab completes instead of moving the focus.
                let completing = Completer::wants_tab(&self.input);
                let edit = fu.add(
                    egui::TextEdit::singleline(&mut self.input)
                        .lock_focus(completing)
                        .hint_text(RichText::new("Ask YAiST, or type help").color(t.faint))
                        .frame(Frame::NONE)
                        .desired_width(field.width() - 24.0)
                        .font(FontId::new(14.0, egui::FontFamily::Proportional)),
                );
                if completing && edit.has_focus() {
                    let back = ui.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, egui::Key::Tab));
                    let tab = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab));
                    if tab || back {
                        self.completer.tab(&self.session.registry, &mut self.input, tab);
                        self.cursor_to_end(ui.ctx(), edit.id);
                        ui.ctx().request_repaint();
                    }
                }
                if std::mem::take(&mut self.focus_input_end) {
                    edit.request_focus();
                    self.cursor_to_end(ui.ctx(), edit.id);
                }
                let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let send = widgets::button_sized(ui, "Send", Kind::Primary, send_w, h).clicked();
                if (enter || send) && !self.input.trim().is_empty() {
                    self.acts.push(Act::Submit(std::mem::take(&mut self.input)));
                    edit.request_focus();
                }
            });
        });

        egui::CentralPanel::default().frame(Frame::new().inner_margin(Margin { left: 20, right: 12, top: 0, bottom: 0 })).show(ui, |ui| {
            let body = |app: &mut Self, ui: &mut Ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                if fresh {
                    app.greeting(ui, v);
                }
                let reading = app.reading.as_ref().map(|r| (r.index, r.since, r.scrolled));
                for (i, e) in v.conversation.iter().enumerate() {
                    let top = ui.cursor().top();
                    app.entry(ui, e);
                    if let Some((index, since, scrolled)) = reading.filter(|r| r.0 == i) {
                        let rect =
                            egui::Rect::from_min_max(egui::pos2(ui.max_rect().left(), top), egui::pos2(ui.max_rect().right(), ui.cursor().top()));
                        mark_reading(ui, rect, since);
                        if !scrolled {
                            ui.scroll_to_rect(rect, Some(egui::Align::TOP));
                            if let Some(r) = app.reading.as_mut().filter(|r| r.index == index) {
                                r.scrolled = true;
                            }
                        }
                    }
                    ui.add_space(10.0);
                }
            };
            // The demo: each stop from its top, then slowly down, so people
            // read it in order. Otherwise the newest at the bottom.
            match v.demo.as_ref().and_then(|d| d.step).map(|(i, _)| i) {
                Some(stop) => {
                    if self.demo_scroll.as_ref().is_none_or(|d| d.stop != stop) {
                        self.demo_scroll = Some(DemoScroll { stop, since: std::time::Instant::now(), max: 0.0, by_hand: false });
                    }
                    let Some(d) = self.demo_scroll.as_mut() else { return };
                    let hovered = ui.rect_contains_pointer(ui.max_rect());
                    if hovered && ui.input(|i| i.smooth_scroll_delta.y != 0.0) {
                        d.by_hand = true;
                    }
                    let mut area = egui::ScrollArea::vertical().id_salt(("demo-conversation", stop)).auto_shrink(false);
                    if !d.by_hand {
                        let t = ((d.since.elapsed().as_secs_f32() - DEMO_SCROLL_WAIT) / DEMO_SCROLL_SECS).clamp(0.0, 1.0);
                        let eased = t * t * (3.0 - 2.0 * t);
                        area = area.vertical_scroll_offset(eased * d.max);
                        if t < 1.0 {
                            ui.ctx().request_repaint_after(Duration::from_millis(33));
                        }
                    }
                    let out = area.show(ui, |ui| body(self, ui));
                    if let Some(d) = self.demo_scroll.as_mut() {
                        d.max = (out.content_size.y - out.inner_rect.height()).max(0.0);
                    }
                }
                None => {
                    self.demo_scroll = None;
                    // A new answer is read from its start, not its end.
                    let stick = self.reading.is_none();
                    egui::ScrollArea::vertical().stick_to_bottom(stick).auto_shrink(false).show(ui, |ui| body(self, ui));
                }
            }
        });
    }

    /// Puts the input's cursor after its text (after completing it).
    fn cursor_to_end(&self, ctx: &egui::Context, id: egui::Id) {
        if let Some(mut state) = egui::TextEdit::load_state(ctx, id) {
            let end = egui::text::CCursor::new(self.input.chars().count());
            state.cursor.set_char_range(Some(egui::text::CCursorRange::one(end)));
            state.store(ctx, id);
        }
    }

    /// The empty conversation invites a first request, with examples that
    /// send themselves.
    fn greeting(&mut self, ui: &mut Ui, v: &View) {
        let t = Tokens::get(ui.ctx());
        ui.add_space(18.0);
        ui.label(RichText::new("How can I help?").font(FontId::new(28.0, theme::display())).color(t.ink_strong));
        ui.label(RichText::new("Ask in plain language. YAiST picks the right tool and shows every change before it runs.").size(13.5).color(t.muted));
        ui.add_space(10.0);
        let module = v.modules[v.selected].spec.id;
        let round = self.opened.elapsed().as_secs() / welcome::ROTATE_SECS;
        // A new set of requests (at start, every rotation, in another
        // module) rises into place, one after the other.
        let key = (module, if module == "welcome" { round } else { 0 });
        let since = match self.greeting_since {
            Some((k, at)) if k == key => at.elapsed().as_secs_f32(),
            _ => {
                self.greeting_since = Some((key, std::time::Instant::now()));
                0.0
            }
        };
        let prompts = welcome::greeting_prompts(module, &v.distro_info, round);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            for (i, q) in prompts.iter().enumerate() {
                let (rise, opacity) = chip_entrance(since - i as f32 * CHIP_STAGGER);
                if widgets::chip_entering(ui, q, rise, opacity).clicked() {
                    self.acts.push(Act::Submit((*q).to_owned()));
                }
            }
        });
        if since < prompts.len() as f32 * CHIP_STAGGER + CHIP_RISE_SECS {
            ui.ctx().request_repaint();
        }
        ui.add_space(10.0);
        let help = welcome::help();
        if widgets::button(ui, welcome::HELP_LABEL, Kind::Secondary, 0.0).on_hover_text(help.url).clicked() {
            ui.ctx().open_url(egui::OpenUrl::new_tab(help.url));
        }
        ui.add_space(18.0);
    }

    fn entry(&mut self, ui: &mut Ui, e: &Entry) {
        let t = Tokens::get(ui.ctx());
        match e {
            Entry::User(s) => {
                widgets::hud(ui, "you", t.faint);
                Frame::new().fill(t.sunken).inner_margin(Margin::symmetric(12, 10)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(s).size(14.0).color(t.ink_strong));
                });
            }
            Entry::Command(s) => {
                Frame::new().fill(t.sunken).stroke(t.hairline()).inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(format!("› {s}")).family(theme::mono()).size(13.0).color(t.ink_strong));
                });
            }
            Entry::AgentRan { command, shell, ok } => {
                let (mark, color) = if *ok { ("✓", t.faint) } else { ("✗", t.bad) };
                ui.label(RichText::new(format!("{mark} ran {command}")).family(theme::mono()).size(12.0).color(color));
                for c in shell {
                    ui.label(RichText::new(format!("  $ {c}")).family(theme::mono()).size(11.5).color(t.faint));
                }
            }
            Entry::Assistant { text, elapsed, speed } => {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    wordmark(ui, 13.0);
                    ui.add_space(10.0);
                    let took = widgets::hud(ui, &yaist_ui::took(*elapsed), t.faint);
                    if let Some(s) = speed {
                        took.on_hover_text(s);
                    }
                });
                // Tools only: the card that follows is the answer.
                if !text.is_empty() {
                    markdown_text(ui, text, 14.0, t.ink);
                }
            }
            Entry::Plan(p) => self.plan_card(ui, p),
            Entry::Notes(n) => self.notes_card(ui, n),
            Entry::Result { title, action, shell, output } => {
                widgets::hud(ui, title, t.faint);
                shell_block(ui, shell);
                match output {
                    Output::Table(table) => {
                        let actions = self.result_row_actions(action, table);
                        if let Some((a, r)) = compact_table(ui, table, &actions) {
                            self.row_action(&a, table, &table.rows[r]);
                        }
                    }
                    Output::Facts(f) => facts_grid(ui, f, 4.0),
                    // Knowledge base answers: their Markdown formatted, read like a page.
                    Output::Text(s) if yaist_ui::is_reading(action) => markdown_text(ui, s, 13.5, t.ink),
                    // With links: readable text, the links clickable.
                    Output::Text(s) | Output::Done(s) if s.contains("https://") => linked_text(ui, s, 13.0, t.ink),
                    Output::Text(s) | Output::Done(s) => {
                        let text = if s.contains('\n') { RichText::new(s).monospace().size(12.0) } else { RichText::new(s) };
                        ui.label(text.color(t.ink));
                    }
                }
            }
            Entry::Error(s) => {
                ui.label(RichText::new(format!("✗ {s}")).color(t.bad));
            }
            Entry::Notice(s) if s.contains('\n') => {
                ui.label(RichText::new(s).family(theme::mono()).size(12.0).color(t.muted));
            }
            Entry::Notice(s) => {
                ui.horizontal_wrapped(|ui| message_text(ui, s, 13.0, t.muted));
                copy_rows(ui, s);
            }
        }
    }

    /// A proposed change. Everything on it comes from the action's definition
    /// and validated arguments, never from model-written text.
    fn plan_card(&mut self, ui: &mut Ui, p: &Plan) {
        let t = Tokens::get(ui.ctx());
        let risk = t.risk(p.spec.risk);
        let stroke = if p.status == PlanStatus::Pending { Stroke::new(1.0, t.line_strong) } else { t.hairline() };
        Frame::new().fill(t.bg).stroke(stroke).inner_margin(Margin::same(14)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                widgets::tag(ui, "plan", risk, t.invert_fg);
                widgets::badge(ui, p.spec.risk.label(), risk);
                ui.label(RichText::new(p.spec.title).family(theme::semibold()).size(16.0).color(t.ink_strong));
            });
            ui.add_space(6.0);
            Frame::new().fill(t.sunken).inner_margin(Margin::symmetric(10, 7)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(&p.command).family(theme::mono()).size(12.5).color(t.ink_strong));
            });
            if !p.spec.params.is_empty() {
                ui.add_space(4.0);
                egui::Grid::new(("plan", p.id)).num_columns(2).spacing(vec2(16.0, 4.0)).show(ui, |ui| {
                    for param in p.spec.params {
                        widgets::hud(ui, &param.name.replace('_', " "), t.faint);
                        let v = p.args.shown(&p.spec, param.name);
                        ui.label(RichText::new(if v.is_empty() { "default".into() } else { v }).color(t.ink));
                        ui.end_row();
                    }
                });
            }
            if !p.shell.is_empty() {
                ui.add_space(4.0);
                widgets::hud(ui, "in a terminal", t.faint);
                shell_block(ui, &p.shell);
            }
            ui.add_space(4.0);
            ui.label(RichText::new(p.spec.description).size(12.5).color(t.muted));
            if p.status == PlanStatus::Pending {
                update_preview(ui, p);
            }
            ui.add_space(8.0);
            let (distro, snapshots) = {
                let s = self.session.state();
                (s.distro.clone(), s.snapshots.clone())
            };
            match &p.status {
                // No snapshot to roll back to: set them up first, or go
                // ahead without one on purpose; no plain Confirm.
                PlanStatus::Pending if yaist_ui::blocked_by_snapshots(p, &distro, &snapshots) => self.no_snapshot_choice(ui, p, &snapshots),
                PlanStatus::Pending => {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let kind = if p.spec.risk == Risk::Dangerous { Kind::Danger } else { Kind::Primary };
                        if widgets::button(ui, "Confirm", kind, 120.0).clicked() {
                            self.acts.push(Act::Confirm(p.id));
                        }
                        if widgets::button(ui, "Edit", Kind::Secondary, 0.0).clicked() {
                            self.acts.push(Act::Form(Form::edit(p)));
                        }
                        if widgets::button(ui, "Cancel", Kind::Secondary, 0.0).clicked() {
                            self.acts.push(Act::Cancel(p.id));
                        }
                    });
                }
                PlanStatus::Running => {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().size(12.0).color(t.muted));
                        widgets::hud(ui, "running", t.muted);
                        // The latest line says what is happening right now.
                        if let Some(last) = p.log.last() {
                            ui.add(egui::Label::new(RichText::new(last).family(theme::mono()).size(11.5).color(t.muted)).truncate());
                        }
                    });
                    if !p.log.is_empty() {
                        ui.add_space(4.0);
                        log_block(ui, p);
                    }
                    self.notes_offer(ui, p);
                }
                PlanStatus::Done(m) => {
                    status_line(ui, "done", t.good, m, t.ink);
                    // Second thoughts after an upgrade or Packman: back to how it was;
                    // and what the new release brings, to read before the
                    // reboot.
                    let snapshot = yaist_ui::snapshot_before(p);
                    let notes = if p.spec.id == "upgrade.migrate" { release_notes::Target::of_upgrade(p.args.str("target")) } else { None };
                    if snapshot.is_some() || notes.is_some() {
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            if let Some(n) = snapshot {
                                if widgets::badge_button(ui, &format!("Roll back to snapshot {n}"), None)
                                    .on_hover_text("Proposes booting the snapshot taken before the change; you confirm it first")
                                    .clicked()
                                {
                                    self.acts.push(rollback(n));
                                }
                            }
                            if let Some(target) = notes {
                                if widgets::badge_button(ui, &format!("What's new in {}", target.name()), None)
                                    .on_hover_text("The release notes' entries for this system, with links")
                                    .clicked()
                                {
                                    self.acts.push(Act::WhatsNew(target));
                                }
                            }
                        });
                    }
                }
                PlanStatus::Failed(m) => {
                    status_line(ui, "failed", t.bad, m, t.bad);
                    // PackageKit held the zypper lock: not a bug. Two ways out,
                    // either fine (it stays installed, or it goes); Retry below.
                    if yaist_ui::held_by_packagekit(p) {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(
                                "PackageKit, behind the software centre and update notifications, was using the package manager. \
                                 It often finishes in a minute: Retry. To keep it from getting in the way, stop it or remove it; \
                                 either way, updates are then up to you.",
                            )
                            .size(13.0)
                            .color(t.ink),
                        );
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            for id in yaist_ui::PACKAGEKIT_WAYS_OUT {
                                let Some(spec) = self.session.registry.get(id).copied() else { continue };
                                if widgets::badge_button(ui, spec.title, None).on_hover_text(spec.description).clicked() {
                                    self.acts.push(Act::Propose(spec.id, Map::new()));
                                }
                            }
                        });
                    }
                    // Only when the user wants to: quiet links, not a prompt. The
                    // likelier place comes first, with the reason.
                    if yaist_ui::reportable(p) {
                        let (likely, why) = yaist_ui::report_suggestion(p);
                        // Only a likely place gets the coloured button.
                        let confident = likely == "opensuse" || likely == "yaist";
                        let short = yaist_ui::distro_short(&self.session.state().distro);
                        let mut links = [("opensuse", format!("Report a {short} bug")), ("yaist", "Report a YAiST issue".to_owned())];
                        if likely == "yaist" {
                            links.reverse();
                        }
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            for (i, (target, label)) in links.iter().enumerate() {
                                // The suggested one in the plan colour, the other outlined.
                                let fill = (i == 0 && confident).then(|| t.risk(Risk::Change));
                                let b = widgets::badge_button(ui, label, fill);
                                if b.on_hover_text("Opens the report prefilled in your browser; complete and submit it there").clicked() {
                                    if let Some(raw) = yaist_ui::report_args(p, target) {
                                        self.acts.push(Act::Propose(yaist_ui::REPORT_ACTION, raw));
                                    }
                                }
                            }
                        });
                        // The reasoning as a tip: a tag and italics in the warning colour.
                        let tip = match likely {
                            "none" => format!("Probably not a bug: {why}."),
                            "unsure" => format!("Not sure where this belongs: {why}. The output (below) may tell."),
                            _ => format!("Suggested: {} ({why}).", links[0].1),
                        };
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            widgets::badge(ui, "tip", t.warn);
                            ui.label(RichText::new(tip).size(12.0).italics().color(t.warn));
                        });
                    }
                    // Ways forward: the same again (a mirror syncing, the network
                    // back), or after an upgrade, the snapshot taken before it.
                    // An upgrade that stopped part-way continues where it stopped;
                    // one that changed nothing has nothing to roll back.
                    let verdict = yaist_ui::verdict(p);
                    let (label, tip) = if verdict == Some("incomplete") && p.spec.id == "upgrade.migrate" {
                        ("Continue the upgrade", "Proposes running the upgrade again: it picks up where it stopped, with the downloads kept")
                    } else {
                        ("Retry", "Proposes the same change again")
                    };
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if widgets::button(ui, label, Kind::Secondary, 0.0).on_hover_text(tip).clicked() {
                            self.acts.push(Act::Retry(p.id));
                        }
                        if let Some(n) = yaist_ui::snapshot_before(p).filter(|_| verdict != Some("unchanged")) {
                            if widgets::button(ui, &format!("Roll back to snapshot {n}"), Kind::Secondary, 0.0)
                                .on_hover_text("Proposes booting the snapshot taken before the change; you confirm it first")
                                .clicked()
                            {
                                self.acts.push(rollback(n));
                            }
                        }
                    });
                }
                PlanStatus::Cancelled => status_line(ui, "cancelled", t.faint, "", t.faint),
            }
            if !p.log.is_empty() && p.status != PlanStatus::Running {
                ui.add_space(6.0);
                let title = RichText::new(format!("OUTPUT · {} LINES", p.log.len())).family(theme::mono()).size(11.0).color(t.faint);
                // Every card has these: the id has to be the plan's, not the title's.
                egui::CollapsingHeader::new(title).id_salt(("output", p.id)).show(ui, |ui| {
                    log_block(ui, p);
                });
            }
            if !p.executed.is_empty() {
                ui.add_space(6.0);
                let title = RichText::new("WHAT YAiST RAN").family(theme::mono()).size(11.0).color(t.faint);
                egui::CollapsingHeader::new(title).id_salt(("executed", p.id)).show(ui, |ui| {
                    for c in &p.executed {
                        ui.label(RichText::new(c).family(theme::mono()).size(11.5).color(t.muted));
                    }
                });
            }
        });
    }

    /// A pending upgrade that would start without a snapshot to roll back
    /// to. Where snapshots can be set up, that comes first; going ahead
    /// without one, or on a filesystem that has none, needs saying so.
    fn no_snapshot_choice(&mut self, ui: &mut Ui, p: &Plan, r: &Readiness) {
        let t = Tokens::get(ui.ctx());
        Frame::new().fill(t.sunken).stroke(Stroke::new(1.0, t.warn)).inner_margin(Margin::symmetric(12, 10)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                widgets::badge(ui, "no snapshot", t.warn);
                ui.label(RichText::new("There would be no way back").family(theme::semibold()).size(14.0).color(t.ink_strong));
            });
            ui.add_space(4.0);
            ui.label(RichText::new(r.summary()).size(13.0).color(t.ink));
            if !matches!(r, Readiness::CanSetUp { .. }) {
                ui.label(RichText::new("Back up your data first (to another disk or online).").size(13.0).color(t.warn));
            }
        });
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let anyway = if let Readiness::CanSetUp { .. } = r {
                if widgets::button(ui, "Set up snapshots first", Kind::Primary, 0.0)
                    .on_hover_text("Proposes setting snapshots up; start the upgrade again afterwards")
                    .clicked()
                {
                    self.acts.push(Act::Propose(SET_UP_ACTION, Map::new()));
                }
                widgets::button(ui, "Upgrade without a snapshot", Kind::Secondary, 0.0)
            } else {
                widgets::button(ui, "I have a backup: upgrade without a snapshot", Kind::Danger, 0.0)
            };
            if anyway.on_hover_text("Proposes the same upgrade, saying to go ahead without a snapshot; you confirm it once more").clicked() {
                self.acts.push(Act::Cancel(p.id));
                self.acts.push(Act::Propose(p.spec.id, yaist_ui::without_snapshot_args(p)));
            }
            if widgets::button(ui, "Cancel", Kind::Secondary, 0.0).clicked() {
                self.acts.push(Act::Cancel(p.id));
            }
        });
    }

    /// While an upgrade to a new release runs: what's new in it, if the user
    /// wants to hear it, quietly, like the report links. Shown all the way
    /// through (until "Not now"); when the notes were shown earlier, it
    /// offers them again, as they may be far up the conversation by now.
    fn notes_offer(&mut self, ui: &mut Ui, p: &Plan) {
        if p.spec.id != "upgrade.migrate" || self.no_notes.contains(&p.id) {
            return;
        }
        let Some(target) = release_notes::Target::of_upgrade(p.args.str("target")) else { return };
        let release = target.name();
        let told = self.session.state().conversation.iter().any(|e| matches!(e, Entry::Notes(n) if n.release == release));
        let (question, button, tip) = if told {
            (format!("Show what's new in {release} again?"), "Show again", "Shows the release notes' entries for this system once more")
        } else {
            (format!("Hear what's new in {release}?"), "Tell me", "The release notes' entries for this system, with links, and a short summary")
        };
        let t = Tokens::get(ui.ctx());
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            widgets::badge(ui, "while you wait", t.accent);
            ui.label(RichText::new(question).size(13.0).color(t.ink));
            if widgets::badge_button(ui, button, Some(t.risk(Risk::Change))).on_hover_text(tip).clicked() {
                self.acts.push(Act::WhatsNew(target.clone()));
            }
            if widgets::badge_button(ui, "Not now", None).clicked() {
                self.no_notes.insert(p.id);
            }
        });
    }

    /// What's new in a release: the entries for this system, each a link,
    /// and the full notes online and on disk.
    fn notes_card(&mut self, ui: &mut Ui, n: &release_notes::Notes) {
        let t = Tokens::get(ui.ctx());
        Frame::new().fill(t.bg).stroke(t.hairline()).inner_margin(Margin::same(14)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                widgets::tag(ui, "what's new", t.accent, t.invert_fg);
                ui.label(RichText::new(&n.release).family(theme::semibold()).size(16.0).color(t.ink_strong));
            });
            ui.add_space(4.0);
            ui.label(RichText::new(format!("From the {}.", n.source)).size(12.5).color(t.muted));
            if let Some(c) = &n.caveat {
                ui.label(RichText::new(c).size(12.5).italics().color(t.warn));
            }
            if !n.entries.is_empty() {
                ui.add_space(8.0);
                widgets::hud(ui, &format!("{} of {} entries concern this system", n.entries.len(), n.total), t.faint);
                ui.add_space(4.0);
                for e in &n.entries {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let link = ui.add(egui::Link::new(RichText::new(&e.title).size(13.5).color(t.ink)));
                        if link.on_hover_text(&e.link).clicked() {
                            ui.ctx().open_url(egui::OpenUrl::new_tab(&e.link));
                        }
                        ui.label(RichText::new(format!("· {}", e.why)).size(12.0).color(t.faint));
                    });
                }
            }
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if widgets::badge_button(ui, "Read all online ↗", None).on_hover_text(&n.online).clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(&n.online));
                }
                if let Some(local) = &n.local {
                    if widgets::badge_button(ui, "Open the copy on this machine", None).on_hover_text(local).clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(format!("file://{local}")));
                    }
                }
            });
        });
    }

    /// A question from the running change, e.g. a package conflict. It can't
    /// be dismissed: the change waits for the answer, and cancelling is one
    /// of the choices.
    fn question_dialog(&mut self, ctx: &egui::Context, asked: &Asked) {
        let t = Tokens::get(ctx);
        let q = &asked.question;
        if self.choice.0 != asked.id {
            let default = q.choices.iter().position(|c| c.default).unwrap_or(q.choices.len().saturating_sub(1));
            self.choice = (asked.id, default);
        }
        let modal = egui::Modal::new(egui::Id::unique("question").with(asked.id))
            .frame(Frame::new().fill(t.bg).stroke(Stroke::new(1.0, t.line_strong)).shadow(theme::shadow(&t)).inner_margin(theme::PAD as i8));
        modal.show(ctx, |ui| {
            ui.set_width(560.0);
            ui.label(RichText::new(&q.title).font(FontId::new(22.0, theme::display())).color(t.ink_strong));
            if let Some(deadline) = asked.deadline {
                let left = deadline.saturating_duration_since(std::time::Instant::now()).as_secs();
                ui.label(RichText::new(format!("Without an answer, this is undone in {left} s.")).size(13.5).strong().color(t.risk(Risk::Dangerous)));
                ui.ctx().request_repaint_after(Duration::from_millis(250));
            }
            ui.add_space(8.0);
            if !q.text.is_empty() {
                Frame::new().fill(t.sunken).inner_margin(Margin::symmetric(10, 8)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                        ui.label(RichText::new(&q.text).family(theme::mono()).size(12.5).color(t.ink));
                    });
                });
                ui.add_space(12.0);
            }
            for (i, c) in q.choices.iter().enumerate() {
                ui.radio_value(&mut self.choice.1, i, RichText::new(&c.label).size(13.5).color(t.ink));
                ui.add_space(2.0);
            }
            ui.add_space(12.0);
            if widgets::button(ui, "Continue", Kind::Primary, 120.0).clicked() {
                if let Some(c) = q.choices.get(self.choice.1) {
                    self.acts.push(Act::Answer(asked.id, c.value.clone()));
                }
            }
        });
    }

    fn form_dialog(&mut self, ctx: &egui::Context) {
        let Some(form) = &mut self.form else { return };
        let t = Tokens::get(ctx);
        let modal = egui::Modal::new(egui::Id::unique("form").with(form.spec.id))
            .frame(Frame::new().fill(t.bg).stroke(Stroke::new(1.0, t.line_strong)).shadow(theme::shadow(&t)).inner_margin(theme::PAD as i8));
        let mut submit = false;
        let mut close = false;
        let resp = modal.show(ctx, |ui| {
            ui.set_width(460.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                ui.label(RichText::new(form.spec.title).font(FontId::new(22.0, theme::display())).color(t.ink_strong));
                widgets::badge(ui, form.spec.risk.label(), t.risk(form.spec.risk));
            });
            ui.add_space(4.0);
            ui.label(RichText::new(form.spec.description).size(13.0).color(t.muted));
            ui.add_space(14.0);
            for (i, p) in form.spec.params.iter().enumerate() {
                let label = format!("{}{}", p.name.replace('_', " "), if p.required { "" } else { " · optional" });
                widgets::hud(ui, &label, t.faint);
                ui.add_space(2.0);
                match p.kind {
                    ParamKind::Bool => {
                        let mut on = form.values[i] == "true";
                        if ui.checkbox(&mut on, RichText::new(p.help).color(t.ink)).changed() {
                            form.values[i] = on.to_string();
                        }
                    }
                    ParamKind::Choice(opts) => {
                        egui::ComboBox::from_id_salt(("choice", p.name)).selected_text(form.values[i].clone()).width(220.0).show_ui(ui, |ui| {
                            for o in opts {
                                ui.selectable_value(&mut form.values[i], (*o).to_owned(), *o);
                            }
                        });
                        ui.label(RichText::new(p.help).size(12.0).color(t.faint));
                    }
                    ParamKind::Text | ParamKind::Integer => {
                        let field = if p.multiline {
                            egui::TextEdit::multiline(&mut form.values[i]).desired_rows(6)
                        } else {
                            egui::TextEdit::singleline(&mut form.values[i]).password(p.secret)
                        };
                        let edit = ui.add(field.desired_width(f32::INFINITY).margin(vec2(10.0, 8.0)));
                        if i == 0 && !ui.ctx().memory(|m| m.has_focus(edit.id)) && form.values[i].is_empty() {
                            edit.request_focus();
                        }
                        if !p.multiline && edit.lost_focus() && ui.input(|inp| inp.key_pressed(egui::Key::Enter)) {
                            submit = true;
                        }
                        // The values the system knows (time zones): typing
                        // filters them, a click fills the field.
                        let matches = form.matches(i, 8);
                        if !matches.is_empty() {
                            Frame::new().fill(t.sunken).stroke(t.hairline()).inner_margin(Margin::symmetric(4, 4)).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.spacing_mut().item_spacing.y = 0.0;
                                for m in matches {
                                    let row = ui.add(
                                        egui::Button::new(RichText::new(&m).size(13.0).color(t.ink))
                                            .frame(false)
                                            .min_size(vec2(ui.available_width(), 24.0)),
                                    );
                                    if row.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                        form.values[i] = m;
                                    }
                                }
                            });
                            ui.add_space(4.0);
                        }
                        ui.label(RichText::new(p.help).size(12.0).color(t.faint));
                    }
                }
                ui.add_space(10.0);
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                // Reads don't need reviewing: the button says what happens.
                let go = if form.spec.risk == Risk::Read { form.spec.title } else { "Review" };
                if widgets::button(ui, go, Kind::Primary, 120.0).clicked() {
                    submit = true;
                }
                if widgets::button(ui, "Cancel", Kind::Secondary, 0.0).clicked() {
                    close = true;
                }
            });
        });
        if submit {
            if let Some(f) = self.form.take() {
                f.submit(&self.session);
            }
        } else if close || resp.should_close() {
            self.form = None;
        }
    }
}

/// How long a greeting request takes to rise into place, and how long the
/// next one waits after the one before.
const CHIP_RISE_SECS: f32 = 0.45;
const CHIP_STAGGER: f32 = 0.09;
/// How far below its place a request starts.
const CHIP_RISE_PX: f32 = 14.0;

/// Where a greeting request is `t` seconds into its entrance: how far below
/// its place (overshooting a little before it settles) and how visible.
/// Mostly motion: it is fully visible a third of the way up.
fn chip_entrance(t: f32) -> (f32, f32) {
    let p = (t / CHIP_RISE_SECS).clamp(0.0, 1.0);
    // Ease out with a slight overshoot ("back").
    let (c1, q) = (1.70158, p - 1.0);
    let eased = 1.0 + (c1 + 1.0) * q * q * q + c1 * q * q;
    ((1.0 - eased) * CHIP_RISE_PX, (p * 3.0).min(1.0))
}

/// Terminal commands, one per line, with a Geeko-green prompt.
fn shell_block(ui: &mut Ui, cmds: &[String]) {
    if cmds.is_empty() {
        return;
    }
    let t = Tokens::get(ui.ctx());
    Frame::new().fill(t.sunken).inner_margin(Margin::symmetric(10, 7)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
            // "copied" stays for a moment after a click, per block.
            let id = ui.scope_id().with(("copy", cmds));
            let now = ui.input(|i| i.time);
            let copied = ui.data(|d| d.get_temp::<f64>(id)).is_some_and(|at| now - at < 1.5);
            if widgets::badge_button(ui, if copied { "copied" } else { "copy" }, None).on_hover_text("Copy the commands").clicked() {
                ui.ctx().copy_text(cmds.join("\n"));
                ui.data_mut(|d| d.insert_temp(id, now));
            }
            if copied {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(300));
            }
            ui.vertical(|ui| {
                for c in cmds {
                    let mut job = egui::text::LayoutJob::default();
                    let font = FontId::new(12.5, theme::mono());
                    job.append("$ ", 0.0, egui::TextFormat { font_id: font.clone(), color: t.accent, ..Default::default() });
                    job.append(c, 0.0, egui::TextFormat { font_id: font, color: t.ink_strong, ..Default::default() });
                    ui.label(job);
                }
            });
        });
    });
}

/// What a change's commands printed: scrollback that follows new lines
/// while it runs (until scrolled up), only the visible rows laid out.
fn log_block(ui: &mut Ui, p: &Plan) {
    let t = Tokens::get(ui.ctx());
    let font = FontId::new(11.5, theme::mono());
    let row = ui.fonts_mut(|f| f.row_height(&font));
    Frame::new().fill(t.sunken).inner_margin(Margin::symmetric(10, 7)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 0.0;
        egui::ScrollArea::vertical().id_salt(("log", p.id)).max_height(row * 12.0).auto_shrink([false, true]).stick_to_bottom(true).show_rows(
            ui,
            row,
            p.log.len(),
            |ui, rows| {
                for line in &p.log[rows] {
                    ui.add(egui::Label::new(RichText::new(line).font(font.clone()).color(t.muted)).truncate());
                }
            },
        );
    });
}

/// What a system update will bring, on its card before it is confirmed:
/// the first packages by name, reboot-needing ones first and marked.
fn update_preview(ui: &mut Ui, p: &Plan) {
    const SHOWN: usize = 8;
    let t = Tokens::get(ui.ctx());
    let u = match &p.preview {
        Preview::None => return,
        Preview::Checking => {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().size(12.0).color(t.muted));
                widgets::hud(ui, "checking what will be updated", t.muted);
            });
            return;
        }
        Preview::Failed(e) => {
            ui.add_space(8.0);
            ui.label(RichText::new(format!("Could not list the updates: {e}")).size(12.5).color(t.warn));
            return;
        }
        Preview::Updates(u) => u,
    };
    ui.add_space(8.0);
    let n = u.packages.len();
    if n == 0 {
        let text = if u.dup {
            "No newer packages in the last repository refresh; zypper dup may still change some."
        } else {
            "Nothing to update, as of the last repository refresh."
        };
        ui.label(RichText::new(text).size(13.0).color(t.ink));
        return;
    }
    let what = if n == 1 { "1 package will be upgraded".to_owned() } else { format!("{n} packages will be upgraded") };
    widgets::hud(ui, &what, t.ink_strong);
    ui.add_space(4.0);
    let rows = |ui: &mut Ui, pkgs: &[yaist_ui::PendingUpdate], salt: &str| {
        egui::Grid::new(("preview", salt, p.id)).num_columns(2).spacing(vec2(12.0, 3.0)).show(ui, |ui| {
            for pkg in pkgs {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.label(RichText::new(&pkg.name).family(theme::medium()).size(13.0).color(t.ink_strong));
                    if pkg.needs_reboot() {
                        widgets::badge(ui, "reboot", t.warn);
                    }
                });
                let to = RichText::new(format!("→ {}", pkg.available)).family(theme::mono()).size(11.5).color(t.muted);
                ui.add(egui::Label::new(to).truncate()).on_hover_text(format!("{} → {} from {}", pkg.installed, pkg.available, pkg.repo));
                ui.end_row();
            }
        });
    };
    rows(ui, &u.packages[..n.min(SHOWN)], "first");
    if n > SHOWN {
        let title = RichText::new(format!("SHOW {} MORE", n - SHOWN)).family(theme::mono()).size(11.0).color(t.faint);
        egui::CollapsingHeader::new(title).id_salt(("preview-more", p.id)).show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt(("preview-scroll", p.id)).max_height(260.0).show(ui, |ui| {
                rows(ui, &u.packages[SHOWN..], "rest");
            });
        });
    }
    let mut notes = Vec::new();
    if u.reboot() {
        notes.push("The kernel or core system packages are among them: reboot afterwards to use them.");
    }
    if u.dup {
        notes.push("zypper dup can also install, remove or switch packages; it asks before removing any.");
    }
    for note in notes {
        ui.add_space(4.0);
        ui.label(RichText::new(note).size(12.5).color(t.warn));
    }
}

fn status_line(ui: &mut Ui, label: &str, color: Color32, msg: &str, msg_color: Color32) {
    ui.horizontal_wrapped(|ui| {
        widgets::badge(ui, label, color);
        if !msg.is_empty() {
            ui.add_space(8.0);
            message_text(ui, msg, 13.0, msg_color);
        }
    });
    copy_rows(ui, msg);
}

/// A message for a wrapping row: `code` in mono, links open, **bold**
/// shows. What's worth copying goes underneath, in copy_rows.
fn message_text(ui: &mut Ui, msg: &str, size: f32, color: Color32) {
    use yaist_ui::markdown::Inline;
    let t = Tokens::get(ui.ctx());
    ui.spacing_mut().item_spacing.x = 0.0;
    for piece in yaist_ui::markdown::inline(msg) {
        match piece {
            Inline::Text(s) => {
                for (part, link) in yaist_ui::split_links(&s) {
                    if link {
                        ui.hyperlink_to(RichText::new(part).size(size), part);
                    } else {
                        ui.label(RichText::new(part).size(size).color(color));
                    }
                }
            }
            Inline::Bold(s) => {
                ui.label(RichText::new(s).size(size).family(theme::semibold()).color(t.ink_strong));
            }
            Inline::Link(label, url) => {
                ui.hyperlink_to(RichText::new(label).size(size), url);
            }
            Inline::Code(code) => {
                ui.label(RichText::new(&code).size(size * 0.95).family(theme::mono()).background_color(t.sunken).color(t.ink_strong));
            }
        }
    }
}

/// The message's `code` values (a user name, a password, a command) and
/// links, one per row with a Copy button, so that each is copied whole.
fn copy_rows(ui: &mut Ui, msg: &str) {
    use yaist_ui::markdown::Inline;
    let mut values: Vec<(String, bool)> = Vec::new();
    for piece in yaist_ui::markdown::inline(msg) {
        let found: Vec<(String, bool)> = match piece {
            Inline::Code(code) => vec![(code, false)],
            Inline::Link(_, url) => vec![(url, true)],
            Inline::Text(s) => yaist_ui::split_links(&s).into_iter().filter(|(_, link)| *link).map(|(u, _)| (u.to_owned(), true)).collect(),
            Inline::Bold(_) => Vec::new(),
        };
        for v in found {
            if !v.0.trim().is_empty() && !values.contains(&v) {
                values.push(v);
            }
        }
    }
    if values.is_empty() {
        return;
    }
    let t = Tokens::get(ui.ctx());
    ui.add_space(6.0);
    for (value, link) in &values {
        let width = ui.available_width();
        Frame::new().fill(t.sunken).inner_margin(Margin::symmetric(10, 5)).show(ui, |ui| {
            ui.set_width(width - 20.0);
            // The value wraps in what the Copy button leaves.
            egui::Sides::new().shrink_left().wrap().show(
                ui,
                |ui| {
                    let text = RichText::new(value).size(12.5).family(theme::mono());
                    if *link {
                        ui.add(egui::Hyperlink::from_label_and_url(text.color(t.accent), value).open_in_new_tab(true));
                    } else {
                        ui.add(egui::Label::new(text.color(t.ink_strong)));
                    }
                },
                |ui| {
                    // "copied" stays for a moment after a click, per value.
                    let id = ui.make_persistent_id(("copy-value", value.as_str()));
                    let now = ui.input(|i| i.time);
                    let copied = ui.data(|d| d.get_temp::<f64>(id)).is_some_and(|at| now - at < 1.5);
                    if widgets::badge_button(ui, if copied { "copied" } else { "copy" }, None).on_hover_text("Copy to the clipboard").clicked() {
                        ui.ctx().copy_text(value.clone());
                        ui.data_mut(|d| d.insert_temp(id, now));
                    }
                    if copied {
                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(300));
                    }
                },
            );
        });
        ui.add_space(3.0);
    }
}

/// A result table in the conversation: the first rows, in mono.
/// A result table in the conversation, with a button per row for each of
/// `actions` (first column, so a narrow conversation still shows them).
/// Which was clicked, on which row.
fn compact_table(ui: &mut Ui, table: &Table, actions: &[yaist_core::ActionSpec]) -> Option<(yaist_core::ActionSpec, usize)> {
    let t = Tokens::get(ui.ctx());
    const MAX: usize = 12;
    let mut clicked = None;
    Frame::new().stroke(t.hairline()).inner_margin(Margin::symmetric(10, 8)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        egui::ScrollArea::horizontal().id_salt(ui.next_auto_id()).show(ui, |ui| {
            let visible: Vec<usize> = (0..table.columns.len()).filter(|&c| !table.is_hidden(c)).collect();
            let n = visible.len() + usize::from(!actions.is_empty());
            egui::Grid::new(ui.next_auto_id()).num_columns(n).spacing(vec2(14.0, 3.0)).show(ui, |ui| {
                if !actions.is_empty() {
                    ui.label("");
                }
                for &c in &visible {
                    widgets::hud(ui, table.columns[c].title, t.faint);
                }
                ui.end_row();
                for (r, row) in table.rows.iter().take(MAX).enumerate() {
                    if !actions.is_empty() {
                        ui.horizontal(|ui| {
                            // Only those this row has the values for (a summary row has none).
                            for a in actions.iter().filter(|a| yaist_ui::row_action_fits(a, table, row)) {
                                if widgets::badge_button(ui, a.title, None).on_hover_text(a.description).clicked() {
                                    clicked = Some((*a, r));
                                }
                            }
                        });
                    }
                    for (c, v) in row.iter().enumerate().filter(|(c, _)| !table.is_hidden(*c)) {
                        let color = if yaist_ui::is_status_column(table.columns[c].key) { t.tone(tone_of(v)) } else { t.ink };
                        let short: String = if v.chars().count() > 40 { v.chars().take(39).chain(['…']).collect() } else { v.clone() };
                        ui.label(RichText::new(short).family(theme::mono()).size(12.0).color(color));
                    }
                    ui.end_row();
                }
            });
        });
        if table.rows.len() > MAX {
            widgets::hud(ui, &format!("… {} more", table.rows.len() - MAX), t.faint);
        } else if table.rows.is_empty() {
            widgets::hud(ui, "nothing", t.faint);
        }
    });
    clicked
}
