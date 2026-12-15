//! The HTTP server: one page (PC or phone) to start, stop and open the PC's localhost web apps, quit desktop
//! apps, lock, restart or shut down the PC. See web/CLAUDE.md for the design and the security model.
//!
//! Listens on 127.0.0.1 only. The phone reaches it through `tailscale serve` (HTTPS on the tailnet name),
//! which this server publishes for itself and for apps with remote: "serve" once Tailscale is up, and again
//! whenever the tailnet name or the serve apps change (`watch_tailscale`).

use crate::{assets, tailscale, win};

use std::collections::{HashMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::body::{Body, Bytes};
use axum::http::{HeaderMap, Method, StatusCode, Uri, header};
use axum::response::Response;
use serde::Deserialize;
use serde_json::{Value, json};

// CreateProcess flags.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const DETACHED_PROCESS: u32 = 0x0000_0008;
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
const SW_HIDE: u16 = 0;

// ---------- config (fields documented in web/CLAUDE.md and on the types below) ----------

#[derive(Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
struct StartSpec {
    cmd: String,
    #[serde(default)]
    args: Vec<String>,
    cwd: Option<String>,
    #[serde(default)]
    env: HashMap<String, String>,
    hide: Option<bool>,
}

#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
struct AppDef {
    id: String,
    name: String,
    description: Option<String>,
    group: Option<String>,
    /// Where the app listens on this PC; "running" = something listens here.
    port: u16,
    /// Path appended to the URL when opening, default "/".
    open_path: Option<String>,
    /// The phone link goes to this port instead of `port` (e.g. a login-protected UI on another port).
    remote_port: Option<u16>,
    /// Path for that phone link, default open_path.
    remote_path: Option<String>,
    /// The app's own scheme ("https" for an app with a self-signed cert).
    scheme: Option<String>,
    /// Expected image name; Stop only kills listeners with this name.
    process: Option<String>,
    /// Absent = link only, no Start button.
    start: Option<StartSpec>,
    /// Default true when start is set; false for always-on apps.
    stop: Option<bool>,
    /// Graceful stop command; the port kill follows if still up.
    stop_cmd: Option<StartSpec>,
    /// "direct" | "serve" | absent (PC only). See web/CLAUDE.md before changing.
    remote: Option<String>,
    /// Login key appended to the open link, ONLY for allowControl devices. "~" = the user profile.
    key_file: Option<String>,
    key_param: Option<String>,
    start_timeout_sec: Option<u64>,
}

impl AppDef {
    fn stoppable(&self) -> bool {
        if self.start.is_some() { self.stop != Some(false) } else { self.stop == Some(true) }
    }
}

/// A button that runs one of ../scripts/*.ps1 with fixed arguments. Nothing from the request reaches the command.
#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
struct ActionDef {
    id: String,
    name: String,
    kind: String,
    icon: Option<String>,
    script: String,
    #[serde(default)]
    args: Vec<String>,
    confirm: Option<String>,
    process: Option<String>,
    effect: Option<String>,
    delay_seconds: Option<u64>,
    hint: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Config {
    /// Display name for the PC (page, app, QR). Empty = the Windows computer name.
    #[serde(default)]
    name: String,
    #[serde(default = "default_port")]
    port: u16,
    /// Overrides the PC's MagicDNS name, which is otherwise read from Tailscale. Used for links, the Host
    /// check and the connect QR.
    #[serde(default)]
    tailnet_host: String,
    #[serde(default = "default_offset")]
    serve_port_offset: u16,
    #[serde(default)]
    allow_control: Vec<String>,
    #[serde(default)]
    apps: Vec<AppDef>,
    #[serde(default)]
    actions: Vec<ActionDef>,
}
fn default_port() -> u16 { 7070 }

fn pc_name(cfg: &Config) -> String {
    let n = cfg.name.trim();
    if n.is_empty() { win::hostname() } else { n.to_string() }
}
fn default_offset() -> u16 { 10000 }

// ---------- logging ----------

static LOG: OnceLock<Mutex<File>> = OnceLock::new();

/// Sends log lines to `file` from now on (the exe has no console). Panics are logged there too.
pub fn log_to(file: PathBuf) {
    if let Some(dir) = file.parent() { let _ = fs::create_dir_all(dir); }
    if fs::metadata(&file).is_ok_and(|m| m.len() > 5 * 1024 * 1024) { let _ = fs::remove_file(&file); }
    if let Ok(f) = OpenOptions::new().append(true).create(true).open(&file) { let _ = LOG.set(Mutex::new(f)); }
    std::panic::set_hook(Box::new(move |info| {
        let _ = OpenOptions::new().append(true).create(true).open(&file).and_then(|mut f| writeln!(f, "{} panic: {info}", iso_now()));
    }));
}

pub fn log_line(s: &str) {
    match LOG.get() {
        Some(f) => {
            let _ = writeln!(f.lock().unwrap(), "{s}");
        }
        None => eprintln!("{s}"),
    }
}

macro_rules! log { ($($t:tt)*) => { $crate::server::log_line(&format!($($t)*)) } }
#[allow(unused_imports)]
pub(crate) use log;

// ---------- state ----------

struct Launch {
    pid: u32,
    started_at: Instant,
    exit_code: Option<i32>,
    exited: bool,
}

#[derive(Clone, serde::Serialize)]
struct Pending {
    kind: String,
    at: u64,
    by: String,
}

/// The data folder (%LOCALAPPDATA%\PC Remote when installed) and what lives in it.
pub struct Paths {
    pub data: PathBuf,
    pub logs: PathBuf,
    /// Optional extra files for the page (e.g. pc-remote.apk), served before the built-in ones.
    pub public: PathBuf,
    pub scripts: PathBuf,
    pub config: PathBuf,
}

impl Paths {
    pub fn new(data: PathBuf) -> Paths {
        Paths {
            logs: data.join("logs"),
            public: data.join("public"),
            scripts: data.join("scripts"),
            config: data.join("config.json"),
            data,
        }
    }

    /// First run and every start: the folders, the built-in scripts (always the shipped version, so an
    /// update brings fixes), and config.json from the template when there is none yet.
    pub fn prepare(&self) -> Result<(), String> {
        fs::create_dir_all(&self.logs).map_err(|e| format!("{}: {e}", self.logs.display()))?;
        fs::create_dir_all(&self.scripts).map_err(|e| format!("{}: {e}", self.scripts.display()))?;
        for (name, body) in assets::SCRIPTS {
            let file = self.scripts.join(name);
            if fs::read(&file).ok().as_deref() != Some(*body) {
                fs::write(&file, body).map_err(|e| format!("{}: {e}", file.display()))?;
            }
        }
        if !self.config.is_file() {
            fs::write(&self.config, assets::EXAMPLE_CONFIG).map_err(|e| format!("{}: {e}", self.config.display()))?;
        }
        Ok(())
    }
}

pub struct Options {
    pub paths: Paths,
    /// Overrides config.port (to test next to a running server).
    pub port: Option<u16>,
    /// Publish through `tailscale serve` (off for a test instance).
    pub serve: bool,
}

struct App {
    /// config.json, re-read when its modified time changes (see App::cfg). `port` is only read at startup.
    cfg: Mutex<(Arc<Config>, Option<SystemTime>)>,
    cfg_path: PathBuf,
    paths: Paths,
    port: u16,
    /// This PC's MagicDNS name as Tailscale reports it ("" until Tailscale is up).
    detected_host: Mutex<String>,
    /// How publishing went: (ok, message), for the PC window.
    serve_status: Mutex<(bool, String)>,
    /// Tailnet IP -> when it last asked for something (ms), for "in use now" in the PC window.
    clients: Mutex<HashMap<String, u64>>,
    launches: Mutex<HashMap<String, Arc<Mutex<Launch>>>>,
    pending: Mutex<Option<Pending>>,
    running: Mutex<HashSet<String>>,
    last_cpu: Mutex<(u64, u64)>,
    /// The previous per-process CPU sample (taken at, pid -> CPU time), for the Processes view's CPU %.
    proc_sample: Mutex<Option<(Instant, HashMap<u32, u64>)>>,
    session: Option<u32>,
}

fn read_config(path: &Path) -> Result<Config, String> {
    fs::read_to_string(path).map_err(|e| e.to_string()).and_then(|s| serde_json::from_str(&s).map_err(|e| e.to_string()))
}

fn mtime(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).and_then(|m| m.modified()).ok()
}

impl App {
    /// The current config. A changed config.json is picked up on the next request, so a new button or app
    /// shows up without restarting the server. A broken edit is logged and the last good config kept.
    fn cfg(&self) -> Arc<Config> {
        let mut c = self.cfg.lock().unwrap();
        let now = mtime(&self.cfg_path);
        if now != c.1 {
            c.1 = now;
            match read_config(&self.cfg_path) {
                Ok(new) => { c.0 = Arc::new(new); log!("{} config.json reloaded", iso_now()); }
                Err(e) => log!("{} config.json not reloaded, keeping the old one: {e}", iso_now()),
            }
        }
        c.0.clone()
    }

    /// The PC's tailnet name: config.tailnetHost when set, else what Tailscale reports.
    fn tailnet_host(&self, cfg: &Config) -> String {
        if !cfg.tailnet_host.is_empty() { cfg.tailnet_host.clone() } else { self.detected_host.lock().unwrap().clone() }
    }
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn iso_now() -> String {
    // UTC, millisecond precision, like Node's toISOString().
    let ms = now_ms();
    let (secs, millis) = (ms / 1000, ms % 1000);
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    // Civil-from-days (Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{millis:03}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

// ---------- what is running ----------

fn system(app: &App) -> Value {
    // CPU % since the previous call (the page polls every few seconds, so that is the sampling window).
    let (idle, all) = win::cpu_times();
    let mut last = app.last_cpu.lock().unwrap();
    let (d_idle, d_all) = (idle.saturating_sub(last.0), all.saturating_sub(last.1));
    *last = (idle, all);
    let cpu = if d_all > 0 { Some(((d_all - d_idle.min(d_all)) as f64 / d_all as f64 * 100.0).round() as u64) } else { None };
    let (used, total) = win::memory();
    json!({ "host": pc_name(&app.cfg()), "cpu": cpu, "memUsed": used, "memTotal": total, "uptimeSec": win::uptime_sec() })
}

// ---------- start / stop apps ----------

fn log_path(app: &App, id: &str) -> PathBuf {
    app.paths.logs.join(format!("{id}.log"))
}

fn quote(s: &str) -> String {
    if s.chars().any(|c| c.is_whitespace() || "\"&|<>^".contains(c)) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() }
}

fn dirname(p: &str) -> PathBuf {
    match Path::new(p).parent() {
        Some(d) if !d.as_os_str().is_empty() => d.to_path_buf(),
        _ => PathBuf::from("."),
    }
}

fn start_app(app: &App, def: &AppDef) {
    let spec = def.start.as_ref().unwrap();
    let file = log_path(app, &def.id);
    let big = fs::metadata(&file).map(|m| m.len() > 5 * 1024 * 1024).unwrap_or(false);
    let mut opts = OpenOptions::new();
    if big { opts.write(true).create(true).truncate(true) } else { opts.append(true).create(true) };
    let launch_failed = |msg: String| {
        let _ = OpenOptions::new().append(true).create(true).open(&file).and_then(|mut f| writeln!(f, "pc-remote: could not start: {msg}"));
        let l = Launch { pid: 0, started_at: Instant::now(), exit_code: None, exited: true };
        app.launches.lock().unwrap().insert(def.id.clone(), Arc::new(Mutex::new(l)));
    };
    let mut out = match opts.open(&file) {
        Ok(f) => f,
        Err(e) => return launch_failed(e.to_string()),
    };
    let line = std::iter::once(spec.cmd.as_str()).chain(spec.args.iter().map(String::as_str)).collect::<Vec<_>>().join(" ");
    let _ = writeln!(out, "\n=== {} start: {line}", iso_now());

    // .bat/.cmd go through cmd.exe ourselves (Rust, like Node, refuses unsafe batch-file arguments).
    let is_batch = { let l = spec.cmd.to_lowercase(); l.ends_with(".bat") || l.ends_with(".cmd") };
    let mut cmd = if is_batch {
        let mut c = Command::new(std::env::var("ComSpec").unwrap_or_else(|_| "cmd.exe".into()));
        let inner = std::iter::once(&spec.cmd).chain(spec.args.iter()).map(|s| quote(s)).collect::<Vec<_>>().join(" ");
        c.raw_arg(format!("/d /s /c \"{inner}\""));
        c
    } else {
        let mut c = Command::new(&spec.cmd);
        c.args(&spec.args);
        c
    };
    let err = match out.try_clone() { Ok(e) => e, Err(e) => return launch_failed(e.to_string()) };
    cmd.current_dir(spec.cwd.as_ref().map(PathBuf::from).unwrap_or_else(|| dirname(&spec.cmd)))
        .envs(&spec.env)
        .stdin(Stdio::null())
        .stdout(Stdio::from(out))
        .stderr(Stdio::from(err))
        // Detached: survives a server restart, and gets no console of its own.
        .creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    if spec.hide != Some(false) {
        // Hides GUI windows too (Node's windowsHide). Tray apps with a window need "hide": false.
        cmd.show_window(SW_HIDE);
    }
    match cmd.spawn() {
        Err(e) => launch_failed(e.to_string()),
        Ok(mut child) => {
            let launch = Arc::new(Mutex::new(Launch { pid: child.id(), started_at: Instant::now(), exit_code: None, exited: false }));
            app.launches.lock().unwrap().insert(def.id.clone(), launch.clone());
            std::thread::spawn(move || {
                let code = child.wait().ok().and_then(|s| s.code());
                let mut l = launch.lock().unwrap();
                l.exited = true;
                l.exit_code = code;
            });
        }
    }
}

/// Runs a helper (taskkill, tailscale, powershell) with no window; Err carries the output to report.
async fn run(cmd: &str, args: &[String], cwd: Option<&Path>, timeout: Option<Duration>) -> Result<String, String> {
    let mut c = tokio::process::Command::new(cmd);
    c.args(args).stdin(Stdio::null()).creation_flags(CREATE_NO_WINDOW).kill_on_drop(true);
    if let Some(d) = cwd { c.current_dir(d); }
    let fut = c.output();
    let out = match timeout {
        Some(t) => match tokio::time::timeout(t, fut).await {
            Ok(r) => r,
            Err(_) => return Err(format!("{cmd} timed out after {} s", t.as_secs())),
        },
        None => fut.await,
    };
    let out = out.map_err(|e| format!("{cmd}: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if out.status.success() {
        Ok(stdout)
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if !stdout.is_empty() { stdout } else if !stderr.is_empty() { stderr } else { format!("{cmd} failed ({})", out.status) })
    }
}

/// Listeners on the app's port that Stop may kill: not System, not us, and only the expected image.
fn targets(def: &AppDef) -> Vec<u32> {
    let me = std::process::id();
    win::scan().by_port.get(&def.port).map(|ls| {
        ls.iter()
            .filter(|l| l.pid > 4 && l.pid != me)
            .filter(|l| def.process.as_ref().is_none_or(|p| l.image.eq_ignore_ascii_case(p)))
            .map(|l| l.pid)
            .collect()
    }).unwrap_or_default()
}

async fn stop_app(app: &App, def: &AppDef) -> Vec<String> {
    let mut pids: Vec<u32> = targets(def);
    if let Some(sc) = &def.stop_cmd {
        let cwd = sc.cwd.as_ref().map(PathBuf::from).unwrap_or_else(|| dirname(&sc.cmd));
        let _ = run(&sc.cmd, &sc.args, Some(&cwd), Some(Duration::from_secs(15))).await;
    }
    if let Some(l) = app.launches.lock().unwrap().get(&def.id) {
        let l = l.lock().unwrap();
        if !l.exited && l.pid != 0 && !pids.contains(&l.pid) { pids.push(l.pid); }
    }
    // Polite first (lets windowed apps close cleanly), then force. /T takes child processes (e.g. sd-server) along.
    for pid in &pids {
        let _ = run("taskkill", &["/PID".into(), pid.to_string(), "/T".into()], None, None).await;
    }
    for _ in 0..6 {
        tokio::time::sleep(Duration::from_millis(500)).await;
        let still = win::scan().by_port.get(&def.port).is_some_and(|ls| ls.iter().any(|l| pids.contains(&l.pid)));
        if !still { break; }
    }
    let mut killed = Vec::new();
    for pid in &pids {
        let _ = run("taskkill", &["/PID".into(), pid.to_string(), "/T".into(), "/F".into()], None, None).await;
        killed.push(pid.to_string());
    }
    app.launches.lock().unwrap().remove(&def.id);
    killed
}

fn app_status(app: &App, snap: &win::Snapshot, def: &AppDef) -> (&'static str, Vec<String>) {
    let ls: Vec<&win::Listener> = snap.by_port.get(&def.port).map(|v| v.iter().filter(|l| l.pid > 4).collect()).unwrap_or_default();
    let mut launches = app.launches.lock().unwrap();
    let launch = launches.get(&def.id).map(|l| {
        let l = l.lock().unwrap();
        (l.exited, l.exit_code, l.started_at)
    });
    let timeout = Duration::from_secs(def.start_timeout_sec.unwrap_or(120));
    let state = if !ls.is_empty() {
        "running"
    } else if let Some((exited, code, at)) = launch {
        // A clean exit (code 0) still counts as starting: wrappers like `start "" app.exe` hand off and quit.
        if (!exited || code == Some(0)) && at.elapsed() < timeout { "starting" } else { "failed" }
    } else {
        "stopped"
    };
    if state == "running" && launch.is_some() { launches.remove(&def.id); }
    (state, ls.iter().map(|l| format!("{} ({})", l.image, l.pid)).collect())
}

fn tail_log(app: &App, id: &str, bytes: u64) -> String {
    let Ok(mut f) = File::open(log_path(app, id)) else { return String::new() };
    let size = f.metadata().map(|m| m.len()).unwrap_or(0);
    let n = bytes.min(size);
    let mut buf = Vec::with_capacity(n as usize);
    if f.seek(SeekFrom::Start(size - n)).is_err() || f.take(n).read_to_end(&mut buf).is_err() { return String::new(); }
    String::from_utf8_lossy(&buf).into_owned()
}

// ---------- actions (scripts) ----------

async fn run_action(app: &App, a: &ActionDef, by: &str) -> (bool, String) {
    let mut args = a.args.clone();
    if let Some(d) = a.delay_seconds { args.extend(["-DelaySeconds".into(), d.to_string()]); }
    let file = app.paths.scripts.join(&a.script);
    let inside = file.parent() == Some(app.paths.scripts.as_path()) && !a.script.contains(['/', '\\']);
    if !inside || !file.is_file() { return (false, format!("no script {}", a.script)); }
    app.running.lock().unwrap().insert(a.id.clone());
    let mut full = vec!["-NoProfile".into(), "-ExecutionPolicy".into(), "Bypass".into(), "-File".into(), file.to_string_lossy().into_owned()];
    full.extend(args);
    let r = run("powershell.exe", &full, None, Some(Duration::from_secs(90))).await;
    app.running.lock().unwrap().remove(&a.id);
    let effect = a.effect.as_deref();
    let mut pending = app.pending.lock().unwrap();
    match r {
        Ok(out) => {
            if let Some(kind @ ("shutdown" | "restart")) = effect {
                *pending = Some(Pending { kind: kind.into(), at: now_ms() + a.delay_seconds.unwrap_or(30) * 1000, by: by.into() });
            }
            if effect == Some("cancel") { *pending = None; }
            (true, out)
        }
        Err(out) => {
            if effect == Some("cancel") { *pending = None; } // "nothing to cancel" also means nothing is pending
            (false, out)
        }
    }
}

// ---------- processes (the phone's Processes view) ----------

/// Never offered for quitting: Windows itself, the desktop shell, and what PC Remote runs on (its own exe,
/// the conhost hosting it, the powershell running its scripts, Tailscale). Compared lower-case.
const PROTECTED: &[&str] = &[
    "system", "registry", "memory compression", "secure system", "smss.exe", "csrss.exe", "wininit.exe",
    "winlogon.exe", "services.exe", "lsass.exe", "lsaiso.exe", "svchost.exe", "dwm.exe", "fontdrvhost.exe",
    "sihost.exe", "ctfmon.exe", "explorer.exe", "taskhostw.exe", "conhost.exe", "pc-remote.exe",
    "powershell.exe", "tailscale-ipn.exe", "tailscaled.exe",
];

/// Why a process group can't be quit from the phone, or None if it can.
fn protected_reason(app: &App, image: &str, procs: &[&win::Proc]) -> Option<&'static str> {
    let lower = image.to_lowercase();
    if PROTECTED.contains(&lower.as_str()) {
        return Some(if matches!(lower.as_str(), "conhost.exe" | "pc-remote.exe" | "powershell.exe" | "tailscale-ipn.exe" | "tailscaled.exe")
            { "PC Remote needs it" } else { "Part of Windows" });
    }
    match procs.first().and_then(|p| p.session) {
        _ if app.session.is_none() => Some("Session unknown"),
        Some(s) if Some(s) == app.session => None,
        Some(0) => Some("A Windows service"),
        _ => Some("Another user's session"),
    }
}

/// Processes grouped by image name (as Task Manager's app view does), sorted by memory. CPU % is measured
/// since the previous call; the first call (or one after a long gap) samples twice, 500 ms apart.
async fn processes(app: &App) -> Value {
    let mut prev = app.proc_sample.lock().unwrap().take();
    if prev.as_ref().is_none_or(|(t, _)| t.elapsed() > Duration::from_secs(15)) {
        let first = win::process_usage();
        prev = Some((Instant::now(), first.iter().filter_map(|p| p.cpu.map(|c| (p.pid, c))).collect()));
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    let (t0, before) = prev.unwrap_or_else(|| (Instant::now(), HashMap::new()));
    let procs = win::process_usage();
    let now = Instant::now();
    let ncpu = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1) as f64;
    let window = now.duration_since(t0).as_nanos() as f64 / 100.0 * ncpu; // in 100 ns units, all CPUs

    // One group per name and session, so another user's copy of an app is listed (and protected) apart.
    let mut groups: HashMap<(String, Option<u32>), Vec<&win::Proc>> = HashMap::new();
    for p in &procs { groups.entry((p.image.to_lowercase(), p.session)).or_default().push(p); }
    let mut list: Vec<(u64, Value)> = groups.values().map(|g| {
        let mem: u64 = g.iter().filter_map(|p| p.mem).sum();
        let used: u64 = g.iter().filter_map(|p| Some(p.cpu?.saturating_sub(*before.get(&p.pid)?))).sum();
        let cpu = (window > 0.0).then(|| (used as f64 / window * 1000.0).round() / 10.0);
        let image = &g[0].image;
        let why = protected_reason(app, image, g);
        let readable = g.iter().any(|p| p.mem.is_some());
        (mem, json!({ "name": image, "count": g.len(), "mem": readable.then_some(mem), "cpu": cpu, "canQuit": why.is_none(), "why": why }))
    }).collect();
    list.sort_by(|a, b| b.0.cmp(&a.0));
    *app.proc_sample.lock().unwrap() = Some((now, procs.iter().filter_map(|p| p.cpu.map(|c| (p.pid, c))).collect()));
    let (used, total) = win::memory();
    json!({ "processes": list.into_iter().map(|(_, v)| v).collect::<Vec<_>>(), "memUsed": used, "memTotal": total })
}

/// Quits this user's processes with this image name through scripts/quit-app.ps1 -Id (close windows,
/// force after 8 s). By id, not name, so the same app in another user's session is left alone.
async fn quit_process(app: &App, name: &str) -> (u16, String) {
    // Plain names only: Get-Process -Name treats * ? [ ] as wildcards.
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || " ._-()+".contains(c)) {
        return (400, "bad process name".into());
    }
    let procs = win::process_usage();
    let group: Vec<&win::Proc> = procs.iter().filter(|p| p.image.eq_ignore_ascii_case(name) && p.session == app.session).collect();
    if group.is_empty() { return (404, format!("{name} is not running")); }
    if let Some(why) = protected_reason(app, name, &group) { return (403, format!("{name} can't be quit from here: {why}")); }
    let ids = group.iter().map(|p| p.pid.to_string()).collect::<Vec<_>>().join(",");
    let script = app.paths.scripts.join("quit-app.ps1");
    let args = ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", &script.to_string_lossy(), "-Id", &ids, "-GraceSeconds", "8"]
        .map(String::from).to_vec();
    match run("powershell.exe", &args, None, Some(Duration::from_secs(60))).await {
        Ok(out) => (200, out),
        Err(out) => (500, if out.is_empty() { "failed".into() } else { out }),
    }
}

