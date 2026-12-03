//! Packages from other vendors (Packman, Open Build Service projects,
//! third-party repositories) and switching them back to openSUSE's own
//! builds.
//!
//! zypper keeps each package with the vendor it came from: it doesn't switch
//! an installed Packman package to openSUSE's build (or back) on its own.
//! When the two drift apart, updates ask about a "vendor change" or stop with
//! a conflict, the usual reason `zypper dup` fails with Packman. The way back
//! is `zypper dup --from <each openSUSE repository> --allow-vendor-change`:
//! every package openSUSE builds comes from openSUSE again, in one solver run,
//! so packages from the update repository aren't downgraded to the release's.

use std::collections::{BTreeMap, HashMap};

use anyhow::{bail, Result};
use yaist_core::shell_quote as sq;
use yaist_core::{validate, ActionSpec, Context, Distro, Output, Param, Registry, Risk};

use crate::repos::{self, RpmRepo};
use crate::zypper;

pub const PACKMAN_PARAM: Param = Param::choice(
    "packman",
    &["disable", "remove", "keep"],
    "What to do with the Packman repository afterwards, so the next update doesn't bring its packages back: disable it (it stays configured), remove it, or keep it enabled",
)
.default("disable");

pub const LIST: ActionSpec = ActionSpec {
    id: "packages.vendors",
    title: "Packages from other vendors",
    description: "List the installed packages that don't come from openSUSE (Packman, Open Build Service projects, Google, other third-party repositories), grouped by vendor, with which of them openSUSE builds too, and why they cause \"vendor change\" questions and conflicts during updates. Reads only. To switch them back, offer packages.switch_to_opensuse.",
    risk: Risk::Read,
    params: &[],
};

pub const SWITCH: ActionSpec = ActionSpec {
    id: "packages.switch_to_opensuse",
    title: "Switch to openSUSE's packages",
    description: "Switch every installed package that openSUSE builds back to openSUSE's own build, from Packman or any other vendor: takes a snapshot first, then runs zypper dup --from each enabled openSUSE repository --allow-vendor-change (also brings packages from those repositories up to date). zypper shows the changes (downgrades, vendor switches) before anything happens. Packages only another vendor has stay installed. Afterwards the Packman repository is disabled (default), removed or kept, so the next update doesn't switch back. The fix for update conflicts caused by Packman or third-party repositories.",
    risk: Risk::Dangerous,
    params: &[PACKMAN_PARAM],
};

pub fn register(reg: &mut Registry) {
    reg.action(LIST, |ctx, _| async move { list(&ctx).await });
    reg.shell(LIST.id, |_, _| {
        vec![
            "rpm -qa --qf '%{NAME}\\t%{VENDOR}\\n' | grep -v -e openSUSE -e SUSE | sort -t $'\\t' -k2".into(),
            "zypper search --installed-only --details --match-exact NAME   # which repositories have it".into(),
        ]
    });
    reg.action(SWITCH, |ctx, args| async move { Ok(Output::Done(switch(&ctx, args.str("packman")).await?)) });
    reg.already_done(SWITCH.id, |ctx, args| async move { nothing_to_switch(&ctx, args.str("packman")).await });
    reg.shell(SWITCH.id, |a, d| switch_shell(a.str("packman"), d));
}

/// One installed package from another vendor.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Foreign {
    name: String,
    vendor: String,
    version: String,
    /// The repository the installed version comes from, as zypper names it;
    /// empty when no enabled repository has it any more.
    repo: String,
    /// An enabled openSUSE repository has a package of this name: it can
    /// switch back.
    opensuse: bool,
}

/// Vendors that are openSUSE: its own builds, SUSE's (Leap shares them with
/// SLE), and the NVIDIA drivers SUSE builds for NVIDIA's repository.
fn is_opensuse_vendor(vendor: &str) -> bool {
    vendor.starts_with("openSUSE") || vendor.starts_with("SUSE") || vendor.starts_with("obs://build.suse.de/")
}

/// The vendor in words people know.
fn vendor_label(vendor: &str) -> String {
    if vendor.contains("packman") {
        "Packman".into()
    } else if let Some(project) = vendor.strip_prefix("obs://build.opensuse.org/") {
        format!("Open Build Service project {project}")
    } else if vendor.is_empty() {
        "no vendor".into()
    } else {
        vendor.to_owned()
    }
}

