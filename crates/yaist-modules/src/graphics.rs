//! Graphics: the graphics cards, their drivers and the displays, with a
//! health check for what most often goes wrong with NVIDIA's driver.
//!
//! AMD and Intel work with Mesa, which openSUSE installs; Vulkan (games,
//! Steam, the local AI assistant) needs one more package each. NVIDIA's
//! driver comes from NVIDIA's repository, which openSUSE-repos sets up; the
//! helper's `nvidia-setup` adds it and lets zypper pick the packages that
//! suit the card (`install-new-recommends`). The Gaming & media checklist
//! and the AI assistant set up the driver through the functions here too.
//!
//! Everything the status reads, it reads as the user: /sys, /proc, rpm,
//! modinfo, update-bootloader's settings, /etc/zypp/locks. Secure Boot and a
//! pending MOK key come from the EFI variables mokutil reads.

use std::path::Path;

use anyhow::{bail, Result};
use yaist_core::{validate, ActionSpec, Context, Distro, ModuleSpec, Output, Registry, Risk, Table};

use crate::{boot, helper, zypper};

const STATUS: ActionSpec = ActionSpec {
    id: "graphics.status",
    title: "Graphics status",
    description: "Check the graphics cards and their drivers, with what to do about problems: each GPU and the driver it uses, Vulkan for AMD and Intel, the session (Wayland or X11) and the connected displays. For NVIDIA also: the driver installed and running, its kernel module missing for the running kernel, kernel module and user-space versions that don't match, older cards that need the legacy G05 driver or nouveau, Secure Boot with a key waiting to be enrolled (MOK), and whether the driver version is held. Also nomodeset on the kernel command line and Mesa from outside openSUSE. Use it when graphics, the NVIDIA driver or a display doesn't work. Reads only.",
    risk: Risk::Read,
    params: &[],
};

const SET_UP: ActionSpec = ActionSpec {
    id: "graphics.set_up_driver",
    title: "Set up driver",
    description: "Install the graphics driver for the GPUs found: Vulkan (Mesa) for AMD and Intel, with the 32-bit libraries for Steam on Tumbleweed; for NVIDIA, openSUSE's NVIDIA repository and the driver packages that suit the card (needs a reboot). NVIDIA cards older than Kepler have no current NVIDIA driver; they stay with nouveau.",
    risk: Risk::Change,
    params: &[],
};

const HOLD: ActionSpec = ActionSpec {
    id: "graphics.hold_driver",
    title: "Hold driver version",
    description: "Keep the installed NVIDIA driver at its version: a zypper lock on each NVIDIA driver package, so updates leave them alone (for example when a newer driver broke something). Kernel updates that need a newer driver can then be held back too, until the driver is released again. Undo with graphics.release_driver.",
    risk: Risk::Change,
    params: &[],
};

const RELEASE: ActionSpec = ActionSpec {
    id: "graphics.release_driver",
    title: "Release driver version",
    description: "Undo Hold driver version: remove the zypper locks on the NVIDIA driver packages, so updates bring newer NVIDIA drivers again.",
    risk: Risk::Change,
    params: &[],
};

/// The NVIDIA driver packages, for rpm: user space and kernel module of a
/// series (G05, G06, G07, …) and the GSP firmware that goes with them.
const NVIDIA_RPMS: &[&str] = &["nvidia-*G0[0-9]*", "kernel-firmware-nvidia-*G0[0-9]*"];
const MESA_RPMS: &[&str] = &["Mesa*", "libvulkan_*", "libgbm1"];
const LOCKS: &str = "/etc/zypp/locks";
const MODINFO: &str = "/usr/sbin/modinfo";
const EFIVARS: &str = "/sys/firmware/efi/efivars";
/// Secure Boot's state (EFI global variable) and shim's queue of keys to
/// enroll at the next boot (what `mokutil --sb-state` and `--list-new` read).
const SECURE_BOOT_VAR: &str = "SecureBoot-8be4df61-93ca-11d2-aa0d-00e098032b8c";
const MOK_NEW_VAR: &str = "MokNew-605dab50-e046-4300-abb6-3dd810dd8b23";

