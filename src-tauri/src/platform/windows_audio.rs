use tokio::sync::mpsc::UnboundedSender;

use windows::core::{
    implement, interface, Error, HRESULT, IUnknown, IUnknown_Vtbl, GUID, PCWSTR, PROPVARIANT,
    PWSTR,
};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Get_DevNode_PropertyW, CM_Get_Parent, CM_Locate_DevNodeW, CM_LOCATE_DEVNODE_NORMAL,
    CR_BUFFER_SMALL, CR_SUCCESS,
};
use windows::Win32::Devices::Properties::{DEVPROPKEY, DEVPROPTYPE};
use windows::Win32::Foundation::{BOOL, LPARAM};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    eCapture, eCommunications, eConsole, eMultimedia, eRender, EDataFlow, ERole, IMMDevice,
    IMMDeviceCollection, IMMDeviceEnumerator, IMMNotificationClient, IMMNotificationClient_Impl,
    MMDeviceEnumerator, DEVICE_STATE, DEVICE_STATE_ACTIVE,
};
use windows::Win32::System::Com::StructuredStorage::PropVariantClear;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_APARTMENTTHREADED,
    STGM_READ,
};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, PROPERTYKEY};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, TranslateMessage, MSG,
};

use crate::core::model::{AudioDevice, AudioFlow, AudioSnapshot};
use crate::platform::{sort_devices_default_first, AudioBackend, BackendEvent};

const CLSID_POLICY_CONFIG_CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
const PKEY_DEVICE_FRIENDLY_NAME: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
    pid: 14,
};
const PKEY_DEVICE_DESC: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
    pid: 2,
};
const DEVPKEY_DEVICE_HARDWARE_IDS: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
    pid: 3,
};

#[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    unsafe fn get_mix_format(&self, name: PCWSTR, fmt: *mut *mut u8) -> HRESULT;
    unsafe fn get_device_format(
        &self,
        name: PCWSTR,
        is_default: BOOL,
        fmt: *mut *mut u8,
    ) -> HRESULT;
    unsafe fn reset_device(&self, name: PCWSTR, is_default: BOOL) -> HRESULT;
    unsafe fn get_device_format_2(
        &self,
        name: PCWSTR,
        is_default: BOOL,
        fmt: *mut *mut u8,
        fmt2: *mut *mut u8,
    ) -> HRESULT;
    unsafe fn get_processing_period(
        &self,
        name: PCWSTR,
        is_default: BOOL,
        default_period: *mut i64,
        min_period: *mut i64,
    ) -> HRESULT;
    unsafe fn set_processing_period(&self, name: PCWSTR, period: *const i64) -> HRESULT;
    unsafe fn get_share_mode(&self, name: PCWSTR, mode: *mut i32) -> HRESULT;
    unsafe fn set_share_mode(&self, name: PCWSTR, mode: i32) -> HRESULT;
    unsafe fn get_property_value(
        &self,
        name: PCWSTR,
        key: *const PROPERTYKEY,
        value: *mut PROPVARIANT,
    ) -> HRESULT;
    unsafe fn set_property_value(
        &self,
        name: PCWSTR,
        key: *const PROPERTYKEY,
        value: *const PROPVARIANT,
    ) -> HRESULT;
    unsafe fn set_default_endpoint(&self, device_id: PCWSTR, role: ERole) -> HRESULT;
    unsafe fn set_endpoint_visibility(&self, device_id: PCWSTR, visible: BOOL) -> HRESULT;
}

pub struct WindowsAudioBackend;

impl WindowsAudioBackend {
    pub fn new() -> Self {
        Self
    }
}

fn ensure_com_init() {
    unsafe {
        // Use STA so main/UI threads remain compatible with OleInitialize, and ignore RPC_E_CHANGED_MODE on MTA worker threads.
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
}

unsafe fn pwstr_to_string_and_free(ptr: PWSTR) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let s = ptr.to_string().unwrap_or_default();
    CoTaskMemFree(Some(ptr.as_ptr() as *const _));
    s
}

unsafe fn read_prop_string(store: &IPropertyStore, key: &PROPERTYKEY) -> Option<String> {
    let mut pv = store.GetValue(key).ok()?;
    let result = pv.to_string();
    let _ = PropVariantClear(&mut pv);
    if result.is_empty() {
        None
    } else {
        Some(result)
    }
}

