use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{Mutex, Notify};

use crate::core::arbiter::{
    evaluate_arbiter, evaluate_matching_scenes_with_holds, is_remote_audio_active,
    pick_winning_scene, resolve_device, scheme_devices_online, scheme_input_target_label,
    scheme_matches_audio, scheme_output_target_label, ActiveSource, SwitchToSceneResult,
};
use crate::core::diagnostics::AudioDiagnosticsReport;
use crate::core::logger::{log_line, summarize_audio};
use crate::core::model::{
    normalize_nav_tab_order, AppSettings, AppStatePayload, AudioFlow, AudioSnapshot,
    EffectiveStatus, PersistedConfig, ProcessInfo, RuntimeMode, SceneRule, SceneTriggerMode,
    Scheme,
};
use crate::core::store::{
    import_config_from_path, load_or_init_config, save_config, save_config_to_path,
};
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
    settings: AppSettings,
    remote_active: bool,
}

pub struct AppController {
    audio: Arc<dyn AudioBackend>,
    processes: Arc<dyn ProcessObserver>,
    persist_to_disk: bool,
    minimize_on_close: AtomicBool,
    loop_wakeup: Arc<Notify>,
    start_instant: Instant,
    inner: Mutex<ControllerInner>,
}

const BOOT_RECONCILE_WINDOW_MS: u64 = 15_000;

struct ControllerInner {
    config: PersistedConfig,
    runtime_mode: RuntimeMode,
    was_in_scene: bool,
    last_active_scene_id: Option<String>,
    pending_boot_scheme_id: Option<String>,
    activation_seq: HashMap<String, u64>,
    hold_until_ms: HashMap<String, u64>,
    seq_counter: u64,
    last_audio: AudioSnapshot,
    last_source: ActiveSource,
    last_source_name: String,
    last_matched_scenes: Vec<String>,
    last_remote_active: bool,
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
        let minimize_flag = AtomicBool::new(config.settings.minimize_to_tray_on_close);
        let mut inner = ControllerInner {
            config,
            runtime_mode: RuntimeMode::Auto,
            was_in_scene: false,
            last_active_scene_id: None,
            pending_boot_scheme_id: None,
            activation_seq: HashMap::new(),
            hold_until_ms: HashMap::new(),
            seq_counter: 0,
            last_audio: initial_audio,
            last_source: ActiveSource::ManualDevice,
            last_source_name: String::new(),
            last_matched_scenes: Vec::new(),
            last_remote_active: false,
            last_signature: None,
        };
        Self::reconcile_startup_source(&mut inner);

