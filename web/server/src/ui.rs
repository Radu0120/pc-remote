//! The PC window (egui, its own process: `pc-remote.exe --ui`). The PC-side control panel: status and
//! setup (Tailscale, HTTPS, publishing, the phone QR), which devices may control the PC, the apps, and
//! settings. It does not copy the phone's buttons (shut down, quit apps): those stay on the phone and page.
//!
//! Live data comes from the local server (`/api/state`, `/api/local/status`), `tailscale status --json`
//! and config.json, polled every 2 s on a thread. Changes are written to config.json, which the server
//! re-reads by itself. Look: the Bookshelf palette and fonts of the app (app/.../ui/Theme.kt, rose).

use std::collections::HashSet;
use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontFamily, FontId, Layout, Margin, RichText, Sense, Shadow, Stroke,
    TextStyle, Ui, vec2,
};
use serde_json::{Map, Value};

use crate::{Ctx, assets, install, sys, tailscale, update, win};

// ---------- look ----------

#[derive(Clone, Copy)]
struct Pal {
    dark: bool,
    bg: Color32,
    card: Color32,
    card2: Color32,
    edge: Color32,
    ink: Color32,
    muted: Color32,
    head: Color32,
    accent: Color32,
    accent_ink: Color32,
    accent_soft: Color32,
    danger: Color32,
    ok: Color32,
    warn: Color32,
}

const fn rgb(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

const fn soft(c: u32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied_const((c >> 16) as u8, (c >> 8) as u8, c as u8, a)
}

// Bookshelf rose, the same values as the app's Theme.kt and the page.
const LIGHT: Pal = Pal {
    dark: false, bg: rgb(0xF3EDE2), card: rgb(0xFCFAF5), card2: rgb(0xF6F0E5), edge: rgb(0xE7DDCC),
    ink: rgb(0x3A3128), muted: rgb(0x756857), head: rgb(0x2F2720),
    accent: rgb(0x8A4A52), accent_ink: Color32::WHITE, accent_soft: soft(0x8A4A52, 0x1F),
    danger: rgb(0xA3453D), ok: rgb(0x5E7F4F), warn: rgb(0xA9732A),
};
const DARK: Pal = Pal {
    dark: true, bg: rgb(0x19191B), card: rgb(0x222225), card2: rgb(0x29292D), edge: rgb(0x36363B),
    ink: rgb(0xE2E2E0), muted: rgb(0x9D9DA3), head: rgb(0xF0F0EE),
    accent: rgb(0xD19BA4), accent_ink: rgb(0x26181B), accent_soft: soft(0xD19BA4, 0x24),
    danger: rgb(0xE08A82), ok: rgb(0x9CC28A), warn: rgb(0xD9B26F),
};

fn lora(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("lora".into()))
}

fn visuals(p: &Pal) -> egui::Visuals {
    let mut v = if p.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.panel_fill = p.bg;
    v.window_fill = p.card;
    v.extreme_bg_color = p.card2;
    v.faint_bg_color = p.card2;
    v.override_text_color = Some(p.ink);
    v.hyperlink_color = p.accent;
    v.selection.bg_fill = p.accent_soft;
    v.selection.stroke = Stroke::new(1.0, p.accent);
    v.window_stroke = Stroke::new(1.0, p.edge);
    v.window_corner_radius = CornerRadius::same(12);
    let w = &mut v.widgets;
    w.noninteractive.bg_stroke = Stroke::new(1.0, p.edge);
    w.noninteractive.fg_stroke = Stroke::new(1.0, p.ink);
    for (s, fill, edge) in [(&mut w.inactive, p.card2, p.edge), (&mut w.hovered, p.edge, p.muted), (&mut w.active, p.edge, p.accent)] {
        s.bg_fill = fill;
        s.weak_bg_fill = fill;
        s.bg_stroke = Stroke::new(1.0, edge);
        s.fg_stroke = Stroke::new(1.0, p.ink);
        s.corner_radius = CornerRadius::same(8);
        s.expansion = 0.0;
    }
    w.open = w.active;
    v
}

fn setup_style(ctx: &egui::Context) {
    let mut f = egui::FontDefinitions::default();
    f.font_data.insert("nunito".into(), Arc::new(egui::FontData::from_static(assets::NUNITO_SANS)));
    f.font_data.insert("lora".into(), Arc::new(egui::FontData::from_static(assets::LORA)));
    let prop = f.families.entry(FontFamily::Proportional).or_default();
    prop.insert(0, "nunito".into());
    let mut serif = vec!["lora".to_string()];
    serif.extend(prop.iter().cloned());
    f.families.insert(FontFamily::Name("lora".into()), serif);
    ctx.set_fonts(f);
    ctx.all_styles_mut(|s| {
        s.text_styles = [
            (TextStyle::Heading, lora(28.0)),
            (TextStyle::Body, FontId::proportional(15.0)),
            (TextStyle::Button, FontId::proportional(15.0)),
            (TextStyle::Small, FontId::proportional(12.5)),
            (TextStyle::Monospace, FontId::monospace(13.0)),
        ].into();
        s.spacing.item_spacing = vec2(8.0, 8.0);
        s.spacing.button_padding = vec2(14.0, 6.0);
        s.spacing.interact_size.y = 30.0;
    });
    ctx.set_visuals_of(egui::Theme::Light, visuals(&LIGHT));
    ctx.set_visuals_of(egui::Theme::Dark, visuals(&DARK));
    ctx.set_theme(egui::ThemePreference::System);
}

// ---------- data ----------