unsafe fn read_device_name(device: &IMMDevice) -> String {
    if let Ok(store) = device.OpenPropertyStore(STGM_READ) {
        if let Some(name) = read_prop_string(&store, &PKEY_DEVICE_FRIENDLY_NAME) {
            return name;
        }
        if let Some(desc) = read_prop_string(&store, &PKEY_DEVICE_DESC) {
            return desc;
        }
    }
    String::from("Unknown Audio Device")
}

unsafe fn read_volume_and_mute(device: &IMMDevice) -> (Option<u8>, bool) {
    let Ok(ep_vol) = device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) else {
        return (None, false);
    };
    let vol = ep_vol
        .GetMasterVolumeLevelScalar()
        .ok()
        .map(|v| (v.clamp(0.0, 1.0) * 100.0).round() as u8);
    let muted = ep_vol.GetMute().map(|b| b.as_bool()).unwrap_or(false);
    (vol, muted)
}

/// Normalizes USB hardware IDs to `USB\VID_XXXX&PID_YYYY` so firmware revisions or MI suffixes never break matching.
fn normalize_hardware_key(raw_hwids: &[String]) -> (String, bool) {
    let mut first = String::new();
    let mut is_virtual = false;

    for h in raw_hwids {
        let trimmed = h.trim();
        if trimmed.is_empty() {
            continue;
        }
        if first.is_empty() {
            first = trimmed.to_string();
        }
        let upper = trimmed.to_ascii_uppercase();
        if upper.contains("VIRTUAL")
            || upper.contains("VBAUDIO")
            || upper.contains("NEVIRTUALDEVICE")
            || upper.starts_with("ROOT\\MEDIA")
        {
            is_virtual = true;
        }
        if upper.starts_with("USB\\VID_") {
            if let Some(pid_idx) = upper.find("&PID_") {
                let after_pid = &upper[pid_idx + 5..];
                let pid_len = after_pid.find('&').unwrap_or(after_pid.len());
                let base = &upper[..pid_idx + 5 + pid_len];
                return (base.to_string(), is_virtual);
            }
        }
    }
    (first, is_virtual)
}

fn query_parent_hardware_key(endpoint_id: &str, display_name: &str) -> (String, bool) {
    let dev_path: Vec<u16> = format!("SWD\\MMDEVAPI\\{endpoint_id}\0")
        .encode_utf16()
        .collect();
    unsafe {
        let mut dev_inst: u32 = 0;
        if CM_Locate_DevNodeW(
            &mut dev_inst,
            PCWSTR(dev_path.as_ptr()),
            CM_LOCATE_DEVNODE_NORMAL,
        ) != CR_SUCCESS
        {
            return (String::new(), is_virtual_name(display_name));
        }

        let mut parent_inst: u32 = 0;
        if CM_Get_Parent(&mut parent_inst, dev_inst, 0) != CR_SUCCESS {
            return (String::new(), is_virtual_name(display_name));
        }

        let mut prop_type = DEVPROPTYPE::default();
        let mut buf_size: u32 = 4096;
        let mut buf = vec![0u8; buf_size as usize];
        let mut cr = CM_Get_DevNode_PropertyW(
            parent_inst,
            &DEVPKEY_DEVICE_HARDWARE_IDS,
            &mut prop_type,
            Some(buf.as_mut_ptr()),
            &mut buf_size,
            0,
        );
        if cr == CR_BUFFER_SMALL && buf_size > 0 {
            buf.resize(buf_size as usize, 0);
            cr = CM_Get_DevNode_PropertyW(
                parent_inst,
                &DEVPKEY_DEVICE_HARDWARE_IDS,
                &mut prop_type,
                Some(buf.as_mut_ptr()),
                &mut buf_size,
                0,
            );
        }
        if cr != CR_SUCCESS || buf_size < 2 {
            return (String::new(), is_virtual_name(display_name));
        }

        let u16_slice =
            std::slice::from_raw_parts(buf.as_ptr() as *const u16, (buf_size as usize) / 2);
        let decoded = String::from_utf16_lossy(u16_slice);
        let hwids: Vec<String> = decoded
            .split('\0')
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .collect();
        let (key, mut virt) = normalize_hardware_key(&hwids);
        if !virt {
            virt = is_virtual_name(display_name);
        }
        (key, virt)
    }
}

fn is_virtual_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("virtual")
        || lower.contains("vb-audio")
        || lower.contains("cable ")
        || name.contains("虚拟")
}

