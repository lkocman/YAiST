//! Containers: other distributions next to openSUSE with distrobox. Boxes
//! run as the user with rootless podman, so nothing here needs root apart
//! from installing distrobox and podman themselves. A box shares the user's
//! home directory, which is why removing one leaves the files alone.

use std::collections::HashMap;
use std::path::Path;

use anyhow::{bail, Result};
use yaist_core::shell_quote as sq;
use yaist_core::{validate, ActionSpec, Context, Distro, ModuleSpec, Output, Param, Registry, Risk, Table, OFFERS};

use crate::packages;

const DISTROBOX: &str = "/usr/bin/distrobox";
const PODMAN: &str = "/usr/bin/podman";
const RPMS: &[&str] = &["distrobox", "podman"];

/// Rancher Desktop's repository on the Open Build Service (all
/// distributions share it). It carries the releases (0.release…) and
/// nightly builds of the main branch (9.main…), which sort above them: the
/// install asks for <9 and a lock keeps the nightlies away.
const RANCHER_REPO: &str = "https://download.opensuse.org/repositories/isv:/Rancher:/dev/rpm/";
const RANCHER_ALIAS: &str = "isv_Rancher_dev";
const RANCHER_DOCS: &str = "https://docs.rancherdesktop.io/";
/// Rancher itself as one container on Rancher Desktop, to try it out
/// (docs.rancherdesktop.io/how-to-guides/rancher-on-rancher-desktop).
const RANCHER_IMAGE: &str = "rancher/rancher:latest";
const RANCHER_CONTAINER: &str = "rancher";
const RANCHER_URL: &str = "https://localhost:8443";

/// Rancher Desktop's container command line, from ~/.rd/bin: docker with
/// the dockerd engine, nerdctl with containerd.
fn rd_cli() -> Option<String> {
    let bin = std::path::PathBuf::from(std::env::var_os("HOME")?).join(".rd/bin");
    ["docker", "nerdctl"].iter().map(|c| bin.join(c)).find(|p| p.is_file()).map(|p| p.to_string_lossy().into_owned())
}

/// Rancher Desktop's own command line, which can start the app.
fn rdctl() -> Option<std::path::PathBuf> {
    Some(std::path::PathBuf::from(std::env::var_os("HOME")?).join(".rd/bin/rdctl")).filter(|p| p.is_file())
}

/// How long Rancher Desktop gets to come up after `rdctl start`: its VM
/// boots first, and the very first start sets everything up.
const RD_START_POLLS: u32 = 60;
const RD_POLL: std::time::Duration = std::time::Duration::from_secs(5);

/// Starts Rancher Desktop (as the user, with the desktop's environment, like
/// the terminal in [`enter`]) and waits until its engine answers. `rdctl
/// start` is not waited for: it hands over to the app, which keeps running.
async fn start_rancher_desktop(ctx: &Context, cli: &str) -> Result<()> {
    let not_running = "Rancher Desktop isn't running: start it from your applications menu, wait until it says it's ready, then try again";
    let Some(rdctl) = rdctl() else { bail!("{not_running}") };
    yaist_core::log::line("Rancher Desktop isn't running: starting it (rdctl start); this takes a minute or two, longer the first time");
    tokio::process::Command::new(&rdctl)
        .arg("start")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| anyhow::anyhow!("could not start Rancher Desktop ({e}). {not_running}"))?;
    for _ in 0..RD_START_POLLS {
        tokio::time::sleep(RD_POLL).await;
        if rd(ctx, cli, &["info"], false).await.is_ok() {
            yaist_core::log::line("Rancher Desktop is ready");
            return Ok(());
        }
    }
    bail!("Rancher Desktop was started but isn't ready after 5 minutes: watch its window, and once it says it's ready, run this again")
}

/// What Rancher Desktop's docker and nerdctl need besides YAiST's bare
/// environment: HOME (~/.docker/config.json, rdctl), ~/.rd/bin first on
/// PATH (its credential helper, docker-credential-secretservice), its
/// socket, and the session bus the credential helper asks the keyring on.
fn rd_env() -> Vec<(String, String)> {
    let home = std::env::var("HOME").unwrap_or_default();
    let mut env = vec![
        ("HOME".to_owned(), home.clone()),
        ("PATH".to_owned(), format!("{home}/.rd/bin:/usr/sbin:/usr/bin:/sbin:/bin")),
        ("DOCKER_HOST".to_owned(), format!("unix://{home}/.rd/docker.sock")),
    ];
    for var in ["DBUS_SESSION_BUS_ADDRESS", "XDG_RUNTIME_DIR"] {
        if let Ok(v) = std::env::var(var) {
            env.push((var.to_owned(), v));
        }
    }
    env
}

/// Runs Rancher Desktop's `cli` with `args` in its environment.
async fn rd(ctx: &Context, cli: &str, args: &[&str], show: bool) -> Result<String> {
    let mut argv = vec![cli];
    argv.extend_from_slice(args);
    ctx.run_env(&argv, &rd_env(), show).await
}

/// The bootstrap password in Rancher's log ("Bootstrap Password: …").
fn bootstrap_password(log: &str) -> Option<String> {
    log.lines().rev().find_map(|l| l.split("Bootstrap Password:").nth(1)).map(|p| p.trim().to_owned()).filter(|p| !p.is_empty())
}

/// The new password `reset-password` prints: the line after "New password
/// for default admin…" (log lines may come first).
fn reset_password(out: &str) -> Option<String> {
    let mut lines = out.lines().map(str::trim).filter(|l| !l.is_empty());
    lines.find(|l| l.starts_with("New password"))?;
    lines.next().filter(|p| !p.contains(' ')).map(str::to_owned)
}

