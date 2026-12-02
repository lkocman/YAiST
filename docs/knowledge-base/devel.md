# Building and development, OBS packaging

This group came up 87 times over the past two years. The most useful threads here are really about drivers and boot problems that developers hit on Tumbleweed.

## Tumbleweed does not boot after an update: "Could not create MokListTrustedRT: Out of Resources"

After enrolling a MOK for a kernel module update, the machine (Secure Boot on) shut down with "Something has gone seriously wrong: import_mok_state() failed". The list of enrolled keys (MokList, about 100 KB) had grown: the NVIDIA driver as packaged by SUSE creates a certificate at install time and, apparently, does not always delete it on removal or update. The only fix found was deleting the MokList variable from the EFI shell; you must enroll the certificates again afterwards, for NVIDIA and any other Linux you dual boot. This is risky: do it only if you are comfortable with the EFI shell.

In YAiST: not yet: nothing manages Secure Boot keys.

Threads: [Unable to boot TW - Could not create MokListTrustedRT](https://forums.opensuse.org/t/181933)

Confidence: medium (accepted, asker confirmed, answer has 1 like, Tumbleweed January 2025; risky fix); reviewed: no

## The NVIDIA G05 driver fails to build after zypper dup and X11 does not start

With the legacy 470 driver (G05) the kernel module package failed with depmod errors for the new kernel 6.14.2. A rebuilt package for kernel 6.14.1 appeared in the repository, and a `zypper dup` should bring it in; another user reported problems as well, so this may not be the end.

```sh
sudo zypper dup
```

In YAiST: Packages → Update system; Boot → Boot by default for an older kernel if the driver is still missing.

Threads: [Nvidia G05 driver compile fail, X11 start fail following zypper dup](https://forums.opensuse.org/t/184378)

Confidence: medium (accepted, asker confirmed, answerer a regular member without likes, Tumbleweed April 2025); reviewed: no

## Samba (smb) will not start on a Raspberry Pi 4 or 5 with Tumbleweed

On recent Tumbleweed installs SELinux may be blocking `smbd`. A moderator's check: look for denials, then, as a test only, switch SELinux to permissive, restart Samba, and switch enforcement back on. If Samba starts, SELinux was the cause.

```sh
sudo ausearch -m AVC -ts recent | grep smbd
sudo setenforce 0
sudo systemctl restart smb
sudo systemctl status smb
sudo setenforce 1
```

Do not leave SELinux permissive; fix the denial instead (for Samba, an SELinux boolean or file label). The asker did not report back.

In YAiST: SELinux → Recent denials lists them with a likely fix; SELinux → Set boolean and Restore labels apply it.

Threads: [Trying to make Samba work on a Raspberry Pi 4 and 5](https://forums.opensuse.org/t/190676)

Confidence: medium (accepted, answered by a moderator, but a diagnosis the asker did not confirm; Tumbleweed December 2025); reviewed: no

## Screen tearing and slow video on an old NVIDIA Quadro on Leap 15.6 with XFCE

A laptop with a Quadro K300M, run with the modesetting driver, tore and scrolled slowly. The answers discussed a TearFree option and kernel differences (a 6.6 LTS kernel on Tumbleweed and Slowroll helped one user on similar Kepler cards, the 15.6 kernel did not) and the xrandr command from a guide failed with "BadName". No fix is confirmed; treat it as open.

In YAiST: not yet: no action sets up X11 driver options.

Threads: [Screen tearing, slow during scrolling, slow videos](https://forums.opensuse.org/t/181158)

Confidence: low (accepted but no clear fix, Leap 15.6, December 2024); reviewed: no
