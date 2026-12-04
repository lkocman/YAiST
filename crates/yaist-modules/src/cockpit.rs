//! Cockpit: manage this computer in a browser or in the Cockpit Client.
//! Cockpit itself (the `cockpit` pattern) listens on port 9090 through
//! cockpit.socket; the firewall keeps that port to this computer unless the
//! user opens it, which YAiST advises against. The Cockpit Client comes
//! from Flathub, or as the launcher in the `cockpit_client` pattern for
//! those who don't use Flatpak; never both, which would only confuse. Both
//! show this computer through the local socket (`cockpit-client
//! --external-ws`, as the launcher does), with no SSH and no open port;
//! the client reaches other computers over SSH.

use std::path::Path;

use anyhow::{bail, Result};
use yaist_core::cockpit::root_may_log_in;
use yaist_core::{ActionSpec, Context, ModuleSpec, Output, Param, Registry, Risk};

use crate::{firewall, flatpak, helper, packages, systemd};

/// The packages that pull in the patterns (`pattern:cockpit`,
/// `pattern:cockpit_client`), the same on Leap 16 and Tumbleweed.
const PATTERN: &str = "patterns-cockpit";
const CLIENT_PATTERN: &str = "patterns-cockpit-client";
const COCKPIT: &str = "cockpit";
const LAUNCHER: &str = "/usr/bin/cockpit-client-launcher";
const SOCKET: &str = "cockpit.socket";
/// firewalld's service for Cockpit (port 9090/tcp).
const FW_SERVICE: &str = "cockpit";
const CLIENT_APP: &str = "org.cockpit_project.CockpitClient";
const URL: &str = "https://localhost:9090";
/// Where the client finds the local Cockpit (plain HTTP is fine on
/// localhost), as cockpit-client-launcher does.
const LOCAL_WS: &str = "--external-ws=http://127.0.0.1:9090/";
const DISALLOWED: &str = "/etc/cockpit/disallowed-users";
const DOCS: &str = "https://cockpit-project.org/guide/latest/";

const OVERVIEW: ActionSpec = ActionSpec {
    id: "cockpit.overview",
    title: "Cockpit",
    description: "Show whether Cockpit is installed and turned on (cockpit.socket), which Cockpit Client there is (Flatpak or the launcher), whether root may log in, whether the firewall lets other computers reach it, and the address to open (https://localhost:9090).",
    risk: Risk::Read,
    params: &[],
};

const INSTALL: ActionSpec = ActionSpec {
    id: "cockpit.install",
    title: "Install Cockpit",
    description: "Install Cockpit (the cockpit pattern), turn it on (cockpit.socket) and set whether root may log in. client: flatpak installs the Cockpit Client from Flathub (recommended), launcher the cockpit_client pattern's launcher instead, for those who don't use Flatpak, none neither. root_login: deny (recommended: log in with your own account, which uses sudo) or allow. Cockpit stays reachable from this computer only; the firewall isn't opened.",
    risk: Risk::Change,
    params: &[
        Param::choice("client", &["flatpak", "launcher", "none"], "flatpak: the Cockpit Client from Flathub (recommended); launcher: the cockpit_client pattern, without Flatpak")
            .default("flatpak"),
        Param::choice("root_login", &["deny", "allow"], "Whether root may log in to Cockpit; deny is safer: your own account uses sudo").default("deny"),
    ],
};

const OPEN: ActionSpec = ActionSpec {
    id: "cockpit.open",
    title: "Open Cockpit",
    description: "Open Cockpit for this computer: in the Cockpit Client when it is installed (Flatpak or the launcher), otherwise https://localhost:9090 in the browser. Needs Cockpit turned on.",
    risk: Risk::Change,
    params: &[],
};

const TURN_ON: ActionSpec = ActionSpec {
    id: "cockpit.turn_on",
    title: "Turn on",
    description: "Start Cockpit and start it at boot (enables cockpit.socket; Cockpit itself runs only while someone uses it).",
    risk: Risk::Change,
    params: &[],
};

const TURN_OFF: ActionSpec = ActionSpec {
    id: "cockpit.turn_off",
    title: "Turn off",
    description: "Stop Cockpit and don't start it at boot (disables cockpit.socket). Cockpit stays installed.",
    risk: Risk::Change,
    params: &[],
};

const ROOT_LOGIN: ActionSpec = ActionSpec {
    id: "cockpit.root_login",
    title: "Root login",
    description: "Allow or deny logging in to Cockpit as root (the root line in /etc/cockpit/disallowed-users). deny is the default and safer: log in with your own account, which can use sudo.",
    risk: Risk::Change,
    params: &[Param::choice("root_login", &["deny", "allow"], "deny: root may not log in (safer); allow: root may")],
};

