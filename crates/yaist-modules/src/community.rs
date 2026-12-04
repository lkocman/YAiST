//! Get involved: the openSUSE community, laid out as a path from user to
//! contributor: five-minute steps first (Kudos, the bar, chat), then an
//! account and membership, the closer project (#factory, the mailing
//! lists, the weekly meetings), building something (a first image, a first
//! package, a packager box), getting openSUSE, and the reference links.
//! The next public events and the weekly meetings come from
//! calendar.opensuse.org. The links are a fixed, vetted list; Visit only
//! ever launches one of them.

use std::time::Duration;

use anyhow::{anyhow, Result};
use yaist_core::{ActionSpec, Distro, ModuleSpec, Output, Param, Registry, Risk, Table};

#[derive(Clone, Copy, Debug)]
pub struct Link {
    pub group: &'static str,
    /// A Lucide icon name (assets/icons/lucide/<icon>.svg), or
    /// `brand:<name>` for a service's own mark (assets/brand).
    pub icon: &'static str,
    pub title: &'static str,
    pub text: &'static str,
    /// A web address, or `yaist:<action id>` for one of YAiST's actions.
    pub url: &'static str,
}

impl Link {
    /// The YAiST action this card runs, if it isn't a web page.
    pub fn action(&self) -> Option<&'static str> {
        self.url.strip_prefix("yaist:")
    }
}

/// The page's sections, in order, each with a line saying what it is for.
pub const GROUPS: &[(&str, &str)] = &[
    ("Start in five minutes", "openSUSE is made by people like you. Each of these takes a few minutes."),
    ("Your openSUSE account", "One account for the forums, the wiki, chat, Kudos and the Build Service."),
    ("Closer to the project", "Where openSUSE is decided and built, day to day: read along, then join in."),
    ("Build something", "Your own image or package, built by openSUSE's Build Service."),
    ("Get openSUSE", "The distributions, for this computer or the next one."),
    ("Follow openSUSE", "News and people, where you already are."),
    ("Help and reference", "Documentation, release notes, the wiki and bug reports."),
];

