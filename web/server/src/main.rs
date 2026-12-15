//! PC Remote: control this Windows PC from your phone over Tailscale. One exe; the installer
//! (`web/installer/pc-remote.iss`) puts it in a folder the user picks. Its data lives next to it.
//!
//!   pc-remote.exe                 start: the server and the tray icon, and open the window.
//!                                 If it is already running, just the window.
//!   pc-remote.exe --background    the same without the window (start with Windows).
//!   pc-remote.exe --ui            the window only (started by the tray; closing it leaves the tray running).
//!   pc-remote.exe --quit          stop the running copy (the installer, before replacing the exe).
//!   pc-remote.exe --autostart on|off   start with Windows (the installer turns it on for a first install).
//!   pc-remote.exe --cleanup       the uninstaller: stop, unpublish serve routes, autostart off, settings.
//!   pc-remote.exe --update        check for a new release now and install it (the window's Update button).
//!
//! Test copy next to the installed one: `--data <folder> --port 7071 --no-serve` (its own config, no updates).
//! The window is a separate process so the resident part stays small (~3 MB) while the window is closed.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod assets;
mod install;
mod server;
mod sys;
mod tailscale;
mod tray;
mod ui;
mod update;
mod win;

use std::path::PathBuf;
use std::process::Command;

/// How this process was started; passed on to the window process it opens.
#[derive(Clone)]
pub struct Ctx {
    pub data: PathBuf,
    /// --data given: a test copy (no start with Windows, no update checks).
    pub test: bool,
    pub port: Option<u16>,
    pub serve: bool,
}

impl Ctx {
    pub fn names(&self) -> sys::Names {
        sys::Names::for_data(&self.data)
    }

    pub fn paths(&self) -> server::Paths {
        server::Paths::new(self.data.clone())
    }

    /// The arguments that make another process of ours use the same data and port.
    fn pass_on(&self) -> Vec<String> {
        let mut a = Vec::new();
        if self.test { a.extend(["--data".into(), self.data.display().to_string()]); }
        if let Some(p) = self.port { a.extend(["--port".into(), p.to_string()]); }
        if !self.serve { a.push("--no-serve".into()); }
        a
    }

    /// Opens the window (a process of its own; it brings an open one to the front instead).
    pub fn open_window(&self) {
        let Ok(exe) = std::env::current_exe() else { return };
        let _ = Command::new(exe).arg("--ui").args(self.pass_on()).spawn();
    }

    /// Starts the server and tray in the background (from the window, when it isn't running).
    pub fn start_background(&self) {
        let Ok(exe) = std::env::current_exe() else { return };
        let _ = Command::new(exe).arg("--background").args(self.pass_on()).spawn();
    }
}

fn main() {
    let argv: Vec<String> = std::env::args().collect();
    let flag = |f: &str| argv.iter().any(|a| a == f);
    let value = |f: &str| argv.iter().position(|a| a == f).and_then(|i| argv.get(i + 1)).cloned();

    let test = value("--data").map(PathBuf::from);
    let ctx = Ctx {
        data: test.clone().unwrap_or_else(install::exe_dir),
        test: test.is_some(),
        port: value("--port").and_then(|p| p.parse().ok()),
        serve: !flag("--no-serve"),
    };

    if flag("--ui") { ui::run(ctx); return; }
    if flag("--quit") { std::process::exit(if sys::ask_to_quit(&ctx.names(), 15) { 0 } else { 1 }); }
    if flag("--cleanup") { install::cleanup(&ctx); return; }
    if let Some(v) = value("--autostart") { std::process::exit(if install::set_autostart(v == "on") { 0 } else { 1 }); }
    if flag("--update") { update::run_update(); return; }

    // Already running: this launch (Start menu, double-click) just wants the window.
    let names = ctx.names();
    let Some(_server) = sys::claim(&names.server) else {
        if !flag("--background") { ctx.open_window(); }
        return;
    };

    let paths = ctx.paths();
    server::log_to(paths.logs.join("server.log"));
    if let Err(e) = paths.prepare() {
        sys::message(&format!("PC Remote can't set up its folder.\n\n{e}"), sys::Icon::Error);
        return;
    }
    let opts = server::Options { paths, port: ctx.port, serve: ctx.serve };
    std::thread::spawn(move || {
        if let Err(e) = server::run_server(opts) {
            server::log_line(&format!("fatal: {e}"));
            sys::message(&e, sys::Icon::Error);
            std::process::exit(1);
        }
    });
    update::background(&ctx);
    tray::run(&ctx, !flag("--background"));
}
