# Repositories and mirrors

Repository problems came up 292 times over the past two years: Packman and codecs on new releases, mirrors and DNS that break downloads, and third-party repositories that do not fit a snapshot.

## "File ... not found on medium 'https://download.nvidia.com/opensuse/tumbleweed'" when updating

In March 2025 the NVIDIA repository for Tumbleweed listed a new driver (570.133.07) whose package files were missing, so the update failed with a file not found error for `nvidia-gl-G06`. It was a packaging problem on the server side, tracked in Bugzilla, and the repository worked again a few days later. Wait, refresh the metadata and try again.

```sh
sudo zypper clean --all
sudo zypper refresh
```

In YAiST: Packages → Clean caches and refresh does exactly that.

Threads: [nvidia-gl-G06 missing error with the NVIDIA Tumbleweed repo](https://forums.opensuse.org/t/183578)

Confidence: medium (accepted, answered by a moderator with 3 likes, but a one-off server problem from 2025); reviewed: no

## How do I get Packman and the codecs on Leap 16?

When Leap 16.0 was new there was no Packman repository for it yet (June 2025: "Adding repository Packman Repository failed"). By January 2026 there is one, and the advice is to add only its Essentials part (codecs, ffmpeg, working video in Firefox and Chromium, KDE and GNOME multimedia), with priority 90, then switch the codec packages to it. Flatpaks are the other route for desktop apps outside the RPM repositories.

```sh
sudo zypper ar -cfp 90 https://ftp.gwdg.de/pub/linux/misc/packman/suse/openSUSE_Leap_16.0/Essentials/ packman-essentials
sudo zypper dup --from packman-essentials --allow-vendor-change
```

The second command changes the vendor of the codec packages to Packman; read the list zypper shows before agreeing. On a Leap 16 beta a user got Firefox video working with `mozilla-openh264` plus `opi codecs`; note that `opi codecs` is itself the Packman route (it adds Packman and switches the codecs to it). Without Packman, the official route is openh264 only (`mozilla-openh264`, `libopenh264`), which covers H.264 for video calls and browsers but not every format.

In YAiST: Gaming & media → Install openh264 is the safe default; Gaming & media → Full codecs (Packman) uses opi and takes a snapshot first.

Threads: [Packman Repository failed on Leap 16](https://forums.opensuse.org/t/185688), [Leap 16 repositories](https://forums.opensuse.org/t/190830), [ffmpeg-6 choice on Leap 16](https://forums.opensuse.org/t/186250)

Confidence: high (accepted, answered by a moderator with 2 likes, Leap 16.0, January 2026); reviewed: no

## Tumbleweed or Slowroll will not update: "Curl error 56 ... Connection reset by peer"

Downloads from `cdn.opensuse.org` failed with a reset connection while other sites worked. The cause was the user's provider, probably filtering DNS answers. Putting other DNS servers (Quad9, 9.9.9.9, and a digitalcourage server) into the router made the standard CDN work again; the asker still could not ping the mirror but updates went through.

In YAiST: Network → Diagnose finds out whether DNS is the failing step; Network → Set DNS servers changes them for one connection; Repositories → Find a fast mirror lists alternatives to the CDN.

Threads: [Tumbleweed and Slowroll repositories not updating - curl errors](https://forums.opensuse.org/t/182106)

Confidence: medium (accepted, asker confirmed, answer by a regular member, Tumbleweed and Slowroll 2025); reviewed: no

## zypper dup says "nothing provides 'this-is-only-for-build-envs' needed by ffmpeg-8-mini-libs"

With the VLC repository enabled (no Packman), `zypper dup` listed many problems for the `ffmpeg-8-mini-libs` package. The conflict came from the snapshot's packaging and was solved in snapshot 20261005; refresh and update again after a newer snapshot reaches your mirror. Until then, do not accept a solution that removes packages you need.

In YAiST: Packages → Clean caches and refresh, then Packages → Update system.

Threads: [This is only for build envs again in VLC repo and ffmpeg-8-mini-libs](https://forums.opensuse.org/t/196477)

Confidence: medium (accepted, 2 likes, but a transient snapshot problem from October 2026 and the answer says only "seems solved"); reviewed: no

## No graphical login after the kernel 6.12 update with the CUDA repository

In December 2024 a user with NVIDIA's open CUDA driver got no GUI on the new Tumbleweed kernel 6.12 but could use TTY2; booting kernel 6.11 worked. The suspected cause was an upstream NVIDIA open module issue with kernel 6.12 whose patches were not yet applied. It is a warning, not a fix: choose the older kernel at the boot menu until the driver catches up.

In YAiST: Kernel and boot → Boot by default with the entry from Kernel and boot → Kernels.

Threads: [No GUI on boot with new kernel 6.12 and CUDA repository](https://forums.opensuse.org/t/181277)

Confidence: low (answered by the poster, not confirmed, December 2024); reviewed: no

## Two repository keys come back every time I delete them (Leap 16.0)

A known bug (boo#1291447): keys removed with `rpm -e gpg-pubkey-…` were imported again on the next refresh. Removing them with `rpmkeys --delete <key id>` made them stay gone.

In YAiST: "Repositories → List repositories" shows which repositories are enabled; deleting a key is not yet an action.

Threads: [Specific repo keys (actually 2): re-appearing always after deletion](https://forums.opensuse.org/t/197484)

Confidence: medium (accepted (the bug link), workaround from a moderator; Leap 16.0, November 2026); reviewed: no