/// The package for a channel: stable is Rancher Desktop 1.x, development
/// the 2.0 preview.
fn rancher_package(channel: &str) -> &'static str {
    if channel == "development" {
        "rancher-desktop-2"
    } else {
        "rancher-desktop"
    }
}

/// An image a box can be made from.
pub struct Preset {
    /// What the user picks (`image=`), lowercase.
    pub key: &'static str,
    pub label: &'static str,
    /// Always a fixed release tag: `leap:latest` follows the newest Leap, so
    /// a box made from it would not stay the release its name says.
    pub image: &'static str,
    /// The box name when none is given.
    pub name: &'static str,
}

/// The images on offer. Bump the Fedora release here when a new one comes
/// out (stable releases only, not Rawhide or a branched one).
pub const PRESETS: &[Preset] = &[
    Preset { key: "leap-15.6", label: "openSUSE Leap 15.6", image: "registry.opensuse.org/opensuse/leap:15.6", name: "leap15-6" },
    Preset { key: "leap-16.0", label: "openSUSE Leap 16.0", image: "registry.opensuse.org/opensuse/leap:16.0", name: "leap16-0" },
    Preset { key: "leap-16.1", label: "openSUSE Leap 16.1", image: "registry.opensuse.org/opensuse/leap:16.1", name: "leap16-1" },
    Preset { key: "tumbleweed", label: "openSUSE Tumbleweed", image: "registry.opensuse.org/opensuse/tumbleweed:latest", name: "tumbleweed" },
    Preset { key: "fedora", label: "Fedora 45", image: "quay.io/fedora/fedora-toolbox:45", name: "fedora" },
    Preset { key: "ubuntu-24.04", label: "Ubuntu 24.04 LTS", image: "quay.io/toolbx/ubuntu-toolbox:24.04", name: "ubuntu-24-04" },
    Preset { key: "ubuntu-26.04", label: "Ubuntu 26.04 LTS", image: "quay.io/toolbx/ubuntu-toolbox:26.04", name: "ubuntu-26-04" },
];

const PRESET_KEYS: [&str; PRESETS.len()] = {
    let mut keys = [""; PRESETS.len()];
    let mut i = 0;
    while i < PRESETS.len() {
        keys[i] = PRESETS[i].key;
        i += 1;
    }
    keys
};

fn preset(key: &str) -> &'static Preset {
    // `image` is a choice of PRESET_KEYS, so it is always found.
    PRESETS.iter().find(|p| p.key == key).unwrap_or(&PRESETS[0])
}

const NAME: Param = Param::text("name", "Name of the box, as listed").check(validate::box_name);

const OVERVIEW: ActionSpec = ActionSpec {
    id: "containers.overview",
    title: "Boxes",
    description: "List your distrobox containers (boxes) with their state, when each was last used, and image, most recently used first. Says when distrobox or podman is missing.",
    risk: Risk::Read,
    params: &[],
};

/// A box unused for this long is offered for clean-up.
const UNUSED_DAYS: i64 = 90;

const CLEAN_UP: ActionSpec = ActionSpec {
    id: "containers.clean_up",
    title: "Clean up boxes",
    description: "List boxes that could go: never started, or not used for 3 months or more, longest unused first. Reads only; each row offers Remove, which deletes the box and what was installed in it but leaves your home directory alone. When the user wants to free disk space or tidy up containers, offer this.",
    risk: Risk::Read,
    params: &[],
};

const INSTALL: ActionSpec = ActionSpec {
    id: "containers.install",
    title: "Install distrobox",
    description: "Install distrobox and podman, which run other distributions in containers as your user.",
    risk: Risk::Change,
    params: &[],
};

const CREATE: ActionSpec = ActionSpec {
    id: "containers.create",
    title: "Create box",
    description: "Create a box with another distribution (openSUSE Leap 15.6, 16.0 or 16.1, Tumbleweed, Fedora, Ubuntu 24.04 or 26.04) and set it up. Downloads several hundred MB the first time. Installs distrobox and podman first if needed.",
    risk: Risk::Change,
    params: &[
        Param::choice("image", &PRESET_KEYS, "Distribution to run in the box"),
        Param::text("name", "Name for the box; default: after the distribution, e.g. leap15-6").optional().check(validate::box_name),
    ],
};

const ENTER: ActionSpec = ActionSpec {
    id: "containers.enter",
    title: "Open terminal",
    description: "Open a terminal window inside a box (distrobox enter). Without a desktop session, shows the command to run instead.",
    risk: Risk::Change,
    params: &[NAME],
};

const EXPORT_APP: ActionSpec = ActionSpec {
    id: "containers.export_app",
    title: "Add app to menu",
    description: "Put an app installed in a box into the desktop's app menu (distrobox-export --app), so it starts like any other app.",
    risk: Risk::Change,
    params: &[NAME, Param::text("app", "App to export, e.g. code or org.gnome.gedit").check(validate::box_app)],
};

/// The packager box: a Tumbleweed box with openSUSE's packaging tools.
const PACKAGER: &str = "packager";
/// What goes into it: the osc build pattern (osc with git-obs, the osc
/// services, quilt, spec-cleaner), openSUSE-release-tools, and the
/// services packages commonly use.
const PACKAGER_PATTERN: &str = "devel_osc_build";
const PACKAGER_RPMS: &[&str] = &["openSUSE-release-tools", "obs-service-obs_scm", "obs-service-format_spec_file", "git"];
/// The image template a first image starts from: Tumbleweed, minimal.
const IMAGE_TEMPLATE: (&str, &str) = ("openSUSE:Templates:Images:Tumbleweed", "kiwi-templates-Minimal");

