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

const OPTION: Param =
    Param::text("option", "Boot option: key or key=value, e.g. nomodeset or mitigations=auto (no spaces)").check(validate::boot_option);

const OVERVIEW: ActionSpec = ActionSpec {
    id: "boot.overview",
    title: "Boot overview",
    description: "Show the boot loader, the running kernel, the default boot entry, the installed kernels, the boot options (configured and running), how many kernels zypper keeps, and whether crash dumps (kdump) are on.",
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

const REMOVE_KERNEL: ActionSpec = ActionSpec {
    id: "boot.remove_kernel",
    title: "Remove kernel",
    description: "Uninstall one installed kernel with zypper; the boot menu is updated with it. Never the running kernel or the last one.",
    risk: Risk::Dangerous,
    params: &[Param::text("version", "Kernel version, as listed (uname -r form)").check(validate::kernel_version)],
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
        title: "Boot",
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
        anyhow!("{e:#}\nThe boot options may have changed without the boot menu being rewritten; check Boot → Boot overview")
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

async fn overview(ctx: &Context) -> Result<Output> {
    let loader = loader(ctx).await;
    let defaults = default_settings(ctx).await;
    let entries = bls_entries();
    let kernels = installed_kernels(ctx).await;
    let mut loader_line = match loader.as_str() {
        "" => "unknown (update-bootloader is not installed)".to_owned(),
        "none" => "none configured".to_owned(),
        l => l.to_owned(),
    };
    if ctx.distro.transactional {
        loader_line.push_str("; immutable system: changes go into a new snapshot");
    }
    let default = default_entry(&loader).or_else(|| default_kernel(&loader, &defaults, &entries)).unwrap_or_else(|| "unknown".into());
    let list = kernels.iter().map(|k| k.version.as_str()).collect::<Vec<_>>().join(", ");
    let show = |s: String| if s.is_empty() { "(none)".to_owned() } else { s };
    Ok(Output::Facts(vec![
        ("Boot loader".into(), loader_line),
        ("Running kernel".into(), running_kernel()),
        ("Default boot entry".into(), default),
        ("Installed kernels".into(), format!("{}: {list}", kernels.len())),
        ("Kernels zypper keeps".into(), multiversion_kernels()),
        ("Boot options (next boot)".into(), show(defaults.append)),
        ("Running command line".into(), proc_cmdline()),
        ("Crash dumps (kdump)".into(), kdump_summary(&kdump_state(ctx).await)),
    ]))
}

async fn kernels_table(ctx: &Context) -> Result<Output> {
    let loader = loader(ctx).await;
    let defaults = default_settings(ctx).await;
    let entries = bls_entries();
    let distributor = if is_grub(&loader) { grub_distributor() } else { String::new() };
    let running = running_kernel();
    let default = default_kernel(&loader, &defaults, &entries);
    let mut t =
        Table::new(&[("version", "Kernel"), ("state", "State"), ("package", "Package"), ("entry", "Boot entry")]).essential(&["version", "state"]);
    for k in installed_kernels(ctx).await {
        let mut state = Vec::new();
        if k.version == running {
            state.push("running");
        }
        if default.as_deref() == Some(k.version.as_str()) {
            state.push("default");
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
    fn kernel_versions_sort_numerically() {
        let mut v = vec!["6.12.9-1-default", "6.12.10-1-default", "6.4.0-150600.23-default"];
        v.sort_by(|a, b| version_cmp(b, a));
        assert_eq!(v, ["6.12.10-1-default", "6.12.9-1-default", "6.4.0-150600.23-default"]);
    }
}
