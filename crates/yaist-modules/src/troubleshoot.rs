//! Troubleshoot: from "something is broken" to the right logs and the
//! right Bugzilla component. It only reads. The kernel log and the system
//! journal are readable by root alone on openSUSE (a wheel user outside
//! systemd-journal gets "No entries"), so reading them goes through
//! `yaist-helper logs`, one authentication for all the logs an action needs.
//! App crashes (coredumpctl), NetworkManager and PipeWire are read as the
//! user.

use std::collections::BTreeMap;

use anyhow::{anyhow, Context as _, Result};
use serde_json::Value;
use yaist_core::date::local_minute as local_time;
use yaist_core::{validate, ActionSpec, Context, ModuleSpec, Output, Param, Registry, Risk, Table, OFFERS};

use crate::helper;
use crate::report::{self, Report, Target};

/// A kind of problem: what to collect for it and where to report it.
pub struct Kind {
    pub id: &'static str,
    pub title: &'static str,
    /// What Collect gathers, in a few words.
    pub collects: &'static str,
    /// The Bugzilla component, as said to people (see [`component_for`]).
    pub component: &'static str,
}

/// One table for the panel, the forms and the assistant's tool
/// descriptions, so the steps are the same with the assistant off.
macro_rules! kinds {
    ($($id:literal => $title:literal, $collects:literal, $component:literal;)*) => {
        pub const KINDS: &[Kind] = &[$(Kind { id: $id, title: $title, collects: $collects, component: $component },)*];
        const KIND_IDS: &[&str] = &[$($id,)*];
        const KIND_HELP: &str = concat!("The kind of problem: ", $($id, " (", $title, "), ",)* "as listed by troubleshoot.overview");
        const COLLECT_DESCRIPTION: &str = concat!(
            "Collect the logs and facts for one kind of problem, show what was found and save it, with MAC addresses and Wi-Fi network names masked, to ~/yaist-report-<date>.txt for attaching to a bug report. ",
            "Reading the system journal asks for the administrator password; nothing is changed. Kinds:",
            $(" ", $id, " = ", $title, ": ", $collects, ".",)*
        );
        const REPORT_DESCRIPTION: &str = concat!(
            "Open a prefilled openSUSE Bugzilla report for one kind of problem, with the right component (",
            $($id, ": ", $component, "; ",)*
            "). Run troubleshoot.collect for the same kind first: the report asks the user to attach the file it saved, which Bugzilla can't take through a link. Nothing is sent until the user submits it."
        );
    };
}

kinds! {
    "freeze" => "Freezes or hangs", "the previous boot's errors, how it ended and its kernel log; kernel dumps in /var/crash", "Kernel";
    "crash" => "An app crashes", "app crashes of the last 7 days (coredumpctl), details of the newest and the package it belongs to", "the desktop's (GNOME, KDE Applications, Xfce) or Other";
    "graphics" => "Graphics or display", "graphics driver messages from the kernel, graphics cards and drivers (lspci -k), session type, NVIDIA packages", "X.Org, or X11 3rd Party Driver with NVIDIA's driver";
    "sound" => "Sound", "PipeWire's view (wpctl status), sound cards (aplay -l), the PipeWire services, sound messages from the kernel", "Sound";
    "network" => "Network or Wi-Fi", "NetworkManager's state and devices, addresses, routes, DNS, a ping to the router", "Network";
    "boot" => "Won't boot or boots slowly", "the list of boots, failed services, this boot's errors, what took long to start", "Bootloader";
    "suspend" => "Suspend or resume", "the journal around suspending and resuming, this boot and the one before", "Kernel";
    "updates" => "Updates or packages", "the end of the zypper history, zypper's last errors, recently installed packages", "libzypp";
    "selinux" => "SELinux blocks something", "today's SELinux denials (the audit log, else the journal), what audit2why says about them, the SELinux mode and the policy packages", "SELinux";
    "after-update" => "Broken after an update", "the last software change and what failed in it, the boot health check (kernels and their boot files, the EFI system partition, Secure Boot), errors of this boot and the one before", "Other";
    "other" => "Something else", "errors from this boot, failed services, disk space", "Other";
}

fn kind(id: &str) -> &'static Kind {
    KINDS.iter().find(|k| k.id == id).unwrap_or(&KINDS[KINDS.len() - 1])
}

const KIND: Param = Param::choice("kind", KIND_IDS, KIND_HELP);
const BOOT: Param = Param::text("boot", "Which boot: 0 is this one, -1 the one before, and so on").default("0").check(validate::boot_offset);

/// Where to go when something broke with an update: Boot's repair and
/// Snapshots' rollback.
const AFTER_UPDATE_STEPS: &str = "If it started with an update: Boot → Boot overview (/boot overview) says whether the update finished and what is missing; Boot → Repair boot files (/boot repair) rebuilds the initrds and the boot menu; Snapshots (/snapshots list) shows the snapshot taken before the update, and Roll back (/snapshots rollback <number>) returns to it. If the system doesn't start at all, pick that snapshot in the boot menu (Start bootloader from a read-only snapshot) first, then roll back.";

/// Why reading asks for a password, for errors and descriptions.
const WHY_PASSWORD: &str = "the system logs are readable by administrators only; nothing is changed";

const OVERVIEW: ActionSpec = ActionSpec {
    id: "troubleshoot.overview",
    title: "Health check",
    description: "A health check: first what the kernel log of this boot and the one before says went wrong (missing firmware, disk errors, out of memory, crashing programs, graphics card hangs, out-of-tree modules, overheating, USB resets, file system errors), each with what it means and what to do; then the newest app crashes; then each kind of problem: whether the last shutdown was clean and whether kernel crash dumps (kdump) are on, graphics and sound driver errors, the network, failed services, suspends, the last package change, SELinux denials, errors since boot and disk space. Asks for the administrator password, as the system logs are readable by administrators only; nothing is changed.",
    risk: Risk::Read,
    params: &[],
};

const COLLECT: ActionSpec = ActionSpec {
    id: "troubleshoot.collect",
    title: "Collect logs",
    description: COLLECT_DESCRIPTION,
    risk: Risk::Read,
    params: &[KIND, Param::boolean("hide_hostname", "Also replace this computer's name in the saved file")],
};

const EXPLAIN: ActionSpec = ActionSpec {
    id: "troubleshoot.explain_kernel_log",
    title: "What went wrong?",
    description: "Read the kernel log of this boot, and of the one before when it didn't end with a clean shutdown (a freeze), and explain in plain words what known problems it shows: missing firmware, disk read/write errors, the out-of-memory killer, crashing programs (segfaults), graphics card hangs and resets (amdgpu, i915, xe, nouveau, nvidia), kernel errors and lockups, the kernel tainted by an out-of-tree module, overheating, USB devices resetting, file system errors. Each with what to do next. Also says whether kernel crash dumps (kdump) are on. Asks for the administrator password, as the kernel log is readable by administrators only; nothing is changed.",
    risk: Risk::Read,
    params: &[],
};

const CRASHES: ActionSpec = ActionSpec {
    id: "troubleshoot.crashes",
    title: "Crashes",
    description: "List the app crashes of the last 7 days (coredumpctl, the user's own) and kernel dumps in /var/crash. No password needed.",
    risk: Risk::Read,
    params: &[],
};

const CRASH_INFO: ActionSpec = ActionSpec {
    id: "troubleshoot.crash_info",
    title: "Crash details",
    description: "Show one app crash: the stack trace coredumpctl kept and the package the program belongs to. People open it from a crash's row in the health check or the Crashes list; nobody needs to type the process id.",
    risk: Risk::Read,
    params: &[Param::text("id", "Process id of the crash, as listed by troubleshoot.crashes").check(validate::pid)],
};

const KERNEL_LOG: ActionSpec = ActionSpec {
    id: "troubleshoot.kernel_log",
    title: "Kernel log",
    description: "Show the kernel log (what dmesg shows) of this boot or an earlier one. Asks for the administrator password, as the kernel log is readable by administrators only; nothing is changed.",
    risk: Risk::Read,
    params: &[BOOT],
};

const BOOT_LOG: ActionSpec = ActionSpec {
    id: "troubleshoot.boot_log",
    title: "Boot log",
    description: "Show the errors of a boot and how it ended: 0 is this boot, -1 the one before (useful after a freeze or a crash of the whole system). Asks for the administrator password, as the system journal is readable by administrators only; nothing is changed.",
    risk: Risk::Read,
    params: &[BOOT],
};

const REPORT: ActionSpec = ActionSpec {
    id: "troubleshoot.report",
    title: "Report",
    description: REPORT_DESCRIPTION,
    // Like community.report_problem: it only opens a page in the browser.
    risk: Risk::Read,
    params: &[
        KIND,
        Param::text("title", "One line saying what is wrong, e.g. 'No sound after resume'"),
        Param::text("observation", "What happened: what you did and what went wrong").optional().multiline(),
        Param::choice("reproducible", &["always", "sometimes", "once", "unknown"], "Does it happen again?").default("unknown"),
    ],
};

