//! Boot: the boot loader, installed kernels, the kernel command line and
//! crash dumps (kdump). Everything that touches the boot loader goes through
//! update-bootloader (pbl), which works the same for grub2, grub2-efi,
//! grub2-bls and systemd-boot, so YAiST never edits /etc/default/grub or BLS
//! entries itself.
//!
//! Reading needs no root: `update-bootloader --show`, `--get-option` and
//! `--default-settings` work as a user (pbl logs to stderr when it can't
//! write /var/log/pbl.log). Changes run update-bootloader as root, with
//! `--config` so the boot menu is rewritten too (`--add-option` alone only
//! edits /etc/default/grub or /etc/kernel/cmdline). On immutable systems
//! they run inside a new snapshot (`transactional-update run`), and kdump
//! uses transactional-update's own `setup-kdump`.
//!
//! The overview also answers the common "it stopped booting after an
//! update" questions without root: the boot mode, the EFI system partition
//! and its free space (grub2-bls and systemd-boot keep every kernel and
//! initrd there), Secure Boot and pending key enrolments (EFI variables,
//! readable by users), and signs of an update that did not finish. The
//! repair rebuilds the initrds the way transactional-update does
//! (`sdbootutil mkinitrd` on BLS systems, `dracut --regenerate-all`
//! otherwise) and rewrites the boot menu with `update-bootloader --config`.

use std::cmp::Ordering;
use std::path::Path;

use anyhow::{anyhow, bail, Result};
use yaist_core::shell_quote as sq;
use yaist_core::{validate, ActionSpec, Context, ModuleSpec, Output, Param, Registry, Risk, Table};

use crate::{helper, systemd, zypper};

const PBL: &str = "/usr/sbin/update-bootloader";
const KDUMPTOOL: &str = "/usr/sbin/kdumptool";
/// systemd-boot's vendor GUID for its EFI variables (LoaderEntryDefault).
const LOADER_EFIVARS: &str = "4a67b082-0a4c-41cf-b6c7-440b29bb8c4f";
/// Kernel image names by architecture, as pbl looks for them.
const IMAGES: &[&str] = &["vmlinuz", "Image", "vmlinux", "image", "zImage"];
/// The EFI global variables' GUID (SecureBoot, SetupMode).
const EFI_GLOBAL: &str = "8be4df61-93ca-11d2-aa0d-00e098032b8c";
/// shim's GUID for its variables (MokNew, MokDel, MokSBStateRT).
const SHIM_EFIVARS: &str = "605dab50-e046-4300-abb6-3dd810dd8b23";
const EFIVARS: &str = "/sys/firmware/efi/efivars";
const ZYPP_HISTORY: &str = "/var/log/zypp/history";
const MIB: u64 = 1024 * 1024;
/// Free space a kernel update needs on the EFI system partition with
/// grub2-bls or systemd-boot: a kernel and its initrd (often 80-120 MiB).
const ESP_LOW_BLS: u64 = 128 * MIB;
/// With GRUB the partition only holds the boot loader itself.
const ESP_LOW: u64 = 16 * MIB;
/// Below this, rebuilding the initrds on the partition would fail half-way.
const ESP_REPAIR_MIN: u64 = 64 * MIB;

const OPTION: Param =
    Param::text("option", "Boot option: key or key=value, e.g. nomodeset or mitigations=auto (no spaces)").check(validate::boot_option);

const OVERVIEW: ActionSpec = ActionSpec {
    id: "boot.overview",
    title: "Boot overview",
    description: "Show how the computer boots and whether anything stands in the way: the boot mode (UEFI or legacy BIOS) and boot loader (GRUB, grub2-bls, systemd-boot), the EFI system partition's free space (warns when it is nearly full, a common reason kernel updates fail), Secure Boot and pending key (MOK) enrolments, whether the last update finished (kernels without boot files, failed package scripts, duplicate packages, a newer kernel waiting for a reboot), the running and default kernels, boot options, how many kernels zypper keeps and crash dumps (kdump). Ends with the next step to take.",
    risk: Risk::Read,
    params: &[],
};

const KERNELS: ActionSpec = ActionSpec {
    id: "boot.kernels",
    title: "Kernels",
    description: "List the installed kernels: which one is running, which one boots by default, and the boot entry of each.",
    risk: Risk::Read,
    params: &[],
};

const SET_DEFAULT: ActionSpec = ActionSpec {
    id: "boot.set_default",
    title: "Boot by default",
    description: "Make a boot entry the one the boot menu starts by default (update-bootloader --default). Use the entry names from boot.kernels.",
    risk: Risk::Change,
    params: &[Param::text("entry", "Boot entry, as listed by boot.kernels").check(validate::boot_entry)],
};

const ADD_OPTION: ActionSpec = ActionSpec {
    id: "boot.add_option",
    title: "Add boot option",
    description: "Add a kernel boot option, or change its value (e.g. nomodeset, quiet, mitigations=auto), with update-bootloader. Takes a snapper snapshot first and shows the boot options before and after. Takes effect after a reboot.",
    risk: Risk::Dangerous,
    params: &[OPTION],
};

const REMOVE_OPTION: ActionSpec = ActionSpec {
    id: "boot.remove_option",
    title: "Remove boot option",
    description: "Remove a kernel boot option with update-bootloader (a bare key such as splash removes it with any value). Takes a snapper snapshot first and shows the boot options before and after. Takes effect after a reboot.",
    risk: Risk::Dangerous,
    params: &[OPTION],
};

const PURGE_KERNELS: ActionSpec = ActionSpec {
    id: "boot.purge_kernels",
    title: "Remove old kernels",
    description: "Remove the kernels zypper doesn't keep (zypper purge-kernels): it keeps what multiversion.kernels says (usually the newest, the one before and the running one) and removes the rest, such as those left from before an upgrade (Leap 16.0 kernels on 16.1). Frees space in /boot or the EFI system partition. Lists what goes and what stays first; on immutable systems it runs in a new snapshot.",
    risk: Risk::Change,
    params: &[],
};

const REMOVE_KERNEL: ActionSpec = ActionSpec {
    id: "boot.remove_kernel",
    title: "Remove kernel",
    description: "Uninstall one installed kernel with zypper; the boot menu is updated with it. Never the running kernel or the last one.",
    risk: Risk::Dangerous,
    params: &[Param::text("version", "Kernel version, as listed (uname -r form)").check(validate::kernel_version)],
};

const REPAIR: ActionSpec = ActionSpec {
    id: "boot.repair",
    title: "Repair boot files",
    description: "Rebuild the initrd of every installed kernel and rewrite the boot menu (update-bootloader --config), for a system that stopped booting, or only boots an older kernel, after an update that did not finish. With grub2-bls and systemd-boot the initrds are rebuilt on the EFI system partition (sdbootutil mkinitrd), otherwise with dracut --regenerate-all. Takes a snapper snapshot first; on immutable systems it runs in a new snapshot (transactional-update initrd). Takes effect at the next boot.",
    risk: Risk::Dangerous,
    params: &[],
};

const ENABLE_KDUMP: ActionSpec = ActionSpec {
    id: "boot.enable_kdump",
    title: "Enable crash dumps",
    description: "Turn on kdump: installs it if needed, reserves memory for it with the crashkernel= boot option (the size kdump calculates) and enables kdump.service. After the next reboot, a kernel crash leaves a dump in /var/crash for a bug report.",
    risk: Risk::Change,
    params: &[],
};

