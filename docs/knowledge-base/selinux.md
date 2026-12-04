# SELinux / AppArmor

The choice between SELinux (the default in Leap 16 and a Tumbleweed option) and AppArmor came up in 81 topics over the past two years.

## SELinux seems too complicated: how do I go back to AppArmor, or stay with SELinux?

Someone tried removing `selinux-tools` and `selinux-policy` and installing `apparmor-utils`, `apparmor-profiles` and `apparmor-parser`, but AppArmor also needs the kernel booted with it, and it did not work. In the end the asker stayed with SELinux: a Tumbleweed snapshot that updated Python fixed the policy not being written to disk, the denials stopped, and the system was labeled correctly. The thread gives no tested way back to AppArmor.

In YAiST: helps: "SELinux → Status" and "SELinux → Recent denials" (each with a likely fix). Switching back to AppArmor is not yet.

Threads: [How to remove SELinux and go back to AppArmor](https://forums.opensuse.org/t/183245)

Confidence: low (accepted flag, but the answer does not answer the question; Tumbleweed March 2025); reviewed: no

## Snap apps broke after switching from AppArmor to SELinux: "cannot mount squashfs image"

Message: `error: system does not fully support snapd: cannot mount squashfs image using "squashfs"`. The answer: snapd needs AppArmor for its sandboxing and is, as far as the answerer knows, not compatible with SELinux. Use Flatpak or a distrobox container instead, or stay on AppArmor. Tumbleweed, February 2025.

In YAiST: helps: "Packages → Install Flatpak app" and "Containers and Rancher → Create box" as alternatives.

Threads: [Snap broken after moving to SELinux](https://forums.opensuse.org/t/182745)

Confidence: medium (accepted, asker confirmed, but the answerer is not sure; Tumbleweed February 2025); reviewed: no

## Boot freezes at "Switch root": "Failed to load SELinux policy: input/output error"

After a software update on Leap 16.0 the boot stopped with `systemd[1]: Failed to load SELinux policy: input/output error` and `freezing execution`. A way in: at the boot menu press `E`, set `selinux=0`, delete `security=selinux` from the line, and boot with `F10`. Then repeat, carefully and in order, every step of the openSUSE wiki's SELinux setup page. A fresh Leap 16.0 install should already be set up; an upgrade from an older Leap should not have touched SELinux. This only boots one time; the change in the boot menu is not permanent.

In YAiST: helps: "Kernel and boot → Add boot option" / "Remove a boot option" for `selinux=` and `security=` once booted; "SELinux → Status".

Threads: [SELinux issue freezing startup](https://forums.opensuse.org/t/190619)

Confidence: medium (accepted, 1 like, asker confirmed, Leap 16.0, December 2025); reviewed: no

## How do I switch from AppArmor to SELinux on Leap 16.0 after upgrading from 15.6?

The migration tool did not offer SELinux. A wiki editor confirmed that the steps of the SELinux setup page for Tumbleweed are the same for Leap 16.0. Follow that page in order; the setup adds `security=selinux selinux=1` to the boot options and relabels files, which takes a while at the next boot.

In YAiST: helps: "SELinux → Set mode" also turns a disabled SELinux on at the next boot, which relabels every file and takes long. The full switch from AppArmor is not yet.

Threads: [Leap 16.0: move from AppArmor to SELinux](https://forums.opensuse.org/t/189373)

Confidence: medium (accepted, asker confirmed, newer member, Leap 16.0, 2025); reviewed: no

## After a Tumbleweed update Wi-Fi and USB stop working: AppArmor 5

Snapshot 20260514 brought AppArmor 5. NetworkManager reported `Failed to D-Bus activate wpa_supplicant service` and `lsusb` failed with `unable to initialize usb spec`. Disabling AppArmor (`systemctl disable apparmor.service`) removes the problem but also the protection. The better way people used: downgrade the apparmor packages to 4.7 from the Tumbleweed history repository and lock them (see bugs 1265377 and 1265380, which also give a temporary workaround). That needs the RPMs from another machine if the network is down. A downgrade like this should be undone once a fixed update is out. Tumbleweed, May 2026.

In YAiST: helps: "Snapshots → Roll back" to the snapshot before the update, instead of a package downgrade.

Threads: [WiFi and USB problems with AppArmor 5](https://forums.opensuse.org/t/193897)

Confidence: medium (accepted, 2 likes, but not confirmed and a downgrade is risky; probably fixed by now); reviewed: no

## smbd cannot change file owners ("inherit owner = yes"): blocked by AppArmor

smbd failed to `fchown` files into the share (`change_file_owner_to_parent_fsp` … "Operation not permitted"). The asker's workaround after each restart of smbd was `aa-disable /usr/sbin/smbd` and then `aa-enforce /usr/sbin/smbd`, and asked how to make it permanent. A helper said this papers over the cause and suggested running those commands as `ExecStartPost` of `smb.service`. No real fix (a changed AppArmor profile) is given. Leap 15.6.

In YAiST: not yet.

Threads: [AppArmor blocks Samba chown in a share](https://forums.opensuse.org/t/180926)

Confidence: low (accepted flag, but a workaround that disables the profile; Leap 15.6); reviewed: no
