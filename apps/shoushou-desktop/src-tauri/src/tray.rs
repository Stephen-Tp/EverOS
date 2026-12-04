//! macOS / Desktop menu-bar Tray integration.

use crate::AppState;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager};

pub fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let show_item = MenuItem::with_id(app, "show", "打开兽兽Ever 主窗口", true, None::<&str>)?;
    let reflect_item = MenuItem::with_id(app, "reflect", "触发离线反思 (Reflection)", true, None::<&str>)?;
    let restart_item = MenuItem::with_id(app, "restart_engine", "重启 EverOS 引擎", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "安全退出并关闭引擎", true, None::<&str>)?;

    let menu = Menu::with_items(app, &[&show_item, &reflect_item, &restart_item, &quit_item])?;

    let mut builder = TrayIconBuilder::with_id("shoushou-tray")
        .menu(&menu)
        .tooltip("兽兽Ever — 个人记忆中枢")
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => {
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.show();
                    let _ = win.set_focus();
                }
            }
            "reflect" => {
                let handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    let state = handle.state::<AppState>();
                    let port = state.proc.lock().await.port;
                    if let Some(p) = port {
                        let _ = state.client.trigger_ome(p, None).await;
                    }
                });
            }
            "restart_engine" => {
                let handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    let state = handle.state::<AppState>();
                    let cfg = state.config.lock().await.clone();
                    let mut proc = state.proc.lock().await;
                    proc.stop(&state.client).await;
                    let _ = proc.start(&cfg, &state.client).await;
                });
            }
            "quit" => {
                let handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    let state = handle.state::<AppState>();
                    state.proc.lock().await.stop(&state.client).await;
                    handle.exit(0);
                });
            }
            _ => {}
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }

    builder.build(app)?;
    Ok(())
}
