//! The welcome screen, shown first: a greeting, starting points, questions to
//! try, the system at a glance and pointers into the openSUSE community. It
//! takes over from openSUSE-welcome. Both clients render this content.

use yaist_core::Distro;

/// Every openSUSE flavour installs its logos here, under the same file names
/// (distribution-logos-openSUSE-*). They are loaded from the system, not
/// shipped with YAiST.
const LOGO_DIR: &str = "/usr/share/pixmaps/distribution-logos";

/// The colour square logo, for the welcome screen.
pub const LOGO_SQUARE: &str = "square-hicolor.svg";
/// The monochrome wordmark (e.g. "◇ Leap"), for the header; tint it.
pub const LOGO_INLINE: &str = "light-inline.svg";

/// A `file://` URI for one of the system's distribution logos, if installed.
pub fn distribution_logo(file: &str) -> Option<String> {
    let path = std::path::Path::new(LOGO_DIR).join(file);
    path.is_file().then(|| format!("file://{}", path.display()))
}

/// The drawings by maze, the artist we met at OpenAlt, that take turns on
/// the welcome screen (assets/art/maze). PNGs rendered from her SVGs (next
/// to them), which build on scanned sketches egui's SVG renderer can't
/// draw; the paper made transparent.
pub const MAZE: &[&str] = &["geeko-heart.png", "geeko-laptop-sketch.png", "geeko-laptop.png", "geeko-baby.png"];

/// Who drew the welcome artwork, under it.
pub const MAZE_CREDIT: &str = "Artwork by maze";

/// One of the welcome artwork files: installed in /usr/share/yaist/art, or
/// in the repository next to a development build (target/<profile>/…).
fn art_file(name: &str) -> Option<std::path::PathBuf> {
    let dev = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.parent()?.parent()?.join("assets/art").join(name)));
    [Some(std::path::Path::new("/usr/share/yaist/art").join(name)), dev].into_iter().flatten().find(|p| p.is_file())
}

/// The welcome screen's artwork, as a `file://` URI, whether it carries the
/// openSUSE wordmark itself (then the title shows only the release), and
/// its credit: `$YAIST_WELCOME_ART`; else one of maze's drawings, picked at
/// random when YAiST starts and kept while it runs; else the pirate Geeko from
/// openSUSE-welcome (GPL-3.0-or-later). All are data files loaded at run
/// time, never compiled in. None: the drawn chameleon.
pub fn welcome_art() -> Option<(String, bool, Option<&'static str>)> {
    let uri = |p: &std::path::Path| format!("file://{}", p.display());
    if let Some(custom) = std::env::var_os("YAIST_WELCOME_ART").map(std::path::PathBuf::from).filter(|p| p.is_file()) {
        return Some((uri(&custom), true, None));
    }
    let maze: Vec<std::path::PathBuf> = MAZE.iter().filter_map(|f| art_file(&format!("maze/{f}"))).collect();
    if !maze.is_empty() {
        // One pick per start, from the clock: no need for a random crate.
        static PICK: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
        let pick = *PICK.get_or_init(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos() as usize));
        return Some((uri(&maze[pick % maze.len()]), false, Some(MAZE_CREDIT)));
    }
    art_file("sinking.svg").map(|p| (uri(&p), false, None))
}

/// Whether the system still gets updates, shown next to the mode tag.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Support {
    /// A rolling release: no end of life.
    Rolling,
    /// Supported; `soon` when less than 90 days are left.
    Until {
        date: String,
        days_left: i64,
        soon: bool,
    },
    EndOfLife {
        since: String,
    },
    Unknown,
}

pub fn support(d: &Distro, today: i64) -> Support {
    if d.rolling {
        return Support::Rolling;
    }
    match d.end_of_life.as_deref().and_then(|e| yaist_core::date::parse(e).map(|days| (e, days))) {
        Some((e, days)) if days < today => Support::EndOfLife { since: e.to_owned() },
        Some((e, days)) => Support::Until { date: e.to_owned(), days_left: days - today, soon: days - today < 90 },
        None => Support::Unknown,
    }
}

