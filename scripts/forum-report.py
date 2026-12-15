#!/usr/bin/python3
"""What openSUSE users ask on forums.opensuse.org, by theme.

  forum-report.py crawl DIR SINCE [--resume]
        fetch every topic created since SINCE (YYYY-MM-DD) into DIR, newest
        first. DIR must be new or empty: a snapshot is one crawl, so views and
        solved states are from one day. --resume continues an interrupted one.
  forum-report.py themes DIR FROM TO [COVERAGE.toml]
        topics per theme created between FROM and TO (YYYY-MM-DD), as a
        Markdown table; with docs/forums/coverage.toml also YAiST's coverage
  forum-report.py trends DIR FROM TO [COVERAGE.toml]
        what is hot between FROM and TO: topics per theme next to the period
        of the same length before it (the crawl must reach back that far),
        the most active threads (posts in the period) with their themes, and the topics no theme
        matches; Markdown, for the monthly "Forum trends" issue

Reads the forum's public Discourse JSON API: no login, one request a
second, titles and tags only. Support categories in every language count;
announcements, screenshots and forum feedback don't, Open Chat is separate.
A topic can have several themes; the rules match English and the common
words of the other forum languages. See docs/forums/README.md.
"""
import json, os, re, sys, time, tomllib, urllib.request
from collections import Counter

FORUM = "https://forums.opensuse.org"
AGENT = {"User-Agent": "forum-report (YAiST)"}
NOT_SUPPORT = {"News and Announcements", "Screenshots", "Forums Feedback", "Forum-Feedback", "Anuncios y novedades",
               "Nieuws, aankondigingen en vragen over het forum", "Notícias", "Informacje i dyskusja na temat Forum", "Open Chat"}

