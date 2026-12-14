# NVIDIA drivers

NVIDIA problems are the most common hardware topic on the forum: 434 topics over the past two years, mostly on Tumbleweed right after a kernel or driver update.

## The screen goes black or the desktop is gone after a kernel or NVIDIA update

On Tumbleweed a new kernel (6.18 in December 2025, 7.0 in April 2026) can arrive before the matching NVIDIA kernel module works with it. The usual symptom is a black screen as soon as the nvidia module loads, or a system that no longer reaches the desktop. What helped: boot the previous kernel from the GRUB menu (Advanced options) or roll back to the snapshot from before the update, hold off on further updates, then update again once a fixed driver (`nvidia-open-driver-G06-signed-kmp-default`) or snapshot is out. One thread was fixed in the 20260529 snapshot, another by driver 580.119.02.

In YAiST: "Graphics → Graphics status" tells whether the running kernel has no NVIDIA module; "Snapshots → Roll back" (roll back to the snapshot "before ..." the update), "Kernel and boot → Kernels" and "Kernel and boot → Boot by default" to start the older kernel, "Packages → Update system" once the fix is out.

Threads: [Black screen after 20260428](https://forums.opensuse.org/t/193454), [Drivers after kernel update to 6.18](https://forums.opensuse.org/t/190209)

Confidence: medium (accepted, answered by regular members, no likes, Tumbleweed 2025-2026; each fix was tied to a specific snapshot); reviewed: no

## zypper says "File './x86_64/nvidia-gl-G06-....rpm' not found on medium 'https://download.nvidia.com/opensuse/tumbleweed'"

NVIDIA's repository was being refreshed and its metadata listed files that were not there yet; the bug was filed (bsc#1239781) and the repository repaired within days. What fixed it: wait and refresh again; clearing the caches avoids reusing broken metadata.

```sh
sudo zypper clean --all
sudo zypper refresh
```

Caveat: the same error shows up whenever the repository is mid-update, so a retry the next day is normal.

In YAiST: "Packages → Clean caches" (fixes), then "Packages → Update system".

Threads: [nvidia-gl-G06 missing](https://forums.opensuse.org/t/183578)

Confidence: medium (accepted, answered by a moderator, 3 likes, but a transient 2025 repository problem); reviewed: no

## The second monitor or suspend stopped working with the 570 driver

Early 2025 reports: with the 570 driver on Tumbleweed the second screen was not detected, or the computer could not suspend and resume. What people did: go back to the 550 production driver and lock it so updates do not replace it. One user solved a suspend problem on a GTX 1050 Ti this way; another used suse-prime, which made things worse. The details are in a linked thread and are specific to that driver generation. Today's drivers (580 and newer) are a different situation, so try the current driver first.

In YAiST: "Graphics → Hold driver version" keeps the driver at its version (a zypper lock) and "Release driver version" undoes it; downgrading to an older one is not yet. "Troubleshoot → Collect logs (suspend)" gathers the logs for a bug report.

Threads: [Nvidia not working](https://forums.opensuse.org/t/182858), [NVIDIA and suspend](https://forums.opensuse.org/t/182545)

Confidence: low (old 570-era workaround, one-line answers, no likes); reviewed: no

## NVIDIA packages are missing, conflict or have different versions

What people tried: on Tumbleweed, `zypper install-new-recommends --repo repo-non-free` installed the driver but the laptop kept using the AMD GPU (a hybrid-graphics problem, not solved there); a manual install of the whole package list failed with conflicts between the "open" and the proprietary driver and with `nothing provides 'libcrypto.so.1.1()(64bit)'`. On Leap 15.6 (end of life since 2026) the packages in the repository were at different versions. The answer there: the open driver stays at the last version, and to move to a newer one choose the proprietary driver with the meta packages `nvidia-driver-G06-kmp-meta` and `nvidia-userspace-meta-G06`, so all parts match; and do not run an end-of-life release in production. The first two threads have no clear fix.

In YAiST: "Graphics → Set up driver" installs the NVIDIA drivers for the detected card; "AI assistant → Set up" does the same for the local assistant. "Graphics → Graphics status" checks the driver: kernel module missing for the running kernel, versions that do not match, a Secure Boot key waiting to be enrolled.

Threads: [Tumbleweed install with Nvidia](https://forums.opensuse.org/t/182513), [NVIDIA driver maintenance on 15.6](https://forums.opensuse.org/t/193989)

Confidence: low (mixed: one thread unresolved, the other on an end-of-life release); reviewed: no

## Flatpak apps stopped working after an NVIDIA driver update

The Flatpak runtime brings its own NVIDIA userspace, and Flathub had 580.126.09 while the system had 580.126.18, so apps using the GPU failed. The answer says only that Flathub was having publishing problems at that moment. What people tried: wait until Flathub publishes the matching version and run `flatpak update`.

In YAiST: not yet: updating Flatpak apps.

Threads: [Nvidia update broke flatpak apps](https://forums.opensuse.org/t/191947)

Confidence: low (the answer names a cause but gives no fix, no likes); reviewed: no

## After a rollback, how do I keep a bad NVIDIA driver from coming back?

A user hit freezes and crashes with NVIDIA 580.76 when starting Steam games. What worked: roll back to a snapshot with the 570 drivers, reboot, lock the NVIDIA packages at the old version, and then update the rest.

```sh
sudo snapper rollback <number>
sudo reboot
sudo zypper addlock <the nvidia packages>
zypper ll
```

Remove the locks later with `zypper removelock` so you get driver and security updates again; locked packages can also block `zypper dup`.

In YAiST: Snapshots → Roll back; Graphics → Hold driver version locks the NVIDIA driver packages.

Threads: [Nvidia 580.76 drivers cause system freeze or app crash when launching steam games](https://forums.opensuse.org/t/187543)

Confidence: medium (accepted, answered by a newer member, Tumbleweed 2025; version-specific example); reviewed: no

## An NVIDIA update (Leap 16.1, 620.73) is held back, or its kernel module isn't available yet

The user-space packages come straight from NVIDIA's repository, while the kernel module (`nvidia-open-driver-G07-signed-kmp-*`) goes through openSUSE's build and QA first, so for a few days the versions differ. With the meta packages (`nvidia-userspace-meta-G07` and the kmp meta package) zypper holds the update back ("will NOT be installed") until both match: that is expected, just wait. Installing the newer user-space packages by hand gives a driver that doesn't load and no graphical login. For going back to an older branch (620 to 595) the thread gave no tested steps.

In YAiST: "Graphics → Graphics status" says when the kernel module and the user-space versions don't match; "Graphics → Hold driver version" keeps a working driver until you release it.

Threads: [620.73 nvidia-open-driver-G07-signed-kmp-default not available](https://forums.opensuse.org/t/197541), [NVidia zypper upgrade question](https://forums.opensuse.org/t/197554), [How to downgrade nvidia from 620 to 595](https://forums.opensuse.org/t/197575)

Confidence: medium (accepted, from newer members; Leap 16.1, December 2026); reviewed: no
