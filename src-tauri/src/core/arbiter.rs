use serde::Serialize;
use std::collections::{HashMap, HashSet};

use crate::core::model::{
    AppSettings, AudioDevice, AudioSnapshot, PersistedConfig, RuntimeMode, SceneConflictPolicy,
    SceneRule, SceneTriggerMode, Scheme,
};
use crate::platform::ProcessSnapshot;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActiveSource {
    Scene(String),
    Scheme(String),
    ManualDevice,
}

#[derive(Debug, Clone)]
pub struct ArbitrationOutcome {
    pub runtime_mode: RuntimeMode,
    pub active_scheme_id: String,
    pub source: ActiveSource,
    pub source_name: String,
    pub matched_scene_ids: Vec<String>,
    pub target_output_id: Option<String>,
    pub target_output_name: Option<String>,
    pub target_input_id: Option<String>,
    pub target_input_name: Option<String>,
    pub output_volume: Option<u8>,
    pub input_volume: Option<u8>,
    pub sync_comm_role: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SwitchToSceneResult {
    pub switched: bool,
    pub scene_name: Option<String>,
    pub message: String,
}

pub fn normalize_process_token(token: &str) -> String {
    let trimmed = token.trim().to_ascii_lowercase();
    if let Some((_, file)) = trimmed.rsplit_once(['\\', '/']) {
        file.to_string()
    } else {
        trimmed
    }
}

pub fn process_matches_rule(rule: &SceneRule, proc_name: &str, proc_path: &str) -> bool {
    let name_lower = proc_name.to_ascii_lowercase();
    let path_lower = proc_path.to_ascii_lowercase();
    rule.process_names.iter().any(|raw| {
        let pat = raw.trim().to_ascii_lowercase();
        if pat.is_empty() {
            return false;
        }
        if pat.contains('\\') || pat.contains('/') {
            path_lower == pat || normalize_process_token(&pat) == name_lower
        } else {
            pat == name_lower
        }
    })
}

fn title_matches_keywords(title: Option<&str>, keywords: &[String]) -> bool {
    let non_empty: Vec<&str> = keywords
        .iter()
        .map(|k| k.trim())
        .filter(|k| !k.is_empty())
        .collect();
    if non_empty.is_empty() {
        return true;
    }
    let Some(t) = title else {
        return false;
    };
    let lower = t.to_ascii_lowercase();
    non_empty
        .iter()
        .any(|kw| lower.contains(&kw.to_ascii_lowercase()))
}

pub fn is_remote_audio_active(audio: &AudioSnapshot, os_remote: bool) -> bool {
    if os_remote {
        return true;
    }
    let is_remote_dev = |d: &AudioDevice| {
        if !d.is_default || !d.is_virtual {
            return false;
        }
        let lower = d.name.to_ascii_lowercase();
        let hk = d.hardware_key.to_ascii_uppercase();
        d.name.contains("UU远程")
            || lower.contains("remote audio")
            || lower.contains("rdp")
            || hk.contains("NEVIRTUALDEVICE")
    };
    audio.speakers.iter().any(is_remote_dev) || audio.microphones.iter().any(is_remote_dev)
}

/// Evaluates enabled scene rules against current process & foreground state,
/// also honoring per-scene `leave_delay_secs` grace holds while the process remains running.
pub fn evaluate_matching_scenes_with_holds<'a>(
    scenes: &'a [SceneRule],
    procs: &ProcessSnapshot,
    active_scene_id: Option<&str>,
    hold_until_ms: &mut HashMap<String, u64>,
    now_ms: u64,
) -> Vec<(&'a SceneRule, bool)> {
    let fg_pid = procs.effective_foreground_pid;
    let mut matched = Vec::new();
    let mut seen_rule_ids = HashSet::new();

    for rule in scenes.iter().filter(|r| r.enabled && !r.process_names.is_empty()) {
        seen_rule_ids.insert(rule.id.as_str());
        let mut is_fg = false;
        let mut is_running = false;
        let mut is_running_with_title = false;

        for p in &procs.running_processes {
            if process_matches_rule(rule, &p.name, &p.exe_path) {
                is_running = true;
                let pid_fg = fg_pid == Some(p.pid);
                let title_src = if pid_fg {
                    procs
                        .effective_foreground_title
                        .as_deref()
                        .or(p.window_title.as_deref())
                } else {
                    p.window_title.as_deref()
                };
                if title_matches_keywords(title_src, &rule.window_title_keywords) {
                    is_running_with_title = true;
                    if pid_fg {
                        is_fg = true;
                    }
                }
            }
        }

        if !is_fg {
            if let Some(fg_name) = &procs.effective_foreground_name {
                if process_matches_rule(rule, fg_name, fg_name) {
                    is_running = true;
                    if title_matches_keywords(
                        procs.effective_foreground_title.as_deref(),
                        &rule.window_title_keywords,
                    ) {
                        is_fg = true;
                        is_running_with_title = true;
                    }
                }
            }
        }

        let direct_satisfied = match rule.trigger_mode {
            SceneTriggerMode::ForegroundWindow => is_fg,
            SceneTriggerMode::ProcessRunning => is_running_with_title,
        };

        if direct_satisfied {
            hold_until_ms.remove(&rule.id);
            matched.push((rule, is_fg));
            continue;
        }

        // Leave-foreground grace hold: only applies if process is still running, rule has delay > 0,
        // and the scene was already active or already inside its grace period.
        if rule.trigger_mode == SceneTriggerMode::ForegroundWindow
            && rule.leave_delay_secs > 0
            && is_running
        {
            let was_active_or_held = active_scene_id == Some(rule.id.as_str())
                || hold_until_ms.contains_key(&rule.id);
            if was_active_or_held {
                let deadline = *hold_until_ms
                    .entry(rule.id.clone())
                    .or_insert_with(|| now_ms.saturating_add(u64::from(rule.leave_delay_secs) * 1000));
                if now_ms < deadline {
                    matched.push((rule, false));
                    continue;
                }
            }
        }
        hold_until_ms.remove(&rule.id);
    }

    hold_until_ms.retain(|id, _| seen_rule_ids.contains(id.as_str()));
    matched
}

