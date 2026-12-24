pub mod core;
pub mod platform;
pub mod tray;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WindowEvent, Wry};
use tauri_plugin_autostart::ManagerExt as AutostartExt;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use tauri_plugin_notification::NotificationExt;
use tokio::sync::{mpsc, Mutex};

use crate::core::arbiter::SwitchToSceneResult;
use crate::core::controller::{AppController, EvalEffect, EvalReason};
use crate::core::diagnostics::AudioDiagnosticsReport;
use crate::core::model::{AppSettings, AppStatePayload, AudioFlow, ProcessInfo, SceneRule, Scheme};
use crate::core::store::config_dir_path;
use crate::core::updater::{self, UpdateInfo};
use crate::platform::BackendEvent;

struct ManagedController(Arc<AppController>);

struct UpdateManager {
    cached: Mutex<Option<UpdateInfo>>,
    installing: AtomicBool,
}

impl UpdateManager {
    fn new() -> Self {
        Self {
            cached: Mutex::new(None),
            installing: AtomicBool::new(false),
        }
    }
}

struct ManagedUpdater(Arc<UpdateManager>);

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

fn sync_global_hotkeys(app: &AppHandle<Wry>, settings: &AppSettings) -> Result<(), String> {
    let gs = app.global_shortcut();
    gs.unregister_all()
        .map_err(|e| format!("清理旧快捷键失败: {e}"))?;

    if let Some(combo) = settings
        .hotkey_cycle_schemes
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        gs.on_shortcut(combo, |app, _shortcut, event| {
            if event.state() == ShortcutState::Pressed {
                let handle = app.clone();
                if let Some(managed) = handle.try_state::<ManagedController>() {
                    let ctrl = Arc::clone(&managed.0);
                    tauri::async_runtime::spawn(async move {
                        if let Ok(effect) = ctrl.cycle_next_scheme().await {
                            let _ = publish_effect(&handle, effect, true);
                        }
                    });
                }
            }
        })
        .map_err(|e| format!("注册「循环切换方案」快捷键 ({combo}) 失败: {e}"))?;
    }

    if let Some(combo) = settings
        .hotkey_switch_to_scene
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        gs.on_shortcut(combo, |app, _shortcut, event| {
            if event.state() == ShortcutState::Pressed {
                let handle = app.clone();
                if let Some(managed) = handle.try_state::<ManagedController>() {
                    let ctrl = Arc::clone(&managed.0);
                    tauri::async_runtime::spawn(async move {
                        if let Ok((res, effect)) = ctrl.try_switch_to_scene_mode().await {
                            let _ = publish_effect(&handle, effect, true);
                            if !res.switched {
                                let _ = handle
                                    .notification()
                                    .builder()
                                    .title("无法切回场景模式")
                                    .body(res.message)
                                    .show();
                            }
                        }
                    });
                }
            }
        })
        .map_err(|e| format!("注册「切回场景模式」快捷键 ({combo}) 失败: {e}"))?;
    }

    if let Some(combo) = settings
        .hotkey_toggle_mic_mute
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        gs.on_shortcut(combo, |app, _shortcut, event| {
            if event.state() == ShortcutState::Pressed {
                let handle = app.clone();
                if let Some(managed) = handle.try_state::<ManagedController>() {
                    let ctrl = Arc::clone(&managed.0);
                    tauri::async_runtime::spawn(async move {
                        if let Ok(effect) = ctrl.toggle_active_mic_mute().await {
                            let _ = publish_effect(&handle, effect, true);
                        }
                    });
                }
            }
        })
        .map_err(|e| format!("注册「静音麦克风」快捷键 ({combo}) 失败: {e}"))?;
    }

    Ok(())
}

#[tauri::command]
async fn get_app_state(state: State<'_, ManagedController>) -> Result<AppStatePayload, String> {
    state.0.get_state().await
}

#[tauri::command]
async fn run_port_diagnostics(
    state: State<'_, ManagedController>,
) -> Result<AudioDiagnosticsReport, String> {
    state.0.run_port_diagnostics().await
}

