# zypper update/dup failures

Updates that fail, stall or leave the system in a bad state came up in 412 topics over the past two years, mostly on Tumbleweed after `zypper dup`.

## What do I do when `zypper dup` after an update breaks the NVIDIA driver?

After a Tumbleweed update of the NVIDIA userspace packages (G06 series) a user's driver stopped working. The answer only links the bug report and explanations; no fix is given in the thread. Check that bug (bsc#1249235) before updating the driver packages again.

What people tried: waiting for the packaging bug to be resolved, as the reply links Bugzilla bug 1249235.

In YAiST: "Snapshots → Roll back" can return to the state before the update; "AI assistant → Set up" and "Gaming & media → Set up" install the NVIDIA driver but do not repair a broken one.

Threads: [Zypper update broke NVidia drivers](https://forums.opensuse.org/t/187944)

Confidence: low (accepted but answer is only a bug link, no likes, trust level 2, Tumbleweed 2025); reviewed: no

## Why does `zypper refresh` or `zypper dup` take minutes to refresh the repositories?

In spring 2026 refreshing became very slow for some people after the openSUSE CDN/mirror redirection changed, while package downloads stayed fast. The poster reports the problem was fixed on the server side a few days later (a forced refresh took about 20 seconds). If it is still slow, clean the cache and refresh, or use a fast mirror.

```sh
sudo zypper clean --all
sudo zypper refresh -f
```

In YAiST: "Packages → Clean caches" and "Repositories → Find a fast mirror" (then "Use a mirror"). To go back, "Repositories → Use openSUSE-repos".

Threads: [Zypper dup takes ages](https://forums.opensuse.org/t/193273)

Confidence: medium (accepted but by a regular member, no likes, asker did not confirm, Tumbleweed 2026; the fix was server side); reviewed: no

## Why did my fonts look wrong after a Tumbleweed `zypper dup` in June 2026?

A new fontconfig in the snapshot of 6 June 2026 broke how font families are matched. The maintainer pushed fontconfig 2.18.1, which reached Tumbleweed in snapshot 20260609. One small catch remains: if you have your own `fonts.conf`, change the binding in its edit element from "weak" to "strong". Update again, then check your own `fonts.conf`.

```sh
sudo zypper dup
```

In YAiST: "Packages → Update system".

Threads: [Broken fonts after June 6, 2026 zypper dup](https://forums.opensuse.org/t/194291)

Confidence: high (accepted, 3 likes, answered by the packager, Tumbleweed 2026, asker confirmed); reviewed: no

## Why does `zypper dup` report "nothing provides libSvtAv1Enc.so.3" with Packman?

The Packman repository's ffmpeg libraries (libavcodec60) were built against a version of SVT-AV1 that the main repository no longer has, so the solver reports problems. The answer says to stop using Packman and use Flatpak apps for codecs, which avoids the conflict. The other way is to wait until Packman catches up. Switching vendor back to openSUSE's own packages is the safe direction; this is the one opinion in the thread, but it does solve the conflict.

In YAiST: fixes: "Packages → Switch to openSUSE's packages" (or "Gaming & media → Codecs back to openSUSE"): a snapshot, then `zypper dup --from` each openSUSE repository `--allow-vendor-change`, and Packman disabled; "Packages → Packages from other vendors" shows what comes from Packman first. "Snapshots → Roll back" can undo an earlier "Packman codecs" run instead.

Threads: [Zypper dup issue with libSvtAv1Enc](https://forums.opensuse.org/t/195230)

Confidence: medium (accepted, trust level 3, Tumbleweed 2026; lowered because the answer is advice to avoid Packman, not a repair); reviewed: no

## My Tumbleweed does not boot after `zypper dup` (black screen, blinking cursor). What now?

In September 2025 a bad update (bug 1250513, wrong gdm/dynamic user configuration when upgrading from 15.x) left a laptop at a black screen with a cursor. Boot an older snapshot from the GRUB menu that works (the one from the day before did), and wait for the bug to be resolved before running `zypper dup` again. The snapshot directly before the update failed in that report too, so try several.

In YAiST: "Snapshots → List snapshots" and "Snapshots → Roll back" (after a reboot into a working snapshot); "Troubleshoot → Collect logs logs (Won't boot)" (collect) for a bug report.

Threads: [After zypper dup TW not booting](https://forums.opensuse.org/t/188378)

Confidence: medium (accepted, asker confirmed, trust level 2, Tumbleweed 2025; the fix is "wait for the bug"); reviewed: no

## An rsync copy of the root filesystem misses files changed by zypper dup

Some updated files keep the same size and modification time, so `rsync` skips them. Compare with `--checksum` to find the differences. A fix upstream is being worked on (reproducible-builds macros in rpm-config-SUSE). Until then use `--checksum` for such copies, or for a btrfs system snapshots.

```sh
rsync -ax -HAX --checksum --delete --devices --sparse / /mnt/altroot/
```

In YAiST: Snapshots → Create snapshot for a rollback point; copying the system is not yet.

Threads: [Can't trust normal rsync of root because zypper dup may not change file dates](https://forums.opensuse.org/t/184408)

Confidence: medium (accepted, asker confirmed, answer has 1 like, Tumbleweed April 2025; the upstream change was still a pull request); reviewed: no