pub fn evaluate_matching_scenes<'a>(
    scenes: &'a [SceneRule],
    procs: &ProcessSnapshot,
) -> Vec<(&'a SceneRule, bool)> {
    let mut dummy = HashMap::new();
    evaluate_matching_scenes_with_holds(scenes, procs, None, &mut dummy, 0)
}

fn any_suppressed_process_still_running(
    suppressed_ids: &[String],
    scenes: &[SceneRule],
    procs: &ProcessSnapshot,
) -> bool {
    for id in suppressed_ids {
        if let Some(rule) = scenes.iter().find(|r| &r.id == id && r.enabled) {
            if procs
                .running_processes
                .iter()
                .any(|p| process_matches_rule(rule, &p.name, &p.exe_path))
            {
                return true;
            }
        }
    }
    false
}

/// Picks the winning scene from simultaneously satisfied scenes according to conflict policy.
pub fn pick_winning_scene<'a>(
    matched: &[(&'a SceneRule, bool)],
    policy: SceneConflictPolicy,
    activation_seq: &HashMap<String, u64>,
) -> Option<&'a SceneRule> {
    if matched.is_empty() {
        return None;
    }

    let mut candidates = matched.to_vec();
    candidates.sort_by(|(a_rule, a_fg), (b_rule, b_fg)| {
        let a_seq = activation_seq.get(&a_rule.id).copied().unwrap_or(0);
        let b_seq = activation_seq.get(&b_rule.id).copied().unwrap_or(0);

        match policy {
            SceneConflictPolicy::PriorityThenFocusThenRecent => b_rule
                .priority
                .cmp(&a_rule.priority)
                .then_with(|| b_fg.cmp(a_fg))
                .then_with(|| b_seq.cmp(&a_seq)),
            SceneConflictPolicy::PriorityOnly => b_rule.priority.cmp(&a_rule.priority),
            SceneConflictPolicy::MostRecent => b_seq
                .cmp(&a_seq)
                .then_with(|| b_fg.cmp(a_fg))
                .then_with(|| b_rule.priority.cmp(&a_rule.priority)),
        }
    });

    candidates.first().map(|(r, _)| *r)
}

