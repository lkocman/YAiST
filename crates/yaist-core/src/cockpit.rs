//! Cockpit's list of users who may not log in (/etc/cockpit/disallowed-users,
//! one name per line, `#` comments), shared by the Cockpit module, which
//! reads it, and yaist-helper, which changes it.

/// Whether root may log in: not when a line says `root`. A missing file
/// lets everyone in (the PAM rule has onerr=succeed).
pub fn root_may_log_in(list: &str) -> bool {
    !list.lines().any(|l| l.trim() == "root")
}

/// The list with root allowed (its line taken out) or not (a line added);
/// everything else stays as it was.
pub fn with_root_login(list: &str, allow: bool) -> String {
    if allow {
        let kept: Vec<&str> = list.lines().filter(|l| l.trim() != "root").collect();
        let mut out = kept.join("\n");
        if !out.is_empty() {
            out.push('\n');
        }
        out
    } else if root_may_log_in(list) {
        let mut out = list.to_owned();
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str("root\n");
        out
    } else {
        list.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHIPPED: &str = "# List of users which are not allowed to login to Cockpit\nroot\n";

    #[test]
    fn root_login_toggles_only_the_root_line() {
        assert!(!root_may_log_in(SHIPPED));
        assert!(root_may_log_in(""));
        let allowed = with_root_login(SHIPPED, true);
        assert_eq!(allowed, "# List of users which are not allowed to login to Cockpit\n");
        assert!(root_may_log_in(&allowed));
        assert_eq!(with_root_login(&allowed, false), SHIPPED);
        assert_eq!(with_root_login(SHIPPED, false), SHIPPED);
        assert_eq!(with_root_login("", false), "root\n");
        assert_eq!(with_root_login("guest", false), "guest\nroot\n");
        assert_eq!(with_root_login("root\nguest\n", true), "guest\n");
        // A user called rootless is someone else.
        assert!(root_may_log_in("rootless\n"));
    }
}
