//! yaist-helper: the privileged half of YAiST, started through pkexec.
//!
//! It runs one fixed operation per invocation and re-validates every argument
//! itself, since whoever starts it is not trusted. Multi-step operations (a
//! Leap upgrade) run under one authentication instead of one per step.
//! This is the seed of the planned `yaistd` daemon.
//!
//!   yaist-helper snapper-list
//!   yaist-helper snapper-space          (the list with the space each holds)
//!   yaist-helper btrfs-qgroups          (btrfs qgroup show --raw /)
//!   yaist-helper snapper-create <description>
//!   yaist-helper snapper-status <number>
//!   yaist-helper snapper-delete <number>
//!   yaist-helper snapper-rollback <number>
//!   yaist-helper snapshots-setup
//!   yaist-helper boot-repair            (initrds and the boot menu, rebuilt)
//!   yaist-helper migrate-leap <version> [--without-snapshot] [repo-alias-to-disable…]
//!   yaist-helper nvidia-setup leap|tumbleweed
//!   yaist-helper codecs-packman
//!   yaist-helper migrate-rolling tumbleweed|slowroll [--without-snapshot] [repo-alias-to-disable…]
//!   yaist-helper migrate-sle <email> <regcode-file> [--without-snapshot] [repo-alias-to-disable…]
//!   yaist-helper logs <section>[@<boot>]…   (reads only; Troubleshoot)
//!   yaist-helper selinux-set-mode enforcing|permissive [--next-boot]
//!   yaist-helper selinux-allow-port <type> <port> tcp|udp
//!   yaist-helper selinux-label-path <path> <type>
//!   yaist-helper cockpit-root-login allow|deny
//!
//! Upgrades refuse to start without a snapshot to roll back to (snapshots
//! not set up, or no btrfs) unless `--without-snapshot` says so.

use std::path::Path;
use std::process::{Command, ExitCode};

use yaist_core::snapshot::{self, Readiness};
use yaist_core::{validate, UPGRADED_MARKER};

mod selinux;
mod verdict;

const TMP_REPO: &str = "yaist-migration-tmp";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("yaist-helper: {e}");
            ExitCode::FAILURE
        }
    }
}

type R = Result<(), String>;

fn run(args: &[String]) -> R {
    let arg = |i: usize| args.get(i).map(String::as_str).ok_or_else(|| format!("missing argument {i}"));
    let number = |i: usize| -> Result<&str, String> {
        let n = arg(i)?;
        validate::snapshot_number(n)?;
        Ok(n)
    };
    let op = args.first().map(String::as_str);
    // Every snapper operation needs snapper and its root configuration:
    // without them, say so plainly instead of passing on snapper's error.
    if op.is_some_and(|o| o.starts_with("snapper-")) {
        if let Some(why) = snapshot::snapper_unusable() {
            return Err(why);
        }
    }
    match op {
        Some("snapper-list") => snapper(&["--jsonout", "list", "--disable-used-space"]),
        // With the space each snapshot holds: slower (btrfs quotas), so only on request.
        Some("snapper-space") => snapper(&["--jsonout", "list"]),
        Some("btrfs-qgroups") => exec("/usr/sbin/btrfs", &["qgroup", "show", "--raw", "/"]),
        Some("snapper-create") => {
            let d = arg(1)?;
            validate::description(d)?;
            snapper(&["create", "--description", d, "--cleanup-algorithm", "number", "--print-number", "--userdata", "important=yes"])
        }
        Some("snapper-status") => snapper(&["status", &format!("{}..0", number(1)?)]),
        Some("snapper-delete") => snapper(&["delete", number(1)?]),
        Some("snapper-rollback") => {
            let n = number(1)?;
            if Path::new("/usr/sbin/transactional-update").exists() && root_read_only() {
                exec("/usr/sbin/transactional-update", &["--non-interactive", "rollback", n])
            } else {
                snapper(&["rollback", n])
            }
        }
        Some("snapshots-setup") => snapshots_setup(),
        Some("boot-repair") => boot_repair(),
        Some("migrate-leap") => {
            let (without, disable) = without_snapshot(&args[2.min(args.len())..]);
            verdict::judge(migrate_leap(arg(1)?, without, disable))
        }
        Some("nvidia-setup") => nvidia_setup(arg(1)?),
        Some("codecs-packman") => codecs_packman(),
        Some("migrate-rolling") => {
            let (without, disable) = without_snapshot(&args[2.min(args.len())..]);
            verdict::judge(migrate_rolling(arg(1)?, without, disable))
        }
        Some("migrate-sle") => {
            let (without, disable) = without_snapshot(&args[3.min(args.len())..]);
            verdict::judge(migrate_sle(arg(1)?, arg(2)?, without, disable))
        }
        Some("logs") => logs(&args[1..]),
        Some("selinux-set-mode") => selinux::set_mode(arg(1)?, args.get(2).map(String::as_str) == Some("--next-boot")),
        Some("selinux-allow-port") => selinux::allow_port(arg(1)?, arg(2)?, arg(3)?),
        Some("selinux-label-path") => selinux::label_path(arg(1)?, arg(2)?),
        Some("cockpit-root-login") => cockpit_root_login(arg(1)?),
        _ => Err("usage: yaist-helper snapper-list|snapper-space|btrfs-qgroups|snapper-create|snapper-status|snapper-delete|snapper-rollback|snapshots-setup|boot-repair|migrate-leap|migrate-rolling|migrate-sle|nvidia-setup|codecs-packman|logs|selinux-set-mode|selinux-allow-port|selinux-label-path|cockpit-root-login …".into()),
    }
}

/// Cockpit's list of users who may not log in (its PAM configuration reads
/// it with pam_listfile); the package ships it with root.
const COCKPIT_DISALLOWED: &str = "/etc/cockpit/disallowed-users";

