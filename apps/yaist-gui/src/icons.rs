//! Icons for cards: Lucide's line icons (assets/lucide, ISC; a few MIT,
//! from Feather), compiled in and drawn white on a coloured tile, and the
//! marks of the services the "Get involved" page links to, drawn as they
//! are on a light one. The marks belong to their owners, so like the
//! welcome artwork they are data files read at run time
//! (/usr/share/yaist/brand, or assets/brand next to a development build),
//! never compiled in; without them a Lucide icon stands in.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use egui::{Color32, Image, Vec2};

macro_rules! lucide {
    ($($name:literal),* $(,)?) => {
        &[$(($name, include_str!(concat!("../../../assets/lucide/", $name, ".svg")))),*]
    };
}

const LUCIDE: &[(&str, &str)] = lucide![
    "award",
    "badge-check",
    "beer",
    "book-open",
    "box",
    "bug",
    "calendar",
    "circle-check",
    "download",
    "file-text",
    "git-compare",
    "hash",
    "layers",
    "library",
    "mail",
    "message-circle",
    "messages-square",
    "newspaper",
    "package",
    "search",
    "send",
    "sparkles",
    "user-plus",
    "users",
    "megaphone",
    "video",
    "rss",
    "at-sign",
];

/// Each mark's file, and the Lucide icon that stands in without it.
const BRAND: &[(&str, &str, &str)] = &[
    ("kudos", "kudos.svg", "award"),
    ("matrix", "matrix.svg", "message-circle"),
    ("member", "member.png", "badge-check"),
    ("obs", "obs.png", "package"),
];

/// A mark's file: installed, or in the repository next to a development
/// build (target/<profile>/yaist-gui).
fn brand_file(file: &str) -> Option<std::path::PathBuf> {
    let dev = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.parent()?.parent()?.join("assets/brand").join(file)));
    [Some(std::path::Path::new("/usr/share/yaist/brand").join(file)), dev].into_iter().flatten().find(|p| p.is_file())
}

/// Lucide icons recoloured white, so `tint` gives them any colour.
fn lucide(name: &str) -> Option<Arc<[u8]>> {
    static WHITE: OnceLock<HashMap<&'static str, Arc<[u8]>>> = OnceLock::new();
    let all = WHITE.get_or_init(|| LUCIDE.iter().map(|(n, svg)| (*n, Arc::from(svg.replace("currentColor", "#ffffff").into_bytes()))).collect());
    all.get(name).cloned()
}

/// Whether `name` is a service's own mark that is there to show (drawn
/// on a light tile); a missing one is a Lucide icon on a coloured tile.
pub fn is_brand(name: &str) -> bool {
    name.strip_prefix("brand:").and_then(|b| BRAND.iter().find(|(n, _, _)| *n == b)).is_some_and(|(_, file, _)| brand_file(file).is_some())
}

/// The image for an icon name (`brand:<name>` or a Lucide name), fitted
/// into `size`; Lucide ones tinted `tint`.
pub fn image(name: &str, size: Vec2, tint: Color32) -> Option<Image<'static>> {
    if let Some(brand) = name.strip_prefix("brand:") {
        let (_, file, stand_in) = BRAND.iter().find(|(n, _, _)| *n == brand)?;
        return match brand_file(file) {
            Some(path) => Some(Image::new(format!("file://{}", path.display())).fit_to_exact_size(size).maintain_aspect_ratio(true)),
            None => image(stand_in, size, tint),
        };
    }
    let bytes = lucide(name)?;
    Some(Image::from_bytes(format!("bytes://lucide/{name}.svg"), bytes).fit_to_exact_size(size).tint(tint))
}
