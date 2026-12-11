use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Runtime};

pub fn create_tray(app: &AppHandle) -> tauri::Result<()> {
    let about = MenuItem::with_id(app, "about", "使用说明", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&about, &quit])?;

    TrayIconBuilder::with_id("main-tray")
        .icon(
            app.default_window_icon()
                .cloned()
                .expect("default window icon missing"),
        )
        .tooltip("Quick Translate - 划词翻译")
        .menu(&menu)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "about" => show_about(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            } = event
            {
                show_about(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

pub fn show_about<R: Runtime>(app: &AppHandle<R>) {
    if let Some(w) = app.get_webview_window("about") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}