pub const LINKS: &[Link] = &[
    // Start in five minutes.
    Link {
        group: "Start in five minutes",
        icon: "award",
        title: "Kudos",
        text: "Thank someone for their work on openSUSE, or for helping you: recognition for individuals",
        url: "https://kudos.opensuse.org/",
    },
    Link {
        group: "Start in five minutes",
        icon: "beer",
        title: "Virtual bar",
        text: "Drop in any time and talk to whoever just connected: the 24×7 openSUSE bar on Jitsi",
        url: "https://bar.opensuse.org/",
    },
    Link {
        group: "Start in five minutes",
        icon: "send",
        title: "Bar on Telegram",
        text: "Say you're heading to the bar, so others join you",
        url: "https://t.me/opensuse_bar_group",
    },
    Link {
        group: "Start in five minutes",
        icon: "brand:matrix",
        title: "Chat",
        text: "Say hi in the openSUSE chat (Matrix), with your openSUSE account",
        url: "https://chat.opensuse.org/#/room/#chat:opensuse.org",
    },
    Link {
        group: "Start in five minutes",
        icon: "messages-square",
        title: "Forums",
        text: "Answer a question about something you know, or ask your own",
        url: "https://forums.opensuse.org/",
    },
    // Your openSUSE account.
    Link {
        group: "Your openSUSE account",
        icon: "user-plus",
        title: "Create an account",
        text: "Your openSUSE account: the first step for everything here",
        url: "https://idp-portal.suse.com/univention/self-service/#page=createaccount",
    },
    Link {
        group: "Your openSUSE account",
        icon: "brand:member",
        title: "Become a member",
        text: "Contributed? Members vote in openSUSE's elections and can stand in them",
        url: "https://en.opensuse.org/openSUSE:Members",
    },
    // Closer to the project.
    Link {
        group: "Closer to the project",
        icon: "brand:matrix",
        title: "#factory",
        text: "Tumbleweed and Factory, day to day (Libera's #opensuse-factory, on Matrix)",
        url: "https://matrix.to/#/#factory:opensuse.org",
    },
    Link {
        group: "Closer to the project",
        icon: "mail",
        title: "factory@ list",
        text: "The development mailing list: subscribe, and read along",
        url: "https://lists.opensuse.org/archives/list/factory@lists.opensuse.org/",
    },
    Link {
        group: "Closer to the project",
        icon: "mail",
        title: "project@ list",
        text: "The project's mailing list: decisions, elections, the board",
        url: "https://lists.opensuse.org/archives/list/project@lists.opensuse.org/",
    },
    // Update the next conference when events.opensuse.org announces it.
    Link {
        group: "Closer to the project",
        icon: "users",
        title: "Meet the community in person",
        text: "The annual openSUSE conferences; the next openSUSE Conference is in Prague, June 2027",
        url: "https://events.opensuse.org/",
    },
    Link {
        group: "Closer to the project",
        icon: "calendar",
        title: "Calendar",
        text: "Weekly meetings (India's too), events and conferences",
        url: "https://calendar.opensuse.org/",
    },
    // Build something.
    Link {
        group: "Build something",
        icon: "box",
        title: "Packager box",
        text: "Start here: a Tumbleweed box with osc, git-obs and openSUSE-release-tools",
        url: "yaist:containers.packager_box",
    },
    Link {
        group: "Build something",
        icon: "layers",
        title: "Your first image",
        text: "Branch the Tumbleweed minimal template into your home project",
        url: "yaist:containers.first_image",
    },
    Link {
        group: "Build something",
        icon: "brand:obs",
        title: "Build a custom openSUSE image",
        text: "Fork one of openSUSE's image templates in the Build Service, in the browser",
        url: "https://build.opensuse.org/image_templates",
    },
    Link {
        group: "Build something",
        icon: "brand:matrix",
        title: "#packaging",
        text: "Ask packagers when you're stuck",
        url: "https://matrix.to/#/#packaging:opensuse.org",
    },
    Link {
        group: "Build something",
        icon: "circle-check",
        title: "openQA",
        text: "Automated testing of every openSUSE release",
        url: "https://openqa.opensuse.org/",
    },
    // Get openSUSE.
    Link {
        group: "Get openSUSE",
        icon: "download",
        title: "get.opensuse.org",
        text: "The latest images of every openSUSE distribution",
        url: "https://get.opensuse.org/",
    },
    Link {
        group: "Get openSUSE",
        icon: "search",
        title: "Software",
        text: "Find packages, including community builds",
        url: "https://software.opensuse.org/",
    },
    Link {
        group: "Get openSUSE",
        icon: "git-compare",
        title: "osdiff",
        text: "Software versions across openSUSE distributions",
        url: "https://opensuse.github.io/osdiff/",
    },
    Link { group: "Get openSUSE", icon: "newspaper", title: "News", text: "Project news and announcements", url: "https://news.opensuse.org/" },
    // Follow openSUSE: the project's accounts, as opensuse.org links them.
    Link { group: "Follow openSUSE", icon: "at-sign", title: "Bluesky", text: "openSUSE on Bluesky", url: "https://bsky.app/profile/opensuse.org" },
    Link {
        group: "Follow openSUSE",
        icon: "megaphone",
        title: "Mastodon",
        text: "@opensuse on fosstodon.org",
        url: "https://fosstodon.org/@opensuse",
    },
    Link {
        group: "Follow openSUSE",
        icon: "messages-square",
        title: "Reddit",
        text: "r/openSUSE: questions, news and screenshots",
        url: "https://reddit.com/r/openSUSE",
    },
    Link {
        group: "Follow openSUSE",
        icon: "video",
        title: "YouTube",
        text: "Talks from the conferences, and more",
        url: "https://www.youtube.com/user/opensusetv",
    },
    Link {
        group: "Follow openSUSE",
        icon: "send",
        title: "Telegram",
        text: "The news channel; openSUSE users chat at t.me/opensuseusers",
        url: "https://t.me/opensusenews",
    },
    Link {
        group: "Follow openSUSE",
        icon: "rss",
        title: "X and Facebook",
        text: "@opensuse on X, and en.openSUSE on Facebook",
        url: "https://x.com/opensuse",
    },
    // Help and reference.
    Link {
        group: "Help and reference",
        icon: "book-open",
        title: "Documentation",
        text: "Start-up guide, reference and how-tos",
        url: "https://doc.opensuse.org/",
    },
    Link {
        group: "Help and reference",
        icon: "file-text",
        title: "Release notes",
        text: "What is new and what to watch out for",
        url: "https://doc.opensuse.org/release-notes/",
    },
    Link {
        group: "Help and reference",
        icon: "library",
        title: "Wiki",
        text: "Community knowledge and support database",
        url: "https://en.opensuse.org/Portal",
    },
    Link {
        group: "Help and reference",
        icon: "bug",
        title: "Report a bug",
        text: "Bugzilla, where problems get fixed",
        url: "https://bugzilla.opensuse.org/",
    },
];

