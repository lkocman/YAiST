//! SELinux: mode, booleans, recent denials with a likely fix, and the usual
//! fixes (labels, ports). Reading uses selinuxfs, /etc/selinux/config and the
//! journal; changes go through setsebool/setenforce/restorecon as root, and
//! yaist-helper for the ones of several steps (the mode for good, semanage).

use std::collections::HashMap;
use std::path::Path;

use anyhow::{bail, Result};
use yaist_core::shell_quote as sq;
use yaist_core::{validate, ActionSpec, Context, ModuleSpec, Output, Param, Registry, Risk, Table};

use crate::{boot, helper, packages};

const SELINUXFS: &str = "/sys/fs/selinux";
/// openSUSE's selinux-autorelabel relabels everything at boot when this exists.
const RELABEL_FLAG: &str = "/etc/selinux/.autorelabel";
const AUDIT2WHY: &str = "/usr/bin/audit2why";

const BOOLEANS: ActionSpec = ActionSpec {
    id: "selinux.booleans",
    title: "Booleans",
    description: "List SELinux booleans (policy switches such as httpd_can_network_connect) and their values.",
    risk: Risk::Read,
    params: &[Param::text("filter", "Only booleans containing this text").optional().check(validate::search_term)],
};

const STATUS: ActionSpec = ActionSpec {
    id: "selinux.status",
    title: "Status",
    description: "Show whether SELinux is enabled, its current and configured mode, and the policy.",
    risk: Risk::Read,
    params: &[],
};

const DENIALS: ActionSpec = ActionSpec {
    id: "selinux.denials",
    title: "Recent denials",
    description:
        "Show recent SELinux AVC denials from the audit log, each with a likely fix. Use this when something fails with 'permission denied' and SELinux may be the cause.",
    risk: Risk::Read,
    params: &[Param::integer("limit", "How many denials to show").default("10")],
};

const SET_BOOLEAN: ActionSpec = ActionSpec {
    id: "selinux.set_boolean",
    title: "Set boolean",
    description: "Turn an SELinux boolean on or off.",
    risk: Risk::Change,
    params: &[
        Param::text("boolean", "Boolean name, e.g. httpd_can_network_connect").check(validate::name),
        Param::boolean("value", "On (true) or off (false)").required(),
        Param::boolean("persistent", "Keep the setting after reboot").default("true"),
    ],
};

const SET_MODE: ActionSpec = ActionSpec {
    id: "selinux.set_mode",
    title: "Set mode",
    description: "Switch SELinux between enforcing and permissive, now and (by default) after reboots too. Permissive only logs denials and weakens security. Also turns a disabled SELinux on at the next boot, which then relabels every file and takes long.",
    risk: Risk::Dangerous,
    params: &[
        Param::choice("mode", &["enforcing", "permissive"], "New mode"),
        Param::boolean("persistent", "Keep the mode after reboot (writes /etc/selinux/config)").default("true"),
    ],
};

pub const SET_UP: ActionSpec = ActionSpec {
    id: "selinux.set_up",
    title: "Set up SELinux",
    description: "Move this system to SELinux, e.g. from AppArmor: take a snapshot, install the SELinux pattern (patterns-base-selinux, with the targeted policy), set the kernel options security=selinux and selinux=1 (and enforcing=0 where an enforcing option is set), and start permissive at the next boot, which relabels every file and takes long. Afterwards check Recent denials, then turn enforcing on. Not for immutable systems: they come with SELinux.",
    risk: Risk::Dangerous,
    params: &[],
};

const RESTORE_LABELS: ActionSpec = ActionSpec {
    id: "selinux.restore_labels",
    title: "Restore labels",
    description: "Give the files under a directory the SELinux labels the policy expects (restorecon). The fix for files moved or copied into place, which keep the label of where they came from.",
    risk: Risk::Change,
    params: &[Param::text("path", "Directory or file, e.g. /srv/www").check(validate::selinux_path)],
};

const ALLOW_PORT: ActionSpec = ActionSpec {
    id: "selinux.allow_port",
    title: "Allow port",
    description: "Let a service use a port SELinux doesn't expect it on, by giving the port the service's port type (e.g. http_port_t for a web server on 8080). The fix for denials of name_bind or name_connect.",
    risk: Risk::Change,
    params: &[
        Param::text("type", "Port type of the service, e.g. http_port_t").check(validate::selinux_type),
        Param::text("port", "Port number, 1-65535").check(validate::single_port),
        Param::choice("proto", &["tcp", "udp"], "Protocol").default("tcp"),
    ],
};