// ---------- tailscale serve ----------

/// The HTTPS routes to publish: itself on 443, serve-apps on port + offset. An app that speaks https itself
/// (self-signed) is proxied as https+insecure: the phone sees Tailscale's real certificate, and the hop to
/// 127.0.0.1 stays on this PC.
fn wanted_routes(app: &App, cfg: &Config) -> Vec<(u32, String)> {
    let mut routes: Vec<(u32, String)> = vec![(443, format!("http://127.0.0.1:{}", app.port))];
    for a in cfg.apps.iter().filter(|a| a.remote.as_deref() == Some("serve")) {
        let port = a.remote_port.unwrap_or(a.port);
        let scheme = if a.scheme.as_deref() == Some("https") { "https+insecure" } else { "http" };
        routes.push((port as u32 + cfg.serve_port_offset as u32, format!("{scheme}://127.0.0.1:{port}")));
    }
    routes
}

/// The file listing the HTTPS ports this server published (so only those are ever turned off).
pub fn serve_routes_file(paths: &Paths) -> PathBuf {
    paths.data.join("serve-routes.json")
}

/// Turns off every route this server published (uninstall).
pub fn unpublish(paths: &Paths) {
    let state = serve_routes_file(paths);
    let old: Vec<u32> = fs::read_to_string(&state).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    for port in old {
        let _ = Command::new(tailscale::exe()).args(["serve", &format!("--https={port}"), "off"])
            .creation_flags(CREATE_NO_WINDOW).stdin(Stdio::null()).output();
    }
    let _ = fs::remove_file(state);
}

