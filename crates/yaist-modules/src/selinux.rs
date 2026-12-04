//! SELinux and AppArmor, the two security frameworks openSUSE offers; a
//! system runs one or the other (users never read "LSM" here). SELinux:
//! mode, booleans, recent denials with a likely fix, and the usual fixes
//! (labels, ports). AppArmor: its profiles. Switching between them changes
//! the kernel options (security=, selinux=, lsm=, kept in sync both ways)
//! after a snapshot. Reading uses selinuxfs, securityfs, /etc/selinux/config
//! and the journal; changes go through setsebool/setenforce/restorecon as
//! root, and yaist-helper for the ones of several steps.

use std::collections::HashMap;
use std::path::Path;

use anyhow::{bail, Result};
use yaist_core::shell_quote as sq;
use yaist_core::{validate, ActionSpec, Context, ModuleSpec, Output, Param, Registry, Risk, Table};

use crate::{boot, helper, packages};

const SELINUXFS: &str = "/sys/fs/selinux";
/// The security modules the kernel runs, comma-separated.
const LSM: &str = "/sys/kernel/security/lsm";
/// AppArmor's loaded profiles, "name (mode)" per line; readable by anyone.
const AA_PROFILES: &str = "/sys/kernel/security/apparmor/profiles";
/// openSUSE's selinux-autorelabel relabels everything at boot when this exists.
const RELABEL_FLAG: &str = "/etc/selinux/.autorelabel";
const AUDIT2WHY: &str = "/usr/bin/audit2why";

const OVERVIEW: ActionSpec = ActionSpec {
    id: "selinux.overview",
    title: "Overview",
    description: "Which security framework protects this system, SELinux or AppArmor (one or the other), its kernel boot options, and its state: the SELinux mode and policy, or how many AppArmor profiles enforce or only complain.",
    risk: Risk::Read,
    params: &[],
};

const APPARMOR_PROFILES: ActionSpec = ActionSpec {
    id: "selinux.apparmor_profiles",
    title: "AppArmor profiles",
    description: "List the AppArmor profiles the kernel has loaded, each enforcing (blocks what it doesn't allow) or complaining (only logs). Only while AppArmor protects the system.",
    risk: Risk::Read,
    params: &[],
};

pub const USE_APPARMOR: ActionSpec = ActionSpec {
    id: "selinux.use_apparmor",
    title: "Switch to AppArmor",
    description: "Move this system from SELinux to AppArmor, for those who know why they want it: take a snapshot, install the AppArmor pattern (patterns-base-apparmor), set the kernel option security=apparmor and take out selinux=, enforcing= and lsm=, and enable apparmor.service; AppArmor protects the system from the next boot. SELinux stays installed but stops: its confinement, booleans and labels no longer apply, and going back (Set up SELinux) relabels every file at boot, which takes long. Not for immutable systems.",
    risk: Risk::Dangerous,
    params: &[],
};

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
    description: "Move this system to SELinux, e.g. from AppArmor: take a snapshot, install the SELinux pattern (patterns-base-selinux, with the targeted policy), set the kernel options security=selinux and selinux=1 (and enforcing=0 where an enforcing option is set), take out lsm= and apparmor=, and start permissive at the next boot, which relabels every file and takes long. Afterwards check Recent denials, then turn enforcing on. Not for immutable systems: they come with SELinux.",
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

const CHECK_LABELS: ActionSpec = ActionSpec {
    id: "selinux.check_labels",
    title: "Check labels",
    description: "Look for files with the wrong SELinux label in the usual places: /etc, /srv, /var/www, ~/.ssh, ~/public_html and the home folder itself. Files copied or moved into place keep the label of where they came from, the most common reason SELinux blocks something. Only reads (restorecon -n), as the user, so folders the user can't read are left out; each file found can get its label back with Restore labels.",
    risk: Risk::Read,
    params: &[],
};

