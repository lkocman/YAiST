//! Made-up conversations for screenshots and demos (`/demo`, or
//! `YAIST_DEMO_SCENE` at start): states that are hard to reach on purpose,
//! like a change that failed or an upgrade half-way. The cards are built
//! from the real actions and arguments, only their outcome is invented.
//! Nothing here runs; buttons on the cards do what they always do.

use std::sync::Arc;

use serde_json::{Map, Value};
use yaist_core::snapshot::{self, Readiness};
use yaist_core::{command, Distro, Output, Registry};

use crate::state::{Entry, Plan, PlanStatus, Preview};
use yaist_modules::release_notes::{NoteEntry, Notes};

/// The scenes, for `/demo` without one and the error message on a typo.
pub const SCENES: &[&str] = &[
    "packagekit-lock",
    "report-disk-full",
    "report-distro",
    "report-yaist",
    "selinux-not-set-up",
    "selinux-permissive",
    "snapshot-space",
    "snapshots-off",
    "snapshots-unavailable",
    "update-done",
    "update-preview",
    "upgrade-done",
    "upgrade-incomplete",
    "upgrade-no-snapshot",
    "upgrade-running",
    "whats-new",
];

/// The snapshot state scene `name` pretends, and the module to show it in.
pub fn snapshots_of(name: &str) -> Option<(Readiness, &'static str)> {
    let off = Readiness::CanSetUp { snapper: false, config: false };
    match name {
        "snapshots-off" => Some((off, "snapshots")),
        "snapshots-unavailable" => Some((Readiness::Unavailable("ext4".into()), "snapshots")),
        "upgrade-no-snapshot" => Some((off, "upgrade")),
        _ => None,
    }
}