#[derive(Default)]
struct Live {
    port: u16,
    /// /api/state, None when the server doesn't answer.
    state: Option<Value>,
    /// /api/local/status
    status: Option<Value>,
    ts: Option<Result<tailscale::Status, String>>,
    config: Option<Value>,
    config_error: Option<String>,
    autostart: bool,
    polled: bool,
}

/// A request to our own server (plain HTTP/1.1 on 127.0.0.1, no client library needed).
fn http(port: u16, method: &str, path: &str) -> Result<Value, String> {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_millis(800)).map_err(|e| e.to_string())?;
    let _ = s.set_read_timeout(Some(Duration::from_secs(40)));
    write!(s, "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-PC-Remote: 1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
        .map_err(|e| e.to_string())?;
    let mut buf = Vec::new();
    s.read_to_end(&mut buf).map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&buf);
    let (head, body) = text.split_once("\r\n\r\n").ok_or("no reply")?;
    let code: u16 = head.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
    let v: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    if (200..300).contains(&code) { Ok(v) } else { Err(v["error"].as_str().map(String::from).unwrap_or(format!("HTTP {code}"))) }
}

fn poll(ctx: Ctx, live: Arc<Mutex<Live>>, egui_ctx: egui::Context, kick: mpsc::Receiver<()>) {
    let cfg_path = ctx.paths().config;
    let mut n = 0u32;
    loop {
        let (config, config_error) = match fs::read_to_string(&cfg_path).map_err(|e| e.to_string())
            .and_then(|t| serde_json::from_str::<Value>(&t).map_err(|e| e.to_string())) {
            Ok(v) => (Some(v), None),
            Err(e) => (None, Some(e)),
        };
        let port = ctx.port.or_else(|| config.as_ref().and_then(|c| c["port"].as_u64()).map(|p| p as u16)).unwrap_or(7070);
        let state = http(port, "GET", "/api/state").ok();
        let status = state.as_ref().and_then(|_| http(port, "GET", "/api/local/status").ok());
        let ts = (n % 3 == 0).then(tailscale::status);
        let autostart = install::autostart();
        {
            let mut l = live.lock().unwrap();
            l.port = port;
            l.state = state;
            l.status = status;
            if let Some(c) = config { l.config = Some(c); }
            l.config_error = config_error;
            if ts.is_some() { l.ts = ts; }
            l.autostart = autostart;
            l.polled = true;
        }
        egui_ctx.request_repaint();
        n += 1;
        // A kick (after a change) refreshes now, Tailscale included.
        if kick.recv_timeout(Duration::from_secs(2)).is_ok() { n = 0; }
    }
}

/// Writes config.json through `f`, keeping the key order and the hand-edited look (short lists on one line).
/// The server picks the change up by itself.
fn edit_config(path: &Path, f: impl FnOnce(&mut Map<String, Value>)) -> Result<(), String> {
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let mut v: Value = serde_json::from_str(&text).map_err(|e| format!("config.json has an error: {e}"))?;
    f(v.as_object_mut().ok_or("config.json isn't a JSON object")?);
    let mut out = String::new();
    pretty(&v, 0, &mut out);
    out.push('\n');
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, out).map_err(|e| e.to_string())?;
    fs::rename(&tmp, path).map_err(|e| e.to_string())
}

fn pretty(v: &Value, indent: usize, out: &mut String) {
    let pad = "  ".repeat(indent + 1);
    match v {
        Value::Object(m) if !m.is_empty() => {
            out.push_str("{\n");
            for (i, (k, val)) in m.iter().enumerate() {
                out.push_str(&pad);
                out.push_str(&Value::String(k.clone()).to_string());
                out.push_str(": ");
                pretty(val, indent + 1, out);
                if i + 1 < m.len() { out.push(','); }
                out.push('\n');
            }
            out.push_str(&"  ".repeat(indent));
            out.push('}');
        }
        Value::Array(a) if !a.is_empty() => {
            let inline = a.iter().all(|x| !x.is_object() && !x.is_array()) && v.to_string().len() <= 72;
            if inline {
                out.push('[');
                out.push_str(&a.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(", "));
                out.push(']');
                return;
            }
            out.push_str("[\n");
            for (i, x) in a.iter().enumerate() {
                out.push_str(&pad);
                pretty(x, indent + 1, out);
                if i + 1 < a.len() { out.push(','); }
                out.push('\n');
            }
            out.push_str(&"  ".repeat(indent));
            out.push(']');
        }
        other => out.push_str(&other.to_string()),
    }
}

// ---------- small formatting helpers ----------

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn ago(ms: u64) -> String {
    let s = ms / 1000;
    match s {
        0..=14 => "now".into(),
        15..=59 => format!("{s} s ago"),
        60..=3599 => format!("{} min ago", s / 60),
        3600..=86_399 => format!("{} h ago", s / 3600),
        _ => { let d = s / 86_400; format!("{d} day{} ago", if d == 1 { "" } else { "s" }) }
    }
}

/// "2026-12-14T10:22:33.1Z" or "...+01:00" -> ms since 1970 (offsets are rare here; seconds precision).
fn parse_rfc3339(s: &str) -> Option<u64> {
    let n = |a: usize, b: usize| s.get(a..b)?.parse::<i64>().ok();
    let (y, m, d, hh, mm, ss) = (n(0, 4)?, n(5, 7)?, n(8, 10)?, n(11, 13)?, n(14, 16)?, n(17, 19)?);
    let (y2, m2) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * m2 + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let mut secs = days * 86_400 + hh * 3600 + mm * 60 + ss;
    if let Some(i) = s[19..].find(['+', '-']) {
        let o = &s[19 + i..];
        let sign = if o.starts_with('-') { -1 } else { 1 };
        let (oh, om) = (o.get(1..3)?.parse::<i64>().ok()?, o.get(4..6)?.parse::<i64>().ok()?);
        secs -= sign * (oh * 3600 + om * 60);
    }
    u64::try_from(secs).ok().map(|s| s * 1000)
}

