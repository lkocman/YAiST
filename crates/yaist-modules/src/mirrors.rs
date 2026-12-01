//! Where the distribution's packages come from. One or the other:
//!
//! - openSUSE-repos (the default): the `openSUSE` and `NVIDIA` zypper
//!   services, whose repositories (`openSUSE:repo-oss`, `NVIDIA:repo-non-free`)
//!   come from cdn.opensuse.org (Fastly, worldwide) and NVIDIA. Updates of
//!   the packages keep the definitions current.
//! - The user's own repository files: YAiST writes them from openSUSE-repos'
//!   own templates (the same repositories, enabled as they are now), with
//!   a mirror of the user's choice, or cdn.opensuse.org where the country
//!   has none (India). Then it removes openSUSE-repos, whose next update
//!   would otherwise bring the services back next to the files.
//!
//! The openh264 repository stays on codecs.opensuse.org and always
//! enabled; NVIDIA's on download.nvidia.com. Mirrors carry neither.
//!
//! Finding a mirror reads the public report of download.opensuse.org's
//! MirrorCache (country, address, how current each tree is) and times a
//! small file from the candidates. The country is guessed from the time
//! zone, offline; nothing about the system is sent anywhere.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Result};
use serde_json::Value;
use yaist_core::shell_quote as sq;
use yaist_core::{validate, ActionSpec, Context, Distro, Output, Param, Registry, Risk, Table};

use crate::{packages, repos, zypper};

const REPORT: &str = "https://download.opensuse.org/rest/repmirror";
pub const CDN: &str = "https://cdn.opensuse.org";
const SERVICES: &str = "/usr/share/zypp/local/service";
/// The service repository that must always be there and enabled.
const OPENH264: &str = "repo-openh264";
const REPOS_D: &str = "/etc/zypp/repos.d";
/// The first line of the repository file YAiST hands to zypper.
const MARK: &str = "# Written by YAiST from openSUSE-repos' definitions (repos.use_mirror).";
/// At most this many mirrors are timed.
const TIMED: usize = 12;
/// A mirror counts as current from this score of the report on (100 is
/// perfect, 75 good; lower lags behind).
const CURRENT: i64 = 75;

pub const FIND: ActionSpec = ActionSpec {
    id: "repos.mirrors",
    title: "Find a fast mirror",
    description: "List openSUSE mirrors that carry this release and are current, in the user's country (guessed from the time zone unless given), with cdn.opensuse.org (worldwide CDN), timed from this computer, fastest first. Reads only. Using one means managing the repository files yourself (repos.use_mirror).",
    risk: Risk::Read,
    params: &[Param::text("country", "Country, e.g. Czech Republic or cz; empty: from the time zone").optional().check(validate::country).suggest(countries)],
};

pub const USE_MIRROR: ActionSpec = ActionSpec {
    id: "repos.use_mirror",
    title: "Use this mirror",
    description: "Manage the distribution's repositories yourself, from a mirror: write repository files like openSUSE-repos' (same repositories, enabled as now; openh264 always enabled) with the mirror's address, check that it answers, then remove openSUSE-repos (and its NVIDIA part), whose updates would bring its services back. Updates then come from that mirror; the definitions are then the user's to keep current. An upgrade to a newer Leap installs openSUSE-repos again (back to cdn.opensuse.org): choose the mirror again afterwards. Undo with repos.use_opensuse_repos.",
    risk: Risk::Dangerous,
    params: &[Param::text("mirror", "The mirror's address, e.g. https://ftp.linux.cz/pub/linux/opensuse").check(validate::mirror_url)],
};

pub const USE_OPENSUSE_REPOS: ActionSpec = ActionSpec {
    id: "repos.use_opensuse_repos",
    title: "Use openSUSE-repos",
    description: "Let openSUSE-repos manage the distribution's repositories again, from cdn.opensuse.org: install it (and its NVIDIA part where NVIDIA's repository is in use) and remove the repository files YAiST wrote instead. The recommended way: openSUSE's release engineering keeps its definitions current for every release, and upgrades between Leap releases rely on it. When the user wants to clean up or fix their repositories, offer this or a fast mirror (repos.mirrors).",
    risk: Risk::Change,
    params: &[],
};

