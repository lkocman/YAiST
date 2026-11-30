//! Validators for parameters that end up in commands or D-Bus calls.

type R = Result<(), String>;

fn chars_ok(s: &str, extra: &str) -> bool {
    s.chars().all(|c| c.is_ascii_alphanumeric() || extra.contains(c))
}

pub fn username(s: &str) -> R {
    let first_ok = s.chars().next().is_some_and(|c| c.is_ascii_lowercase() || c == '_');
    if !first_ok || s.len() > 32 || !s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-') {
        return Err("use lowercase letters, digits, '_' or '-', starting with a letter (max 32)".into());
    }
    Ok(())
}

/// GECOS field: no colons or newlines.
pub fn full_name(s: &str) -> R {
    if s.contains([':', '\n', ',']) || s.len() > 128 {
        return Err("must not contain ':', ',' or newlines".into());
    }
    Ok(())
}

/// A port or range: `8080` or `60000-61000`.
pub fn port(s: &str) -> R {
    let ok = |p: &str| p.parse::<u16>().is_ok_and(|n| n > 0);
    let valid = match s.split_once('-') {
        Some((a, b)) => ok(a) && ok(b),
        None => ok(s),
    };
    if valid {
        Ok(())
    } else {
        Err("expected a port 1-65535 or a range like 60000-61000".into())
    }
}

/// A firewall rule as shown in the panel: `8080/tcp` or a service name.
pub fn firewall_rule(s: &str) -> R {
    match s.split_once('/') {
        Some((p, proto)) => {
            port(p)?;
            if !["tcp", "udp", "sctp", "dccp"].contains(&proto) {
                return Err("protocol must be tcp, udp, sctp or dccp".into());
            }
            Ok(())
        }
        None => name(s),
    }
}

/// firewalld zone/service names, SELinux booleans, repository aliases.
pub fn name(s: &str) -> R {
    if s.is_empty() || s.len() > 128 || s.starts_with('-') || !chars_ok(s, "_.+-") {
        return Err("use letters, digits, '_', '.', '+' or '-'".into());
    }
    Ok(())
}

/// Repository aliases, space separated (may be empty).
pub fn names(s: &str) -> R {
    s.split_whitespace().try_for_each(name)
}

/// Package names, space separated.
pub fn packages(s: &str) -> R {
    if s.split_whitespace().next().is_none() {
        return Err("no package given".into());
    }
    for p in s.split_whitespace() {
        if p.starts_with('-') || !chars_ok(p, "_.+-") {
            return Err(format!("'{p}' is not a package name"));
        }
    }
    Ok(())
}

pub fn search_term(s: &str) -> R {
    if s.starts_with('-') || s.len() > 100 || !chars_ok(s, "_.+-* ") {
        return Err("use letters, digits and _ . + - *".into());
    }
    Ok(())
}

pub fn repo_url(s: &str) -> R {
    let ok_scheme = ["https://", "http://", "obs://"].iter().any(|p| s.starts_with(p));
    if !ok_scheme || s.chars().any(char::is_whitespace) {
        return Err("expected an https:// (or obs://) URL".into());
    }
    Ok(())
}

/// OBS project, e.g. `home:alice` or `devel:languages:rust`.
pub fn obs_project(s: &str) -> R {
    if s.is_empty() || s.starts_with(':') || s.contains("::") || !chars_ok(s, ":_.+-") {
        return Err("expected an OBS project like home:user or devel:tools".into());
    }
    Ok(())
}

pub fn hostname(s: &str) -> R {
    let label_ok = |l: &str| !l.is_empty() && l.len() <= 63 && !l.starts_with('-') && !l.ends_with('-') && chars_ok(l, "-");
    if s.len() > 253 || !s.split('.').all(label_ok) {
        return Err("letters, digits and '-', dot-separated labels".into());
    }
    Ok(())
}

pub fn timezone(s: &str) -> R {
    if s.contains("..") || s.starts_with('/') || !chars_ok(s, "/_+-") {
        return Err("expected a zone like Europe/Prague".into());
    }
    if !std::path::Path::new("/usr/share/zoneinfo").join(s).is_file() {
        return Err(format!("unknown time zone '{s}'"));
    }
    Ok(())
}