const PACKAGER_BOX: ActionSpec = ActionSpec {
    id: "containers.packager_box",
    title: "Packager box",
    description: "Set up a box for packaging for openSUSE: a Tumbleweed box called packager with osc (and git-obs), the osc services, quilt and spec-cleaner (the devel_osc_build pattern), openSUSE-release-tools and git. Packaging happens there, not on this system. Creates the box (installing distrobox first if needed), or completes an existing one.",
    risk: Risk::Change,
    params: &[],
};

const FIRST_IMAGE: ActionSpec = ActionSpec {
    id: "containers.first_image",
    title: "Your first image",
    description: "Build a first openSUSE image of your own: opens a terminal in the packager box that branches the Tumbleweed minimal image template (openSUSE:Templates:Images:Tumbleweed/kiwi-templates-Minimal) into your home project on the Open Build Service and checks it out. osc asks for your openSUSE account the first time. Needs the packager box.",
    risk: Risk::Change,
    params: &[],
};

const UPGRADE: ActionSpec = ActionSpec {
    id: "containers.upgrade",
    title: "Update box",
    description: "Install all updates inside a box with its own package manager (distrobox upgrade).",
    risk: Risk::Change,
    params: &[NAME],
};

const RANCHER: ActionSpec = ActionSpec {
    id: "containers.install_rancher",
    title: "Install Rancher Desktop",
    description: "Install Rancher Desktop, containers and a local Kubernetes cluster on the desktop, from its repository on the Open Build Service (isv:Rancher:dev), which this adds and whose signing key it trusts. stable: Rancher Desktop 1.x; development: the 2.0 preview (rancher-desktop-2), for the brave. Release builds only: a lock keeps the repository's nightly builds away. Documentation: https://docs.rancherdesktop.io/",
    risk: Risk::Dangerous,
    params: &[Param::choice("channel", &["stable", "development"], "stable: Rancher Desktop 1.x; development: the 2.0 preview").default("stable")],
};

const RUN_RANCHER: ActionSpec = ActionSpec {
    id: "containers.run_rancher",
    title: "Run Rancher (single node)",
    description: "Run Rancher, the Kubernetes management server, as a single container on Rancher Desktop, to try it out: pulls the latest rancher/rancher, starts it on https://localhost:8443 and tells the bootstrap password to log in with (user admin; Rancher then asks for a new password). Needs Rancher Desktop installed; starts it first when it isn't running. Runs as your user. Not for production.",
    risk: Risk::Change,
    params: &[],
};

const RESET_RANCHER_PASSWORD: ActionSpec = ActionSpec {
    id: "containers.reset_rancher_password",
    title: "Reset Rancher password",
    description: "Give Rancher's admin user a new password, when it's forgotten or the bootstrap password no longer works (it only does until the first login sets your own): runs reset-password in the rancher container on Rancher Desktop and shows the new one. The old password stops working. Runs as your user.",
    risk: Risk::Change,
    params: &[],
};

const REMOVE: ActionSpec = ActionSpec {
    id: "containers.remove",
    title: "Remove",
    description: "Delete a box and everything installed in it. Your home directory is shared with the box, so your files stay.",
    risk: Risk::Dangerous,
    params: &[NAME],
};

