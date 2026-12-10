<p align="center">
  <img src="assets/icons/hicolor/scalable/apps/org.opensuse.yaist.svg" width="200" alt="YAiST logo: an aardvark at a laptop">
</p>

# YAiST

A local, AI-assisted alternative to YaST for openSUSE. Manage the system by
asking in plain language, by typing `/commands`, or in classic panels. All
three run the same actions, and every change waits for your confirmation.

- Runs on any openSUSE: Leap, Tumbleweed, Slowroll and the immutable variants
  (immutable Leap, MicroOS, Aeon, Kalpa). Updates use `zypper up`,
  `zypper dup` or `transactional-update --continue` as fits; on immutable
  systems every change lands in one new snapshot, and YAiST shows when a
  reboot is needed to use it.
- The model runs locally (llama.cpp); nothing leaves the machine.
- Terminal UI and desktop GUI with the same layout.

Status: **prototype**.

## Try it

- **A ready system:** the [openSUSE YAiST image](https://download.opensuse.org/repositories/home:/lkocman:/YAiST/images/), openSUSE Leap 16 with GNOME and YAiST set up, including the local AI model, SELinux and Cockpit. The `install.iso` (in `iso/`) installs from a USB stick; the `raw.xz` runs in a virtual machine (UEFI). GNOME's initial setup asks for your account on the first boot. It's a community image from a home project for now: **the more people use it and tell us how it went, the sooner it can become more official.**
- **On your openSUSE:** add the repository for your distribution from [home:lkocman:YAiST](https://download.opensuse.org/repositories/home:/lkocman:/YAiST/) and `zypper install yaist yaist-gui` (`yaist-offline` adds the local model).
- **Without changing anything:** `/demo` in YAiST, the image in a VM, or from a checkout `scripts/clean-leap161-container.sh --gui` (YAiST in a throwaway container on your desktop).
- **The handbook:** <https://lkocman.github.io/YAiST>, generated from the code, so it describes what YAiST does now.

Contributing: code, the handbook and the knowledge base here; packaging on src.opensuse.org ([lkocman/YAiST](https://src.opensuse.org/lkocman/YAiST), lkocman/YAiST-offline, lkocman/opensuse-yaist-image, lkocman/release-notes-openSUSE); and testing on your hardware. Translations come later, once the code settles.

## Driven by what openSUSE users ask

We read every question asked on [forums.opensuse.org](https://forums.opensuse.org) in the past two years, **6,386 of them**, and sorted them into themes. Then we checked how YAiST handles them. In a random sample, YAiST already **fixes or helps with 30%** of what people ask. A [knowledge base](docs/knowledge-base/README.md) built from the forum's solved threads covers **another 32%**. The rest are bugs in applications or upstream, broken hardware and the like. The gaps are our roadmap; a monthly report keeps it current.

| # | What people ask | Topics | YAiST |
|---:|---|---:|---|
| 1 | Desktop: Plasma, GNOME, Wayland/X11, e.g. [Plasma Login Manager - Missing Package?](https://forums.opensuse.org/t/191875) | 1102 | 📖 explains it: none for the desktop itself; Troubleshoot collects logs |
| 2 | Boot: GRUB, BLS, EFI, Secure Boot, e.g. ['grub_is_cli_need_auth' not found, how to resolve?](https://forums.opensuse.org/t/185887) | 623 | 🟡 helps: Boot: kernels, default entry, kernel options, remove kernels, kdump; Snapshots: roll back |
| 3 | NVIDIA drivers, e.g. [Best way to install NVIDIA driver](https://forums.opensuse.org/t/185157) | 434 | 🟡 helps: Gaming & media: graphics driver set-up; Assistant: NVIDIA driver for the local model |
| 4 | zypper update/dup failures, e.g. [DUP Issue TW - nothing provides 'this-is-only-for-build](https://forums.opensuse.org/t/192672) | 412 | 🟡 helps: Packages: update system, conflicts as questions; PackageKit out of the way |
| 5 | Disks, filesystems, encryption, mounting, e.g. [Cannot use TPM 2.0 to decrypt LUKS encrypted root files](https://forums.opensuse.org/t/184868) | 403 | 📖 explains it: none |
| 6 | Installation (Agama, partitioning, USB), e.g. [Leap 16.0 online installer "not working"](https://forums.opensuse.org/t/190197) | 385 | 📖 explains it: none (YAiST runs on an installed system) |
| 7 | Network: Wi-Fi, Ethernet, DNS, VPN, e.g. [Anyone else having problems using Mullvad VPN since rec](https://forums.opensuse.org/t/182295) | 317 | 🟡 helps: Network: diagnose, DNS fix, static IP, DHCP, bridges; Firewall |
| 8 | Release upgrades (15.6 → 16, 16.0 → 16.1), e.g. [How to upgrade 15.6 to 16.0](https://forums.opensuse.org/t/190386) | 301 | ✅ fixes it: Upgrade: newer Leap, Tumbleweed, Slowroll, SLE, with a snapshot first and what's new |
| 9 | Repositories and mirrors, e.g. [Leap 16 repositories](https://forums.opensuse.org/t/190830) | 292 | ✅ fixes it: Repositories: openSUSE-repos or a fast mirror, clean up unused and failing ones, add, enable, disable, remove, non-oss, Flathub |
| 10 | Kernel, modules, kmp/DKMS, e.g. [Leap 16.0 - kernel 7.0.0](https://forums.opensuse.org/t/193230) | 268 | 🟡 helps: Boot: kernels and options; Troubleshoot: kernel log |
| 11 | Suspend, hibernate, power, e.g. [Hibernation no longer works](https://forums.opensuse.org/t/182988) | 244 | 📖 explains it: none |
| 12 | Sound and Bluetooth, e.g. [Cracking in audio stream (again) --- getting worse more](https://forums.opensuse.org/t/184898) | 211 | 🟡 helps: Troubleshoot: collect sound information |
| 13 | Other applications (office, mail, IDEs, …), e.g. [Libreoffice 26.2](https://forums.opensuse.org/t/191970) | 204 | ❌ not yet: Packages; Troubleshoot reports |
| 14 | Browsers: Firefox, Chrome, e.g. [Latest Update Has Borked the XDG Portals Used by Firefo](https://forums.opensuse.org/t/185010) | 193 | 🟡 helps: Gaming & media: openh264 and codecs; Packages |
| 15 | YaST gone, Cockpit, Myrlyn, e.g. [Aus Usersicht, soll oder sollte YaST wirklich abgelöst ](https://forums.opensuse.org/t/186447) | 189 | ✅ fixes it: YAiST itself |
| 16 | Virtualization and containers, e.g. [Virtualbox not launching](https://forums.opensuse.org/t/184172) | 187 | 🟡 helps: Containers: distrobox; Network: bridges |
| 17 | Updates in general, PackageKit, offline updates, e.g. [Security Update: Updating kmozillahelper keeps failing](https://forums.opensuse.org/t/187087) | 183 | 🟡 helps: Packages: updates banner, update system; Snapshots: roll back |
| 18 | Displays: monitors, resolution, scaling, e.g. [openSUSE Leap 15.6: zu geringe Bildschirmauflösung 1024](https://forums.opensuse.org/t/181997) | 176 | 🟡 helps: Boot: kernel options (nomodeset, brightness); Troubleshoot: kernel log |
| 19 | Immutable: Aeon, Kalpa, MicroOS, transactional-update, e.g. [Will Leap 16 be (also) immutable?](https://forums.opensuse.org/t/181440) | 168 | 🟡 helps: Package changes go through transactional-update on immutable systems (live settings such as the firewall change at once) |
| 20 | Sharing and remote: Samba, NFS, SSH, RDP/VNC, e.g. [SSH with Public Key in openSUSE 15.6](https://forums.opensuse.org/t/181062) | 154 | 🟡 helps: Firewall: services and ports; SELinux: booleans and labels |

✅ YAiST actions do it · 🟡 they diagnose it or do part of it · 📖 the knowledge base explains it · ❌ not yet. All 35 themes, the trends, how we counted and what's next: **[the forum analysis](docs/forums/README.md)**.

**[openSUSE Handbook](https://lkocman.github.io/YAiST/)**: every operation
shown in YAiST, by asking the assistant and in the terminal. Latest build
from main: [HTML](https://lkocman.github.io/YAiST/) ·
[PDF](https://lkocman.github.io/YAiST/opensuse-handbook.pdf) ·
[EPUB](https://lkocman.github.io/YAiST/opensuse-handbook.epub)
[![Handbook build](https://github.com/lkocman/YAiST/actions/workflows/handbook.yml/badge.svg?branch=main)](https://github.com/lkocman/YAiST/actions/workflows/handbook.yml)

**Packages**: built in the OBS project
[home:lkocman:YAiST](https://build.opensuse.org/project/show/home:lkocman:YAiST)
for Tumbleweed, Slowroll and Leap 16; see [Installing](#installing).
[![OBS build](https://build.opensuse.org/projects/home:lkocman:YAiST/packages/YAiST/badge.svg)](https://build.opensuse.org/package/show/home:lkocman:YAiST/YAiST)

![YAiST welcome screen on openSUSE Leap 16.0: modules on the left; in the middle, a banner saying openSUSE Leap 16.1 is available with Upgrade to 16.1 and What's new, and two updates waiting below it; the AI conversation on the right](docs/screenshots/welcome.png)

## Examples

**Conflicts are questions, not failures.** Here zypper found three conflicts
in one install. Each comes up in turn with zypper's own solutions, and a
summary follows before anything is changed:

![A package conflict dialog: "Package conflict 1 of 3", busybox-which conflicts with which, with zypper's solutions to pick from](docs/screenshots/package-conflict.png)

**What's new while you wait.** During an upgrade to a new Leap release,
YAiST offers to tell what changes. It shows the release-notes entries that
concern this system (hardware, desktop, installed packages), each a link,
and the local model sums them up:

![The conversation during an upgrade to Leap 16.1: six of 107 release-notes entries that concern this system, such as GDM and PipeWire, with links, and a short summary below](docs/screenshots/whats-new.png)

**Reporting a problem, when you decide to.** A failed change offers a
prefilled openSUSE Bugzilla report or YAiST issue, the likelier one first,
with what was run and its output already in it:

![A failed package install: hplip's %post script failed, with "Report a Tumbleweed bug" suggested and "Report a YAiST issue" next to it](docs/screenshots/report.png)

**Ask from the panel.** With the `yaist-applet` package, the YAiST logo
sits in the desktop's panel (Plasma, Xfce, or GNOME with the AppIndicator
extension). Click it and a small window with only the conversation opens
under it, like the panel's own menus. Here "install rancher on this
machine" turns into the Run Rancher card, waiting for Confirm:

![The YAiST logo in the GNOME top bar over a Christmas openSUSE wallpaper, with the small Ask YAiST window open under it: the end of the Run Rancher plan, its commands and description, with Confirm, Edit and Cancel](docs/screenshots/applet-rancher.png)

**Familiar commands work too.** `zypper in fish`, `sudo systemctl restart
sshd` or `zypper --releasever 16.1 dup` typed in the prompt give the same
confirmation card as asking in plain language. Every card shows the terminal
command it stands for and, after a change, exactly what YAiST ran.

Try any of these without changing anything: type `/demo` in the prompt for
the made-up scenes, e.g. `/demo whats-new` or `/demo report-distro`.

## Modules

YAiST opens on a **welcome screen** that takes over from openSUSE-welcome:
starting points (updates, snapshot, software, users, firewall, new releases),
questions to try, the system at a glance and links into the community.

System (hostname, time zone, NTP), Users, Firewall
(firewalld), SELinux, Packages and Repositories (zypper, OBS community
repositories and Flatpak remotes), Gaming & media (Steam, graphics drivers,
SELinux gaming policy, codecs), Printers (CUPS, driverless IPP, HP devices
through HPLIP, like YaST's printer module), Snapshots (snapper: compare, create, roll back) and Upgrade
(Tumbleweed/Slowroll: `zypper dup`; Leap: move to a newer release with the
repositories switched to it, like opensuse-migration-tool).

## How it works

- **Rust,** in one workspace. Every module declares **actions**: an id, a title, a risk level (read, change, dangerous) and typed parameters. The same actions drive the panels, the `/commands` and the assistant's tool calls; the handbook's terminal commands are generated from them too.
- **Crates:** `yaist-core` (actions, validation, running commands, D-Bus through zbus), `yaist-modules` (the modules and the knowledge base), `yaist-agent` (the assistant), `yaist-ui` (the session both clients share).
- **Clients:** the window is [egui](https://github.com/emilk/egui)/eframe (OpenGL, Wayland and X11), the terminal UI [ratatui](https://ratatui.rs); the same layout in both. `yaist run` and `yaist ask` work from a shell.
- **Safety:** reading runs as you. A change becomes a plan you confirm, with the commands it stands for. Root comes only through polkit: D-Bus calls the services check themselves, pkexec for single commands, and `yaist-helper` for multi-step changes (upgrades, snapper), which runs one fixed operation per call and checks every argument again.
- **The model:** Qwen3-4B-Instruct-2507 (GGUF, Q4_K_M) on llama.cpp's `llama-server` with Vulkan, from the `yaist-offline` package, through the OpenAI-compatible API with tool calling and a 32k context. It uses the discrete GPU (through switcheroo on machines with two), or the CPU when there is none, and says so. Nothing leaves the machine.
- **The knowledge base** is Markdown built from forum threads and project documentation, compiled in and searched locally.
- **Packaging:** the packages are git repositories on src.opensuse.org, built in the Open Build Service project home:lkocman:YAiST; a bot proposes the new snapshot after every change here.

More: [PLAN.md](PLAN.md) (design and security model), [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) (building and settings), [docs/SYSTEM-INTERFACES.md](docs/SYSTEM-INTERFACES.md) (what YAiST runs and calls).

## Installing

Packages are built in the OBS project
[home:lkocman:YAiST](https://build.opensuse.org/project/show/home:lkocman:YAiST).
Add the repository for your distribution:

```sh
# openSUSE Tumbleweed
sudo zypper ar https://download.opensuse.org/repositories/home:/lkocman:/YAiST/openSUSE_Tumbleweed/home:lkocman:YAiST.repo
# openSUSE Slowroll
sudo zypper ar https://download.opensuse.org/repositories/home:/lkocman:/YAiST/openSUSE_Slowroll/home:lkocman:YAiST.repo
# openSUSE Leap 16.0
sudo zypper ar https://download.opensuse.org/repositories/home:/lkocman:/YAiST/16.0/home:lkocman:YAiST.repo
# openSUSE Leap 16.1
sudo zypper ar https://download.opensuse.org/repositories/home:/lkocman:/YAiST/16.1/home:lkocman:YAiST.repo
```

Then install it and start the local AI:

```sh
sudo zypper ref                           # trust the project's signing key when asked
sudo zypper in yaist-gui                  # desktop and terminal; yaist for the terminal only
sudo systemctl enable --now yaist-llm
yaist-gui                                 # or: yaist
```

`yaist` requires the local model, `yaist-offline`: Qwen3-4B with llama.cpp,
about 2.5 GB, nothing downloaded at run time. It runs as the sandboxed
`yaist-llm` service, which is not enabled on its own; until it runs, panels
and `/commands` work and the conversation says how to start it.

## More

- [docs/handbook](docs/handbook): the openSUSE Handbook's source, one
  chapter per module
- [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md): running from source, the
  command line, privileges, configuration, demos and screenshots
- [docs/SYSTEM-INTERFACES.md](docs/SYSTEM-INTERFACES.md): the actions,
  the `/command` language, completion, tool calls and privileged
  operations, as an interface for other front ends
- [PLAN.md](PLAN.md): the design
- [hackweek26-plan.md](hackweek26-plan.md): the Hackweek 26 plan (30 Nov –
  4 Dec 2026): every module again, for a newcomer's first three months
- [docs/LICENSING.md](docs/LICENSING.md): licensing

## License

Apache-2.0. Bundled fonts are OFL-1.1. Details in
[docs/LICENSING.md](docs/LICENSING.md), [NOTICE](NOTICE) and
[REUSE.toml](REUSE.toml).