pub fn register(reg: &mut Registry) {
    reg.module(ModuleSpec {
        id: "graphics",
        title: "Graphics",
        tagline: "Drivers for NVIDIA, AMD and Intel, displays",
        overview: STATUS.id,
        row_actions: &[],
        overview_needs_admin: false,
    });
    reg.action(STATUS, |ctx, _| async move { status(&ctx).await });
    reg.action(SET_UP, |ctx, _| async move { set_up(&ctx).await });
    reg.already_done(SET_UP.id, |ctx, _| async move {
        let cards = cards();
        (!cards.is_empty() && driver_ready(&ctx, &cards).await).then(|| "The graphics driver is already set up".to_owned())
    });
    reg.action(HOLD, |ctx, _| async move { hold(&ctx).await });
    reg.already_done(HOLD.id, |ctx, _| async move {
        let pkgs = nvidia_packages(&ctx).await;
        if pkgs.is_empty() {
            return Some("No NVIDIA driver is installed, so there is nothing to hold".to_owned());
        }
        let locked = locked_names(&std::fs::read_to_string(LOCKS).unwrap_or_default());
        pkgs.iter().all(|(n, _)| locked.contains(n)).then(|| "The NVIDIA driver is already held".to_owned())
    });
    reg.action(RELEASE, |ctx, _| async move { release(&ctx).await });
    reg.already_done(RELEASE.id, |_, _| async move { held_driver_packages().is_empty().then(|| "The NVIDIA driver isn't held".to_owned()) });

    reg.shell(STATUS.id, |_, _| {
        vec![
            "lspci -k | grep -EA3 'VGA|3D|Display'".into(),
            format!("rpm -qa {}", NVIDIA_RPMS.iter().map(|p| format!("'{p}'")).collect::<Vec<_>>().join(" ")),
            "modinfo -F version nvidia; cat /sys/module/nvidia/version".into(),
            "mokutil --sb-state; mokutil --list-new".into(),
            "cat /proc/cmdline".into(),
            "rpm -qa --qf '%{NAME} %{VENDOR}\\n' 'Mesa*' 'libvulkan_*'".into(),
            "zypper locks".into(),
            "echo $XDG_SESSION_TYPE".into(),
        ]
    });
    reg.shell(SET_UP.id, |_, d| driver_shell(d));
    reg.shell(HOLD.id, |_, _| {
        vec![
            format!(
                "rpm -qa --qf '%{{NAME}}\\n' {}   # the driver packages",
                NVIDIA_RPMS.iter().map(|p| format!("'{p}'")).collect::<Vec<_>>().join(" ")
            ),
            "sudo zypper addlock <each of them>".into(),
        ]
    });
    reg.shell(RELEASE.id, |_, _| vec!["zypper locks".into(), "sudo zypper removelock <each NVIDIA package listed>".into()]);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Vendor {
    Amd,
    Intel,
    Nvidia,
}

impl Vendor {
    fn from_pci(id: &str) -> Option<Self> {
        match id.trim() {
            "0x1002" => Some(Vendor::Amd),
            "0x8086" => Some(Vendor::Intel),
            "0x10de" => Some(Vendor::Nvidia),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Vendor::Amd => "AMD",
            Vendor::Intel => "Intel",
            Vendor::Nvidia => "NVIDIA",
        }
    }
}

/// A graphics card on the PCI bus.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Card {
    pub vendor: Vendor,
    /// PCI device id: for NVIDIA, which generation the card is.
    pub device: u16,
    /// "NVIDIA GA106 [GeForce RTX 3060]", or the vendor alone without lspci.
    pub name: String,
    /// The kernel driver bound to it (nvidia, nouveau, amdgpu, i915, xe…),
    /// None when none is (nomodeset, or the module failed to load).
    pub driver: Option<String>,
    /// Its PCI address as sysfs names it, "0000:03:00.0".
    pub pci: String,
}

/// The graphics cards, from /sys/bus/pci (also those no driver took), named
/// by lspci where it is installed.
pub(crate) fn cards() -> Vec<Card> {
    let lspci =
        std::process::Command::new("/usr/bin/lspci").arg("-mm").output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    cards_in(Path::new("/sys"), &lspci)
}

/// The graphics cards under `sys` (/sys, or a made-up tree in tests), in
/// PCI address order: the order scripts/llm-server.sh walks them in too.
pub(crate) fn cards_in(sys: &Path, lspci: &str) -> Vec<Card> {
    let names = parse_lspci(lspci);
    let mut found = Vec::new();
    let Ok(dir) = std::fs::read_dir(sys.join("bus/pci/devices")) else { return found };
    let mut entries: Vec<_> = dir.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let dev = e.path();
        let read = |f: &str| std::fs::read_to_string(dev.join(f)).unwrap_or_default();
        // Display controllers: VGA (0x0300), 3D (0x0302), other (0x0380).
        if !read("class").trim().starts_with("0x03") {
            continue;
        }
        let Some(vendor) = Vendor::from_pci(&read("vendor")) else { continue };
        let device = u16::from_str_radix(read("device").trim().trim_start_matches("0x"), 16).unwrap_or(0);
        let driver = std::fs::read_link(dev.join("driver")).ok().and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()));
        let pci = e.file_name().to_string_lossy().into_owned();
        let slot = pci.strip_prefix("0000:").unwrap_or(&pci);
        let name = names.iter().find(|(s, _)| s == slot).map(|(_, n)| n.clone()).unwrap_or_else(|| vendor.name().to_owned());
        found.push(Card { vendor, device, name, driver, pci });
    }
    found
}

/// `lspci -mm` lines of display controllers: (slot, "NVIDIA GA106 […]").
fn parse_lspci(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter(|l| l.contains("VGA") || l.contains("3D controller") || l.contains("Display controller"))
        .filter_map(|l| {
            let f: Vec<&str> = l.split('"').filter(|x| !x.trim().is_empty()).collect();
            if f.len() < 4 {
                return None;
            }
            let vendor = [Vendor::Nvidia, Vendor::Amd, Vendor::Intel]
                .into_iter()
                .find(|v| f[2].contains(v.name()) || (*v == Vendor::Amd && f[2].contains("ATI")))?;
            Some((f[0].trim().to_owned(), format!("{} {}", vendor.name(), f[3])))
        })
        .collect()
}

/// Which NVIDIA drivers a card can use, from its PCI device id. The ranges
/// follow NVIDIA's chip families (as nouveau names them); ids outside them
/// stay unknown rather than guessed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Generation {
    /// Fermi and older: no current NVIDIA driver at all.
    Unsupported,
    /// Kepler: only the legacy G05 driver (470 series).
    Kepler,
    /// Maxwell, Pascal, Volta: the closed G06 driver, not the open kernel
    /// modules.
    ClosedOnly,
    /// Turing and newer: the open kernel modules too.
    Turing,
    Unknown,
}