pub fn register(reg: &mut Registry) {
    reg.module(ModuleSpec {
        id: "boot",
        title: "Kernel and boot",
        tagline: "Kernels and boot options",
        overview: KERNELS.id,
        row_actions: &[SET_DEFAULT.id, REMOVE_KERNEL.id],
        overview_needs_admin: false,
    });

    reg.action(OVERVIEW, |ctx, _| async move { overview(&ctx).await });
    reg.action(KERNELS, |ctx, _| async move { kernels_table(&ctx).await });

    reg.action(SET_DEFAULT, |ctx, args| async move {
        let entry = args.str("entry");
        let loader = require_loader(&ctx).await?;
        if is_grub(&loader) {
            let default = grub_setting("GRUB_DEFAULT");
            if default != "saved" {
                bail!("GRUB_DEFAULT is '{default}' in /etc/default/grub, so GRUB ignores a saved default entry. YAiST doesn't edit that file; set GRUB_DEFAULT=saved there first.");
            }
        }
        change(&ctx, &["--default", entry]).await?;
        // grub2-set-default doesn't always fail when grub2-editenv does.
        if is_grub(&loader) && !ctx.distro.transactional && grub_saved_entry().is_some_and(|e| e != entry) {
            bail!("update-bootloader finished, but /boot/grub2/grubenv still names another default entry");
        }
        Ok(Output::Done(format!("{entry} is now the default boot entry{}", next_boot(&ctx))))
    });

    reg.action(ADD_OPTION, |ctx, args| async move { set_option(&ctx, args.str("option"), true).await });
    reg.action(REMOVE_OPTION, |ctx, args| async move { set_option(&ctx, args.str("option"), false).await });

    reg.action(PURGE_KERNELS, |ctx, _| async move { purge(&ctx).await });
    reg.already_done(PURGE_KERNELS.id, |ctx, _| async move {
        let kernels = installed_kernels(&ctx).await;
        let gone = purge_plan(&kernels, &running_kernel(), &multiversion_kernels())?;
        gone.is_empty()
            .then(|| format!("no old kernel to remove: the {} installed are the ones zypper keeps ({})", kernels.len(), multiversion_kernels()))
    });
    reg.shell(PURGE_KERNELS.id, |_, d| {
        vec![if d.transactional {
            "sudo transactional-update --continue run zypper --non-interactive purge-kernels".into()
        } else {
            "sudo zypper purge-kernels   # keeps what multiversion.kernels says".into()
        }]
    });
    reg.action(REMOVE_KERNEL, |ctx, args| async move {
        let version = args.str("version");
        let package = removable(&ctx, version).await?;
        if ctx.distro.transactional {
            zypper::transactional(&ctx, &["pkg", "remove", &package]).await?;
        } else {
            zypper::interactive(&ctx, &["remove", "--", &package]).await?;
        }
        let when = if ctx.distro.transactional { next_boot(&ctx) } else { "" };
        Ok(Output::Done(format!("Removed kernel {version} ({package}){when}")))
    });

    reg.action(ENABLE_KDUMP, |ctx, _| async move { enable_kdump(&ctx).await });
    reg.action(REPAIR, |ctx, _| async move { repair(&ctx).await });

    reg.already_done(SET_DEFAULT.id, |ctx, args| async move {
        let entry = args.str("entry");
        (default_entry(&loader(&ctx).await).as_deref() == Some(entry)).then(|| format!("{entry} is already the default boot entry"))
    });
    reg.already_done(ADD_OPTION.id, |ctx, args| async move {
        let opt = args.str("option");
        let key = opt.split('=').next().unwrap_or(opt);
        (get_option(&ctx, key).await? == opt).then(|| format!("{opt} is already among the boot options"))
    });
    reg.already_done(REMOVE_OPTION.id, |ctx, args| async move {
        let opt = args.str("option");
        get_option(&ctx, opt).await?.is_empty().then(|| format!("{opt} is not among the boot options"))
    });
    reg.already_done(REMOVE_KERNEL.id, |ctx, args| async move {
        let version = args.str("version");
        (!installed_kernels(&ctx).await.iter().any(|k| k.version == version)).then(|| format!("Kernel {version} is not installed"))
    });
    reg.already_done(ENABLE_KDUMP.id, |ctx, _| async move {
        let k = kdump_state(&ctx).await;
        (k.installed && k.enabled && k.reserved).then(|| "Crash dumps (kdump) are already on".to_owned())
    });

    reg.shell(OVERVIEW.id, |_, _| {
        vec![
            "update-bootloader --show".into(),
            "uname -r".into(),
            "update-bootloader --default-settings".into(),
            "cat /proc/cmdline".into(),
            "zypper search --installed-only --type package 'kernel-*'".into(),
            "df -h /boot/efi   # the EFI system partition".into(),
            "mokutil --sb-state".into(),
            "mokutil --list-new".into(),
            "tail -n 40 /var/log/zypp/history".into(),
            "zypper needs-rebooting".into(),
        ]
    });
    reg.shell(KERNELS.id, |_, _| vec!["uname -r".into(), "rpm -q --whatprovides 'multiversion(kernel)'".into()]);
    reg.shell(SET_DEFAULT.id, |a, d| vec![pbl_cmd(&["--default", &sq(a.str("entry"))], d)]);
    reg.shell(ADD_OPTION.id, |a, d| option_cmds("--add-option", a.str("option"), d));
    reg.shell(REMOVE_OPTION.id, |a, d| option_cmds("--del-option", a.str("option"), d));
    reg.shell(REMOVE_KERNEL.id, |a, d| {
        // The package that owns the kernel, e.g. kernel-default-6.12.0-160100.9.1.x86_64.
        let pkg = format!("\"$(rpm -qf /usr/lib/modules/{}/vmlinuz)\"", a.str("version"));
        if d.transactional {
            vec![format!("sudo transactional-update --continue pkg remove {pkg}"), "sudo reboot".into()]
        } else {
            vec![format!("sudo zypper remove {pkg}")]
        }
    });
    reg.shell(REPAIR.id, |_, d| {
        if d.transactional {
            vec!["sudo transactional-update --continue initrd grub.cfg".into(), "sudo reboot".into()]
        } else {
            vec![
                "sudo snapper create --description 'before boot repair'".into(),
                "sudo dracut --force --regenerate-all   # GRUB".into(),
                "sudo sdbootutil mkinitrd   # instead of dracut, with grub2-bls or systemd-boot".into(),
                "sudo update-bootloader --config".into(),
                "sudo reboot".into(),
            ]
        }
    });
    reg.shell(ENABLE_KDUMP.id, |_, d| {
        if d.transactional {
            vec!["sudo transactional-update --continue setup-kdump".into(), "sudo reboot".into()]
        } else {
            vec![
                "sudo zypper install kdump".into(),
                "sudo update-bootloader --add-option \"$(kdumptool commandline)\" --config".into(),
                "sudo systemctl enable kdump.service".into(),
                "sudo reboot".into(),
            ]
        }
    });
}

/// `update-bootloader <args>` as typed in a terminal, in a snapshot on
/// immutable systems.
fn pbl_cmd(args: &[&str], d: &yaist_core::Distro) -> String {
    let tu = if d.transactional { "transactional-update --continue run " } else { "" };
    format!("sudo {tu}update-bootloader {}", args.join(" "))
}

fn option_cmds(flag: &str, opt: &str, d: &yaist_core::Distro) -> Vec<String> {
    let mut cmds = Vec::new();
    if !d.transactional {
        cmds.push(format!("sudo snapper create --description {}", sq(&format!("before boot option {opt}"))));
    }
    cmds.push(pbl_cmd(&[flag, &sq(opt), "--config"], d));
    cmds.push("sudo reboot".into());
    cmds
}

/// What to add to a finished change: when it takes effect.
fn next_boot(ctx: &Context) -> &'static str {
    if ctx.distro.transactional {
        " in a new snapshot; reboot to use it"
    } else {
        "; takes effect at the next boot"
    }
}

/// Runs update-bootloader as root; on immutable systems inside a new
/// snapshot (built on the one that boots next, like other changes there).
async fn change(ctx: &Context, args: &[&str]) -> Result<String> {
    if ctx.distro.transactional {
        let mut targs = vec!["run", PBL];
        targs.extend_from_slice(args);
        zypper::transactional(ctx, &targs).await
    } else {
        let mut argv = vec![PBL];
        argv.extend_from_slice(args);
        ctx.run_privileged(&argv).await
    }
}

/// The configured boot loader (`update-bootloader --show`), "none" when
/// none is set up, empty when pbl is missing.
async fn loader(ctx: &Context) -> String {
    if !Path::new(PBL).exists() {
        return String::new();
    }
    ctx.read_ok(&[PBL, "--show"], &[0]).await.map(|s| s.trim().to_owned()).ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "none".into())
}

async fn require_loader(ctx: &Context) -> Result<String> {
    match loader(ctx).await.as_str() {
        "" => bail!("update-bootloader is not installed (package update-bootloader)"),
        "none" => bail!("no boot loader is configured (LOADER_TYPE in /etc/sysconfig/bootloader), so there is nothing to change"),
        l => Ok(l.to_owned()),
    }
}

fn is_grub(loader: &str) -> bool {
    loader == "grub2" || loader == "grub2-efi"
}

fn is_bls(loader: &str) -> bool {
    loader == "grub2-bls" || loader == "systemd-boot"
}

/// `update-bootloader --default-settings`: the default kernel and the
/// configured boot options.
#[derive(Default)]
struct Defaults {
    kernel: String,
    append: String,
}

async fn default_settings(ctx: &Context) -> Defaults {
    let out = ctx.read_ok(&[PBL, "--default-settings"], &[0]).await.unwrap_or_default();
    parse_defaults(&out)
}

fn parse_defaults(out: &str) -> Defaults {
    let mut d = Defaults::default();
    for line in out.lines() {
        if let Some(k) = line.strip_prefix("kernel=") {
            d.kernel = k.trim().to_owned();
        } else if let Some(a) = line.strip_prefix("append=") {
            d.append = shell_unquote(a.trim());
        }
    }
    d
}

/// Undoes pbl's `"…"` quoting (lib_shellquote escapes \ $ " and `).
fn shell_unquote(s: &str) -> String {
    let inner = s.strip_prefix('"').and_then(|s| s.strip_suffix('"')).unwrap_or(s);
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            out.extend(chars.next());
        } else {
            out.push(c);
        }
    }
    out
}

/// `update-bootloader --get-option`: the matching option (`key=value` or
/// `key`), empty when absent. `None` when pbl can't be asked.
async fn get_option(ctx: &Context, opt: &str) -> Option<String> {
    if loader(ctx).await.is_empty() {
        return None;
    }
    ctx.read_ok(&[PBL, "--get-option", opt], &[0]).await.ok().map(|s| s.trim().to_owned())
}