const REPORT_PROBLEM: ActionSpec = ActionSpec {
    id: "selinux.report_problem",
    title: "Report an SELinux problem",
    description: "Report a problem with SELinux, such as a denial that blocks a program openSUSE ships: collects today's denials, what audit2why says, the mode and the policy packages (as troubleshoot.collect kind=selinux; asks for the administrator password to read the audit log), saves them to ~/yaist-report-<date>.txt and opens a prefilled openSUSE Bugzilla report, component SELinux. Nothing is sent until the user submits it. Check Recent denials and Check labels first: a wrong label or a boolean is fixed here, not by a report.",
    // Like troubleshoot.report: it reads, saves the file for the user and opens a page.
    risk: Risk::Read,
    params: &[
        Param::text("title", "One line saying what is blocked; default: the newest denial").optional(),
        Param::text("observation", "What you did and what went wrong").optional().multiline(),
    ],
};

const RELABEL: ActionSpec = ActionSpec {
    id: "selinux.relabel_at_boot",
    title: "Relabel everything",
    description: "Give every file the SELinux label the policy expects, at the next boot (selinux-autorelabel, /etc/selinux/.autorelabel). For a system that ran without SELinux for a while, or with many wrongly labelled files; for a few, Restore labels is enough. The next boot takes long, many minutes on a big disk: don't switch the computer off while it runs.",
    risk: Risk::Dangerous,
    params: &[],
};

