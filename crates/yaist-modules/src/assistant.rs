//! What the local AI assistant needs from this computer: a GPU with a working
//! Vulkan driver, and on computers with two GPUs a way to run it on the
//! discrete one. AMD and Intel work with Mesa as installed; NVIDIA needs its
//! driver (nouveau has no usable Vulkan on most cards, so llama.cpp falls back
//! to the integrated GPU or the CPU). On computers with two GPUs the launcher
//! points llama-server at the discrete one itself, with the environment
//! switcherooctl would set (DRI_PRIME, or NVIDIA's PRIME offload variables):
//! switcheroo-control isn't needed, and on desktops, where the discrete card
//! drives the screen and is the default, `switcherooctl -g 1` would pick the
//! integrated one.
//!
//! Without a usable discrete GPU the launcher runs the model on the CPU
//! rather than the integrated GPU (CPU mode): slower, but it works on any
//! computer that meets the minimum below. Below the minimum the assistant
//! isn't offered; YAiST says so once and works without it.

use std::path::Path;

use anyhow::Result;
use yaist_core::{ActionSpec, Context, Distro, ModuleSpec, Output, Registry, Risk, Table};

use crate::graphics::{self, Card, Vendor};
use crate::{media, packages};

const RUNTIME: &[&str] = &["llamacpp", "libggml-vulkan"];

const STATUS: ActionSpec = ActionSpec {
    id: "assistant.status",
    title: "Assistant readiness",
    description: "Check whether this computer can run the local AI assistant: the minimum memory and processor, whether it runs on the GPU or in the slower CPU mode, the GPUs and which one the model uses, the NVIDIA driver, and the llama.cpp runtime.",
    risk: Risk::Read,
    params: &[],
};

const SET_UP: ActionSpec = ActionSpec {
    id: "assistant.set_up",
    title: "Set up",
    description:
        "Prepare this computer for the local AI assistant: the NVIDIA driver on NVIDIA cards (needs a reboot) and llama.cpp with its Vulkan backend.",
    risk: Risk::Change,
    params: &[],
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Driver {
    Loaded,
    /// Installed but not running yet: nouveau still holds the card.
    NeedsReboot,
    Missing,
}

/// Minimum for CPU mode with the default model (Qwen3-4B, 4-bit, about
/// 2.5 GB plus the context): 8 GB of RAM, which reports as a bit less, and
/// four threads; on x86-64 also AVX2, without which llama.cpp is far slower.
const MIN_MEM_KIB: u64 = 7 * 1024 * 1024;
const MIN_THREADS: usize = 4;

/// Why this computer can't run the assistant well, in plain words; `None`
/// when it meets the minimum.
pub fn below_minimum() -> Option<String> {
    let mem = yaist_core::total_memory_kib();
    let threads = std::thread::available_parallelism().map(|n| n.get()).ok();
    below_minimum_of(mem, threads, avx2())
}

fn below_minimum_of(mem_kib: Option<u64>, threads: Option<usize>, avx2: Option<bool>) -> Option<String> {
    let mut short = Vec::new();
    if let Some(kib) = mem_kib.filter(|&k| k < MIN_MEM_KIB) {
        short.push(format!("{:.1} GB of memory (8 GB needed)", kib as f64 / 1024.0 / 1024.0));
    }
    if let Some(n) = threads.filter(|&n| n < MIN_THREADS) {
        short.push(format!("{n} processor threads ({MIN_THREADS} needed)"));
    }
    if avx2 == Some(false) {
        short.push("a processor without AVX2".into());
    }
    if short.is_empty() {
        None
    } else {
        Some(format!("This computer has {}, too little for the local AI assistant. Everything else in YAiST works as usual.", short.join(" and ")))
    }
}

/// `None` where AVX2 doesn't apply (not x86-64) or can't be read.
fn avx2() -> Option<bool> {
    if !cfg!(target_arch = "x86_64") {
        return None;
    }
    let info = std::fs::read_to_string("/proc/cpuinfo").ok()?;
    let flags = info.lines().find(|l| l.starts_with("flags"))?;
    Some(flags.split_whitespace().any(|f| f == "avx2"))
}

/// A discrete GPU llama.cpp can use: NVIDIA with its driver loaded, or an
/// AMD card with memory of its own (an APU reports only a small carve-out).
/// Without one the launcher runs in CPU mode. The first in PCI address
/// order (`cards` comes from graphics::cards_in under `sys`), as the native
/// launcher picks it (the Podman container skips NVIDIA). Keep the two in
/// step, `panel_and_launcher_pick_the_same_card` checks they agree.
fn usable_discrete_gpu<'a>(sys: &Path, cards: &'a [Card]) -> Option<&'a Card> {
    cards.iter().find(|c| usable(c, vram(sys, &c.pci)))
}

