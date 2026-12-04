//! The client model shared by the YAiST TUI and GUI: same modules, same
//! panels, same plan cards, same conversation. A feature added here shows up
//! in both.

/// The name users see. YaST with AI inside; commands and crates stay `yaist`.
pub const NAME: &str = "YAiST";

/// The wordmark, piece by piece: (text, in the accent colour).
pub const WORDMARK: [(&str, bool); 3] = [("YA", false), ("i", true), ("ST", false)];

pub mod complete;
pub mod demo;
pub mod desktop_theme;
pub mod markdown;
pub mod palette;
mod session;
mod state;
pub mod text_size;
pub mod welcome;

pub use session::{Cmd, Session};
pub use state::{Asked, DemoBar, Entry, FinishedBanner, LlmStatus, ModuleView, Panel, Plan, PlanStatus, Preview, State, UpdateStatus};
/// What's new in a release, for [`Cmd::WhatsNew`] and its card.
pub use yaist_modules::release_notes;
pub use yaist_modules::{LatestRelease, PendingUpdate, UpdatePreview};

/// The action behind "Install updates": `zypper update` on Leap, `zypper dup`
/// on rolling releases, transactional-update on immutable systems.
pub const UPDATE_ACTION: &str = "packages.update_system";

/// Upgrades and migrations; the new-release banner proposes it with
/// `target=leap:<version>`.
pub const MIGRATE_ACTION: &str = "upgrade.migrate";

/// "Install security updates only" (Leap: zypper patch --category security).
pub const SECURITY_ACTION: &str = "packages.install_security";

/// The action behind "Report a problem…".
pub const REPORT_ACTION: &str = yaist_modules::report::REPORT.id;

/// How urgent the update state is, for colouring the badge and banner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateLevel {
    Unknown,
    UpToDate,
    Available,
    Security,
}

/// Shown next to the model name when it runs on the processor (no usable
/// discrete GPU); see the AI assistant chapter of the handbook.
pub const CPU_MODE_BADGE: &str = "cpu mode · slower";
pub const CPU_MODE_TIP: &str = "No usable discrete GPU, so the model runs on the processor. \
Replies take a few seconds, the first one up to half a minute. \
On NVIDIA cards, AI assistant → Set up installs the driver that makes the GPU usable.";

/// How to start the local model here: the service from yaist-offline, the
/// podman script the yaist package ships, or the one in a source checkout.
pub fn llm_start_hint() -> &'static str {
    if std::path::Path::new("/usr/lib/systemd/system/yaist-llm.service").exists() {
        "sudo systemctl enable --now yaist-llm (if it is enabled already: systemctl status yaist-llm)"
    } else if std::path::Path::new("/usr/libexec/yaist/llm-server.sh").exists() {
        "/usr/libexec/yaist/llm-server.sh"
    } else {
        "scripts/llm-server.sh"
    }
}

/// The reboot reminder, when installed changes wait for one: (headline, detail).
pub fn reboot_notice(u: &UpdateStatus, transactional: bool) -> Option<(String, String)> {
    u.reboot_needed().then(|| {
        let detail = if transactional {
            "Changes were installed into a new snapshot. It becomes the running system after a reboot; until then nothing has changed."
        } else {
            "A new kernel or core libraries were installed. Reboot to start using them."
        };
        ("Reboot to finish".to_owned(), detail.to_owned())
    })
}

pub const REBOOT_ACTION: &str = "system.reboot";

/// The new-release banner, when a newer release of the Leap this machine
/// runs is out and it can take it: (version, headline, detail).
pub fn release_notice(release: Option<&yaist_modules::LatestRelease>, transactional: bool) -> Option<(String, String, String)> {
    let l = release?;
    let v = l.offer()?;
    let how = if transactional {
        "It goes into a new snapshot: the system you run stays as it is until you reboot."
    } else {
        "It takes a while: a snapshot is taken first, repositories that may not work there are disabled, and you reboot at the end."
    };
    Some((
        v.to_owned(),
        format!("{} {v} is available", l.line),
        format!("A newer release of what you run: the same experience with newer software. {how}"),
    ))
}

