# Server services: mail, web, DNS, directory

Cron, databases, directory and mail services came up in 98 topics over the past two years, many about Leap 16 changes.

## Weekly cron scripts in `/etc/cron.weekly` are not executed on Leap 16

The cron service runs, but nothing happens. SUSE's cron uses `run-parts`, which ignores files with a dot in the name, such as `1-backup.sh`. Rename the script without the extension and test what would run:

```sh
run-parts --test --debug /etc/cron.weekly
```

Systemd timers are the modern alternative to cron.

In YAiST: not yet.

Threads: [Leap 16 and cron](https://forums.opensuse.org/t/189163)

Confidence: medium (accepted, 1 like, asker confirmed, Leap 16 2025, trust level 2); reviewed: no

## autofs with sssd: indirect maps fail on Leap 16.0

autofs reads the master map through sssd but reverts to LDAP for the indirect map, and `lookup_ldap.so` is no longer shipped in 16.0. A moderator suggests making the master map entry name only the map (`auto.fs4 --ghost` instead of a long `nisMapName=...` DN) so autofs asks SSSD for it. Check that SSSD resolves both maps:

```sh
getent automount auto2.master
getent automount auto.fs4
```

In YAiST: not yet.

Threads: [Leap 16.0: Indirect automount maps and sssd](https://forums.opensuse.org/t/188427)

Confidence: high (accepted, answered by a moderator who is a leader, asker confirmed, Leap 16.0, 2025); reviewed: no

## Kontact/KMail stopped working: Akonadi blocked after a MariaDB update (Leap 16)

Akonadi would not start after MariaDB 11.8.6.160000.1.1. Downgrading to 11.8.5.160000.3.1 made KMail work, and the update 11.8.6.160000.2.1 later fixed it officially: update again and remove any version lock you added.

In YAiST: "Packages → Update system" for the fixed update; "Snapshots → Roll back" if you need the previous state.

Threads: [Akonadi blocked by MariaDB update](https://forums.opensuse.org/t/193441)

Confidence: medium (accepted, asker confirmed, Leap 16 2026, trust level 2); reviewed: no

## MariaDB will not start after installing it ("Control process exited, status=1/FAILURE")

The user reinstalled MariaDB and it still failed. They later found that an `/etc/fstab` edit for a NAS share had left the filesystem read-only, which they only solved by reinstalling the whole system. If a service will not start, check that the filesystem is writable and the journal.

What people tried: removing and reinstalling the package, then a full reinstall. A read-only root filesystem may be the cause; confirm with `mount | grep ' / '`.

In YAiST: "Troubleshoot → Collect logs logs (Won't boot)" and "Troubleshoot → Health check" show failed services and disk problems.

Threads: [MariaDB startet nicht nach Neuinstallation](https://forums.opensuse.org/t/191264)

Confidence: low (accepted by the asker, trust level 1, answer is a reinstall; German thread, Tumbleweed 2026); reviewed: no

## I reinstalled Leap 16 on a new NVMe drive and want to remove the old one. Will it still boot?

Device names (nvme0, nvme1) can swap between installer and runtime, so do not rely on them. A moderator advises running `blkid` as root to see the UUIDs, then comparing them with the entries in `/etc/fstab` and the boot setup before pulling the old disk.

```sh
sudo blkid
```

The thread does not say where the boot loader was installed; check the EFI partition is on the drive you keep.

In YAiST: "Boot → Boot overview" shows the boot loader and kernels.

Threads: [Installed on nvme0, renamed nvme1](https://forums.opensuse.org/t/196082)

Confidence: medium (accepted, answered by a moderator, asker confirmed, Leap 16 2026; lowered because the answer is brief and leaves the boot question open); reviewed: no

## Why does my cron job write no log, or how do I power off on a schedule?

A root crontab line `50 21 * * * /sbin/shutdown -h now >> /tmp/shutdown_cron.log 2>&1` produced no log. The reply was simply to use `systemctl poweroff` in the job. It does not explain the missing log.

What people tried: `systemctl poweroff` in place of `/sbin/shutdown`.

In YAiST: not yet.

Threads: [Cronjob with log](https://forums.opensuse.org/t/182773)

Confidence: low (accepted, trust level 3 and staff but the answer does not address the log, Tumbleweed 2025); reviewed: no