/// `rpm -qa --qf '%{NAME}\t%{VENDOR}\t%{VERSION}-%{RELEASE}\n'`: the
/// packages from other vendors as (name, vendor, version). Signing keys have
/// no vendor and aren't packages anyone installed.
fn parse_rpm(out: &str) -> Vec<(String, String, String)> {
    let mut found: Vec<(String, String, String)> = out
        .lines()
        .filter_map(|l| {
            let mut f = l.split('\t');
            let (name, vendor, version) = (f.next()?.trim(), f.next()?.trim(), f.next().unwrap_or("").trim());
            let vendor = if vendor == "(none)" { "" } else { vendor };
            (!name.is_empty() && name != "gpg-pubkey" && !is_opensuse_vendor(vendor)).then(|| (name.into(), vendor.into(), version.into()))
        })
        .collect();
    found.sort();
    found.dedup_by(|a, b| a.0 == b.0);
    found
}

/// An openSUSE repository packages switch back to: the distribution itself
/// (OSS, non-oss, update, by openSUSE-repos' aliases or by URL on
/// download.opensuse.org and cdn.opensuse.org), openh264 (else Cisco's
/// codec would be swapped for the stub in OSS) and mirrors of the
/// distribution tree. Never debug or source repositories, OBS projects
/// (`/repositories/`) or NVIDIA's.
fn is_official(alias: &str, url: &str) -> bool {
    let lower_alias = alias.to_ascii_lowercase();
    let variant = ["debug", "source"].iter().any(|v| lower_alias.contains(v) || url.contains(&format!("/{v}/")));
    if variant || alias.starts_with("NVIDIA:") || url.contains("/repositories/") || url.contains("packman") {
        return false;
    }
    let mirror_tree = ["/tumbleweed/repo/", "/slowroll/repo/", "/distribution/leap/", "/update/tumbleweed", "/update/slowroll", "/update/leap/"]
        .iter()
        .any(|t| url.contains(t));
    repos::is_distribution(alias, url) || url.contains("codecs.opensuse.org") || mirror_tree
}

fn is_packman(r: &RpmRepo) -> bool {
    r.alias.to_ascii_lowercase().contains("packman") || r.url.to_ascii_lowercase().contains("packman")
}

/// A Packman repository is enabled (no root; false when zypper can't tell).
pub(crate) async fn packman_enabled(ctx: &Context) -> bool {
    repos::rpm_repos(ctx).await.is_ok_and(|repos| repos.iter().any(|r| r.enabled && is_packman(r)))
}

/// The enabled openSUSE repositories, by alias, checked for use in a
/// command line.
fn official_aliases(repos: &[RpmRepo]) -> Result<Vec<String>> {
    let mut aliases = Vec::new();
    for r in repos.iter().filter(|r| r.enabled && is_official(&r.alias, &r.url)) {
        validate::repo_alias(&r.alias).map_err(|e| anyhow::anyhow!("repository alias {:?}: {e}", r.alias))?;
        aliases.push(r.alias.clone());
    }
    Ok(aliases)
}

/// The installed packages from other vendors, with where they come from and
/// whether openSUSE has them, from rpm and zypper's cached metadata (no root).
async fn foreign(ctx: &Context, repos: &[RpmRepo]) -> Result<Vec<Foreign>> {
    let out = ctx.run(&["/usr/bin/rpm", "--query", "--all", "--queryformat", "%{NAME}\t%{VENDOR}\t%{VERSION}-%{RELEASE}\n"]).await?;
    let pkgs = parse_rpm(&out);
    if pkgs.is_empty() {
        return Ok(Vec::new());
    }
    let mut args = vec!["search", "--match-exact", "--details", "-t", "package", "--"];
    args.extend(pkgs.iter().map(|p| p.0.as_str()));
    // Without metadata (never refreshed) the list still names the vendors.
    let xml = zypper::query(ctx, &args).await.unwrap_or_default();
    Ok(match_repos(pkgs, &xml, repos))
}