fn gb(bytes: u64) -> String {
    format!("{:.1} GB", bytes as f64 / 1_073_741_824.0)
}

fn duration(secs: u64) -> String {
    let (d, h, m) = (secs / 86_400, secs % 86_400 / 3600, secs % 3600 / 60);
    if d > 0 { format!("{d} d {h} h") } else if h > 0 { format!("{h} h {m} min") } else { format!("{m} min") }
}

fn os_name(os: &str) -> &str {
    match os {
        "android" => "Android",
        "iOS" => "iPhone/iPad",
        "windows" => "Windows",
        "macOS" => "Mac",
        "linux" => "Linux",
        o => o,
    }
}

// ---------- widgets ----------

fn card<R>(ui: &mut Ui, p: &Pal, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .fill(p.card)
        .stroke(Stroke::new(1.0, p.edge))
        .corner_radius(12)
        .inner_margin(Margin::same(16))
        .shadow(Shadow { offset: [0, 1], blur: 6, spread: 0, color: Color32::from_black_alpha(if p.dark { 40 } else { 14 }) })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

fn section(ui: &mut Ui, p: &Pal, title: &str) {
    ui.add_space(14.0);
    ui.label(RichText::new(title.to_uppercase()).size(12.5).strong().color(p.muted));
    ui.add_space(2.0);
}

fn dot(ui: &mut Ui, color: Color32) {
    let (r, _) = ui.allocate_exact_size(vec2(12.0, 20.0), Sense::hover());
    ui.painter().circle_filled(r.center(), 4.5, color);
}

/// Left content (wrapping) and right-aligned controls on one line. The right side is laid out first,
/// right to left, so the left gets exactly the width that's left over.
fn split(ui: &mut Ui, left: impl FnOnce(&mut Ui), right: impl FnOnce(&mut Ui)) {
    let w = ui.available_width();
    ui.allocate_ui_with_layout(vec2(w, 0.0), Layout::right_to_left(Align::Min), |ui| {
        right(ui);
        ui.with_layout(Layout::top_down(Align::Min), |ui| {
            ui.set_width(ui.available_width());
            left(ui);
        });
    });
}

/// A row: optional status dot, title and detail on the left, controls on the right.
fn row(ui: &mut Ui, p: &Pal, mark: Option<Color32>, title: &str, detail: &str, right: impl FnOnce(&mut Ui)) {
    split(ui, |ui| {
        ui.horizontal_top(|ui| {
            if let Some(c) = mark { dot(ui, c); }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(RichText::new(title).strong().color(p.head));
                if !detail.is_empty() { ui.label(RichText::new(detail).color(p.muted)); }
            });
        });
    }, right);
}

fn divider(ui: &mut Ui, p: &Pal) {
    ui.add_space(4.0);
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(vec2(w, 1.0), Sense::hover());
    ui.painter().rect_filled(r, 0, p.edge);
    ui.add_space(4.0);
}

fn primary(ui: &mut Ui, p: &Pal, text: &str) -> egui::Response {
    ui.add(egui::Button::new(RichText::new(text).color(p.accent_ink).strong()).fill(p.accent).stroke(Stroke::NONE))
}

fn button(ui: &mut Ui, text: &str) -> egui::Response {
    ui.button(text)
}

fn toggle(ui: &mut Ui, p: &Pal, on: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(42.0, 24.0), Sense::click());
    let t = ui.ctx().animate_bool_responsive(resp.id, on);
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(12), if on { p.accent } else { p.edge });
    let x = egui::lerp((rect.left() + 12.0)..=(rect.right() - 12.0), t);
    painter.circle_filled(egui::pos2(x, rect.center().y), 9.0, if on { p.accent_ink } else { p.card });
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The QR as painted squares (one rectangle per run of dark modules, so no seams).
fn qr(ui: &mut Ui, text: &str, size: f32) {
    let Ok(code) = qrcode::QrCode::new(text.as_bytes()) else { return };
    let w = code.width();
    let colors = code.to_colors();
    let quiet = 2;
    let cell = (size / (w + 2 * quiet) as f32).floor().max(2.0);
    let total = cell * (w + 2 * quiet) as f32;
    let (rect, _) = ui.allocate_exact_size(vec2(total, total), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(8), Color32::WHITE);
    let ink = rgb(0x2F2720);
    for y in 0..w {
        let mut x = 0;
        while x < w {
            if colors[y * w + x] != qrcode::Color::Dark { x += 1; continue; }
            let start = x;
            while x < w && colors[y * w + x] == qrcode::Color::Dark { x += 1; }
            let min = rect.min + vec2((start + quiet) as f32 * cell, (y + quiet) as f32 * cell);
            painter.rect_filled(egui::Rect::from_min_size(min, vec2((x - start) as f32 * cell, cell)), 0, ink);
        }
    }
}

// ---------- the window ----------

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Overview,
    Devices,
    Apps,
    Settings,
}