THEMES = [
    ("nvidia", "NVIDIA drivers", r"nvidia|g0[4-7]\b|optimus|prime-select|nouveau|cuda|\bmok\b"),
    ("desktop", "Desktop: Plasma, GNOME, Wayland/X11", r"plasma|\bkde\b|kwin|gnome|wayland|x11|xorg|xfce|desktop|panel|widget|dolphin|konsole|krunner|baloo|kwallet|mutter|shell extension|cinnamon|sway|hyprland|lxqt|icewm|window manager"),
    ("login", "Login screen and session", r"sddm|gdm|lightdm|\bplm\b|login manager|plasmalogin|login screen|log ?in loop|autologin|black screen after login|session (won't|does not|fails)|can'?t log ?in|cannot log ?in|fails to login|failed to login|login fail|lock screen"),
    ("display", "Displays: monitors, resolution, scaling", r"monitor|resolution|scaling|hidpi|refresh rate|second screen|external display|multi.?monitor|screen tearing|flicker|brightness|backlight|hdmi|displayport|bildschirm|pantalla|ekran|монитор"),
    ("zypper", "zypper update/dup failures", r"zypper|\bdup\b|\bpgp\b|dist-upgrade|conflict|dependenc|vendor change|nothing provides|problem: |gpg|signing key|repomd|keyring|rpm database|transaction|update fail|failed to update|can'?t update|cannot update|aktualisier|actualiz|aktualiz|обновлен|atualiz|rpm signature|signature verification"),
    ("repos", "Repositories and mirrors", r"\brepos?\b|repositor|mirror|download\.opensuse|cdn\.opensuse|packman|\bobs\b|home:|openSUSE-repos|metalink|refresh"),
    ("codecs", "Codecs and video playback", r"codec|packman|ffmpeg|h\.?264|h\.?265|hevc|openh264|gstreamer|vlc|mpv|video playback|can'?t play|cannot play|multimedia|vaapi|hardware (video )?acceleration|libav"),
    ("boot", "Boot: GRUB, BLS, EFI, Secure Boot", r"grub|boot|\bbls\b|systemd-boot|\befi\b|uefi|secure ?boot|shim|emergency mode|dracut|initrd|kernel panic|dual.?boot|windows 1[01]|bootloader|plymouth|bootet|startet nicht|arranque|не загружается|uruchom"),
    ("install", "Installation (Agama, partitioning, USB)", r"install(ation|er)? (fail|error|stuck|issue|problem)|agama|installer|partition|bootable usb|live usb|\biso\b|net ?install|fresh install|new install|reinstall|instalaci|installation|instalac"),
    ("upgrade", "Release upgrades (15.6 → 16, 16.0 → 16.1)", r"upgrad|migrat|15\.6.*16|16\.0.*16\.1|leap 16\.1|opensuse-migration-tool|zypper --releasever|releasever"),
    ("network", "Network: Wi-Fi, Ethernet, DNS, VPN", r"wifi|wi-fi|wlan|wireless|ethernet|network|networkmanager|wicked|dns|dhcp|ip address|static ip|vpn|wireguard|openvpn|proxy|internet|router|iwlwifi|rtl8|realtek|broadcom|bcm43|ath1[01]k|mt79|netzwerk|netwerk|\bred\b|internet|wlan|sieć|сеть|\brede\b"),
    ("sharing", "Sharing and remote: Samba, NFS, SSH, RDP/VNC", r"samba|smb|cifs|nfs|ssh|sshd|rdp|xrdp|vnc|remote desktop|krdp|share|sftp|rsync"),
    ("firewall", "Firewall", r"firewall|firewalld|iptables|nftables|port forward|open port"),
    ("printing", "Printers and scanners", r"\bprint|cups|scanner|\bscan\b|sane|hplip|epson|brother|canon|xsane|skanlite|drucker|drucken|printer|impresora|imprimir|drukark|принтер|impressora|scanner"),
    ("audio", "Sound and Bluetooth", r"sound|audio|\bvolume\b|pipewire|pulseaudio|wireplumber|alsa|speaker|headphone|microphone|\bmic\b|bluetooth|headset|hdmi audio|no sound|\bton\b|kein ton|geluid|sonido|audio|dźwięk|звук|\bsom\b"),
    ("yast", "YaST gone, Cockpit, Myrlyn", r"\byast|cockpit|myrlyn|yast2|software manager|package manager gui"),
    ("browser", "Browsers: Firefox, Chrome", r"firefox|chrom(e|ium)|brave|browser|thunderbird"),
    ("btrfs", "Btrfs, snapper, disk space", r"btrfs|snapper|snapshot|rollback|qgroup|disk (full|space)|no space|root partition full|/ is full|out of space"),
    ("disks", "Disks, filesystems, encryption, mounting", r"disk|ssd|nvme|hdd|mount|fstab|ext4|xfs|ntfs|exfat|luks|encrypt|lvm|\braid\b|partition|usb drive|external drive|\bsmart\b|fsck|swap|festplatte|platte|disco|dysk|диск"),
    ("gaming", "Gaming: Steam, Wine, Proton", r"steam|proton|\bwine\b|lutris|heroic|game|gaming|gamemode|vulkan"),
    ("power", "Suspend, hibernate, power", r"suspend|hibernat|sleep|resume|power|battery|tlp|power-profiles|shutdown|reboot (hang|stuck|slow)|freeze|freezes|\bhang"),
    ("virt", "Virtualization and containers", r"virtualbox|vbox|qemu|kvm|libvirt|virt-manager|vmware|docker|podman|distrobox|container|virtual machine|\bvm\b|hyper-v|wsl"),
    ("kernel", "Kernel, modules, kmp/DKMS", r"kernel|kmp\b|dkms|module|kernel-default|kernel-devel|headers|lsmod|modprobe|firmware|initramfs|zram"),
    ("software", "Installing software: rpm, Flatpak, AppImage", r"flatpak|flathub|appimage|\bsnap\b|\.rpm\b|\.deb\b|install (a |an )?(package|program|app)|how to install|discover|gnome software|\bopi\b|software center|rpm -i"),
    ("users", "Users, sudo, permissions, polkit", r"sudo|root password|permission|polkit|user account|add user|group|chmod|chown|pkexec|authentication|password"),
    ("locale", "Locale, keyboard, input, fonts", r"locale|language|keyboard|layout|input method|ibus|fcitx|font|unicode|time ?zone|timezone|clock|ntp|chrony|emoji"),
    ("laptop", "Laptop hardware: touchpad, webcam, fingerprint", r"touchpad|trackpad|webcam|camera|fingerprint|fprint|keyboard backlight|\blid\b|hotkey|function key|fn key|thinkpad|\bdell\b|lenovo|asus|hp laptop|framework"),
    ("selinux", "SELinux / AppArmor", r"selinux|apparmor|avc denied|setroubleshoot|restorecon|semanage"),
    ("immutable", "Immutable: Aeon, Kalpa, MicroOS, transactional-update", r"aeon|kalpa|microos|transactional|immutable|tukit"),
    ("gpu", "AMD/Intel graphics, Mesa", r"amdgpu|radeon|\bamd\b.*(gpu|graphics)|mesa|intel (graphics|arc|gpu)|\bgpu\b|i915|xe driver|graphics card|vulkan"),
    ("updates", "Updates in general, PackageKit, offline updates", r"update routine|how (often|to) update|after (the |an |today'?s? )?update|since (the |last )?update|update broke|updating|packagekit|offline update|auto.?update|update notification|discover updates|tumbleweed snapshot|snapshot 20\d{6}"),
    ("choice", "Which openSUSE, release policy, general advice", r"slowroll vs|leap vs|tumbleweed vs|which (one|version|distro|flavou?r)|difference(s)? between|advice|recommend|newbie|beginner|new user|windows (refugee|user)|switching from|coming from|release (cycle|policy|schedule)|support (period|lifetime)|end of life|eol\b|should i (use|install)"),
    ("server", "Server services: mail, web, DNS, directory", r"postfix|dovecot|apache|nginx|httpd|virtual host|mariadb|mysql|postgres|\bbind\b|\bnamed\b|unbound|\bnis\b|ypbind|ldap|sssd|kerberos|samba ad|nextcloud|mail server|dkim|amavis|\bcron|systemd timer|webmin"),
    ("devel", "Building and development, OBS packaging", r"compil|gcc|glibc|glibcxx|libstdc|cmake|\bmake\b|build (fail|error)|devel|header|\bosc\b|\bspec file|packaging|source rpm|src\.rpm|rpmbuild|link(er|ing) error|python3?-|\bpip\b|\brust\b|cargo"),
    ("apps", "Other applications (office, mail, IDEs, …)", r"libreoffice|office|gimp|kdenlive|obs studio|blender|thunderbird|evolution|vscode|visual studio|\bcode\b|python|java|emacs|vim|discord|zoom|teams|skype|spotify|telegram|signal"),
]