const LABEL_PATH: ActionSpec = ActionSpec {
    id: "selinux.label_path",
    title: "Label directory",
    description: "Make a directory outside the usual places, and everything in it, carry an SELinux type for good (e.g. httpd_sys_content_t for a web root in /data/www), then relabel it.",
    risk: Risk::Change,
    params: &[
        Param::text("path", "Directory, e.g. /data/www").check(validate::selinux_path),
        Param::text("type", "File type, e.g. httpd_sys_content_t").check(validate::selinux_type),
    ],
};

pub fn register(reg: &mut Registry) {
    reg.module(ModuleSpec {
        id: "selinux",
        title: "SELinux",
        tagline: "Mode, booleans and denials",
        overview: BOOLEANS.id,
        row_actions: &[SET_BOOLEAN.id],
        overview_needs_admin: false,
    });

    reg.action(BOOLEANS, |_, args| async move { booleans(args.opt_str("filter")) });
    reg.action(STATUS, |_, _| async move { Ok(status()) });
    reg.action(DENIALS, |ctx, args| async move { denials(&ctx, args.int("limit").clamp(1, 50) as usize).await });

    reg.action(SET_BOOLEAN, |ctx, args| async move {
        require_enabled()?;
        let name = args.str("boolean");
        if !Path::new(SELINUXFS).join("booleans").join(name).exists() {
            bail!("no SELinux boolean called '{name}'");
        }
        let value = if args.bool("value") { "on" } else { "off" };
        let mut argv = vec!["/usr/sbin/setsebool"];
        if args.bool("persistent") {
            argv.push("-P");
        }
        argv.extend([name, value]);
        ctx.run_privileged(&argv).await?;
        Ok(Output::Done(format!("{name} turned {value}{}", if args.bool("persistent") { " (persistent)" } else { " (until reboot)" })))
    });

    reg.action(SET_MODE, |ctx, args| async move {
        let mode = args.str("mode");
        let persistent = args.bool("persistent");
        let cmdline = std::fs::read_to_string("/proc/cmdline").unwrap_or_default();
        if !enabled() {
            if !persistent {
                bail!("SELinux is not running, so there is no mode to change until a reboot. Keep 'persistent' on to turn it on at the next boot.");
            }
            if let Some(why) = cannot_start(&cmdline, &std::fs::read_to_string("/sys/kernel/security/lsm").unwrap_or_default()) {
                bail!("{why}");
            }
            let policy = match configured("SELINUXTYPE") {
                p if p.is_empty() => "targeted".to_owned(),
                p => p,
            };
            if !Path::new("/etc/selinux").join(&policy).join("policy").is_dir() {
                bail!("the SELinux policy '{policy}' is not installed: install the SELinux pattern (patterns-base-selinux) first");
            }
            helper::run(&ctx, &["selinux-set-mode", mode]).await?;
            let aligned = align_kernel_option(&ctx, mode).await?;
            return Ok(Output::Done(format!(
                "SELinux will be {mode} after the next reboot{aligned}. That boot relabels every file, which can take many minutes on a big disk: don't switch the computer off while it runs."
            )));
        }
        if persistent {
            helper::run(&ctx, &["selinux-set-mode", mode]).await?;
        } else {
            ctx.run_privileged(&["/usr/sbin/setenforce", if mode == "enforcing" { "1" } else { "0" }]).await?;
        }
        let aligned = if persistent { align_kernel_option(&ctx, mode).await? } else { String::new() };
        Ok(Output::Done(format!(
            "SELinux is now {mode}{}{aligned}",
            if persistent { ", also after reboots" } else { " until the next reboot, which brings back the mode it boots with" }
        )))
    });

    reg.action(SET_UP, |ctx, _| async move { set_up(&ctx).await });
    reg.already_done(SET_UP.id, |_, _| async move {
        match state() {
            State::Enforcing | State::Permissive { .. } => Some(format!("SELinux is already running ({})", current_mode())),
            State::AtNextBoot(mode) => Some(format!("SELinux is already set up: it starts {mode} at the next boot")),
            State::Off => Some("SELinux is already installed, only turned off: use Set mode (enforcing)".to_owned()),
            State::NotSetUp(_) => None,
        }
    });
    reg.shell(SET_UP.id, |_, _| {
        vec![
            "sudo snapper create --description 'before setting up SELinux'".into(),
            "sudo zypper install patterns-base-selinux".into(),
            "sudo update-bootloader --add-option security=selinux --config".into(),
            "sudo update-bootloader --add-option selinux=1 --config".into(),
            "sudo sed -i 's/^SELINUX=.*/SELINUX=permissive/' /etc/selinux/config".into(),
            "sudo touch /etc/selinux/.autorelabel".into(),
            "sudo reboot   # the first boot relabels every file".into(),
        ]
    });
    reg.action(RESTORE_LABELS, |ctx, args| async move {
        require_enabled()?;
        let path = args.str("path");
        if matches!(std::fs::symlink_metadata(path), Err(e) if e.kind() == std::io::ErrorKind::NotFound) {
            bail!("{path} does not exist");
        }
        let out = ctx.run_privileged(&["/usr/sbin/restorecon", "-R", "-v", "--", path]).await?;
        Ok(Output::Done(match out.lines().filter(|l| l.contains("Relabeled")).count() {
            0 => format!("The labels under {path} were already right"),
            1 => format!("Fixed the label of 1 file under {path}"),
            n => format!("Fixed the labels of {n} files under {path}"),
        }))
    });

    reg.action(ALLOW_PORT, |ctx, args| async move {
        require_enabled()?;
        let (kind, port, proto) = (args.str("type"), args.str("port"), args.str("proto"));
        helper::run(&ctx, &["selinux-allow-port", kind, port, proto]).await?;
        Ok(Output::Done(format!("Port {port}/{proto} now has the type {kind}")))
    });

    reg.action(LABEL_PATH, |ctx, args| async move {
        require_enabled()?;
        let (path, kind) = (args.str("path"), args.str("type"));
        helper::run(&ctx, &["selinux-label-path", path, kind]).await?;
        Ok(Output::Done(format!("{path} and everything in it now carry {kind}, also after a relabel")))
    });

    // The running value only: the one kept for after a reboot is in the
    // policy store, readable by root alone, so a persistent change still asks.
    reg.already_done(SET_BOOLEAN.id, |_, args| async move {
        let name = args.str("boolean");
        let on = boolean_value(name)?;
        (on == args.bool("value") && !args.bool("persistent")).then(|| format!("{name} is already {}", if on { "on" } else { "off" }))
    });
    // /etc/selinux/config is readable by everyone, so both modes can be checked.
    reg.already_done(SET_MODE.id, |_, args| async move {
        let mode = args.str("mode");
        let persistent = args.bool("persistent");
        (enabled() && current_mode() == mode && (!persistent || configured("SELINUX") == mode))
            .then(|| format!("SELinux is already {mode}{}", if persistent { ", also after reboots" } else { "" }))
    });

    reg.shell(BOOLEANS.id, |a, _| {
        vec![match a.opt_str("filter") {
            Some(f) => format!("getsebool -a | grep {}", sq(f)),
            None => "getsebool -a".into(),
        }]
    });
    reg.shell(STATUS.id, |_, _| vec!["sestatus".into()]);
    reg.shell(DENIALS.id, |_, _| vec!["sudo ausearch --message avc --start recent | audit2why".into()]);
    reg.shell(SET_BOOLEAN.id, |a, _| {
        let p = if a.bool("persistent") { " -P" } else { "" };
        vec![format!("sudo setsebool{p} {} {}", sq(a.str("boolean")), if a.bool("value") { "on" } else { "off" })]
    });
    reg.shell(SET_MODE.id, |a, _| {
        let mode = a.str("mode");
        let mut lines = vec![format!("sudo setenforce {}", if mode == "enforcing" { "1" } else { "0" })];
        if a.bool("persistent") {
            lines.push(format!("sudo sed -i 's/^SELINUX=.*/SELINUX={mode}/' /etc/selinux/config"));
        }
        lines
    });
    reg.shell(RESTORE_LABELS.id, |a, _| vec![format!("sudo restorecon -R -v {}", sq(a.str("path")))]);
    reg.shell(ALLOW_PORT.id, |a, _| {
        vec![format!(
            "sudo semanage port -a -t {} -p {} {}   # -m instead of -a if the port has a type",
            a.str("type"),
            a.str("proto"),
            a.str("port")
        )]
    });
    reg.shell(LABEL_PATH.id, |a, _| {
        let path = a.str("path");
        vec![
            format!("sudo semanage fcontext -a -t {} {}", a.str("type"), sq(&validate::selinux_fcontext_spec(path))),
            format!("sudo restorecon -R -v {}", sq(path)),
        ]
    });
}