/// What pbl does to the boot options (lib_add_option/lib_del_option), for
/// showing the result on immutable systems, where the change lands in the
/// next snapshot and can't be read back yet.
fn apply_option(cmdline: &str, opt: &str, add: bool) -> String {
    let key = if add { opt.split('=').next().unwrap_or(opt) } else { opt };
    let matches = |item: &str| item.strip_prefix(key).is_some_and(|rest| rest.is_empty() || rest.starts_with('='));
    let mut out: Vec<&str> = Vec::new();
    let mut replaced = false;
    for item in cmdline.split_whitespace() {
        if matches(item) {
            if add && !replaced {
                out.push(opt);
                replaced = true;
            }
        } else {
            out.push(item);
        }
    }
    if add && !replaced {
        out.push(opt);
    }
    out.join(" ")
}

async fn set_option(ctx: &Context, opt: &str, add: bool) -> Result<Output> {
    require_loader(ctx).await?;
    let before = default_settings(ctx).await.append;
    // Immutable systems: the change itself is a new snapshot to roll back to.
    let snapshot = if ctx.distro.transactional { None } else { snapshot_first(ctx, &format!("before boot option {opt}")).await? };
    change(ctx, &[if add { "--add-option" } else { "--del-option" }, opt, "--config"]).await.map_err(|e| {
        // pbl edits the options before it rewrites the boot menu.
        anyhow!("{e:#}\nThe boot options may have changed without the boot menu being rewritten; check Kernel and boot → Boot overview")
    })?;
    let after = if ctx.distro.transactional { apply_option(&before, opt, add) } else { default_settings(ctx).await.append };
    let snap = match snapshot {
        Some(n) => format!(" (snapshot {n} taken first)"),
        None if ctx.distro.transactional => String::new(),
        None => " (no snapshot: snapper is not set up)".into(),
    };
    let show = |s: &str| if s.is_empty() { "(none)".to_owned() } else { s.to_owned() };
    Ok(Output::Done(format!(
        "{} {opt}{snap}. Boot options before: {}; after: {}{}",
        if add { "Added" } else { "Removed" },
        show(&before),
        show(&after),
        next_boot(ctx)
    )))
}

/// The kernel options the next boot gets (the default entry's append line).
pub(crate) async fn next_boot_options(ctx: &Context) -> String {
    default_settings(ctx).await.append
}

/// Sets kernel options for the next boot with update-bootloader, without a
/// snapshot of their own: the caller takes one for its whole change. Each
/// `key=value` replaces the key's value (security=apparmor becomes
/// security=selinux).
pub(crate) async fn set_options(ctx: &Context, opts: &[&str]) -> Result<()> {
    require_loader(ctx).await?;
    for opt in opts {
        change(ctx, &["--add-option", opt, "--config"]).await?;
    }
    Ok(())
}

/// Removes kernel options for the next boot, each a bare key with any
/// value (`lsm` takes out lsm=…), like [`set_options`] without a snapshot.
pub(crate) async fn del_options(ctx: &Context, keys: &[&str]) -> Result<()> {
    require_loader(ctx).await?;
    for key in keys {
        change(ctx, &["--del-option", key, "--config"]).await?;
    }
    Ok(())
}

/// Takes a snapper snapshot through yaist-helper (as snapshots.create
/// does) when snapper is set up for the root filesystem; its number.
pub(crate) async fn snapshot_first(ctx: &Context, description: &str) -> Result<Option<String>> {
    if !Path::new("/etc/snapper/configs/root").exists() {
        return Ok(None);
    }
    let out = helper::run(ctx, &["snapper-create", description])
        .await
        .map_err(|e| anyhow!("taking a snapshot first failed, nothing was changed: {e:#}"))?;
    Ok(out.lines().rev().find(|l| l.trim().parse::<u32>().is_ok()).map(|l| l.trim().to_owned()))
}

fn running_kernel() -> String {
    std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default().trim().to_owned()
}

fn proc_cmdline() -> String {
    std::fs::read_to_string("/proc/cmdline").unwrap_or_default().trim().to_owned()
}

#[derive(Clone, Debug)]
struct Kernel {
    /// `uname -r` form, the directory name in /usr/lib/modules.
    version: String,
    /// `name=version-release` of the package that owns it, for zypper.
    package: Option<String>,
}

/// Kernels with an image in /usr/lib/modules, newest first.
async fn installed_kernels(ctx: &Context) -> Vec<Kernel> {
    let Ok(dir) = std::fs::read_dir("/usr/lib/modules") else { return Vec::new() };
    let mut found = Vec::new();
    for entry in dir.filter_map(|e| e.ok()) {
        let version = entry.file_name().to_string_lossy().into_owned();
        let Some(image) = IMAGES.iter().map(|i| entry.path().join(i)).find(|p| p.is_file()) else { continue };
        let image = image.to_string_lossy().into_owned();
        let package = ctx
            .read_ok(&["/usr/bin/rpm", "--query", "--file", "--queryformat", "%{NAME}=%{VERSION}-%{RELEASE}\\n", &image], &[0])
            .await
            .ok()
            .and_then(|o| o.lines().next().map(str::to_owned))
            .filter(|p| p.starts_with("kernel-"));
        found.push(Kernel { version, package });
    }
    found.sort_by(|a, b| version_cmp(&b.version, &a.version));
    found
}

/// Compares versions piece by piece, numbers as numbers (6.12.10 > 6.12.9).
fn version_cmp(a: &str, b: &str) -> Ordering {
    fn pieces(s: &str) -> Vec<(bool, &str)> {
        let mut out = Vec::new();
        let mut start = 0;
        let bytes = s.as_bytes();
        for i in 1..=bytes.len() {
            if i == bytes.len() || bytes[i].is_ascii_digit() != bytes[start].is_ascii_digit() {
                out.push((bytes[start].is_ascii_digit(), &s[start..i]));
                start = i;
            }
        }
        out
    }
    for (x, y) in pieces(a).into_iter().zip(pieces(b)) {
        let o = match (x, y) {
            ((true, x), (true, y)) => x.parse::<u64>().unwrap_or(0).cmp(&y.parse::<u64>().unwrap_or(0)),
            ((_, x), (_, y)) => x.cmp(y),
        };
        if o != Ordering::Equal {
            return o;
        }
    }
    a.len().cmp(&b.len())
}

/// The kernel version in a kernel path: `/usr/lib/modules/<v>/vmlinuz`
/// or `/boot/vmlinuz-<v>`.
fn version_in_path(path: &str) -> Option<String> {
    if let Some(rest) = path.split("/lib/modules/").nth(1) {
        return rest.split('/').next().map(str::to_owned);
    }
    let file = path.rsplit('/').next()?;
    IMAGES.iter().find_map(|i| file.strip_prefix(i)?.strip_prefix('-')).map(str::to_owned)
}

/// A value from /etc/default/grub (shell syntax, quotes removed).
fn grub_setting(key: &str) -> String {
    let text = std::fs::read_to_string("/etc/default/grub").unwrap_or_default();
    text.lines()
        .filter_map(|l| l.trim().strip_prefix(key)?.strip_prefix('='))
        .next_back()
        .map(|v| v.trim().trim_matches('"').trim_matches('\'').to_owned())
        .unwrap_or_default()
}

/// The name grub2-mkconfig gives the system in its menu: GRUB_DISTRIBUTOR,
/// else GRUB_OS_ID from /etc/SUSE-brand (16.0 and newer), else os-release's
/// `NAME VERSION`.
fn grub_distributor() -> String {
    let set = grub_setting("GRUB_DISTRIBUTOR");
    if !set.is_empty() {
        return set;
    }
    let field = |text: &str, key: &str| {
        text.lines()
            .find_map(|l| l.trim().strip_prefix(key)?.trim_start().strip_prefix('='))
            .map(|v| v.trim().trim_matches('"').to_owned())
            .unwrap_or_default()
    };
    let brand = std::fs::read_to_string("/etc/SUSE-brand").unwrap_or_default();
    let os_id = field(&brand, "GRUB_OS_ID");
    let new_enough = validate::version_newer(&field(&brand, "VERSION"), "15.99");
    if !os_id.is_empty() && new_enough {
        return os_id;
    }
    let os = std::fs::read_to_string("/etc/os-release").or_else(|_| std::fs::read_to_string("/usr/lib/os-release")).unwrap_or_default();
    let (name, version) = (field(&os, "NAME"), field(&os, "VERSION"));
    if version.is_empty() {
        name
    } else {
        format!("{name} {version}")
    }
}

/// GRUB's menu path for a kernel, as grub2-set-default takes it (10_linux:
/// the entry inside "Advanced options", '>' doubled in titles).
fn grub_entry(distributor: &str, version: &str) -> String {
    let os = distributor.replace('>', ">>");
    format!("Advanced options for {os}>{os}, with Linux {version}")
}