/// The entries of scene `name`, or None for an unknown one. Its plans are
/// numbered from `first_id`.
pub fn scene(name: &str, reg: &Registry, d: &Distro, first_id: u64) -> Option<Vec<Entry>> {
    let card = |id, action: &str, raw: &[(&str, &str)], executed: &[&str], log: &[&str], status: PlanStatus| {
        let spec = *reg.get(action).expect("demo action exists");
        let raw: Map<String, Value> = raw.iter().map(|(k, v)| ((*k).to_owned(), Value::String((*v).to_owned()))).collect();
        let args = spec.validate(&raw).expect("demo arguments are valid");
        Entry::Plan(Plan {
            id: first_id + id,
            spec,
            command: command::format(&spec, &args),
            shell: reg.shell_for(spec.id, &args, d),
            args,
            executed: executed.iter().map(|s| (*s).to_owned()).collect(),
            log: Arc::new(log.iter().map(|s| (*s).to_owned()).collect()),
            log_file: Some(format!("~/.local/state/yaist/logs/20261027-101512-{action}.log")),
            status,
            from_agent: false,
            preview: Default::default(),
        })
    };
    let plan = |id, action: &str, raw: &[(&str, &str)], executed: &[&str], log: &[&str], error: &str| {
        card(id, action, raw, executed, log, PlanStatus::Failed(error.to_owned()))
    };
    let zypper =
        |args: &str| format!("/usr/bin/pkexec /usr/bin/setsid --ctty --wait /usr/bin/env ZYPP_LOCK_TIMEOUT=60 /usr/bin/zypper --xmlout {args}");
    Some(match name {
        // PackageKit kept the zypper lock past the minute YAiST waits, and
        // didn't stop when asked: stop or remove it, or Retry.
        "packagekit-lock" => vec![
            Entry::User("install vlc".into()),
            plan(
                0,
                "packages.install",
                &[("packages", "vlc")],
                &[&zypper("install -- vlc")],
                &[
                    "PackageKit is blocking zypper. This happens if you have an updater applet or other software",
                    "management application using PackageKit running.",
                    "PackageKit is using the package manager: Ask PackageKit to stop",
                ],
                "System management is locked by the application with pid 1874 (/usr/libexec/packagekitd).\nClose this application before trying again.",
            ),
        ],
        // A package's own script failed: the distribution's bug.
        "report-distro" => vec![
            Entry::User("install hplip so I can scan".into()),
            plan(
                0,
                "packages.install",
                &[("packages", "hplip")],
                &[&zypper("install -- hplip")],
                &[
                    "Loading repository data...",
                    "Reading installed packages...",
                    "Resolving package dependencies...",
                    "The following 4 NEW packages are going to be installed:",
                    "  hplip hplip-hpijs hplip-sane python313-PyQt6",
                    "Retrieving: hplip-3.25.2-1.1.x86_64 (Main Repository (OSS)) (4/4), 21.4 MiB",
                    "Checking for file conflicts: ...[done]",
                    "(4/4) Installing: hplip-3.25.2-1.1.x86_64 ...[error]",
                    "warning: %post(hplip-3.25.2-1.1.x86_64) scriptlet failed, exit status 1",
                ],
                "Installation of hplip-3.25.2-1.1.x86_64 failed:\nwarning: %post(hplip-3.25.2-1.1.x86_64) scriptlet failed, exit status 1",
            ),
        ],
        // Something YAiST should have handled: its own issue.
        "report-yaist" => vec![
            Entry::Command("/packages update vim".into()),
            plan(
                0,
                "packages.update",
                &[("packages", "vim")],
                &[&zypper("update -- vim")],
                &["Loading repository data...", "Reading installed packages...", "Resolving package dependencies..."],
                "could not read zypper's output: unexpected end of stream at 41:7",
            ),
        ],
        // The system update before it is confirmed: what it will bring.
        "update-preview" => {
            let mut e = card(0, "packages.update_system", &[], &[], &[], PlanStatus::Pending);
            if let Entry::Plan(p) = &mut e {
                p.preview = Preview::Updates(Arc::new(sample_updates(d.rolling)));
            }
            vec![Entry::Command("/packages update-system".into()), e]
        }
        // ...and once done: what it changed.
        "update-done" => vec![
            Entry::Command("/packages update-system".into()),
            card(
                0,
                "packages.update_system",
                &[],
                &[&zypper("update --download-in-advance")],
                &["(1/3) Installing: kernel-default-6.12.0-160100.9.1.x86_64 ...[done]"],
                PlanStatus::Done("System updated (update): 3 upgraded (kernel-default, glibc, vim).".into()),
            ),
        ],
        // An upgrade that stopped part-way: continue it or roll back.
        "upgrade-incomplete" => vec![
            Entry::User("upgrade to Leap 16.1".into()),
            plan(
                0,
                "upgrade.migrate",
                &[("target", "leap:16.1")],
                &["/usr/bin/pkexec /usr/libexec/yaist/yaist-helper migrate leap:16.1 google-chrome"],
                &[
                    "==> snapshot 42 taken before the change",
                    "==> /usr/bin/zypper --releasever 16.1 refresh",
                    "==> /usr/bin/zypper --releasever 16.1 dup --download-in-advance",
                    "Retrieving: 1843 packages, 2.1 GiB",
                    "(1012/1843) Installing: glibc-2.41-1.1.x86_64 ...[done]",
                    "Download (curl) error for 'https://cdn.opensuse.org/distribution/leap/16.1/repo/oss/x86_64/kernel-default-6.12.0-160100.7.1.x86_64.rpm':",
                    "Error code: Bad URL",
                    "==> problem: 831 packages are still from Leap 16.0",
                    "==> verdict: incomplete",
                ],
                "the upgrade stopped part-way: 831 packages are still from Leap 16.0",
            ),
        ],
        // A Leap upgrade that ran out of disk space: no one's bug.
        "report-disk-full" => vec![
            Entry::User("upgrade to Leap 16.1".into()),
            plan(
                0,
                "upgrade.migrate",
                &[("target", "leap:16.1")],
                &["/usr/bin/pkexec /usr/libexec/yaist/yaist-helper migrate-leap 16.1"],
                &[
                    "==> snapshot 42 taken before the change",
                    "==> /usr/bin/zypper --non-interactive --releasever 16.1 --no-refresh dup --force-resolution --allow-vendor-change",
                    "(1680/1843) Installing: libxshmfence1-1.3.2-160100.2.1.x86_64 [error]",
                    "error: unpacking of archive failed on file /usr/lib64/libxshmfence.so.1.0.0;6745a3c1: cpio: write failed - No space left on device",
                    "==> problem: os-release says version 16.0, not 16.1; 161 packages are still to be upgraded",
                    "==> verdict: incomplete",
                ],
                "Installation of libxshmfence1-1.3.2-160100.2.1.x86_64 failed:\nError: Subprocess failed. Error: RPM failed: Command exited with status 1.\nyaist-helper: the upgrade is incomplete: os-release says version 16.0, not 16.1; 161 packages are still to be upgraded",
            ),
        ],
        // SELinux's switch in a state the kernel of a container can't show
        // (crate::selinux_state reads the scene): not set up (AppArmor), and
        // permissive until the next reboot.
        "selinux-not-set-up" | "selinux-permissive" => vec![Entry::Command("/selinux status".into())],
        // Where the space went (made up: a container has no btrfs with snapper).
        "snapshot-space" => {
            let mut t = yaist_core::Table::new(&[("number", "#"), ("space", "Space it holds"), ("description", "Description"), ("date", "Date")]);
            for row in [
                ["", "9.4 GiB (disk: 58.0 GiB, 6.1 GiB free)", "All 6 snapshots together: deleting them all frees this", ""],
                ["212", "3.8 GiB", "before upgrading to 16.1", "2026-10-02 09:14:03"],
                ["247", "1.2 GiB", "zypp(zypper)", "2026-11-12 18:40:51"],
                ["251", "640.3 MiB", "before Packman codecs", "2026-11-28 07:02:12"],
                ["258", "88.1 MiB", "zypp(zypper)", "2026-12-01 20:31:44"],
                ["259", "12.4 MiB", "zypp(zypper)", "2026-12-01 20:33:02"],
                ["260", "1.1 MiB", "timeline", "2026-12-02 08:00:00"],
            ] {
                t.push(row.iter().map(|c| (*c).to_owned()).collect());
            }
            vec![
                Entry::Command("/snapshots space".into()),
                Entry::Result {
                    title: "Snapshot space".into(),
                    action: "snapshots.space",
                    shell: vec!["sudo snapper list".into(), "sudo btrfs qgroup show /".into(), "df -h /".into()],
                    output: Output::Table(t),
                },
            ]
        }
        // Snapshots not set up: the Snapshots panel leads with setting them up.
        "snapshots-off" | "snapshots-unavailable" => {
            let fs = if name == "snapshots-off" { "btrfs" } else { "ext4" };
            // As snapshots.list says it.
            let why = snapshot::snapper_unusable_from(false, false, fs).unwrap_or_default();
            let why = format!("{}{}.", why[..1].to_uppercase(), &why[1..]);
            vec![
                Entry::Command("/snapshots list".into()),
                Entry::Result { title: "List snapshots".into(), action: "snapshots.list", shell: vec!["sudo snapper list".into()], output: Output::Text(why) },
            ]
        }
        // An upgrade asked for without snapshots: set them up first.
        "upgrade-no-snapshot" => vec![
            Entry::User("upgrade to Leap 16.1".into()),
            card(0, "upgrade.migrate", &[("target", "leap:16.1")], &[], &[], PlanStatus::Pending),
        ],
        // A finished upgrade: roll back, or read what's new before the reboot.
        "upgrade-done" => vec![
            Entry::User("upgrade to Leap 16.1".into()),
            card(
                0,
                "upgrade.migrate",
                &[("target", "leap:16.1")],
                &["/usr/bin/pkexec /usr/libexec/yaist/yaist-helper migrate-leap 16.1"],
                &["==> snapshot 42 taken before the change", "==> upgraded to 16.1; reboot to finish", "==> verdict: migrated"],
                PlanStatus::Done("Moved to openSUSE Leap 16.1; reboot to finish".into()),
            ),
        ],
        // An upgrade under way, offering to tell what's new meanwhile.
        "upgrade-running" => vec![
            Entry::User("upgrade to Leap 16.1".into()),
            card(0, "upgrade.migrate", &[("target", "leap:16.1")], &[], &UPGRADE_LOG[..6], PlanStatus::Running),
        ],
        // What it tells: the entries for this system, then a summary.
        "whats-new" => vec![
            Entry::User("upgrade to Leap 16.1".into()),
            card(0, "upgrade.migrate", &[("target", "leap:16.1")], &[], UPGRADE_LOG, PlanStatus::Running),
            Entry::User("What's new in Leap 16.1?".into()),
            Entry::Notes(sample_notes()),
            Entry::Assistant { text: SAMPLE_SUMMARY.into(), elapsed: std::time::Duration::from_millis(9400), speed: None },
        ],
        _ => return None,
    })
}

