//! The desktop's light or dark preference, from the XDG desktop portal
//! (`org.freedesktop.appearance` `color-scheme`), which GNOME and KDE
//! Plasma both answer: 1 prefers dark, 2 prefers light, 0 has no
//! preference (both desktops' default look is light). The portal signals
//! changes, so the GUI can follow the desktop's switch while it runs.

use std::time::Duration;

use futures_util::StreamExt;
use zbus::{OwnedVariant, Variant};

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const SETTINGS: &str = "org.freedesktop.portal.Settings";
const NAMESPACE: &str = "org.freedesktop.appearance";
const KEY: &str = "color-scheme";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scheme {
    Dark,
    Light,
}

impl Scheme {
    /// From the portal's number: 1 dark; 2 light and 0 (no preference) light.
    pub fn from_portal(n: u32) -> Self {
        if n == 1 {
            Scheme::Dark
        } else {
            Scheme::Light
        }
    }
}

/// The number in a portal reply: `ReadOne` gives it as a variant, the older
/// `Read` as a variant in a variant.
fn number(v: &Variant) -> Option<u32> {
    match v {
        Variant::U32(n) => Some(*n),
        Variant::Variant(inner) => number(inner),
        _ => None,
    }
}

/// Watches the desktop's preference on a thread of its own: calls
/// `changed` with the scheme now (within a second, or not at all without a
/// portal), then on every change. Returns at once.
pub fn watch(changed: impl Fn(Scheme) + Send + 'static) {
    let _ = std::thread::Builder::new().name("desktop-theme".into()).spawn(move || {
        let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() else { return };
        rt.block_on(async move {
            let Ok(conn) = zbus::Connection::session().await else { return };
            // The signal first, so no change falls between reading and listening.
            let rule = zbus::MatchRule::builder().msg_type(zbus::message::Type::Signal).interface(SETTINGS).member("SettingChanged").build();
            let mut stream = match rule {
                Ok(rule) => zbus::MessageStream::for_match_rule(rule, &conn, None).await.ok(),
                Err(_) => None,
            };
            if let Ok(Some(n)) = tokio::time::timeout(Duration::from_secs(1), read(&conn)).await {
                changed(Scheme::from_portal(n));
            }
            let Some(stream) = stream.as_mut() else { return };
            while let Some(Ok(msg)) = stream.next().await {
                let Ok((ns, key, value)) = msg.body().deserialize::<(String, String, OwnedVariant)>() else { continue };
                if ns == NAMESPACE && key == KEY {
                    if let Some(n) = number(&value) {
                        changed(Scheme::from_portal(n));
                    }
                }
            }
        });
    });
}

/// The preference now: `ReadOne` (portal version 2), else `Read`.
async fn read(conn: &zbus::Connection) -> Option<u32> {
    for method in ["ReadOne", "Read"] {
        if let Ok(reply) = conn.call_method(Some(PORTAL), PATH, Some(SETTINGS), method, &(NAMESPACE, KEY)).await {
            if let Ok(v) = reply.body().deserialize::<OwnedVariant>() {
                if let Some(n) = number(&v) {
                    return Some(n);
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portal_numbers() {
        assert_eq!(Scheme::from_portal(1), Scheme::Dark);
        assert_eq!(Scheme::from_portal(2), Scheme::Light);
        // No preference: GNOME's and Plasma's default look is light.
        assert_eq!(Scheme::from_portal(0), Scheme::Light);
        assert_eq!(number(&Variant::U32(1)), Some(1));
        assert_eq!(number(&Variant::Variant(Box::new(Variant::U32(2)))), Some(2));
        assert_eq!(number(&Variant::Bool(true)), None);
    }
}