fn generation(device: u16) -> Generation {
    match device {
        0x0040..=0x06bf => Generation::Unsupported,
        0x06c0..=0x0dff | 0x1040..=0x10ff | 0x1200..=0x127f => Generation::Unsupported,
        0x0fc0..=0x0fff | 0x1000..=0x103f | 0x1180..=0x11ff | 0x1280..=0x12ff => Generation::Kepler,
        0x1340..=0x1dff => Generation::ClosedOnly,
        0x1e00..=0xffff => Generation::Turing,
        _ => Generation::Unknown,
    }
}

/// Vulkan for AMD and Intel. Steam's RPM on Tumbleweed is 32-bit underneath,
/// so there the 32-bit libraries come along.
fn vulkan_rpms(v: Vendor, d: &Distro) -> Vec<&'static str> {
    let base = match v {
        Vendor::Amd => "libvulkan_radeon",
        Vendor::Intel => "libvulkan_intel",
        Vendor::Nvidia => return Vec::new(),
    };
    if d.rolling && !d.transactional {
        vec![base, if v == Vendor::Amd { "libvulkan_radeon-32bit" } else { "libvulkan_intel-32bit" }, "libvulkan1-32bit"]
    } else {
        vec![base]
    }
}

/// What setting up the driver installs for these cards: the Vulkan RPMs,
/// and whether NVIDIA's driver is needed.
pub(crate) fn driver_needs(cards: &[Card], d: &Distro) -> Result<(Vec<&'static str>, bool)> {
    if cards.is_empty() {
        bail!("no AMD, Intel or NVIDIA GPU found");
    }
    let mut rpms = Vec::new();
    let mut nvidia = false;
    for c in cards {
        match c.vendor {
            Vendor::Nvidia if generation(c.device) == Generation::Unsupported => {
                // Only an NVIDIA card this old: nothing to install for it.
                if cards.len() == 1 {
                    bail!("NVIDIA's current drivers don't support the {}; nouveau, built into the kernel, is its driver", c.name);
                }
            }
            Vendor::Nvidia => nvidia = true,
            v => {
                for p in vulkan_rpms(v, d) {
                    if !rpms.contains(&p) {
                        rpms.push(p);
                    }
                }
            }
        }
    }
    Ok((rpms, nvidia))
}

/// NVIDIA's driver the openSUSE way, through the helper (NVIDIA's
/// repository, then the packages for the card).
pub(crate) async fn install_nvidia(ctx: &Context) -> Result<()> {
    helper::run(ctx, &["nvidia-setup", if ctx.distro.rolling { "tumbleweed" } else { "leap" }]).await?;
    Ok(())
}

/// The terminal equivalent of setting up the driver, for every vendor: the
/// GPU is only known at run time.
pub(crate) fn driver_shell(d: &Distro) -> Vec<String> {
    let nv = if d.rolling { "openSUSE-repos-Tumbleweed-NVIDIA" } else { "openSUSE-repos-Leap-NVIDIA" };
    let z = if d.transactional { "sudo transactional-update --continue run zypper" } else { "sudo zypper" };
    let install = if d.transactional { "sudo transactional-update --continue pkg install" } else { "sudo zypper install" };
    vec![
        format!("{install} {}   # AMD", vulkan_rpms(Vendor::Amd, d).join(" ")),
        format!("{install} {}   # Intel", vulkan_rpms(Vendor::Intel, d).join(" ")),
        format!("{z} install {nv} && {z} refresh-services && {z} install-new-recommends   # NVIDIA"),
    ]
}

async fn rpm_installed(ctx: &Context, pkg: &str) -> bool {
    ctx.exit_code(&["/usr/bin/rpm", "-q", "--quiet", pkg]).await.ok() == Some(0)
}

pub(crate) async fn nvidia_installed(ctx: &Context) -> bool {
    !nvidia_packages(ctx).await.is_empty()
}

/// The installed NVIDIA driver packages: (name, version).
async fn nvidia_packages(ctx: &Context) -> Vec<(String, String)> {
    let mut argv = vec!["/usr/bin/rpm", "-qa", "--qf", "%{NAME}\t%{VERSION}\n"];
    argv.extend_from_slice(NVIDIA_RPMS);
    let out = ctx.read_ok(&argv, &[0]).await.unwrap_or_default();
    parse_name_tab(&out).into_iter().filter(|(n, _)| validate::nvidia_package(n).is_ok()).collect()
}

fn parse_name_tab(text: &str) -> Vec<(String, String)> {
    text.lines().filter_map(|l| l.split_once('\t')).map(|(a, b)| (a.trim().to_owned(), b.trim().to_owned())).collect()
}

/// Whether every card has its driver installed: Vulkan for AMD and Intel,
/// NVIDIA's packages for NVIDIA (cards it doesn't support excepted).
async fn driver_ready(ctx: &Context, cards: &[Card]) -> bool {
    let Ok((rpms, nvidia)) = driver_needs(cards, &ctx.distro) else { return false };
    for p in rpms {
        if !rpm_installed(ctx, p).await {
            return false;
        }
    }
    !nvidia || nvidia_installed(ctx).await
}