/// Shown on the welcome screen.
pub const FEATURED: &[&str] = &["Kudos", "Virtual bar", "Chat", "Become a member"];

pub fn link(title: &str) -> Option<&'static Link> {
    LINKS.iter().find(|l| l.title == title)
}

fn known_link(s: &str) -> Result<(), String> {
    if LINKS.iter().any(|l| l.url == s && l.action().is_none()) {
        Ok(())
    } else {
        Err("not one of the community links".into())
    }
}

/// Suggestions from how this computer is used, read locally: (icon, title,
/// text, url). Tumbleweed or Slowroll: test snapshots; Leap: the next
/// Leap; OBS home repositories: package something; a desktop in another
/// language: translate. Everyone: help YAiST.
pub fn for_you(d: &Distro, repos: &str, lang: &str) -> Vec<(&'static str, &'static str, String, &'static str)> {
    let mut out = Vec::new();
    if d.rolling {
        out.push((
            "circle-check",
            "Test Tumbleweed snapshots",
            "You run a rolling openSUSE: report what a snapshot broke, and see what openQA caught".to_owned(),
            "https://openqa.opensuse.org/group_overview/1",
        ));
    } else if d.id == "opensuse-leap" {
        out.push((
            "sparkles",
            "Try the next Leap early",
            "You run Leap: betas of the next one need testers like you".to_owned(),
            "https://get.opensuse.org/leap/",
        ));
    }
    if repos.lines().any(|l| l.contains("/home:/") || l.contains("home:")) {
        out.push((
            "layers",
            "Build a custom openSUSE image",
            "You already use the Build Service: start from an image template and make openSUSE your own".to_owned(),
            "https://build.opensuse.org/image_templates",
        ));
    }
    let code = lang.split(['_', '.', '@']).next().unwrap_or("");
    if !code.is_empty() && code != "en" && code != "C" && code != "POSIX" {
        let name = match code {
            "cs" => "Czech",
            "de" => "German",
            "es" => "Spanish",
            "fr" => "French",
            "it" => "Italian",
            "ja" => "Japanese",
            "ko" => "Korean",
            "nl" => "Dutch",
            "pl" => "Polish",
            "pt" => "Portuguese",
            "ru" => "Russian",
            "sk" => "Slovak",
            "uk" => "Ukrainian",
            "zh" => "Chinese",
            "id" => "Indonesian",
            "hi" => "Hindi",
            "tr" => "Turkish",
            "sv" => "Swedish",
            "hu" => "Hungarian",
            other => other,
        };
        out.push((
            "users",
            "Translate openSUSE",
            format!("Your desktop speaks {name}: help translate openSUSE into it"),
            "https://l10n.opensuse.org/",
        ));
    }
    out.push((
        "sparkles",
        "Help YAiST",
        "Test the openSUSE YAiST image, add an answer to its knowledge base, or send code".to_owned(),
        "https://github.com/lkocman/YAiST",
    ));
    out
}

