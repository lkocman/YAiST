# Displays: monitors, resolution, scaling

Screen problems (wrong resolution, second monitors, flicker, NVIDIA after updates) came up in 176 topics over the past two years.

## The screen is stuck at 1024x768 after upgrading Leap 15.5 to 15.6 with an NVIDIA card

The NVIDIA packages of the old release (including CUDA) did not match the new system, and removing them to fall back to nouveau did not give 1920x1080 either. The answer: open YaST Software, search for `nvidia`, mark every NVIDIA package for update (right-click, Update), apply and reboot. Also: do not log in to the graphical desktop as root. Leap 15.6, German-language thread.

In YAiST: helps: "Graphics → Set up driver" installs the matching driver for the detected GPU, and "Graphics → Graphics status" says whether nomodeset is still on; "Packages → Update system".

Threads: [Leap 15.6: resolution only 1024x768](https://forums.opensuse.org/t/181997)

Confidence: medium (accepted, answered by a moderator, asker confirmed, but Leap 15.6 and YaST-specific); reviewed: no

## Plasma 6.8 on Wayland flickers when moving the mouse (nouveau)

With two monitors on an NVIDIA Quadro K4200 using nouveau, the screen under the pointer flickered or went black after a Tumbleweed update. The asker's own workaround is a file `~/.config/environment.d/99_noflick.conf` with:

```sh
KWIN_USE_BUFFER_AGE=0
KWIN_DRM_FORCE_GL_FINISH_PRESENT=1
KWIN_FORCE_SW_CURSOR=1
```

Log out and in again. It is tracked in KDE bug 527328. Tumbleweed, October 2026.

In YAiST: not yet: no action writes session environment variables.

Threads: [Plasma 6.8 screen flickering when moving mouse](https://forums.opensuse.org/t/196641)

Confidence: low (asker's own workaround, not confirmed by others, nouveau-specific); reviewed: no

## The external monitor stopped working after a Tumbleweed update (NVIDIA)

After snapshot 20250211 (kernel 6.13) the external monitor of a laptop with NVIDIA graphics showed nothing. What worked: roll back to the snapshot from before the update and boot the previous kernel (6.11), which still worked; the asker then waited for later updates. Keep an older kernel installed for this.

In YAiST: fixes (as a way back): "Snapshots → Roll back" to the snapshot before the update, and "Kernel and boot → Boot by default" to choose the older kernel.

Threads: [Second monitor stopped working after update 20250211](https://forums.opensuse.org/t/182626)

Confidence: medium (accepted, asker confirmed, 1 like; it is a way back, not a cure, and one snapshot only); reviewed: no

## Can I power on a laptop with the lid closed and use only external monitors?

Not on most laptops. The firmware of consumer models does not start from the power button with the lid closed; Lenovo says only business-class laptops support it. Plasma can already turn the built-in screen off when the lid closes (Power settings), but the machine has to be started with the lid open.

In YAiST: explains only (hardware limit).

Threads: [Boot laptop with closed lid, using external monitors](https://forums.opensuse.org/t/183228)

Confidence: high (accepted, 3 likes, asker confirmed, a hardware limit that does not depend on the release); reviewed: no

## How do I reset the monitor settings of Plasma 6 on Wayland when the second monitor freezes the screen?

The asker's two monitors together exceeded what the AMD GPU could drive, and the old KScreen files (`~/.local/share/kscreen/`, `kscreenrc`) held nothing. Staff only noted that with Plasma 6 on Wayland KScreen is part of KWin, so the settings are not in a separate place. The problem went away after the configuration was written again; no explicit reset command is given. Open.

In YAiST: not yet: no display settings.

Threads: [How to reset second monitor settings (Plasma 6 + Wayland)](https://forums.opensuse.org/t/188394)

Confidence: low (the answer explains but gives no reset steps; asker did not confirm); reviewed: no
