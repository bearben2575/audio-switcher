use std::fs;
use std::path::PathBuf;

use crate::core::model::{AppSettings, AudioSnapshot, PersistedConfig, Scheme};

pub fn config_file_path() -> PathBuf {
    let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    base.join("com.local.audio-switcher").join("config.json")
}

fn pick_initial_key(devices: &[crate::core::model::AudioDevice], keywords: &[&str]) -> Option<String> {
    for kw in keywords {
        let kw_lower = kw.to_ascii_lowercase();
        if let Some(d) = devices
            .iter()
            .find(|d| !d.is_virtual && d.name.to_ascii_lowercase().contains(&kw_lower))
        {
            return Some(if d.hardware_key.is_empty() {
                d.id.clone()
            } else {
                d.hardware_key.clone()
            });
        }
    }
    devices
        .iter()
        .find(|d| d.is_default)
        .or_else(|| devices.iter().find(|d| !d.is_virtual))
        .map(|d| {
            if d.hardware_key.is_empty() {
                d.id.clone()
            } else {
                d.hardware_key.clone()
            }
        })
}

pub fn default_config(audio: &AudioSnapshot) -> PersistedConfig {
    let speaker_out = pick_initial_key(&audio.speakers, &["speaker", "音响", "bar", "g1500"]);
    let speaker_in = pick_initial_key(&audio.microphones, &["g1500", "speaker", "音响"]);
    let headset_out = pick_initial_key(&audio.speakers, &["headset", "headphone", "耳机", "g5plus"]);
    let headset_in = pick_initial_key(&audio.microphones, &["g5plus", "headset", "耳机"]);

    PersistedConfig {
        schemes: vec![
            Scheme {
                id: "builtin-speaker".to_string(),
                name: "日常音响".to_string(),
                is_builtin: true,
                output_key: speaker_out,
                input_key: speaker_in,
                sync_comm_role: true,
            },
            Scheme {
                id: "builtin-headset".to_string(),
                name: "沉浸耳机".to_string(),
                is_builtin: true,
                output_key: headset_out.clone(),
                input_key: headset_in.clone(),
                sync_comm_role: true,
            },
            Scheme {
                id: "builtin-comms".to_string(),
                name: "语音沟通".to_string(),
                is_builtin: true,
                output_key: headset_out,
                input_key: headset_in,
                sync_comm_role: true,
            },
        ],
        scenes: Vec::new(),
        settings: AppSettings::default(),
        active_scheme_id: "builtin-speaker".to_string(),
    }
}

pub fn load_or_init_config(audio: &AudioSnapshot) -> PersistedConfig {
    let path = config_file_path();
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(mut cfg) = serde_json::from_str::<PersistedConfig>(&raw) {
            if !cfg.schemes.is_empty() {
                if !cfg.schemes.iter().any(|s| s.id == cfg.settings.default_scheme_id) {
                    cfg.settings.default_scheme_id = cfg.schemes[0].id.clone();
                }
                return cfg;
            }
        }
    }
    let cfg = default_config(audio);
    let _ = save_config(&cfg);
    cfg
}

pub fn save_config(cfg: &PersistedConfig) -> Result<(), String> {
    let path = config_file_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create config dir failed: {e}"))?;
    }
    let json = serde_json::to_string_pretty(cfg).map_err(|e| format!("serialize failed: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json).map_err(|e| format!("write temp config failed: {e}"))?;
    fs::rename(&tmp, &path).map_err(|e| format!("rename config failed: {e}"))?;
    Ok(())
}