async fn sync_serve(app: &App, routes: &[(u32, String)]) -> Result<(), String> {
    // Other routes on this PC (someone's own `tailscale serve` setup) are left alone: only the HTTPS ports
    // this server published last time, kept in serve-routes.json, are turned off when they're no longer
    // wanted. Never `tailscale serve reset`.
    let ts = tailscale::exe().to_string_lossy().into_owned();
    let state = serve_routes_file(&app.paths);
    let old: Vec<u32> = fs::read_to_string(&state).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    for port in old.iter().filter(|p| !routes.iter().any(|(h, _)| h == *p)) {
        let args = ["serve".into(), format!("--https={port}"), "off".into()];
        if let Err(e) = run(&ts, &args, None, Some(Duration::from_secs(30))).await {
            log!("serve {port} off failed: {e}");
        }
    }
    let mut failed = None;
    for (https, local) in routes {
        let args = ["serve".into(), "--bg".into(), format!("--https={https}"), local.clone()];
        if let Err(e) = run(&ts, &args, None, Some(Duration::from_secs(30))).await {
            log!("serve {https} -> {local} failed: {e}");
            failed.get_or_insert(e);
        }
    }
    let ports: Vec<u32> = routes.iter().map(|(h, _)| *h).collect();
    if let Err(e) = fs::write(&state, serde_json::to_string(&ports).unwrap_or_default()) { log!("can't write {}: {e}", state.display()); }
    match failed {
        None => Ok(()),
        Some(e) => Err(e),
    }
}

