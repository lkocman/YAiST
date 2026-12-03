# Agama, the installer

Agama installs openSUSE Leap 16, Tumbleweed and SUSE Linux Enterprise 16, replacing YaST's installer. It runs from the installation medium and can be used in its web interface, from another computer, with the `agama` command-line tool, or unattended with a profile. These answers summarise the Agama documentation; for anything else, see https://agama-project.github.io/docs/overview.

## How do I install from another computer, or a machine without a screen?

Agama's interface is a web page, so any computer on the same network can show it: open `https://agama.local` in a browser (or `https://<IP address>`), or log in with `ssh root@agama.local`. The `.local` name comes from mDNS; don't rely on it in untrusted networks such as public Wi-Fi, where someone else could answer to it. The `inst.remote=0` boot option turns remote access off. More: https://agama-project.github.io/docs/overview

In YAiST: not covered; YAiST runs on the installed system.

Threads: [Remote access](https://agama-project.github.io/docs/overview/remote)

Confidence: high (official Agama documentation, 2026); reviewed: no

## What is the root password of the installation medium?

Set it with a boot option: `live.password=<password>` (plain text, visible in the boot menu), `live.password_hash=<hash>` (safer), or `live.password_dialog` / `live.password_systemd` to be asked for one while it boots. It's needed for SSH and for logging in from another computer. More: https://agama-project.github.io/docs/overview

In YAiST: not covered; YAiST runs on the installed system.

Threads: [Boot options](https://agama-project.github.io/docs/user/reference/boot_options)

Confidence: high (official Agama documentation, 2026); reviewed: no

## How do I install unattended, like with AutoYaST?

Write a profile in JSON or Jsonnet with what to install (product, storage, users, software) and pass it with the boot option `inst.auto=<URL>`, for example `inst.auto=http://example.org/tumbleweed.jsonnet`. Without it, Agama looks for `autoinst.jsonnet`, `autoinst.json` or `autoinst.xml` on a filesystem labelled OEMDRV and at the root of the installation medium. `inst.install=0` stops after reading the profile so you can review it; `inst.finish=reboot` (or stop, halt, poweroff) says what happens at the end. AutoYaST profiles work only in part: check the AutoYaST compatibility reference. More: https://agama-project.github.io/docs/overview

In YAiST: not covered; YAiST runs on the installed system.

Threads: [Unattended installation](https://agama-project.github.io/docs/overview/unattended), [AutoYaST compatibility](https://agama-project.github.io/docs/user/reference/autoyast)

Confidence: high (official Agama documentation, 2026); reviewed: no

## Can I script the installation from the command line?

Yes, with the `agama` tool on the installation medium, or from another computer with `agama --host https://<address>` after `agama auth login`: `agama config show` prints the settings, `agama config load <file>` loads a profile, `agama config edit` opens them in an editor, `agama install` installs and `agama finish` ends the installation. The `inst.script=<URL>` boot option runs your own script at boot instead. More: https://agama-project.github.io/docs/overview

In YAiST: not covered; YAiST runs on the installed system.

Threads: [Command-line tools](https://agama-project.github.io/docs/overview/cli), [Command-line reference](https://agama-project.github.io/docs/user/reference/cli)

Confidence: high (official Agama documentation, 2026); reviewed: no

## How do I collect the installer's logs for a bug report?

Run `agama logs store` on the installation medium (from a text console, Ctrl+Alt+F2, or over SSH): it packs the logs into a tar archive, and `-d <path>` says where to put it, for example on a USB stick. Attach the archive to the bug report. More: https://agama-project.github.io/docs/overview

In YAiST: Troubleshoot's reports are for the installed system; for the installer, attach these logs to the report by hand.

Threads: [Command-line reference](https://agama-project.github.io/docs/user/reference/cli)

Confidence: high (official Agama documentation, 2026); reviewed: no

## Which boot options change how Agama installs?

`inst.install_url=<URL>` installs from other repositories, `inst.register_url=<URL>` registers against an RMT or SCC proxy, `inst.self_update=0` stops the installer updating itself first, `inst.copy_network=0` doesn't copy the network connections to the new system, `proxy=protocol://[user[:password]@]host[:port]` sets a proxy, `inst.dud=<URL>` adds a driver update, and `fips=1` installs in FIPS mode. More: https://agama-project.github.io/docs/overview

In YAiST: not covered; YAiST runs on the installed system.

Threads: [Boot options](https://agama-project.github.io/docs/user/reference/boot_options)

Confidence: high (official Agama documentation, 2026); reviewed: no