/// The package names in /etc/zypp/locks (`solvable_name:` lines).
fn locked_names(text: &str) -> Vec<String> {
    text.lines().filter_map(|l| l.trim().strip_prefix("solvable_name:")).map(|n| n.trim().to_owned()).filter(|n| !n.is_empty()).collect()
}

/// The NVIDIA driver packages that have a zypper lock.
fn held_driver_packages() -> Vec<String> {
    locked_names(&std::fs::read_to_string(LOCKS).unwrap_or_default()).into_iter().filter(|n| validate::nvidia_package(n).is_ok()).collect()
}

/// "570.144" from a kernel module package's "570.144_k6.14.4_1".
fn driver_version(version: &str) -> &str {
    version.split("_k").next().unwrap_or(version)
}

/// The series of a driver package: "G06" from "nvidia-video-G06".
fn series(name: &str) -> Option<&str> {
    name.match_indices("-G0").find_map(|(i, _)| {
        let s = &name[i + 1..];
        (s.len() >= 3 && s.as_bytes()[2].is_ascii_digit()).then(|| &s[..3])
    })
}

fn is_kmp(name: &str) -> bool {
    name.contains("-kmp-")
}

/// Kernel module package and user space from different series or versions:
/// the driver can't start ("API mismatch" in the kernel log).
fn version_mismatch(pkgs: &[(String, String)]) -> Option<String> {
    let user: Vec<&(String, String)> = pkgs.iter().filter(|(n, _)| n.starts_with("nvidia-") && !is_kmp(n) && series(n).is_some()).collect();
    let kmp: Vec<&(String, String)> = pkgs.iter().filter(|(n, _)| is_kmp(n)).collect();
    let (Some(u), Some(k)) = (user.iter().find(|(n, _)| n.starts_with("nvidia-gl-") || n.starts_with("nvidia-video-")).or(user.first()), kmp.first())
    else {
        return None;
    };
    let (us, ks) = (series(&u.0), series(&k.0));
    if us != ks {
        return Some(format!(
            "The kernel module ({}, {}) and the rest of the driver ({}, {}) are from different series",
            k.0,
            ks.unwrap_or("?"),
            u.0,
            us.unwrap_or("?")
        ));
    }
    let (uv, kv) = (driver_version(&u.1), driver_version(&k.1));
    (uv != kv).then(|| format!("The kernel module is version {kv} ({}), the rest of the driver {uv} ({})", k.0, u.0))
}

/// The packages of the Mesa stack that don't come from openSUSE: (name, vendor).
fn foreign_mesa(rows: &[(String, String)]) -> Vec<(String, String)> {
    rows.iter().filter(|(_, v)| !(v.starts_with("openSUSE") || v.starts_with("SUSE"))).cloned().collect()
}

/// Secure Boot on, from its EFI variable: 4 bytes of attributes, then the
/// value. None without EFI (or when it can't be read).
fn secure_boot() -> Option<bool> {
    let data = std::fs::read(Path::new(EFIVARS).join(SECURE_BOOT_VAR)).ok()?;
    data.get(4).map(|&b| b == 1)
}

/// Connected displays: "eDP-1 1920x1080".
fn displays() -> Vec<String> {
    let Ok(dir) = std::fs::read_dir("/sys/class/drm") else { return Vec::new() };
    let mut out: Vec<String> = dir
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let (card, connector) = name.split_once('-')?;
            if !card.starts_with("card") || std::fs::read_to_string(e.path().join("status")).ok()?.trim() != "connected" {
                return None;
            }
            let mode = std::fs::read_to_string(e.path().join("modes")).unwrap_or_default().lines().next().unwrap_or_default().to_owned();
            Some(if mode.is_empty() { connector.to_owned() } else { format!("{connector} {mode}") })
        })
        .collect();
    out.sort();
    out
}

/// What the health check looks at, read from the system once.
#[derive(Default)]
struct Facts {
    cards: Vec<Card>,
    /// Vulkan packages for AMD and Intel that are missing.
    vulkan_missing: Vec<&'static str>,
    nvidia: Vec<(String, String)>,
    /// The nvidia module's version for the running kernel: None when
    /// modinfo can't tell, Some(None) when there is none.
    module: Option<Option<String>>,
    /// The version of the nvidia module that runs.
    loaded: Option<String>,
    kernel: String,
    secure_boot: Option<bool>,
    mok_pending: bool,
    cmdline: String,
    /// The kernel options the next boot gets, when known.
    next_boot: Option<String>,
    mesa: Vec<(String, String)>,
    held: Vec<String>,
    session: Option<String>,
    displays: Vec<String>,
}