/// `saved_entry` in /boot/grub2/grubenv, where grub2-set-default writes.
fn grub_saved_entry() -> Option<String> {
    let env = std::fs::read_to_string("/boot/grub2/grubenv").ok()?;
    env.lines().find_map(|l| l.strip_prefix("saved_entry=")).map(str::to_owned).filter(|s| !s.is_empty())
}

/// A BLS entry (/boot/efi/loader/entries/*.conf): its file name and the
/// kernel and options it boots.
struct BlsEntry {
    id: String,
    version: String,
    options: String,
}

fn bls_entries() -> Vec<BlsEntry> {
    let mut out = Vec::new();
    for dir in ["/boot/efi/loader/entries", "/efi/loader/entries", "/boot/loader/entries"] {
        let Ok(rd) = std::fs::read_dir(dir) else { continue };
        for e in rd.filter_map(|e| e.ok()) {
            let id = e.file_name().to_string_lossy().into_owned();
            if !id.ends_with(".conf") {
                continue;
            }
            let text = std::fs::read_to_string(e.path()).unwrap_or_default();
            let field =
                |k: &str| text.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix([' ', '\t'])).map(|v| v.trim().to_owned()).unwrap_or_default();
            // The `linux` path carries the kernel version (/<distro>/<version>/linux-<hash>).
            let version = Some(field("version"))
                .filter(|v| !v.is_empty())
                .or_else(|| field("linux").split('/').find(|p| p.starts_with(|c: char| c.is_ascii_digit())).map(str::to_owned))
                .unwrap_or_default();
            out.push(BlsEntry { id, version, options: field("options") });
        }
        if !out.is_empty() {
            break;
        }
    }
    out
}

/// The default BLS entry from the LoaderEntryDefault EFI variable (readable
/// by users): 4 attribute bytes, then UTF-16LE text.
fn bls_default_entry() -> Option<String> {
    let raw = std::fs::read(format!("/sys/firmware/efi/efivars/LoaderEntryDefault-{LOADER_EFIVARS}")).ok()?;
    let units: Vec<u16> = raw.get(4..)?.as_chunks::<2>().0.iter().map(|&c| u16::from_le_bytes(c)).take_while(|&u| u != 0).collect();
    Some(String::from_utf16_lossy(&units)).filter(|s| !s.is_empty())
}

/// The boot entry for a kernel: GRUB's menu path, or the BLS entry of the
/// running snapshot.
fn entry_for(loader: &str, version: &str, distributor: &str, entries: &[BlsEntry]) -> Option<String> {
    if is_grub(loader) {
        return Some(grub_entry(distributor, version));
    }
    if is_bls(loader) {
        let subvol = proc_cmdline().split_whitespace().find_map(|o| o.strip_prefix("rootflags=subvol=").map(str::to_owned));
        let mine: Vec<&BlsEntry> = entries.iter().filter(|e| e.version == version).collect();
        let pick = mine.iter().find(|e| subvol.as_ref().is_some_and(|s| e.options.contains(s.as_str()))).or(mine.first());
        return pick.map(|e| e.id.clone());
    }
    None
}

/// The entry the boot menu starts by default, where it can be read.
fn default_entry(loader: &str) -> Option<String> {
    if is_grub(loader) {
        grub_saved_entry()
    } else if is_bls(loader) {
        bls_default_entry()
    } else {
        None
    }
}

/// The kernel that boots by default.
fn default_kernel(loader: &str, defaults: &Defaults, entries: &[BlsEntry]) -> Option<String> {
    match default_entry(loader) {
        Some(e) if is_grub(loader) && e.contains("with Linux ") => {
            e.rsplit("with Linux ").next().map(|v| v.split([' ', '(']).next().unwrap_or(v).to_owned())
        }
        Some(e) if is_bls(loader) => entries.iter().find(|b| b.id == e).map(|b| b.version.clone()),
        _ => version_in_path(&defaults.kernel),
    }
}

/// The kernels zypper keeps installed (`multiversion.kernels`): zypp.conf
/// in /etc, else /usr/etc, then the drop-ins; the last value wins.
fn multiversion_kernels() -> String {
    let base = ["/etc/zypp/zypp.conf", "/usr/etc/zypp/zypp.conf"].into_iter().find(|p| Path::new(p).exists());
    let mut files: Vec<std::path::PathBuf> = base.into_iter().map(Into::into).collect();
    let mut dropins: std::collections::BTreeMap<String, std::path::PathBuf> = Default::default();
    for dir in ["/usr/etc/zypp/zypp.conf.d", "/etc/zypp/zypp.conf.d"] {
        for e in std::fs::read_dir(dir).into_iter().flatten().filter_map(|e| e.ok()) {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.ends_with(".conf") {
                dropins.insert(name, e.path());
            }
        }
    }
    files.extend(dropins.into_values());
    let mut value = String::new();
    for f in files {
        for line in std::fs::read_to_string(f).unwrap_or_default().lines() {
            if let Some(v) = line.trim().strip_prefix("multiversion.kernels").and_then(|r| r.trim_start().strip_prefix('=')) {
                value = v.trim().to_owned();
            }
        }
    }
    if value.is_empty() {
        "not set (zypper keeps only the newest kernel)".into()
    } else {
        value
    }
}

struct Kdump {
    installed: bool,
    enabled: bool,
    /// crashkernel= on the running command line.
    reserved: bool,
    /// A crash kernel is loaded and ready.
    loaded: bool,
}

async fn kdump_state(ctx: &Context) -> Kdump {
    let installed = ctx.exit_code(&["/usr/bin/rpm", "--query", "--quiet", "kdump"]).await.ok() == Some(0);
    let enabled = installed && ctx.exit_code(&["/usr/bin/systemctl", "is-enabled", "--quiet", "kdump.service"]).await.ok() == Some(0);
    let reserved = proc_cmdline().split_whitespace().any(|o| o.starts_with("crashkernel="));
    let loaded = std::fs::read_to_string("/sys/kernel/kexec_crash_loaded").is_ok_and(|s| s.trim() == "1");
    Kdump { installed, enabled, reserved, loaded }
}

/// For Troubleshoot: whether crash dumps are set up (installed, enabled,
/// memory reserved; boot.enable_kdump has nothing left to do), and the
/// state in words.
pub(crate) async fn kdump(ctx: &Context) -> (bool, String) {
    let k = kdump_state(ctx).await;
    (k.installed && k.enabled && k.reserved, kdump_summary(&k))
}

fn kdump_summary(k: &Kdump) -> String {
    match (k.installed, k.enabled, k.reserved, k.loaded) {
        (_, _, _, true) => "on: a crash leaves a dump in /var/crash".into(),
        (false, ..) => "off (kdump is not installed)".into(),
        (true, true, false, _) => "enabled, waiting for a reboot to reserve its memory".into(),
        (true, true, true, false) => "enabled, but not loaded (see journalctl -u kdump)".into(),
        (true, false, _, _) => "off (kdump.service is not enabled)".into(),
    }
}

/// The boot loader in plain words.
fn loader_words(loader: &str) -> String {
    match loader {
        "" => "unknown (update-bootloader is not installed)".into(),
        "none" => "none configured".into(),
        "grub2" => "GRUB, for legacy BIOS boot (grub2)".into(),
        "grub2-efi" => "GRUB, for UEFI (grub2-efi)".into(),
        "grub2-bls" => "GRUB with boot loader entries (grub2-bls): kernels and initrds are kept on the EFI system partition".into(),
        "systemd-boot" => "systemd-boot: kernels and initrds are kept on the EFI system partition".into(),
        l => l.into(),
    }
}

fn efi_booted() -> bool {
    Path::new("/sys/firmware/efi").exists()
}

/// The value byte of a one-byte EFI variable (after 4 attribute bytes).
/// efivarfs lets users read them.
fn efivar_byte(name: &str, guid: &str) -> Option<u8> {
    std::fs::read(format!("{EFIVARS}/{name}-{guid}")).ok()?.get(4).copied()
}

fn efivar_exists(name: &str, guid: &str) -> bool {
    Path::new(&format!("{EFIVARS}/{name}-{guid}")).exists()
}

/// Secure Boot in plain words, from the SecureBoot and SetupMode variables
/// and shim's MokSBStateRT (1: shim's own checks are turned off).
fn secure_boot_words(efi: bool, secure_boot: Option<u8>, setup_mode: Option<u8>, shim_validation_off: bool) -> String {
    if !efi {
        return "not available (legacy BIOS boot)".into();
    }
    match (secure_boot, setup_mode) {
        (Some(1), _) if shim_validation_off => {
            "on in the firmware, but shim does not check signatures (turned off with mokutil --disable-validation)".into()
        }
        (Some(1), _) => "on: only signed boot loaders, kernels and drivers load. Drivers built on this computer (NVIDIA's, VirtualBox's) need their key enrolled (MOK)".into(),
        (_, Some(1)) => "off: the firmware is in setup mode (no platform key)".into(),
        (Some(0), _) => "off".into(),
        _ => "unknown (the EFI variables can't be read)".into(),
    }
}

/// The EFI system partition: where it is mounted, its size and free space
/// in bytes.
#[derive(Debug, PartialEq)]
struct Esp {
    mount: String,
    size: u64,
    avail: u64,
}

