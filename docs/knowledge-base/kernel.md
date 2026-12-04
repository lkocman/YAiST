# Kernel, modules, kmp/DKMS

Kernel updates that break something come up in 268 topics over the past two years, mostly on Tumbleweed where a new kernel version arrives every few weeks.

## After a kernel update the system does not boot to the desktop or the graphics glitch

A new kernel can break out-of-tree drivers (NVIDIA, 6.12 in December 2024) or a graphics driver (AMD Radeon 9070/9060 with 7.1.6, white lines in video). What helped: pick the previous kernel in the GRUB menu (Advanced options), or roll back to the snapshot before the update, and wait for the fix; for the AMD case it was in kernel 7.1.8 (snapshot 20260812). Check the thread for your driver before running `zypper dup`.

In YAiST: "Kernel and boot → Kernels" and "Kernel and boot → Boot by default" start the older kernel, "Snapshots → Roll back" goes back to before the update.

Threads: [No GUI on boot with kernel 6.12 and CUDA](https://forums.opensuse.org/t/181277), [Kernel 7.1.6 glitching on 9070/9060](https://forums.opensuse.org/t/195365)

Confidence: medium (accepted, regular members, one answer has 2 likes; each regression was fixed in a specific newer kernel); reviewed: no

## VirtualBox: "VirtualBox can't operate in VMX root mode. Please disable the KVM kernel extension"

Kernel 6.12 loads the KVM module at boot, which takes the CPU's virtualisation for itself. Fix (Tumbleweed, VirtualBox 7.1.4): add this kernel boot option, for example in `GRUB_CMDLINE_LINUX_DEFAULT` in `/etc/default/grub`, regenerate the GRUB configuration and reboot.

```sh
kvm.enable_virt_at_load=0
```

Caveat: later VirtualBox versions may not need it; and the option stops KVM (virt-manager) from using virtualisation at the same time as VirtualBox.

In YAiST: "Kernel and boot → Add boot option" (fixes).

Threads: [VirtualBox cannot boot Windows VM, VMX mode](https://forums.opensuse.org/t/181363)

Confidence: medium (accepted, asker confirmed, December 2024, kernel 6.12 specific); reviewed: no

## Why is the new kernel not in Tumbleweed yet, and how do I follow it?

When kernel 6.12 was delayed, the cause was a bug in systemd-boot (bsc#1233752): the zero padding of the initrd made the TPM measurement fail. The question's author found the kernel in the `kernel:stable` repository, marked experimental. The answer is the explanation and the bug link; the fix was an update to systemd, not a user action. To follow, watch the Bugzilla entry or the openSUSE Factory mailing list.

In YAiST: not yet: following kernel status. "Upgrade → Latest release" only covers Leap.

Threads: [Any info on kernel 6.12?](https://forums.opensuse.org/t/180900)

Confidence: medium (accepted, 2 likes, asker confirmed; explains only, December 2024); reviewed: no

## Intel Wi-Fi stopped working after the kernel 6.16 update ("error -110")

Reports blamed a 6.16.1 regression; a snapper rollback and the older kernel did not help, and reinstalling `kernel-firmware-iwlwifi` did not either. What worked for a dual-boot user: the error -110 (a timeout) came from Windows Fast Startup keeping the Wi-Fi card locked, so disable Fast Startup in Windows. If Windows was never used, fully power off, unplug the battery or power, hold the power button for 30 seconds and start again.

In YAiST: "Troubleshoot → Collect logs (network)" gathers logs; "Network → Diagnose" finds the failing step (helps).

Threads: [Wifi driver broken after kernel 6.16](https://forums.opensuse.org/t/187615)

Confidence: medium (accepted, 2 likes, asker confirmed, but from a newer member and specific to this card); reviewed: no
