//! Gaming and multimedia: Steam, controllers, the SELinux gaming policy,
//! codecs and streaming, as a checklist the user can work through. The
//! graphics driver has its own module (graphics.rs); Set up gaming installs
//! it through that.
//!
//! Steam is an RPM on Tumbleweed (non-oss, needs 32-bit Vulkan). On Leap and
//! immutable systems Steam is the Flathub Flatpak, installed per user.
//!
//! Leap 16 and SLE 16 kernels start with 32-bit x86 programs turned off
//! (CONFIG_IA32_EMULATION_DEFAULT_DISABLED, for Y2038 safety), and Steam,
//! the Flatpak too, doesn't start without them. grub2-compat-ia32 turns
//! them on: it pulls in glibc-32bit and adds ia32_emulation=1 to the kernel
//! options with update-bootloader; a reboot follows.

use anyhow::{bail, Result};
use yaist_core::shell_quote as sq;
use yaist_core::{ActionSpec, Context, Distro, ModuleSpec, Output, Param, Registry, Risk, Table};

use crate::{flatpak, graphics, helper, packages, vendors, zypper};

const STEAM_FLATPAK: &str = "com.valvesoftware.Steam";
const OBS_FLATPAK: &str = "com.obsproject.Studio";
/// The virtual camera: the v4l2loopback kernel module (loaded at boot by
/// -autoload), its control tool, and v4l-utils.
const VIRTUAL_CAMERA: &[&str] = &["v4l2loopback-kmp-default", "v4l2loopback-autoload", "v4l2loopback-utils", "v4l-utils"];
const ITEMS: &[&str] = &["non-oss", "steam", "32bit", "controllers", "selinux", "gamemode", "openh264", "flathub", "streaming"];
/// Turns on 32-bit programs in the kernel (see the module comment).
const IA32_PACKAGE: &str = "grub2-compat-ia32";
const IA32_OPTION: &str = "ia32_emulation=1";

const STATUS: ActionSpec = ActionSpec {
    id: "media.status",
    title: "Gaming and media status",
    description: "Show what is set up for gaming and multimedia: Steam, controllers, the SELinux gaming policy, codecs, Flathub and streaming. The graphics driver is in graphics.status.",
    risk: Risk::Read,
    params: &[],
};

const SET_UP: ActionSpec = ActionSpec {
    id: "media.set_up",
    title: "Set up",
    description: "Set up one item of the gaming and media checklist: non-oss (the repository Steam comes from on Tumbleweed), steam, 32bit (32-bit programs, which Steam needs, the Flatpak too: off in Leap 16 and SLE 16 kernels; grub2-compat-ia32 turns them on with the kernel option ia32_emulation=1, then reboot), controllers (steam-devices), selinux (gaming policy), gamemode, openh264 (official H.264 codec), flathub or streaming (OBS Studio from Flathub and the virtual camera; Set up streaming offers other sources). The graphics driver is graphics.set_up_driver.",
    risk: Risk::Change,
    params: &[Param::choice("item", ITEMS, "What to set up")],
};

const GAMING: ActionSpec = ActionSpec {
    id: "media.set_up_gaming",
    title: "Set up gaming",
    description: "Everything for gaming in one go: the graphics driver for the GPU (as graphics.set_up_driver), Steam (RPM on Tumbleweed, Flathub Flatpak for the user on Leap and immutable systems), 32-bit programs where the kernel has them off (Leap 16, SLE 16; needs a reboot), controller support and the SELinux gaming policy.",
    risk: Risk::Change,
    params: &[],
};

const OPENH264: ActionSpec = ActionSpec {
    id: "media.openh264",
    title: "Install openh264",
    description:
        "Install the official openh264 codec (H.264 for video calls and browsers) from openSUSE's codec repository. Safe default for most people.",
    risk: Risk::Change,
    params: &[],
};

const STREAMING: ActionSpec = ActionSpec {
    id: "media.set_up_streaming",
    title: "Set up streaming",
    description: "Set up streaming and recording: OBS Studio and the virtual camera (v4l2loopback, so video calls can use OBS's output). OBS from: flathub (the Flatpak, for the user; brings its own codecs, hardware encoding works with the NVIDIA driver), packman (Packman's RPM: full codecs and NVIDIA's NVENC; switches multimedia packages to Packman after a snapshot, not for immutable systems) or opensuse (openSUSE's own RPM, on Tumbleweed only; without some codecs and features that aren't fully open, such as H.264/H.265 encoding and NVENC).",
    risk: Risk::Change,
    params: &[Param::choice("source", &["flathub", "packman", "opensuse"], "Where OBS Studio comes from").default("flathub")],
};