pub fn register(reg: &mut Registry) {
    reg.module(ModuleSpec {
        id: "containers",
        title: "Containers and Rancher",
        tagline: "Distrobox, Rancher Desktop and a test Rancher",
        overview: OVERVIEW.id,
        row_actions: &[ENTER.id, EXPORT_APP.id, UPGRADE.id, REMOVE.id],
        overview_needs_admin: false,
    });

    reg.action(OVERVIEW, |ctx, _| async move { overview(&ctx).await });
    reg.action(CLEAN_UP, |ctx, _| async move { clean_up(&ctx).await });
    reg.action(INSTALL, |ctx, _| async move {
        packages::install_rpms(&ctx, RPMS).await?;
        Ok(Output::Done(if ctx.distro.transactional {
            "Installed distrobox and podman into a new snapshot; reboot to use them".into()
        } else {
            "Installed distrobox and podman".into()
        }))
    });
    reg.already_done(INSTALL.id, |ctx, _| async move {
        packages::rpm_installed(&ctx, RPMS).await?.iter().all(|&i| i).then(|| "distrobox and podman are already installed".to_owned())
    });
    reg.action(RANCHER, |ctx, args| async move {
        let package = rancher_package(args.str("channel"));
        // Already there (added by hand, or before): leave it as it is.
        let repos = crate::zypper::query(&ctx, &["repos"]).await.unwrap_or_default();
        if !repos.contains("isv:/Rancher:/dev") && !repos.contains("isv:Rancher:dev") {
            crate::repos::add(&ctx, RANCHER_REPO, RANCHER_ALIAS).await?;
        }
        let release = format!("{package}<9");
        let lock = format!("{package}>=9");
        packages::install_rpms(&ctx, &[release.as_str()]).await?;
        if ctx.distro.transactional {
            crate::zypper::transactional(&ctx, &["run", "zypper", "addlock", &lock]).await?;
        } else {
            crate::zypper::change(&ctx, &["addlock", &lock]).await?;
        }
        let when = if ctx.distro.transactional { " after the reboot" } else { "" };
        Ok(Output::Done(format!(
            "Installed {package} (release builds only; the nightlies are locked out). Start Rancher Desktop from your applications menu{when}. Documentation and help: {RANCHER_DOCS}"
        )))
    });
    reg.already_done(RANCHER.id, |ctx, args| async move {
        let package = rancher_package(args.str("channel"));
        packages::rpm_installed(&ctx, &[package]).await?.iter().all(|&i| i).then(|| format!("{package} is already installed"))
    });
    reg.shell(RANCHER.id, |a, d| {
        let package = rancher_package(a.str("channel"));
        let install = if d.transactional {
            format!("sudo transactional-update --continue pkg install '{package}<9'")
        } else {
            format!("sudo zypper install '{package}<9'   # <9: the release, not the nightly")
        };
        vec![
            format!("sudo zypper addrepo --refresh {RANCHER_REPO} {RANCHER_ALIAS}"),
            format!("sudo zypper --gpg-auto-import-keys refresh --repo {RANCHER_ALIAS}"),
            install,
            format!("sudo zypper addlock '{package}>=9'   # keeps updates on releases"),
        ]
    });
    reg.action(RUN_RANCHER, |ctx, _| async move {
        let Some(cli) = rd_cli() else {
            bail!("Rancher runs on Rancher Desktop: install it first (Containers and Rancher → Install Rancher Desktop), start it once, then try again");
        };
        if rd(&ctx, &cli, &["info"], false).await.is_err() {
            start_rancher_desktop(&ctx, &cli).await?;
        }
        // Always the latest Rancher, then the container as the guide runs it.
        rd(&ctx, &cli, &["pull", RANCHER_IMAGE], true).await?;
        let filter = format!("name=^{RANCHER_CONTAINER}$");
        let exists = rd(&ctx, &cli, &["ps", "-a", "--filter", &filter, "--format", "{{.Names}}"], false).await?;
        if exists.trim().is_empty() {
            rd(
                &ctx,
                &cli,
                &["run", "--privileged", "-d", "--restart=always", "--name", RANCHER_CONTAINER, "-p", "8080:80", "-p", "8443:443", RANCHER_IMAGE],
                true,
            )
            .await?;
        } else {
            rd(&ctx, &cli, &["start", RANCHER_CONTAINER], true).await?;
        }
        // Rancher prints the password once it is up: a minute or two.
        let mut password = None;
        for _ in 0..60 {
            let log = rd(&ctx, &cli, &["logs", RANCHER_CONTAINER], false).await.unwrap_or_default();
            password = bootstrap_password(&log);
            if password.is_some() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        }
        let login = match password {
            Some(p) => format!("log in as `admin` with the bootstrap password `{p}`"),
            None => format!("log in as `admin` once it's up; the bootstrap password appears in `{cli} logs {RANCHER_CONTAINER}` (Bootstrap Password:)"),
        };
        Ok(Output::Done(format!(
            "Rancher runs on Rancher Desktop: open {RANCHER_URL} (accept the self-signed certificate) and {login}. For testing only. Rancher's docs: https://ranchermanager.docs.rancher.com/"
        )))
    });
    reg.already_done(RUN_RANCHER.id, |ctx, _| async move {
        let cli = rd_cli()?;
        let filter = format!("name=^{RANCHER_CONTAINER}$");
        let running = rd(&ctx, &cli, &["ps", "--filter", &filter, "--format", "{{.Names}}"], false).await.ok()?;
        if running.trim().is_empty() {
            return None;
        }
        let log = rd(&ctx, &cli, &["logs", RANCHER_CONTAINER], false).await.unwrap_or_default();
        // The bootstrap password only works until the first login, where
        // Rancher asks for a new one: most likely that's the one to know.
        let first = bootstrap_password(&log)
            .map(|p| format!(" (not logged in yet? The bootstrap password `{p}` works until the first login)"))
            .unwrap_or_default();
        Some(format!(
            "Rancher is already running: {RANCHER_URL}, user `admin`, with the password you set at the first login. Forgot it? Ask to reset the Rancher password: Reset Rancher password gives admin a new one{first}"
        ))
    });
    reg.action(RESET_RANCHER_PASSWORD, |ctx, _| async move {
        let Some(cli) = rd_cli() else {
            bail!("Rancher runs on Rancher Desktop, which isn't installed: see Install Rancher Desktop");
        };
        let filter = format!("name=^{RANCHER_CONTAINER}$");
        let running = rd(&ctx, &cli, &["ps", "--filter", &filter, "--format", "{{.Names}}"], false).await.unwrap_or_default();
        if running.trim().is_empty() {
            bail!("Rancher isn't running: use Run Rancher (single node) first");
        }
        let out = rd(&ctx, &cli, &["exec", RANCHER_CONTAINER, "reset-password"], false).await?;
        let Some(password) = reset_password(&out) else {
            bail!("reset-password ran, but its output had no new password:\n{}", yaist_core::last_lines(&out, 5));
        };
        Ok(Output::Done(format!(
            "Rancher has a new password: log in at {RANCHER_URL} as `admin` with `{password}`. The old one no longer works; you can change it in Rancher (your user menu → Account & API Keys)."
        )))
    });
    reg.shell(RESET_RANCHER_PASSWORD.id, |_, _| {
        vec![
            "export PATH=\"$HOME/.rd/bin:$PATH\" DOCKER_HOST=\"unix://$HOME/.rd/docker.sock\"   # Rancher Desktop's tools".into(),
            format!("docker exec {RANCHER_CONTAINER} reset-password   # prints the new password for admin"),
        ]
    });
    reg.shell(RUN_RANCHER.id, |_, _| {
        vec![
            "export PATH=\"$HOME/.rd/bin:$PATH\" DOCKER_HOST=\"unix://$HOME/.rd/docker.sock\"   # Rancher Desktop's tools".into(),
            "rdctl start   # when Rancher Desktop isn't running; wait until it's ready".into(),
            format!("docker pull {RANCHER_IMAGE}   # nerdctl with the containerd engine"),
            format!("docker run --privileged -d --restart=always --name {RANCHER_CONTAINER} -p 8080:80 -p 8443:443 {RANCHER_IMAGE}"),
            format!("docker logs {RANCHER_CONTAINER} 2>&1 | grep 'Bootstrap Password:'"),
            format!("xdg-open {RANCHER_URL}"),
        ]
    });
    reg.action(CREATE, |ctx, args| async move {
        let p = preset(args.str("image"));
        let name = args.opt_str("name").unwrap_or(p.name);
        if !installed() {
            packages::install_rpms(&ctx, RPMS).await?;
            if ctx.distro.transactional {
                bail!("distrobox and podman were installed into a new snapshot; reboot, then create the box");
            }
        }
        if boxes(&ctx).await?.iter().any(|b| b.name == name) {
            bail!("there is already a box called {name}; pick another name");
        }
        ctx.run(&[DISTROBOX, "create", "--yes", "--image", p.image, "--name", name]).await?;
        // The first start sets the box up (user, packages); doing it now
        // means it opens straight away later and apps can be exported.
        ctx.run(&[DISTROBOX, "enter", "--no-tty", name, "--", "true"]).await?;
        Ok(Output::Done(format!("Created the box {name} with {}", p.label)))
    });
    reg.action(ENTER, |ctx, args| async move { enter(&ctx, args.str("name"), None).await });
    reg.action(PACKAGER_BOX, |ctx, _| async move { packager_box(&ctx).await });
    reg.action(FIRST_IMAGE, |ctx, _| async move {
        if !installed() || !boxes(&ctx).await?.iter().any(|b| b.name == PACKAGER) {
            bail!("your first image is built from the packager box: use Packager box first");
        }
        enter(&ctx, PACKAGER, Some(&first_image_script())).await
    });
    reg.shell(PACKAGER_BOX.id, |_, _| {
        vec![
            format!("distrobox create --yes --image {} --name {PACKAGER}", preset("tumbleweed").image),
            format!("distrobox enter {PACKAGER} -- sudo zypper --non-interactive install -t pattern {PACKAGER_PATTERN}"),
            format!("distrobox enter {PACKAGER} -- sudo zypper --non-interactive install {}", PACKAGER_RPMS.join(" ")),
        ]
    });
    reg.shell(FIRST_IMAGE.id, |_, _| {
        vec![
            format!("distrobox enter {PACKAGER}"),
            format!("osc branch -c {} {}   # asks for your openSUSE account the first time", IMAGE_TEMPLATE.0, IMAGE_TEMPLATE.1),
        ]
    });
    reg.action(EXPORT_APP, |ctx, args| async move {
        let (name, app) = (args.str("name"), args.str("app"));
        ctx.run(&[DISTROBOX, "enter", "--no-tty", name, "--", "distrobox-export", "--app", app]).await?;
        Ok(Output::Done(format!("{app} from {name} is now in the app menu")))
    });
    reg.action(UPGRADE, |ctx, args| async move {
        ctx.run(&[DISTROBOX, "upgrade", args.str("name")]).await?;
        Ok(Output::Done(format!("Updated the box {}", args.str("name"))))
    });
    reg.action(REMOVE, |ctx, args| async move {
        let name = args.str("name");
        ctx.run(&[DISTROBOX, "rm", "--force", name]).await?;
        remove_stale_launchers(name);
        Ok(Output::Done(format!("Removed the box {name}; your files in the home directory are still there")))
    });

    reg.shell(OVERVIEW.id, |_, _| vec!["distrobox list".into()]);
    reg.shell(CLEAN_UP.id, |_, _| {
        vec!["podman ps --all --filter label=manager=distrobox --format '{{.Names}} {{.State}} {{.StartedAt}} {{.ExitedAt}}'   # last start and stop"
            .into()]
    });
    reg.shell(INSTALL.id, |_, d| vec![install_cmd(d)]);
    reg.shell(CREATE.id, |a, _| {
        let p = preset(a.str("image"));
        let name = sq(a.opt_str("name").unwrap_or(p.name));
        vec![format!("distrobox create --yes --image {} --name {name}", p.image), format!("distrobox enter --no-tty {name} -- true")]
    });
    reg.shell(ENTER.id, |a, _| vec![format!("distrobox enter {}", sq(a.str("name")))]);
    reg.shell(EXPORT_APP.id, |a, _| vec![format!("distrobox enter {} -- distrobox-export --app {}", sq(a.str("name")), sq(a.str("app")))]);
    reg.shell(UPGRADE.id, |a, _| vec![format!("distrobox upgrade {}", sq(a.str("name")))]);
    reg.shell(REMOVE.id, |a, _| vec![format!("distrobox rm --force {}", sq(a.str("name")))]);
}

