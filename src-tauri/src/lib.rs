pub mod core;
pub mod platform;
pub mod tray;

use std::sync::Arc;
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WindowEvent, Wry};
use tauri_plugin_autostart::ManagerExt as AutostartExt;
use tauri_plugin_notification::NotificationExt;
use tokio::sync::mpsc;

use crate::core::arbiter::SwitchToSceneResult;
use crate::core::controller::{AppController, EvalEffect, EvalReason};
use crate::core::model::{AppSettings, AppStatePayload, AudioFlow, ProcessInfo, SceneRule, Scheme};
use crate::platform::BackendEvent;

struct ManagedController(Arc<AppController>);

fn publish_effect(app: &AppHandle<Wry>, effect: EvalEffect, force_ui: bool) -> AppStatePayload {
    if effect.state_changed || force_ui {
        if app.get_webview_window("main").is_some() {
            let _ = app.emit("state-updated", &effect.payload);
        }
    }
    if effect.state_changed {
        tray::refresh_tray(app, &effect.payload);
    }
    if let Some((title, body)) = effect.notification {
        let _ = app.notification().builder().title(title).body(body).show();
    }
    effect.payload
}

#[tauri::command]
async fn get_app_state(state: State<'_, ManagedController>) -> Result<AppStatePayload, String> {
    state.0.get_state().await
}

#[tauri::command]
async fn list_running_processes(state: State<'_, ManagedController>) -> Result<Vec<ProcessInfo>, String> {
    Ok(state.0.list_running_processes().await)
}

#[tauri::command]
async fn select_device(
    app: AppHandle,
    state: State<'_, ManagedController>,
    flow: AudioFlow,
    device_id: String,
) -> Result<AppStatePayload, String> {
    let effect = state.0.select_device_manually(flow, &device_id).await?;
    Ok(publish_effect(&app, effect, true))
}

#[tauri::command]
async fn activate_scheme(
    app: AppHandle,
    state: State<'_, ManagedController>,
    scheme_id: String,
) -> Result<AppStatePayload, String> {
    let effect = state.0.activate_scheme(&scheme_id).await?;
    Ok(publish_effect(&app, effect, true))
}

#[tauri::command]
async fn switch_to_scene_mode(
    app: AppHandle,
    state: State<'_, ManagedController>,
) -> Result<SwitchToSceneResult, String> {
    let (res, effect) = state.0.try_switch_to_scene_mode().await?;
    let _ = publish_effect(&app, effect, true);
    Ok(res)
}

#[tauri::command]
async fn save_schemes(
    app: AppHandle,
    state: State<'_, ManagedController>,
    schemes: Vec<Scheme>,
) -> Result<AppStatePayload, String> {
    let payload = state.0.save_schemes(schemes).await?;
    if app.get_webview_window("main").is_some() {
        let _ = app.emit("state-updated", &payload);
    }
    tray::refresh_tray(&app, &payload);
    Ok(payload)
}

#[tauri::command]
async fn save_scenes(
    app: AppHandle,
    state: State<'_, ManagedController>,
    scenes: Vec<SceneRule>,
) -> Result<AppStatePayload, String> {
    let effect = state.0.save_scenes(scenes).await?;
    Ok(publish_effect(&app, effect, true))
}

#[tauri::command]
async fn save_settings(
    app: AppHandle,
    state: State<'_, ManagedController>,
    settings: AppSettings,
) -> Result<AppStatePayload, String> {
    let autostart = app.autolaunch();
    if settings.launch_at_startup {
        let _ = autostart.enable();
    } else {
        let _ = autostart.disable();
    }
    let effect = state.0.save_settings(settings).await?;
    Ok(publish_effect(&app, effect, true))
}

fn spawn_event_loop(
    app: AppHandle<Wry>,
    controller: Arc<AppController>,
    mut rx: mpsc::UnboundedReceiver<BackendEvent>,
) {
    let wakeup = controller.wakeup_handle();
    tauri::async_runtime::spawn(async move {
        if let Ok(effect) = controller.evaluate_and_apply(EvalReason::Startup).await {
            let _ = publish_effect(&app, effect, false);
        }

        loop {
            let poll_needed = controller.needs_process_polling().await;
            let mut need_eval = false;
            let mut audio_changed = false;

            if poll_needed {
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_millis(2000)) => {
                        need_eval = true;
                    }
                    _ = wakeup.notified() => {}
                    maybe_ev = rx.recv() => {
                        let Some(ev) = maybe_ev else { break; };
                        match ev {
                            BackendEvent::AudioDevicesChanged => audio_changed = true,
                            BackendEvent::ForegroundChanged => need_eval = true,
                        }
                    }
                }
            } else {
                // Zero-polling idle wait: woken only by Win32 foreground hooks, CoreAudio events, or config changes.
                tokio::select! {
                    _ = wakeup.notified() => {}
                    maybe_ev = rx.recv() => {
                        let Some(ev) = maybe_ev else { break; };
                        match ev {
                            BackendEvent::AudioDevicesChanged => audio_changed = true,
                            BackendEvent::ForegroundChanged => need_eval = true,
                        }
                    }
                }
            }

            if need_eval || audio_changed {
                // Debounce rapid foreground flips / splash launchers (280ms).
                let sleep = tokio::time::sleep(Duration::from_millis(280));
                tokio::pin!(sleep);
                loop {
                    tokio::select! {
                        _ = &mut sleep => break,
                        more = rx.recv() => {
                            match more {
                                Some(BackendEvent::AudioDevicesChanged) => audio_changed = true,
                                Some(BackendEvent::ForegroundChanged) => need_eval = true,
                                None => break,
                            }
                        }
                    }
                }
            }

            if audio_changed {
                if let Ok(Some(payload)) = controller.on_audio_devices_changed().await {
                    if app.get_webview_window("main").is_some() {
                        let _ = app.emit("state-updated", &payload);
                    }
                    tray::refresh_tray(&app, &payload);
                }
            }

            if need_eval {
                if let Ok(effect) = controller.evaluate_and_apply(EvalReason::BackgroundEvent).await {
                    let _ = publish_effect(&app, effect, false);
                }
            }
        }
    });
}

