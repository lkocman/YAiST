//! What clients render. The backend writes it; the TUI and GUI read it every
//! frame and keep only their own widget state (focus, input text, open form).

use std::time::Duration;

use yaist_core::ask::Question;
use yaist_core::{ActionSpec, Args, Distro, ModuleSpec, Output};

#[derive(Clone, Debug)]
pub enum Panel {
    Loading,
    /// Not loaded: reading it asks for the administrator password, so it
    /// waits for the user to ask (ModuleSpec::overview_needs_admin).
    Locked,
    Ready(Output),
    Failed(String),
}

#[derive(Clone, Debug)]
pub struct ModuleView {
    pub spec: ModuleSpec,
    pub panel: Panel,
    /// Buttons above the table: the module's actions that are neither the
    /// overview nor row actions.
    pub actions: Vec<ActionSpec>,
    pub row_actions: Vec<ActionSpec>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PlanStatus {
    Pending,
    Running,
    Done(String),
    Failed(String),
    Cancelled,
}

/// What a proposed change is about to do, worked out after it was proposed
/// (for now the system update's pending packages).
#[derive(Clone, Debug, Default)]
pub enum Preview {
    #[default]
    None,
    Checking,
    Updates(std::sync::Arc<yaist_modules::UpdatePreview>),
    Failed(String),
}

/// How much of a running change's output a plan keeps.
pub const LOG_LINES: usize = 2000;

/// A proposed change, waiting for the user. Everything shown on the card is
/// rendered from `spec` and `args` by our code, never from model-written text.
#[derive(Clone, Debug)]
pub struct Plan {
    pub id: u64,
    pub spec: ActionSpec,
    pub args: Args,
    pub command: String,
    /// The same change done by hand in a terminal, for learning.
    pub shell: Vec<String>,
    /// What YAiST actually ran (commands and D-Bus calls), once done.
    pub executed: Vec<String>,
    /// What the commands printed, as they ran: the last [`LOG_LINES`] lines.
    /// Shared, as clients copy the state every frame.
    pub log: std::sync::Arc<Vec<String>>,
    /// The whole output on disk, for a bug report (see `session::LOG_DIR`).
    pub log_file: Option<String>,
    pub status: PlanStatus,
    pub from_agent: bool,
    pub preview: Preview,
}

#[derive(Clone, Debug)]
pub enum Entry {
    User(String),
    /// A command the user ran, typed or via a panel.
    Command(String),
    /// A read action the agent ran on its own.
    AgentRan {
        command: String,
        shell: Vec<String>,
        ok: bool,
    },
    Assistant {
        /// Empty when the model only used tools (a plan card follows):
        /// clients then show just the time.
        text: String,
        /// From the request to this reply ("took 8.2 s").
        elapsed: Duration,
        /// How fast the model was, for whoever looks closer (a tooltip):
        /// "prompt 412 tokens at 95 tok/s · answer 38 tokens at 9.1 tok/s".
        speed: Option<String>,
    },
    Plan(Plan),
    Result {
        title: String,
        /// The action that produced this: a table offers that module's row
        /// actions on its rows (Use this mirror on the mirror list).
        action: &'static str,
        /// The terminal equivalent of what produced this.
        shell: Vec<String>,
        output: Output,
    },
    Error(String),
    Notice(String),
    /// What's new in a release for this system: entries picked by our code,
    /// with links; a summary may follow as an Assistant entry.
    Notes(yaist_modules::release_notes::Notes),
}

/// A question from a running change (a package conflict, a license),
/// waiting for the user's answer.
#[derive(Clone, Debug)]
pub struct Asked {
    pub id: u64,
    pub question: Question,
    /// When the change stops waiting and takes the default ("Keep this
    /// setup?" after a network change): clients count down to it.
    pub deadline: Option<std::time::Instant>,
}

/// The result of the background update check.
#[derive(Clone, Debug)]
pub enum UpdateStatus {
    Checking,
    Known { packages: usize, security: usize, flatpaks: usize, flatpak_tracked: bool, reboot: bool, checked: std::time::Instant },
    Failed(String),
}

impl UpdateStatus {
    /// Updates waiting (packages, security patches), if known.
    pub fn pending(&self) -> Option<(usize, usize)> {
        match self {
            UpdateStatus::Known { packages, security, .. } => Some((*packages, *security)),
            _ => None,
        }
    }