async fn facts(ctx: &Context) -> Facts {
    let cards = cards();
    let mut vulkan_missing = Vec::new();
    for c in &cards {
        for p in vulkan_rpms(c.vendor, &ctx.distro) {
            if !vulkan_missing.contains(&p) && !rpm_installed(ctx, p).await {
                vulkan_missing.push(p);
            }
        }
    }
    let nvidia = if cards.iter().any(|c| c.vendor == Vendor::Nvidia) { nvidia_packages(ctx).await } else { Vec::new() };
    let module = if nvidia.is_empty() || !Path::new(MODINFO).exists() {
        None
    } else {
        Some(ctx.read_ok(&[MODINFO, "-F", "version", "nvidia"], &[0]).await.ok().map(|v| v.trim().to_owned()))
    };
    let cmdline = std::fs::read_to_string("/proc/cmdline").unwrap_or_default();
    let next_boot = if has_option(&cmdline, "nomodeset") { Some(boot::next_boot_options(ctx).await).filter(|o| !o.is_empty()) } else { None };
    let mut argv = vec!["/usr/bin/rpm", "-qa", "--qf", "%{NAME}\t%{VENDOR}\n"];
    argv.extend_from_slice(MESA_RPMS);
    let mesa = parse_name_tab(&ctx.read_ok(&argv, &[0]).await.unwrap_or_default());
    Facts {
        cards,
        vulkan_missing,
        nvidia,
        module,
        loaded: std::fs::read_to_string("/sys/module/nvidia/version").ok().map(|v| v.trim().to_owned()),
        kernel: std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default().trim().to_owned(),
        secure_boot: secure_boot(),
        mok_pending: Path::new(EFIVARS).join(MOK_NEW_VAR).exists(),
        cmdline,
        next_boot,
        mesa,
        held: held_driver_packages(),
        session: std::env::var("XDG_SESSION_TYPE").ok().filter(|s| !s.is_empty()),
        displays: displays(),
    }
}

fn has_option(cmdline: &str, opt: &str) -> bool {
    cmdline.split_whitespace().any(|o| o == opt)
}

/// The status table: what is there, then what is wrong with what to do.
fn rows(f: &Facts) -> Vec<[String; 3]> {
    let mut out: Vec<[String; 3]> = Vec::new();
    let mut row = |item: &str, status: &str, detail: String| out.push([item.into(), status.into(), detail]);
    if f.cards.is_empty() {
        row("gpu", "none", "No AMD, Intel or NVIDIA graphics card found".into());
    }
    for c in &f.cards {
        let (status, how) = match c.driver.as_deref() {
            Some("nvidia") => ("nvidia", "NVIDIA's driver"),
            Some("nouveau") => ("nouveau", "nouveau, the open-source driver in the kernel (slower, no CUDA)"),
            Some("amdgpu") => ("amdgpu", "amdgpu, the kernel's AMD driver"),
            Some("radeon") => ("radeon", "radeon, the kernel's driver for older AMD cards"),
            Some("i915") | Some("xe") => (c.driver.as_deref().unwrap_or_default(), "the kernel's Intel driver"),
            Some(other) => (other, "driver"),
            None => ("no driver", "no driver has taken this card"),
        };
        row("gpu", status, format!("{}: {how}", c.name));
    }
    let amd_intel: Vec<&str> = f.cards.iter().filter(|c| c.vendor != Vendor::Nvidia).map(|c| c.vendor.name()).fold(Vec::new(), |mut v, n| {
        if !v.contains(&n) {
            v.push(n);
        }
        v
    });
    if !amd_intel.is_empty() {
        if f.vulkan_missing.is_empty() {
            row("vulkan", "installed", format!("Vulkan (Mesa) for {}: games, Steam and the AI assistant can use the GPU", amd_intel.join(" and ")));
        } else {
            row("vulkan", "missing", format!("{} missing: games and Steam need Vulkan. Set up driver installs it", f.vulkan_missing.join(", ")));
        }
    }
    if let Some(s) = &f.session {
        let detail = match s.as_str() {
            "wayland" => "Wayland session",
            "x11" => "X11 session",
            _ => "not a graphical session (the terminal, or SSH)",
        };
        row("session", s, detail.into());
    }
    if !f.displays.is_empty() {
        row("displays", "connected", f.displays.join(", "));
    }
    nvidia_rows(f, &mut row);
    if has_option(&f.cmdline, "nomodeset") {
        let gone = f.next_boot.as_deref().is_some_and(|o| !has_option(o, "nomodeset"));
        if gone {
            row("nomodeset", "reboot", "nomodeset is removed for the next boot: reboot so the graphics drivers start".into());
        } else {
            row(
                "nomodeset",
                "check",
                "This boot has nomodeset: the graphics drivers don't start, so the screen runs on a basic framebuffer (one resolution, no acceleration) and NVIDIA's driver can't work. Once the driver is set up, Kernel and boot → Remove boot option nomodeset takes it out".into(),
            );
        }
    }
    let foreign = foreign_mesa(&f.mesa);
    if !foreign.is_empty() {
        let list = foreign.iter().map(|(n, v)| format!("{n} ({v})")).collect::<Vec<_>>().join(", ");
        row(
            "mesa",
            "check",
            format!("Not from openSUSE: {list}. If graphics misbehave, disable the repository they come from (Repositories), then update the system with zypper dup to get openSUSE's Mesa back"),
        );
    } else if !f.mesa.is_empty() {
        row("mesa", "ok", "Mesa comes from openSUSE".into());
    }
    out
}