/// Lets root log in to Cockpit, or not, by taking the `root` line out of
/// the list or putting it in. Other lines (users, comments) stay.
fn cockpit_root_login(mode: &str) -> R {
    let allow = match mode {
        "allow" => true,
        "deny" => false,
        _ => return Err("cockpit-root-login takes allow or deny".into()),
    };
    let old = std::fs::read_to_string(COCKPIT_DISALLOWED).unwrap_or_default();
    let new = yaist_core::cockpit::with_root_login(&old, allow);
    if new != old {
        std::fs::create_dir_all("/etc/cockpit").map_err(|e| format!("/etc/cockpit: {e}"))?;
        std::fs::write(COCKPIT_DISALLOWED, new).map_err(|e| format!("{COCKPIT_DISALLOWED}: {e}"))?;
    }
    println!("root {} log in to Cockpit", if allow { "may" } else { "may not" });
    Ok(())
}

/// `--without-snapshot` before the repository aliases (which can't start
/// with '-', see validate::name).
fn without_snapshot(rest: &[String]) -> (bool, &[String]) {
    match rest.split_first() {
        Some((first, others)) if first == "--without-snapshot" => (true, others),
        _ => (false, rest),
    }
}

fn exec(prog: &str, args: &[&str]) -> R {
    println!("==> {prog} {}", args.join(" "));
    let status = Command::new(prog)
        .args(args)
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
        .env("LC_ALL", "C.UTF-8")
        .status()
        .map_err(|e| format!("running {prog}: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{prog} {} failed ({status})", args.first().unwrap_or(&"")))
    }
}

fn snapper(args: &[&str]) -> R {
    let mut full = vec!["-c", "root"];
    full.extend_from_slice(args);
    exec("/usr/bin/snapper", &full)
}

fn zypper(args: &[&str]) -> R {
    let mut full = vec!["--non-interactive"];
    full.extend_from_slice(args);
    exec("/usr/bin/zypper", &full)
}

fn root_read_only() -> bool {
    std::fs::read_to_string("/proc/mounts").unwrap_or_default().lines().any(|l| {
        let f: Vec<&str> = l.split_whitespace().collect();
        f.len() > 3 && f[1] == "/" && f[3].split(',').any(|o| o == "ro")
    })
}

fn os_release(key: &str) -> String {
    std::fs::read_to_string("/etc/os-release")
        .unwrap_or_default()
        .lines()
        .find_map(|l| l.strip_prefix(key)?.strip_prefix('='))
        .unwrap_or("")
        .trim_matches('"')
        .to_owned()
}

/// Leap 16 needs x86-64-v2.
fn x86_64_v2() -> bool {
    let cpuinfo = std::fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
    let flags: Vec<&str> = cpuinfo.lines().find(|l| l.starts_with("flags")).map(|l| l.split_whitespace().collect()).unwrap_or_default();
    ["cx16", "sse4_1", "sse4_2", "popcnt"].iter().all(|f| flags.contains(f))
}

/// zypper, or zypper inside the next snapshot on transactional systems.
fn zypper_step(tx: bool, args: &[&str]) -> R {
    if tx {
        let mut full = vec!["--non-interactive", "--continue", "run", "/usr/bin/zypper", "--non-interactive"];
        full.extend_from_slice(args);
        exec("/usr/sbin/transactional-update", &full)
    } else {
        zypper(args)
    }
}

/// NVIDIA drivers the openSUSE way: the NVIDIA repository definitions, then
/// install-new-recommends, which picks the driver matching the detected card.
fn nvidia_setup(flavour: &str) -> R {
    let repos = match flavour {
        "leap" => "openSUSE-repos-Leap-NVIDIA",
        "tumbleweed" => "openSUSE-repos-Tumbleweed-NVIDIA",
        _ => return Err(format!("unknown flavour {flavour}")),
    };
    let tx = transactional();
    zypper_step(tx, &["install", repos])?;
    zypper_step(tx, &["refresh-services"])?;
    zypper_step(tx, &["install-new-recommends"])?;
    println!("==> NVIDIA drivers installed; reboot to load them");
    Ok(())
}

fn disable_repos(tx: bool, aliases: &[String]) -> R {
    for alias in aliases {
        validate::name(alias)?;
        if zypper_step(tx, &["modifyrepo", "--disable", "--", alias]).is_err() {
            println!("    (repository {alias} not found, skipped)");
        }
    }
    Ok(())
}

fn is_slowroll() -> bool {
    os_release("NAME").contains("Slowroll") || os_release("ID").contains("slowroll")
}