const PACKMAN: ActionSpec = ActionSpec {
    id: "media.packman_codecs",
    title: "Full codecs (Packman)",
    description: "Install full multimedia codecs from Packman, a third-party repository, with opi: switches ffmpeg, GStreamer and VLC codecs to Packman's builds. Takes a snapshot first, to roll back to. Not for immutable systems; Flatpak apps bring their own codecs instead.",
    risk: Risk::Dangerous,
    params: &[],
};

const OPENSUSE_CODECS: ActionSpec = ActionSpec {
    id: "media.opensuse_codecs",
    title: "Codecs back to openSUSE",
    description: "Switch the codecs (ffmpeg, GStreamer, VLC and everything else openSUSE builds) back from Packman to openSUSE's own builds, the way back from Full codecs without a rollback: the same as packages.switch_to_opensuse. Takes a snapshot first, runs zypper dup --from each enabled openSUSE repository --allow-vendor-change, then disables (default), removes or keeps Packman. Some formats (H.265, AAC encoding) may then not play in RPM apps; Flatpak apps bring their own codecs. Fixes update conflicts caused by Packman.",
    risk: Risk::Dangerous,
    params: &[vendors::PACKMAN_PARAM],
};

pub fn register(reg: &mut Registry) {
    reg.module(ModuleSpec {
        id: "media",
        title: "Gaming & media",
        tagline: "Steam, controllers, codecs, streaming (OBS Studio)",
        overview: STATUS.id,
        row_actions: &[SET_UP.id],
        overview_needs_admin: false,
    });
    reg.action(STATUS, |ctx, _| async move { status(&ctx).await });
    reg.action(SET_UP, |ctx, args| async move { set_up(&ctx, &[args.str("item")]).await });
    reg.action(GAMING, |ctx, _| async move { set_up(&ctx, GAMING_ITEMS).await });
    reg.action(OPENH264, |ctx, _| async move { set_up(&ctx, &["openh264"]).await });
    reg.action(STREAMING, |ctx, args| async move { set_up_streaming(&ctx, args.str("source")).await });
    reg.already_done(STREAMING.id, |ctx, args| async move {
        let camera = packages::rpm_installed(&ctx, VIRTUAL_CAMERA).await?.iter().all(|&i| i);
        let obs = match args.str("source") {
            "flathub" => flatpak::app_installed(&ctx, OBS_FLATPAK).await,
            _ => packages::rpm_installed(&ctx, &["obs-studio"]).await?.iter().all(|&i| i),
        };
        (camera && obs).then(|| "OBS Studio and the virtual camera are already set up".to_owned())
    });
    reg.shell(STREAMING.id, |a, d| streaming_shell(a.str("source"), d));
    reg.action(PACKMAN, |ctx, _| async move {
        let out = helper::run(&ctx, &["codecs-packman"]).await?;
        Ok(Output::Done(packman_done(&out)))
    });

    reg.action(OPENSUSE_CODECS, |ctx, args| async move { Ok(Output::Done(vendors::switch(&ctx, args.str("packman")).await?)) });
    reg.already_done(OPENSUSE_CODECS.id, |ctx, args| async move { vendors::nothing_to_switch(&ctx, args.str("packman")).await });
    reg.shell(OPENSUSE_CODECS.id, |a, d| vendors::switch_shell(a.str("packman"), d));

    reg.shell(STATUS.id, |_, _| vec!["rpm -q steam steam-devices selinux-policy-targeted-gaming".into(), "flatpak remotes --user".into()]);
    reg.shell(SET_UP.id, |a, d| shell(&[a.str("item")], d));
    reg.shell(GAMING.id, |_, d| shell(GAMING_ITEMS, d));
    reg.shell(OPENH264.id, |_, d| shell(&["openh264"], d));
    reg.shell(PACKMAN.id, |_, _| {
        vec![
            "sudo snapper create --description 'before Packman codecs' --userdata important=yes".into(),
            "sudo zypper install opi".into(),
            "opi codecs".into(),
        ]
    });
}

/// What Set up gaming sets up; 32bit only where the kernel has it off.
const GAMING_ITEMS: &[&str] = &["graphics", "steam", "32bit", "controllers", "selinux"];

