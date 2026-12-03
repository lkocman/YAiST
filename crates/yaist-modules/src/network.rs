//! Network, with NetworkManager only (what openSUSE Leap 16 and Tumbleweed
//! use). Reads and changes go through nmcli as the user: NetworkManager
//! checks polkit itself, and openSUSE's standard profile asks for the
//! administrator password (kept for a few minutes) before it changes a
//! connection.
//!
//! Changes that can cut the machine off (a fixed address, DHCP, bridges)
//! run inside a NetworkManager checkpoint (D-Bus `CheckpointCreate` with a
//! rollback timeout; nmcli has no command for it). After the change YAiST
//! asks "Keep this setup?"; only *Keep* destroys the checkpoint. Any other
//! outcome rolls back: *Undo*, no answer in time, a client that went away,
//! or, if YAiST itself is gone, NetworkManager when the timeout runs out.

use std::collections::HashMap;
use std::future::Future;
use std::time::Duration;

use anyhow::{anyhow, bail, Result};
use yaist_core::ask::{self, Choice, Question};
use yaist_core::shell_quote as sq;
use yaist_core::{validate, ActionSpec, Args, Context, ModuleSpec, Output, Param, Registry, Risk, Table};
use zbus::OwnedObjectPath;

const NM: &str = "org.freedesktop.NetworkManager";
const NM_PATH: &str = "/org/freedesktop/NetworkManager";
const NMCLI: &str = "/usr/bin/nmcli";
/// After this long without a *Keep*, NetworkManager restores the previous
/// setup by itself, even when YAiST is gone.
const ROLLBACK_SECS: u32 = 60;
/// The rollback timeout while the change is being made: password prompts
/// and a bridge waiting for DHCP take time. Set to [`ROLLBACK_SECS`] before
/// the question.
const APPLY_SECS: u32 = 180;
/// How long the question waits; shorter than the rollback, so YAiST undoes
/// it itself and can say so.
const ANSWER_SECS: u64 = 50;
/// NM_CHECKPOINT_CREATE_FLAG_DELETE_NEW_CONNECTIONS | DISCONNECT_NEW_DEVICES:
/// a rollback also removes a bridge made since.
const CHECKPOINT_FLAGS: u32 = 0x02 | 0x04;
/// How long nmcli waits for a connection to come up.
const UP_WAIT: &str = "30";
/// How long a new bridge gets to have its address (DHCP) before the question.
const BRIDGE_WAIT_SECS: u32 = 40;
/// Looked up and connected to by the diagnosis.
const PROBE_HOST: &str = "download.opensuse.org";
/// Where netconfig writes resolv.conf; /etc/resolv.conf links here on a
/// default openSUSE installation.
const NETCONFIG_RESOLV: &str = "/run/netconfig/resolv.conf";

/// What a connection's addressing consists of: copied to a bridge and back.
const ADDRESSING: &[&str] = &[
    "ipv4.method",
    "ipv4.addresses",
    "ipv4.gateway",
    "ipv4.dns",
    "ipv4.dns-search",
    "ipv4.ignore-auto-dns",
    "ipv6.method",
    "ipv6.addresses",
    "ipv6.gateway",
    "ipv6.dns",
    "ipv6.dns-search",
    "ipv6.ignore-auto-dns",
];

const CONNECTION: Param =
    Param::text("connection", "Connection name, e.g. 'Wired connection 1' (the Connection column of the overview)").check(validate::connection_name);

const OVERVIEW: ActionSpec = ActionSpec {
    id: "network.overview",
    title: "Connections",
    description: "List the network devices with their connection, state, addresses, gateway and DNS servers, and whether the addresses and DNS servers come from DHCP or were set by hand.",
    risk: Risk::Read,
    params: &[],
};

const DIAGNOSE: ActionSpec = ActionSpec {
    id: "network.diagnose",
    title: "Diagnose",
    description: "Find out why the network or the internet doesn't work, for example no Wi-Fi icon or no Wi-Fi networks. Checks, in order: that NetworkManager runs, the Wi-Fi card (its driver, firmware and radio switch) when there is no Wi-Fi, the link (cable or Wi-Fi), the address, the router (ping), name lookups (DNS) and the internet, and says in plain words which step fails.",
    risk: Risk::Read,
    params: &[],
};

const START_NM: ActionSpec = ActionSpec {
    id: "network.start_networkmanager",
    title: "Start NetworkManager",
    description: "Start NetworkManager now and at every boot (systemctl enable --now NetworkManager.service). Without it there is no network icon, no Wi-Fi list and no connection, even when the network card and its driver are fine.",
    risk: Risk::Change,
    params: &[],
};

/// The service everything here talks to.
const NM_UNIT: &str = "NetworkManager.service";

const SET_STATIC_IP: ActionSpec = ActionSpec {
    id: "network.set_static_ip",
    title: "Fixed address",
    description: "Give a connection a fixed address instead of one from DHCP, e.g. for a server. Afterwards the user is asked to keep the new setup; without an answer within a minute the previous setup comes back by itself, so a mistake can't lock out a remote machine.",
    risk: Risk::Dangerous,
    params: &[
        CONNECTION,
        Param::text("ip", "The address with its prefix length, e.g. 192.168.1.20/24 or fd00::20/64").check(validate::ip_prefix),
        Param::text("gateway", "The router's address, e.g. 192.168.1.1").optional().check(validate::ip_address),
        Param::text("dns", "DNS servers, separated by spaces, e.g. 192.168.1.1 9.9.9.9").optional().check(validate::dns_servers),
    ],
};

const SET_DHCP: ActionSpec = ActionSpec {
    id: "network.set_dhcp",
    title: "Use DHCP",
    description: "Let a connection get its address from DHCP (the router) again, instead of a fixed one. The user is asked to keep the new setup; without an answer the previous one comes back by itself.",
    risk: Risk::Change,
    params: &[CONNECTION, Param::choice("family", &["ipv4", "ipv6", "both"], "Which addresses: IPv4, IPv6 or both").default("ipv4")],
};

const SET_DNS: ActionSpec = ActionSpec {
    id: "network.set_dns",
    title: "Set DNS servers",
    description: "Use these DNS servers for a connection instead of the ones from DHCP, then reconnect it. Undo with use_dhcp_dns.",
    risk: Risk::Change,
    params: &[CONNECTION, Param::text("servers", "DNS servers, separated by spaces, e.g. 9.9.9.9 1.1.1.1").check(validate::dns_servers)],
};

const USE_DHCP_DNS: ActionSpec = ActionSpec {
    id: "network.use_dhcp_dns",
    title: "DNS from DHCP",
    description: "Forget the DNS servers set by hand for a connection and use the ones from DHCP again, then reconnect it.",
    risk: Risk::Change,
    params: &[CONNECTION],
};

const FIX_DNS: ActionSpec = ActionSpec {
    id: "network.fix_dns",
    title: "Fix DNS",
    description: "Rewrite /etc/resolv.conf from the DNS servers NetworkManager has (netconfig update -f), for when name lookups fail although the network works. Only where netconfig manages /etc/resolv.conf, as on a default openSUSE installation.",
    risk: Risk::Change,
    params: &[],
};

const CREATE_BRIDGE: ActionSpec = ActionSpec {
    id: "network.create_bridge",
    title: "Create bridge",
    description: "Create a network bridge (for virtual machines that should appear on the local network) with a wired device as its port. The device's addressing (DHCP or fixed) moves to the bridge. The user is asked to keep the new setup; without an answer within a minute the previous setup comes back by itself.",
    risk: Risk::Dangerous,
    params: &[
        Param::text("port", "The wired device that joins the bridge, e.g. eth0 or enp3s0").check(validate::ifname),
        Param::text("name", "Name of the new bridge, e.g. br0").default("br0").check(validate::bridge_name),
    ],
};

const REMOVE_BRIDGE: ActionSpec = ActionSpec {
    id: "network.remove_bridge",
    title: "Remove bridge",
    description: "Remove a bridge made with create_bridge: its addressing moves back to the wired device and the bridge and its port connections are deleted. The user is asked to keep the new setup; without an answer the bridge comes back by itself.",
    risk: Risk::Dangerous,
    params: &[Param::text("name", "Name of the bridge, e.g. br0").default("br0").check(validate::bridge_name)],
};