/// `df -B1 --output=target,fstype,size,avail <path>`: the partition when
/// `path` is its own FAT mount point.
fn parse_esp_df(out: &str, path: &str) -> Option<Esp> {
    let row: Vec<&str> = out.lines().nth(1)?.split_whitespace().collect();
    let &[mount, fstype, size, avail] = row.as_slice() else { return None };
    (mount == path && matches!(fstype, "vfat" | "msdos" | "fat")).then(|| Esp {
        mount: mount.to_owned(),
        size: size.parse().unwrap_or(0),
        avail: avail.parse().unwrap_or(0),
    })
}

/// Finds the mounted EFI system partition (df triggers an automount).
async fn find_esp(ctx: &Context) -> Option<Esp> {
    for path in ["/boot/efi", "/efi", "/boot"] {
        if !Path::new(path).is_dir() {
            continue;
        }
        let out = ctx.read_ok(&["/usr/bin/df", "-B1", "--output=target,fstype,size,avail", path], &[0]).await.unwrap_or_default();
        if let Some(esp) = parse_esp_df(&out, path) {
            return Some(esp);
        }
    }
    None
}

fn esp_low(esp: &Esp, bls: bool) -> bool {
    esp.avail < if bls { ESP_LOW_BLS } else { ESP_LOW }
}

fn human(bytes: u64) -> String {
    if bytes >= 1024 * MIB {
        format!("{:.1} GiB", bytes as f64 / (1024 * MIB) as f64)
    } else {
        format!("{} MiB", bytes / MIB)
    }
}

/// The last software change in /var/log/zypp/history: when, the command,
/// and what failed in it.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct LastChange {
    pub when: String,
    pub command: String,
    pub failures: Vec<String>,
}

fn parse_history(text: &str) -> Option<LastChange> {
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.iter().rposition(|l| l.split('|').nth(1) == Some("command"))?;
    let fields: Vec<&str> = lines[start].split('|').collect();
    let words: Vec<String> = fields
        .get(3)
        .unwrap_or(&"")
        .split("' '")
        .map(|w| w.trim().trim_matches('\'').to_owned())
        .filter(|w| !w.is_empty() && !w.starts_with('-'))
        .collect();
    let mut command = words.join(" ");
    if let Some(first) = words.first() {
        // '/usr/bin/zypper' → zypper
        command = command.replacen(first.as_str(), first.rsplit('/').next().unwrap_or(first), 1);
    }
    let failed = ["install failed", "remove failed", "erase failed", "scriptlet failed", "script failed"];
    let failures = lines[start + 1..]
        .iter()
        .filter_map(|l| l.strip_prefix('#'))
        .filter(|l| failed.iter().any(|f| l.contains(f)))
        .map(|l| l.trim().to_owned())
        .take(5)
        .collect();
    Some(LastChange { when: fields[0].chars().take(16).collect(), command, failures })
}

/// The end of a file (whole lines), for logs that can be large.
fn read_tail(path: &str, max: u64) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    let start = len.saturating_sub(max);
    f.seek(SeekFrom::Start(start)).ok()?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf).ok()?;
    let text = String::from_utf8_lossy(&buf).into_owned();
    Some(if start > 0 { text.split_once('\n').map(|(_, rest)| rest.to_owned()).unwrap_or_default() } else { text })
}

/// Packages installed in more than one version, which an interrupted
/// update leaves behind (rpm installs the new one before it removes the
/// old). Kernels and gpg-pubkey are meant to be there more than once.
fn duplicate_packages(names: &str, multiversion: &str) -> Vec<String> {
    let keep: Vec<&str> = multiversion.lines().map(str::trim).collect();
    let mut seen = std::collections::BTreeMap::<&str, u32>::new();
    for n in names.lines().map(str::trim).filter(|n| !n.is_empty() && *n != "gpg-pubkey" && !keep.contains(n)) {
        *seen.entry(n).or_default() += 1;
    }
    seen.into_iter().filter(|(_, c)| *c > 1).map(|(n, _)| n.to_owned()).collect()
}

/// When this boot started, in seconds since 1970 (`btime` in /proc/stat).
fn boot_time() -> Option<u64> {
    std::fs::read_to_string("/proc/stat").ok()?.lines().find_map(|l| l.strip_prefix("btime ")?.trim().parse().ok())
}

/// When a kernel was installed: its modules directory's time.
fn installed_at(version: &str) -> Option<u64> {
    let t = std::fs::metadata(format!("/usr/lib/modules/{version}")).ok()?.modified().ok()?;
    t.duration_since(std::time::UNIX_EPOCH).ok().map(|d| d.as_secs())
}

/// Kernels that can go to free space: not the running one, not the
/// default and not the newest.
fn old_kernels(kernels: &[Kernel], running: &str, default: Option<&str>) -> Vec<String> {
    kernels.iter().skip(1).filter(|k| k.version != running && Some(k.version.as_str()) != default).map(|k| k.version.clone()).collect()
}

/// The kernels `zypper purge-kernels` would remove, by `multiversion.kernels`
/// (`spec`): per kernel package (default, longterm, …), newest first, it
/// keeps `latest`, `latest-N`, `oldest`, `oldest+N`, `running` and versions
/// named outright. The running kernel always stays, as do kernels no
/// package owns. None when the spec has a word YAiST doesn't know.
fn purge_plan(kernels: &[Kernel], running: &str, spec: &str) -> Option<Vec<String>> {
    let tokens: Vec<&str> = spec.split(',').map(str::trim).filter(|t| !t.is_empty()).collect();
    if tokens.is_empty() || spec.starts_with("not set") {
        // Unset, zypper keeps only the newest of each.
        return purge_plan(kernels, running, "latest,running");
    }
    let name = |k: &Kernel| k.package.as_deref().and_then(|p| p.split_once('=')).map(|(n, _)| n.to_owned());
    let mut names: Vec<String> = kernels.iter().filter_map(name).collect();
    names.sort();
    names.dedup();
    let mut gone = Vec::new();
    for n in names {
        let group: Vec<&Kernel> = kernels.iter().filter(|k| name(k).as_deref() == Some(n.as_str())).collect();
        let last = group.len() - 1;
        let mut keep = vec![false; group.len()];
        for t in &tokens {
            let index = match *t {
                "running" => continue,
                "latest" => Some(0),
                "oldest" => Some(last),
                t if t.starts_with("latest-") => t["latest-".len()..].parse::<usize>().ok().filter(|&n| n <= last),
                t if t.starts_with("oldest+") => t["oldest+".len()..].parse::<usize>().ok().and_then(|n| last.checked_sub(n)),
                // A version named outright, in uname or package form.
                t if t.starts_with(|c: char| c.is_ascii_digit()) => {
                    for (i, k) in group.iter().enumerate() {
                        let pkg = k.package.as_deref().and_then(|p| p.split_once('=')).map_or("", |(_, v)| v);
                        if k.version.starts_with(t) || pkg.starts_with(t) {
                            keep[i] = true;
                        }
                    }
                    continue;
                }
                _ => return None,
            };
            if let Some(i) = index {
                keep[i] = true;
            }
        }
        for (i, k) in group.iter().enumerate() {
            if !keep[i] && k.version != running {
                gone.push(k.version.clone());
            }
        }
    }
    Some(gone)
}

/// The release a Leap kernel was built for, from its version
/// (6.12.0-160000.5-default: Leap 16.0); None for other kernels.
fn leap_release(version: &str) -> Option<(u32, u32)> {
    let release: u32 = version.split('-').nth(1)?.split('.').next()?.parse().ok()?;
    (release >= 150_000).then_some((release / 10_000, (release % 10_000) / 100))
}

/// "from Leap 16.0" for a kernel of an older Leap release than `distro`'s.
fn older_release(version: &str, distro: &yaist_core::Distro) -> Option<String> {
    if distro.rolling || distro.id != "opensuse-leap" {
        return None;
    }
    let (major, minor) = leap_release(version)?;
    let (want_major, want_minor) = distro.version.split_once('.').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))?;
    ((major, minor) < (want_major, want_minor)).then(|| format!("from Leap {major}.{minor}"))
}

/// Removes the kernels zypper doesn't keep.
async fn purge(ctx: &Context) -> Result<Output> {
    let kernels = installed_kernels(ctx).await;
    let spec = multiversion_kernels();
    let gone = purge_plan(&kernels, &running_kernel(), &spec).unwrap_or_default();
    if ctx.distro.transactional {
        zypper::transactional(ctx, &["run", "/usr/bin/zypper", "--non-interactive", "purge-kernels"]).await?;
    } else {
        zypper::change(ctx, &["purge-kernels"]).await?;
    }
    let left: Vec<String> = if ctx.distro.transactional {
        kernels.iter().map(|k| k.version.clone()).filter(|v| !gone.contains(v)).collect()
    } else {
        installed_kernels(ctx).await.into_iter().map(|k| k.version).collect()
    };
    let removed = if gone.is_empty() { "zypper found nothing to remove".to_owned() } else { format!("removed {}", gone.join(", ")) };
    let when = if ctx.distro.transactional { " (in a new snapshot: reboot to use it)" } else { "" };
    Ok(Output::Done(format!("Old kernels: {removed}{when}. Kept: {} ({spec})", left.join(", "))))
}