/// Follows Tailscale: learns this PC's tailnet name (Tailscale often starts after us at logon) and
/// (re)publishes the routes when the name or the serve apps change, or after a failure. Every 20 s.
async fn watch_tailscale(app: Arc<App>, serve: bool) {
    let mut published: Option<(String, Vec<(u32, String)>)> = None;
    loop {
        let status = tokio::task::spawn_blocking(tailscale::status).await.unwrap_or_else(|e| Err(e.to_string()));
        match status {
            Ok(s) if s.state == "Running" && !s.dns.is_empty() => {
                let changed = { let mut h = app.detected_host.lock().unwrap(); let c = *h != s.dns; *h = s.dns.clone(); c };
                if changed { log!("{} tailscale: this PC is {}", iso_now(), s.dns); }
                let cfg = app.cfg();
                let host = app.tailnet_host(&cfg);
                let routes = wanted_routes(&app, &cfg);
                if !serve {
                    *app.serve_status.lock().unwrap() = (false, "Publishing is off (--no-serve)".into());
                } else if published.as_ref() != Some(&(host.clone(), routes.clone())) {
                    match sync_serve(&app, &routes).await {
                        Ok(()) => {
                            log!("{} tailscale serve: {} routes published on {host}", iso_now(), routes.len());
                            *app.serve_status.lock().unwrap() = (true, format!("https://{host}/"));
                            published = Some((host, routes));
                        }
                        Err(e) => *app.serve_status.lock().unwrap() = (false, e),
                    }
                }
            }
            Ok(s) => *app.serve_status.lock().unwrap() = (false, format!("Tailscale is not connected ({})", s.state)),
            Err(e) => *app.serve_status.lock().unwrap() = (false, e),
        }
        tokio::time::sleep(Duration::from_secs(20)).await;
    }
}