pub fn register(reg: &mut Registry) {
    reg.action(USE_OPENSUSE_REPOS, |ctx, _| async move { use_opensuse_repos(&ctx).await });
    reg.action(FIND, |ctx, args| async move { find(&ctx, args.str("country")).await });
    reg.action(USE_MIRROR, |ctx, args| async move { use_mirror(&ctx, args.str("mirror")).await });
    reg.already_done(USE_MIRROR.id, |ctx, args| async move {
        let base = trim(args.str("mirror"));
        // openSUSE-repos is cdn.opensuse.org already.
        if base.ends_with("://cdn.opensuse.org") && services_installed(&ctx.distro) {
            return Some("openSUSE-repos already gets the packages from cdn.opensuse.org".to_owned());
        }
        let own = own_repos(&ctx).await.ok()?;
        let oss = own.iter().find(|r| r.alias == "repo-oss")?;
        (!services_installed(&ctx.distro) && oss.url.starts_with(&format!("{base}/"))).then(|| format!("the repositories already come from {base}"))
    });
    reg.already_done(USE_OPENSUSE_REPOS.id, |ctx, _| async move {
        services_installed(&ctx.distro).then(|| "openSUSE-repos already manages the repositories".to_owned())
    });

    reg.shell(FIND.id, |_, _| vec![format!("curl -s {REPORT}   # the mirrors and how current they are")]);
    reg.shell(USE_MIRROR.id, |_, d| {
        let mut cmds = vec![
            "# repository files like openSUSE-repos', with the mirror's address".to_owned(),
            format!("sudo zypper addrepo {}", sq("/tmp/yaist-mirror.repo")),
            "sudo zypper refresh repo-oss".into(),
        ];
        cmds.extend(packages::pkg_cmd("remove", &repos_packages(d).join(" "), d));
        cmds
    });
    reg.shell(USE_OPENSUSE_REPOS.id, |_, d| {
        let mut cmds = packages::pkg_cmd("install", &repos_packages(d)[..1].join(" "), d);
        cmds.push("sudo zypper removerepo repo-oss repo-non-oss repo-openh264 …   # the files YAiST wrote".into());
        cmds
    });
}

// ---- openSUSE-repos' templates -------------------------------------------------------------------

/// A repository as openSUSE-repos defines it, expanded.
#[derive(Clone, Debug, PartialEq)]
struct RepoDef {
    alias: String,
    name: String,
    url: String,
    gpgkey: String,
    enabled: bool,
    autorefresh: bool,
    /// Served from the distribution's tree (cdn.opensuse.org or a mirror),
    /// not from a host of its own (codecs.opensuse.org, NVIDIA).
    on_mirror: bool,
}

/// The repositories of a `repoindex.xml`, with `%{disturl}` replaced by
/// `base` where given. `${releasever}` and `$basearch` stay: zypp expands
/// them, so the files keep working after a release upgrade's version bump.
fn parse_repoindex(xml: &str, base: Option<&str>) -> Result<Vec<RepoDef>> {
    let doc = roxmltree::Document::parse(xml)?;
    let root = doc.root_element();
    let disturl = base.map(str::to_owned).unwrap_or_else(|| root.attribute("disturl").unwrap_or("").to_owned());
    let distsub = root.attribute("distsub").unwrap_or("");
    let distver = root.attribute("distver").unwrap_or("${releasever}");
    let expand = |s: &str, alias: &str| {
        s.replace("%{disturl}", &disturl).replace("%{distsub}", distsub).replace("%{distver}", distver).replace("%{alias}", alias)
    };
    Ok(root
        .children()
        .filter(|n| n.has_tag_name("repo"))
        .map(|r| {
            let alias = r.attribute("alias").unwrap_or("").to_owned();
            let url = r.attribute("url").unwrap_or("");
            RepoDef {
                name: expand(r.attribute("name").unwrap_or("%{alias}"), &alias),
                url: expand(url, &alias),
                gpgkey: expand(r.attribute("gpgkey").unwrap_or(""), &alias),
                enabled: r.attribute("enabled") == Some("true"),
                autorefresh: r.attribute("autorefresh") != Some("false"),
                on_mirror: url.contains("%{disturl}"),
                alias,
            }
        })
        .filter(|r| !r.alias.is_empty() && !r.url.is_empty())
        .collect())
}

