use tokio::sync::mpsc::UnboundedSender;

use windows::core::{
    implement, interface, Error, HRESULT, IUnknown, IUnknown_Vtbl, GUID, PCWSTR, PROPVARIANT,
    PWSTR,
};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Get_Child, CM_Get_DevNode_PropertyW, CM_Get_Device_IDW, CM_Get_Parent, CM_Get_Sibling,
    CM_Locate_DevNodeW, CM_LOCATE_DEVNODE_NORMAL, CR_BUFFER_SMALL, CR_SUCCESS,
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

use crate::core::diagnostics::{
    build_diagnostics_report, now_epoch_ms, AudioDiagnosticsReport, RawEndpointTopology,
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
const DEVPKEY_DEVICE_DESC: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
    pid: 2,
};
const DEVPKEY_DEVICE_FRIENDLY_NAME: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
    pid: 14,
};
const PKEY_AUDIO_ENGINE_DEVICE_FORMAT: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xf19f064d_082c_4e27_bc73_6882a1bb8e4c),
    pid: 0,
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

unsafe fn read_device_format(device: &IMMDevice) -> (Option<u32>, Option<u16>, Option<u16>) {
    let Ok(store) = device.OpenPropertyStore(STGM_READ) else {
        return (None, None, None);
    };
    let Ok(mut pv) = store.GetValue(&PKEY_AUDIO_ENGINE_DEVICE_FORMAT) else {
        return (None, None, None);
    };

    let mut sample_rate = None;
    let mut channels = None;
    let mut bits = None;

    let raw = pv.as_raw();
    // VT_BLOB == 65. IPropertyStore returns raw WAVEFORMATEX starting at byte 0.
    if raw.Anonymous.Anonymous.vt == 65 {
        let blob = raw.Anonymous.Anonymous.Anonymous.blob;
        if !blob.pBlobData.is_null() && blob.cbSize >= 16 {
            let bytes = std::slice::from_raw_parts(blob.pBlobData, blob.cbSize as usize);
            let w_format_tag = u16::from_le_bytes([bytes[0], bytes[1]]);
            let ch = u16::from_le_bytes([bytes[2], bytes[3]]);
            let sr = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
            let mut bps = u16::from_le_bytes([bytes[14], bytes[15]]);
            if w_format_tag == 0xFFFE && bytes.len() >= 22 {
                let ext_size = u16::from_le_bytes([bytes[16], bytes[17]]);
                let valid_bps = u16::from_le_bytes([bytes[18], bytes[19]]);
                if ext_size >= 22 && valid_bps > 0 && (bps == 0 || valid_bps < bps) {
                    bps = valid_bps;
                }
            }
            if sr > 0 {
                sample_rate = Some(sr);
            }
            if ch > 0 {
                channels = Some(ch);
            }
            if bps > 0 {
                bits = Some(bps);
            }
        }
    }

    let _ = PropVariantClear(&mut pv);
    (sample_rate, channels, bits)
}

