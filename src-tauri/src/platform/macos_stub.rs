use crate::core::model::{AudioFlow, AudioSnapshot, ProcessInfo};
use crate::platform::{AudioBackend, ProcessObserver, ProcessSnapshot};

/// Placeholder macOS backend implementing the shared cross-platform traits.
/// When porting to macOS, implement CoreAudio (`AudioObjectGetPropertyData` /
/// `AudioObjectSetPropertyData`) and `NSWorkspace` running-application observation here.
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
}

pub struct MacosProcessObserver;

impl ProcessObserver for MacosProcessObserver {
    fn snapshot_for_eval(&self, _need_process_scan: bool, _need_full_paths: bool) -> ProcessSnapshot {
        ProcessSnapshot {
            running_processes: Vec::new(),
            effective_foreground_pid: None,
            effective_foreground_name: None,
        }
    }

    fn list_for_picker(&self) -> Vec<ProcessInfo> {
        Vec::new()
    }
}