const OPEN_FIREWALL: ActionSpec = ActionSpec {
    id: "cockpit.open_firewall",
    title: "Allow from the network",
    description: "Let other computers reach Cockpit: allows firewalld's cockpit service (port 9090) in the default zone. Not recommended: anyone on the network can then try passwords against the full administration of this computer. Prefer the Cockpit Client, which reaches other computers over SSH; if you open it, use strong passwords, deny root login and, on untrusted networks, don't.",
    risk: Risk::Dangerous,
    params: &[],
};

const CLOSE_FIREWALL: ActionSpec = ActionSpec {
    id: "cockpit.close_firewall",
    title: "Only this computer",
    description: "Keep Cockpit to this computer: removes firewalld's cockpit service from every zone that allows it. Cockpit keeps working on https://localhost:9090.",
    risk: Risk::Change,
    params: &[],
};

pub fn register(reg: &mut Registry) {
    reg.module(ModuleSpec {
        id: "cockpit",
        title: "Cockpit",
        tagline: "Manage this computer in the browser or the Cockpit Client",
        overview: OVERVIEW.id,
        row_actions: &[],
        overview_needs_admin: false,
    });

    reg.action(OVERVIEW, |ctx, _| async move { overview(&ctx).await });

    reg.action(INSTALL, |ctx, args| async move {
        let client = args.str("client");
        let allow_root = args.str("root_login") == "allow";
        let mut rpms = vec![PATTERN];
        if client == "launcher" {
            rpms.push(CLIENT_PATTERN);
        }
        packages::install_rpms(&ctx, &rpms).await?;
        helper::run(&ctx, &["cockpit-root-login", if allow_root { "allow" } else { "deny" }]).await?;
        if client == "flatpak" && !flatpak::app_installed(&ctx, CLIENT_APP).await {
            flatpak::install(&ctx, flatpak::FLATHUB, CLIENT_APP).await?;
        }
        let root = if allow_root { "root may log in too" } else { "log in with your own account (root may not)" };
        let open = match client {
            "flatpak" => "Open it with Open Cockpit or the Cockpit Client in your applications menu".to_owned(),
            "launcher" => "Open it with Open Cockpit or the Cockpit launcher in your applications menu".to_owned(),
            _ => format!("Open {URL} in your browser"),
        };
        if ctx.distro.transactional {
            return Ok(Output::Done(format!(
                "Installed Cockpit into a new snapshot; reboot, then use Turn on. {open}; {root}. Only this computer can reach it."
            )));
        }
        systemd::enable(&ctx, SOCKET, true).await?;
        Ok(Output::Done(format!("Cockpit is installed and on. {open}; {root}. Only this computer can reach it. Guide: {DOCS}")))
    });
    reg.already_done(INSTALL.id, |ctx, args| async move {
        let installed = packages::rpm_installed(&ctx, &[COCKPIT]).await?.first().copied()?;
        let client_ok = match args.str("client") {
            "flatpak" => flatpak::app_installed(&ctx, CLIENT_APP).await,
            "launcher" => Path::new(LAUNCHER).exists(),
            _ => true,
        };
        let root_ok = root_may_log_in(&std::fs::read_to_string(DISALLOWED).unwrap_or_default()) == (args.str("root_login") == "allow");
        let on = systemd::file_state(&ctx, SOCKET).await.is_ok_and(|s| s == "enabled");
        (installed && client_ok && root_ok && on).then(|| "Cockpit is already installed and set up like this".to_owned())
    });

    reg.action(OPEN, |ctx, _| async move { open(&ctx).await });

    reg.action(TURN_ON, |ctx, _| async move {
        if !cockpit_installed(&ctx).await {
            bail!("Cockpit isn't installed: use Install Cockpit first");
        }
        systemd::enable(&ctx, SOCKET, true).await?;
        Ok(Output::Done(format!("Cockpit is on: {URL}")))
    });
    reg.already_done(TURN_ON.id, |ctx, _| async move {
        systemd::file_state(&ctx, SOCKET).await.ok().filter(|s| s == "enabled").map(|_| format!("Cockpit is already on: {URL}"))
    });

    reg.action(TURN_OFF, |ctx, _| async move {
        systemd::disable(&ctx, SOCKET, true).await?;
        Ok(Output::Done("Cockpit is off; it stays installed, Turn on starts it again".into()))
    });
    reg.already_done(TURN_OFF.id, |ctx, _| async move {
        match systemd::file_state(&ctx, SOCKET).await {
            Ok(s) if s == "enabled" => None,
            _ => Some("Cockpit is already off".to_owned()),
        }
    });

    reg.action(ROOT_LOGIN, |ctx, args| async move {
        let allow = args.str("root_login") == "allow";
        helper::run(&ctx, &["cockpit-root-login", if allow { "allow" } else { "deny" }]).await?;
        Ok(Output::Done(if allow {
            "root may log in to Cockpit now. Keep the root password strong, and the firewall closed".into()
        } else {
            "root may no longer log in to Cockpit; log in with your own account, which can use sudo".into()
        }))
    });
    reg.already_done(ROOT_LOGIN.id, |_, args| async move {
        let allow = args.str("root_login") == "allow";
        (root_may_log_in(&std::fs::read_to_string(DISALLOWED).unwrap_or_default()) == allow)
            .then(|| format!("root {} log in to Cockpit already", if allow { "may" } else { "may not" }))
    });

    reg.action(OPEN_FIREWALL, |ctx, _| async move {
        let zone = firewall::allow_service(&ctx, None, FW_SERVICE).await?;
        let root = if root_may_log_in(&std::fs::read_to_string(DISALLOWED).unwrap_or_default()) {
            " root may log in: consider Root login → deny."
        } else {
            ""
        };
        Ok(Output::Done(format!(
            "Other computers in zone {zone} can reach Cockpit on port 9090 now. Anyone there can try passwords: keep them strong, and use Only this computer when you no longer need it.{root}"
        )))
    });
    reg.already_done(OPEN_FIREWALL.id, |ctx, _| async move {
        let zones = firewall::zones_allowing(&ctx, FW_SERVICE, false).await.ok()?;
        (!zones.is_empty()).then(|| format!("The firewall already lets other computers reach Cockpit (zone {})", zones.join(", ")))
    });

    reg.action(CLOSE_FIREWALL, |ctx, _| async move {
        let zones = firewall::remove_service_everywhere(&ctx, FW_SERVICE).await?;
        Ok(Output::Done(if zones.is_empty() {
            "The firewall already kept Cockpit to this computer".into()
        } else {
            format!("Cockpit is reachable from this computer only again (closed in zone {})", zones.join(", "))
        }))
    });
    reg.already_done(CLOSE_FIREWALL.id, |ctx, _| async move {
        let zones = firewall::zones_allowing(&ctx, FW_SERVICE, false).await.ok()?;
        zones.is_empty().then(|| "Only this computer can reach Cockpit already".to_owned())
    });

    reg.shell(OVERVIEW.id, |_, _| {
        vec![
            "rpm -q cockpit".into(),
            format!("systemctl is-enabled {SOCKET}"),
            format!("flatpak info --user {CLIENT_APP}"),
            format!("cat {DISALLOWED}"),
            "firewall-cmd --list-services".into(),
        ]
    });
    reg.shell(INSTALL.id, |a, d| {
        let mut rpms = PATTERN.to_owned();
        if a.str("client") == "launcher" {
            rpms.push_str(&format!(" {CLIENT_PATTERN}"));
        }
        let mut cmds = vec![if d.transactional {
            format!("sudo transactional-update --continue pkg install {rpms}")
        } else {
            format!("sudo zypper install {rpms}")
        }];
        cmds.push(if a.str("root_login") == "allow" {
            format!("sudo sed -i '/^root$/d' {DISALLOWED}   # root may log in")
        } else {
            format!("sudo sh -c 'grep -qx root {DISALLOWED} || echo root >> {DISALLOWED}'   # root may not log in")
        });
        if a.str("client") == "flatpak" {
            cmds.push(format!("flatpak install --user flathub {CLIENT_APP}"));
        }
        cmds.push(format!("sudo systemctl enable --now {SOCKET}"));
        cmds
    });
    reg.shell(OPEN.id, |_, _| vec![format!("flatpak run {CLIENT_APP} {LOCAL_WS}   # or: xdg-open {URL}")]);
    reg.shell(TURN_ON.id, |_, _| vec![format!("sudo systemctl enable --now {SOCKET}")]);
    reg.shell(TURN_OFF.id, |_, _| vec![format!("sudo systemctl disable --now {SOCKET}")]);
    reg.shell(ROOT_LOGIN.id, |a, _| {
        vec![if a.str("root_login") == "allow" {
            format!("sudo sed -i '/^root$/d' {DISALLOWED}")
        } else {
            format!("sudo sh -c 'grep -qx root {DISALLOWED} || echo root >> {DISALLOWED}'")
        }]
    });
    reg.shell(OPEN_FIREWALL.id, |_, _| {
        vec![format!("sudo firewall-cmd --add-service={FW_SERVICE}"), format!("sudo firewall-cmd --permanent --add-service={FW_SERVICE}")]
    });
    reg.shell(CLOSE_FIREWALL.id, |_, _| {
        vec![format!("sudo firewall-cmd --remove-service={FW_SERVICE}"), format!("sudo firewall-cmd --permanent --remove-service={FW_SERVICE}")]
    });
}

