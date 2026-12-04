# Virtualization and containers

Problems with QEMU/KVM, VirtualBox and podman came up in 187 topics over the past two years, many right after a Tumbleweed update.

## A virtual machine (KVM/QEMU, NAT network) has no internet on Tumbleweed

The VM's packets reach the host's `virbr0` but are not forwarded: the host's firewall (firewalld uses nftables) and libvirt's NAT rules disagreed. Two posters fixed it by switching the backend to iptables.

For libvirt, in `/etc/libvirt/network.conf` set the firewall backend to iptables, then restart libvirt. For firewalld, set `FirewallBackend=iptables` in `/etc/firewalld/firewalld.conf`, restart it, and allow forwarding for the zone of `virbr0`:

```sh
sudo systemctl restart libvirtd
sudo systemctl restart firewalld
sudo firewall-cmd --get-active-zones
sudo firewall-cmd --add-forward --zone=<zone> --permanent
sudo firewall-cmd --reload        # --permanent alone doesn't change the running firewall
```

Caveat: both fixes are from early 2025; libvirt and firewalld change here, so first check the zone of `virbr0`.

In YAiST: "Firewall → Rules" shows the zones and open ports; changing the firewalld or libvirt backend is not yet an action.

Threads: [Windows 11 on QEMU/KVM: network inaccessible](https://forums.opensuse.org/t/181467), [No Internet inside VM with NAT](https://forums.opensuse.org/t/181563)

Confidence: medium (accepted, 4 likes on one, askers confirmed, Tumbleweed early 2025; lowered because it is an older workaround that may no longer be needed); reviewed: no

## VirtualBox says "VirtualBox can't operate in VMX root mode (VERR_VMX_IN_VMX_ROOT_MODE)" after a kernel update

Kernel 6.12 loads the KVM module's virtualization extension at boot, which blocks VirtualBox. Add this parameter to the kernel command line and reboot (VirtualBox 7.1.4 supports kernel 6.12, but needs it):

```sh
kvm.enable_virt_at_load=0
```

A different report of VirtualBox not starting after an upgrade was traced to hardware video acceleration in the VM settings: turn it off in the VM configuration, and if that helps look at the host's video driver.

In YAiST: "Kernel and boot → Add boot option" with `kvm.enable_virt_at_load=0` (snapshot taken first, effective after reboot).

Threads: [VirtualBox cannot boot Windows machine, VMX mode](https://forums.opensuse.org/t/181363), [Virtualbox not launching](https://forums.opensuse.org/t/184172)

Confidence: medium (accepted, askers confirmed, Tumbleweed 2024 and 2025; newer VirtualBox releases may not need the option); reviewed: no

## Podman build fails with "bind mounts cannot have any filesystem-specific options applied"

A `RUN --mount=type=cache` step failed in Tumbleweed snapshot 20250414 with `runc create failed: invalid mount`: a regression in runc. The workaround is to use crun as the OCI runtime. Install it and tell podman:

```sh
sudo zypper in crun
```

Then put this in `~/.config/containers/containers.conf` (create it if missing):

```
[engine]
runtime = "/usr/bin/crun"
```

In YAiST: not yet: podman's configuration. "Containers and Rancher" manages distrobox boxes and Rancher Desktop, not podman itself.

Threads: [crun vs runc as OCI runtime](https://forums.opensuse.org/t/184307)

Confidence: medium (accepted, reproduced in a fresh VM, trust level 2, Tumbleweed April 2025; a fix in runc may have arrived since); reviewed: no

## Virtual machines hang on a black screen with 100% CPU after a Tumbleweed update

After the update of 28 March 2025 all QEMU VMs (Windows 11; the Tumbleweed guest was fine) hung at a black screen. The cause was the update of `qemu-ovmf-x86_64` to version 202502. Going back to the previous version fixed it; the poster guessed a reinstall might be needed with later updates.

In YAiST: "Snapshots → Roll back" returns to before the update; downgrading one package is not yet an action.

Threads: [Virtual Machines will not start after last Tumbleweed upgrade](https://forums.opensuse.org/t/183867)

Confidence: medium (accepted, 4 likes, Tumbleweed March 2025; lowered because it was a regression that is likely fixed by now); reviewed: no