    /// Installed changes wait for a reboot.
    pub fn reboot_needed(&self) -> bool {
        matches!(self, UpdateStatus::Known { reboot: true, .. })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum LlmStatus {
    Checking,
    /// `cpu`: no usable discrete GPU, so the model runs on the processor,
    /// more slowly. The UI says so next to the model name.
    Ready {
        name: String,
        cpu: bool,
    },
    Offline,
}

pub struct State {
    pub distro: Distro,
    pub modules: Vec<ModuleView>,
    pub selected: usize,
    pub conversation: Vec<Entry>,
    /// What the backend is doing, e.g. "Thinking…".
    pub busy: Option<String>,
    pub llm: LlmStatus,
    pub llm_url: String,
    pub updates: UpdateStatus,
    /// Where this Leap stands in its line, once get.opensuse.org answered:
    /// a newer release puts up the new-release banner.
    pub release: Option<yaist_modules::LatestRelease>,
    /// Whether the system can be rolled back (snapper set up, btrfs): shown
    /// on the Snapshots panel and before upgrades. Read again when a panel
    /// loads and after every change.
    pub snapshots: yaist_core::snapshot::Readiness,
    pub question: Option<Asked>,
    /// The GUI's text size (1.0 normal); `None` where the terminal decides.
    pub text_size: Option<f32>,
    /// `/demo` is on: clients show a bar saying nothing changes, with the
    /// step and Back / Next / Exit.
    pub demo: Option<DemoBar>,
    /// A long change (an upgrade, a system update) finished: a banner at
    /// the top of the conversation, until dismissed, so nobody has to
    /// scroll to its card to find out.
    pub finished: Option<FinishedBanner>,
}

/// What the finished banner says.
#[derive(Clone, Debug, PartialEq)]
pub struct FinishedBanner {
    pub title: String,
    pub detail: String,
    /// It worked (green); else it failed (red, see its card).
    pub ok: bool,
    /// Offer Reboot: the change needs one to take effect.
    pub reboot: bool,
}

/// What the demo bar shows (see [`crate::demo`]).
#[derive(Clone, Debug, PartialEq)]
pub struct DemoBar {
    /// The stop's title, or the scene's name for `/demo <scene>`.
    pub title: String,
    /// Which stop of the demo (from 0) and how many there are; `None` for a
    /// single scene.
    pub step: Option<(usize, usize)>,
    /// Plays by itself: the bar offers Pause, else Play.
    pub playing: bool,
    /// Changes really run: only in a throwaway container (`YAIST_DEMO_LIVE`).
    pub live: bool,
    /// When the demo will be over, about, while it plays to the end (not
    /// paused, not looping): the bar counts down to it.
    pub ends_at: Option<std::time::Instant>,
}

impl State {
    pub fn pending_plan(&self) -> Option<&Plan> {
        self.conversation.iter().rev().find_map(|e| match e {
            Entry::Plan(p) if p.status == PlanStatus::Pending => Some(p),
            _ => None,
        })
    }

    pub fn plan_mut(&mut self, id: u64) -> Option<&mut Plan> {
        self.conversation.iter_mut().rev().find_map(|e| match e {
            Entry::Plan(p) if p.id == id => Some(p),
            _ => None,
        })
    }

    pub fn module_index(&self, id: &str) -> Option<usize> {
        self.modules.iter().position(|m| m.spec.id == id)
    }
}