#[tauri::command]
async fn list_running_processes(
    state: State<'_, ManagedController>,
) -> Result<Vec<ProcessInfo>, String> {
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
async fn set_device_volume(
    app: AppHandle,
    state: State<'_, ManagedController>,
    device_id: String,
    volume_percent: u8,
) -> Result<AppStatePayload, String> {
    let payload = state.0.set_device_volume(&device_id, volume_percent).await?;
    if app.get_webview_window("main").is_some() {
        let _ = app.emit("state-updated", &payload);
    }
    Ok(payload)
}

#[tauri::command]
async fn toggle_active_mic_mute(
    app: AppHandle,
    state: State<'_, ManagedController>,
) -> Result<AppStatePayload, String> {
    let effect = state.0.toggle_active_mic_mute().await?;
    Ok(publish_effect(&app, effect, true))
}

#[tauri::command]
async fn activate_scheme(
    app: AppHandle,
    state: State<'_, ManagedController>,
    scheme_id: String,
) -> Result<AppStatePayload, String> {
    let effect = state
        .0
        .activate_scheme_with_trigger(&scheme_id, "ui")
        .await?;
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
    sync_global_hotkeys(&app, &settings)?;
    let autostart = app.autolaunch();
    if settings.launch_at_startup {
        let _ = autostart.enable();
    } else {
        let _ = autostart.disable();
    }
    let effect = state.0.save_settings(settings).await?;
    Ok(publish_effect(&app, effect, true))
}

#[tauri::command]
async fn open_config_dir() -> Result<(), String> {
    let dir = config_dir_path();
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建配置目录失败: {e}"))?;
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer.exe")
            .arg(&dir)
            .spawn()
            .map_err(|e| format!("打开目录失败: {e}"))?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&dir)
            .spawn()
            .map_err(|e| format!("打开目录失败: {e}"))?;
    }
    Ok(())
}

#[tauri::command]
async fn export_config_file(
    state: State<'_, ManagedController>,
    path: String,
) -> Result<(), String> {
    state.0.export_config(&PathBuf::from(path)).await
}

#[tauri::command]
async fn import_config_file(
    app: AppHandle,
    state: State<'_, ManagedController>,
    path: String,
) -> Result<AppStatePayload, String> {
    let effect = state.0.import_config(&PathBuf::from(path)).await?;
    let _ = sync_global_hotkeys(&app, &effect.payload.config.settings);
    Ok(publish_effect(&app, effect, true))
}

#[tauri::command]
fn get_app_version() -> String {
    updater::DISPLAY_VERSION.to_string()
}

#[tauri::command]
async fn get_cached_update(
    updater_state: State<'_, ManagedUpdater>,
) -> Result<Option<UpdateInfo>, String> {
    Ok(updater_state.0.cached.lock().await.clone())
}

#[tauri::command]
async fn check_for_updates(
    app: AppHandle,
    updater_state: State<'_, ManagedUpdater>,
) -> Result<UpdateInfo, String> {
    let info = updater::check_for_updates().await?;
    *updater_state.0.cached.lock().await = Some(info.clone());
    if info.has_update && app.get_webview_window("main").is_some() {
        let _ = app.emit("update-available", &info);
    }
    Ok(info)
}

#[tauri::command]
async fn install_update(
    app: AppHandle,
    updater_state: State<'_, ManagedUpdater>,
    prefer_installer: Option<bool>,
) -> Result<(), String> {
    if updater_state
        .0
        .installing
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err("正在下载或安装更新，请勿重复操作".to_string());
    }

    let cached_info = updater_state.0.cached.lock().await.clone();
    let info = match cached_info {
        Some(i) if i.has_update => i,
        _ => match updater::check_for_updates().await {
            Ok(fresh) => {
                *updater_state.0.cached.lock().await = Some(fresh.clone());
                fresh
            }
            Err(err) => {
                updater_state.0.installing.store(false, Ordering::SeqCst);
                return Err(err);
            }
        },
    };

    let progress_app = app.clone();
    let res = updater::download_and_install_update(&info, prefer_installer, move |progress| {
        if progress_app.get_webview_window("main").is_some() {
            let _ = progress_app.emit("update-progress", &progress);
        }
    })
    .await;

    if let Err(err) = res {
        updater_state.0.installing.store(false, Ordering::SeqCst);
        return Err(err);
    }

    let exit_handle = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(450)).await;
        exit_handle.exit(0);
    });
    Ok(())
}

#[tauri::command]
fn open_release_page(url: Option<String>) -> Result<(), String> {
    updater::open_release_url(url.as_deref().unwrap_or(updater::RELEASES_PAGE_URL))
}

