#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod a2dp;
mod settings;
mod tray;

use std::path::PathBuf;
use std::sync::Arc;

use a2dp::{A2dp, Link};
use settings::{Settings, Store};
use tauri::Manager;

#[tauri::command]
fn toggle(a2dp: tauri::State<'_, Arc<A2dp>>) {
    a2dp.toggle();
}

#[tauri::command]
fn link(a2dp: tauri::State<'_, Arc<A2dp>>) -> Link {
    a2dp.link()
}

#[tauri::command]
fn settings(store: tauri::State<'_, Store>) -> Settings {
    store.get()
}

/// 日志放在程序所在目录的 logs\ 下（项目在 D 盘，不占 C 盘），按天滚动，最多保留 7 个文件。
fn log_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|p| p.join("logs")))
        .unwrap_or_else(|| PathBuf::from("logs"))
}

fn init_logging() -> Option<tracing_appender::non_blocking::WorkerGuard> {
    let dir = log_dir();
    // max_log_files 会先扫描目录，目录不存在时直接报错，所以先建好。
    std::fs::create_dir_all(&dir).ok()?;
    let appender = tracing_appender::rolling::RollingFileAppender::builder()
        .rotation(tracing_appender::rolling::Rotation::DAILY)
        .filename_prefix("glassspeaker")
        .filename_suffix("log")
        .max_log_files(7)
        .build(&dir)
        .ok()?;
    let (writer, guard) = tracing_appender::non_blocking(appender);
    tracing_subscriber::fmt()
        .with_writer(writer)
        .with_ansi(false)
        .with_max_level(tracing::Level::INFO)
        .init();
    Some(guard)
}

fn main() {
    // guard 必须活到程序结束，否则最后几行日志写不进文件。
    let _log_guard = init_logging();
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "GlassSpeaker starting");

    tauri::Builder::default()
        // 开机自启：登录时带 --hidden 启动，只在托盘里待着
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--hidden"]),
        ))
        .setup(|app| {
            let handle = app.handle().clone();
            let s = Settings::load();
            app.manage(Store::new(s.clone()));
            app.manage(A2dp::new(handle.clone(), s.device.clone()));
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.set_always_on_top(s.on_top);
                // 上次关机时那块显示器可能已经没了，落在屏幕外就让它回到默认位置。
                if let Some([x, y]) = s.pos {
                    if matches!(w.monitor_from_point(x as f64, y as f64), Ok(Some(_))) {
                        let _ = w.set_position(tauri::PhysicalPosition::new(x, y));
                    }
                }
                // 配置文件里窗口默认不显示，避免自启时闪一下
                if std::env::args().any(|a| a == "--hidden") {
                    let _ = w.hide();
                } else {
                    let _ = w.show();
                    let _ = w.set_focus();
                }
            }
            // 托盘建不起来就留个任务栏入口，否则窗口一关就再也找不回来。
            if let Err(error) = tray::build(&handle, &s) {
                tracing::warn!(%error, "tray unavailable");
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.set_skip_taskbar(false);
                }
            }
            Ok(())
        })
        // 关窗口只是藏起来，程序留在托盘里
        .on_window_event(|window, event| match event {
            tauri::WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                let _ = window.hide();
            }
            // 记住窗口位置：拖动时高频触发，Store 内部做了写盘节流
            tauri::WindowEvent::Moved(p) => {
                if let Some(store) = window.app_handle().try_state::<Store>() {
                    store.set_pos(p.x, p.y);
                }
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![toggle, link, settings])
        .run(tauri::generate_context!())
        .expect("failed to run GlassSpeaker");
}