pub fn register(reg: &mut Registry) {
    reg.module(ModuleSpec {
        id: "troubleshoot",
        title: "Troubleshoot",
        tagline: "Find out what's wrong and report it",
        overview: OVERVIEW.id,
        // The health check's rows lead somewhere: the next step a row
        // offers (its `_offers`, or a crash's id) comes first, then the logs,
        // Collect and Report. What isn't here is a button above the table.
        row_actions: &[
            CRASH_INFO.id,
            "boot.enable_kdump",
            "media.set_up",
            "packages.update_system",
            "network.diagnose",
            "selinux.denials",
            "selinux.check_labels",
            KERNEL_LOG.id,
            BOOT_LOG.id,
            COLLECT.id,
            REPORT.id,
            crate::report::REPORT.id,
        ],
        overview_needs_admin: true,
    });

    reg.action(OVERVIEW, |ctx, _| async move { overview(&ctx).await });
    reg.action(COLLECT, |ctx, args| async move {
        let (text, _) = collect(&ctx, kind(args.str("kind")), args.bool("hide_hostname")).await?;
        Ok(Output::Text(text))
    });
    reg.action(EXPLAIN, |ctx, _| async move { explain(&ctx).await });
    reg.action(CRASHES, |ctx, _| async move { crashes(&ctx).await });
    reg.action(CRASH_INFO, |ctx, args| async move { crash_info(&ctx, args.str("id")).await });
    reg.action(KERNEL_LOG, |ctx, args| async move {
        let boot = args.str("boot");
        let logs = read_logs(&ctx, &[&format!("kernel@{boot}")]).await?;
        let text = logs.values().next().cloned().unwrap_or_default();
        Ok(Output::Text(format!("Kernel log of {}:\n{}", boot_name(boot), last_lines(&text, 300))))
    });
    reg.action(BOOT_LOG, |ctx, args| async move {
        let boot = args.str("boot");
        let logs = read_logs(&ctx, &[&format!("errors@{boot}"), &format!("end@{boot}")]).await?;
        let get = |k: &str| logs.get(&format!("{k}@{boot}")).cloned().unwrap_or_default();
        let mut text =
            format!("Errors in {}:\n{}\n\nHow it ended (the last lines):\n{}", boot_name(boot), last_lines(&get("errors"), 200), get("end"));
        if boot != "0" {
            text.push_str(&format!("\n\n{}", shutdown_verdict(shutdown_clean(&get("end")))));
        }
        Ok(Output::Text(text))
    });
    reg.action(REPORT, |ctx, args| async move {
        let k = kind(args.str("kind"));
        open_report(&ctx, k, args.str("title"), args.opt_str("observation"), args.str("reproducible")).await.map(Output::Text)
    });

    reg.shell(OVERVIEW.id, |_, _| {
        [
            "sudo journalctl -b -1 -n 80",
            "sudo journalctl -b -p err",
            "coredumpctl list --since=-7d",
            "systemctl --failed",
            "nmcli general",
            "df -h / /home",
        ]
        .map(String::from)
        .to_vec()
    });
    reg.shell(COLLECT.id, |a, _| {
        let mut cmds = kind_commands(a.str("kind"));
        cmds.push("# save the output, remove MAC addresses and Wi-Fi names, attach it to the bug".into());
        cmds
    });
    reg.shell(EXPLAIN.id, |_, _| {
        vec![
            "sudo journalctl -k -b 0 | grep -iE 'firmware|I/O error|oom|segfault|hang|reset|taint|temperature|btrfs'".into(),
            "sudo journalctl -k -b -1   # after a freeze: the boot before".into(),
            "systemctl is-enabled kdump".into(),
        ]
    });
    reg.shell(CRASHES.id, |_, _| vec!["coredumpctl list --since=-7d".into(), "ls /var/crash".into()]);
    reg.shell(CRASH_INFO.id, |a, _| vec![format!("coredumpctl info {}", a.str("id")), "rpm -qf <the Executable it shows>".into()]);
    reg.shell(KERNEL_LOG.id, |a, _| vec![format!("sudo journalctl -k -b {}", a.str("boot"))]);
    reg.shell(BOOT_LOG.id, |a, _| {
        vec![format!("sudo journalctl -b {} -p err", a.str("boot")), format!("sudo journalctl -b {} -n 80", a.str("boot"))]
    });
    reg.shell(REPORT.id, |a, d| {
        let page = report::bugzilla_page(d, Some(component_for(kind(a.str("kind")))));
        vec![
            "# check for an existing report first, then:".into(),
            format!("xdg-open '{page}'"),
            "# and attach ~/yaist-report-<date>.txt by hand".into(),
        ]
    });
}

/// Opens the prefilled Bugzilla report for a kind, through report.rs (the
/// product and version for this system, the component for the kind), and
/// says which file to attach.
async fn open_report(ctx: &Context, k: &Kind, title: &str, text: Option<&str>, reproducible: &str) -> Result<String> {
    let file = report_path()?;
    let collected =
        file.is_file() && file.metadata().ok().and_then(|m| m.modified().ok()).is_some_and(|t| t.elapsed().is_ok_and(|e| e.as_secs() < 86_400));
    let r = Report {
        target: Target::OpenSuse,
        title: title.to_owned(),
        observation: observation(k, text, &shown_path(&file), collected),
        expected: String::new(),
        reproducible: reproducible.to_owned(),
        environment: report::environment(ctx).await,
        component: Some(component_for(k).to_owned()),
    };
    let opened = report::open(ctx, &r).await?;
    let attach = if collected {
        format!("Attach {} to the report: Bugzilla can't take files through a link.", shown_path(&file))
    } else {
        format!("No logs collected today: run /troubleshoot collect {} and attach the file it saves.", k.id)
    };
    Ok(format!("{opened}\n{attach}"))
}

/// Collect for a kind, then open its report: one step for modules that
/// offer "Report a … problem" (SELinux). `title` defaults to what the
/// collected logs suggest, else the kind's title.
pub(crate) async fn collect_and_report(ctx: &Context, kind_id: &str, title: Option<&str>, text: Option<&str>) -> Result<Output> {
    let k = kind(kind_id);
    let (collected, suggested) = collect(ctx, k, false).await?;
    let title = title.map(str::to_owned).or(suggested).unwrap_or_else(|| k.title.to_owned());
    let opened = open_report(ctx, k, &title, text, "unknown").await?;
    Ok(Output::Text(format!("{opened}\n\n{collected}")))
}

/// The terminal commands behind Collect, for the shell recipe.
fn kind_commands(kind: &str) -> Vec<String> {
    let v: &[&str] = match kind {
        "freeze" => &["sudo journalctl -b -1 -p err", "sudo journalctl -b -1 -n 80", "sudo journalctl -k -b -1", "ls /var/crash"],
        "crash" => &["coredumpctl list --since=-7d", "coredumpctl info <pid>", "rpm -qf <program>"],
        "graphics" => &[
            "sudo journalctl -k -b 0 | grep -iE 'drm|i915|amdgpu|nouveau|nvidia|radeon'",
            "lspci -k",
            "echo $XDG_SESSION_TYPE",
            "rpm -qa '*nvidia*'",
        ],
        "sound" => &["wpctl status", "aplay -l", "systemctl --user status pipewire wireplumber", "sudo journalctl -k -b 0 | grep -iE 'snd|sof|hda'"],
        "network" => &[
            "nmcli general",
            "nmcli device",
            "ip -brief address",
            "ip route",
            "cat /etc/resolv.conf",
            "ping -c 2 <router>",
            "getent hosts download.opensuse.org",
        ],
        "boot" => {
            &["sudo journalctl --list-boots", "systemctl --failed", "sudo journalctl -b -p err", "systemd-analyze time", "systemd-analyze blame"]
        }
        "suspend" => &[
            "sudo journalctl -b 0 | grep -iE 'PM: suspend|PM: resume'",
            "sudo journalctl -b -1 | grep -iE 'PM: suspend|PM: resume'",
            "sudo journalctl -b -1 -n 80",
        ],
        "updates" => &["sudo tail -n 150 /var/log/zypp/history", "sudo grep ' <3> ' /var/log/zypper.log | tail -n 60", "rpm -qa --last | head -n 30"],
        "selinux" => &[
            "sudo ausearch -m avc,user_avc -ts today",
            "sudo ausearch -m avc,user_avc -ts today | audit2why",
            "sestatus",
            "rpm -qa 'selinux-policy*'",
        ],
        "after-update" => &[
            "sudo tail -n 150 /var/log/zypp/history",
            "rpm -qa --last | head -n 30",
            "yaist run /boot overview",
            "sudo journalctl -b -1 -p err",
            "sudo journalctl -b -p err",
        ],
        _ => &["sudo journalctl -b -p err", "systemctl --failed", "df -h"],
    };
    v.iter().map(|s| s.to_string()).collect()
}

/// The component for a kind on this system: the desktop's for app
/// crashes, NVIDIA's for its proprietary driver.
pub fn component_for(k: &Kind) -> &'static str {
    match k.id {
        "crash" => desktop_component(&std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default()),
        "graphics" if std::path::Path::new("/proc/driver/nvidia/version").exists() => "X11 3rd Party Driver",
        "graphics" => "X.Org",
        _ => k.component,
    }
}

fn desktop_component(desktop: &str) -> &'static str {
    let d = desktop.to_ascii_uppercase();
    if d.contains("GNOME") {
        "GNOME"
    } else if d.contains("KDE") {
        "KDE Applications"
    } else if d.contains("XFCE") {
        "Xfce"
    } else {
        "Other"
    }
}

/// The report's observation: the user's words, the kind and the file to
/// attach.
fn observation(k: &Kind, text: Option<&str>, file: &str, collected: bool) -> String {
    let what = text.unwrap_or("(please fill in: what you did and what went wrong)");
    let logs = if collected {
        format!("Logs: attached {file} (made with YAiST's Troubleshoot, MAC addresses and Wi-Fi names masked).")
    } else {
        "Logs: (please attach the output of YAiST's Troubleshoot > Collect logs)".to_owned()
    };
    format!("{what}\n\nKind of problem: {}.\n{logs}", k.title)
}

// --- reading -------------------------------------------------------------

/// `yaist-helper logs` output, split at its `==> <section>` lines.
fn parse_sections(out: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let mut current: Option<(String, Vec<&str>)> = None;
    for line in out.lines() {
        if let Some(name) = line.strip_prefix("==> ") {
            if let Some((n, lines)) = current.take() {
                map.insert(n, lines.join("\n"));
            }
            current = Some((name.trim().to_owned(), Vec::new()));
        } else if let Some((_, lines)) = current.as_mut() {
            lines.push(line);
        }
    }
    if let Some((n, lines)) = current {
        map.insert(n, lines.join("\n"));
    }
    map
}

/// Members of systemd-journal read the journal themselves: no password.
async fn reads_journal(ctx: &Context) -> bool {
    ctx.read_ok(&["id", "-Gn"], &[0]).await.is_ok_and(|g| g.split_whitespace().any(|g| g == "systemd-journal"))
}

/// Reads the logs only root may read, with one authentication.
async fn read_logs(ctx: &Context, sections: &[&str]) -> Result<BTreeMap<String, String>> {
    let mut args = vec!["logs"];
    args.extend_from_slice(sections);
    let out = if reads_journal(ctx).await { helper::run_as_user(ctx, &args).await } else { helper::run(ctx, &args).await };
    Ok(parse_sections(&out.with_context(|| format!("reading the system logs ({WHY_PASSWORD})"))?))
}

fn has_tool(name: &str) -> bool {
    ["/usr/sbin", "/usr/bin", "/sbin", "/bin"].iter().any(|d| std::path::Path::new(d).join(name).exists())
}

/// Runs a reading command as the user; a missing tool or a failure becomes
/// the text, so one broken tool doesn't stop the rest.
async fn try_run(ctx: &Context, argv: &[&str]) -> String {
    let tool = if argv[0].ends_with("/env") { argv.get(2).copied().unwrap_or(argv[0]) } else { argv[0] };
    if !has_tool(tool.rsplit('/').next().unwrap_or(tool)) {
        return format!("({tool} is not installed)");
    }
    match ctx.read_ok(argv, &[0, 1, 2, 3, 4]).await {
        Ok(out) if out.trim().is_empty() => "(nothing)".into(),
        Ok(out) => out.trim_end().to_owned(),
        Err(e) => format!("({e:#})"),
    }
}

/// `env XDG_RUNTIME_DIR=… <argv>`: commands run with a clean environment,
/// and PipeWire and the user's systemd are found through it.
fn in_session<'a>(runtime: &'a str, argv: &[&'a str]) -> Vec<&'a str> {
    let mut v = vec!["/usr/bin/env", runtime];
    v.extend_from_slice(argv);
    v
}

fn runtime_dir() -> String {
    let uid = std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| s.lines().find(|l| l.starts_with("Uid:")).and_then(|l| l.split_whitespace().nth(1).map(str::to_owned)))
        .unwrap_or_default();
    let dir = std::env::var("XDG_RUNTIME_DIR").ok().filter(|d| d.starts_with("/run/user/") && d[10..].chars().all(|c| c.is_ascii_digit()));
    format!("XDG_RUNTIME_DIR={}", dir.unwrap_or_else(|| format!("/run/user/{uid}")))
}

/// One app crash, from `coredumpctl list --json=short`.
#[derive(Debug, PartialEq)]
struct Crash {
    pid: u64,
    /// Seconds since 1970.
    time: i64,
    signal: i64,
    exe: String,
    core: String,
}

