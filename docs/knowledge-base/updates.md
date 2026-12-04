# Updates in general, PackageKit, offline updates

Update problems came up 183 times over the past two years, nearly all after `zypper dup` on Tumbleweed: broken drivers, solver conflicts and boots that fail.

## After zypper dup the NVIDIA driver no longer works (black screen)

New NVIDIA packages came in with a snapshot and the screen stayed black; one user with an RTX 5060 saw the same after a routine update. In April 2026 the fault was kernel 7.0.1 with NVIDIA 595.58.03, fixed in the 20260529 snapshot; the 2025 cases were bugs of the new driver version, tracked in Bugzilla. Roll back to the snapshot from before the update, keep the packages as they were, and update again when a fixed snapshot is out.

In YAiST: Snapshots → Roll back; Troubleshoot → Collect logs logs for "graphics" and Report a problem for Bugzilla.

Threads: [Black screen on Nvidia after updating to 20260428](https://forums.opensuse.org/t/193454), [Zypper update broke NVidia drivers](https://forums.opensuse.org/t/187944)

Confidence: medium (accepted, answers from regular members without likes, the fixes are specific snapshots); reviewed: no

## mpv or the browser cannot play H.264 video after an update: "libopenh264: Unable to create decoder"

After a Tumbleweed snapshot with a new ffmpeg, video from sites like Twitch gave a black screen and the error `[vd] Failed to initialize a decoder for codec 'h264'`, even with openh264 installed and reinstalled. What fixed it was enabling Packman and switching packages to its builds.

```sh
sudo zypper dup --allow-vendor-change
```

Review what zypper changes: this moves ffmpeg and related libraries to Packman's vendor. Run it with Packman enabled and priority set.

In YAiST: Gaming & media → Full codecs (Packman) does this with opi and snapshots first.

Threads: [Unable to play h264 video in mpv on latest Tumbleweed snapshot](https://forums.opensuse.org/t/186237)

Confidence: high (accepted, asker confirmed, answer has 2 likes, Tumbleweed 2025); reviewed: no

## Boot hangs after an update and the journal says "system is tainted: unmerged bin"

The tainted message itself is not the cause (the poster had a stray symlink under /usr/bin). The suggestion that the asker followed was to change the kernel command line: set `splash=none`, remove `quiet` and add `plymouth.enable=0`, so the splash screen does not hide what hangs. The asker confirmed, but the thread does not say how the hang was resolved.

In YAiST: Kernel and boot → Add boot option and Remove a boot option with a snapshot first.

Threads: [System is tainted : unmerged bin - boot hangs after update](https://forums.opensuse.org/t/180790)

Confidence: medium (accepted, asker confirmed, answerer a regular member with 1 like, December 2024; unclear what finally fixed it); reviewed: no

## zypper dup shows hundreds of problems and conflicts

A user chose "keep obsolete packages" for the first problem, so zypper locked many packages and listed a flood of conflicts. The real issue was one unmaintained package (`fcitx-qt6`): choosing the solution that removes it cleared nearly all of them. Read the first problem and pick the solution that deinstalls the old package, not the one that keeps it.

In YAiST: Packages → Remove then Packages → Update system.

Threads: [Stuck in a Problem Loop when Trying to Update to Tumbleweed Snapshot 20251013](https://forums.opensuse.org/t/188952)

Confidence: high (accepted, asker confirmed, answer has 5 likes, Tumbleweed October 2025); reviewed: no
