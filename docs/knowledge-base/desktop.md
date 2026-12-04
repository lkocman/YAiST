# Desktop: Plasma, GNOME, Wayland/X11

Desktop questions are the biggest group on the forum: 1,102 topics over the past two years, mostly black screens after updates, NVIDIA trouble and login problems on Tumbleweed.

## The screen stays black after an update with an NVIDIA card (X11 and Wayland)

A new NVIDIA driver (or the kernel it was built for) did not work with the card: the system boots, but the screen turns black once the NVIDIA module loads. In early 2025 going back from driver 570 to 550 helped; in April 2026 the combination of kernel 7.0.1 and NVIDIA open module 595.58.03 failed, and a later snapshot (20260529) fixed it. Reports say to boot a snapshot from before the update (or roll back with snapper), keep the kernel and NVIDIA packages as they were, and update again when a newer snapshot has the fix. The threads from 2025 do not spell out the downgrade steps.

In YAiST: Snapshots → Roll back; Kernel and boot → Boot by default for an older kernel; Troubleshoot → Collect logs logs for "graphics" for a bug report.

Threads: [Black screen after Nvidia 570.86.16](https://forums.opensuse.org/t/182283), [Black screen on Nvidia after 20260428](https://forums.opensuse.org/t/193454)

Confidence: medium (accepted, answered by regular members without likes, fix was a later snapshot or a downgrade without steps); reviewed: no

## I get a black screen with only a mouse cursor on KDE Plasma (X11 and Wayland)

The Plasma session itself can be broken, for example by a damaged user profile, while the system boots fine. The helper suggested, from a text console (init 3), creating a new test user and seeing if the desktop works there, then for the old user removing `~/.cache` and renaming `~/.config/plasma-org.kde.plasma.desktop-appletsrc`. The asker came back satisfied, but the thread does not say which step fixed it, so treat it as the first things to try. Rename rather than delete, so you can put the files back.

```sh
mv ~/.config/plasma-org.kde.plasma.desktop-appletsrc ~/.config/plasma-org.kde.plasma.desktop-appletsrc.old
```

In YAiST: Users → Add user (to test with a clean profile); the file steps are not yet: no action resets a desktop profile.

Threads: [Black screen with cursor (X11 and Wayland, KDE Plasma)](https://forums.opensuse.org/t/180805)

Confidence: medium (accepted, answered by a moderator, Tumbleweed 2024; lowered because the thread does not say which step helped); reviewed: no

## Where is the Plasma Login Manager after the Plasma 6.6 update?

In February 2026 Tumbleweed got Plasma 6.6, but the new Plasma Login Manager (the replacement for SDDM) was not packaged yet: the package in the build service failed to build with missing users and groups. SDDM stays the login manager until the package ships; check the forum thread for the current state, as this may have changed since.

In YAiST: Packages → Search shows whether it is available now.

Threads: [Plasma Login Manager - Missing Package?](https://forums.opensuse.org/t/191875)

Confidence: medium (accepted, answered by a moderator with 3 likes, but time-bound: only true in February 2026); reviewed: no

## How do I find out which GPU Wayland uses on a laptop with two GPUs?

On a laptop with integrated and NVIDIA or AMD graphics, the Wayland compositor (KWin in Plasma) decides which GPU is the primary one; there is no setting in Wayland itself, and the compositor's logs are where to look. A KWin change added a heuristic for picking the primary GPU, so behaviour differs by Plasma version. The thread does not give a way to force the choice.

In YAiST: AI assistant → Assistant readiness lists the GPUs and switcheroo state; choosing the compositor's GPU is not yet: it would need a KWin setting.

Threads: [How to find out on which card Wayland runs?](https://forums.opensuse.org/t/182574)

Confidence: low (answered by the asker, not confirmed, Slowroll); reviewed: no

## The system will not suspend or resume, or the SDDM greeter crashes after suspend, with an NVIDIA card

Both threads involve the NVIDIA driver. One user fixed suspend and resume by going back from driver 570 to 550. For the sddm-greeter crash ("Failed to initialize graphics backend for OpenGL", the greeter dumping core, worked around with `sudo systemctl restart sddm.service` on a text console), the reported cure was the NVIDIA module option `NVreg_PreserveVideoMemoryAllocations=1`; the thread does not say where it was set, so use NVIDIA's documentation for the openSUSE way.

```sh
sudo systemctl restart sddm.service
```

In YAiST: Troubleshoot → Collect logs logs for "suspend" for a bug report; setting the module option is not yet: no action edits modprobe options.

Threads: [I am going Crazy with NVIDIA and Suspend](https://forums.opensuse.org/t/182545), [SDDM Greeter Crashes on Startup](https://forums.opensuse.org/t/184692)

Confidence: medium (accepted, asker confirmed, answers from regular members with no likes, Tumbleweed 2025); reviewed: no