COMPILED = [(k, t, re.compile(rx)) for k, t, rx in THEMES]


def themes_of(title, tags):
    text = (title + " " + " ".join(tags or [])).lower()
    return [k for k, _, rx in COMPILED if rx.search(text)]


def get(url):
    for attempt in range(5):
        try:
            with urllib.request.urlopen(urllib.request.Request(url, headers=AGENT), timeout=30) as r:
                return r.read()
        except Exception as e:  # network hiccups and rate limits: wait, retry
            print(f"retry {url}: {e}", file=sys.stderr)
            time.sleep(10 * (attempt + 1))
    sys.exit(f"gave up on {url}")


def save(path, data):
    """Write the whole file or nothing: a half-written page would look cached."""
    tmp = path + ".part"
    with open(tmp, "wb") as f:
        f.write(data)
    os.replace(tmp, path)


def crawl(out, since, resume=False):
    os.makedirs(out, exist_ok=True)
    if not resume and any(f.startswith("page") for f in os.listdir(out)):
        sys.exit(f"{out} already has a crawl; use a new directory, or --resume to continue it")
    save(os.path.join(out, "categories.json"), get(f"{FORUM}/categories.json?include_subcategories=true"))
    page = 0
    while True:
        path = os.path.join(out, f"page{page:05d}.json")
        if not os.path.exists(path):
            save(path, get(f"{FORUM}/latest.json?order=created&no_definitions=true&page={page}"))
            time.sleep(1.0)
        topics = json.load(open(path))["topic_list"]["topics"]
        if not topics or min(t["created_at"] for t in topics)[:10] < since:
            break
        page += 1


def load(out, start, end):
    names = {}

    def walk(cats):
        for c in cats:
            names[c["id"]] = c["name"]
            walk(c.get("subcategory_list") or [])

    walk(json.load(open(os.path.join(out, "categories.json")))["category_list"]["categories"])
    seen = {}
    for f in sorted(os.listdir(out)):
        if f.startswith("page"):
            for t in json.load(open(os.path.join(out, f)))["topic_list"]["topics"]:
                seen[t["id"]] = t
    return [t | {"cat": names.get(t["category_id"], "")} for t in seen.values() if start <= t["created_at"][:10] <= end]


