//! The demo: `/demo` walks through what YAiST does, one stop at a time
//! ([`TOUR`]); `/demo <scene>` shows one scene, and `YAIST_DEMO_SCENE` does
//! that at start, for screenshots. Scenes are made-up conversations: states
//! that are hard to reach on purpose, like a change that failed or an
//! upgrade half-way. The cards are built from the real actions and
//! arguments, only their outcome is invented.
//!
//! While a demo is on, confirming a change doesn't run it (the session
//! checks [`live`] in one place): the card only says what would happen.
//! Reads still run. `YAIST_DEMO_LIVE=1` lets changes run, and only inside a
//! container, where they can't harm the computer (`scripts/demo.sh`).

use std::sync::Arc;

use serde_json::{Map, Value};
use yaist_core::snapshot::{self, Readiness};
use yaist_core::{command, Distro, Output, Registry};

use crate::state::{Entry, Plan, PlanStatus, Preview};
use yaist_modules::knowledge;
use yaist_modules::release_notes::{NoteEntry, Notes};

/// One stop of the demo: what it shows, in a title and a few sentences,
/// then a scene (or none) in a module.
pub struct Stop {
    pub title: &'static str,
    pub pitch: &'static str,
    /// A name from [`SCENES`], or "" for words only.
    pub scene: &'static str,
    /// The module to show; "" for the scene's own.
    pub module: &'static str,
}