/// openSUSE-repos' templates on this system: (service, repositories),
/// `openSUSE` with `base` as its address. None when it isn't installed.
fn templates(base: &str) -> Option<Vec<(&'static str, Vec<RepoDef>)>> {
    let read = |service: &str| std::fs::read_to_string(format!("{SERVICES}/{service}/repo/repoindex.xml")).ok();
    let main = parse_repoindex(&read("openSUSE")?, Some(base)).ok()?;
    let mut out = vec![("openSUSE", main)];
    if let Some(nv) = read("NVIDIA").and_then(|x| parse_repoindex(&x, None).ok()) {
        out.push(("NVIDIA", nv));
    }
    Some(out)
}

/// The openSUSE-repos packages for this flavour: the main one first.
fn repos_packages(d: &Distro) -> Vec<String> {
    let flavour = if d.id.contains("slowroll") || d.pretty.contains("Slowroll") {
        "Slowroll"
    } else if d.rolling {
        "Tumbleweed"
    } else {
        "Leap"
    };
    vec![format!("openSUSE-repos-{flavour}"), format!("openSUSE-repos-{flavour}-NVIDIA")]
}

fn services_installed(_d: &Distro) -> bool {
    std::path::Path::new(&format!("{SERVICES}/openSUSE/repo/repoindex.xml")).exists()
}

/// The `.repo` file for `defs`.
fn repo_file(defs: &[RepoDef]) -> String {
    let mut s = format!("{MARK}\n");
    for r in defs {
        s.push_str(&format!(
            "\n[{}]\nname={}\nenabled={}\nautorefresh={}\nbaseurl={}\ntype=rpm-md\ngpgcheck=1\n",
            r.alias,
            r.name,
            u8::from(r.enabled),
            u8::from(r.autorefresh),
            r.url
        ));
        if !r.gpgkey.is_empty() {
            s.push_str(&format!("gpgkey={}\n", r.gpgkey));
        }
    }
    s
}

/// A URL with `$basearch`/`${releasever}` filled in, to fetch it.
fn concrete(url: &str, d: &Distro) -> String {
    url.replace("${releasever}", &d.version)
        .replace("$releasever", &d.version)
        .replace("${basearch}", std::env::consts::ARCH)
        .replace("$basearch", std::env::consts::ARCH)
}

fn trim(base: &str) -> String {
    base.trim().trim_end_matches('/').to_owned()
}

/// Where a distribution URL's own path starts after the mirror's base.
const TREES: &[&str] = &["/distribution/", "/debug/", "/source/", "/tumbleweed/", "/slowroll/", "/update/", "/ports/"];

fn split_base(url: &str) -> Option<(&str, &str)> {
    TREES.iter().filter_map(|t| url.find(t)).min().map(|i| url.split_at(i))
}

/// The repositories YAiST wrote: the plain aliases openSUSE-repos uses
/// with its `openSUSE:`/`NVIDIA:` prefixes.
async fn own_repos(ctx: &Context) -> Result<Vec<repos::RpmRepo>> {
    Ok(repos::rpm_repos(ctx).await?.into_iter().filter(|r| r.alias.starts_with("repo-") && !r.alias.contains(':')).collect())
}

// ---- switching -------------------------------------------------------------------------------