/// [`for_you`] for this computer: its distribution, its repositories
/// (/etc/zypp/repos.d) and its language.
pub fn for_this_system() -> Vec<(&'static str, &'static str, String, &'static str)> {
    let repos: String = std::fs::read_dir("/etc/zypp/repos.d")
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok())
        .filter_map(|e| std::fs::read_to_string(e.path()).ok())
        .collect::<Vec<_>>()
        .join("\n");
    let lang = std::env::var("LANG").unwrap_or_default();
    for_you(&Distro::detect(), &repos, &lang)
}

/// A calendar day as a tile shows it: (day, short month, weekday).
pub fn day_tile(day: i64) -> (String, &'static str, &'static str) {
    const SHORT: [&str; 12] = ["JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC"];
    let (_, m, d) = yaist_core::date::civil_from_days(day);
    (d.to_string(), SHORT[(m - 1) as usize], weekday(day))
}

/// One event of the calendar.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub title: String,
    pub url: String,
    /// Days since 1970-01-01, and until when (multi-day events).
    pub day: i64,
    pub until: Option<i64>,
    /// Start time and its zone as the calendar gives them ("18:00
    /// Asia/Kolkata"), empty for whole-day events.
    pub time: String,
    /// Weekly (every `n` weeks) for regular meetings.
    pub weekly: Option<i64>,
    /// Where to join online: the event's Jitsi room (meet.opensuse.org),
    /// or another video link it names.
    pub join: Option<String>,
}

/// The first video-meeting link in an event: openSUSE's Jitsi first.
fn join_link(block: &str) -> Option<String> {
    let find = |prefix: &str| {
        let at = block.find(prefix)?;
        let link: String = block[at..].chars().take_while(|c| !c.is_whitespace() && !matches!(c, '\\' | ',' | ';' | '"' | '<' | '>' | ')')).collect();
        Some(link.trim_end_matches(['.', '/']).to_owned())
    };
    find("https://meet.opensuse.org/").or_else(|| find("https://meet."))
}

const CALENDAR_ICS: &str = "https://calendar.opensuse.org/main.ics";

/// The calendar's events: one-off ones, multi-day ones (daily until a
/// date) and weekly meetings; other repeats (monthly, yearly) are left out.
pub fn parse_calendar(ics: &str) -> Vec<Event> {
    let unfolded = ics.replace("\r\n ", "").replace("\n ", "").replace('\r', "");
    let mut out = Vec::new();
    for block in unfolded.split("BEGIN:VEVENT").skip(1) {
        let block = block.split("END:VEVENT").next().unwrap_or("");
        let field = |key: &str| {
            block.lines().find_map(|l| {
                let (name, value) = l.split_once(':')?;
                (name == key || name.starts_with(&format!("{key};"))).then(|| (name.to_owned(), value.trim().to_owned()))
            })
        };
        let (Some((start_name, start)), Some((_, title))) = (field("DTSTART"), field("SUMMARY")) else { continue };
        let Some(day) = ics_day(&start) else { continue };
        let url = field("URL").map(|(_, u)| u.replacen("http://", "https://", 1)).unwrap_or_else(|| "https://calendar.opensuse.org/".into());
        let time = match (start.split_once('T'), start_name.split_once("TZID=")) {
            (Some((_, t)), Some((_, zone))) if t.len() >= 4 => format!("{}:{} {zone}", &t[..2], &t[2..4]),
            (Some((_, t)), None) if t.len() >= 4 => format!("{}:{} UTC", &t[..2], &t[2..4]),
            _ => String::new(),
        };
        let rule = field("RRULE").map(|(_, r)| r).unwrap_or_default();
        let part = |k: &str| rule.split(';').find_map(|p| p.strip_prefix(&format!("{k}=")).map(str::to_owned));
        let until = part("UNTIL").and_then(|u| ics_day(&u));
        let title = title.replace("\\,", ",").replace("\\;", ";").split_whitespace().collect::<Vec<_>>().join(" ");
        match part("FREQ").as_deref() {
            None => out.push(Event { title, url, day, until: None, time, weekly: None, join: join_link(block) }),
            Some("DAILY") => out.push(Event { title, url, day, until, time, weekly: None, join: join_link(block) }),
            Some("WEEKLY") => {
                let every = part("INTERVAL").and_then(|i| i.parse().ok()).unwrap_or(1);
                out.push(Event { title, url, day, until, time, weekly: Some(every), join: join_link(block) });
            }
            _ => {}
        }
    }
    out
}

