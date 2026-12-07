# Network: Wi-Fi, Ethernet, DNS, VPN

Network questions (Wi-Fi, VMs without internet, VPN clients, firewall) came up in 317 topics over the past two years.

## No Wi-Fi icon and no Wi-Fi networks, although the Wi-Fi card works

The desktop shows no network icon (or "No available connections") and no Wi-Fi list, yet the Wi-Fi card is there and its driver is loaded. The usual cause on Leap 16 is that NetworkManager, which the icon and the Wi-Fi list belong to, isn't running: after upgrading a system that used wicked it may not even be installed, and an image or installation can leave it disabled. Check in this order:

```sh
systemctl status NetworkManager            # running? enabled at boot?
lspci -nn -k | grep -iA3 'network\|wireless'  # the Wi-Fi card and "Kernel driver in use"
rpm -qa 'kernel-firmware-*'                # the firmware for that driver, e.g. kernel-firmware-iwlwifi for Intel
rfkill list                                # "Soft blocked: yes" is airplane mode, "Hard blocked: yes" a switch or key
```

If the card has a driver and firmware but NetworkManager isn't running, start it now and at every boot:

```sh
sudo systemctl enable --now NetworkManager
```

If it isn't installed (after an upgrade from wicked), install the package NetworkManager, from a cable or a local repository when there is no network at all, then enable it. If instead the card has no driver ("Kernel driver in use" is missing), the driver is the problem: one upgraded system needed Realtek's r8168 driver instead of r8169 for its wired card.

In YAiST: "Network → Diagnose" checks NetworkManager first, then the Wi-Fi card, its driver, firmware and radio switch, and "Network → Start NetworkManager" (fixes) enables and starts it.