/// What to write for `base`: openSUSE-repos' templates when installed,
/// otherwise the files YAiST wrote before, moved to `base`. Enabled as now;
/// openh264 always.
async fn definitions(ctx: &Context, base: &str) -> Result<Vec<RepoDef>> {
    let current: HashMap<String, bool> = repos::rpm_repos(ctx).await?.into_iter().map(|r| (r.alias, r.enabled)).collect();
    if let Some(sets) = templates(base) {
        let mut defs = Vec::new();
        for (service, set) in sets {
            for mut r in set {
                if let Some(&on) = current.get(&format!("{service}:{}", r.alias)).or_else(|| current.get(&r.alias)) {
                    r.enabled = on;
                }
                if r.alias == OPENH264 {
                    r.enabled = true;
                }
                defs.push(r);
            }
        }
        return Ok(defs);
    }
    let own = own_repos(ctx).await?;
    if own.is_empty() {
        bail!(
            "there is nothing to start from: openSUSE-repos isn't installed and there are no repository files from YAiST. Install {} first",
            repos_packages(&ctx.distro)[0]
        );
    }
    Ok(own
        .into_iter()
        .map(|r| {
            let (url, on_mirror) = match split_base(&r.url) {
                Some((_, path)) if !r.url.contains("codecs.opensuse.org") => (format!("{base}{path}"), true),
                _ => (r.url.clone(), false),
            };
            let enabled = r.enabled || r.alias == OPENH264;
            RepoDef { gpgkey: format!("{url}/repodata/repomd.xml.key"), name: r.name, alias: r.alias, url, enabled, autorefresh: true, on_mirror }
        })
        .collect())
}

async fn use_mirror(ctx: &Context, mirror: &str) -> Result<Output> {
    let base = trim(mirror);
    let defs = definitions(ctx, &base).await?;
    // Before changing anything: the mirror has this release.
    let probe = defs.iter().find(|r| r.alias == "repo-oss" && r.on_mirror).ok_or_else(|| anyhow!("no repo-oss in openSUSE-repos' definitions"))?;
    let probe_url = format!("{}/repodata/repomd.xml", concrete(&probe.url, &ctx.distro));
    if let Err(e) = fetch_time(&http()?, &probe_url).await {
        bail!("{base} doesn't serve this release ({probe_url}: {e:#}); nothing was changed");
    }

    let with_services = services_installed(&ctx.distro);
    // Moving between mirrors: the old files go first (same aliases).
    let old = if with_services { Vec::new() } else { own_repos(ctx).await? };
    let file = std::env::temp_dir().join(format!("yaist-mirror-{}.repo", std::process::id()));
    std::fs::write(&file, repo_file(&defs))?;
    let file_arg = file.to_string_lossy().into_owned();
    for r in &old {
        zypper::change(ctx, &["removerepo", "--", &r.alias]).await?;
    }
    let added = zypper::change(ctx, &["addrepo", "--", &file_arg]).await;
    let _ = std::fs::remove_file(&file);
    added?;
    let aliases: Vec<&str> = defs.iter().filter(|r| r.on_mirror && r.enabled).map(|r| r.alias.as_str()).collect();
    let mut refresh = vec!["refresh", "--repo"];
    refresh.extend(aliases.iter().flat_map(|a| ["--repo", a]).skip(1));
    if let Err(e) = zypper::change(ctx, &refresh).await {
        undo(ctx, &defs).await;
        bail!("the repositories from {base} could not be refreshed, so they were removed again: {e:#}");
    }
    if with_services {
        let pkgs = repos_packages(&ctx.distro);
        let names: Vec<&str> = pkgs.iter().map(String::as_str).collect();
        let installed = packages::rpm_installed(ctx, &names).await.unwrap_or_default();
        let remove: Vec<&str> = names.iter().zip(installed.iter().chain(std::iter::repeat(&false))).filter(|(_, &i)| i).map(|(p, _)| *p).collect();
        if !remove.is_empty() {
            if let Err(e) = packages::pkg_op(ctx, "remove", &remove).await {
                undo(ctx, &defs).await;
                bail!("openSUSE-repos was not removed, so its repositories stay and the new files were removed again: {e:#}");
            }
        }
    }
    let on = defs.iter().filter(|r| r.enabled).count();
    Ok(Output::Done(format!(
        "The repositories now come from {base} ({on} enabled, openh264 included); they are yours to manage. Back to openSUSE-repos: Use openSUSE-repos"
    )))
}

