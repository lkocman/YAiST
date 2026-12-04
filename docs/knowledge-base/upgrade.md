# Release upgrades (15.6 → 16, 16.0 → 16.1)

Upgrading between releases, and big Tumbleweed or Slowroll upgrades that went wrong, came up in 301 topics over the past two years.

## Can I upgrade Leap 15.6 to Leap 16?

Yes. One user did it before the release: looked at the repositories of a Leap 16 system, replaced the 15.6 repositories with them and ran `zypper dup --allow-vendor-change`. Today the supported way is the migration tool (`opensuse-migration-tool`). Take a snapshot first so you can roll back. That thread predates the 16.0 release and the manual repository swap is not the documented path.

In YAiST: fixes: "Upgrade → Upgrade" with target `leap:16.0` (takes a snapshot first, disables repositories that may not work). "Upgrade → Latest release" says whether one is out.

Threads: [Upgrade Leap 15.6 to 16?](https://forums.opensuse.org/t/181495)

Confidence: medium (accepted, answered by a moderator with 2 likes, but written before 16.0 existed; manual method); reviewed: no

## After migrating to Leap 16.0 the system shows only a loading icon, and the installer shows a black screen

The migration tool had been used with an option for Agama ticked; the system then hung at boot, and the 16.0 installer showed a black screen with a blinking cursor. What fixed it: a fresh install keeping `/home` and the other partitions, started with the `nomodeset` boot option to get Agama's web interface. The new system also needed `nomodeset` to boot with a usable screen (800x600 at best), so the display problem stayed open. Leap 16.0.

In YAiST: helps: "Kernel and boot → Add boot option" (`nomodeset`); "Snapshots → Roll back" if the migration had taken a snapshot first.

Threads: [Migration to Leap 16.0 failed](https://forums.opensuse.org/t/189529)

Confidence: medium (accepted, asker confirmed, newer member; the fix was a reinstall and left a display problem open); reviewed: no

## Virtual machines show a black screen after a Tumbleweed update

After snapshot 20250328 QEMU guests (a Windows 11 one, not the Linux one) hung at a black screen with a busy CPU. The cause was the update of `qemu-ovmf-x86_64` to 202502. Going back to the previous version fixed it; a reinstall of the guest may be needed with the new one. A bug of that snapshot; newer ones may be fine.

In YAiST: helps: "Snapshots → Roll back" to the snapshot before the update; "Packages → Update system" to take newer fixes.

Threads: [VMs won't start after the last Tumbleweed upgrade](https://forums.opensuse.org/t/183867)

Confidence: medium (accepted, 4 likes, but a one-snapshot bug in March 2025 and the asker did not confirm); reviewed: no

## Moving from the NVIDIA G06 (580) driver to G07 (595) left the desktop black on Tumbleweed

After removing all `nvidia*` packages and installing only `nvidia-open-driver-G07-signed-kmp-meta`, SDDM and Plasma no longer started: the user-space packages were missing (and the NVIDIA repository was still syncing). The answer suggests installing the user-space and compute packages too, and answering the conflicts so G06 is removed:

```sh
sudo zypper in nvidia-open-driver-G07-signed-kmp-meta nvidia-userspace-meta-G07 nvidia-compute-utils-G07
```

The author of that answer had no such hardware and asked for an expert to confirm, so check that your GPU supports G07 first. Tumbleweed, March 2026.

In YAiST: helps: "Gaming & media → Set up (graphics)" sets up the NVIDIA drivers; "Assistant → Set up" covers the NVIDIA driver for the local assistant.

Threads: [Migrating NVIDIA G06 to G07](https://forums.opensuse.org/t/192805)

Confidence: medium (accepted, 2 likes, asker confirmed, but the answerer was unsure and the steps remove drivers); reviewed: no

## "zypper dup" stops with "Key … for vlc-codecs" (an expired repository key)

The signing key of the VideoLAN/VLC repository had expired. It is not a packaging problem. Remove the old key, clear the caches and refresh:

```sh
rpm -q gpg-pubkey --qf '%{NAME}-%{VERSION}-%{RELEASE}\t%{SUMMARY}\n'
sudo rpm --erase --allmatches gpg-pubkey-<id of the vlc repository key>
sudo zypper clean -a
sudo zypper ref
```

Then accept the new key when zypper asks. Slowroll, October 2026; the same applies on any release.

In YAiST: helps: "Packages → Clean caches" (zypper clean, then refresh) and "Repositories → List repositories" to see the repository. Removing the old key is not yet done by an action.

Threads: [Distupgrade error: Key for vlc-codecs](https://forums.opensuse.org/t/196759)

Confidence: high (accepted, answered by a moderator, 6 likes, Slowroll 2026); reviewed: no
