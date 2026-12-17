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

/// Evaluates which enabled scene rules currently satisfy their trigger conditions.
pub fn evaluate_matching_scenes<'a>(
    scenes: &'a [SceneRule],
    procs: &ProcessSnapshot,
) -> Vec<(&'a SceneRule, bool)> {
    let fg_pid = procs.effective_foreground_pid;
    let mut matched = Vec::new();

    for rule in scenes.iter().filter(|r| r.enabled && !r.process_names.is_empty()) {
        let mut is_fg = false;
        let mut is_running = false;

        for p in &procs.running_processes {
            if process_matches_rule(rule, &p.name, &p.exe_path) {
                is_running = true;
                if fg_pid == Some(p.pid) {
                    is_fg = true;
                }
            }
        }

        // Handle case where foreground PID name was captured even if snapshot raced.
        if !is_fg {
            if let Some(fg_name) = &procs.effective_foreground_name {
                if process_matches_rule(rule, fg_name, fg_name) {
                    is_fg = true;
                    is_running = true;
                }
            }
        }

        let satisfied = match rule.trigger_mode {
            SceneTriggerMode::ForegroundWindow => is_fg,
            SceneTriggerMode::ProcessRunning => is_running,
        };

        if satisfied {
            matched.push((rule, is_fg));
        }
    }

    matched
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

pub fn resolve_device<'a>(
    devices: &'a [AudioDevice],
    hardware_key: Option<&str>,
) -> Option<&'a AudioDevice> {
    let key = hardware_key?.trim();
    if key.is_empty() {
        return None;
    }
    let key_upper = key.to_ascii_uppercase();
    // Prefer exact hardware_key or prefix match (e.g. USB\VID_XXXX&PID_YYYY), then endpoint ID fallback.
    devices
        .iter()
        .find(|d| {
            let hk = d.hardware_key.to_ascii_uppercase();
            !hk.is_empty() && (hk == key_upper || hk.starts_with(&key_upper))
        })
        .or_else(|| devices.iter().find(|d| d.id == key))
}

fn find_scheme<'a>(config: &'a PersistedConfig, id: &str) -> Option<&'a Scheme> {
    config.schemes.iter().find(|s| s.id == id)
}

fn default_or_fallback_scheme<'a>(config: &'a PersistedConfig, settings: &AppSettings) -> &'a Scheme {
    find_scheme(config, &settings.default_scheme_id)
        .or_else(|| config.schemes.first())
        .expect("at least one scheme must exist")
}

