#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{Emitter, Manager, PhysicalPosition, WebviewWindow};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

// bottom-right corner once at startup; after that the user may drag the grinch anywhere
fn place(w: &WebviewWindow) {
    if let (Ok(Some(m)), Ok(size)) = (w.primary_monitor(), w.outer_size()) {
        let (mp, ms) = (m.position(), m.size());
        let margin = (24.0 * m.scale_factor()) as i32;
        let taskbar = (48.0 * m.scale_factor()) as i32;
        let _ = w.set_position(PhysicalPosition::new(
            mp.x + ms.width as i32 - size.width as i32 - margin,
            mp.y + ms.height as i32 - size.height as i32 - taskbar - margin,
        ));
    }
}

fn toggle(w: &WebviewWindow) {
    if w.is_visible().unwrap_or(false) {
        let _ = w.hide();
    } else {
        let _ = w.show();
        let _ = w.set_focus();
        let _ = w.emit("shown", ());
    }
}

fn main() {
    tauri::Builder::default()
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _sc, ev| {
                    if ev.state() == ShortcutState::Pressed {
                        if let Some(w) = app.get_webview_window("main") {
                            toggle(&w);
                        }
                    }
                })
                .build(),
        )
        .setup(|app| {
            if let Some(w) = app.get_webview_window("main") {
                place(&w);
            }
            app.global_shortcut().register(Shortcut::new(Some(Modifiers::ALT), Code::Backquote))?;
            let quit = MenuItem::with_id(app, "quit", "Выход", true, None::<&str>)?;
            TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("Grinch — Alt+`  ·  Esc спрятать")
                .menu(&Menu::with_items(app, &[&quit])?)
                .on_menu_event(|app, e| {
                    if e.id() == "quit" {
                        app.exit(0)
                    }
                })
                .build(app)?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running Grinch");
}
