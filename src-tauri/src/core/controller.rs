use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::{Mutex, Notify};

use crate::core::arbiter::{
    evaluate_arbiter, evaluate_matching_scenes, pick_winning_scene, resolve_device, ActiveSource,
    SwitchToSceneResult,
};
use crate::core::model::{
    AppSettings, AppStatePayload, AudioFlow, AudioSnapshot, EffectiveStatus, PersistedConfig,
    ProcessInfo, RuntimeMode, SceneRule, SceneTriggerMode, Scheme,
};
use crate::core::store::{load_or_init_config, save_config};
use crate::platform::{AudioBackend, ProcessObserver};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvalReason {
    BackgroundEvent,
    Startup,
    ExplicitSchemeClick,
    ManualSceneSwitchBack,
    ConfigChanged,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct StateSignature {
    runtime_mode: RuntimeMode,
    source: ActiveSource,
    source_name: String,
    matched_scenes: Vec<String>,
    audio: AudioSnapshot,
    schemes: Vec<Scheme>,
    scenes: Vec<SceneRule>,
    default_scheme_id: String,
}

pub struct AppController {
    audio: Arc<dyn AudioBackend>,
    processes: Arc<dyn ProcessObserver>,
    persist_to_disk: bool,
    minimize_on_close: AtomicBool,
    loop_wakeup: Arc<Notify>,
    inner: Mutex<ControllerInner>,
}

struct ControllerInner {
    config: PersistedConfig,
    runtime_mode: RuntimeMode,
    was_in_scene: bool,
    activation_seq: HashMap<String, u64>,
    seq_counter: u64,
    last_audio: AudioSnapshot,
    last_source: ActiveSource,
    last_source_name: String,
    last_matched_scenes: Vec<String>,
    last_signature: Option<StateSignature>,
}

pub struct EvalEffect {
    pub payload: AppStatePayload,
    pub state_changed: bool,
    pub notification: Option<(String, String)>,
}

impl AppController {
    pub fn new(audio: Arc<dyn AudioBackend>, processes: Arc<dyn ProcessObserver>) -> Self {
        let initial_audio = audio.list_devices().unwrap_or_default();
        let config = load_or_init_config(&initial_audio);
        Self::from_parts(audio, processes, initial_audio, config, true)
    }

    #[cfg(test)]
    pub fn new_in_memory(
        audio: Arc<dyn AudioBackend>,
        processes: Arc<dyn ProcessObserver>,
        config: PersistedConfig,
    ) -> Self {
        let initial_audio = audio.list_devices().unwrap_or_default();
        Self::from_parts(audio, processes, initial_audio, config, false)
    }

    fn from_parts(
        audio: Arc<dyn AudioBackend>,
        processes: Arc<dyn ProcessObserver>,
        initial_audio: AudioSnapshot,
        config: PersistedConfig,
        persist_to_disk: bool,
    ) -> Self {
        let default_id = config.settings.default_scheme_id.clone();
        let default_name = config
            .schemes
            .iter()
            .find(|s| s.id == default_id)
            .map(|s| s.name.clone())
            .unwrap_or_else(|| "默认方案".into());
        let minimize_flag = AtomicBool::new(config.settings.minimize_to_tray_on_close);

        Self {
            audio,
            processes,
            persist_to_disk,
            minimize_on_close: minimize_flag,
            loop_wakeup: Arc::new(Notify::new()),
            inner: Mutex::new(ControllerInner {
                config,
                runtime_mode: RuntimeMode::Auto,
                was_in_scene: false,
                activation_seq: HashMap::new(),
                seq_counter: 0,
                last_audio: initial_audio,
                last_source: ActiveSource::Scheme(default_id),
                last_source_name: default_name,
                last_matched_scenes: Vec::new(),
                last_signature: None,
            }),
        }
    }

    pub fn wakeup_handle(&self) -> Arc<Notify> {
        Arc::clone(&self.loop_wakeup)
    }

    pub fn should_minimize_on_close(&self) -> bool {
        self.minimize_on_close.load(Ordering::Relaxed)
    }

    pub async fn needs_process_polling(&self) -> bool {
        let guard = self.inner.lock().await;
        Self::polling_needed(&guard.config, &guard.runtime_mode)
    }

    fn polling_needed(config: &PersistedConfig, mode: &RuntimeMode) -> bool {
        matches!(mode, RuntimeMode::ManualOverride { .. })
            || config.scenes.iter().any(|s| {
                s.enabled
                    && !s.process_names.is_empty()
                    && s.trigger_mode == SceneTriggerMode::ProcessRunning
            })
    }

    fn scan_flags(config: &PersistedConfig, mode: &RuntimeMode) -> (bool, bool) {
        let need_scan = Self::polling_needed(config, mode);
        let need_paths = config.scenes.iter().any(|s| {
            s.enabled
                && s.process_names
                    .iter()
                    .any(|p| p.contains('\\') || p.contains('/'))
        });
        (need_scan, need_paths)
    }

    pub async fn get_state(&self) -> Result<AppStatePayload, String> {
        let audio = self.audio.list_devices()?;
        let mut guard = self.inner.lock().await;
        guard.last_audio = audio;
        Ok(Self::build_payload(&guard))
    }

    /// Refreshes cached audio snapshot only when IMMNotificationClient reports an OS change.
    pub async fn on_audio_devices_changed(&self) -> Result<Option<AppStatePayload>, String> {
        let fresh = self.audio.list_devices()?;
        let mut guard = self.inner.lock().await;
        if guard.last_audio == fresh {
            return Ok(None);
        }
        guard.last_audio = fresh;
        Self::mark_signature(&mut guard);
        Ok(Some(Self::build_payload(&guard)))
    }

    pub async fn list_running_processes(&self) -> Vec<ProcessInfo> {
        let mut procs = self.processes.list_for_picker();
        procs.sort_by(|a, b| {
            b.window_title
                .is_some()
                .cmp(&a.window_title.is_some())
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        procs
    }

    pub async fn evaluate_and_apply(&self, reason: EvalReason) -> Result<EvalEffect, String> {
        let (need_scan, need_paths, cached_audio, idle_skip) = {
            let guard = self.inner.lock().await;
            let has_enabled_scenes = guard
                .config
                .scenes
                .iter()
                .any(|s| s.enabled && !s.process_names.is_empty());
            let skip = reason == EvalReason::BackgroundEvent
                && !has_enabled_scenes
                && guard.runtime_mode == RuntimeMode::Auto
                && !guard.was_in_scene;
            let (scan, paths) = Self::scan_flags(&guard.config, &guard.runtime_mode);
            (scan, paths, guard.last_audio.clone(), skip)
        };

        if idle_skip {
            let guard = self.inner.lock().await;
            return Ok(EvalEffect {
                payload: Self::build_payload(&guard),
                state_changed: false,
                notification: None,
            });
        }

        let mut audio = match reason {
            EvalReason::Startup => self.audio.list_devices()?,
            _ => cached_audio,
        };
        let procs = self.processes.snapshot_for_eval(need_scan, need_paths);

        let mut guard = self.inner.lock().await;
        let g = &mut *guard;
        let outcome = evaluate_arbiter(
            &g.config,
            &g.runtime_mode,
            &audio,
            &procs,
            &mut g.activation_seq,
            &mut g.seq_counter,
        );

        let is_scene_now = matches!(outcome.source, ActiveSource::Scene(_));
        let should_apply_endpoints = match reason {
            EvalReason::ExplicitSchemeClick | EvalReason::ManualSceneSwitchBack => true,
            EvalReason::Startup | EvalReason::ConfigChanged | EvalReason::BackgroundEvent => {
                is_scene_now || g.was_in_scene
            }
        };

        let mut changed_audio = false;
        if should_apply_endpoints {
            if let Some(ref out_id) = outcome.target_output_id {
                let already_ok = audio.speakers.iter().any(|d| {
                    &d.id == out_id && d.is_default && (!outcome.sync_comm_role || d.is_comm_default)
                });
                if !already_ok {
                    self.audio
                        .set_default_device(AudioFlow::Render, out_id, outcome.sync_comm_role)?;
                    changed_audio = true;
                }
            }
            if let Some(ref in_id) = outcome.target_input_id {
                let already_ok = audio.microphones.iter().any(|d| {
                    &d.id == in_id && d.is_default && (!outcome.sync_comm_role || d.is_comm_default)
                });
                if !already_ok {
                    self.audio
                        .set_default_device(AudioFlow::Capture, in_id, outcome.sync_comm_role)?;
                    changed_audio = true;
                }
            }
            if changed_audio {
                if let Ok(refreshed) = self.audio.list_devices() {
                    audio = refreshed;
                }
            }
        }

        let source_changed = g.last_source != outcome.source;
        g.runtime_mode = outcome.runtime_mode.clone();
        g.config.active_scheme_id = outcome.active_scheme_id.clone();
        g.was_in_scene = is_scene_now;
        g.last_matched_scenes = outcome.matched_scene_ids.clone();
        if should_apply_endpoints || is_scene_now {
            g.last_source = outcome.source.clone();
            g.last_source_name = outcome.source_name.clone();
        }
        g.last_audio = audio;

        let state_changed = Self::mark_signature(g);

        let notification = if g.config.settings.notifications_enabled
            && (changed_audio || (source_changed && is_scene_now))
            && reason != EvalReason::Startup
        {
            let title = match &outcome.source {
                ActiveSource::Scene(_) => format!("已切换至场景：{}", outcome.source_name),
                ActiveSource::Scheme(_) => format!("已切换至方案：{}", outcome.source_name),
            };
            let body = format!(
                "输出：{} | 麦克风：{}",
                outcome
                    .target_output_name
                    .as_deref()
                    .unwrap_or("保持当前"),
                outcome.target_input_name.as_deref().unwrap_or("保持当前")
            );
            Some((title, body))
        } else {
            None
        };

        Ok(EvalEffect {
            payload: Self::build_payload(g),
            state_changed,
            notification,
        })
    }

    pub async fn select_device_manually(
        &self,
        flow: AudioFlow,
        device_id: &str,
    ) -> Result<EvalEffect, String> {
        self.audio.set_default_device(flow, device_id, true)?;
        let audio = self.audio.list_devices()?;

        let (need_scan, need_paths) = {
            let guard = self.inner.lock().await;
            Self::scan_flags(&guard.config, &guard.runtime_mode)
        };
        let procs = self.processes.snapshot_for_eval(need_scan, need_paths);

        let mut guard = self.inner.lock().await;
        let matched = evaluate_matching_scenes(&guard.config.scenes, &procs);
        let matched_ids: Vec<String> = matched.iter().map(|(r, _)| r.id.clone()).collect();
        if !matched_ids.is_empty() {
            let active_id = guard.config.active_scheme_id.clone();
            guard.runtime_mode = RuntimeMode::ManualOverride {
                scheme_id: active_id,
                suppressed_scene_ids: matched_ids.clone(),
            };
            self.loop_wakeup.notify_one();
        }
        guard.was_in_scene = false;
        guard.last_matched_scenes = matched_ids;
        guard.last_audio = audio;

        let dev_name = match flow {
            AudioFlow::Render => guard
                .last_audio
                .speakers
                .iter()
                .find(|d| d.id == device_id)
                .map(|d| d.name.clone()),
            AudioFlow::Capture => guard
                .last_audio
                .microphones
                .iter()
                .find(|d| d.id == device_id)
                .map(|d| d.name.clone()),
        }
        .unwrap_or_else(|| "已选设备".into());

        guard.last_source_name = format!("手动设备：{dev_name}");
        let state_changed = Self::mark_signature(&mut guard);

        let notification = if guard.config.settings.notifications_enabled {
            let label = match flow {
                AudioFlow::Render => "已切换扬声器",
                AudioFlow::Capture => "已切换麦克风",
            };
            Some((label.to_string(), dev_name))
        } else {
            None
        };

        Ok(EvalEffect {
            payload: Self::build_payload(&guard),
            state_changed,
            notification,
        })
    }

    pub async fn activate_scheme(&self, scheme_id: &str) -> Result<EvalEffect, String> {
        let audio = self.audio.list_devices()?;
        let (need_scan, need_paths) = {
            let guard = self.inner.lock().await;
            Self::scan_flags(&guard.config, &guard.runtime_mode)
        };
        let procs = self.processes.snapshot_for_eval(need_scan, need_paths);

        let mut guard = self.inner.lock().await;
        let scheme = guard
            .config
            .schemes
            .iter()
            .find(|s| s.id == scheme_id)
            .cloned()
            .ok_or_else(|| format!("未找到方案: {scheme_id}"))?;

        let matched = evaluate_matching_scenes(&guard.config.scenes, &procs);
        let matched_ids: Vec<String> = matched.iter().map(|(r, _)| r.id.clone()).collect();

        if !matched_ids.is_empty() {
            guard.runtime_mode = RuntimeMode::ManualOverride {
                scheme_id: scheme.id.clone(),
                suppressed_scene_ids: matched_ids.clone(),
            };
            self.loop_wakeup.notify_one();
        } else {
            guard.runtime_mode = RuntimeMode::Auto;
        }
        guard.config.active_scheme_id = scheme.id.clone();
        guard.was_in_scene = false;
        guard.last_matched_scenes = matched_ids;
        guard.last_source = ActiveSource::Scheme(scheme.id.clone());
        guard.last_source_name = scheme.name.clone();
        if self.persist_to_disk {
            let _ = save_config(&guard.config);
        }

        let out_dev = resolve_device(&audio.speakers, scheme.output_key.as_deref()).cloned();
        let in_dev = resolve_device(&audio.microphones, scheme.input_key.as_deref()).cloned();
        drop(guard);

        if let Some(ref d) = out_dev {
            self.audio
                .set_default_device(AudioFlow::Render, &d.id, scheme.sync_comm_role)?;
        }
        if let Some(ref d) = in_dev {
            self.audio
                .set_default_device(AudioFlow::Capture, &d.id, scheme.sync_comm_role)?;
        }

        let refreshed = self.audio.list_devices()?;
        let mut guard = self.inner.lock().await;
        guard.last_audio = refreshed;
        let state_changed = Self::mark_signature(&mut guard);

        let notification = if guard.config.settings.notifications_enabled {
            Some((
                format!("已切换至方案：{}", scheme.name),
                format!(
                    "输出：{} | 麦克风：{}",
                    out_dev.as_ref().map(|d| d.name.as_str()).unwrap_or("保持当前"),
                    in_dev.as_ref().map(|d| d.name.as_str()).unwrap_or("保持当前")
                ),
            ))
        } else {
            None
        };

        Ok(EvalEffect {
            payload: Self::build_payload(&guard),
            state_changed,
            notification,
        })
    }

    pub async fn try_switch_to_scene_mode(&self) -> Result<(SwitchToSceneResult, EvalEffect), String> {
        let (need_scan, need_paths) = {
            let guard = self.inner.lock().await;
            Self::scan_flags(&guard.config, &guard.runtime_mode)
        };
        let procs = self.processes.snapshot_for_eval(need_scan, need_paths);

        {
            let mut guard = self.inner.lock().await;
            let matched = evaluate_matching_scenes(&guard.config.scenes, &procs);
            let winner = pick_winning_scene(
                &matched,
                guard.config.settings.scene_conflict_policy,
                &guard.activation_seq,
            );
            if winner.is_none() {
                guard.runtime_mode = RuntimeMode::Auto;
                guard.last_matched_scenes.clear();
                let state_changed = Self::mark_signature(&mut guard);
                self.loop_wakeup.notify_one();
                let payload = Self::build_payload(&guard);
                return Ok((
                    SwitchToSceneResult {
                        switched: false,
                        scene_name: None,
                        message: "当前没有满足触发条件的场景模式（对应进程未启动或窗口未位于前台）"
                            .into(),
                    },
                    EvalEffect {
                        payload,
                        state_changed,
                        notification: None,
                    },
                ));
            }
            guard.runtime_mode = RuntimeMode::Auto;
        }

        let effect = self
            .evaluate_and_apply(EvalReason::ManualSceneSwitchBack)
            .await?;
        self.loop_wakeup.notify_one();
        let scene_name = effect.payload.status.active_source_name.clone();
        Ok((
            SwitchToSceneResult {
                switched: true,
                scene_name: Some(scene_name.clone()),
                message: format!("已切回场景模式：{scene_name}"),
            },
            effect,
        ))
    }

    pub async fn save_schemes(&self, schemes: Vec<Scheme>) -> Result<AppStatePayload, String> {
        if schemes.is_empty() {
            return Err("至少需要保留一个方案".into());
        }
        let mut guard = self.inner.lock().await;
        guard.config.schemes = schemes;
        if !guard
            .config
            .schemes
            .iter()
            .any(|s| s.id == guard.config.settings.default_scheme_id)
        {
            guard.config.settings.default_scheme_id = guard.config.schemes[0].id.clone();
        }
        if !guard
            .config
            .schemes
            .iter()
            .any(|s| s.id == guard.config.active_scheme_id)
        {
            guard.config.active_scheme_id = guard.config.settings.default_scheme_id.clone();
        }
        if self.persist_to_disk {
            save_config(&guard.config)?;
        }
        Self::mark_signature(&mut guard);
        Ok(Self::build_payload(&guard))
    }

    pub async fn save_scenes(&self, scenes: Vec<SceneRule>) -> Result<EvalEffect, String> {
        {
            let mut guard = self.inner.lock().await;
            guard.config.scenes = scenes;
            if self.persist_to_disk {
                save_config(&guard.config)?;
            }
        }
        self.loop_wakeup.notify_one();
        self.evaluate_and_apply(EvalReason::ConfigChanged).await
    }

    pub async fn save_settings(&self, settings: AppSettings) -> Result<EvalEffect, String> {
        self.minimize_on_close
            .store(settings.minimize_to_tray_on_close, Ordering::Relaxed);
        {
            let mut guard = self.inner.lock().await;
            guard.config.settings = settings;
            if self.persist_to_disk {
                save_config(&guard.config)?;
            }
        }
        self.loop_wakeup.notify_one();
        self.evaluate_and_apply(EvalReason::ConfigChanged).await
    }

    fn mark_signature(guard: &mut ControllerInner) -> bool {
        let next = StateSignature {
            runtime_mode: guard.runtime_mode.clone(),
            source: guard.last_source.clone(),
            source_name: guard.last_source_name.clone(),
            matched_scenes: guard.last_matched_scenes.clone(),
            audio: guard.last_audio.clone(),
            schemes: guard.config.schemes.clone(),
            scenes: guard.config.scenes.clone(),
            default_scheme_id: guard.config.settings.default_scheme_id.clone(),
        };
        let changed = guard.last_signature.as_ref() != Some(&next);
        guard.last_signature = Some(next);
        changed
    }

    fn build_payload(guard: &ControllerInner) -> AppStatePayload {
        let current_output_name = guard
            .last_audio
            .speakers
            .iter()
            .find(|d| d.is_default)
            .map(|d| d.name.clone())
            .unwrap_or_else(|| "未检测到输出设备".into());
        let current_input_name = guard
            .last_audio
            .microphones
            .iter()
            .find(|d| d.is_default)
            .map(|d| d.name.clone())
            .unwrap_or_else(|| "未检测到输入设备".into());

        let (active_source_kind, active_source_id) = match &guard.last_source {
            ActiveSource::Scene(id) => ("scene".to_string(), Some(id.clone())),
            ActiveSource::Scheme(id) => ("scheme".to_string(), Some(id.clone())),
        };

        AppStatePayload {
            audio: guard.last_audio.clone(),
            config: guard.config.clone(),
            status: EffectiveStatus {
                mode: guard.runtime_mode.clone(),
                active_source_kind,
                active_source_id,
                active_source_name: guard.last_source_name.clone(),
                matched_scene_ids: guard.last_matched_scenes.clone(),
                current_output_name,
                current_input_name,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::model::AudioDevice;
    use crate::platform::ProcessSnapshot;

    struct MockAudio {
        snapshot: std::sync::Mutex<AudioSnapshot>,
    }

    impl AudioBackend for MockAudio {
        fn list_devices(&self) -> Result<AudioSnapshot, String> {
            Ok(self.snapshot.lock().unwrap().clone())
        }

        fn set_default_device(
            &self,
            flow: AudioFlow,
            device_id: &str,
            include_comm: bool,
        ) -> Result<(), String> {
            let mut guard = self.snapshot.lock().unwrap();
            let list = match flow {
                AudioFlow::Render => &mut guard.speakers,
                AudioFlow::Capture => &mut guard.microphones,
            };
            for d in list.iter_mut() {
                d.is_default = d.id == device_id;
                if include_comm {
                    d.is_comm_default = d.id == device_id;
                }
            }
            crate::platform::sort_devices_default_first(list);
            Ok(())
        }
    }

    struct MockProcs {
        snapshot: std::sync::Mutex<ProcessSnapshot>,
    }

    impl ProcessObserver for MockProcs {
        fn snapshot_for_eval(&self, _need_process_scan: bool, _need_full_paths: bool) -> ProcessSnapshot {
            self.snapshot.lock().unwrap().clone()
        }

        fn list_for_picker(&self) -> Vec<ProcessInfo> {
            self.snapshot.lock().unwrap().running_processes.clone()
        }
    }

    fn setup_controller() -> (AppController, Arc<MockProcs>) {
        let audio = Arc::new(MockAudio {
            snapshot: std::sync::Mutex::new(AudioSnapshot {
                speakers: vec![
                    AudioDevice {
                        id: "spk-1".into(),
                        hardware_key: "USB\\VID_35BB&PID_B001".into(),
                        name: "Speaker".into(),
                        flow: AudioFlow::Render,
                        is_default: true,
                        is_comm_default: true,
                        is_virtual: false,
                    },
                    AudioDevice {
                        id: "hs-1".into(),
                        hardware_key: "USB\\VID_2D99&PID_0028".into(),
                        name: "Headset".into(),
                        flow: AudioFlow::Render,
                        is_default: false,
                        is_comm_default: false,
                        is_virtual: false,
                    },
                ],
                microphones: vec![
                    AudioDevice {
                        id: "mic-1".into(),
                        hardware_key: "USB\\VID_35BB&PID_B001".into(),
                        name: "Speaker Mic".into(),
                        flow: AudioFlow::Capture,
                        is_default: true,
                        is_comm_default: true,
                        is_virtual: false,
                    },
                    AudioDevice {
                        id: "mic-2".into(),
                        hardware_key: "USB\\VID_2D99&PID_0028".into(),
                        name: "Headset Mic".into(),
                        flow: AudioFlow::Capture,
                        is_default: false,
                        is_comm_default: false,
                        is_virtual: false,
                    },
                ],
            }),
        });
        let procs = Arc::new(MockProcs {
            snapshot: std::sync::Mutex::new(ProcessSnapshot {
                running_processes: vec![],
                effective_foreground_pid: None,
                effective_foreground_name: None,
            }),
        });
        let init_snap = audio.list_devices().unwrap();
        let cfg = crate::core::store::default_config(&init_snap);
        let ctrl = AppController::new_in_memory(audio, procs.clone(), cfg);
        (ctrl, procs)
    }

    #[tokio::test]
    async fn manual_override_and_switch_back_verifies_scene_condition() {
        let (ctrl, procs) = setup_controller();
        ctrl.save_schemes(vec![
            Scheme {
                id: "builtin-speaker".into(),
                name: "日常音响".into(),
                is_builtin: true,
                output_key: Some("USB\\VID_35BB&PID_B001".into()),
                input_key: Some("USB\\VID_35BB&PID_B001".into()),
                sync_comm_role: true,
            },
            Scheme {
                id: "builtin-headset".into(),
                name: "沉浸耳机".into(),
                is_builtin: true,
                output_key: Some("USB\\VID_2D99&PID_0028".into()),
                input_key: Some("USB\\VID_2D99&PID_0028".into()),
                sync_comm_role: true,
            },
        ])
        .await
        .unwrap();

        ctrl.save_scenes(vec![SceneRule {
            id: "s-game".into(),
            name: "游戏".into(),
            enabled: true,
            priority: 100,
            trigger_mode: SceneTriggerMode::ForegroundWindow,
            process_names: vec!["game.exe".into()],
            output_key: Some("USB\\VID_2D99&PID_0028".into()),
            input_key: Some("USB\\VID_2D99&PID_0028".into()),
            sync_comm_role: true,
        }])
        .await
        .unwrap();

        let (res_empty, _) = ctrl.try_switch_to_scene_mode().await.unwrap();
        assert!(!res_empty.switched);

        *procs.snapshot.lock().unwrap() = ProcessSnapshot {
            running_processes: vec![ProcessInfo {
                pid: 42,
                name: "game.exe".into(),
                exe_path: "game.exe".into(),
                window_title: Some("Game".into()),
            }],
            effective_foreground_pid: Some(42),
            effective_foreground_name: Some("game.exe".into()),
        };
        let eff_scene = ctrl.evaluate_and_apply(EvalReason::BackgroundEvent).await.unwrap();
        assert_eq!(eff_scene.payload.status.active_source_kind, "scene");
        assert_eq!(eff_scene.payload.audio.speakers[0].id, "hs-1");
        assert!(eff_scene.state_changed);

        // Repeat identical tick -> dirty check returns state_changed == false!
        let eff_repeat = ctrl.evaluate_and_apply(EvalReason::BackgroundEvent).await.unwrap();
        assert!(!eff_repeat.state_changed);

        let eff_ovr = ctrl.activate_scheme("builtin-speaker").await.unwrap();
        assert!(matches!(eff_ovr.payload.status.mode, RuntimeMode::ManualOverride { .. }));
        assert_eq!(eff_ovr.payload.audio.speakers[0].id, "spk-1");
        assert!(ctrl.needs_process_polling().await);

        let eff_tick = ctrl.evaluate_and_apply(EvalReason::BackgroundEvent).await.unwrap();
        assert_eq!(eff_tick.payload.audio.speakers[0].id, "spk-1");

        let (res_ok, eff_back) = ctrl.try_switch_to_scene_mode().await.unwrap();
        assert!(res_ok.switched);
        assert_eq!(eff_back.payload.audio.speakers[0].id, "hs-1");
        assert!(!ctrl.needs_process_polling().await);
    }
}