fn enabled() -> bool {
    Path::new(SELINUXFS).join("enforce").exists()
}

fn require_enabled() -> Result<()> {
    if !enabled() {
        bail!("SELinux is not enabled on this system ({})", lsm_summary());
    }
    Ok(())
}

fn configured(key: &str) -> String {
    std::fs::read_to_string("/etc/selinux/config")
        .unwrap_or_default()
        .lines()
        .find_map(|l| l.trim().strip_prefix(key)?.trim_start().strip_prefix('='))
        .unwrap_or("")
        .trim()
        .to_owned()
}

fn current_mode() -> &'static str {
    match std::fs::read_to_string(format!("{SELINUXFS}/enforce")).unwrap_or_default().trim() {
        "1" => "enforcing",
        "0" => "permissive",
        _ => "disabled",
    }
}

/// A persistent mode also goes into the kernel options when they already
/// have enforcing=: the kernel option wins over /etc/selinux/config at boot,
/// so both have to say the same. Without one, the config decides and the
/// options stay as they are. What to add to the outcome.
async fn align_kernel_option(ctx: &Context, mode: &str) -> Result<String> {
    let want = if mode == "enforcing" { "1" } else { "0" };
    match kernel_param(&boot::next_boot_options(ctx).await, "enforcing") {
        Some(v) if v != want => {
            boot::set_options(ctx, &[&format!("enforcing={want}")]).await?;
            Ok(format!(", and the kernel option enforcing={want} to match"))
        }
        _ => Ok(String::new()),
    }
}