        Self {
            audio,
            processes,
            persist_to_disk,
            minimize_on_close: minimize_flag,
            loop_wakeup: Arc::new(Notify::new()),
            start_instant: Instant::now(),
            inner: Mutex::new(inner),
        }
    }

    fn current_output_name(audio: &AudioSnapshot) -> Option<String> {
        audio
            .speakers
            .iter()
            .find(|d| d.is_default)
            .map(|d| d.name.clone())
    }

    /// Aligns initial/startup active source with actual live OS audio endpoints.
    /// Priority: persisted `active_scheme_id` (or `pending_boot_scheme_id`) -> `default_scheme_id` -> `ManualDevice`.
    fn reconcile_startup_source(g: &mut ControllerInner) {
        let preferred_id = g
            .pending_boot_scheme_id
            .clone()
            .unwrap_or_else(|| g.config.active_scheme_id.clone());

        if let Some(saved) = g
            .config
            .schemes
            .iter()
            .find(|s| s.id == preferred_id)
            .cloned()
        {
            if scheme_matches_audio(&saved, &g.last_audio) {
                g.config.active_scheme_id = saved.id.clone();
                g.last_source = ActiveSource::Scheme(saved.id);
                g.last_source_name = saved.name;
                g.pending_boot_scheme_id = None;
                return;
            }
            if !scheme_devices_online(&saved, &g.last_audio) {
                g.pending_boot_scheme_id = Some(saved.id);
            } else {
                g.pending_boot_scheme_id = None;
            }
        } else {
            g.pending_boot_scheme_id = None;
        }

        if let Some(def) = g
            .config
            .schemes
            .iter()
            .find(|s| s.id == g.config.settings.default_scheme_id)
            .cloned()
        {
            if scheme_matches_audio(&def, &g.last_audio) {
                g.config.active_scheme_id = def.id.clone();
                g.last_source = ActiveSource::Scheme(def.id);
                g.last_source_name = def.name;
                return;
            }
        }

        g.last_source = ActiveSource::ManualDevice;
        g.last_source_name =
            Self::current_output_name(&g.last_audio).unwrap_or_else(|| "未检测到输出设备".into());
    }

    /// Ensures displayed source remains truthful to `g.last_audio` whenever no scene is active.
    fn sync_idle_source_with_audio(g: &mut ControllerInner, now_ms: u64) {
        if g.was_in_scene {
            return;
        }

        if now_ms <= BOOT_RECONCILE_WINDOW_MS {
            if let Some(pending_id) = g.pending_boot_scheme_id.clone() {
                if let Some(scheme) = g
                    .config
                    .schemes
                    .iter()
                    .find(|s| s.id == pending_id)
                    .cloned()
                {
                    if scheme_matches_audio(&scheme, &g.last_audio) {
                        g.config.active_scheme_id = scheme.id.clone();
                        g.last_source = ActiveSource::Scheme(scheme.id);
                        g.last_source_name = scheme.name;
                        g.pending_boot_scheme_id = None;
                        return;
                    }
                } else {
                    g.pending_boot_scheme_id = None;
                }
            }
        } else {
            g.pending_boot_scheme_id = None;
        }

        match &g.last_source {
            ActiveSource::Scheme(sid) => {
                if let Some(scheme) = g.config.schemes.iter().find(|s| &s.id == sid).cloned() {
                    if scheme_matches_audio(&scheme, &g.last_audio) {
                        g.last_source_name = scheme.name;
                        g.config.active_scheme_id = scheme.id;
                        return;
                    }
                } else if let Some(def) = g
                    .config
                    .schemes
                    .iter()
                    .find(|s| s.id == g.config.settings.default_scheme_id)
                    .cloned()
                {
                    if scheme_matches_audio(&def, &g.last_audio) {
                        g.config.active_scheme_id = def.id.clone();
                        g.last_source = ActiveSource::Scheme(def.id);
                        g.last_source_name = def.name;
                        return;
                    }
                }
                g.last_source = ActiveSource::ManualDevice;
                g.last_source_name = Self::current_output_name(&g.last_audio)
                    .unwrap_or_else(|| "外部修改设备".into());
            }
            ActiveSource::ManualDevice => {
                if let Some(name) = Self::current_output_name(&g.last_audio) {
                    g.last_source_name = name;
                }
            }
            ActiveSource::Scene(_) => {
                // Only reached if exiting a scene was blocked from touching endpoints (e.g. remote guard).
                g.last_source = ActiveSource::ManualDevice;
                g.last_source_name = Self::current_output_name(&g.last_audio)
                    .unwrap_or_else(|| "外部修改设备".into());
            }
        }
    }

    fn now_ms(&self) -> u64 {
        self.start_instant.elapsed().as_millis() as u64
    }

    pub fn wakeup_handle(&self) -> Arc<Notify> {
        Arc::clone(&self.loop_wakeup)
    }

    pub fn should_minimize_on_close(&self) -> bool {
        self.minimize_on_close.load(Ordering::Relaxed)
    }

    pub async fn should_auto_check_updates(&self) -> bool {
        self.inner.lock().await.config.settings.auto_check_updates
    }

    pub async fn notifications_enabled(&self) -> bool {
        self.inner.lock().await.config.settings.notifications_enabled
    }

    pub async fn next_poll_interval(&self) -> Option<Duration> {
        let guard = self.inner.lock().await;
        if guard.config.settings.scenes_paused {
            return None;
        }
        let now = self.now_ms();
        let hold_wait_ms = guard
            .hold_until_ms
            .values()
            .filter_map(|&deadline| deadline.checked_sub(now))
            .min();

        let need_scan = Self::polling_needed(&guard.config, &guard.runtime_mode);
        match (need_scan, hold_wait_ms) {
            (true, Some(w)) => Some(Duration::from_millis(w.clamp(120, 2000))),
            (true, None) => Some(Duration::from_millis(2000)),
            (false, Some(w)) => Some(Duration::from_millis(w.max(100))),
            (false, None) => None,
        }
    }

    fn polling_needed(config: &PersistedConfig, mode: &RuntimeMode) -> bool {
        !config.settings.scenes_paused
            && (matches!(mode, RuntimeMode::ManualOverride { .. })
                || config.scenes.iter().any(|s| {
                    s.enabled
                        && !s.process_names.is_empty()
                        && s.trigger_mode == SceneTriggerMode::ProcessRunning
                }))
    }

    fn scan_flags(config: &PersistedConfig, mode: &RuntimeMode) -> (bool, bool, bool) {
        let need_scan = Self::polling_needed(config, mode)
            || config.scenes.iter().any(|s| {
                s.enabled
                    && s.leave_delay_secs > 0
                    && s.trigger_mode == SceneTriggerMode::ForegroundWindow
            });
        let need_paths = config.scenes.iter().any(|s| {
            s.enabled
                && s.process_names
                    .iter()
                    .any(|p| p.contains('\\') || p.contains('/'))
        });
        let need_titles = config.scenes.iter().any(|s| {
            s.enabled
                && s.trigger_mode == SceneTriggerMode::ProcessRunning
                && !s.window_title_keywords.is_empty()
        });
        (need_scan, need_paths, need_titles)
    }

    pub async fn get_state(&self) -> Result<AppStatePayload, String> {
        let audio = self.audio.list_devices()?;
        let os_remote = self.processes.is_remote_session();
        let now_ms = self.now_ms();
        let mut guard = self.inner.lock().await;
        guard.last_audio = audio;
        guard.last_remote_active = is_remote_audio_active(&guard.last_audio, os_remote);
        Self::sync_idle_source_with_audio(&mut guard, now_ms);
        Ok(Self::build_payload(&guard))
    }

    /// Refreshes cached audio snapshot on IMMNotificationClient callback, detects external switches,
    /// and signals whether scene re-evaluation is warranted (e.g. newly plugged-in headset).
    pub async fn on_audio_devices_changed(&self) -> Result<(Option<AppStatePayload>, bool), String> {
        let fresh = self.audio.list_devices()?;
        let os_remote = self.processes.is_remote_session();
        let now_ms = self.now_ms();
        let mut guard = self.inner.lock().await;
        let remote = is_remote_audio_active(&fresh, os_remote);
        let prev_summary = summarize_audio(&guard.last_audio);
        let audio_diff = guard.last_audio != fresh || guard.last_remote_active != remote;
        guard.last_audio = fresh;
        guard.last_remote_active = remote;

        if !audio_diff {
            return Ok((None, false));
        }

        // Detect external OS Sound panel change when idle so UI status stays truthful.
        Self::sync_idle_source_with_audio(&mut guard, now_ms);
        log_line(
            "AUDIO_DIFF",
            &format!(
                "remote={remote} source={:?}({}) | before=[{prev_summary}] | after=[{}]",
                guard.last_source,
                guard.last_source_name,
                summarize_audio(&guard.last_audio)
            ),
        );

        let should_reeval = !guard.config.settings.scenes_paused
            && guard
                .config
                .scenes
                .iter()
                .any(|s| s.enabled && !s.process_names.is_empty());
        Self::mark_signature(&mut guard);
        Ok((Some(Self::build_payload(&guard)), should_reeval))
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

    pub async fn run_port_diagnostics(&self) -> Result<AudioDiagnosticsReport, String> {
        let report = self.audio.collect_port_diagnostics()?;
        log_line(
            "DIAG",
            &format!(
                "platform={} supported={} severity={:?} devices={} summary={}",
                report.platform,
                report.supported,
                report.overall_severity,
                report.devices.len(),
                report.summary
            ),
        );
        Ok(report)
    }

    fn apply_volumes_if_set(
        &self,
        out_id: Option<&str>,
        out_vol: Option<u8>,
        in_id: Option<&str>,
        in_vol: Option<u8>,
    ) {
        if let (Some(id), Some(vol)) = (out_id, out_vol) {
            let _ = self.audio.set_endpoint_volume(id, vol);
        }
        if let (Some(id), Some(vol)) = (in_id, in_vol) {
            let _ = self.audio.set_endpoint_volume(id, vol);
        }
    }

    pub async fn evaluate_and_apply(&self, reason: EvalReason) -> Result<EvalEffect, String> {
        let (need_scan, need_paths, need_titles, cached_audio, idle_skip) = {
            let guard = self.inner.lock().await;
            let has_enabled_scenes = guard
                .config
                .scenes
                .iter()
                .any(|s| s.enabled && !s.process_names.is_empty());
            let skip = reason == EvalReason::BackgroundEvent
                && (guard.config.settings.scenes_paused || !has_enabled_scenes)
                && guard.runtime_mode == RuntimeMode::Auto
                && !guard.was_in_scene
                && guard.hold_until_ms.is_empty();
            let (scan, paths, titles) = Self::scan_flags(&guard.config, &guard.runtime_mode);
            (scan, paths, titles, guard.last_audio.clone(), skip)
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
        let os_remote = self.processes.is_remote_session();
        let remote_active = is_remote_audio_active(&audio, os_remote);
        let procs = self
            .processes
            .snapshot_for_eval(need_scan, need_paths, need_titles);
        let now_ms = self.now_ms();

        let mut guard = self.inner.lock().await;
        let g = &mut *guard;
        g.last_remote_active = remote_active;
        let outcome = evaluate_arbiter(
            &g.config,
            &g.runtime_mode,
            &audio,
            &procs,
            &mut g.activation_seq,
            &mut g.seq_counter,
            g.last_active_scene_id.as_deref(),
            &mut g.hold_until_ms,
            now_ms,
            remote_active,
        );

        let is_scene_now = matches!(outcome.source, ActiveSource::Scene(_));
        let remote_blocked = g.config.settings.remote_guard_enabled && remote_active;
        let startup_restore_default =
            reason == EvalReason::Startup && g.config.settings.restore_default_on_startup;
        let should_apply_endpoints = match reason {
            EvalReason::ExplicitSchemeClick | EvalReason::ManualSceneSwitchBack => true,
            EvalReason::Startup => !remote_blocked && (is_scene_now || g.was_in_scene || startup_restore_default),
            EvalReason::ConfigChanged | EvalReason::BackgroundEvent => {
                !remote_blocked && (is_scene_now || g.was_in_scene)
            }
        };

        let mut changed_audio = false;
        let source_changed = g.last_source != outcome.source;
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
            if changed_audio || source_changed {
                self.apply_volumes_if_set(
                    outcome.target_output_id.as_deref(),
                    outcome.output_volume,
                    outcome.target_input_id.as_deref(),
                    outcome.input_volume,
                );
            }
            if changed_audio || (source_changed && (outcome.output_volume.is_some() || outcome.input_volume.is_some())) {
                if let Ok(refreshed) = self.audio.list_devices() {
                    audio = refreshed;
                }
            }
        }

        let prev_active_scheme_id = g.config.active_scheme_id.clone();
        g.runtime_mode = outcome.runtime_mode.clone();
        g.was_in_scene = is_scene_now;
        g.last_active_scene_id = match &outcome.source {
            ActiveSource::Scene(id) => Some(id.clone()),
            _ => None,
        };
        g.last_matched_scenes = outcome.matched_scene_ids.clone();
        g.last_audio = audio;
        let mut restored_default_ok = false;
        if should_apply_endpoints || is_scene_now {
            if is_scene_now || startup_restore_default {
                g.pending_boot_scheme_id = None;
            }
            if startup_restore_default && !is_scene_now {
                let default_matches = g
                    .config
                    .schemes
                    .iter()
                    .find(|s| s.id == outcome.active_scheme_id)
                    .map(|s| scheme_matches_audio(s, &g.last_audio))
                    .unwrap_or(false);
                if default_matches {
                    restored_default_ok = true;
                    g.config.active_scheme_id = outcome.active_scheme_id.clone();
                    g.last_source = outcome.source.clone();
                    g.last_source_name = outcome.source_name.clone();
                    if self.persist_to_disk && g.config.active_scheme_id != prev_active_scheme_id {
                        let _ = save_config(&g.config);
                    }
                } else {
                    Self::reconcile_startup_source(g);
                }
            } else {
                g.config.active_scheme_id = outcome.active_scheme_id.clone();
                g.last_source = outcome.source.clone();
                g.last_source_name = outcome.source_name.clone();
                if self.persist_to_disk
                    && !is_scene_now
                    && g.config.active_scheme_id != prev_active_scheme_id
                {
                    let _ = save_config(&g.config);
                }
            }
        } else if reason == EvalReason::Startup {
            Self::reconcile_startup_source(g);
        } else {
            Self::sync_idle_source_with_audio(g, now_ms);
        }

        let state_changed = Self::mark_signature(g);

        if reason == EvalReason::Startup || changed_audio || (source_changed && is_scene_now) {
            log_line(
                "EVAL",
                &format!(
                    "reason={reason:?} apply={should_apply_endpoints} changed_audio={changed_audio} restore_default={} remote={remote_active} source={:?}({}) | audio=[{}]",
                    g.config.settings.restore_default_on_startup,
                    g.last_source,
                    g.last_source_name,
                    summarize_audio(&g.last_audio)
                ),
            );
        }

        let allow_startup_notif = startup_restore_default && restored_default_ok && changed_audio;
        let notification = if g.config.settings.notifications_enabled
            && (changed_audio || (source_changed && is_scene_now))
            && (reason != EvalReason::Startup || allow_startup_notif)
        {
            let title = if allow_startup_notif && !is_scene_now {
                format!("启动已还原默认方案：{}", outcome.source_name)
            } else {
                match &outcome.source {
                    ActiveSource::Scene(_) => format!("已切换至场景：{}", outcome.source_name),
                    ActiveSource::Scheme(_) => format!("已切换至方案：{}", outcome.source_name),
                    ActiveSource::ManualDevice => format!("已切换设备：{}", outcome.source_name),
                }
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
        let t0 = Instant::now();
        let before = self
            .audio
            .list_devices()
            .map(|s| summarize_audio(&s))
            .unwrap_or_else(|_| "unavailable".into());
        if let Err(err) = self.audio.set_default_device(flow, device_id, true) {
            log_line(
                "MANUAL_SWITCH",
                &format!(
                    "ERR flow={flow:?} target={device_id} elapsed={}ms err={err}",
                    t0.elapsed().as_millis()
                ),
            );
            return Err(err);
        }
        let audio = self.audio.list_devices()?;
        log_line(
            "MANUAL_SWITCH",
            &format!(
                "flow={flow:?} target={device_id} elapsed={}ms | before=[{before}] | after=[{}]",
                t0.elapsed().as_millis(),
                summarize_audio(&audio)
            ),
        );

        let (need_scan, need_paths, need_titles) = {
            let guard = self.inner.lock().await;
            Self::scan_flags(&guard.config, &guard.runtime_mode)
        };
        let procs = self
            .processes
            .snapshot_for_eval(need_scan, need_paths, need_titles);
        let now_ms = self.now_ms();

        let mut guard = self.inner.lock().await;
        let g = &mut *guard;
        let matched = evaluate_matching_scenes_with_holds(
            &g.config.scenes,
            &procs,
            g.last_active_scene_id.as_deref(),
            &mut g.hold_until_ms,
            now_ms,
        );
        let matched_ids: Vec<String> = matched.iter().map(|(r, _)| r.id.clone()).collect();
        if !matched_ids.is_empty() {
            let active_id = g.config.active_scheme_id.clone();
            g.runtime_mode = RuntimeMode::ManualOverride {
                scheme_id: active_id,
                suppressed_scene_ids: matched_ids.clone(),
            };
            self.loop_wakeup.notify_one();
        }
        g.was_in_scene = false;
        g.pending_boot_scheme_id = None;
        g.last_active_scene_id = None;
        g.hold_until_ms.clear();
        g.last_matched_scenes = matched_ids;
        g.last_audio = audio;

        let dev_name = match flow {
            AudioFlow::Render => g
                .last_audio
                .speakers
                .iter()
                .find(|d| d.id == device_id)
                .map(|d| d.name.clone()),
            AudioFlow::Capture => g
                .last_audio
                .microphones
                .iter()
                .find(|d| d.id == device_id)
                .map(|d| d.name.clone()),
        }
        .unwrap_or_else(|| "已选设备".into());

        g.last_source = ActiveSource::ManualDevice;
        g.last_source_name = dev_name.clone();
        let state_changed = Self::mark_signature(g);

        let notification = if g.config.settings.notifications_enabled {
            let label = match flow {
                AudioFlow::Render => "已切换扬声器",
                AudioFlow::Capture => "已切换麦克风",
            };
            Some((label.to_string(), dev_name))
        } else {
            None
        };

        Ok(EvalEffect {
            payload: Self::build_payload(g),
            state_changed,
            notification,
        })
    }

    pub async fn set_device_volume(
        &self,
        device_id: &str,
        volume_percent: u8,
    ) -> Result<AppStatePayload, String> {
        self.audio.set_endpoint_volume(device_id, volume_percent)?;
        let audio = self.audio.list_devices()?;
        let mut guard = self.inner.lock().await;
        guard.last_audio = audio;
        Self::mark_signature(&mut guard);
        Ok(Self::build_payload(&guard))
    }

    pub async fn toggle_active_mic_mute(&self) -> Result<EvalEffect, String> {
        let audio = self.audio.list_devices()?;
        let active_mic = audio
            .microphones
            .iter()
            .find(|d| d.is_default)
            .cloned()
            .ok_or_else(|| "未检测到默认麦克风".to_string())?;
        let new_muted = !active_mic.is_muted;
        self.audio.set_endpoint_mute(&active_mic.id, new_muted)?;
        let refreshed = self.audio.list_devices()?;

        let mut guard = self.inner.lock().await;
        guard.last_audio = refreshed;
        let state_changed = Self::mark_signature(&mut guard);
        let notification = if guard.config.settings.notifications_enabled {
            Some((
                if new_muted {
                    "麦克风已静音".to_string()
                } else {
                    "麦克风已取消静音".to_string()
                },
                active_mic.name,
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

    pub async fn cycle_next_scheme(&self) -> Result<EvalEffect, String> {
        let next_id = {
            let guard = self.inner.lock().await;
            let schemes = &guard.config.schemes;
            let cur_idx = schemes
                .iter()
                .position(|s| s.id == guard.config.active_scheme_id)
                .unwrap_or(0);
            schemes[(cur_idx + 1) % schemes.len()].id.clone()
        };
        self.activate_scheme_with_trigger(&next_id, "hotkey").await
    }

    pub async fn activate_scheme(&self, scheme_id: &str) -> Result<EvalEffect, String> {
        self.activate_scheme_with_trigger(scheme_id, "api").await
    }

    pub async fn activate_scheme_with_trigger(
        &self,
        scheme_id: &str,
        trigger: &str,
    ) -> Result<EvalEffect, String> {
        let t0 = Instant::now();
        let audio = self.audio.list_devices()?;
        let before_summary = summarize_audio(&audio);
        let (need_scan, need_paths, need_titles, scheme) = {
            let guard = self.inner.lock().await;
            let scheme = guard
                .config
                .schemes
                .iter()
                .find(|s| s.id == scheme_id)
                .cloned()
                .ok_or_else(|| format!("未找到方案: {scheme_id}"))?;
            let (s, p, t) = Self::scan_flags(&guard.config, &guard.runtime_mode);
            (s, p, t, scheme)
        };

        let out_dev = resolve_device(
            &audio.speakers,
            scheme.output_id.as_deref(),
            scheme.output_key.as_deref(),
            scheme.output_name.as_deref(),
        )
        .cloned();
        let in_dev = resolve_device(
            &audio.microphones,
            scheme.input_id.as_deref(),
            scheme.input_key.as_deref(),
            scheme.input_name.as_deref(),
        )
        .cloned();

        if out_dev.is_none() {
            if let Some(label) = scheme_output_target_label(&scheme) {
                let err = format!("方案「{}」配置的扬声器当前未连接：{label}", scheme.name);
                log_line("SCHEME_SWITCH", &format!("trigger={trigger} scheme={} ERR {err}", scheme.id));
                return Err(err);
            }
        }
        if in_dev.is_none() {
            if let Some(label) = scheme_input_target_label(&scheme) {
                let err = format!("方案「{}」配置的麦克风当前未连接：{label}", scheme.name);
                log_line("SCHEME_SWITCH", &format!("trigger={trigger} scheme={} ERR {err}", scheme.id));
                return Err(err);
            }
        }

        // Skip redundant IPolicyConfig::set_default_endpoint broadcasts when a side already matches.
        let mut out_action = "keep";
        if let Some(ref d) = out_dev {
            let already_ok = d.is_default && (!scheme.sync_comm_role || d.is_comm_default);
            if already_ok {
                out_action = "already_ok";
            } else {
                if let Err(err) =
                    self.audio
                        .set_default_device(AudioFlow::Render, &d.id, scheme.sync_comm_role)
                {
                    log_line(
                        "SCHEME_SWITCH",
                        &format!(
                            "trigger={trigger} scheme={}({}) out={} ERR {err}",
                            scheme.id, scheme.name, d.id
                        ),
                    );
                    return Err(err);
                }
                out_action = "switched";
            }
        }

        let mut in_action = "keep";
        if let Some(ref d) = in_dev {
            let already_ok = d.is_default && (!scheme.sync_comm_role || d.is_comm_default);
            if already_ok {
                in_action = "already_ok";
            } else {
                if let Err(err) =
                    self.audio
                        .set_default_device(AudioFlow::Capture, &d.id, scheme.sync_comm_role)
                {
                    log_line(
                        "SCHEME_SWITCH",
                        &format!(
                            "trigger={trigger} scheme={}({}) in={} ERR {err}",
                            scheme.id, scheme.name, d.id
                        ),
                    );
                    return Err(err);
                }
                in_action = "switched";
            }
        }

        self.apply_volumes_if_set(
            out_dev.as_ref().map(|d| d.id.as_str()),
            scheme.output_volume,
            in_dev.as_ref().map(|d| d.id.as_str()),
            scheme.input_volume,
        );

        let refreshed = self.audio.list_devices()?;
        log_line(
            "SCHEME_SWITCH",
            &format!(
                "trigger={trigger} scheme={}({}) sync_comm={} out={out_action} in={in_action} elapsed={}ms | before=[{before_summary}] | after=[{}]",
                scheme.id,
                scheme.name,
                scheme.sync_comm_role,
                t0.elapsed().as_millis(),
                summarize_audio(&refreshed)
            ),
        );
        let procs = self
            .processes
            .snapshot_for_eval(need_scan, need_paths, need_titles);
        let now_ms = self.now_ms();

        let mut guard = self.inner.lock().await;
        let g = &mut *guard;
        let matched = evaluate_matching_scenes_with_holds(
            &g.config.scenes,
            &procs,
            g.last_active_scene_id.as_deref(),
            &mut g.hold_until_ms,
            now_ms,
        );
        let matched_ids: Vec<String> = matched.iter().map(|(r, _)| r.id.clone()).collect();

        if !matched_ids.is_empty() {
            g.runtime_mode = RuntimeMode::ManualOverride {
                scheme_id: scheme.id.clone(),
                suppressed_scene_ids: matched_ids.clone(),
            };
            self.loop_wakeup.notify_one();
        } else {
            g.runtime_mode = RuntimeMode::Auto;
        }
        g.config.active_scheme_id = scheme.id.clone();
        g.pending_boot_scheme_id = None;
        g.was_in_scene = false;
        g.last_active_scene_id = None;
        g.hold_until_ms.clear();
        g.last_matched_scenes = matched_ids;
        g.last_source = ActiveSource::Scheme(scheme.id.clone());
        g.last_source_name = scheme.name.clone();
        g.last_audio = refreshed;
        if self.persist_to_disk {
            let _ = save_config(&g.config);
        }
        let state_changed = Self::mark_signature(g);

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

    pub async fn try_switch_to_scene_mode(
        &self,
    ) -> Result<(SwitchToSceneResult, EvalEffect), String> {
        let (need_scan, need_paths, need_titles, paused, remote_guard, remote) = {
            let guard = self.inner.lock().await;
            let (s, p, t) = Self::scan_flags(&guard.config, &guard.runtime_mode);
            (
                s,
                p,
                t,
                guard.config.settings.scenes_paused,
                guard.config.settings.remote_guard_enabled,
                guard.last_remote_active,
            )
        };

        if paused {
            let guard = self.inner.lock().await;
            return Ok((
                SwitchToSceneResult {
                    switched: false,
                    scene_name: None,
                    message: "当前已暂停所有场景自动监听，请先取消暂停后再试".into(),
                },
                EvalEffect {
                    payload: Self::build_payload(&guard),
                    state_changed: false,
                    notification: None,
                },
            ));
        }
        if remote_guard && remote {
            let guard = self.inner.lock().await;
            return Ok((
                SwitchToSceneResult {
                    switched: false,
                    scene_name: None,
                    message: "检测到远程控制会话处于活跃状态，已暂停场景接管".into(),
                },
                EvalEffect {
                    payload: Self::build_payload(&guard),
                    state_changed: false,
                    notification: None,
                },
            ));
        }

        let procs = self
            .processes
            .snapshot_for_eval(need_scan, need_paths, need_titles);

        {
            let mut guard = self.inner.lock().await;
            let g = &mut *guard;
            let matched = evaluate_matching_scenes_with_holds(
                &g.config.scenes,
                &procs,
                None,
                &mut g.hold_until_ms,
                self.now_ms(),
            );
            let winner = pick_winning_scene(
                &matched,
                g.config.settings.scene_conflict_policy,
                &g.activation_seq,
            );
            if winner.is_none() {
                g.runtime_mode = RuntimeMode::Auto;
                g.last_matched_scenes.clear();
                let state_changed = Self::mark_signature(g);
                self.loop_wakeup.notify_one();
                let payload = Self::build_payload(g);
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
            g.runtime_mode = RuntimeMode::Auto;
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
        let now_ms = self.now_ms();
        let mut guard = self.inner.lock().await;
        guard.config.schemes = schemes;
        guard.pending_boot_scheme_id = None;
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
        Self::sync_idle_source_with_audio(&mut guard, now_ms);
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

    pub async fn save_settings(&self, mut settings: AppSettings) -> Result<EvalEffect, String> {
        settings.nav_tab_order = normalize_nav_tab_order(&settings.nav_tab_order);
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

    pub async fn toggle_scenes_paused(&self) -> Result<EvalEffect, String> {
        let next = {
            let guard = self.inner.lock().await;
            let mut s = guard.config.settings.clone();
            s.scenes_paused = !s.scenes_paused;
            s
        };
        self.save_settings(next).await
    }

    pub async fn toggle_notifications(&self) -> Result<EvalEffect, String> {
        let next = {
            let guard = self.inner.lock().await;
            let mut s = guard.config.settings.clone();
            s.notifications_enabled = !s.notifications_enabled;
            s
        };
        self.save_settings(next).await
    }

    pub async fn export_config(&self, target_path: &Path) -> Result<(), String> {
        let guard = self.inner.lock().await;
        save_config_to_path(&guard.config, target_path)
    }

    pub async fn import_config(&self, source_path: &Path) -> Result<EvalEffect, String> {
        let imported = import_config_from_path(source_path)?;
        self.minimize_on_close
            .store(imported.settings.minimize_to_tray_on_close, Ordering::Relaxed);
        {
            let mut guard = self.inner.lock().await;
            guard.config = imported;
            guard.runtime_mode = RuntimeMode::Auto;
            guard.pending_boot_scheme_id = None;
            guard.hold_until_ms.clear();
            Self::reconcile_startup_source(&mut guard);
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
            settings: guard.config.settings.clone(),
            remote_active: guard.last_remote_active,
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
        let active_mic = guard.last_audio.microphones.iter().find(|d| d.is_default);
        let current_input_name = active_mic
            .map(|d| d.name.clone())
            .unwrap_or_else(|| "未检测到输入设备".into());
        let active_mic_muted = active_mic.map(|d| d.is_muted).unwrap_or(false);

        let (active_source_kind, active_source_id) = match &guard.last_source {
            ActiveSource::Scene(id) => ("scene".to_string(), Some(id.clone())),
            ActiveSource::Scheme(id) => ("scheme".to_string(), Some(id.clone())),
            ActiveSource::ManualDevice => ("manual".to_string(), None),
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
                active_mic_muted,
                remote_session_active: guard.last_remote_active,
                scenes_paused: guard.config.settings.scenes_paused,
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

        fn set_endpoint_volume(&self, device_id: &str, volume_percent: u8) -> Result<(), String> {
            let mut guard = self.snapshot.lock().unwrap();
            let g = &mut *guard;
            for d in g.speakers.iter_mut().chain(g.microphones.iter_mut()) {
                if d.id == device_id {
                    d.volume_percent = Some(volume_percent.min(100));
                }
            }
            Ok(())
        }

        fn set_endpoint_mute(&self, device_id: &str, muted: bool) -> Result<(), String> {
            let mut guard = self.snapshot.lock().unwrap();
            let g = &mut *guard;
            for d in g.speakers.iter_mut().chain(g.microphones.iter_mut()) {
                if d.id == device_id {
                    d.is_muted = muted;
                }
            }
            Ok(())
        }

        fn collect_port_diagnostics(&self) -> Result<AudioDiagnosticsReport, String> {
            Ok(crate::core::diagnostics::build_diagnostics_report(
                "mock",
                true,
                0,
                Vec::new(),
                None,
            ))
        }
    }

    struct MockProcs {
        snapshot: std::sync::Mutex<ProcessSnapshot>,
    }

    impl ProcessObserver for MockProcs {
        fn snapshot_for_eval(
            &self,
            _need_process_scan: bool,
            _need_full_paths: bool,
            _need_titles: bool,
        ) -> ProcessSnapshot {
            self.snapshot.lock().unwrap().clone()
        }

        fn list_for_picker(&self) -> Vec<ProcessInfo> {
            self.snapshot.lock().unwrap().running_processes.clone()
        }

        fn is_remote_session(&self) -> bool {
            false
        }
    }

    fn setup_controller() -> (AppController, Arc<MockProcs>, Arc<MockAudio>) {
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
                        volume_percent: Some(40),
                        is_muted: false,
                    },
                    AudioDevice {
                        id: "hs-1".into(),
                        hardware_key: "USB\\VID_2D99&PID_0028".into(),
                        name: "Headset".into(),
                        flow: AudioFlow::Render,
                        is_default: false,
                        is_comm_default: false,
                        is_virtual: false,
                        volume_percent: Some(25),
                        is_muted: false,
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
                        volume_percent: Some(70),
                        is_muted: false,
                    },
                    AudioDevice {
                        id: "mic-2".into(),
                        hardware_key: "USB\\VID_2D99&PID_0028".into(),
                        name: "Headset Mic".into(),
                        flow: AudioFlow::Capture,
                        is_default: false,
                        is_comm_default: false,
                        is_virtual: false,
                        volume_percent: Some(80),
                        is_muted: false,
                    },
                ],
            }),
        });
        let procs = Arc::new(MockProcs {
            snapshot: std::sync::Mutex::new(ProcessSnapshot {
                running_processes: vec![],
                effective_foreground_pid: None,
                effective_foreground_name: None,
                effective_foreground_title: None,
            }),
        });
        let init_snap = audio.list_devices().unwrap();
        let cfg = crate::core::store::default_config(&init_snap);
        let ctrl = AppController::new_in_memory(audio.clone(), procs.clone(), cfg);
        (ctrl, procs, audio)
    }

    #[tokio::test]
    async fn manual_override_switch_back_volume_mute_and_external_sync() {
        let (ctrl, procs, audio) = setup_controller();
        ctrl.save_schemes(vec![
            Scheme {
                id: "builtin-speaker".into(),
                name: "日常音响".into(),
                is_builtin: true,
                output_id: Some("spk-1".into()),
                output_key: Some("USB\\VID_35BB&PID_B001".into()),
                output_name: Some("Speaker".into()),
                input_id: Some("mic-1".into()),
                input_key: Some("USB\\VID_35BB&PID_B001".into()),
                input_name: Some("Speaker Mic".into()),
                sync_comm_role: true,
                output_volume: Some(35),
                input_volume: None,
            },
            Scheme {
                id: "builtin-headset".into(),
                name: "沉浸耳机".into(),
                is_builtin: true,
                output_id: Some("hs-1".into()),
                output_key: Some("USB\\VID_2D99&PID_0028".into()),
                output_name: Some("Headset".into()),
                input_id: Some("mic-2".into()),
                input_key: Some("USB\\VID_2D99&PID_0028".into()),
                input_name: Some("Headset Mic".into()),
                sync_comm_role: true,
                output_volume: Some(60),
                input_volume: Some(95),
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
            window_title_keywords: vec![],
            leave_delay_secs: 0,
            output_id: Some("hs-1".into()),
            output_key: Some("USB\\VID_2D99&PID_0028".into()),
            output_name: Some("Headset".into()),
            input_id: Some("mic-2".into()),
            input_key: Some("USB\\VID_2D99&PID_0028".into()),
            input_name: Some("Headset Mic".into()),
            sync_comm_role: true,
            output_volume: Some(55),
            input_volume: Some(85),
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
            effective_foreground_title: Some("Game".into()),
        };
        let eff_scene = ctrl.evaluate_and_apply(EvalReason::BackgroundEvent).await.unwrap();
        assert_eq!(eff_scene.payload.status.active_source_kind, "scene");
        assert_eq!(eff_scene.payload.audio.speakers[0].id, "hs-1");
        assert_eq!(eff_scene.payload.audio.speakers[0].volume_percent, Some(55));
        assert_eq!(eff_scene.payload.audio.microphones[0].volume_percent, Some(85));

        let eff_mute = ctrl.toggle_active_mic_mute().await.unwrap();
        assert!(eff_mute.payload.status.active_mic_muted);

        let eff_ovr = ctrl.activate_scheme("builtin-speaker").await.unwrap();
        assert!(matches!(eff_ovr.payload.status.mode, RuntimeMode::ManualOverride { .. }));
        assert_eq!(eff_ovr.payload.audio.speakers[0].id, "spk-1");
        assert_eq!(eff_ovr.payload.audio.speakers[0].volume_percent, Some(35));

        let (res_ok, eff_back) = ctrl.try_switch_to_scene_mode().await.unwrap();
        assert!(res_ok.switched);
        assert_eq!(eff_back.payload.audio.speakers[0].id, "hs-1");

        // Exit game -> returns to default speaker; then external OS panel switches to hs-1 -> status updates to manual
        *procs.snapshot.lock().unwrap() = ProcessSnapshot {
            running_processes: vec![],
            effective_foreground_pid: None,
            effective_foreground_name: None,
            effective_foreground_title: None,
        };
        let _ = ctrl.evaluate_and_apply(EvalReason::BackgroundEvent).await.unwrap();
        audio.set_default_device(AudioFlow::Render, "hs-1", true).unwrap();
        let (ext_payload, _) = ctrl.on_audio_devices_changed().await.unwrap();
        let ext_payload = ext_payload.unwrap();
        assert_eq!(ext_payload.status.active_source_kind, "manual");
        assert_eq!(ext_payload.status.active_source_name, "Headset");
    }

    #[tokio::test]
    async fn startup_reconciles_persisted_headset_and_external_device_truthfully() {
        // Case 1: Reboot when Windows is on Headset and persisted active_scheme_id is builtin-headset
        let audio = Arc::new(MockAudio {
            snapshot: std::sync::Mutex::new(AudioSnapshot {
                speakers: vec![
                    AudioDevice {
                        id: "hs-1".into(),
                        hardware_key: "USB\\VID_2D99&PID_0028".into(),
                        name: "G5Plus (2- HECATE G5 Plus)".into(),
                        flow: AudioFlow::Render,
                        is_default: true,
                        is_comm_default: true,
                        is_virtual: false,
                        volume_percent: Some(50),
                        is_muted: false,
                    },
                    AudioDevice {
                        id: "spk-1".into(),
                        hardware_key: "USB\\VID_35BB&PID_B001".into(),
                        name: "G1500 (HECATE G1500 BAR)".into(),
                        flow: AudioFlow::Render,
                        is_default: false,
                        is_comm_default: false,
                        is_virtual: false,
                        volume_percent: Some(50),
                        is_muted: false,
                    },
                ],
                microphones: vec![
                    AudioDevice {
                        id: "mic-2".into(),
                        hardware_key: "USB\\VID_2D99&PID_0028".into(),
                        name: "InG5Plus (2- HECATE G5 Plus)".into(),
                        flow: AudioFlow::Capture,
                        is_default: true,
                        is_comm_default: true,
                        is_virtual: false,
                        volume_percent: Some(80),
                        is_muted: false,
                    },
                    AudioDevice {
                        id: "mic-1".into(),
                        hardware_key: "USB\\VID_35BB&PID_B001".into(),
                        name: "InG1500 (HECATE G1500 BAR)".into(),
                        flow: AudioFlow::Capture,
                        is_default: false,
                        is_comm_default: false,
                        is_virtual: false,
                        volume_percent: Some(80),
                        is_muted: false,
                    },
                ],
            }),
        });
        let procs = Arc::new(MockProcs {
            snapshot: std::sync::Mutex::new(ProcessSnapshot {
                running_processes: vec![],
                effective_foreground_pid: None,
                effective_foreground_name: None,
                effective_foreground_title: None,
            }),
        });
        let mut cfg = crate::core::store::default_config(&audio.list_devices().unwrap());
        cfg.active_scheme_id = "builtin-headset".into();
        let ctrl = AppController::new_in_memory(audio.clone(), procs.clone(), cfg.clone());

        let startup_eff = ctrl.evaluate_and_apply(EvalReason::Startup).await.unwrap();
        assert_eq!(startup_eff.payload.status.active_source_kind, "scheme");
        assert_eq!(
            startup_eff.payload.status.active_source_id.as_deref(),
            Some("builtin-headset")
        );
        assert_eq!(startup_eff.payload.status.active_source_name, "沉浸耳机");
        assert_eq!(startup_eff.payload.config.active_scheme_id, "builtin-headset");
        assert_eq!(startup_eff.payload.audio.speakers[0].id, "hs-1");

        // Changing settings while on builtin-headset must NOT clobber active_scheme_id back to default_scheme_id!
        let mut next_settings = startup_eff.payload.config.settings.clone();
        next_settings.notifications_enabled = false;
        let after_settings = ctrl.save_settings(next_settings).await.unwrap();
        assert_eq!(after_settings.payload.status.active_source_kind, "scheme");
        assert_eq!(
            after_settings.payload.status.active_source_id.as_deref(),
            Some("builtin-headset")
        );
        assert_eq!(after_settings.payload.config.active_scheme_id, "builtin-headset");

        // Case 2: Reboot when Windows is on Headset while persisted config had builtin-speaker -> must show ManualDevice Headset (never lie "日常音响"!)
        cfg.active_scheme_id = "builtin-speaker".into();
        let ctrl_mismatch = AppController::new_in_memory(audio, procs, cfg);
        let mismatch_eff = ctrl_mismatch
            .evaluate_and_apply(EvalReason::Startup)
            .await
            .unwrap();
        assert_eq!(mismatch_eff.payload.status.active_source_kind, "manual");
        assert_eq!(
            mismatch_eff.payload.status.active_source_name,
            "G5Plus (2- HECATE G5 Plus)"
        );
    }

    #[tokio::test]
    async fn delayed_boot_headset_and_keep_current_input_reconcile_cleanly() {
        let speaker_dev = AudioDevice {
            id: "spk-1".into(),
            hardware_key: "USB\\VID_35BB&PID_B001".into(),
            name: "G1500 (HECATE G1500 BAR)".into(),
            flow: AudioFlow::Render,
            is_default: true,
            is_comm_default: true,
            is_virtual: false,
            volume_percent: Some(50),
            is_muted: false,
        };
        let speaker_mic = AudioDevice {
            id: "mic-1".into(),
            hardware_key: "USB\\VID_35BB&PID_B001".into(),
            name: "InG1500 (HECATE G1500 BAR)".into(),
            flow: AudioFlow::Capture,
            is_default: true,
            is_comm_default: true,
            is_virtual: false,
            volume_percent: Some(80),
            is_muted: false,
        };
        let headset_dev = AudioDevice {
            id: "hs-1".into(),
            hardware_key: "USB\\VID_2D99&PID_0028".into(),
            name: "G5Plus (2- HECATE G5 Plus)".into(),
            flow: AudioFlow::Render,
            is_default: true,
            is_comm_default: true,
            is_virtual: false,
            volume_percent: Some(50),
            is_muted: false,
        };
        let headset_mic = AudioDevice {
            id: "mic-2".into(),
            hardware_key: "USB\\VID_2D99&PID_0028".into(),
            name: "InG5Plus (2- HECATE G5 Plus)".into(),
            flow: AudioFlow::Capture,
            is_default: true,
            is_comm_default: true,
            is_virtual: false,
            volume_percent: Some(80),
            is_muted: false,
        };

        // At boot T=0, headset hasn't finished enumerating yet so Windows temporarily falls back to Speaker.
        let audio = Arc::new(MockAudio {
            snapshot: std::sync::Mutex::new(AudioSnapshot {
                speakers: vec![speaker_dev.clone()],
                microphones: vec![speaker_mic.clone()],
            }),
        });
        let procs = Arc::new(MockProcs {
            snapshot: std::sync::Mutex::new(ProcessSnapshot {
                running_processes: vec![],
                effective_foreground_pid: None,
                effective_foreground_name: None,
                effective_foreground_title: None,
            }),
        });
        let cfg = PersistedConfig {
            schemes: vec![
                Scheme {
                    id: "builtin-speaker".into(),
                    name: "日常音响".into(),
                    is_builtin: true,
                    output_id: None,
                    output_key: Some("USB\\VID_35BB&PID_B001".into()),
                    output_name: None,
                    input_id: None,
                    input_key: Some("USB\\VID_35BB&PID_B001".into()),
                    input_name: None,
                    sync_comm_role: true,
                    output_volume: None,
                    input_volume: None,
                },
                Scheme {
                    id: "builtin-headset".into(),
                    name: "沉浸耳机".into(),
                    is_builtin: true,
                    output_id: None,
                    output_key: Some("USB\\VID_2D99&PID_0028".into()),
                    output_name: None,
                    input_id: None,
                    input_key: Some("USB\\VID_2D99&PID_0028".into()),
                    input_name: None,
                    sync_comm_role: true,
                    output_volume: None,
                    input_volume: None,
                },
                Scheme {
                    id: "spk-keep-mic".into(),
                    name: "仅切音响".into(),
                    is_builtin: false,
                    output_id: None,
                    output_key: Some("USB\\VID_35BB&PID_B001".into()),
                    output_name: None,
                    input_id: None,
                    input_key: None,
                    input_name: None,
                    sync_comm_role: true,
                    output_volume: None,
                    input_volume: None,
                },
            ],
            scenes: vec![],
            settings: AppSettings::default(),
            active_scheme_id: "builtin-headset".into(),
        };

        let ctrl = AppController::new_in_memory(audio.clone(), procs, cfg);
        let s0 = ctrl.evaluate_and_apply(EvalReason::Startup).await.unwrap();
        assert_eq!(s0.payload.status.active_source_id.as_deref(), Some("builtin-speaker"));

        // Headset finishes enumerating 1s later and Windows switches default to it.
        {
            let mut spk_off = speaker_dev.clone();
            spk_off.is_default = false;
            spk_off.is_comm_default = false;
            let mut mic_off = speaker_mic.clone();
            mic_off.is_default = false;
            mic_off.is_comm_default = false;
            *audio.snapshot.lock().unwrap() = AudioSnapshot {
                speakers: vec![headset_dev, spk_off],
                microphones: vec![headset_mic, mic_off],
            };
        }
        let (delayed_payload, _) = ctrl.on_audio_devices_changed().await.unwrap();
        let delayed_payload = delayed_payload.unwrap();
        assert_eq!(delayed_payload.status.active_source_kind, "scheme");
        assert_eq!(
            delayed_payload.status.active_source_id.as_deref(),
            Some("builtin-headset")
        );

        // Activating a scheme with input=None ("保持当前不变") must NOT be misclassified on volume changes!
        let _ = ctrl.activate_scheme("spk-keep-mic").await.unwrap();
        let _ = ctrl.set_device_volume("spk-1", 45).await.unwrap();
        let state = ctrl.get_state().await.unwrap();
        assert_eq!(state.status.active_source_kind, "scheme");
        assert_eq!(state.status.active_source_id.as_deref(), Some("spk-keep-mic"));
    }

    #[tokio::test]
    async fn restore_default_on_startup_applies_default_or_stays_truthful_if_offline() {
        let headset_spk = AudioDevice {
            id: "hs-1".into(),
            hardware_key: "USB\\VID_2D99&PID_0028".into(),
            name: "G5Plus Headset".into(),
            flow: AudioFlow::Render,
            is_default: true,
            is_comm_default: true,
            is_virtual: false,
            volume_percent: Some(50),
            is_muted: false,
        };
        let headset_mic = AudioDevice {
            id: "mic-2".into(),
            hardware_key: "USB\\VID_2D99&PID_0028".into(),
            name: "InG5Plus".into(),
            flow: AudioFlow::Capture,
            is_default: true,
            is_comm_default: true,
            is_virtual: false,
            volume_percent: Some(80),
            is_muted: false,
        };
        let speaker_dev = AudioDevice {
            id: "spk-1".into(),
            hardware_key: "USB\\VID_35BB&PID_B001".into(),
            name: "G1500 Speaker".into(),
            flow: AudioFlow::Render,
            is_default: false,
            is_comm_default: false,
            is_virtual: false,
            volume_percent: Some(50),
            is_muted: false,
        };
        let speaker_mic = AudioDevice {
            id: "mic-1".into(),
            hardware_key: "USB\\VID_35BB&PID_B001".into(),
            name: "InG1500".into(),
            flow: AudioFlow::Capture,
            is_default: false,
            is_comm_default: false,
            is_virtual: false,
            volume_percent: Some(80),
            is_muted: false,
        };

        let audio = Arc::new(MockAudio {
            snapshot: std::sync::Mutex::new(AudioSnapshot {
                speakers: vec![headset_spk.clone(), speaker_dev],
                microphones: vec![headset_mic.clone(), speaker_mic],
            }),
        });
        let procs = Arc::new(MockProcs {
            snapshot: std::sync::Mutex::new(ProcessSnapshot {
                running_processes: vec![],
                effective_foreground_pid: None,
                effective_foreground_name: None,
                effective_foreground_title: None,
            }),
        });

        let mut cfg = crate::core::store::default_config(&audio.list_devices().unwrap());
        cfg.active_scheme_id = "builtin-headset".into();
        cfg.settings.default_scheme_id = "builtin-speaker".into();
        cfg.settings.restore_default_on_startup = true;

        // Online default speaker -> restores default scheme on startup and notifies
        let ctrl = AppController::new_in_memory(audio, procs.clone(), cfg.clone());
        let eff = ctrl.evaluate_and_apply(EvalReason::Startup).await.unwrap();
        assert_eq!(eff.payload.audio.speakers[0].id, "spk-1");
        assert_eq!(eff.payload.audio.microphones[0].id, "mic-1");
        assert_eq!(eff.payload.status.active_source_kind, "scheme");
        assert_eq!(
            eff.payload.status.active_source_id.as_deref(),
            Some("builtin-speaker")
        );
        assert_eq!(eff.payload.config.active_scheme_id, "builtin-speaker");
        assert!(eff.notification.is_some());

        // Offline default speaker -> does NOT lie; reports actual headset as Scheme("builtin-headset") or ManualDevice
        let audio_offline = Arc::new(MockAudio {
            snapshot: std::sync::Mutex::new(AudioSnapshot {
                speakers: vec![headset_spk],
                microphones: vec![headset_mic],
            }),
        });
        let mut cfg_offline = cfg.clone();
        cfg_offline.active_scheme_id = "builtin-speaker".into();
        let ctrl_offline = AppController::new_in_memory(audio_offline, procs, cfg_offline);
        let eff_offline = ctrl_offline
            .evaluate_and_apply(EvalReason::Startup)
            .await
            .unwrap();
        assert_eq!(eff_offline.payload.status.active_source_kind, "manual");
        assert_eq!(eff_offline.payload.status.active_source_name, "G5Plus Headset");
        assert!(eff_offline.notification.is_none());
    }

    #[tokio::test]
    async fn activate_scheme_skips_redundant_endpoint_switches() {
        use std::sync::atomic::AtomicUsize;

        struct CountingAudio {
            inner: MockAudio,
            set_calls: AtomicUsize,
        }

        impl AudioBackend for CountingAudio {
            fn list_devices(&self) -> Result<AudioSnapshot, String> {
                self.inner.list_devices()
            }
            fn set_default_device(
                &self,
                flow: AudioFlow,
                device_id: &str,
                include_comm: bool,
            ) -> Result<(), String> {
                self.set_calls.fetch_add(1, Ordering::SeqCst);
                self.inner.set_default_device(flow, device_id, include_comm)
            }
            fn set_endpoint_volume(&self, id: &str, vol: u8) -> Result<(), String> {
                self.inner.set_endpoint_volume(id, vol)
            }
            fn set_endpoint_mute(&self, id: &str, muted: bool) -> Result<(), String> {
                self.inner.set_endpoint_mute(id, muted)
            }
            fn collect_port_diagnostics(&self) -> Result<AudioDiagnosticsReport, String> {
                self.inner.collect_port_diagnostics()
            }
        }

        let audio = Arc::new(CountingAudio {
            inner: MockAudio {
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
                            volume_percent: Some(50),
                            is_muted: false,
                        },
                        AudioDevice {
                            id: "hs-1".into(),
                            hardware_key: "USB\\VID_2D99&PID_0028".into(),
                            name: "Headset".into(),
                            flow: AudioFlow::Render,
                            is_default: false,
                            is_comm_default: false,
                            is_virtual: false,
                            volume_percent: Some(50),
                            is_muted: false,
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
                            volume_percent: Some(80),
                            is_muted: false,
                        },
                        AudioDevice {
                            id: "mic-2".into(),
                            hardware_key: "USB\\VID_2D99&PID_0028".into(),
                            name: "Headset Mic".into(),
                            flow: AudioFlow::Capture,
                            is_default: false,
                            is_comm_default: false,
                            is_virtual: false,
                            volume_percent: Some(80),
                            is_muted: false,
                        },
                    ],
                }),
            },
            set_calls: AtomicUsize::new(0),
        });
        let procs = Arc::new(MockProcs {
            snapshot: std::sync::Mutex::new(ProcessSnapshot {
                running_processes: vec![],
                effective_foreground_pid: None,
                effective_foreground_name: None,
                effective_foreground_title: None,
            }),
        });
        let cfg = crate::core::store::default_config(&audio.list_devices().unwrap());
        let ctrl = AppController::new_in_memory(audio.clone(), procs, cfg);

        // Already on speaker & mic -> 0 set_default_device calls!
        let _ = ctrl
            .activate_scheme_with_trigger("builtin-speaker", "tray")
            .await
            .unwrap();
        assert_eq!(audio.set_calls.load(Ordering::SeqCst), 0);

        // Switch to headset -> exactly 2 calls (Render + Capture)
        let _ = ctrl
            .activate_scheme_with_trigger("builtin-headset", "tray")
            .await
            .unwrap();
        assert_eq!(audio.set_calls.load(Ordering::SeqCst), 2);

        // Clicking headset again when already active -> 0 additional calls!
        let _ = ctrl
            .activate_scheme_with_trigger("builtin-headset", "ui")
            .await
            .unwrap();
        assert_eq!(audio.set_calls.load(Ordering::SeqCst), 2);
    }
}
