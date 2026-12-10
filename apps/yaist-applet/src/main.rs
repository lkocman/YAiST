//! YAiST in the desktop panel: a StatusNotifierItem with the YAiST logo.
//! A click opens the conversation in a small window (`yaist-gui --compact`)
//! and a second click closes it again; the menu also opens the whole of
//! YAiST. Shown by KDE Plasma, Xfce's Status Tray and GNOME with the
//! AppIndicator extension.

use std::path::PathBuf;
use std::process::{Child, Command};
use std::time::Duration;

use ksni::menu::{MenuItem, StandardItem};
use ksni::TrayMethods;

/// The panel's icon: the logo in one colour, which the desktop draws in
/// the panel's text colour.
const PANEL_ICON: &str = "org.opensuse.yaist-symbolic";
const ICON_PNG: &[u8] = include_bytes!("../../../assets/icons/hicolor/64x64/apps/org.opensuse.yaist.png");

struct Applet {
    /// The compact conversation window, while it runs.
    chat: Option<Child>,
    /// Pixmap for hosts that can't find the icon in the theme (a build
    /// that isn't installed).
    pixmap: Vec<ksni::Icon>,
    /// Where the icon was last clicked, when the panel said: the menu's
    /// Ask YAiST opens there too, as the menu brings no position.
    last_click: Option<(i32, i32)>,
}

/// `yaist-gui` next to this binary (a build tree), else from `PATH`.
fn gui() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join("yaist-gui")))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from("yaist-gui"))
}

/// The token the panel gave with the click, so that the window opens in
/// front on Wayland. KDE sends it just after the click.
fn activation_token() -> Option<String> {
    ksni::current_xdg_activation_token().or_else(|| {
        std::thread::sleep(Duration::from_millis(1));
        ksni::current_xdg_activation_token()
    })
}

/// The panel icon's directory in a build tree (`target/debug/` →
/// `assets/icons/hicolor/scalable/apps`), before YAiST is installed. The
/// directory with the file itself, not the theme above it: GNOME's
/// AppIndicator extension searches only this path, without the theme's
/// index.theme, so it finds loose files but not a theme's subfolders.
fn icon_theme_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?.parent()?.parent()?.join("assets/icons/hicolor/scalable/apps");
    dir.join(format!("{PANEL_ICON}.svg")).is_file().then_some(dir)
}

fn launch(args: &[&str]) -> Option<Child> {
    let mut cmd = Command::new(gui());
    cmd.args(args);
    if let Some(token) = activation_token() {
        cmd.env("XDG_ACTIVATION_TOKEN", token);
    }
    spawn(cmd)
}

fn spawn(mut cmd: Command) -> Option<Child> {
    match cmd.spawn() {
        Ok(child) => Some(child),
        Err(e) => {
            eprintln!("yaist-applet: can't start {}: {e}", gui().display());
            None
        }
    }
}

/// The compact window by `at` (`X,Y` on the screen, or `top-right` of the
/// primary display). A Wayland window can't place itself, so on Wayland it
/// goes through XWayland when there is one; without, it opens wherever the
/// desktop puts windows.
fn launch_at(at: &str) -> Option<Child> {
    let mut cmd = Command::new(gui());
    cmd.args(["--compact", "--at", at]);
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        if std::env::var_os("DISPLAY").is_none() {
            return launch(&["--compact"]);
        }
        cmd.env_remove("WAYLAND_DISPLAY");
    } else if let Some(token) = activation_token() {
        cmd.env("XDG_ACTIVATION_TOKEN", token);
    }
    spawn(cmd)
}

/// The click's position, when the panel gives one: some send (0, 0).
fn click(x: i32, y: i32) -> Option<(i32, i32)> {
    if std::env::var_os("YAIST_APPLET_DEBUG").is_some() {
        eprintln!("yaist-applet: clicked at {x},{y}");
    }
    (x > 0 || y > 0).then_some((x, y))
}

impl Applet {
    fn running(&mut self) -> Option<&mut Child> {
        if self.chat.as_mut().is_some_and(|c| !matches!(c.try_wait(), Ok(None))) {
            self.chat = None;
        }
        self.chat.as_mut()
    }

    /// Opens the conversation window, or asks the open one to close: it
    /// stays when it's working on something (see `yaist-gui --compact`).
    /// `at` is where the panel says the icon was clicked: the window
    /// opens there, like the panel's own popups. Without (the menu, or
    /// GNOME, which sends a position only for a double or middle click):
    /// where the icon was last clicked, else the primary display's top
    /// right corner, where GNOME keeps the icons. Wayland doesn't tell
    /// where the pointer is.
    fn toggle(&mut self, at: Option<(i32, i32)>) {
        if at.is_some() {
            self.last_click = at;
        }
        match self.running() {
            Some(child) => {
                if let Ok(pid) = i32::try_from(child.id()) {
                    // SAFETY: kill(2) on our own child, which try_wait
                    // hasn't reaped, so the pid is still ours.
                    unsafe { libc::kill(pid, libc::SIGUSR1) };
                }
            }
            None => {
                self.chat = match self.last_click {
                    Some((x, y)) => launch_at(&format!("{x},{y}")),
                    None => launch_at("top-right"),
                }
            }
        }
    }
}