/// What the SELinux switch shows.
#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Enforcing,
    /// Running permissive; `until_reboot`: the system boots enforcing.
    Permissive {
        until_reboot: bool,
    },
    /// Not running yet, set to start in this mode at the next boot.
    AtNextBoot(String),
    /// Installed and able to start, but turned off.
    Off,
    /// Needs setting up first (another security module, no policy,
    /// selinux=0); why, in plain words.
    NotSetUp(String),
}

pub fn state() -> State {
    let configured_mode = configured("SELINUX");
    if enabled() {
        return if current_mode() == "enforcing" { State::Enforcing } else { State::Permissive { until_reboot: configured_mode == "enforcing" } };
    }
    let relabel = Path::new(RELABEL_FLAG).exists() || Path::new("/.autorelabel").exists();
    if relabel && matches!(configured_mode.as_str(), "enforcing" | "permissive") {
        return State::AtNextBoot(configured_mode);
    }
    let cmdline = std::fs::read_to_string("/proc/cmdline").unwrap_or_default();
    let lsm = std::fs::read_to_string("/sys/kernel/security/lsm").unwrap_or_default();
    let policy = match configured("SELINUXTYPE") {
        p if p.is_empty() => "targeted".to_owned(),
        p => p,
    };
    if let Some(why) = cannot_start(&cmdline, &lsm) {
        return State::NotSetUp(why);
    }
    if !Path::new("/etc/selinux").join(&policy).join("policy").is_dir() {
        return State::NotSetUp("The SELinux policy isn't installed.".into());
    }
    State::Off
}

/// Set up SELinux: snapshot, pattern, kernel options, permissive at the
/// next boot with a relabel.
async fn set_up(ctx: &Context) -> Result<Output> {
    if ctx.distro.transactional {
        bail!("Immutable systems come with SELinux set up; this one has it turned off by its boot options or configuration: see SELinux → Status");
    }
    let snapshot = boot::snapshot_first(ctx, "before setting up SELinux").await?;
    packages::pkg_op(ctx, "install", &["patterns-base-selinux"]).await?;
    let mut opts = vec!["security=selinux", "selinux=1"];
    // An enforcing= option overrides the config at boot: start permissive.
    if kernel_param(&boot::next_boot_options(ctx).await, "enforcing").is_some() {
        opts.push("enforcing=0");
    }
    boot::set_options(ctx, &opts).await?;
    helper::run(ctx, &["selinux-set-mode", "permissive", "--next-boot"]).await?;
    let snap = snapshot.map(|n| format!(" (snapshot {n} taken first)")).unwrap_or_default();
    Ok(Output::Done(format!(
        "SELinux is set up{snap}: it starts permissive at the next boot, which relabels every file and takes long (don't switch the computer off). Then check SELinux → Recent denials and turn it on (enforcing)."
    )))
}

/// The last value of a kernel parameter (the kernel uses the last one).
fn kernel_param<'a>(cmdline: &'a str, key: &str) -> Option<&'a str> {
    cmdline.split_whitespace().filter_map(|w| w.strip_prefix(key)?.strip_prefix('=')).next_back()
}

