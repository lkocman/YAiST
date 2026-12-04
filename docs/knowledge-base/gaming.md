# Gaming: Steam, Wine, Proton

Gaming questions came up 129 times over the past two years: Steam that does not start, Proton games that fail, and NVIDIA updates that break games.

## Steam games will not start under any Proton version on Tumbleweed

Proton failed with "ERROR: ld.so: object '.../gameoverlayrenderer.so' from LD_PRELOAD cannot be preloaded (wrong ELF class: ELFCLASS32)" and "pid != pid, skipping destruction (fork without exec)". The accepted answer points to the openSUSE SELinux page, "Common issues", section on Steam, Proton, Bottles, Wine and Lutris: SELinux blocks them unless the gaming policy is installed. On Leap 16 the answer to a Steam problem names the package `selinux-policy-targeted-gaming`.

```sh
sudo zypper in selinux-policy-targeted-gaming
```

In YAiST: Gaming & media → Set up, selinux, or Set up everything for gaming; SELinux → Recent denials shows what was blocked.

Threads: [Proton error, pid != pid, skipping destruction](https://forums.opensuse.org/t/183437)

Confidence: medium (accepted, asker confirmed, answer links the SELinux wiki page, Tumbleweed 2025); reviewed: no

## On Leap 16 Steam says "You are missing the following 32-bit libraries ... libc.so.6"

Installing `grub2-compat-ia32` was not enough on Leap 16. The fix: install the gaming SELinux policy, turn on 32-bit emulation in the kernel with a boot option, regenerate the boot configuration and reboot.

```sh
sudo zypper in selinux-policy-targeted-gaming
sudo update-bootloader --add-option ia32_emulation=1
sudo update-bootloader --config
sudo reboot
```

On Leap, YAiST installs Steam as a Flatpak instead, which avoids the 32-bit libraries.

In YAiST: Kernel and boot → Add boot option with a snapshot first; Gaming & media → Set up (steam) or Set up everything for gaming.

Threads: [Steam and libc.so.6](https://forums.opensuse.org/t/189505)

Confidence: medium (accepted, asker confirmed, answerer a regular member without likes, Leap 16 2025); reviewed: no

## Steam starts but no window appears, and the fans spin up

On Tumbleweed after an update, Steam's process looped without showing a window and stole focus. A user (who says a language model helped) edited `~/.local/share/applications/steam.desktop`, replacing the `Exec=` line with one that starts steam with a clean environment but passes the session variables (HOME, DISPLAY, XDG_SESSION_TYPE, XAUTHORITY, DBUS_SESSION_BUS_ADDRESS) through `env -i`. Starting Steam from a terminal also worked. This is a workaround, not a proper fix, and the answerer can't answer follow-ups.

In YAiST: Gaming & media → Gaming and media status to check the setup; the launcher edit is not yet.

Threads: [Steam won't launch on Tumbleweed](https://forums.opensuse.org/t/186300)

Confidence: low (accepted, asker confirmed, but a hack from a newer member, Tumbleweed 2025); reviewed: no

## Steam games freeze the system or crash after an NVIDIA driver update

NVIDIA 580.76 froze the system or crashed games on Tumbleweed. One user rolled back with snapper to a system with the 570 drivers, rebooted, and locked the NVIDIA packages at that version before updating again. See the Btrfs page for the commands; remove the lock when a fixed driver is out.

In YAiST: Snapshots → Roll back.

Threads: [Nvidia 580.76 drivers cause system freeze or app crash](https://forums.opensuse.org/t/187543)

Confidence: medium (accepted, answerer a newer member, Tumbleweed August 2025, version-specific); reviewed: no

## Kingdom Come: Deliverance 2 fails with a Direct3D feature level 12.0 error under Proton

On Tumbleweed with NVIDIA's proprietary driver the game sometimes fails to start, saying it needs D3D feature level 12.0, and sometimes runs after a shader recompile; the logs showed it picking D3D 11_1 instead of 12_1. The poster found a workaround on ProtonDB (see the thread); the thread doesn't describe it. Treat it as open.

In YAiST: not yet: game-specific Proton settings are out of scope.

Threads: [Proton Issue with Kingdom Come: Deliverance 2](https://forums.opensuse.org/t/188003)

Confidence: low (accepted but only a link to ProtonDB, newer member, 2025); reviewed: no

## Steam games under Proton do not start on Tumbleweed ("pid != , skipping destruction (fork without exec)")

The terminal shows lines such as `ERROR: ld.so: object '.../gameoverlayrenderer.so' from LD_PRELOAD cannot be preloaded (wrong ELF class: ELFCLASS32)` and the game never opens. The accepted answer points to the openSUSE wiki page for SELinux common issues, the section "Steam Proton, Bottles, WINE, Lutris, not working": on openSUSE SELinux can block these programs. Read that section and apply the gaming policy it describes. Look for denials to confirm.

In YAiST: "Gaming & media → Set up" with item selinux (the gaming policy), or "Set up gaming" for everything; "SELinux → Recent denials" to confirm.

Threads: [Proton error, fork without exec](https://forums.opensuse.org/t/183437)

Confidence: medium (accepted, 1 like, asker confirmed, Tumbleweed 2025; the answer is a link, not steps); reviewed: no
