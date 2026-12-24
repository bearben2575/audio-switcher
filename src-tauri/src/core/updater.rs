use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use reqwest::header::{ACCEPT, USER_AGENT};
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Base SemVer string (`X.Y.Z`) used strictly for update comparisons and HTTP User-Agent.
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
/// Display version string: exact `X.Y.Z` on official releases, or `X.Y.Z-dev+YYYYMMDD-HHMM` on local builds.
pub const DISPLAY_VERSION: &str = env!("APP_DISPLAY_VERSION");
pub const RELEASES_PAGE_URL: &str = "https://github.com/bearben2575/audio-switcher/releases";
const GITHUB_LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/bearben2575/audio-switcher/releases/latest";
const ALLOWED_DOWNLOAD_PREFIX: &str =
    "https://github.com/bearben2575/audio-switcher/releases/download/";
const ALLOWED_PAGE_PREFIX: &str = "https://github.com/bearben2575/audio-switcher/";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum InstallKind {
    Installer,
    Portable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateAsset {
    pub name: String,
    pub url: String,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub has_update: bool,
    pub release_name: String,
    pub release_notes: String,
    pub published_at: String,
    pub html_url: String,
    pub install_kind: InstallKind,
    pub preferred_asset: Option<UpdateAsset>,
    pub setup_asset: Option<UpdateAsset>,
    pub portable_asset: Option<UpdateAsset>,
    pub sha256sums_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgress {
    pub phase: String,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub percent: u8,
    pub message: String,
}

#[derive(Debug, Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    size: u64,
}

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    name: Option<String>,
    body: Option<String>,
    published_at: Option<String>,
    html_url: String,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

pub fn parse_version(raw: &str) -> Option<Version> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    Version::parse(trimmed).ok()
}

pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_version(current), parse_version(latest)) {
        (Some(cur), Some(lat)) => lat > cur,
        _ => false,
    }
}

pub fn validate_github_asset_url(url: &str) -> bool {
    url.starts_with(ALLOWED_DOWNLOAD_PREFIX)
}

pub fn validate_github_page_url(url: &str) -> bool {
    url.starts_with(ALLOWED_PAGE_PREFIX)
}

/// Parses standard `SHA256SUMS.txt` lines (`<64-hex>  <filename>` or `<64-hex> *<filename>`).
pub fn parse_sha256sum(contents: &str, target_filename: &str) -> Option<String> {
    let target_lower = target_filename.trim().to_ascii_lowercase();
    for line in contents.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.splitn(2, |c: char| c.is_ascii_whitespace());
        let hash = parts.next()?.trim().to_ascii_lowercase();
        let file = parts
            .next()?
            .trim()
            .trim_start_matches('*')
            .to_ascii_lowercase();
        if hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()) && file == target_lower {
            return Some(hash);
        }
    }
    None
}

pub fn detect_install_kind() -> InstallKind {
    #[cfg(target_os = "windows")]
    {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                if dir.join("uninstall.exe").is_file() {
                    return InstallKind::Installer;
                }
            }
        }
    }
    InstallKind::Portable
}

fn select_update_assets(
    assets: &[GhAsset],
    install_kind: InstallKind,
) -> (
    Option<UpdateAsset>,
    Option<UpdateAsset>,
    Option<UpdateAsset>,
    Option<String>,
) {
    let mut setup_asset = None;
    let mut portable_asset = None;
    let mut sha256sums_url = None;

    for a in assets {
        let lower = a.name.to_ascii_lowercase();
        if !validate_github_asset_url(&a.browser_download_url) {
            continue;
        }
        if lower == "sha256sums.txt" {
            sha256sums_url = Some(a.browser_download_url.clone());
        } else if lower.ends_with("-windows-x64-setup.exe") {
            setup_asset = Some(UpdateAsset {
                name: a.name.clone(),
                url: a.browser_download_url.clone(),
                size: a.size,
            });
        } else if lower.ends_with("-windows-x64-portable.exe") {
            portable_asset = Some(UpdateAsset {
                name: a.name.clone(),
                url: a.browser_download_url.clone(),
                size: a.size,
            });
        }
    }

    let preferred_asset = match install_kind {
        InstallKind::Installer => setup_asset.clone().or_else(|| portable_asset.clone()),
        InstallKind::Portable => portable_asset.clone().or_else(|| setup_asset.clone()),
    };

    (preferred_asset, setup_asset, portable_asset, sha256sums_url)
}