/// Leap to Tumbleweed or Slowroll, or between the two, the way
/// opensuse-migration-tool does: openSUSE-repos for the target from its own
/// oss repository, then a full dup (allowing downgrades for Slowroll, which
/// lags Tumbleweed).
fn migrate_rolling(target: &str, without_snapshot: bool, disable: &[String]) -> R {
    let id = os_release("ID");
    let from_leap = id == "opensuse-leap";
    let from_tw = id == "opensuse-tumbleweed" && !is_slowroll();
    let from_slowroll = is_slowroll();
    let arch = std::env::consts::ARCH;
    let (url, repos_pkg, downgrade) = match target {
        // From the target itself: continuing a migration that stopped after
        // the release package moved.
        "tumbleweed" if from_leap || from_slowroll || from_tw => {
            let url = match arch {
                "x86_64" => "https://download.opensuse.org/tumbleweed/repo/oss/".to_owned(),
                "aarch64" => "https://download.opensuse.org/ports/aarch64/tumbleweed/repo/oss/".to_owned(),
                _ => return Err(format!("migrating to Tumbleweed is not supported on {arch} yet")),
            };
            (url, "openSUSE-repos-Tumbleweed", from_slowroll)
        }
        "slowroll" if from_leap || from_tw || from_slowroll => {
            if arch != "x86_64" {
                return Err(format!("Slowroll is only built for x86_64, not {arch}"));
            }
            ("https://download.opensuse.org/slowroll/repo/oss/".to_owned(), "openSUSE-repos-Slowroll", true)
        }
        _ => return Err(format!("migrating from {} to {target} is not supported", os_release("NAME"))),
    };
    let tx = transactional();
    let continuing = if target == "slowroll" { from_slowroll } else { from_tw };
    snapshot_before(tx, &format!("before migrating to {target}"), continuing, without_snapshot)?;
    disable_repos(tx, disable)?;
    zypper_step(tx, &["addrepo", "--refresh", "--", &url, TMP_REPO])?;
    let mut install = vec!["install", "--repo", TMP_REPO, "--force-resolution", "--from", TMP_REPO];
    if downgrade {
        install.push("--allow-downgrade");
    }
    install.push(repos_pkg);
    let installed = zypper_step(tx, &install);
    let _ = zypper_step(tx, &["removerepo", "--", TMP_REPO]);
    installed?;
    zypper_step(tx, &["refresh-services"])?;
    let mut flags = vec!["--force-resolution", "--allow-vendor-change"];
    if downgrade {
        flags.push("--allow-downgrade");
    }
    let [download, install] = dup_steps(&[], &flags);
    zypper_step(tx, &download)?;
    install_step(tx, &install, check(tx, &[], &flags, Some("opensuse-tumbleweed"), None))?;
    // Tumbleweed and Slowroll both use openSUSE-release (Slowroll its own build).
    if let Err(e) = ensure_release(tx, &[], "openSUSE-release", downgrade, "opensuse-tumbleweed") {
        verdict::warn(&format!("making sure openSUSE-release is installed failed: {e}"));
    }
    println!("==> migrated to {target}; reboot to finish");
    Ok(())
}

/// The SLES product description shipped with YAiST (opensuse-migration-tool's
/// SLES.prod). As in that tool it is used for every Leap version: the SCC
/// registration and the dup bring the proper product.
fn sles_product() -> Option<std::path::PathBuf> {
    let name = "SLES.prod";
    let dev = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.parent()?.parent()?.join("assets/migration").join(name)));
    [Some(Path::new("/usr/share/yaist/migration").join(name)), dev].into_iter().flatten().find(|p| p.is_file())
}

/// Leap to SUSE Linux Enterprise Server, the way opensuse-migration-tool does
/// (a community tool, not supported by SUSE; the resulting SLES is): SLES os-release and product, registration
/// with SCC (and PackageHub), dup, SLE branding. The registration code comes
/// in a file that only the user can read, so it never shows on a command line
/// here; it is deleted at once.
fn migrate_sle(email: &str, regcode_file: &str, without_snapshot: bool, disable: &[String]) -> R {
    let email_ok = email.split_once('@').is_some_and(|(u, d)| !u.is_empty() && d.contains('.'))
        && email.chars().all(|c| c.is_ascii_alphanumeric() || "@._%+-".contains(c))
        && !email.starts_with('-');
    if !email_ok {
        return Err("invalid email address".into());
    }
    let regcode = std::fs::read_to_string(regcode_file).map_err(|e| format!("reading the registration code: {e}"))?;
    let _ = std::fs::remove_file(regcode_file);
    let regcode = regcode.trim().to_owned();
    if regcode.len() < 4 || regcode.len() > 64 || !regcode.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err("invalid registration code".into());
    }
    if os_release("ID") != "opensuse-leap" {
        return Err("this system is not openSUSE Leap".into());
    }
    if transactional() {
        return Err("migrating immutable systems to SLE is not supported".into());
    }
    let version = os_release("VERSION_ID");
    let product = sles_product().ok_or("SLES.prod not found (should be in /usr/share/yaist/migration)")?;
    let (major, minor) = version.split_once('.').ok_or("unexpected VERSION_ID")?;
    let arch = std::env::consts::ARCH;

    snapshot_before(false, "before migrating to SUSE Linux Enterprise", false, without_snapshot)?;
    disable_repos(false, disable)?;
    // As opensuse-migration-tool does, but only what isn't installed yet,
    // and the GRUB plugin only where GRUB reads grub.cfg.
    let mut pkgs = vec!["suseconnect-ng", "snapper"];
    pkgs.extend(snapshot::setup_packages(&snapshot::loader_type()).into_iter().filter(|p| *p == "grub2-snapper-plugin"));
    install_missing(&pkgs)?;
    println!("==> backing up /etc/os-release as /etc/os-release.backup");
    std::fs::copy("/etc/os-release", "/etc/os-release.backup").map_err(|e| e.to_string())?;
    let _ = exec("/usr/bin/rpm", &["-e", "--nodeps", "openSUSE-release"]);
    let _ = exec("/usr/bin/rpm", &["-e", "--nodeps", "openSUSE-repos"]);
    let os_release = format!(
        "NAME=\"SLES\"\nVERSION=\"{major}-SP{minor}\"\nVERSION_ID=\"{version}\"\nPRETTY_NAME=\"SUSE Linux Enterprise Server {major} SP{minor}\"\nID=\"sles\"\nID_LIKE=\"suse\"\nANSI_COLOR=\"0;32\"\nCPE_NAME=\"cpe:/o:suse:sles:{major}:sp{minor}\"\nDOCUMENTATION_URL=\"https://documentation.suse.com/\"\n"
    );
    // /etc/os-release may be a symlink to /usr/lib/os-release; replace the link.
    let _ = std::fs::remove_file("/etc/os-release");
    std::fs::write("/etc/os-release", os_release).map_err(|e| e.to_string())?;
    std::fs::copy(&product, "/etc/products.d/SLES.prod").map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file("/etc/products.d/baseproduct");
    std::os::unix::fs::symlink("/etc/products.d/SLES.prod", "/etc/products.d/baseproduct").map_err(|e| e.to_string())?;
    println!("==> registering with SUSE Customer Center as {email}");
    let status = Command::new("/usr/bin/suseconnect")
        .args(["-e", email, "-r", &regcode])
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
        .status()
        .map_err(|e| format!("running suseconnect: {e}"))?;
    if !status.success() {
        return Err(format!("registration failed ({status}); /etc/os-release.backup holds the original"));
    }
    exec("/usr/bin/suseconnect", &["-p", &format!("PackageHub/{version}/{arch}")])?;
    let flags = ["--force-resolution", "--allow-vendor-change"];
    let [download, install] = dup_steps(&[], &flags);
    zypper(&download)?;
    install_step(false, &install, check(false, &[], &flags, None, None))?;
    let _ = exec(
        "/usr/bin/rpm",
        &[
            "-e",
            "--nodeps",
            "branding-openSUSE",
            "grub2-branding-openSUSE",
            "wallpaper-branding-openSUSE",
            "plymouth-branding-openSUSE",
            "systemd-presets-branding-openSUSE",
            "systemd-presets-branding-MicroOS",
        ],
    );
    let _ = zypper(&["remove", "opensuse-welcome"]);
    // Branding for the SLE major version, as the tool does with -15; cosmetic,
    // so never fatal.
    let branding = |m: &str| {
        zypper(&[
            "install",
            &format!("branding-SLE-{m}"),
            "grub2-branding-SLE",
            &format!("wallpaper-branding-SLE-{m}"),
            "plymouth-branding-SLE",
            "systemd-presets-branding-SLE",
        ])
    };
    if branding(major).is_err() && major != "15" && branding("15").is_err() {
        println!("    (SLE branding could not be installed; the system works without it)");
    }
    println!("==> migrated to SUSE Linux Enterprise Server {major} SP{minor}; reboot to finish");
    Ok(())
}

