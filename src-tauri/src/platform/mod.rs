use crate::core::diagnostics::AudioDiagnosticsReport;
use crate::core::model::{AudioDevice, AudioFlow, AudioSnapshot, ProcessInfo};

#[cfg(windows)]
pub mod windows_audio;
#[cfg(windows)]
pub mod windows_process;

#[cfg(target_os = "macos")]
pub mod macos_stub;

#[derive(Debug, Clone)]
pub struct ProcessSnapshot {
    pub running_processes: Vec<ProcessInfo>,
    pub effective_foreground_pid: Option<u32>,
    pub effective_foreground_name: Option<String>,
    pub effective_foreground_title: Option<String>,
}

#[derive(Debug, Clone)]
pub enum BackendEvent {
    AudioDevicesChanged,
    ForegroundChanged,
}

/// Cross-platform audio device enumeration, default endpoint switching, and volume/mute control.
pub trait AudioBackend: Send + Sync {
    fn list_devices(&self) -> Result<AudioSnapshot, String>;
    fn set_default_device(
        &self,
        flow: AudioFlow,
        device_id: &str,
        include_comm: bool,
    ) -> Result<(), String>;
    fn set_endpoint_volume(&self, device_id: &str, volume_percent: u8) -> Result<(), String>;
    fn set_endpoint_mute(&self, device_id: &str, muted: bool) -> Result<(), String>;
    /// Inspects active audio endpoint bus/hub topology and formats on demand (zero background overhead).
    fn collect_port_diagnostics(&self) -> Result<AudioDiagnosticsReport, String>;
}

/// Cross-platform process list, foreground window, and remote session observer.
pub trait ProcessObserver: Send + Sync {
    /// Lightweight snapshot for background rule evaluation.
    fn snapshot_for_eval(
        &self,
        need_process_scan: bool,
        need_full_paths: bool,
        need_titles: bool,
    ) -> ProcessSnapshot;

    /// Full process list with visible window titles, called on-demand by UI pickers.
    fn list_for_picker(&self) -> Vec<ProcessInfo>;

    /// Returns true if the OS reports an active remote desktop session.
    fn is_remote_session(&self) -> bool;
}

/// Sorts devices so that the currently active system default device always appears first.
pub fn sort_devices_default_first(devices: &mut [AudioDevice]) {
    devices.sort_by(|a, b| {
        b.is_default
            .cmp(&a.is_default)
            .then_with(|| b.is_comm_default.cmp(&a.is_comm_default))
            .then_with(|| a.is_virtual.cmp(&b.is_virtual))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
}