fn parse_crashes(json: &str) -> Vec<Crash> {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(json) else { return Vec::new() };
    let mut v: Vec<Crash> = items
        .iter()
        .map(|c| Crash {
            pid: c["pid"].as_u64().unwrap_or(0),
            time: c["time"].as_i64().unwrap_or(0) / 1_000_000,
            signal: c["sig"].as_i64().unwrap_or(0),
            exe: c["exe"].as_str().unwrap_or("").to_owned(),
            core: c["corefile"].as_str().unwrap_or("").to_owned(),
        })
        .filter(|c| c.pid > 0)
        .collect();
    v.sort_by_key(|c| std::cmp::Reverse(c.time));
    v
}

async fn recent_crashes(ctx: &Context) -> Option<Vec<Crash>> {
    if !has_tool("coredumpctl") {
        return None;
    }
    // Exit code 1: "No coredumps found."
    let out = ctx.read_ok(&["coredumpctl", "list", "--json=short", "--since=-7d", "--no-pager"], &[0, 1]).await.ok()?;
    Some(parse_crashes(&out))
}

fn signal_name(n: i64) -> String {
    match n {
        3 => "SIGQUIT".into(),
        4 => "SIGILL".into(),
        5 => "SIGTRAP".into(),
        6 => "SIGABRT".into(),
        7 => "SIGBUS".into(),
        8 => "SIGFPE".into(),
        11 => "SIGSEGV".into(),
        31 => "SIGSYS".into(),
        n => n.to_string(),
    }
}

fn kernel_dumps() -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir("/var/crash")
        .map(|d| d.filter_map(|e| e.ok()).map(|e| format!("/var/crash/{}", e.file_name().to_string_lossy())).collect())
        .unwrap_or_default();
    v.sort();
    v
}

async fn failed_units(ctx: &Context) -> Option<Vec<String>> {
    let out = ctx.read_ok(&["systemctl", "--failed", "--no-legend", "--plain", "--no-pager"], &[0]).await.ok()?;
    Some(out.lines().filter_map(|l| l.split_whitespace().next().map(str::to_owned)).collect())
}

/// Whether a boot's last lines show it shutting down or rebooting.
fn shutdown_clean(end: &str) -> Option<bool> {
    let lines: Vec<&str> = end.lines().filter(|l| !l.trim().is_empty() && !l.starts_with('(')).collect();
    if lines.is_empty() {
        return None;
    }
    let marks = [
        "systemd-shutdown",
        "reached target system shutdown",
        "reached target system reboot",
        "reached target system power off",
        "journal stopped",
        "reboot: ",
        "power down",
        "system is powering down",
        "system is rebooting",
        "shutting down",
    ];
    Some(lines.iter().any(|l| {
        let l = l.to_lowercase();
        marks.iter().any(|m| l.contains(m))
    }))
}

fn shutdown_verdict(clean: Option<bool>) -> &'static str {
    match clean {
        Some(true) => "The previous boot ended with a clean shutdown or reboot.",
        Some(false) => "The previous boot did not end with a clean shutdown: it froze, lost power or was switched off.",
        None => "There is no record of the previous boot (the journal may not be kept across reboots).",
    }
}

fn boot_name(boot: &str) -> String {
    match boot {
        "0" => "this boot".into(),
        "-1" => "the boot before this one".into(),
        b => format!("boot {b}"),
    }
}

/// Lines that say something went wrong.
fn is_problem(l: &str) -> bool {
    let l = l.to_lowercase();
    ["error", "fail", "timeout", "timed out", "hang", "stuck", "oops", "bug:", "warn"].iter().any(|k| l.contains(k))
}

fn lines_about<'a>(log: &'a str, words: &[&str]) -> Vec<&'a str> {
    log.lines()
        .filter(|l| {
            let l = l.to_lowercase();
            words.iter().any(|w| l.contains(w))
        })
        .collect()
}

const GRAPHICS_WORDS: [&str; 7] = ["drm", "i915", "amdgpu", "nouveau", "nvidia", "radeon", " xe "];
const SOUND_WORDS: [&str; 5] = ["snd", "sof-audio", "sof ", "hda", "alsa"];

fn count_entries(log: &str) -> usize {
    log.lines().filter(|l| !l.trim().is_empty() && !l.starts_with('(')).count()
}

fn last_lines(text: &str, n: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let cut = lines.len().saturating_sub(n);
    let mut out = String::new();
    if cut > 0 {
        out.push_str(&format!("[… {cut} earlier lines …]\n"));
    }
    out.push_str(&lines[cut..].join("\n"));
    out
}

/// Free space of the filesystems holding / and /home, as "/ 45% free".
async fn disk_space(ctx: &Context) -> Vec<(String, u32)> {
    let out = ctx.read_ok(&["df", "-P", "/", "/home"], &[0, 1]).await.unwrap_or_default();
    let mut seen = Vec::new();
    for l in out.lines().skip(1) {
        let f: Vec<&str> = l.split_whitespace().collect();
        if f.len() >= 6 {
            let used: u32 = f[4].trim_end_matches('%').parse().unwrap_or(0);
            if !seen.iter().any(|(m, _): &(String, u32)| m == f[5]) {
                seen.push((f[5].to_owned(), 100u32.saturating_sub(used)));
            }
        }
    }
    seen
}

// --- the kernel log in plain words ----------------------------------------

/// The helper's section with the SELinux denials.
const AVC: &str = "avc";
const DENIALS_TITLE: &str = "SELinux denials, today";
/// Why to turn on kernel crash dumps, wherever they are offered.
const KDUMP_WHY: &str = "Turning them on makes the next kernel crash leave a dump in /var/crash for the bug report. It needs a reboot, and keeps some memory (usually 200 to 400 MB) set aside for it.";

/// A known problem the kernel log shows, and what to do about it.
struct Pattern {
    title: &'static str,
    /// Gets the line in ASCII lowercase.
    matches: fn(&str) -> bool,
    /// What it means, in plain words.
    meaning: &'static str,
    /// What to do next.
    todo: &'static str,
    kind: &'static str,
    /// "critical" (data or the whole system at risk), "check" or "note"
    /// (often harmless).
    status: &'static str,
    /// Action ids its row offers besides the kernel log, Collect and Report.
    offers: &'static [&'static str],
    /// How often it must show before it counts (USB resets happen once).
    at_least: usize,
}

const GPU_DRIVERS: [&str; 6] = ["amdgpu", "i915", " xe ", "nouveau", "nvrm", "radeon"];

fn any(l: &str, words: &[&str]) -> bool {
    words.iter().any(|w| l.contains(w))
}

static PATTERNS: &[Pattern] = &[
    Pattern {
        title: "The kernel ran into an error",
        matches: |l| {
            !l.contains("traps:")
                && any(l, &["kernel bug at", "bug: unable to handle", "oops:", "general protection fault", "kernel panic", "soft lockup", "hard lockup", "self-detected stall"])
                || (l.contains("task ") && l.contains("blocked for more than"))
        },
        meaning: "The kernel itself hit a bug or got stuck. This is what freezes a computer or makes it crawl.",
        todo: "Install updates: a newer kernel may fix it. Turn on crash dumps, so that the next time leaves a dump, and report it.",
        kind: "freeze",
        status: "critical",
        offers: &["boot.enable_kdump", "packages.update_system"],
        at_least: 1,
    },
    Pattern {
        title: "The graphics card hung",
        matches: |l| any(l, &GPU_DRIVERS) && any(l, &["hang", "timeout", "timed out", "gpu reset", "resetting", "xid", "fault", "wedged"]),
        meaning: "The graphics card stopped responding and its driver reset it: the screen froze, flickered or went black for a moment, and apps may have closed.",
        todo: "Install updates: newer kernels and Mesa fix many hangs. If it keeps happening, collect the graphics logs and report it.",
        kind: "graphics",
        status: "check",
        offers: &["packages.update_system"],
        at_least: 1,
    },
    Pattern {
        title: "Disk read or write errors",
        matches: |l| {
            (l.contains("i/o error") && !any(l, &[" sr0", " fd0", " loop"]))
                || any(l, &["critical medium error", "unrecovered read error"])
                || (l.contains("ata") && l.contains("failed command"))
                || (l.contains("nvme") && l.contains("i/o") && l.contains("timeout"))
        },
        meaning: "The disk failed to read or write data. Disks often warn like this before they fail; a loose cable does it too.",
        todo: "Back up your files now. Then check the disk's health (sudo smartctl -a /dev/<disk>, from smartmontools) and, in a desktop, its cable.",
        kind: "other",
        status: "critical",
        offers: &[],
        at_least: 1,
    },
    Pattern {
        title: "File system errors",
        matches: |l| {
            any(l, &["btrfs error", "btrfs critical", "btrfs: error", "ext4-fs error"])
                || (l.contains("btrfs") && any(l, &["csum failed", "checksum error", "transid verify failed", "errs: wr", "corrupt"]))
                || (l.contains("xfs") && any(l, &["corruption", "metadata i/o error"]))
        },
        meaning: "The file system found damaged data. Some files may be unreadable, and the disk itself may be failing.",
        todo: "Back up your files now. On btrfs, sudo btrfs scrub start -B / checks every file and sudo btrfs device stats / counts the errors. Report it if it keeps happening.",
        kind: "other",
        status: "critical",
        offers: &[],
        at_least: 1,
    },
    Pattern {
        title: "Memory ran out",
        matches: |l| l.contains("out of memory: kill"),
        meaning: "The computer ran out of memory, and the kernel stopped a program to free some: it closed without warning.",
        todo: "Close programs you don't need, or add memory or swap. If one program keeps growing, that program has a bug: report it for its package.",
        kind: "other",
        status: "check",
        offers: &[],
        at_least: 1,
    },
    Pattern {
        title: "Programs crashed",
        matches: |l| l.contains(" segfault at ") || (l.contains("traps:") && any(l, &["general protection", "invalid opcode", "divide error"])),
        meaning: "A program used memory it may not use, or ran an invalid instruction, and was stopped: it crashed.",
        todo: "Open Crash details on the crash's row (or look at Crashes) to see the program's package, then report it there.",
        kind: "crash",
        status: "check",
        offers: &[],
        at_least: 1,
    },
    Pattern {
        title: "Firmware is missing",
        matches: |l| (l.contains("direct firmware load for") && l.contains("failed")) || any(l, &["firmware: failed to load", "failed to load firmware"]),
        meaning: "A device asked for firmware (a small program it runs itself) that isn't installed. Often harmless when the device works anyway; when it doesn't (Wi-Fi, Bluetooth, graphics), this is why.",
        todo: "If the device works, nothing. If it doesn't, install updates: the kernel-firmware packages carry the firmware. Still missing after that: report it.",
        kind: "other",
        status: "note",
        offers: &["packages.update_system"],
        at_least: 1,
    },
    Pattern {
        title: "A module from outside openSUSE is loaded",
        matches: |l| l.contains("taints kernel") || l.contains("tainting kernel"),
        meaning: "The kernel runs a module openSUSE didn't build, such as NVIDIA's driver or VirtualBox's. Fine by itself, but kernel developers may ask you to try a kernel problem without it.",
        todo: "Nothing, unless the kernel has problems. Then report them to the module's maker first, or try without the module.",
        kind: "freeze",
        status: "note",
        offers: &[],
        at_least: 1,
    },
    Pattern {
        title: "The processor got too hot",
        matches: |l| any(l, &["temperature above threshold", "cpu clock throttled", "critical temperature", "thermal throttling"]),
        meaning: "The processor got so hot that it slowed itself down, or the computer switched off to protect itself. Dust in the fans or a blocked air vent are the usual reasons.",
        todo: "Clean the fans and air vents and keep them free (not on a bed or a lap). If it happens with light work, the fan or the cooling paste needs service.",
        kind: "other",
        status: "check",
        offers: &[],
        at_least: 1,
    },
    Pattern {
        title: "A USB device keeps resetting",
        matches: |l| {
            l.contains("usb")
                && any(l, &["reset high-speed", "reset full-speed", "reset low-speed", "reset superspeed", "reset super-speed", "device descriptor read", "device not accepting address", "unable to enumerate"])
        },
        meaning: "A USB device disconnected and came back, or failed to start. It stops working for a moment, or for good.",
        todo: "Try another USB port or cable, and plug the device in directly rather than through a hub. A device that needs more power may need a powered hub.",
        kind: "other",
        status: "check",
        offers: &[],
        at_least: 3,
    },
];