// ---------- HTTP ----------

fn mime(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript",
        "css" => "text/css",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "ttf" => "font/ttf",
        "webmanifest" => "application/manifest+json",
        "apk" => "application/vnd.android.package-archive",
        _ => "application/octet-stream",
    }
}

fn json_res(code: u16, body: Value) -> Response {
    Response::builder()
        .status(code)
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::CACHE_CONTROL, "no-store")
        .body(Body::from(body.to_string()))
        .unwrap()
}

/// Who is asking? Direct loopback = this PC. Through tailscale serve, the real tailnet IP is the LAST
/// X-Forwarded-For entry (serve appends it; anything before it is client-supplied and untrusted).
fn client(headers: &HeaderMap) -> (bool, String) {
    let values: Vec<&str> = headers.get_all("x-forwarded-for").iter().filter_map(|v| v.to_str().ok()).collect();
    if headers.get_all("x-forwarded-for").iter().next().is_none() { return (true, "127.0.0.1".into()); }
    let joined = values.join(", ");
    (false, joined.rsplit(',').next().unwrap_or("").trim().to_string())
}

fn keyed(def: &AppDef, url: Option<String>, can_control: bool) -> Option<String> {
    let (Some(u), Some(kf), true) = (url.as_ref(), def.key_file.as_ref(), can_control) else { return url };
    let path = match kf.strip_prefix("~") {
        Some(rest) if rest.starts_with(['/', '\\']) => format!("{}{rest}", std::env::var("USERPROFILE").unwrap_or_default()),
        _ => kf.clone(),
    };
    // No key file: plain link, the app asks for its key itself.
    let Ok(key) = fs::read_to_string(path) else { return url };
    let key = key.trim();
    if key.is_empty() { return url; }
    let Ok(mut parsed) = url::Url::parse(u) else { return url };
    let param = def.key_param.clone().unwrap_or_else(|| "k".into());
    let kept: Vec<(String, String)> = parsed.query_pairs().filter(|(k, _)| *k != param).map(|(k, v)| (k.into_owned(), v.into_owned())).collect();
    parsed.query_pairs_mut().clear().extend_pairs(kept).append_pair(&param, key);
    Some(parsed.to_string())
}

