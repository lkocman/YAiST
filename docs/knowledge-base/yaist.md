# YAiST itself

Questions about YAiST: where to get it, a ready-made system with it, how to try it without changing anything, and where its handbook is. These answers summarise YAiST's own documentation; for anything else, see the handbook at https://lkocman.github.io/YAiST/ and the project at https://github.com/lkocman/YAiST.

## Is there a preconfigured image with YAiST?

Yes: the openSUSE YAiST image, openSUSE Leap 16 with GNOME and YAiST set up, including the local AI model (yaist-offline), SELinux and Cockpit. It is built on the Open Build Service in home:lkocman:YAiST, package opensuse-yaist-image, and published at https://download.opensuse.org/repositories/home:/lkocman:/YAiST/images/ (the file names change with every build):

- `…install.iso` (in `iso/`): write it to a USB stick and boot from it; it installs the system to the computer's disk. UEFI only.
- `…raw.xz`: the disk image itself, for a virtual machine or to write to a disk directly.

On the first boot, GNOME's initial setup asks for the language, the keyboard, the time zone and your account; then YAiST is there, in the applications menu. It is a community image from a home project for now: the more people use it and tell us how it went (https://github.com/lkocman/YAiST/issues), the sooner it can become more official.

Only want to try YAiST? You don't need the image for that: see "How can I try YAiST without changing my computer?".

In YAiST: "Welcome → /demo" (explains it): the demo shows YAiST without changing anything; the image itself comes from the Open Build Service.

Threads: [opensuse-yaist-image on the Open Build Service](https://build.opensuse.org/package/show/home:lkocman:YAiST/opensuse-yaist-image), [Image downloads](https://download.opensuse.org/repositories/home:/lkocman:/YAiST/images/), [YAiST on GitHub](https://github.com/lkocman/YAiST)

Confidence: high (YAiST's own image, checked December 2026); reviewed: no

## How can I try YAiST without changing my computer?

Three ways, from the quickest:

- **The demo:** type `/demo` in YAiST. It plays a tour by itself, and confirming a plan there changes nothing on the computer.
- **A virtual machine:** run the raw image of the openSUSE YAiST image (`…raw.xz` from https://download.opensuse.org/repositories/home:/lkocman:/YAiST/images/) in GNOME Boxes or virt-manager, with UEFI firmware.
- **A clean container,** from a git checkout of YAiST: `scripts/clean-leap161-container.sh --gui` (or `clean-tumbleweed-container.sh`) starts YAiST as root in a throwaway openSUSE container, drawing on your desktop; nothing it changes reaches your system, and the container is gone when you close it. `scripts/demo.sh` plays the demo that way, `--kiosk` loops it for a talk or a booth, `--live` lets confirmed changes really run, inside the container only.

In YAiST: "Welcome → /demo" (explains it): the tour that changes nothing.

Threads: [YAiST's development notes: clean containers](https://github.com/lkocman/YAiST/blob/main/docs/DEVELOPMENT.md), [Image downloads](https://download.opensuse.org/repositories/home:/lkocman:/YAiST/images/)

Confidence: high (YAiST's own tools, December 2026); reviewed: no

## How do I install YAiST on the openSUSE I already have?

Add YAiST's repository for your distribution from https://download.opensuse.org/repositories/home:/lkocman:/YAiST/ (`16.0`, `16.1`, `openSUSE_Tumbleweed` or `openSUSE_Slowroll`) and install `yaist` (the terminal version) and `yaist-gui` (the window). The local AI model is a separate package, `yaist-offline`; YAiST works without it, through its panels and `/commands`. For example on Leap 16.1:

```sh
sudo zypper addrepo --refresh https://download.opensuse.org/repositories/home:/lkocman:/YAiST/16.1/ yaist
sudo zypper install yaist yaist-gui
```

In YAiST: none (YAiST isn't installed yet when you ask this).

Threads: [YAiST repositories](https://download.opensuse.org/repositories/home:/lkocman:/YAiST/), [YAiST on GitHub](https://github.com/lkocman/YAiST)

Confidence: high (YAiST's own packages, December 2026); reviewed: no

## Where is YAiST's handbook?

At https://lkocman.github.io/YAiST/ (HTML, PDF and EPUB), and it ships with YAiST. Its instructions are YAiST's own actions: they are generated from the code and checked on every change, so they describe what YAiST does now. It grew out of the research behind YAiST: thousands of questions from the openSUSE forums, the knowledge base built from their solved threads, and every upgrade path.

In YAiST: "Welcome → /demo" (explains it): its last stop opens the handbook.

Threads: [The openSUSE YAiST handbook](https://lkocman.github.io/YAiST/)

Confidence: high (YAiST's own documentation, December 2026); reviewed: no

## How can I contribute to YAiST?

Welcome! Where to start depends on what you like doing:

- **Code, the handbook, the knowledge base:** https://github.com/lkocman/YAiST, with issues and pull requests. docs/DEVELOPMENT.md explains building (no Rust toolchain needed: `scripts/build-in-container.sh`), CLAUDE.md the few rules the code relies on. A change users can notice comes with its handbook update (docs/handbook), and client changes with before and after screenshots. Knowledge base answers live in docs/knowledge-base, one page per theme, each with its forum threads and confidence.
- **Packaging:** the packages are git repositories on src.opensuse.org, built in the Open Build Service project home:lkocman:YAiST: lkocman/YAiST (yaist.spec; after every change on GitHub a bot proposes the new snapshot there), lkocman/YAiST-offline (the local AI model), lkocman/opensuse-yaist-image (the KIWI description of the openSUSE YAiST image) and lkocman/release-notes-openSUSE (Leap's release notes, for YAiST's "what's new").
- **Testing:** try the openSUSE YAiST image or the packages on your hardware, and tell us what worked and what didn't: https://github.com/lkocman/YAiST/issues. That is also what makes the image more official.

Translations come later, once the code settles.

In YAiST: "Community → Report a problem" (helps): with target yaist it opens a YAiST issue on GitHub, filled in.

Threads: [YAiST on GitHub](https://github.com/lkocman/YAiST), [YAiST packages on src.opensuse.org](https://src.opensuse.org/lkocman/YAiST), [home:lkocman:YAiST on the Open Build Service](https://build.opensuse.org/project/show/home:lkocman:YAiST)

Confidence: high (YAiST's own project, December 2026); reviewed: no