unsafe fn get_default_id(
    enumerator: &IMMDeviceEnumerator,
    flow: EDataFlow,
    role: ERole,
) -> Option<String> {
    let dev = enumerator.GetDefaultAudioEndpoint(flow, role).ok()?;
    let ptr = dev.GetId().ok()?;
    let id = pwstr_to_string_and_free(ptr);
    if id.is_empty() {
        None
    } else {
        Some(id)
    }
}

unsafe fn enumerate_flow(
    enumerator: &IMMDeviceEnumerator,
    data_flow: EDataFlow,
    flow: AudioFlow,
) -> Result<Vec<AudioDevice>, String> {
    let default_id = get_default_id(enumerator, data_flow, eConsole);
    let comm_id = get_default_id(enumerator, data_flow, eCommunications);

    let collection: IMMDeviceCollection = enumerator
        .EnumAudioEndpoints(data_flow, DEVICE_STATE_ACTIVE)
        .map_err(|e| format!("EnumAudioEndpoints failed: {e}"))?;
    let count = collection
        .GetCount()
        .map_err(|e| format!("IMMDeviceCollection::GetCount failed: {e}"))?;

    let mut list = Vec::with_capacity(count as usize);
    for i in 0..count {
        let Ok(dev) = collection.Item(i) else {
            continue;
        };
        let Ok(id_ptr) = dev.GetId() else {
            continue;
        };
        let id = pwstr_to_string_and_free(id_ptr);
        if id.is_empty() {
            continue;
        }
        let name = read_device_name(&dev);
        let (volume_percent, is_muted) = read_volume_and_mute(&dev);
        let (hardware_key, is_virtual) = query_parent_hardware_key(&id, &name);
        let is_default = default_id.as_deref() == Some(id.as_str());
        let is_comm_default = comm_id.as_deref() == Some(id.as_str());
        list.push(AudioDevice {
            id,
            hardware_key,
            name,
            flow,
            is_default,
            is_comm_default,
            is_virtual,
            volume_percent,
            is_muted,
        });
    }

    sort_devices_default_first(&mut list);
    Ok(list)
}

unsafe fn activate_endpoint_volume(device_id: &str) -> Result<IAudioEndpointVolume, String> {
    let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
        .map_err(|e| format!("CoCreateInstance(MMDeviceEnumerator) failed: {e}"))?;
    let wide_id: Vec<u16> = format!("{device_id}\0").encode_utf16().collect();
    let device = enumerator
        .GetDevice(PCWSTR(wide_id.as_ptr()))
        .map_err(|e| format!("GetDevice({device_id}) failed: {e}"))?;
    device
        .Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None)
        .map_err(|e| format!("Activate(IAudioEndpointVolume) failed: {e}"))
}

impl AudioBackend for WindowsAudioBackend {
    fn list_devices(&self) -> Result<AudioSnapshot, String> {
        ensure_com_init();
        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                    .map_err(|e| format!("CoCreateInstance(MMDeviceEnumerator) failed: {e}"))?;
            let speakers = enumerate_flow(&enumerator, eRender, AudioFlow::Render)?;
            let microphones = enumerate_flow(&enumerator, eCapture, AudioFlow::Capture)?;
            Ok(AudioSnapshot {
                speakers,
                microphones,
            })
        }
    }

    fn set_default_device(
        &self,
        _flow: AudioFlow,
        device_id: &str,
        include_comm: bool,
    ) -> Result<(), String> {
        ensure_com_init();
        let wide_id: Vec<u16> = format!("{device_id}\0").encode_utf16().collect();
        unsafe {
            let policy: IPolicyConfig =
                CoCreateInstance(&CLSID_POLICY_CONFIG_CLIENT, None, CLSCTX_ALL)
                    .map_err(|e| format!("CoCreateInstance(PolicyConfigClient) failed: {e}"))?;

            let roles: &[ERole] = if include_comm {
                &[eConsole, eMultimedia, eCommunications]
            } else {
                &[eConsole, eMultimedia]
            };

            for &role in roles {
                let hr = policy.set_default_endpoint(PCWSTR(wide_id.as_ptr()), role);
                if hr.is_err() {
                    return Err(format!(
                        "SetDefaultEndpoint failed for {device_id} (hr=0x{:08X})",
                        hr.0 as u32
                    ));
                }
            }
        }
        Ok(())
    }

    fn set_endpoint_volume(&self, device_id: &str, volume_percent: u8) -> Result<(), String> {
        ensure_com_init();
        let scalar = (volume_percent.min(100) as f32) / 100.0;
        unsafe {
            let ep_vol = activate_endpoint_volume(device_id)?;
            ep_vol
                .SetMasterVolumeLevelScalar(scalar, std::ptr::null())
                .map_err(|e| format!("SetMasterVolumeLevelScalar failed: {e}"))
        }
    }

    fn set_endpoint_mute(&self, device_id: &str, muted: bool) -> Result<(), String> {
        ensure_com_init();
        unsafe {
            let ep_vol = activate_endpoint_volume(device_id)?;
            ep_vol
                .SetMute(BOOL::from(muted), std::ptr::null())
                .map_err(|e| format!("SetMute failed: {e}"))
        }
    }
}

