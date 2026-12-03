# Rancher Desktop

Rancher Desktop runs containers and a local Kubernetes cluster on the desktop. On openSUSE it comes from the isv:Rancher:dev repository on the Open Build Service. These answers summarise the official Rancher Desktop FAQ for openSUSE; for anything else, see the documentation at https://docs.rancherdesktop.io/.

## zypper installs a nightly build of Rancher Desktop, not the release

The isv:Rancher:dev repository carries the releases (versions such as `0.release1.25…` for Rancher Desktop 1.x, `0.release2.0…` for the 2.0 preview in `rancher-desktop-2`) and nightly builds of the main branch, versioned `9.main…`. Because 9 sorts above 0, a plain `zypper install rancher-desktop` picks the nightly, and every update stays on nightlies. Ask for the release and lock the nightlies away:

```sh
sudo zypper install 'rancher-desktop<9'
sudo zypper addlock 'rancher-desktop>=9'
```

For the 2.0 preview, the same with `rancher-desktop-2`. More: https://docs.rancherdesktop.io/

In YAiST: "Containers and Rancher → Install Rancher Desktop" (fixes): adds the repository, installs the release (stable: 1.x; development: the 2.0 preview) and locks the nightlies.

Threads: [isv:Rancher:dev on the Open Build Service](https://build.opensuse.org/project/show/isv:Rancher:dev), [Rancher Desktop installation](https://docs.rancherdesktop.io/getting-started/installation/)

Confidence: high (checked with zypper on Leap 16.1 and Tumbleweed, December 2026); reviewed: no

## How do I try Rancher itself on my computer?

Run Rancher as a single container on Rancher Desktop: `docker run --privileged -d --restart=always -p 8080:80 -p 8443:443 rancher/rancher` (`nerdctl` instead of `docker` with the containerd engine), then open https://localhost:8443 and log in with the bootstrap password from `docker logs <container> 2>&1 | grep "Bootstrap Password:"`. It takes a few minutes to start. This is for testing, not production; the guide also shows a Helm install. More: https://docs.rancherdesktop.io/

In YAiST: "Containers and Rancher → Run Rancher (single node)" (fixes): pulls the latest Rancher, starts it and shows the address and the bootstrap password.

Threads: [Rancher on Rancher Desktop](https://docs.rancherdesktop.io/how-to-guides/rancher-on-rancher-desktop/)

Confidence: high (official Rancher Desktop documentation, 2026); reviewed: no

## docker says "error getting credentials … docker-credential-secretservice: executable file not found"

Rancher Desktop sets `"credsStore": "secretservice"` in `~/.docker/config.json`, and its helper, like its `docker`, `nerdctl` and `kubectl`, is in `~/.rd/bin`, which isn't on `PATH` by default (Rancher Desktop's Preferences, Application, Environment can add it). In a shell:

```sh
export PATH="$HOME/.rd/bin:$PATH"
export DOCKER_HOST="unix://$HOME/.rd/docker.sock"
```

More: https://docs.rancherdesktop.io/

In YAiST: "Containers and Rancher → Run Rancher (single node)" runs Rancher Desktop's tools with these settings.

Threads: [Rancher Desktop FAQ](https://docs.rancherdesktop.io/faq), [Rancher on Rancher Desktop](https://docs.rancherdesktop.io/how-to-guides/rancher-on-rancher-desktop/)

Confidence: high (seen with Rancher Desktop on openSUSE, December 2026; ~/.rd/bin and the socket are from the documentation); reviewed: no

## Is Rancher Desktop a desktop version of Rancher?

No. Rancher manages many Kubernetes clusters across an organisation's infrastructure; Rancher Desktop gives one developer containers and a local Kubernetes cluster on their own computer. More: https://docs.rancherdesktop.io/

In YAiST: "Containers and Rancher → Install Rancher Desktop" installs Rancher Desktop.

Threads: [Rancher Desktop FAQ](https://docs.rancherdesktop.io/faq#q-is-rancher-desktop-a-desktop-version-of-rancher)

Confidence: high (official Rancher Desktop FAQ, 2026); reviewed: no

## Can Docker or Podman be installed alongside Rancher Desktop?

They can be installed together, but only one container runtime should run at a time: stop one before starting the other. Rancher Desktop brings its own runtime (containerd with nerdctl, or dockerd) inside its virtual machine. More: https://docs.rancherdesktop.io/

In YAiST: not covered; distroboxes in "Containers and Rancher" use podman as your user and don't get in the way.

Threads: [Rancher Desktop FAQ](https://docs.rancherdesktop.io/faq#q-can-i-have-docker-desktop-installed-alongside-rancher-desktop)

Confidence: high (official Rancher Desktop FAQ, 2026); reviewed: no

## How do I turn off Kubernetes to save memory?

Open Preferences, then Kubernetes, and untick Enable Kubernetes: Rancher Desktop then runs only the container runtime. More: https://docs.rancherdesktop.io/

In YAiST: not covered, it's a setting in Rancher Desktop itself.

Threads: [Rancher Desktop FAQ](https://docs.rancherdesktop.io/faq#q-i-dont-need-the-kubernetes-cluster-deployed-by-rancher-desktop-how-do-i-disable-it-to-save-resources)

Confidence: high (official Rancher Desktop FAQ, 2026); reviewed: no

## Which folders can containers see?

On Linux, your home directory (`/home/$USER`) and `/tmp/rancher-desktop` are shared with Rancher Desktop's virtual machine, so volumes from there just work. Other folders need extra configuration. Containers reach services on the computer itself through `host.docker.internal` or `host.rancher-desktop.internal`, without `--add-host`. More: https://docs.rancherdesktop.io/

In YAiST: not covered.

Threads: [File sharing](https://docs.rancherdesktop.io/faq#q-does-file-sharing-work-similarly-to-docker-desktop-do-i-have-to-do-any-additional-configuration-to-mount-volumes-to-vms), [host.docker.internal](https://docs.rancherdesktop.io/faq#q-can-containers-reach-back-to-host-services-via-hostdockerinternal)

Confidence: high (official Rancher Desktop FAQ, 2026); reviewed: no

## Where are the logs, and where do the data volumes live?

The Troubleshooting page has Show Logs. Volumes are inside Rancher Desktop's virtual machine, in `/var/lib/docker/volumes` with dockerd; `rdctl shell` opens a shell there. The command-line tools Rancher Desktop installs (`docker`, `nerdctl`, `kubectl`, `rdctl`) live in `~/.rd/bin`, and nerdctl from elsewhere doesn't work with it: it has to run inside the virtual machine. More: https://docs.rancherdesktop.io/

In YAiST: not covered.

Threads: [Logs](https://docs.rancherdesktop.io/faq#q-where-can-i-find-detailed-logs), [Data volumes](https://docs.rancherdesktop.io/faq#q-where-does-rancher-desktop-actually-put-the-data-volumes)

Confidence: high (official Rancher Desktop FAQ, 2026); reviewed: no

## How do I uninstall Rancher Desktop completely, or go back to an older version?

First do a Factory Reset in Rancher Desktop (Troubleshooting), which removes its data; for a downgrade, don't keep the cached images. Then remove the package (`sudo zypper remove rancher-desktop`), or install the older release, for example `sudo zypper install --oldpackage 'rancher-desktop=0.release1.24…'` with the full version from `zypper search -s rancher-desktop`. More: https://docs.rancherdesktop.io/

In YAiST: "Packages → Remove" removes the package; the Factory Reset is in Rancher Desktop.

Threads: [Clean uninstall](https://docs.rancherdesktop.io/faq#q-how-can-i-perform-a-clean-uninstall-of-rancher-desktop), [Downgrade](https://docs.rancherdesktop.io/faq#q-how-can-i-downgrade-rancher-desktop-to-a-non-current-older-release-version)

Confidence: high (official Rancher Desktop FAQ, 2026); reviewed: no
