# Which openSUSE, release policy, general advice

Choosing a release, release lifetimes and "my system is a mess, what now" came up in 142 topics over the past two years.

## Will there be a Leap 15.7, and how long is Leap 15 supported?

A moderator answered: no Leap 15.7 is planned; the next release is Leap 16.0. Leap 15.6 has since reached end of life (2026), so it gets no more updates.

In YAiST: "Upgrade → Latest release" says whether a newer Leap is out; "Upgrade → Upgrade" moves to it (fixes).

Threads: [Support lifetime of Leap 15.7](https://forums.opensuse.org/t/182256)

Confidence: high (accepted, answered by a moderator, still applies); reviewed: no

## I am on Leap 15.6 after end of life: why do the NVIDIA packages have different versions, and can I keep updating?

No updates follow end of life, so the open NVIDIA driver stays at its last version while newer ones appear in the NVIDIA repository. You can move to the newer proprietary driver only if the meta packages `nvidia-driver-G06-kmp-meta` and `nvidia-userspace-meta-G06` are installed, so all parts match. The answer's advice: do not use an end-of-life release on a production system; upgrade it.

In YAiST: "Upgrade → Upgrade" (target `leap:<version>`) takes a snapshot first; "Snapshots → Set up snapshots" first if none exist.

Threads: [NVIDIA driver maintenance](https://forums.opensuse.org/t/193989)

Confidence: low (accepted, but the release is end of life and only the advice to upgrade applies today); reviewed: no

## My long-running Tumbleweed boots to a terminal instead of GNOME

The user could boot Debian from the same disk, so the hardware was fine, and the older kernels and recovery entries did the same. What fixed it: disable the Plymouth boot splash handoff with the kernel option `plymouth.enable=0` (tested first by pressing `e` at the GRUB menu), then make it permanent in `/etc/default/grub` and rebuild.

```sh
sudo grub2-mkconfig -o /boot/grub2/grub.cfg
sudo dracut --force
```

The login screen now appears after a wait on a grey screen. Caveat: this hides the cause rather than finding it.

In YAiST: "Kernel and boot → Add boot option" (fixes: it also updates the boot loader); "Troubleshoot → Collect logs (boot)" gathers the boot errors.

Threads: [Help & advice on system recovery](https://forums.opensuse.org/t/196909)

Confidence: medium (accepted, asker confirmed, Tumbleweed 2026, the asker's own fix with no likes); reviewed: no

## I removed YaST and zypper keeps wanting to install it

Taboo the patterns (or lock the packages) instead of expecting the recommends to disappear; see the YaST page for the commands.

In YAiST: not yet: locking packages.

Threads: [Remove YaST from TW recommendation](https://forums.opensuse.org/t/185748)

Confidence: high (accepted, 4 likes, Tumbleweed); reviewed: no