/// Fills in each package's repository and whether an enabled openSUSE
/// repository has it, from `zypper --xmlout search --details`, which names
/// repositories by name, not alias.
fn match_repos(pkgs: Vec<(String, String, String)>, search_xml: &str, repos: &[RpmRepo]) -> Vec<Foreign> {
    let official: Vec<&str> = repos.iter().filter(|r| r.enabled && is_official(&r.alias, &r.url)).map(|r| r.name.as_str()).collect();
    let mut installed_from: HashMap<String, String> = HashMap::new();
    let mut in_opensuse: HashMap<String, bool> = HashMap::new();
    if let Ok(doc) = zypper::parse(search_xml) {
        for s in doc.descendants().filter(|n| n.has_tag_name("solvable")) {
            let (Some(name), Some(repo)) = (s.attribute("name"), s.attribute("repository")) else { continue };
            // "(System Packages)": no enabled repository has it.
            if s.attribute("status") == Some("installed") && !repo.starts_with('(') && repo != "@System" {
                installed_from.entry(name.to_owned()).or_insert_with(|| repo.to_owned());
            }
            if official.contains(&repo) {
                in_opensuse.insert(name.to_owned(), true);
            }
        }
    }
    pkgs.into_iter()
        .map(|(name, vendor, version)| Foreign {
            repo: installed_from.get(&name).cloned().unwrap_or_default(),
            opensuse: in_opensuse.contains_key(&name),
            name,
            vendor,
            version,
        })
        .collect()
}

/// "a, b, c and 12 more".
fn names(pkgs: &[&Foreign], shown: usize) -> String {
    let mut s = pkgs.iter().take(shown).map(|p| p.name.as_str()).collect::<Vec<_>>().join(", ");
    if pkgs.len() > shown {
        s.push_str(&format!(" and {} more", pkgs.len() - shown));
    }
    s
}

/// The packages from other vendors, by vendor, in words.
fn describe(found: &[Foreign], packman_enabled: bool) -> String {
    if found.is_empty() {
        return "Every installed package comes from openSUSE: updates won't ask about vendor changes.".into();
    }
    let mut by_vendor: BTreeMap<String, Vec<&Foreign>> = BTreeMap::new();
    for f in found {
        by_vendor.entry(vendor_label(&f.vendor)).or_default().push(f);
    }
    let switchable = found.iter().filter(|f| f.opensuse).count();
    let mut out = vec![format!(
        "{} installed {} from other vendors than openSUSE; openSUSE builds {switchable} of them too.",
        found.len(),
        if found.len() == 1 { "package comes" } else { "packages come" }
    )];
    for (vendor, pkgs) in &by_vendor {
        let mut repos: Vec<&str> = pkgs.iter().map(|p| p.repo.as_str()).filter(|r| !r.is_empty()).collect();
        repos.sort();
        repos.dedup();
        let from = if repos.is_empty() { " (no enabled repository has them now)".to_owned() } else { format!(" (repository {})", repos.join(", ")) };
        let mut lines = vec![format!("{vendor}{from}: {} {}", pkgs.len(), if pkgs.len() == 1 { "package" } else { "packages" })];
        let (both, own): (Vec<&Foreign>, Vec<&Foreign>) = pkgs.iter().partition(|p| p.opensuse);
        if !both.is_empty() {
            lines.push(format!("  openSUSE builds these too, they can switch back: {}", names(&both, 12)));
        }
        if !own.is_empty() {
            lines.push(format!("  only from this vendor: {}", names(&own, 12)));
        }
        out.push(lines.join("\n"));
    }
    out.push(
        "Why updates ask about them: zypper keeps every package with the vendor it came from. When openSUSE's build and the other vendor's drift apart \
         (openSUSE has a newer version, or a package from openSUSE needs a library only openSUSE's build has), zypper can't simply update: it asks whether \
         to change the vendor (\"vendor change\"), or stops with a conflict. With Packman that is the usual reason an update fails."
            .into(),
    );
    if switchable > 0 {
        let packman = if packman_enabled { ", and disables Packman so the next update doesn't bring its packages back" } else { "" };
        out.push(format!(
            "To end it: Switch to openSUSE's packages takes a snapshot, then switches the {switchable} that openSUSE builds back to openSUSE's own builds{packman}. \
             Packages only another vendor has stay; remove them if you don't need them."
        ));
    }
    out.join("\n\n")
}

async fn list(ctx: &Context) -> Result<Output> {
    let repos = repos::rpm_repos(ctx).await?;
    let found = foreign(ctx, &repos).await?;
    let packman = repos.iter().any(|r| r.enabled && is_packman(r));
    Ok(Output::Text(describe(&found, packman)))
}