pub fn register(reg: &mut Registry) {
    reg.module(ModuleSpec {
        id: "network",
        title: "Network",
        tagline: "Connections, addresses and DNS",
        overview: OVERVIEW.id,
        row_actions: &[SET_DNS.id, USE_DHCP_DNS.id, SET_STATIC_IP.id, SET_DHCP.id],
        overview_needs_admin: false,
    });

    reg.action(OVERVIEW, |ctx, _| async move { overview(&ctx).await });
    reg.action(DIAGNOSE, |ctx, _| async move { diagnose(&ctx).await });
    reg.action(START_NM, |ctx, _| async move {
        crate::systemd::enable(&ctx, NM_UNIT, true).await?;
        Ok(Output::Done("NetworkManager runs now and starts at every boot: the network icon and the Wi-Fi list come back".into()))
    });
    reg.already_done(START_NM.id, |ctx, _| async move {
        match nm_service(&ctx).await {
            NmService::Running { enabled: true } => Some("NetworkManager is already running and starts at boot".to_owned()),
            NmService::Missing => Some("NetworkManager isn't installed: install the package NetworkManager first".to_owned()),
            _ => None,
        }
    });
    reg.shell(START_NM.id, |_, _| vec![format!("sudo systemctl enable --now {NM_UNIT}")]);

    reg.action(SET_STATIC_IP, |ctx, args| async move {
        let (conn, addr) = (args.str("connection").to_owned(), args.str("ip").to_owned());
        let modify = static_args(&args)?;
        guarded(&ctx, async {
            nmcli(&ctx, &modify).await?;
            up(&ctx, &conn).await?;
            Ok(format!("{conn} now has the fixed address {addr}"))
        })
        .await
    });

    reg.action(SET_DHCP, |ctx, args| async move {
        let conn = args.str("connection").to_owned();
        let modify = dhcp_args(&conn, args.str("family"));
        guarded(&ctx, async {
            nmcli(&ctx, &modify).await?;
            up(&ctx, &conn).await?;
            Ok(format!("{conn} now gets its address from DHCP"))
        })
        .await
    });

    reg.action(SET_DNS, |ctx, args| async move {
        let conn = args.str("connection");
        nmcli(&ctx, &dns_args(conn, Some(args.str("servers")))).await?;
        up(&ctx, conn).await?;
        Ok(Output::Done(format!("{conn} now uses the DNS servers {}", server_list(args.str("servers")).join(", "))))
    });

    reg.action(USE_DHCP_DNS, |ctx, args| async move {
        let conn = args.str("connection");
        nmcli(&ctx, &dns_args(conn, None)).await?;
        up(&ctx, conn).await?;
        Ok(Output::Done(format!("{conn} uses the DNS servers from DHCP again")))
    });

    reg.action(FIX_DNS, |ctx, _| async move {
        match resolv_owner() {
            Resolv::Netconfig => {
                ctx.run_privileged(&["/usr/sbin/netconfig", "update", "-f"]).await?;
                let servers = nameservers(&std::fs::read_to_string("/etc/resolv.conf").unwrap_or_default());
                if servers.is_empty() {
                    Ok(Output::Done("Rewrote /etc/resolv.conf, but NetworkManager has no DNS servers to put in it: set some with set_dns".into()))
                } else {
                    Ok(Output::Done(format!("Rewrote /etc/resolv.conf: DNS servers {}", servers.join(", "))))
                }
            }
            other => bail!("{}", other.not_netconfig()),
        }
    });

    reg.action(CREATE_BRIDGE, |ctx, args| async move { create_bridge(&ctx, args.str("name"), args.str("port")).await });
    reg.action(REMOVE_BRIDGE, |ctx, args| async move { remove_bridge(&ctx, args.str("name")).await });

    // Reading a connection's settings needs no password; these only read.
    reg.already_done(SET_STATIC_IP.id, |ctx, args| async move {
        let addr = args.str("ip");
        let fam = family(addr);
        let s = settings(&ctx, args.str("connection"), &format!("{fam}.method,{fam}.addresses,{fam}.gateway,{fam}.dns")).await.ok()?;
        let same = s.get(&format!("{fam}.method"))? == "manual"
            && s.get(&format!("{fam}.addresses"))? == addr
            && args.opt_str("gateway").is_none_or(|g| s.get(&format!("{fam}.gateway")).is_some_and(|v| v == g))
            && args.opt_str("dns").is_none_or(|d| s.get(&format!("{fam}.dns")).is_some_and(|v| list(v) == split_dns(d, fam == "ipv6")));
        same.then(|| format!("{} already has the fixed address {addr}", args.str("connection")))
    });
    reg.already_done(SET_DHCP.id, |ctx, args| async move {
        let s = settings(&ctx, args.str("connection"), "ipv4.method,ipv6.method").await.ok()?;
        let auto = |f: &str| s.get(&format!("{f}.method")).is_some_and(|m| m == "auto");
        let done = match args.str("family") {
            "ipv6" => auto("ipv6"),
            "both" => auto("ipv4") && auto("ipv6"),
            _ => auto("ipv4"),
        };
        done.then(|| format!("{} already gets its address from DHCP", args.str("connection")))
    });
    reg.already_done(SET_DNS.id, |ctx, args| async move {
        let s = settings(&ctx, args.str("connection"), "ipv4.dns,ipv4.ignore-auto-dns,ipv6.dns,ipv6.ignore-auto-dns").await.ok()?;
        let servers = args.str("servers");
        let same = |f: &str, v6: bool| list(s.get(&format!("{f}.dns")).map_or("", String::as_str)) == split_dns(servers, v6);
        let fixed = |f: &str| s.get(&format!("{f}.ignore-auto-dns")).is_some_and(|v| v == "yes");
        (same("ipv4", false) && same("ipv6", true) && fixed("ipv4") && fixed("ipv6"))
            .then(|| format!("{} already uses the DNS servers {}", args.str("connection"), server_list(servers).join(", ")))
    });
    reg.already_done(USE_DHCP_DNS.id, |ctx, args| async move {
        let s = settings(&ctx, args.str("connection"), "ipv4.dns,ipv4.ignore-auto-dns,ipv6.dns,ipv6.ignore-auto-dns").await.ok()?;
        let auto =
            |f: &str| s.get(&format!("{f}.dns")).is_some_and(|v| v.is_empty()) && s.get(&format!("{f}.ignore-auto-dns")).is_some_and(|v| v == "no");
        (auto("ipv4") && auto("ipv6")).then(|| format!("{} already uses the DNS servers from DHCP", args.str("connection")))
    });
    reg.already_done(FIX_DNS.id, |_, _| async move {
        match resolv_owner() {
            Resolv::Netconfig => None,
            other => Some(other.not_netconfig()),
        }
    });

    reg.shell(OVERVIEW.id, |_, _| vec!["nmcli device status".into(), "nmcli device show".into()]);
    reg.shell(DIAGNOSE.id, |_, _| {
        vec![
            "nmcli device status".into(),
            "ip address".into(),
            "ip route show default".into(),
            "ping -c 1 ROUTER".into(),
            format!("getent hosts {PROBE_HOST}"),
            format!("curl -sI https://{PROBE_HOST}"),
        ]
    });
    reg.shell(SET_STATIC_IP.id, |a, _| {
        let modify = static_args(a).unwrap_or_default();
        vec![sudo_nmcli(&modify), up_line(a.str("connection"))]
    });
    reg.shell(SET_DHCP.id, |a, _| vec![sudo_nmcli(&dhcp_args(a.str("connection"), a.str("family"))), up_line(a.str("connection"))]);
    reg.shell(SET_DNS.id, |a, _| vec![sudo_nmcli(&dns_args(a.str("connection"), Some(a.str("servers")))), up_line(a.str("connection"))]);
    reg.shell(USE_DHCP_DNS.id, |a, _| vec![sudo_nmcli(&dns_args(a.str("connection"), None)), up_line(a.str("connection"))]);
    reg.shell(FIX_DNS.id, |_, _| vec!["ls -l /etc/resolv.conf".into(), "sudo netconfig update -f".into()]);
    reg.shell(CREATE_BRIDGE.id, |a, _| {
        let (name, port) = (a.str("name"), a.str("port"));
        vec![
            format!("# copy the addressing of {port}'s connection (here: DHCP)"),
            sudo_nmcli(&own(&[
                "connection",
                "add",
                "type",
                "bridge",
                "con-name",
                name,
                "ifname",
                name,
                "bridge.stp",
                "no",
                "ipv4.method",
                "auto",
                "ipv6.method",
                "auto",
            ])),
            sudo_nmcli(&own(&[
                "connection",
                "add",
                "type",
                "ethernet",
                "con-name",
                &port_name(name, port),
                "ifname",
                port,
                "port-type",
                "bridge",
                "controller",
                name,
            ])),
            sudo_nmcli(&own(&["connection", "modify", &format!("<old connection of {port}>"), "connection.autoconnect", "no"])),
            up_line(&port_name(name, port)),
        ]
    });
    reg.shell(REMOVE_BRIDGE.id, |a, _| {
        let name = a.str("name");
        vec![
            sudo_nmcli(&own(&["connection", "modify", "<old connection of the port>", "connection.autoconnect", "yes"])),
            sudo_nmcli(&own(&["connection", "delete", &port_name(name, "PORT"), name])),
            up_line("<old connection of the port>"),
        ]
    });
}