async fn cockpit_installed(ctx: &Context) -> bool {
    packages::rpm_installed(ctx, &[COCKPIT]).await.is_some_and(|i| i.first() == Some(&true))
}

/// Which Cockpit Client there is, if any.
async fn client(ctx: &Context) -> Option<&'static str> {
    if flatpak::app_installed(ctx, CLIENT_APP).await {
        Some("flatpak")
    } else if Path::new(LAUNCHER).exists() {
        Some("launcher")
    } else {
        None
    }
}

/// Whether the user set up a one-time password for Cockpit (pam_oath, in
/// ~/.pam_oath_usersfile: `HOTP/T30/6 user - secret`).
fn two_factor(oath: &str, user: &str) -> bool {
    oath.lines().any(|l| l.split_whitespace().nth(1) == Some(user))
}

async fn overview(ctx: &Context) -> Result<Output> {
    if !cockpit_installed(ctx).await {
        return Ok(Output::Text(
            "Cockpit isn't installed. Cockpit lets you manage this computer in a browser or in the Cockpit Client: services, logs, storage, updates and a terminal. Use Install Cockpit.".into(),
        ));
    }
    let state = systemd::file_state(ctx, SOCKET).await.unwrap_or_default();
    let on = state == "enabled";
    let client = match client(ctx).await {
        Some("flatpak") => "Cockpit Client (Flatpak)".to_owned(),
        Some(_) => "Cockpit launcher (cockpit_client pattern)".to_owned(),
        None => "none: use the browser, or install the Cockpit Client from Flathub".to_owned(),
    };
    let root = if root_may_log_in(&std::fs::read_to_string(DISALLOWED).unwrap_or_default()) {
        "allowed (safer: Root login → deny)"
    } else {
        "not allowed"
    };
    // Asked without a password prompt: when firewalld won't say, the
    // Firewall module can.
    let network = match firewall::zones_allowing(ctx, FW_SERVICE, false).await {
        Ok(z) if z.is_empty() => "no, only this computer".to_owned(),
        Ok(z) => format!("yes, in zone {} (not recommended: Only this computer closes it)", z.join(", ")),
        Err(_) => "unknown (see Firewall)".to_owned(),
    };
    let user = std::env::var("USER").unwrap_or_default();
    let oath = std::env::var_os("HOME").and_then(|h| std::fs::read_to_string(Path::new(&h).join(".pam_oath_usersfile")).ok()).unwrap_or_default();
    let mut facts = vec![
        ("Cockpit".to_owned(), if on { "on".to_owned() } else { format!("installed, off ({SOCKET} {state}): use Turn on") }),
        ("Address".to_owned(), URL.to_owned()),
        ("Client".to_owned(), client),
        ("Root login".to_owned(), root.to_owned()),
        ("Reachable from the network".to_owned(), network),
    ];
    if !user.is_empty() {
        let tf = if two_factor(&oath, &user) { "set up" } else { "not set up" };
        facts.push((format!("One-time password ({user})"), tf.to_owned()));
    }
    Ok(Output::Facts(facts))
}

