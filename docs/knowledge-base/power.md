# Suspend, hibernate, power

Suspend, hibernate and boot-hang problems tied to power management and updates came up in 244 topics over the past two years.

## Boot hangs after an update and the journal says "system is tainted: unmerged bin". How do I find out what is wrong?

The "tainted" note itself was only something the poster noticed in the journal; the thread did not find it to be the cause. The accepted advice is to see what the system is actually doing during boot: remove the splash screen so the messages are visible.

Remove `quiet`, set `splash=none` and add `plymouth.enable=0` to the kernel command line (YaST: Boot Loader → Kernel Parameters → Optional Kernel Command Line Parameter), then reboot and read where it stops. Booting a previous snapshot is the usual way back to a working system.

In YAiST: "Kernel and boot → Remove boot option" for `quiet` and `splash`, "Kernel and boot → Add boot option" for `splash=none` and `plymouth.enable=0` (takes a snapshot first). "Troubleshoot → Collect logs (Freeze) or hang" collects the previous boot's log.

Threads: [System is tainted: unmerged bin](https://forums.opensuse.org/t/180790)

Confidence: medium (accepted, 1 like, asker confirmed, Tumbleweed 2024; diagnostic advice, not a cure); reviewed: no

## Why does suspend and resume fail with an NVIDIA card on Tumbleweed?

On a GTX 1050 Ti with KDE Plasma 6, the 570 NVIDIA driver could not suspend and resume. The poster fixed it by going back to the 550 series driver. That was in February 2025; newer drivers may behave differently.

In YAiST: "Snapshots → Roll back" to a snapshot from before the driver update. Pinning an older driver version is not yet an action.

Threads: [NVIDIA and Suspend](https://forums.opensuse.org/t/182545)

Confidence: medium (accepted by a newer member, asker confirmed, Tumbleweed early 2025, driver-specific); reviewed: no

## Hibernation is greyed out and `systemctl hibernate` says the sleep verb is not supported. Why?

On Leap 15.6 with UEFI Secure Boot, the kernel restricts hibernation (kernel lockdown) unless the firmware provides a random number generator for hibernation's secret key. Signs are `dmesg | grep -i hiber` lines such as "Lockdown: systemd-logind: hibernation is restricted" or "EFI_RNG_PROTOCOL unavailable". Check with:

```sh
mokutil --sb-state
dmesg | grep -i hiber
```

What people tried: checking the kernel version and the firmware, and (as an example in the thread, not a verified fix) regenerating the key through `/sys/firmware/efi/secret-key/regen` and rebooting. The thread does not show a fix for a laptop whose firmware has no RNG; turning Secure Boot off is a security trade-off.

In YAiST: "Troubleshoot → Collect logs (Suspend) or resume" collects the journal around suspend; explains only.

Threads: [Hibernation no longer works](https://forums.opensuse.org/t/182988)

Confidence: low (accepted but asker did not confirm, Leap 15.6 era, answer explains the cause but gives no verified fix); reviewed: no