async fn undo(ctx: &Context, defs: &[RepoDef]) {
    for r in defs {
        let _ = zypper::change(ctx, &["removerepo", "--", &r.alias]).await;
    }
}

async fn use_opensuse_repos(ctx: &Context) -> Result<Output> {
    let own = own_repos(ctx).await?;
    let pkgs = repos_packages(&ctx.distro);
    let mut install = vec![pkgs[0].as_str()];
    if own.iter().any(|r| r.alias == "repo-non-free") {
        install.push(pkgs[1].as_str());
    }
    packages::pkg_op(ctx, "install", &install).await?;
    // Its install script moves some files aside (.rpmsave), not all.
    for r in own_repos(ctx).await? {
        zypper::change(ctx, &["removerepo", "--", &r.alias]).await?;
    }
    // What was enabled stays enabled (openh264 always is).
    let services: Vec<String> = repos::rpm_repos(ctx).await?.into_iter().map(|r| r.alias).collect();
    for r in own.iter().filter(|r| r.enabled) {
        for alias in ["openSUSE", "NVIDIA"].map(|s| format!("{s}:{}", r.alias)) {
            if services.contains(&alias) {
                zypper::change(ctx, &["modifyrepo", "--enable", "--", &alias]).await?;
            }
        }
    }
    // The files of the repositories YAiST managed, parked as .rpmsave by
    // that script: not the user's own, so not kept. (zypper writes the
    // files itself, so they carry no mark; the aliases tell.)
    let parked: Vec<String> = own
        .iter()
        .map(|r| format!("{REPOS_D}/{}.repo.rpmsave", r.alias))
        .filter(|p| !p[REPOS_D.len() + 1..].contains('/') && std::path::Path::new(p).exists())
        .collect();
    if !parked.is_empty() {
        let mut argv = vec!["/usr/bin/rm", "-f", "--"];
        argv.extend(parked.iter().map(String::as_str));
        ctx.run_privileged(&argv).await?;
    }
    Ok(Output::Done(format!("{} manages the repositories again, from cdn.opensuse.org", install.join(" and "))))
}

// ---- finding a mirror ------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
struct Mirror {
    host: String,
    country: String,
    region: String,
    url: String,
    sponsor: String,
    /// How current it is for this release (the report's score), when known.
    score: Option<i64>,
}

/// The report's score for this distribution's repositories: `c160reposcore`
/// for Leap 16.0, `twreposcore` for Tumbleweed; None when it has none.
fn score_key(d: &Distro) -> Option<String> {
    if d.id.contains("slowroll") || d.pretty.contains("Slowroll") {
        None
    } else if d.rolling {
        Some("twreposcore".into())
    } else {
        Some(format!("c{}reposcore", d.version.replace('.', "")))
    }
}

