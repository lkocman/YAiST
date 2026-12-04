# Disks, filesystems, encryption, mounting

Storage questions came up 403 times over the past two years: systems that stop in emergency mode, shares and RAID that do not mount, and boot menus that miss another system.

## The system stops in emergency mode: "Failed to mount /sysroot"

After config files had turned read-only, a Leap 15.6 machine failed to mount its root at boot and dropped to emergency mode (a dracut `rdsosreport.txt`). Helpers looked at the logs; the asker concluded the SSD was failing, bought a new one and reinstalled after saving the configuration. Read-only files followed by a failed mount point to a dying disk or filesystem errors, so back up what you can from a live system first.

In YAiST: Troubleshoot → Collect logs logs for "boot" gathers the evidence; repairing the disk is not yet.

Threads: [Failed to mount /sysroot enters emergency mode](https://forums.opensuse.org/t/180906)

Confidence: low (accepted, but the "fix" was replacing the SSD; Leap 15.6, 2024); reviewed: no

## After zypper dup, boot stops in emergency mode because a software RAID /home does not mount

A Tumbleweed system with an mdadm RAID 6 for /home halted at the start job for the filesystem after snapshot 20260217. What worked, with SELinux suspected: at the emergency prompt turn SELinux enforcement off for now, assemble the array, continue the boot with Ctrl-D, then roll back with snapper and reboot. The first boot afterwards is slow because SELinux relabels files.

```sh
setenforce 0
mdadm --assemble --scan
snapper list
snapper rollback <number>
```

`setenforce 0` weakens security until the next boot, so do not leave it that way. The cause was not found and no bug report was filed in the thread.

In YAiST: Snapshots → List snapshots and Roll back; SELinux → Set mode with *permissive* and *persistent* off, so enforcing comes back with the next boot (the action keeps the mode across reboots unless told not to).

Threads: [Mounting md raid fails after snapshot 20260217](https://forums.opensuse.org/t/191909)

Confidence: medium (accepted, answered by a newer member, asker not confirmed, Tumbleweed 2026; the cause is unknown); reviewed: no

## A Flatpak app says "No encryption support" and asks to use no encryption

Element from Flathub stopped starting with "Electron has detected that encryption is not available on your keyring gnome_libsecret". The app began using Electron's safeStorage, and the Flathub package needed permission to reach the secret service; the fix was a change in the Flathub package that adds that access. So the cure is a newer version of the Flatpak, not something in the system keyring. Updating the app (and, if it still fails, checking that a keyring such as gnome-keyring or KWallet is running) is the thing to try.

```sh
flatpak update
```

In YAiST: not yet: no action updates Flatpak apps (Packages → Install Flatpak app only installs).

Threads: [Flathub Element no encryption support error](https://forums.opensuse.org/t/187011)

Confidence: medium (accepted, asker confirmed, answerer has 1 like, Tumbleweed 2025; the thread links the packaging change rather than giving steps); reviewed: no

## Plasma tries to mount a network share (CIFS) at login and the journal shows errors

After a Plasma 6.4 update, `kded6` triggered an automount of a CIFS share on login, giving "CIFS: VFS: Error connecting to socket" and "Failed to mount /mnt/...". A moderator advised first finding out which kded6 module asks for the mount and reporting it to KDE rather than openSUSE. No fix is in the thread.

In YAiST: not yet: nothing manages mounts or automount units.

Threads: [Why is kded6 triggering an auto-mount-request on login?](https://forums.opensuse.org/t/186092)

Confidence: low (answered by a moderator, but only says where to report); reviewed: no

## Another distribution (CachyOS) is missing from the GRUB menu when the EFI partition is only 100 MB

The os-prober entry GRUB generated for the other system's btrfs root had the wrong kernel path: the other distribution's own GRUB had `/@/boot/vmlinuz...` and openSUSE's had `/boot/vmlinuz...`, missing the subvolume. The answer called it a bug in openSUSE's os-prober handling of btrfs and advised opening a bug report. The small EFI partition was not the cause.

In YAiST: Community → Report a problem prepares the Bugzilla report; Kernel and boot → Boot by default changes what boots first, but it cannot add a missing entry.

Threads: [Add cachy os to grub on 100Mb Efi-partition](https://forums.opensuse.org/t/188433)

Confidence: low (accepted, answerer a regular member, no fix, only a diagnosis); reviewed: no

## I reinstalled Leap 16 on a new NVMe drive and want to remove the old one. Will it still boot?

Device names (nvme0, nvme1) can swap between installer and runtime, so do not rely on them. A moderator advises running `blkid` as root to see the UUIDs, then comparing them with the entries in `/etc/fstab` and the boot setup before pulling the old disk.

```sh
sudo blkid
```

The thread does not say where the boot loader was installed; check the EFI partition is on the drive you keep.

In YAiST: "Kernel and boot → Boot overview" shows the boot loader and kernels.

Threads: [Installed on nvme0, renamed nvme1](https://forums.opensuse.org/t/196082)

Confidence: medium (accepted, answered by a moderator, asker confirmed, Leap 16 2026; lowered because the answer is brief and leaves the boot question open); reviewed: no