struct Gui {
    ctx: Ctx,
    live: Arc<Mutex<Live>>,
    kick: mpsc::Sender<()>,
    page: Page,
    /// The PC name field while it's being edited.
    name_edit: Option<String>,
    toast: Arc<Mutex<Option<(String, Instant, bool)>>>,
    /// App ids with a start/stop in flight.
    busy: Arc<Mutex<HashSet<String>>>,
    icon: egui::TextureHandle,
    hostname: String,
    /// Daily update check (HKCU Software\PC Remote "CheckUpdates").
    auto_update: bool,
    wheel: Wheel,
}

/// Smooth mouse-wheel scrolling. egui moves a wheel notch into place in ~0.1 s, which reads as steps; this
/// takes the notches out of the input and feeds them back eased over ~150 ms, as browsers do.
#[derive(Default)]
struct Wheel {
    /// Points still to scroll.
    left: egui::Vec2,
    modifiers: egui::Modifiers,
    active: bool,
    end: bool,
    last: Option<Instant>,
}

/// Points per wheel notch (egui's default is 40; Windows apps scroll ~100 px).
const WHEEL_LINE: f32 = 60.0;

impl Wheel {
    fn hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        use egui::{Event, MouseWheelSource, MouseWheelUnit, TouchPhase};
        let now = Instant::now();
        let dt = if self.active { self.last.map_or(1.0 / 60.0, |t| (now - t).as_secs_f32()).clamp(0.001, 0.05) } else { 1.0 / 60.0 };
        self.last = Some(now);
        let page = raw.screen_rect.map_or(600.0, |r| r.height());
        raw.events.retain(|e| match e {
            // Small point deltas are a touchpad: leave those alone.
            Event::MouseWheel { unit, delta, phase: TouchPhase::Move, modifiers, .. }
                if !(*unit == MouseWheelUnit::Point && delta.length() < 8.0) =>
            {
                self.left += *delta * match unit { MouseWheelUnit::Line => WHEEL_LINE, MouseWheelUnit::Page => page, MouseWheelUnit::Point => 1.0 };
                self.modifiers = *modifiers;
                false
            }
            _ => true,
        });
        let ev = |delta, phase, modifiers| Event::MouseWheel { unit: MouseWheelUnit::Point, delta, phase, source: MouseWheelSource::Wheel, modifiers };
        if self.left == egui::Vec2::ZERO {
            // End a frame after the last step: End in the same frame would drop that step.
            if self.end { raw.events.push(ev(egui::Vec2::ZERO, TouchPhase::End, self.modifiers)); self.end = false; self.active = false; }
            return;
        }
        let mut step = self.left * (1.0 - (-dt / 0.045).exp());
        if (self.left - step).length() < 0.5 { step = self.left; }
        self.left -= step;
        // Start puts egui in touch mode, so it doesn't smooth our steps again.
        if !self.active { raw.events.push(ev(egui::Vec2::ZERO, TouchPhase::Start, self.modifiers)); self.active = true; }
        raw.events.push(ev(step, TouchPhase::Move, self.modifiers));
        self.end = true;
        ctx.request_repaint();
    }
}

pub fn run(ctx: Ctx) {
    let names = ctx.names();
    let title = if ctx.test { "PC Remote (test copy)" } else { "PC Remote" };
    let Some(_lock) = sys::claim(&names.window) else {
        sys::focus_window(title);
        return;
    };
    sys::on_quit_request(&names.quit, || std::process::exit(0));
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(title)
            .with_inner_size([880.0, 640.0])
            .with_min_inner_size([700.0, 480.0])
            .with_icon(egui::IconData { rgba: assets::ICON_RGBA.to_vec(), width: 64, height: 64 }),
        centered: true,
        ..Default::default()
    };
    let r = eframe::run_native(title, options, Box::new(move |cc| Ok(Box::new(Gui::new(cc, ctx)))));
    if let Err(e) = r { sys::message(&format!("The PC Remote window can't open: {e}"), sys::Icon::Error); }
}

impl Gui {
    fn new(cc: &eframe::CreationContext<'_>, ctx: Ctx) -> Gui {
        setup_style(&cc.egui_ctx);
        let live = Arc::new(Mutex::new(Live::default()));
        let (kick, rx) = mpsc::channel();
        {
            let (c, l, e) = (ctx.clone(), live.clone(), cc.egui_ctx.clone());
            std::thread::spawn(move || poll(c, l, e, rx));
        }
        let icon = cc.egui_ctx.load_texture(
            "icon",
            egui::ColorImage::from_rgba_unmultiplied([64, 64], assets::ICON_RGBA),
            egui::TextureOptions::LINEAR,
        );
        Gui {
            ctx, live, kick, page: Page::Overview, name_edit: None,
            toast: Arc::new(Mutex::new(None)), busy: Arc::new(Mutex::new(HashSet::new())),
            icon, hostname: win::hostname(), auto_update: update::auto_check(), wheel: Wheel::default(),
        }
    }

    fn say(&self, msg: impl Into<String>, error: bool) {
        *self.toast.lock().unwrap() = Some((msg.into(), Instant::now(), error));
    }

    fn change_config(&self, f: impl FnOnce(&mut Map<String, Value>)) {
        match edit_config(&self.ctx.paths().config, f) {
            Ok(()) => { let _ = self.kick.send(()); }
            Err(e) => self.say(e, true),
        }
    }