/// A Flatpak application ID, reverse DNS: `com.valvesoftware.Steam`.
pub fn flatpak_app(s: &str) -> R {
    let parts: Vec<&str> = s.split('.').collect();
    let part_ok = |p: &&str| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') && !p.starts_with('-');
    if parts.len() < 3 || s.len() > 255 || !parts.iter().all(part_ok) {
        return Err("expected an application ID like org.videolan.VLC".into());
    }
    Ok(())
}

/// A CUPS device URI: `ipp://printer.local/ipp/print`, `usb://HP/...`,
/// `hp:/usb/...`, `socket://10.0.0.5`.
pub fn printer_uri(s: &str) -> R {
    let schemes = ["ipp://", "ipps://", "http://", "https://", "socket://", "lpd://", "usb://", "hp:/", "dnssd://", "ippusb://"];
    if !schemes.iter().any(|p| s.starts_with(p)) || s.chars().any(|c| c.is_whitespace() || c.is_control()) || s.len() > 1024 {
        return Err("expected a printer URI such as ipp://printer.local/ipp/print".into());
    }
    Ok(())
}

/// What hp-setup accepts: an IP address, a hostname or a USB serial number.
pub fn hp_address(s: &str) -> R {
    if s.starts_with('-') || s.is_empty() || s.len() > 253 || !chars_ok(s, ".-:_") {
        return Err("expected an IP address, a hostname or the printer's serial number".into());
    }
    Ok(())
}

/// A Leap release such as `16.1`.
pub fn release_version(s: &str) -> R {
    match s.split_once('.') {
        Some((a, b)) if !a.is_empty() && !b.is_empty() && a.len() <= 2 && b.len() <= 2 && (a.to_owned() + b).chars().all(|c| c.is_ascii_digit()) => {
            Ok(())
        }
        _ => Err("expected a release like 16.1".into()),
    }
}

/// `16.1` > `16.0` > `15.6`, compared numerically.
pub fn version_newer(candidate: &str, current: &str) -> bool {
    let parse = |v: &str| -> (u32, u32) {
        let (a, b) = v.split_once('.').unwrap_or((v, "0"));
        (a.parse().unwrap_or(0), b.parse().unwrap_or(0))
    };
    parse(candidate) > parse(current)
}

/// A snapper snapshot number (0 is the running system and can't be used).
pub fn snapshot_number(s: &str) -> R {
    match s.parse::<u32>() {
        Ok(n) if n > 0 => Ok(()),
        _ => Err("expected a snapshot number (1 or higher)".into()),
    }
}

/// A one-line description, e.g. for a snapshot.
pub fn description(s: &str) -> R {
    if s.is_empty() || s.len() > 200 || s.chars().any(char::is_control) || s.starts_with('-') {
        return Err("one line, up to 200 characters".into());
    }
    Ok(())
}

// --- Troubleshoot -------------------------------------------------------

/// A boot as journalctl counts them: `0` is this boot, `-1` the one before,
/// down to `-99`.
pub fn boot_offset(s: &str) -> R {
    let past = |n: &str| !n.is_empty() && n.len() <= 2 && !n.starts_with('0') && n.chars().all(|c| c.is_ascii_digit());
    if s == "0" || s.strip_prefix('-').is_some_and(past) {
        Ok(())
    } else {
        Err("expected 0 for this boot, -1 for the one before, and so on".into())
    }
}

/// A process id, as coredumpctl lists crashes.
pub fn pid(s: &str) -> R {
    match s.parse::<u32>() {
        Ok(n) if n > 0 && n <= 4_194_304 && !s.starts_with('0') => Ok(()),
        _ => Err("expected a process id as listed in the crashes".into()),
    }
}

/// What yaist-helper's `logs` operation reads: a section name, for journal
/// sections with the boot (`kernel@-1`).
pub fn log_section(s: &str) -> R {
    const JOURNAL: [&str; 4] = ["kernel", "errors", "end", "suspend"];
    const OTHER: [&str; 4] = ["boots", "zypp-history", "zypper-errors", "kdump"];
    match s.split_once('@') {
        Some((name, boot)) if JOURNAL.contains(&name) => boot_offset(boot),
        None if OTHER.contains(&s) => Ok(()),
        _ => Err(format!("unknown log section '{s}'")),
    }
}

