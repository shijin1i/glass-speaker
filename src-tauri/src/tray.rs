//! 托盘图标与右键菜单：显示窗口、手机、玻璃透明度、玻璃颜色、窗口置顶、退出。

use std::sync::{Arc, Mutex};
use std::thread;

use tauri::image::Image;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Wry};
use tauri_plugin_autostart::ManagerExt;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

use crate::a2dp::{self, A2dp};
use crate::settings::{Settings, Store};

/// 透明度档位，20 表示 20% 透明（最实）。
const LEVELS: [u8; 4] = [20, 40, 60, 80];
/// 颜色预设，对应 glass.css 里的 data-color。
const COLORS: [(&str, &str); 6] = [
    ("ice", "冰白"),
    ("mist", "雾蓝"),
    ("mint", "薄荷"),
    ("dusk", "暮紫"),
    ("rose", "玫瑰"),
    ("graphite", "石墨"),
];

/// 需要在点击后更新勾选状态的菜单项。
struct Menus {
    devices: Submenu<Wry>,
    levels: Vec<CheckMenuItem<Wry>>,
    colors: Vec<CheckMenuItem<Wry>>,
    on_top: CheckMenuItem<Wry>,
    autostart: CheckMenuItem<Wry>,
}

pub fn build(app: &AppHandle, s: &Settings) -> tauri::Result<TrayIcon<Wry>> {
    let show = MenuItem::with_id(app, "show", "显示窗口", true, None::<&str>)?;
    let devices = Submenu::new(app, "手机", true)?;

    let levels_menu = Submenu::new(app, "玻璃透明度", true)?;
    let mut levels = Vec::new();
    for v in LEVELS {
        let item = CheckMenuItem::with_id(app, format!("alpha:{v}"), format!("{v}%"), true, v == s.transparency, None::<&str>)?;
        levels_menu.append(&item)?;
        levels.push(item);
    }

    let colors_menu = Submenu::new(app, "玻璃颜色", true)?;
    let mut colors = Vec::new();
    for (key, name) in COLORS {
        let item = CheckMenuItem::with_id(app, format!("color:{key}"), name, true, key == s.color, None::<&str>)?;
        colors_menu.append(&item)?;
        colors.push(item);
    }

    let on_top = CheckMenuItem::with_id(app, "on_top", "窗口置顶", true, s.on_top, None::<&str>)?;
    let autostart = CheckMenuItem::with_id(app, "autostart", "开机自启", true, autostart_on(app), None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;
    let (sep1, sep2) = (PredefinedMenuItem::separator(app)?, PredefinedMenuItem::separator(app)?);

    let menu = Menu::with_items(
        app,
        &[&show, &sep1, &devices, &levels_menu, &colors_menu, &on_top, &autostart, &sep2, &quit],
    )?;

    let builder = TrayIconBuilder::with_id("main")
        .icon(icon(false))
        .tooltip("GlassSpeaker")
        .menu(&menu)
        // 左键点图标显示/隐藏窗口，右键才出菜单
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| on_menu(app, event.id().0.as_str()))
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                toggle_window(tray.app_handle());
            }
        });
    let tray = builder.build(app)?;
    app.manage(Mutex::new(Menus { devices, levels, colors, on_top, autostart }));
    rescan(app);
    Ok(tray)
}

/// 是否已登记开机自启（以注册表为准，不另外存一份）。
fn autostart_on(app: &AppHandle) -> bool {
    app.autolaunch().is_enabled().unwrap_or(false)
}

fn on_menu(app: &AppHandle, id: &str) {
    let store = app.state::<Store>();
    if let Some(dev) = id.strip_prefix("dev:") {
        let s = store.edit(|s| s.device = Some(dev.to_owned()));
        app.state::<Arc<A2dp>>().use_device(Some(dev.to_owned()));
        sync(app, &s);
    } else if let Some(v) = id.strip_prefix("alpha:").and_then(|v| v.parse::<u8>().ok()) {
        let s = store.edit(|s| s.transparency = v);
        push(app, &s);
        sync(app, &s);
    } else if let Some(key) = id.strip_prefix("color:") {
        let s = store.edit(|s| s.color = key.to_owned());
        push(app, &s);
        sync(app, &s);
    } else if id == "on_top" {
        let s = store.edit(|s| s.on_top = !s.on_top);
        if let Some(w) = app.get_webview_window("main") {
            let _ = w.set_always_on_top(s.on_top);
        }
        push(app, &s);
        sync(app, &s);
    } else if id == "rescan" {
        rescan(app);
    } else if id == "autostart" {
        // 以注册表里的真实状态为准，点一次翻转一次
        let want = !autostart_on(app);
        let result = if want { app.autolaunch().enable() } else { app.autolaunch().disable() };
        if let Err(error) = result {
            tracing::warn!(%error, "autostart toggle failed");
        }
        let real = autostart_on(app);
        if let Some(menus) = app.try_state::<Mutex<Menus>>() {
            let _ = menus.lock().unwrap().autostart.set_checked(real);
        }
        tracing::info!(enabled = real, "autostart");
    } else if id == "quit" {
        // 拖完窗口马上退出时，最后那个位置可能还没落盘
        store.flush();
        app.exit(0);
    } else if id == "show" {
        toggle_window(app);
    }
}

