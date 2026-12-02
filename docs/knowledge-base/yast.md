# YaST gone, Cockpit, Myrlyn

Questions about replacing YaST, and about Cockpit and Myrlyn, which took its place, came up 189 times over the past two years.

## YaST is gone: what do I use for packages, network, services and printers?

Leap 16 and current Tumbleweed no longer have YaST. Users who moved to Myrlyn (packages and repositories) and Cockpit (services, network, storage) reported that it works, but a translated Myrlyn is not installed by default: translations live in a separate project (myrlyn-lang) that is not yet in the distribution, so Myrlyn shows English unless you add that OBS repository. Cockpit needs `cockpit` installed and the service started.

In YAiST: "Packages", "Repositories", "Network", "Printers", "Users", "System" and "Firewall" cover the daily YaST tasks (fixes for those; partitioning and services are not covered yet).

Threads: [YaST is gone. Now what?](https://forums.opensuse.org/t/196855)

Confidence: medium (accepted, 2 likes, asker confirmed, Leap 16; the answer is only about translations, not a full replacement guide); reviewed: no

## Cockpit will not start: "cockpit.socket: Failed with result 'trigger-limit-hit'" or I cannot open localhost:9090

Cockpit's web server runs as a systemd dynamic user, which needs `systemd` in the `passwd`, `group` and `shadow` lines of the name service switch. Upgraded systems can keep an old `/etc/nsswitch.conf` without it (bsc#1230546, bsc#1242179). The packaged default now lives in `/usr/etc/nsswitch.conf`. The threads fixed it by deleting the leftover `/etc/nsswitch.conf`; do that only if the file is an untouched leftover: compare it with `diff /etc/nsswitch.conf /usr/etc/nsswitch.conf`. If it has local changes (LDAP, SSSD, winbind, `sss` or `ldap` entries), deleting it breaks account lookups and logins: instead add `systemd` to the `passwd`, `group` and `shadow` lines and keep every source already there. On a system with local accounts only, the lines look like this (Leap 15.6 and earlier):

```sh
passwd:         compat systemd
group:          compat [SUCCESS=merge] systemd
shadow:         compat systemd
```

Keep a backup copy first, and keep a root shell open while you test a login; the same missing entry also kept the GNOME login from starting (see the login page).

In YAiST: not yet: editing system configuration files.

Threads: [How to get Cockpit running on Tumbleweed](https://forums.opensuse.org/t/185104), [Leap 15.6: cannot run Cockpit](https://forums.opensuse.org/t/188436)

Confidence: medium (accepted, one answered by a moderator with 2 likes, but the 15.6 variant is for an older release); reviewed: no

## Cockpit login says "Permission denied" on Leap 16

Seen on Leap 16 beta and 16.0: the login fails although the password is right. In the beta the SELinux policy for Cockpit was wrong. What fixed it: reinstall the policy package, undo any SELinux boolean workaround you set, reboot.

```sh
sudo zypper install -f cockpit-selinux-policies
sudo setsebool -P unconfined_service_transition_to_unconfined_user 0
```

For a later report, a moderator suggested checking for denials (`journalctl -g "avc: .*denied"`), the pattern `sudo zypper in -t pattern -f cockpit`, PAM changes and `journalctl -t cockpit-ws -t cockpit-session -f` while logging in; the cause there stayed open.

In YAiST: "SELinux → Recent denials" finds the cause; "SELinux → Set boolean" undoes a workaround (helps).

Threads: [Leap 16 Beta: Cockpit login fails](https://forums.opensuse.org/t/184770), [Can not login into Cockpit](https://forums.opensuse.org/t/193136)

Confidence: medium (accepted and confirmed, but the first fix is for the beta; the second thread did not name a cause); reviewed: no

## Tumbleweed keeps installing YaST packages again after I removed them

Even after `zypper rm -u yast*`, a `zypper dup` pulls in the YaST patterns (`kde_yast`, `yast2_basics`, `yast2_desktop`) through recommends. What works: lock the packages so they are never installed, or "taboo" the patterns in a package tool that supports it (for example Myrlyn); `zypper dup --no-recommends` also avoids it but affects everything.

```sh
sudo zypper rm -u '*yast*'
sudo zypper al '*yast*'
```

Caveat: a lock makes zypper refuse any package that needs a locked one.

In YAiST: not yet: locking packages ("Packages → Remove" removes, nothing locks).

Threads: [Why does Tumbleweed keep reinstalling YaST?](https://forums.opensuse.org/t/185778), [Remove YaST from TW recommendation](https://forums.opensuse.org/t/185748)

Confidence: high (accepted, 4 likes on the taboo answer, regular members, Tumbleweed); reviewed: no