/// Full multimedia codecs from Packman, via opi (adds Packman and switches the
/// multimedia packages to its builds). Third-party; not for immutable systems.
/// That replaces many packages, so a snapshot comes first to roll back to.
fn codecs_packman() -> R {
    if transactional() {
        return Err("Packman codecs are not supported on immutable systems; use Flatpak apps, which bring their own codecs".into());
    }
    // Codecs are no upgrade: a snapshot when possible, never a refusal.
    snapshot_before(false, "before Packman codecs", false, true)?;
    zypper(&["install", "opi"])?;
    exec("/usr/bin/opi", &["-n", "codecs"])
}

/// An important snapshot to roll back to, and its number in the log for the
/// client's rollback button. Transactional systems keep the running snapshot
/// as it is anyway. Without snapshots (snapper or its root configuration
/// missing, or no btrfs) the upgrade doesn't start, before anything has
/// changed, unless `without` says to go ahead with no way back. Continuing
/// an upgrade names the snapshot taken when it started: a new one would hold
/// the half-upgraded system.
fn snapshot_before(tx: bool, description: &str, continuing: bool, without: bool) -> R {
    if tx {
        return Ok(());
    }
    let readiness = Readiness::detect(false);
    if continuing {
        if readiness.can_roll_back() {
            if let Some(n) = snapshot_named(description) {
                println!("==> snapshot {n} taken before the change");
            }
        }
        return Ok(());
    }
    if let Some(problem) = snapshot_refusal(&readiness, without) {
        return Err(problem);
    }
    if !readiness.can_roll_back() {
        println!("    (no snapshot before the change, as asked: {})", readiness.summary());
        return Ok(());
    }
    let args =
        ["-c", "root", "create", "--description", description, "--cleanup-algorithm", "number", "--print-number", "--userdata", "important=yes"];
    println!("==> /usr/bin/snapper {}", args.join(" "));
    let out = Command::new("/usr/bin/snapper")
        .args(args)
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
        .env("LC_ALL", "C.UTF-8")
        .output()
        .map_err(|e| format!("running snapper: {e}"))?;
    let number = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    if !out.status.success() || number.parse::<u32>().is_err() {
        return Err(format!("taking a snapshot failed: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    // yaist_ui::snapshot_before reads this line.
    println!("==> snapshot {number} taken before the change");
    Ok(())
}

/// Turns snapshots on (snapshots.set_up), skipping whatever is in place
/// already: the packages not installed yet, then snapper's root
/// configuration unless there is one.
fn snapshots_setup() -> R {
    match Readiness::detect(transactional()) {
        Readiness::Transactional => {
            println!("==> this immutable system already makes every change in a new snapshot");
            return Ok(());
        }
        Readiness::Ready => {
            println!("==> snapshots are already set up");
            return Ok(());
        }
        Readiness::Unavailable(fs) => return Err(format!("the root filesystem is {fs}, not btrfs: snapper can't take snapshots of it")),
        Readiness::CanSetUp { .. } => {}
    }
    install_missing(&snapshot::setup_packages(&snapshot::loader_type()))?;
    if Path::new(snapshot::ROOT_CONFIG).exists() {
        println!("    (snapper already has a configuration for /)");
    } else {
        create_root_config()?;
    }
    // Without D-Bus: a snapperd started before the configuration existed
    // wouldn't know it yet.
    exec("/usr/bin/snapper", &["--no-dbus", "-c", "root", "list"])?;
    println!("==> snapshots are set up");
    Ok(())
}

const SNAPPER_SYSCONFIG: &str = "/etc/sysconfig/snapper";

/// snapper's configuration for /. `snapper create-config` also creates the
/// /.snapshots subvolume and fails when there is one already, which is the
/// case after snapper was removed from a default openSUSE installation: the
/// subvolume (mounted there, holding the old snapshots and, on a default
/// layout, the running system itself) stays. Then the configuration is
/// written the way snapper writes it, from its template, and the subvolume
/// is kept as it is. An empty plain directory in the way is removed first.
fn create_root_config() -> R {
    use std::os::unix::fs::MetadataExt;
    // A configuration snapper still lists but whose file is gone (deleted by
    // hand) makes create-config fail with "config already exists".
    let sysconfig = std::fs::read_to_string(SNAPPER_SYSCONFIG).unwrap_or_default();
    if config_names(&sysconfig).contains(&"root".to_owned()) {
        println!("==> removing the stale entry for root from {SNAPPER_SYSCONFIG}");
        std::fs::write(SNAPPER_SYSCONFIG, with_config_names(&sysconfig, |n| n.retain(|c| c != "root"))).map_err(|e| e.to_string())?;
    }
    let dir = Path::new("/.snapshots");
    let Ok(meta) = std::fs::symlink_metadata(dir) else {
        return create_config();
    };
    let root_dev = std::fs::metadata("/").map_err(|e| e.to_string())?.dev();
    // On btrfs a subvolume's top directory is inode 256.
    if meta.is_dir() && meta.ino() == 256 {
        if meta.uid() != 0 || meta.mode() & 0o002 != 0 {
            return Err("/.snapshots exists but isn't owned by root or is writable by everyone; snapper won't use it".into());
        }
        println!("==> /.snapshots is there already (a btrfs subvolume, kept as it is): writing snapper's configuration for /");
        return adopt_snapshots_subvolume();
    }
    let empty = meta.is_dir() && std::fs::read_dir(dir).map(|mut d| d.next().is_none()).unwrap_or(false);
    if empty && meta.dev() == root_dev {
        println!("==> removing the empty directory /.snapshots, so snapper can create its subvolume there");
        std::fs::remove_dir(dir).map_err(|e| format!("removing /.snapshots: {e}"))?;
        return create_config();
    }
    Err("/.snapshots is in the way: it exists, but is not a btrfs subvolume snapper can use. Move it away, then set snapshots up again".into())
}

/// `snapper create-config /` without D-Bus: a snapperd that is running
/// still has the configuration list from before (see create_root_config).
fn create_config() -> R {
    exec("/usr/bin/snapper", &["--no-dbus", "-c", "root", "create-config", "/"])
}

/// The root configuration from snapper's template, as create-config writes
/// it, for a /.snapshots subvolume that exists already.
fn adopt_snapshots_subvolume() -> R {
    use std::os::unix::fs::OpenOptionsExt;
    let template = ["/etc/snapper/config-templates/default", "/usr/share/snapper/config-templates/default"]
        .iter()
        .find_map(|p| std::fs::read_to_string(p).ok())
        .ok_or("snapper's configuration template (config-templates/default) is missing; reinstall snapper")?;
    let config = set_config_value(&set_config_value(&template, "SUBVOLUME", "/"), "FSTYPE", "btrfs");
    {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o640)
            .open(snapshot::ROOT_CONFIG)
            .map_err(|e| format!("writing {}: {e}", snapshot::ROOT_CONFIG))?;
        f.write_all(config.as_bytes()).map_err(|e| e.to_string())?;
    }
    let sysconfig = std::fs::read_to_string(SNAPPER_SYSCONFIG).unwrap_or_else(|_| "SNAPPER_CONFIGS=\"\"\n".into());
    let updated = with_config_names(&sysconfig, |n| n.push("root".into()));
    std::fs::write(SNAPPER_SYSCONFIG, updated).map_err(|e| format!("writing {SNAPPER_SYSCONFIG}: {e}"))
}

/// `KEY="value"` in a snapper configuration, replaced or added.
fn set_config_value(text: &str, key: &str, value: &str) -> String {
    let line = format!("{key}=\"{value}\"");
    let mut found = false;
    let mut out: Vec<String> = text
        .lines()
        .map(|l| {
            if l.trim_start().strip_prefix(key).is_some_and(|r| r.starts_with('=')) {
                found = true;
                line.clone()
            } else {
                l.to_owned()
            }
        })
        .collect();
    if !found {
        out.push(line);
    }
    out.join("\n") + "\n"
}

/// The configurations SNAPPER_CONFIGS lists.
fn config_names(sysconfig: &str) -> Vec<String> {
    sysconfig
        .lines()
        .find_map(|l| l.trim().strip_prefix("SNAPPER_CONFIGS="))
        .map(|v| v.trim_matches('"').split_whitespace().map(str::to_owned).collect())
        .unwrap_or_default()
}

/// The sysconfig file with SNAPPER_CONFIGS changed by `f` (no duplicates).
fn with_config_names(sysconfig: &str, f: impl FnOnce(&mut Vec<String>)) -> String {
    let mut names = config_names(sysconfig);
    f(&mut names);
    let mut seen = Vec::new();
    names.retain(|n| {
        if seen.contains(n) {
            false
        } else {
            seen.push(n.clone());
            true
        }
    });
    set_config_value(sysconfig, "SNAPPER_CONFIGS", &names.join(" "))
}

/// Why an upgrade must not start: no snapshot can be taken and nobody said
/// to go without one.
fn snapshot_refusal(readiness: &Readiness, without: bool) -> Option<String> {
    readiness.upgrade_problem().filter(|_| !without).map(|p| format!("nothing was changed: {p}"))
}

/// Whether a package is installed (`rpm -q`).
fn rpm_installed(pkg: &str) -> bool {
    Command::new("/usr/bin/rpm")
        .args(["-q", "--quiet", pkg])
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
        .status()
        .is_ok_and(|s| s.success())
}

/// Installs those of `pkgs` that aren't installed yet.
fn install_missing(pkgs: &[&str]) -> R {
    let missing: Vec<&str> = pkgs.iter().copied().filter(|p| !rpm_installed(p)).collect();
    if missing.is_empty() {
        println!("    ({} already installed)", pkgs.join(", "));
        return Ok(());
    }
    let mut args = vec!["install"];
    args.extend(missing);
    zypper(&args)
}

/// The newest snapshot with this description.
fn snapshot_named(description: &str) -> Option<u32> {
    let out = Command::new("/usr/bin/snapper")
        .args(["-c", "root", "--csvout", "--separator", "\t", "list", "--columns", "number,description"])
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
        .env("LC_ALL", "C.UTF-8")
        .output()
        .ok()?;
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .filter(|(_, d)| *d == description)
        .filter_map(|(n, _)| n.parse().ok())
        .max()
}

/// A distribution upgrade as two zypper runs: first everything is
/// downloaded, while nothing has changed yet, so a network or mirror problem
/// stops it cleanly; then the install from the package cache, without
/// refreshing, as the upgrade restarts the network on the way (DNS gone for
/// seconds) and running programs meet replaced libraries.
fn dup_steps<'a>(global: &[&'a str], flags: &[&'a str]) -> [Vec<&'a str>; 2] {
    let run = |extra: &[&'a str], verb: &[&'a str]| -> Vec<&'a str> { [global, extra, verb, flags].concat() };
    [run(&[], &["dup", "--download-only"]), run(&["--no-refresh"], &["dup"])]
}

/// The install step of an upgrade (see [`dup_steps`]), judged by
/// [`verdict::install`] against what it should produce.
fn install_step(tx: bool, args: &[&str], check: verdict::Check) -> R {
    let mut full =
        if tx { vec!["--non-interactive", "--continue", "run", "/usr/bin/zypper", "--non-interactive"] } else { vec!["--non-interactive"] };
    full.extend_from_slice(args);
    verdict::install(check, if tx { "/usr/sbin/transactional-update" } else { "/usr/bin/zypper" }, &full)
}

fn check(tx: bool, global: &[&str], flags: &[&str], id: Option<&str>, version: Option<&str>) -> verdict::Check {
    let own = |v: &[&str]| v.iter().map(|s| s.to_string()).collect();
    verdict::Check { tx, global: own(global), flags: own(flags), id: id.map(str::to_owned), version: version.map(str::to_owned) }
}

/// After the dup, make sure the target's release package (it defines which
/// distribution this is: os-release, products.d) is the one installed, and
/// check os-release agrees. --force-resolution replaces a conflicting one,
/// e.g. Leap-release by openSUSE-release when moving to Tumbleweed.
fn ensure_release(tx: bool, global: &[&str], pkg: &str, downgrade: bool, expect_id: &str) -> R {
    // The dup has just refreshed the metadata. Refreshing again fails when the
    // upgrade restarted the network a moment ago (DNS gone for a few seconds).
    let mut args: Vec<&str> = global.to_vec();
    args.extend(["--no-refresh", "install", "--force-resolution"]);
    if downgrade {
        args.push("--allow-downgrade");
    }
    args.push(pkg);
    zypper_step(tx, &args)?;
    if tx {
        // The new snapshot isn't running yet; its os-release can't be read here.
        return Ok(());
    }
    let id = os_release("ID");
    if id != expect_id {
        return Err(format!("after the upgrade os-release says ID={id}, expected {expect_id}; check that {pkg} is installed"));
    }
    Ok(())
}

/// Rebuilds the initrd of every installed kernel and rewrites the boot menu
/// (boot.repair), the way transactional-update's `initrd` does: on a BLS
/// system (grub2-bls, systemd-boot, installed by sdbootutil) the initrds
/// live on the EFI system partition and `sdbootutil mkinitrd` rebuilds them
/// with their entries; otherwise dracut writes them to /boot. Then
/// update-bootloader rewrites the menu (grub2-mkconfig, or sdbootutil
/// update-all-entries). Immutable systems use transactional-update instead.
fn boot_repair() -> R {
    if transactional() {
        return Err("this is an immutable system: use transactional-update initrd grub.cfg".into());
    }
    let sdbootutil = "/usr/bin/sdbootutil";
    let bls = Path::new(sdbootutil).exists()
        && Command::new(sdbootutil)
            .arg("is-installed")
            .env_clear()
            .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
            .output()
            .is_ok_and(|o| o.status.success());
    if bls {
        exec(sdbootutil, &["mkinitrd"])?;
    } else {
        exec("/usr/bin/dracut", &["--force", "--regenerate-all"])?;
    }
    exec("/usr/sbin/update-bootloader", &["--config"])?;
    println!("==> initrds and boot menu rebuilt; they are used at the next boot");
    Ok(())
}

/// Is this a transactional (immutable) system? Immutable Leap says so in
/// os-release; a read-only root catches the rest.
fn transactional() -> bool {
    os_release("VARIANT_ID") == "transactional"
        || os_release("ID_LIKE").split_whitespace().any(|l| l == "opensuse-microos")
        || ["opensuse-microos", "opensuse-aeon", "opensuse-kalpa"].contains(&os_release("ID").as_str())
        || (Path::new("/usr/sbin/transactional-update").exists() && root_read_only())
}

/// Upgrades Leap (standard or immutable) to a newer release, the way
/// opensuse-migration-tool does: the repository definitions come from the
/// *target* release's openSUSE-repos package, then
/// `zypper --releasever <target> dup`. On transactional systems every step runs
/// inside one chain of snapshots (`transactional-update --continue run`), which
/// becomes active after a reboot.
fn migrate_leap(target: &str, without_snapshot: bool, disable: &[String]) -> R {
    validate::release_version(target)?;
    let repos_pkg = "openSUSE-repos-Leap";
    if os_release("ID") != "opensuse-leap" {
        return Err("this system is not openSUSE Leap".into());
    }
    let current = os_release("VERSION_ID");
    // The same version again continues an upgrade that stopped after the
    // release package moved: every step is safe to repeat.
    let continuing = target == current;
    if !continuing && !validate::version_newer(target, &current) {
        return Err(format!("{target} is not newer than the installed {current}"));
    }
    let major: u32 = target.split('.').next().and_then(|m| m.parse().ok()).unwrap_or(0);
    if std::env::consts::ARCH == "x86_64" && major >= 16 && !x86_64_v2() {
        return Err(format!("Leap {target} needs an x86-64-v2 CPU; see https://en.opensuse.org/openSUSE:X86-64-Architecture-Levels"));
    }
    let url = format!("https://download.opensuse.org/distribution/leap/{target}/repo/oss");

    let tx = transactional();
    snapshot_before(tx, &format!("before upgrading to {target}"), continuing, without_snapshot)?;
    let step = |args: &[&str]| -> R {
        if tx {
            let mut full = vec!["--non-interactive", "--continue", "run", "/usr/bin/zypper", "--non-interactive"];
            full.extend_from_slice(args);
            exec("/usr/sbin/transactional-update", &full)
        } else {
            zypper(args)
        }
    };

    // Third-party repositories pinned to the old release break `zypper dup`.
    for alias in disable {
        validate::name(alias)?;
        if step(&["modifyrepo", "--disable", "--", alias]).is_err() {
            println!("    (repository {alias} not found, skipped)");
        }
    }
    step(&["install", "--force-resolution", repos_pkg])?;
    step(&["refresh-services"])?;
    step(&["addrepo", "--refresh", "--", &url, TMP_REPO])?;
    let installed = step(&["install", "--repo", TMP_REPO, "--force-resolution", "--from", TMP_REPO, repos_pkg]);
    let _ = step(&["removerepo", "--", TMP_REPO]);
    installed?;
    step(&["refresh-services"])?;
    // --releasever is a global option: it goes before the command.
    let (global, flags) = (["--releasever", target], ["--force-resolution", "--allow-vendor-change"]);
    let [download, install] = dup_steps(&global, &flags);
    step(&download)?;
    install_step(tx, &install, check(tx, &global, &flags, Some("opensuse-leap"), Some(target)))?;
    // Leap 16 is Leap-release; Leap 15 was openSUSE-release.
    let pkg = if major >= 16 { "Leap-release" } else { "openSUSE-release" };
    if let Err(e) = ensure_release(tx, &global, pkg, false, "opensuse-leap") {
        verdict::warn(&format!("making sure {pkg} is installed failed: {e}"));
    }
    // Asking for the same upgrade again before the reboot is nothing to do
    // (upgrade.migrate's already-done check reads this).
    if let Err(e) = std::fs::write(UPGRADED_MARKER, format!("opensuse-leap {target}\n")) {
        println!("    (could not write {UPGRADED_MARKER}: {e})");
    }
    println!("==> upgraded to {target}; reboot to finish");
    Ok(())
}

// --- Troubleshoot -------------------------------------------------------

/// Reads the logs only root may read (the system journal, zypper's logs),
/// for Troubleshoot. Every section is printed after a `==> <section>` line,
/// so one authentication covers all of them. It never fails on an empty or
/// missing log: that is printed as the section's text.
fn logs(sections: &[String]) -> R {
    if sections.is_empty() {
        return Err("logs: no section given".into());
    }
    sections.iter().try_for_each(|s| validate::log_section(s))?;
    for s in sections {
        println!("==> {s}");
        let (name, boot) = s.split_once('@').unwrap_or((s, "0"));
        let journal = |extra: &[&str], keep: &dyn Fn(&str) -> bool, n: usize| {
            let mut a = vec!["--no-pager", "--quiet", "--output", "short-iso", "--no-hostname", "--boot", boot];
            a.extend_from_slice(extra);
            print_output("/usr/bin/journalctl", &a, keep, n)
        };
        let all = |_: &str| true;
        match name {
            "kernel" => journal(&["--dmesg", "--lines", "3000"], &all, 3000),
            "errors" => journal(&["--priority", "err", "--lines", "500"], &all, 500),
            "end" => journal(&["--lines", "80"], &all, 80),
            // Filtered here rather than with --grep, which needs PCRE2.
            "suspend" => journal(&["--lines", "50000"], &suspend_line, 300),
            "boots" => print_output("/usr/bin/journalctl", &["--no-pager", "--list-boots", "--lines", "15"], &all, 15),
            "zypp-history" => print_tail("/var/log/zypp/history", 150, |_| true),
            "zypper-errors" => print_tail("/var/log/zypper.log", 60, |l| l.contains(" <3> ")),
            "avc" => avc_denials(),
            "kdump" => match std::fs::read_dir("/var/crash") {
                Ok(dir) => {
                    let mut names: Vec<String> = dir.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
                    names.sort();
                    if names.is_empty() {
                        println!("(no kernel dumps)");
                    }
                    names.iter().for_each(|n| println!("/var/crash/{n}"));
                }
                Err(_) => println!("(no kernel dumps)"),
            },
            _ => unreachable!("validated above"),
        }
    }
    Ok(())
}

/// Today's SELinux denials: ausearch's records when auditd keeps the audit
/// log, else the journal's (without auditd the kernel logs them there).
fn avc_denials() {
    let ausearch = ["/usr/sbin/ausearch", "/sbin/ausearch"].into_iter().find(|p| Path::new(p).exists());
    if let Some(prog) = ausearch {
        // --input-logs: read the logs even with stdin not a terminal.
        let out = Command::new(prog)
            .args(["--message", "avc,user_avc", "--start", "today", "--input-logs"])
            .env_clear()
            .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
            .env("LC_ALL", "C.UTF-8")
            .output();
        if let Ok(o) = out {
            let text = String::from_utf8_lossy(&o.stdout);
            let lines: Vec<&str> = text.lines().collect();
            if lines.iter().any(|l| l.contains("avc:")) {
                lines[lines.len().saturating_sub(400)..].iter().for_each(|l| println!("{l}"));
                return;
            }
        }
    }
    let denied = |l: &str| l.contains("avc:") && l.contains("denied");
    let args = ["--no-pager", "--quiet", "--output", "short-iso", "--no-hostname", "--since", "today", "_TRANSPORT=audit", "_TRANSPORT=kernel"];
    print_output("/usr/bin/journalctl", &args, &denied, 200);
}

/// Lines about suspending and resuming, from the kernel and systemd.
fn suspend_line(l: &str) -> bool {
    let l = l.to_lowercase();
    ["pm: suspend", "pm: resume", "suspend entry", "suspend exit", "systemd-sleep", "sleep.target", "suspending system", "returned from sleep"]
        .iter()
        .any(|k| l.contains(k))
}

/// Runs a reading command and prints the last `n` lines it said that
/// match `keep`, whatever its exit code.
fn print_output(prog: &str, args: &[&str], keep: &dyn Fn(&str) -> bool, n: usize) {
    match Command::new(prog).args(args).env_clear().env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin").env("LC_ALL", "C.UTF-8").output() {
        Ok(o) => {
            let out = String::from_utf8_lossy(&o.stdout);
            let err = String::from_utf8_lossy(&o.stderr);
            let lines: Vec<&str> = out.lines().filter(|l| keep(l)).collect();
            match (lines.is_empty(), err.trim()) {
                (true, "") => println!("(no entries)"),
                (true, e) => println!("({e})"),
                (false, _) => lines[lines.len().saturating_sub(n)..].iter().for_each(|l| println!("{l}")),
            }
        }
        Err(e) => println!("(could not run {prog}: {e})"),
    }
}

