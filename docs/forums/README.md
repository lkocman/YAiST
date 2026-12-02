# What openSUSE users ask, and how well YAiST answers it

An analysis of every topic on [forums.opensuse.org](https://forums.opensuse.org) from 2 December 2024 to 1 December 2026, made on 2 December 2026 to steer YAiST by what users actually struggle with. The common questions and their solutions are in the [knowledge base](../knowledge-base/README.md).

## In short

- **6,386 support questions** in two years (about 3,200 a year), in all forum languages; 405 more in Open Chat.
- In a random sample of 300, YAiST today **fixes 5%** and **helps with 25%** (diagnoses it, or does part of it). Another **32%** need an explanation more than an action: that is what the knowledge base is for. **38%** are outside YAiST's scope: bugs in applications or upstream, broken hardware, programming, packaging, opinions.
- The most asked: the desktop (Plasma, GNOME, Wayland; the broadest theme, its count inflated by titles that only name the desktop), booting (GRUB, Secure Boot, dual boot), NVIDIA drivers, zypper updates that fail, disks, Wi-Fi and network, installation, suspend, repositories, and release upgrades.
- Rising with Leap 16: **release upgrades** (+41%), **SELinux** (+25%), "**YaST is gone**" (+12%) and **printers** (+8%). Falling: virtualization, displays, AMD/Intel graphics, desktop topics.

## Every theme

Topics per year run from December to November. A topic can belong to several themes. *Solved* is the share with an accepted answer. Coverage: ✅ YAiST actions do it · 🟡 they diagnose it or do part of it · 📖 the knowledge base explains it · ❌ not covered yet ([coverage.toml](coverage.toml)).

| Theme | Topics | 2024/25 | 2025/26 | Views | Solved | YAiST | What YAiST does | Gap | Most viewed |
|---|---:|---:|---:|---:|---:|---|---|---|---|
| [Desktop: Plasma, GNOME, Wayland/X11](../knowledge-base/desktop.md) | 1102 | 649 | 453 | 475,429 | 32% | 📖 explains | none for the desktop itself; Troubleshoot collects logs | Session choice (Wayland/X11), autologin, resetting a broken Plasma configuration | [Plasma Login Manager - Missing Package?](https://forums.opensuse.org/t/191875) |
| [Boot: GRUB, BLS, EFI, Secure Boot](../knowledge-base/boot.md) | 636 | 324 | 312 | 297,301 | 31% | 🟡 helps | Boot: kernels, default entry, kernel options, remove kernels, kdump; Snapshots: roll back | ESP space and bootloader type check, Secure Boot/MOK state, repair after a failed update | ['grub_is_cli_need_auth' not found, how to resolve?](https://forums.opensuse.org/t/185887) |
| [NVIDIA drivers](../knowledge-base/nvidia.md) | 434 | 226 | 208 | 272,829 | 31% | 🟡 helps | Gaming & media: graphics driver set-up; Assistant: NVIDIA driver for the local model | Health check: module missing for the running kernel, kmp/user-space mismatch, legacy G05, hold a driver version, MOK enrolment | [Best way to install NVIDIA driver](https://forums.opensuse.org/t/185157) |
| [zypper update/dup failures](../knowledge-base/zypper.md) | 412 | 212 | 200 | 177,998 | 40% | 🟡 helps | Packages: update system, conflicts as questions; PackageKit out of the way | Vendor conflicts (Packman, third-party) explained and resolved; pre-update check | [DUP Issue TW - nothing provides 'this-is-only-for-build-envs](https://forums.opensuse.org/t/192672) |
| [Disks, filesystems, encryption, mounting](../knowledge-base/disks.md) | 407 | 227 | 180 | 165,204 | 29% | 📖 explains | none | Disks overview: mounts, free space, fstab problems, encryption | [Cannot use TPM 2.0 to decrypt LUKS encrypted root files](https://forums.opensuse.org/t/184868) |
| [Network: Wi-Fi, Ethernet, DNS, VPN](../knowledge-base/network.md) | 392 | 221 | 171 | 170,582 | 30% | 🟡 helps | Network: diagnose, DNS fix, static IP, DHCP, bridges; Firewall | Wi-Fi firmware and drivers (Broadcom), MAC address, VPN | [Anyone else having problems using Mullvad VPN since rec](https://forums.opensuse.org/t/182295) |
| [Installation (Agama, partitioning, USB)](../knowledge-base/install.md) | 385 | 194 | 191 | 171,378 | 31% | 📖 explains | none (YAiST runs on an installed system) | Knowledge base: installer problems, nomodeset, partitioning, ESP size | [Leap 16.0 online installer "not working"](https://forums.opensuse.org/t/190197) |
| [Suspend, hibernate, power](../knowledge-base/power.md) | 338 | 187 | 151 | 139,830 | 31% | 📖 explains | none | Suspend and hibernate, lid and idle behaviour, power profiles | [Hibernation no longer works](https://forums.opensuse.org/t/182988) |
| [Repositories and mirrors](../knowledge-base/repos.md) | 320 | 176 | 144 | 118,173 | 42% | ✅ fixes | Repositories: openSUSE-repos or a fast mirror, add, enable, disable, remove, non-oss, Flathub | Clean up unused and failing repositories | [Leap 16 repositories](https://forums.opensuse.org/t/190830) |
| [Release upgrades (15.6 → 16, 16.0 → 16.1)](../knowledge-base/upgrade.md) | 301 | 125 | 176 | 130,956 | 31% | ✅ fixes | Upgrade: newer Leap, Tumbleweed, Slowroll, SLE, with a snapshot first and what's new | Post-upgrade checks (SELinux relabel, session packages) | [How to upgrade 15.6 to 16.0](https://forums.opensuse.org/t/190386) |
| [Kernel, modules, kmp/DKMS](../knowledge-base/kernel.md) | 268 | 137 | 131 | 125,914 | 30% | 🟡 helps | Boot: kernels and options; Troubleshoot: kernel log | Kernel modules and firmware state | [Leap 16.0 - kernel 7.0.0](https://forums.opensuse.org/t/193230) |
| [Sound and Bluetooth](../knowledge-base/audio.md) | 233 | 133 | 100 | 88,655 | 34% | 🟡 helps | Troubleshoot: collect sound information | Audio overview: output devices, HDMI, missing firmware (sof-firmware), Bluetooth | [Cracking in audio stream (again) --- getting worse more freq](https://forums.opensuse.org/t/184898) |
| [Other applications (office, mail, IDEs, …)](../knowledge-base/apps.md) | 210 | 123 | 87 | 69,079 | 31% | ❌ not yet | Packages; Troubleshoot reports | Mostly application bugs: report upstream | [Libreoffice 26.2](https://forums.opensuse.org/t/191970) |
| [Browsers: Firefox, Chrome](../knowledge-base/browser.md) | 193 | 101 | 92 | 79,220 | 35% | 🟡 helps | Gaming & media: openh264 and codecs; Packages | Knowledge base: hardware video acceleration | [Latest Update Has Borked the XDG Portals Used by Firefox and](https://forums.opensuse.org/t/185010) |
| [YaST gone, Cockpit, Myrlyn](../knowledge-base/yast.md) | 189 | 89 | 100 | 95,221 | 32% | ✅ fixes | YAiST itself |  | [Leap 16.0 online installer "not working"](https://forums.opensuse.org/t/190197) |
| [Virtualization and containers](../knowledge-base/virt.md) | 187 | 124 | 63 | 89,894 | 22% | 🟡 helps | Containers: distrobox; Network: bridges | Virtualization set-up (libvirt, virt-manager), VirtualBox kernel modules | [Anyone else having problems using Mullvad VPN since rec](https://forums.opensuse.org/t/182295) |
| [Updates in general, PackageKit, offline updates](../knowledge-base/updates.md) | 183 | 98 | 85 | 107,017 | 39% | 🟡 helps | Packages: updates banner, update system; Snapshots: roll back | What changed in the last update, and rolling it back | [Best way to install NVIDIA driver](https://forums.opensuse.org/t/185157) |
| [Displays: monitors, resolution, scaling](../knowledge-base/display.md) | 176 | 119 | 57 | 64,404 | 27% | 🟡 helps | Boot: kernel options (nomodeset, brightness); Troubleshoot: kernel log | Monitor and scaling overview | [openSUSE Leap 15.6: zu geringe Bildschirmauflösung 1024](https://forums.opensuse.org/t/181997) |
| [Immutable: Aeon, Kalpa, MicroOS, transactional-update](../knowledge-base/immutable.md) | 168 | 107 | 61 | 61,978 | 27% | 🟡 helps | Every change goes through transactional-update on immutable systems | Knowledge base: immutable Leap, Aeon, MicroOS | [Will Leap 16 be (also) immutable?](https://forums.opensuse.org/t/181440) |
| [Sharing and remote: Samba, NFS, SSH, RDP/VNC](../knowledge-base/sharing.md) | 154 | 83 | 71 | 53,200 | 31% | 🟡 helps | Firewall: services and ports; SELinux: booleans and labels | Samba and NFS share set-up, remote desktop | [SSH with Public Key in openSUSE 15.6](https://forums.opensuse.org/t/181062) |
| [Laptop hardware: touchpad, webcam, fingerprint](../knowledge-base/laptop.md) | 154 | 84 | 70 | 57,044 | 27% | 📖 explains | none | Touchpad, webcam, fingerprint state | [Installing asusctl + supergfxctl for ASUS ROG Laptops](https://forums.opensuse.org/t/187687) |
| [Printers and scanners](../knowledge-base/printing.md) | 150 | 72 | 78 | 64,871 | 36% | ✅ fixes | Printers: find, add (HP with HPLIP), test page, jobs, share | Scanners (SANE, HP plugin, Brother brscan) | [Drivers for Epson L3210 Printer Scanner](https://forums.opensuse.org/t/193096) |
| [Installing software: rpm, Flatpak, AppImage](../knowledge-base/software.md) | 148 | 89 | 59 | 67,257 | 28% | ✅ fixes | Packages: search, install, remove; Flatpak apps | Install a downloaded rpm, autoremove | [Cannot use TPM 2.0 to decrypt LUKS encrypted root files](https://forums.opensuse.org/t/184868) |
| [Users, sudo, permissions, polkit](../knowledge-base/users.md) | 147 | 75 | 72 | 56,896 | 38% | ✅ fixes | Users: accounts, groups, sudo | polkit rules | [Want to disable root login and require sudo to log in](https://forums.opensuse.org/t/187577) |
| [Btrfs, snapper, disk space](../knowledge-base/btrfs.md) | 146 | 71 | 75 | 57,739 | 34% | 🟡 helps | Snapshots: list, compare, delete, roll back, set up | Snapshot space: usage, clean-up, limits | [Apparent BTRFS File System Error](https://forums.opensuse.org/t/181402) |
| [Codecs and video playback](../knowledge-base/codecs.md) | 143 | 68 | 75 | 90,403 | 42% | ✅ fixes | Gaming & media: openh264, full codecs from Packman with a snapshot first | Switch codecs back to openSUSE's builds | [Gstreamer-plugins-bad wants to obsolete gstreamer-plugin-ope](https://forums.opensuse.org/t/186318) |
| [Which openSUSE, release policy, general advice](../knowledge-base/choice.md) | 142 | 76 | 66 | 63,343 | 20% | 📖 explains | Upgrade: targets; Welcome | Knowledge base: which openSUSE, release cycles | [What will be the support lifetime of Leap 15.7?](https://forums.opensuse.org/t/182256) |
| [AMD/Intel graphics, Mesa](../knowledge-base/gpu.md) | 134 | 85 | 49 | 68,707 | 29% | 🟡 helps | Gaming & media: Vulkan for AMD and Intel; Troubleshoot: kernel log | Mesa from openSUSE vs third-party, GPU hangs | [Does Opensuse Tumbleweed support Intel Arc B580 fully](https://forums.opensuse.org/t/182165) |
| [Gaming: Steam, Wine, Proton](../knowledge-base/gaming.md) | 130 | 73 | 57 | 79,718 | 33% | ✅ fixes | Gaming & media: Steam, controllers, gamemode, SELinux gaming policy, graphics | Wine and Proton | [Steam won't launch on Tumbleweed](https://forums.opensuse.org/t/186300) |
| [Locale, keyboard, input, fonts](../knowledge-base/locale.md) | 125 | 65 | 60 | 42,049 | 36% | 🟡 helps | System: time zone, network time | Language and keyboard layout, fonts, input methods | [Libreoffice 26.2](https://forums.opensuse.org/t/191970) |
| [Login screen and session](../knowledge-base/login.md) | 122 | 72 | 50 | 50,472 | 32% | 🟡 helps | Troubleshoot: boot log; Snapshots: roll back | Display manager and session switch, autologin | [Leap 16 update, no graphical login screen - only in res](https://forums.opensuse.org/t/188601) |
| [Server services: mail, web, DNS, directory](../knowledge-base/server.md) | 98 | 49 | 49 | 25,043 | 32% | 📖 explains | Firewall, SELinux | Web and mail server set-ups | [Digikam cannot connect to external server mysql databas](https://forums.opensuse.org/t/185373) |
| [Building and development, OBS packaging](../knowledge-base/devel.md) | 87 | 58 | 29 | 30,456 | 26% | ❌ not yet | none | Out of scope | [Steam won't launch on Tumbleweed](https://forums.opensuse.org/t/186300) |
| [SELinux / AppArmor](../knowledge-base/selinux.md) | 81 | 36 | 45 | 29,491 | 35% | 🟡 helps | SELinux: mode, booleans, denials, labels, ports | A targeted allow for a blocked service; the switch and the SELinux pattern | [How to remove SELinux and go back to using AppArmor](https://forums.opensuse.org/t/183245) |
| [Firewall](../knowledge-base/firewall.md) | 25 | 16 | 9 | 9,008 | 44% | ✅ fixes | Firewall: open ports, allow services, zones |  | [Firewall blocks ikev2 traffic but logs no drops or rejects](https://forums.opensuse.org/t/184842) |

1,218 topics (19%) match no theme: mostly single applications (16% of English titles; more in other languages, where the rules know fewer words).

## How it was made

- **Every topic, not a sample of the busy ones.** `scripts/forum-report.py crawl` walks the forum's public JSON API (no login, one request a second): 8,339 topics in the two years, matching the forum's own per-category counts. Support categories in every language count (English, German, Spanish, Dutch, Polish, Portuguese, Russian); announcements (mostly Tumbleweed snapshot posts), screenshots and forum feedback don't; Open Chat is counted apart.
- **Themes from titles and tags.** 35 themes, each a set of keywords in English and the common words of the other languages (`scripts/forum-report.py themes`). A topic can have several.
- **Coverage from the posts.** For a random sample of 300 topics, the first post and the accepted (or best) answer were read and each judged against YAiST's 118 actions: *fixes*, *helps*, *explains* or *none*. With 300 topics the shares are good to about ±5 points. The per-theme levels in the table combine the sample with YAiST's modules; they are a judgement, kept in [coverage.toml](coverage.toml) and updated when YAiST changes.
- **Knowledge base** from the six most-viewed threads per theme (solved ones first), each answer with a confidence level from the forum's own signals: accepted, who answered, likes, the asker's confirmation, and the release.

## What to build next

From the gaps the sample showed most often:

1. **Repair after a failed update or boot**: rebuild the initrd, check fstab and the bootloader, detect a half-done `zypper dup`, offer the snapshot to roll back to.
2. **Graphics health**: NVIDIA module missing for the running kernel, legacy drivers, holding a driver version, hybrid GPUs, Mesa from third-party repositories.
3. **zypper vendor conflicts**: Packman and third-party packages explained, and switched back to openSUSE's.
4. **SELinux**: a targeted allow for a blocked service instead of permissive mode; the SELinux switch and pattern.
5. **Small toggles**: autologin, Wayland or X11, lid and idle behaviour, starting a service, remote desktop.
6. **Set-ups people do by hand**: a Samba share (with firewall and SELinux), virtualization, scanners, audio overview.
7. **Clean up repositories**: unused and failing ones.
