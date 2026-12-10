//! Where the compact window opens when yaist-applet passes `--at`: by the
//! clicked point, like the panel's own popups. The window runs through
//! XWayland for this (a Wayland window can't place itself), so the
//! monitors come from RandR: winit's monitor size can be another
//! display's, which put the window on the wrong one.

use egui::{pos2, Pos2, Vec2};

/// What `--at` asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Anchor {
    /// The point on the screen where the panel icon was clicked.
    Point(Pos2),
    /// The primary display's top right corner, where GNOME keeps the
    /// panel's icons: for the logo's menu, which brings no position.
    TopRight,
}

/// `--at X,Y` or `--at top-right`.
pub fn parse(args: &[String]) -> Option<Anchor> {
    let i = args.iter().position(|a| a == "--at")?;
    let value = args.get(i + 1)?;
    if value == "top-right" {
        return Some(Anchor::TopRight);
    }
    let (x, y) = value.split_once(',')?;
    let (x, y) = (x.trim().parse::<f32>().ok()?, y.trim().parse::<f32>().ok()?);
    (x.is_finite() && y.is_finite()).then(|| Anchor::Point(pos2(x, y)))
}

/// A display, in the screen's coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Monitor {
    pub min: Pos2,
    pub size: Vec2,
    pub primary: bool,
}

impl Monitor {
    fn contains(&self, p: Pos2) -> bool {
        p.x >= self.min.x && p.y >= self.min.y && p.x < self.min.x + self.size.x && p.y < self.min.y + self.size.y
    }
}

/// The window's top left corner: centred under the point on the display
/// it's on, kept on that display, and above the point when it's in the
/// display's lower half (a panel at the bottom). The window manager keeps
/// it out of the panel itself. None: let the window manager choose.
pub fn place(anchor: Anchor, size: Vec2, monitors: &[Monitor]) -> Option<Pos2> {
    let primary = monitors.iter().find(|m| m.primary).or(monitors.first());
    match anchor {
        Anchor::TopRight => primary.map(|m| pos2(m.min.x + (m.size.x - size.x).max(0.0), m.min.y)),
        Anchor::Point(p) => {
            let Some(m) = monitors.iter().find(|m| m.contains(p)).or(primary) else {
                return Some(pos2(p.x - size.x / 2.0, p.y));
            };
            let right = m.min.x + (m.size.x - size.x).max(0.0);
            let x = (p.x - size.x / 2.0).clamp(m.min.x, right);
            let y = if p.y > m.min.y + m.size.y / 2.0 { (p.y - size.y).max(m.min.y) } else { p.y };
            Some(pos2(x, y))
        }
    }
}

/// The displays, from the X server (XWayland on Wayland); none without one.
pub fn monitors() -> Vec<Monitor> {
    use x11rb::connection::Connection;
    use x11rb::protocol::randr::ConnectionExt;
    let Ok((conn, screen)) = x11rb::connect(None) else { return Vec::new() };
    let Some(root) = conn.setup().roots.get(screen).map(|s| s.root) else { return Vec::new() };
    let Ok(reply) = conn.randr_get_monitors(root, true).map_err(drop).and_then(|c| c.reply().map_err(drop)) else {
        return Vec::new();
    };
    reply
        .monitors
        .iter()
        .map(|m| Monitor { min: pos2(f32::from(m.x), f32::from(m.y)), size: Vec2::new(f32::from(m.width), f32::from(m.height)), primary: m.primary })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: Vec2 = Vec2::new(440.0, 680.0);

    /// A laptop (primary, with the top bar) and a wider display right of it.
    fn two() -> Vec<Monitor> {
        vec![
            Monitor { min: pos2(0.0, 0.0), size: Vec2::new(1280.0, 800.0), primary: true },
            Monitor { min: pos2(1280.0, 0.0), size: Vec2::new(2560.0, 1080.0), primary: false },
        ]
    }

    #[test]
    fn parses_points_and_top_right() {
        let args = |s: &[&str]| s.iter().map(|a| (*a).to_owned()).collect::<Vec<_>>();
        assert_eq!(parse(&args(&["--compact", "--at", "928,32"])), Some(Anchor::Point(pos2(928.0, 32.0))));
        assert_eq!(parse(&args(&["--at", "top-right"])), Some(Anchor::TopRight));
        assert_eq!(parse(&args(&["--at", "left"])), None);
        assert_eq!(parse(&args(&["--compact"])), None);
    }

    #[test]
    fn top_right_is_on_the_primary_display() {
        assert_eq!(place(Anchor::TopRight, SIZE, &two()), Some(pos2(840.0, 0.0)));
        assert_eq!(place(Anchor::TopRight, SIZE, &[]), None);
    }

    #[test]
    fn under_the_click_and_kept_on_its_display() {
        assert_eq!(place(Anchor::Point(pos2(928.0, 32.0)), SIZE, &two()), Some(pos2(708.0, 32.0)));
        // Near the right edge: kept on the display.
        assert_eq!(place(Anchor::Point(pos2(1200.0, 32.0)), SIZE, &two()), Some(pos2(840.0, 32.0)));
        // A panel on the second display: stays there, not clamped to the first.
        assert_eq!(place(Anchor::Point(pos2(3800.0, 20.0)), SIZE, &two()), Some(pos2(3400.0, 20.0)));
        assert_eq!(place(Anchor::Point(pos2(1300.0, 20.0)), SIZE, &two()), Some(pos2(1280.0, 20.0)));
    }

    #[test]
    fn above_the_click_for_a_panel_at_the_bottom() {
        assert_eq!(place(Anchor::Point(pos2(640.0, 790.0)), SIZE, &two()), Some(pos2(420.0, 110.0)));
    }

    #[test]
    fn without_monitors_centred_under_the_point() {
        assert_eq!(place(Anchor::Point(pos2(928.0, 32.0)), SIZE, &[]), Some(pos2(708.0, 32.0)));
    }
}