/// Prints the last `n` lines of a log matching `keep`, reading only its
/// end (zypper.log grows to many megabytes).
fn print_tail(path: &str, n: usize, keep: impl Fn(&str) -> bool) {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(e) => {
            println!("({path}: {e})");
            return;
        }
    };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let _ = f.seek(SeekFrom::Start(len.saturating_sub(4 << 20)));
    let mut buf = Vec::new();
    let _ = f.read_to_end(&mut buf);
    let text = String::from_utf8_lossy(&buf);
    let lines: Vec<&str> = text.lines().filter(|l| keep(l)).collect();
    if lines.is_empty() {
        println!("(nothing found in {path})");
    }
    lines[lines.len().saturating_sub(n)..].iter().for_each(|l| println!("{l}"));
}

// --- end Troubleshoot ---------------------------------------------------

#[cfg(test)]
mod tests {
    use yaist_core::snapshot::Readiness;

    #[test]
    fn upgrades_refuse_without_a_snapshot_unless_told() {
        let off = Readiness::CanSetUp { snapper: false, config: false };
        let e = super::snapshot_refusal(&off, false).unwrap();
        assert!(e.starts_with("nothing was changed: snapshots are not set up"), "{e}");
        assert!(super::snapshot_refusal(&Readiness::Unavailable("ext4".into()), false).unwrap().contains("ext4, not btrfs"));
        assert_eq!(super::snapshot_refusal(&off, true), None);
        assert_eq!(super::snapshot_refusal(&Readiness::Ready, false), None);
    }