impl Support {
    /// The tag: SUPPORTED or END OF LIFE (none when unknown).
    pub fn label(&self) -> Option<&'static str> {
        match self {
            Support::EndOfLife { .. } => Some("End of life"),
            Support::Unknown => None,
            _ => Some("Supported"),
        }
    }

    /// One sentence for under the tags.
    pub fn sentence(&self) -> String {
        use yaist_core::date::pretty;
        match self {
            Support::Rolling => "Rolling release: no end of life.".into(),
            Support::Until { date, days_left, soon: true } => format!("Support ends {} ({days_left} days left); plan an upgrade.", pretty(date)),
            Support::Until { date, .. } => format!("Supported until {}.", pretty(date)),
            Support::EndOfLife { since } => format!("No security updates since {}. Upgrade to a supported release.", pretty(since)),
            Support::Unknown => String::new(),
        }
    }
}

/// How this system takes changes, shown under the welcome title:
/// (label, explanation for its tooltip).
pub fn mode(d: &Distro) -> (&'static str, &'static str) {
    if d.transactional {
        if d.rolling {
            ("Immutable mode", "Read-only rolling release: updates and software go into a new snapshot, used after a reboot.")
        } else {
            ("Immutable mode", "Read-only system: updates and software go into a new snapshot, used after a reboot.")
        }
    } else if d.rolling {
        ("Standard mode", "Rolling release: always the latest software, updated with zypper dup.")
    } else {
        ("Standard mode", "Regular release: updates and software install directly with zypper.")
    }
}

/// What a starting point does when chosen.
#[derive(Clone, Copy, Debug)]
pub enum Start {
    /// Go to the action's module, then run (reads) or propose (changes) the
    /// action there; a form opens if it needs input.
    Action(&'static str),
    /// Open a module's panel.
    Module(&'static str),
}

#[derive(Clone, Copy, Debug)]
pub struct StartItem {
    pub title: &'static str,
    pub text: &'static str,
    pub start: Start,
}

/// Where to start. Updates aren't among them: the updates banner above
/// already offers them as soon as there are any.
pub fn start_items(d: &Distro) -> Vec<StartItem> {
    let mut items = vec![
        codecs(d),
        StartItem {
            title: "Find software",
            text: "Search the openSUSE repositories and install with one click.",
            start: Start::Action("packages.search"),
        },
        StartItem {
            title: "Gaming & media",
            text: "Steam, controllers and the graphics driver (NVIDIA too), set up for this system.",
            start: Start::Module("media"),
        },
        StartItem {
            title: "Set up a printer",
            text: "Find printers on the network and on USB, and add them.",
            start: Start::Action("printers.find"),
        },
        // Leap: packages from the fastest mirror. Rolling releases stay on
        // cdn.opensuse.org (mirrors often lag behind), so a snapshot there.
        if d.rolling {
            StartItem {
                title: "Take a snapshot",
                text: "Save the system state with snapper, so you can roll back.",
                start: Start::Action("snapshots.create"),
            }
        } else {
            StartItem {
                title: "Find a fast mirror",
                text: "Updates from the quickest server near you, or the worldwide CDN.",
                start: Start::Action("repos.mirrors"),
            }
        },
    ];
    items.push(if d.id == "opensuse-leap" {
        StartItem { title: "New Leap release?", text: "See whether a newer openSUSE Leap is available.", start: Start::Module("upgrade") }
    } else {
        StartItem { title: "Community software", text: "Add repositories from the Open Build Service.", start: Start::Module("repos") }
    });
    items
}

impl Start {
    /// The module to show: the action's own (action ids are
    /// `<module>.<action>`).
    pub fn module(self) -> &'static str {
        match self {
            Start::Module(m) => m,
            Start::Action(a) => a.split_once('.').map_or(a, |(m, _)| m),
        }
    }
}

/// Usually the first thing people want: videos and music that play. Packman
/// isn't for immutable systems, where Flatpak apps bring their own codecs.
fn codecs(d: &Distro) -> StartItem {
    if d.transactional {
        StartItem { title: "Play all videos", text: "Flatpak apps bring their own codecs; see what is set up.", start: Start::Module("media") }
    } else {
        StartItem {
            title: "Play all videos",
            text: "Full multimedia codecs from Packman, so every video and song plays.",
            start: Start::Action("media.packman_codecs"),
        }
    }
}

/// Where to ask people for help: the forums.
pub fn help() -> &'static Link {
    link("Forums").expect("the community links include the forums")
}

