# Firewall

Firewall questions are rare on the forum, 25 topics over the past two years. They are about firewalld (Leap 16 and Tumbleweed) and about moving from SuSEfirewall2 on old Leap releases.

## An app cannot receive connections (LocalSend) and the firewall has no service for it

firewalld only has built-in service names for common programs. Allowing all services made the app work but is not what you want. The answer pointed to a how-to for LocalSend; the safer pattern is to allow only the ports the app documents in the zone your network uses, and not whole services.

In YAiST: "Firewall → Open port" and "Firewall → Allow service" (fixes); "Firewall → Known services" lists the names.

Threads: [LocalSend configuration with firewall](https://forums.opensuse.org/t/181775)

Confidence: medium (accepted, asker confirmed, January 2025; the answer is a link, so the exact port is not in the thread); reviewed: no

## Port forwarding from the host to a libvirt VM does not work

On Leap 15.6 with a libvirt network named `virbr0`, forwarding failed with the default NAT network. What the poster reported as working: define the libvirt network as type `route` instead of `nat` (in the network XML), then add masquerading in firewalld. The thread stops there, and masquerading alone doesn't forward a port: the rule that sends a host port to the VM is missing. Our completion, with the VM's address and ports filled in, follows the masquerading rules below.

```sh
sudo firewall-cmd --permanent --zone=public --add-rich-rule='rule family=ipv4 masquerade'
sudo firewall-cmd --permanent --zone=public --add-masquerade
sudo firewall-cmd --permanent --zone=public --add-forward-port=port=HOSTPORT:proto=tcp:toport=VMPORT:toaddr=VM_ADDRESS   # ours, not from the thread
sudo firewall-cmd --reload
```

In YAiST: not yet: port forwarding and masquerading. "Firewall → Rules" shows what is open.

Threads: [Port forwarding firewalld + libvirt](https://forums.opensuse.org/t/185882)

Confidence: low (accepted, asker confirmed, but Leap 15.6, a newer member, and the thread leaves out the forwarding rule itself); reviewed: no

## The firewall blocks VPN (IKEv2) traffic but logs no drops

With strongSwan on Tumbleweed no connection got through, yet `firewall-cmd --set-log-denied=all` showed nothing; it worked with firewalld off or the interface in the trusted zone. The answer: zone masquerading rewrites the source address of traffic to the tunnel's network (the nat rule `masquerade` in `nat_POST_public_allow`); disable masquerading in the zone definition.

In YAiST: not yet: zone masquerading. "Firewall → Rules" lists the zones.

Threads: [Firewall blocks ikev2 traffic but logs no drops](https://forums.opensuse.org/t/184842)

Confidence: medium (accepted, 1 like, asker confirmed, Tumbleweed 2025); reviewed: no

## A Windows VM cannot reach Samba on the host while the firewall is on

The libvirt zone had the samba service and the interfaces `virbr0` and `vnet1` assigned, and it still failed. What the user ended up doing: a fixed IP on the bridge and an `/etc/hosts` entry in the guest, which resolved it (details of the route to that are in the thread).

In YAiST: "Firewall → Allow service" for samba (helps).

Threads: [Samba fails between Linux host and Windows guest](https://forums.opensuse.org/t/186520)

Confidence: low (asker's own workaround, Leap 15.6, newer member); reviewed: no

## "SFW2-INext-DROP-DEFLT" dropped DNS packets on Leap 15.6

The log prefix belongs to the old SuSEfirewall2. The user cured it by moving the whole system to firewalld (and re-connecting the interface to the `external` zone); afterwards new rejects were logged as `filter_IN_external_REJECT`, which are normal multicast noise from that zone.

In YAiST: "Firewall → Rules" shows the zones (explains only).

Threads: [Firewall is dropping DNS packets](https://forums.opensuse.org/t/193940)

Confidence: low (asker's own report, Leap 15.6 end of life, no confirmation by others); reviewed: no