/// Whether a desktop file was exported from box `name`: its Exec line runs
/// `distrobox-enter -n NAME`, as `distrobox-export --app` writes it.
fn exported_from(desktop: &str, name: &str) -> bool {
    desktop.lines().filter_map(|l| l.strip_prefix("Exec=")).any(|exec| {
        let words: Vec<&str> = exec.split_whitespace().collect();
        words.first().is_some_and(|w| w.ends_with("distrobox-enter")) && words.windows(2).any(|w| w[0] == "-n" && w[1] == name)
    })
}

/// `distrobox rm` (1.8.2) leaves the menu entries of exported apps behind;
/// takes out the ones that start the removed box.
fn remove_stale_launchers(name: &str) {
    let Some(home) = std::env::var_os("HOME") else { return };
    let dir = Path::new(&home).join(".local/share/applications");
    let Ok(entries) = std::fs::read_dir(&dir) else { return };
    let prefix = format!("{name}-");
    for e in entries.flatten() {
        let file = e.file_name().to_string_lossy().into_owned();
        if file.starts_with(&prefix) && file.ends_with(".desktop") && std::fs::read_to_string(e.path()).is_ok_and(|t| exported_from(&t, name)) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

fn installed() -> bool {
    Path::new(DISTROBOX).exists() && Path::new(PODMAN).exists()
}

fn install_cmd(d: &Distro) -> String {
    if d.transactional {
        "sudo transactional-update --continue pkg install distrobox podman".into()
    } else {
        "sudo zypper install distrobox podman".into()
    }
}

#[derive(Debug, PartialEq)]
struct Box_ {
    name: String,
    status: String,
    image: String,
}

/// Parses `distrobox list --no-color`:
/// `ID           | NAME       | STATUS        | IMAGE`.
fn parse_list(out: &str) -> Vec<Box_> {
    out.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split('|').map(str::trim).collect();
            (f.len() >= 4 && f[0] != "ID" && !f[1].is_empty()).then(|| Box_ { name: f[1].into(), status: f[2].into(), image: f[3].into() })
        })
        .collect()
}