/// Whether this kernel runs 32-bit x86 programs.
#[derive(Debug, PartialEq)]
enum Ia32 {
    /// Not an x86-64 computer: nothing to do.
    NotX86,
    On,
    Off,
    /// grub2-compat-ia32 (or the option) is there, the running kernel
    /// started before it: on after a reboot.
    AfterReboot,
}

/// From the running kernel's command line and its configuration
/// (/usr/lib/modules/<release>/config or /boot/config-<release>), and
/// whether the option is set for the next boot.
fn ia32_from(arch: &str, cmdline: &str, config: Option<&str>, next_boot: bool) -> Ia32 {
    if arch != "x86_64" {
        return Ia32::NotX86;
    }
    let words: Vec<&str> = cmdline.split_whitespace().collect();
    let on = if words.contains(&"ia32_emulation=1") || words.contains(&"ia32_emulation=true") {
        true
    } else if words.contains(&"ia32_emulation=0") || words.contains(&"ia32_emulation=false") {
        false
    } else {
        match config {
            Some(c) => c.lines().any(|l| l == "CONFIG_IA32_EMULATION=y") && !c.lines().any(|l| l == "CONFIG_IA32_EMULATION_DEFAULT_DISABLED=y"),
            // No configuration to read: assume on, as most kernels have it.
            None => true,
        }
    };
    match (on, next_boot) {
        (true, _) => Ia32::On,
        (false, true) => Ia32::AfterReboot,
        (false, false) => Ia32::Off,
    }
}

async fn ia32(ctx: &Context) -> Ia32 {
    let release = std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
    let release = release.trim();
    let config = std::fs::read_to_string(format!("/usr/lib/modules/{release}/config"))
        .or_else(|_| std::fs::read_to_string(format!("/boot/config-{release}")))
        .ok();
    let cmdline = std::fs::read_to_string("/proc/cmdline").unwrap_or_default();
    let next_boot = rpm_installed(ctx, IA32_PACKAGE).await;
    ia32_from(std::env::consts::ARCH, &cmdline, config.as_deref(), next_boot)
}

/// What to say after switching to Packman: how to go back, in words people
/// remember and the assistant understands (it finds the snapshot by its
/// description); the number is for the Roll back button and /commands.
fn packman_done(helper_output: &str) -> String {
    let snapshot = helper_output.lines().find_map(|l| l.strip_prefix("==> snapshot ")?.strip_suffix(" taken before the change")?.parse::<u32>().ok());
    match snapshot {
        Some(n) => format!(
            "Installed full codecs from Packman. Not happy with the third-party packages? Say \"undo Packman\" to go back to the snapshot taken before (number {n})."
        ),
        None => "Installed full codecs from Packman".into(),
    }
}

/// Steam comes as an RPM only on standard Tumbleweed.
fn steam_rpm(d: &Distro) -> bool {
    d.rolling && !d.transactional
}

pub(crate) async fn rpm_installed(ctx: &Context, pkg: &str) -> bool {
    ctx.exit_code(&["/usr/bin/rpm", "-q", "--quiet", pkg]).await.ok() == Some(0)
}

fn selinux_enabled() -> bool {
    std::path::Path::new("/sys/fs/selinux/enforce").exists()
}