fn usable(c: &Card, vram: u64) -> bool {
    match (c.vendor, c.driver.as_deref()) {
        (Vendor::Nvidia, Some("nvidia")) => true,
        (Vendor::Amd, Some("amdgpu")) => vram >= 4 << 30,
        _ => false,
    }
}

/// The card's own memory in bytes, as amdgpu reports it; 0 otherwise.
fn vram(sys: &Path, pci: &str) -> u64 {
    std::fs::read_to_string(sys.join("bus/pci/devices").join(pci).join("mem_info_vram_total")).ok().and_then(|v| v.trim().parse().ok()).unwrap_or(0)
}

struct Readiness {
    cards: Vec<Card>,
    /// `None` without an NVIDIA card.
    nvidia: Option<Driver>,
    runtime: bool,
}

pub fn register(reg: &mut Registry) {
    reg.module(ModuleSpec {
        id: "assistant",
        title: "AI assistant",
        tagline: "GPU and drivers for the local model",
        overview: STATUS.id,
        row_actions: &[],
        overview_needs_admin: false,
    });
    reg.action(STATUS, |ctx, _| async move { status(&ctx).await });
    reg.action(SET_UP, |ctx, _| async move { set_up(&ctx).await });

    reg.shell(STATUS.id, |_, _| {
        vec![
            "grep -E 'MemTotal' /proc/meminfo; nproc; grep -c avx2 /proc/cpuinfo".into(),
            "lspci | grep -iE 'vga|3d'".into(),
            "lsmod | grep -E '^(nvidia|nouveau)'".into(),
            format!("rpm -q {}", RUNTIME.join(" ")),
        ]
    });
    // What this computer needs, as set_up decides it: the NVIDIA driver
    // only with an NVIDIA card whose driver isn't loaded.
    reg.shell(SET_UP.id, |_, d| {
        if crate::handbook::writing() {
            return setup_recipe(d, Hardware::Any);
        }
        let nvidia = graphics::cards().iter().any(|c| c.vendor == Vendor::Nvidia) && !Path::new("/sys/module/nvidia").exists();
        setup_recipe(d, Hardware::This { nvidia })
    });
}

/// Whose set-up a recipe shows.
#[derive(Clone, Copy)]
enum Hardware {
    /// This computer: whether it has an NVIDIA card that needs its driver.
    This { nvidia: bool },
    /// Any computer (the handbook): every step, each saying when it applies.
    Any,
}

/// The set-up in the terminal.
fn setup_recipe(d: &Distro, hw: Hardware) -> Vec<String> {
    let z = if d.transactional { "sudo transactional-update --continue run zypper" } else { "sudo zypper" };
    let (nvidia, any) = match hw {
        Hardware::This { nvidia } => (nvidia, false),
        Hardware::Any => (true, true),
    };
    let mut cmds = Vec::new();
    if nvidia {
        let nv = if d.rolling { "openSUSE-repos-Tumbleweed-NVIDIA" } else { "openSUSE-repos-Leap-NVIDIA" };
        let when = if any { "   # only with an NVIDIA card: its driver" } else { "   # the NVIDIA driver" };
        cmds.push(format!("{z} install {nv} && {z} refresh-services && {z} install-new-recommends{when}"));
    }
    cmds.push(format!("{z} install {}", RUNTIME.join(" ")));
    cmds
}

async fn readiness(ctx: &Context) -> Readiness {
    let cards = graphics::cards();
    let nvidia = if !cards.iter().any(|c| c.vendor == Vendor::Nvidia) {
        None
    } else if Path::new("/sys/module/nvidia").exists() {
        Some(Driver::Loaded)
    } else if graphics::nvidia_installed(ctx).await {
        Some(Driver::NeedsReboot)
    } else {
        Some(Driver::Missing)
    };
    let mut runtime = Path::new("/usr/bin/llama-server").exists();
    for p in RUNTIME {
        runtime &= media::rpm_installed(ctx, p).await;
    }
    Readiness { cards, nvidia, runtime }
}