/// One known problem found in a boot's kernel log.
struct Finding {
    pattern: &'static Pattern,
    /// "0" or "-1".
    boot: &'static str,
    count: usize,
    /// The newest line that showed it, without the time.
    example: String,
    /// The program, module, firmware or driver it is about.
    subject: Option<String>,
}

impl std::fmt::Debug for Finding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({}x, boot {}): {}", self.title(), self.count, self.boot, self.example)
    }
}

impl Finding {
    fn title(&self) -> String {
        let mut t = match &self.subject {
            Some(s) if self.pattern.kind == "crash" || self.pattern.title.starts_with("Memory") => format!("{} ({s})", self.pattern.title),
            Some(s) => format!("{}: {s}", self.pattern.title),
            None => self.pattern.title.to_owned(),
        };
        if self.boot != "0" {
            t.push_str(", the boot before");
        }
        t
    }

    fn nvidia(&self) -> bool {
        matches!(self.subject.as_deref(), Some("nvidia" | "nouveau"))
    }

    fn todo(&self) -> String {
        if self.pattern.kind == "graphics" && self.nvidia() {
            return format!("With an NVIDIA card, the NVIDIA driver often helps (Gaming & media: Set up graphics). {}", self.pattern.todo);
        }
        if self.pattern.kind == "freeze" && self.pattern.status == "critical" && self.boot != "0" {
            return format!("This is likely why the computer froze. {}", self.pattern.todo);
        }
        self.pattern.todo.to_owned()
    }

    /// The actions its row offers: the pattern's, NVIDIA's driver for an
    /// NVIDIA card's hang, crash dumps only while they are off, and the
    /// kernel log of the boot it was found in.
    fn offers(&self, kdump_ready: bool) -> Vec<&'static str> {
        let mut v: Vec<&'static str> = Vec::new();
        if self.pattern.kind == "graphics" && self.nvidia() {
            v.push("media.set_up");
        }
        v.extend(self.pattern.offers.iter().filter(|a| !(kdump_ready && **a == "boot.enable_kdump")));
        v.push(KERNEL_LOG.id);
        v
    }
}

/// The line without the journal's time and "kernel: " prefix.
fn message(line: &str) -> &str {
    match line.find("kernel: ") {
        Some(i) => &line[i + 8..],
        None => line.trim(),
    }
}

/// The known problems in a kernel log, in the order of [`PATTERNS`].
fn scan(log: &str, boot: &'static str) -> Vec<Finding> {
    let mut found: Vec<Finding> = Vec::new();
    for line in log.lines().filter(|l| !l.starts_with('(')) {
        let lower = line.to_ascii_lowercase();
        for p in PATTERNS {
            if !(p.matches)(&lower) {
                continue;
            }
            let example: String = message(line).chars().take(200).collect();
            let subject = subject(p, line, &lower);
            match found.iter_mut().find(|f| std::ptr::eq(f.pattern, p)) {
                Some(f) => {
                    f.count += 1;
                    f.example = example;
                    f.subject = subject.or(f.subject.take());
                }
                None => found.push(Finding { pattern: p, boot, count: 1, example, subject }),
            }
            // One line, one problem: the first pattern that fits.
            break;
        }
    }
    found.retain(|f| f.count >= f.pattern.at_least);
    found.sort_by_key(|f| PATTERNS.iter().position(|p| std::ptr::eq(p, f.pattern)));
    found
}

/// What a finding is about, from its line (`lower` is the line in ASCII
/// lowercase, so the positions match).
fn subject(p: &Pattern, line: &str, lower: &str) -> Option<String> {
    let word_before = |at: usize| line[..at].split_whitespace().next_back().map(|w| w.trim_end_matches(':').to_owned());
    let s = match p.kind {
        "crash" => {
            if let Some(at) = lower.find(": segfault at") {
                word_before(at).map(|w| w.split('[').next().unwrap_or("").to_owned())
            } else {
                let at = lower.find("traps: ")? + 7;
                line[at..].split_whitespace().next().map(|w| w.split('[').next().unwrap_or("").to_owned())
            }
        }
        "graphics" => {
            GPU_DRIVERS.iter().find(|d| lower.contains(*d)).map(|d| if d.trim() == "nvrm" { "nvidia".to_owned() } else { d.trim().to_owned() })
        }
        _ if p.title.starts_with("Memory") => {
            let at = lower.find("killed process ")? + 15;
            let rest = &line[at..];
            Some(rest[rest.find('(')? + 1..rest.find(')')?].to_owned())
        }
        _ if p.title.starts_with("Firmware") => {
            let at = lower.find("firmware load for ")? + 18;
            line[at..].split_whitespace().next().map(str::to_owned)
        }
        _ if p.title.starts_with("A module") => {
            let at = [": loading out-of-tree", ": module license", ": module verification failed"].iter().find_map(|m| lower.find(m))?;
            word_before(at + 1)
        }
        _ => None,
    };
    s.filter(|s| !s.is_empty() && s.len() <= 80)
}

/// The kind missing firmware belongs to, from its file name.
fn firmware_kind(name: &str) -> &'static str {
    let n = name.to_ascii_lowercase();
    if ["i915/", "amdgpu/", "nvidia/", "radeon/", "xe/"].iter().any(|p| n.starts_with(p)) {
        "graphics"
    } else if ["iwlwifi", "rtw", "ath", "mt7", "brcm", "rtl", "ibt-", "intel/ibt"].iter().any(|p| n.contains(p)) {
        "network"
    } else if ["sof", "cs35l", "tas2"].iter().any(|p| n.contains(p)) {
        "sound"
    } else {
        "other"
    }
}

impl Finding {
    fn kind(&self) -> &'static str {
        match (&self.subject, self.pattern.title.starts_with("Firmware")) {
            (Some(name), true) => firmware_kind(name),
            _ => self.pattern.kind,
        }
    }

    fn detail(&self) -> String {
        let times = if self.count == 1 { "once".to_owned() } else { format!("{} times", self.count) };
        format!("{} Seen {times}: {}", self.pattern.meaning, self.example)
    }
}

/// The findings of this boot, and of the one before when it didn't end
/// cleanly (a freeze leaves its reason there).
fn findings(logs: &BTreeMap<String, String>) -> Vec<Finding> {
    let get = |k: &str| logs.get(k).map(String::as_str).unwrap_or("");
    let mut v = scan(get("kernel@0"), "0");
    if shutdown_clean(get("end@-1")) == Some(false) {
        v.extend(scan(get("kernel@-1"), "-1"));
    }
    v
}

/// `/module verb` for an action id, for the explanation's next steps.
fn as_command(id: &str, item: &str) -> String {
    let cmd = format!("/{}", id.replacen('.', " ", 1).replace('_', "-"));
    if item.is_empty() {
        cmd
    } else {
        format!("{cmd} {item}")
    }
}

async fn explain(ctx: &Context) -> Result<Output> {
    let logs = read_logs(ctx, &["kernel@0", "end@-1", "kernel@-1"]).await?;
    let (kdump_ready, kdump_state) = crate::boot::kdump(ctx).await;
    let found = findings(&logs);
    let clean = shutdown_clean(logs.get("end@-1").map(String::as_str).unwrap_or(""));
    let mut text = String::new();
    if found.is_empty() {
        text.push_str("Nothing in the kernel log of this boot points to a known problem");
        text.push_str(if clean == Some(false) { ", nor in the boot before.\n" } else { ".\n" });
    } else {
        text.push_str(&format!("The kernel log shows {} known problems:\n", found.len()));
        for f in &found {
            let item = if f.offers(kdump_ready).contains(&"media.set_up") { "graphics" } else { "" };
            let next: Vec<String> = f.offers(kdump_ready).iter().map(|a| as_command(a, if *a == "media.set_up" { item } else { "" })).collect();
            text.push_str(&format!(
                "\n* {}\n  What it means: {}\n  What to do: {}\n  Seen {} time(s), the last: {}\n  Next: {}, or /troubleshoot collect {} and /troubleshoot report {} \"<what is wrong>\"\n",
                f.title(),
                f.pattern.meaning,
                f.todo(),
                f.count,
                f.example,
                next.join(", "),
                f.kind(),
                f.kind()
            ));
        }
    }
    text.push_str(&format!("\n{}\n", shutdown_verdict(clean)));
    text.push_str(&format!("Kernel crash dumps (kdump): {kdump_state}."));
    if !kdump_ready {
        text.push_str(&format!(" {KDUMP_WHY} (/boot enable-kdump)"));
    }
    Ok(Output::Text(text))
}

// --- the health check ----------------------------------------------------

/// One row of the health check. `boot`, `item`, `id` and `offers` are hidden
/// columns: they fill and pick the row's actions.
#[derive(Default)]
struct Row {
    problem: String,
    status: String,
    detail: String,
    next: String,
    kind: &'static str,
    id: String,
    boot: &'static str,
    item: &'static str,
    offers: Vec<&'static str>,
}

impl Row {
    fn push(self, t: &mut Table) {
        t.push(vec![
            self.problem,
            self.status,
            self.detail,
            self.next,
            self.kind.into(),
            self.id,
            self.boot.into(),
            self.item.into(),
            self.offers.join(" "),
        ]);
    }
}

fn signal_words(n: i64) -> String {
    match n {
        11 => "a bad memory access (SIGSEGV)".into(),
        6 => "it stopped itself (SIGABRT)".into(),
        7 => "a bad memory access (SIGBUS)".into(),
        4 => "an invalid instruction (SIGILL)".into(),
        8 => "a calculation error (SIGFPE)".into(),
        n => signal_name(n),
    }
}

