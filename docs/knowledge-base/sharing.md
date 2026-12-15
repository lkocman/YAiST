# Sharing and remote: Samba, NFS, SSH, RDP/VNC

Setting up file sharing and remote access came up in 154 topics over the past two years; the firewall is the cause surprisingly often.

## I can see my Samba shares but I'm asked for the password again and again

One user followed the Leap 15.6 Samba steps (File Server pattern, YaST shares) and could browse the server from Tumbleweed but got "Host Unreachable" or an endless login prompt. The cause was the firewall: the network interface was in a zone (called "docker") that did not allow Samba. Putting the interface into the trusted zone made it work.

Safer: allow only the Samba service in the zone the interface is in. Trusted opens everything, so use it only on a network you trust.

```sh
sudo firewall-cmd --get-active-zones
sudo firewall-cmd --permanent --add-service=samba --zone=<zone>
sudo firewall-cmd --reload
```

In YAiST: "Firewall → Rules", "Firewall → Allow service" (samba).

Threads: [Samba shares seen, keeps asking for credentials](https://forums.opensuse.org/t/185150)

Confidence: medium (accepted, asker confirmed, trust level 1, Leap 15.6 2025; the zone choice was the poster's own and the service route is the safer variant); reviewed: no

## My NFS share is read-only on Leap 16 although fstab says `rw`

On a Leap 16 client the share mounted read-only with `vers=4` and `vers=4.2`, but was writable with NFS version 3; Leap 15.6 clients wrote with all versions. Put the version in the options with commas between each option, e.g. `vers=3,noauto,rw,users,timeo=100,retrans=200`. That is a workaround; the thread does not explain why version 4 is read-only (possibly the server's export or user mapping, not tested). Leave out `soft` (the thread's line had it): it makes timed-out writes fail instead of retrying, which can corrupt files on a writable share; NFS mounts are `hard` by default.

Leap 16 uses firewalld: use `firewall-cmd` or the Cockpit firewall page; the poster found no YaST firewall module there.

In YAiST: "Firewall → Rules" and "Firewall → Allow service" (nfs) for the firewall part.

Threads: [NFS share readonly, although rw in fstab](https://forums.opensuse.org/t/191842)

Confidence: medium (accepted, asker confirmed, Leap 16 2026; workaround without a cause); reviewed: no

## xrdp: `xorgxrdp` is missing on Leap 16, so how do I get remote login before anyone is signed in?

On Leap 15.6 xrdp with xorgxrdp gave a fresh remote session from the login manager. On Leap 16.0 (KDE) only the base `xrdp` package is available. A moderator points to Plasma Login Manager (a fork of SDDM) as the way for remote login before any session exists, but it was still work in progress at the time (December 2025).

In YAiST: not yet: remote desktop setup.

Threads: [Remote Administration on Leap 16.0: missing xorgxrdp](https://forums.opensuse.org/t/190431)

Confidence: medium (accepted, answered by a leader, asker confirmed, Leap 16.0; lowered because the proposed solution was still unfinished); reviewed: no

## The KDE RDP server won't accept connections from Windows

The KDE Settings switch turns the server on, and running `krdpserver` from Konsole works, yet Windows cannot connect. A reply asks whether it is set to start at login and for the output of `~/.config/krdpserverrc`. The thread has no outcome.

What people tried: starting `krdpserver` by hand; checking autostart and the config file.

In YAiST: "Firewall → Rules" to check the RDP port (3389/tcp) is open; not yet: starting it.

Threads: [RDP not working in KDE Settings](https://forums.opensuse.org/t/186016)

Confidence: low (accepted but only a clarifying question; Tumbleweed 2025, no confirmation); reviewed: no

## NordVPN fails with "libxml2.so.2: cannot open shared object file"

Tumbleweed moved to `libxml2-16`, while NordVPN's daemon still needs `libxml2.so.2`. The packaging to compare is a similar case with Viber, for which solutions are linked in an earlier thread. The poster contacted the vendor about a build against the new library.

What people tried: looking for a `libxml2-2` package (no longer in the repos) and asking the vendor.

In YAiST: not yet.

Threads: [nordvpnd: libxml2.so.2 not found](https://forums.opensuse.org/t/189353)

Confidence: low (accepted but the answer is a search link, Tumbleweed 2025); reviewed: no

## My Leap 15.6 to 16.0 upgrade stopped half-way: `zypper: error while loading shared libraries: librpm.so.8`

A manual `zypper --releasever 16.0 dup` failed while installing `rpm`: the rpm database backend changed and zypper could no longer run. One person recovered by downloading the Leap 16.0 packages for rpm, libsolv, libzypp, zypper, libyaml-cpp and libsolv-tools by hand, installing them with `rpm -Uvh --force --nodeps`, then repeating the `dup`. This is risky: keep a backup of the rpm data directory first, and prefer the supported upgrade path with a snapshot.

In YAiST: "Upgrade → Upgrade or migrate" takes a snapshot first and handles the repositories; it would not repair a half-done upgrade.

Threads: [Stuck in upgrade Leap 15.6 to 16.0](https://forums.opensuse.org/t/191298)

Confidence: low (accepted, asker confirmed, but trust level 1 and a risky `--force --nodeps` fix); reviewed: no

## How do I set up a Samba share on Leap 16 without YaST?

Leap 16 has no YaST Samba module; the Samba wiki's "standalone server" guide works, but three things trip people up. The firewall rule must be permanent (`--permanent`, then a reload) or it's gone after a reboot. SELinux, on by default in new Leap 16 installs, stops Samba from sharing home directories until the `samba_enable_home_dirs` boolean is set (other folders need the `samba_share_t` label). And the services must be enabled; if they still fail at boot, a Wi-Fi connection that only comes up after you log in (a per-user NetworkManager connection) can be why; make it available to all users. Once the server runs, Dolphin's sharing tab or the desktop's tools can manage the shares; Webmin and Cockpit's file-sharing module are web front-ends some people use.

```sh
sudo zypper in samba
sudo systemctl enable --now smb nmb
sudo smbpasswd -a $USER
sudo firewall-cmd --permanent --add-service=samba && sudo firewall-cmd --reload
sudo setsebool -P samba_enable_home_dirs on
```

In YAiST: "Firewall → Allow service" (samba), "SELinux and AppArmor → Set boolean" (samba_enable_home_dirs) and "SELinux and AppArmor → Label directory" for a shared folder elsewhere. Setting up the share itself is not yet an action.

Threads: [How to install Samba without Yast?](https://forums.opensuse.org/t/197521)

Confidence: low (not accepted, the thread closed without the asker confirming; the steps come from moderators and match the samba_selinux manual page; Leap 16, December 2026); reviewed: no