fn nvidia_rows(f: &Facts, row: &mut impl FnMut(&str, &str, String)) {
    let nvidia_cards: Vec<&Card> = f.cards.iter().filter(|c| c.vendor == Vendor::Nvidia).collect();
    if nvidia_cards.is_empty() {
        return;
    }
    for c in &nvidia_cards {
        match generation(c.device) {
            Generation::Unsupported => row(
                "card support",
                "not supported",
                format!("NVIDIA's current drivers don't support the {}: nouveau, built into the kernel, is its driver. Don't install NVIDIA's packages for it", c.name),
            ),
            Generation::Kepler => row(
                "card support",
                "legacy",
                format!("The {} needs NVIDIA's legacy G05 driver (470 series), which NVIDIA no longer develops and newer kernels may not build; openSUSE's G06 and G07 drivers don't support it. nouveau, built into the kernel, is the safe choice", c.name),
            ),
            Generation::ClosedOnly if f.nvidia.iter().any(|(n, _)| n.starts_with("nvidia-open-driver")) => row(
                "card support",
                "broken",
                format!("The {} is older than Turing (GTX 16xx, RTX 20xx): the open kernel module installed (nvidia-open-driver) doesn't support it. It needs the closed G06 driver: remove nvidia-open-driver-G06-signed-kmp-default and install nvidia-driver-G06-kmp-default", c.name),
            ),
            _ => {}
        }
    }
    if f.nvidia.is_empty() {
        if nvidia_cards.iter().any(|c| generation(c.device) != Generation::Unsupported) {
            row(
                "nvidia driver",
                "missing",
                "NVIDIA's driver isn't installed; nouveau drives the card (slower, no CUDA, no Vulkan on most cards). Set up driver installs it"
                    .into(),
            );
        }
        return;
    }
    let installed =
        f.nvidia.iter().find(|(n, _)| n.starts_with("nvidia-gl-") || n.starts_with("nvidia-video-")).map(|(_, v)| driver_version(v).to_owned());
    let running = nvidia_cards.iter().any(|c| c.driver.as_deref() == Some("nvidia"));
    match (&f.loaded, &f.module) {
        (Some(loaded), Some(Some(module))) if loaded != module => row(
            "nvidia driver",
            "reboot",
            format!("Updated to {module}, but {loaded} still runs until you reboot (until then apps may report a driver/library version mismatch)"),
        ),
        (Some(loaded), _) if running => row("nvidia driver", "ok", format!("NVIDIA's driver {loaded} is running")),
        (Some(loaded), _) => row("nvidia driver", "ok", format!("NVIDIA's driver {loaded} is loaded")),
        (None, Some(None)) => row(
            "kernel module",
            "broken",
            format!(
                "The running kernel {} has no NVIDIA kernel module, so the driver can't start. This happens when a kernel update arrives before the matching driver: update the system again (the driver usually follows soon), or start the previous kernel from the boot menu (Kernel and boot → Boot by default keeps it). Set up driver installs the module again",
                f.kernel
            ),
        ),
        (None, _) => row(
            "nvidia driver",
            "reboot",
            format!(
                "NVIDIA's driver{} is installed but not running yet: reboot. If it still doesn't run after a reboot, see the other rows here and Troubleshoot → Collect logs (graphics)",
                installed.as_deref().map(|v| format!(" {v}")).unwrap_or_default()
            ),
        ),
    }
    if let Some(why) = version_mismatch(&f.nvidia) {
        row(
            "versions",
            "broken",
            format!("{why}: the driver can't start like this. Set up driver installs matching packages; if a hold is in the way, release it first"),
        );
    }
    if f.secure_boot == Some(true) {
        let signed = f.nvidia.iter().any(|(n, _)| is_kmp(n) && n.contains("-signed-"));
        if f.mok_pending {
            row(
                "secure boot",
                "check",
                "Secure Boot is on and a key waits to be enrolled. At the next boot a blue screen (MOK manager) appears: choose Enroll MOK, Continue, Yes, type the password that was set for it, then reboot. Until the key is enrolled, Secure Boot refuses to load the driver".into(),
            );
        } else if signed {
            row("secure boot", "ok", "Secure Boot is on; the kernel module is signed by openSUSE, so it loads".into());
        } else if f.loaded.is_none() {
            row(
                "secure boot",
                "check",
                "Secure Boot is on and this kernel module is signed with a key made on this computer. If the driver doesn't load, that key isn't enrolled: `mokutil --list-enrolled` shows the enrolled keys. On Turing or newer cards the signed open driver (nvidia-open-driver-G06-signed) needs no key of its own".into(),
            );
        } else {
            row("secure boot", "ok", "Secure Boot is on and the driver loaded".into());
        }
    }
    if f.held.is_empty() {
        row("driver hold", "no", "Updates bring newer NVIDIA drivers. Hold driver version keeps this one".into());
    } else {
        row(
            "driver hold",
            "held",
            format!(
                "Held{}: updates leave {} alone. Release driver version lets them update again",
                installed.as_deref().map(|v| format!(" at {v}")).unwrap_or_default(),
                f.held.join(", ")
            ),
        );
    }
}

async fn status(ctx: &Context) -> Result<Output> {
    let f = facts(ctx).await;
    let mut t = Table::new(&[("item", "Item"), ("status", "Status"), ("detail", "Detail")]);
    for r in rows(&f) {
        t.push(r.to_vec());
    }
    Ok(Output::Table(t))
}

async fn set_up(ctx: &Context) -> Result<Output> {
    let (rpms, nvidia) = driver_needs(&cards(), &ctx.distro)?;
    let mut done = Vec::new();
    if nvidia {
        install_nvidia(ctx).await?;
        done.push("NVIDIA drivers".to_owned());
    }
    if !rpms.is_empty() {
        crate::packages::install_rpms(ctx, &rpms).await?;
        done.push(rpms.join(", "));
    }
    let mut msg = format!("Set up {}", done.join("; "));
    if ctx.distro.transactional || nvidia {
        msg.push_str(". Reboot to finish");
    }
    Ok(Output::Done(msg))
}

