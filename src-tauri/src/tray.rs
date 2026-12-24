use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, WebviewWindow, WebviewWindowBuilder, Wry};

use crate::core::model::AppStatePayload;

pub const TRAY_ID: &str = "main-tray";

fn apply_native_vibrancy(win: &WebviewWindow<Wry>) {
    #[cfg(target_os = "windows")]
    {
        if window_vibrancy::apply_mica(win, None).is_err() {
            let _ = window_vibrancy::apply_acrylic(win, None);
        }
    }
    #[cfg(target_os = "macos")]
    {
        let _ = window_vibrancy::apply_vibrancy(
            win,
            window_vibrancy::NSVisualEffectMaterial::Sidebar,
            None,
            Some(16.0),
        );
    }
}

pub fn show_main_window(app: &AppHandle<Wry>) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        return;
    }

    if let Some(cfg) = app.config().app.windows.first() {
        if let Ok(builder) = WebviewWindowBuilder::from_config(app, cfg) {
            if let Ok(win) = builder.build() {
                apply_native_vibrancy(&win);
                let _ = win.show();
                let _ = win.set_focus();
            }
        }
    }
}

pub fn build_tray_menu(
    app: &AppHandle<Wry>,
    payload: Option<&AppStatePayload>,
) -> tauri::Result<Menu<Wry>> {
    let show_item = MenuItem::with_id(app, "show", "打开 Audio Switcher", true, None::<&str>)?;
    let switch_scene_item =
        MenuItem::with_id(app, "switch_to_scene", "切回场景模式", true, None::<&str>)?;

    let (paused, notif_on, mic_muted) = payload
        .map(|s| {
            (
                s.config.settings.scenes_paused,
                s.config.settings.notifications_enabled,
                s.status.active_mic_muted,
            )
        })
        .unwrap_or((false, true, false));

    let pause_label = if paused {
        "▶ 恢复场景自动监听"
    } else {
        "⏸ 暂停场景自动监听"
    };
    let pause_item = MenuItem::with_id(app, "toggle_pause", pause_label, true, None::<&str>)?;
    let notif_label = if notif_on {
        "✓ 切换系统通知：开"
    } else {
        "   切换系统通知：关"
    };
    let notif_item = MenuItem::with_id(app, "toggle_notifications", notif_label, true, None::<&str>)?;
    let mic_label = if mic_muted {
        "🎙 取消静音麦克风"
    } else {
        "🔇 静音当前麦克风"
    };
    let mic_item = MenuItem::with_id(app, "toggle_mic_mute", mic_label, true, None::<&str>)?;

    let sep1 = PredefinedMenuItem::separator(app)?;
    let menu = Menu::new(app)?;
    menu.append(&show_item)?;
    menu.append(&switch_scene_item)?;
    menu.append(&pause_item)?;
    menu.append(&mic_item)?;
    menu.append(&notif_item)?;
    menu.append(&sep1)?;

    if let Some(state) = payload {
        for scheme in &state.config.schemes {
            let is_active = state.status.active_source_kind == "scheme"
                && state.status.active_source_id.as_deref() == Some(scheme.id.as_str());
            let label = if is_active {
                format!("● 方案：{}", scheme.name)
            } else {
                format!("   方案：{}", scheme.name)
            };
            let item = MenuItem::with_id(
                app,
                format!("scheme:{}", scheme.id),
                label,
                true,
                None::<&str>,
            )?;
            menu.append(&item)?;
        }
        let sep2 = PredefinedMenuItem::separator(app)?;
        menu.append(&sep2)?;
    }

    let quit_item = MenuItem::with_id(app, "quit", "退出程序", true, None::<&str>)?;
    menu.append(&quit_item)?;
    Ok(menu)
}

pub fn refresh_tray(app: &AppHandle<Wry>, payload: &AppStatePayload) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let mode_note = if payload.status.scenes_paused {
            " [已暂停场景]"
        } else if payload.status.remote_session_active && payload.config.settings.remote_guard_enabled {
            " [远程保护中]"
        } else {
            ""
        };
        let tip = format!(
            "Audio Switcher v{}{}\n{}\n输出: {}\n麦克风: {}{}",
            crate::core::updater::DISPLAY_VERSION,
            mode_note,
            payload.status.active_source_name,
            payload.status.current_output_name,
            payload.status.current_input_name,
            if payload.status.active_mic_muted {
                " (已静音)"
            } else {
                ""
            }
        );
        let _ = tray.set_tooltip(Some(tip));
        if let Ok(menu) = build_tray_menu(app, Some(payload)) {
            let _ = tray.set_menu(Some(menu));
        }
    }
}

pub fn setup_tray(app: &tauri::App) -> tauri::Result<()> {
    let menu = build_tray_menu(app.handle(), None)?;
    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .tooltip(format!(
            "Audio Switcher v{}",
            crate::core::updater::DISPLAY_VERSION
        ))
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }

    builder.build(app)?;
    Ok(())
}