fn state(app: &App, can_control: bool, ip: &str) -> Value {
    let snap = win::scan();
    let cfg = app.cfg();
    let host = &app.tailnet_host(&cfg);
    let apps: Vec<Value> = cfg.apps.iter().map(|a| {
        let p = a.open_path.clone().unwrap_or_else(|| "/".into());
        let rp = a.remote_path.clone().unwrap_or_else(|| p.clone());
        let rport = a.remote_port.unwrap_or(a.port);
        let scheme = a.scheme.clone().unwrap_or_else(|| "http".into());
        let remote = match a.remote.as_deref() {
            Some("serve") => Some(format!("https://{host}:{}{rp}", rport as u32 + cfg.serve_port_offset as u32)),
            Some("direct") => Some(format!("{scheme}://{host}:{rport}{rp}")),
            _ => None,
        };
        // A self-signed https app that is also on serve: use the trusted serve URL on the PC too (no warning).
        let local = if scheme == "https" && a.remote.as_deref() == Some("serve") { remote.clone().unwrap() } else { format!("{scheme}://127.0.0.1:{}{p}", a.port) };
        let (st, processes) = app_status(app, &snap, a);
        json!({
            "id": a.id, "name": a.name, "description": a.description.clone().unwrap_or_default(),
            "group": a.group.clone().unwrap_or_else(|| "Apps".into()), "port": a.port,
            "remoteUrl": keyed(a, remote, can_control),
            "localUrl": keyed(a, Some(local), can_control),
            "canStart": a.start.is_some(), "canStop": a.stoppable(),
            "state": st, "processes": processes,
        })
    }).collect();
    let pending = {
        let mut p = app.pending.lock().unwrap();
        if p.as_ref().is_some_and(|x| x.at + 120_000 < now_ms()) { *p = None; }
        p.clone()
    };
    let running = app.running.lock().unwrap().clone();
    let actions: Vec<Value> = cfg.actions.iter().map(|a| json!({
        "id": a.id, "name": a.name, "kind": a.kind, "icon": a.icon.clone().unwrap_or_else(|| "x".into()),
        "confirm": a.confirm, "effect": a.effect, "hint": a.hint.clone().unwrap_or_default(),
        "delaySeconds": a.delay_seconds,
        "running": a.process.as_ref().map(|p| snap.images.contains(&p.to_lowercase())),
        "busy": running.contains(&a.id),
    })).collect();
    json!({
        "apps": apps, "actions": actions, "pending": pending, "system": system(app), "version": env!("CARGO_PKG_VERSION"),
        "canControl": can_control, "client": ip, "serverTime": now_ms(),
    })
}