fn own(args: &[&str]) -> Vec<String> {
    args.iter().map(|s| (*s).to_owned()).collect()
}

fn sudo_nmcli(args: &[String]) -> String {
    let mut line = "sudo nmcli".to_owned();
    for a in args {
        line.push(' ');
        // Placeholders such as <old connection> stay readable.
        if a.starts_with('<') && a.ends_with('>') {
            line.push_str(&format!("'{a}'"));
        } else {
            line.push_str(&sq(a));
        }
    }
    line
}

fn up_line(conn: &str) -> String {
    sudo_nmcli(&own(&["connection", "up", conn]))
}

/// The port connection create_bridge makes.
fn port_name(bridge: &str, port: &str) -> String {
    format!("{bridge}-port-{port}")
}

fn family(addr: &str) -> &'static str {
    if addr.contains(':') {
        "ipv6"
    } else {
        "ipv4"
    }
}

/// `nmcli connection modify` arguments for a fixed address.
fn static_args(a: &Args) -> Result<Vec<String>> {
    let (conn, addr) = (a.str("connection"), a.str("ip"));
    let fam = family(addr);
    let mut out = own(&["connection", "modify", conn, &format!("{fam}.method"), "manual", &format!("{fam}.addresses"), addr]);
    match a.opt_str("gateway") {
        Some(gw) if family(gw) != fam => bail!("the gateway {gw} and the address {addr} must both be IPv4 or both IPv6"),
        Some(gw) => out.extend(own(&[&format!("{fam}.gateway"), gw])),
        None => out.extend(own(&[&format!("{fam}.gateway"), ""])),
    }
    if let Some(dns) = a.opt_str("dns") {
        for (f, v6) in [("ipv4", false), ("ipv6", true)] {
            let servers = split_dns(dns, v6);
            if !servers.is_empty() {
                out.extend(own(&[&format!("{f}.dns"), &servers.join(" ")]));
            }
        }
    }
    Ok(out)
}

fn dhcp_args(conn: &str, which: &str) -> Vec<String> {
    let mut out = own(&["connection", "modify", conn]);
    let families: &[&str] = match which {
        "ipv6" => &["ipv6"],
        "both" => &["ipv4", "ipv6"],
        _ => &["ipv4"],
    };
    for f in families {
        out.extend(own(&[&format!("{f}.method"), "auto", &format!("{f}.addresses"), "", &format!("{f}.gateway"), ""]));
    }
    out
}

/// DNS servers set by hand (`Some`), or back to the ones from DHCP (`None`).
fn dns_args(conn: &str, servers: Option<&str>) -> Vec<String> {
    let mut out = own(&["connection", "modify", conn]);
    for (f, v6) in [("ipv4", false), ("ipv6", true)] {
        let list = servers.map(|s| split_dns(s, v6).join(" ")).unwrap_or_default();
        let ignore = if servers.is_some() { "yes" } else { "no" };
        out.extend(own(&[&format!("{f}.dns"), &list, &format!("{f}.ignore-auto-dns"), ignore]));
    }
    out
}

fn server_list(s: &str) -> Vec<&str> {
    s.split([' ', ',']).filter(|w| !w.is_empty()).collect()
}

/// The IPv6 (`v6`) or IPv4 servers of a list.
fn split_dns(s: &str, v6: bool) -> Vec<&str> {
    server_list(s).into_iter().filter(|a| a.contains(':') == v6).collect()
}

/// A list as nmcli shows it: `9.9.9.9,1.1.1.1`.
fn list(s: &str) -> Vec<&str> {
    s.split(',').map(str::trim).filter(|w| !w.is_empty()).collect()
}

async fn nmcli(ctx: &Context, args: &[String]) -> Result<String> {
    let mut argv = vec![NMCLI];
    argv.extend(args.iter().map(String::as_str));
    ctx.run(&argv).await.map_err(explain)
}

/// For output meant for parsing: stays out of the change's log.
async fn nmcli_read(ctx: &Context, args: &[&str]) -> Result<String> {
    let mut argv = vec![NMCLI];
    argv.extend_from_slice(args);
    ctx.read_ok(&argv, &[0]).await.map_err(explain)
}

fn explain(e: anyhow::Error) -> anyhow::Error {
    let msg = format!("{e:#}");
    if msg.contains("running /usr/bin/nmcli") {
        anyhow!("nmcli is missing. This module works with NetworkManager only (package NetworkManager).")
    } else if msg.contains("NetworkManager is not running") || msg.contains("Could not create NMClient object") {
        anyhow!(
            "NetworkManager is not running. This module works with NetworkManager only; start it with: sudo systemctl enable --now NetworkManager"
        )
    } else if msg.contains("Insufficient privileges") || msg.contains("not authorized") {
        anyhow!("NetworkManager refused the change: not authorized. Run YAiST in your desktop session (it asks for the administrator password) or as root.")
    } else {
        e
    }
}

async fn up(ctx: &Context, conn: &str) -> Result<()> {
    nmcli(ctx, &own(&["--wait", UP_WAIT, "connection", "up", conn])).await.map(|_| ())
}

/// One connection's settings, by nmcli field name (`ipv4.method`).
async fn settings(ctx: &Context, conn: &str, fields: &str) -> Result<HashMap<String, String>> {
    let out = nmcli_read(ctx, &["--terse", "--fields", fields, "connection", "show", conn]).await?;
    Ok(fields_of(&out))
}

/// `key:value` lines, as `nmcli --terse --fields … connection show X` and
/// `device show` print them. Values aren't escaped there (IPv6 addresses
/// keep their colons); repeated keys (`IP4.ADDRESS[2]`) are joined with ','.
fn fields_of(text: &str) -> HashMap<String, String> {
    let mut out: HashMap<String, String> = HashMap::new();
    for line in text.lines() {
        let Some((key, value)) = line.split_once(':') else { continue };
        let key = key.split('[').next().unwrap_or(key).to_owned();
        match out.get_mut(&key) {
            Some(v) if !value.is_empty() => {
                if !v.is_empty() {
                    v.push(',');
                }
                v.push_str(value);
            }
            Some(_) => {}
            None => {
                out.insert(key, value.to_owned());
            }
        }
    }
    out
}

/// The blocks of `nmcli --terse device show` (one per device).
fn blocks_of(text: &str) -> Vec<HashMap<String, String>> {
    text.split("\n\n").map(fields_of).filter(|b| !b.is_empty()).collect()
}

/// One line of `nmcli --terse` with several fields: split on ':', where
/// a value's own ':' and '\' are escaped with '\'.
fn terse_fields(line: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if let (Some(n), Some(last)) = (chars.next(), out.last_mut()) {
                    last.push(n);
                }
            }
            ':' => out.push(String::new()),
            c => {
                if let Some(last) = out.last_mut() {
                    last.push(c);
                }
            }
        }
    }
    out
}

/// A device as `nmcli device show` describes it.
#[derive(Debug, Default, Clone)]
struct Device {
    name: String,
    kind: String,
    /// NetworkManager's state number: 100 connected, 20 unavailable (no
    /// cable), 30 disconnected, 40–90 connecting.
    state: u32,
    state_text: String,
    connection: String,
    uuid: String,
    hwaddr: String,
    ip4: Vec<String>,
    ip6: Vec<String>,
    gateway4: String,
    gateway6: String,
    dns: Vec<String>,
}