/// The `upgrade.migrate` arguments for moving to Leap `version`.
pub fn migrate_args(version: &str) -> serde_json::Map<String, serde_json::Value> {
    let mut raw = serde_json::Map::new();
    raw.insert("target".into(), serde_json::Value::String(format!("leap:{version}")));
    raw
}

/// Text for the update banner and badge: (level, badge, headline, detail).
/// On transactional systems updates go into a new snapshot, and the text
/// says so.
pub fn update_summary(u: &UpdateStatus, transactional: bool) -> (UpdateLevel, String, String, String) {
    let ago = |checked: &std::time::Instant| match checked.elapsed().as_secs() / 60 {
        0 => "Checked just now".to_owned(),
        1 => "Checked a minute ago".to_owned(),
        m => format!("Checked {m} minutes ago"),
    };
    let how = if transactional { " They install into a new snapshot; reboot to use it." } else { "" };
    match u {
        UpdateStatus::Checking => (UpdateLevel::Unknown, "checking updates".into(), "Checking for updates…".into(), String::new()),
        UpdateStatus::Failed(e) => (UpdateLevel::Unknown, "updates unknown".into(), "Could not check for updates".into(), e.clone()),
        UpdateStatus::Known { packages: 0, security: 0, flatpaks: 0, flatpak_tracked, checked, .. } => (
            UpdateLevel::UpToDate,
            "up to date".into(),
            "Your system is up to date".into(),
            format!("{}{}, from the last repository refresh", if *flatpak_tracked { "Packages and Flatpak apps. " } else { "" }, ago(checked)),
        ),
        UpdateStatus::Known { packages, security, flatpaks, checked, .. } => {
            let plural = |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
            // RPM and Flatpak apart: what the updates are, in plain words.
            let what = match (*packages, *flatpaks) {
                (p, 0) => plural(p, "package", "packages"),
                (0, f) => plural(f, "Flatpak app", "Flatpak apps"),
                (p, f) => format!("{} and {}", plural(p, "package", "packages"), plural(f, "Flatpak app", "Flatpak apps")),
            };
            let total = packages + flatpaks;
            if *security > 0 {
                // Leap counts security fixes as patches, which can cover
                // several packages each, so both numbers are given as such.
                let headline = plural(*security, "security patch pending", "security patches pending");
                let badge = format!("{total} updates · {security} security");
                let detail = format!("{what} can be updated, some of them security fixes: install them soon.{how} {}.", ago(checked));
                (UpdateLevel::Security, badge, headline, detail)
            } else {
                let headline = plural(total, "update available", "updates available");
                (UpdateLevel::Available, format!("{total} updates"), headline, format!("{what}: bug fixes and improvements.{how} {}.", ago(checked)))
            }
        }
    }
}

use yaist_core::{ActionSpec, Output, Table};

/// What a status cell means, so both clients colour it the same way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Good,
    Warn,
    Bad,
    Faint,
    Plain,
}

pub fn tone_of(value: &str) -> Tone {
    match value {
        "active" | "running" | "enabled" | "yes" | "on" | "installed" | "enforcing" | "idle" | "printing" | "ready" | "ok" => Tone::Good,
        "failed" | "masked" | "broken" | "security" | "critical" => Tone::Bad,
        "activating" | "deactivating" | "reloading" | "permissive" | "missing" | "rc" | "beta" | "alpha" | "important" | "check" | "reboot"
        | "legacy" => Tone::Warn,
        "inactive" | "dead" | "disabled" | "no" | "off" | "static" | "-" | "available" | "exited" | "indirect" | "optional" | "not needed"
        | "not available" => Tone::Faint,
        _ => Tone::Plain,
    }
}

/// Why a panel that waits for the administrator password needs it, in a
/// line under the button (ModuleSpec::overview_needs_admin).
pub fn locked_reason(module: &str) -> Option<&'static str> {
    match module {
        "troubleshoot" => {
            Some("The kernel log and the system journal are readable by administrators only. Reading them changes nothing on your system.")
        }
        _ => None,
    }
}

