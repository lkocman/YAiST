# Codecs and video playback

Missing video and audio codecs, black video, and Packman came up in 143 topics over the past two years.

## mpv or a browser shows a black screen: "libopenh264: Unable to create decoder"

After a Tumbleweed snapshot, H.264 video (Twitch, mpv) failed with `[vd] Failed to initialize a decoder for codec 'h264'`, although openh264 was installed. The user fixed it by enabling Packman and switching the multimedia packages to Packman's builds:

```sh
sudo zypper dup --allow-vendor-change
```

(with the Packman repository enabled). This changes the vendor of many packages; a snapshot lets you undo it. Tumbleweed, July 2025, a problem of that snapshot.

In YAiST: fixes: "Gaming & media → Full codecs (Packman)" (takes a snapshot first, switches ffmpeg, GStreamer and VLC to Packman). "Gaming & media → Install openh264" for the official codec only.

Threads: [Unable to play h264 video in mpv on latest Tumbleweed](https://forums.opensuse.org/t/186237)

Confidence: medium (accepted, 2 likes, asker confirmed, but tied to one snapshot and uses vendor change); reviewed: no

## VLC says: "could not decode the format eac3" (or another codec) on Leap 15.6

The openSUSE repositories lack some patent-encumbered decoders. Packman has them. In YaST Software, open View → Repositories, select Packman, and use "Switch system packages to the versions of this repository". After the switch most formats play. Leap 15.6.

In YAiST: fixes: "Gaming & media → Full codecs (Packman)".

Threads: [Do I need to install a codec?](https://forums.opensuse.org/t/183326)

Confidence: medium (accepted, asker confirmed, regular member, Leap 15.6); reviewed: no

## "Adding repository Packman Repository failed" on Leap 16

In June 2025, during the Leap 16 beta, there was no Packman repository for Leap 16 yet; the answer was to wait. It may exist now, so check the Packman site, and use openh264 meanwhile. Outdated.

In YAiST: helps: "Gaming & media → Install openh264"; "Repositories → List repositories" shows whether a repository answers.

Threads: [Adding repository Packman Repository failed?](https://forums.opensuse.org/t/185688)

Confidence: low (accepted, but written for the 16 beta; the situation has likely changed); reviewed: no

## No H.264 playback on a fresh Leap 16.0 (GNOME): VLC says "Codec 'h264' is not supported"

`libopenh264-8` was installed. Firefox played some H.264 videos, smplayer and mpv worked, while VLC, Totem and Showtime complained about a missing decoder. No solution in the thread; people confirmed it differs from the release candidate. Open at the time (October 2025). Packman for Leap 16 or Flatpak apps (which bring their own codecs) are the usual way out.

In YAiST: helps: "Gaming & media → Install openh264" and "Gaming & media → Full codecs (Packman)".

Threads: [No h264 support on Leap 16.0](https://forums.opensuse.org/t/188585)

Confidence: low (accepted flag, but the answer only reports what works; no fix); reviewed: no

## "zypper dup" asks about a key for vlc-codecs

The repository key had expired. Remove the old `gpg-pubkey` with `rpm --erase --allmatches`, run `zypper clean -a` and `zypper ref`, and accept the new key; full steps in the upgrade page.

In YAiST: helps: "Packages → Clean caches".

Threads: [Distupgrade error: Key for vlc-codecs](https://forums.opensuse.org/t/196759)

Confidence: high (accepted, answered by a moderator, 6 likes, Slowroll 2026); reviewed: no