/// Why SELinux can't start at the next boot just by changing its config:
/// `selinux=0` on the kernel command line, or another security module.
fn cannot_start(cmdline: &str, lsm: &str) -> Option<String> {
    if kernel_param(cmdline, "selinux") == Some("0") {
        return Some(
            "The kernel command line has selinux=0, which keeps SELinux off whatever its configuration says. SELinux → Set up SELinux changes it to selinux=1."
                .into(),
        );
    }
    if lsm.split(',').any(|m| m.trim() == "selinux") {
        return None;
    }
    Some(if lsm.contains("apparmor") {
        "This system boots with AppArmor. SELinux → Set up SELinux moves it to SELinux (the SELinux pattern and the kernel options security=selinux selinux=1).".into()
    } else {
        "The kernel doesn't start SELinux. SELinux → Set up SELinux adds the kernel options security=selinux selinux=1.".into()
    })
}

/// A kernel command line that boots another mode than the config asks for.
fn boot_override(cmdline: &str, mode: &str) -> Option<String> {
    match (kernel_param(cmdline, "enforcing"), mode) {
        (Some("0"), "enforcing") => {
            Some("But the kernel command line has enforcing=0, so the system still boots permissive: remove it from the kernel boot options.".into())
        }
        (Some("1"), "permissive") => {
            Some("But the kernel command line has enforcing=1, so the system still boots enforcing: remove it from the kernel boot options.".into())
        }
        _ => None,
    }
}

/// "SELinux enforcing", "AppArmor" or "none": for the system overview.
pub fn lsm_summary() -> String {
    if enabled() {
        return format!("SELinux {}", current_mode());
    }
    let lsm = std::fs::read_to_string("/sys/kernel/security/lsm").unwrap_or_default();
    if lsm.contains("apparmor") {
        "AppArmor".into()
    } else {
        "none".into()
    }
}

fn status() -> Output {
    let cmdline = std::fs::read_to_string("/proc/cmdline").unwrap_or_default();
    let at_boot = configured("SELINUX");
    if !enabled() {
        let mut facts = vec![("SELinux".into(), "not enabled".into()), ("Security module".into(), lsm_summary())];
        if !at_boot.is_empty() {
            facts.push(("Mode at boot".into(), at_boot));
        }
        let lsm = std::fs::read_to_string("/sys/kernel/security/lsm").unwrap_or_default();
        let how = cannot_start(&cmdline, &lsm)
            .unwrap_or_else(|| "Turn it on (Set mode: enforcing), then reboot; the first boot relabels every file".into());
        facts.push(("To turn it on".into(), how));
        return Output::Facts(facts);
    }
    let count = std::fs::read_dir(format!("{SELINUXFS}/booleans")).map(|d| d.count()).unwrap_or(0);
    let mut facts = vec![
        ("Mode".into(), current_mode().into()),
        ("Mode at boot".into(), at_boot.clone()),
        ("Policy".into(), configured("SELINUXTYPE")),
        ("Booleans".into(), count.to_string()),
    ];
    if let Some(note) = boot_override(&cmdline, &at_boot) {
        facts.push(("Kernel command line".into(), note));
    }
    if Path::new(RELABEL_FLAG).exists() || Path::new("/.autorelabel").exists() {
        facts.push(("Next boot".into(), "relabels every file (takes long)".into()));
    }
    Output::Facts(facts)
}

/// A boolean's running value; `None` when there is no such boolean.
fn boolean_value(name: &str) -> Option<bool> {
    let raw = std::fs::read_to_string(Path::new(SELINUXFS).join("booleans").join(name)).ok()?;
    Some(raw.split_whitespace().next() == Some("1"))
}

fn booleans(filter: Option<&str>) -> Result<Output> {
    require_enabled()?;
    let mut t = Table::new(&[("boolean", "Boolean"), ("setting", "Value")]);
    let mut names: Vec<String> =
        std::fs::read_dir(format!("{SELINUXFS}/booleans"))?.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    for name in names.into_iter().filter(|n| filter.is_none_or(|f| n.contains(f))) {
        let on = boolean_value(&name).unwrap_or(false);
        t.push(vec![name, if on { "on" } else { "off" }.into()]);
    }
    Ok(Output::Table(t))
}

