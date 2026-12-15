//! Files built into the exe, so PC Remote ships as one file: the page, the built-in scripts, the config
//! template, the window's fonts and icon. A debug build reads the page from web/public on disk instead, so
//! editing index.html needs no rebuild.

use std::borrow::Cow;

pub const EXAMPLE_CONFIG: &str = include_str!("../../config.example.json");

/// Written to <data>\scripts on every start (see Paths::prepare). The user's own scripts sit next to them.
pub const SCRIPTS: &[(&str, &[u8])] = &[
    ("lock-pc.ps1", include_bytes!("../../../scripts/lock-pc.ps1")),
    ("quit-app.ps1", include_bytes!("../../../scripts/quit-app.ps1")),
    ("quit-discord.ps1", include_bytes!("../../../scripts/quit-discord.ps1")),
    ("quit-steam.ps1", include_bytes!("../../../scripts/quit-steam.ps1")),
    ("shutdown-pc.ps1", include_bytes!("../../../scripts/shutdown-pc.ps1")),
];

const PUBLIC: &[(&str, &[u8])] = &[
    ("index.html", include_bytes!("../../public/index.html")),
    ("icon.svg", include_bytes!("../../public/icon.svg")),
    ("manifest.webmanifest", include_bytes!("../../public/manifest.webmanifest")),
    ("fonts/lora.ttf", include_bytes!("../../public/fonts/lora.ttf")),
    ("fonts/nunito_sans.ttf", include_bytes!("../../public/fonts/nunito_sans.ttf")),
    ("fonts/OFL-Lora.txt", include_bytes!("../../public/fonts/OFL-Lora.txt")),
    ("fonts/OFL-NunitoSans.txt", include_bytes!("../../public/fonts/OFL-NunitoSans.txt")),
];

pub const LORA: &[u8] = include_bytes!("../../public/fonts/lora.ttf");
pub const NUNITO_SANS: &[u8] = include_bytes!("../../public/fonts/nunito_sans.ttf");
/// 64×64 RGBA, the window icon (assets/icon.ico is the exe and tray icon).
pub const ICON_RGBA: &[u8] = include_bytes!("../assets/icon-64.rgba");

/// A file of the page by its path under public/ ("index.html", "fonts/lora.ttf").
pub fn public(rel: &str) -> Option<Cow<'static, [u8]>> {
    let embedded = PUBLIC.iter().find(|(n, _)| *n == rel)?;
    if cfg!(debug_assertions) {
        let disk = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../public").join(rel);
        if let Ok(b) = std::fs::read(disk) { return Some(Cow::Owned(b)); }
    }
    Some(Cow::Borrowed(embedded.1))
}