/// `line` cut into text and web links (`true`), for clients that can make
/// links clickable: knowledge base threads, the assistant's answers.
/// Punctuation right after a link stays text.
pub fn split_links(line: &str) -> Vec<(&str, bool)> {
    let mut out = Vec::new();
    let mut rest = line;
    while let Some(start) = ["https://", "http://"].iter().filter_map(|p| rest.find(p)).min() {
        let len = rest[start..].find(char::is_whitespace).unwrap_or(rest.len() - start);
        let url = rest[start..start + len].trim_end_matches(['.', ',', ';', ':', ')', '!', '?', '"', '\'']);
        if start > 0 {
            out.push((&rest[..start], false));
        }
        out.push((url, true));
        rest = &rest[start + url.len()..];
    }
    if !rest.is_empty() {
        out.push((rest, false));
    }
    out
}

/// Columns whose values are states and get a badge.
pub fn is_status_column(key: &str) -> bool {
    matches!(key, "active" | "sub" | "enabled" | "is_admin" | "setting" | "status" | "category" | "severity")
}

/// Whether a failed plan is worth a report at all: not when YAiST refused
/// before running anything (wrong input: a group that doesn't exist), and
/// not when the user cancelled.
pub fn reportable(plan: &Plan) -> bool {
    let PlanStatus::Failed(error) = &plan.status else { return false };
    let cancelled = ["cancelled", "authentication was cancelled"].iter().any(|c| error.starts_with(c));
    !plan.executed.is_empty() && !cancelled && plan.spec.id != REPORT_ACTION && !held_by_packagekit(plan)
}

/// Whether the plan failed because PackageKit held the zypper lock: then
/// the card offers to stop or remove it (and Retry), not a bug report.
pub fn held_by_packagekit(plan: &Plan) -> bool {
    let PlanStatus::Failed(error) = &plan.status else { return false };
    let tail = &plan.log[plan.log.len().saturating_sub(SUGGESTION_LOG_LINES)..];
    yaist_modules::packagekit::holds_the_lock(error, &tail.join("\n"))
}

/// Row actions a result table in the conversation offers on its rows, per
/// action that produced the table: (producer, row action). Chosen one by
/// one: a package search has the columns for Update too, which makes no
/// sense for what isn't installed, and a plain repository list shouldn't
/// put Remove next to the distribution's repositories.
pub const RESULT_ROW_ACTIONS: &[(&str, &str)] = &[
    (yaist_modules::mirrors::FIND.id, yaist_modules::mirrors::USE_MIRROR.id),
    ("repos.clean_up", "repos.disable"),
    ("repos.clean_up", "repos.remove"),
    ("containers.clean_up", "containers.remove"),
    ("knowledge.topics", "knowledge.theme"),
    ("snapshots.space", "snapshots.delete"),
    ("troubleshoot.crashes", "troubleshoot.crash_info"),
    ("selinux.check_labels", "selinux.restore_labels"),
];

/// The ways out when PackageKit holds the zypper lock, as action ids:
/// stop and mask it (it stays installed), or remove it.
pub const PACKAGEKIT_WAYS_OUT: [&str; 2] = [yaist_modules::packagekit::STOP.id, yaist_modules::packagekit::REMOVE.id];

/// The snapshot taken before an upgrade, switching to Packman's codecs or
/// back to openSUSE's packages, as the log says (`==> snapshot N taken
/// before the change`): where a rollback goes back to.
pub fn snapshot_before(plan: &Plan) -> Option<u32> {
    const WITH_SNAPSHOT: &[&str] = &["media.packman_codecs", "media.opensuse_codecs", "packages.switch_to_opensuse"];
    if plan.spec.module() != "upgrade" && !WITH_SNAPSHOT.contains(&plan.spec.id) {
        return None;
    }
    plan.log.iter().find_map(|l| l.strip_prefix("==> snapshot ")?.strip_suffix(" taken before the change")?.parse().ok())
}

/// How the helper judged an upgrade (`==> verdict: …`): unchanged,
/// incomplete, migrated or migrated-with-warnings.
pub fn verdict(plan: &Plan) -> Option<&str> {
    plan.log.iter().rev().find_map(|l| l.strip_prefix("==> verdict: "))
}

/// The distribution's short name for "Report a … bug": Leap, Tumbleweed,
/// Slowroll, MicroOS, Aeon, Kalpa.
pub fn distro_short(d: &yaist_core::Distro) -> &'static str {
    match d.id.as_str() {
        "opensuse-leap" => "Leap",
        "opensuse-microos" => "MicroOS",
        "opensuse-aeon" => "Aeon",
        "opensuse-kalpa" => "Kalpa",
        _ if d.id.contains("slowroll") || d.pretty.contains("Slowroll") => "Slowroll",
        "opensuse-tumbleweed" => "Tumbleweed",
        _ => "openSUSE",
    }
}

