use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::core::model::{AudioDevice, AudioSnapshot};
use crate::core::store::config_dir_path;

const MAX_LOG_BYTES: u64 = 512 * 1024;
static LOG_LOCK: Mutex<()> = Mutex::new(());

pub fn diagnostic_log_path() -> PathBuf {
    config_dir_path().join("diagnostic.log")
}

/// Converts Unix timestamp seconds to `(year, month, day)` in UTC (Howard Hinnant algorithm).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = y + if m <= 2 { 1 } else { 0 };
    (y, m, d)
}

pub fn format_utc_timestamp(now: SystemTime) -> String {
    let dur = now.duration_since(UNIX_EPOCH).unwrap_or_default();
    let total_secs = dur.as_secs() as i64;
    let millis = dur.subsec_millis();
    let days = total_secs.div_euclid(86_400);
    let secs_of_day = total_secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    let hour = secs_of_day / 3600;
    let min = (secs_of_day % 3600) / 60;
    let sec = secs_of_day % 60;
    format!("{y:04}-{m:02}-{d:02}T{hour:02}:{min:02}:{sec:02}.{millis:03}Z")
}

fn fmt_device(opt: Option<&AudioDevice>) -> String {
    match opt {
        Some(d) => format!(
            "\"{}\"(id={}, hk={}, def={}, comm={}, vol={:?}, mute={})",
            d.name, d.id, d.hardware_key, d.is_default, d.is_comm_default, d.volume_percent, d.is_muted
        ),
        None => "none".to_string(),
    }
}

pub fn summarize_audio(audio: &AudioSnapshot) -> String {
    let out = audio.speakers.iter().find(|d| d.is_default);
    let out_comm = audio.speakers.iter().find(|d| d.is_comm_default);
    let mic = audio.microphones.iter().find(|d| d.is_default);
    let mic_comm = audio.microphones.iter().find(|d| d.is_comm_default);

    let out_comm_note = match (out, out_comm) {
        (Some(a), Some(b)) if a.id != b.id => format!(", out_comm=\"{}\"({})", b.name, b.id),
        _ => String::new(),
    };
    let mic_comm_note = match (mic, mic_comm) {
        (Some(a), Some(b)) if a.id != b.id => format!(", in_comm=\"{}\"({})", b.name, b.id),
        _ => String::new(),
    };

    format!(
        "out={}{out_comm_note} | in={}{mic_comm_note}",
        fmt_device(out),
        fmt_device(mic)
    )
}

/// Appends one diagnostic line to `%APPDATA%\com.local.audio-switcher\diagnostic.log`
/// with a 512 KB single-backup rotation. No-op during unit tests.
pub fn log_line(category: &str, message: &str) {
    if cfg!(test) {
        return;
    }
    let _guard = match LOG_LOCK.lock() {
        Ok(g) => g,
        Err(_) => return,
    };
    let path = diagnostic_log_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(meta) = fs::metadata(&path) {
        if meta.len() >= MAX_LOG_BYTES {
            let bak = path.with_extension("log.bak");
            let _ = fs::remove_file(&bak);
            let _ = fs::rename(&path, &bak);
        }
    }
    let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&path) else {
        return;
    };
    let ts = format_utc_timestamp(SystemTime::now());
    let _ = writeln!(file, "[{ts}] [{category}] {message}");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::model::AudioFlow;
    use std::time::Duration;

    #[test]
    fn utc_timestamp_and_summary_format_cleanly() {
        let t = UNIX_EPOCH + Duration::from_secs(1_798_088_090) + Duration::from_millis(123);
        let ts = format_utc_timestamp(t);
        assert!(ts.ends_with(".123Z"));
        assert_eq!(ts.len(), 24);
        assert_eq!(
            format_utc_timestamp(UNIX_EPOCH),
            "1970-01-01T00:00:00.000Z"
        );

        let snap = AudioSnapshot {
            speakers: vec![AudioDevice {
                id: "spk-1".into(),
                hardware_key: "USB\\VID_2D99&PID_0028".into(),
                name: "G5Plus".into(),
                flow: AudioFlow::Render,
                is_default: true,
                is_comm_default: true,
                is_virtual: false,
                volume_percent: Some(50),
                is_muted: false,
            }],
            microphones: vec![],
        };
        let s = summarize_audio(&snap);
        assert!(s.contains("G5Plus"));
        assert!(s.contains("in=none"));
    }
}