async fn status(ctx: &Context) -> Result<Output> {
    let r = readiness(ctx).await;
    let mut t = Table::new(&[("item", "Item"), ("status", "Status"), ("detail", "Detail")]);
    let short = below_minimum();
    t.push(vec![
        "requirements".into(),
        if short.is_some() { "not met".into() } else { "met".into() },
        short.unwrap_or_else(|| "At least 8 GB of memory and 4 processor threads (AVX2 on x86-64)".into()),
    ]);
    let (mode, detail) = match usable_discrete_gpu(Path::new("/sys"), &r.cards) {
        Some(c) => ("gpu", format!("The assistant runs on {}", c.name)),
        None => (
            "cpu",
            "No usable discrete GPU: the assistant runs on the processor, more slowly (the first reply can take up to half a minute). On NVIDIA cards, Set up installs the driver that makes the GPU usable".into(),
        ),
    };
    t.push(vec!["mode".into(), mode.into(), detail]);
    let names: Vec<&str> = r.cards.iter().map(|c| c.name.as_str()).collect();
    t.push(vec![
        "gpu".into(),
        if r.cards.is_empty() { "none".into() } else { "found".into() },
        if r.cards.is_empty() { "No GPU found".into() } else { names.join(", ") },
    ]);
    if let Some(d) = r.nvidia {
        let (state, detail) = match d {
            Driver::Loaded => ("loaded", "The NVIDIA driver is running"),
            Driver::NeedsReboot => ("reboot", "Installed; reboot to replace nouveau with it"),
            Driver::Missing => ("missing", "Without it the assistant can't use the NVIDIA card and runs on the processor"),
        };
        t.push(vec!["nvidia driver".into(), state.into(), detail.into()]);
    }
    t.push(vec![
        "runtime".into(),
        if r.runtime { "installed".into() } else { "missing".into() },
        "llama.cpp with the Vulkan backend (llamacpp, libggml-vulkan)".into(),
    ]);
    Ok(Output::Table(t))
}