fn build_http_client(timeout: Duration) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(timeout)
        .user_agent(format!("audio-switcher/{CURRENT_VERSION}"))
        .build()
        .map_err(|e| format!("初始化网络客户端失败: {e}"))
}

pub async fn check_for_updates() -> Result<UpdateInfo, String> {
    let client = build_http_client(Duration::from_secs(15))?;
    let resp = client
        .get(GITHUB_LATEST_RELEASE_API)
        .header(ACCEPT, "application/vnd.github+json")
        .header(USER_AGENT, format!("audio-switcher/{CURRENT_VERSION}"))
        .send()
        .await
        .map_err(|e| format!("连接 GitHub 检查更新失败: {e}"))?;

    if resp.status() == reqwest::StatusCode::FORBIDDEN
        || resp.status() == reqwest::StatusCode::TOO_MANY_REQUESTS
    {
        return Err("GitHub API 请求频率受限，请稍后再试或直接打开下载页".to_string());
    }
    if !resp.status().is_success() {
        return Err(format!("检查更新失败（HTTP {}）", resp.status().as_u16()));
    }

    let rel: GhRelease = resp
        .json()
        .await
        .map_err(|e| format!("解析版本信息失败: {e}"))?;

    let latest_version = rel.tag_name.trim().trim_start_matches(['v', 'V']).to_string();
    let has_update = is_newer_version(CURRENT_VERSION, &rel.tag_name);
    let install_kind = detect_install_kind();
    let (preferred_asset, setup_asset, portable_asset, sha256sums_url) =
        select_update_assets(&rel.assets, install_kind);
    let html_url = if validate_github_page_url(&rel.html_url) {
        rel.html_url
    } else {
        RELEASES_PAGE_URL.to_string()
    };

    Ok(UpdateInfo {
        current_version: DISPLAY_VERSION.to_string(),
        latest_version: latest_version.clone(),
        has_update,
        release_name: rel.name.filter(|s| !s.trim().is_empty()).unwrap_or_else(|| format!("v{latest_version}")),
        release_notes: rel.body.unwrap_or_default(),
        published_at: rel.published_at.unwrap_or_default(),
        html_url,
        install_kind,
        preferred_asset,
        setup_asset,
        portable_asset,
        sha256sums_url,
    })
}

fn is_dir_writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".audio-switcher-write-probe-{}", std::process::id()));
    match File::create(&probe) {
        Ok(f) => {
            drop(f);
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

fn update_temp_dir() -> PathBuf {
    std::env::temp_dir().join("audio-switcher-update")
}

#[cfg(target_os = "windows")]
fn ps_single_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

#[cfg(target_os = "windows")]
fn spawn_installer(installer_path: &Path) -> Result<(), String> {
    Command::new(installer_path)
        .spawn()
        .map_err(|e| format!("启动安装程序失败: {e}"))?;
    Ok(())
}

#[cfg(target_os = "windows")]
fn spawn_portable_replacer(new_exe: &Path, target_exe: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let temp_dir = update_temp_dir();
    let script_path = temp_dir.join("apply-update.ps1");
    let pid = std::process::id();
    let script = format!(
        "\
$pidToWait = {pid}
$src = {src}
$dst = {dst}
for ($i = 0; $i -lt 60; $i++) {{
  if (-not (Get-Process -Id $pidToWait -ErrorAction SilentlyContinue)) {{ break }}
  Start-Sleep -Milliseconds 150
}}
Copy-Item -LiteralPath $src -Destination $dst -Force
Start-Process -FilePath $dst
Remove-Item -LiteralPath $src -Force -ErrorAction SilentlyContinue
Remove-Item -LiteralPath $PSCommandPath -Force -ErrorAction SilentlyContinue
",
        src = ps_single_quote(&new_exe.to_string_lossy()),
        dst = ps_single_quote(&target_exe.to_string_lossy()),
    );

    // Prepend UTF-8 BOM so Windows PowerShell 5.1 parses non-ASCII paths accurately.
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(script.as_bytes());
    fs::write(&script_path, bytes).map_err(|e| format!("写入更新脚本失败: {e}"))?;

    Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ])
        .arg(&script_path)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("启动更新替换脚本失败: {e}"))?;
    Ok(())
}