fn remove_kernels_hint(old: &[String]) -> String {
    if old.is_empty() {
        "no kernel can go: only the running, the default and the newest are installed".into()
    } else {
        format!(
            "remove kernels you don't need with Kernel and boot → Remove kernel ({})",
            old.iter().map(|v| format!("/boot remove-kernel {v}")).collect::<Vec<_>>().join(", ")
        )
    }
}

/// What the boot overview says about the things that stop a system from
/// booting after an update, with the next steps.
pub(crate) struct Health {
    /// Plain-words facts, for the overview and Troubleshoot's report.
    pub facts: Vec<(String, String)>,
    /// What is wrong, one short sentence each.
    pub problems: Vec<String>,
    /// What to do about it, in order.
    pub steps: Vec<String>,
    pub last_change: Option<LastChange>,
}

/// The boot health check. `history` is the end of the zypper history when
/// the caller read it already (as root); otherwise it is read as the user.
pub(crate) async fn health(ctx: &Context, history: Option<&str>) -> Health {
    let loader = loader(ctx).await;
    let defaults = default_settings(ctx).await;
    let entries = bls_entries();
    let kernels = installed_kernels(ctx).await;
    health_of(ctx, &loader, &defaults, &entries, &kernels, history).await
}

async fn health_of(ctx: &Context, loader: &str, defaults: &Defaults, entries: &[BlsEntry], kernels: &[Kernel], history: Option<&str>) -> Health {
    let mut facts = Vec::new();
    let mut problems = Vec::new();
    let mut steps = Vec::new();
    let efi = efi_booted();
    let bls = is_bls(loader);
    let running = running_kernel();
    let default = default_kernel(loader, defaults, entries);
    let old = old_kernels(kernels, &running, default.as_deref());
    // Kernels zypper wouldn't keep, e.g. left from before an upgrade: the
    // boot-time purge (purge-kernels.service) removes them unless the root
    // is read-only (immutable) or it didn't run.
    let spec = multiversion_kernels();
    if let Some(gone) = purge_plan(kernels, &running, &spec).filter(|g| !g.is_empty()) {
        let older = gone.iter().filter(|v| older_release(v, &ctx.distro).is_some()).count();
        let what = if older > 0 {
            format!("{} old kernels, {older} of them from an earlier release", gone.len())
        } else {
            format!("{} old kernels", gone.len())
        };
        facts.push(("Old kernels".to_owned(), format!("{what}: {}", gone.join(", "))));
        if Path::new("/boot/do_purge_kernels").exists() && !ctx.distro.transactional {
            steps.push(format!(
                "{what} go at the next boot by themselves (purge-kernels.service); Kernel and boot → Remove old kernels removes them now."
            ));
        } else {
            steps.push(format!("{what} are still installed: Kernel and boot → Remove old kernels removes them ({spec})."));
        }
    }

    let mut mode = if efi { "UEFI".to_owned() } else { "legacy BIOS".to_owned() };
    if efi && loader == "grub2" {
        mode.push_str(
            ", but the boot loader is set up for legacy BIOS (grub2): another system installed for UEFI (Windows) won't show in the boot menu",
        );
    }
    facts.push(("Boot mode".to_owned(), mode));

    // The EFI system partition.
    let esp = if efi { find_esp(ctx).await } else { None };
    let esp_line = match &esp {
        Some(e) => {
            let mut s = format!("{}: {}, {} free", e.mount, human(e.size), human(e.avail));
            if esp_low(e, bls) {
                s.push_str(if bls {
                    ". Nearly full: the next kernel update can fail to put its kernel and initrd here"
                } else {
                    ". Nearly full: updating the boot loader can fail"
                });
                problems.push(format!("the EFI system partition has only {} free", human(e.avail)));
                let mut step = format!("Free space on the EFI system partition: {}", remove_kernels_hint(&old));
                if bls {
                    step.push_str("; deleting old snapshots you don't need (Snapshots) also removes their boot entries' kernels");
                }
                steps.push(step + ".");
            }
            s
        }
        None if efi => "not found at /boot/efi or /efi".into(),
        None => "none (legacy BIOS boot)".into(),
    };
    facts.push(("EFI system partition".to_owned(), esp_line));

    // Secure Boot and keys waiting for the MOK manager.
    let secure = secure_boot_words(
        efi,
        efivar_byte("SecureBoot", EFI_GLOBAL),
        efivar_byte("SetupMode", EFI_GLOBAL),
        efivar_byte("MokSBStateRT", SHIM_EFIVARS) == Some(1),
    );
    facts.push(("Secure Boot".to_owned(), secure));
    if efi && (efivar_exists("MokNew", SHIM_EFIVARS) || efivar_exists("MokDel", SHIM_EFIVARS)) {
        facts.push((
            "Key enrolment (MOK)".to_owned(),
            "a key change is waiting: at the next boot a blue MOK manager screen appears before the boot menu. Choose Enroll MOK (or Delete MOK), Continue, Yes, and type the password given when the key was imported. If you skip it, drivers signed with the key don't load".into(),
        ));
        steps.push(
            "Reboot and confirm the waiting key in the blue MOK manager screen (Enroll MOK, then the password set when it was imported).".into(),
        );
    }

    // Did the last update finish?
    let read;
    let history = match history {
        Some(h) => Some(h),
        None => {
            read = read_tail(ZYPP_HISTORY, 256 * 1024);
            read.as_deref()
        }
    };
    let last = history.and_then(parse_history);
    let mut update_problems = Vec::new();
    let missing: Vec<&str> = kernels
        .iter()
        .map(|k| k.version.as_str())
        .filter(|v| {
            if is_grub(loader) {
                !Path::new(&format!("/boot/initrd-{v}")).exists()
            } else {
                // The ESP is readable by root only on most systems: only
                // judge when its entries could be read.
                bls && !entries.is_empty() && !entries.iter().any(|e| e.version == *v)
            }
        })
        .collect();
    if !missing.is_empty() {
        let what = if bls { "boot entry" } else { "initrd" };
        update_problems.push(format!("kernel {} has no {what}, so it can't start", missing.join(", ")));
    }
    if let Some(l) = &last {
        if !l.failures.is_empty() {
            update_problems.push(format!("{} package steps failed in it ({})", l.failures.len(), l.failures.join("; ")));
        }
    }
    let names = ctx.read_ok(&["/usr/bin/rpm", "--query", "--all", "--queryformat", "%{NAME}\\n"], &[0]).await.unwrap_or_default();
    let multi = ctx
        .read_ok(&["/usr/bin/rpm", "--query", "--whatprovides", "multiversion(kernel)", "--queryformat", "%{NAME}\\n"], &[0])
        .await
        .unwrap_or_default();
    let dupes = duplicate_packages(&names, &multi);
    if !dupes.is_empty() {
        update_problems.push(format!(
            "{} packages are installed twice, as an interrupted update leaves them ({})",
            dupes.len(),
            dupes.iter().take(8).cloned().collect::<Vec<_>>().join(", ")
        ));
    }
    let mut notes = Vec::new();
    if let Some(newest) = kernels.first().filter(|k| !running.is_empty() && k.version != running) {
        let before_boot = matches!((installed_at(&newest.version), boot_time()), (Some(i), Some(b)) if i < b);
        if !before_boot {
            notes.push(format!("kernel {} is installed and starts after a reboot", newest.version));
        } else if default.as_deref() != Some(running.as_str()) {
            update_problems.push(format!(
                "kernel {} was installed before this boot, but the older {running} is running: the new one may have failed to start",
                newest.version
            ));
        }
    } else if zypper::reboot_needed(ctx).await {
        notes.push("core libraries or services were updated: reboot to use them".into());
    }
    let mut update_line = match &last {
        Some(l) => format!("{}, {}: ", l.when, if l.command.is_empty() { "unknown command" } else { l.command.as_str() }),
        // /var/log/zypp is readable by root only on many systems.
        None if history.is_none() => "(the update log is readable by administrators only; Troubleshoot → Broken after an update reads it) ".into(),
        None => String::new(),
    };
    if update_problems.is_empty() {
        update_line.push_str("no sign of an unfinished update");
    } else {
        update_line.push_str(&format!("did not finish cleanly: {}", update_problems.join("; ")));
    }
    for n in &notes {
        update_line.push_str(&format!("; {n}"));
    }
    facts.push(("Last update".to_owned(), update_line));
    if !update_problems.is_empty() {
        if !dupes.is_empty() || last.as_ref().is_some_and(|l| !l.failures.is_empty()) {
            steps.push("Run the update again (Packages → Update system): zypper finishes what was left.".into());
        }
        steps.push(
            "Rebuild the initrds and the boot menu with Kernel and boot → Repair boot files (/boot repair). If the system doesn't start, pick the snapshot from before the update in the boot menu (Start bootloader from a read-only snapshot), then Snapshots → Roll back."
                .into(),
        );
    } else if !notes.is_empty() {
        steps.push("Reboot to start the updated system. If it doesn't start, choose the previous kernel in the boot menu (Advanced options), then Kernel and boot → Repair boot files.".into());
    }
    problems.extend(update_problems);
    Health { facts, problems, steps, last_change: last }
}