def report(out, start, end, coverage=None):
    topics = [t for t in load(out, start, end) if t["cat"] not in NOT_SUPPORT]
    count, views, solved = Counter(), Counter(), Counter()
    unclassified = 0
    for t in topics:
        found = themes_of(t["title"], t.get("tags"))
        unclassified += not found
        for k in found:
            count[k] += 1
            views[k] += t.get("views") or 0
            solved[k] += bool(t.get("has_accepted_answer"))
    titles = {k: t for k, t, _ in THEMES}
    cov = tomllib.load(open(coverage, "rb")) if coverage else {}
    print(f"{len(topics)} support topics from {start} to {end}; {unclassified} without a theme.\n")
    head, rule = "| Theme | Topics | Views | Solved |", "|---|---:|---:|---:|"
    if cov:
        head, rule = head + " YAiST | Gap |", rule + "---|---|"
    print(head + "\n" + rule)
    for k, c in count.most_common():
        row = f"| {titles[k]} | {c} | {views[k]} | {100 * solved[k] // c}% |"
        if cov:
            row += f" {cov.get(k, {}).get('level', '?')} | {cov.get(k, {}).get('gap', '')} |"
        print(row)


def trends(out, start, end, coverage=None):
    from datetime import date, timedelta
    d0, d1 = date.fromisoformat(start), date.fromisoformat(end)
    before = (d0 - (d1 - d0) - timedelta(days=1)).isoformat(), (d0 - timedelta(days=1)).isoformat()
    support = lambda ts: [t for t in ts if t["cat"] not in NOT_SUPPORT]
    now, prev = support(load(out, start, end)), support(load(out, *before))
    count = lambda ts: Counter(k for t in ts for k in themes_of(t["title"], t.get("tags")))
    cn, cp = count(now), count(prev)
    titles = {k: t for k, t, _ in THEMES}
    cov = tomllib.load(open(coverage, "rb")) if coverage else {}
    print(f"# Forum trends {start} to {end}\n")
    print(f"{len(now)} support topics, against {len(prev)} from {before[0]} to {before[1]}. "
          "Counts come from titles and tags (scripts/forum-report.py); a topic can have several themes.\n")
    print("## Themes\n\n| Theme | Topics | Before | Change | YAiST | Gap |\n|---|---:|---:|---:|---|---|")
    for k, c in sorted(cn.items(), key=lambda kv: (kv[1] - cp[kv[0]], kv[1]), reverse=True):
        print(f"| {titles[k]} | {c} | {cp[k]} | {c - cp[k]:+d} | {cov.get(k, {}).get('level', '')} | {cov.get(k, {}).get('gap', '')} |")
    # Active, not only new: a thread from before FROM with replies in the period counts too.
    active = [t for t in support(load(out, before[0], end)) if (t.get("last_posted_at") or "")[:10] >= start]
    hot = sorted(active, key=lambda t: (t.get("views") or 0) + 20 * (t.get("posts_count") or 0), reverse=True)[:20]
    print("\n## Most active threads\n\nTopics with posts in the period, ranked by views plus 20 per post (both over the thread's whole life).\n\n| Thread | Views | Posts | Solved | Themes |\n|---|---:|---:|---|---|")
    for t in hot:
        found = ", ".join(themes_of(t["title"], t.get("tags"))) or "**none**"
        title = t["title"].replace("|", "/")
        print(f"| [{title}]({FORUM}/t/{t['id']}) | {t.get('views') or 0} | {t.get('posts_count') or 0} | "
              f"{'yes' if t.get('has_accepted_answer') else ''} | {found} |")
    loose = [t for t in now if not themes_of(t["title"], t.get("tags"))]
    print(f"\n## No theme ({len(loose)})\n")
    print("Titles the rules miss: a new theme, or words a rule should learn.\n")
    for t in sorted(loose, key=lambda t: t.get("views") or 0, reverse=True)[:30]:
        print(f"- [{t['title']}]({FORUM}/t/{t['id']})")
    print("\n## What to do\n\nRead the hot threads, add or update answers in docs/knowledge-base/ "
          "(with their confidence lines), adjust docs/forums/coverage.toml and the theme rules, then close this issue.")


if __name__ == "__main__":
    args = sys.argv[1:]
    if len(args) in (3, 4) and args[0] == "crawl" and args[3:] in ([], ["--resume"]):
        crawl(args[1], args[2], resume=bool(args[3:]))
    elif len(args) in (4, 5) and args[0] == "themes":
        report(args[1], args[2], args[3], *args[4:])
    elif len(args) in (4, 5) and args[0] == "trends":
        trends(args[1], args[2], args[3], *args[4:])
    else:
        sys.exit(__doc__)