/// Core stateless-friendly arbiter: updates activation timestamps, checks manual override,
/// arbitrates concurrent scenes, and computes target speaker/mic endpoints.
pub fn evaluate_arbiter(
    config: &PersistedConfig,
    runtime_mode: &RuntimeMode,
    audio: &AudioSnapshot,
    procs: &ProcessSnapshot,
    activation_seq: &mut HashMap<String, u64>,
    seq_counter: &mut u64,
) -> ArbitrationOutcome {
    let matched = evaluate_matching_scenes(&config.scenes, procs);
    let matched_ids: Vec<String> = matched.iter().map(|(r, _)| r.id.clone()).collect();
    let matched_set: HashSet<&str> = matched_ids.iter().map(String::as_str).collect();

    // Update LIFO activation sequence only for newly activated scenes; clear exited ones.
    activation_seq.retain(|id, _| matched_set.contains(id.as_str()));
    for id in &matched_ids {
        if !activation_seq.contains_key(id) {
            *seq_counter += 1;
            activation_seq.insert(id.clone(), *seq_counter);
        }
    }

    // Release ManualOverride automatically once all suppressed scene processes have exited.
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

    if let RuntimeMode::ManualOverride { scheme_id, .. } = &next_mode {
        let scheme = find_scheme(config, scheme_id)
            .unwrap_or_else(|| default_or_fallback_scheme(config, &config.settings));
        let out_dev = resolve_device(&audio.speakers, scheme.output_key.as_deref());
        let in_dev = resolve_device(&audio.microphones, scheme.input_key.as_deref());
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
            sync_comm_role: scheme.sync_comm_role,
        };
    }

    if let Some(winner) = pick_winning_scene(&matched, config.settings.scene_conflict_policy, activation_seq) {
        let out_dev = resolve_device(&audio.speakers, winner.output_key.as_deref());
        let in_dev = resolve_device(&audio.microphones, winner.input_key.as_deref());
        return ArbitrationOutcome {
            runtime_mode: RuntimeMode::Auto,
            active_scheme_id: config.active_scheme_id.clone(),
            source: ActiveSource::Scene(winner.id.clone()),
            source_name: winner.name.clone(),
            matched_scene_ids: matched_ids,
            target_output_id: out_dev.map(|d| d.id.clone()),
            target_output_name: out_dev.map(|d| d.name.clone()),
            target_input_id: in_dev.map(|d| d.id.clone()),
            target_input_name: in_dev.map(|d| d.name.clone()),
            sync_comm_role: winner.sync_comm_role,
        };
    }

    // No scene satisfied: fall back to the configured default scheme (or user active scheme if auto-idle).
    let base_scheme = default_or_fallback_scheme(config, &config.settings);
    let out_dev = resolve_device(&audio.speakers, base_scheme.output_key.as_deref());
    let in_dev = resolve_device(&audio.microphones, base_scheme.input_key.as_deref());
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
                },
                AudioDevice {
                    id: "hs-1".into(),
                    hardware_key: "USB\\VID_2D99&PID_0028".into(),
                    name: "G5Plus Headset".into(),
                    flow: AudioFlow::Render,
                    is_default: false,
                    is_comm_default: false,
                    is_virtual: false,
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
                },
                AudioDevice {
                    id: "mic-hs".into(),
                    hardware_key: "USB\\VID_2D99&PID_0028".into(),
                    name: "InG5Plus".into(),
                    flow: AudioFlow::Capture,
                    is_default: false,
                    is_comm_default: false,
                    is_virtual: false,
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
            ],
            scenes: vec![
                SceneRule {
                    id: "scene-game".into(),
                    name: "游戏模式".into(),
                    enabled: true,
                    priority: 10,
                    trigger_mode: SceneTriggerMode::ForegroundWindow,
                    process_names: vec!["game.exe".into()],
                    output_key: Some("USB\\VID_2D99&PID_0028".into()),
                    input_key: Some("USB\\VID_2D99&PID_0028".into()),
                    sync_comm_role: true,
                },
                SceneRule {
                    id: "scene-meeting".into(),
                    name: "会议模式".into(),
                    enabled: true,
                    priority: 20,
                    trigger_mode: SceneTriggerMode::ForegroundWindow,
                    process_names: vec!["meeting.exe".into()],
                    output_key: Some("USB\\VID_2D99&PID_0028".into()),
                    input_key: Some("USB\\VID_2D99&PID_0028".into()),
                    sync_comm_role: true,
                },
            ],
            settings: AppSettings::default(),
            active_scheme_id: "builtin-speaker".into(),
        }
    }

    fn procs(items: &[(u32, &str)], fg_pid: Option<u32>) -> ProcessSnapshot {
        let fg_name = fg_pid.and_then(|pid| {
            items
                .iter()
                .find(|(p, _)| *p == pid)
                .map(|(_, n)| (*n).to_string())
        });
        ProcessSnapshot {
            running_processes: items
                .iter()
                .map(|(pid, name)| ProcessInfo {
                    pid: *pid,
                    name: (*name).into(),
                    exe_path: (*name).into(),
                    window_title: None,
                })
                .collect(),
            effective_foreground_pid: fg_pid,
            effective_foreground_name: fg_name,
        }
    }

    #[test]
    fn foreground_scene_overrides_default_scheme_and_restores_on_unfocus() {
        let cfg = make_config();
        let audio = make_audio();
        let mut seq_map = HashMap::new();
        let mut seq = 0;

        // Game in background only -> ForegroundWindow rule does NOT trigger
        let out_bg = evaluate_arbiter(
            &cfg,
            &RuntimeMode::Auto,
            &audio,
            &procs(&[(10, "game.exe"), (20, "chrome.exe")], Some(20)),
            &mut seq_map,
            &mut seq,
        );
        assert_eq!(out_bg.source, ActiveSource::Scheme("builtin-speaker".into()));

        // Game in foreground -> switches to headset
        let out_fg = evaluate_arbiter(
            &cfg,
            &RuntimeMode::Auto,
            &audio,
            &procs(&[(10, "game.exe"), (20, "chrome.exe")], Some(10)),
            &mut seq_map,
            &mut seq,
        );
        assert_eq!(out_fg.source, ActiveSource::Scene("scene-game".into()));
        assert_eq!(out_fg.target_output_id.as_deref(), Some("hs-1"));

        // Game leaves foreground -> restores default speaker scheme
        let out_after = evaluate_arbiter(
            &cfg,
            &RuntimeMode::Auto,
            &audio,
            &procs(&[(10, "game.exe"), (20, "chrome.exe")], Some(20)),
            &mut seq_map,
            &mut seq,
        );
        assert_eq!(
            out_after.source,
            ActiveSource::Scheme("builtin-speaker".into())
        );
    }

    #[test]
    fn simultaneous_scenes_arbitrate_by_priority_then_focus_then_recent_and_fallback() {
        let mut cfg = make_config();
        cfg.scenes[0].trigger_mode = SceneTriggerMode::ProcessRunning;
        cfg.scenes[1].trigger_mode = SceneTriggerMode::ProcessRunning;
        let audio = make_audio();
        let mut seq_map = HashMap::new();
        let mut seq = 0;

        // Both running: meeting (prio 20) beats game (prio 10)
        let out_both = evaluate_arbiter(
            &cfg,
            &RuntimeMode::Auto,
            &audio,
            &procs(&[(10, "game.exe"), (30, "meeting.exe")], Some(10)),
            &mut seq_map,
            &mut seq,
        );
        assert_eq!(out_both.source, ActiveSource::Scene("scene-meeting".into()));

        // Meeting exits, game still running -> falls back to game (NOT default scheme!)
        let out_fallback = evaluate_arbiter(
            &cfg,
            &RuntimeMode::Auto,
            &audio,
            &procs(&[(10, "game.exe")], Some(10)),
            &mut seq_map,
            &mut seq,
        );
        assert_eq!(out_fallback.source, ActiveSource::Scene("scene-game".into()));

        // Equal priority: foreground window wins over background running process
        cfg.scenes[1].priority = 10;
        let out_tie_fg = evaluate_arbiter(
            &cfg,
            &RuntimeMode::Auto,
            &audio,
            &procs(&[(10, "game.exe"), (30, "meeting.exe")], Some(10)),
            &mut seq_map,
            &mut seq,
        );
        assert_eq!(out_tie_fg.source, ActiveSource::Scene("scene-game".into()));
    }

    #[test]
    fn manual_scheme_override_holds_while_suppressed_scene_runs_and_releases_on_exit() {
        let cfg = make_config();
        let audio = make_audio();
        let mut seq_map = HashMap::new();
        let mut seq = 0;

        let mode = RuntimeMode::ManualOverride {
            scheme_id: "builtin-speaker".into(),
            suppressed_scene_ids: vec!["scene-game".into()],
        };

        // Game still running & foreground -> ManualOverride stays active!
        let out_held = evaluate_arbiter(
            &cfg,
            &mode,
            &audio,
            &procs(&[(10, "game.exe")], Some(10)),
            &mut seq_map,
            &mut seq,
        );
        assert_eq!(out_held.source, ActiveSource::Scheme("builtin-speaker".into()));
        assert!(matches!(
            out_held.runtime_mode,
            RuntimeMode::ManualOverride { .. }
        ));

        // Game closes -> ManualOverride automatically releases back to Auto
        let out_released = evaluate_arbiter(
            &cfg,
            &mode,
            &audio,
            &procs(&[(20, "chrome.exe")], Some(20)),
            &mut seq_map,
            &mut seq,
        );
        assert_eq!(out_released.runtime_mode, RuntimeMode::Auto);
    }

    #[test]
    fn most_recent_policy_picks_latest_triggered_scene() {
        let mut cfg = make_config();
        cfg.scenes[0].trigger_mode = SceneTriggerMode::ProcessRunning;
        cfg.scenes[1].trigger_mode = SceneTriggerMode::ProcessRunning;
        cfg.settings.scene_conflict_policy = SceneConflictPolicy::MostRecent;
        let audio = make_audio();
        let mut seq_map = HashMap::new();
        let mut seq = 0;

        // Start meeting (prio 20) first
        let first = evaluate_arbiter(
            &cfg,
            &RuntimeMode::Auto,
            &audio,
            &procs(&[(30, "meeting.exe")], Some(30)),
            &mut seq_map,
            &mut seq,
        );
        assert_eq!(first.source, ActiveSource::Scene("scene-meeting".into()));

        // Then game (prio 10) starts -> MostRecent selects game even though prio is lower
        let second = evaluate_arbiter(
            &cfg,
            &RuntimeMode::Auto,
            &audio,
            &procs(&[(30, "meeting.exe"), (10, "game.exe")], Some(30)),
            &mut seq_map,
            &mut seq,
        );
        assert_eq!(second.source, ActiveSource::Scene("scene-game".into()));
    }

    #[test]
    fn sort_devices_pins_default_first_and_matches_process_case_insensitively() {
        let mut devices = vec![
            AudioDevice {
                id: "b".into(),
                hardware_key: "USB\\VID_1111&PID_2222".into(),
                name: "B Speaker".into(),
                flow: AudioFlow::Render,
                is_default: false,
                is_comm_default: false,
                is_virtual: false,
            },
            AudioDevice {
                id: "a".into(),
                hardware_key: "USB\\VID_3333&PID_4444".into(),
                name: "Z Active Speaker".into(),
                flow: AudioFlow::Render,
                is_default: true,
                is_comm_default: true,
                is_virtual: false,
            },
        ];
        crate::platform::sort_devices_default_first(&mut devices);
        assert_eq!(devices[0].id, "a");

        let rule = SceneRule {
            id: "r1".into(),
            name: "test".into(),
            enabled: true,
            priority: 1,
            trigger_mode: SceneTriggerMode::ForegroundWindow,
            process_names: vec!["CS2.EXE".into()],
            output_key: None,
            input_key: None,
            sync_comm_role: true,
        };
        assert!(process_matches_rule(&rule, "cs2.exe", "C:\\Games\\cs2.exe"));
    }
}
