//! Whether the root filesystem can be rolled back: snapper installed, its
//! configuration for `/`, and a filesystem it can snapshot. Read without
//! root (a `stat` and /proc/self/mounts), so clients can tell before asking
//! for a password, and yaist-helper checks the same before it runs snapper
//! or an upgrade.

use std::path::Path;

pub const SNAPPER: &str = "/usr/bin/snapper";
pub const ROOT_CONFIG: &str = "/etc/snapper/configs/root";

/// Where to set snapshots up, for messages.
pub const SET_UP_HINT: &str = "Snapshots → Set up snapshots (snapshots.set_up)";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Readiness {
    /// Immutable: every change goes into a new snapshot, the running one
    /// stays as it is.
    Transactional,
    /// snapper and its root configuration are there.
    Ready,
    /// The root filesystem is btrfs, but snapper isn't installed or has no
    /// configuration for it: it can be set up.
    CanSetUp { snapper: bool, config: bool },
    /// The root filesystem (its type here) can't be snapshotted.
    Unavailable(String),
}

impl Readiness {
    /// This system, now.
    pub fn detect(transactional: bool) -> Self {
        let mounts = std::fs::read_to_string("/proc/self/mounts").unwrap_or_default();
        Self::from_facts(transactional, Path::new(SNAPPER).exists(), Path::new(ROOT_CONFIG).exists(), &root_fs_type(&mounts))
    }

    pub fn from_facts(transactional: bool, snapper: bool, config: bool, root_fs: &str) -> Self {
        if transactional {
            Readiness::Transactional
        } else if snapper && config {
            // Whatever the filesystem: snapper also works on LVM thin volumes.
            Readiness::Ready
        } else if root_fs == "btrfs" {
            Readiness::CanSetUp { snapper, config }
        } else {
            Readiness::Unavailable(if root_fs.is_empty() { "unknown".into() } else { root_fs.to_owned() })
        }
    }

    /// A change can be undone by booting an earlier snapshot.
    pub fn can_roll_back(&self) -> bool {
        matches!(self, Readiness::Transactional | Readiness::Ready)
    }

    /// One word for the state: on, off or unavailable.
    pub fn label(&self) -> &'static str {
        match self {
            Readiness::Transactional | Readiness::Ready => "on",
            Readiness::CanSetUp { .. } => "off",
            Readiness::Unavailable(_) => "unavailable",
        }
    }

    /// What it means, in plain words.
    pub fn summary(&self) -> String {
        match self {
            Readiness::Transactional => "This immutable system makes every change in a new snapshot; the running one stays as it was.".into(),
            Readiness::Ready => "Snapper takes snapshots of the system (before and after every software change), so you can boot an earlier state when something breaks.".into(),
            Readiness::CanSetUp { snapper, .. } => format!(
                "Snapshots are off: {}. Without them a failed update or upgrade can't be undone. They can be set up: the system is on btrfs.",
                if *snapper { "snapper has no configuration for the root filesystem" } else { "snapper is not installed" }
            ),
            Readiness::Unavailable(fs) => format!(
                "The root filesystem is {fs}, not btrfs: snapper can't take snapshots of it, so a failed upgrade can't be rolled back. Keep a backup of your data."
            ),
        }
    }

    /// Why an upgrade that would change the system in place can't be rolled
    /// back, and what to do; `None` when it can.
    pub fn upgrade_problem(&self) -> Option<String> {
        match self {
            Readiness::Transactional | Readiness::Ready => None,
            Readiness::CanSetUp { snapper, .. } => Some(format!(
                "snapshots are not set up ({}), so there would be no snapshot to roll back to if the upgrade goes wrong. \
Set them up first: {SET_UP_HINT}. To upgrade without a snapshot anyway, say so with without_snapshot=true",
                if *snapper { "snapper has no configuration for /" } else { "snapper is not installed" }
            )),
            Readiness::Unavailable(fs) => Some(format!(
                "the root filesystem is {fs}, not btrfs: no snapshot can be taken, so there is no way back if the upgrade goes wrong. \
Back up your data first, then upgrade with without_snapshot=true"
            )),
        }
    }
}

/// Why snapper can't be run here (not installed, or no root
/// configuration), in plain words; `None` when it can.
pub fn snapper_unusable() -> Option<String> {
    let mounts = std::fs::read_to_string("/proc/self/mounts").unwrap_or_default();
    snapper_unusable_from(Path::new(SNAPPER).exists(), Path::new(ROOT_CONFIG).exists(), &root_fs_type(&mounts))
}

pub fn snapper_unusable_from(snapper: bool, config: bool, root_fs: &str) -> Option<String> {
    if snapper && config {
        return None;
    }
    let what = if snapper { "snapper has no configuration for the root filesystem" } else { "snapper is not installed" };
    Some(if root_fs == "btrfs" {
        format!("snapshots are not set up on this system ({what}). Set them up first: {SET_UP_HINT}")
    } else {
        format!(
            "snapshots are not available on this system ({what}, and the root filesystem is {}, not btrfs, so snapper can't take snapshots of it)",
            if root_fs.is_empty() { "unknown" } else { root_fs }
        )
    })
}

/// The boot loader, as the installer recorded it (`LOADER_TYPE` in
/// /etc/sysconfig/bootloader: grub2, grub2-efi, grub2-bls, systemd-boot);
/// empty when unknown.
pub fn loader_type() -> String {
    loader_from(&std::fs::read_to_string("/etc/sysconfig/bootloader").unwrap_or_default())
}

