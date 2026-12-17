use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc::UnboundedSender;

use windows::core::PWSTR;
use windows::Win32::Foundation::{BOOL, CloseHandle, HWND, LPARAM, MAX_PATH};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, EnumWindows, GetClassNameW, GetForegroundWindow, GetMessageW,
    GetSystemMetrics, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
    IsWindowVisible, TranslateMessage, EVENT_SYSTEM_FOREGROUND, MSG, SM_REMOTESESSION,
    WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
};

use crate::core::model::ProcessInfo;
use crate::platform::{BackendEvent, ProcessObserver, ProcessSnapshot};

#[derive(Debug, Default)]
struct ForegroundMemory {
    last_pid: Option<u32>,
    last_name: Option<String>,
    last_path: Option<String>,
    last_title: Option<String>,
}

pub struct WindowsProcessObserver {
    self_pid: u32,
    fg_memory: Arc<Mutex<ForegroundMemory>>,
}

impl WindowsProcessObserver {
    pub fn new() -> Self {
        let self_pid = unsafe { GetCurrentProcessId() };
        Self {
            self_pid,
            fg_memory: Arc::new(Mutex::new(ForegroundMemory::default())),
        }
    }

    pub fn spawn_foreground_watcher(&self, tx: UnboundedSender<BackendEvent>) {
        let self_pid = self.self_pid;
        let fg_memory = Arc::clone(&self.fg_memory);

        std::thread::spawn(move || unsafe {
            let _ = FG_TX.set((tx, self_pid, fg_memory));
            let hook: HWINEVENTHOOK = SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(win_event_proc),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            );
            if hook.is_invalid() {
                return;
            }
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            let _ = UnhookWinEvent(hook);
        });
    }
}

static FG_TX: std::sync::OnceLock<(
    UnboundedSender<BackendEvent>,
    u32,
    Arc<Mutex<ForegroundMemory>>,
)> = std::sync::OnceLock::new();

unsafe extern "system" fn win_event_proc(
    _hook: HWINEVENTHOOK,
    _event: u32,
    hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _event_thread: u32,
    _event_time: u32,
) {
    if let Some((tx, self_pid, mem)) = FG_TX.get() {
        update_effective_foreground(hwnd, *self_pid, mem);
        let _ = tx.send(BackendEvent::ForegroundChanged);
    }
}

fn is_transient_shell_class(hwnd: HWND) -> bool {
    let mut cls = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd, &mut cls) };
    if len <= 0 {
        return false;
    }
    let class_name = String::from_utf16_lossy(&cls[..len as usize]);
    matches!(
        class_name.as_str(),
        "Shell_TrayWnd"
            | "NotifyIconOverflowWindow"
            | "TopLevelWindowForOverflowXamlIsland"
            | "Windows.UI.Core.CoreWindow"
            | "TaskListThumbnailWnd"
    )
}

fn read_hwnd_title(hwnd: HWND) -> Option<String> {
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return None;
        }
        let mut buf = vec![0u16; (len + 1) as usize];
        let copied = GetWindowTextW(hwnd, &mut buf);
        if copied <= 0 {
            return None;
        }
        let title = String::from_utf16_lossy(&buf[..copied as usize]);
        let trimmed = title.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    }
}

fn query_process_path(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; MAX_PATH as usize * 2];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_FORMAT(0),
            PWSTR(buf.as_mut_ptr()),
            &mut size,
        );
        let _ = CloseHandle(handle);
        if ok.is_ok() && size > 0 {
            Some(String::from_utf16_lossy(&buf[..size as usize]))
        } else {
            None
        }
    }
}