pub async fn download_and_install_update<F>(
    info: &UpdateInfo,
    prefer_installer: Option<bool>,
    mut on_progress: F,
) -> Result<(), String>
where
    F: FnMut(UpdateProgress) + Send,
{
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (info, prefer_installer, &mut on_progress);
        return Err("当前平台暂不支持应用内自动安装，请点击「打开下载页」手动更新".to_string());
    }

    #[cfg(target_os = "windows")]
    {
        if !info.has_update {
            return Err("当前已是最新版本".to_string());
        }

        let asset = match prefer_installer {
            Some(true) => info
                .setup_asset
                .as_ref()
                .or(info.preferred_asset.as_ref()),
            Some(false) => info
                .portable_asset
                .as_ref()
                .or(info.preferred_asset.as_ref()),
            None => info.preferred_asset.as_ref(),
        }
        .ok_or_else(|| "未在最新 Release 中找到适配的安装包或便携版".to_string())?;

        if !validate_github_asset_url(&asset.url) {
            return Err("下载地址校验失败，已阻止下载".to_string());
        }

        let is_installer_asset = asset
            .name
            .to_ascii_lowercase()
            .ends_with("-windows-x64-setup.exe");

        let current_exe =
            std::env::current_exe().map_err(|e| format!("无法获取当前程序路径: {e}"))?;
        if !is_installer_asset {
            let parent = current_exe
                .parent()
                .ok_or_else(|| "无法获取当前程序所在目录".to_string())?;
            if !is_dir_writable(parent) {
                return Err(
                    "当前程序目录没有写入权限，请使用安装版或点击「打开下载页」手动替换"
                        .to_string(),
                );
            }
        }

        let temp_dir = update_temp_dir();
        fs::create_dir_all(&temp_dir).map_err(|e| format!("创建临时更新目录失败: {e}"))?;
        let part_path = temp_dir.join(format!("{}.part", asset.name));
        let final_path = temp_dir.join(&asset.name);

        let client = build_http_client(Duration::from_secs(300))?;

        let expected_sha256 = if let Some(ref sums_url) = info.sha256sums_url {
            if !validate_github_asset_url(sums_url) {
                return Err("SHA256SUMS.txt 地址校验失败，已中止更新".to_string());
            }
            on_progress(UpdateProgress {
                phase: "verifying".to_string(),
                downloaded_bytes: 0,
                total_bytes: asset.size,
                percent: 0,
                message: "正在获取校验清单...".to_string(),
            });
            let sums_resp = client
                .get(sums_url)
                .header(USER_AGENT, format!("audio-switcher/{CURRENT_VERSION}"))
                .send()
                .await
                .map_err(|e| format!("下载 SHA256SUMS.txt 失败: {e}"))?;
            if !sums_resp.status().is_success() {
                return Err(format!(
                    "下载校验清单失败（HTTP {}）",
                    sums_resp.status().as_u16()
                ));
            }
            let sums_text = sums_resp
                .text()
                .await
                .map_err(|e| format!("读取校验清单失败: {e}"))?;
            let found = parse_sha256sum(&sums_text, &asset.name).ok_or_else(|| {
                format!("校验清单中未找到 {} 的 SHA-256 记录，已中止更新", asset.name)
            })?;
            Some(found)
        } else {
            None
        };

        on_progress(UpdateProgress {
            phase: "downloading".to_string(),
            downloaded_bytes: 0,
            total_bytes: asset.size,
            percent: 0,
            message: format!("正在下载 {}...", asset.name),
        });

        let mut resp = client
            .get(&asset.url)
            .header(USER_AGENT, format!("audio-switcher/{CURRENT_VERSION}"))
            .send()
            .await
            .map_err(|e| format!("下载更新包失败: {e}"))?;

        if !resp.status().is_success() {
            return Err(format!("下载更新包失败（HTTP {}）", resp.status().as_u16()));
        }

        let total_bytes = resp.content_length().unwrap_or(asset.size);
        let mut file =
            File::create(&part_path).map_err(|e| format!("创建临时下载文件失败: {e}"))?;
        let mut hasher = Sha256::new();
        let mut downloaded: u64 = 0;
        let mut last_emit = Instant::now();
        let mut last_pct: u8 = 0;

        let stream_res: Result<(), String> = async {
            while let Some(chunk) = resp
                .chunk()
                .await
                .map_err(|e| format!("接收更新数据失败: {e}"))?
            {
                file.write_all(&chunk)
                    .map_err(|e| format!("写入更新文件失败: {e}"))?;
                hasher.update(&chunk);
                downloaded = downloaded.saturating_add(chunk.len() as u64);
                let pct = if total_bytes > 0 {
                    ((downloaded.saturating_mul(100)) / total_bytes).min(100) as u8
                } else {
                    0
                };
                if pct != last_pct && (pct == 100 || last_emit.elapsed() >= Duration::from_millis(120)) {
                    last_pct = pct;
                    last_emit = Instant::now();
                    on_progress(UpdateProgress {
                        phase: "downloading".to_string(),
                        downloaded_bytes: downloaded,
                        total_bytes,
                        percent: pct,
                        message: format!("正在下载... {pct}%"),
                    });
                }
            }
            file.flush().map_err(|e| format!("刷新更新文件失败: {e}"))?;
            Ok(())
        }
        .await;

        drop(file);
        if let Err(err) = stream_res {
            let _ = fs::remove_file(&part_path);
            return Err(err);
        }

        if let Some(expected) = expected_sha256 {
            on_progress(UpdateProgress {
                phase: "verifying".to_string(),
                downloaded_bytes: downloaded,
                total_bytes: total_bytes.max(downloaded),
                percent: 100,
                message: "正在校验文件完整性（SHA-256）...".to_string(),
            });
            let actual = hex::encode(hasher.finalize());
            if actual != expected {
                let _ = fs::remove_file(&part_path);
                return Err("更新包 SHA-256 校验不匹配，已删除下载文件以保障安全".to_string());
            }
        }

        if final_path.exists() {
            let _ = fs::remove_file(&final_path);
        }
        fs::rename(&part_path, &final_path).map_err(|e| format!("移动更新文件失败: {e}"))?;

        on_progress(UpdateProgress {
            phase: "installing".to_string(),
            downloaded_bytes: downloaded,
            total_bytes: total_bytes.max(downloaded),
            percent: 100,
            message: if is_installer_asset {
                "校验通过，正在启动安装程序...".to_string()
            } else {
                "校验通过，正在替换并重启程序...".to_string()
            },
        });

        if is_installer_asset {
            spawn_installer(&final_path)?;
        } else {
            spawn_portable_replacer(&final_path, &current_exe)?;
        }
        Ok(())
    }
}