impl Device {
    fn from_block(b: &HashMap<String, String>) -> Self {
        let get = |k: &str| b.get(k).cloned().unwrap_or_default();
        let state = get("GENERAL.STATE");
        let (num, text) = state.split_once(' ').unwrap_or((&state, ""));
        let mut dns = list(&get("IP4.DNS")).into_iter().map(str::to_owned).collect::<Vec<_>>();
        dns.extend(list(&get("IP6.DNS")).into_iter().map(str::to_owned));
        Self {
            name: get("GENERAL.DEVICE"),
            kind: get("GENERAL.TYPE"),
            state: num.parse().unwrap_or(0),
            state_text: text.strip_prefix('(').and_then(|t| t.strip_suffix(')')).unwrap_or(text).to_owned(),
            connection: get("GENERAL.CONNECTION"),
            uuid: get("GENERAL.CON-UUID"),
            hwaddr: get("GENERAL.HWADDR"),
            ip4: list(&get("IP4.ADDRESS")).into_iter().map(str::to_owned).collect(),
            // Link-local addresses (fe80::) are on every device; they say nothing.
            ip6: list(&get("IP6.ADDRESS")).into_iter().filter(|a| !a.to_ascii_lowercase().starts_with("fe80:")).map(str::to_owned).collect(),
            gateway4: get("IP4.GATEWAY"),
            gateway6: get("IP6.GATEWAY"),
            dns,
        }
    }

    fn connected(&self) -> bool {
        self.state == 100
    }

    fn has_address(&self) -> bool {
        !self.ip4.is_empty() || !self.ip6.is_empty()
    }
}

const DEVICE_FIELDS: &str = "GENERAL.DEVICE,GENERAL.TYPE,GENERAL.STATE,GENERAL.CONNECTION,GENERAL.CON-UUID,GENERAL.HWADDR,IP4.ADDRESS,IP4.GATEWAY,IP4.DNS,IP6.ADDRESS,IP6.GATEWAY,IP6.DNS";

/// The devices, without the loopback one.
async fn devices(ctx: &Context) -> Result<Vec<Device>> {
    let out = nmcli_read(ctx, &["--terse", "--fields", DEVICE_FIELDS, "device", "show"]).await?;
    Ok(blocks_of(&out).iter().map(Device::from_block).filter(|d| d.kind != "loopback" && !d.name.is_empty()).collect())
}

async fn device(ctx: &Context, name: &str) -> Result<Device> {
    let out = nmcli_read(ctx, &["--terse", "--fields", DEVICE_FIELDS, "device", "show", name])
        .await
        .map_err(|_| anyhow!("there is no network device called {name}"))?;
    Ok(Device::from_block(&fields_of(&out)))
}

/// "DHCP", "fixed", … for a connection's `ipv4.method`/`ipv6.method`.
fn method_label(m: &str) -> &str {
    match m {
        "auto" => "DHCP",
        "dhcp" => "DHCPv6",
        "manual" => "fixed",
        "disabled" | "ignore" => "off",
        "link-local" => "link-local",
        "shared" => "shared",
        other => other,
    }
}

/// Where a connection's DNS servers come from, in words.
fn dns_source(s: &HashMap<String, String>) -> &'static str {
    let get = |k: &str| s.get(k).map_or("", String::as_str);
    let by_hand = !get("ipv4.dns").is_empty() || !get("ipv6.dns").is_empty();
    let ignore = get("ipv4.ignore-auto-dns") == "yes" && get("ipv6.ignore-auto-dns") != "no";
    let dhcp = ["ipv4.method", "ipv6.method"].iter().any(|k| matches!(get(k), "auto" | "dhcp"));
    match (by_hand, dhcp && !ignore) {
        (true, true) => "set by hand and from DHCP",
        (true, false) => "set by hand",
        (false, true) => "from DHCP",
        (false, false) => "none",
    }
}

async fn overview(ctx: &Context) -> Result<Output> {
    if let Some(why) = nm_service(ctx).await.problem() {
        return Ok(Output::Text(why));
    }
    let mut t = Table::new(&[
        ("device", "Device"),
        ("kind", "Type"),
        ("state", "State"),
        ("connection", "Connection"),
        ("addressing", "Addressing"),
        ("addresses", "Addresses"),
        ("gateway", "Gateway"),
        ("dns", "DNS servers"),
    ])
    .essential(&["device", "state", "connection", "addresses"]);
    for d in devices(ctx).await? {
        let (mut addressing, mut dns) = (String::new(), d.dns.join(", "));
        if !d.uuid.is_empty() {
            if let Ok(s) =
                settings(ctx, &d.uuid, "ipv4.method,ipv4.dns,ipv4.ignore-auto-dns,ipv6.method,ipv6.dns,ipv6.ignore-auto-dns,connection.slave-type")
                    .await
            {
                let port = s.get("connection.slave-type").filter(|v| !v.is_empty());
                addressing = match port {
                    Some(kind) => format!("port of a {kind}"),
                    None => {
                        let m4 = method_label(s.get("ipv4.method").map_or("", String::as_str)).to_owned();
                        let m6 = method_label(s.get("ipv6.method").map_or("", String::as_str)).to_owned();
                        format!("IPv4 {m4}, IPv6 {m6}")
                    }
                };
                if port.is_none() {
                    let source = dns_source(&s);
                    dns = if dns.is_empty() { source.to_owned() } else { format!("{dns} ({source})") };
                }
            }
        }
        let gateway = [d.gateway4.as_str(), d.gateway6.as_str()].iter().filter(|g| !g.is_empty()).copied().collect::<Vec<_>>().join(", ");
        let addresses = d.ip4.iter().chain(&d.ip6).cloned().collect::<Vec<_>>().join(", ");
        t.push(vec![d.name, d.kind, d.state_text, d.connection, addressing, addresses, gateway, dns]);
    }
    Ok(Output::Table(t))
}

/// Who writes /etc/resolv.conf.
#[derive(Debug, PartialEq)]
enum Resolv {
    /// A link to /run/netconfig/resolv.conf: netconfig writes it from what
    /// NetworkManager hands over (openSUSE's default, Leap 16 and Tumbleweed).
    Netconfig,
    /// A link to systemd-resolved's file.
    Resolved,
    /// Anything else, described.
    Other(String),
}

impl Resolv {
    fn from_link(target: Option<&std::path::Path>, exists: bool) -> Self {
        match target {
            Some(t) if t.ends_with(NETCONFIG_RESOLV.trim_start_matches('/')) => Resolv::Netconfig,
            Some(t) if t.to_string_lossy().contains("systemd/resolve") => Resolv::Resolved,
            Some(t) => Resolv::Other(format!("a link to {}", t.display())),
            None if exists => Resolv::Other("a plain file, written by hand or by another program".into()),
            None => Resolv::Other("missing".into()),
        }
    }

    fn describe(&self) -> String {
        match self {
            Resolv::Netconfig => "netconfig, from NetworkManager's DNS servers".into(),
            Resolv::Resolved => "systemd-resolved".into(),
            Resolv::Other(what) => format!("not netconfig: /etc/resolv.conf is {what}"),
        }
    }

    fn not_netconfig(&self) -> String {
        match self {
            Resolv::Netconfig => String::new(),
            Resolv::Resolved => "systemd-resolved manages /etc/resolv.conf on this system, not netconfig, so there is nothing for netconfig to rewrite. `resolvectl status` shows the DNS servers it uses.".into(),
            Resolv::Other(what) => format!("/etc/resolv.conf is {what}, so netconfig doesn't manage it. To give it back to netconfig: sudo ln -sf {NETCONFIG_RESOLV} /etc/resolv.conf"),
        }
    }
}

fn resolv_owner() -> Resolv {
    let path = std::path::Path::new("/etc/resolv.conf");
    Resolv::from_link(std::fs::read_link(path).ok().as_deref(), path.exists())
}

fn nameservers(resolv_conf: &str) -> Vec<String> {
    resolv_conf.lines().filter_map(|l| l.trim().strip_prefix("nameserver")).map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()).collect()
}