pub fn loader_from(sysconfig: &str) -> String {
    sysconfig.lines().find_map(|l| l.trim().strip_prefix("LOADER_TYPE=")).unwrap_or("").trim().trim_matches('"').to_owned()
}

/// What setting snapshots up installs: snapper, its zypper plugin (a
/// snapshot before and after every zypper run) and, where GRUB reads its
/// menu from grub.cfg, the plugin that lists snapshots there. grub2-bls
/// and systemd-boot get their snapshot entries from sdbootutil instead.
pub fn setup_packages(loader: &str) -> Vec<&'static str> {
    let mut p = vec!["snapper", "snapper-zypp-plugin"];
    if matches!(loader, "grub2" | "grub2-efi") {
        p.push("grub2-snapper-plugin");
    }
    p
}

/// The type of the filesystem mounted at `/` in a mounts table
/// (/proc/self/mounts); the last mount there is the one in use.
pub fn root_fs_type(mounts: &str) -> String {
    mounts
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            (f.len() > 2 && f[1] == "/").then(|| f[2].to_owned())
        })
        .next_back()
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readiness_from_what_is_there() {
        assert_eq!(Readiness::from_facts(true, false, false, "btrfs"), Readiness::Transactional);
        assert_eq!(Readiness::from_facts(false, true, true, "btrfs"), Readiness::Ready);
        // snapper on LVM thin: configured is configured.
        assert_eq!(Readiness::from_facts(false, true, true, "ext4"), Readiness::Ready);
        assert_eq!(Readiness::from_facts(false, false, false, "btrfs"), Readiness::CanSetUp { snapper: false, config: false });
        // Removed snapper leaves the config it created behind.
        assert_eq!(Readiness::from_facts(false, false, true, "btrfs"), Readiness::CanSetUp { snapper: false, config: true });
        assert_eq!(Readiness::from_facts(false, true, false, "btrfs"), Readiness::CanSetUp { snapper: true, config: false });
        assert_eq!(Readiness::from_facts(false, false, false, "xfs"), Readiness::Unavailable("xfs".into()));
        assert_eq!(Readiness::from_facts(false, true, false, "ext4"), Readiness::Unavailable("ext4".into()));
        assert_eq!(Readiness::from_facts(false, false, false, ""), Readiness::Unavailable("unknown".into()));
    }

    #[test]
    fn only_snapshots_make_an_upgrade_safe() {
        assert!(Readiness::Transactional.upgrade_problem().is_none());
        assert!(Readiness::Ready.upgrade_problem().is_none());
        let off = Readiness::CanSetUp { snapper: false, config: false }.upgrade_problem().unwrap();
        assert!(off.contains("snapper is not installed") && off.contains("snapshots.set_up") && off.contains("without_snapshot"), "{off}");
        let ext4 = Readiness::Unavailable("ext4".into()).upgrade_problem().unwrap();
        assert!(ext4.contains("ext4, not btrfs") && ext4.contains("Back up"), "{ext4}");
        assert_eq!(Readiness::Ready.label(), "on");
        assert_eq!(Readiness::CanSetUp { snapper: true, config: false }.label(), "off");
    }

    #[test]
    fn snapper_runs_only_when_set_up() {
        assert_eq!(snapper_unusable_from(true, true, "btrfs"), None);
        let missing = snapper_unusable_from(false, false, "btrfs").unwrap();
        assert!(missing.contains("snapper is not installed") && missing.contains("Set up snapshots"), "{missing}");
        let no_config = snapper_unusable_from(true, false, "btrfs").unwrap();
        assert!(no_config.contains("no configuration"), "{no_config}");
        let ext4 = snapper_unusable_from(false, false, "ext4").unwrap();
        assert!(ext4.contains("ext4, not btrfs") && !ext4.contains("Set up snapshots"), "{ext4}");
    }

    #[test]
    fn what_setting_up_installs() {
        assert_eq!(loader_from("## Path: System/Bootloader\nLOADER_TYPE=\"grub2-efi\"\nSECURE_BOOT=\"yes\"\n"), "grub2-efi");
        assert_eq!(loader_from(""), "");
        assert_eq!(setup_packages("grub2-efi"), ["snapper", "snapper-zypp-plugin", "grub2-snapper-plugin"]);
        assert_eq!(setup_packages("grub2"), ["snapper", "snapper-zypp-plugin", "grub2-snapper-plugin"]);
        assert_eq!(setup_packages("systemd-boot"), ["snapper", "snapper-zypp-plugin"]);
        assert_eq!(setup_packages("grub2-bls"), ["snapper", "snapper-zypp-plugin"]);
    }

    #[test]
    fn root_filesystem_type() {
        let mounts = "/dev/nvme0n1p2 / btrfs rw,relatime,subvol=/@/.snapshots/1/snapshot 0 0\n\
proc /proc proc rw 0 0\n/dev/nvme0n1p2 /.snapshots btrfs rw,subvol=/@/.snapshots 0 0\n";
        assert_eq!(root_fs_type(mounts), "btrfs");
        // A container: overlay over whatever the host has.
        assert_eq!(root_fs_type("overlay / overlay rw,lowerdir=/a 0 0\n"), "overlay");
        // rootfs first, the real root mounted over it.
        assert_eq!(root_fs_type("rootfs / rootfs rw 0 0\n/dev/sda2 / ext4 rw 0 0\n"), "ext4");
        assert_eq!(root_fs_type(""), "");
    }
}