/// What `/demo` plays: YAiST's strengths, in the order a talk would take.
pub const TOUR: &[Stop] = &[
    Stop {
        title: "Welcome to YAiST",
        pitch: "YAiST looks after an openSUSE system: updates, upgrades, drivers, codecs, snapshots, and what to do when something breaks. \
Ask in your own words (a local AI model, optional and private) or use the panels and /commands. Every change is a plan you confirm, \
with the terminal commands behind it.\n\nThis is a demo: it plays by itself, and confirming a plan here changes nothing on this computer. \
Pause stops it, Back and Next go through it at your pace.",
        scene: "",
        module: "welcome",
    },
    Stop {
        title: "Built from what people ask",
        pitch: "YAiST follows what openSUSE users ask most on forums.opensuse.org: 6,386 support questions in two years. \
The most asked: the desktop, booting, NVIDIA drivers, failed updates, disks, installing, the network, release upgrades and repositories. \
So Troubleshoot, updates, upgrades and booting come first in the sidebar. For each theme, a knowledge base collects the answers that worked, \
with links to the threads and how far to trust them.",
        scene: "forum-themes",
        module: "troubleshoot",
    },
    Stop {
        title: "Answers that worked",
        pitch: "The answers from those threads ship with YAiST, each with how far to trust it. \
Asked about a problem others had, the assistant looks them up and keeps to that: a well-proven fix it explains and offers to do, \
a less certain one it only describes, with the thread to read. Search them yourself with /knowledge search.",
        scene: "knowledge",
        module: "",
    },
    Stop {
        title: "See what an update brings",
        pitch: "Before an update runs, YAiST shows what it brings: a new kernel, security fixes, how much to download. In the demo, Run installs nothing.",
        scene: "update-preview",
        module: "",
    },
    Stop {
        title: "…and what it changed",
        pitch: "Afterwards the card says what changed. The full log is kept, ready for a bug report.",
        scene: "update-done",
        module: "",
    },
    Stop {
        title: "A way back first",
        pitch: "Asked for an upgrade without snapshots, YAiST offers to set them up first, so there is a way back.",
        scene: "upgrade-no-snapshot",
        module: "",
    },
    Stop {
        title: "Release notes that matter to you",
        pitch: "While an upgrade runs, YAiST picks the release notes that concern this system (the packages you have, your desktop), \
with links, and the local model sums them up.",
        scene: "whats-new",
        module: "",
    },
    Stop {
        title: "Upgraded: reboot, or roll back",
        pitch: "A finished upgrade says what happened, and keeps the snapshot taken before it to roll back to.",
        scene: "upgrade-done",
        module: "",
    },
    Stop {
        title: "An upgrade that stopped part-way",
        pitch: "YAiST checks the result itself: here 831 packages are still from the old release. Continue, or roll back to the snapshot.",
        scene: "upgrade-incomplete",
        module: "",
    },
    Stop {
        title: "Whose bug is it? openSUSE's",
        pitch: "A package's own install script failed. YAiST tells that it's the distribution's bug, and prepares the report: \
the right Bugzilla component, the log, the system. You only press send.",
        scene: "report-distro",
        module: "",
    },
    Stop {
        title: "…or YAiST's own",
        pitch: "Here YAiST couldn't read zypper's answer: YAiST's own bug, so the report goes to YAiST's tracker instead.",
        scene: "report-yaist",
        module: "",
    },
    Stop {
        title: "…or nobody's",
        pitch: "The disk ran full during an upgrade. Not a bug: YAiST says so, instead of a report nobody can fix.",
        scene: "report-disk-full",
        module: "",
    },
    Stop {
        title: "Something else holds the lock",
        pitch: "The desktop's updater (PackageKit) kept zypper locked. YAiST names it, and offers to stop it and try again.",
        scene: "packagekit-lock",
        module: "",
    },
    Stop {
        title: "Gaming in one plan",
        pitch: "The graphics driver, Steam, controllers and the SELinux gaming policy in one plan. The card lists the steps and the terminal commands.",
        scene: "gaming",
        module: "",
    },
    Stop {
        title: "Codecs",
        pitch: "Full codecs from Packman, with a snapshot first to roll back to. For video calls and browsers alone, openSUSE's own openh264 is enough.",
        scene: "codecs",
        module: "",
    },
    Stop {
        title: "Where the disk space went",
        pitch: "How much space each snapshot holds, and what deleting them frees.",
        scene: "snapshot-space",
        module: "",
    },
    Stop {
        title: "Snapshots off? One switch",
        pitch: "On btrfs without snapper set up, the Snapshots panel leads with turning snapshots on.",
        scene: "snapshots-off",
        module: "",
    },
    Stop {
        title: "No snapshots possible",
        pitch: "On ext4 there are no snapshots. YAiST says so plainly, rather than offering a rollback it can't do.",
        scene: "snapshots-unavailable",
        module: "",
    },
    Stop {
        title: "SELinux, from AppArmor",
        pitch: "Leap 16 uses SELinux; a system upgraded from 15.6 may still boot with AppArmor. YAiST offers the move.",
        scene: "selinux-not-set-up",
        module: "",
    },
    Stop {
        title: "SELinux: one switch",
        pitch: "Permissive until the next reboot, or enforcing for good. Switching it off warns that it weakens security.",
        scene: "selinux-permissive",
        module: "",
    },
    Stop {
        title: "Rancher in two clicks",
        pitch: "Containers and Kubernetes on the desktop, the easy way. Install Rancher Desktop: the release, never a nightly build by accident. \
Then Run Rancher (single node): a few minutes later, a working Rancher of your own on https://localhost:8443, with the user name (admin) \
and the password to log in, ready to copy. Forgot the password? One more click resets it.",
        scene: "",
        module: "containers",
    },
    // The finale: a pause, then the handbook, shown in a browser.
    Stop { title: "Wait for it…", pitch: "One more thing.", scene: "", module: "welcome" },
    Stop {
        title: HANDBOOK_TITLE,
        pitch: "Reading 6,386 questions from the openSUSE forums, building a knowledge base from their solved threads, and covering every upgrade path \
gave us something more: a fresh openSUSE handbook, https://lkocman.github.io/YAiST\n\nIts instructions are YAiST's own actions: generated from the code, \
checked on every change, so they can't fall out of date. It opens in a browser window for a few seconds.",
        scene: "",
        module: "welcome",
    },
    Stop {
        title: "Enjoy using YAiST",
        pitch: "The demo is over: from here on, YAiST works on this computer for real. Ask in your own words, or type /help for the commands. \
/demo plays the demo again. Enjoy using YAiST!",
        scene: "",
        module: "welcome",
    },
];

/// Whether confirmed changes really run during a demo: `YAIST_DEMO_LIVE=1`,
/// and only inside a container (podman's or docker's marker file).
pub fn live() -> bool {
    std::env::var("YAIST_DEMO_LIVE").is_ok_and(|v| v == "1")
        && (std::path::Path::new("/run/.containerenv").exists() || std::path::Path::new("/.dockerenv").exists())
}