/// The label of the button that opens [`help`].
pub const HELP_LABEL: &str = "Need help? Ask on the forums ↗";

/// How often the conversation's greeting on the welcome screen shows other
/// requests.
pub const ROTATE_SECS: u64 = 20;

/// The modules the welcome screen's greeting picks requests from, the most
/// asked about first.
const PICK_FROM: &[&str] = &[
    "packages",
    "media",
    "graphics",
    "troubleshoot",
    "knowledge",
    "snapshots",
    "firewall",
    "upgrade",
    "repos",
    "system",
    "network",
    "containers",
    "cockpit",
    "printers",
    "users",
    "selinux",
    "boot",
    "assistant",
    "community",
];

/// Requests for the conversation's greeting: the open module's own, or on
/// the welcome screen four picked from different modules, other ones every
/// [`ROTATE_SECS`] (`round` counts them).
pub fn greeting_prompts(module: &str, d: &Distro, round: u64) -> Vec<&'static str> {
    if module != "welcome" {
        return prompts(module, d).into_iter().take(4).collect();
    }
    // The first request of every module, then the second of every one…, so
    // four in a row come from four modules.
    let lists: Vec<_> = PICK_FROM.iter().map(|m| prompts(m, d)).collect();
    let longest = lists.iter().map(Vec::len).max().unwrap_or(0);
    let pool: Vec<&str> = (0..longest).flat_map(|i| lists.iter().filter_map(move |l| l.get(i).copied())).collect();
    let start = (round as usize * 4) % pool.len().max(1);
    pool.iter().cycle().skip(start).take(4.min(pool.len())).copied().collect()
}

/// Whether someone typed plain "help": answered by [`help_text`], not the
/// assistant. `/help`, with the commands, is for developers.
pub fn asks_for_help(text: &str) -> bool {
    let t = text.trim();
    t == "?" || t.trim_end_matches(['?', '!', '.']).eq_ignore_ascii_case("help")
}

/// What "help" answers: how to use YAiST in plain words, with requests to
/// try and where to find people. No `/commands`.
pub fn help_text(d: &Distro) -> String {
    let mut s = String::from("Ask in your own words, for example:\n");
    for q in suggestions(d) {
        s.push_str(&format!("  › {q}\n"));
    }
    s.push_str(
        "\nEach module on the left has a panel with buttons for what it can do. \
         Anything that changes the system shows a plan first, with the commands it stands for, \
         and runs only when you confirm.\n\n",
    );
    s.push_str(&format!("Stuck? Ask people on the openSUSE forums: {}", help().url));
    s
}

/// Requests to try in the conversation.
pub fn suggestions(d: &Distro) -> Vec<&'static str> {
    let mut s = vec!["Is my system up to date?", "Set up Steam", "Install VLC", "Open port 8080 for my dev server"];
    s.push(if d.id == "opensuse-leap" { "Upgrade to the next Leap" } else { "Take a snapshot before I update" });
    s
}

