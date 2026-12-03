# Installing software: rpm, Flatpak, AppImage

Questions about getting applications onto the system came up in 148 topics over the past two years: Flatpak errors, missing libraries and software centres that do not load.

## A Flatpak app says "No encryption support ... Electron has detected that encryption is not available on your keyring"

Element (and other Electron apps) started using the secret store for their data, and the Flatpak needed permission to reach it. The Flathub package of Element gained that permission in a fix (flathub PR "Add secret access"). What helped: update the Flatpak so you have the fixed build; do not choose "Use no encryption" unless you accept weaker storage.

```sh
flatpak update
```

In YAiST: not yet: updating Flatpak apps ("Packages → Install Flatpak app" only installs).

Threads: [Flathub Element no encryption support error](https://forums.opensuse.org/t/187011)

Confidence: medium (accepted, one like, asker confirmed, Tumbleweed 2025; the answer links the cause and does not show the command); reviewed: no

## "Decompressed delta part exceeds configured limit" when updating a Flatpak

The error comes from Flatpak's delta updates (Tumbleweed shipped Flatpak 1.18.0; the problem appeared with a new Firefox build). The workaround from the Flatpak issue the thread links to (not from the thread itself) is to update without deltas:

```sh
flatpak update --no-static-deltas
```

In YAiST: not yet: updating Flatpak apps.

Threads: [Flatpak firefox update failed: decompressed delta part](https://forums.opensuse.org/t/195434)

Confidence: high (accepted, 2 likes, asker confirmed, Tumbleweed 2026); reviewed: no

## A package needs an old library nothing provides (libnsl.so.1, libssl.so.1.1, libboost)

Tumbleweed removes old library versions. `libnsl.so.1` needs an old glibc, so `libnsl1` cannot be installed cleanly. A suggested hack is a symlink from `libnsl.so.3` to `libnsl.so.1`, which can break things. For RStudio the repository package failed with `nothing provides 'libboost_filesystem.so.1.86.0()(64bit)'`; the user installed Posit's official RPM, which then needed `libssl.so.1.1`, supplied from a third-party download. Both routes are risky: do not use zypper's "break the package" solution, and prefer a Flatpak or a container with a distribution that still has the library.

In YAiST: "Packages → Search Flatpak apps" and "Packages → Install Flatpak app", or "Containers and Rancher → Create box" (helps; neither fixes the missing library itself).

Threads: [How to install libnsl.so.1 in Tumbleweed](https://forums.opensuse.org/t/183885), [How to install RStudio desktop?](https://forums.opensuse.org/t/184125)

Confidence: low (hacks and third-party packages; reply from newer members with 0-1 likes); reviewed: no

## Discover shows "Unable to load applications, please verify internet connectivity"

On several Tumbleweed machines Discover's Home tab failed while updates and "All Applications" worked. The reply says the problem was resolved on the server side and that no system update was needed.

In YAiST: not yet: nothing to fix on the machine; "Network → Diagnose" rules out a local network problem.

Threads: [Discover "Unable to load applications"](https://forums.opensuse.org/t/187152)

Confidence: low (accepted but one-line answer from a newer member, no likes; the cause is not given); reviewed: no

## Discover shows "Unable to load applications, please verify internet connectivity"

On several Tumbleweed machines Discover's Home tab failed while updates and Flatpaks worked. A later reply says it was solved without any system update, so it was a server-side problem. Try again later, and use YAiST or zypper for updates.

In YAiST: Packages → Update system; Packages → Stop PackageKit if you want Discover out of the way.

Threads: [Discover "Unable to load applications" on multiple Tumbleweed PCs](https://forums.opensuse.org/t/187152)

Confidence: low (accepted but no cause given, answerer a newer member, 2025); reviewed: no