    /// Start/stop an app through the server, on a thread (stop can take seconds).
    fn app_call(&self, id: &str, verb: &str, name: &str, egui_ctx: &egui::Context) {
        let port = self.live.lock().unwrap().port;
        let (id, verb, name) = (id.to_string(), verb.to_string(), name.to_string());
        let (busy, toast, kick, ectx) = (self.busy.clone(), self.toast.clone(), self.kick.clone(), egui_ctx.clone());
        busy.lock().unwrap().insert(id.clone());
        std::thread::spawn(move || {
            let r = http(port, "POST", &format!("/api/apps/{id}/{verb}"));
            busy.lock().unwrap().remove(&id);
            let msg = match r {
                Ok(_) if verb == "start" => (format!("Starting {name}"), false),
                Ok(_) => (format!("Stopped {name}"), false),
                Err(e) => (format!("{name}: {e}"), true),
            };
            *toast.lock().unwrap() = Some((msg.0, Instant::now(), msg.1));
            let _ = kick.send(());
            ectx.request_repaint();
        });
    }

    fn nav(&mut self, ui: &mut Ui, p: &Pal, version: &str) {
        ui.horizontal(|ui| {
            ui.add(egui::Image::new((self.icon.id(), vec2(30.0, 30.0))).corner_radius(7));
            ui.label(RichText::new("PC Remote").font(lora(21.0)).color(p.head));
        });
        ui.add_space(18.0);
        for (page, label) in [(Page::Overview, "Overview"), (Page::Devices, "Devices"), (Page::Apps, "Apps"), (Page::Settings, "Settings")] {
            let selected = self.page == page;
            let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
            let bg = if selected { p.accent_soft } else if resp.hovered() { p.edge } else { Color32::TRANSPARENT };
            ui.painter().rect_filled(rect, CornerRadius::same(8), bg);
            ui.painter().text(rect.left_center() + vec2(12.0, 0.0), Align2::LEFT_CENTER, label,
                FontId::proportional(15.5), if selected { p.accent } else { p.ink });
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { self.page = page; }
        }
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.label(RichText::new(format!("Version {version}")).small().color(p.muted));
        });
    }

    fn overview(&mut self, ui: &mut Ui, p: &Pal, l: &Live) {
        let st = l.state.as_ref();
        let sys_info = st.map(|s| &s["system"]);
        let name = sys_info.and_then(|s| s["host"].as_str()).unwrap_or(&self.hostname).to_string();
        ui.label(RichText::new(name).heading().color(p.head));
        if let Some(s) = sys_info {
            let mut bits = vec![format!("Up {}", duration(s["uptimeSec"].as_u64().unwrap_or(0)))];
            if let Some(c) = s["cpu"].as_u64() { bits.push(format!("CPU {c}%")); }
            if let (Some(u), Some(t)) = (s["memUsed"].as_u64(), s["memTotal"].as_u64()) { bits.push(format!("Memory {} of {}", gb(u), gb(t))); }
            ui.label(RichText::new(bits.join("  ·  ")).color(p.muted));
        }

        section(ui, p, "Status");
        let ts = l.ts.as_ref();
        let ts_ok = ts.and_then(|t| t.as_ref().ok()).filter(|t| t.state == "Running");
        let status = l.status.as_ref();
        let allowed: Vec<String> = l.config.as_ref().and_then(|c| c["allowControl"].as_array())
            .map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
        card(ui, p, |ui| {
            // PC Remote itself
            if st.is_some() {
                let url = format!("http://127.0.0.1:{}/", l.port);
                row(ui, p, Some(p.ok), "PC Remote is running", &url, |ui| {
                    if button(ui, "Open the page").clicked() { sys::open(&url); }
                });
            } else if l.polled {
                let detail = l.config_error.as_deref().map(|e| format!("config.json has an error: {e}"))
                    .unwrap_or_else(|| "Your phone can't reach this PC.".into());
                row(ui, p, Some(p.danger), "PC Remote isn't running", &detail, |ui| {
                    if primary(ui, p, "Start").clicked() { self.ctx.start_background(); let _ = self.kick.send(()); }
                });
            } else {
                row(ui, p, Some(p.muted), "Checking…", "", |_| {});
            }
            divider(ui, p);
            // Tailscale
            match ts {
                None => row(ui, p, Some(p.muted), "Tailscale", "Checking…", |_| {}),
                Some(Err(e)) if e == "not installed" => row(ui, p, Some(p.danger), "Tailscale isn't installed",
                    "PC Remote reaches your phone through Tailscale. Install it, log in, and use the same account on the phone.",
                    |ui| { if primary(ui, p, "Download").clicked() { sys::open("https://tailscale.com/download/windows"); } }),
                Some(Err(e)) => row(ui, p, Some(p.danger), "Tailscale isn't answering", e, |_| {}),
                Some(Ok(t)) if t.state != "Running" => row(ui, p, Some(p.warn), "Tailscale isn't connected",
                    &format!("State: {}. Open Tailscale from the tray and log in.", t.state), |_| {}),
                Some(Ok(t)) => row(ui, p, Some(p.ok), "Tailscale is connected",
                    &format!("This PC is {}", t.dns), |_| {}),
            }
            if let Some(t) = ts_ok {
                divider(ui, p);
                if t.certs {
                    row(ui, p, Some(p.ok), "HTTPS certificates are on", "The phone gets a real certificate, no warnings.", |_| {});
                } else {
                    row(ui, p, Some(p.danger), "HTTPS certificates are off",
                        "Your phone can't open https://… until they're on: Tailscale admin console → DNS → HTTPS Certificates.",
                        |ui| { if primary(ui, p, "Open DNS settings").clicked() { sys::open("https://login.tailscale.com/admin/dns"); } });
                }
            }
            if let Some(s) = status {
                divider(ui, p);
                let ok = s["serve"]["ok"].as_bool().unwrap_or(false);
                let msg = s["serve"]["message"].as_str().unwrap_or("");
                if ok {
                    let url = msg.to_string();
                    row(ui, p, Some(p.ok), "Published on your tailnet", &url, |ui| {
                        if button(ui, "Copy").clicked() { ui.ctx().copy_text(url.clone()); self.say("Copied", false); }
                    });
                } else {
                    row(ui, p, Some(p.warn), "Not published on your tailnet yet", msg, |_| {});
                }
            }
            divider(ui, p);
            let names: Vec<String> = allowed.iter().map(|ip| match ts_ok {
                Some(t) if &t.ip == ip => "this PC".to_string(),
                Some(t) => t.peers.iter().find(|x| &x.ip == ip).map(|x| x.name.trim().to_string()).unwrap_or_else(|| ip.clone()),
                None => ip.clone(),
            }).collect();
            if names.is_empty() {
                row(ui, p, Some(p.warn), "No device can control this PC yet",
                    "Other devices can look, but not press buttons. Choose your phone.",
                    |ui| { if primary(ui, p, "Choose").clicked() { self.page = Page::Devices; } });
            } else {
                row(ui, p, Some(p.ok), "Can control this PC", &names.join(", "),
                    |ui| { if button(ui, "Change").clicked() { self.page = Page::Devices; } });
            }
            let active: Vec<String> = status.and_then(|s| s["clients"].as_array()).into_iter().flatten()
                .filter(|c| c["agoMs"].as_u64().unwrap_or(u64::MAX) < 15_000)
                .filter_map(|c| c["ip"].as_str())
                .map(|ip| ts_ok.and_then(|t| t.peers.iter().find(|x| x.ip == ip)).map(|x| x.name.clone()).unwrap_or_else(|| ip.to_string()))
                .collect();
            if !active.is_empty() {
                divider(ui, p);
                row(ui, p, Some(p.accent), "In use now", &active.join(", "), |_| {});
            }
        });

        if let Some(host) = status.and_then(|s| s["tailnetHost"].as_str()).filter(|h| !h.is_empty()) {
            section(ui, p, "Connect your phone");
            card(ui, p, |ui| {
                let url = format!("https://{host}/");
                ui.horizontal_top(|ui| {
                    qr(ui, &url, 168.0);
                    ui.add_space(10.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Scan this with your phone's camera").strong().color(p.head));
                        ui.label(RichText::new("Tailscale must be on, on the phone too. The page opens in the browser; on Android, \
                            tap \"Open in PC Remote\" to add this PC to the app.").color(p.muted));
                        ui.label(RichText::new(&url).color(p.accent));
                        ui.horizontal(|ui| {
                            if button(ui, "Copy address").clicked() { ui.ctx().copy_text(url.clone()); self.say("Copied", false); }
                            if button(ui, "Get the Android app").clicked() { sys::open(&format!("{}/releases/latest", install::REPO)); }
                        });
                    });
                });
            });
        }
    }

    fn devices(&mut self, ui: &mut Ui, p: &Pal, l: &Live) {
        ui.label(RichText::new("Devices").heading().color(p.head));
        ui.label(RichText::new("Every device on your tailnet can open the page and see this PC. Only the ones switched on \
            here can press buttons: shut down, quit programs, start and stop apps. This PC itself always can.").color(p.muted));
        let allowed: Vec<String> = l.config.as_ref().and_then(|c| c["allowControl"].as_array())
            .map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
        let clients: Vec<(String, u64)> = l.status.as_ref().and_then(|s| s["clients"].as_array()).into_iter().flatten()
            .filter_map(|c| Some((c["ip"].as_str()?.to_string(), c["agoMs"].as_u64()?))).collect();
        let t = match l.ts.as_ref() {
            Some(Ok(t)) if t.state == "Running" => t,
            other => {
                ui.add_space(10.0);
                let msg = match other {
                    None => "Asking Tailscale…".to_string(),
                    Some(Err(e)) if e == "not installed" => "Tailscale isn't installed on this PC.".into(),
                    Some(Err(e)) => format!("Tailscale isn't answering: {e}"),
                    Some(Ok(t)) => format!("Tailscale isn't connected ({}). Log in to see your devices.", t.state),
                };
                card(ui, p, |ui| { ui.label(RichText::new(msg).color(p.muted)); });
                return;
            }
        };
        section(ui, p, "Your tailnet");
        let mut toggled: Option<(String, bool)> = None;
        card(ui, p, |ui| {
            if t.peers.is_empty() {
                ui.label(RichText::new("No other devices yet. Install Tailscale on your phone and log in with the same account.").color(p.muted));
            }
            for (i, peer) in t.peers.iter().enumerate() {
                if i > 0 { divider(ui, p); }
                let on = allowed.contains(&peer.ip);
                let mut detail = vec![os_name(&peer.os).to_string(), peer.ip.clone()];
                if peer.online {
                    detail.push("online".into());
                } else if let Some(ms) = parse_rfc3339(&peer.last_seen) {
                    detail.push(format!("offline, seen {}", ago(now_ms().saturating_sub(ms))));
                } else {
                    detail.push("offline".into());
                }
                let used = clients.iter().find(|(ip, _)| *ip == peer.ip).map(|(_, ms)| *ms);
                split(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&peer.name).strong().color(p.head));
                            if let Some(ms) = used {
                                let text = if ms < 15_000 { "using PC Remote now".to_string() } else { format!("used PC Remote {}", ago(ms)) };
                                ui.label(RichText::new(text).small().color(p.accent));
                            }
                        });
                        ui.label(RichText::new(detail.join("  ·  ")).color(p.muted));
                    });
                }, |ui| {
                    if toggle(ui, p, on).clicked() { toggled = Some((peer.ip.clone(), !on)); }
                    ui.add_space(4.0);
                    ui.label(RichText::new(if on { "Can control" } else { "View only" }).color(if on { p.ink } else { p.muted }));
                });
            }
        });
        let strays: Vec<&String> = allowed.iter().filter(|ip| !t.peers.iter().any(|x| &x.ip == *ip) && **ip != t.ip).collect();
        if !strays.is_empty() {
            section(ui, p, "Not on your tailnet");
            card(ui, p, |ui| {
                for (i, ip) in strays.iter().enumerate() {
                    if i > 0 { divider(ui, p); }
                    row(ui, p, None, ip, "Allowed in config.json, but no such device on your tailnet now.", |ui| {
                        if button(ui, "Remove").clicked() { toggled = Some(((*ip).clone(), false)); }
                    });
                }
            });
        }
        if let Some((ip, on)) = toggled {
            self.change_config(|c| {
                let list = c.entry("allowControl").or_insert_with(|| Value::Array(vec![]));
                if let Value::Array(a) = list {
                    a.retain(|v| v.as_str() != Some(ip.as_str()));
                    if on { a.push(Value::String(ip.clone())); }
                }
            });
        }
    }

    fn apps(&mut self, ui: &mut Ui, p: &Pal, l: &Live) {
        ui.label(RichText::new("Apps").heading().color(p.head));
        ui.label(RichText::new("The web apps this PC hosts. Your phone can start, stop and open them. Add or change them in \
            config.json: the list updates within seconds.").color(p.muted));
        ui.horizontal(|ui| {
            if button(ui, "Edit config.json").clicked() { sys::edit(&self.ctx.paths().config); }
            if button(ui, "How to add one").clicked() { sys::open(&format!("{}#configuration", install::REPO)); }
        });
        let Some(st) = l.state.as_ref() else {
            ui.add_space(10.0);
            card(ui, p, |ui| { ui.label(RichText::new("PC Remote isn't running, so it can't check the apps.").color(p.muted)); });
            return;
        };
        let apps = st["apps"].as_array().cloned().unwrap_or_default();
        section(ui, p, "Apps");
        let busy = self.busy.lock().unwrap().clone();
        let mut call: Option<(String, &str, String)> = None;
        card(ui, p, |ui| {
            if apps.is_empty() { ui.label(RichText::new("No apps yet.").color(p.muted)); }
            for (i, a) in apps.iter().enumerate() {
                if i > 0 { divider(ui, p); }
                let (id, name) = (a["id"].as_str().unwrap_or(""), a["name"].as_str().unwrap_or(""));
                let state = a["state"].as_str().unwrap_or("stopped");
                let (color, label) = match state {
                    "running" => (p.ok, "Running"),
                    "starting" => (p.warn, "Starting"),
                    "failed" => (p.danger, "Didn't start"),
                    _ => (p.muted, "Stopped"),
                };
                let mut detail = vec![label.to_string(), format!("port {}", a["port"])];
                if let Some(g) = a["group"].as_str().filter(|g| *g != "Apps") { detail.insert(0, g.to_string()); }
                row(ui, p, Some(color), name, &detail.join("  ·  "), |ui| {
                    let busy = busy.contains(id);
                    if busy { ui.spinner(); }
                    if state == "running" {
                        if let Some(url) = a["localUrl"].as_str() && button(ui, "Open").clicked() { sys::open(url); }
                        if a["canStop"].as_bool() == Some(true) && ui.add_enabled(!busy, egui::Button::new("Stop")).clicked() {
                            call = Some((id.to_string(), "stop", name.to_string()));
                        }
                    } else if a["canStart"].as_bool() == Some(true) && state != "starting"
                        && ui.add_enabled(!busy, egui::Button::new(RichText::new("Start").color(p.accent_ink).strong()).fill(p.accent).stroke(Stroke::NONE)).clicked()
                    {
                        call = Some((id.to_string(), "start", name.to_string()));
                    }
                });
            }
        });
        if let Some((id, verb, name)) = call { self.app_call(&id, verb, &name, ui.ctx()); }

        let actions = st["actions"].as_array().cloned().unwrap_or_default();
        if !actions.is_empty() {
            section(ui, p, "Buttons on the phone");
            card(ui, p, |ui| {
                for (i, (kind, label)) in [("power", "Power"), ("quit", "Quit apps"), ("", "Commands")].iter().enumerate() {
                    let list: Vec<&str> = actions.iter()
                        .filter(|a| { let k = a["kind"].as_str().unwrap_or(""); if kind.is_empty() { k != "power" && k != "quit" } else { k == *kind } })
                        .filter(|a| a["effect"].as_str() != Some("cancel"))
                        .filter_map(|a| a["name"].as_str()).collect();
                    if list.is_empty() { continue; }
                    if i > 0 { ui.add_space(2.0); }
                    row(ui, p, None, label, &list.join(", "), |_| {});
                }
                divider(ui, p);
                row(ui, p, None, "Scripts", "Each button runs a PowerShell script from the scripts folder.", |ui| {
                    if button(ui, "Open folder").clicked() { sys::open(&self.ctx.paths().scripts.display().to_string()); }
                });
            });
        }
    }

    fn settings(&mut self, ui: &mut Ui, p: &Pal, l: &Live) {
        ui.label(RichText::new("Settings").heading().color(p.head));
        let paths = self.ctx.paths();
        section(ui, p, "General");
        card(ui, p, |ui| {
            let on = l.autostart;
            row(ui, p, None, "Start with Windows",
                "Starts in the tray when you sign in, so your phone can always reach this PC.", |ui| {
                    if self.ctx.test {
                        ui.label(RichText::new("not for a test copy").small().color(p.muted));
                    } else if toggle(ui, p, on).clicked() {
                        if install::set_autostart(!on) { let _ = self.kick.send(()); } else { self.say("Couldn't change it", true); }
                    }
                });
            divider(ui, p);
            let saved = l.config.as_ref().and_then(|c| c["name"].as_str()).unwrap_or("").to_string();
            let mut save: Option<String> = None;
            row(ui, p, None, "PC name", &format!("Shown on the phone. Empty: the computer name ({}).", self.hostname), |ui| {
                let edit = self.name_edit.get_or_insert_with(|| saved.clone());
                if edit != &saved && primary(ui, p, "Save").clicked() { save = Some(edit.clone()); }
                ui.add(egui::TextEdit::singleline(edit).hint_text(&self.hostname).desired_width(200.0));
            });
            if let Some(n) = save {
                let n = n.trim().to_string();
                self.change_config(|c| { c.insert("name".into(), Value::String(n)); });
                self.name_edit = None;
                self.say("Saved", false);
            }
            divider(ui, p);
            row(ui, p, None, "Port", &format!("127.0.0.1:{}. Change it in config.json, then quit PC Remote from the tray and start it again.", l.port), |_| {});
        });

        section(ui, p, "Files");
        card(ui, p, |ui| {
            row(ui, p, None, "Folder", &paths.data.display().to_string(), |ui| {
                if button(ui, "Open").clicked() { sys::open(&paths.data.display().to_string()); }
            });
            divider(ui, p);
            row(ui, p, None, "config.json", "Apps, buttons and devices. Saved changes apply within seconds.", |ui| {
                if button(ui, "Edit").clicked() { sys::edit(&paths.config); }
            });
            divider(ui, p);
            row(ui, p, None, "Log", "What the server did: starts, stops, button presses, errors.", |ui| {
                if button(ui, "Open").clicked() { sys::edit(&paths.logs.join("server.log")); }
            });
        });

        section(ui, p, "About");
        card(ui, p, |ui| {
            row(ui, p, None, &format!("PC Remote {}", env!("CARGO_PKG_VERSION")), "Open source, MIT licence.", |ui| {
                if button(ui, "GitHub").clicked() { sys::open(install::REPO); }
            });
            if let Some(uninstaller) = install::uninstaller().filter(|_| !self.ctx.test) {
                divider(ui, p);
                let on = self.auto_update;
                row(ui, p, None, "Check for updates", "Once a day on GitHub. Asks before installing a new version.", |ui| {
                    if toggle(ui, p, on).clicked() { update::set_auto_check(!on); self.auto_update = !on; }
                });
                divider(ui, p);
                row(ui, p, None, "Update", "Checks now; installs a newer version if there is one (PC Remote restarts).", |ui| {
                    if button(ui, "Check now").clicked() {
                        if let Ok(exe) = std::env::current_exe() { let _ = std::process::Command::new(exe).arg("--update").spawn(); }
                        self.say("Checking for updates…", false);
                    }
                });
                divider(ui, p);
                row(ui, p, None, "Uninstall", "Removes PC Remote from this PC. Your config.json and scripts stay.", |ui| {
                    if ui.add(egui::Button::new(RichText::new("Uninstall…").color(p.danger))).clicked() {
                        let _ = std::process::Command::new(&uninstaller).spawn();
                    }
                });
            }
        });
    }
}

