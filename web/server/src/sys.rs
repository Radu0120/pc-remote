//! Small Win32 helpers for the desktop side: single-instance mutexes, the "please quit" event, registry
//! values under HKCU, opening files and links, message boxes.

use std::path::Path;
use std::ptr::null;

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegDeleteTreeW, RegGetValueW, RegSetKeyValueW,
};
use windows_sys::Win32::System::Threading::{CreateEventW, CreateMutexW, OpenMutexW, ResetEvent, SetEvent, WaitForSingleObject};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowW, IDYES, MB_ICONERROR, MB_ICONINFORMATION, MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MB_YESNO, MessageBoxW,
    SW_RESTORE, SW_SHOWNORMAL, SetForegroundWindow, ShowWindow,
};

const SYNCHRONIZE: u32 = 0x0010_0000;
const INFINITE: u32 = 0xFFFF_FFFF;

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Kernel object names for one data folder, so a test copy (`--data`) never meets the installed one.
pub struct Names {
    pub server: String,
    pub window: String,
    pub quit: String,
}

impl Names {
    pub fn for_data(data: &Path) -> Names {
        let mut h: u32 = 0x811C_9DC5; // FNV-1a
        for b in data.to_string_lossy().to_lowercase().bytes() { h = (h ^ b as u32).wrapping_mul(0x0100_0193); }
        Names {
            server: format!("Local\\PCRemote-{h:08x}-server"),
            window: format!("Local\\PCRemote-{h:08x}-window"),
            quit: format!("Local\\PCRemote-{h:08x}-quit"),
        }
    }
}

/// Takes a named mutex for the life of the process. None = another process already holds it.
pub fn claim(name: &str) -> Option<HANDLE> {
    let n = wide(name);
    let h = unsafe { CreateMutexW(null(), 0, n.as_ptr()) };
    if h.is_null() { return None; }
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe { CloseHandle(h) };
        return None;
    }
    Some(h)
}

pub fn exists(name: &str) -> bool {
    let n = wide(name);
    let h = unsafe { OpenMutexW(SYNCHRONIZE, 0, n.as_ptr()) };
    if h.is_null() { return false; }
    unsafe { CloseHandle(h) };
    true
}

fn event(name: &str) -> HANDLE {
    let n = wide(name);
    unsafe { CreateEventW(null(), 1, 0, n.as_ptr()) }
}

/// Blocks until another process calls `ask_to_quit` with this name, then runs `f`. On its own thread.
pub fn on_quit_request(name: &str, f: impl FnOnce() + Send + 'static) {
    let h = event(name) as usize;
    std::thread::spawn(move || {
        if h != 0 && unsafe { WaitForSingleObject(h as HANDLE, INFINITE) } == 0 { f(); }
    });
}

/// Asks the running server and window to quit and waits (up to `secs`) until both are gone. True = gone.
pub fn ask_to_quit(names: &Names, secs: u64) -> bool {
    let h = event(&names.quit);
    if h.is_null() { return false; }
    unsafe { SetEvent(h) };
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(secs);
    let mut gone = false;
    while std::time::Instant::now() < deadline {
        if !exists(&names.server) && !exists(&names.window) { gone = true; break; }
        std::thread::sleep(std::time::Duration::from_millis(150));
    }
    unsafe { ResetEvent(h); CloseHandle(h) };
    gone
}

// ---------- HKCU registry ----------

pub fn reg_get(key: &str, value: &str) -> Option<String> {
    let (k, v) = (wide(key), wide(value));
    let mut buf = vec![0u16; 2048];
    let mut size = (buf.len() * 2) as u32;
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, k.as_ptr(), v.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut size) };
    if r != 0 { return None; }
    let len = (size as usize / 2).saturating_sub(1);
    Some(String::from_utf16_lossy(&buf[..len]))
}

pub fn reg_set(key: &str, value: &str, data: &str) -> bool {
    let (k, v, d) = (wide(key), wide(value), wide(data));
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, k.as_ptr(), v.as_ptr(), REG_SZ, d.as_ptr().cast(), (d.len() * 2) as u32) == 0 }
}

pub fn reg_delete_value(key: &str, value: &str) {
    let (k, v) = (wide(key), wide(value));
    unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, k.as_ptr(), v.as_ptr()) };
}

pub fn reg_delete_tree(key: &str) {
    let k = wide(key);
    unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, k.as_ptr()) };
}

// ---------- shell ----------

/// Opens a link, a file (with its usual app) or a folder.
pub fn open(target: &str) {
    let (op, t) = (wide("open"), wide(target));
    unsafe { ShellExecuteW(std::ptr::null_mut(), op.as_ptr(), t.as_ptr(), null(), null(), SW_SHOWNORMAL) };
}

pub fn edit(file: &Path) {
    // "open" on .json may be unassigned; Notepad always works.
    let (op, exe, f) = (wide("open"), wide("notepad.exe"), wide(&format!("\"{}\"", file.display())));
    unsafe { ShellExecuteW(std::ptr::null_mut(), op.as_ptr(), exe.as_ptr(), f.as_ptr(), null(), SW_SHOWNORMAL) };
}

pub fn focus_window(title: &str) -> bool {
    let t = wide(title);
    let h = unsafe { FindWindowW(null(), t.as_ptr()) };
    if h.is_null() { return false; }
    unsafe { ShowWindow(h, SW_RESTORE); SetForegroundWindow(h) };
    true
}

#[allow(dead_code)]
pub enum Icon { Info, Warning, Error }

pub fn message(text: &str, icon: Icon) {
    let flags = match icon { Icon::Info => MB_ICONINFORMATION, Icon::Warning => MB_ICONWARNING, Icon::Error => MB_ICONERROR };
    let (t, c) = (wide(text), wide("PC Remote"));
    unsafe { MessageBoxW(std::ptr::null_mut(), t.as_ptr(), c.as_ptr(), MB_OK | flags | MB_SETFOREGROUND) };
}

pub fn ask(text: &str) -> bool {
    let (t, c) = (wide(text), wide("PC Remote"));
    unsafe { MessageBoxW(std::ptr::null_mut(), t.as_ptr(), c.as_ptr(), MB_YESNO | MB_ICONWARNING | MB_SETFOREGROUND) == IDYES }
}
