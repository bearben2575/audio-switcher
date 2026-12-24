use crate::core::diagnostics::{build_diagnostics_report, now_epoch_ms, AudioDiagnosticsReport};
use crate::core::model::{AudioFlow, AudioSnapshot, ProcessInfo};
use crate::platform::{AudioBackend, ProcessObserver, ProcessSnapshot};

/// Placeholder macOS backend implementing the shared cross-platform traits.
pub struct MacosAudioBackend;

impl AudioBackend for MacosAudioBackend {
    fn list_devices(&self) -> Result<AudioSnapshot, String> {
        Err("macOS CoreAudio backend not yet compiled on this platform".into())
    }

    fn set_default_device(
        &self,
        _flow: AudioFlow,
        _device_id: &str,
        _include_comm: bool,
    ) -> Result<(), String> {
        Err("macOS CoreAudio backend not yet compiled on this platform".into())
    }

    fn set_endpoint_volume(&self, _device_id: &str, _volume_percent: u8) -> Result<(), String> {
        Err("macOS CoreAudio backend not yet compiled on this platform".into())
    }

    fn set_endpoint_mute(&self, _device_id: &str, _muted: bool) -> Result<(), String> {
        Err("macOS CoreAudio backend not yet compiled on this platform".into())
    }

    fn collect_port_diagnostics(&self) -> Result<AudioDiagnosticsReport, String> {
        Ok(build_diagnostics_report(
            "macos",
            false,
            now_epoch_ms(),
            Vec::new(),
            Some("macOS 端口拓扑检测接口已预留（待接入 CoreAudio / IOKit 后启用）"),
        ))
    }
}

pub struct MacosProcessObserver;

impl ProcessObserver for MacosProcessObserver {
    fn snapshot_for_eval(
        &self,
        _need_process_scan: bool,
        _need_full_paths: bool,
        _need_titles: bool,
    ) -> ProcessSnapshot {
        ProcessSnapshot {
            running_processes: Vec::new(),
            effective_foreground_pid: None,
            effective_foreground_name: None,
            effective_foreground_title: None,
        }
    }

    fn list_for_picker(&self) -> Vec<ProcessInfo> {
        Vec::new()
    }

    fn is_remote_session(&self) -> bool {
        false
    }
}