fn parse_report(v: &Value, key: Option<&str>) -> Vec<Mirror> {
    let s = |m: &Value, k: &str| m.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
    v["report"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|m| !s(m, "https_url").is_empty())
                .map(|m| Mirror {
                    host: s(m, "hostname"),
                    country: s(m, "country").to_lowercase(),
                    region: s(m, "region"),
                    url: trim(&s(m, "https_url")),
                    sponsor: s(m, "sponsor"),
                    score: key.and_then(|k| m.get(k)).and_then(Value::as_i64),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The mirrors to time for `country`: current ones there; none there, the
/// best few of `region` (cdn.opensuse.org is added by the caller).
fn candidates(all: &[Mirror], country: &str, region: Option<&str>, scored: bool) -> Vec<Mirror> {
    let current = |m: &&Mirror| !scored || m.score.is_some_and(|s| s >= CURRENT);
    let mut here: Vec<Mirror> = all.iter().filter(|m| m.country == country).filter(current).cloned().collect();
    if here.is_empty() {
        if let Some(region) = region {
            here = all.iter().filter(|m| m.region == region).filter(current).cloned().collect();
            here.sort_by_key(|m| -m.score.unwrap_or(0));
            here.truncate(5);
        }
    }
    here.sort_by_key(|m| -m.score.unwrap_or(0));
    here.truncate(TIMED);
    here
}

/// The country from the time zone: zone1970.tab names the countries of
/// each zone (Europe/Prague: CZ, SK). Also the report's region for it.
fn guess_country() -> Option<(String, Option<&'static str>)> {
    let link = std::fs::read_link("/etc/localtime").ok()?;
    let zone = link.to_string_lossy().split("zoneinfo/").nth(1)?.to_owned();
    let tab = std::fs::read_to_string("/usr/share/zoneinfo/zone1970.tab").ok()?;
    let codes = tab.lines().filter(|l| !l.starts_with('#')).find(|l| l.split('\t').nth(2) == Some(&zone))?.split('\t').next()?.to_owned();
    let region = match zone.split('/').next() {
        Some("Europe") => Some("eu"),
        Some("Asia") => Some("as"),
        Some("Africa") => Some("af"),
        Some("Australia" | "Pacific") => Some("oc"),
        _ => None,
    };
    Some((codes.split(',').next()?.to_lowercase(), region))
}

/// Country names, for the form (iso3166.tab, shipped with tzdata).
fn countries() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_to_string("/usr/share/zoneinfo/iso3166.tab")
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split('\t').nth(1).map(str::to_owned))
        .collect();
    names.sort();
    names
}

/// A country name or code as the report's two-letter code.
fn country_code(s: &str) -> Option<String> {
    let s = s.trim();
    if s.len() == 2 && s.chars().all(|c| c.is_ascii_alphabetic()) {
        return Some(s.to_lowercase());
    }
    std::fs::read_to_string("/usr/share/zoneinfo/iso3166.tab")
        .ok()?
        .lines()
        .filter(|l| !l.starts_with('#'))
        .find(|l| l.split('\t').nth(1).is_some_and(|n| n.eq_ignore_ascii_case(s)))
        .and_then(|l| l.split('\t').next())
        .map(str::to_lowercase)
}

fn http() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder().timeout(Duration::from_secs(5)).build()?)
}

async fn fetch_time(client: &reqwest::Client, url: &str) -> Result<Duration> {
    let start = Instant::now();
    client.get(url).send().await?.error_for_status()?.bytes().await?;
    Ok(start.elapsed())
}

/// The path of this release's repo-oss metadata below a mirror's base,
/// from openSUSE-repos' template (or the files YAiST wrote).
async fn probe_path(ctx: &Context) -> Option<String> {
    let url = match templates("%BASE%") {
        Some(sets) => sets.into_iter().next()?.1.into_iter().find(|r| r.alias == "repo-oss")?.url.trim_start_matches("%BASE%").to_owned(),
        None => {
            let own = own_repos(ctx).await.ok()?;
            split_base(&own.iter().find(|r| r.alias == "repo-oss")?.url)?.1.to_owned()
        }
    };
    Some(format!("{}/repodata/repomd.xml", concrete(&url, &ctx.distro)))
}