/// A Leap system with a kernel update among a few others.
fn sample_updates(dup: bool) -> yaist_modules::UpdatePreview {
    let u = |name: &str, installed: &str, available: &str| yaist_modules::PendingUpdate {
        name: name.into(),
        installed: installed.into(),
        available: available.into(),
        repo: "repo-oss".into(),
    };
    yaist_modules::UpdatePreview {
        packages: vec![
            u("kernel-default", "6.12.0-160100.8.1", "6.12.0-160100.9.1"),
            u("glibc", "2.40-160100.3.2", "2.40-160100.4.1"),
            u("vim", "9.1.1650-160100.1.3", "9.1.1752-160100.1.1"),
            u("vim-data-common", "9.1.1650-160100.1.3", "9.1.1752-160100.1.1"),
            u("libxml2-2", "2.13.8-160100.2.1", "2.13.8-160100.3.1"),
        ],
        dup,
    }
}

const UPGRADE_LOG: &[&str] = &[
    "==> snapshot 42 taken before the change",
    "==> disabling repositories that may not work on Leap 16.1: google-chrome-beta",
    "==> /usr/bin/zypper --releasever 16.1 refresh",
    "==> /usr/bin/zypper --releasever 16.1 dup --download-in-advance",
    "Retrieving: 1843 packages, 2.1 GiB",
    "(611/1843) Retrieving: libQt6Core6-6.10.1-1.1.x86_64 (Main Repository (OSS)), 2.4 MiB",
    "(1012/1843) Retrieving: kernel-default-6.12.0-160100.7.1.x86_64 (Main Repository (OSS)), 158.2 MiB",
];