/// Whether the demo starts at launch and loops (`YAIST_DEMO_KIOSK=1`, for
/// a conference kiosk).
pub fn kiosk() -> bool {
    std::env::var("YAIST_DEMO_KIOSK").is_ok_and(|v| !v.is_empty() && v != "0")
}

/// Between one entry of a stop and the next while the demo plays: time to
/// see what came.
pub const ENTRY_GAP: std::time::Duration = std::time::Duration::from_millis(1500);

/// How long a stop stays once all of it is up: time to read its words
/// (about four words a second), 6 to 16 seconds.
pub fn hold(stop: &Stop) -> std::time::Duration {
    let words = stop.title.split_whitespace().count() + stop.pitch.split_whitespace().count();
    std::time::Duration::from_millis((3000 + 250 * words as u64).clamp(6000, 16000))
}

/// The handbook stop's title, and where the handbook is published.
pub const HANDBOOK_TITLE: &str = "The handbook, from all of this";
pub const HANDBOOK_URL: &str = "https://lkocman.github.io/YAiST/";

/// A page a words-only stop shows in a browser window: the handbook.
pub fn opens_page(stop: &Stop) -> Option<&'static str> {
    (stop.title == HANDBOOK_TITLE).then_some(HANDBOOK_URL)
}

/// How long the handbook stays in its browser window.
pub const PAGE_SECS: std::time::Duration = std::time::Duration::from_secs(10);

/// How long the report stops show the prefilled report in a browser.
pub const BROWSER_SECS: std::time::Duration = std::time::Duration::from_secs(6);

/// The stops whose failed change ends in a report suggestion: the demo
/// shows the report it would send, briefly, in a browser window.
pub fn opens_report(stop: &Stop) -> bool {
    matches!(stop.scene, "report-distro" | "report-yaist")
}

/// How many cards each scene has, counted once on the real registry.
fn cards_in(name: &str) -> usize {
    static CARDS: std::sync::OnceLock<std::collections::HashMap<&'static str, usize>> = std::sync::OnceLock::new();
    let cards = CARDS.get_or_init(|| {
        let reg = yaist_modules::registry();
        let d = Distro::default();
        SCENES.iter().map(|n| (*n, scene(n, &reg, &d, 1).map_or(0, |e| e.len()))).collect()
    });
    cards.get(name).copied().unwrap_or(0)
}

/// How long stop `stop` takes while playing: its cards one by one, the time
/// to read it, and the browser window on the report stops.
pub fn stop_time(stop: &Stop) -> std::time::Duration {
    let cards = cards_in(stop.scene);
    let browser = if opens_report(stop) {
        BROWSER_SECS
    } else if opens_page(stop).is_some() {
        PAGE_SECS
    } else {
        std::time::Duration::ZERO
    };
    hold(stop) + ENTRY_GAP * cards as u32 + browser
}

