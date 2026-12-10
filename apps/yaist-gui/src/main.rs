//! YAiST desktop client: modules on the left, the module's panel in the
//! middle, the conversation on the right. With `--compact`, only the
//! conversation, in a small window (opened from yaist-applet).

mod app;
mod art;
mod icons;
mod theme;
mod widgets;

/// The window's size: `YAIST_WINDOW_SIZE=WIDTHxHEIGHT` (for screenshots of
/// a whole page), else 1360×860.
fn window_size() -> [f32; 2] {
    std::env::var("YAIST_WINDOW_SIZE")
        .ok()
        .and_then(|s| {
            let (w, h) = s.split_once('x')?;
            Some([w.trim().parse::<f32>().ok()?.max(980.0), h.trim().parse::<f32>().ok()?.max(600.0)])
        })
        .unwrap_or([1360.0, 860.0])
}

/// Set by SIGUSR1: yaist-applet's icon was clicked again (see
/// App::close_requested).
static CLOSE_REQUESTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

extern "C" fn on_sigusr1(_: libc::c_int) {
    CLOSE_REQUESTED.store(true, std::sync::atomic::Ordering::Relaxed);
}

const HELP: &str = "\
yaist-gui: the YAiST desktop application

Options:
  --compact    only the conversation, in a small window
  --at X,Y     with --compact: open by this point on the screen, as a
               panel's popup (yaist-applet passes where its icon was
               clicked)
  -h, --help   this text";

/// `--at X,Y`: the point on the screen the compact window opens by.
fn anchor(args: &[String]) -> Option<egui::Pos2> {
    let i = args.iter().position(|a| a == "--at")?;
    let (x, y) = args.get(i + 1)?.split_once(',')?;
    let (x, y) = (x.trim().parse::<f32>().ok()?, y.trim().parse::<f32>().ok()?);
    (x.is_finite() && y.is_finite()).then(|| egui::pos2(x, y))
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!("{HELP}");
        return Ok(());
    }
    let compact = args.iter().any(|a| a == "--compact");
    if compact {
        // SAFETY: the handler only stores to an atomic, which is
        // async-signal-safe.
        unsafe { libc::signal(libc::SIGUSR1, on_sigusr1 as *const () as libc::sighandler_t) };
    }
    let (title, size, min) = if compact { ("Ask YAiST", [440.0, 680.0], [360.0, 440.0]) } else { ("YAiST", window_size(), [980.0, 600.0]) };
    let anchor = anchor(&args).filter(|_| compact);
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(title)
        .with_app_id("org.opensuse.yaist")
        .with_inner_size(size)
        .with_min_inner_size(min)
        // The header is the title bar, as in the ArtCraft launcher.
        .with_decorations(false)
        .with_icon(
            eframe::icon_data::from_png_bytes(include_bytes!("../../../assets/icons/hicolor/256x256/apps/org.opensuse.yaist.png"))
                .unwrap_or_default(),
        );
    if let Some(at) = anchor {
        // A popup of the panel: centred under the point (above it, for a
        // panel at the bottom: see App::place_by_anchor), on top, and not
        // in the task bar. The window manager keeps it out of the panel.
        viewport = viewport
            .with_position(egui::pos2(at.x - size[0] / 2.0, at.y))
            .with_taskbar(false)
            .with_window_level(egui::WindowLevel::AlwaysOnTop)
            .with_window_type(egui::X11WindowType::Utility);
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native(
        "YAiST",
        options,
        Box::new(|cc| {
            theme::install_fonts(&cc.egui_ctx);
            // SVG from files: the system's distribution logos.
            egui_extras::install_image_loaders(&cc.egui_ctx);
            theme::apply(&cc.egui_ctx);
            // Ctrl+Plus/Minus/0 go to the session's text size (see App::text_size).
            cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
            let ctx = cc.egui_ctx.clone();
            let session = yaist_ui::Session::start_zoomable(move || ctx.request_repaint());
            if compact {
                // The signal can't wake egui itself; look for it a few
                // times a second.
                let ctx = cc.egui_ctx.clone();
                std::thread::spawn(move || loop {
                    std::thread::sleep(std::time::Duration::from_millis(150));
                    if CLOSE_REQUESTED.load(std::sync::atomic::Ordering::Relaxed) {
                        ctx.request_repaint();
                    }
                });
            }
            let mut app = app::App::new(session, compact.then_some(&CLOSE_REQUESTED));
            app.anchor = anchor;
            Ok(Box::new(app))
        }),
    )
}