Threads: [No networking after upgrade Leap 15.3 to Leap 16.0](https://forums.opensuse.org/t/193826), [Migrated to Leap 16.0, no network](https://forums.opensuse.org/t/189528)

Confidence: medium (accepted, answered by a regular member, 1 like, Leap 16.0, 2026; confirmed on a ThinkPad T495s with Intel Wi-Fi (iwlwifi), where an image left NetworkManager disabled); reviewed: no

## A KVM/QEMU virtual machine has no internet (NAT network) on Tumbleweed

The VM's packets reach the host's `virbr0` but are not forwarded. firewalld uses nftables by default while libvirt's NAT rules still went through iptables. Two people fixed it by switching the backend:

```sh
sudo nano /etc/firewalld/firewalld.conf     # FirewallBackend=iptables
sudo systemctl restart firewalld
```

If it still fails, allow forwarding in the zone that holds `virbr0`:

```sh
sudo firewall-cmd --get-active-zones
sudo firewall-cmd --add-forward --zone=<zone> --permanent
sudo firewall-cmd --reload        # --permanent alone doesn't change the running firewall
```

A Windows 11 guest that found no network was fixed by the other way round: set the backend in `/etc/libvirt/network.conf` to `iptables` and run `sudo systemctl restart libvirtd`. Tumbleweed, early 2025; these are workarounds and newer libvirt/firewalld versions may behave differently. Install the virtio network driver in Windows guests as well.

In YAiST: helps: "Firewall → Rules" shows the zones; "Firewall → Allow service". Changing the firewalld backend is not yet: it would need an action for firewalld.conf.

Threads: [No internet inside VM, KVM NAT](https://forums.opensuse.org/t/181563), [Windows 11 on QEMU/KVM: network inaccessible](https://forums.opensuse.org/t/181467)

Confidence: medium (accepted, asker confirmed, 4 likes, but Tumbleweed early 2025 and a workaround); reviewed: no

## A game-streaming host (Sunshine) is not found on the network

Sunshine's web interface opened on the host, but streaming clients could not find it. The asker had tried several install methods (AppImage, Flatpak, an OBS repository) and firewall exceptions. The answer only points at `firewall-cmd` and starting `firewalld.service`; it does not give the ports. Check the firewall zone of the active connection and that the ports Sunshine documents are open.

In YAiST: helps: "Firewall → Open port" and "Firewall → Rules".

Threads: [Sunshine: can't find my host PC](https://forums.opensuse.org/t/181438)

Confidence: low (accepted, but the answer gives no ports or steps); reviewed: no

## Wi-Fi won't connect on Leap 16 KDE and the password is not saved

Connecting hung for 10 to 20 seconds and then failed. The asker found two causes together: the wallet/password manager, and a router plus repeater that share one SSID on 2.4 and 5 GHz. What helped: connecting from the command line near the router with `nmcli --ask dev wifi connect <SSID>`. The thread is short on exact steps, so treat it as open.

In YAiST: helps: "Network → Diagnose" says which step fails (link, address, router, DNS).

Threads: [No Wi-Fi on Leap 16 KDE](https://forums.opensuse.org/t/191013)

Confidence: low (accepted but the answer is vague and mixes two problems); reviewed: no

## No hotspot login page after connecting to hotel, train or café Wi-Fi on GNOME

You connect to a public Wi-Fi with a login page (a captive portal), but nothing pops up, while a phone on the same network opens the login page at once. GNOME never opens the login page by itself: when NetworkManager detects the portal, GNOME shows a "Sign Into Wi-Fi Network" notification, and the "Hotspot Login" window only opens when you click it. With Do Not Disturb on, that notification shows no banner; it goes quietly into the notification list, so it is easy to miss. Check whether Do Not Disturb is on (`false` means it is on):

```sh
gsettings get org.gnome.desktop.notifications show-banners
```

Turn it off with the Do Not Disturb switch in the calendar menu (click the clock), or:

```sh
gsettings set org.gnome.desktop.notifications show-banners true
```

Then reconnect to the Wi-Fi, or open the notification list (Super+V) and click "Sign Into Wi-Fi Network". `nmcli networking connectivity check` says `portal` when NetworkManager has detected the login page; if it says `limited` instead, GNOME shows no notification at all, and opening http://neverssl.com in a browser usually brings up the login page.

In YAiST: not yet: no action checks the Do Not Disturb setting or the portal state.

Threads: [GNOME Shell: notification banners and Do Not Disturb (messageTray.js)](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/gnome-48/js/ui/messageTray.js), [GNOME Shell: the "Sign Into Wi-Fi Network" notification (network.js)](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/gnome-48/js/ui/status/network.js)

Confidence: high (from GNOME Shell 48's code; reproduced on Leap 16.1 with a local fake portal: no banner with Do Not Disturb on, banner and login window with it off; 2026); reviewed: no

## NordVPN fails: "/usr/sbin/nordvpnd: error while loading shared libraries: libxml2.so.2"

Tumbleweed moved to `libxml2-16`, but the NordVPN client wants the old `libxml2.so.2`. The `libxml2-2` package is gone from the repositories. What people tried: ask the vendor for a rebuilt client; an earlier thread about another app (Viber) with the same library need has workarounds. No tested fix in this thread, so it is open.

In YAiST: not yet: no action provides a compatibility library.

Threads: [nordvpnd: libxml2.so.2 missing](https://forums.opensuse.org/t/189353)

Confidence: low (accepted, answer only points to a search; no fix stated); reviewed: no

## Proton VPN opens but cannot connect on Tumbleweed

The app starts but shows "something went wrong" when connecting; the terminal shows warnings such as "Split tunneling backend not found". The only answer points to openSUSE bug 1253255, so it is a packaging problem tracked there.

What people tried: running the app from a terminal to read its log, then filing and following the bug.

In YAiST: "Community → Report a problem" prepares a bug report; not yet: an action to fix it.

Threads: [Proton VPN issue when trying to connect](https://forums.opensuse.org/t/189678)

Confidence: low (accepted, trust level 2, but the answer is only a bug link; Tumbleweed 2025); reviewed: no
