# Laptop hardware: touchpad, webcam, fingerprint

Laptop questions came up 117 times over the past two years: fingerprint readers, Wi-Fi after a kernel update, hybrid graphics and boot problems.

## Can I unlock KeePassXC with my fingerprint?

The fingerprint reader is detected and fingerprints can be enrolled, but the answer found that KeePassXC does not support unlocking the whole database with a fingerprint: upstream only has a feature request open for an optional full unlock, with a warning that it lowers security.

In YAiST: not yet: nothing manages PAM or fingerprints.

Threads: [KeepassXC and fingerprint unlock](https://forums.opensuse.org/t/186561)

Confidence: medium (accepted, asker confirmed, answerer a regular member with 1 like, Tumbleweed 2025; may have changed upstream since); reviewed: no

## Debian or another system won't start from the boot menu after installing Tumbleweed, or the menu entry is not kept

Two cases. A user who installed Debian first and Tumbleweed second could pick only openSUSE (Debian sent him back to the login screen); updating the computer's BIOS/firmware to a recent version (1802 on that board) solved it, and Discover's recurring error stopped. In another case a Slowroll install on a nine-year-old HP laptop showed only a GRUB prompt on first start, and the boot-order choice did not persist; the asker marked it solved, but the thread does not say how.

Update the firmware first when the boot entry is lost. Check the version with:

```sh
sudo dmidecode | grep -A3 "BIOS Information"
```

In YAiST: Kernel and boot → Boot overview shows the loader and entries; updating firmware is not yet.

Threads: [GRUB fallido en OpenSUSE Tumbleweed](https://forums.opensuse.org/t/189517), [Old HP laptop shows only GRUB after install](https://forums.opensuse.org/t/196142)

Confidence: medium (accepted, asker confirmed, answerer a newer member with 1 like, Tumbleweed 2025; the second thread, Slowroll 2026, has no stated fix: low); reviewed: no

## Supergfxctl hybrid mode stopped working after an NVIDIA update (ASUS gaming laptop)

An NVIDIA update tried to switch from the G06 to the G04 driver with file conflicts, leaving the hybrid mode of the graphics switch broken. The helper checked that the G06 driver (580.126.09) built for the new Slowroll kernel, and suggested force-reinstalling the kernel module package.

```sh
sudo zypper in --force nvidia-driver-G06-kmp-default
```

In YAiST: Graphics → Set up driver sets up the NVIDIA drivers, and Graphics → Graphics status shows whether they run; a forced reinstall is not yet.

Threads: [Supergfxctl Hybrid mode not working (ASUS Gaming Laptops)](https://forums.opensuse.org/t/191375)

Confidence: medium (accepted, answerer a regular member with 1 like, Slowroll 2026, asker did not confirm); reviewed: no

## Can I start a laptop with the lid closed and external monitors connected?

Usually not with the power button: Lenovo's own answer is that only business-grade laptops support starting with the lid closed. You can set the lid to only turn off the built-in screen once it is running (Plasma power settings), but the start itself depends on the firmware.

In YAiST: not yet: it is a firmware feature.

Threads: [How to boot laptop with closed lid, using external monitors?](https://forums.opensuse.org/t/183228)

Confidence: high (accepted, asker confirmed, answer has 3 likes, vendor information, Tumbleweed 2025); reviewed: no

## Wi-Fi disappeared after an update on an old ThinkPad (Intel Centrino, Slowroll)

After a Slowroll update that hung, the T400's Wi-Fi adapter was no longer found (it still worked in Windows). Per the bug report, a kernel patch was tested and went into the next kernel update. Boot an older kernel until it arrives, then update.

In YAiST: Troubleshoot → Collect logs logs for "network"; Kernel and boot → Boot by default for the older kernel.

Threads: [Thinkpad T400 kein WLAN mehr](https://forums.opensuse.org/t/190427)

Confidence: medium (accepted, asker confirmed, answerer a regular member, Slowroll December 2025; the fix is a later kernel update); reviewed: no