async fn overview(ctx: &Context) -> Result<Output> {
    let selinux = crate::selinux::enabled();
    let mut sections = vec!["errors@0", "end@-1", "kernel@0", "kernel@-1", "kdump", "zypp-history"];
    if selinux {
        sections.push(AVC);
    }
    let logs = read_logs(ctx, &sections).await?;
    let get = |k: &str| logs.get(k).map(String::as_str).unwrap_or("");
    let kernel = get("kernel@0");
    let (kdump_ready, kdump_state) = crate::boot::kdump(ctx).await;
    let mut t = Table::new(&[
        ("problem", "Problem"),
        ("status", "Status"),
        ("detail", "What YAiST sees"),
        ("next", "What to do"),
        ("kind", "Kind"),
        ("_id", ""),
        ("_boot", ""),
        ("_item", ""),
        (OFFERS, ""),
    ])
    .essential(&["problem", "status", "detail", "next"]);

    // What went wrong, from the kernel log.
    for f in findings(&logs) {
        let offers = f.offers(kdump_ready);
        let item = if offers.contains(&"media.set_up") { "graphics" } else { "" };
        Row {
            problem: f.title(),
            status: f.pattern.status.into(),
            detail: f.detail(),
            next: f.todo(),
            kind: f.kind(),
            boot: f.boot,
            item,
            offers,
            ..Default::default()
        }
        .push(&mut t);
    }

    // The newest app crashes, each with its details.
    let crashes = recent_crashes(ctx).await;
    for c in crashes.iter().flatten().take(5) {
        let name = c.exe.rsplit('/').next().unwrap_or("?");
        Row {
            problem: format!("{name} crashed"),
            status: "check".into(),
            detail: format!("{}: {}.", local_time(c.time), signal_words(c.signal)),
            next: "Crash details shows where it stopped and the package it belongs to; then Report.".into(),
            kind: "crash",
            id: c.pid.to_string(),
            ..Default::default()
        }
        .push(&mut t);
    }

    let ok = |b: bool| if b { "ok" } else { "check" }.to_owned();
    for k in KINDS {
        let mut row = Row { problem: k.title.into(), kind: k.id, ..Default::default() };
        let (status, detail) = match k.id {
            "freeze" => {
                let clean = shutdown_clean(get("end@-1"));
                let dumps = get("kdump").lines().filter(|l| l.starts_with("/var/crash/")).count();
                let status = if dumps > 0 || clean == Some(false) {
                    "check".into()
                } else if clean == Some(true) {
                    "ok".into()
                } else {
                    "-".into()
                };
                let mut d = shutdown_verdict(clean).to_owned();
                if dumps > 0 {
                    d.push_str(&format!(" {dumps} kernel dumps in /var/crash."));
                }
                d.push_str(&format!(" Kernel crash dumps: {kdump_state}."));
                row.boot = "-1";
                row.offers = vec![BOOT_LOG.id, KERNEL_LOG.id];
                if kdump_ready {
                    row.next = "Boot log shows how the boot before ended, Kernel log what the kernel said; Collect logs, then Report.".into();
                } else {
                    row.offers.insert(0, "boot.enable_kdump");
                    row.next = format!("Enable crash dumps if it freezes again. {KDUMP_WHY}");
                }
                (status, d)
            }
            "crash" => match &crashes {
                None => ("-".into(), "coredumpctl is not installed".into()),
                Some(c) if c.is_empty() => ("ok".into(), "No app crashed in the last 7 days.".into()),
                Some(c) => {
                    let name = c[0].exe.rsplit('/').next().unwrap_or("?").to_owned();
                    row.next = "The newest crashes are listed above, each with Crash details; Crashes shows all of them.".into();
                    ("check".into(), format!("{} crashes in the last 7 days; the newest: {name}.", c.len()))
                }
            },
            "graphics" => {
                let n = lines_about(kernel, &GRAPHICS_WORDS).into_iter().filter(|l| is_problem(l)).count();
                let session = std::env::var("XDG_SESSION_TYPE").unwrap_or_default();
                let session = match session.as_str() {
                    "wayland" => "Wayland session. ",
                    "x11" => "X11 session. ",
                    _ => "",
                };
                (row.boot, row.offers) = ("0", vec![KERNEL_LOG.id]);
                row.next = "Kernel log shows the driver's messages; Collect logs adds the graphics cards and drivers.".into();
                (ok(n == 0), format!("{session}{n} graphics driver problems in the kernel log of this boot."))
            }
            "sound" => {
                let n = lines_about(kernel, &SOUND_WORDS).into_iter().filter(|l| is_problem(l)).count();
                (row.boot, row.offers) = ("0", vec![KERNEL_LOG.id]);
                row.next = "Collect logs adds PipeWire's view and the sound cards.".into();
                (ok(n == 0), format!("{n} sound driver problems in the kernel log of this boot."))
            }
            "network" => {
                if !has_tool("nmcli") {
                    ("-".into(), "NetworkManager's nmcli is not installed.".into())
                } else {
                    let out = ctx.read_ok(&["nmcli", "-t", "-f", "STATE,CONNECTIVITY", "general"], &[0]).await.unwrap_or_default();
                    let (state, conn) = out.trim().split_once(':').unwrap_or(("unknown", "unknown"));
                    row.offers = vec!["network.diagnose"];
                    row.next = "Diagnose checks the link, the router, name lookups and the internet, step by step.".into();
                    (ok(conn == "full"), format!("NetworkManager: {state}, internet: {conn}."))
                }
            }
            "boot" => {
                (row.boot, row.offers) = ("0", vec![BOOT_LOG.id]);
                row.next = "Boot log shows this boot's errors.".into();
                match failed_units(ctx).await {
                    None => ("-".into(), "Could not ask systemd for failed services.".into()),
                    Some(u) if u.is_empty() => ("ok".into(), "No failed services.".into()),
                    Some(u) => ("check".into(), format!("{} failed services: {}.", u.len(), u.join(", "))),
                }
            }
            "suspend" => {
                let n = kernel.lines().filter(|l| l.contains("PM: suspend entry")).count();
                ("-".into(), if n == 0 { "Not suspended since this boot.".into() } else { format!("Suspended {n} times since this boot.") })
            }
            "updates" => {
                let last = get("zypp-history").lines().rev().find(|l| !l.starts_with('#') && !l.starts_with('(') && l.contains('|'));
                match last {
                    Some(l) => ("-".into(), format!("Last package change: {}.", l.split('|').next().unwrap_or("?"))),
                    None => ("-".into(), "No package history found.".into()),
                }
            }
            "selinux" => {
                if selinux {
                    let n = crate::selinux::denial_lines(get(AVC)).len();
                    row.offers = vec!["selinux.denials", "selinux.check_labels"];
                    row.next =
                        "Recent denials explains each with a likely fix; Check labels finds files with the wrong label, the usual cause.".into();
                    (ok(n == 0), format!("SELinux {}: {n} denials today.", crate::selinux::lsm_summary().trim_start_matches("SELinux ")))
                } else {
                    ("-".into(), format!("SELinux is not in use (security module: {}).", crate::selinux::lsm_summary()))
                }
            }
            "after-update" => {
                row.offers = vec!["boot.repair", "snapshots.list"];
                row.next = "Repair boot files rebuilds the initrd and the boot loader's entries; Snapshots rolls back to the snapshot from before the update.".into();
                let h = crate::boot::health(ctx, Some(get("zypp-history"))).await;
                let mut d = match &h.last_change {
                    Some(l) => format!("Last software change: {} ({}). ", l.when, l.command),
                    None => String::new(),
                };
                if h.problems.is_empty() {
                    d.push_str("No sign of an unfinished update or a boot problem.");
                    ("ok".into(), d)
                } else {
                    d.push_str(&format!("{}. ", capitalize(&h.problems.join("; "))));
                    match h.steps.first() {
                        Some(step) => d.push_str(&format!("Next: {step}")),
                        None => d.push_str("Next: Boot → Repair boot files, or Snapshots → Roll back to the snapshot before the update."),
                    }
                    ("check".into(), d)
                }
            }
            _ => {
                let errors = count_entries(get("errors@0"));
                let disks = disk_space(ctx).await;
                let low = disks.iter().any(|(_, free)| *free < 10);
                let space = disks.iter().map(|(m, f)| format!("{m} {f}% free")).collect::<Vec<_>>().join(", ");
                (row.boot, row.offers) = ("0", vec![BOOT_LOG.id, crate::report::REPORT.id]);
                row.next = "Boot log shows this boot's errors. When YAiST itself got something wrong, Report a problem opens a YAiST issue.".into();
                (ok(!low), format!("{errors} errors in the journal since boot. Disk space: {space}."))
            }
        };
        row.status = status;
        row.detail = detail;
        row.push(&mut t);
    }
    Ok(Output::Table(t))
}

// --- crashes -------------------------------------------------------------

async fn crashes(ctx: &Context) -> Result<Output> {
    let mut t = Table::new(&[("id", "PID"), ("time", "When"), ("program", "Program"), ("signal", "Signal"), ("core", "Core dump")]);
    let list = recent_crashes(ctx).await.ok_or_else(|| anyhow!("coredumpctl is not installed"))?;
    for c in &list {
        t.push(vec![c.pid.to_string(), local_time(c.time), c.exe.clone(), signal_name(c.signal), c.core.clone()]);
    }
    for d in kernel_dumps() {
        t.push(vec!["-".into(), "-".into(), format!("kernel dump {d}"), "-".into(), "present".into()]);
    }
    Ok(Output::Table(t))
}

/// The package that owns a program, e.g. `gnome-shell-49.1-1.1.x86_64`.
async fn owner(ctx: &Context, exe: &str) -> Option<String> {
    validate::program_path(exe).ok()?;
    let out = ctx.read_ok(&["rpm", "-qf", exe], &[0]).await.ok()?;
    Some(out.trim().to_owned()).filter(|o| !o.is_empty() && !o.contains("not owned"))
}

fn executable(info: &str) -> Option<&str> {
    info.lines().find_map(|l| l.trim().strip_prefix("Executable:")).map(str::trim)
}

async fn crash_info(ctx: &Context, pid: &str) -> Result<Output> {
    if !has_tool("coredumpctl") {
        return Err(anyhow!("coredumpctl is not installed"));
    }
    let info = ctx.read_ok(&["coredumpctl", "info", "--no-pager", pid], &[0]).await.with_context(|| format!("no crash with process id {pid}"))?;
    let package = match executable(&info) {
        Some(exe) => match owner(ctx, exe).await {
            Some(p) => format!("Package: {p}"),
            None => format!("Package: {exe} belongs to no package"),
        },
        None => "Package: unknown".into(),
    };
    Ok(Output::Text(format!("{package}\n\n{}", last_lines(&info, 300))))
}

// --- collecting ----------------------------------------------------------

struct Section {
    title: String,
    command: String,
    text: String,
}

fn section(title: &str, command: &str, text: impl Into<String>) -> Section {
    Section { title: title.into(), command: command.into(), text: text.into() }
}