async fn overview(ctx: &Context) -> Result<Output> {
    let loader = loader(ctx).await;
    let defaults = default_settings(ctx).await;
    let entries = bls_entries();
    let kernels = installed_kernels(ctx).await;
    let mut loader_line = loader_words(&loader);
    if ctx.distro.transactional {
        loader_line.push_str("; immutable system: changes go into a new snapshot");
    }
    let health = health_of(ctx, &loader, &defaults, &entries, &kernels, None).await;
    let default = default_entry(&loader).or_else(|| default_kernel(&loader, &defaults, &entries)).unwrap_or_else(|| "unknown".into());
    let list = kernels.iter().map(|k| k.version.as_str()).collect::<Vec<_>>().join(", ");
    let show = |s: String| if s.is_empty() { "(none)".to_owned() } else { s };
    let mut facts = vec![("Boot loader".to_owned(), loader_line)];
    facts.extend(health.facts);
    facts.extend([
        ("Running kernel".into(), running_kernel()),
        ("Default boot entry".into(), default),
        ("Installed kernels".into(), format!("{}: {list}", kernels.len())),
        ("Kernels zypper keeps".into(), multiversion_kernels()),
        ("Boot options (next boot)".into(), show(defaults.append)),
        ("Running command line".into(), proc_cmdline()),
        ("Crash dumps (kdump)".into(), kdump_summary(&kdump_state(ctx).await)),
    ]);
    let next = if health.steps.is_empty() { "nothing to fix: the boot setup looks fine".to_owned() } else { health.steps.join(" ") };
    facts.push(("Next step".into(), next));
    Ok(Output::Facts(facts))
}

/// Rebuilds the initrds and rewrites the boot menu: in a new snapshot on
/// immutable systems, else after a snapper snapshot through yaist-helper.
async fn repair(ctx: &Context) -> Result<Output> {
    let loader = require_loader(ctx).await?;
    let kernels = installed_kernels(ctx).await;
    if kernels.is_empty() {
        bail!("no kernel was found in /usr/lib/modules, so there is nothing to rebuild; reinstall one with Packages (kernel-default)");
    }
    if is_bls(&loader) {
        if let Some(esp) = find_esp(ctx).await.filter(|e| e.avail < ESP_REPAIR_MIN) {
            let default = default_kernel(&loader, &default_settings(ctx).await, &bls_entries());
            let old = old_kernels(&kernels, &running_kernel(), default.as_deref());
            bail!(
                "the EFI system partition ({}) has only {} free, too little to rebuild the initrds there. First {}, then repair again",
                esp.mount,
                human(esp.avail),
                remove_kernels_hint(&old)
            );
        }
    }
    let list = kernels.iter().map(|k| k.version.as_str()).collect::<Vec<_>>().join(", ");
    if ctx.distro.transactional {
        // transactional-update picks sdbootutil or dracut itself; grub.cfg
        // is skipped on BLS systems, where there is none.
        zypper::transactional(ctx, &["initrd", "grub.cfg"]).await?;
        return Ok(Output::Done(format!("Rebuilt the initrds ({list}) and the boot menu{}", next_boot(ctx))));
    }
    let snapshot = snapshot_first(ctx, "before boot repair").await?;
    helper::run(ctx, &["boot-repair"]).await.map_err(|e| {
        let back = match &snapshot {
            Some(n) => format!("; if the next boot fails, pick snapshot {n} in the boot menu and roll back to it"),
            None => String::new(),
        };
        anyhow!("{e:#}\nThe initrds may be partly rebuilt{back}")
    })?;
    let snap = match snapshot {
        Some(n) => format!(" (snapshot {n} taken first)"),
        None => " (no snapshot: snapper is not set up)".into(),
    };
    Ok(Output::Done(format!("Rebuilt the initrds ({list}) and the boot menu{snap}{}", next_boot(ctx))))
}

async fn kernels_table(ctx: &Context) -> Result<Output> {
    let loader = loader(ctx).await;
    let defaults = default_settings(ctx).await;
    let entries = bls_entries();
    let distributor = if is_grub(&loader) { grub_distributor() } else { String::new() };
    let running = running_kernel();
    let default = default_kernel(&loader, &defaults, &entries);
    let kernels = installed_kernels(ctx).await;
    let gone = purge_plan(&kernels, &running, &multiversion_kernels()).unwrap_or_default();
    let mut t =
        Table::new(&[("version", "Kernel"), ("state", "State"), ("package", "Package"), ("entry", "Boot entry")]).essential(&["version", "state"]);
    for k in kernels {
        let mut state: Vec<String> = Vec::new();
        if k.version == running {
            state.push("running".into());
        }
        if default.as_deref() == Some(k.version.as_str()) {
            state.push("default".into());
        }
        // What Remove old kernels would take, and why it's old.
        if gone.contains(&k.version) {
            state.push(older_release(&k.version, &ctx.distro).map_or_else(|| "old".to_owned(), |r| format!("old, {r}")));
        }
        let entry = entry_for(&loader, &k.version, &distributor, &entries).unwrap_or_default();
        t.push(vec![k.version, state.join(", "), k.package.unwrap_or_default(), entry]);
    }
    Ok(Output::Table(t))
}

/// The package to remove for `version`, refusing the running and the last
/// kernel.
async fn removable(ctx: &Context, version: &str) -> Result<String> {
    if version == running_kernel() {
        bail!("{version} is the running kernel; boot another one first");
    }
    let kernels = installed_kernels(ctx).await;
    let k = kernels.iter().find(|k| k.version == version).ok_or_else(|| anyhow!("kernel {version} is not installed"))?;
    if kernels.len() < 2 {
        bail!("{version} is the only kernel installed");
    }
    k.package.clone().ok_or_else(|| anyhow!("no kernel package owns {version}; YAiST only removes kernels installed as packages"))
}

/// The crashkernel= options kdump asks for (`kdumptool commandline`, which
/// calibrates the size for this machine), checked like any other option.
async fn kdump_crashkernel(ctx: &Context) -> Result<String> {
    let out = ctx.read_ok(&[KDUMPTOOL, "commandline"], &[0]).await?;
    let opts: Vec<&str> = out.split_whitespace().filter(|o| o.starts_with("crashkernel=")).collect();
    if opts.is_empty() {
        bail!("kdumptool did not suggest a crashkernel= size");
    }
    for o in &opts {
        validate::boot_option(o).map_err(|e| anyhow!("kdumptool suggested '{o}': {e}"))?;
    }
    Ok(opts.join(" "))
}

