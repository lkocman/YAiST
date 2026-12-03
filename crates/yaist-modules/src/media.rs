//! Gaming and multimedia: graphics drivers, Steam, controllers, the SELinux
//! gaming policy and codecs, as a checklist the user can work through.
//!
//! Steam is an RPM on Tumbleweed (non-oss, needs 32-bit Vulkan). Leap has no
//! 32-bit libraries and immutable systems keep apps out of the base system,
//! so there Steam is the Flathub Flatpak, installed per user.

use anyhow::{bail, Result};
use yaist_core::shell_quote as sq;
use yaist_core::{ActionSpec, Context, Distro, ModuleSpec, Output, Param, Registry, Risk, Table};

use crate::{flatpak, helper, packages, vendors, zypper};

const STEAM_FLATPAK: &str = "com.valvesoftware.Steam";
const OBS_FLATPAK: &str = "com.obsproject.Studio";
/// The virtual camera: the v4l2loopback kernel module (loaded at boot by
/// -autoload), its control tool, and v4l-utils.
const VIRTUAL_CAMERA: &[&str] = &["v4l2loopback-kmp-default", "v4l2loopback-autoload", "v4l2loopback-utils", "v4l-utils"];
const ITEMS: &[&str] = &["graphics", "non-oss", "steam", "controllers", "selinux", "gamemode", "openh264", "flathub", "streaming"];

const STATUS: ActionSpec = ActionSpec {
    id: "media.status",
    title: "Gaming and media status",
    description: "Show what is set up for gaming and multimedia: graphics driver for the detected GPU, Steam, controllers, the SELinux gaming policy, codecs and Flathub.",
    risk: Risk::Read,
    params: &[],
};

const SET_UP: ActionSpec = ActionSpec {
    id: "media.set_up",
    title: "Set up",
    description: "Set up one item of the gaming and media checklist: graphics (Vulkan driver, or NVIDIA drivers), non-oss (the repository Steam comes from on Tumbleweed), steam, controllers (steam-devices), selinux (gaming policy), gamemode, openh264 (official H.264 codec), flathub or streaming (OBS Studio from Flathub and the virtual camera; Set up streaming offers other sources).",
    risk: Risk::Change,
    params: &[Param::choice("item", ITEMS, "What to set up")],
};

const GAMING: ActionSpec = ActionSpec {
    id: "media.set_up_gaming",
    title: "Set up gaming",
    description: "Everything for gaming in one go: graphics driver for the GPU, Steam (RPM on Tumbleweed, Flathub Flatpak for the user on Leap and immutable systems), controller support and the SELinux gaming policy.",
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
        tagline: "Steam, graphics drivers, codecs, streaming (OBS Studio)",
        overview: STATUS.id,
        row_actions: &[SET_UP.id],
        overview_needs_admin: false,
    });
    reg.action(STATUS, |ctx, _| async move { status(&ctx).await });
    reg.action(SET_UP, |ctx, args| async move { set_up(&ctx, &[args.str("item")]).await });
    reg.action(GAMING, |ctx, _| async move { set_up(&ctx, &["graphics", "steam", "controllers", "selinux"]).await });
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

    reg.shell(STATUS.id, |_, _| {
        vec!["lspci | grep -iE 'vga|3d'".into(), "rpm -q steam steam-devices selinux-policy-targeted-gaming".into(), "flatpak remotes --user".into()]
    });
    reg.shell(SET_UP.id, |a, d| shell(&[a.str("item")], d));
    reg.shell(GAMING.id, |_, d| shell(&["graphics", "steam", "controllers", "selinux"], d));
    reg.shell(OPENH264.id, |_, d| shell(&["openh264"], d));
    reg.shell(PACKMAN.id, |_, _| {
        vec![
            "sudo snapper create --description 'before Packman codecs' --userdata important=yes".into(),
            "sudo zypper install opi".into(),
            "opi codecs".into(),
        ]
    });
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

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Vendor {
    Amd,
    Intel,
    Nvidia,
}

/// GPUs from /sys (vendor) and, when available, lspci (model names).
pub(crate) fn gpus() -> Vec<(Vendor, String)> {
    let mut found = Vec::new();
    if let Ok(dir) = std::fs::read_dir("/sys/class/drm") {
        for e in dir.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if !name.starts_with("card") || name.contains('-') {
                continue;
            }
            let vendor = std::fs::read_to_string(e.path().join("device/vendor")).unwrap_or_default();
            let v = match vendor.trim() {
                "0x1002" => Vendor::Amd,
                "0x8086" => Vendor::Intel,
                "0x10de" => Vendor::Nvidia,
                _ => continue,
            };
            if !found.iter().any(|(f, _)| *f == v) {
                found.push((v, String::new()));
            }
        }
    }
    let lspci =
        std::process::Command::new("/usr/bin/lspci").arg("-mm").output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    for (v, desc) in found.iter_mut() {
        let key = match v {
            Vendor::Amd => "AMD",
            Vendor::Intel => "Intel",
            Vendor::Nvidia => "NVIDIA",
        };
        *desc = lspci
            .lines()
            .filter(|l| l.contains("VGA") || l.contains("3D controller") || l.contains("Display controller"))
            .filter_map(|l| {
                let f: Vec<&str> = l.split('"').filter(|x| !x.trim().is_empty()).collect();
                (f.len() >= 4 && f[2].contains(key)).then(|| format!("{key} {}", f[3]))
            })
            .next()
            .unwrap_or_else(|| key.to_owned());
    }
    found
}