fn toggle_window(app: &AppHandle) {
    let Some(w) = app.get_webview_window("main") else { return };
    if w.is_visible().unwrap_or(false) {
        let _ = w.hide();
    } else {
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// 枚举手机会阻塞几百毫秒，放到工作线程里做，菜单不卡。
fn rescan(app: &AppHandle) {
    let app = app.clone();
    thread::spawn(move || {
        // 枚举用的是 WinRT，这个线程要先初始化 COM
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let list = a2dp::devices();
        tracing::info!(count = list.len(), "device scan");
        let device = app.state::<Store>().get().device;
        let menus = app.state::<Mutex<Menus>>();
        let m = menus.lock().unwrap();
        if let Ok(old) = m.devices.items() {
            for item in old {
                let _ = m.devices.remove(&item);
            }
        }
        if list.is_empty() {
            if let Ok(i) = MenuItem::new(&app, "（未找到已配对手机）", false, None::<&str>) {
                let _ = m.devices.append(&i);
            }
        }
        for (id, name) in &list {
            let checked = device.as_deref() == Some(id.as_str());
            match CheckMenuItem::with_id(&app, format!("dev:{id}"), name, true, checked, None::<&str>) {
                Ok(i) => {
                    let _ = m.devices.append(&i);
                }
                Err(e) => tracing::warn!(%e, "cannot add device item"),
            }
        }
        if let Ok(i) = PredefinedMenuItem::separator(&app) {
            let _ = m.devices.append(&i);
        }
        if let Ok(i) = MenuItem::with_id(&app, "rescan", "重新扫描", true, None::<&str>) {
            let _ = m.devices.append(&i);
        }
    });
}

/// 把勾选状态对齐到设置。
fn sync(app: &AppHandle, s: &Settings) {
    let menus = app.state::<Mutex<Menus>>();
    let m = menus.lock().unwrap();
    for (i, item) in m.levels.iter().enumerate() {
        let _ = item.set_checked(LEVELS[i] == s.transparency);
    }
    for (i, item) in m.colors.iter().enumerate() {
        let _ = item.set_checked(COLORS[i].0 == s.color);
    }
    let _ = m.on_top.set_checked(s.on_top);
    if let Ok(items) = m.devices.items() {
        for kind in items {
            if let Some(item) = kind.as_check_menuitem() {
                let want = s.device.as_deref().is_some_and(|d| item.id().0 == format!("dev:{d}"));
                let _ = item.set_checked(want);
            }
        }
    }
}

fn push(app: &AppHandle, s: &Settings) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.emit("settings", s);
    }
}

/// 图标跟着连接状态变：连着用主题的蓝紫，断开是深灰。
pub fn set_state(app: &AppHandle, active: bool) {
    if let Some(tray) = app.tray_by_id("main") {
        let _ = tray.set_icon(Some(icon(active)));
    }
}

/// 32×32 托盘图标：圆角玻璃块 + 电源符号，4×4 超采样磨一下边缘。
fn icon(active: bool) -> Image<'static> {
    const OUT: usize = 32;
    const SS: usize = 4;
    const N: usize = OUT * SS;

    let (top, bottom, ink) = if active {
        ([122.0, 158.0, 250.0], [168.0, 138.0, 250.0], [255.0, 255.0, 255.0])
    } else {
        ([78.0, 82.0, 96.0], [44.0, 46.0, 58.0], [214.0, 218.0, 232.0])
    };
    let n = N as f32;
    let (radius, half) = (n * 0.28, n * 0.043);
    let (cx, cy, ring) = (n * 0.5, n * 0.56, n * 0.235);

    let mut sum = vec![0f32; OUT * OUT * 4];
    for y in 0..N {
        for x in 0..N {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            // 圆角矩形的四个角
            let dx = (px - n * 0.5).abs() - (n * 0.5 - radius);
            let dy = (py - n * 0.5).abs() - (n * 0.5 - radius);
            if dx.max(0.0).powi(2) + dy.max(0.0).powi(2) > radius * radius {
                continue;
            }
            // 电源符号：顶部开口的圆环 + 竖条
            let (gx, gy) = (px - cx, py - cy);
            let d = (gx * gx + gy * gy).sqrt();
            let gap = gy < 0.0 && gx.abs() < ring * 0.46;
            let glyph = ((d - ring).abs() <= half && !gap)
                || (gx.abs() <= half && py >= cy - ring - half && py <= cy + half);
            let t = py / n;
            let k = ((y / SS) * OUT + x / SS) * 4;
            for i in 0..3 {
                let base = top[i] + (bottom[i] - top[i]) * t;
                sum[k + i] += if glyph { ink[i] } else { base };
            }
            sum[k + 3] += 1.0;
        }
    }

    let full = (SS * SS) as f32;
    let mut rgba = Vec::with_capacity(OUT * OUT * 4);
    for i in 0..OUT * OUT {
        let count = sum[i * 4 + 3];
        if count == 0.0 {
            rgba.extend_from_slice(&[0, 0, 0, 0]);
        } else {
            for c in 0..3 {
                rgba.push((sum[i * 4 + c] / count) as u8);
            }
            rgba.push((count / full * 255.0) as u8);
        }
    }
    Image::new_owned(rgba, OUT as u32, OUT as u32)
}