async fn hold(ctx: &Context) -> Result<Output> {
    let pkgs = nvidia_packages(ctx).await;
    if pkgs.is_empty() {
        bail!("no NVIDIA driver is installed, so there is nothing to hold");
    }
    let names: Vec<&str> = pkgs.iter().map(|(n, _)| n.as_str()).collect();
    for n in &names {
        validate::nvidia_package(n).map_err(anyhow::Error::msg)?;
    }
    let mut args = vec!["addlock"];
    args.extend(&names);
    zypper::change(ctx, &args).await?;
    let version = pkgs.iter().find(|(n, _)| !is_kmp(n)).map(|(_, v)| format!(" at {}", driver_version(v))).unwrap_or_default();
    Ok(Output::Done(format!(
        "Held the NVIDIA driver{version}: updates leave {} alone until you release it (Release driver version)",
        names.join(", ")
    )))
}

async fn release(ctx: &Context) -> Result<Output> {
    let names = held_driver_packages();
    if names.is_empty() {
        bail!("the NVIDIA driver isn't held");
    }
    for n in &names {
        validate::nvidia_package(n).map_err(anyhow::Error::msg)?;
    }
    let mut args = vec!["removelock"];
    args.extend(names.iter().map(String::as_str));
    zypper::change(ctx, &args).await?;
    Ok(Output::Done(format!("Released the NVIDIA driver ({}): updates bring newer versions again", names.join(", "))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect()
    }

    fn nvidia_card(device: u16, driver: Option<&str>) -> Card {
        Card {
            vendor: Vendor::Nvidia,
            device,
            name: "NVIDIA GA106 [GeForce RTX 3060]".into(),
            driver: driver.map(Into::into),
            pci: "0000:01:00.0".into(),
        }
    }

    fn find<'a>(rows: &'a [[String; 3]], item: &str) -> Option<&'a [String; 3]> {
        rows.iter().find(|r| r[0] == item)
    }

    #[test]
    fn lspci_names_cards() {
        let text = "00:02.0 \"VGA compatible controller\" \"Intel Corporation\" \"UHD Graphics 630\" -p00 \"Lenovo\" \"Device 3e9b\"\n\
                    00:1f.3 \"Audio device\" \"Intel Corporation\" \"Cannon Lake PCH cAVS\" \"Lenovo\" \"Device 0000\"\n\
                    01:00.0 \"3D controller\" \"NVIDIA Corporation\" \"GP107M [GeForce GTX 1050 Ti Mobile]\" -ra1 \"Lenovo\" \"Device 0000\"\n\
                    03:00.0 \"VGA compatible controller\" \"Advanced Micro Devices, Inc. [AMD/ATI]\" \"Navi 22\" -rc1 \"\" \"\"";
        assert_eq!(
            parse_lspci(text),
            vec![
                ("00:02.0".into(), "Intel UHD Graphics 630".into()),
                ("01:00.0".into(), "NVIDIA GP107M [GeForce GTX 1050 Ti Mobile]".into()),
                ("03:00.0".into(), "AMD Navi 22".into()),
            ]
        );
    }

    #[test]
    fn generations() {
        assert_eq!(generation(0x0de1), Generation::Unsupported); // GF108, Fermi
        assert_eq!(generation(0x1287), Generation::Kepler); // GK208
        assert_eq!(generation(0x0fc6), Generation::Kepler); // GK107
        assert_eq!(generation(0x1c8c), Generation::ClosedOnly); // GP107M
        assert_eq!(generation(0x13c2), Generation::ClosedOnly); // GM204
        assert_eq!(generation(0x1f95), Generation::Turing); // TU117M
        assert_eq!(generation(0x2504), Generation::Turing); // GA106
        assert_eq!(generation(0x0e1a), Generation::Unknown);
    }

    #[test]
    fn versions_must_match() {
        let ok = s(&[
            ("nvidia-open-driver-G06-signed-kmp-default", "570.144_k6.12.0_160000.5"),
            ("nvidia-video-G06", "570.144"),
            ("nvidia-gl-G06", "570.144"),
        ]);
        assert_eq!(version_mismatch(&ok), None);
        let newer = s(&[("nvidia-driver-G06-kmp-default", "570.133_k6.12.0_1"), ("nvidia-gl-G06", "570.144")]);
        let why = version_mismatch(&newer).unwrap();
        assert!(why.contains("570.133") && why.contains("570.144"), "{why}");
        let series = s(&[("nvidia-open-driver-G06-signed-kmp-default", "570.144_k6.12_1"), ("nvidia-video-G07", "580.65")]);
        assert!(version_mismatch(&series).unwrap().contains("different series"));
        // Only one half installed: nothing to compare.
        assert_eq!(version_mismatch(&s(&[("nvidia-gl-G06", "570.144")])), None);
    }

    #[test]
    fn package_series() {
        assert_eq!(series("nvidia-video-G06"), Some("G06"));
        assert_eq!(series("nvidia-open-driver-G07-signed-kmp-default"), Some("G07"));
        assert_eq!(series("kernel-firmware-nvidia-gspx-G06"), Some("G06"));
        assert_eq!(series("nvidia-settings"), None);
    }

    #[test]
    fn locks_file() {
        let text = "type: package\nmatch_type: glob\ncase_sensitive: on\nsolvable_name: nvidia-gl-G06\n\nsolvable_name: PackageKit\n";
        assert_eq!(locked_names(text), vec!["nvidia-gl-G06".to_owned(), "PackageKit".to_owned()]);
    }

    #[test]
    fn mesa_from_elsewhere() {
        let rows = s(&[("Mesa", "openSUSE"), ("Mesa-dri", "obs://build.opensuse.org/home:someone"), ("libgbm1", "SUSE LLC <https://www.suse.com/>")]);
        assert_eq!(foreign_mesa(&rows), s(&[("Mesa-dri", "obs://build.opensuse.org/home:someone")]));
    }

    #[test]
    fn the_driver_for_the_cards() {
        let tw = Distro { rolling: true, ..Default::default() };
        let intel = Card { vendor: Vendor::Intel, device: 0x3e9b, name: "Intel".into(), driver: Some("i915".into()), pci: "0000:00:02.0".into() };
        let (rpms, nvidia) = driver_needs(&[intel.clone(), nvidia_card(0x1f95, None)], &tw).unwrap();
        assert!(nvidia && rpms.contains(&"libvulkan_intel-32bit"));
        // A Fermi card alone: nothing NVIDIA has for it.
        assert!(driver_needs(&[nvidia_card(0x0de1, Some("nouveau"))], &tw).is_err());
        assert!(!driver_needs(&[intel, nvidia_card(0x0de1, Some("nouveau"))], &tw).unwrap().1);
        assert!(driver_needs(&[], &tw).is_err());
    }

    #[test]
    fn health_findings() {
        // The kernel moved on without its module; Secure Boot waits for a key.
        let f = Facts {
            cards: vec![nvidia_card(0x2504, Some("nouveau"))],
            nvidia: s(&[("nvidia-driver-G06-kmp-default", "570.144_k6.12.0_1"), ("nvidia-gl-G06", "570.144")]),
            module: Some(None),
            kernel: "6.13.1-1-default".into(),
            secure_boot: Some(true),
            mok_pending: true,
            cmdline: "BOOT_IMAGE=/boot/vmlinuz quiet nomodeset".into(),
            next_boot: Some("quiet nomodeset".into()),
            ..Default::default()
        };
        let r = rows(&f);
        assert!(find(&r, "kernel module").is_some_and(|r| r[1] == "broken" && r[2].contains("6.13.1-1-default")), "{r:?}");
        assert!(find(&r, "secure boot").is_some_and(|r| r[2].contains("Enroll MOK")));
        assert!(find(&r, "nomodeset").is_some_and(|r| r[1] == "check" && r[2].contains("Remove boot option")));
        assert!(find(&r, "driver hold").is_some_and(|r| r[1] == "no"));
        assert!(find(&r, "versions").is_none());

        // Running, updated since: reboot. Held. nomodeset already removed.
        let f = Facts {
            cards: vec![nvidia_card(0x2504, Some("nvidia"))],
            nvidia: s(&[("nvidia-open-driver-G06-signed-kmp-default", "570.153_k6.12.0_1"), ("nvidia-gl-G06", "570.153")]),
            module: Some(Some("570.153".into())),
            loaded: Some("570.144".into()),
            secure_boot: Some(true),
            cmdline: "quiet nomodeset".into(),
            next_boot: Some("quiet".into()),
            held: vec!["nvidia-gl-G06".into()],
            ..Default::default()
        };
        let r = rows(&f);
        assert!(find(&r, "nvidia driver").is_some_and(|r| r[1] == "reboot" && r[2].contains("570.144")), "{r:?}");
        assert!(find(&r, "secure boot").is_some_and(|r| r[1] == "ok"));
        assert!(find(&r, "nomodeset").is_some_and(|r| r[1] == "reboot"));
        assert!(find(&r, "driver hold").is_some_and(|r| r[1] == "held" && r[2].contains("570.153")));

        // A Pascal laptop with the open module: it can't work.
        let f = Facts {
            cards: vec![nvidia_card(0x1c8c, Some("nouveau"))],
            nvidia: s(&[("nvidia-open-driver-G06-signed-kmp-default", "570.144_k6.12.0_1"), ("nvidia-gl-G06", "570.144")]),
            ..Default::default()
        };
        assert!(find(&rows(&f), "card support").is_some_and(|r| r[1] == "broken"));

        // No NVIDIA driver: offer it, and nothing about holds.
        let f = Facts { cards: vec![nvidia_card(0x2504, Some("nouveau"))], ..Default::default() };
        let r = rows(&f);
        assert!(find(&r, "nvidia driver").is_some_and(|r| r[1] == "missing"));
        assert!(find(&r, "driver hold").is_none());

        // AMD only: Vulkan, nothing NVIDIA.
        let amd = Card { vendor: Vendor::Amd, device: 0x73df, name: "AMD Navi 22".into(), driver: Some("amdgpu".into()), pci: "0000:03:00.0".into() };
        let f = Facts { cards: vec![amd], vulkan_missing: vec!["libvulkan_radeon"], ..Default::default() };
        let r = rows(&f);
        assert!(find(&r, "vulkan").is_some_and(|r| r[1] == "missing"));
        assert!(find(&r, "nvidia driver").is_none() && find(&r, "nomodeset").is_none());
    }
}
