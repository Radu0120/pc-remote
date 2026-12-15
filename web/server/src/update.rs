//! Update checks against the GitHub releases of the repo. A newer release's installer
//! (`pc-remote-setup-<version>.exe`) is downloaded, checked against the release's SHA256SUMS.txt and run
//! silently; it stops the running copy (`--quit`), installs into the same folder and starts it again.
//! Downloads use Windows' own curl.exe (Windows 10 1803+), so there's no HTTP/TLS library in the exe.
//! The check finds nothing while the repo is private (the API answers 404 without a token).

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use sha2::{Digest, Sha256};

use crate::{Ctx, install, sys};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const API: &str = "https://api.github.com/repos/Radu0120/pc-remote/releases/latest";

#[derive(Clone, Debug)]
pub struct Release {
    pub version: String,
    setup: (String, String),
    sums: Option<String>,
}

fn curl(args: &[&str]) -> Result<Vec<u8>, String> {
    let exe = std::env::var_os("SystemRoot").map(|r| PathBuf::from(r).join(r"System32\curl.exe"))
        .filter(|p| p.exists()).unwrap_or_else(|| PathBuf::from("curl.exe"));
    let out = Command::new(exe)
        .args(["-sSfL", "--max-time", "300", "-A", concat!("pc-remote/", env!("CARGO_PKG_VERSION"))])
        .args(args).creation_flags(CREATE_NO_WINDOW).output()
        .map_err(|e| format!("curl: {e}"))?;
    if out.status.success() { Ok(out.stdout) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_string()) }
}

fn parts(v: &str) -> Vec<u64> {
    v.trim_start_matches('v').split(['.', '-']).map_while(|p| p.parse().ok()).collect()
}

/// Is version `a` newer than `b`?
pub fn newer(a: &str, b: &str) -> bool {
    parts(a) > parts(b)
}

/// The latest release, if it is newer than this exe. Err when GitHub can't be asked.
pub fn check() -> Result<Option<Release>, String> {
    let api = std::env::var("PCR_UPDATE_API").unwrap_or_else(|_| API.to_string());
    let body = curl(&["-H", "Accept: application/vnd.github+json", &api]).map_err(|e| {
        if e.contains("404") { "No published release found.".to_string() } else { e }
    })?;
    let v: serde_json::Value = serde_json::from_slice(&body).map_err(|e| e.to_string())?;
    let version = v["tag_name"].as_str().unwrap_or("").trim_start_matches('v').to_string();
    if version.is_empty() || !newer(&version, env!("CARGO_PKG_VERSION")) { return Ok(None); }
    let assets: Vec<(String, String)> = v["assets"].as_array().into_iter().flatten()
        .filter_map(|a| Some((a["name"].as_str()?.to_string(), a["browser_download_url"].as_str()?.to_string())))
        .collect();
    let setup = assets.iter().find(|(n, _)| n.starts_with("pc-remote-setup") && n.ends_with(".exe")).cloned()
        .ok_or("The new release has no installer.")?;
    let sums = assets.iter().find(|(n, _)| n == "SHA256SUMS.txt").map(|(_, u)| u.clone());
    Ok(Some(Release { version, setup, sums }))
}

fn sha256(file: &Path) -> Result<String, String> {
    let bytes = std::fs::read(file).map_err(|e| e.to_string())?;
    Ok(Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect())
}

/// Downloads the installer, checks it, and starts it silently. The installer then stops this app.
pub fn install(rel: &Release) -> Result<(), String> {
    let dir = std::env::temp_dir().join("pc-remote-update");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let (name, url) = &rel.setup;
    if name.contains(['/', '\\']) || name.contains("..") { return Err("Bad installer name.".into()); }
    let file = dir.join(name);
    let file_s = file.display().to_string();
    curl(&["-o", &file_s, url]).map_err(|e| format!("Download failed: {e}"))?;

    let sums_url = rel.sums.as_ref().ok_or("The release has no SHA256SUMS.txt, so the download can't be checked.")?;
    let sums = String::from_utf8(curl(&[sums_url])?).map_err(|e| e.to_string())?;
    let want = sums.lines().find_map(|l| {
        let mut it = l.split_whitespace();
        let (h, n) = (it.next()?, it.next()?);
        (n.trim_start_matches('*') == name).then(|| h.to_ascii_lowercase())
    }).ok_or("SHA256SUMS.txt doesn't list the installer.")?;
    if sha256(&file)? != want {
        let _ = std::fs::remove_file(&file);
        return Err("The download is damaged (its checksum doesn't match). Try again later.".into());
    }
    // /DIR keeps the current folder even if the installer's own memory of it is gone.
    Command::new(&file)
        .args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/SP-"])
        .arg(format!("/DIR={}", install::exe_dir().display()))
        .spawn().map_err(|e| format!("Can't start the installer: {e}"))?;
    Ok(())
}

pub fn auto_check() -> bool {
    sys::reg_get(install::SETTINGS_KEY, "CheckUpdates").as_deref() != Some("0")
}

pub fn set_auto_check(on: bool) {
    sys::reg_set(install::SETTINGS_KEY, "CheckUpdates", if on { "1" } else { "0" });
}

fn ask_and_install(rel: &Release) {
    let q = format!(
        "PC Remote {} is available (you have {}).\n\nUpdate now? PC Remote restarts; your phone loses it for a few seconds.\n\n\
         No skips this version. You can update later from the PC Remote window: Settings → Updates.",
        rel.version, env!("CARGO_PKG_VERSION"));
    if sys::ask(&q) {
        if let Err(e) = install(rel) { sys::message(&format!("PC Remote couldn't update.\n\n{e}"), sys::Icon::Error); }
    } else {
        sys::reg_set(install::SETTINGS_KEY, "SkipVersion", &rel.version);
    }
}

/// The tray process: a check a minute after start, then daily. Asks once per new version.
pub fn background(ctx: &Ctx) {
    if ctx.test || !install::is_installed() { return; }
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(60));
        loop {
            if auto_check()
                && let Ok(Some(rel)) = check()
                && sys::reg_get(install::SETTINGS_KEY, "SkipVersion").as_deref() != Some(rel.version.as_str())
            {
                ask_and_install(&rel);
            }
            std::thread::sleep(Duration::from_secs(24 * 3600));
        }
    });
}

/// `--update` (the window's Update button): check now, then install without asking again.
pub fn run_update() {
    match check() {
        Ok(Some(rel)) => {
            if let Err(e) = install(&rel) { sys::message(&format!("PC Remote couldn't update.\n\n{e}"), sys::Icon::Error); }
        }
        Ok(None) => sys::message(&format!("PC Remote {} is the latest version.", env!("CARGO_PKG_VERSION")), sys::Icon::Info),
        Err(e) => sys::message(&format!("Couldn't check for updates.\n\n{e}"), sys::Icon::Error),
    }
}