/// An absolute path to a program, as coredumpctl reports it, before it goes
/// to `rpm -qf`.
pub fn program_path(s: &str) -> R {
    if !s.starts_with('/') || s.len() > 4096 || s.contains("/../") || s.chars().any(char::is_control) {
        return Err("expected an absolute path".into());
    }
    Ok(())
}

// --- end Troubleshoot ---------------------------------------------------

// ---- SELinux (crates/yaist-modules/src/selinux.rs, yaist-helper) ----

/// A file or directory for restorecon or `semanage fcontext`: absolute,
/// without `.`/`..` parts, white space or control characters, and not `/`
/// itself (relabelling everything is a reboot with an autorelabel).
pub fn selinux_path(s: &str) -> R {
    if !s.starts_with('/') || s.len() > 4096 {
        return Err("use an absolute path such as /srv/www".into());
    }
    if s.trim_end_matches('/').is_empty() {
        return Err("name a directory, not the whole file system (/)".into());
    }
    if s.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("the path must not contain spaces or control characters".into());
    }
    let inner = s.trim_end_matches('/');
    if inner[1..].split('/').any(|part| part.is_empty() || part == "." || part == "..") {
        return Err("write the path without '..', '.' or '//'".into());
    }
    Ok(())
}

/// An SELinux type such as `http_port_t` or `httpd_sys_content_t`.
pub fn selinux_type(s: &str) -> R {
    let ok = s.len() > 2
        && s.len() <= 128
        && s.ends_with("_t")
        && s.starts_with(|c: char| c.is_ascii_lowercase())
        && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if ok {
        Ok(())
    } else {
        Err("expected an SELinux type: lowercase letters, digits and '_', ending in _t (e.g. http_port_t)".into())
    }
}

/// One port, 1-65535 (no ranges).
pub fn single_port(s: &str) -> R {
    match s.parse::<u16>() {
        Ok(n) if n > 0 => Ok(()),
        _ => Err("expected a port number 1-65535".into()),
    }
}

/// tcp or udp, the protocols `semanage port` takes for a port.
pub fn tcp_udp(s: &str) -> R {
    if s == "tcp" || s == "udp" {
        Ok(())
    } else {
        Err("protocol must be tcp or udp".into())
    }
}

/// The `semanage fcontext` pattern for a directory and everything under it:
/// the path with regex characters escaped, then `(/.*)?`. Takes a path that
/// passed [`selinux_path`].
pub fn selinux_fcontext_spec(path: &str) -> String {
    let mut spec = String::new();
    for c in path.trim_end_matches('/').chars() {
        if r"\.^$|?*+()[]{}".contains(c) {
            spec.push('\\');
        }
        spec.push(c);
    }
    spec + "(/.*)?"
}

#[cfg(test)]
mod selinux_tests {
    use super::*;

    #[test]
    fn selinux_paths() {
        assert!(selinux_path("/srv/www").is_ok());
        assert!(selinux_path("/srv/www/").is_ok());
        assert!(selinux_path("/home/alice/public_html").is_ok());
        assert!(selinux_path("srv/www").is_err());
        assert!(selinux_path("/").is_err());
        assert!(selinux_path("//").is_err());
        assert!(selinux_path("/srv/../etc").is_err());
        assert!(selinux_path("/srv/./www").is_err());
        assert!(selinux_path("/srv//www").is_err());
        assert!(selinux_path("/srv/my www").is_err());
        assert!(selinux_path("/srv/www\n/etc").is_err());
        assert!(selinux_path("-R").is_err());
    }

    #[test]
    fn selinux_types_ports_protocols() {
        assert!(selinux_type("http_port_t").is_ok());
        assert!(selinux_type("httpd_sys_content_t").is_ok());
        assert!(selinux_type("http_port").is_err());
        assert!(selinux_type("Http_port_t").is_err());
        assert!(selinux_type("_t").is_err());
        assert!(selinux_type("-t_t").is_err());
        assert!(selinux_type("http-port_t").is_err());
        assert!(single_port("8080").is_ok());
        assert!(single_port("65535").is_ok());
        assert!(single_port("0").is_err());
        assert!(single_port("65536").is_err());
        assert!(single_port("8000-8010").is_err());
        assert!(tcp_udp("tcp").is_ok());
        assert!(tcp_udp("udp").is_ok());
        assert!(tcp_udp("sctp").is_err());
    }