impl ksni::Tray for Applet {
    fn id(&self) -> String {
        "yaist".into()
    }

    fn title(&self) -> String {
        "YAiST".into()
    }

    fn icon_name(&self) -> String {
        PANEL_ICON.into()
    }

    fn icon_theme_path(&self) -> String {
        icon_theme_path().map(|p| p.display().to_string()).unwrap_or_default()
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        self.pixmap.clone()
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip { title: "YAiST".into(), description: "Ask about this computer".into(), ..Default::default() }
    }

    fn activate(&mut self, x: i32, y: i32) {
        self.toggle(click(x, y));
    }

    fn secondary_activate(&mut self, x: i32, y: i32) {
        self.toggle(click(x, y));
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        vec![
            StandardItem { label: "Ask YAiST".into(), activate: Box::new(|this: &mut Self| this.toggle(None)), ..Default::default() }.into(),
            MenuItem::Separator,
            StandardItem {
                label: "Remove from panel".into(),
                icon_name: "application-exit".into(),
                activate: Box::new(|this: &mut Self| {
                    if let Some(child) = this.running() {
                        if let Ok(pid) = i32::try_from(child.id()) {
                            // SAFETY: as in toggle.
                            unsafe { libc::kill(pid, libc::SIGUSR1) };
                        }
                    }
                    std::process::exit(0)
                }),
                ..Default::default()
            }
            .into(),
        ]
    }

    /// The panel went away (restarted, or its tray plugin removed): keep
    /// running, the icon comes back when it does.
    fn watcher_offline(&self, reason: ksni::OfflineReason) -> bool {
        eprintln!("yaist-applet: the panel's tray is gone ({reason:?}); waiting for it");
        true
    }
}

/// The logo as ARGB32 in network byte order, as the protocol wants it.
fn pixmap() -> Vec<ksni::Icon> {
    let Ok(img) = image::load_from_memory_with_format(ICON_PNG, image::ImageFormat::Png) else { return Vec::new() };
    let img = img.into_rgba8();
    let (width, height) = img.dimensions();
    let data = img.pixels().flat_map(|p| [p[3], p[0], p[1], p[2]]).collect();
    vec![ksni::Icon { width: width as i32, height: height as i32, data }]
}

const HELP: &str = "\
yaist-applet: YAiST in the desktop panel

Shows the YAiST logo in the panel's tray (KDE Plasma, Xfce's Status Tray,
GNOME with the AppIndicator extension). Click it to ask YAiST something in
a small window; click again to close it.

Options:
  --autostart  started at login: wait for the panel's tray instead of
               giving up when there is none (yet)
  -h, --help   this text";

/// One applet per user session: a lock on a file in the runtime directory,
/// held until the process ends.
fn first_instance() -> bool {
    let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR") else { return true };
    let Ok(file) = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(PathBuf::from(dir).join("yaist-applet.lock")) else {
        return true;
    };
    use std::os::fd::AsRawFd;
    // SAFETY: flock(2) on a descriptor we own; it stays open (leaked) for
    // the life of the process, which keeps the lock.
    let locked = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0;
    std::mem::forget(file);
    locked
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!("{HELP}");
        return;
    }
    if let Some(a) = args.iter().find(|a| *a != "--autostart") {
        eprintln!("yaist-applet: unknown option {a}\n\n{HELP}");
        std::process::exit(2);
    }
    if !first_instance() {
        eprintln!("yaist-applet: already in the panel");
        return;
    }
    let autostart = args.iter().any(|a| a == "--autostart");
    let applet = Applet { chat: None, pixmap: pixmap(), last_click: None };
    // At login the panel may come up after us: then wait for its tray
    // rather than give up.
    let handle = match applet.assume_sni_available(autostart).spawn().await {
        Ok(h) => h,
        Err(e) => {
            eprintln!("yaist-applet: {e}");
            if matches!(e, ksni::Error::Watcher(_) | ksni::Error::WontShow) {
                eprintln!(
                    "The desktop shows no tray icons. On GNOME, turn on the AppIndicator extension (Extensions app); \
                     on Xfce, add the Status Tray plugin to the panel."
                );
            }
            std::process::exit(1);
        }
    };
    // Collect the conversation window when it was closed on its own.
    while !handle.is_closed() {
        tokio::time::sleep(Duration::from_secs(5)).await;
        handle
            .update(|a| {
                a.running();
            })
            .await;
    }
}