async fn boxes(ctx: &Context) -> Result<Vec<Box_>> {
    Ok(parse_list(&ctx.read_ok(&[DISTROBOX, "list", "--no-color"], &[0]).await?))
}

/// The preset an image came from, for a friendlier name in the table.
fn label_of(image: &str) -> &str {
    let bare = image.trim_start_matches("docker://");
    PRESETS.iter().find(|p| p.image == bare).map_or("", |p| p.label)
}

/// "Up 3 hours" is running, "Exited (0) 2 days ago" or "Created" is not.
fn state_of(status: &str) -> &'static str {
    if status.starts_with("Up") {
        "running"
    } else {
        "stopped"
    }
}

async fn overview(ctx: &Context) -> Result<Output> {
    if !installed() {
        let missing: Vec<&str> =
            [("distrobox", DISTROBOX), ("podman", PODMAN)].iter().filter(|(_, path)| !Path::new(path).exists()).map(|&(n, _)| n).collect();
        return Ok(Output::Text(format!(
            "{} not installed. Boxes need distrobox and podman: use Install distrobox, or Create box, which installs them first.",
            if missing.len() == 1 { format!("{} is", missing[0]) } else { "distrobox and podman are".into() }
        )));
    }
    let list = boxes(ctx).await?;
    let used = last_used(ctx).await;
    let now = now();
    let mut rows: Vec<(Used, Vec<String>)> = list
        .into_iter()
        .map(|b| {
            let u = used.get(&b.name).copied().unwrap_or(if state_of(&b.status) == "running" { Used::Now } else { Used::Unknown });
            let label = label_of(&b.image).to_owned();
            (u, vec![b.name, label, state_of(&b.status).into(), u.describe(now), b.image])
        })
        .collect();
    // Most recently used first; the order of `Used` is oldest first.
    rows.sort_by_key(|r| std::cmp::Reverse(r.0));
    let mut t = Table::new(&[("name", "Box"), ("distribution", "Distribution"), ("state", "State"), ("used", "Last used"), ("image", "Image")])
        .essential(&["name", "distribution", "used"]);
    for (_, row) in rows {
        t.push(row);
    }
    if t.rows.is_empty() {
        return Ok(Output::Text("You have no boxes yet. Use Create box to run another distribution next to openSUSE.".into()));
    }
    Ok(Output::Table(t))
}

/// When a box was last used, from podman's start and stop times. Ordered
/// from the longest unused to in use now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Used {
    /// Created but never started.
    Never,
    /// podman doesn't say (another engine, an odd timestamp).
    Unknown,
    /// Last started or stopped at this Unix time.
    At(i64),
    /// Running now.
    Now,
}

impl Used {
    /// Seconds since the last use, for the stopped ones.
    fn idle(self, now: i64) -> Option<i64> {
        match self {
            Used::At(t) => Some((now - t).max(0)),
            _ => None,
        }
    }

    fn describe(self, now: i64) -> String {
        match self {
            Used::Never => "never".into(),
            Used::Unknown => String::new(),
            Used::Now => "running now".into(),
            Used::At(_) => ago(self.idle(now).unwrap_or(0)),
        }
    }

    /// Worth offering for clean-up: never started or long unused.
    fn unused(self, now: i64) -> bool {
        self == Used::Never || self.idle(now).is_some_and(|s| s >= UNUSED_DAYS * DAY)
    }
}

const DAY: i64 = 24 * 3600;

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// "5 minutes ago", "3 days ago", "4 months ago", "over a year ago".
fn ago(secs: i64) -> String {
    let plural = |n: i64, unit: &str| format!("{n} {unit}{} ago", if n == 1 { "" } else { "s" });
    match secs {
        s if s < 60 => "just now".into(),
        s if s < 3600 => plural(s / 60, "minute"),
        s if s < DAY => plural(s / 3600, "hour"),
        s if s < 60 * DAY => plural(s / DAY, "day"),
        s if s < 365 * DAY => plural(s / (30 * DAY), "month"),
        s => plural(s / (365 * DAY), "year"),
    }
}

/// Parses `podman ps --all --format '{{.Names}}\t{{.State}}\t{{.StartedAt}}\t{{.ExitedAt}}'`.
/// The later of the two times counts: after a crash or a reboot podman
/// keeps the old stop time. Times before 2000 are podman's "never" (year 1).
fn parse_used(out: &str) -> HashMap<String, Used> {
    const Y2000: i64 = 946_684_800;
    out.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').map(str::trim).collect();
            let [name, state, started, exited] = f[..] else { return None };
            let latest = [started, exited].iter().filter_map(|t| t.parse::<i64>().ok()).filter(|&t| t > Y2000).max();
            let used = match (state, latest) {
                ("running", _) => Used::Now,
                (_, Some(t)) => Used::At(t),
                ("created", None) => Used::Never,
                _ => Used::Unknown,
            };
            (!name.is_empty()).then(|| (name.to_owned(), used))
        })
        .collect()
}