/// Requests for the conversation's greeting, about the module that is open:
/// the welcome screen (or a module without its own) gets the mixed ones.
pub fn prompts(module: &str, d: &Distro) -> Vec<&'static str> {
    let leap = d.id == "opensuse-leap";
    match module {
        "system" => vec!["What time zone am I in?", "Change the hostname", "Keep the clock in sync", "Reboot the computer"],
        "troubleshoot" => vec!["My computer froze, what happened?", "An app keeps crashing", "I have no sound", "Help me report a bug"],
        "knowledge" => vec![
            "My screen went black after an NVIDIA update",
            "zypper dup says nothing provides a package",
            "Wi-Fi stopped working after an update",
            "How do I boot an older kernel?",
        ],
        "packages" => vec!["Is my system up to date?", "Install VLC", "I'm tired of waiting for the zypper lock", "Find a PDF editor"],
        "repos" => vec!["Which repositories do I have?", "Add Flathub", "Enable the non-OSS repository", "Add the games repository from OBS"],
        "snapshots" => vec![
            "Take a snapshot before I update",
            "What changed in the last snapshot?",
            "Roll back to yesterday's snapshot",
            "Which snapshots do I have?",
        ],
        "boot" => vec!["Which kernels are installed?", "Boot with nomodeset", "Remove the oldest kernel", "Turn on crash dumps"],
        "upgrade" if leap => vec!["Is there a newer Leap?", "Upgrade to the next Leap", "Switch to Tumbleweed", "Move to SUSE Linux Enterprise"],
        "upgrade" => vec!["Where can I upgrade to?", "Update the system"],
        "network" => {
            vec!["Why doesn't my internet work?", "Use 9.9.9.9 as my DNS server", "Give this server a fixed address", "Make a bridge for my VMs"]
        }
        "firewall" => vec!["Open port 8080 for my dev server", "Allow SSH through the firewall", "Which ports are open?", "What else can I allow?"],
        "users" => vec!["Who has an account here?", "Who can use sudo?", "Let my nephew tom log in, without sudo", "Which groups am I in?"],
        "selinux" => vec![
            "Is SELinux enforcing?",
            "Show recent SELinux denials",
            "Allow the web server to make network connections",
            "Does this system use SELinux or AppArmor?",
        ],
        "printers" => vec!["Find my printer", "Print a test page", "Set up my HP printer", "Cancel all print jobs"],
        "containers" => {
            vec!["Give me an Ubuntu box", "Which boxes do I have?", "Which boxes haven't I used in months?", "Add VS Code from my box to the menu"]
        }
        "cockpit" => vec!["Set up Cockpit", "Is Cockpit on?", "Open Cockpit", "Don't let root log in to Cockpit"],
        "media" => vec!["Set up Steam", "Play all video formats", "Set up streaming with OBS", "What's set up for gaming?"],
        "graphics" => vec![
            "Is my graphics driver working?",
            "Install the NVIDIA driver",
            "Keep my NVIDIA driver at this version",
            "Which displays are connected?",
        ],
        "assistant" => {
            vec!["Can this computer run the assistant?", "Install the NVIDIA driver", "Make the assistant use my NVIDIA card", "Set up the assistant"]
        }
        "community" => vec![
            "How can I get involved in openSUSE?",
            "Any openSUSE events coming up?",
            "Set up a box for packaging",
            "How do I become an openSUSE member?",
        ],
        _ => suggestions(d),
    }
}

pub use yaist_modules::community::{day_tile, for_this_system, link, meeting_note, Link, FEATURED, GROUPS, LINKS};