/// Whether a pending upgrade would be refused for want of a snapshot to
/// roll back to (see upgrade.rs's snapshot_gate): the plan card then offers
/// to set snapshots up first, or to go ahead without one on purpose,
/// instead of Confirm. Continuing an interrupted upgrade isn't held up.
pub fn blocked_by_snapshots(plan: &Plan, d: &yaist_core::Distro, r: &yaist_core::snapshot::Readiness) -> bool {
    if !matches!(plan.spec.id, "upgrade.migrate" | "upgrade.to_sle") || plan.args.bool("without_snapshot") || r.can_roll_back() {
        return false;
    }
    let slowroll = d.id.contains("slowroll") || d.pretty.contains("Slowroll");
    let continuing = match plan.args.str("target") {
        "dup" => true,
        "tumbleweed" => d.id == "opensuse-tumbleweed" && !slowroll,
        "slowroll" => slowroll,
        t => t.strip_prefix("leap:") == Some(d.version.as_str()),
    };
    plan.spec.id == "upgrade.to_sle" || !continuing
}

/// The raw arguments of `plan` with `without_snapshot` set: the same
/// upgrade, asked for again without a snapshot.
pub fn without_snapshot_args(plan: &Plan) -> serde_json::Map<String, serde_json::Value> {
    let mut raw = plan.args.0.clone();
    raw.insert("without_snapshot".into(), serde_json::Value::Bool(true));
    raw
}

/// The latest "what's new" card for `release` in the conversation, with the
/// summary that followed it; empty when it wasn't shown.
pub fn told_before(conversation: &[Entry], release: &str) -> Vec<Entry> {
    let Some(i) = conversation.iter().rposition(|e| matches!(e, Entry::Notes(n) if n.release == release)) else { return Vec::new() };
    let mut out = vec![conversation[i].clone()];
    if let Some(summary @ Entry::Assistant { .. }) = conversation.get(i + 1) {
        out.push(summary.clone());
    }
    out
}

/// How much of a failed change's output the report suggestion looks at.
const SUGGESTION_LOG_LINES: usize = 200;

/// Where a failed plan most likely belongs ("opensuse", "yaist", "none" for
/// no one's bug, "unsure"), and why, from its error and the end of its
/// output.
pub fn report_suggestion(plan: &Plan) -> (&'static str, &'static str) {
    let error = match &plan.status {
        PlanStatus::Failed(e) => e.as_str(),
        _ => "",
    };
    let tail = &plan.log[plan.log.len().saturating_sub(SUGGESTION_LOG_LINES)..];
    yaist_modules::report::suggest(error, &tail.join("\n"))
}

/// How much of a failed change's output goes into a report; the link has
/// room for little, and report.rs shortens the middle if needed.
const REPORT_LOG_LINES: usize = 30;

/// Arguments for a problem report about a failed plan, from what our code
/// knows: what was asked, what YAiST ran and the error. The user chose where
/// it goes and completes the rest on the report page.
pub fn report_args(plan: &Plan, target: &str) -> Option<serde_json::Map<String, serde_json::Value>> {
    let PlanStatus::Failed(error) = &plan.status else { return None };
    let first = error.lines().next().unwrap_or("").chars().take(80).collect::<String>();
    let mut observation = format!("YAiST action: {}\n", plan.command);
    if !plan.executed.is_empty() {
        observation.push_str(&format!("\nYAiST ran:\n```\n{}\n```\n", plan.executed.join("\n")));
    }
    observation.push_str(&format!("\nIt failed with:\n```\n{error}\n```"));
    // What the commands printed last says most; the whole of it is on disk.
    if !plan.log.is_empty() {
        let tail = &plan.log[plan.log.len().saturating_sub(REPORT_LOG_LINES)..];
        observation.push_str(&format!("\n\nOutput (last {} lines):\n```\n{}\n```", tail.len(), tail.join("\n")));
    }
    if let Some(f) = &plan.log_file {
        observation.push_str(&format!("\n\nThe full output is in {f} (please attach it)."));
    }
    Some(
        [("target", target.to_owned()), ("title", format!("{} fails: {first}", plan.spec.title)), ("observation", observation)]
            .into_iter()
            .map(|(k, v)| (k.to_owned(), serde_json::Value::String(v)))
            .collect(),
    )
}