/// Resolves target endpoint in priority order:
/// 1) exact endpoint ID (disambiguates multiple endpoints sharing the same hardwareKey),
/// 2) hardware_key + friendly name hint (survives USB port moves for multi-endpoint hardware),
/// 3) hardware_key exact/prefix match.
pub fn resolve_device<'a>(
    devices: &'a [AudioDevice],
    target_id: Option<&str>,
    hardware_key: Option<&str>,
    name_hint: Option<&str>,
) -> Option<&'a AudioDevice> {
    if let Some(id) = target_id.map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(found) = devices.iter().find(|d| d.id == id) {
            return Some(found);
        }
    }

    let key = hardware_key.map(str::trim).filter(|s| !s.is_empty())?;
    let key_upper = key.to_ascii_uppercase();

    if let Some(name) = name_hint.map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(found) = devices.iter().find(|d| {
            let hk = d.hardware_key.to_ascii_uppercase();
            !hk.is_empty() && (hk == key_upper || hk.starts_with(&key_upper)) && d.name == name
        }) {
            return Some(found);
        }
    }

    devices
        .iter()
        .find(|d| {
            let hk = d.hardware_key.to_ascii_uppercase();
            !hk.is_empty() && (hk == key_upper || hk.starts_with(&key_upper))
        })
        .or_else(|| devices.iter().find(|d| d.id == key))
}

fn has_device_target(id: Option<&str>, key: Option<&str>, name: Option<&str>) -> bool {
    [id, key, name]
        .into_iter()
        .flatten()
        .any(|s| !s.trim().is_empty())
}

pub fn scheme_output_target_label(scheme: &Scheme) -> Option<&str> {
    scheme
        .output_name
        .as_deref()
        .or(scheme.output_key.as_deref())
        .or(scheme.output_id.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

pub fn scheme_input_target_label(scheme: &Scheme) -> Option<&str> {
    scheme
        .input_name
        .as_deref()
        .or(scheme.input_key.as_deref())
        .or(scheme.input_id.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

/// Returns true when every endpoint target configured on `scheme` currently exists online.
pub fn scheme_devices_online(scheme: &Scheme, audio: &AudioSnapshot) -> bool {
    let out_online = !has_device_target(
        scheme.output_id.as_deref(),
        scheme.output_key.as_deref(),
        scheme.output_name.as_deref(),
    ) || resolve_device(
        &audio.speakers,
        scheme.output_id.as_deref(),
        scheme.output_key.as_deref(),
        scheme.output_name.as_deref(),
    )
    .is_some();

    let in_online = !has_device_target(
        scheme.input_id.as_deref(),
        scheme.input_key.as_deref(),
        scheme.input_name.as_deref(),
    ) || resolve_device(
        &audio.microphones,
        scheme.input_id.as_deref(),
        scheme.input_key.as_deref(),
        scheme.input_name.as_deref(),
    )
    .is_some();

    out_online && in_online
}

/// Returns true when the live OS default endpoints match every target configured on `scheme`.
pub fn scheme_matches_audio(scheme: &Scheme, audio: &AudioSnapshot) -> bool {
    let cur_out_id = audio.speakers.iter().find(|d| d.is_default).map(|d| d.id.as_str());
    let cur_in_id = audio
        .microphones
        .iter()
        .find(|d| d.is_default)
        .map(|d| d.id.as_str());

    let out_ok = if has_device_target(
        scheme.output_id.as_deref(),
        scheme.output_key.as_deref(),
        scheme.output_name.as_deref(),
    ) {
        let expected = resolve_device(
            &audio.speakers,
            scheme.output_id.as_deref(),
            scheme.output_key.as_deref(),
            scheme.output_name.as_deref(),
        );
        matches!((expected, cur_out_id), (Some(d), Some(cur)) if d.id == cur)
    } else {
        true
    };

    let in_ok = if has_device_target(
        scheme.input_id.as_deref(),
        scheme.input_key.as_deref(),
        scheme.input_name.as_deref(),
    ) {
        let expected = resolve_device(
            &audio.microphones,
            scheme.input_id.as_deref(),
            scheme.input_key.as_deref(),
            scheme.input_name.as_deref(),
        );
        matches!((expected, cur_in_id), (Some(d), Some(cur)) if d.id == cur)
    } else {
        true
    };

    out_ok && in_ok
}

fn find_scheme<'a>(config: &'a PersistedConfig, id: &str) -> Option<&'a Scheme> {
    config.schemes.iter().find(|s| s.id == id)
}

fn default_or_fallback_scheme<'a>(config: &'a PersistedConfig, settings: &AppSettings) -> &'a Scheme {
    find_scheme(config, &settings.default_scheme_id)
        .or_else(|| config.schemes.first())
        .expect("at least one scheme must exist")
}

