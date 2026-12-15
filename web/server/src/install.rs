//! Installation is the Inno Setup installer's job (`web/installer/pc-remote.iss`): it lets the user pick the
//! folder, makes the Start menu entry and the "Installed apps" entry, and has the uninstaller. The exe keeps its
//! data next to itself (config.json, scripts\, logs\), so the chosen folder must be writable without admin.
//! What's left here: start with Windows (an HKCU Run value the app owns), and the uninstaller's cleanup.

use std::path::PathBuf;

use crate::{Ctx, assets, server, sys};

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "PC Remote";
/// App settings that aren't in config.json (update checks).
pub const SETTINGS_KEY: &str = r"Software\PC Remote";
pub const REPO: &str = "https://github.com/Radu0120/pc-remote";

/// The folder of this exe: the install folder, and the data folder unless --data is given.
pub fn exe_dir() -> PathBuf {
    std::env::current_exe().ok().and_then(|e| e.parent().map(PathBuf::from)).unwrap_or_else(|| PathBuf::from("."))
}

/// The installer's uninstaller next to the exe; absent for a plain copy of the exe (a dev build, a test copy).
pub fn uninstaller() -> Option<PathBuf> {
    let u = exe_dir().join("unins000.exe");
    u.exists().then_some(u)
}

pub fn is_installed() -> bool {
    uninstaller().is_some()
}

pub fn autostart() -> bool {
    sys::reg_get(RUN_KEY, RUN_VALUE).is_some()
}

/// Start with Windows: in the tray, without opening the window.
pub fn set_autostart(on: bool) -> bool {
    if on {
        let Ok(exe) = std::env::current_exe() else { return false };
        sys::reg_set(RUN_KEY, RUN_VALUE, &format!("\"{}\" --background", exe.display()))
    } else {
        sys::reg_delete_value(RUN_KEY, RUN_VALUE);
        !autostart()
    }
}

/// `--cleanup`, run by the uninstaller before it deletes the files: stops PC Remote, turns off the tailscale
/// serve routes it published, removes start-with-Windows, its settings and the built-in scripts the user didn't
/// change. config.json and the user's own scripts stay (the uninstaller deletes logs\).
pub fn cleanup(ctx: &Ctx) {
    sys::ask_to_quit(&ctx.names(), 15);
    let paths = ctx.paths();
    server::unpublish(&paths);
    // Only our own Run value: another copy elsewhere keeps its start-with-Windows.
    let me = std::env::current_exe().map(|e| e.display().to_string().to_lowercase()).unwrap_or_default();
    if sys::reg_get(RUN_KEY, RUN_VALUE).is_some_and(|v| v.to_lowercase().contains(&me)) { set_autostart(false); }
    sys::reg_delete_tree(SETTINGS_KEY);
    for (name, body) in assets::SCRIPTS {
        let f = paths.scripts.join(name);
        if std::fs::read(&f).ok().as_deref() == Some(*body) { let _ = std::fs::remove_file(f); }
    }
    let _ = std::fs::remove_dir(&paths.scripts); // only if empty
}