/// When each distrobox box was last used; empty when podman can't tell.
async fn last_used(ctx: &Context) -> HashMap<String, Used> {
    let format = "{{.Names}}\t{{.State}}\t{{.StartedAt}}\t{{.ExitedAt}}";
    let out = ctx.read_ok(&[PODMAN, "ps", "--all", "--filter", "label=manager=distrobox", "--format", format], &[0]).await.unwrap_or_default();
    parse_used(&out)
}

async fn clean_up(ctx: &Context) -> Result<Output> {
    if !installed() {
        return Ok(Output::Text("Nothing to clean up: distrobox isn't installed, so there are no boxes.".into()));
    }
    let list = boxes(ctx).await?;
    let used = last_used(ctx).await;
    let now = now();
    let mut stale: Vec<(Used, Box_)> =
        list.into_iter().filter_map(|b| used.get(&b.name).copied().filter(|u| u.unused(now)).map(|u| (u, b))).collect();
    if stale.is_empty() {
        return Ok(Output::Text(format!("Nothing to clean up: every box was used in the last {} months.", UNUSED_DAYS / 30)));
    }
    stale.sort_by_key(|s| s.0);
    let mut t = Table::new(&[("name", "Box"), ("reason", "Why"), ("distribution", "Distribution"), ("image", "Image"), (OFFERS, "")])
        .essential(&["name", "reason"]);
    for (u, b) in stale {
        let reason = match u {
            Used::Never => "created, never started".to_owned(),
            _ => format!("last used {}", u.describe(now)),
        };
        let label = label_of(&b.image).to_owned();
        t.push(vec![b.name, reason, label, b.image, REMOVE.id.to_owned()]);
    }
    Ok(Output::Table(t))
}

/// Terminal programs and how each takes a command, in the order tried:
/// xdg-terminal-exec honours the user's own choice where it is set up.
const TERMINALS: &[(&str, &[&str])] = &[
    ("/usr/bin/xdg-terminal-exec", &[]),
    ("/usr/bin/ptyxis", &["--"]),
    ("/usr/bin/kgx", &["--"]),
    ("/usr/bin/gnome-terminal", &["--"]),
    ("/usr/bin/konsole", &["-e"]),
    ("/usr/bin/xfce4-terminal", &["-x"]),
    ("/usr/bin/xterm", &["-e"]),
];

/// Opens a terminal window running `distrobox enter NAME`, or says what to
/// type when there is no desktop session (the TUI over SSH) or no terminal.
/// With `script`, a fixed shell script of YAiST's runs in the box first
/// (then an interactive shell).
async fn enter(ctx: &Context, name: &str, script: Option<&str>) -> Result<Output> {
    let cmd = format!("distrobox enter {}", sq(name));
    if !installed() {
        bail!("distrobox is not installed; use Install distrobox first");
    }
    if !boxes(ctx).await?.iter().any(|b| b.name == name) {
        bail!("there is no box called {name}");
    }
    let desktop = std::env::var_os("WAYLAND_DISPLAY").is_some() || std::env::var_os("DISPLAY").is_some();
    let terminal = TERMINALS.iter().find(|(path, _)| Path::new(path).exists());
    let (true, Some((term, flags))) = (desktop, terminal) else {
        return Ok(Output::Text(format!("Run this in a terminal to work in the box:\n\n    {cmd}")));
    };
    // Like the browser, the terminal keeps the environment (display, session
    // bus); the box name is validated.
    let mut argv = vec![DISTROBOX, "enter", name];
    if let Some(script) = script {
        argv.extend(["--", "bash", "-lc", script]);
    }
    tokio::process::Command::new(term)
        .args(flags.iter())
        .args(&argv)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| anyhow::anyhow!("could not start {term}: {e}; run {cmd} in a terminal"))?;
    Ok(Output::Done(format!("Opened a terminal in the box {name} ({cmd})")))
}

/// Creates the packager box (distrobox first if needed) or completes an
/// existing one, then installs the packaging tools in it.
async fn packager_box(ctx: &Context) -> Result<Output> {
    if !installed() {
        packages::install_rpms(ctx, RPMS).await?;
        if ctx.distro.transactional {
            bail!("distrobox and podman were installed into a new snapshot; reboot, then use Packager box again");
        }
    }
    let p = preset("tumbleweed");
    let existed = boxes(ctx).await?.iter().any(|b| b.name == PACKAGER);
    if !existed {
        ctx.run(&[DISTROBOX, "create", "--yes", "--image", p.image, "--name", PACKAGER]).await?;
    }
    let zypper = |args: &[&str]| {
        let mut argv = vec![DISTROBOX, "enter", "--no-tty", PACKAGER, "--", "sudo", "zypper", "--non-interactive"];
        argv.extend_from_slice(args);
        argv.into_iter().map(str::to_owned).collect::<Vec<_>>()
    };
    for argv in [zypper(&["install", "-t", "pattern", PACKAGER_PATTERN]), zypper(&[&["install"], PACKAGER_RPMS].concat())] {
        let argv: Vec<&str> = argv.iter().map(String::as_str).collect();
        ctx.run(&argv).await?;
    }
    let how = if existed { "Completed the box" } else { "Created the box" };
    Ok(Output::Done(format!(
        "{how} {PACKAGER} (Tumbleweed) with osc, git-obs, the osc services and openSUSE-release-tools. Open a terminal in it (Open terminal on its row), or start with Your first image; osc asks for your openSUSE account the first time"
    )))
}

