use std::fs;
use std::path::{Path, PathBuf};

use crate::core::model::{
    normalize_nav_tab_order, AppSettings, AudioDevice, AudioSnapshot, PersistedConfig, Scheme,
};

pub fn config_dir_path() -> PathBuf {
    let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    base.join("com.local.audio-switcher")
}

pub fn config_file_path() -> PathBuf {
    config_dir_path().join("config.json")
}

struct InitialDevicePick {
    id: Option<String>,
    key: Option<String>,
    name: Option<String>,
}

fn pick_initial_target(devices: &[AudioDevice], keywords: &[&str]) -> InitialDevicePick {
    for kw in keywords {
        let kw_lower = kw.to_ascii_lowercase();
        if let Some(d) = devices
            .iter()
            .find(|d| !d.is_virtual && d.name.to_ascii_lowercase().contains(&kw_lower))
        {
            return InitialDevicePick {
                id: Some(d.id.clone()),
                key: if d.hardware_key.is_empty() {
                    None
                } else {
                    Some(d.hardware_key.clone())
                },
                name: Some(d.name.clone()),
            };
        }
    }
    if let Some(d) = devices
        .iter()
        .find(|d| d.is_default)
        .or_else(|| devices.iter().find(|d| !d.is_virtual))
    {
        InitialDevicePick {
            id: Some(d.id.clone()),
            key: if d.hardware_key.is_empty() {
                None
            } else {
                Some(d.hardware_key.clone())
            },
            name: Some(d.name.clone()),
        }
    } else {
        InitialDevicePick {
            id: None,
            key: None,
            name: None,
        }
    }
}

pub fn default_config(audio: &AudioSnapshot) -> PersistedConfig {
    let spk_out = pick_initial_target(&audio.speakers, &["speaker", "音响", "bar", "g1500"]);
    let spk_in = pick_initial_target(&audio.microphones, &["g1500", "speaker", "音响"]);
    let hs_out = pick_initial_target(&audio.speakers, &["headset", "headphone", "耳机", "g5plus"]);
    let hs_in = pick_initial_target(&audio.microphones, &["g5plus", "headset", "耳机"]);

    PersistedConfig {
        schemes: vec![
            Scheme {
                id: "builtin-speaker".to_string(),
                name: "日常音响".to_string(),
                is_builtin: true,
                output_id: spk_out.id,
                output_key: spk_out.key,
                output_name: spk_out.name,
                input_id: spk_in.id,
                input_key: spk_in.key,
                input_name: spk_in.name,
                sync_comm_role: true,
                output_volume: None,
                input_volume: None,
            },
            Scheme {
                id: "builtin-headset".to_string(),
                name: "沉浸耳机".to_string(),
                is_builtin: true,
                output_id: hs_out.id.clone(),
                output_key: hs_out.key.clone(),
                output_name: hs_out.name.clone(),
                input_id: hs_in.id.clone(),
                input_key: hs_in.key.clone(),
                input_name: hs_in.name.clone(),
                sync_comm_role: true,
                output_volume: None,
                input_volume: None,
            },
            Scheme {
                id: "builtin-comms".to_string(),
                name: "语音沟通".to_string(),
                is_builtin: true,
                output_id: hs_out.id,
                output_key: hs_out.key,
                output_name: hs_out.name,
                input_id: hs_in.id,
                input_key: hs_in.key,
                input_name: hs_in.name,
                sync_comm_role: true,
                output_volume: None,
                input_volume: None,
            },
        ],
        scenes: Vec::new(),
        settings: AppSettings::default(),
        active_scheme_id: "builtin-speaker".to_string(),
    }
}

fn validate_config(mut cfg: PersistedConfig) -> Option<PersistedConfig> {
    if cfg.schemes.is_empty() {
        return None;
    }
    if !cfg
        .schemes
        .iter()
        .any(|s| s.id == cfg.settings.default_scheme_id)
    {
        cfg.settings.default_scheme_id = cfg.schemes[0].id.clone();
    }
    if !cfg
        .schemes
        .iter()
        .any(|s| s.id == cfg.active_scheme_id)
    {
        cfg.active_scheme_id = cfg.settings.default_scheme_id.clone();
    }
    cfg.settings.nav_tab_order = normalize_nav_tab_order(&cfg.settings.nav_tab_order);
    Some(cfg)
}

pub fn load_or_init_config(audio: &AudioSnapshot) -> PersistedConfig {
    let path = config_file_path();
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(cfg) = serde_json::from_str::<PersistedConfig>(&raw) {
            if let Some(valid) = validate_config(cfg) {
                return valid;
            }
        }
    }
    let cfg = default_config(audio);
    let _ = save_config(&cfg);
    cfg
}

pub fn save_config(cfg: &PersistedConfig) -> Result<(), String> {
    save_config_to_path(cfg, &config_file_path())
}

pub fn save_config_to_path(cfg: &PersistedConfig, path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create config dir failed: {e}"))?;
    }
    let json = serde_json::to_string_pretty(cfg).map_err(|e| format!("serialize failed: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json).map_err(|e| format!("write temp config failed: {e}"))?;
    fs::rename(&tmp, path).map_err(|e| format!("rename config failed: {e}"))?;
    Ok(())
}

pub fn import_config_from_path(path: &Path) -> Result<PersistedConfig, String> {
    let raw = fs::read_to_string(path).map_err(|e| format!("读取配置文件失败: {e}"))?;
    let cfg: PersistedConfig =
        serde_json::from_str(&raw).map_err(|e| format!("配置文件格式无效: {e}"))?;
    validate_config(cfg).ok_or_else(|| "配置文件缺少有效的方案列表".to_string())
}
