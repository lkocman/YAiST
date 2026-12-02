//! SELinux operations of more than one step:
//!
//!   selinux-set-mode enforcing|permissive
//!       setenforce (when SELinux is running), then SELINUX= in
//!       /etc/selinux/config; when SELinux is off, also requests a full
//!       relabel at the next boot (/etc/selinux/.autorelabel).
//!   selinux-allow-port <type> <port> tcp|udp
//!       semanage port -a, or -m when the port already has a type.
//!   selinux-label-path <path> <type>
//!       semanage fcontext -a (or -m) for the path and everything under it,
//!       then restorecon -R on it.

use std::io::Write;
use std::path::Path;

use yaist_core::validate;

use super::{exec, R};

const CONFIG: &str = "/etc/selinux/config";
const SEMANAGE: &str = "/usr/sbin/semanage";

/// The mode now and for good. `next_boot`: SELinux is being set up and the
/// kernel options that start it were just changed, so it isn't running and
/// the running kernel can't tell yet: only the config and a relabel.
pub fn set_mode(mode: &str, next_boot: bool) -> R {
    let enforce = match mode {
        "enforcing" => "1",
        "permissive" => "0",
        _ => return Err(format!("unknown mode {mode}")),
    };
    let running = !next_boot && Path::new("/sys/fs/selinux/enforce").exists();
    if running {
        exec("/usr/sbin/setenforce", &[enforce])?;
    } else if !next_boot {
        let lsm = std::fs::read_to_string("/sys/kernel/security/lsm").unwrap_or_default();
        if !lsm.split(',').any(|m| m.trim() == "selinux") {
            return Err("the kernel does not start SELinux (see the kernel command line); nothing changed".into());
        }
    }
    write_config(mode)?;
    if !running {
        // openSUSE's selinux-autorelabel reads this flag, in /etc so that it
        // also works with a read-only root.
        println!("==> requesting a full relabel at the next boot");
        std::fs::write("/etc/selinux/.autorelabel", "").map_err(|e| format!("writing /etc/selinux/.autorelabel: {e}"))?;
    }
    Ok(())
}

/// Rewrites the file in place rather than replacing it: the inode keeps its
/// owner, mode and SELinux label (selinux_config_t), which a new file renamed
/// over it would not without a restorecon. The file is a few hundred bytes,
/// written with one call.
fn write_config(mode: &str) -> R {
    let meta = std::fs::symlink_metadata(CONFIG).map_err(|e| format!("{CONFIG}: {e}"))?;
    if !meta.file_type().is_file() {
        return Err(format!("{CONFIG} is not a regular file; not touching it"));
    }
    let old = std::fs::read_to_string(CONFIG).map_err(|e| format!("reading {CONFIG}: {e}"))?;
    let new = with_mode(&old, mode);
    if new == old {
        return Ok(());
    }
    println!("==> setting SELINUX={mode} in {CONFIG}");
    let mut f = std::fs::OpenOptions::new().write(true).truncate(true).open(CONFIG).map_err(|e| format!("opening {CONFIG}: {e}"))?;
    f.write_all(new.as_bytes()).and_then(|_| f.sync_all()).map_err(|e| format!("writing {CONFIG}: {e}"))
}

/// The config text with its `SELINUX=` line set to `mode` (added when
/// missing); every other line, comments and SELINUXTYPE= stay as they are.
fn with_mode(config: &str, mode: &str) -> String {
    let mut found = false;
    let mut out: Vec<String> = config
        .lines()
        .map(|l| {
            if l.trim_start().strip_prefix("SELINUX").is_some_and(|rest| rest.trim_start().starts_with('=')) {
                found = true;
                format!("SELINUX={mode}")
            } else {
                l.to_owned()
            }
        })
        .collect();
    if !found {
        out.push(format!("SELINUX={mode}"));
    }
    out.join("\n") + "\n"
}

fn need_semanage() -> R {
    if Path::new(SEMANAGE).exists() {
        Ok(())
    } else {
        Err("semanage is not installed; install policycoreutils-python-utils".into())
    }
}

pub fn allow_port(kind: &str, port: &str, proto: &str) -> R {
    validate::selinux_type(kind)?;
    validate::single_port(port)?;
    validate::tcp_udp(proto)?;
    need_semanage()?;
    if exec(SEMANAGE, &["port", "-a", "-t", kind, "-p", proto, port]).is_err() {
        println!("==> the port already has a type; changing it");
        exec(SEMANAGE, &["port", "-m", "-t", kind, "-p", proto, port])?;
    }
    Ok(())
}

pub fn label_path(path: &str, kind: &str) -> R {
    validate::selinux_path(path)?;
    validate::selinux_type(kind)?;
    need_semanage()?;
    if !Path::new(path).exists() {
        return Err(format!("{path} does not exist"));
    }
    let spec = validate::selinux_fcontext_spec(path);
    if exec(SEMANAGE, &["fcontext", "-a", "-t", kind, &spec]).is_err() {
        println!("==> a rule for {spec} exists; changing it");
        exec(SEMANAGE, &["fcontext", "-m", "-t", kind, &spec])?;
    }
    exec("/usr/sbin/restorecon", &["-R", "-v", "--", path])
}

#[cfg(test)]
mod tests {
    use super::with_mode;

    #[test]
    fn sets_only_the_selinux_line() {
        let config = "# This file controls the state of SELinux\nSELINUX=permissive\n# SELINUX=disabled\nSELINUXTYPE=targeted\n";
        assert_eq!(
            with_mode(config, "enforcing"),
            "# This file controls the state of SELinux\nSELINUX=enforcing\n# SELINUX=disabled\nSELINUXTYPE=targeted\n"
        );
        assert_eq!(with_mode("SELINUX = disabled\nSELINUXTYPE=targeted", "permissive"), "SELINUX=permissive\nSELINUXTYPE=targeted\n");
        assert_eq!(with_mode("SELINUXTYPE=targeted\n", "enforcing"), "SELINUXTYPE=targeted\nSELINUX=enforcing\n");
    }
}