pub fn run() {
    let start_minimized = std::env::args().any(|a| a == "--minimized");

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            tray::show_main_window(app);
        }))
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { .. } = event {
                let minimize = window
                    .try_state::<ManagedController>()
                    .map(|c| c.0.should_minimize_on_close())
                    .unwrap_or(true);
                if !minimize {
                    // Explicit quit when minimize-to-tray is disabled.
                    window.app_handle().exit(0);
                }
                // Otherwise allow WebView window destruction to reclaim WebView2 memory;
                // `RunEvent::ExitRequested` keeps the Rust tray daemon running.
            }
        })
        .on_menu_event(|app, event| {
            let id = event.id().as_ref().to_string();
            let app_handle = app.clone();
            if id == "show" {
                tray::show_main_window(&app_handle);
                return;
            }
            if id == "quit" {
                app_handle.exit(0);
                return;
            }
            let Some(managed) = app.try_state::<ManagedController>() else {
                return;
            };
            let ctrl = Arc::clone(&managed.0);
            if id == "switch_to_scene" {
                tauri::async_runtime::spawn(async move {
                    if let Ok((res, effect)) = ctrl.try_switch_to_scene_mode().await {
                        let _ = publish_effect(&app_handle, effect, true);
                        if !res.switched {
                            let _ = app_handle
                                .notification()
                                .builder()
                                .title("无法切回场景模式")
                                .body(res.message)
                                .show();
                        }
                    }
                });
            } else if let Some(scheme_id) = id.strip_prefix("scheme:") {
                let scheme_id = scheme_id.to_string();
                tauri::async_runtime::spawn(async move {
                    if let Ok(effect) = ctrl.activate_scheme(&scheme_id).await {
                        let _ = publish_effect(&app_handle, effect, true);
                    }
                });
            }
        })
        .setup(move |app| {
            #[cfg(windows)]
            let (audio_backend, proc_observer, proc_watcher_handle) = {
                let audio = Arc::new(platform::windows_audio::WindowsAudioBackend::new());
                let procs = Arc::new(platform::windows_process::WindowsProcessObserver::new());
                (
                    audio as Arc<dyn platform::AudioBackend>,
                    Arc::clone(&procs) as Arc<dyn platform::ProcessObserver>,
                    Some(procs),
                )
            };

            #[cfg(target_os = "macos")]
            let (audio_backend, proc_observer) = {
                (
                    Arc::new(platform::macos_stub::MacosAudioBackend)
                        as Arc<dyn platform::AudioBackend>,
                    Arc::new(platform::macos_stub::MacosProcessObserver)
                        as Arc<dyn platform::ProcessObserver>,
                )
            };

            let controller = Arc::new(AppController::new(audio_backend, proc_observer));
            app.manage(ManagedController(Arc::clone(&controller)));

            tray::setup_tray(app)?;
            if !start_minimized {
                tray::show_main_window(app.handle());
            }

            let (tx, rx) = mpsc::unbounded_channel::<BackendEvent>();
            #[cfg(windows)]
            {
                platform::windows_audio::spawn_audio_watcher(tx.clone());
                if let Some(procs) = proc_watcher_handle {
                    procs.spawn_foreground_watcher(tx.clone());
                }
            }

            spawn_event_loop(app.handle().clone(), controller, rx);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_app_state,
            list_running_processes,
            select_device,
            activate_scheme,
            switch_to_scene_mode,
            save_schemes,
            save_scenes,
            save_settings,
        ])
        .build(tauri::generate_context!())
        .expect("error while building audio-switcher");

    app.run(|_app_handle, event| {
        if let RunEvent::ExitRequested { api, code, .. } = event {
            if code.is_none() {
                api.prevent_exit();
            }
        }
    });
}
