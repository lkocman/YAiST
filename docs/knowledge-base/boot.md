# Boot: GRUB, BLS, EFI, Secure Boot

Boot problems (GRUB, UEFI, Secure Boot, emergency mode, dual boot) came up in 623 topics over the past two years, more than any other theme.

## Windows disappeared from the boot menu (or from UEFI) after installing openSUSE next to it

Windows was installed for EFI booting, but openSUSE was installed in legacy BIOS mode. The two don't work together. Boot the openSUSE installer in UEFI mode (check the firmware's boot mode and the USB stick entry marked UEFI) and install again in that mode, so it uses the same EFI system partition as Windows. Editing `/etc/grub.d/40_custom` did not help the person who asked. The answer names the cause; it does not list the reinstall steps. Seen on Leap 15.6.

In YAiST: not yet: it would need to detect the legacy/EFI mismatch and guide a reinstall. "Kernel and boot → Boot overview" shows the boot loader and boot options.

Threads: [Windows 11 / openSUSE dual boot, Windows invisible](https://forums.opensuse.org/t/181762)

Confidence: medium (accepted, answered by a moderator, asker confirmed, but Leap 15.6 and the thread only names the cause); reviewed: no

## VirtualBox says "VirtualBox can't operate in VMX root mode" after a kernel update

Kernel 6.12 turned on KVM's virtualization at load, which locks VirtualBox out (VERR_VMX_IN_VMX_ROOT_MODE). The fix people used is the kernel boot option `kvm.enable_virt_at_load=0`, added to the boot line (the thread edited `/etc/default/grub`). Reboot afterwards. It affects VirtualBox 7.1.4 and the kernel in Tumbleweed at the end of 2024; newer VirtualBox versions may not need it. Running VMs in KVM and VirtualBox at the same time is not possible with this option off for KVM.

In YAiST: helps: "Kernel and boot → Add boot option" with `kvm.enable_virt_at_load=0`. It takes a snapshot first and applies after a reboot.

Threads: [VirtualBox: cannot operate in VMX mode](https://forums.opensuse.org/t/181363)

Confidence: medium (accepted, Tumbleweed December 2024, regular member, no likes); reviewed: no

## The system drops to emergency mode: "Failed to mount /sysroot"

After read-only config files and a reboot, Leap 15.6 could not mount the root file system. The helpers asked for the `rdsosreport.txt` from the emergency shell (it can be uploaded with paste.opensuse.org) and suspected a failing SSD. In the end the owner saved the config files, bought a new SSD and reinstalled. Treat read-only file system errors followed by boot failures as a sign of disk trouble: back up first.

In YAiST: helps: "Troubleshoot → Collect logs logs (Won't boot) or boots slowly" gathers the boot errors; "Snapshots → Roll back" only helps if the disk is healthy. Not a fix.

Threads: [Failed to mount /sysroot, emergency mode](https://forums.opensuse.org/t/180906)

Confidence: low (accepted, but the answer is a thank-you after a reinstall; Leap 15.6); reviewed: no

## Boot hangs after a Tumbleweed update, journal says "system is tainted: unmerged bin"

The asker saw the hang after an update and found the "tainted: unmerged bin" message in the journal. What people tried: changing the splash/quiet kernel options (`splash=none`, removing `quiet`, adding `plymouth.enable=0`) so the real messages are visible. The thread does not show what fixed the hang itself, so this is open.

In YAiST: helps: "Kernel and boot → Add boot option" / "Remove a boot option" for these options; "Troubleshoot → Boot log" to read the log.

Threads: [System is tainted: unmerged bin, boot hangs](https://forums.opensuse.org/t/180790)

Confidence: low (accepted, but the answer only changes boot options and does not fix the hang); reviewed: no

## With two cloned drives, UEFI boots only one of them

Both drives had been cloned (Clonezilla) and so shared the same partition table ID (PTUUID) and file system UUIDs; UEFI could not tell them apart. Reinstalling did not change the PTUUID. The asker wiped the start of the disk (`dd if=/dev/zero of=/dev/sdb bs=1M`, stopped after a few seconds, which destroys all data on it), then reinstalled, which gave a new PTUUID. Never keep two cloned boot drives connected together. Leap 15.5 (end of life); the `dd` step is destructive.

In YAiST: not yet: it would need a check for duplicate disk IDs.

Threads: [UEFI chooses which drive to boot from](https://forums.opensuse.org/t/182168)

Confidence: low (asker's own answer, Leap 15.5 end of life, destructive step); reviewed: no

## Tumbleweed does not boot after an update: "Could not create MokListTrustedRT: Out of Resources"

After enrolling a MOK for a kernel module update, the machine (Secure Boot on) shut down with "Something has gone seriously wrong: import_mok_state() failed". The list of enrolled keys (MokList, about 100 KB) had grown: the NVIDIA driver as packaged by SUSE creates a certificate at install time and, apparently, does not always delete it on removal or update. The only fix found was deleting the MokList variable from the EFI shell; you must enroll the certificates again afterwards, for NVIDIA and any other Linux you dual boot. This is risky: do it only if you are comfortable with the EFI shell.

In YAiST: not yet: nothing manages Secure Boot keys.

Threads: [Unable to boot TW - Could not create MokListTrustedRT](https://forums.opensuse.org/t/181933)

Confidence: medium (accepted, asker confirmed, answer has 1 like, Tumbleweed January 2025; risky fix); reviewed: no

## Two cloned disks: only one of them boots

Clonezilla copies the disk GUID and the file system UUIDs, so UEFI cannot tell two cloned disks apart and always boots one. Two approaches worked (Leap 15.5): wipe the partition table of the copy and reinstall (the disk GUID changes), or randomise the GUIDs in `gdisk` (expert mode, `f`) and then change the new root file system UUID in `/etc/fstab`, the two `grub.cfg` files and the grub environment block (a shell script is in the thread). Caveat: both are risky, because a mistake leaves the disk unbootable, and the wipe destroys data. Never attach two identical clones at once.

In YAiST: not yet: changing disk and file system UUIDs.

Threads: [Understanding UEFI boot drives](https://forums.opensuse.org/t/182168), [How to change GUIDs on a cloned drive](https://forums.opensuse.org/t/182225)

Confidence: low (Leap 15.5 end of life, risky procedure, newer members, no likes); reviewed: no

## The EFI system partition fills up with systemd-boot (or grub2-bls) and snapper

With systemd-boot and grub2-bls every kernel and initrd lives on the EFI system partition (ESP), and snapshots can keep older kernels' entries alive, so an ESP sized for classic GRUB (100–500 MB) fills up until a kernel update fails. A moderator's advice: 1–2 GB for the ESP, 2–4 GB with Btrfs and snapshots. To free space now: remove kernels you no longer need, and look at the initrd size (in one thread they were almost four times as large on one machine as on another; removing and locking `plymouth` shrank them a lot, at the cost of the boot splash). With classic `grub2-efi` the kernels stay in `/boot` on the root filesystem and the ESP doesn't fill; a long-time member stays with it for that reason.

In YAiST: "Kernel and boot → Boot overview" shows the boot loader and warns when the ESP is nearly full; "Kernel and boot → Remove old kernels" frees space there.

Threads: [ESP filling up on systemd-boot + snapper? A field guide](https://forums.opensuse.org/t/197612)

Confidence: medium (not accepted; advice from moderators and experienced members, each with a like; Tumbleweed, December 2026); reviewed: no

## systemd-boot doesn't start the newest kernel by default

After a kernel update the boot menu kept pointing at an older kernel. At the systemd-boot menu, select the entry and press `d` to make it the default. One member's commands fixed it for the asker: `sdbootutil add-all-kernels`, then `sdbootutil set-default <entry>.conf` with an entry name from `sdbootutil list-kernels`. Normally the newest kernel becomes the default by itself; this happens now and then.

In YAiST: "Kernel and boot → Kernels" lists the entries and "Kernel and boot → Boot by default" sets one.

Threads: [Systemd bootloader does not default to most recent kernel](https://forums.opensuse.org/t/197609)

Confidence: medium (not accepted; the asker confirmed the sdbootutil commands worked; Tumbleweed, December 2026); reviewed: no
