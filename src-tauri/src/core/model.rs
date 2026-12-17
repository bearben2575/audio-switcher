use serde::{Deserialize, Serialize};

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
    pub output_key: Option<String>,
    pub input_key: Option<String>,
    pub sync_comm_role: bool,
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
    pub output_key: Option<String>,
    pub input_key: Option<String>,
    pub sync_comm_role: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub notifications_enabled: bool,
    pub scene_conflict_policy: SceneConflictPolicy,
    pub default_scheme_id: String,
    pub launch_at_startup: bool,
    pub minimize_to_tray_on_close: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            notifications_enabled: true,
            scene_conflict_policy: SceneConflictPolicy::PriorityThenFocusThenRecent,
            default_scheme_id: "builtin-speaker".to_string(),
            launch_at_startup: false,
            minimize_to_tray_on_close: true,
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
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppStatePayload {
    pub audio: AudioSnapshot,
    pub config: PersistedConfig,
    pub status: EffectiveStatus,
}
