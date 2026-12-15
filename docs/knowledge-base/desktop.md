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

## How do I switch from SDDM to the Plasma Login Manager, and back?

Since the end of November 2026 Tumbleweed ships the Plasma Login Manager (package `plasma6-login-manager`, service `plasmalogin.service`); Slowroll got it with its December sync. It is KDE's own login screen, a fork of SDDM, and it runs on Wayland only. Switching is optional: SDDM is not deprecated and stays in Tumbleweed. To switch, install the package and point `display-manager.service` at it; to go back, do the same for SDDM. Use `systemctl enable --force`, not `update-alternatives`: the old alternatives mechanism is what left several people at a text login. If the next boot still shows the old login screen or a text console, the leftover `display-manager-legacy.service` (from `xdm`) may be enabled; disable it.

```sh
sudo zypper in plasma6-login-manager
sudo systemctl enable --force plasmalogin.service
sudo reboot
# back to SDDM:
sudo systemctl enable --force sddm.service
```

Caveats: in December 2026 the Plasma Login Manager does not yet turn the screen off while nobody is logged in (planned for Plasma 6.9), has no user avatars or fast user switching, and its look is set in System Settings → Login Screen (SDDM themes don't apply; "Apply Plasma Settings" copies yours). Some laptops with AMD graphics got a black screen after typing the password; SDDM kept working there. Don't pull the package from `home:` repositories onto Slowroll; wait for the official one. Removing Xorg afterwards is optional and has its own catch (next answer).

In YAiST: not yet: no action switches the login manager. "Graphics → Graphics status" shows the session type (Wayland or X11); "Snapshots → Roll back" undoes a switch that left no login screen.

Threads: [Plasma-login-manager arrived. KDE without Xorg!](https://forums.opensuse.org/t/197479), [PLM assistance required](https://forums.opensuse.org/t/197636), [PLM on Slowroll](https://forums.opensuse.org/t/197635)

Confidence: medium (13 likes, from an experienced member, steps confirmed by moderators and by others who switched; not accepted; Tumbleweed and Slowroll, December 2026); reviewed: no

## I removed Xorg and SDDM, and the next `zypper dup` brings them back

After switching to the Plasma Login Manager some people removed `xorg-x11-*` and `sddm*`; the next big update reinstalled them, because patterns and recommended packages still pull them in. What stopped it was a package lock (`sudo zypper al 'xorg-x11-*' 'sddm*'`). Experienced members advise against the clean-up altogether: it frees about 50 MB, XWayland and many applications still need the X11 libraries (`libX11`, `libxcb`), the X11 session of other desktops (IceWM, older Xfce) disappears with the server, and a lock can block a later update. Keep a snapshot before removing desktop packages.

In YAiST: "Snapshots → Create snapshot" first; "Packages → Remove" removes packages (and those that depend on them), and "Snapshots → Roll back" brings a desktop back. Package locks are not yet an action.

Threads: [How to cleanup xorg](https://forums.opensuse.org/t/197690), [Plasma-login-manager arrived. KDE without Xorg!](https://forums.opensuse.org/t/197479)

Confidence: medium (not accepted; the advice has 7 likes from an experienced member; Tumbleweed, December 2026); reviewed: no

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