/// What `release_notes::load` gives for Leap 16.1 from the installed
/// release-notes-openSUSE-Leap-16.1, on a GNOME desktop.
fn sample_notes() -> Notes {
    let page = "/usr/share/doc/release-notes/openSUSE/Leap-16.1/RELEASE-NOTES.en.html";
    let entry = |title: &str, why: &str, id: &str, excerpt: &str| NoteEntry {
        title: title.into(),
        why: why.into(),
        link: format!("file://{page}#{id}"),
        excerpt: excerpt.into(),
    };
    Notes {
        release: "Leap 16.1".into(),
        source: "Leap 16.1 release notes".into(),
        caveat: None,
        online: "https://doc.opensuse.org/release-notes/".into(),
        local: Some(page.into()),
        entries: vec![
            entry(
                "Upgrade from Leap 16.0",
                "about upgrading",
                "leap-upgrade-from-160",
                "Use the openSUSE migration tool; preview with --dry-run first.",
            ),
            entry(
                "GDM no longer uses the xdm integration",
                "you have gdm installed",
                "leap-features-306",
                "A systemd service from gdm-systemd starts GDM; DISPLAYMANAGER no longer selects it.",
            ),
            entry(
                "PipeWire replaces PulseAudio",
                "you have pipewire installed",
                "id-pipewire-replaces-pulseaudio",
                "Upgrades should move from PulseAudio automatically.",
            ),
            entry(
                "Security update and changes in mount behavior for util-linux",
                "you have util-linux installed",
                "jsc-PED-16741",
                "Non-root mount operations must always use path canonicalization.",
            ),
            entry(
                "Unified systemd service presets between standard and immutable modes",
                "you have systemd installed",
                "jsc-PED-16083",
                "Several service presets are newly enabled by default.",
            ),
            entry(
                "Distrobox pre-installed by default",
                "you have distrobox installed",
                "jsc-PED-16282",
                "distrobox replaces the older toolbox utility.",
            ),
        ],
        total: 107,
    }
}

const SAMPLE_SUMMARY: &str =
    "- GDM now starts from its own systemd service. Setting DISPLAYMANAGER no longer picks it; if GDM should stay your login screen, nothing to do.
- Sound moves from PulseAudio to PipeWire on its own. If audio is silent after the reboot, check that the wireplumber-video-only profile isn't in use.
- Some services are now enabled by default, the same way on standard and immutable systems. Check that nothing starts that you don't want.
- Mounting as a normal user is stricter (a util-linux security fix). Scripts that mount through symlinks may need full paths.
- Distrobox replaces toolbox for running containers.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_scene_builds() {
        let reg = yaist_modules::registry();
        let d = Distro { id: "opensuse-tumbleweed".into(), rolling: true, ..Default::default() };
        for s in SCENES {
            assert!(scene(s, &reg, &d, 1).is_some_and(|e| !e.is_empty()), "{s}");
        }
        assert!(scene("nope", &reg, &d, 1).is_none());
    }
}