    #[test]
    fn the_without_snapshot_flag_comes_before_the_repositories() {
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let with = args(&["--without-snapshot", "packman", "google-chrome"]);
        assert_eq!(super::without_snapshot(&with), (true, &with[1..]));
        let plain = args(&["packman"]);
        assert_eq!(super::without_snapshot(&plain), (false, &plain[..]));
        assert_eq!(super::without_snapshot(&[]), (false, &[][..]));
    }

    #[test]
    fn snapper_configuration_from_its_template() {
        let template = "# subvolume to snapshot\nSUBVOLUME=\"/\"\n\n# filesystem type\nFSTYPE=\"btrfs\"\nTIMELINE_CREATE=\"yes\"\n";
        let c = super::set_config_value(&super::set_config_value(template, "SUBVOLUME", "/"), "FSTYPE", "btrfs");
        assert_eq!(c, template);
        assert!(super::set_config_value("A=\"1\"\n", "SUBVOLUME", "/").ends_with("SUBVOLUME=\"/\"\n"));
        // SUBVOLUME_X isn't SUBVOLUME.
        assert_eq!(super::set_config_value("SUBVOLUME_X=\"a\"\n", "SUBVOLUME", "/"), "SUBVOLUME_X=\"a\"\nSUBVOLUME=\"/\"\n");
    }

    #[test]
    fn snapper_sysconfig_lists_root_once() {
        let fresh = "## Path: System/Snapper\nSNAPPER_CONFIGS=\"\"\n";
        let added = super::with_config_names(fresh, |n| n.push("root".into()));
        assert_eq!(added, "## Path: System/Snapper\nSNAPPER_CONFIGS=\"root\"\n");
        assert_eq!(super::config_names(&super::with_config_names(&added, |n| n.push("root".into()))), ["root"]);
        let two = "SNAPPER_CONFIGS=\"root home\"\n";
        assert_eq!(super::with_config_names(two, |n| n.retain(|c| c != "root")), "SNAPPER_CONFIGS=\"home\"\n");
        assert!(super::config_names("").is_empty());
    }

    #[test]
    fn upgrade_downloads_first_then_installs_from_the_cache() {
        let [download, install] = super::dup_steps(&["--releasever", "16.1"], &["--force-resolution", "--allow-vendor-change"]);
        assert_eq!(download, ["--releasever", "16.1", "dup", "--download-only", "--force-resolution", "--allow-vendor-change"]);
        assert_eq!(install, ["--releasever", "16.1", "--no-refresh", "dup", "--force-resolution", "--allow-vendor-change"]);
    }
}
