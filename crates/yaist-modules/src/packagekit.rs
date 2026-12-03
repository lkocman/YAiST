//! PackageKit and the zypper lock. PackageKit (behind GNOME Software,
//! Discover and the desktop's update notifications) uses libzypp and holds
//! its lock while it refreshes or updates, and then zypper, and YAiST, wait
//! or fail with "System management is locked … (packagekitd)".
//!
//! zypp itself needs nothing from PackageKit (its maintainer's word), so
//! there are two ways out, both offered and documented: stop and mask it
//! (it stays installed, undone with an unmask), or remove it and lock it out
//! (a pattern update could bring it back otherwise). Either way updates are
//! then the user's job, with YAiST or zypper.

use yaist_core::{ActionSpec, Distro, Output, Registry, Risk};

use crate::{packages, systemd, zypper};

pub const UNIT: &str = "packagekit.service";
const PACKAGE: &str = "PackageKit";

/// How long PackageKit gets to quit before it is killed. The user asked for
/// it to go; waiting minutes for its refresh to finish makes no sense.
const GRACE: std::time::Duration = std::time::Duration::from_secs(3);

pub const STOP: ActionSpec = ActionSpec {
    id: "packages.packagekit_stop",
    title: "Stop PackageKit",
    description: "Stop PackageKit now and keep it from starting again (systemctl mask), so it no longer holds the zypper lock: it gets 3 seconds to quit, then it is killed, whatever it was doing (a refresh is simply lost). It stays installed. The software centre (GNOME Software, Discover) and the desktop's update notifications stop working until it is allowed again, so updates are up to you, with YAiST or zypper. Undo with Allow PackageKit.",
    risk: Risk::Change,
    params: &[],
};

pub const ALLOW: ActionSpec = ActionSpec {
    id: "packages.packagekit_allow",
    title: "Allow PackageKit",
    description: "Undo Stop PackageKit (systemctl unmask): the software centre and update notifications work again, and PackageKit can hold the zypper lock again while it works.",
    risk: Risk::Change,
    params: &[],
};

pub const REMOVE: ActionSpec = ActionSpec {
    id: "packages.packagekit_remove",
    title: "Remove PackageKit",
    description: "Stop PackageKit at once (3 seconds to quit, then killed) and remove it, with the software centre plugins that need it, and add a zypper lock so updates don't bring it back. It can no longer hold the zypper lock; updates are up to you, with YAiST or zypper. To undo: zypper removelock PackageKit, then install it again.",
    risk: Risk::Dangerous,
    params: &[],
};

pub fn register(reg: &mut Registry) {
    reg.action(STOP, |ctx, _| async move {
        systemd::stop_now(&ctx, UNIT, GRACE).await?;
        Ok(Output::Done("Stopped PackageKit; it won't start again until you allow it (Allow PackageKit). Updates are now up to you.".into()))
    });
    reg.already_done(STOP.id, |ctx, _| async move {
        match systemd::file_state(&ctx, UNIT).await {
            Ok(state) if state == "masked" => Some("PackageKit is already stopped and masked".to_owned()),
            Ok(_) => None,
            Err(_) => Some("PackageKit isn't installed".to_owned()),
        }
    });
    reg.action(ALLOW, |ctx, _| async move {
        systemd::unmask(&ctx, UNIT).await?;
        Ok(Output::Done("PackageKit may run again: the software centre and update notifications work".into()))
    });
    reg.already_done(ALLOW.id, |ctx, _| async move {
        match systemd::file_state(&ctx, UNIT).await {
            Ok(state) if state == "masked" => None,
            Ok(_) => Some("PackageKit isn't stopped".to_owned()),
            Err(_) => Some("PackageKit isn't installed".to_owned()),
        }
    });
    reg.action(REMOVE, |ctx, _| async move {
        // Out of the way first, or zypper waits for PackageKit's lock. On an
        // immutable system the running one goes too: the removal only takes
        // effect after a reboot.
        if systemd::file_state(&ctx, UNIT).await.is_ok() {
            systemd::stop_now(&ctx, UNIT, GRACE).await?;
        }
        let out = packages::pkg_op(&ctx, "remove", &[PACKAGE]).await?;
        // After the removal: zypper won't remove a locked package. On an
        // immutable system the lock goes into the same new snapshot; added
        // to the running /etc it might not carry over.
        if ctx.distro.transactional {
            zypper::transactional(&ctx, &["run", "zypper", "addlock", PACKAGE]).await?;
        } else {
            zypper::change(&ctx, &["addlock", PACKAGE]).await?;
        }
        Ok(Output::Done(format!("Removed PackageKit and locked it so updates don't bring it back: {out}")))
    });
    reg.already_done(REMOVE.id, |ctx, _| async move {
        packages::rpm_installed(&ctx, &[PACKAGE]).await?.iter().all(|&i| !i).then(|| "PackageKit isn't installed".to_owned())
    });

    reg.shell(STOP.id, |_, _| stop_shell());
    reg.shell(ALLOW.id, |_, _| vec![format!("sudo systemctl unmask {UNIT}")]);
    reg.shell(REMOVE.id, |_, d| remove_shell(d));
}

/// Mask, ask to quit, kill what's left: as [`systemd::stop_now`] does.
fn stop_shell() -> Vec<String> {
    vec![
        format!("sudo systemctl mask {UNIT}"),
        format!("sudo systemctl kill -s TERM {UNIT}; sleep 3"),
        format!("sudo systemctl kill -s KILL {UNIT}"),
        format!("sudo systemctl stop {UNIT}"),
    ]
}

fn remove_shell(d: &Distro) -> Vec<String> {
    let mut cmds = stop_shell();
    if d.transactional {
        cmds.extend([
            format!("sudo transactional-update --continue pkg remove {PACKAGE}"),
            format!("sudo transactional-update --continue run zypper addlock {PACKAGE}"),
            "sudo reboot".into(),
        ]);
        return cmds;
    }
    cmds.extend(packages::pkg_cmd("remove", PACKAGE, d));
    cmds.push(format!("sudo zypper addlock {PACKAGE}"));
    cmds
}

/// Whether a failure is zypper finding its lock held by PackageKit:
/// "System management is locked by the application with pid 1234
/// (/usr/libexec/packagekitd)".
pub fn holds_the_lock(error: &str, log: &str) -> bool {
    let all = format!("{error}\n{log}").to_lowercase();
    all.contains("system management is locked") && all.contains("packagekit")
}

#[cfg(test)]
mod tests {
    use super::holds_the_lock;

    #[test]
    fn the_lock_held_by_packagekit() {
        let zypper =
            "System management is locked by the application with pid 2101 (/usr/libexec/packagekitd).\nClose this application before trying again.";
        assert!(holds_the_lock("zypper failed (exit 7)", zypper));
        assert!(holds_the_lock(zypper, ""));
        // Another holder: zypper in a terminal is not PackageKit.
        assert!(!holds_the_lock("System management is locked by the application with pid 77 (zypper).", ""));
        assert!(!holds_the_lock("nothing provides libfoo", ""));
    }
}