/// What the first-image terminal runs: branch the Tumbleweed minimal
/// template into the user's home project, check it out, and say what next.
fn first_image_script() -> String {
    let (project, package) = IMAGE_TEMPLATE;
    format!(
        "echo '== Your first image: the Tumbleweed minimal template, in your home project =='; \
echo 'osc asks for your openSUSE account the first time.'; echo; \
osc branch -c {project} {package} && cd home:*:branches:{project}/{package} && {{ echo; \
echo 'This is your copy. Change the .kiwi file (packages, users, the image name), then: osc commit'; \
echo 'The Build Service builds it; osc results shows how far it got, and the image is published in your home project.'; }}; \
exec bash -l"
    )
}

#[cfg(test)]
mod tests {

    #[test]
    fn rancher_reset_password() {
        let out = "W1204 10:41:02.123 warnings.go:70] something\nNew password for default admin user (user-x7k2p):\nq8Zr-2mYvT9pLw4sKd1c\n";
        assert_eq!(super::reset_password(out).as_deref(), Some("q8Zr-2mYvT9pLw4sKd1c"));
        assert_eq!(super::reset_password("error: no such user"), None);
    }

    #[test]
    fn rancher_bootstrap_password() {
        let log = "2026/12/03 14:01:02 [INFO] Rancher version v2.13.1\n2026/12/03 14:01:40 [INFO] Bootstrap Password: k8s-pw-1234abcd\n";
        assert_eq!(super::bootstrap_password(log).as_deref(), Some("k8s-pw-1234abcd"));
        assert_eq!(super::bootstrap_password("starting..."), None);
    }

    use super::*;

    #[test]
    fn presets_use_fixed_tags_and_valid_names() {
        for p in PRESETS {
            assert!(!p.image.ends_with(":latest") || p.key == "tumbleweed", "{}: use a release tag", p.key);
            assert!(!p.image.contains("leap:latest"), "{}", p.key);
            assert!(validate::box_name(p.name).is_ok(), "{}", p.name);
            assert_eq!(p.key, p.key.to_ascii_lowercase(), "choices are matched in lowercase");
        }
        assert_eq!(PRESET_KEYS.len(), PRESETS.len());
        assert_eq!(preset("fedora").image, "quay.io/fedora/fedora-toolbox:45");
    }

    #[test]
    fn parses_distrobox_list() {
        let out = "ID           | NAME                 | STATUS             | IMAGE                         \n\
                   2c1f4a7b9e0d | tumbleweed           | Up 3 minutes       | registry.opensuse.org/opensuse/tumbleweed:latest\n\
                   8d0e3f2a1b4c | ubuntu-24-04         | Exited (0) 2 days ago | quay.io/toolbx/ubuntu-toolbox:24.04\n";
        let b = parse_list(out);
        assert_eq!(b.len(), 2);
        assert_eq!(
            b[0],
            Box_ { name: "tumbleweed".into(), status: "Up 3 minutes".into(), image: "registry.opensuse.org/opensuse/tumbleweed:latest".into() }
        );
        assert_eq!(state_of(&b[0].status), "running");
        assert_eq!(state_of(&b[1].status), "stopped");
        assert_eq!(label_of(&b[1].image), "Ubuntu 24.04 LTS");
        assert_eq!(label_of("docker.io/library/alpine:latest"), "");
        assert!(parse_list("").is_empty());
    }

    #[test]
    fn last_used_takes_the_later_time() {
        // From a real machine: a crash left get-o-o's stop time before its
        // last start; sc was never started; wordpress has no stop time.
        let out = "osc\texited\t1796308439\t1796334549\n\
                   get-o-o\texited\t1777900630\t1763740395\n\
                   sc\tcreated\t-62135596800\t-62135596800\n\
                   wordpress\texited\t1781867972\t-62135596800\n\
                   tw\trunning\t1796334549\t-62135596800\n";
        let u = parse_used(out);
        assert_eq!(u["osc"], Used::At(1796334549));
        assert_eq!(u["get-o-o"], Used::At(1777900630));
        assert_eq!(u["sc"], Used::Never);
        assert_eq!(u["wordpress"], Used::At(1781867972));
        assert_eq!(u["tw"], Used::Now);
        assert!(parse_used("").is_empty());

        let now = 1796334549 + 3600;
        assert_eq!(u["osc"].describe(now), "1 hour ago");
        assert!(!u["osc"].unused(now) && !u["tw"].unused(now));
        assert!(u["sc"].unused(now) && u["get-o-o"].unused(now) && u["wordpress"].unused(now));
        assert!(Used::Never < Used::At(1) && Used::At(1) < Used::At(2) && Used::At(2) < Used::Now);
    }

    #[test]
    fn ago_reads_naturally() {
        assert_eq!(ago(5), "just now");
        assert_eq!(ago(120), "2 minutes ago");
        assert_eq!(ago(DAY), "1 day ago");
        assert_eq!(ago(45 * DAY), "45 days ago");
        assert_eq!(ago(100 * DAY), "3 months ago");
        assert_eq!(ago(800 * DAY), "2 years ago");
    }

    #[test]
    fn finds_launchers_exported_from_a_box() {
        let desktop = "[Desktop Entry]\nName=XTerm  (on tw)\nExec=/usr/bin/distrobox-enter  -n tw  --   xterm\nType=Application\n";
        assert!(exported_from(desktop, "tw"));
        assert!(!exported_from(desktop, "tw2"));
        assert!(!exported_from("[Desktop Entry]\nExec=xterm -n tw\n", "tw"));
    }
}
