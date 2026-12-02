# Other applications (office, mail, IDEs, ...)

Questions about single applications came up 204 times over the past two years; most are one-off, a few repeat: codecs, third-party repositories and Flatpak versus RPM.

## Signal Desktop says it is too old and blocks sending (RPM from network:im:signal)

Signal's servers refuse old clients, and the community RPM (8.5.0) was behind the required version. Besides waiting for the repository, a user switched to the AppImage Signal provides, and kept the old data by copying the profile directory (the command below is ours; the thread only describes the copy) over (back up first):

```sh
cp -a "$HOME/.config/Signal/." "$HOME/.config/Signal AppImage/"
```

A Flatpak is another way, the asker noted.

In YAiST: Packages → Search Flatpak apps and Install a Flatpak app; the AppImage route is not yet.

Threads: [Signal-desktop 8.5.0 out-of-date?](https://forums.opensuse.org/t/194660)

Confidence: high (accepted, asker confirmed, answer has 7 likes, Tumbleweed 2026; the answerer is a new member); reviewed: no

## Blender Cycles does not see my AMD RX 9070 XT with HIP, although ROCm is installed

Tumbleweed has no official ROCm packaging. The reply says a working setup exists and points to a user fix on Reddit, but the thread has no steps. Treat it as open.

In YAiST: not yet: nothing sets up ROCm or compute drivers.

Threads: [HIP GPU not recognized even with ROCm (Blender)](https://forums.opensuse.org/t/186723)

Confidence: low (accepted but no steps given, Tumbleweed 2025); reviewed: no

## Kdenlive renders fail with "Unsupported video codec: libx264"

The openSUSE repositories ship ffmpeg without H.264 encoding, and openh264 does not provide libx264. The answer is to install ffmpeg from Packman, which has H.264 (`opi codecs` below is our suggestion for doing that). The same Kdenlive from Flathub does not have the problem.

```sh
opi codecs
```

In YAiST: Gaming & media → Full codecs (Packman) switches ffmpeg to Packman and snapshots first; Packages → Install Flatpak app for the Flathub Kdenlive.

Threads: [Kdenlive - Unsupported video codec: libx264](https://forums.opensuse.org/t/183464)

Confidence: high (accepted, answered by a moderator, asker confirmed, Tumbleweed 2025); reviewed: no

## How do I install Claude Code and Claude Desktop on openSUSE?

Anthropic offers no openSUSE RPM. One user installs with Anthropic's native installer, which puts files under `~/.local` and needs no root; read the installer from Anthropic's own site before running it. There is no sandbox: the tool can change your system. Nothing else is settled in the thread.

In YAiST: not yet: no action installs it.

Threads: [Best way to use Claude code and Claude desktop](https://forums.opensuse.org/t/196621)

Confidence: low (accepted, new member, one user's experience); reviewed: no

## Emacs prints lexical-binding warnings for every system .el file at startup

A Tumbleweed update made Emacs enforce the lexical-binding cookie, so site files without it warn. A temporary workaround is hiding that one warning type, in `~/.emacs`; it only silences the warnings.

```elisp
(add-to-list 'warning-suppress-types '(files missing-lexbind-cookie))
```

In YAiST: not yet: configuring applications is out of scope.

Threads: [Updated emacs spews lexical-binding warnings](https://forums.opensuse.org/t/195790)

Confidence: medium (accepted, answer from a newer member without likes, Tumbleweed August 2026; a workaround only); reviewed: no
