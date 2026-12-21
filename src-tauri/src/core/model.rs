use serde::{Deserialize, Serialize};

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AudioFlow {
    Render,
    Capture,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioDevice {
    pub id: String,
    pub hardware_key: String,
    pub name: String,
    pub flow: AudioFlow,
    pub is_default: bool,
    pub is_comm_default: bool,
    pub is_virtual: bool,
    #[serde(default)]
    pub volume_percent: Option<u8>,
    #[serde(default)]
    pub is_muted: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioSnapshot {
    pub speakers: Vec<AudioDevice>,
    pub microphones: Vec<AudioDevice>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessInfo {
    pub pid: u32,
    pub name: String,
    pub exe_path: String,
    pub window_title: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Scheme {
    pub id: String,
    pub name: String,
    pub is_builtin: bool,
    #[serde(default)]
    pub output_id: Option<String>,
    pub output_key: Option<String>,
    #[serde(default)]
    pub output_name: Option<String>,
    #[serde(default)]
    pub input_id: Option<String>,
    pub input_key: Option<String>,
    #[serde(default)]
    pub input_name: Option<String>,
    pub sync_comm_role: bool,
    #[serde(default)]
    pub output_volume: Option<u8>,
    #[serde(default)]
    pub input_volume: Option<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SceneTriggerMode {
    ForegroundWindow,
    ProcessRunning,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SceneConflictPolicy {
    PriorityThenFocusThenRecent,
    PriorityOnly,
    MostRecent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SceneRule {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub priority: i32,
    pub trigger_mode: SceneTriggerMode,
    pub process_names: Vec<String>,
    #[serde(default)]
    pub window_title_keywords: Vec<String>,
    #[serde(default)]
    pub leave_delay_secs: u32,
    #[serde(default)]
    pub output_id: Option<String>,
    pub output_key: Option<String>,
    #[serde(default)]
    pub output_name: Option<String>,
    #[serde(default)]
    pub input_id: Option<String>,
    pub input_key: Option<String>,
    #[serde(default)]
    pub input_name: Option<String>,
    pub sync_comm_role: bool,
    #[serde(default)]
    pub output_volume: Option<u8>,
    #[serde(default)]
    pub input_volume: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub notifications_enabled: bool,
    pub scene_conflict_policy: SceneConflictPolicy,
    pub default_scheme_id: String,
    pub launch_at_startup: bool,
    pub minimize_to_tray_on_close: bool,
    #[serde(default)]
    pub scenes_paused: bool,
    #[serde(default = "default_true")]
    pub remote_guard_enabled: bool,
    #[serde(default = "default_true")]
    pub auto_check_updates: bool,
    #[serde(default)]
    pub hotkey_cycle_schemes: Option<String>,
    #[serde(default)]
    pub hotkey_switch_to_scene: Option<String>,
    #[serde(default)]
    pub hotkey_toggle_mic_mute: Option<String>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            notifications_enabled: true,
            scene_conflict_policy: SceneConflictPolicy::PriorityThenFocusThenRecent,
            default_scheme_id: "builtin-speaker".to_string(),
            launch_at_startup: false,
            minimize_to_tray_on_close: true,
            scenes_paused: false,
            remote_guard_enabled: true,
            auto_check_updates: true,
            hotkey_cycle_schemes: None,
            hotkey_switch_to_scene: None,
            hotkey_toggle_mic_mute: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersistedConfig {
    pub schemes: Vec<Scheme>,
    pub scenes: Vec<SceneRule>,
    pub settings: AppSettings,
    pub active_scheme_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum RuntimeMode {
    Auto,
    ManualOverride {
        scheme_id: String,
        suppressed_scene_ids: Vec<String>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectiveStatus {
    pub mode: RuntimeMode,
    pub active_source_kind: String,
    pub active_source_id: Option<String>,
    pub active_source_name: String,
    pub matched_scene_ids: Vec<String>,
    pub current_output_name: String,
    pub current_input_name: String,
    #[serde(default)]
    pub active_mic_muted: bool,
    #[serde(default)]
    pub remote_session_active: bool,
    #[serde(default)]
    pub scenes_paused: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppStatePayload {
    pub audio: AudioSnapshot,
    pub config: PersistedConfig,
    pub status: EffectiveStatus,
}