async fn denials(ctx: &Context, limit: usize) -> Result<Output> {
    require_enabled()?;
    let text =
        ctx.run(&["journalctl", "_TRANSPORT=audit", "--lines", "2000", "--no-pager", "--output", "short-iso", "--quiet"]).await.unwrap_or_default();
    let found: Vec<&str> = text.lines().filter(|l| l.contains("avc:") && l.contains("denied")).collect();
    if found.is_empty() {
        return Ok(Output::Text(
            "No SELinux denials found in the journal. If auditd is running, denials are in /var/log/audit/audit.log, readable by root only.".into(),
        ));
    }
    let recent = &found[found.len().saturating_sub(limit)..];
    let booleans = audit2why_booleans(ctx, recent).await;
    let mut t = Table::new(&[("time", "Time"), ("process", "Process"), ("denied", "Denied"), ("target", "On"), ("fix", "Likely fix")])
        .essential(&["process", "denied", "fix"]);
    for line in recent {
        let avc = parse_avc(line);
        let fix = likely_fix(&avc, booleans.get(line.trim()).map(Vec::as_slice).unwrap_or(&[]));
        let target = match (avc.path.is_empty(), avc.name.is_empty(), avc.port()) {
            (_, _, Some(port)) => format!("port {port} ({})", avc.target),
            (false, _, _) => format!("{} ({})", avc.path, avc.target),
            (true, false, _) => format!("{} ({})", avc.name, avc.target),
            _ => avc.target.clone(),
        };
        t.push(vec![avc.time.clone(), avc.comm.clone(), format!("{} on {}", avc.perms, avc.class), target, fix]);
    }
    Ok(Output::Table(t))
}

/// The booleans audit2why names for each denial line, when it is installed
/// (policycoreutils-python-utils, not there by default). It reads the policy
/// file, which everyone may read, so this needs no root.
async fn audit2why_booleans(ctx: &Context, lines: &[&str]) -> HashMap<String, Vec<String>> {
    let mut found = HashMap::new();
    let Some(policy) = policy_file() else { return found };
    if !Path::new(AUDIT2WHY).exists() {
        return found;
    }
    let dir = std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let input = dir.join(format!("yaist-avc-{}.log", std::process::id()));
    let written = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&input)
        .and_then(|mut f| std::io::Write::write_all(&mut f, (lines.join("\n") + "\n").as_bytes()));
    if written.is_ok() {
        if let (Some(p), Some(i)) = (policy.to_str(), input.to_str()) {
            if let Ok(out) = ctx.read_ok(&[AUDIT2WHY, "-p", p, "-i", i], &[0]).await {
                found = parse_audit2why(&out);
            }
        }
    }
    let _ = std::fs::remove_file(&input);
    found
}

/// The newest compiled policy of the configured type.
fn policy_file() -> Option<std::path::PathBuf> {
    let kind = match configured("SELINUXTYPE") {
        k if k.is_empty() => "targeted".to_owned(),
        k => k,
    };
    if validate::name(&kind).is_err() {
        return None;
    }
    let dir = Path::new("/etc/selinux").join(kind).join("policy");
    let mut files: Vec<(u32, std::path::PathBuf)> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok())
        .filter_map(|e| Some((e.file_name().to_str()?.strip_prefix("policy.")?.parse().ok()?, e.path())))
        .collect();
    files.sort();
    files.pop().map(|(_, p)| p)
}

/// audit2why repeats each denial unindented, then explains it indented,
/// with `# setsebool -P <boolean> 1` for each boolean that would allow it.
fn parse_audit2why(out: &str) -> HashMap<String, Vec<String>> {
    let mut map: HashMap<String, Vec<String>> = HashMap::new();
    let mut current: Option<String> = None;
    for line in out.lines() {
        if line.contains("avc:") && !line.starts_with(char::is_whitespace) {
            current = Some(line.trim().to_owned());
            map.entry(line.trim().to_owned()).or_default();
        } else if let (Some(key), Some(rest)) = (&current, line.trim().strip_prefix("# setsebool -P ")) {
            if let Some(name) = rest.split_whitespace().next().filter(|n| validate::name(n).is_ok()) {
                map.entry(key.clone()).or_default().push(name.to_owned());
            }
        }
    }
    map
}

#[derive(Debug, Default)]
struct Avc {
    time: String,
    comm: String,
    perms: String,
    /// Types (third part of the context): the process's and the object's.
    source: String,
    target: String,
    class: String,
    name: String,
    path: String,
    src: String,
    dest: String,
}