fn ics_day(s: &str) -> Option<i64> {
    let d = s.get(..8)?;
    Some(yaist_core::date::days_from_civil(d[..4].parse().ok()?, d[4..6].parse().ok()?, d[6..8].parse().ok()?))
}

/// The next day a weekly meeting meets, from `today` on.
pub fn next_meeting(e: &Event, today: i64) -> Option<i64> {
    let every = e.weekly? * 7;
    if e.until.is_some_and(|u| u < today) {
        return None;
    }
    if e.day >= today {
        return Some(e.day);
    }
    let behind = (today - e.day) % every;
    Some(if behind == 0 { today } else { today + every - behind })
}

/// Who a weekly meeting suits, for the ones the community set up that way.
pub fn meeting_note(title: &str) -> Option<&'static str> {
    match title {
        "Tuesday weekly meeting" => Some("open to everyone; Asia-friendly: Indonesia after dinner, for example"),
        "Thursday weekly meeting" => Some("open to everyone; for the Americas: Europe's evening, the US early afternoon"),
        "Weekly meeting India" => Some("open to everyone; Saturdays in India"),
        _ => None,
    }
}

const WEEKDAYS: [&str; 7] = ["Thursday", "Friday", "Saturday", "Sunday", "Monday", "Tuesday", "Wednesday"];

fn weekday(day: i64) -> &'static str {
    WEEKDAYS[day.rem_euclid(7) as usize]
}

/// A day in words: 5 December 2026.
fn day_words(day: i64) -> String {
    let (y, m, d) = yaist_core::date::civil_from_days(day);
    const MONTHS: [&str; 12] =
        ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    format!("{d} {} {y}", MONTHS[(m - 1) as usize])
}

/// What's coming up: the next public events (one-off or multi-day, still
/// on or ahead), then the weekly meetings by their next date.
pub fn coming_up(events: &[Event], today: i64, public: usize) -> Table {
    let mut t = Table::new(&[("when", "When"), ("event", "Event"), ("kind", "Kind"), ("link", "Link"), ("join", "Join"), ("_day", "")])
        .essential(&["when", "event"]);
    let mut ahead: Vec<&Event> = events.iter().filter(|e| e.weekly.is_none() && e.until.unwrap_or(e.day) >= today).collect();
    ahead.sort_by_key(|e| e.day);
    for e in ahead.into_iter().take(public) {
        let when = match e.until.filter(|u| *u > e.day) {
            Some(u) => format!("{} – {}", day_words(e.day.max(today)), day_words(u)),
            None => day_words(e.day),
        };
        t.push(vec![when, e.title.clone(), "event".into(), e.url.clone(), e.join.clone().unwrap_or_default(), e.day.max(today).to_string()]);
    }
    // The community's own weekly meetings, open to everyone, first; the
    // teams' meetings after them.
    let mut meetings: Vec<(i64, &Event)> = events.iter().filter_map(|e| Some((next_meeting(e, today)?, e))).collect();
    meetings.sort_by_key(|(d, e)| (meeting_note(&e.title).is_none(), *d));
    for (next, e) in meetings {
        let often = if e.weekly == Some(2) { "every other week" } else { "weekly" };
        let every = match meeting_note(&e.title) {
            Some(note) => format!("meeting, {often}; {note}"),
            None => format!("team meeting, {often}"),
        };
        let at = if e.time.is_empty() { String::new() } else { format!(", {}", e.time) };
        t.push(vec![
            format!("{}s{at}; next {}", weekday(next), day_words(next)),
            e.title.clone(),
            every,
            e.url.clone(),
            e.join.clone().unwrap_or_default(),
            next.to_string(),
        ]);
    }
    t
}

