//! The tray icon of the resident process: click opens the window; the menu opens the window or the page,
//! or quits (which takes the phone remote down until PC Remote starts again, so it asks first).

use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::WindowsAndMessaging::{DispatchMessageW, GetMessageW, MSG, PostThreadMessageW, TranslateMessage, WM_QUIT};

use crate::{Ctx, assets, sys};

fn port(ctx: &Ctx) -> u16 {
    ctx.port.unwrap_or_else(|| {
        std::fs::read_to_string(ctx.paths().config).ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
            .and_then(|v| v["port"].as_u64()).map(|p| p as u16).unwrap_or(7070)
    })
}

/// Runs the tray until Quit (or an installer/uninstaller asks us to go). Blocks the main thread.
pub fn run(ctx: &Ctx, open_window: bool) {
    let main_thread = unsafe { GetCurrentThreadId() };
    let quit = move || unsafe { PostThreadMessageW(main_thread, WM_QUIT, 0, 0); };
    sys::on_quit_request(&ctx.names().quit, quit);

    let open = MenuItem::new("Open PC Remote", true, None);
    let page = MenuItem::new("Open the web page", true, None);
    let exit = MenuItem::new("Quit PC Remote", true, None);
    let menu = Menu::new();
    let _ = menu.append(&open);
    let _ = menu.append(&page);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&exit);

    let icon = Icon::from_resource(1, None)
        .or_else(|_| Icon::from_rgba(assets::ICON_RGBA.to_vec(), 64, 64))
        .expect("tray icon");
    let tip = if ctx.test { "PC Remote (test copy)" } else { "PC Remote" };
    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .with_tooltip(tip)
        .with_icon(icon)
        .build();
    if let Err(e) = &tray { crate::server::log_line(&format!("no tray icon: {e}")); }

    let c = ctx.clone();
    TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e { c.open_window(); }
    }));
    let c = ctx.clone();
    let (open_id, page_id, exit_id) = (open.id().clone(), page.id().clone(), exit.id().clone());
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
        if e.id == open_id {
            c.open_window();
        } else if e.id == page_id {
            sys::open(&format!("http://127.0.0.1:{}/", port(&c)));
        } else if e.id == exit_id
            && sys::ask("Quit PC Remote?\n\nYour phone can't reach this PC until PC Remote runs again \
                         (it starts with Windows, or open it from the Start menu).")
        {
            quit();
        }
    })));

    if open_window { ctx.open_window(); }

    let mut msg: MSG = unsafe { std::mem::zeroed() };
    while unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) } > 0 {
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    drop(tray); // removes the icon
    std::process::exit(0);
}