/// Fallback when `OpenProcess` is denied (e.g. anti-cheat / protected elevated processes):
/// Toolhelp snapshot reads `szExeFile` without opening a process handle.
fn find_exe_name_via_toolhelp(target_pid: u32) -> Option<String> {
    if target_pid == 0 {
        return None;
    }
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut found = None;
        if Process32FirstW(snap, &mut entry).is_ok() {
            loop {
                if entry.th32ProcessID == target_pid {
                    let end = entry
                        .szExeFile
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(entry.szExeFile.len());
                    let name = String::from_utf16_lossy(&entry.szExeFile[..end]);
                    if !name.is_empty() {
                        found = Some(name);
                    }
                    break;
                }
                if Process32NextW(snap, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
        found
    }
}

fn update_effective_foreground(
    hwnd: HWND,
    self_pid: u32,
    mem: &Mutex<ForegroundMemory>,
) -> (Option<u32>, Option<String>, Option<String>, Option<String>) {
    if hwnd.0.is_null() {
        let guard = mem.lock().unwrap();
        return (
            guard.last_pid,
            guard.last_name.clone(),
            guard.last_path.clone(),
            guard.last_title.clone(),
        );
    }

    let mut pid: u32 = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }

    // Ignore our own window and transient tray popups so opening Audio Switcher never
    // tricks a ForegroundWindow scene into thinking the user switched away from their app.
    if pid == 0 || pid == self_pid || is_transient_shell_class(hwnd) {
        let guard = mem.lock().unwrap();
        return (
            guard.last_pid,
            guard.last_name.clone(),
            guard.last_path.clone(),
            guard.last_title.clone(),
        );
    }

    let title = read_hwnd_title(hwnd);
    {
        let mut guard = mem.lock().unwrap();
        if guard.last_pid == Some(pid) && guard.last_name.is_some() {
            if title.is_some() {
                guard.last_title = title;
            }
            return (
                guard.last_pid,
                guard.last_name.clone(),
                guard.last_path.clone(),
                guard.last_title.clone(),
            );
        }
    }

    let full_path = query_process_path(pid);
    let name = full_path
        .as_ref()
        .and_then(|p| {
            p.rsplit_once(['\\', '/'])
                .map(|(_, f)| f.to_string())
                .or_else(|| Some(p.clone()))
        })
        .or_else(|| find_exe_name_via_toolhelp(pid));

    let mut guard = mem.lock().unwrap();
    guard.last_pid = Some(pid);
    guard.last_name = name.clone();
    guard.last_path = full_path.clone();
    guard.last_title = title.clone();
    (
        guard.last_pid,
        guard.last_name.clone(),
        guard.last_path.clone(),
        guard.last_title.clone(),
    )
}

fn collect_visible_window_titles(self_pid: u32) -> HashMap<u32, String> {
    struct EnumCtx {
        self_pid: u32,
        titles: HashMap<u32, String>,
    }
    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = &mut *(lparam.0 as *mut EnumCtx);
        if !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 || pid == ctx.self_pid || ctx.titles.contains_key(&pid) {
            return BOOL(1);
        }
        if let Some(title) = read_hwnd_title(hwnd) {
            ctx.titles.insert(pid, title);
        }
        BOOL(1)
    }

    let mut ctx = EnumCtx {
        self_pid,
        titles: HashMap::new(),
    };
    unsafe {
        let _ = EnumWindows(Some(enum_proc), LPARAM(&mut ctx as *mut _ as isize));
    }
    ctx.titles
}

fn enumerate_processes(
    self_pid: u32,
    include_titles: bool,
    include_paths: bool,
) -> Vec<ProcessInfo> {
    let titles = if include_titles {
        collect_visible_window_titles(self_pid)
    } else {
        HashMap::new()
    };
    let mut result = Vec::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return result;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snap, &mut entry).is_ok() {
            loop {
                let pid = entry.th32ProcessID;
                if pid != 0 && pid != self_pid {
                    let end = entry
                        .szExeFile
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(entry.szExeFile.len());
                    let name = String::from_utf16_lossy(&entry.szExeFile[..end]);
                    if !name.is_empty() {
                        let exe_path = if include_paths {
                            query_process_path(pid).unwrap_or_else(|| name.clone())
                        } else {
                            name.clone()
                        };
                        let window_title = titles.get(&pid).cloned();
                        result.push(ProcessInfo {
                            pid,
                            name,
                            exe_path,
                            window_title,
                        });
                    }
                }
                if Process32NextW(snap, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
    result
}

impl ProcessObserver for WindowsProcessObserver {
    fn snapshot_for_eval(
        &self,
        need_process_scan: bool,
        need_full_paths: bool,
        need_titles: bool,
    ) -> ProcessSnapshot {
        let hwnd = unsafe { GetForegroundWindow() };
        let (
            effective_foreground_pid,
            effective_foreground_name,
            effective_foreground_path,
            effective_foreground_title,
        ) = update_effective_foreground(hwnd, self.self_pid, &self.fg_memory);

        let running_processes = if need_process_scan {
            enumerate_processes(self.self_pid, need_titles, need_full_paths)
        } else if let (Some(pid), Some(name)) =
            (effective_foreground_pid, effective_foreground_name.as_ref())
        {
            vec![ProcessInfo {
                pid,
                name: name.clone(),
                exe_path: effective_foreground_path.unwrap_or_else(|| name.clone()),
                window_title: effective_foreground_title.clone(),
            }]
        } else {
            Vec::new()
        };

        ProcessSnapshot {
            running_processes,
            effective_foreground_pid,
            effective_foreground_name,
            effective_foreground_title,
        }
    }

    fn list_for_picker(&self) -> Vec<ProcessInfo> {
        enumerate_processes(self.self_pid, true, true)
    }

    fn is_remote_session(&self) -> bool {
        unsafe { GetSystemMetrics(SM_REMOTESESSION) != 0 }
    }
}