fn is_id(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

async fn handle(app: Arc<App>, method: Method, uri: Uri, headers: HeaderMap) -> Response {
    // DNS-rebinding guard: only answer to our own names.
    let cfg = app.cfg();
    let tailnet_host = app.tailnet_host(&cfg);
    let host = headers.get(header::HOST).and_then(|h| h.to_str().ok()).unwrap_or("");
    let ours = host == format!("127.0.0.1:{}", app.port) || host == format!("localhost:{}", app.port)
        || (!tailnet_host.is_empty() && host == tailnet_host);
    if !ours { return json_res(421, json!({ "error": "unknown host" })); }
    let (local, ip) = client(&headers);
    let can_control = local || cfg.allow_control.contains(&ip);
    let path = uri.path();
    let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    if !local && path.starts_with("/api/") { app.clients.lock().unwrap().insert(ip.clone(), now_ms()); }

    if path == "/api/state" && method == Method::GET { return json_res(200, state(&app, can_control, &ip)); }

    if path == "/api/local/status" && method == Method::GET {
        // For the PC window only (a direct request on this PC): how publishing went and who used it lately.
        if !local { return json_res(403, json!({ "error": "only on this PC" })); }
        let now = now_ms();
        let clients: Vec<Value> = app.clients.lock().unwrap().iter()
            .map(|(ip, at)| json!({ "ip": ip, "agoMs": now.saturating_sub(*at), "canControl": cfg.allow_control.contains(ip) })).collect();
        let (ok, message) = app.serve_status.lock().unwrap().clone();
        return json_res(200, json!({
            "version": env!("CARGO_PKG_VERSION"), "port": app.port, "tailnetHost": tailnet_host,
            "serve": { "ok": ok, "message": message }, "clients": clients, "data": app.paths.data,
        }));
    }

    if path == "/api/connect" && method == Method::GET {
        // For the page's "Connect a phone" QR: this PC's tailnet address (nothing secret, access is still
        // decided per device by allowControl). The QR opens the page on the phone, whose "Open in PC Remote"
        // button hands the address to the app.
        if tailnet_host.is_empty() { return json_res(404, json!({ "error": "Tailscale isn't connected yet" })); }
        let url = format!("https://{tailnet_host}/");
        let svg = qrcode::QrCode::new(url.as_bytes()).map(|q| q.render::<qrcode::render::svg::Color>()
            .min_dimensions(220, 220).quiet_zone(true).dark_color(qrcode::render::svg::Color("#2f2720"))
            .light_color(qrcode::render::svg::Color("#ffffff")).build()).unwrap_or_default();
        return json_res(200, json!({ "url": url, "name": pc_name(&cfg), "svg": svg }));
    }

    if path == "/api/processes" && method == Method::GET {
        // Process names say what the PC is doing; view-only devices don't get them.
        if !can_control { return json_res(403, json!({ "error": format!("this device ({ip}) is view only") })); }
        return json_res(200, processes(&app).await);
    }
    if path == "/api/processes/quit" && method == Method::POST {
        if headers.get("x-pc-remote").and_then(|v| v.to_str().ok()) != Some("1") {
            return json_res(403, json!({ "error": "missing X-PC-Remote header" }));
        }
        if !can_control { return json_res(403, json!({ "error": format!("this device ({ip}) is view only") })); }
        let name = uri.query().and_then(|q| url::form_urlencoded::parse(q.as_bytes()).find(|(k, _)| k == "name").map(|(_, v)| v.into_owned()))
            .unwrap_or_default();
        log!("{} quit process {name} by {ip}", iso_now());
        let (code, out) = quit_process(&app, &name).await;
        log!("  -> {code}: {out}");
        return if code == 200 { json_res(200, json!({ "ok": true, "output": out })) } else { json_res(code, json!({ "error": out })) };
    }

    if let ["api", "apps", id, "log"] = parts[..] {
        if method == Method::GET && is_id(id) {
            if !cfg.apps.iter().any(|a| a.id == id) { return json_res(404, json!({ "error": "no such app" })); }
            return json_res(200, json!({ "log": tail_log(&app, id, 6000) }));
        }
    }

    let api_post = match parts[..] {
        ["api", kind @ ("apps" | "actions"), id] if is_id(id) => Some((kind, id, None)),
        ["api", kind @ ("apps" | "actions"), id, verb @ ("start" | "stop")] if is_id(id) => Some((kind, id, Some(verb))),
        _ => None,
    };
    if let (Some((kind, id, verb)), true) = (api_post, method == Method::POST) {
        // The custom header forces a CORS preflight, which we never approve: blocks cross-site form/fetch posts.
        if headers.get("x-pc-remote").and_then(|v| v.to_str().ok()) != Some("1") {
            return json_res(403, json!({ "error": "missing X-PC-Remote header" }));
        }
        if !can_control { return json_res(403, json!({ "error": format!("this device ({ip}) is view only") })); }

        if kind == "actions" && verb.is_none() {
            let Some(action) = cfg.actions.iter().find(|a| a.id == id) else { return json_res(404, json!({ "error": "no such action" })) };
            if app.running.lock().unwrap().contains(&action.id) {
                return json_res(409, json!({ "error": format!("{} is already running", action.name) }));
            }
            log!("{} action {} by {ip}", iso_now(), action.id);
            let (ok, output) = run_action(&app, action, &ip).await;
            log!("  -> {}: {output}", if ok { "ok" } else { "FAILED" });
            return if ok { json_res(200, json!({ "ok": true, "output": output })) }
                else { json_res(500, json!({ "error": if output.is_empty() { "failed".to_string() } else { output } })) };
        }

        let def = if kind == "apps" && verb.is_some() { cfg.apps.iter().find(|a| a.id == id) } else { None };
        let Some(def) = def else { return json_res(404, json!({ "error": "not found" })) };
        if verb == Some("start") {
            let Some(_) = def.start else { return json_res(400, json!({ "error": "this app has no start command" })) };
            let (st, _) = app_status(&app, &win::scan(), def);
            if st == "running" || st == "starting" { return json_res(200, json!({ "ok": true, "already": true })); }
            start_app(&app, def);
            log!("{} start {} by {ip}", iso_now(), def.id);
            return json_res(200, json!({ "ok": true }));
        }
        if !def.stoppable() { return json_res(400, json!({ "error": "this app is always-on; stop it on the PC" })); }
        let killed = stop_app(&app, def).await;
        log!("{} stop {} by {ip}: pids {}", iso_now(), def.id, if killed.is_empty() { "none".into() } else { killed.join(",") });
        return json_res(200, json!({ "ok": true, "killed": killed }));
    }

    if method != Method::GET { return json_res(405, json!({ "error": "method not allowed" })); }
    // Static files: the data folder's public\ first (extras such as the APK), then the built-in page.
    // Plain names only: no "..", no drive letters, no backslashes.
    let rel = if path == "/" { "index.html" } else { &path[1..] };
    let safe = rel.split('/').all(|seg| !seg.is_empty() && seg != "." && seg != ".."
        && seg.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c)));
    if !safe { return json_res(404, json!({ "error": "not found" })); }
    let file = app.paths.public.join(rel);
    let bytes = match tokio::fs::read(&file).await {
        Ok(b) => Some(Bytes::from(b)),
        Err(_) => assets::public(rel).map(|b| match b {
            std::borrow::Cow::Borrowed(s) => Bytes::from_static(s),
            std::borrow::Cow::Owned(v) => Bytes::from(v),
        }),
    };
    match bytes {
        Some(bytes) => Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, mime(Path::new(rel)))
            .header(header::CACHE_CONTROL, "no-cache")
            .body(Body::from(bytes))
            .unwrap(),
        None => json_res(404, json!({ "error": "not found" })),
    }
}