async fn events() -> Result<Output> {
    let client = reqwest::Client::builder().timeout(Duration::from_secs(15)).build()?;
    let ics = client
        .get(CALENDAR_ICS)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| anyhow!("couldn't read calendar.opensuse.org ({e}); the calendar is at https://calendar.opensuse.org/"))?
        .text()
        .await?;
    let t = coming_up(&parse_calendar(&ics), yaist_core::date::today(), 3);
    if t.rows.is_empty() {
        return Ok(Output::Text("Nothing on calendar.opensuse.org right now: see https://calendar.opensuse.org/".into()));
    }
    Ok(Output::Table(t))
}

const EVENTS: ActionSpec = ActionSpec {
    id: "community.events",
    title: "Coming up",
    description: "The next public openSUSE events (release parties, conferences, booths) and the weekly community meetings with their next date, from calendar.opensuse.org.",
    risk: Risk::Read,
    params: &[],
};

const LIST: ActionSpec = ActionSpec {
    id: "community.links",
    title: "Get involved",
    description: "How to get involved in openSUSE, from five-minute steps to contributing: Kudos to thank people, the 24x7 virtual bar (bar.opensuse.org, and its Telegram group), the chat (Matrix), forums; creating an openSUSE account and becoming a member (members vote in elections and can stand in them); #factory, the factory@ and project@ mailing lists, the weekly meetings, and the annual conferences on events.opensuse.org (the next openSUSE Conference: Prague, June 2027); building a first image or package in the Open Build Service, and a packager box; get.opensuse.org; documentation, release notes, wiki and bug reports.",
    risk: Risk::Read,
    params: &[],
};

const OPEN: ActionSpec = ActionSpec {
    id: "community.visit",
    title: "Visit",
    description: "Open one of the community links in the web browser.",
    risk: Risk::Read,
    params: &[Param::text("link", "The link's URL, as listed").check(known_link)],
};

pub fn register(reg: &mut Registry) {
    reg.module(ModuleSpec {
        id: "community",
        title: "Get involved",
        tagline: "Join the people who make openSUSE",
        overview: EVENTS.id,
        row_actions: &[OPEN.id],
        overview_needs_admin: false,
    });
    reg.action(EVENTS, |_, _| async move { events().await });
    reg.action(LIST, |_, _| async move { Ok(list()) });
    reg.action(OPEN, |ctx, args| async move {
        ctx.open_in_browser(args.str("link")).await?;
        Ok(Output::Done(format!("Opened {}", args.str("link"))))
    });
    reg.shell(EVENTS.id, |_, _| vec!["xdg-open https://calendar.opensuse.org/".into()]);
    reg.shell(LIST.id, |_, _| vec!["xdg-open https://en.opensuse.org/Portal".into()]);
    reg.shell(OPEN.id, |a, _| vec![format!("xdg-open {}", a.str("link"))]);
}