async fn diagnose(ctx: &Context) -> Result<Output> {
    let mut facts: Vec<(String, String)> = Vec::new();
    let mut verdict: Option<String> = None;
    let mut fail = |facts: &mut Vec<(String, String)>, step: &str, words: String| {
        facts.push((step.to_owned(), format!("FAILED: {words}")));
        verdict.get_or_insert(words);
    };

    // 0. NetworkManager: without it there is no network icon, and every
    // step below asks it.
    let service = nm_service(ctx).await;
    if let Some(why) = service.problem() {
        facts.push(("Result".into(), why.clone()));
        facts.push(("0. NetworkManager".into(), format!("FAILED: {}", service.describe())));
        facts.extend(wifi_facts(ctx).await);
        return Ok(Output::Facts(facts));
    }
    facts.push(("0. NetworkManager".into(), format!("OK: {}", service.describe())));

    // 1. Link.
    let devs = devices(ctx).await?;
    // No Wi-Fi device at all: the card, its driver, firmware or radio.
    if !devs.iter().any(|d| d.kind == "wifi") {
        facts.extend(wifi_facts(ctx).await);
    }
    let up: Vec<&Device> = devs.iter().filter(|d| d.connected()).collect();
    if up.is_empty() {
        let words = if devs.is_empty() {
            "No network device found. The network card or its driver may be missing.".to_owned()
        } else if let Some(d) = devs.iter().find(|d| d.state == 20 && d.kind == "ethernet") {
            format!("Not connected: {} has no link. Check that the cable is plugged in at both ends.", d.name)
        } else if let Some(d) = devs.iter().find(|d| (40..100).contains(&d.state)) {
            format!("{} is still connecting ({}). If it stays there, the router doesn't hand out an address.", d.name, d.state_text)
        } else {
            "Not connected to any network. Connect to Wi-Fi or plug in a cable.".to_owned()
        };
        fail(&mut facts, "1. Link", words);
    } else {
        let names: Vec<String> = up.iter().map(|d| format!("{} ({})", d.name, d.connection)).collect();
        facts.push(("1. Link".into(), format!("OK: connected through {}", names.join(", "))));
    }

    // 2. Address.
    let with_addr: Vec<&&Device> = up.iter().filter(|d| d.has_address()).collect();
    if !up.is_empty() {
        match with_addr.first() {
            Some(d) => facts.push(("2. Address".into(), format!("OK: {}", d.ip4.iter().chain(&d.ip6).cloned().collect::<Vec<_>>().join(", ")))),
            None => fail(
                &mut facts,
                "2. Address",
                "Connected, but without an address: the DHCP server (usually the router) didn't give one. Restart the router, or set a fixed address.".into(),
            ),
        }
    }

    // 3. Router.
    let gateway = with_addr
        .iter()
        .map(|d| d.gateway4.clone())
        .find(|g| !g.is_empty())
        .or_else(|| with_addr.iter().map(|d| d.gateway6.clone()).find(|g| !g.is_empty()));
    let mut router_ok = false;
    if !with_addr.is_empty() {
        match &gateway {
            None => fail(
                &mut facts,
                "3. Router",
                "There is no router (default gateway), so only this local network is reachable. Set a gateway, or use DHCP.".into(),
            ),
            Some(gw) if validate::ip_address(gw).is_ok() => {
                router_ok = ctx.exit_code(&["/usr/bin/ping", "-n", "-c", "1", "-W", "2", gw]).await.is_ok_and(|c| c == 0);
                if router_ok {
                    facts.push(("3. Router".into(), format!("OK: {gw} answers")));
                } else {
                    // Not a verdict yet: some routers ignore ping.
                    facts.push(("3. Router".into(), format!("no answer from {gw} to ping (some routers ignore ping; the next steps tell more)")));
                }
            }
            Some(gw) => facts.push(("3. Router".into(), format!("can't check {gw}"))),
        }
    }

    // 4. Name lookup, through the system's resolver like any program.
    let resolv = std::fs::read_to_string("/etc/resolv.conf").unwrap_or_default();
    let servers = nameservers(&resolv);
    let owner = resolv_owner();
    let lookup = tokio::time::timeout(Duration::from_secs(6), tokio::net::lookup_host((PROBE_HOST, 443))).await;
    let resolved: Option<std::net::SocketAddr> = match lookup {
        Ok(Ok(mut addrs)) => addrs.next(),
        _ => None,
    };
    match resolved {
        Some(addr) => facts.push(("4. Name lookup".into(), format!("OK: {PROBE_HOST} is {}", addr.ip()))),
        None if servers.is_empty() => {
            let fix = if owner == Resolv::Netconfig { " Fix DNS rewrites it." } else { "" };
            fail(&mut facts, "4. Name lookup", format!("Names can't be looked up: /etc/resolv.conf lists no DNS servers.{fix}"))
        }
        None => fail(
            &mut facts,
            "4. Name lookup",
            format!(
                "Names can't be looked up: the DNS servers ({}) don't answer. Try other DNS servers (Set DNS servers){}.",
                servers.join(", "),
                if owner == Resolv::Netconfig { ", or Fix DNS if they look wrong" } else { "" }
            ),
        ),
    }
    facts.push(("DNS servers come from".into(), owner.describe()));

    // 5. Internet: a connection to the looked-up address, else to Quad9's
    // well-known one, so a DNS problem alone doesn't count here.
    let target = resolved.unwrap_or_else(|| std::net::SocketAddr::from(([9, 9, 9, 9], 443)));
    let reached = matches!(tokio::time::timeout(Duration::from_secs(6), tokio::net::TcpStream::connect(target)).await, Ok(Ok(_)));
    if reached {
        facts.push((
            "5. Internet".into(),
            format!("OK: reached {}", if resolved.is_some() { PROBE_HOST.to_owned() } else { target.ip().to_string() }),
        ));
    } else if !up.is_empty() {
        let words = if router_ok {
            "The router answers, but the internet doesn't: the problem is probably the router's connection or the provider.".to_owned()
        } else {
            "The internet can't be reached, and the router doesn't answer either. Restart the router; check the cable or Wi-Fi.".to_owned()
        };
        fail(&mut facts, "5. Internet", words);
    }

    let verdict = verdict.unwrap_or_else(|| "Everything works: the network and the internet are reachable.".into());
    facts.insert(0, ("Result".into(), verdict));
    Ok(Output::Facts(facts))
}

/// Whether NetworkManager is there and runs.
#[derive(Debug, PartialEq)]
enum NmService {
    Missing,
    Stopped { enabled: bool },
    Running { enabled: bool },
}

impl NmService {
    /// What's wrong, in words, with the next step; None when it runs.
    fn problem(&self) -> Option<String> {
        match self {
            NmService::Running { .. } => None,
            NmService::Missing => Some(
                "NetworkManager isn't installed, so nothing manages the network: no network icon, no Wi-Fi list. \
This happens after upgrading a system that used wicked. Install the package NetworkManager (from a USB stick or a cable \
if there is no network at all), then Start NetworkManager."
                    .into(),
            ),
            NmService::Stopped { enabled } => Some(format!(
                "NetworkManager isn't running{}, so there is no network icon and no Wi-Fi list, even if the network card works. \
Start NetworkManager turns it on now and at every boot.",
                if *enabled { "" } else { " and doesn't start at boot" }
            )),
        }
    }

    fn describe(&self) -> String {
        match self {
            NmService::Missing => "not installed".into(),
            NmService::Stopped { enabled } => format!("installed, not running, {}", if *enabled { "starts at boot" } else { "disabled at boot" }),
            NmService::Running { enabled } => format!("running, {}", if *enabled { "starts at boot" } else { "not enabled at boot" }),
        }
    }
}

/// NetworkManager's service state, read without a password.
async fn nm_service(ctx: &Context) -> NmService {
    let systemctl = |verb| async move { ctx.read_ok(&["/usr/bin/systemctl", verb, NM_UNIT], &[0, 1, 3, 4]).await.unwrap_or_default() };
    let enabled = systemctl("is-enabled").await;
    let active = systemctl("is-active").await;
    nm_service_from(enabled.trim(), active.trim())
}

/// From `systemctl is-enabled` and `is-active`.
fn nm_service_from(enabled: &str, active: &str) -> NmService {
    if enabled.is_empty() || enabled == "not-found" {
        return NmService::Missing;
    }
    let enabled = matches!(enabled, "enabled" | "enabled-runtime" | "alias");
    if matches!(active, "active" | "reloading" | "activating") {
        NmService::Running { enabled }
    } else {
        NmService::Stopped { enabled }
    }
}

/// A Wi-Fi card on the PCI bus, as /sys tells.
#[derive(Debug, PartialEq)]
struct WifiCard {
    /// vendor:device, as `lspci -nn` shows it.
    id: String,
    /// The kernel driver bound to it, if any.
    driver: Option<String>,
}

/// The firmware package a Wi-Fi driver needs on openSUSE.
fn firmware_package(driver: &str) -> Option<&'static str> {
    Some(match driver {
        "iwlwifi" => "kernel-firmware-iwlwifi",
        "ath10k_pci" => "kernel-firmware-ath10k",
        "ath11k_pci" => "kernel-firmware-ath11k",
        "ath12k_pci" => "kernel-firmware-ath12k",
        "ath9k" => return None,
        "mt7921e" | "mt7925e" | "mt7915e" | "mt7996e" => "kernel-firmware-mediatek",
        d if d.starts_with("rtw88") || d.starts_with("rtw89") => "kernel-firmware-realtek",
        "brcmfmac" => "kernel-firmware-brcm",
        "wl" => "broadcom-wl",
        _ => return None,
    })
}