#[implement(IMMNotificationClient)]
struct EndpointCallback {
    tx: UnboundedSender<BackendEvent>,
}

impl IMMNotificationClient_Impl for EndpointCallback_Impl {
    fn OnDeviceStateChanged(
        &self,
        _pwstrdeviceid: &PCWSTR,
        _dwnewstate: DEVICE_STATE,
    ) -> windows::core::Result<()> {
        let _ = self.tx.send(BackendEvent::AudioDevicesChanged);
        Ok(())
    }

    fn OnDeviceAdded(&self, _pwstrdeviceid: &PCWSTR) -> windows::core::Result<()> {
        let _ = self.tx.send(BackendEvent::AudioDevicesChanged);
        Ok(())
    }

    fn OnDeviceRemoved(&self, _pwstrdeviceid: &PCWSTR) -> windows::core::Result<()> {
        let _ = self.tx.send(BackendEvent::AudioDevicesChanged);
        Ok(())
    }

    fn OnDefaultDeviceChanged(
        &self,
        _flow: EDataFlow,
        _role: ERole,
        _pwstrdefaultdeviceid: &PCWSTR,
    ) -> windows::core::Result<()> {
        let _ = self.tx.send(BackendEvent::AudioDevicesChanged);
        Ok(())
    }

    fn OnPropertyValueChanged(
        &self,
        _pwstrdeviceid: &PCWSTR,
        _key: &PROPERTYKEY,
    ) -> windows::core::Result<()> {
        Ok(())
    }
}

/// Spawns a dedicated COM thread hosting `IMMNotificationClient` so external device switches update UI immediately.
pub fn spawn_audio_watcher(tx: UnboundedSender<BackendEvent>) {
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let enumerator: Result<IMMDeviceEnumerator, Error> =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL);
        let Ok(enumerator) = enumerator else {
            return;
        };

        let callback: IMMNotificationClient = EndpointCallback { tx }.into();
        if enumerator
            .RegisterEndpointNotificationCallback(&callback)
            .is_err()
        {
            return;
        }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let _ = enumerator.UnregisterEndpointNotificationCallback(&callback);
        let _ = LPARAM(0);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{windows_process::WindowsProcessObserver, ProcessObserver};

    #[test]
    fn windows_audio_and_process_smoke_check() {
        let backend = WindowsAudioBackend::new();
        let snap = backend
            .list_devices()
            .expect("list_devices must succeed on Windows");

        // Headless CI runners (e.g. GitHub Actions windows-latest) often lack audio hardware.
        if std::env::var_os("CI").is_none() || !snap.speakers.is_empty() {
            assert!(!snap.speakers.is_empty(), "expected at least 1 speaker");
            assert!(
                snap.speakers[0].is_default,
                "first speaker must be active default"
            );
            for s in &snap.speakers {
                assert!(
                    !s.name.is_empty() && s.name != "Unknown Audio Device",
                    "bad name: {:?}",
                    s
                );
            }
            backend
                .set_default_device(AudioFlow::Render, &snap.speakers[0].id, true)
                .expect("set_default_device for active speaker must succeed");
        }

        if std::env::var_os("CI").is_none() || !snap.microphones.is_empty() {
            assert!(
                !snap.microphones.is_empty(),
                "expected at least 1 microphone"
            );
            assert!(
                snap.microphones[0].is_default,
                "first mic must be active default"
            );
            backend
                .set_default_device(AudioFlow::Capture, &snap.microphones[0].id, true)
                .expect("set_default_device for active mic must succeed");
        }

        let proc_obs = WindowsProcessObserver::new();
        let procs = proc_obs.list_for_picker();
        assert!(!procs.is_empty(), "expected running processes");
    }
}