    #[test]
    fn fcontext_specs_escape_regex() {
        assert_eq!(selinux_fcontext_spec("/srv/www/"), "/srv/www(/.*)?");
        assert_eq!(selinux_fcontext_spec("/srv/www.example+1"), r"/srv/www\.example\+1(/.*)?");
    }
}

// --- Boot module (boot.rs) ---

/// A kernel boot option for update-bootloader: `key` or `key=value` from
/// `[A-Za-z0-9_.,:/=-]`, no spaces or quotes. Options that decide which
/// system boots (`root=`, `rootflags=`, `init=`) are refused.
pub fn boot_option(s: &str) -> R {
    if s.is_empty() || s.len() > 256 || s.starts_with(['-', '=']) || !chars_ok(s, "_.,:/=-") {
        return Err("expected key or key=value (letters, digits and _ . , : / = -; no spaces or quotes)".into());
    }
    let key = s.split('=').next().unwrap_or(s);
    if ["root", "rootflags", "init"].contains(&key) {
        return Err(format!("YAiST doesn't change {key}=: a wrong value leaves the system unbootable"));
    }
    Ok(())
}

/// A boot entry as the boot loader names it: a GRUB menu title such as
/// `Advanced options for openSUSE Leap 16.1>openSUSE Leap 16.1, with Linux
/// 6.12.0-160100.9-default`, a menu index, or a BLS entry file name.
pub fn boot_entry(s: &str) -> R {
    let bad = |c: char| c.is_control() || "\"'`$\\".contains(c);
    if s.trim().is_empty() || s.len() > 256 || s.starts_with('-') || s.chars().any(bad) {
        return Err("expected a boot entry name, as listed (no quotes, backslashes or '$')".into());
    }
    Ok(())
}

/// A kernel version as `uname -r` prints it, e.g. `6.12.0-160100.9-default`.
pub fn kernel_version(s: &str) -> R {
    if s.len() > 128 || !s.starts_with(|c: char| c.is_ascii_digit()) || s.contains("..") || !chars_ok(s, "._+-") {
        return Err("expected a kernel version like 6.12.0-160100.9-default".into());
    }
    Ok(())
}

// --- end Boot module ---

// Containers (distrobox).

/// A distrobox name, as podman allows container names: a letter or digit,
/// then letters, digits, '_', '.' or '-' (kept to 63, a hostname label).
pub fn box_name(s: &str) -> R {
    let first_ok = s.chars().next().is_some_and(|c| c.is_ascii_alphanumeric());
    if !first_ok || s.len() > 63 || !chars_ok(s, "_.-") {
        return Err("use letters, digits, '_', '.' or '-', starting with a letter or digit (max 63)".into());
    }
    Ok(())
}

/// An app for `distrobox-export --app`: a program or desktop file name such
/// as `code` or `org.gnome.gedit`, no paths or options.
pub fn box_app(s: &str) -> R {
    let first_ok = s.chars().next().is_some_and(|c| c.is_ascii_alphanumeric());
    if !first_ok || s.len() > 128 || !chars_ok(s, "_.+-") {
        return Err("expected an app name like code or org.gnome.gedit".into());
    }
    Ok(())
}

#[cfg(test)]
mod container_tests {
    use super::*;