async fn status(ctx: &Context) -> Result<Output> {
    let d = &ctx.distro;
    let mut t = Table::new(&[("item", "Item"), ("status", "Status"), ("detail", "Detail")]);
    let row = |t: &mut Table, item: &str, status: &str, detail: String| t.push(vec![item.into(), status.into(), detail]);

    let (steam_ok, how) = if steam_rpm(d) {
        (rpm_installed(ctx, "steam").await, "RPM from the openSUSE non-oss repository")
    } else {
        (flatpak::app_installed(ctx, STEAM_FLATPAK).await, "Flatpak from Flathub, for your user")
    };
    if steam_rpm(d) {
        let non_oss = zypper::non_oss(ctx).await.ok().flatten();
        let (state, detail) = match &non_oss {
            Some((alias, true)) => ("enabled", format!("{alias}: Steam comes from here")),
            Some((alias, false)) => ("missing", format!("{alias} is disabled; Steam comes from here")),
            None => ("missing", "openSUSE's non-oss repository is not set up; Steam comes from here".into()),
        };
        row(&mut t, "non-oss", state, detail);
    }
    row(&mut t, "steam", if steam_ok { "installed" } else { "missing" }, how.into());
    match ia32(ctx).await {
        Ia32::NotX86 => {}
        Ia32::On => row(&mut t, "32bit", "on", "32-bit programs run: Steam and Wine need them".into()),
        Ia32::Off => row(
            &mut t,
            "32bit",
            "missing",
            "32-bit programs are off in this kernel, and Steam (the Flatpak too) won't start without them: Set up turns them on, then reboot".into(),
        ),
        Ia32::AfterReboot => row(&mut t, "32bit", "reboot", "32-bit programs are turned on for the next boot: reboot to finish".into()),
    }
    row(
        &mut t,
        "controllers",
        if rpm_installed(ctx, "steam-devices").await { "installed" } else { "missing" },
        "steam-devices: rules for game controllers and VR headsets".into(),
    );
    if selinux_enabled() {
        let ok = rpm_installed(ctx, "selinux-policy-targeted-gaming").await;
        row(
            &mut t,
            "selinux",
            if ok { "installed" } else { "missing" },
            "selinux-policy-targeted-gaming: SELinux changes so games and Proton run".into(),
        );
    } else {
        row(&mut t, "selinux", "not needed", "SELinux is not enabled".into());
    }
    row(
        &mut t,
        "gamemode",
        if rpm_installed(ctx, "gamemode").await { "installed" } else { "optional" },
        "Feral GameMode: performance tweaks while a game runs".into(),
    );
    let h264 = rpm_installed(ctx, "libopenh264-8").await && rpm_installed(ctx, "mozilla-openh264").await;
    row(&mut t, "openh264", if h264 { "installed" } else { "missing" }, "Official H.264 codec for video calls and browsers".into());
    let packman = vendors::packman_enabled(ctx).await;
    let packman_detail = if d.transactional {
        "not for immutable systems: use Flatpak apps, they bring their own codecs"
    } else if packman {
        "Codecs come from the third-party Packman repository; Codecs back to openSUSE switches them back to openSUSE's builds"
    } else {
        "Full codecs from the third-party Packman repository (Full codecs button)"
    };
    row(&mut t, "packman", if packman { "enabled" } else { "optional" }, packman_detail.into());
    let flathub = flatpak::has_user_remote(ctx, flatpak::FLATHUB).await;
    row(&mut t, "flathub", if flathub { "enabled" } else { "missing" }, "Flathub for your user (flatpak --user)".into());
    let obs = if flatpak::app_installed(ctx, OBS_FLATPAK).await {
        Some("Flathub")
    } else if packages::rpm_installed(ctx, &["obs-studio"]).await.unwrap_or_default().iter().all(|&i| i) {
        Some("RPM")
    } else {
        None
    };
    let camera = packages::rpm_installed(ctx, &["v4l2loopback-kmp-default"]).await.unwrap_or_default().iter().all(|&i| i);
    let (status, detail) = match (obs, camera) {
        (Some(from), true) => ("installed", format!("OBS Studio ({from}) and the virtual camera")),
        (Some(from), false) => ("missing", format!("OBS Studio ({from}); the virtual camera is missing: Set up streaming")),
        (None, _) => ("optional", "OBS Studio and the virtual camera for streaming and recording: Set up streaming".to_owned()),
    };
    row(&mut t, "streaming", status, detail);
    Ok(Output::Table(t))
}

/// OBS Studio from the chosen source, and the virtual camera.
async fn set_up_streaming(ctx: &Context, source: &str) -> Result<Output> {
    let d = &ctx.distro;
    let (from, run) = match source {
        "flathub" => {
            flatpak::ensure_installed(ctx).await?;
            flatpak::ensure_flathub(ctx).await?;
            flatpak::install(ctx, flatpak::FLATHUB, OBS_FLATPAK).await?;
            ("the Flathub Flatpak, for you", format!("flatpak run {OBS_FLATPAK}"))
        }
        "packman" => {
            if d.transactional {
                bail!("Packman isn't for immutable systems: choose the Flathub OBS Studio, it brings its own codecs");
            }
            // As Full codecs (Packman) does it: a snapshot, then opi adds
            // Packman and switches the multimedia packages to it.
            helper::run(ctx, &["codecs-packman"]).await?;
            packages::pkg_op(ctx, "install", &["obs-studio"]).await?;
            ("Packman, with full codecs (a snapshot was taken first)", "obs".to_owned())
        }
        _ => {
            let found = zypper::query(ctx, &["search", "--match-exact", "obs-studio"]).await.unwrap_or_default();
            if !found.contains("name=\"obs-studio\"") {
                bail!("openSUSE's repositories have no OBS Studio on {}: choose Flathub (or Packman)", d.pretty);
            }
            packages::pkg_op(ctx, "install", &["obs-studio"]).await?;
            ("openSUSE's repositories (without some codecs and NVENC)", "obs".to_owned())
        }
    };
    packages::pkg_op(ctx, "install", VIRTUAL_CAMERA).await?;
    // Loaded at boot from now on; now too, so Start Virtual Camera works
    // without a reboot (on immutable systems the module is in the next
    // snapshot, so after the reboot).
    let camera = if d.transactional {
        "the virtual camera works after the reboot"
    } else if ctx.run_privileged(&["/usr/sbin/modprobe", "v4l2loopback"]).await.is_ok() {
        "the virtual camera is ready (OBS: Start Virtual Camera)"
    } else {
        "the virtual camera works after a reboot"
    };
    Ok(Output::Done(format!(
        "Set up streaming: OBS Studio from {from}; {camera}. Start OBS Studio from your applications menu (or run `{run}`); for a video call, start its virtual camera and pick \"OBS Virtual Camera\" as the camera in the call."
    )))
}