fn list() -> Output {
    let mut t = Table::new(&[("group", "Section"), ("title", "Place"), ("link", "Link"), ("description", "What for")]);
    for l in LINKS.iter().filter(|l| l.action().is_none()) {
        t.push(vec![l.group.into(), l.title.into(), l.url.into(), l.text.into()]);
    }
    Output::Table(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ICS: &str = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20261205\r\nSUMMARY:openSUSE Leap 16.1 Release Party in Bandung\r\nURL:http://calendar.opensuse.org/teams/marketing/events/party\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nDTSTART;TZID=Europe/Berlin:20260625T100000\r\nRRULE:FREQ=DAILY;UNTIL=20260627T150000Z\r\nSUMMARY:openSUSE Conference 2026\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nDTSTART;TZID=Asia/Kolkata:20261024T180000\r\nRRULE:FREQ=WEEKLY;BYDAY=SA\r\nSUMMARY:Weekly meeting India\r\nDESCRIPTION:https://meet.opensuse.org/meeting-india\r\nURL:http://calendar.opensuse.org/teams/marketing/events/india\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nDTSTART;TZID=Europe/Prague:20240122T143000\r\nRRULE:FREQ=WEEKLY;INTERVAL=2;BYDAY=MO\r\nSUMMARY:Board Mee\r\n ting\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nDTSTART:20240104T200000\r\nRRULE:FREQ=MONTHLY;BYDAY=1TH\r\nSUMMARY:Heroes Meeting\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";

    #[test]
    fn reads_the_calendar() {
        let events = parse_calendar(ICS);
        assert_eq!(events.len(), 4, "the monthly one is left out");
        assert_eq!(events[0].url, "https://calendar.opensuse.org/teams/marketing/events/party");
        assert_eq!(events[2].time, "18:00 Asia/Kolkata");
        assert_eq!(events[2].join.as_deref(), Some("https://meet.opensuse.org/meeting-india"));
        assert_eq!(events[0].join, None);
        assert_eq!(events[3].title, "Board Meeting", "folded lines are joined");
        assert_eq!(events[3].weekly, Some(2));

        let today = yaist_core::date::days_from_civil(2026, 12, 4); // a Friday
        assert_eq!(weekday(today), "Friday");
        let india = next_meeting(&events[2], today).unwrap();
        assert_eq!((weekday(india), india - today), ("Saturday", 1));
        let board = next_meeting(&events[3], today).unwrap();
        assert_eq!(weekday(board), "Monday");

        let t = coming_up(&events, today, 3);
        assert_eq!(t.rows[0][1], "openSUSE Leap 16.1 Release Party in Bandung", "the past conference isn't listed");
        assert_eq!(t.rows[0][0], "5 December 2026");
        assert!(t.rows[1][0].starts_with("Saturdays, 18:00 Asia/Kolkata; next 5 December 2026"), "{}", t.rows[1][0]);
        assert!(t.rows.iter().any(|r| r[2] == "team meeting, every other week"));
        assert_eq!(t.rows[1][2], "meeting, weekly; open to everyone; Saturdays in India", "the community's meetings come first");
    }

    #[test]
    fn suggestions_fit_the_system() {
        let leap = Distro::from_os_release("ID=opensuse-leap\nVERSION_ID=16.1\n", false);
        let tw = Distro::from_os_release("ID=opensuse-tumbleweed\n", false);
        fn titles(v: Vec<(&'static str, &'static str, String, &'static str)>) -> Vec<&'static str> {
            v.into_iter().map(|s| s.1).collect()
        }
        assert_eq!(titles(for_you(&leap, "", "en_US.UTF-8")), ["Try the next Leap early", "Help YAiST"]);
        let t = titles(for_you(&tw, "baseurl=https://download.opensuse.org/repositories/home:/someone/\n", "cs_CZ.UTF-8"));
        assert_eq!(t, ["Test Tumbleweed snapshots", "Build a custom openSUSE image", "Translate openSUSE", "Help YAiST"]);
    }

    #[test]
    fn cards_are_well_formed() {
        for l in LINKS {
            assert!(GROUPS.iter().any(|(g, _)| *g == l.group), "{}: unknown section", l.title);
            assert!(l.url.starts_with("https://") || l.action().is_some(), "{}", l.title);
            assert!(!l.icon.is_empty());
            if let Some(brand) = l.icon.strip_prefix("brand:") {
                assert!(["kudos", "matrix", "member", "obs"].contains(&brand), "{brand}");
            }
        }
        for f in FEATURED {
            assert!(link(f).is_some(), "{f}");
        }
    }
}