/// The privileged logs a kind needs: (section, title, terminal command).
fn kind_logs(kind: &str) -> &'static [(&'static str, &'static str, &'static str)] {
    match kind {
        "freeze" => &[
            ("errors@-1", "Errors in the previous boot", "journalctl -b -1 -p err"),
            ("end@-1", "How the previous boot ended", "journalctl -b -1 -n 80"),
            ("kernel@-1", "Kernel log of the previous boot", "journalctl -k -b -1"),
            ("kdump", "Kernel dumps", "ls /var/crash"),
        ],
        "graphics" => &[("kernel@0", "Graphics driver messages from the kernel", "journalctl -k -b 0 | grep -iE 'drm|i915|amdgpu|nouveau|nvidia'")],
        "sound" => &[("kernel@0", "Sound messages from the kernel", "journalctl -k -b 0 | grep -iE 'snd|sof|hda'")],
        "boot" => &[("boots", "Boots", "journalctl --list-boots"), ("errors@0", "Errors in this boot", "journalctl -b -p err")],
        "suspend" => &[
            ("suspend@0", "Suspend and resume, this boot", "journalctl -b 0 | grep -iE 'PM: suspend|PM: resume'"),
            ("suspend@-1", "Suspend and resume, the boot before", "journalctl -b -1 | grep -iE 'PM: suspend|PM: resume'"),
            ("end@-1", "How the previous boot ended", "journalctl -b -1 -n 80"),
        ],
        "updates" => &[
            ("zypp-history", "Zypper history (the end)", "tail -n 150 /var/log/zypp/history"),
            ("zypper-errors", "Zypper's last errors", "grep ' <3> ' /var/log/zypper.log | tail -n 60"),
        ],
        "selinux" => &[(AVC, DENIALS_TITLE, "ausearch -m avc,user_avc -ts today")],
        "after-update" => &[
            ("zypp-history", "Zypper history (the end)", "tail -n 150 /var/log/zypp/history"),
            ("errors@-1", "Errors in the previous boot", "journalctl -b -1 -p err"),
            ("errors@0", "Errors in this boot", "journalctl -b -p err"),
        ],
        "other" => &[("errors@0", "Errors in this boot", "journalctl -b -p err")],
        _ => &[],
    }
}

async fn gather(ctx: &Context, k: &Kind) -> Result<Vec<Section>> {
    let mut out = Vec::new();
    let wanted = kind_logs(k.id);
    if !wanted.is_empty() {
        let names: Vec<&str> = wanted.iter().map(|(s, ..)| *s).collect();
        let logs = read_logs(ctx, &names).await?;
        for (name, title, cmd) in wanted {
            let text = logs.get(*name).cloned().unwrap_or_default();
            let text = match k.id {
                "graphics" => lines_about(&text, &GRAPHICS_WORDS).join("\n"),
                "sound" => lines_about(&text, &SOUND_WORDS).join("\n"),
                _ => text,
            };
            out.push(section(title, &format!("sudo {cmd}"), if text.trim().is_empty() { "(nothing)".into() } else { text }));
        }
    }
    let runtime = runtime_dir();
    match k.id {
        "crash" => {
            let list = recent_crashes(ctx).await;
            let text = match &list {
                None => "(coredumpctl is not installed)".into(),
                Some(l) if l.is_empty() => "(no app crashed in the last 7 days)".into(),
                Some(l) => l
                    .iter()
                    .map(|c| format!("{}  pid {}  {}  {}  core {}", local_time(c.time), c.pid, signal_name(c.signal), c.exe, c.core))
                    .collect::<Vec<_>>()
                    .join("\n"),
            };
            out.push(section("App crashes, last 7 days", "coredumpctl list --since=-7d", text));
            if let Some(newest) = list.as_ref().and_then(|l| l.first()) {
                let pid = newest.pid.to_string();
                let info = try_run(ctx, &["coredumpctl", "info", "--no-pager", &pid]).await;
                out.push(section("The newest crash", &format!("coredumpctl info {pid}"), last_lines(&info, 300)));
                if let Some(p) = owner(ctx, &newest.exe).await {
                    out.push(section("Its package", &format!("rpm -qf {}", newest.exe), p));
                }
            }
        }
        "graphics" => {
            let lspci = try_run(ctx, &["lspci", "-k"]).await;
            out.push(section("Graphics cards and drivers", "lspci -k", graphics_devices(&lspci)));
            let session = format!(
                "XDG_SESSION_TYPE={}\nXDG_CURRENT_DESKTOP={}",
                std::env::var("XDG_SESSION_TYPE").unwrap_or_default(),
                std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default()
            );
            out.push(section("Session", "echo $XDG_SESSION_TYPE $XDG_CURRENT_DESKTOP", session));
            out.push(section("NVIDIA packages", "rpm -qa '*nvidia*'", try_run(ctx, &["rpm", "-qa", "*nvidia*"]).await));
            if has_tool("switcherooctl") {
                out.push(section("Graphics cards for apps (switcheroo)", "switcherooctl list", try_run(ctx, &["switcherooctl", "list"]).await));
            }
        }
        "sound" => {
            out.push(section("PipeWire", "wpctl status", try_run(ctx, &in_session(&runtime, &["wpctl", "status"])).await));
            out.push(section("Sound cards", "aplay -l", try_run(ctx, &["aplay", "-l"]).await));
            let units =
                in_session(&runtime, &["systemctl", "--user", "--no-pager", "--lines", "5", "status", "pipewire.service", "wireplumber.service"]);
            out.push(section("PipeWire services", "systemctl --user status pipewire wireplumber", try_run(ctx, &units).await));
        }
        "network" => {
            out.push(section("NetworkManager", "nmcli general", try_run(ctx, &["nmcli", "general"]).await));
            out.push(section("Devices", "nmcli device", try_run(ctx, &["nmcli", "device"]).await));
            out.push(section("Addresses", "ip -brief address", try_run(ctx, &["ip", "-brief", "address"]).await));
            let routes = try_run(ctx, &["ip", "route"]).await;
            let gateway = gateway(&routes);
            out.push(section("Routes", "ip route", routes));
            out.push(section(
                "DNS servers",
                "cat /etc/resolv.conf",
                std::fs::read_to_string("/etc/resolv.conf").unwrap_or_else(|e| format!("({e})")),
            ));
            match gateway {
                Some(gw) => {
                    out.push(section("Ping to the router", &format!("ping -c 2 {gw}"), try_run(ctx, &["ping", "-c", "2", "-W", "2", &gw]).await))
                }
                None => out.push(section("Ping to the router", "ping -c 2 <router>", "(no default route)")),
            }
            out.push(section("Name lookup", "getent hosts download.opensuse.org", try_run(ctx, &["getent", "hosts", "download.opensuse.org"]).await));
        }
        "boot" => {
            out.push(section("Failed services", "systemctl --failed", try_run(ctx, &["systemctl", "--failed", "--no-pager"]).await));
            out.push(section("Boot time", "systemd-analyze time", try_run(ctx, &["systemd-analyze", "time"]).await));
            let blame = try_run(ctx, &["systemd-analyze", "blame", "--no-pager"]).await;
            out.push(section("What took long", "systemd-analyze blame", blame.lines().take(25).collect::<Vec<_>>().join("\n")));
        }
        "updates" => {
            let last = try_run(ctx, &["rpm", "-qa", "--last"]).await;
            out.push(section("Recently installed packages", "rpm -qa --last", last.lines().take(30).collect::<Vec<_>>().join("\n")));
        }
        "selinux" => {
            let avc = out.iter().find(|s| s.title == DENIALS_TITLE).map(|s| s.text.clone()).unwrap_or_default();
            let lines = crate::selinux::denial_lines(&avc);
            let why = match crate::selinux::audit2why_text(ctx, &lines).await {
                _ if lines.is_empty() => "(no denials to explain)".to_owned(),
                Some(t) => t,
                None => "(audit2why is not installed: it comes with policycoreutils-python-utils)".to_owned(),
            };
            out.push(section("What audit2why says", "ausearch -m avc,user_avc -ts today | audit2why", why));
            out.push(section("SELinux", "sestatus", crate::selinux::status_text()));
            let packages =
                try_run(ctx, &["rpm", "-q", "selinux-policy", "selinux-policy-targeted", "policycoreutils", "libselinux1", "container-selinux"])
                    .await;
            out.push(section("SELinux packages", "rpm -qa 'selinux-policy*'", packages));
        }
        "after-update" => {
            let last = try_run(ctx, &["rpm", "-qa", "--last"]).await;
            out.push(section("Recently installed packages", "rpm -qa --last", last.lines().take(30).collect::<Vec<_>>().join("\n")));
            let history = out.iter().find(|s| s.title == "Zypper history (the end)").map(|s| s.text.clone());
            let health = crate::boot::health(ctx, history.as_deref()).await;
            let text = health.facts.iter().map(|(k, v)| format!("{k}: {v}")).collect::<Vec<_>>().join("\n");
            out.push(section("Boot health", "yaist run /boot overview", text));
        }
        "other" => {
            out.push(section("Failed services", "systemctl --failed", try_run(ctx, &["systemctl", "--failed", "--no-pager"]).await));
            out.push(section("Disk space", "df -h", try_run(ctx, &["df", "-h", "-x", "tmpfs", "-x", "devtmpfs"]).await));
        }
        _ => {}
    }
    Ok(out)
}

/// The blocks of `lspci -k` for graphics devices.
fn graphics_devices(lspci: &str) -> String {
    let mut out = Vec::new();
    let mut keep = false;
    for l in lspci.lines() {
        if !l.starts_with(char::is_whitespace) {
            keep = ["VGA compatible controller", "3D controller", "Display controller"].iter().any(|c| l.contains(c));
        }
        if keep {
            out.push(l);
        }
    }
    if out.is_empty() {
        lspci.to_owned()
    } else {
        out.join("\n")
    }
}

/// The router, from `ip route`'s default route.
fn gateway(routes: &str) -> Option<String> {
    let l = routes.lines().find(|l| l.starts_with("default "))?;
    let mut words = l.split_whitespace();
    words.find(|w| *w == "via")?;
    let ip: std::net::IpAddr = words.next()?.parse().ok()?;
    Some(ip.to_string())
}

fn report_path() -> Result<std::path::PathBuf> {
    let home = std::env::var("HOME").map_err(|_| anyhow!("HOME is not set"))?;
    let date = yaist_core::date::local_stamp();
    Ok(std::path::Path::new(&home).join(format!("yaist-report-{}.txt", &date[..date.len().min(10)])))
}

fn shown_path(p: &std::path::Path) -> String {
    let home = std::env::var("HOME").unwrap_or_default();
    let s = p.to_string_lossy().into_owned();
    match s.strip_prefix(&home) {
        Some(rest) if !home.is_empty() => format!("~{rest}"),
        _ => s,
    }
}

/// Names of the saved Wi-Fi connections (usually the network's name).
async fn wifi_names(ctx: &Context) -> Vec<String> {
    if !has_tool("nmcli") {
        return Vec::new();
    }
    let out = ctx.read_ok(&["nmcli", "-t", "-f", "NAME,TYPE", "connection", "show"], &[0]).await.unwrap_or_default();
    out.lines()
        .filter_map(|l| {
            let (name, kind) = split_terse(l)?;
            (kind == "802-11-wireless").then_some(name)
        })
        .collect()
}

/// `name:type` from `nmcli -t`, where a ':' in the name is written `\:`.
fn split_terse(line: &str) -> Option<(String, String)> {
    let mut name = String::new();
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => name.push(chars.next()?),
            ':' => return Some((name, chars.collect())),
            c => name.push(c),
        }
    }
    None
}