/// Steam comes as an RPM only on standard Tumbleweed.
fn steam_rpm(d: &Distro) -> bool {
    d.rolling && !d.transactional
}

fn vulkan_rpms(v: Vendor, d: &Distro) -> Vec<&'static str> {
    let base = match v {
        Vendor::Amd => "libvulkan_radeon",
        Vendor::Intel => "libvulkan_intel",
        Vendor::Nvidia => return Vec::new(),
    };
    if steam_rpm(d) {
        // The Steam RPM is 32-bit underneath.
        vec![base, if base == "libvulkan_radeon" { "libvulkan_radeon-32bit" } else { "libvulkan_intel-32bit" }, "libvulkan1-32bit"]
    } else {
        vec![base]
    }
}

pub(crate) async fn rpm_installed(ctx: &Context, pkg: &str) -> bool {
    ctx.exit_code(&["/usr/bin/rpm", "-q", "--quiet", pkg]).await.ok() == Some(0)
}

pub(crate) async fn nvidia_installed(ctx: &Context) -> bool {
    ctx.run(&["/usr/bin/rpm", "-qa", "nvidia-*G0[0-9]*"]).await.map(|o| !o.trim().is_empty()).unwrap_or(false)
}

fn selinux_enabled() -> bool {
    std::path::Path::new("/sys/fs/selinux/enforce").exists()
}

async fn status(ctx: &Context) -> Result<Output> {
    let d = &ctx.distro;
    let mut t = Table::new(&[("item", "Item"), ("status", "Status"), ("detail", "Detail")]);
    let row = |t: &mut Table, item: &str, status: &str, detail: String| t.push(vec![item.into(), status.into(), detail]);

    let gpus = gpus();
    let mut graphics_ok = !gpus.is_empty();
    let mut names = Vec::new();
    for (v, desc) in &gpus {
        names.push(desc.clone());
        let ok = if *v == Vendor::Nvidia {
            nvidia_installed(ctx).await
        } else {
            let mut all = true;
            for p in vulkan_rpms(*v, d) {
                all &= rpm_installed(ctx, p).await;
            }
            all
        };
        graphics_ok &= ok;
    }
    let driver = if gpus.iter().any(|(v, _)| *v == Vendor::Nvidia) { "NVIDIA drivers" } else { "Vulkan (Mesa)" };
    row(
        &mut t,
        "graphics",
        if graphics_ok { "installed" } else { "missing" },
        format!("{}: {driver}", if names.is_empty() { "no GPU found".into() } else { names.join(", ") }),
    );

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
    let gpus = gpus();
    let mut rpms: Vec<&str> = Vec::new();
    let mut nvidia = false;
    let mut steam_flatpak = false;
    let mut flathub = false;
    let mut non_oss = false;
    for item in items {
        match *item {
            "graphics" => {
                for (v, _) in &gpus {
                    match v {
                        Vendor::Nvidia => nvidia = true,
                        v => rpms.extend(vulkan_rpms(*v, d)),
                    }
                }
                if gpus.is_empty() {
                    bail!("no AMD, Intel or NVIDIA GPU found");
                }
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
    if nvidia {
        helper::run(ctx, &["nvidia-setup", if d.rolling { "tumbleweed" } else { "leap" }]).await?;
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
    if d.transactional || nvidia {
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
            "graphics" => {
                // Shown for every vendor: the GPU is only known at run time.
                cmds.push(format!("# AMD: {}", vulkan_rpms(Vendor::Amd, d).join(" ")));
                cmds.push(format!("# Intel: {}", vulkan_rpms(Vendor::Intel, d).join(" ")));
                let nv = if d.rolling { "openSUSE-repos-Tumbleweed-NVIDIA" } else { "openSUSE-repos-Leap-NVIDIA" };
                let z = if d.transactional { "sudo transactional-update --continue run zypper" } else { "sudo zypper" };
                cmds.push(format!("# NVIDIA: {z} install {nv} && {z} refresh-services && {z} install-new-recommends"));
            }
            "steam" if steam_rpm(d) => {
                cmds.push("sudo zypper modifyrepo --enable openSUSE:repo-non-oss   # Steam is in non-oss".into());
                rpms.push("steam");
            }
            "non-oss" => cmds.push("sudo zypper modifyrepo --enable openSUSE:repo-non-oss".into()),
            "steam" => {
                cmds.push(format!("flatpak remote-add --user --if-not-exists {} {}", flatpak::FLATHUB, flatpak::FLATHUB_URL));
                cmds.push(format!("flatpak install --user {} {STEAM_FLATPAK}", flatpak::FLATHUB));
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
    #[test]
    fn packman_tells_how_to_go_back() {
        let out = "==> /usr/bin/snapper -c root create …\n==> snapshot 57 taken before the change\n==> /usr/bin/opi -n codecs\n";
        let done = super::packman_done(out);
        assert!(done.contains("\"undo Packman\"") && done.contains("57"), "{done}");
        // No snapper configuration: no snapshot, no tip.
        assert_eq!(super::packman_done("==> /usr/bin/opi -n codecs\n"), "Installed full codecs from Packman");
    }
}
