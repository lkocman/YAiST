# Login screen and session

Problems at the graphical login (black screen, no login screen, text console only) came up in 122 topics over the past two years, often right after an update.

## After an update the login screen never appears (black screen, cursor) on Tumbleweed

Causes differ by update. In December 2024 the new `xorg-x11-server` made `sddm-greeter-qt6` crash and take X down: the fix arrived in snapshot 20241209 (bsc#1234301), and in the meantime the user rolled back and updated everything except the `xorg-x11-server*` packages. If the journal shows an SDDM or GDM crash, search for the matching bug before changing settings, and check `journalctl -u sddm`.

In YAiST: "Snapshots → Roll back", "Troubleshoot → Boot log" and "Troubleshoot → Collect logs (graphics)" (helps).

Threads: [No login to KDE on X11 due to SDDM greeter crash](https://forums.opensuse.org/t/180916)

Confidence: medium (accepted, asker confirmed, December 2024; the fix was a specific snapshot); reviewed: no

## GNOME hangs at the splash and never reaches the login after a Tumbleweed update

A forum reply linked the Tumbleweed announcement for GNOME 49: systems upgraded from Leap 15.x can have a `/etc/nsswitch.conf` without `systemd` in the `passwd`, `group` and `shadow` lines, so GDM's dynamic user cannot be created (bsc#1250513). The reply calls this a guess; the asker confirmed it. The Cockpit threads (YaST page) fixed the same cause by deleting a leftover `/etc/nsswitch.conf` so that the packaged `/usr/etc/nsswitch.conf` is used. Only delete it if it's an untouched leftover (`diff /etc/nsswitch.conf /usr/etc/nsswitch.conf`); with LDAP, SSSD or other local changes, add `systemd` to those three lines instead, keeping the existing sources.

In YAiST: not yet: editing system configuration files. "Troubleshoot → Boot log" shows the GDM errors.

Threads: [Can't reach the GNOME login screen after update](https://forums.opensuse.org/t/188375)

Confidence: medium (accepted, 2 likes, asker confirmed, September 2025; the answer is an educated guess); reviewed: no

## After upgrading Leap 15.6 to 16 the login screen is a black screen with a cursor ("Cannot create platform OpenGL context")

`sddm-greeter-qt6` logged `Xcb EGL gl-integration initialize failed`; startx from rescue mode worked. The answer was a hypothesis that Mesa or Qt6 graphics libraries were missing or mismatched after the upgrade. What was suggested: check the repositories, then force-reinstall them.

```sh
zypper lr -d
zypper se -si mesa libQt6Gui6 libQt6OpenGL6
sudo zypper in -f Mesa-dri Mesa-libGL1 Mesa-libEGL1 libQt6Gui6 libQt6OpenGL6
```

Caveat: a leftover third-party repository from Leap 15.6 is a common cause of mismatches after an upgrade.

In YAiST: "Repositories → List repositories" (check for broken or leftover repositories), "Packages → Install" (helps).

Threads: [Leap 16 update, no graphical login screen](https://forums.opensuse.org/t/188601)

Confidence: medium (accepted, answered by a leader, asker confirmed, Leap 16; but the answer is speculation); reviewed: no

## SDDM will not start, or I cannot log into KDE, on a laptop with AMD and NVIDIA graphics

What people tried: enabling the discrete GPU in the BIOS gave a login but uses much more power; setting the display mode to dynamic and using GDM worked for GNOME only; switching to LightDM worked for one user whose SDDM did not start. KDE login through SDDM stayed unsolved in the threads, and the recent one ended with suggestions from an AI chat.

In YAiST: "AI assistant → Assistant readiness" shows the GPUs and the switching service on two-GPU computers; "Troubleshoot → Collect logs (graphics)" gathers the details for a report.

Threads: [SDDM and AMD + NVIDIA GPU](https://forums.opensuse.org/t/195987), [SDDM not launching at startup](https://forums.opensuse.org/t/183841)

Confidence: low (accepted but no confirmed fix for SDDM; workarounds only); reviewed: no
