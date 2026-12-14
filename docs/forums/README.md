# What openSUSE users ask, and how well YAiST answers it

An analysis of every topic on [forums.opensuse.org](https://forums.opensuse.org) from 2 December 2024 to 1 December 2026, made on 2 December 2026 to steer YAiST by what users actually struggle with. The common questions and their solutions are in the [knowledge base](../knowledge-base/README.md).

## In short

- **6,386 support questions** in two years (about 3,193 a year), in all forum languages; 405 more in Open Chat.
- In a random sample of 300, YAiST today **fixes 5%** and **helps with 25%** (diagnoses it, or does part of it). Another **32%** need an explanation more than an action: that is what the knowledge base is for. **38%** are outside YAiST's scope: bugs in applications or upstream, broken hardware, programming, packaging, opinions.
- The most asked: Desktop, Boot, NVIDIA drivers, zypper update/dup failures, Disks, filesystems, encryption, mounting, Installation, Network, Release upgrades and Repositories and mirrors. The desktop theme is the broadest: titles that only name the desktop count towards it.
- Rising with Leap 16: **Release upgrades** (+41%), **SELinux / AppArmor** (+25%), **Printers and scanners** (+19%), **YaST gone, Cockpit, Myrlyn** (+12%). Falling: displays (-52%), building and development, obs packaging (-51%), virtualization and containers (-49%), immutable (-43%).

## Since the census

Each month a GitHub workflow (`.github/workflows/forum-trends.yml`) runs `scripts/forum-report.py trends` on the month that just ended and opens an issue, "Forum trends: YYYY-MM": topics per theme against the month before, the most active threads, and the titles no theme matches. After reading the hot threads, someone updates the knowledge base and [coverage.toml](coverage.toml) by hand and closes the issue.

**1–13 December 2026** (54 new support topics; done by hand before the workflow existed). Hot topics:

- **The Plasma Login Manager** replacing SDDM on Tumbleweed (end of November) and Slowroll (December): six threads, about 5,000 views. How to switch and back, why some land at a text login, autologin, and removing Xorg afterwards. [Desktop](../knowledge-base/desktop.md), [Login](../knowledge-base/login.md).
- **A full EFI system partition** with systemd-boot and snapper, and systemd-boot not defaulting to the newest kernel. [Boot](../knowledge-base/boot.md).
- **NVIDIA 620.73 on Leap 16.1** held back while its kernel module catches up. [NVIDIA](../knowledge-base/nvidia.md).
- Leap 16 without YaST: a Samba share, adding a printer, Cockpit as a web page. [Sharing](../knowledge-base/sharing.md), [Printing](../knowledge-base/printing.md).
- An update routine for Tumbleweed newcomers, Packman updating every hour, repository keys that return after deletion. [Updates](../knowledge-base/updates.md), [Repositories](../knowledge-base/repos.md).

The theme rules learned `PLM`, "login manager", `pgp`, "volume" and "update routine"; the census table below still uses the counts of 2 December.

## Every theme

Topics per year run from December to November. A topic can belong to several themes. *Solved* is the share with an accepted answer. Coverage: ✅ YAiST actions do it · 🟡 they diagnose it or do part of it · 📖 the knowledge base explains it · ❌ not covered yet ([coverage.toml](coverage.toml), kept by hand). *Typical thread*: the most viewed topic of that theme alone.

| Theme | Topics | 2024/25 | 2025/26 | Views | Solved | YAiST | What YAiST does | Gap | Typical thread |
|---|---:|---:|---:|---:|---:|---|---|---|---|
| [Desktop: Plasma, GNOME, Wayland/X11](../knowledge-base/desktop.md) | 1102 | 649 | 453 | 475,429 | 32% | 📖 explains it | none for the desktop itself; Troubleshoot collects logs | Session choice (Wayland/X11), autologin, resetting a broken Plasma configuration | [Plasma Login Manager - Missing Package?](https://forums.opensuse.org/t/191875) |
| [Boot: GRUB, BLS, EFI, Secure Boot](../knowledge-base/boot.md) | 623 | 318 | 305 | 293,383 | 31% | 🟡 helps | Boot: kernels, default entry, kernel options, remove kernels, kdump; Snapshots: roll back | ESP space and bootloader type check, Secure Boot/MOK state, repair after a failed update | ['grub_is_cli_need_auth' not found, how to resolve?](https://forums.opensuse.org/t/185887) |
| [NVIDIA drivers](../knowledge-base/nvidia.md) | 434 | 226 | 208 | 272,829 | 31% | 🟡 helps | Graphics: driver set-up, health check (kernel module missing for the running kernel, kmp/user-space mismatch, legacy cards, Secure Boot key waiting for MOK enrolment, nomodeset), hold and release the driver version; Assistant: NVIDIA driver for the local model | Downgrading to an older driver, forced reinstall; the health check is not yet tried on real NVIDIA hardware | [Best way to install NVIDIA driver](https://forums.opensuse.org/t/185157) |
| [zypper update/dup failures](../knowledge-base/zypper.md) | 412 | 212 | 200 | 177,998 | 40% | 🟡 helps | Packages: update system, conflicts as questions; PackageKit out of the way | Vendor conflicts (Packman, third-party) explained and resolved; pre-update check | [DUP Issue TW - nothing provides 'this-is-only-for-build-envs](https://forums.opensuse.org/t/192672) |
| [Disks, filesystems, encryption, mounting](../knowledge-base/disks.md) | 403 | 224 | 179 | 163,875 | 29% | 📖 explains it | none | Disks overview: mounts, free space, fstab problems, encryption | [Cannot use TPM 2.0 to decrypt LUKS encrypted root filesystem](https://forums.opensuse.org/t/184868) |
| [Installation (Agama, partitioning, USB)](../knowledge-base/install.md) | 385 | 194 | 191 | 171,378 | 31% | 📖 explains it | none (YAiST runs on an installed system) | Knowledge base: installer problems, nomodeset, partitioning, ESP size | [Leap 16.0 online installer "not working"](https://forums.opensuse.org/t/190197) |
| [Network: Wi-Fi, Ethernet, DNS, VPN](../knowledge-base/network.md) | 317 | 193 | 124 | 134,293 | 28% | 🟡 helps | Network: diagnose, DNS fix, static IP, DHCP, bridges; Firewall | Wi-Fi firmware and drivers (Broadcom), MAC address, VPN | [Anyone else having problems using Mullvad VPN since recent T](https://forums.opensuse.org/t/182295) |
| [Release upgrades (15.6 → 16, 16.0 → 16.1)](../knowledge-base/upgrade.md) | 301 | 125 | 176 | 130,956 | 31% | ✅ fixes it | Upgrade: newer Leap, Tumbleweed, Slowroll, SLE, with a snapshot first and what's new | Post-upgrade checks (SELinux relabel, session packages) | [How to upgrade 15.6 to 16.0](https://forums.opensuse.org/t/190386) |
| [Repositories and mirrors](../knowledge-base/repos.md) | 292 | 160 | 132 | 111,893 | 42% | ✅ fixes it | Repositories: openSUSE-repos or a fast mirror, clean up unused and failing ones, add, enable, disable, remove, non-oss, Flathub |  | [Leap 16 repositories](https://forums.opensuse.org/t/190830) |
| [Kernel, modules, kmp/DKMS](../knowledge-base/kernel.md) | 268 | 137 | 131 | 125,914 | 30% | 🟡 helps | Boot: kernels and options; Troubleshoot: kernel log | Kernel modules and firmware state | [Leap 16.0 - kernel 7.0.0](https://forums.opensuse.org/t/193230) |
| [Suspend, hibernate, power](../knowledge-base/power.md) | 244 | 136 | 108 | 100,382 | 29% | 📖 explains it | none | Suspend and hibernate, lid and idle behaviour, power profiles | [Hibernation no longer works](https://forums.opensuse.org/t/182988) |
| [Sound and Bluetooth](../knowledge-base/audio.md) | 211 | 122 | 89 | 71,597 | 34% | 🟡 helps | Troubleshoot: collect sound information | Audio overview: output devices, HDMI, missing firmware (sof-firmware), Bluetooth | [Cracking in audio stream (again) --- getting worse more freq](https://forums.opensuse.org/t/184898) |
| [Other applications (office, mail, IDEs, …)](../knowledge-base/apps.md) | 204 | 118 | 86 | 67,666 | 30% | ❌ not yet | Packages; Troubleshoot reports | Mostly application bugs: report upstream | [Libreoffice 26.2](https://forums.opensuse.org/t/191970) |
| [Browsers: Firefox, Chrome](../knowledge-base/browser.md) | 193 | 101 | 92 | 79,220 | 35% | 🟡 helps | Gaming & media: openh264 and codecs; Packages | Knowledge base: hardware video acceleration | [Latest Update Has Borked the XDG Portals Used by Firefox and](https://forums.opensuse.org/t/185010) |
| [YaST gone, Cockpit, Myrlyn](../knowledge-base/yast.md) | 189 | 89 | 100 | 95,221 | 32% | ✅ fixes it | YAiST itself |  | [Aus Usersicht, soll oder sollte YaST wirklich abgelöst werde](https://forums.opensuse.org/t/186447) |
| [Virtualization and containers](../knowledge-base/virt.md) | 187 | 124 | 63 | 89,894 | 22% | 🟡 helps | Containers: distrobox; Network: bridges | Virtualization set-up (libvirt, virt-manager), VirtualBox kernel modules | [Virtualbox not launching](https://forums.opensuse.org/t/184172) |
| [Updates in general, PackageKit, offline updates](../knowledge-base/updates.md) | 183 | 98 | 85 | 107,017 | 39% | 🟡 helps | Packages: updates banner, update system; Snapshots: roll back | What changed in the last update, and rolling it back | [Security Update: Updating kmozillahelper keeps failing](https://forums.opensuse.org/t/187087) |
| [Displays: monitors, resolution, scaling](../knowledge-base/display.md) | 176 | 119 | 57 | 64,404 | 27% | 🟡 helps | Graphics: connected displays, session type (Wayland/X11), nomodeset check; Boot: kernel options (nomodeset, brightness); Troubleshoot: kernel log | Scaling and arranging monitors | [openSUSE Leap 15.6: zu geringe Bildschirmauflösung 1024x768](https://forums.opensuse.org/t/181997) |
| [Immutable: Aeon, Kalpa, MicroOS, transactional-update](../knowledge-base/immutable.md) | 168 | 107 | 61 | 61,978 | 27% | 🟡 helps | Package changes go through transactional-update on immutable systems (live settings such as the firewall change at once) | Knowledge base: immutable Leap, Aeon, MicroOS | [Will Leap 16 be (also) immutable?](https://forums.opensuse.org/t/181440) |
| [Sharing and remote: Samba, NFS, SSH, RDP/VNC](../knowledge-base/sharing.md) | 154 | 83 | 71 | 53,200 | 31% | 🟡 helps | Firewall: services and ports; SELinux: booleans and labels | Samba and NFS share set-up, remote desktop | [SSH with Public Key in openSUSE 15.6](https://forums.opensuse.org/t/181062) |
| [Installing software: rpm, Flatpak, AppImage](../knowledge-base/software.md) | 148 | 89 | 59 | 67,257 | 28% | ✅ fixes it | Packages: search, install, remove; Flatpak apps | Install a downloaded rpm, autoremove | [How to install libnsl.so.1 in tumbleweed](https://forums.opensuse.org/t/183885) |
| [Users, sudo, permissions, polkit](../knowledge-base/users.md) | 147 | 75 | 72 | 56,896 | 38% | ✅ fixes it | Users: accounts, groups, sudo | polkit rules | [Want to disable root login and require sudo to log in](https://forums.opensuse.org/t/187577) |
| [Btrfs, snapper, disk space](../knowledge-base/btrfs.md) | 146 | 71 | 75 | 57,739 | 34% | 🟡 helps | Snapshots: list, compare, delete, roll back, set up | Snapshot space: usage, clean-up, limits | [Apparent BTRFS File System Error](https://forums.opensuse.org/t/181402) |
| [Codecs and video playback](../knowledge-base/codecs.md) | 143 | 68 | 75 | 90,403 | 42% | ✅ fixes it | Gaming & media: openh264, full codecs from Packman with a snapshot first | Switch codecs back to openSUSE's builds | [Gstreamer-plugins-bad wants to obsolete gstreamer-plugin-ope](https://forums.opensuse.org/t/186318) |
| [Which openSUSE, release policy, general advice](../knowledge-base/choice.md) | 142 | 76 | 66 | 63,343 | 20% | 📖 explains it | Upgrade: targets; Welcome | Knowledge base: which openSUSE, release cycles | [What will be the support lifetime of Leap 15.7?](https://forums.opensuse.org/t/182256) |
| [Printers and scanners](../knowledge-base/printing.md) | 136 | 62 | 74 | 58,033 | 38% | ✅ fixes it | Printers: find, add (HP with HPLIP), test page, jobs, share | Scanners (SANE, HP plugin, Brother brscan) | [Drivers for Epson L3210 Printer Scanner](https://forums.opensuse.org/t/193096) |
| [AMD/Intel graphics, Mesa](../knowledge-base/gpu.md) | 134 | 85 | 49 | 68,707 | 29% | 🟡 helps | Graphics: Vulkan for AMD and Intel, the driver each card uses, Mesa from outside openSUSE; Troubleshoot: kernel log | Switching Mesa back to openSUSE's builds in one step, GPU hangs | [Does Opensuse Tumbleweed support Intel Arc B580 fully](https://forums.opensuse.org/t/182165) |
| [Gaming: Steam, Wine, Proton](../knowledge-base/gaming.md) | 129 | 72 | 57 | 79,561 | 33% | ✅ fixes it | Gaming & media: Steam, controllers, gamemode, SELinux gaming policy, graphics | Wine and Proton | [Proton error, pid # != #, skipping destruction (fork without](https://forums.opensuse.org/t/183437) |
| [Locale, keyboard, input, fonts](../knowledge-base/locale.md) | 125 | 65 | 60 | 42,049 | 36% | 🟡 helps | System: time zone, network time | Language and keyboard layout, fonts, input methods | [Getting ttf fonts in Leap 16.0](https://forums.opensuse.org/t/189153) |
| [Login screen and session](../knowledge-base/login.md) | 122 | 72 | 50 | 50,472 | 32% | 🟡 helps | Troubleshoot: boot log; Snapshots: roll back | Display manager and session switch, autologin | [Leap 16 update, no graphical login screen - only in rescue m](https://forums.opensuse.org/t/188601) |
| [Laptop hardware: touchpad, webcam, fingerprint](../knowledge-base/laptop.md) | 117 | 65 | 52 | 42,565 | 27% | 📖 explains it | none | Touchpad, webcam, fingerprint state | [Installing asusctl + supergfxctl for ASUS ROG Laptops](https://forums.opensuse.org/t/187687) |
| [Server services: mail, web, DNS, directory](../knowledge-base/server.md) | 91 | 47 | 44 | 23,520 | 30% | 📖 explains it | Firewall, SELinux | Web and mail server set-ups | [Digikam cannot connect to external server mysql database](https://forums.opensuse.org/t/185373) |
| [SELinux / AppArmor](../knowledge-base/selinux.md) | 81 | 36 | 45 | 29,491 | 35% | 🟡 helps | SELinux: the switch (permissive until reboot, enforcing for good), set up from AppArmor with the pattern, mode, booleans, denials, labels, ports | A targeted allow for a blocked service | [How to remove SELinux and go back to using AppArmor](https://forums.opensuse.org/t/183245) |
| [Building and development, OBS packaging](../knowledge-base/devel.md) | 79 | 53 | 26 | 28,430 | 26% | ❌ not yet | none | Out of scope | [Compiling drivers from special github for debian](https://forums.opensuse.org/t/184236) |
| [Firewall](../knowledge-base/firewall.md) | 25 | 16 | 9 | 9,008 | 44% | ✅ fixes it | Firewall: open ports, allow services, zones |  | [Firewall blocks ikev2 traffic but logs no drops or rejects](https://forums.opensuse.org/t/184842) |

1,294 topics (20%) match no theme: mostly single applications (18% of English titles; more in other languages, where the rules know fewer words).

## How it was made

- **Every topic, not a sample of the busy ones.** `scripts/forum-report.py crawl` walks the forum's public JSON API (no login, one request a second): 8,339 topics in the two years, matching the forum's own per-category counts. Support categories in every language count (English, German, Spanish, Dutch, Polish, Portuguese, Russian); announcements (mostly Tumbleweed snapshot posts), screenshots and forum feedback don't; Open Chat is counted apart.
- **Themes from titles and tags.** 35 themes, each a set of keywords with word boundaries, in English and the common words of the other languages (`scripts/forum-report.py themes`). A topic can have several.
- **Coverage from the posts.** For a random sample of 300 topics, the first post and the accepted (or best) answer were read and each judged against YAiST's 118 actions: *fixes*, *helps*, *explains* or *none*. With 300 topics the shares are good to about ±5 points. The per-theme levels in the table combine the sample with YAiST's modules; they are a judgement, kept in [coverage.toml](coverage.toml) and updated when YAiST changes.
- **Knowledge base** from the six most-viewed threads per theme (solved ones first), each answer with a confidence level from the forum's own signals: accepted, who answered, likes, the asker's confirmation, and the release.

## What to build next

From the gaps the sample showed most often:

1. **Repair after a failed update or boot**: rebuild the initrd, check fstab and the bootloader, detect a half-done `zypper dup`, offer the snapshot to roll back to.
2. **Graphics health**: NVIDIA module missing for the running kernel, legacy drivers, holding a driver version, hybrid GPUs, Mesa from third-party repositories.
3. **zypper vendor conflicts**: Packman and third-party packages explained, and switched back to openSUSE's.
4. **SELinux**: a targeted allow for a blocked service instead of permissive mode.
5. **Small toggles**: autologin, Wayland or X11, lid and idle behaviour, starting a service, remote desktop.
6. **Set-ups people do by hand**: a Samba share (with firewall and SELinux), virtualization, scanners, audio overview.