async fn set_up(ctx: &Context) -> Result<Output> {
    let r = readiness(ctx).await;
    let mut done = Vec::new();
    let mut reboot = r.nvidia == Some(Driver::NeedsReboot);
    if r.nvidia == Some(Driver::Missing) {
        graphics::install_nvidia(ctx).await?;
        done.push("NVIDIA drivers".to_owned());
        reboot = true;
    }
    let mut rpms: Vec<&str> = Vec::new();
    if !r.runtime {
        rpms.extend(RUNTIME);
    }
    if !rpms.is_empty() {
        packages::install_rpms(ctx, &rpms).await?;
        done.push(rpms.join(", "));
    }
    if done.is_empty() && !reboot {
        return Ok(Output::Done("Nothing to do: this computer is ready for the assistant".into()));
    }
    let mut msg = if done.is_empty() { "Nothing new to install".to_owned() } else { format!("Set up {}", done.join("; ")) };
    if reboot || ctx.distro.transactional {
        msg.push_str(". Reboot to finish, then start the assistant");
    }
    Ok(Output::Done(msg))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_recipe_fits_the_hardware() {
        let leap = Distro::from_os_release("ID=opensuse-leap\nVERSION_ID=16.1\n", false);
        let plain = setup_recipe(&leap, Hardware::This { nvidia: false }).join("\n");
        assert!(!plain.contains("NVIDIA") && plain.contains("libggml-vulkan"), "{plain}");
        let laptop = setup_recipe(&leap, Hardware::This { nvidia: true }).join("\n");
        assert!(laptop.contains("openSUSE-repos-Leap-NVIDIA"), "{laptop}");
        assert!(!laptop.contains("# NVIDIA:"), "a real command, not a comment");
        let book = setup_recipe(&leap, Hardware::Any).join("\n");
        assert!(book.contains("only with an NVIDIA card") && !book.contains("switcheroo"), "{book}");
    }

    fn card(vendor: Vendor, driver: &str, name: &str) -> Card {
        Card { vendor, device: 0, name: name.into(), driver: Some(driver.into()), pci: "0000:00:00.0".into() }
    }

    #[test]
    fn the_discrete_gpu() {
        // Ryzen 7 7700 with a Radeon RX 6800: both AMD, the iGPU only has
        // its carve-out.
        let igpu = card(Vendor::Amd, "amdgpu", "AMD Raphael");
        let rx6800 = card(Vendor::Amd, "amdgpu", "AMD Navi 21 [Radeon RX 6800]");
        assert!(!usable(&igpu, 512 << 20));
        assert!(usable(&rx6800, 16 << 30));
        // NVIDIA only with its driver, whatever memory sysfs reports.
        assert!(usable(&card(Vendor::Nvidia, "nvidia", "NVIDIA"), 0));
        assert!(!usable(&card(Vendor::Nvidia, "nouveau", "NVIDIA"), 0));
        assert!(!usable(&card(Vendor::Intel, "i915", "Intel"), 0));
    }

    /// A made-up /sys: AMD cards at the given PCI addresses with their VRAM
    /// in GiB, and DRM's card0, card1… in the order given, which need not be
    /// the PCI order.
    fn fake_sys(name: &str, cards: &[(&str, u64)]) -> std::path::PathBuf {
        let sys = std::env::temp_dir().join(format!("yaist-sys-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&sys);
        let amdgpu = sys.join("bus/pci/drivers/amdgpu");
        std::fs::create_dir_all(&amdgpu).unwrap();
        std::fs::create_dir_all(sys.join("class/drm")).unwrap();
        for (i, (pci, gib)) in cards.iter().enumerate() {
            let dev = sys.join("bus/pci/devices").join(pci);
            std::fs::create_dir_all(&dev).unwrap();
            std::fs::write(dev.join("class"), "0x030000\n").unwrap();
            std::fs::write(dev.join("vendor"), "0x1002\n").unwrap();
            std::fs::write(dev.join("device"), "0x73bf\n").unwrap();
            std::fs::write(dev.join("mem_info_vram_total"), format!("{}\n", gib << 30)).unwrap();
            std::os::unix::fs::symlink(&amdgpu, dev.join("driver")).unwrap();
            std::fs::create_dir_all(sys.join(format!("class/drm/card{i}"))).unwrap();
            std::os::unix::fs::symlink(&dev, sys.join(format!("class/drm/card{i}/device"))).unwrap();
        }
        sys
    }

    /// What scripts/llm-server.sh's usable_discrete_gpu says under `sys`.
    fn launcher_pick(sys: &Path, backend: &str) -> String {
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/llm-server.sh");
        let text = std::fs::read_to_string(script).unwrap();
        let start = text.find("usable_discrete_gpu() {").unwrap();
        let end = start + text[start..].find("\n}\n").unwrap() + 3;
        let out = std::process::Command::new("bash")
            .arg("-c")
            .arg(format!("{}\nusable_discrete_gpu \"$1\" \"$2\"", &text[start..end]))
            .arg("bash")
            .arg(sys)
            .arg(backend)
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    }

    #[test]
    fn panel_and_launcher_pick_the_same_card() {
        // Two usable cards, DRM's card0 at the higher PCI address: both
        // take the first by PCI address, 03:00.0.
        let sys = fake_sys("two", &[("0000:09:00.0", 8), ("0000:03:00.0", 16)]);
        let cards = graphics::cards_in(&sys, "");
        assert_eq!(usable_discrete_gpu(&sys, &cards).map(|c| c.pci.as_str()), Some("0000:03:00.0"));
        assert_eq!(launcher_pick(&sys, "native"), "amd 0000:03:00.0");
        // An APU's carve-out first by PCI address: both skip it.
        let apu = fake_sys("apu", &[("0000:09:00.0", 16), ("0000:03:00.0", 1)]);
        let cards = graphics::cards_in(&apu, "");
        assert_eq!(usable_discrete_gpu(&apu, &cards).map(|c| c.pci.as_str()), Some("0000:09:00.0"));
        assert_eq!(launcher_pick(&apu, "native"), "amd 0000:09:00.0");
        let _ = std::fs::remove_dir_all(sys);
        let _ = std::fs::remove_dir_all(apu);
    }

    #[test]
    fn podman_skips_nvidia_and_keeps_looking_for_amd() {
        let sys = fake_sys("mixed", &[("0000:03:00.0", 8), ("0000:09:00.0", 8)]);
        let first = sys.join("bus/pci/devices/0000:03:00.0");
        let nvidia = sys.join("bus/pci/drivers/nvidia");
        std::fs::create_dir_all(&nvidia).unwrap();
        std::fs::write(first.join("vendor"), "0x10de\n").unwrap();
        std::fs::remove_file(first.join("driver")).unwrap();
        std::os::unix::fs::symlink(nvidia, first.join("driver")).unwrap();

        assert_eq!(launcher_pick(&sys, "native"), "nvidia 0000:03:00.0");
        assert_eq!(launcher_pick(&sys, "podman"), "amd 0000:09:00.0");
        std::fs::remove_dir_all(sys).unwrap();
    }

    const GIB: u64 = 1024 * 1024;

    #[test]
    fn minimum() {
        // Lenovo Legion Y530: i7-8750H (12 threads, AVX2), 16 GB.
        assert_eq!(below_minimum_of(Some(15 * GIB + GIB / 2), Some(12), Some(true)), None);
        // An 8 GB machine reports a bit less.
        assert_eq!(below_minimum_of(Some(7 * GIB + GIB / 2), Some(4), Some(true)), None);
        assert_eq!(below_minimum_of(None, None, None), None);
        let small = below_minimum_of(Some(3 * GIB + GIB / 2), Some(2), Some(false)).unwrap();
        assert!(small.contains("3.5 GB of memory") && small.contains("2 processor threads") && small.contains("AVX2"), "{small}");
        assert!(small.ends_with("Everything else in YAiST works as usual."));
    }
}