pub fn open_release_url(raw_url: &str) -> Result<(), String> {
    let url = if raw_url.trim().is_empty() {
        RELEASES_PAGE_URL
    } else {
        raw_url.trim()
    };
    if !validate_github_page_url(url) {
        return Err("不允许打开非本项目 GitHub 地址".to_string());
    }
    #[cfg(target_os = "windows")]
    {
        Command::new("explorer.exe")
            .arg(url)
            .spawn()
            .map_err(|e| format!("打开浏览器失败: {e}"))?;
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(url)
            .spawn()
            .map_err(|e| format!("打开浏览器失败: {e}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_handles_v_prefix() {
        assert!(is_newer_version("0.2.1", "v0.2.2"));
        assert!(is_newer_version("v0.2.1", "0.3.0"));
        assert!(!is_newer_version("0.2.1", "v0.2.1"));
        assert!(!is_newer_version("0.2.1", "v0.2.0"));
        assert!(!is_newer_version("0.2.1", "not-a-version"));
        assert!(!is_newer_version("0.2.1", "v0.2.1-beta.1"));
    }

    #[test]
    fn sha256sums_parser_matches_standard_and_star_lines() {
        let sample = "\
0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef  audio-switcher-0.2.2-windows-x64-setup.exe\r
FEDCBA9876543210FEDCBA9876543210FEDCBA9876543210FEDCBA9876543210 *audio-switcher-0.2.2-windows-x64-portable.exe
";
        assert_eq!(
            parse_sha256sum(sample, "audio-switcher-0.2.2-windows-x64-setup.exe").as_deref(),
            Some("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
        );
        assert_eq!(
            parse_sha256sum(sample, "audio-switcher-0.2.2-windows-x64-portable.exe").as_deref(),
            Some("fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210")
        );
        assert!(parse_sha256sum(sample, "other.exe").is_none());
    }

    #[test]
    fn asset_selection_and_url_validation_work() {
        let assets = vec![
            GhAsset {
                name: "audio-switcher-0.2.2-windows-x64-setup.exe".into(),
                browser_download_url: "https://github.com/bearben2575/audio-switcher/releases/download/v0.2.2/audio-switcher-0.2.2-windows-x64-setup.exe".into(),
                size: 2_000_000,
            },
            GhAsset {
                name: "audio-switcher-0.2.2-windows-x64-portable.exe".into(),
                browser_download_url: "https://github.com/bearben2575/audio-switcher/releases/download/v0.2.2/audio-switcher-0.2.2-windows-x64-portable.exe".into(),
                size: 8_000_000,
            },
            GhAsset {
                name: "SHA256SUMS.txt".into(),
                browser_download_url: "https://github.com/bearben2575/audio-switcher/releases/download/v0.2.2/SHA256SUMS.txt".into(),
                size: 300,
            },
            GhAsset {
                name: "evil-windows-x64-setup.exe".into(),
                browser_download_url: "https://evil.example/evil.exe".into(),
                size: 10,
            },
        ];

        let (pref_inst, setup, portable, sums) =
            select_update_assets(&assets, InstallKind::Installer);
        assert_eq!(
            pref_inst.as_ref().map(|a| a.name.as_str()),
            Some("audio-switcher-0.2.2-windows-x64-setup.exe")
        );
        assert!(setup.is_some());
        assert!(portable.is_some());
        assert!(sums.is_some());

        let (pref_port, _, _, _) = select_update_assets(&assets, InstallKind::Portable);
        assert_eq!(
            pref_port.as_ref().map(|a| a.name.as_str()),
            Some("audio-switcher-0.2.2-windows-x64-portable.exe")
        );
        assert!(!validate_github_page_url("https://evil.example/foo"));
        assert!(validate_github_page_url(RELEASES_PAGE_URL));
    }

    #[test]
    fn display_version_starts_with_base_version() {
        assert!(!DISPLAY_VERSION.is_empty());
        assert!(DISPLAY_VERSION.starts_with(CURRENT_VERSION));
    }
}