#[allow(clippy::too_many_arguments)]
pub fn evaluate_arbiter(
    config: &PersistedConfig,
    runtime_mode: &RuntimeMode,
    audio: &AudioSnapshot,
    procs: &ProcessSnapshot,
    activation_seq: &mut HashMap<String, u64>,
    seq_counter: &mut u64,
    last_active_scene_id: Option<&str>,
    hold_until_ms: &mut HashMap<String, u64>,
    now_ms: u64,
    remote_active: bool,
) -> ArbitrationOutcome {
    if config.settings.scenes_paused || (config.settings.remote_guard_enabled && remote_active) {
        hold_until_ms.clear();
        let base_scheme = default_or_fallback_scheme(config, &config.settings);
        let out_dev = resolve_device(
            &audio.speakers,
            base_scheme.output_id.as_deref(),
            base_scheme.output_key.as_deref(),
            base_scheme.output_name.as_deref(),
        );
        let in_dev = resolve_device(
            &audio.microphones,
            base_scheme.input_id.as_deref(),
            base_scheme.input_key.as_deref(),
            base_scheme.input_name.as_deref(),
        );
        return ArbitrationOutcome {
            runtime_mode: runtime_mode.clone(),
            active_scheme_id: base_scheme.id.clone(),
            source: ActiveSource::Scheme(base_scheme.id.clone()),
            source_name: base_scheme.name.clone(),
            matched_scene_ids: Vec::new(),
            target_output_id: out_dev.map(|d| d.id.clone()),
            target_output_name: out_dev.map(|d| d.name.clone()),
            target_input_id: in_dev.map(|d| d.id.clone()),
            target_input_name: in_dev.map(|d| d.name.clone()),
            output_volume: base_scheme.output_volume,
            input_volume: base_scheme.input_volume,
            sync_comm_role: base_scheme.sync_comm_role,
        };
    }

    let matched = evaluate_matching_scenes_with_holds(
        &config.scenes,
        procs,
        last_active_scene_id,
        hold_until_ms,
        now_ms,
    );
    let matched_ids: Vec<String> = matched.iter().map(|(r, _)| r.id.clone()).collect();
    let matched_set: HashSet<&str> = matched_ids.iter().map(String::as_str).collect();

    activation_seq.retain(|id, _| matched_set.contains(id.as_str()));
    for id in &matched_ids {
        if !activation_seq.contains_key(id) {
            *seq_counter += 1;
            activation_seq.insert(id.clone(), *seq_counter);
        }
    }

    let next_mode = match runtime_mode {
        RuntimeMode::Auto => RuntimeMode::Auto,
        RuntimeMode::ManualOverride {
            scheme_id,
            suppressed_scene_ids,
        } => {
            if any_suppressed_process_still_running(suppressed_scene_ids, &config.scenes, procs) {
                RuntimeMode::ManualOverride {
                    scheme_id: scheme_id.clone(),
                    suppressed_scene_ids: suppressed_scene_ids.clone(),
                }
            } else {
                RuntimeMode::Auto
            }
        }
    };

    // Only suppress the scenes that were active at the time of manual override;
    // newly triggered scenes outside `suppressed_scene_ids` can still take over cleanly.
    let active_candidates: Vec<(&SceneRule, bool)> = match &next_mode {
        RuntimeMode::Auto => matched.clone(),
        RuntimeMode::ManualOverride {
            suppressed_scene_ids,
            ..
        } => matched
            .iter()
            .filter(|(r, _)| !suppressed_scene_ids.contains(&r.id))
            .copied()
            .collect(),
    };

    if let Some(winner) = pick_winning_scene(
        &active_candidates,
        config.settings.scene_conflict_policy,
        activation_seq,
    ) {
        let out_dev = resolve_device(
            &audio.speakers,
            winner.output_id.as_deref(),
            winner.output_key.as_deref(),
            winner.output_name.as_deref(),
        );
        let in_dev = resolve_device(
            &audio.microphones,
            winner.input_id.as_deref(),
            winner.input_key.as_deref(),
            winner.input_name.as_deref(),
        );
        return ArbitrationOutcome {
            runtime_mode: next_mode,
            active_scheme_id: config.active_scheme_id.clone(),
            source: ActiveSource::Scene(winner.id.clone()),
            source_name: winner.name.clone(),
            matched_scene_ids: matched_ids,
            target_output_id: out_dev.map(|d| d.id.clone()),
            target_output_name: out_dev.map(|d| d.name.clone()),
            target_input_id: in_dev.map(|d| d.id.clone()),
            target_input_name: in_dev.map(|d| d.name.clone()),
            output_volume: winner.output_volume,
            input_volume: winner.input_volume,
            sync_comm_role: winner.sync_comm_role,
        };
    }

    if let RuntimeMode::ManualOverride { scheme_id, .. } = &next_mode {
        let scheme = find_scheme(config, scheme_id)
            .unwrap_or_else(|| default_or_fallback_scheme(config, &config.settings));
        let out_dev = resolve_device(
            &audio.speakers,
            scheme.output_id.as_deref(),
            scheme.output_key.as_deref(),
            scheme.output_name.as_deref(),
        );
        let in_dev = resolve_device(
            &audio.microphones,
            scheme.input_id.as_deref(),
            scheme.input_key.as_deref(),
            scheme.input_name.as_deref(),
        );
        return ArbitrationOutcome {
            runtime_mode: next_mode,
            active_scheme_id: scheme.id.clone(),
            source: ActiveSource::Scheme(scheme.id.clone()),
            source_name: scheme.name.clone(),
            matched_scene_ids: matched_ids,
            target_output_id: out_dev.map(|d| d.id.clone()),
            target_output_name: out_dev.map(|d| d.name.clone()),
            target_input_id: in_dev.map(|d| d.id.clone()),
            target_input_name: in_dev.map(|d| d.name.clone()),
            output_volume: scheme.output_volume,
            input_volume: scheme.input_volume,
            sync_comm_role: scheme.sync_comm_role,
        };
    }

    let base_scheme = default_or_fallback_scheme(config, &config.settings);
    let out_dev = resolve_device(
        &audio.speakers,
        base_scheme.output_id.as_deref(),
        base_scheme.output_key.as_deref(),
        base_scheme.output_name.as_deref(),
    );
    let in_dev = resolve_device(
        &audio.microphones,
        base_scheme.input_id.as_deref(),
        base_scheme.input_key.as_deref(),
        base_scheme.input_name.as_deref(),
    );
    ArbitrationOutcome {
        runtime_mode: RuntimeMode::Auto,
        active_scheme_id: base_scheme.id.clone(),
        source: ActiveSource::Scheme(base_scheme.id.clone()),
        source_name: base_scheme.name.clone(),
        matched_scene_ids: matched_ids,
        target_output_id: out_dev.map(|d| d.id.clone()),
        target_output_name: out_dev.map(|d| d.name.clone()),
        target_input_id: in_dev.map(|d| d.id.clone()),
        target_input_name: in_dev.map(|d| d.name.clone()),
        output_volume: base_scheme.output_volume,
        input_volume: base_scheme.input_volume,
        sync_comm_role: base_scheme.sync_comm_role,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::model::{AudioFlow, ProcessInfo};

    fn make_audio() -> AudioSnapshot {
        AudioSnapshot {
            speakers: vec![
                AudioDevice {
                    id: "spk-1".into(),
                    hardware_key: "USB\\VID_35BB&PID_B001".into(),
                    name: "G1500 Speaker".into(),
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
                    name: "G5Plus Headset".into(),
                    flow: AudioFlow::Render,
                    is_default: false,
                    is_comm_default: false,
                    is_virtual: false,
                    volume_percent: Some(30),
                    is_muted: false,
                },
                AudioDevice {
                    id: "vb-16".into(),
                    hardware_key: "VBAudioVACWDM".into(),
                    name: "CABLE In 16ch".into(),
                    flow: AudioFlow::Render,
                    is_default: false,
                    is_comm_default: false,
                    is_virtual: true,
                    volume_percent: Some(100),
                    is_muted: false,
                },
                AudioDevice {
                    id: "vb-2".into(),
                    hardware_key: "VBAudioVACWDM".into(),
                    name: "CABLE Input".into(),
                    flow: AudioFlow::Render,
                    is_default: false,
                    is_comm_default: false,
                    is_virtual: true,
                    volume_percent: Some(100),
                    is_muted: false,
                },
            ],
            microphones: vec![
                AudioDevice {
                    id: "mic-spk".into(),
                    hardware_key: "USB\\VID_35BB&PID_B001".into(),
                    name: "InG1500".into(),
                    flow: AudioFlow::Capture,
                    is_default: true,
                    is_comm_default: true,
                    is_virtual: false,
                    volume_percent: Some(80),
                    is_muted: false,
                },
                AudioDevice {
                    id: "mic-hs".into(),
                    hardware_key: "USB\\VID_2D99&PID_0028".into(),
                    name: "InG5Plus".into(),
                    flow: AudioFlow::Capture,
                    is_default: false,
                    is_comm_default: false,
                    is_virtual: false,
                    volume_percent: Some(90),
                    is_muted: false,
                },
            ],
        }
    }

    fn make_config() -> PersistedConfig {
        PersistedConfig {
            schemes: vec![
                Scheme {
                    id: "builtin-speaker".into(),
                    name: "日常音响".into(),
                    is_builtin: true,
                    output_id: Some("spk-1".into()),
                    output_key: Some("USB\\VID_35BB&PID_B001".into()),
                    output_name: Some("G1500 Speaker".into()),
                    input_id: Some("mic-spk".into()),
                    input_key: Some("USB\\VID_35BB&PID_B001".into()),
                    input_name: Some("InG1500".into()),
                    sync_comm_role: true,
                    output_volume: None,
                    input_volume: None,
                },
                Scheme {
                    id: "builtin-headset".into(),
                    name: "沉浸耳机".into(),
                    is_builtin: true,
                    output_id: Some("hs-1".into()),
                    output_key: Some("USB\\VID_2D99&PID_0028".into()),
                    output_name: Some("G5Plus Headset".into()),
                    input_id: Some("mic-hs".into()),
                    input_key: Some("USB\\VID_2D99&PID_0028".into()),
                    input_name: Some("InG5Plus".into()),
                    sync_comm_role: true,
                    output_volume: None,
                    input_volume: None,
                },
            ],
            scenes: vec![
                SceneRule {
                    id: "scene-game".into(),
                    name: "游戏模式".into(),
                    enabled: true,
                    priority: 10,
                    trigger_mode: SceneTriggerMode::ForegroundWindow,
                    process_names: vec!["game.exe".into()],
                    window_title_keywords: vec![],
                    leave_delay_secs: 0,
                    output_id: Some("hs-1".into()),
                    output_key: Some("USB\\VID_2D99&PID_0028".into()),
                    output_name: Some("G5Plus Headset".into()),
                    input_id: Some("mic-hs".into()),
                    input_key: Some("USB\\VID_2D99&PID_0028".into()),
                    input_name: Some("InG5Plus".into()),
                    sync_comm_role: true,
                    output_volume: None,
                    input_volume: None,
                },
                SceneRule {
                    id: "scene-meeting".into(),
                    name: "会议模式".into(),
                    enabled: true,
                    priority: 20,
                    trigger_mode: SceneTriggerMode::ForegroundWindow,
                    process_names: vec!["meeting.exe".into()],
                    window_title_keywords: vec![],
                    leave_delay_secs: 0,
                    output_id: Some("hs-1".into()),
                    output_key: Some("USB\\VID_2D99&PID_0028".into()),
                    output_name: Some("G5Plus Headset".into()),
                    input_id: Some("mic-hs".into()),
                    input_key: Some("USB\\VID_2D99&PID_0028".into()),
                    input_name: Some("InG5Plus".into()),
                    sync_comm_role: true,
                    output_volume: None,
                    input_volume: None,
                },
            ],
            settings: AppSettings::default(),
            active_scheme_id: "builtin-speaker".into(),
        }
    }

    fn procs(items: &[(u32, &str, Option<&str>)], fg_pid: Option<u32>) -> ProcessSnapshot {
        let fg_entry = fg_pid.and_then(|pid| items.iter().find(|(p, _, _)| *p == pid));
        ProcessSnapshot {
            running_processes: items
                .iter()
                .map(|(pid, name, title)| ProcessInfo {
                    pid: *pid,
                    name: (*name).into(),
                    exe_path: (*name).into(),
                    window_title: title.map(ToString::to_string),
                })
                .collect(),
            effective_foreground_pid: fg_pid,
            effective_foreground_name: fg_entry.map(|(_, n, _)| (*n).to_string()),
            effective_foreground_title: fg_entry.and_then(|(_, _, t)| t.map(ToString::to_string)),
        }
    }

    #[test]
    fn resolve_device_disambiguates_shared_hardware_keys() {
        let audio = make_audio();
        let exact = resolve_device(
            &audio.speakers,
            Some("vb-2"),
            Some("VBAudioVACWDM"),
            Some("CABLE Input"),
        );
        assert_eq!(exact.map(|d| d.id.as_str()), Some("vb-2"));

        // Even if GUID rotated, name hint + hardwareKey picks the right second endpoint!
        let rotated = resolve_device(
            &audio.speakers,
            Some("old-guid"),
            Some("VBAudioVACWDM"),
            Some("CABLE Input"),
        );
        assert_eq!(rotated.map(|d| d.id.as_str()), Some("vb-2"));
    }

    #[test]
    fn foreground_scene_with_title_keyword_and_leave_delay_works() {
        let mut cfg = make_config();
        cfg.scenes[0].process_names = vec!["chrome.exe".into()];
        cfg.scenes[0].window_title_keywords = vec!["Bilibili".into()];
        cfg.scenes[0].leave_delay_secs = 5;
        let audio = make_audio();
        let mut seq_map = HashMap::new();
        let mut seq = 0;
        let mut hold = HashMap::new();

        // Chrome without matching title -> no trigger
        let o1 = evaluate_arbiter(
            &cfg,
            &RuntimeMode::Auto,
            &audio,
            &procs(&[(10, "chrome.exe", Some("Google Search"))], Some(10)),
            &mut seq_map,
            &mut seq,
            None,
            &mut hold,
            1000,
            false,
        );
        assert_eq!(o1.source, ActiveSource::Scheme("builtin-speaker".into()));

        // Chrome with Bilibili title -> triggers
        let o2 = evaluate_arbiter(
            &cfg,
            &RuntimeMode::Auto,
            &audio,
            &procs(&[(10, "chrome.exe", Some("Bilibili Live"))], Some(10)),
            &mut seq_map,
            &mut seq,
            None,
            &mut hold,
            2000,
            false,
        );
        assert_eq!(o2.source, ActiveSource::Scene("scene-game".into()));

        // Switch to another app for 2s (within 5s leave delay, chrome still running) -> held!
        let o3 = evaluate_arbiter(
            &cfg,
            &RuntimeMode::Auto,
            &audio,
            &procs(
                &[(10, "chrome.exe", Some("Bilibili Live")), (20, "wechat.exe", Some("WeChat"))],
                Some(20),
            ),
            &mut seq_map,
            &mut seq,
            Some("scene-game"),
            &mut hold,
            4000,
            false,
        );
        assert_eq!(o3.source, ActiveSource::Scene("scene-game".into()));

        // At t=8000 (4s elapsed < 5s delay) -> still held!
        let o4_still = evaluate_arbiter(
            &cfg,
            &RuntimeMode::Auto,
            &audio,
            &procs(
                &[(10, "chrome.exe", Some("Bilibili Live")), (20, "wechat.exe", Some("WeChat"))],
                Some(20),
            ),
            &mut seq_map,
            &mut seq,
            Some("scene-game"),
            &mut hold,
            8000,
            false,
        );
        assert_eq!(o4_still.source, ActiveSource::Scene("scene-game".into()));

        // After 5s delay expires (t=9500 >= 4000+5000) -> restores default scheme
        let o5 = evaluate_arbiter(
            &cfg,
            &RuntimeMode::Auto,
            &audio,
            &procs(
                &[(10, "chrome.exe", Some("Bilibili Live")), (20, "wechat.exe", Some("WeChat"))],
                Some(20),
            ),
            &mut seq_map,
            &mut seq,
            Some("scene-game"),
            &mut hold,
            9500,
            false,
        );
        assert_eq!(o5.source, ActiveSource::Scheme("builtin-speaker".into()));
    }

    #[test]
    fn manual_override_suppresses_old_scene_but_allows_newly_triggered_scene_and_remote_guard() {
        let mut cfg = make_config();
        cfg.scenes[0].trigger_mode = SceneTriggerMode::ProcessRunning;
        cfg.scenes[1].trigger_mode = SceneTriggerMode::ProcessRunning;
        let audio = make_audio();
        let mut seq_map = HashMap::new();
        let mut seq = 0;
        let mut hold = HashMap::new();

        let mode = RuntimeMode::ManualOverride {
            scheme_id: "builtin-speaker".into(),
            suppressed_scene_ids: vec!["scene-game".into()],
        };

        // Game still running -> suppressed by ManualOverride
        let o1 = evaluate_arbiter(
            &cfg,
            &mode,
            &audio,
            &procs(&[(10, "game.exe", None)], Some(10)),
            &mut seq_map,
            &mut seq,
            None,
            &mut hold,
            1000,
            false,
        );
        assert_eq!(o1.source, ActiveSource::Scheme("builtin-speaker".into()));

        // New scene (meeting) starts -> takes effect!
        let o2 = evaluate_arbiter(
            &cfg,
            &mode,
            &audio,
            &procs(&[(10, "game.exe", None), (30, "meeting.exe", None)], Some(30)),
            &mut seq_map,
            &mut seq,
            None,
            &mut hold,
            2000,
            false,
        );
        assert_eq!(o2.source, ActiveSource::Scene("scene-meeting".into()));

        // Remote session active -> guard pauses scene override!
        let o3 = evaluate_arbiter(
            &cfg,
            &RuntimeMode::Auto,
            &audio,
            &procs(&[(10, "game.exe", None)], Some(10)),
            &mut seq_map,
            &mut seq,
            None,
            &mut hold,
            3000,
            true,
        );
        assert_eq!(o3.source, ActiveSource::Scheme("builtin-speaker".into()));
    }

    #[test]
    fn scheme_matches_audio_respects_keep_current_targets() {
        let audio = make_audio();
        let mut cfg = make_config();
        let speaker_only = Scheme {
            id: "spk-only".into(),
            name: "仅切扬声器".into(),
            is_builtin: false,
            output_id: Some("spk-1".into()),
            output_key: None,
            output_name: None,
            input_id: None,
            input_key: None,
            input_name: None,
            sync_comm_role: false,
            output_volume: None,
            input_volume: None,
        };
        assert!(scheme_matches_audio(&speaker_only, &audio));
        assert!(scheme_matches_audio(&cfg.schemes[0], &audio));
        assert!(!scheme_matches_audio(&cfg.schemes[1], &audio));

        cfg.schemes[1].output_id = Some("offline-dev".into());
        cfg.schemes[1].output_key = Some("OFFLINE_KEY".into());
        cfg.schemes[1].output_name = Some("Offline".into());
        assert!(!scheme_devices_online(&cfg.schemes[1], &audio));
    }
}