/// Nothing to do: every package openSUSE builds is openSUSE's already, and
/// there is no enabled Packman repository to disable or remove. `None` when
/// there is, or when it can't tell.
pub(crate) async fn nothing_to_switch(ctx: &Context, packman: &str) -> Option<String> {
    let repos = repos::rpm_repos(ctx).await.ok()?;
    if official_aliases(&repos).ok()?.is_empty() {
        return None;
    }
    let found = foreign(ctx, &repos).await.ok()?;
    let packman_left = packman != "keep" && repos.iter().any(|r| r.enabled && is_packman(r));
    (!found.iter().any(|f| f.opensuse) && !packman_left)
        .then(|| "Every installed package that openSUSE builds already comes from openSUSE".to_owned())
}

/// Switches to openSUSE's builds, then deals with Packman as asked; what
/// to tell the user.
pub(crate) async fn switch(ctx: &Context, packman: &str) -> Result<String> {
    let d = &ctx.distro;
    let repos = repos::rpm_repos(ctx).await?;
    let official = official_aliases(&repos)?;
    if official.is_empty() {
        bail!("no enabled openSUSE repository found, nothing was changed: enable openSUSE's repositories first (Repositories → Use openSUSE-repos)");
    }
    // A way back: the dup can replace many packages. Immutable systems make
    // the change in a new snapshot anyway.
    let snapshot = if d.transactional { None } else { crate::boot::snapshot_first(ctx, "before switching to openSUSE's packages").await? };
    if let Some(n) = &snapshot {
        // yaist_ui::snapshot_before reads this line for the Roll back button.
        yaist_core::log::line(&format!("==> snapshot {n} taken before the change"));
    }
    let mut args = vec!["dup"];
    for a in &official {
        args.extend(["--from", a.as_str()]);
    }
    args.push("--allow-vendor-change");
    let out = if d.transactional {
        let mut targs = vec!["run", "zypper", "--non-interactive"];
        targs.extend_from_slice(&args);
        zypper::transactional(ctx, &targs).await?
    } else {
        args.push("--download-in-advance");
        zypper::interactive(ctx, &args).await?
    };
    let mut msg = vec![format!("Switched to openSUSE's packages (from {}): {out}", official.join(", "))];

    let packman_repos: Vec<&RpmRepo> = repos.iter().filter(|r| r.enabled && is_packman(r)).collect();
    for r in &packman_repos {
        validate::repo_alias(&r.alias).map_err(|e| anyhow::anyhow!("repository alias {:?}: {e}", r.alias))?;
        match packman {
            "disable" => {
                zypper::change(ctx, &["modifyrepo", "--disable", "--", &r.alias]).await?;
                msg.push(format!("Disabled the repository {} (enable it again in Repositories)", r.alias));
            }
            "remove" => {
                zypper::change(ctx, &["removerepo", "--", &r.alias]).await?;
                msg.push(format!("Removed the repository {}", r.alias));
            }
            _ => msg.push(format!("{} stays enabled: updates keep its packages where openSUSE has none", r.alias)),
        }
    }
    if !d.transactional {
        // What stays: only another vendor builds it.
        if let Ok(left) = foreign(ctx, &repos::rpm_repos(ctx).await.unwrap_or_default()).await {
            let own: Vec<&Foreign> = left.iter().filter(|f| !f.opensuse).collect();
            if !own.is_empty() {
                msg.push(format!(
                    "Still from other vendors, openSUSE doesn't build them: {}. They keep working; remove those you don't need in Packages",
                    names(&own, 8)
                ));
            }
        }
    }
    if let Some(n) = snapshot {
        msg.push(format!("Not happy with it? Roll back to snapshot {n}, taken before"));
    }
    Ok(format!("{}.", msg.join(". ")))
}