/// Raw arguments for a row action, taken from the row's matching columns.
/// Whether a row action fits this row: every required parameter that comes
/// from a column has a value there. A table can mix kinds of rows (the
/// updates: patches, packages, Flatpak apps), each with its own actions.
pub fn row_action_fits(spec: &ActionSpec, table: &Table, row: &[String]) -> bool {
    spec.params.iter().filter(|p| p.required).all(|p| table.cell(row, p.name).is_none_or(|v| !v.is_empty())) && offered(spec, table, row)
}

use yaist_core::OFFERS;

/// Whether the row offers the action, when the table says (OFFERS).
fn offered(spec: &ActionSpec, table: &Table, row: &[String]) -> bool {
    let Some(i) = table.columns.iter().position(|c| c.key == OFFERS) else { return true };
    let names = |r: &[String]| r.get(i).is_some_and(|v| v.split_whitespace().any(|a| a == spec.id));
    names(row) || !table.rows.iter().any(|r| names(r))
}

pub fn row_args(spec: &ActionSpec, table: &Table, row: &[String]) -> serde_json::Map<String, serde_json::Value> {
    let mut raw = serde_json::Map::new();
    for p in spec.params {
        if let Some(v) = table.cell(row, p.name) {
            raw.insert(p.name.to_owned(), serde_json::Value::String(v.to_owned()));
        }
    }
    raw
}

pub use yaist_modules::selinux::{
    active as security_framework, apparmor_counts, boolean_list as selinux_booleans, unavailable as security_unavailable,
    Active as SecurityFramework, State as SelinuxState, SET_UP as SELINUX_SET_UP, USE_APPARMOR,
};

/// How long the assistant took, as its replies show it: "took 4.2 s",
/// whole seconds from 10 s up ("took 100 s").
pub fn took(d: std::time::Duration) -> String {
    let s = d.as_secs_f32();
    if s < 10.0 {
        format!("took {s:.1} s")
    } else {
        format!("took {} s", s.round() as u64)
    }
}

/// SELinux's state for its switch: the system's, or the one a demo scene
/// pretends (`/demo` or `YAIST_DEMO_SCENE`, for screenshots: the kernel
/// can't be changed from a container).
pub fn selinux_state() -> SelinuxState {
    match crate::demo::pretended().as_deref() {
        Some("selinux-not-set-up") => SelinuxState::NotSetUp(
            "This system boots with AppArmor. SELinux → Set up SELinux moves it to SELinux (the SELinux pattern and the kernel options security=selinux selinux=1).".into(),
        ),
        Some("selinux-permissive") => SelinuxState::Permissive { until_reboot: true },
        _ => yaist_modules::selinux::state(),
    }
}

/// The row actions that go with this table: those taking at least one
/// parameter from its columns (a module's tables can differ, like the
/// updates: patches on Leap, packages on rolling releases).
pub fn row_actions_for(actions: &[ActionSpec], table: &Table) -> Vec<ActionSpec> {
    let named = |a: &ActionSpec| table.rows.iter().any(|r| table.cell(r, OFFERS).is_some_and(|v| v.split_whitespace().any(|id| id == a.id)));
    actions.iter().filter(|a| a.params.is_empty() || a.params.iter().any(|p| table.has(p.name)) || named(a)).copied().collect()
}

/// The row action a click on the row runs, when the table has just one
/// and it only reads and takes everything from the row (Read theme in the
/// knowledge base): then the row is the button. Changes always keep theirs.
pub fn row_click_action(actions: &[ActionSpec], table: &Table) -> Option<ActionSpec> {
    match actions {
        [a] if a.risk == yaist_core::Risk::Read && row_action_is_direct(a, table) => Some(*a),
        _ => None,
    }
}

/// Results to read like a page, their Markdown shown formatted, and
/// pointed out when they arrive (the conversation widens, scrolls to their
/// start and marks them): the knowledge base's answers.
pub fn is_reading(action: &str) -> bool {
    matches!(action, "knowledge.theme" | "knowledge.search")
}