async fn find(ctx: &Context, country: &str) -> Result<Output> {
    let d = &ctx.distro;
    let (code, region) = if country.trim().is_empty() {
        guess_country().ok_or_else(|| anyhow!("couldn't tell the country from the time zone; give one, e.g. country=cz"))?
    } else {
        (country_code(country).ok_or_else(|| anyhow!("unknown country {country:?}; give its name or two-letter code"))?, None)
    };
    let client = http()?;
    let report: Value = client.get(REPORT).timeout(Duration::from_secs(15)).send().await?.error_for_status()?.json().await?;
    let key = score_key(d);
    let all = parse_report(&report, key.as_deref());
    // A release the report doesn't track yet (no mirror has its score):
    // unknown, not stale. The timing tells, it fetches this release's files.
    let scored = all.iter().any(|m| m.score.is_some());
    let local = candidates(&all, &code, None, scored);
    let picked = if local.is_empty() { candidates(&all, &code, region, scored) } else { local.clone() };
    let path = probe_path(ctx).await.ok_or_else(|| anyhow!("no repo-oss definition to test mirrors with"))?;
    let current_base =
        own_repos(ctx).await.ok().and_then(|o| o.iter().find(|r| r.alias == "repo-oss").and_then(|r| split_base(&r.url).map(|(b, _)| b.to_owned())));

    // Time everything at once: cdn.opensuse.org and the candidates.
    let mut set = tokio::task::JoinSet::new();
    let cdn = Mirror {
        host: "cdn.opensuse.org".into(),
        country: "worldwide".into(),
        region: String::new(),
        url: CDN.into(),
        sponsor: "Fastly".into(),
        score: None,
    };
    for (i, m) in std::iter::once(cdn).chain(picked.iter().cloned()).enumerate() {
        let (client, url) = (client.clone(), format!("{}{}", m.url, path));
        set.spawn(async move { (i, m, fetch_time(&client, &url).await) });
    }
    let mut timed = Vec::new();
    while let Some(r) = set.join_next().await {
        timed.push(r?);
    }
    timed.sort_by_key(|(i, _, t)| (t.as_ref().map(|d| d.as_millis()).unwrap_or(u128::MAX), *i));
    // The recommendation: the fastest of the country's mirrors and the
    // CDN; without mirrors in the country, the CDN.
    let best = timed
        .iter()
        .find(|(_, m, t)| t.is_ok() && (m.url == CDN || (!local.is_empty() && m.country == code)))
        .map(|(_, m, _)| m.url.clone())
        .unwrap_or_else(|| CDN.into());

    let mut t =
        Table::new(&[("host", "Mirror"), ("where", "Country"), ("time", "Response"), ("fresh", "Current"), ("note", "Note"), ("mirror", "Address")])
            .essential(&["host", "time", "note"]);
    for (_, m, time) in &timed {
        let time = match time {
            Ok(d) => format!("{} ms", d.as_millis()),
            Err(_) => "no answer".into(),
        };
        let fresh = match (m.url.as_str(), m.score) {
            (CDN, _) => "always".to_owned(),
            (_, Some(s)) => format!("{s}%"),
            _ => "?".into(),
        };
        let mut notes = Vec::new();
        if m.url == best {
            notes.push("recommended".to_owned());
        }
        if current_base.as_deref() == Some(m.url.as_str()) || (current_base.is_none() && m.url == CDN && services_installed(d)) {
            notes.push("in use".into());
        }
        if m.url == CDN {
            notes.push("worldwide CDN, what openSUSE-repos uses".into());
        } else if m.country != code {
            notes.push(format!("nearby ({})", m.country));
        } else {
            notes.push(m.sponsor.clone());
        }
        t.push(vec![m.host.clone(), m.country.clone(), time, fresh, notes.join(", "), m.url.clone()]);
    }
    Ok(Output::Table(t))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEAP: &str = r#"<repoindex ttl="0" disturl="http://cdn.opensuse.org" distsub="leap" distver="${releasever}">
<repo url="%{disturl}/distribution/leap/%{distver}/repo/oss/$basearch"
    gpgkey="%{disturl}/distribution/leap/%{distver}/repo/oss/$basearch/repodata/repomd.xml.key"
    alias="repo-oss" name="%{alias} (%{distver})" enabled="true" autorefresh="true"/>
<repo url="%{disturl}/distribution/leap/%{distver}/repo/non-oss/$basearch" alias="repo-non-oss" name="%{alias} (%{distver})" enabled="false" autorefresh="true"/>
<repo url="https://codecs.opensuse.org/openh264/openSUSE_Leap_16" alias="repo-openh264" name="%{alias} (%{distver})" enabled="true" autorefresh="true"/>
</repoindex>"#;

    #[test]
    fn opensuse_repos_template_with_a_mirror() {
        let defs = parse_repoindex(LEAP, Some("https://ftp.linux.cz/pub/linux/opensuse")).unwrap();
        assert_eq!(defs.len(), 3);
        assert_eq!(defs[0].url, "https://ftp.linux.cz/pub/linux/opensuse/distribution/leap/${releasever}/repo/oss/$basearch");
        assert_eq!(defs[0].name, "repo-oss (${releasever})");
        assert!(defs[0].on_mirror && !defs[1].enabled);
        // openh264 has its own host: no mirror there.
        assert_eq!(defs[2].url, "https://codecs.opensuse.org/openh264/openSUSE_Leap_16");
        assert!(!defs[2].on_mirror);
        let file = repo_file(&defs);
        assert!(file.contains("[repo-oss]\nname=repo-oss (${releasever})\nenabled=1\n"), "{file}");
        assert!(file
            .contains("gpgkey=https://ftp.linux.cz/pub/linux/opensuse/distribution/leap/${releasever}/repo/oss/$basearch/repodata/repomd.xml.key"));
    }

    #[test]
    fn mirror_base_of_a_distribution_url() {
        assert_eq!(
            split_base("https://ftp.linux.cz/pub/linux/opensuse/distribution/leap/16.0/repo/oss/x86_64").map(|b| b.0),
            Some("https://ftp.linux.cz/pub/linux/opensuse")
        );
        assert_eq!(split_base("http://cdn.opensuse.org/debug/distribution/leap/16.0/repo/oss").map(|b| b.0), Some("http://cdn.opensuse.org"));
        assert_eq!(split_base("https://download.nvidia.com/opensuse/leap/16.1"), None);
    }

    fn report() -> Value {
        serde_json::json!({ "report": [
            { "hostname": "ftp.linux.cz", "country": "cz", "region": "eu", "https_url": "https://ftp.linux.cz/pub/linux/opensuse/", "sponsor": "CZLUG", "c160reposcore": 100 },
            { "hostname": "old.example.cz", "country": "cz", "region": "eu", "https_url": "https://old.example.cz/opensuse/", "c160reposcore": 50 },
            { "hostname": "mirror.example.de", "country": "de", "region": "eu", "https_url": "https://mirror.example.de/opensuse/", "c160reposcore": 100 },
            { "hostname": "jp.example", "country": "jp", "region": "as", "https_url": "https://jp.example/opensuse/", "c160reposcore": 100 },
            { "hostname": "nohttps", "country": "cz", "region": "eu", "https_url": "", "c160reposcore": 100 }
        ]})
    }

    #[test]
    fn current_mirrors_in_the_country_or_nearby() {
        let leap = Distro { id: "opensuse-leap".into(), version: "16.0".into(), ..Default::default() };
        let key = score_key(&leap);
        assert_eq!(key.as_deref(), Some("c160reposcore"));
        let all = parse_report(&report(), key.as_deref());
        // Czechia: the current one, not the lagging one or the one without https.
        let cz = candidates(&all, "cz", Some("eu"), true);
        assert_eq!(cz.iter().map(|m| m.host.as_str()).collect::<Vec<_>>(), ["ftp.linux.cz"]);
        assert_eq!(cz[0].url, "https://ftp.linux.cz/pub/linux/opensuse");
        // India: no mirror there; nearby ones in Asia (the CDN is added too).
        let india = candidates(&all, "in", Some("as"), true);
        assert_eq!(india.iter().map(|m| m.host.as_str()).collect::<Vec<_>>(), ["jp.example"]);
        assert!(candidates(&all, "in", None, true).is_empty());
        let tw = Distro { id: "opensuse-tumbleweed".into(), rolling: true, ..Default::default() };
        assert_eq!(score_key(&tw).as_deref(), Some("twreposcore"));
    }
}