unsafe fn read_devnode_text(dev_inst: u32, key: &DEVPROPKEY) -> Option<String> {
    let mut prop_type = DEVPROPTYPE::default();
    let mut buf_size: u32 = 512;
    let mut buf = vec![0u8; buf_size as usize];
    let mut cr = CM_Get_DevNode_PropertyW(
        dev_inst,
        key,
        &mut prop_type,
        Some(buf.as_mut_ptr()),
        &mut buf_size,
        0,
    );
    if cr == CR_BUFFER_SMALL && buf_size > 0 {
        buf.resize(buf_size as usize, 0);
        cr = CM_Get_DevNode_PropertyW(
            dev_inst,
            key,
            &mut prop_type,
            Some(buf.as_mut_ptr()),
            &mut buf_size,
            0,
        );
    }
    // DEVPROP_TYPE_STRING == 18
    if cr != CR_SUCCESS || prop_type.0 != 18 || buf_size < 2 {
        return None;
    }
    let u16_slice =
        std::slice::from_raw_parts(buf.as_ptr() as *const u16, (buf_size as usize) / 2);
    let text = String::from_utf16_lossy(u16_slice)
        .trim_end_matches('\0')
        .trim()
        .to_string();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

unsafe fn read_devnode_id(dev_inst: u32) -> Option<String> {
    let mut buf = vec![0u16; 512];
    if CM_Get_Device_IDW(dev_inst, &mut buf, 0) != CR_SUCCESS {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    if len == 0 {
        return None;
    }
    Some(String::from_utf16_lossy(&buf[..len]))
}

unsafe fn count_direct_children(dev_inst: u32) -> usize {
    let mut child: u32 = 0;
    if CM_Get_Child(&mut child, dev_inst, 0) != CR_SUCCESS {
        return 0;
    }
    let mut count = 1usize;
    let mut current = child;
    while count < 128 {
        let mut sibling: u32 = 0;
        if CM_Get_Sibling(&mut sibling, current, 0) != CR_SUCCESS {
            break;
        }
        count += 1;
        current = sibling;
    }
    count
}

fn desc_indicates_hub(text: Option<&str>) -> bool {
    let Some(t) = text else {
        return false;
    };
    let upper = t.to_ascii_uppercase();
    upper.contains("HUB") || t.contains("集线器")
}

fn inspect_endpoint_topology(
    endpoint_id: &str,
    name: &str,
    hardware_key: &str,
    is_virtual: bool,
) -> (String, Option<String>, Option<String>, bool, Option<usize>) {
    if is_virtual {
        return ("Virtual".into(), None, None, false, None);
    }

    let hw_upper = hardware_key.to_ascii_uppercase();
    let name_upper = name.to_ascii_uppercase();

    if hw_upper.contains("BTHENUM") || hw_upper.contains("BTHHFENUM") {
        return ("Bluetooth".into(), None, None, false, None);
    }

    if (hw_upper.contains("HDAUDIO") || hw_upper.contains("INTELAUDIO"))
        && (name_upper.contains("HDMI")
            || name_upper.contains("DISPLAY")
            || name_upper.contains("NVIDIA")
            || name_upper.contains("AMD")
            || name_upper.contains("MONITOR")
            || name.contains("显示器"))
    {
        return ("HDMI/DP".into(), None, None, false, None);
    }

    let mut saw_usb = hw_upper.starts_with("USB\\");
    let dev_path: Vec<u16> = format!("SWD\\MMDEVAPI\\{endpoint_id}\0")
        .encode_utf16()
        .collect();

    unsafe {
        let mut cur: u32 = 0;
        if CM_Locate_DevNodeW(&mut cur, PCWSTR(dev_path.as_ptr()), CM_LOCATE_DEVNODE_NORMAL)
            == CR_SUCCESS
        {
            for _ in 0..6 {
                let mut parent: u32 = 0;
                if CM_Get_Parent(&mut parent, cur, 0) != CR_SUCCESS {
                    break;
                }
                cur = parent;

                let Some(id) = read_devnode_id(cur) else {
                    continue;
                };
                let id_upper = id.to_ascii_uppercase();
                if id_upper.starts_with("USB\\") {
                    saw_usb = true;
                }

                let friendly = read_devnode_text(cur, &DEVPKEY_DEVICE_FRIENDLY_NAME);
                let desc = read_devnode_text(cur, &DEVPKEY_DEVICE_DESC);
                let label = friendly.clone().or_else(|| desc.clone());

                if id_upper.contains("ROOT_HUB") {
                    return (
                        "USB".into(),
                        Some(id),
                        label.or_else(|| Some("USB Root Hub".into())),
                        false,
                        Some(count_direct_children(cur)),
                    );
                }

                if id_upper.starts_with("USB\\")
                    && !id_upper.contains("&MI_")
                    && (desc_indicates_hub(desc.as_deref())
                        || desc_indicates_hub(friendly.as_deref()))
                {
                    return (
                        "USB".into(),
                        Some(id),
                        label.or_else(|| Some("USB Hub".into())),
                        true,
                        Some(count_direct_children(cur)),
                    );
                }
            }
        }
    }

    if saw_usb {
        ("USB".into(), None, None, false, None)
    } else if hw_upper.contains("HDAUDIO") || hw_upper.contains("INTELAUDIO") {
        ("Built-in".into(), None, None, false, None)
    } else {
        ("Unknown".into(), None, None, false, None)
    }
}

unsafe fn collect_flow_topology(
    enumerator: &IMMDeviceEnumerator,
    data_flow: EDataFlow,
    flow: AudioFlow,
    out: &mut Vec<RawEndpointTopology>,
) -> Result<(), String> {
    let default_id = get_default_id(enumerator, data_flow, eConsole);
    let collection: IMMDeviceCollection = enumerator
        .EnumAudioEndpoints(data_flow, DEVICE_STATE_ACTIVE)
        .map_err(|e| format!("EnumAudioEndpoints failed: {e}"))?;
    let count = collection
        .GetCount()
        .map_err(|e| format!("IMMDeviceCollection::GetCount failed: {e}"))?;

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
        let (hardware_key, is_virtual) = query_parent_hardware_key(&id, &name);
        let (sample_rate_hz, channels, bits_per_sample) = read_device_format(&dev);
        let (bus_type, parent_hub_id, parent_hub_name, is_behind_hub, hub_device_count) =
            inspect_endpoint_topology(&id, &name, &hardware_key, is_virtual);
        let is_default = default_id.as_deref() == Some(id.as_str());

        out.push(RawEndpointTopology {
            name,
            flow,
            hardware_key,
            is_default,
            is_virtual,
            bus_type,
            parent_hub_id,
            parent_hub_name,
            is_behind_hub,
            hub_device_count,
            sample_rate_hz,
            channels,
            bits_per_sample,
        });
    }
    Ok(())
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

    fn collect_port_diagnostics(&self) -> Result<AudioDiagnosticsReport, String> {
        ensure_com_init();
        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                    .map_err(|e| format!("CoCreateInstance(MMDeviceEnumerator) failed: {e}"))?;
            let mut raw = Vec::new();
            collect_flow_topology(&enumerator, eRender, AudioFlow::Render, &mut raw)?;
            collect_flow_topology(&enumerator, eCapture, AudioFlow::Capture, &mut raw)?;
            Ok(build_diagnostics_report(
                "windows",
                true,
                now_epoch_ms(),
                raw,
                None,
            ))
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
        pwstrdeviceid: &PCWSTR,
        dwnewstate: DEVICE_STATE,
    ) -> windows::core::Result<()> {
        let id = if !pwstrdeviceid.is_null() {
            unsafe { pwstrdeviceid.to_string().unwrap_or_default() }
        } else {
            String::new()
        };
        crate::core::logger::log_line(
            "WIN_MMDEV",
            &format!("OnDeviceStateChanged id={id} state={}", dwnewstate.0),
        );
        let _ = self.tx.send(BackendEvent::AudioDevicesChanged);
        Ok(())
    }

    fn OnDeviceAdded(&self, pwstrdeviceid: &PCWSTR) -> windows::core::Result<()> {
        let id = if !pwstrdeviceid.is_null() {
            unsafe { pwstrdeviceid.to_string().unwrap_or_default() }
        } else {
            String::new()
        };
        crate::core::logger::log_line("WIN_MMDEV", &format!("OnDeviceAdded id={id}"));
        let _ = self.tx.send(BackendEvent::AudioDevicesChanged);
        Ok(())
    }

    fn OnDeviceRemoved(&self, pwstrdeviceid: &PCWSTR) -> windows::core::Result<()> {
        let id = if !pwstrdeviceid.is_null() {
            unsafe { pwstrdeviceid.to_string().unwrap_or_default() }
        } else {
            String::new()
        };
        crate::core::logger::log_line("WIN_MMDEV", &format!("OnDeviceRemoved id={id}"));
        let _ = self.tx.send(BackendEvent::AudioDevicesChanged);
        Ok(())
    }

    fn OnDefaultDeviceChanged(
        &self,
        flow: EDataFlow,
        role: ERole,
        pwstrdefaultdeviceid: &PCWSTR,
    ) -> windows::core::Result<()> {
        let id = if !pwstrdefaultdeviceid.is_null() {
            unsafe { pwstrdefaultdeviceid.to_string().unwrap_or_default() }
        } else {
            String::new()
        };
        crate::core::logger::log_line(
            "WIN_MMDEV",
            &format!(
                "OnDefaultDeviceChanged flow={} role={} id={id}",
                flow.0, role.0
            ),
        );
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

        let report = backend
            .collect_port_diagnostics()
            .expect("collect_port_diagnostics must succeed on Windows");
        assert!(report.supported);
        assert_eq!(report.platform, "windows");
        println!(
            "DIAG_REPORT severity={:?} summary={}",
            report.overall_severity, report.summary
        );
        for d in &report.devices {
            println!(
                "  DEV [{}] default={} virt={} bus={} hub={:?} behind={} cnt={:?} fmt={:?}Hz/{:?}ch/{:?}bit level={:?} name={} issues={:?}",
                if d.flow == AudioFlow::Render { "OUT" } else { "IN" },
                d.is_default,
                d.is_virtual,
                d.bus_type,
                d.parent_hub_id,
                d.is_behind_hub,
                d.hub_device_count,
                d.sample_rate_hz,
                d.channels,
                d.bits_per_sample,
                d.issue_level,
                d.name,
                d.issues
            );
        }
        for t in &report.tips {
            println!("  TIP: {t}");
        }
    }
}
