//! What Tailscale says about this PC and the tailnet (`tailscale status --json`), for the server (the
//! tailnet name) and the PC window (status, devices).

use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use serde_json::Value;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Debug, Default)]
#[allow(dead_code)]
pub struct Peer {
    pub name: String,
    pub dns: String,
    pub os: String,
    /// The IPv4 tailnet address (what allowControl lists).
    pub ip: String,
    pub online: bool,
    /// RFC 3339, empty when unknown.
    pub last_seen: String,
}

#[derive(Clone, Debug, Default)]
#[allow(dead_code)]
pub struct Status {
    /// "Running", "Stopped", "NeedsLogin", "Starting", …
    pub state: String,
    /// This PC's MagicDNS name, without the trailing dot.
    pub dns: String,
    pub ip: String,
    pub tailnet: String,
    pub magic_dns: bool,
    /// HTTPS certificates are on for the tailnet (needed for the phone's https:// link).
    pub certs: bool,
    pub peers: Vec<Peer>,
}

/// The CLI: on PATH normally, else where the installer puts it.
pub fn exe() -> PathBuf {
    let default = PathBuf::from(r"C:\Program Files\Tailscale\tailscale.exe");
    let on_path = std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join("tailscale.exe").is_file()));
    if on_path || !default.is_file() { PathBuf::from("tailscale") } else { default }
}

fn ipv4(v: &Value) -> String {
    v["TailscaleIPs"].as_array().into_iter().flatten().filter_map(|i| i.as_str()).find(|i| i.contains('.')).unwrap_or("").to_string()
}

fn dns(v: &Value) -> String {
    v["DNSName"].as_str().unwrap_or("").trim_end_matches('.').to_string()
}

/// Err("not installed") when there is no Tailscale, else the CLI's error.
pub fn status() -> Result<Status, String> {
    let out = Command::new(exe()).args(["status", "--json"]).stdin(Stdio::null()).creation_flags(CREATE_NO_WINDOW).output();
    let out = match out {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err("not installed".into()),
        Err(e) => return Err(e.to_string()),
        Ok(o) => o,
    };
    // `status --json` prints JSON even when logged out (exit code 0 or 1), so parse first.
    let v: Value = serde_json::from_slice(&out.stdout).map_err(|_| {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        if err.is_empty() { "Tailscale didn't answer".to_string() } else { err }
    })?;
    let me = &v["Self"];
    let mut peers: Vec<Peer> = v["Peer"].as_object().into_iter().flat_map(|m| m.values()).map(|p| Peer {
        name: p["HostName"].as_str().unwrap_or("").trim().to_string(),
        dns: dns(p),
        os: p["OS"].as_str().unwrap_or("").to_string(),
        ip: ipv4(p),
        online: p["Online"].as_bool().unwrap_or(false),
        last_seen: p["LastSeen"].as_str().filter(|s| !s.starts_with("0001")).unwrap_or("").to_string(),
    }).filter(|p| !p.ip.is_empty()).collect();
    // Phones first (the usual remote), then by name.
    peers.sort_by_key(|p| (!matches!(p.os.as_str(), "android" | "iOS"), p.name.to_lowercase()));
    Ok(Status {
        state: v["BackendState"].as_str().unwrap_or("").to_string(),
        dns: dns(me),
        ip: ipv4(me),
        tailnet: v["CurrentTailnet"]["Name"].as_str().unwrap_or("").to_string(),
        magic_dns: v["CurrentTailnet"]["MagicDNSEnabled"].as_bool().unwrap_or(false),
        certs: v["CertDomains"].as_array().is_some_and(|a| !a.is_empty()),
        peers,
    })
}
