use std::collections::{HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::core::model::AudioFlow;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DiagnosticSeverity {
    Ok,
    Info,
    Warn,
}

/// Platform-neutral hardware topology facts collected by each OS backend
/// (Windows CoreAudio/cfgmgr32, future macOS CoreAudio/IOKit).
#[derive(Debug, Clone)]
pub struct RawEndpointTopology {
    pub name: String,
    pub flow: AudioFlow,
    pub hardware_key: String,
    pub is_default: bool,
    pub is_virtual: bool,
    pub bus_type: String,
    pub parent_hub_id: Option<String>,
    pub parent_hub_name: Option<String>,
    pub is_behind_hub: bool,
    pub hub_device_count: Option<usize>,
    pub sample_rate_hz: Option<u32>,
    pub channels: Option<u16>,
    pub bits_per_sample: Option<u16>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EndpointTopologyInfo {
    pub name: String,
    pub flow: AudioFlow,
    pub hardware_key: String,
    pub is_default: bool,
    pub is_virtual: bool,
    pub bus_type: String,
    pub parent_hub_id: Option<String>,
    pub parent_hub_name: Option<String>,
    pub is_behind_hub: bool,
    pub hub_device_count: Option<usize>,
    pub sample_rate_hz: Option<u32>,
    pub channels: Option<u16>,
    pub bits_per_sample: Option<u16>,
    pub issue_level: DiagnosticSeverity,
    pub issues: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioDiagnosticsReport {
    pub platform: String,
    pub supported: bool,
    pub checked_at_ms: u64,
    pub overall_severity: DiagnosticSeverity,
    pub summary: String,
    pub tips: Vec<String>,
    pub devices: Vec<EndpointTopologyInfo>,
}

pub fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn max_severity(a: DiagnosticSeverity, b: DiagnosticSeverity) -> DiagnosticSeverity {
    match (a, b) {
        (DiagnosticSeverity::Warn, _) | (_, DiagnosticSeverity::Warn) => DiagnosticSeverity::Warn,
        (DiagnosticSeverity::Info, _) | (_, DiagnosticSeverity::Info) => DiagnosticSeverity::Info,
        _ => DiagnosticSeverity::Ok,
    }
}

fn physical_device_group_key(item: &RawEndpointTopology) -> String {
    let hk = item.hardware_key.trim().to_ascii_uppercase();
    if !hk.is_empty() {
        hk
    } else {
        item.name.trim().to_ascii_lowercase()
    }
}

pub fn build_diagnostics_report(
    platform: &str,
    supported: bool,
    checked_at_ms: u64,
    raw: Vec<RawEndpointTopology>,
    unsupported_summary: Option<&str>,
) -> AudioDiagnosticsReport {
    if !supported {
        return AudioDiagnosticsReport {
            platform: platform.to_string(),
            supported: false,
            checked_at_ms,
            overall_severity: DiagnosticSeverity::Info,
            summary: unsupported_summary
                .unwrap_or("当前平台暂未实现接口拓扑检测")
                .to_string(),
            tips: vec!["跨平台诊断接口已预留，接入对应系统底层接口后即可启用。".to_string()],
            devices: Vec::new(),
        };
    }

    // Group distinct physical USB audio devices per non-root hub (speaker+mic of the same headset count as 1).
    let mut hub_audio_groups: HashMap<String, HashSet<String>> = HashMap::new();
    let mut hub_audio_names: HashMap<String, Vec<String>> = HashMap::new();
    for item in &raw {
        if item.is_virtual || !item.is_behind_hub {
            continue;
        }
        let Some(ref hub_id) = item.parent_hub_id else {
            continue;
        };
        let key = physical_device_group_key(item);
        let entry = hub_audio_groups.entry(hub_id.clone()).or_default();
        if entry.insert(key) {
            hub_audio_names
                .entry(hub_id.clone())
                .or_default()
                .push(item.name.clone());
        }
    }

    let mut overall = DiagnosticSeverity::Ok;
    let mut tips: Vec<String> = Vec::new();
    let mut saw_shared_hub = false;
    let mut saw_crowded_hub = false;
    let mut saw_high_channels = false;
    let mut saw_bt = false;

    let mut devices = Vec::with_capacity(raw.len());
    for item in raw {
        let mut issue_level = DiagnosticSeverity::Ok;
        let mut issues = Vec::new();

        if !item.is_virtual && item.is_behind_hub {
            let hub_label = item
                .parent_hub_name
                .as_deref()
                .filter(|s| !s.is_empty())
                .unwrap_or("USB 集线器");
            let audio_count = item
                .parent_hub_id
                .as_ref()
                .and_then(|id| hub_audio_groups.get(id))
                .map(HashSet::len)
                .unwrap_or(1);
            let total_children = item.hub_device_count.unwrap_or(audio_count);

            if audio_count >= 2 {
                saw_shared_hub = true;
                issue_level = max_severity(issue_level, DiagnosticSeverity::Warn);
                let peer_names = item
                    .parent_hub_id
                    .as_ref()
                    .and_then(|id| hub_audio_names.get(id))
                    .map(|list| list.join("、"))
                    .unwrap_or_default();
                issues.push(format!(
                    "与多台音频设备共用 {hub_label}（共 {total_children} 个设备：{peer_names}），建议拆到直连 USB 口"
                ));
            } else if total_children >= 3 {
                saw_crowded_hub = true;
                issue_level = max_severity(issue_level, DiagnosticSeverity::Warn);
                issues.push(format!(
                    "连接在 {hub_label} 下，该集线器共挂载 {total_children} 个设备，建议优先换到直连口"
                ));
            } else {
                issue_level = max_severity(issue_level, DiagnosticSeverity::Info);
                issues.push(format!(
                    "经过非根集线器 {hub_label}（共 {total_children} 个设备），若偶发杂音可尝试直连口"
                ));
            }
        }

        if !item.is_virtual && item.flow == AudioFlow::Render {
            if let Some(ch) = item.channels {
                if ch >= 6 {
                    saw_high_channels = true;
                    let level = if item.is_behind_hub {
                        DiagnosticSeverity::Warn
                    } else {
                        DiagnosticSeverity::Info
                    };
                    issue_level = max_severity(issue_level, level);
                    issues.push(format!(
                        "当前为 {ch} 声道模式，对 USB 等时带宽更敏感；若偶发滋滋声可尝试切回 2 声道对比"
                    ));
                }
            }
        }

        if !item.is_virtual && item.bus_type == "Bluetooth" {
            saw_bt = true;
            issue_level = max_severity(issue_level, DiagnosticSeverity::Info);
            issues.push("蓝牙设备在麦克风同开时可能切换通话模式并降低音质".to_string());
        }

        overall = max_severity(overall, issue_level);
        devices.push(EndpointTopologyInfo {
            name: item.name,
            flow: item.flow,
            hardware_key: item.hardware_key,
            is_default: item.is_default,
            is_virtual: item.is_virtual,
            bus_type: item.bus_type,
            parent_hub_id: item.parent_hub_id,
            parent_hub_name: item.parent_hub_name,
            is_behind_hub: item.is_behind_hub,
            hub_device_count: item.hub_device_count,
            sample_rate_hz: item.sample_rate_hz,
            channels: item.channels,
            bits_per_sample: item.bits_per_sample,
            issue_level,
            issues,
        });
    }

    // Check default output/input sample-rate mismatch across physical devices
    let def_out_sr = devices
        .iter()
        .find(|d| d.flow == AudioFlow::Render && d.is_default && !d.is_virtual)
        .and_then(|d| d.sample_rate_hz);
    let def_in_sr = devices
        .iter()
        .find(|d| d.flow == AudioFlow::Capture && d.is_default && !d.is_virtual)
        .and_then(|d| d.sample_rate_hz);
    if let (Some(out_sr), Some(in_sr)) = (def_out_sr, def_in_sr) {
        if out_sr != in_sr {
            overall = max_severity(overall, DiagnosticSeverity::Info);
            tips.push(format!(
                "当前默认输出采样率（{out_sr} Hz）与默认麦克风（{in_sr} Hz）不一致，建议统一为 48000 Hz 以减少重采样。"
            ));
        }
    }

    if saw_shared_hub {
        tips.push(
            "检测到多台物理音频设备共用同一个非根 USB Hub；即使都插在主板背面，也可能走的是同一颗板载 Hub 芯片，建议将耳机换插到蓝色/青蓝色 USB 3.2 直连口。"
                .to_string(),
        );
    }
    if saw_crowded_hub {
        tips.push(
            "有音频设备所在的 USB Hub 挂载了 3 个及以上设备，建议将其挪到直连根集线器的独立 USB 口。"
                .to_string(),
        );
    }
    if saw_high_channels {
        tips.push(
            "检测到多声道输出（如 7.1 / 8 声道）；若游戏或语音中偶发滋滋声，可在系统声音设置/驱动中测试切换为 2 声道（立体声）。"
                .to_string(),
        );
    }
    if saw_bt {
        tips.push("检测到蓝牙音频设备，游戏/语音场景建议优先使用有线或 2.4GHz 独立接收器。".to_string());
    }
    if saw_shared_hub || saw_crowded_hub {
        tips.push(
            "建议同时在设备管理器中关闭对应 USB 集线器「电源管理 → 允许计算机关闭此设备以节约电源」。"
                .to_string(),
        );
    }

    // Sort physical devices first, default first, warnings first
    devices.sort_by(|a, b| {
        a.is_virtual
            .cmp(&b.is_virtual)
            .then_with(|| {
                let rank = |s: DiagnosticSeverity| match s {
                    DiagnosticSeverity::Warn => 0,
                    DiagnosticSeverity::Info => 1,
                    DiagnosticSeverity::Ok => 2,
                };
                rank(a.issue_level).cmp(&rank(b.issue_level))
            })
            .then_with(|| b.is_default.cmp(&a.is_default))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    let summary = match overall {
        DiagnosticSeverity::Warn if saw_shared_hub => {
            "发现多个音频设备共用同一个 USB 集线器，建议拆分至直连 USB 口".to_string()
        }
        DiagnosticSeverity::Warn => "发现值得关注的接口或带宽风险项，请查看下方设备详情".to_string(),
        DiagnosticSeverity::Info => "接口拓扑未发现明显冲突，存在可参考的优化提示".to_string(),
        DiagnosticSeverity::Ok => "当前在线物理音频设备接口拓扑良好（均未挤在共用 USB Hub 下）".to_string(),
    };

    AudioDiagnosticsReport {
        platform: platform.to_string(),
        supported: true,
        checked_at_ms,
        overall_severity: overall,
        summary,
        tips,
        devices,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw_usb(
        name: &str,
        flow: AudioFlow,
        hk: &str,
        hub: Option<&str>,
        behind: bool,
        count: Option<usize>,
        channels: Option<u16>,
    ) -> RawEndpointTopology {
        RawEndpointTopology {
            name: name.into(),
            flow,
            hardware_key: hk.into(),
            is_default: true,
            is_virtual: false,
            bus_type: "USB".into(),
            parent_hub_id: hub.map(ToString::to_string),
            parent_hub_name: hub.map(|_| "Generic USB Hub".to_string()),
            is_behind_hub: behind,
            hub_device_count: count,
            sample_rate_hz: Some(48000),
            channels,
            bits_per_sample: Some(16),
        }
    }

    #[test]
    fn shared_hub_warns_only_for_distinct_physical_audio_devices() {
        // Same headset speaker + mic behind a hub with only 2 children -> NOT a shared-audio warning
        let single_headset = vec![
            raw_usb("G5Plus", AudioFlow::Render, "USB\\VID_2D99&PID_0028", Some("hub-1"), true, Some(1), Some(2)),
            raw_usb("InG5Plus", AudioFlow::Capture, "USB\\VID_2D99&PID_0028", Some("hub-1"), true, Some(1), Some(1)),
        ];
        let rep1 = build_diagnostics_report("windows", true, 1000, single_headset, None);
        assert_eq!(rep1.overall_severity, DiagnosticSeverity::Info);

        // Two distinct USB audio devices behind same hub -> WARN
        let shared = vec![
            raw_usb("G5Plus", AudioFlow::Render, "USB\\VID_2D99&PID_0028", Some("hub-1"), true, Some(3), Some(8)),
            raw_usb("G1500", AudioFlow::Render, "USB\\VID_35BB&PID_B001", Some("hub-1"), true, Some(3), Some(2)),
        ];
        let rep2 = build_diagnostics_report("windows", true, 1000, shared, None);
        assert_eq!(rep2.overall_severity, DiagnosticSeverity::Warn);
        assert!(rep2.summary.contains("共用同一个 USB 集线器"));
        assert!(rep2.tips.iter().any(|t| t.contains("7.1") || t.contains("8 声道")));
    }

    #[test]
    fn direct_root_hub_reports_ok_and_macos_stub_graceful() {
        let direct = vec![
            raw_usb("G5Plus", AudioFlow::Render, "USB\\VID_2D99&PID_0028", Some("root-hub"), false, Some(5), Some(2)),
            raw_usb("G1500", AudioFlow::Render, "USB\\VID_35BB&PID_B001", Some("root-hub"), false, Some(5), Some(2)),
        ];
        let rep_ok = build_diagnostics_report("windows", true, 1000, direct, None);
        assert_eq!(rep_ok.overall_severity, DiagnosticSeverity::Ok);

        let rep_mac = build_diagnostics_report("macos", false, 1000, vec![], Some("macOS 暂未接入"));
        assert!(!rep_mac.supported);
        assert_eq!(rep_mac.overall_severity, DiagnosticSeverity::Info);
    }
}