/// Whether a row action can be proposed straight from the row: every
/// required parameter comes from a column. Otherwise a form opens first.
pub fn row_action_is_direct(spec: &ActionSpec, table: &Table) -> bool {
    spec.params.iter().filter(|p| p.required).all(|p| table.has(p.name))
}

pub fn output_rows(out: &Output) -> usize {
    match out {
        Output::Table(t) => t.rows.len(),
        Output::Facts(f) => f.len(),
        _ => 1,
    }
}

/// A form generated from an action's parameters; both clients edit `values`
/// with their own widgets.
#[derive(Clone, Debug)]
pub struct Form {
    pub spec: ActionSpec,
    /// One per parameter, as text; booleans are "true"/"false".
    pub values: Vec<String>,
    /// The plan this form edits, cancelled when the form is submitted.
    pub replaces: Option<u64>,
    /// Per parameter, the values it usually takes ([`Param::suggest`]),
    /// read once when the form opens.
    pub suggestions: Vec<Vec<String>>,
}

impl Form {
    pub fn new(spec: ActionSpec, prefill: &serde_json::Map<String, serde_json::Value>) -> Self {
        let values = spec
            .params
            .iter()
            .map(|p| match prefill.get(p.name) {
                Some(serde_json::Value::String(s)) => s.clone(),
                Some(v) => v.to_string(),
                None => match p.kind {
                    yaist_core::ParamKind::Choice(opts) => p.default.unwrap_or(opts[0]).to_owned(),
                    _ => p.default.unwrap_or("").to_owned(),
                },
            })
            .map(|v| match v.as_str() {
                "on" | "yes" => "true".to_owned(),
                "off" | "no" => "false".to_owned(),
                _ => v,
            })
            .collect();
        let suggestions = spec.params.iter().map(|p| p.suggest.map(|f| f()).unwrap_or_default()).collect();
        Self { spec, values, replaces: None, suggestions }
    }

    /// Editing an existing plan: start from its arguments.
    pub fn edit(plan: &Plan) -> Self {
        Self { replaces: Some(plan.id), ..Self::new(plan.spec, &plan.args.0) }
    }

    /// Suggested values for parameter `i` matching what is typed, best
    /// first; nothing once the value is one of them.
    pub fn matches(&self, i: usize, max: usize) -> Vec<String> {
        let (Some(all), Some(typed)) = (self.suggestions.get(i), self.values.get(i)) else { return Vec::new() };
        if all.is_empty() || all.iter().any(|v| v == typed) {
            return Vec::new();
        }
        yaist_core::Param::matching(all, typed, max)
    }

    pub fn toggle(&mut self, i: usize) {
        let v = &mut self.values[i];
        *v = if v == "true" { "false".into() } else { "true".into() };
    }

    /// Steps a choice parameter forwards or backwards.
    pub fn cycle(&mut self, i: usize, forward: bool) {
        if let yaist_core::ParamKind::Choice(opts) = self.spec.params[i].kind {
            let cur = opts.iter().position(|o| *o == self.values[i]).unwrap_or(0);
            let next = if forward { (cur + 1) % opts.len() } else { (cur + opts.len() - 1) % opts.len() };
            self.values[i] = opts[next].to_owned();
        }
    }

    pub fn raw(&self) -> serde_json::Map<String, serde_json::Value> {
        self.spec
            .params
            .iter()
            .zip(&self.values)
            .filter(|(p, v)| p.required || !v.trim().is_empty())
            .map(|(p, v)| (p.name.to_owned(), serde_json::Value::String(v.clone())))
            .collect()
    }

    /// Sends the form: cancels the plan it edits and proposes the new one.
    pub fn submit(&self, session: &Session) {
        if let Some(old) = self.replaces {
            session.send(Cmd::Cancel(old));
        }
        session.send(Cmd::Propose { action: self.spec.id, raw: self.raw() });
    }
}

#[cfg(test)]
mod tests {