/// Wi-Fi cards from /sys/bus/pci: class 0x0280xx is a wireless network
/// controller.
fn wifi_cards() -> Vec<WifiCard> {
    let Ok(dir) = std::fs::read_dir("/sys/bus/pci/devices") else { return Vec::new() };
    let read = |p: std::path::PathBuf| std::fs::read_to_string(p).unwrap_or_default().trim().trim_start_matches("0x").to_owned();
    let mut cards: Vec<WifiCard> = dir
        .flatten()
        .map(|e| e.path())
        .filter(|p| read(p.join("class")).starts_with("0280"))
        .map(|p| WifiCard {
            id: format!("{}:{}", read(p.join("vendor")), read(p.join("device"))),
            driver: std::fs::read_link(p.join("driver")).ok().and_then(|l| l.file_name().map(|n| n.to_string_lossy().into_owned())),
        })
        .collect();
    cards.sort_by(|a, b| a.id.cmp(&b.id));
    cards
}

/// Whether a Wi-Fi radio is switched off: (soft, hard), from /sys/class/rfkill.
fn wifi_blocked() -> (bool, bool) {
    let Ok(dir) = std::fs::read_dir("/sys/class/rfkill") else { return (false, false) };
    let read = |p: std::path::PathBuf| std::fs::read_to_string(p).unwrap_or_default().trim().to_owned();
    dir.flatten()
        .map(|e| e.path())
        .filter(|p| read(p.join("type")) == "wlan")
        .fold((false, false), |(s, h), p| (s || read(p.join("soft")) == "1", h || read(p.join("hard")) == "1"))
}

/// The Wi-Fi card, its driver, firmware and radio switch, for Diagnose.
async fn wifi_facts(ctx: &Context) -> Vec<(String, String)> {
    let cards = wifi_cards();
    let mut facts = Vec::new();
    if cards.is_empty() {
        facts.push(("Wi-Fi card".into(), "none found on the PCI bus (a USB Wi-Fi stick doesn't show here)".into()));
        return facts;
    }
    for c in &cards {
        let Some(driver) = &c.driver else {
            facts.push((
                "Wi-Fi card".into(),
                format!("FAILED: {} has no driver. Its driver may need a package (for Broadcom: broadcom-wl) or a newer kernel.", c.id),
            ));
            continue;
        };
        facts.push(("Wi-Fi card".into(), format!("OK: {} uses the driver {driver}", c.id)));
        if let Some(pkg) = firmware_package(driver) {
            let installed = |p: &'static str| async move { ctx.exit_code(&["/usr/bin/rpm", "-q", "--quiet", p]).await.is_ok_and(|c| c == 0) };
            let fw = if installed(pkg).await || installed("kernel-firmware-all").await {
                format!("OK: {pkg} is installed")
            } else {
                format!("FAILED: {pkg} isn't installed; without it {driver} can't start the card. Install it, then reboot.")
            };
            facts.push(("Wi-Fi firmware".into(), fw));
        }
    }
    let radio = match wifi_blocked() {
        (_, true) => "FAILED: switched off by a hardware switch or key (airplane mode on the laptop): turn it on there".to_owned(),
        (true, false) => {
            "FAILED: switched off in software (airplane mode): turn Wi-Fi on in the desktop's network menu, or run rfkill unblock wifi".to_owned()
        }
        _ => "OK: on".to_owned(),
    };
    facts.push(("Wi-Fi radio".into(), radio));
    facts
}

/// Runs a change that may cut the connection inside a checkpoint, then asks
/// whether to keep it. `apply` returns what it did, in one line.
async fn guarded(ctx: &Context, apply: impl Future<Output = Result<String>>) -> Result<Output> {
    let cp: OwnedObjectPath =
        ctx.call(NM, NM_PATH, NM, "CheckpointCreate", &(Vec::<OwnedObjectPath>::new(), APPLY_SECS, CHECKPOINT_FLAGS), true).await.map_err(|e| {
            if format!("{e}").contains("already included in checkpoint") {
                anyhow!("Another network change is still waiting for its confirmation (a NetworkManager checkpoint exists). Try again in a minute.")
            } else {
                anyhow!("Could not set a NetworkManager checkpoint to undo this with, so nothing was changed: {e:#}")
            }
        })?;
    let done = match apply.await {
        Ok(done) => done,
        Err(e) => {
            return Err(match rollback(ctx, &cp).await {
                Ok(()) => anyhow!("{e:#}\nThe previous network setup is back."),
                Err(r) => anyhow!(
                    "{e:#}\nUndoing it failed too ({r:#}); NetworkManager puts the previous setup back by itself within {APPLY_SECS} seconds."
                ),
            });
        }
    };
    // From now on, a minute: the question's 50 seconds and a margin.
    let _ = ctx.call::<_, ()>(NM, NM_PATH, NM, "CheckpointAdjustRollbackTimeout", &(cp.clone(), ROLLBACK_SECS), true).await;
    match ask::ask_within(keep_question(&done), Duration::from_secs(ANSWER_SECS)).await.as_deref() {
        Some("keep") => match ctx.call::<_, ()>(NM, NM_PATH, NM, "CheckpointDestroy", &(cp.clone(),), true).await {
            Ok(()) => Ok(Output::Done(format!("{done} (kept)"))),
            Err(e) => bail!("Too late: NetworkManager had already put the previous setup back ({e:#})."),
        },
        answer => {
            rollback(ctx, &cp).await.map_err(|e| {
                anyhow!("undoing the change failed ({e:#}); NetworkManager puts the previous setup back by itself within {ROLLBACK_SECS} seconds")
            })?;
            if answer == Some("undo") {
                Ok(Output::Done("Undone: the previous network setup is back".into()))
            } else {
                bail!("Nobody kept the new setup within {ANSWER_SECS} seconds, so it was undone: the previous network setup is back.")
            }
        }
    }
}

fn keep_question(done: &str) -> Question {
    Question {
        title: "Keep this setup?".into(),
        text: format!(
            "{done}.\n\nKeep it if the network still works (and, for a remote machine, if you can still reach it). \
Without an answer within {ANSWER_SECS} seconds the previous setup comes back by itself."
        ),
        choices: vec![
            Choice { value: "keep".into(), label: "Keep this setup".into(), default: false },
            Choice { value: "undo".into(), label: "Undo: go back to the previous setup".into(), default: true },
        ],
    }
}

async fn rollback(ctx: &Context, cp: &OwnedObjectPath) -> Result<()> {
    let _: HashMap<String, u32> = ctx.call(NM, NM_PATH, NM, "CheckpointRollback", &(cp.clone(),), true).await?;
    Ok(())
}

/// The UUIDs and types of all connections.
async fn connections(ctx: &Context) -> Result<Vec<(String, String, String)>> {
    let out = nmcli_read(ctx, &["--terse", "--fields", "NAME,UUID,TYPE", "connection", "show"]).await?;
    Ok(out
        .lines()
        .filter_map(|l| match terse_fields(l).as_slice() {
            [name, uuid, kind] => Some((name.clone(), uuid.clone(), kind.clone())),
            _ => None,
        })
        .collect())
}

/// `nmcli` arguments that set `keys` from `s`. For a new connection
/// (`all` false) empty values are left out; for an existing one they clear.
fn addressing_args(s: &HashMap<String, String>, all: bool) -> Vec<String> {
    let mut out = Vec::new();
    for k in ADDRESSING {
        let v = s.get(*k).map_or("", String::as_str);
        if all || !v.is_empty() {
            out.push((*k).to_owned());
            out.push(v.to_owned());
        }
    }
    if out.is_empty() {
        out = own(&["ipv4.method", "auto", "ipv6.method", "auto"]);
    }
    out
}