    #[test]
    fn box_names() {
        for ok in ["tumbleweed", "leap15-6", "ubuntu-24-04", "dev_box.1", "Fedora"] {
            assert!(box_name(ok).is_ok(), "{ok}");
        }
        for bad in ["", "-x", "--root", ".hidden", "_x", "a b", "a/b", "a;rm", "box$", &"a".repeat(64)] {
            assert!(box_name(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn box_apps() {
        for ok in ["code", "org.videolan.VLC", "gimp-2.10", "libreoffice+x"] {
            assert!(box_app(ok).is_ok(), "{ok}");
        }
        for bad in ["", "-x", "--delete", "/usr/bin/code", "../x", "a b", "a;b", "a\nb"] {
            assert!(box_app(bad).is_err(), "{bad}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_option_injection() {
        assert!(username("-oops").is_err());
        assert!(packages("vim --force").is_err());
        assert!(name("-x").is_err());
    }

    #[test]
    fn accepts_common_values() {
        assert!(username("alice").is_ok());
        assert!(firewall_rule("8080/tcp").is_ok());
        assert!(firewall_rule("ssh").is_ok());
        assert!(port("60000-61000").is_ok());
        assert!(obs_project("devel:languages:rust").is_ok());
        assert!(release_version("16.1").is_ok());
        assert!(flatpak_app("com.valvesoftware.Steam").is_ok());
        assert!(flatpak_app("--user").is_err());
        assert!(flatpak_app("org.foo").is_err());
        assert!(snapshot_number("42").is_ok());
    }

    #[test]
    fn release_versions() {
        assert!(release_version("16").is_err());
        assert!(release_version("16.1; rm").is_err());
        assert!(release_version("../16.0").is_err());
        assert!(snapshot_number("0").is_err());
        assert!(snapshot_number("-1").is_err());
        assert!(version_newer("16.0", "15.6"));
        assert!(version_newer("16.10", "16.9"));
        assert!(!version_newer("16.0", "16.0"));
    }

    #[test]
    fn troubleshoot_values() {
        assert!(boot_offset("0").is_ok());
        assert!(boot_offset("-1").is_ok());
        assert!(boot_offset("-12").is_ok());
        for bad in ["", "1", "-0", "-01", "-123", "--1", "-1 ; rm", "all"] {
            assert!(boot_offset(bad).is_err(), "{bad}");
        }
        assert!(pid("4242").is_ok());
        for bad in ["0", "-1", "042", "abc", "99999999", "12 13"] {
            assert!(pid(bad).is_err(), "{bad}");
        }
        assert!(log_section("kernel@-1").is_ok());
        assert!(log_section("errors@0").is_ok());
        assert!(log_section("kdump").is_ok());
        for bad in ["kernel", "kdump@0", "kernel@1", "journal@0", "zypp-history@-1", "../etc/shadow"] {
            assert!(log_section(bad).is_err(), "{bad}");
        }
        assert!(program_path("/usr/bin/gnome-shell").is_ok());
        for bad in ["gnome-shell", "-qa", "/usr/bin/../../etc/shadow", "/usr/bin/a\nb"] {
            assert!(program_path(bad).is_err(), "{bad:?}");
        }
    }
}

#[cfg(test)]
mod boot_tests {
    use super::*;

    #[test]
    fn boot_options() {
        for ok in ["quiet", "nomodeset", "splash=silent", "mitigations=auto,nosmt", "crashkernel=72M,low", "console=ttyS0,115200", "video=1920x1080"]
        {
            assert!(boot_option(ok).is_ok(), "{ok}");
        }
        for bad in ["", "-x", "--config", "=x", "a b", "a\"b", "a'b", "a;b", "a$b", "root=/dev/sda1", "rootflags=subvol=@", "init=/bin/sh", "root"] {
            assert!(boot_option(bad).is_err(), "{bad}");
        }
        // Only the key itself is refused, not keys that start the same.
        assert!(boot_option("rootdelay=10").is_ok());
        assert!(boot_option("initcall_debug").is_ok());
    }

    #[test]
    fn boot_entries() {
        assert!(boot_entry("Advanced options for openSUSE Leap 16.1>openSUSE Leap 16.1, with Linux 6.12.0-160100.9-default").is_ok());
        assert!(boot_entry("1>0").is_ok());
        assert!(boot_entry("leap-16.1-6.12.0-160100.9-default-12.conf").is_ok());
        for bad in ["", " ", "--force", "a\nb", "a'b", "a\"b", "a`b`", "$x", "a\\b"] {
            assert!(boot_entry(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn kernel_versions() {
        assert!(kernel_version("6.12.0-160100.9-default").is_ok());
        assert!(kernel_version("6.17.7-1-default").is_ok());
        for bad in ["", "-1", "default", "6.12/../x", "6.12 x", "6..12", "6.12;rm"] {
            assert!(kernel_version(bad).is_err(), "{bad}");
        }
    }
}