    /// Every request carries the tool list: it must leave room in the
    /// model's context (32768 tokens by default) for the system prompt, the
    /// conversation and the reply. A new action with a long description
    /// shows up here, not as "request exceeds the available context size".
    #[test]
    fn the_tools_fit_the_context() {
        let tools = yaist_agent::tools(&yaist_modules::registry());
        let tokens = yaist_agent::estimate_tokens(&serde_json::Value::Array(tools).to_string());
        assert!(tokens <= yaist_agent::TOOLS_TOKEN_BUDGET, "the tool list takes about {tokens} tokens, over {}", yaist_agent::TOOLS_TOKEN_BUDGET);
    }

    use super::*;

    #[test]
    fn links_in_text() {
        assert_eq!(split_links("no links"), vec![("no links", false)]);
        assert_eq!(
            split_links("Thread: https://forums.opensuse.org/t/193454, then http://x.org."),
            vec![("Thread: ", false), ("https://forums.opensuse.org/t/193454", true), (", then ", false), ("http://x.org", true), (".", false)]
        );
    }
    use yaist_core::{ActionSpec, Args, Risk};

    fn plan(id: &'static str, log: &[&str]) -> Plan {
        let spec = ActionSpec { id, title: "", description: "", risk: Risk::Dangerous, params: &[] };
        Plan {
            id: 1,
            spec,
            args: Args::default(),
            command: String::new(),
            shell: Vec::new(),
            executed: Vec::new(),
            log: std::sync::Arc::new(log.iter().map(|l| l.to_string()).collect()),
            log_file: None,
            status: PlanStatus::Failed("x".into()),
            from_agent: false,
            preview: Default::default(),
        }
    }

    #[test]
    fn rows_offer_their_next_steps() {
        let reg = yaist_modules::registry();
        let spec = |id: &str| *reg.get(id).unwrap();
        let (kdump, kernel_log, info, collect) =
            (spec("boot.enable_kdump"), spec("troubleshoot.kernel_log"), spec("troubleshoot.crash_info"), spec("troubleshoot.collect"));
        let mut t = Table::new(&[("problem", "Problem"), ("kind", "Kind"), ("_id", ""), ("_boot", ""), (yaist_core::OFFERS, "")]);
        t.push(vec!["Freezes".into(), "freeze".into(), "".into(), "-1".into(), "boot.enable_kdump troubleshoot.kernel_log".into()]);
        t.push(vec!["firefox crashed".into(), "crash".into(), "4242".into(), "".into(), "".into()]);
        let all = row_actions_for(&[info, kdump, kernel_log, collect], &t);
        assert_eq!(all.len(), 4);
        let fits = |r: usize| all.iter().filter(|a| row_action_fits(a, &t, &t.rows[r])).map(|a| a.id).collect::<Vec<_>>();
        assert_eq!(fits(0), ["boot.enable_kdump", "troubleshoot.kernel_log", "troubleshoot.collect"]);
        assert_eq!(fits(1), ["troubleshoot.crash_info", "troubleshoot.collect"]);
        assert!(row_action_is_direct(&info, &t) && row_action_is_direct(&kernel_log, &t));
        assert_eq!(row_args(&kernel_log, &t, &t.rows[0]).get("boot"), Some(&serde_json::Value::String("-1".into())));
    }

    #[test]
    fn rollback_target_from_the_helper_log() {
        let log = ["==> /usr/bin/snapper -c root create …", "==> snapshot 412 taken before the change", "==> /usr/bin/zypper …"];
        assert_eq!(snapshot_before(&plan("upgrade.migrate", &log)), Some(412));
        assert_eq!(snapshot_before(&plan("upgrade.migrate", &["==> /usr/bin/zypper …"])), None);
        assert_eq!(snapshot_before(&plan("media.packman_codecs", &log)), Some(412));
        assert_eq!(snapshot_before(&plan("packages.switch_to_opensuse", &log)), Some(412));
        // Only those offer it; another action's output can't fake one.
        assert_eq!(snapshot_before(&plan("packages.install", &log)), None);
    }

    #[test]
    fn verdict_from_the_helper_log() {
        let log = ["==> warning: %post(foo-2-1.noarch) scriptlet failed, exit status 1", "==> verdict: migrated-with-warnings"];
        assert_eq!(verdict(&plan("upgrade.migrate", &log)), Some("migrated-with-warnings"));
        assert_eq!(verdict(&plan("upgrade.migrate", &["==> /usr/bin/zypper …"])), None);
    }