pub fn register(reg: &mut Registry) {
    reg.module(ModuleSpec {
        id: "selinux",
        title: "SELinux and AppArmor",
        tagline: "The security framework: SELinux or AppArmor",
        overview: OVERVIEW.id,
        row_actions: &[SET_BOOLEAN.id],
        overview_needs_admin: false,
    });

    reg.action(OVERVIEW, |_, _| async move { Ok(overview()) });
    reg.action(APPARMOR_PROFILES, |_, _| async move { apparmor_profiles_table() });
    reg.action(USE_APPARMOR, |ctx, _| async move { use_apparmor(&ctx).await });
    reg.already_done(
        USE_APPARMOR.id,
        |_, _| async move { (active() == Active::AppArmor).then(|| "AppArmor already protects this system".to_owned()) },
    );
    reg.shell(OVERVIEW.id, |_, _| vec![format!("cat {LSM}"), "cat /proc/cmdline".into(), "sestatus   # or: sudo aa-status".into()]);
    reg.shell(APPARMOR_PROFILES.id, |_, _| vec!["sudo aa-status".into()]);
    reg.shell(USE_APPARMOR.id, |_, _| {
        vec![
            "sudo snapper create --description 'before switching to AppArmor'".into(),
            "sudo zypper install patterns-base-apparmor".into(),
            "sudo update-bootloader --add-option security=apparmor --config".into(),
            "sudo update-bootloader --del-option selinux --config   # and enforcing, lsm where set".into(),
            "sudo systemctl enable apparmor.service".into(),
            "sudo reboot".into(),
        ]
    });
    reg.action(BOOLEANS, |_, args| async move { booleans(args.opt_str("filter")) });
    reg.action(STATUS, |_, _| async move { Ok(status()) });
    reg.action(DENIALS, |ctx, args| async move { denials(&ctx, args.int("limit").clamp(1, 50) as usize).await });
    reg.action(REPORT_PROBLEM, |ctx, args| async move {
        crate::troubleshoot::collect_and_report(&ctx, "selinux", args.opt_str("title"), args.opt_str("observation")).await
    });
    reg.action(CHECK_LABELS, |ctx, _| async move { check_labels(&ctx).await });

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

    reg.action(RELABEL, |ctx, _| async move {
        require_enabled()?;
        // openSUSE's selinux-autorelabel (required by the SELinux pattern)
        // does the work: in the initrd for /, /etc and /var, making a
        // read-only root writable for it on immutable systems, then a
        // restorecon per mounted file system.
        if ctx.exit_code(&["/usr/bin/rpm", "--query", "--quiet", "selinux-autorelabel"]).await.ok() != Some(0) {
            bail!("selinux-autorelabel, which relabels at boot, is not installed: install it (it comes with the SELinux pattern, patterns-base-selinux), then ask again");
        }
        // The flag goes into the running system's /etc; a snapshot that
        // waits for a reboot was copied before it and would boot without it.
        if ctx.distro.transactional && Path::new("/run/reboot-needed").exists() {
            bail!("a new snapshot is waiting for a reboot, and it wouldn't see the request: reboot first, then ask again");
        }
        ctx.run_privileged(&["/usr/bin/touch", RELABEL_FLAG]).await?;
        Ok(Output::Done(
            "Every file gets its SELinux label at the next boot. That boot takes long, many minutes on a big disk: don't switch the computer off while it runs.".into(),
        ))
    });
    reg.already_done(RELABEL.id, |_, _| async move {
        (Path::new(RELABEL_FLAG).exists() || Path::new("/.autorelabel").exists())
            .then(|| "A full relabel is already requested for the next boot".to_owned())
    });
    reg.shell(RELABEL.id, |_, _| {
        vec![format!("sudo touch {RELABEL_FLAG}"), "sudo reboot   # the first boot relabels every file and takes long".into()]
    });
    reg.shell(CHECK_LABELS.id, |_, _| vec!["restorecon -R -n -v /etc /srv /var/www ~/.ssh ~/public_html".into(), "restorecon -n -v ~".into()]);
    reg.shell(REPORT_PROBLEM.id, |_, d| {
        vec![
            "sudo ausearch -m avc,user_avc -ts today | audit2why".into(),
            "sestatus; rpm -qa 'selinux-policy*'".into(),
            format!("xdg-open '{}'", crate::report::bugzilla_page(d, Some("SELinux"))),
        ]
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

pub(crate) fn enabled() -> bool {
    Path::new(SELINUXFS).join("enforce").exists()
}

fn require_enabled() -> Result<()> {
    if !enabled() {
        if active() == Active::AppArmor {
            bail!("SELinux isn't active: this system uses AppArmor (see SELinux and AppArmor → Overview)");
        }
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

/// Which security framework protects the system now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Active {
    SELinux,
    AppArmor,
    Neither,
}

impl Active {
    pub fn label(self) -> &'static str {
        match self {
            Active::SELinux => "SELinux",
            Active::AppArmor => "AppArmor",
            Active::Neither => "neither",
        }
    }
}

fn active_in(lsm: &str) -> Active {
    let has = |m: &str| lsm.split(',').any(|x| x.trim() == m);
    if has("selinux") {
        Active::SELinux
    } else if has("apparmor") {
        Active::AppArmor
    } else {
        Active::Neither
    }
}

pub fn active() -> Active {
    if enabled() {
        return Active::SELinux;
    }
    active_in(&std::fs::read_to_string(LSM).unwrap_or_default())
}

/// The kernel options to take out (bare keys) and to set, to boot `to`
/// from the options `cmdline` has. Both ways stay in sync: security= picks
/// the framework (update-bootloader replaces its value), selinux= and
/// enforcing= only mean something to SELinux, and an lsm= list would
/// override security= altogether, so it goes (the kernel's own list then
/// applies, which security= narrows down).
pub fn switch_options(cmdline: &str, to: Active) -> (Vec<&'static str>, Vec<&'static str>) {
    let has = |key: &str| kernel_param(cmdline, key).is_some();
    match to {
        Active::AppArmor => {
            let remove = ["selinux", "enforcing", "lsm"].into_iter().filter(|k| has(k)).collect();
            let mut add = vec!["security=apparmor"];
            if kernel_param(cmdline, "apparmor") == Some("0") {
                add.push("apparmor=1");
            }
            (remove, add)
        }
        _ => {
            let remove = ["lsm", "apparmor"].into_iter().filter(|k| has(k)).collect();
            let mut add = vec!["security=selinux", "selinux=1"];
            // An enforcing= option overrides the config at boot: start permissive.
            if has("enforcing") {
                add.push("enforcing=0");
            }
            (remove, add)
        }
    }
}

/// The loaded AppArmor profiles: (name, mode) from "name (mode)" lines.
fn parse_profiles(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|l| {
            let (name, mode) = l.trim().rsplit_once(" (")?;
            Some((name.to_owned(), mode.strip_suffix(')')?.to_owned()))
        })
        .collect()
}

fn apparmor_profiles() -> Vec<(String, String)> {
    parse_profiles(&std::fs::read_to_string(AA_PROFILES).unwrap_or_default())
}

fn apparmor_profiles_table() -> Result<Output> {
    if active() != Active::AppArmor {
        bail!("AppArmor isn't active: this system uses {} (see SELinux and AppArmor → Overview)", active().label());
    }
    let mut t = Table::new(&[("profile", "Profile"), ("mode", "Mode")]);
    for (name, mode) in apparmor_profiles() {
        t.push(vec![name, mode]);
    }
    if t.rows.is_empty() {
        return Ok(Output::Text("AppArmor runs, but no profiles are loaded: is apparmor.service enabled?".into()));
    }
    Ok(Output::Table(t))
}

/// The kernel options that pick the framework, as the running system got them.
fn framework_options(cmdline: &str) -> String {
    let opts: Vec<String> =
        ["security", "lsm", "selinux", "enforcing", "apparmor"].iter().filter_map(|k| kernel_param(cmdline, k).map(|v| format!("{k}={v}"))).collect();
    if opts.is_empty() {
        "none (the kernel's default)".into()
    } else {
        opts.join(" ")
    }
}

fn overview() -> Output {
    let cmdline = std::fs::read_to_string("/proc/cmdline").unwrap_or_default();
    let now = active();
    let mut facts = vec![("Protected by".to_owned(), now.label().to_owned()), ("Kernel options".to_owned(), framework_options(&cmdline))];
    match now {
        Active::SELinux => {
            facts.push(("SELinux mode".into(), current_mode().into()));
            let policy = configured("SELINUXTYPE");
            facts.push(("Policy".into(), if policy.is_empty() { "targeted".into() } else { policy }));
            facts.push(("Other framework".into(), "AppArmor: Switch to AppArmor, if you know why you want it".into()));
        }
        Active::AppArmor => {
            let profiles = apparmor_profiles();
            let count = |m: &str| profiles.iter().filter(|(_, mode)| mode == m).count();
            facts.push((
                "AppArmor profiles".into(),
                format!("{} loaded: {} enforcing, {} complaining", profiles.len(), count("enforce"), count("complain")),
            ));
            facts.push(("Other framework".into(), "SELinux: Set up SELinux (relabels every file at the next boot)".into()));
        }
        Active::Neither => {
            facts.push(("Other framework".into(), "Neither runs: Set up SELinux, or Switch to AppArmor".into()));
        }
    }
    Output::Facts(facts)
}

/// Why an action of this module can't run now, for greying it out: the
/// SELinux ones while AppArmor protects the system, and the other way round.
pub fn unavailable(action: &str) -> Option<&'static str> {
    let selinux_only = [
        BOOLEANS.id,
        STATUS.id,
        DENIALS.id,
        SET_BOOLEAN.id,
        SET_MODE.id,
        RESTORE_LABELS.id,
        ALLOW_PORT.id,
        LABEL_PATH.id,
        CHECK_LABELS.id,
        REPORT_PROBLEM.id,
        RELABEL.id,
    ];
    match active() {
        Active::AppArmor if selinux_only.contains(&action) => Some("SELinux isn't active: this system uses AppArmor"),
        Active::AppArmor if action == USE_APPARMOR.id => Some("AppArmor already protects this system"),
        Active::SELinux if action == APPARMOR_PROFILES.id => Some("AppArmor isn't active: this system uses SELinux"),
        Active::Neither if action == APPARMOR_PROFILES.id => Some("AppArmor isn't running"),
        _ => None,
    }
}

/// AppArmor's profiles: (loaded, enforcing, complaining).
pub fn apparmor_counts() -> (usize, usize, usize) {
    let p = apparmor_profiles();
    let count = |m: &str| p.iter().filter(|(_, mode)| mode == m).count();
    (p.len(), count("enforce"), count("complain"))
}

/// The booleans with their values, for the booleans dialog.
pub fn boolean_list() -> Vec<(String, bool)> {
    let Ok(dir) = std::fs::read_dir(format!("{SELINUXFS}/booleans")) else { return Vec::new() };
    let mut names: Vec<String> = dir.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names.into_iter().map(|n| (n.clone(), boolean_value(&n).unwrap_or(false))).collect()
}

/// Switch to AppArmor: snapshot, pattern, kernel options, the service.
async fn use_apparmor(ctx: &Context) -> Result<Output> {
    if ctx.distro.transactional {
        bail!("Immutable systems come with SELinux; YAiST doesn't switch them to AppArmor");
    }
    let snapshot = boot::snapshot_first(ctx, "before switching to AppArmor").await?;
    packages::pkg_op(ctx, "install", &["patterns-base-apparmor"]).await?;
    let before = boot::next_boot_options(ctx).await;
    let (remove, add) = switch_options(&before, Active::AppArmor);
    boot::del_options(ctx, &remove).await?;
    boot::set_options(ctx, &add).await?;
    crate::systemd::enable(ctx, "apparmor.service", false).await?;
    let after = boot::next_boot_options(ctx).await;
    let snap = snapshot.map(|n| format!(" (snapshot {n} taken first)")).unwrap_or_default();
    Ok(Output::Done(format!(
        "AppArmor protects this system from the next boot{snap}: reboot to use it. Kernel options: {} → {}. SELinux stays installed but stops; Set up SELinux goes back, and relabels every file at that boot.",
        framework_options(&before),
        framework_options(&after)
    )))
}

/// Set up SELinux: snapshot, pattern, kernel options, permissive at the
/// next boot with a relabel.
async fn set_up(ctx: &Context) -> Result<Output> {
    if ctx.distro.transactional {
        bail!("Immutable systems come with SELinux set up; this one has it turned off by its boot options or configuration: see SELinux → Status");
    }
    let snapshot = boot::snapshot_first(ctx, "before setting up SELinux").await?;
    packages::pkg_op(ctx, "install", &["patterns-base-selinux"]).await?;
    let (remove, add) = switch_options(&boot::next_boot_options(ctx).await, Active::SELinux);
    boot::del_options(ctx, &remove).await?;
    boot::set_options(ctx, &add).await?;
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
    audit2why_text(ctx, lines).await.map(|out| parse_audit2why(&out)).unwrap_or_default()
}

/// What audit2why says about denial lines; `None` when it isn't installed
/// or can't run.
pub(crate) async fn audit2why_text(ctx: &Context, lines: &[&str]) -> Option<String> {
    let policy = policy_file()?;
    if !Path::new(AUDIT2WHY).exists() || lines.is_empty() {
        return None;
    }
    let dir = std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let input = dir.join(format!("yaist-avc-{}.log", std::process::id()));
    let written = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&input)
        .and_then(|mut f| std::io::Write::write_all(&mut f, (lines.join("\n") + "\n").as_bytes()));
    let mut found = None;
    if written.is_ok() {
        if let (Some(p), Some(i)) = (policy.to_str(), input.to_str()) {
            found = ctx.read_ok(&[AUDIT2WHY, "-p", p, "-i", i], &[0]).await.ok();
        }
    }
    let _ = std::fs::remove_file(&input);
    found
}