async fn create_bridge(ctx: &Context, name: &str, port: &str) -> Result<Output> {
    let dev = device(ctx, port).await?;
    if dev.kind != "ethernet" {
        bail!(
            "{port} is a {} device; only wired (Ethernet) devices can join a bridge. Wi-Fi can't.",
            if dev.kind.is_empty() { "unknown" } else { &dev.kind }
        );
    }
    let all = connections(ctx).await?;
    if all.iter().any(|(n, u, _)| n == name || u == name) {
        bail!("There is already a connection called {name}. Pick another name for the bridge.");
    }
    if devices(ctx).await?.iter().any(|d| d.name == name) {
        bail!("There is already a network device called {name}. Pick another name for the bridge.");
    }
    let old = if dev.uuid.is_empty() {
        None
    } else {
        let mut fields = ADDRESSING.join(",");
        fields.push_str(",connection.slave-type,connection.master");
        let s = settings(ctx, &dev.uuid, &fields).await?;
        if let Some(kind) = s.get("connection.slave-type").filter(|v| !v.is_empty()) {
            bail!("{port} is already a port of the {kind} {}.", s.get("connection.master").map_or("", String::as_str));
        }
        Some(s)
    };
    let addressing = old.as_ref().map(|s| addressing_args(s, false)).unwrap_or_else(|| addressing_args(&HashMap::new(), false));
    let mut add =
        own(&["connection", "add", "type", "bridge", "con-name", name, "ifname", name, "bridge.stp", "no", "connection.autoconnect-ports", "true"]);
    // The bridge takes the card's MAC address, so DHCP hands out the same
    // address as before.
    if !dev.hwaddr.is_empty() {
        add.extend(own(&["bridge.mac-address", &dev.hwaddr]));
    }
    add.extend(addressing);
    let port_con = port_name(name, port);
    let add_port = own(&["connection", "add", "type", "ethernet", "con-name", &port_con, "ifname", port, "port-type", "bridge", "controller", name]);
    let old_uuid = dev.uuid.clone();
    let how = match old.as_ref().and_then(|s| s.get("ipv4.method")).map(String::as_str) {
        Some("manual") => "its fixed address",
        Some("auto") | None => "DHCP",
        Some(_) => "its addressing",
    };
    guarded(ctx, async {
        nmcli(ctx, &add).await?;
        nmcli(ctx, &add_port).await?;
        if !old_uuid.is_empty() {
            nmcli(ctx, &own(&["connection", "modify", &old_uuid, "connection.autoconnect", "no"])).await?;
        }
        // Bringing up the port brings up the bridge. nmcli counts a bridge
        // as up while it still waits for its address, so wait for that here:
        // the question comes when there is something to judge.
        up(ctx, &port_con).await?;
        let mut state = String::new();
        for _ in 0..BRIDGE_WAIT_SECS {
            let d = device(ctx, name).await?;
            if d.connected() {
                return Ok(format!(
                    "Bridge {name} is up with {port} as its port, using {how}: {}",
                    d.ip4.iter().chain(&d.ip6).cloned().collect::<Vec<_>>().join(", ")
                ));
            }
            state = d.state_text;
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        Ok(format!("Bridge {name} has {port} as its port, but no address yet ({state}). Unless that is expected, choose Undo"))
    })
    .await
}

async fn remove_bridge(ctx: &Context, name: &str) -> Result<Output> {
    let mut fields = ADDRESSING.join(",");
    fields.push_str(",connection.type,connection.uuid,connection.interface-name");
    let bridge = settings(ctx, name, &fields).await.map_err(|_| anyhow!("There is no connection called {name}."))?;
    let get = |k: &str| bridge.get(k).cloned().unwrap_or_default();
    if get("connection.type") != "bridge" {
        bail!("{name} is not a bridge.");
    }
    let (uuid, ifname) = (get("connection.uuid"), get("connection.interface-name"));
    let mut ports: Vec<(String, String)> = Vec::new(); // (uuid, device)
    let mut wired: Vec<(String, HashMap<String, String>)> = Vec::new();
    for (_, u, kind) in connections(ctx).await? {
        if kind != "802-3-ethernet" && kind != "ethernet" {
            continue;
        }
        let s =
            settings(ctx, &u, "connection.master,connection.slave-type,connection.interface-name,connection.autoconnect,802-3-ethernet.mac-address")
                .await?;
        let master = s.get("connection.master").map_or("", String::as_str);
        if s.get("connection.slave-type").is_some_and(|t| t == "bridge")
            && !master.is_empty()
            && [name, uuid.as_str(), ifname.as_str()].contains(&master)
        {
            ports.push((u, s.get("connection.interface-name").cloned().unwrap_or_default()));
        } else if s.get("connection.slave-type").is_none_or(|t| t.is_empty()) {
            wired.push((u, s));
        }
    }
    // The addressing goes back to the first port's device: to its old
    // connection (create_bridge turned its autoconnect off), else a new one.
    let mut restore: Option<(String, Vec<String>)> = None;
    if let Some(dev) = ports.iter().map(|(_, d)| d.clone()).find(|d| !d.is_empty()) {
        let hw = device(ctx, &dev).await.map(|d| d.hwaddr).unwrap_or_default();
        let fits = |s: &HashMap<String, String>| {
            let iface = s.get("connection.interface-name").map_or("", String::as_str);
            let mac = s.get("802-3-ethernet.mac-address").map_or("", String::as_str);
            iface == dev || (iface.is_empty() && (mac.is_empty() || mac.eq_ignore_ascii_case(&hw)))
        };
        let mut candidates: Vec<&(String, HashMap<String, String>)> = wired.iter().filter(|(_, s)| fits(s)).collect();
        candidates.sort_by_key(|(_, s)| s.get("connection.autoconnect").is_some_and(|a| a == "yes"));
        restore = Some(match candidates.first() {
            Some((u, _)) => {
                let mut cmd = own(&["connection", "modify", u, "connection.autoconnect", "yes"]);
                cmd.extend(addressing_args(&bridge, true));
                (u.clone(), cmd)
            }
            None => {
                let mut cmd = own(&["connection", "add", "type", "ethernet", "con-name", &dev, "ifname", &dev]);
                cmd.extend(addressing_args(&bridge, false));
                (dev.clone(), cmd)
            }
        });
    }
    let mut delete = own(&["connection", "delete"]);
    delete.extend(ports.iter().map(|(u, _)| u.clone()));
    delete.push(uuid.clone());
    let devs: Vec<String> = ports.iter().map(|(_, d)| d.clone()).filter(|d| !d.is_empty()).collect();
    guarded(ctx, async {
        if let Some((_, cmd)) = &restore {
            nmcli(ctx, cmd).await?;
        }
        nmcli(ctx, &delete).await?;
        match &restore {
            Some((conn, _)) => {
                up(ctx, conn).await?;
                Ok(format!("Removed bridge {name}; {} has the addressing again", devs.join(", ")))
            }
            None => Ok(format!("Removed bridge {name}")),
        }
    })
    .await
}

#[cfg(test)]
mod tests {

    #[test]
    fn networkmanager_service_states() {
        assert_eq!(nm_service_from("enabled", "active"), NmService::Running { enabled: true });
        assert_eq!(nm_service_from("disabled", "inactive"), NmService::Stopped { enabled: false });
        assert_eq!(nm_service_from("", ""), NmService::Missing);
        assert_eq!(nm_service_from("not-found", "inactive"), NmService::Missing);
        // The image that booted without it: installed, never enabled.
        let why = nm_service_from("disabled", "inactive").problem().unwrap();
        assert!(why.contains("no network icon") && why.contains("Start NetworkManager"), "{why}");
        assert_eq!(nm_service_from("enabled", "active").problem(), None);
    }

    #[test]
    fn wifi_firmware_packages() {
        assert_eq!(firmware_package("iwlwifi"), Some("kernel-firmware-iwlwifi"));
        assert_eq!(firmware_package("rtw89_8852be"), Some("kernel-firmware-realtek"));
        assert_eq!(firmware_package("mt7921e"), Some("kernel-firmware-mediatek"));
        assert_eq!(firmware_package("ath9k"), None);
    }

    use super::*;
    use serde_json::json;

    fn args(spec: &ActionSpec, v: serde_json::Value) -> Args {
        spec.validate(v.as_object().unwrap()).unwrap()
    }

    // Real output of nmcli 1.54.3 (Leap 16.1), in a throwaway container.
    const DEVICE_SHOW: &str = "GENERAL.DEVICE:lan0
GENERAL.TYPE:ethernet
GENERAL.STATE:100 (connected)
GENERAL.CONNECTION:Wired connection 1
GENERAL.CON-UUID:f7f83fcb-edc4-4b84-8ac7-ac897f79b13f
GENERAL.HWADDR:EA:59:95:53:14:40
IP4.ADDRESS[1]:10.9.0.2/24
IP4.GATEWAY:10.9.0.1
IP4.DNS[1]:10.9.0.1
IP4.DNS[2]:9.9.9.9
IP6.ADDRESS[1]:fe80::ca5e:87a4:8135:971b/64
IP6.ADDRESS[2]:fd00:9::2/64
IP6.GATEWAY:

GENERAL.DEVICE:lo
GENERAL.TYPE:loopback
GENERAL.STATE:100 (connected (externally))
GENERAL.CONNECTION:lo
GENERAL.CON-UUID:61cc9102-ebf2-40d3-afec-28988c569e7b
GENERAL.HWADDR:00:00:00:00:00:00
IP4.ADDRESS[1]:127.0.0.1/8
IP4.GATEWAY:
IP6.ADDRESS[1]:::1/128
IP6.GATEWAY:
";

    #[test]
    fn reads_devices() {
        let blocks = blocks_of(DEVICE_SHOW);
        assert_eq!(blocks.len(), 2);
        let d = Device::from_block(&blocks[0]);
        assert_eq!(d.name, "lan0");
        assert!(d.connected() && d.has_address());
        assert_eq!(d.connection, "Wired connection 1");
        assert_eq!(d.ip4, ["10.9.0.2/24"]);
        assert_eq!(d.ip6, ["fd00:9::2/64"], "link-local addresses are left out");
        assert_eq!(d.gateway4, "10.9.0.1");
        assert_eq!(d.dns, ["10.9.0.1", "9.9.9.9"]);
        assert_eq!(d.state_text, "connected");
        let lo = Device::from_block(&blocks[1]);
        assert_eq!(lo.ip6, ["::1/128"]);
        assert_eq!(lo.state_text, "connected (externally)");
    }

    #[test]
    fn reads_connection_settings() {
        let s = fields_of("ipv4.method:manual\nipv4.addresses:10.9.0.2/24\nipv4.dns:9.9.9.9,1.1.1.1\nipv6.addresses:fd00:9::2/64\nipv6.gateway:\n");
        assert_eq!(s["ipv4.method"], "manual");
        assert_eq!(s["ipv6.addresses"], "fd00:9::2/64");
        assert_eq!(s["ipv6.gateway"], "");
        assert_eq!(list(&s["ipv4.dns"]), ["9.9.9.9", "1.1.1.1"]);
        assert_eq!(dns_source(&s), "set by hand");
        let dhcp = fields_of("ipv4.method:auto\nipv4.dns:\nipv4.ignore-auto-dns:no\nipv6.method:auto\nipv6.dns:\nipv6.ignore-auto-dns:no\n");
        assert_eq!(dns_source(&dhcp), "from DHCP");
        let both = fields_of("ipv4.method:auto\nipv4.dns:9.9.9.9\nipv4.ignore-auto-dns:no\n");
        assert_eq!(dns_source(&both), "set by hand and from DHCP");
    }

    #[test]
    fn splits_escaped_terse_lines() {
        assert_eq!(terse_fields("wired:f7f8:bridge"), ["wired", "f7f8", "bridge"]);
        assert_eq!(terse_fields(r"my\:net:u:802-3-ethernet"), ["my:net", "u", "802-3-ethernet"]);
        assert_eq!(terse_fields(r"back\\slash:u:t"), [r"back\slash", "u", "t"]);
    }

    #[test]
    fn static_address_commands() {
        let a = args(
            &SET_STATIC_IP,
            json!({"connection": "Wired connection 1", "ip": "192.168.1.20/24", "gateway": "192.168.1.1", "dns": "192.168.1.1 2620:fe::fe"}),
        );
        assert_eq!(
            static_args(&a).unwrap(),
            own(&[
                "connection",
                "modify",
                "Wired connection 1",
                "ipv4.method",
                "manual",
                "ipv4.addresses",
                "192.168.1.20/24",
                "ipv4.gateway",
                "192.168.1.1",
                "ipv4.dns",
                "192.168.1.1",
                "ipv6.dns",
                "2620:fe::fe"
            ])
        );
        let mixed = args(&SET_STATIC_IP, json!({"connection": "c", "ip": "fd00::20/64", "gateway": "192.168.1.1"}));
        assert!(static_args(&mixed).is_err());
        let v6 = args(&SET_STATIC_IP, json!({"connection": "c", "ip": "fd00::20/64"}));
        assert_eq!(static_args(&v6).unwrap()[3..], own(&["ipv6.method", "manual", "ipv6.addresses", "fd00::20/64", "ipv6.gateway", ""]));
    }

    #[test]
    fn dns_and_dhcp_commands() {
        assert_eq!(
            dns_args("c", Some("9.9.9.9, 1.1.1.1")),
            own(&[
                "connection",
                "modify",
                "c",
                "ipv4.dns",
                "9.9.9.9 1.1.1.1",
                "ipv4.ignore-auto-dns",
                "yes",
                "ipv6.dns",
                "",
                "ipv6.ignore-auto-dns",
                "yes"
            ])
        );
        assert_eq!(
            dns_args("c", None),
            own(&["connection", "modify", "c", "ipv4.dns", "", "ipv4.ignore-auto-dns", "no", "ipv6.dns", "", "ipv6.ignore-auto-dns", "no"])
        );
        assert_eq!(dhcp_args("c", "ipv4"), own(&["connection", "modify", "c", "ipv4.method", "auto", "ipv4.addresses", "", "ipv4.gateway", ""]));
        assert_eq!(dhcp_args("c", "both").len(), 15);
    }

    #[test]
    fn addressing_moves_with_its_values() {
        let s = fields_of("ipv4.method:manual\nipv4.addresses:10.0.0.5/24\nipv4.gateway:10.0.0.1\nipv4.dns:\nipv6.method:auto\n");
        assert_eq!(
            addressing_args(&s, false),
            own(&["ipv4.method", "manual", "ipv4.addresses", "10.0.0.5/24", "ipv4.gateway", "10.0.0.1", "ipv6.method", "auto"])
        );
        let all = addressing_args(&s, true);
        assert_eq!(all.len(), ADDRESSING.len() * 2, "an existing connection gets every key, empty ones clear");
        assert_eq!(addressing_args(&HashMap::new(), false), own(&["ipv4.method", "auto", "ipv6.method", "auto"]));
    }

    #[test]
    fn who_writes_resolv_conf() {
        use std::path::Path;
        assert_eq!(Resolv::from_link(Some(Path::new("/run/netconfig/resolv.conf")), true), Resolv::Netconfig);
        assert_eq!(Resolv::from_link(Some(Path::new("../run/netconfig/resolv.conf")), true), Resolv::Netconfig);
        assert_eq!(Resolv::from_link(Some(Path::new("../run/systemd/resolve/stub-resolv.conf")), true), Resolv::Resolved);
        assert!(matches!(Resolv::from_link(None, true), Resolv::Other(_)));
        assert!(Resolv::Resolved.not_netconfig().contains("systemd-resolved"));
        assert_eq!(nameservers("# generated\nnameserver 10.0.0.1\nnameserver  9.9.9.9\nsearch lan\n"), ["10.0.0.1", "9.9.9.9"]);
    }

    #[test]
    fn shell_recipes_quote_names() {
        let reg = crate::registry();
        let a = args(&SET_DNS, json!({"connection": "Wired connection 1", "servers": "9.9.9.9"}));
        let lines = reg.shell_for(SET_DNS.id, &a, &Default::default());
        assert_eq!(
            lines[0],
            "sudo nmcli connection modify 'Wired connection 1' ipv4.dns 9.9.9.9 ipv4.ignore-auto-dns yes ipv6.dns '' ipv6.ignore-auto-dns yes"
        );
        assert_eq!(lines[1], "sudo nmcli connection up 'Wired connection 1'");
        let b = args(&CREATE_BRIDGE, json!({"port": "eth0"}));
        let lines = reg.shell_for(CREATE_BRIDGE.id, &b, &Default::default());
        assert!(lines.iter().any(|l| l.contains("port-type bridge controller br0")), "{lines:?}");
    }

    #[test]
    fn changes_that_can_cut_the_connection_are_not_reads() {
        for spec in [SET_STATIC_IP, SET_DHCP, SET_DNS, USE_DHCP_DNS, FIX_DNS, CREATE_BRIDGE, REMOVE_BRIDGE] {
            assert_ne!(spec.risk, Risk::Read, "{}", spec.id);
        }
        assert_eq!(CREATE_BRIDGE.risk, Risk::Dangerous);
        assert_eq!(SET_STATIC_IP.risk, Risk::Dangerous);
    }

    #[test]
    fn the_question_defaults_to_undo() {
        let q = keep_question("Bridge br0 is up");
        assert_eq!(q.default_choice().map(|c| c.value.as_str()), Some("undo"));
        assert!(q.text.contains(&ANSWER_SECS.to_string()));
    }
}