impl Avc {
    fn port(&self) -> Option<&str> {
        if !self.class.ends_with("_socket") {
            return None;
        }
        let p = if self.perms.contains("name_bind") { &self.src } else { &self.dest };
        (validate::single_port(p).is_ok()).then_some(p.as_str())
    }
}

fn parse_avc(line: &str) -> Avc {
    let field = |key: &str| -> String {
        let needle = format!(" {key}=");
        let Some(at) = line.find(&needle) else { return String::new() };
        let rest = &line[at + needle.len()..];
        let value = match rest.strip_prefix('"') {
            Some(q) => q.split('"').next().unwrap_or(""),
            None => rest.split_whitespace().next().unwrap_or(""),
        };
        value.to_owned()
    };
    let kind = |ctx: String| ctx.split(':').nth(2).unwrap_or("").to_owned();
    let perms = line.split_once("{ ").and_then(|(_, r)| r.split_once(" }")).map(|(p, _)| p.trim().to_owned()).unwrap_or_default();
    let time = line.split_whitespace().next().filter(|t| t.starts_with(|c: char| c.is_ascii_digit())).unwrap_or("").to_owned();
    Avc {
        time,
        comm: field("comm"),
        perms,
        source: kind(field("scontext")),
        target: kind(field("tcontext")),
        class: field("tclass"),
        name: field("name"),
        path: field("path"),
        src: field("src"),
        dest: field("dest"),
    }
}

/// Port types that mean "nobody claimed this port": a service denied one
/// needs its own port type added.
const UNCLAIMED_PORTS: &[&str] = &["unreserved_port_t", "reserved_port_t", "hi_reserved_port_t", "port_t", "ephemeral_port_t"];
/// File types that usually mean a file came from somewhere else (moved out
/// of a home directory or /tmp) or was never labelled.
const MISLABELED: &[&str] = &["user_home_t", "user_home_dir_t", "admin_home_t", "user_tmp_t", "tmp_t", "default_t", "unlabeled_t"];
const FILE_CLASSES: &[&str] = &["file", "dir", "lnk_file", "sock_file", "fifo_file"];

/// The port type a few common services listen on.
fn port_type_for(domain: &str) -> Option<&'static str> {
    Some(match domain {
        "httpd_t" => "http_port_t",
        "sshd_t" => "ssh_port_t",
        "named_t" => "dns_port_t",
        "postgresql_t" => "postgresql_port_t",
        "mysqld_t" => "mysqld_port_t",
        "squid_t" => "squid_port_t",
        "smbd_t" => "smbd_port_t",
        "postfix_master_t" | "postfix_smtpd_t" => "smtp_port_t",
        _ => return None,
    })
}