/// The AVC denial lines in a log (ausearch's raw records or the journal).
pub(crate) fn denial_lines(log: &str) -> Vec<&str> {
    log.lines().filter(|l| l.contains("avc:") && l.contains("denied")).collect()
}

/// A report title from the newest denial: "SELinux denies httpd read on
/// index.html (user_home_t)".
pub(crate) fn denial_title(log: &str) -> Option<String> {
    let a = parse_avc(denial_lines(log).last()?);
    if a.comm.is_empty() || a.perms.is_empty() {
        return None;
    }
    let on = match (a.path.is_empty(), a.name.is_empty()) {
        (false, _) => format!(" on {}", a.path),
        (true, false) => format!(" on {}", a.name),
        _ => String::new(),
    };
    let kind = if a.target.is_empty() { String::new() } else { format!(" ({})", a.target) };
    Some(format!("SELinux denies {} {}{on}{kind}", a.comm, a.perms))
}

/// The status as text, for Troubleshoot's report.
pub(crate) fn status_text() -> String {
    match status() {
        Output::Facts(f) => f.iter().map(|(k, v)| format!("{k}: {v}")).collect::<Vec<_>>().join("\n"),
        other => other.to_llm_text(10),
    }
}

/// Where wrongly labelled files usually are: (path, recursive). The home
/// folder itself only, not all of it, to stay quick.
fn label_places() -> Vec<(String, bool)> {
    let mut v: Vec<(String, bool)> = ["/etc", "/srv", "/var/www"].iter().map(|p| (p.to_string(), true)).collect();
    if let Ok(home) = std::env::var("HOME") {
        if validate::selinux_path(&home).is_ok() && home != "/root" {
            v.push((format!("{home}/.ssh"), true));
            v.push((format!("{home}/public_html"), true));
            v.push((home, false));
        }
    }
    v.retain(|(p, _)| Path::new(p).exists());
    v
}