// ---------- startup ----------

/// Runs the server until the process ends. Err = it could not start (bad config, port taken), for the
/// caller to show: the exe has no console.
pub fn run_server(opts: Options) -> Result<(), String> {
    let Options { paths, port, serve } = opts;
    let cfg_path = paths.config.clone();
    let cfg_time = mtime(&cfg_path);
    let cfg: Config = read_config(&cfg_path).map_err(|e| format!("{} has an error:\n{e}", cfg_path.display()))?;
    let port = port.unwrap_or(cfg.port);
    let cfg = Mutex::new((Arc::new(cfg), cfg_time));
    let app = Arc::new(App {
        cfg,
        port,
        cfg_path, paths,
        detected_host: Mutex::new(String::new()),
        serve_status: Mutex::new((false, "Waiting for Tailscale".into())),
        clients: Mutex::new(HashMap::new()),
        launches: Mutex::new(HashMap::new()),
        pending: Mutex::new(None),
        running: Mutex::new(HashSet::new()),
        last_cpu: Mutex::new(win::cpu_times()),
        proc_sample: Mutex::new(None),
        session: win::own_session(),
    });

    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().map_err(|e| e.to_string())?;
    rt.block_on(async move {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await
            .map_err(|e| format!("PC Remote can't listen on 127.0.0.1:{port}: {e}\n\nIs another copy of PC Remote (or another program) using that port? The port is set in config.json."))?;
        log!("{} PC Remote {} on http://127.0.0.1:{port}", iso_now(), env!("CARGO_PKG_VERSION"));
        tokio::spawn(watch_tailscale(app.clone(), serve));
        let svc = axum::Router::new().fallback({
            let app = app.clone();
            move |method: Method, uri: Uri, headers: HeaderMap| handle(app.clone(), method, uri, headers)
        });
        axum::serve(listener, svc).await.map_err(|e| format!("server stopped: {e}"))
    })
}