/// Collects and saves the logs for a kind: what to show, and a title the
/// logs suggest for the report (the newest SELinux denial).
async fn collect(ctx: &Context, k: &Kind, hide_hostname: bool) -> Result<(String, Option<String>)> {
    let sections = gather(ctx, k).await?;
    let suggested = match k.id {
        "selinux" => sections.iter().find(|s| s.title == DENIALS_TITLE).and_then(|s| crate::selinux::denial_title(&s.text)),
        _ => None,
    };
    let d = &ctx.distro;
    let kernel = std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let mut text = format!(
        "YAiST troubleshooting report\nProblem: {}\nMade: {} (local time)\nSystem: {}, {}, kernel {}\nMAC addresses and Wi-Fi network names are masked.\n",
        k.title,
        local_time(now),
        if d.pretty.is_empty() { &d.id } else { &d.pretty },
        std::env::consts::ARCH,
        kernel.trim()
    );
    for s in &sections {
        text.push_str(&format!("\n## {}\n$ {}\n{}\n", s.title, s.command, s.text.trim_end()));
    }
    let mut masked = mask(&text, &wifi_names(ctx).await);
    let host = std::fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default().trim().to_owned();
    if hide_hostname && host.len() >= 3 {
        masked = masked.replace(&host, "<hostname>");
    }
    let path = report_path()?;
    write_private(&path, &masked).with_context(|| format!("saving {}", path.display()))?;

    let findings: Vec<String> = sections.iter().map(|s| format!("- {}: {}", s.title, summary(&s.text))).collect();
    let mut shown = format!(
        "Collected for {}: {}.
Saved to {}. MAC addresses and Wi-Fi network names are masked; read the file before you attach it to a bug report, and remove anything else you don't want to share.\n\nWhat YAiST found:\n{}\n",
        k.title.to_lowercase(),
        k.collects,
        shown_path(&path),
        findings.join("\n")
    );
    if k.id == "freeze" {
        let end = sections.iter().find(|s| s.title == "How the previous boot ended").map(|s| s.text.as_str()).unwrap_or("");
        shown.push_str(&format!("\n{}\n", shutdown_verdict(shutdown_clean(end))));
        let (ready, state) = crate::boot::kdump(ctx).await;
        if !ready {
            shown.push_str(&format!("Kernel crash dumps: {state}. {KDUMP_WHY} (/boot enable-kdump)\n"));
        }
    }
    if k.id == "after-update" || k.id == "boot" {
        shown.push_str(&format!("\n{AFTER_UPDATE_STEPS}\n"));
    }
    shown.push_str(&format!("\nTo report it: /troubleshoot report {} \"<what is wrong>\" (component {}).\n\n", k.id, component_for(k)));
    shown.push_str(&last_lines_head(&masked, 250));
    Ok((shown, suggested))
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// The first `n` lines, saying how many more there are.
fn last_lines_head(text: &str, n: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = lines[..lines.len().min(n)].join("\n");
    if lines.len() > n {
        out.push_str(&format!("\n[… {} more lines in the file …]", lines.len() - n));
    }
    out
}

/// One line about a section: how many entries, or what it said.
fn summary(text: &str) -> String {
    let t = text.trim();
    if t.starts_with('(') && !t.contains('\n') {
        return t.trim_matches(['(', ')']).to_owned();
    }
    let n = t.lines().count();
    if n == 1 {
        t.chars().take(100).collect()
    } else {
        format!("{n} lines")
    }
}

fn write_private(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(path)?;
    f.write_all(text.as_bytes())
}

// --- masking -------------------------------------------------------------

/// Masks what identifies the user's devices and places: the last three
/// bytes of MAC addresses (the first three name the maker, which helps
/// with drivers) and Wi-Fi network names, known ones and ones the logs
/// quote after "SSID" or "access point". IPv6 addresses made from a MAC
/// address (`…ff:fe12:3456`) lose the same three bytes.
pub fn mask(text: &str, wifi_names: &[String]) -> String {
    let mut t = text.to_owned();
    for name in wifi_names.iter().filter(|n| n.chars().count() >= 3) {
        t = t.replace(name.as_str(), "<wifi-name>");
    }
    mask_eui64(&mask_macs(&mask_ssid_keywords(&t)))
}

/// `fe80::a65e:60ff:fe12:3456` -> `fe80::a65e:60ff:fexx:xxxx`.
fn mask_eui64(text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let b = text.as_bytes();
    let hex = |i: usize| b.get(i).is_some_and(u8::is_ascii_hexdigit);
    let mut out = String::with_capacity(text.len());
    let (mut from, mut last) = (0, 0);
    while let Some(p) = lower[from..].find("ff:fe").map(|p| from + p) {
        let start = p + 5;
        // Two hex digits, ':', then the last group of one to four.
        let mut end = start + 3;
        if hex(start) && hex(start + 1) && b.get(start + 2) == Some(&b':') && hex(end) && p >= 2 && hex(p - 1) && hex(p - 2) {
            while hex(end) {
                end += 1;
            }
            if end - (start + 3) <= 4 {
                out.push_str(&text[last..start]);
                out.push_str("xx:xxxx");
                last = end;
            }
        }
        from = start.max(last);
    }
    out.push_str(&text[last..]);
    out
}

fn mask_macs(text: &str) -> String {
    let b = text.as_bytes();
    let is_mac = |s: &[u8]| -> Option<u8> {
        let sep = s[2];
        if sep != b':' && sep != b'-' {
            return None;
        }
        (0..6).all(|i| s[i * 3].is_ascii_hexdigit() && s[i * 3 + 1].is_ascii_hexdigit() && (i == 5 || s[i * 3 + 2] == sep)).then_some(sep)
    };
    let mut out = String::with_capacity(text.len());
    let (mut i, mut last) = (0, 0);
    while i + 17 <= b.len() {
        if let Some(sep) = is_mac(&b[i..i + 17]) {
            let joined = |c: u8| c.is_ascii_hexdigit() || c == sep;
            let before = i == 0 || !joined(b[i - 1]);
            let after = i + 17 == b.len() || !joined(b[i + 17]);
            if before && after {
                let sep = sep as char;
                out.push_str(&text[last..i + 8]);
                out.push_str(&format!("{sep}xx{sep}xx{sep}xx"));
                i += 17;
                last = i;
                continue;
            }
        }
        i += 1;
    }
    out.push_str(&text[last..]);
    out
}

fn mask_ssid_keywords(text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let b = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let (mut from, mut last) = (0, 0);
    loop {
        let next = ["ssid", "access point"].iter().filter_map(|k| lower[from..].find(k).map(|p| (from + p, k.len()))).min();
        let Some((pos, len)) = next else { break };
        let mut j = pos + len;
        let mut sep = false;
        while j < b.len() && matches!(b[j], b' ' | b'=' | b':') {
            sep |= b[j] != b' ';
            j += 1;
        }
        let range = if j < b.len() && (b[j] == b'\'' || b[j] == b'"') {
            text[j + 1..].find(b[j] as char).map(|end| (j + 1, j + 1 + end))
        } else if sep {
            let end = text[j..].find(|c: char| c.is_whitespace() || c == ',').map_or(b.len(), |e| j + e);
            Some((j, end))
        } else {
            None
        };
        match range {
            Some((s, e)) if e > s && &text[s..e] != "<wifi-name>" => {
                out.push_str(&text[last..s]);
                out.push_str("<wifi-name>");
                last = e;
                from = e;
            }
            _ => from = j.max(pos + len),
        }
    }
    out.push_str(&text[last..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_table_drives_forms_and_descriptions() {
        assert_eq!(KIND_IDS.len(), KINDS.len());
        for k in KINDS {
            assert!(COLLECT_DESCRIPTION.contains(&format!("{} = {}", k.id, k.title)), "{}", k.id);
            assert!(REPORT_DESCRIPTION.contains(k.id) && KIND_HELP.contains(k.id), "{}", k.id);
            assert_eq!(kind(k.id).id, k.id);
            assert!(!kind_commands(k.id).is_empty());
        }
        assert_eq!(kind("nonsense").id, "other");
    }

    #[test]
    fn components_are_bugzilla_components() {
        // Active in both "openSUSE Distribution" and "openSUSE Tumbleweed"
        // (Bugzilla REST API, 2026-11-30).
        // SELinux: in both too (2026-12-03).
        let known = [
            "Kernel",
            "GNOME",
            "KDE Applications",
            "Xfce",
            "Other",
            "X.Org",
            "X11 3rd Party Driver",
            "Sound",
            "Network",
            "Bootloader",
            "libzypp",
            "SELinux",
        ];
        for k in KINDS {
            assert!(known.contains(&component_for(k)), "{}: {}", k.id, component_for(k));
        }
        assert_eq!(desktop_component("GNOME"), "GNOME");
        assert_eq!(desktop_component("KDE"), "KDE Applications");
        assert_eq!(desktop_component("XFCE"), "Xfce");
        assert_eq!(desktop_component("ubuntu:GNOME"), "GNOME");
        assert_eq!(desktop_component(""), "Other");
    }

    #[test]
    fn masks_mac_addresses() {
        let log = "wlp2s0: authenticate with a4:5e:60:12:34:56 (try 1/3)\nether A4-5E-60-AB-CD-EF brd ff:ff:ff:ff:ff:ff";
        assert_eq!(mask(log, &[]), "wlp2s0: authenticate with a4:5e:60:xx:xx:xx (try 1/3)\nether A4-5E-60-xx-xx-xx brd ff:ff:ff:xx:xx:xx");
        // Not MAC addresses: times, IPv6, longer runs.
        for keep in ["10:12:07", "fe80::1/64", "2001:db8:0:1::abcd", "00:11:22:33:44:55:66", "Nov 30 10:12:07.123456", "1a:2b:3c:4d:5e"] {
            assert_eq!(mask(keep, &[]), keep);
        }
        assert_eq!(mask("[a4:5e:60:12:34:56]", &[]), "[a4:5e:60:xx:xx:xx]");
        assert_eq!(mask("ü a4:5e:60:12:34:56 ü", &[]), "ü a4:5e:60:xx:xx:xx ü");
        assert_eq!(mask("inet6 fe80::a65e:60ff:fe12:3456/64 scope link", &[]), "inet6 fe80::a65e:60ff:fexx:xxxx/64 scope link");
        assert_eq!(mask("2001:db8::1 ff:fe", &[]), "2001:db8::1 ff:fe");
    }

    #[test]
    fn masks_wifi_names() {
        let names = vec!["Kocman Home".to_owned(), "ab".to_owned()];
        let log = "NetworkManager: device (wlp2s0): Activation: starting connection 'Kocman Home'\nwlp2s0  wifi  connected  Kocman Home";
        let m = mask(log, &names);
        assert!(!m.contains("Kocman"), "{m}");
        assert_eq!(m.matches("<wifi-name>").count(), 2);
        // Too short to replace everywhere without garbling the log.
        assert!(mask("a tab b", &names).contains("tab"));
        // Quoted after SSID or access point, whatever the network.
        assert_eq!(
            mask("wpa_supplicant: Trying to associate with SSID 'Cafe Wifi'", &[]),
            "wpa_supplicant: Trying to associate with SSID '<wifi-name>'"
        );
        assert_eq!(mask("ssid=\"Neighbour\" freq=2412", &[]), "ssid=\"<wifi-name>\" freq=2412");
        assert_eq!(mask("SSID: Office5G channel 36", &[]), "SSID: <wifi-name> channel 36");
        assert_eq!(mask("(wifi) access point 'Hotel' has security", &[]), "(wifi) access point '<wifi-name>' has security");
        assert_eq!(mask("bssid=a4:5e:60:12:34:56", &[]), "bssid=<wifi-name>");
        // A word after "ssid" without = or quotes is left alone.
        assert_eq!(mask("scan found ssid list empty", &[]), "scan found ssid list empty");
        assert_eq!(mask("SSID '' hidden", &[]), "SSID '' hidden");
    }

    #[test]
    fn terse_nmcli_lines() {
        assert_eq!(split_terse("Home\\:5G:802-11-wireless"), Some(("Home:5G".into(), "802-11-wireless".into())));
        assert_eq!(split_terse("Wired connection 1:802-3-ethernet"), Some(("Wired connection 1".into(), "802-3-ethernet".into())));
        assert_eq!(split_terse("broken"), None);
    }

    #[test]
    fn helper_sections() {
        let out = "==> errors@0\nNov 30 a\nNov 30 b\n==> kdump\n(no kernel dumps)\n==> end@-1\n";
        let m = parse_sections(out);
        assert_eq!(m["errors@0"], "Nov 30 a\nNov 30 b");
        assert_eq!(m["kdump"], "(no kernel dumps)");
        assert_eq!(m["end@-1"], "");
        for k in KINDS {
            for (s, ..) in kind_logs(k.id) {
                assert!(validate::log_section(s).is_ok(), "{s}");
            }
        }
    }

    #[test]
    fn clean_and_unclean_shutdowns() {
        let clean =
            "2026-11-29T22:10:01+0100 systemd[1]: Reached target System Shutdown.\n2026-11-29T22:10:02+0100 systemd-journald[400]: Journal stopped";
        assert_eq!(shutdown_clean(clean), Some(true));
        assert_eq!(
            shutdown_clean("2026-11-29T22:10:01+0100 kernel: usb 1-2: new device\n2026-11-29T22:10:02+0100 gnome-shell[1]: frame"),
            Some(false)
        );
        assert_eq!(shutdown_clean("(No journal boot entry found for the specified boot (-1).)"), None);
        assert_eq!(shutdown_clean(""), None);
    }

    #[test]
    fn crashes_from_coredumpctl() {
        let json = r#"[{"time":1764500000000000,"pid":4242,"uid":1000,"gid":1000,"sig":11,"corefile":"present","exe":"/usr/bin/gnome-calculator","size":123},
                       {"time":1764600000000000,"pid":77,"uid":1000,"gid":1000,"sig":6,"corefile":"missing","exe":"/usr/bin/foo","size":null}]"#;
        let c = parse_crashes(json);
        assert_eq!(c.len(), 2);
        assert_eq!((c[0].pid, c[0].exe.as_str(), signal_name(c[0].signal)), (77, "/usr/bin/foo", "SIGABRT".to_owned()));
        assert_eq!(c[1].time, 1_764_500_000);
        assert!(parse_crashes("No coredumps found.").is_empty());
        let info = "           PID: 4242 (gnome-calculat)\n    Executable: /usr/bin/gnome-calculator\n Command Line: gnome-calculator";
        assert_eq!(executable(info), Some("/usr/bin/gnome-calculator"));
    }

    #[test]
    fn network_facts() {
        assert_eq!(gateway("default via 192.168.1.1 dev wlp2s0 proto dhcp metric 600\n192.168.1.0/24 dev wlp2s0"), Some("192.168.1.1".into()));
        assert_eq!(gateway("default dev wg0 scope link"), None);
        assert_eq!(gateway("default via -f dev x"), None);
        let lspci = "00:02.0 VGA compatible controller: Intel Corporation UHD Graphics\n\tKernel driver in use: i915\n00:1f.3 Audio device: Intel\n\tKernel driver in use: snd_hda_intel\n01:00.0 3D controller: NVIDIA\n\tKernel modules: nouveau";
        let g = graphics_devices(lspci);
        assert!(g.contains("i915") && g.contains("NVIDIA") && !g.contains("snd_hda_intel"), "{g}");
    }

    /// Kernel log lines as `yaist-helper logs kernel@0` prints them, from
    /// real reports (names and addresses changed).
    const SAMPLE_KERNEL_LOG: &str = "\
2026-12-03T08:00:01+0100 kernel: Linux version 6.12.0-160100.9-default
2026-12-03T08:00:02+0100 kernel: iwlwifi 0000:00:14.3: Direct firmware load for iwlwifi-so-a0-gf-a0-89.ucode failed with error -2
2026-12-03T08:00:02+0100 kernel: nvidia: loading out-of-tree module taints kernel.
2026-12-03T08:00:02+0100 kernel: amdgpu 0000:03:00.0: amdgpu: ring gfx_0.0.0 uses VM inv eng 0 on hub 0
2026-12-03T09:12:44+0100 kernel: amdgpu 0000:03:00.0: [drm:amdgpu_job_timedout [amdgpu]] *ERROR* ring gfx_0.0.0 timeout, signaled seq=1234, emitted seq=1236
2026-12-03T09:12:45+0100 kernel: amdgpu 0000:03:00.0: amdgpu: GPU reset begin!
2026-12-03T09:20:00+0100 kernel: firefox[4242]: segfault at 0 ip 00007f1e2a3b4c5d sp 00007ffd1e2f3a40 error 4 in libxul.so[7f1e28000000+5a00000]
2026-12-03T09:30:00+0100 kernel: Out of memory: Killed process 5151 (chromium) total-vm:12345678kB, anon-rss:8000000kB
2026-12-03T09:31:00+0100 kernel: blk_update_request: I/O error, dev sda, sector 123456 op 0x0:(READ) flags 0x0
2026-12-03T09:31:01+0100 kernel: blk_update_request: I/O error, dev sr0, sector 0 op 0x0:(READ)
2026-12-03T09:32:00+0100 kernel: BTRFS error (device nvme0n1p2): bdev /dev/nvme0n1p2 errs: wr 0, rd 0, flush 0, corrupt 3, gen 0
2026-12-03T09:40:00+0100 kernel: CPU3: Package temperature above threshold, cpu clock throttled (total events = 12)
2026-12-03T09:50:00+0100 kernel: usb 1-2: reset high-speed USB device number 3 using xhci_hcd
2026-12-03T09:50:10+0100 kernel: usb 1-2: reset high-speed USB device number 3 using xhci_hcd
2026-12-03T10:00:00+0100 kernel: watchdog: BUG: soft lockup - CPU#2 stuck for 26s! [kworker/2:1:123]";

    fn titles(found: &[Finding]) -> Vec<String> {
        found.iter().map(Finding::title).collect()
    }

    #[test]
    fn the_kernel_log_in_plain_words() {
        let found = scan(SAMPLE_KERNEL_LOG, "0");
        assert_eq!(
            titles(&found),
            [
                "The kernel ran into an error",
                "The graphics card hung: amdgpu",
                "Disk read or write errors",
                "File system errors",
                "Memory ran out (chromium)",
                "Programs crashed (firefox)",
                "Firmware is missing: iwlwifi-so-a0-gf-a0-89.ucode",
                "A module from outside openSUSE is loaded: nvidia",
                "The processor got too hot",
            ],
            "{found:#?}"
        );
        let gpu = &found[1];
        // The ring set-up line at boot is not a hang; the timeout and the reset are.
        assert_eq!(gpu.count, 2);
        assert!(gpu.example.contains("GPU reset begin"), "{}", gpu.example);
        assert!(!gpu.example.starts_with("2026"), "{}", gpu.example);
        // The CD drive without a disc is not a failing disk.
        assert_eq!(found[2].count, 1);
        assert_eq!(found[6].kind(), "network");
        // USB resets count from three on.
        assert!(found.iter().all(|f| !f.pattern.title.starts_with("A USB")));
        let more = format!("{SAMPLE_KERNEL_LOG}\n2026-12-03T09:51:00+0100 kernel: usb 1-2: reset high-speed USB device number 3 using xhci_hcd");
        assert!(titles(&scan(&more, "0")).contains(&"A USB device keeps resetting".to_owned()));
        assert!(scan("(no entries)", "0").is_empty());
        assert!(scan("2026-12-03T08:00:01+0100 kernel: Linux version 6.12.0", "0").is_empty());
    }

    #[test]
    fn findings_lead_somewhere() {
        let found = scan(SAMPLE_KERNEL_LOG, "-1");
        let kernel = &found[0];
        assert_eq!(kernel.title(), "The kernel ran into an error, the boot before");
        assert!(kernel.todo().starts_with("This is likely why the computer froze."));
        assert_eq!(kernel.offers(false), ["boot.enable_kdump", "packages.update_system", "troubleshoot.kernel_log"]);
        assert_eq!(kernel.offers(true), ["packages.update_system", "troubleshoot.kernel_log"]);
        let nv = "2026-12-03T09:00:00+0100 kernel: NVRM: Xid (PCI:0000:01:00): 79, pid=1234, name=Xorg, GPU has fallen off the bus.";
        let f = &scan(nv, "0")[0];
        assert_eq!((f.title(), f.offers(true)[0]), ("The graphics card hung: nvidia".to_owned(), "media.set_up"));
        assert!(f.todo().contains("NVIDIA driver"));
        assert_eq!(as_command("media.set_up", "graphics"), "/media set-up graphics");
        assert_eq!(as_command("boot.enable_kdump", ""), "/boot enable-kdump");
        // The previous boot counts only after a freeze.
        let mut logs = BTreeMap::new();
        logs.insert("kernel@-1".to_owned(), SAMPLE_KERNEL_LOG.to_owned());
        logs.insert("end@-1".to_owned(), "2026-12-02T22:10:01+0100 systemd[1]: Reached target System Shutdown.".to_owned());
        assert!(findings(&logs).is_empty());
        logs.insert("end@-1".to_owned(), "2026-12-02T22:10:01+0100 kernel: usb 1-2: new device".to_owned());
        assert!(findings(&logs).iter().all(|f| f.boot == "-1") && !findings(&logs).is_empty());
    }

    #[test]
    fn row_actions_offered_exist() {
        let reg = crate::registry();
        let m = reg.find_module("troubleshoot").unwrap();
        for p in PATTERNS {
            for a in p.offers {
                assert!(m.row_actions.contains(a), "{a} is offered but not a row action");
            }
        }
        for a in ["boot.enable_kdump", "media.set_up", "network.diagnose", "selinux.denials", "selinux.check_labels", crate::report::REPORT.id] {
            assert!(m.row_actions.contains(&a) && reg.get(a).is_some(), "{a}");
        }
        // Nobody types an id: Crash details is on the crash rows only.
        assert!(m.row_actions.contains(&CRASH_INFO.id));
    }

    #[test]
    fn report_observation() {
        let o = observation(kind("sound"), Some("No sound after resume"), "~/yaist-report-2026-11-30.txt", true);
        assert!(o.starts_with("No sound after resume\n\nKind of problem: Sound."), "{o}");
        assert!(o.contains("attached ~/yaist-report-2026-11-30.txt"));
        assert!(observation(kind("sound"), None, "x", false).contains("please"));
    }
}