/// Opens the Cockpit Client, or the address in the browser. Like the
/// terminal in Containers, the client keeps the desktop's environment.
async fn open(ctx: &Context) -> Result<Output> {
    let spawn = |prog: &str, args: &[&str]| {
        tokio::process::Command::new(prog)
            .args(args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map(|_| ())
            .map_err(|e| anyhow::anyhow!("could not start {prog}: {e}; open {URL} in your browser"))
    };
    if !cockpit_installed(ctx).await {
        bail!("Cockpit isn't installed: use Install Cockpit first");
    }
    if systemd::file_state(ctx, SOCKET).await.ok().as_deref() != Some("enabled") {
        bail!("Cockpit is off: use Turn on first");
    }
    match client(ctx).await {
        Some("flatpak") => {
            spawn(flatpak::BIN, &["run", CLIENT_APP, LOCAL_WS])?;
            return Ok(Output::Done("Opened this computer in the Cockpit Client; log in with your account".into()));
        }
        Some(_) => {
            spawn(LAUNCHER, &[])?;
            return Ok(Output::Done("Opened this computer in the Cockpit launcher; log in with your account".into()));
        }
        None => {}
    }
    ctx.open_in_browser(URL).await?;
    Ok(Output::Done(format!("Opened {URL} in your browser; accept the certificate Cockpit made for itself, then log in with your account")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_factor_is_per_user() {
        let oath = "HOTP/T30/6 tux - 3a5f00112233445566778899aabbccddeeff0011\n";
        assert!(two_factor(oath, "tux"));
        assert!(!two_factor(oath, "geeko"));
        assert!(!two_factor("", "tux"));
    }
}