impl eframe::App for Gui {
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        self.wheel.hook(ctx, raw);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let p = if ui.ctx().theme() == egui::Theme::Dark { DARK } else { LIGHT };
        let live = self.live.clone();
        let l = live.lock().unwrap();
        let version = l.status.as_ref().and_then(|s| s["version"].as_str()).unwrap_or(env!("CARGO_PKG_VERSION")).to_string();

        egui::Panel::left("nav")
            .exact_size(200.0)
            .resizable(false)
            .frame(egui::Frame::new().fill(p.card2).inner_margin(Margin { left: 14, right: 14, top: 18, bottom: 14 }))
            .show(ui, |ui| self.nav(ui, &p, &version));

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(p.bg).inner_margin(Margin::symmetric(28, 20)))
            .show(ui, |ui| {
                egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    ui.set_max_width(ui.available_width().min(720.0));
                    match self.page {
                        Page::Overview => self.overview(ui, &p, &l),
                        Page::Devices => self.devices(ui, &p, &l),
                        Page::Apps => self.apps(ui, &p, &l),
                        Page::Settings => self.settings(ui, &p, &l),
                    }
                    ui.add_space(16.0);
                });
            });
        drop(l);

        let toast = self.toast.lock().unwrap().clone();
        if let Some((msg, at, error)) = toast {
            if at.elapsed() > Duration::from_secs(4) {
                *self.toast.lock().unwrap() = None;
            } else {
                egui::Area::new(egui::Id::unique("toast")).anchor(Align2::CENTER_BOTTOM, vec2(100.0, -22.0)).show(ui.ctx(), |ui| {
                    egui::Frame::new().fill(if error { p.danger } else { p.head }).corner_radius(10).inner_margin(Margin::symmetric(16, 10))
                        .show(ui, |ui| ui.label(RichText::new(msg).color(p.bg)));
                });
                ui.ctx().request_repaint_after(Duration::from_millis(500));
            }
        }
    }
}