fn spawn_startup_update_check(
    app: AppHandle<Wry>,
    controller: Arc<AppController>,
    updater_mgr: Arc<UpdateManager>,
) {
    tauri::async_runtime::spawn(async move {
        // Delay once so startup & audio device readiness stay instantaneous, then exit cleanly (0 idle overhead).
        tokio::time::sleep(Duration::from_secs(8)).await;
        if !controller.should_auto_check_updates().await {
            return;
        }
        let Ok(info) = updater::check_for_updates().await else {
            return;
        };
        if !info.has_update {
            return;
        }
        *updater_mgr.cached.lock().await = Some(info.clone());
        if app.get_webview_window("main").is_some() {
            let _ = app.emit("update-available", &info);
        }
        if controller.notifications_enabled().await {
            let _ = app
                .notification()
                .builder()
                .title(format!("发现新版本 v{}", info.latest_version))
                .body("打开「设置 → 软件更新」即可一键下载更新")
                .show();
        }
    });
}

fn spawn_event_loop(
    app: AppHandle<Wry>,
    controller: Arc<AppController>,
    mut rx: mpsc::UnboundedReceiver<BackendEvent>,
) {
    let wakeup = controller.wakeup_handle();
    tauri::async_runtime::spawn(async move {
        if let Ok(effect) = controller.evaluate_and_apply(EvalReason::Startup).await {
            let _ = sync_global_hotkeys(&app, &effect.payload.config.settings);
            let _ = publish_effect(&app, effect, false);
        }

        loop {
            let poll_interval = controller.next_poll_interval().await;
            let mut need_eval = false;
            let mut audio_changed = false;

            if let Some(interval) = poll_interval {
                tokio::select! {
                    _ = tokio::time::sleep(interval) => {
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
                if let Ok((maybe_payload, should_reeval)) =
                    controller.on_audio_devices_changed().await
                {
                    if let Some(payload) = maybe_payload {
                        if app.get_webview_window("main").is_some() {
                            let _ = app.emit("state-updated", &payload);
                        }
                        tray::refresh_tray(&app, &payload);
                    }
                    if should_reeval {
                        need_eval = true;
                    }
                }
            }

            if need_eval {
                if let Ok(effect) = controller.evaluate_and_apply(EvalReason::BackgroundEvent).await
                {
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
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_notification::init())
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { .. } = event {
                let minimize = window
                    .try_state::<ManagedController>()
                    .map(|c| c.0.should_minimize_on_close())
                    .unwrap_or(true);
                if !minimize {
                    window.app_handle().exit(0);
                }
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
            } else if id == "toggle_pause" {
                tauri::async_runtime::spawn(async move {
                    if let Ok(effect) = ctrl.toggle_scenes_paused().await {
                        let _ = publish_effect(&app_handle, effect, true);
                    }
                });
            } else if id == "toggle_notifications" {
                tauri::async_runtime::spawn(async move {
                    if let Ok(effect) = ctrl.toggle_notifications().await {
                        let _ = publish_effect(&app_handle, effect, true);
                    }
                });
            } else if id == "toggle_mic_mute" {
                tauri::async_runtime::spawn(async move {
                    if let Ok(effect) = ctrl.toggle_active_mic_mute().await {
                        let _ = publish_effect(&app_handle, effect, true);
                    }
                });
            } else if let Some(scheme_id) = id.strip_prefix("scheme:") {
                let scheme_id = scheme_id.to_string();
                tauri::async_runtime::spawn(async move {
                    if let Ok(effect) = ctrl.activate_scheme_with_trigger(&scheme_id, "tray").await {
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
            let updater_mgr = Arc::new(UpdateManager::new());
            crate::core::logger::log_line(
                "APP",
                &format!(
                    "startup version={} install={:?} minimized={start_minimized}",
                    updater::DISPLAY_VERSION,
                    updater::detect_install_kind()
                ),
            );
            app.manage(ManagedController(Arc::clone(&controller)));
            app.manage(ManagedUpdater(Arc::clone(&updater_mgr)));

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

            spawn_event_loop(app.handle().clone(), Arc::clone(&controller), rx);
            spawn_startup_update_check(app.handle().clone(), controller, updater_mgr);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_app_state,
            run_port_diagnostics,
            list_running_processes,
            select_device,
            set_device_volume,
            toggle_active_mic_mute,
            activate_scheme,
            switch_to_scene_mode,
            save_schemes,
            save_scenes,
            save_settings,
            open_config_dir,
            export_config_file,
            import_config_file,
            get_app_version,
            get_cached_update,
            check_for_updates,
            install_update,
            open_release_page,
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