fn streaming_shell(source: &str, d: &Distro) -> Vec<String> {
    let mut cmds = match source {
        "flathub" => vec![
            format!("flatpak remote-add --user --if-not-exists {} {}", flatpak::FLATHUB, flatpak::FLATHUB_URL),
            format!("flatpak install --user {} {OBS_FLATPAK}", flatpak::FLATHUB),
        ],
        "packman" => vec![
            "sudo snapper create --description 'before Packman codecs' --userdata important=yes".into(),
            "sudo zypper install opi".into(),
            "opi codecs".into(),
            "sudo zypper install obs-studio".into(),
        ],
        _ => packages::pkg_cmd("install", "obs-studio", d),
    };
    cmds.extend(packages::pkg_cmd("install", &VIRTUAL_CAMERA.join(" "), d));
    if !d.transactional {
        cmds.push("sudo modprobe v4l2loopback".into());
    }
    cmds
}

async fn set_up(ctx: &Context, items: &[&str]) -> Result<Output> {
    // The checklist's streaming row: OBS from Flathub, the usual choice.
    if items == ["streaming"] {
        return set_up_streaming(ctx, "flathub").await;
    }
    let d = &ctx.distro;
    let mut rpms: Vec<&str> = Vec::new();
    let mut nvidia = false;
    let mut steam_flatpak = false;
    let mut flathub = false;
    let mut non_oss = false;
    let mut ia32_on = false;
    for item in items {
        match *item {
            "32bit" => ia32_on = ia32(ctx).await == Ia32::Off,
            // Set up gaming only: the driver, as Graphics sets it up.
            "graphics" => {
                let (vulkan, nv) = graphics::driver_needs(&graphics::cards(), d)?;
                rpms.extend(vulkan);
                nvidia |= nv;
            }
            "steam" if steam_rpm(d) => {
                non_oss = true;
                rpms.push("steam");
            }
            "steam" => steam_flatpak = true,
            "non-oss" => non_oss = true,
            "controllers" => rpms.push("steam-devices"),
            "selinux" if selinux_enabled() => rpms.push("selinux-policy-targeted-gaming"),
            "selinux" => {}
            "gamemode" => rpms.push("gamemode"),
            "openh264" => {
                rpms.extend(["libopenh264-8", "mozilla-openh264"]);
                if d.rolling {
                    rpms.push("gstreamer-plugin-openh264");
                }
            }
            "flathub" => flathub = true,
            other => bail!("unknown item {other}"),
        }
    }
    let mut done = Vec::new();
    let mut reboot = false;
    if ia32_on {
        // The package where the repositories have it (Leap 16), else the
        // same by hand: 32-bit glibc and the kernel option.
        let found = zypper::query(ctx, &["search", "--match-exact", IA32_PACKAGE]).await.unwrap_or_default();
        if found.contains(&format!("name=\"{IA32_PACKAGE}\"")) {
            rpms.push(IA32_PACKAGE);
        } else {
            rpms.push("glibc-32bit");
            crate::boot::set_options(ctx, &[IA32_OPTION]).await?;
        }
        done.push("32-bit programs (after the reboot)".to_owned());
        reboot = true;
    }
    if nvidia {
        graphics::install_nvidia(ctx).await?;
        done.push("NVIDIA drivers".to_owned());
    }
    if non_oss {
        // Steam lives in non-oss; enable (or add) it before installing.
        if let Some(what) = zypper::ensure_non_oss(ctx).await? {
            done.push(format!("non-oss ({what})"));
        }
    }
    if !rpms.is_empty() {
        packages::install_rpms(ctx, &rpms).await?;
        done.push(rpms.join(", "));
    }
    if flathub || steam_flatpak {
        flatpak::ensure_flathub(ctx).await?;
        done.push("Flathub for your user".into());
    }
    if steam_flatpak {
        flatpak::install(ctx, flatpak::FLATHUB, STEAM_FLATPAK).await?;
        done.push("Steam (Flatpak)".into());
    }
    let mut msg = format!("Set up {}", done.join("; "));
    if d.transactional || nvidia || reboot {
        msg.push_str(". Reboot to finish");
    }
    Ok(Output::Done(msg))
}

