use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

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

fn utc_fallback_stamp() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    let days = secs.div_euclid(86_400);
    let sod = secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    let hh = sod / 3600;
    let mm = (sod % 3600) / 60;
    format!("{y:04}{m:02}{d:02}-{hh:02}{mm:02}Z")
}

fn local_build_timestamp() -> String {
    #[cfg(target_os = "windows")]
    {
        if let Ok(out) = Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "(Get-Date).ToString('yyyyMMdd-HHmm')",
            ])
            .output()
        {
            if out.status.success() {
                let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !s.is_empty() {
                    return s;
                }
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Ok(out) = Command::new("date").arg("+%Y%m%d-%H%M").output() {
            if out.status.success() {
                let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !s.is_empty() {
                    return s;
                }
            }
        }
    }
    utc_fallback_stamp()
}

fn main() {
    println!("cargo:rerun-if-env-changed=AUDIO_SWITCHER_RELEASE");
    println!("cargo:rerun-if-env-changed=GITHUB_REF");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=../src");

    let base_version =
        std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".to_string());
    let is_official_release = std::env::var("AUDIO_SWITCHER_RELEASE")
        .ok()
        .as_deref()
        == Some("1")
        || std::env::var("GITHUB_REF")
            .ok()
            .is_some_and(|r| r.starts_with("refs/tags/v"));

    let display_version = if is_official_release {
        base_version
    } else {
        format!("{base_version}-dev+{}", local_build_timestamp())
    };
    println!("cargo:rustc-env=APP_DISPLAY_VERSION={display_version}");

    tauri_build::build()
}