/// The terminal equivalent, with the aliases openSUSE uses on this
/// distribution (the real ones are in `zypper repos`).
pub(crate) fn switch_shell(packman: &str, d: &Distro) -> Vec<String> {
    let aliases: &[&str] = if d.rolling && !d.transactional {
        &["repo-oss", "repo-non-oss", "repo-update", "repo-openh264"]
    } else {
        &["openSUSE:repo-oss", "openSUSE:repo-non-oss", "openSUSE:repo-openh264"]
    };
    let from: String = aliases.iter().map(|a| format!("--from {}", sq(a))).collect::<Vec<_>>().join(" ");
    let mut cmds = vec!["zypper repos --uri   # the enabled openSUSE repositories: one --from for each".to_owned()];
    if d.transactional {
        cmds.push(format!("sudo transactional-update --continue run zypper dup {from} --allow-vendor-change"));
    } else {
        cmds.insert(0, format!("sudo snapper create --description {} --userdata important=yes", sq("before switching to openSUSE's packages")));
        cmds.push(format!("sudo zypper dup {from} --allow-vendor-change"));
    }
    match packman {
        "disable" => cmds.push("sudo zypper modifyrepo --disable packman".into()),
        "remove" => cmds.push("sudo zypper removerepo packman".into()),
        _ => {}
    }
    if d.transactional {
        cmds.push("sudo reboot".into());
    }
    cmds
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo(alias: &str, name: &str, url: &str, enabled: bool) -> RpmRepo {
        RpmRepo::new(alias, name, url, enabled)
    }

    /// `zypper repos` on Tumbleweed with Packman, a mirror and the rest.
    fn tumbleweed() -> Vec<RpmRepo> {
        vec![
            repo("repo-oss", "openSUSE-Tumbleweed-Oss", "http://download.opensuse.org/tumbleweed/repo/oss/", true),
            repo("repo-update", "openSUSE-Tumbleweed-Update", "http://download.opensuse.org/update/tumbleweed/", true),
            repo("repo-openh264", "Open H.264 Codec (openSUSE Tumbleweed)", "http://codecs.opensuse.org/openh264/openSUSE_Tumbleweed", true),
            repo("repo-debug", "openSUSE-Tumbleweed-Debug", "http://download.opensuse.org/debug/tumbleweed/repo/oss/", false),
            repo("packman", "packman", "https://ftp.gwdg.de/pub/linux/misc/packman/suse/openSUSE_Tumbleweed/", true),
        ]
    }

    #[test]
    fn official_repositories_by_url_and_service() {
        // openSUSE-repos (Leap 16) and plain aliases.
        assert!(is_official("openSUSE:repo-oss", "http://cdn.opensuse.org/distribution/leap/16.0/repo/oss/x86_64"));
        assert!(is_official("openSUSE:repo-openh264", "https://codecs.opensuse.org/openh264/openSUSE_Leap_16"));
        assert!(is_official("repo-update", "http://download.opensuse.org/update/tumbleweed/"));
        assert!(is_official("slowroll-update", "https://cdn.opensuse.org/update/slowroll/repo/oss/"));
        // Whatever the alias: a mirror of the distribution tree.
        assert!(is_official("main", "https://ftp.linux.cz/pub/linux/opensuse/tumbleweed/repo/oss/"));
        // Not: debug and source, OBS projects, Packman, NVIDIA, Google.
        assert!(!is_official("openSUSE:repo-oss-debug", "http://cdn.opensuse.org/debug/distribution/leap/16.0/repo/oss/x86_64"));
        assert!(!is_official("repo-source", "http://download.opensuse.org/source/tumbleweed/repo/oss/"));
        assert!(!is_official("games", "https://download.opensuse.org/repositories/games/openSUSE_Tumbleweed/"));
        assert!(!is_official("packman", "https://ftp.gwdg.de/pub/linux/misc/packman/suse/openSUSE_Tumbleweed/"));
        assert!(!is_official("NVIDIA:repo-non-free", "https://download.nvidia.com/opensuse/tumbleweed"));
        assert!(!is_official("google-chrome", "https://dl.google.com/linux/chrome/rpm/stable/x86_64"));
        let aliases = official_aliases(&tumbleweed()).unwrap();
        assert_eq!(aliases, ["repo-oss", "repo-update", "repo-openh264"]);
    }

    #[test]
    fn other_vendors_from_rpm() {
        let out = "gpg-pubkey\t(none)\t29b700a4-6a17fa38\n\
                   libavcodec62\thttp://packman.links2linux.de\t8.1.3-1699.10.pm.28\n\
                   bash\topenSUSE\t5.3-1.1\n\
                   glibc\tSUSE LLC <https://www.suse.com/>\t2.40-1.1\n\
                   nvidia-video-G06\tobs://build.suse.de/Proprietary:X11:Drivers\t580.1-1\n\
                   google-chrome-stable\tGoogle Inc.\t140.0-1\n\
                   x264\thttp://packman.links2linux.de\t20250608-1699.1.pm.31\n";
        let names: Vec<String> = parse_rpm(out).into_iter().map(|p| p.0).collect();
        assert_eq!(names, ["google-chrome-stable", "libavcodec62", "x264"]);
        assert_eq!(vendor_label("http://packman.links2linux.de"), "Packman");
        assert_eq!(vendor_label("obs://build.opensuse.org/home:alice"), "Open Build Service project home:alice");
    }

    /// Recorded from `zypper --xmlout search --match-exact --details -t package -- libavcodec62 x264`
    /// on Tumbleweed with Packman's ffmpeg installed.
    const SEARCH: &str = r#"<?xml version='1.0'?>
<stream>
<search-result version="0.0">
<solvable-list>
<solvable status="installed" name="libavcodec62" kind="package" edition="8.1.3-1699.10.pm.28" arch="x86_64" repository="packman"/>
<solvable status="other-version" name="libavcodec62" kind="package" edition="8.1.3-1699.10.pm.27" arch="i586" repository="packman"/>
<solvable status="other-version" name="libavcodec62" kind="package" edition="8.1.3-4.2" arch="x86_64" repository="openSUSE-Tumbleweed-Oss"/>
<solvable status="installed" name="x264" kind="package" edition="20250608.b35605ac-1699.1.pm.31" arch="x86_64" repository="packman"/>
<solvable status="installed" name="oldtool" kind="package" edition="1.0-1" arch="x86_64" repository="(System Packages)"/>
</solvable-list>
</search-result>
</stream>"#;

    #[test]
    fn which_packages_can_switch_back() {
        let pm = "http://packman.links2linux.de".to_owned();
        let pkgs = vec![
            ("libavcodec62".to_owned(), pm.clone(), "8.1.3-1699.10.pm.28".to_owned()),
            ("x264".to_owned(), pm, "20250608-1699.1.pm.31".to_owned()),
            ("oldtool".to_owned(), "Someone".to_owned(), "1.0-1".to_owned()),
        ];
        let found = match_repos(pkgs, SEARCH, &tumbleweed());
        let summary: Vec<(&str, &str, bool)> = found.iter().map(|f| (f.name.as_str(), f.repo.as_str(), f.opensuse)).collect();
        assert_eq!(summary, [("libavcodec62", "packman", true), ("x264", "packman", false), ("oldtool", "", false)]);
        let text = describe(&found, true);
        assert!(text.starts_with("3 installed packages come from other vendors than openSUSE; openSUSE builds 1 of them too."), "{text}");
        assert!(text.contains("Packman (repository packman): 2 packages\n  openSUSE builds these too, they can switch back: libavcodec62\n  only from this vendor: x264"), "{text}");
        assert!(text.contains("Someone (no enabled repository has them now): 1 package"), "{text}");
        assert!(text.contains("\"vendor change\"") && text.contains("disables Packman"), "{text}");
        assert_eq!(describe(&[], false), "Every installed package comes from openSUSE: updates won't ask about vendor changes.");
    }

    #[test]
    fn terminal_equivalent_names_every_repository() {
        let tw = Distro { id: "opensuse-tumbleweed".into(), rolling: true, ..Default::default() };
        let cmds = switch_shell("disable", &tw);
        assert!(cmds[0].starts_with("sudo snapper create --description 'before switching to openSUSE'\\''s packages'"), "{cmds:?}");
        assert!(cmds.contains(
            &"sudo zypper dup --from repo-oss --from repo-non-oss --from repo-update --from repo-openh264 --allow-vendor-change".to_owned()
        ));
        assert_eq!(cmds.last().unwrap(), "sudo zypper modifyrepo --disable packman");
        let immutable = Distro { id: "opensuse-leap".into(), transactional: true, ..Default::default() };
        let cmds = switch_shell("keep", &immutable);
        assert!(cmds.iter().any(|c| c.starts_with("sudo transactional-update --continue run zypper dup --from openSUSE:repo-oss")), "{cmds:?}");
        assert!(!cmds.iter().any(|c| c.contains("snapper") || c.contains("packman")), "{cmds:?}");
    }
}