    #[test]
    fn upgrades_wait_for_snapshots() {
        use yaist_core::snapshot::Readiness;
        let reg = yaist_modules::registry();
        let leap = yaist_core::Distro::from_os_release("ID=\"opensuse-leap\"\nVERSION_ID=\"16.0\"\n", false);
        let upgrade = |target: &str, without: bool| {
            let spec = *reg.get("upgrade.migrate").unwrap();
            let mut raw = serde_json::Map::new();
            raw.insert("target".into(), target.into());
            raw.insert("without_snapshot".into(), without.into());
            Plan { spec, args: spec.validate(&raw).unwrap(), ..plan("upgrade.migrate", &[]) }
        };
        let off = Readiness::CanSetUp { snapper: false, config: false };
        assert!(blocked_by_snapshots(&upgrade("leap:16.1", false), &leap, &off));
        assert!(blocked_by_snapshots(&upgrade("tumbleweed", false), &leap, &Readiness::Unavailable("ext4".into())));
        assert!(!blocked_by_snapshots(&upgrade("leap:16.1", false), &leap, &Readiness::Ready));
        // Said so, or continuing what started already.
        assert!(!blocked_by_snapshots(&upgrade("leap:16.1", true), &leap, &off));
        assert!(!blocked_by_snapshots(&upgrade("leap:16.0", false), &leap, &off));
        let again = without_snapshot_args(&upgrade("leap:16.1", false));
        assert_eq!(again.get("without_snapshot"), Some(&serde_json::Value::Bool(true)));
        assert_eq!(again.get("target"), Some(&serde_json::Value::String("leap:16.1".into())));
    }

    #[test]
    fn a_lone_reading_row_action_is_the_row() {
        let reg = yaist_modules::registry();
        let theme = *reg.get("knowledge.theme").unwrap();
        let mut t = Table::new(&[("title", "Theme"), ("_theme", "")]);
        t.push(vec!["NVIDIA".into(), "nvidia".into()]);
        assert_eq!(row_click_action(&[theme], &t).map(|a| a.id), Some("knowledge.theme"));
        // Two actions, or one that changes something: buttons stay.
        let remove = *reg.get("containers.remove").unwrap();
        assert!(row_click_action(&[theme, theme], &t).is_none());
        let mut boxes = Table::new(&[("name", "Box")]);
        boxes.push(vec!["tw".into()]);
        assert!(row_click_action(&[remove], &boxes).is_none());
        assert!(is_reading("knowledge.theme") && is_reading("knowledge.search") && !is_reading("knowledge.topics"));
    }

    #[test]
    fn the_suggestion_reads_the_output_too() {
        let mut p = plan("upgrade.migrate", &["(1680/1843) Installing: libxshmfence1 [error]", "cpio: write failed - No space left on device"]);
        p.status = PlanStatus::Failed("Installation of libxshmfence1-1.3.2-160100.2.1.x86_64 failed:\nError: Subprocess failed.".into());
        assert_eq!(report_suggestion(&p).0, "none");
        p.log = Default::default();
        assert_eq!(report_suggestion(&p).0, "opensuse");
    }

    #[test]
    fn whats_new_again_repeats_the_card_and_its_summary() {
        let notes = |release: &str| {
            Entry::Notes(release_notes::Notes {
                release: release.into(),
                source: String::new(),
                caveat: None,
                online: String::new(),
                local: None,
                entries: Vec::new(),
                total: 0,
            })
        };
        assert_eq!(took(std::time::Duration::from_millis(4230)), "took 4.2 s");
        assert_eq!(took(std::time::Duration::from_millis(99_600)), "took 100 s");
        let summary = Entry::Assistant { text: "PipeWire".into(), elapsed: std::time::Duration::ZERO, speed: None };
        let conversation = vec![Entry::User("what's new?".into()), notes("Leap 16.1"), summary, Entry::Notice("later".into())];
        let again = told_before(&conversation, "Leap 16.1");
        assert_eq!(again.len(), 2);
        assert!(matches!(&again[1], Entry::Assistant { text, .. } if text == "PipeWire"));
        assert!(told_before(&conversation, "Leap 16.2").is_empty());
    }
}