/// The chameleon for terminals: our own drawing, not the Geeko logo.
pub const ASCII_CHAMELEON: &[&str] = &[
    r"            __.---.__          ",
    r"        _.-'  .  .   '-._      ",
    r"      .'   .   .   .  ( @ )\   ",
    r"     /  .   .   .   .  '-'  >  ",
    r"     \_   .   .   .   _.---'   ",
    r"    (@ '-.__.-.__.-.-'         ",
    r"     '-'  /_/     /_/          ",
    r"   =====================~~     ",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_greeting_picks_from_every_module() {
        let ids: Vec<_> = yaist_modules::registry().modules.iter().map(|m| m.id).filter(|id| *id != "welcome").collect();
        let mut sorted = PICK_FROM.to_vec();
        sorted.sort();
        let mut want = ids.clone();
        want.sort();
        assert_eq!(sorted, want, "PICK_FROM must list every module");

        let leap = Distro { id: "opensuse-leap".into(), ..Default::default() };
        let first = greeting_prompts("welcome", &leap, 0);
        assert_eq!(first.len(), 4);
        // Four modules, the most asked about first.
        assert_eq!(first[0], prompts("packages", &leap)[0]);
        assert_eq!(first[1], prompts("media", &leap)[0]);
        assert_ne!(greeting_prompts("welcome", &leap, 1), first);
        // Every request comes round.
        let seen: std::collections::HashSet<_> = (0..100).flat_map(|r| greeting_prompts("welcome", &leap, r)).collect();
        assert!(seen.contains("Play all video formats"));
        assert_eq!(greeting_prompts("firewall", &leap, 7), prompts("firewall", &leap)[..4]);
    }

    #[test]
    fn plain_help_is_for_people() {
        for t in ["help", " Help ", "help?", "?"] {
            assert!(asks_for_help(t), "{t:?}");
        }
        for t in ["", "/help", "help me install vlc", "helpdesk"] {
            assert!(!asks_for_help(t), "{t:?}");
        }
        let leap = Distro { id: "opensuse-leap".into(), ..Default::default() };
        let text = help_text(&leap);
        assert!(text.contains("forums.opensuse.org") && text.contains("Install VLC"));
        // No commands to learn.
        assert!(!text.contains(" /") && !text.contains("zypper"), "{text}");
    }

    #[test]
    fn codecs_are_a_starting_point() {
        let leap = Distro { id: "opensuse-leap".into(), ..Default::default() };
        assert!(matches!(start_items(&leap)[0].start, Start::Action("media.packman_codecs")));
        let immutable = Distro { transactional: true, ..leap };
        assert!(matches!(start_items(&immutable)[0].start, Start::Module("media")));
        assert!(help().url.starts_with("https://forums.opensuse.org"));
    }

    #[test]
    fn starting_points_open_their_module() {
        let reg = yaist_modules::registry();
        let leap = Distro { id: "opensuse-leap".into(), ..Default::default() };
        let tw = Distro { id: "opensuse-tumbleweed".into(), rolling: true, transactional: true, ..Default::default() };
        for item in start_items(&leap).into_iter().chain(start_items(&tw)) {
            assert!(reg.modules.iter().any(|m| m.id == item.start.module()), "{}", item.title);
            if let Start::Action(id) = item.start {
                assert!(reg.get(id).is_some(), "{id}");
            }
        }
        assert_eq!(Start::Action("packages.search").module(), "packages");
        assert!(start_items(&leap).iter().any(|i| matches!(i.start, Start::Action("repos.mirrors"))));
        assert!(start_items(&tw).iter().all(|i| !matches!(i.start, Start::Action("repos.mirrors"))));
        // The updates banner offers updates; no card repeats it.
        assert!(start_items(&leap).iter().all(|i| !matches!(i.start, Start::Action("packages.update_system"))));
        assert_eq!(start_items(&leap).len(), 6);
    }

    #[test]
    fn every_module_has_its_own_prompts() {
        let leap = Distro { id: "opensuse-leap".into(), ..Default::default() };
        let tw = Distro { id: "opensuse-tumbleweed".into(), rolling: true, ..Default::default() };
        for m in yaist_modules::registry().modules.iter().filter(|m| m.id != "welcome") {
            for d in [&leap, &tw] {
                let p = prompts(m.id, d);
                assert!(!p.is_empty() && p != suggestions(d), "{} on {}", m.id, d.id);
            }
        }
    }
}
