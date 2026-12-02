# Users, sudo, permissions, polkit

Logins, sudo and permission problems came up in 147 topics over the past two years, many on the new Leap 16 with SELinux.

## Cockpit says "Permission denied" for a normal user on Leap 16 (beta)

Cockpit's login was blocked by SELinux. A workaround boolean had been set earlier. The fix: reinstall the SELinux policy for Cockpit, switch the workaround off, and reboot.

```sh
sudo zypper install -f cockpit-selinux-policies
sudo setsebool -P unconfined_service_transition_to_unconfined_user 0
```

Caveat: reported on a Leap 16 beta in May 2025; release versions may differ.

In YAiST: "SELinux → Set boolean" (unconfined_service_transition_to_unconfined_user off, persistent); "SELinux → Recent denials" to check.

Threads: [Leap 16 Beta Cockpit login fails](https://forums.opensuse.org/t/184770)

Confidence: medium (accepted, 1 like, asker confirmed; Leap 16 beta, May 2025); reviewed: no

## How do I log in automatically without a password on Leap 16?

On KDE Plasma, use System Settings → Colors and Themes → Login Screen (SDDM) → Behaviour and choose the user to log in automatically. Other desktops have their own setting. Auto-login is a security trade-off, and with an encrypted disk it also affects the keyring.

In YAiST: not yet.

Threads: [Leap 16 RC: log in automatically](https://forums.opensuse.org/t/187733)

Confidence: medium (accepted, asker confirmed, Leap 16 RC 2025, trust level 2); reviewed: no

## `NOPASSWD: ALL` is in sudoers, but sudo still asks for a password

A user edited the file with `visudo` and sudo kept asking. The accepted reply was to put the rule in its own file under `/etc/sudoers.d/` rather than the main file, as it has worked for years for that person, but they also suggest deleting `/etc/sudoers`, which can lock you out. Do not delete it. Our advice instead: add a drop-in with `sudo visudo -f /etc/sudoers.d/<name>` and put the line there. The thread did not find why the first line was ignored.

In YAiST: "Users → Admin rights" adds a user to wheel; it does not remove the password prompt.

Threads: [Sudoers File: Passwordless terminal issue](https://forums.opensuse.org/t/187582)

Confidence: low (accepted, trust level 3, 1 like, Slowroll 2025; lowered because the advice is risky and the cause is unknown); reviewed: no

## How do I unlock the KDE wallet or keyring automatically when the LUKS password equals my login password?

A Tumbleweed user copied `/usr/lib/pam.d/sddm-autologin` to `/etc/pam.d/`, added `pam_systemd_loadkey.so` and `pam_kwallet5.so` as optional auth lines, and ran `systemctl edit display-manager.service` to add `KeyringMode=inherit` under `[Service]`. It was written by the asker, and nobody else confirmed it. PAM edits can lock you out of logging in: keep a root shell open while testing.

What people tried: the PAM file change and `KeyringMode=inherit`.

In YAiST: not yet.

Threads: [Unlocking session keyring with LUKS password](https://forums.opensuse.org/t/183670)

Confidence: low (self-answer by a newer member, not confirmed by others, Tumbleweed 2025; PAM edits are risky); reviewed: no

## Wi-Fi won't connect or forgets the password on Leap 16 KDE

The user had two problems: the password store (wallet) and a repeater whose 2.4 GHz and 5 GHz networks differed. The fix was to give the router and mesh repeater the same network name on both bands, fix the stored password, and connect by name with the terminal:

```sh
nmcli --ask dev wifi connect <SSID>
```

The reply also advises not sitting right next to the router (a 100% signal can be too strong).

In YAiST: "Network → Diagnose" finds where the connection fails; "Troubleshoot → Collect logs logs (Network)" for a bug report.

Threads: [No Wifi on Leap 16 KDE / password not saved](https://forums.opensuse.org/t/191013)

Confidence: medium (accepted, asker confirmed, Leap 16 2026, trust level 2; two overlapping problems, setup specific); reviewed: no
