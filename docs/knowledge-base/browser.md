# Browsers: Firefox, Chrome

Firefox and Chrome problems (crashes, updates failing, wrong desktop portal, video acceleration) came up in 193 topics over the past two years.

## Firefox and Chrome use the GTK file dialog instead of the KDE one, and the wallet asks for the password at every login

After a Tumbleweed update the browsers picked the GTK portal although all settings pointed to the KDE portal, and KWallet prompted at every reboot and signed the user out of sites. Both were KDE bugs. A later `kwallet` update fixed it, and the KDE portal came back without further changes. Update the system (`sudo zypper dup`) and reboot. Tumbleweed, May 2025.

In YAiST: fixes: "Packages → Update system".

Threads: [Latest update borked the XDG portals used by Firefox and Chrome](https://forums.opensuse.org/t/185010)

Confidence: medium (accepted, asker confirmed, newer member, a one-time bug of May 2025); reviewed: no

## Flatpak Firefox fails to update: "Decompressed delta part exceeds configured limit"

Full error: `Error: While pulling app/org.mozilla.firefox/x86_64/stable from remote flathub: Decompressed delta part exceeds configured limit of …`. The thread says it is a known Flatpak bug with delta updates (Flatpak 1.18.0; 1.18.1 had just come out) and points to a Flatpak issue whose workaround is to not use delta updates. The thread does not give the exact command. Waiting for a newer Flatpak is the other option. Tumbleweed, August 2026.

In YAiST: not yet: updating a single Flatpak without deltas. "Packages → Remove Flatpak app" and install it again is a fallback that the thread did not test.

Threads: [Flatpak Firefox update failed: Decompressed delta part](https://forums.opensuse.org/t/195434)

Confidence: medium (accepted, 2 likes, asker confirmed, but the exact fix is not in the answer); reviewed: no

## Updating Chrome fails: "Subkey … has no valid binding signature"

Full message: `error: Subkey 32ee5355a6bc6e42 of key 7721f63bd38b4796 (Google Inc. (Linux Packages Signing Authority) …) has no valid binding signature`, with `NOTTRUSTED` for the package. It was a problem of the installed `rpm` with Google's new key, not a broken download. Update the system so `rpm` itself is updated, then retry:

```sh
sudo zypper dup
```

Tumbleweed, February 2025.

In YAiST: fixes: "Packages → Update system".

Threads: [Chrome signature failure](https://forums.opensuse.org/t/182405)

Confidence: medium (accepted, asker confirmed, regular member, Tumbleweed February 2025); reviewed: no

## Firefox crashes again and again

Two different cases. On Leap 15.6 the crashes showed `Exiting due to channel error`; a Mesa downgrade from Packman only helped for a day. A moderator showed that Firefox received a SIGTERM from another process of the same user, and asked for the journal to find which one: open, no cure. On Tumbleweed (Firefox 149, crash in `libgallium`) the cause was the preference `media.cubeb.backend` set to `alsa` in `about:config`; resetting it removed the crashes, but Firefox then changes the volume of audio streams again (a known PulseAudio behaviour).

In YAiST: helps: "Troubleshoot → Crashes" collects the crash list and the stack trace for a bug report.

Threads: [Firefox crashing like there is no tomorrow](https://forums.opensuse.org/t/187504), [Frequent crashes on Firefox](https://forums.opensuse.org/t/193087)

Confidence: medium (Tumbleweed case: accepted, asker confirmed, newer member, 2026; the Leap 15.6 case is open); reviewed: no

## How do I enable hardware video decoding in Firefox with an NVIDIA GPU?

`nvidia-vaapi-driver` is not in the official openSUSE repositories. The asker compiled it from its GitHub project and it worked. This builds software outside the package manager, so it is not updated with the system.

In YAiST: not yet: it would need a packaged `nvidia-vaapi-driver`.

Threads: [Hardware video acceleration in Firefox, NVIDIA 16 series](https://forums.opensuse.org/t/183970)

Confidence: low (asker's own answer, compiled by hand, not confirmed by others); reviewed: no