/// Shows `url` in a browser window of its own for `secs`, then closes it:
/// a separate instance with a throwaway profile, so the user's own windows
/// stay as they are. Firefox and the Chromium family (Chromium, Chrome,
/// Brave, Edge), as the desktop's default browser; others are skipped
/// rather than risk closing the user's browser. Whether it showed.
pub async fn preview_in_browser(url: &str, secs: std::time::Duration) -> bool {
    let default = tokio::process::Command::new("xdg-settings").args(["get", "default-web-browser"]).output().await;
    let default = default.map(|o| String::from_utf8_lossy(&o.stdout).to_lowercase()).unwrap_or_default();
    let profile = std::env::temp_dir().join(format!("yaist-demo-browser-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&profile);
    let dir = profile.to_string_lossy().into_owned();
    let found = |names: &[&'static str]| names.iter().copied().find(|n| which(n));
    let mut cmd = if default.contains("firefox") {
        let Some(bin) = found(&["firefox"]) else { return false };
        // No first-run pages in the fresh profile.
        let _ = std::fs::write(
            profile.join("user.js"),
            "user_pref(\"browser.shell.checkDefaultBrowser\", false);\nuser_pref(\"browser.aboutwelcome.enabled\", false);\n\
user_pref(\"datareporting.policy.dataSubmissionPolicyBypassNotification\", true);\nuser_pref(\"browser.startup.homepage_override.mstone\", \"ignore\");\n\
user_pref(\"toolkit.telemetry.reportingpolicy.firstRun\", false);\n",
        );
        let mut c = tokio::process::Command::new(bin);
        c.args(["--new-instance", "--no-remote", "--profile", &dir, "--new-window", url]);
        c
    } else if ["chrom", "brave", "edge"].iter().any(|b| default.contains(b)) {
        let Some(bin) = found(&["chromium", "chromium-browser", "google-chrome-stable", "google-chrome", "brave-browser", "microsoft-edge"]) else {
            return false;
        };
        let mut c = tokio::process::Command::new(bin);
        c.args([&format!("--user-data-dir={dir}"), "--no-first-run", "--no-default-browser-check", "--new-window", url]);
        c
    } else {
        return false;
    };
    let shown = match cmd
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .spawn()
    {
        Ok(mut child) => {
            tokio::time::sleep(secs).await;
            let _ = child.kill().await;
            true
        }
        Err(_) => false,
    };
    let _ = std::fs::remove_dir_all(&profile);
    shown
}

/// The demo bar's estimate: "about 3:40 left", "under a minute left".
pub fn time_left(ends_at: std::time::Instant) -> String {
    let secs = ends_at.saturating_duration_since(std::time::Instant::now()).as_secs();
    if secs < 60 {
        "under a minute left".to_owned()
    } else {
        format!("about {}:{:02} left", secs / 60, secs % 60)
    }
}

/// Whether `name` is a program on PATH.
fn which(name: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(name).is_file()))
}

static PRETEND: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// The scene now shown, which states the clients read themselves (SELinux)
/// pretend; `None` ends that.
pub fn set_pretend(name: Option<&str>) {
    *PRETEND.lock().unwrap_or_else(|e| e.into_inner()) = name.map(str::to_owned);
}

/// The scene states should pretend: the one shown, else `YAIST_DEMO_SCENE`.
pub fn pretended() -> Option<String> {
    PRETEND.lock().unwrap_or_else(|e| e.into_inner()).clone().or_else(|| std::env::var("YAIST_DEMO_SCENE").ok())
}

/// What `/demo` takes besides a scene.
pub const COMMANDS: &[&str] = &["next", "back", "pause", "play", "exit"];

/// `/demo`'s words for completion: its commands, then the scenes.
pub const WORDS: &[&str] = &[
    "next",
    "back",
    "pause",
    "play",
    "exit",
    "codecs",
    "forum-themes",
    "gaming",
    "graphics-nvidia",
    "knowledge",
    "packagekit-lock",
    "rancher",
    "rancher-done",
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

/// The scenes, for `/demo` completion and the error message on a typo.
pub const SCENES: &[&str] = &[
    "codecs",
    "forum-themes",
    "gaming",
    "graphics-nvidia",
    "knowledge",
    "packagekit-lock",
    "rancher",
    "rancher-done",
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
        // The most asked themes and what YAiST does for each: the forum
        // analysis (docs/forums/README.md, 2 Dec 2024 to 1 Dec 2026).
        "forum-themes" => {
            let mut t = yaist_core::Table::new(&[("theme", "What people ask"), ("topics", "Topics"), ("yaist", "In YAiST")]);
            for row in FORUM_THEMES {
                t.push(row.iter().map(|c| (*c).to_owned()).collect());
            }
            vec![Entry::Result {
                title: "Most asked on forums.opensuse.org, Dec 2024 to Nov 2026".into(),
                action: "troubleshoot.overview",
                shell: vec!["scripts/forum-report.py themes".into()],
                output: Output::Table(t),
            }]
        }
        // Everything for gaming, waiting for the user's yes.
        "gaming" => vec![
            Entry::User("set up my computer for gaming".into()),
            card(0, "media.set_up_gaming", &[], &[], &[], PlanStatus::Pending),
        ],
        // Full codecs, with the snapshot first.
        "codecs" => vec![
            Entry::User("my videos don't play".into()),
            card(0, "media.packman_codecs", &[], &[], &[], PlanStatus::Pending),
        ],
        // The system update before it is confirmed: what it will bring.
        "update-preview" => {
            let mut e = card(0, "packages.update_system", &[], &[], &[], PlanStatus::Pending);
            if let Entry::Plan(p) = &mut e {
                p.preview = Preview::Updates(Arc::new(sample_updates(d.rolling)));
            }
            vec![Entry::Command("/packages update-system".into()), e]
        }
        // Asked from the panel (the README's applet shot): Rancher, waiting
        // for Confirm.
        "rancher" => vec![
            Entry::User("install rancher on this machine".into()),
            card(0, "containers.run_rancher", &[], &[], &[], PlanStatus::Pending),
        ],
        // Rancher is up: the address, user name and password to copy.
        "rancher-done" => vec![
            Entry::User("run rancher".into()),
            card(
                0,
                "containers.run_rancher",
                &[],
                &["/usr/bin/docker run -d --restart=unless-stopped --name rancher -p 8443:443 --privileged rancher/rancher"],
                &["Bootstrap Password: 6nr6zqxzdjvb78gpzp94dhpqb9dxpqjdnwlm6zfccztm4l9hzdlcw8"],
                PlanStatus::Done(
                    "Rancher runs on Rancher Desktop: open https://localhost:8443 (accept the self-signed certificate) and log in as `admin` with the bootstrap password `6nr6zqxzdjvb78gpzp94dhpqb9dxpqjdnwlm6zfccztm4l9hzdlcw8`. For testing only. Rancher's docs: https://ranchermanager.docs.rancher.com/".into(),
                ),
            ),
        ],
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
        // An NVIDIA laptop after a kernel update, as the graphics health
        // check reads it (made up: a container has no GPU).
        "graphics-nvidia" => {
            let mut t = yaist_core::Table::new(&[("item", "Item"), ("status", "Status"), ("detail", "Detail")]);
            for row in [
                ["gpu", "i915", "Intel UHD Graphics 630: the kernel's Intel driver"],
                ["gpu", "nouveau", "NVIDIA TU117M [GeForce GTX 1650 Mobile / Max-Q]: nouveau, the open-source driver in the kernel (slower, no CUDA)"],
                ["vulkan", "installed", "Vulkan (Mesa) for Intel: games, Steam and the AI assistant can use the GPU"],
                ["session", "wayland", "Wayland session"],
                ["displays", "connected", "eDP-1 1920x1080, HDMI-A-1 2560x1440"],
                ["kernel module", "broken", "The running kernel 6.17.1-1-default has no NVIDIA kernel module, so the driver can't start. This happens when a kernel update arrives before the matching driver: update the system again (the driver usually follows soon), or start the previous kernel from the boot menu (Kernel and boot → Boot by default keeps it). Set up driver installs the module again"],
                ["secure boot", "check", "Secure Boot is on and a key waits to be enrolled. At the next boot a blue screen (MOK manager) appears: choose Enroll MOK, Continue, Yes, type the password that was set for it, then reboot. Until the key is enrolled, Secure Boot refuses to load the driver"],
                ["driver hold", "no", "Updates bring newer NVIDIA drivers. Hold driver version keeps this one"],
                ["mesa", "ok", "Mesa comes from openSUSE"],
            ] {
                t.push(row.iter().map(|c| (*c).to_owned()).collect());
            }
            vec![
                Entry::User("my NVIDIA driver stopped working after the update".into()),
                Entry::Result { title: "Graphics status".into(), action: "graphics.status", shell: reg.shell_for("graphics.status", &Default::default(), d), output: Output::Table(t) },
            ]
        }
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
        // A problem others had: the knowledge base's real answers, and the
        // assistant keeping to their confidence (medium: how others solved
        // it, with the thread; no fix of its own, nothing run).
        "knowledge" => {
            let output = knowledge::results(KNOWLEDGE_QUERY);
            let top = knowledge::search(KNOWLEDGE_QUERY, 1).into_iter().next()?;
            let thread = &top.threads.first()?.1;
            let spec = *reg.get("knowledge.search")?;
            let args = spec.validate(&Map::from_iter([("query".to_owned(), Value::String(KNOWLEDGE_QUERY.into()))])).ok()?;
            vec![
                Entry::User("My screen went black after the last NVIDIA update".into()),
                Entry::Result { title: spec.title.into(), action: spec.id, shell: reg.shell_for(spec.id, &args, d), output: Output::Text(output) },
                Entry::Assistant {
                    text: format!(
                        "Others on the openSUSE forums had this ({} confidence): they rolled back to the snapshot from before the update, \
                         or started the previous kernel, and updated again once a fixed driver was out. The thread: {thread}",
                        top.confidence.label()
                    ),
                    elapsed: std::time::Duration::from_millis(3100),
                    speed: None,
                },
            ]
        }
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

/// The ten most asked themes (docs/forums/README.md), with the module
/// that answers each.
const FORUM_THEMES: &[[&str; 3]] = &[
    ["Desktop: Plasma, GNOME, Wayland/X11", "1102", "Troubleshoot; knowledge base"],
    ["Boot: GRUB, BLS, EFI, Secure Boot", "623", "Boot, Snapshots"],
    ["NVIDIA drivers", "434", "Graphics: driver health check"],
    ["zypper update/dup failures", "412", "Packages: update, conflicts as questions"],
    ["Disks, filesystems, encryption", "403", "knowledge base"],
    ["Installation", "385", "knowledge base"],
    ["Network: Wi-Fi, Ethernet, DNS, VPN", "317", "Network, Firewall"],
    ["Release upgrades", "301", "Upgrade, with release notes"],
    ["Repositories and mirrors", "292", "Repositories"],
    ["Kernel, modules, kmp", "268", "Boot, Troubleshoot"],
];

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

/// What the `knowledge` scene's assistant looked up.
const KNOWLEDGE_QUERY: &str = "black screen after nvidia update";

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
    use yaist_modules::knowledge::Confidence;

    #[test]
    fn every_scene_builds() {
        let reg = yaist_modules::registry();
        let d = Distro { id: "opensuse-tumbleweed".into(), rolling: true, ..Default::default() };
        for s in SCENES {
            assert!(scene(s, &reg, &d, 1).is_some_and(|e| !e.is_empty()), "{s}");
        }
        assert!(scene("nope", &reg, &d, 1).is_none());
    }

    /// The whole demo, as the bar estimates it: long enough to follow,
    /// short enough for a booth visitor or a talk.
    #[test]
    fn the_demo_takes_a_few_minutes() {
        let total: std::time::Duration = TOUR.iter().map(stop_time).sum();
        assert!((120..=900).contains(&total.as_secs()), "the demo takes {} s", total.as_secs());
        assert!(time_left(std::time::Instant::now() + std::time::Duration::from_secs(222)).starts_with("about 3:4"));
    }

    #[test]
    fn completion_knows_every_scene() {
        assert_eq!(WORDS.len(), COMMANDS.len() + SCENES.len());
        assert!(COMMANDS.iter().chain(SCENES).all(|w| WORDS.contains(w)));
    }

    #[test]
    fn every_stop_has_a_scene_or_a_module() {
        let reg = yaist_modules::registry();
        for stop in TOUR {
            assert!(stop.scene.is_empty() || SCENES.contains(&stop.scene), "{}", stop.title);
            assert!(!stop.scene.is_empty() || reg.find_module(stop.module).is_some(), "{}", stop.title);
        }
    }

    /// The answer the `knowledge` scene finds, which its reply describes: a
    /// medium one.
    const KNOWLEDGE_TOP: (&str, Confidence) = ("The screen goes black or the desktop is gone after a kernel or NVIDIA update", Confidence::Medium);

    /// The `knowledge` scene's reply describes the top answer and keeps to
    /// its confidence: when the knowledge base changes, rewrite the reply.
    #[test]
    fn knowledge_scene_matches_the_knowledge_base() {
        let top = knowledge::search(KNOWLEDGE_QUERY, 1);
        let top = top.first().expect("an answer");
        assert_eq!((top.question.as_str(), top.confidence), KNOWLEDGE_TOP);
    }
}