/// `Would relabel <path> from <context> to <context>` (restorecon -n -v):
/// the path, the type it has and the one it should have.
fn parse_relabel(out: &str) -> Vec<(String, String, String)> {
    let kind = |ctx: &str| ctx.split(':').nth(2).unwrap_or(ctx).to_owned();
    out.lines()
        .filter_map(|l| {
            let rest = l.trim().strip_prefix("Would relabel ")?;
            let (path, contexts) = rest.rsplit_once(" from ")?;
            let (from, to) = contexts.split_once(" to ")?;
            Some((path.to_owned(), kind(from.trim()), kind(to.trim())))
        })
        .collect()
}

async fn check_labels(ctx: &Context) -> Result<Output> {
    require_enabled()?;
    let places = label_places();
    let mut found = Vec::new();
    for recursive in [true, false] {
        let paths: Vec<&str> = places.iter().filter(|(_, r)| *r == recursive).map(|(p, _)| p.as_str()).collect();
        if paths.is_empty() {
            continue;
        }
        let mut argv = vec!["/usr/sbin/restorecon", "-n", "-v"];
        if recursive {
            argv.push("-R");
        }
        argv.push("--");
        argv.extend(paths);
        // Folders the user can't read make it exit non-zero; what it could
        // read is still on stdout.
        let out = ctx.read_ok(&argv, &[0, 1, 255]).await?;
        found.extend(parse_relabel(&out));
    }
    let checked = places.iter().map(|(p, _)| p.as_str()).collect::<Vec<_>>().join(", ");
    if found.is_empty() {
        return Ok(Output::Text(format!(
            "All files in {checked} have the labels the policy expects (folders you can't read were left out). If SELinux still blocks something, see Recent denials."
        )));
    }
    let mut t = Table::new(&[("path", "File"), ("now", "Label now"), ("expected", "Should be")]);
    for (path, now, expected) in found.into_iter().take(300) {
        t.push(vec![path, now, expected]);
    }
    Ok(Output::Table(t))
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

    /// ausearch's raw records, as the helper's `avc` section prints them.
    const AUSEARCH: &str = "----\ntype=PROCTITLE msg=audit(1764755000.123:456): proctitle=2F7573722F7362696E2F6874747064\ntype=SYSCALL msg=audit(1764755000.123:456): arch=c000003e syscall=257 success=no exit=-13 comm=\"httpd\" exe=\"/usr/sbin/httpd\"\ntype=AVC msg=audit(1764755000.123:456): avc:  denied  { read } for  pid=1234 comm=\"httpd\" name=\"index.html\" dev=\"vda2\" ino=1 scontext=system_u:system_r:httpd_t:s0 tcontext=unconfined_u:object_r:user_home_t:s0 tclass=file permissive=0\n";

    #[test]
    fn denials_for_a_report() {
        assert_eq!(denial_lines(AUSEARCH).len(), 1);
        assert_eq!(denial_title(AUSEARCH).as_deref(), Some("SELinux denies httpd read on index.html (user_home_t)"));
        let log = format!("{HOME_FILE}\n{BIND}");
        assert_eq!(denial_title(&log).as_deref(), Some("SELinux denies httpd name_bind (unreserved_port_t)"));
        assert_eq!(denial_title("<no matches>"), None);
    }

    #[test]
    fn wrong_labels_from_restorecon() {
        let out = "Would relabel /etc/nginx/nginx.conf from unconfined_u:object_r:user_home_t:s0 to system_u:object_r:httpd_config_t:s0\n\
Would relabel /home/tux/.ssh/authorized_keys from unconfined_u:object_r:user_tmp_t:s0 to unconfined_u:object_r:ssh_home_t:s0\n\
restorecon: Could not set context for /etc/sudoers.d: Permission denied\n\
Would relabel /srv/my files from a to b from system_u:object_r:default_t:s0 to system_u:object_r:var_t:s0";
        let found = parse_relabel(out);
        assert_eq!(found.len(), 3);
        assert_eq!(found[0], ("/etc/nginx/nginx.conf".into(), "user_home_t".into(), "httpd_config_t".into()));
        assert_eq!(found[1].2, "ssh_home_t");
        assert_eq!(found[2].0, "/srv/my files from a to b");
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

    #[test]
    fn switching_keeps_the_kernel_options_in_sync() {
        let (remove, add) = switch_options("quiet security=selinux selinux=1 enforcing=1", Active::AppArmor);
        assert_eq!(remove, ["selinux", "enforcing"]);
        assert_eq!(add, ["security=apparmor"]);
        // An lsm= list would override security=, and apparmor=0 would keep it off.
        let (remove, add) = switch_options("lsm=landlock,selinux apparmor=0", Active::AppArmor);
        assert_eq!(remove, ["lsm"]);
        assert_eq!(add, ["security=apparmor", "apparmor=1"]);
        let (remove, add) = switch_options("quiet security=apparmor lsm=apparmor apparmor=1", Active::SELinux);
        assert_eq!(remove, ["lsm", "apparmor"]);
        assert_eq!(add, ["security=selinux", "selinux=1"]);
        let (remove, add) = switch_options("security=apparmor enforcing=1", Active::SELinux);
        assert!(remove.is_empty());
        assert_eq!(add, ["security=selinux", "selinux=1", "enforcing=0"]);
    }

    #[test]
    fn which_framework_runs() {
        assert_eq!(active_in("lockdown,capability,landlock,yama,selinux,bpf,ima,evm"), Active::SELinux);
        assert_eq!(active_in("lockdown,capability,landlock,yama,apparmor,bpf"), Active::AppArmor);
        assert_eq!(active_in("capability,yama"), Active::Neither);
        assert_eq!(framework_options("quiet security=selinux selinux=1 splash"), "security=selinux selinux=1");
        assert_eq!(framework_options("quiet"), "none (the kernel's default)");
    }

    #[test]
    fn reads_apparmor_profiles() {
        let p = parse_profiles("/usr/sbin/cupsd (enforce)\nnvidia_modprobe (complain)\nfirefox (unconfined)\n");
        assert_eq!(p.len(), 3);
        assert_eq!(p[0], ("/usr/sbin/cupsd".to_owned(), "enforce".to_owned()));
        assert_eq!(p[1].1, "complain");
    }
}