/// Terminal equivalent of setting up `items` on distribution `d`.
fn shell(items: &[&str], d: &Distro) -> Vec<String> {
    if items == ["streaming"] {
        return streaming_shell("flathub", d);
    }
    let mut rpms: Vec<&str> = Vec::new();
    let mut cmds = Vec::new();
    for item in items {
        match *item {
            "graphics" => cmds.extend(graphics::driver_shell(d)),
            "steam" if steam_rpm(d) => {
                cmds.push("sudo zypper modifyrepo --enable openSUSE:repo-non-oss   # Steam is in non-oss".into());
                rpms.push("steam");
            }
            "non-oss" => cmds.push("sudo zypper modifyrepo --enable openSUSE:repo-non-oss".into()),
            "steam" => {
                cmds.push(format!("flatpak remote-add --user --if-not-exists {} {}", flatpak::FLATHUB, flatpak::FLATHUB_URL));
                cmds.push(format!("flatpak install --user {} {STEAM_FLATPAK}", flatpak::FLATHUB));
            }
            // Leap 16, SLE 16: 32-bit programs, then a reboot.
            "32bit" if !d.rolling => {
                rpms.push(IA32_PACKAGE);
                cmds.push("sudo reboot   # 32-bit programs work after it".into());
            }
            "controllers" => rpms.push("steam-devices"),
            "selinux" => rpms.push("selinux-policy-targeted-gaming"),
            "gamemode" => rpms.push("gamemode"),
            "openh264" => {
                rpms.extend(["libopenh264-8", "mozilla-openh264"]);
                if d.rolling {
                    rpms.push("gstreamer-plugin-openh264");
                }
            }
            "flathub" => cmds.push(format!("flatpak remote-add --user --if-not-exists {} {}", flatpak::FLATHUB, flatpak::FLATHUB_URL)),
            _ => {}
        }
    }
    if !rpms.is_empty() {
        let list = rpms.iter().map(|p| sq(p)).collect::<Vec<_>>().join(" ");
        let cmd =
            if d.transactional { format!("sudo transactional-update --continue pkg install {list}") } else { format!("sudo zypper install {list}") };
        cmds.insert(0, cmd);
    }
    cmds
}

#[cfg(test)]
mod tests {
    use super::{ia32_from, Ia32};

    #[test]
    fn thirty_two_bit_programs() {
        let leap = "CONFIG_IA32_EMULATION=y\nCONFIG_IA32_EMULATION_DEFAULT_DISABLED=y\n";
        let tumbleweed = "CONFIG_IA32_EMULATION=y\n# CONFIG_IA32_EMULATION_DEFAULT_DISABLED is not set\n";
        assert_eq!(ia32_from("x86_64", "root=/dev/vda2 quiet", Some(leap), false), Ia32::Off);
        assert_eq!(ia32_from("x86_64", "root=/dev/vda2 quiet", Some(leap), true), Ia32::AfterReboot);
        assert_eq!(ia32_from("x86_64", "quiet ia32_emulation=1", Some(leap), true), Ia32::On);
        assert_eq!(ia32_from("x86_64", "quiet", Some(tumbleweed), false), Ia32::On);
        assert_eq!(ia32_from("x86_64", "ia32_emulation=0", Some(tumbleweed), false), Ia32::Off);
        assert_eq!(ia32_from("aarch64", "", Some(leap), false), Ia32::NotX86);
    }

    #[test]
    fn packman_tells_how_to_go_back() {
        let out = "==> /usr/bin/snapper -c root create …\n==> snapshot 57 taken before the change\n==> /usr/bin/opi -n codecs\n";
        let done = super::packman_done(out);
        assert!(done.contains("\"undo Packman\"") && done.contains("57"), "{done}");
        // No snapper configuration: no snapshot, no tip.
        assert_eq!(super::packman_done("==> /usr/bin/opi -n codecs\n"), "Installed full codecs from Packman");
    }
}