/// One line saying what most likely fixes a denial, as a /command. Booleans
/// come from audit2why; nis_enabled is left out, it opens every port.
fn likely_fix(avc: &Avc, booleans: &[String]) -> String {
    let boolean = booleans.iter().find(|b| *b != "nis_enabled").map(|b| format!("/selinux set-boolean {b} on"));
    if let Some(port) = avc.port().filter(|_| avc.perms.contains("name_bind") || avc.perms.contains("name_connect")) {
        if UNCLAIMED_PORTS.contains(&avc.target.as_str()) {
            let proto = if avc.class == "udp_socket" { "udp" } else { "tcp" };
            return match port_type_for(&avc.source) {
                Some(kind) => format!("/selinux allow-port {kind} {port} {proto}"),
                None => format!("/selinux allow-port TYPE {port} {proto} (TYPE: the port type {} uses; semanage port -l lists them)", avc.comm),
            };
        }
        return boolean.unwrap_or_else(|| "none known".into());
    }
    if FILE_CLASSES.contains(&avc.class.as_str()) && MISLABELED.contains(&avc.target.as_str()) {
        let dir = Path::new(&avc.path);
        let dir = if avc.class == "dir" { Some(dir) } else { dir.parent() };
        let restore = match dir.and_then(Path::to_str).filter(|d| validate::selinux_path(d).is_ok()) {
            Some(d) => format!("/selinux restore-labels {d}"),
            None => format!("/selinux restore-labels DIR (the directory that holds {})", if avc.name.is_empty() { "the file" } else { &avc.name }),
        };
        return match boolean {
            Some(b) => format!("{restore}, or if it belongs where it is: {b}"),
            None => restore,
        };
    }
    boolean.unwrap_or_else(|| "none known".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    const BIND: &str = r#"2026-11-30T10:00:00+0100 host audit[1234]: AVC avc:  denied  { name_bind } for  pid=1234 comm="httpd" src=8081 scontext=system_u:system_r:httpd_t:s0 tcontext=system_u:object_r:unreserved_port_t:s0 tclass=tcp_socket permissive=0"#;
    const CONNECT: &str = r#"2026-11-30T10:00:01+0100 host audit[1234]: AVC avc:  denied  { name_connect } for  pid=1234 comm="httpd" dest=5432 scontext=system_u:system_r:httpd_t:s0 tcontext=system_u:object_r:postgresql_port_t:s0 tclass=tcp_socket permissive=0"#;
    const HOME_FILE: &str = r#"2026-11-30T10:00:02+0100 host audit[1234]: AVC avc:  denied  { read } for  pid=1234 comm="httpd" name="index.html" dev="vda2" ino=1 scontext=system_u:system_r:httpd_t:s0 tcontext=unconfined_u:object_r:user_home_t:s0 tclass=file permissive=0"#;

    #[test]
    fn parses_denials() {
        let a = parse_avc(BIND);
        assert_eq!((a.comm.as_str(), a.perms.as_str(), a.source.as_str(), a.target.as_str()), ("httpd", "name_bind", "httpd_t", "unreserved_port_t"));
        assert_eq!(a.port(), Some("8081"));
        assert_eq!(a.time, "2026-11-30T10:00:00+0100");
        assert_eq!(parse_avc(CONNECT).port(), Some("5432"));
        assert_eq!(parse_avc(HOME_FILE).name, "index.html");
        assert_eq!(parse_avc(HOME_FILE).port(), None);
    }

    #[test]
    fn suggests_fixes() {
        // An unclaimed port: give it the service's type, never nis_enabled.
        assert_eq!(likely_fix(&parse_avc(BIND), &["nis_enabled".into()]), "/selinux allow-port http_port_t 8081 tcp");
        // A port that already has its type: the boolean audit2why names.
        let both = ["httpd_can_network_connect".to_owned(), "httpd_can_network_connect_db".to_owned()];
        assert_eq!(likely_fix(&parse_avc(CONNECT), &both), "/selinux set-boolean httpd_can_network_connect on");
        assert_eq!(likely_fix(&parse_avc(CONNECT), &[]), "none known");
        // A file from a home directory.
        let fix = likely_fix(&parse_avc(HOME_FILE), &["httpd_read_user_content".into()]);
        assert!(fix.starts_with("/selinux restore-labels DIR (the directory that holds index.html)"), "{fix}");
        assert!(fix.ends_with("/selinux set-boolean httpd_read_user_content on"), "{fix}");
        let with_path = HOME_FILE.replace("name=\"index.html\"", "path=\"/srv/www/index.html\"");
        assert_eq!(likely_fix(&parse_avc(&with_path), &[]), "/selinux restore-labels /srv/www");
        let unknown = BIND.replace("httpd_t", "game_t");
        assert!(likely_fix(&parse_avc(&unknown), &[]).starts_with("/selinux allow-port TYPE 8081 tcp"));
    }

    #[test]
    fn reads_audit2why() {
        let out = format!(
            "{CONNECT}\n\n\tWas caused by:\n\tOne of the following booleans was set incorrectly.\n\tAllow access by executing:\n\t# setsebool -P httpd_can_network_connect 1\n\t# setsebool -P httpd_can_network_connect_db 1\n{BIND}\n\n\tWas caused by:\n\t# setsebool -P nis_enabled 1\n"
        );
        let map = parse_audit2why(&out);
        assert_eq!(map[CONNECT], ["httpd_can_network_connect", "httpd_can_network_connect_db"]);
        assert_eq!(map[BIND], ["nis_enabled"]);
    }

    #[test]
    fn kernel_command_line() {
        let cmdline = "BOOT_IMAGE=/vmlinuz root=UUID=x security=selinux selinux=1 enforcing=0 quiet";
        assert_eq!(kernel_param(cmdline, "selinux"), Some("1"));
        assert!(boot_override(cmdline, "enforcing").is_some_and(|n| n.contains("enforcing=0")));
        assert!(boot_override(cmdline, "permissive").is_none());
        assert!(boot_override("quiet", "enforcing").is_none());
        assert!(cannot_start("quiet selinux=0", "lockdown,selinux").is_some_and(|w| w.contains("selinux=0")));
        assert!(cannot_start("quiet", "lockdown,capability,apparmor").is_some_and(|w| w.contains("AppArmor")));
        assert!(cannot_start("quiet", "lockdown,capability,landlock,selinux,bpf").is_none());
    }
}
