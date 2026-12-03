//! Quick restarts (soft reboot), in the Boot module: `systemctl soft-reboot`
//! restarts everything above the kernel, in seconds instead of a minute or
//! two of firmware, boot loader and kernel start.
//!
//! When that is enough comes from zypp-boot-plugin: a libzypp commit plugin
//! that writes the restart a package change needs into /run/reboot-needed:
//! "soft-reboot" (glibc, dbus, openssl), "kexec" (a new kernel) or "reboot"
//! (the boot loader), per /usr/etc/zypp/zypp-boot-plugin.conf. Nothing in it
//! means nothing listed changed. transactional-update and tukit already act
//! on it, and immutable Leap installs the plugin (patterns-base-immutable_base
//! requires it); regular installs don't have it, so "Turn on quick restarts"
//! installs it and "Restart quickly" uses what it says.

use anyhow::bail;
use yaist_core::{ActionSpec, Context, Output, Registry, Risk};

use crate::packages;

const PLUGIN: &str = "zypp-boot-plugin";
/// Where zypp-boot-plugin and transactional-update leave the restart needed.
const NEEDED: &str = "/run/reboot-needed";

const ENABLE: ActionSpec = ActionSpec {
    id: "boot.enable_soft_reboot",
    title: "Turn on quick restarts",
    description: "Install zypp-boot-plugin, so that after every package change the system knows whether a quick restart (soft reboot: everything restarts except the kernel, in seconds) is enough or the new kernel or boot loader needs a full reboot. Restart quickly then uses it. Immutable systems have it already.",
    risk: Risk::Change,
    params: &[],
};

const RESTART: ActionSpec = ActionSpec {
    id: "boot.soft_reboot",
    title: "Restart quickly",
    description: "Soft reboot (systemctl soft-reboot): restart everything except the kernel, in seconds, to start using updated libraries and services. Running programs are closed, like a reboot. Refused when the last update installed a new kernel or boot loader, which need a full reboot (System → Reboot), and when YAiST can't tell (Turn on quick restarts first).",
    risk: Risk::Dangerous,
    params: &[],
};

pub fn register(reg: &mut Registry) {
    reg.action(ENABLE, |ctx, _| async move {
        let out = packages::pkg_op(&ctx, "install", &[PLUGIN]).await?;
        let when = if ctx.distro.transactional { " It takes effect after the next reboot." } else { "" };
        Ok(Output::Done(format!("Quick restarts are on: from the next update on, YAiST knows whether Restart quickly is enough.{when} {out}")))
    });
    reg.already_done(ENABLE.id, |ctx, _| async move {
        plugin_installed(&ctx).await.then(|| "Quick restarts are already on (zypp-boot-plugin is installed)".to_owned())
    });
    reg.shell(ENABLE.id, |_, d| packages::pkg_cmd("install", PLUGIN, d));

    reg.action(RESTART, |ctx, _| async move {
        let level = level_from(std::fs::read_to_string(NEEDED).ok().as_deref(), plugin_installed(&ctx).await);
        if let Some(why) = level.refusal() {
            bail!("{why}");
        }
        if ctx.distro.transactional && level == Level::Soft {
            // A new snapshot waits: tukit knows how to soft-reboot into it,
            // as transactional-update does.
            ctx.run_privileged(&["/usr/bin/tukit", "reboot", "auto"]).await?;
        } else {
            crate::systemd::soft_reboot(&ctx).await?;
        }
        Ok(Output::Done("Restarting quickly: everything above the kernel starts again".into()))
    });
    reg.shell(RESTART.id, |_, d| {
        if d.transactional {
            vec!["cat /run/reboot-needed   # soft-reboot is enough; reboot or kexec are not".into(), "sudo tukit reboot auto".into()]
        } else {
            vec!["cat /run/reboot-needed   # soft-reboot or nothing: a quick restart is enough".into(), "sudo systemctl soft-reboot".into()]
        }
    });
}

async fn plugin_installed(ctx: &Context) -> bool {
    packages::rpm_installed(ctx, &[PLUGIN]).await.is_some_and(|i| i.first() == Some(&true))
}

/// The restart the last package changes need.
#[derive(Debug, PartialEq)]
enum Level {
    /// Nothing that needs a restart changed (or nothing at all).
    Nothing,
    /// Restarting above the kernel is enough.
    Soft,
    /// A new kernel ("kexec") or boot loader ("reboot"): a full reboot.
    Full(String),
    /// No zypp-boot-plugin: nothing says.
    Unknown,
}

impl Level {
    /// Why a quick restart isn't the right thing now, if it isn't.
    fn refusal(&self) -> Option<String> {
        match self {
            Level::Nothing | Level::Soft => None,
            Level::Full(what) => Some(format!(
                "The last update installed {}: a quick restart keeps the running kernel and boot loader, so it can't start it. Use System → Reboot.",
                if what == "kexec" { "a new kernel" } else { "a new boot loader or a change that needs a full reboot" }
            )),
            Level::Unknown => Some(
                "YAiST can't tell whether a quick restart is enough: nothing records what the last updates need. Turn on quick restarts \
(Boot → Turn on quick restarts); after the next update it knows. Until then, use System → Reboot."
                    .into(),
            ),
        }
    }
}

/// From /run/reboot-needed (None: no such file) and whether the plugin is
/// installed.
fn level_from(needed: Option<&str>, plugin: bool) -> Level {
    match needed.map(str::trim) {
        Some("soft-reboot") => Level::Soft,
        Some("none") => Level::Nothing,
        // An empty file is from older tools that only said "reboot".
        Some("") => Level::Full("reboot".into()),
        Some(other) => Level::Full(other.to_owned()),
        None if plugin => Level::Nothing,
        None => Level::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_last_update_needs() {
        assert_eq!(level_from(Some("soft-reboot\n"), true), Level::Soft);
        assert_eq!(level_from(Some("kexec"), true), Level::Full("kexec".into()));
        assert_eq!(level_from(Some("reboot"), false), Level::Full("reboot".into()));
        assert_eq!(level_from(Some(""), true), Level::Full("reboot".into()));
        assert_eq!(level_from(None, true), Level::Nothing);
        assert_eq!(level_from(None, false), Level::Unknown);
    }

    #[test]
    fn a_new_kernel_needs_a_full_reboot() {
        assert!(level_from(Some("kexec"), true).refusal().unwrap().contains("a new kernel"));
        assert!(level_from(None, false).refusal().unwrap().contains("Turn on quick restarts"));
        assert_eq!(level_from(Some("soft-reboot"), true).refusal(), None);
    }
}
