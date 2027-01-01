use std::sync::Arc;

use tauri::{
    window::Color, AppHandle, Emitter, Manager, Theme, WebviewUrl, WebviewWindowBuilder,
    WindowEvent,
};

use crate::manager::{DeviceManager, ThemeMode};

pub(crate) fn hud_bg_for_light(is_light: bool) -> Color {
    if is_light {
        Color(248, 249, 251, 255)
    } else {
        Color(9, 10, 13, 255)
    }
}

fn resolve_hud_bg_color(app: &AppHandle, mode: ThemeMode) -> Color {
    let is_light = match mode {
        ThemeMode::Light => true,
        ThemeMode::Dark => false,
        ThemeMode::System => app
            .get_webview_window("main")
            .and_then(|w| w.theme().ok())
            .map(|t| t == Theme::Light)
            .unwrap_or(false),
    };
    hud_bg_for_light(is_light)
}

pub(crate) fn apply_native_window_theme(app: &AppHandle, mode: ThemeMode) {
    let tauri_theme = match mode {
        ThemeMode::System => None,
        ThemeMode::Light => Some(Theme::Light),
        ThemeMode::Dark => Some(Theme::Dark),
    };
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.set_theme(tauri_theme);
    }
    if let Some(hud) = app.get_webview_window("mini-hud") {
        let _ = hud.set_theme(tauri_theme);
        let _ = hud.set_background_color(Some(resolve_hud_bg_color(app, mode)));
    }
}

pub(crate) fn set_mini_hud_visible(app: &AppHandle, target: Option<bool>) -> Result<bool, String> {
    let current_theme = app
        .try_state::<Arc<DeviceManager>>()
        .map(|m| m.get_theme_mode())
        .unwrap_or(ThemeMode::System);

    if let Some(win) = app.get_webview_window("mini-hud") {
        let visible = win.is_visible().unwrap_or(false);
        let next = target.unwrap_or(!visible);
        if !next {
            win.hide().map_err(|e| format!("隐藏悬浮窗失败: {e}"))?;
            let _ = app.emit("mini-hud-state", false);
            return Ok(false);
        } else {
            apply_native_window_theme(app, current_theme);
            win.show().map_err(|e| format!("显示悬浮窗失败: {e}"))?;
            let _ = win.set_always_on_top(true);
            let _ = win.set_focus();
            let _ = app.emit("mini-hud-state", true);
            return Ok(true);
        }
    }

    if target == Some(false) {
        let _ = app.emit("mini-hud-state", false);
        return Ok(false);
    }

    let hud_bg = resolve_hud_bg_color(app, current_theme);
    let mut builder = WebviewWindowBuilder::new(app, "mini-hud", WebviewUrl::App("index.html".into()))
        .title("AX PP300S Mini HUD")
        .inner_size(368.0, 162.0)
        .resizable(false)
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(false)
        .background_color(hud_bg);

    builder = match current_theme {
        ThemeMode::Light => builder.theme(Some(Theme::Light)),
        ThemeMode::Dark => builder.theme(Some(Theme::Dark)),
        ThemeMode::System => builder.theme(None),
    };

    let hud = builder
        .build()
        .map_err(|e| format!("创建迷你悬浮窗失败: {e}"))?;

    let app_for_event = app.clone();
    let hud_for_event = hud.clone();
    hud.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            let _ = hud_for_event.hide();
            let _ = app_for_event.emit("mini-hud-state", false);
        }
    });

    let _ = app.emit("mini-hud-state", true);
    Ok(true)
}

#[tauri::command]
pub async fn toggle_mini_hud(app: AppHandle) -> Result<bool, String> {
    set_mini_hud_visible(&app, None)
}

#[tauri::command]
pub async fn hide_mini_hud(app: AppHandle) -> Result<(), String> {
    let _ = set_mini_hud_visible(&app, Some(false))?;
    Ok(())
}

#[tauri::command]
pub fn is_mini_hud_open(app: AppHandle) -> bool {
    app.get_webview_window("mini-hud")
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false)
}

#[tauri::command]
pub async fn toggle_fullscreen(app: AppHandle) -> Result<bool, String> {
    let win = app
        .get_webview_window("main")
        .ok_or_else(|| "未找到主窗口".to_string())?;
    let next = !win.is_fullscreen().unwrap_or(false);
    win.set_fullscreen(next)
        .map_err(|e| format!("切换全屏失败: {e}"))?;
    Ok(next)
}

#[tauri::command]
pub fn is_fullscreen(app: AppHandle) -> bool {
    app.get_webview_window("main")
        .and_then(|w| w.is_fullscreen().ok())
        .unwrap_or(false)
}
