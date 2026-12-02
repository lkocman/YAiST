# Immutable: Aeon, Kalpa, MicroOS, transactional-update

Immutable systems, where updates go into a new snapshot, came up in 168 topics over the past two years. The threads are mostly about Aeon and Kalpa on MicroOS, and some of the fixes are for those variants only.

## Kalpa or MicroOS boots to a text console after an update

In mid-2025 snapshots, `display-manager.service` pointed to `display-manager-legacy.service`, which does not start the graphical login. Log in on the console and switch to SDDM:

```sh
sudo systemctl disable display-manager-legacy.service
sudo systemctl enable --now sddm.service
```

A second user hit the same on a fresh Kalpa install and on `transactional-update dup`; the usual alternative is to go back to the previous snapshot at the boot menu. Caveat: this was a change in snapshot 20250612; check you still see it before changing services.

In YAiST: not yet: enabling or disabling systemd services. Kalpa itself is not a supported YAiST target.

Threads: [MicroOS graphical interface settings not taking effect](https://forums.opensuse.org/t/185869), [Kalpa doesn't load graphical environment after dup](https://forums.opensuse.org/t/186546)

Confidence: medium (accepted, 2 likes, asker confirmed, but specific to a 2025 snapshot); reviewed: no

## No sound on Kalpa

The user had no sound on a new laptop and `alsa` was not installed. Installing it into a new snapshot with `transactional-update pkg install alsa` and rebooting fixed it for them, but the thread does not say whether that is the intended fix; the reply asked for a bug report at the Kalpa site.

In YAiST: "Troubleshoot → Collect logs (sound)" gathers the PipeWire view for a report; "Packages → Install" does the install into a snapshot on immutable systems (helps).

Threads: [Kalpa: no ALSA installed by default?](https://forums.opensuse.org/t/193707)

Confidence: medium (accepted, asker confirmed, 2026; a workaround, not confirmed as the proper fix); reviewed: no

## A Flatpak Yubikey app does not see the key on Aeon

`pcscd.service` was not found, so the user installed `pcsc-lite` with `transactional-update pkg install pcsc-lite` and rebooted; the service then existed but was inactive after each boot and had to be started with `systemctl start pcscd` (it is socket-activated: `pcscd.socket`). The thread shows the diagnosis (`ykman --diagnose` sees the key); it does not state how the app was made to work permanently.

In YAiST: not yet: starting or enabling services.

Threads: [Problem with yubioath in Aeon](https://forums.opensuse.org/t/183247)

Confidence: low (accepted but the permanent fix is not shown); reviewed: no

## "System policy prevents modification of network settings for all users" on Aeon

Adding the rule file under `/etc/polkit-1/rules.d/` did not work on openSUSE. The answer: openSUSE manages polkit through its own defaults, so put the action into the local override and apply it.

```sh
echo 'org.freedesktop.NetworkManager.settings.modify.system yes' | sudo tee -a /etc/polkit-default-privs/local
sudo /usr/sbin/set_polkit_default_privs
```

Caveat: this lets every user change system network connections; the thread did not report back whether the VPN then connected.

In YAiST: not yet: polkit defaults.

Threads: [Disabling the network settings policy on Aeon](https://forums.opensuse.org/t/183046)

Confidence: medium (accepted, one like, answered by a regular member; the asker did not confirm); reviewed: no

## How do I pass options such as --allow-vendor-change to zypper under transactional-update? Is the reboot forced?

What people tried: copying the `transactional-update` script and editing it. The accepted reply only explains that zypper options belong after the subcommand (`zypper dup -D ...`); before it they are global options, and `-D` there means a different repository directory. It does not answer the vendor-change or reboot questions.

In YAiST: "Packages → Update system" runs the update into a new snapshot (helps; no extra zypper options).

Threads: [Transactional update: reboot and zypper arguments](https://forums.opensuse.org/t/194503)

Confidence: low (accepted by a moderator, but the answer does not address the question); reviewed: no