async fn enable_kdump(ctx: &Context) -> Result<Output> {
    if ctx.distro.transactional {
        // transactional-update installs kdump, enables it and sets
        // crashkernel= (kdumptool commandline -u, i.e. update-bootloader)
        // inside the new snapshot.
        zypper::transactional(ctx, &["setup-kdump"]).await?;
        return Ok(Output::Done("Crash dumps (kdump) set up in a new snapshot; reboot to use them".into()));
    }
    require_loader(ctx).await?;
    let mut steps = Vec::new();
    if !kdump_state(ctx).await.installed {
        crate::packages::install_rpms(ctx, &["kdump"]).await?;
        steps.push("installed kdump".to_owned());
    }
    let crash = kdump_crashkernel(ctx).await?;
    ctx.run_privileged(&[PBL, "--add-option", &crash, "--config"]).await?;
    steps.push(format!("reserved memory with {crash}"));
    systemd::enable(ctx, "kdump.service", false).await?;
    steps.push("enabled kdump.service".into());
    Ok(Output::Done(format!("Crash dumps: {}. Reboot to turn them on", steps.join(", "))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_default_settings() {
        let d = parse_defaults("kernel=/usr/lib/modules/6.12.0-160100.9-default/vmlinuz\ninitrd=/boot/initrd-6.12.0-160100.9-default\nappend=\"splash=silent quiet mitigations=auto \\\"x\\\"\"");
        assert_eq!(d.kernel, "/usr/lib/modules/6.12.0-160100.9-default/vmlinuz");
        assert_eq!(d.append, "splash=silent quiet mitigations=auto \"x\"");
        assert_eq!(version_in_path(&d.kernel).as_deref(), Some("6.12.0-160100.9-default"));
        assert_eq!(version_in_path("/boot/vmlinuz-6.4.0-150600.23-default").as_deref(), Some("6.4.0-150600.23-default"));
    }

    #[test]
    fn options_change_like_pbl() {
        assert_eq!(apply_option("splash=silent quiet", "nomodeset", true), "splash=silent quiet nomodeset");
        assert_eq!(apply_option("splash=silent quiet", "splash=verbose", true), "splash=verbose quiet");
        assert_eq!(apply_option("crashkernel=1M,low quiet crashkernel=2M,high", "crashkernel=3M", true), "crashkernel=3M quiet");
        assert_eq!(apply_option("splash=silent quiet", "splash", false), "quiet");
        assert_eq!(apply_option("quietly quiet", "quiet", false), "quietly");
        assert_eq!(apply_option("", "quiet", true), "quiet");
    }

    #[test]
    fn grub_entries() {
        assert_eq!(
            grub_entry("openSUSE Leap 16.1", "6.12.0-160100.9-default"),
            "Advanced options for openSUSE Leap 16.1>openSUSE Leap 16.1, with Linux 6.12.0-160100.9-default"
        );
        assert_eq!(grub_entry("a>b", "1"), "Advanced options for a>>b>a>>b, with Linux 1");
        assert!(validate::boot_entry(&grub_entry("openSUSE Leap 16.1", "6.12.0-160100.9-default")).is_ok());
    }

    #[test]
    fn finds_the_esp_in_df() {
        // df -B1 --output=target,fstype,size,avail /boot/efi on a grub2-bls laptop.
        let out = "Mounted on Type     1B-blocks     Avail\n/boot/efi  vfat     535805952  41943040\n";
        let esp = parse_esp_df(out, "/boot/efi").unwrap();
        assert_eq!(esp, Esp { mount: "/boot/efi".into(), size: 535805952, avail: 41943040 });
        assert!(esp_low(&esp, true), "40 MiB is too little for a kernel and its initrd");
        assert!(!esp_low(&esp, false), "plenty for GRUB alone");
        assert_eq!(human(esp.size), "510 MiB");
        assert_eq!(human(esp.avail), "40 MiB");
        assert_eq!(human(2 * 1024 * MIB), "2.0 GiB");
        // /boot on the btrfs root, or /boot/efi not a mount point of its own.
        assert_eq!(parse_esp_df("Mounted on Type 1B-blocks Avail\n/ btrfs 1000 500\n", "/boot"), None);
        assert_eq!(parse_esp_df("Mounted on Type 1B-blocks Avail\n/ btrfs 1000 500\n", "/boot/efi"), None);
        assert_eq!(parse_esp_df("", "/boot/efi"), None);
    }

    #[test]
    fn secure_boot_in_plain_words() {
        assert!(secure_boot_words(false, None, None, false).starts_with("not available"));
        assert!(secure_boot_words(true, Some(1), Some(0), false).starts_with("on:"));
        assert!(secure_boot_words(true, Some(1), Some(0), true).contains("does not check"));
        assert_eq!(secure_boot_words(true, Some(0), Some(0), false), "off");
        assert!(secure_boot_words(true, Some(0), Some(1), false).contains("setup mode"));
        assert!(secure_boot_words(true, None, None, false).starts_with("unknown"));
    }

    #[test]
    fn last_change_from_the_zypper_history() {
        let history = "\
2026-12-01 09:00:00|command|root@pc|'zypper' 'in' 'fish'|
2026-12-01 09:00:05|install|fish|4.0-1.1|x86_64|root@pc|repo-oss|abc|
2026-12-02 10:02:11|command|root@pc|'/usr/bin/zypper' '-n' 'dup' '--allow-vendor-change'|
# 2026-12-02 10:03:00 kernel-default-6.12.10-1.1.x86_64.rpm installed ok
# Additional rpm output:
# ERROR: cannot create symlinks /boot/vmlinuz and /boot/initrd
# 2026-12-02 10:03:30 %posttrans(kernel-default-6.12.10-1.1.x86_64) script output:
# warning: %posttrans(kernel-default-6.12.10-1.1.x86_64) scriptlet failed, exit status 1
2026-12-02 10:03:30|install|kernel-default|6.12.10-1.1|x86_64|root@pc|repo-oss|def|
# 2026-12-02 10:04:00 grub2-2.12-1.1.x86_64.rpm install failed
";
        let l = parse_history(history).unwrap();
        assert_eq!(l.when, "2026-12-02 10:02");
        assert_eq!(l.command, "zypper dup");
        assert_eq!(l.failures.len(), 2, "{:?}", l.failures);
        assert!(l.failures[0].contains("scriptlet failed"));
        assert!(l.failures[1].contains("grub2-2.12-1.1.x86_64.rpm install failed"));

        let clean = parse_history("2026-12-03 08:57:26|command|root@pc|'zypper' '-n' 'in' '-f' '-y' 'aaa_base'|\n# 2026-12-03 08:57:26 aaa_base-84.87-2.1.x86_64.rpm installed ok\n# Additional rpm output:\n# Updating /etc/sysconfig/proxy ...\n").unwrap();
        assert_eq!(clean.command, "zypper in aaa_base");
        assert!(clean.failures.is_empty());
        assert_eq!(parse_history("# nothing here\n"), None);
    }

    #[test]
    fn duplicates_skip_kernels_and_keys() {
        let names = "bash\nglibc\nglibc\ngpg-pubkey\ngpg-pubkey\nkernel-default\nkernel-default\nmesa\nmesa\n";
        assert_eq!(duplicate_packages(names, "kernel-default\n"), ["glibc", "mesa"]);
        assert!(duplicate_packages("bash\n", "").is_empty());
    }

    #[test]
    fn old_kernels_keep_running_default_and_newest() {
        let k = |v: &str| Kernel { version: v.into(), package: None };
        let kernels = [k("6.12.10-1-default"), k("6.12.9-1-default"), k("6.12.8-1-default"), k("6.12.7-1-default")];
        assert_eq!(old_kernels(&kernels, "6.12.9-1-default", Some("6.12.10-1-default")), ["6.12.8-1-default", "6.12.7-1-default"]);
        assert_eq!(old_kernels(&kernels, "6.12.9-1-default", Some("6.12.8-1-default")), ["6.12.7-1-default"]);
        assert!(remove_kernels_hint(&[]).starts_with("no kernel can go"));
        assert!(remove_kernels_hint(&["6.12.7-1-default".into()]).contains("/boot remove-kernel 6.12.7-1-default"));
    }

    #[test]
    fn purge_keeps_what_multiversion_says() {
        let k = |v: &str, p: &str| Kernel { version: v.into(), package: Some(p.into()) };
        // After 16.0 -> 16.1: two 16.1 kernels and two left from 16.0.
        let kernels = [
            k("6.12.0-160100.9-default", "kernel-default=6.12.0-160100.9.1"),
            k("6.12.0-160100.8-default", "kernel-default=6.12.0-160100.8.1"),
            k("6.12.0-160000.27-default", "kernel-default=6.12.0-160000.27.1"),
            k("6.12.0-160000.5-default", "kernel-default=6.12.0-160000.5.1"),
        ];
        let run = "6.12.0-160100.9-default";
        assert_eq!(purge_plan(&kernels, run, "latest,latest-1,running").unwrap(), ["6.12.0-160000.27-default", "6.12.0-160000.5-default"]);
        assert_eq!(purge_plan(&kernels, run, "latest,running").unwrap().len(), 3);
        assert_eq!(purge_plan(&kernels, run, "oldest,latest").unwrap(), ["6.12.0-160100.8-default", "6.12.0-160000.27-default"]);
        assert_eq!(purge_plan(&kernels, run, "latest,6.12.0-160000.5").unwrap().len(), 2, "an explicit version stays");
        // The running kernel always stays, even an old one.
        assert!(!purge_plan(&kernels, "6.12.0-160000.5-default", "latest").unwrap().contains(&"6.12.0-160000.5-default".to_owned()));
        // Unset: only the newest (and the running one).
        assert_eq!(purge_plan(&kernels, run, "not set (zypper keeps only the newest kernel)").unwrap().len(), 3);
        // Flavours count separately: the longterm kernel is its own latest.
        let mixed = [kernels[0].clone(), kernels[1].clone(), k("6.18.65-1-longterm", "kernel-longterm=6.18.65-1.1")];
        assert!(purge_plan(&mixed, run, "latest,running").unwrap() == ["6.12.0-160100.8-default"]);
        assert_eq!(purge_plan(&kernels, run, "latest,something-new"), None);
    }

    #[test]
    fn kernels_from_an_earlier_leap() {
        let leap161 = yaist_core::Distro::from_os_release("ID=opensuse-leap\nVERSION_ID=16.1\n", false);
        let tw = yaist_core::Distro::from_os_release("ID=opensuse-tumbleweed\n", false);
        assert_eq!(leap_release("6.12.0-160000.5-default"), Some((16, 0)));
        assert_eq!(older_release("6.12.0-160000.5-default", &leap161).as_deref(), Some("from Leap 16.0"));
        assert_eq!(older_release("6.12.0-160100.9-default", &leap161), None);
        assert_eq!(older_release("6.4.0-150600.23-default", &leap161).as_deref(), Some("from Leap 15.6"));
        assert_eq!(older_release("7.3.6-2-default", &tw), None);
    }

    #[test]
    fn kernel_versions_sort_numerically() {
        let mut v = vec!["6.12.9-1-default", "6.12.10-1-default", "6.4.0-150600.23-default"];
        v.sort_by(|a, b| version_cmp(b, a));
        assert_eq!(v, ["6.12.10-1-default", "6.12.9-1-default", "6.4.0-150600.23-default"]);
    }
}
