# Btrfs, snapper, disk space

Btrfs and snapper came up 146 times over the past two years, mostly as the way out of a bad Tumbleweed update: boot an older snapshot or kernel.

## The system freezes since a Tumbleweed snapshot with a new kernel

Since snapshot 20250123, which brought kernel 6.13, a user's mouse and keyboard froze while sound and video played on. Starting the older working kernel fixed it; the user then learned where the kernels are kept and kept the old one installed until choosing to remove it. Pick the older kernel in the GRUB menu (Advanced options), and make it the default if you want to stay on it.

In YAiST: Boot → Kernels and Set the default boot entry; Troubleshoot → Collect logs logs for "freeze" for a bug report.

Threads: [System freezing/crashing since snapshot 20250123-0](https://forums.opensuse.org/t/182567)

Confidence: medium (accepted, asker confirmed, answerer a newer member, Tumbleweed 2025; the thread is thin on commands); reviewed: no

## The Wayland session runs at 100% CPU after an update

Snapshot 20250522 made the Wayland session crawl; Plasma X11 worked. The Packman repository was providing graphics packages (Mesa). The moderator's advice: remove the full Packman repository and use only its Essentials part at lower priority, then install the Mesa packages from the main OSS repository.

```sh
sudo zypper ar -cfp 90 'https://ftp.gwdg.de/pub/linux/misc/packman/suse/openSUSE_Tumbleweed/Essentials/' packman-essentials
```

Remove the old Packman entry first (`zypper lr -d` to see it, `zypper rr <alias>` to remove it). Then install the Mesa packages from the OSS repository again, and check the list zypper shows.

In YAiST: Repositories → List repositories, Remove and Add by URL do the repository steps.

Threads: [100% CPU usage on Wayland. 20250522-0 snapshot](https://forums.opensuse.org/t/185218)

Confidence: high (accepted, answered by a moderator, Tumbleweed 2025; the asker did not confirm); reviewed: no

## The system will not boot after an update: how do I go back with snapper?

A Tumbleweed system dropped into emergency mode after an update, and once the root was usable a snapper rollback to an older snapshot brought it back.

```sh
sudo snapper list
sudo snapper rollback <number>
sudo reboot
```

The rollback takes effect at the next boot, and the current state stays available as a snapshot.

In YAiST: Snapshots → List snapshots snapshots and Roll back.

Threads: [Mounting md raid fails after snapshot 20260217](https://forums.opensuse.org/t/191909)

Confidence: medium (accepted, answerer a newer member, Tumbleweed 2026; rollback worked there after other steps); reviewed: no

## After a rollback, how do I keep a bad NVIDIA driver from coming back?

A user hit freezes and crashes with NVIDIA 580.76 when starting Steam games. What worked: roll back to a snapshot with the 570 drivers, reboot, lock the NVIDIA packages at the old version, and then update the rest.

```sh
sudo snapper rollback <number>
sudo reboot
sudo zypper addlock <the nvidia packages>
zypper ll
```

Remove the locks later with `zypper removelock` so you get driver and security updates again; locked packages can also block `zypper dup`.

In YAiST: Snapshots → Roll back; locking packages is not yet.

Threads: [Nvidia 580.76 drivers cause system freeze or app crash when launching steam games](https://forums.opensuse.org/t/187543)

Confidence: medium (accepted, answered by a newer member, Tumbleweed 2025; version-specific example); reviewed: no

## I cannot mount my btrfs root partition from a live system to back it up

A user wanted to mount the btrfs root (with snapshots and a separate /home) from a Knoppix live system and copied the disk with `dd` instead, which is slow and large. The thread did not find a working way to mount it; the poster decided to reinstall on ext4 or XFS. Treat it as open.

In YAiST: Snapshots → Create snapshot; mounting from a live system is not yet.

Threads: [Root Partition von Opensuse (btrfs): Lässt sich nicht mounten](https://forums.opensuse.org/t/193701)

Confidence: low (accepted, but no solution; German, 2026); reviewed: no
