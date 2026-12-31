#![cfg_attr(target_os = "android", allow(dead_code))]

use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::Write;
use std::path::Path;
#[cfg(target_os = "linux")]
use std::path::PathBuf;
#[cfg(any(target_os = "linux", target_os = "windows"))]
use std::process::Command;
use std::time::Duration;
use crate::AppHandle;

const GITHUB_LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/cronner/nuvio-rust/releases/latest";
const MIN_BINARY_BYTES: u64 = 1_048_576;

#[derive(Debug, Clone, Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
    size: u64,
}

#[derive(Debug, Clone, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    name: Option<String>,
    body: Option<String>,
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release_name: String,
    pub release_notes: String,
    pub release_url: String,
    pub asset_name: Option<String>,
    pub asset_url: Option<String>,
    pub asset_size: Option<u64>,
    pub can_self_install: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateProgress {
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub percent: f64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SemVer {
    major: u64,
    minor: u64,
    patch: u64,
    pre: Option<String>,
}

fn parse_semver(raw: &str) -> Option<SemVer> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let (core, pre) = match trimmed.split_once('-') {
        Some((c, p)) => (c, Some(p.trim().to_string()).filter(|s| !s.is_empty())),
        None => (trimmed, None),
    };
    let core = core.split('+').next().unwrap_or(core);
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some(SemVer {
        major,
        minor,
        patch,
        pre,
    })
}

fn is_newer_version(current: &str, candidate: &str) -> bool {
    let (Some(cur), Some(cand)) = (parse_semver(current), parse_semver(candidate)) else {
        return false;
    };
    match (cand.major, cand.minor, cand.patch).cmp(&(cur.major, cur.minor, cur.patch)) {
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Less => false,
        std::cmp::Ordering::Equal => match (&cur.pre, &cand.pre) {
            (Some(_), None) => true,
            (Some(a), Some(b)) => b > a,
            _ => false,
        },
    }
}

#[cfg(target_os = "windows")]
fn is_msi_installed() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let Some(dir) = exe.parent() else {
        return false;
    };
    let path_lower = dir.to_string_lossy().to_ascii_lowercase();
    dir.join("libmpv-2.dll").exists()
        || path_lower.contains("\\program files\\")
        || path_lower.contains("\\program files (x86)\\")
}

fn select_windows_asset(assets: &[GitHubAsset], prefer_msi: bool) -> Option<&GitHubAsset> {
    if prefer_msi {
        let msis: Vec<&GitHubAsset> = assets
            .iter()
            .filter(|a| a.name.to_ascii_lowercase().ends_with(".msi"))
            .collect();
        if let Some(msi) = msis
            .iter()
            .copied()
            .find(|a| a.name.eq_ignore_ascii_case("NuvioDesktop-Rust-x64.msi"))
            .or_else(|| msis.first().copied())
        {
            return Some(msi);
        }
    }
    // Skip installer assets (the release also carries the Inno Setup
    // installer): a self-update must download the portable exe it replaces
    // itself with, never the setup program.
    let exes: Vec<&GitHubAsset> = assets
        .iter()
        .filter(|a| {
            let lower = a.name.to_ascii_lowercase();
            lower.ends_with(".exe")
                && !lower.contains("setup")
                && !lower.contains("install")
        })
        .collect();
    exes.iter()
        .copied()
        .find(|a| a.name.eq_ignore_ascii_case("NuvioDesktop-Rust.exe"))
        .or_else(|| {
            exes.iter()
                .copied()
                .find(|a| a.name.to_ascii_lowercase().contains("windows-x64"))
        })
        .or_else(|| exes.first().copied())
}

fn select_platform_asset<'a>(
    assets: &'a [GitHubAsset],
    os: &str,
    arch: &str,
) -> Option<&'a GitHubAsset> {
    match os {
        "linux" => {
            let appimages: Vec<&GitHubAsset> = assets
                .iter()
                .filter(|a| a.name.to_ascii_lowercase().ends_with(".appimage"))
                .collect();
            if arch == "x86_64" {
                appimages
                    .iter()
                    .copied()
                    .find(|a| {
                        let lower = a.name.to_ascii_lowercase();
                        lower.contains("x86_64") || lower.contains("amd64")
                    })
                    .or_else(|| appimages.first().copied())
            } else {
                appimages
                    .iter()
                    .copied()
                    .find(|a| a.name.to_ascii_lowercase().contains(arch))
                    .or_else(|| appimages.first().copied())
            }
        }
        "windows" => {
            #[cfg(target_os = "windows")]
            let prefer_msi = is_msi_installed();
            #[cfg(not(target_os = "windows"))]
            let prefer_msi = false;
            select_windows_asset(assets, prefer_msi)
        }
        "android" => {
            let apks: Vec<&GitHubAsset> = assets
                .iter()
                .filter(|a| a.name.to_ascii_lowercase().ends_with(".apk"))
                .collect();
            if arch == "aarch64" {
                apks.iter()
                    .copied()
                    .find(|a| {
                        let lower = a.name.to_ascii_lowercase();
                        lower.contains("arm64") || lower.contains("aarch64")
                    })
                    .or_else(|| {
                        apks.iter()
                            .copied()
                            .find(|a| a.name.to_ascii_lowercase().contains("universal"))
                    })
                    .or_else(|| apks.first().copied())
            } else {
                apks.iter()
                    .copied()
                    .find(|a| a.name.to_ascii_lowercase().contains("universal"))
                    .or_else(|| apks.first().copied())
            }
        }
        _ => None,
    }
}

#[cfg(target_os = "linux")]
fn current_appimage_path() -> Option<PathBuf> {
    std::env::var_os("APPIMAGE")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.exists())
}

fn can_self_install_on_host(asset: Option<&GitHubAsset>) -> bool {
    let Some(a) = asset else {
        return false;
    };
    if !is_allowed_download_url(&a.browser_download_url) {
        return false;
    }
    #[cfg(target_os = "linux")]
    {
        current_appimage_path().is_some()
    }
    #[cfg(target_os = "windows")]
    {
        std::env::current_exe().is_ok_and(|p| p.exists())
    }
    #[cfg(target_os = "android")]
    {
        a.name.to_ascii_lowercase().ends_with(".apk")
    }
    #[cfg(all(
        not(target_os = "linux"),
        not(target_os = "windows"),
        not(target_os = "android")
    ))]
    {
        false
    }
}

fn is_allowed_download_url(raw: &str) -> bool {
    let lower = raw.trim().to_ascii_lowercase();
    lower.starts_with("https://github.com/")
        || lower.starts_with("https://objects.githubusercontent.com/")
        || lower.starts_with("https://release-assets.githubusercontent.com/")
}

const MSI_MAGIC: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];

fn validate_downloaded_binary(head: &[u8], total_len: u64, os: &str) -> Result<(), String> {
    if total_len < MIN_BINARY_BYTES {
        return Err(format!(
            "Update file is incomplete ({total_len} bytes)."
        ));
    }
    match os {
        "linux" if !head.starts_with(b"\x7fELF") => {
            return Err("The downloaded file is not a valid AppImage ELF.".to_string());
        }
        "windows" if !(head.starts_with(b"MZ") || head.starts_with(&MSI_MAGIC)) => {
            return Err("The downloaded file is not a valid Windows executable or MSI.".to_string());
        }
        "android" if !head.starts_with(b"PK\x03\x04") => {
            return Err("The downloaded file is not a valid APK.".to_string());
        }
        _ => {}
    }
    Ok(())
}

fn build_http_client(timeout_secs: u64) -> Result<reqwest::Client, String> {
    nuvio_core::storage::dns::client_builder()
        .timeout(Duration::from_secs(timeout_secs))
        .user_agent(concat!("NuvioDesktop-Rust/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| e.to_string())
}

fn updates_enabled_value(value: Option<&str>) -> bool {
    !value.is_some_and(|v| {
        let v = v.trim();
        v == "1" || v.eq_ignore_ascii_case("true")
    })
}

/// Appen henter sine egne releases fra cronner/nuvio-rust.
/// Sæt NUVIO_DISABLE_UPDATES=1 for at slaa tjek og installation fra.
pub fn app_updates_enabled() -> bool {
    updates_enabled_value(std::env::var("NUVIO_DISABLE_UPDATES").ok().as_deref())
}

fn release_url_value(value: Option<&str>) -> String {
    value
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| GITHUB_LATEST_RELEASE_URL.to_string())
}

/// Lokal test/udvikling kan pege tjekket paa en anden release-API.
fn latest_release_url() -> String {
    release_url_value(std::env::var("NUVIO_UPDATE_API_URL").ok().as_deref())
}

fn no_update_info(current_version: String) -> AppUpdateInfo {
    AppUpdateInfo {
        current_version: current_version.clone(),
        latest_version: current_version,
        update_available: false,
        release_name: String::new(),
        release_notes: String::new(),
        release_url: String::new(),
        asset_name: None,
        asset_url: None,
        asset_size: None,
        can_self_install: false,
    }
}

pub async fn check_for_updates() -> Result<AppUpdateInfo, String> {
    let current_version = env!("CARGO_PKG_VERSION").to_string();
    if !app_updates_enabled() {
        return Ok(no_update_info(current_version));
    }
    let client = build_http_client(12)?;
    let resp = client
        .get(latest_release_url())
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("Failed to check for updates: {e}"))?;
    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        // No release yet (for example a fresh repository).
        return Ok(no_update_info(current_version));
    }
    let resp = resp
        .error_for_status()
        .map_err(|e| format!("GitHub Releases returned an error: {e}"))?;

    let release: GitHubRelease = resp
        .json()
        .await
        .map_err(|e| format!("Invalid GitHub Releases response: {e}"))?;

    if release.draft || release.prerelease {
        return Ok(AppUpdateInfo {
            current_version: current_version.clone(),
            latest_version: current_version,
            update_available: false,
            release_name: String::new(),
            release_notes: String::new(),
            release_url: release.html_url,
            asset_name: None,
            asset_url: None,
            asset_size: None,
            can_self_install: false,
        });
    }

    let latest_version = release
        .tag_name
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_string();
    let update_available = is_newer_version(&current_version, &release.tag_name);
    let asset = select_platform_asset(&release.assets, std::env::consts::OS, std::env::consts::ARCH);
    let can_self_install = update_available && can_self_install_on_host(asset);

    Ok(AppUpdateInfo {
        current_version,
        latest_version,
        update_available,
        release_name: release
            .name
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| release.tag_name.clone()),
        release_notes: release.body.unwrap_or_default().trim().to_string(),
        release_url: release.html_url,
        asset_name: asset.map(|a| a.name.clone()),
        asset_url: asset.map(|a| a.browser_download_url.clone()),
        asset_size: asset.map(|a| a.size),
        can_self_install,
    })
}

async fn download_update_to(
    app: &AppHandle,
    url: &str,
    dest: &Path,
    expected_size: Option<u64>,
) -> Result<(), String> {
    if !is_allowed_download_url(url) {
        return Err("Download URL not allowed for automatic update.".to_string());
    }
    let client = build_http_client(300)?;
    let mut resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Failed to download update: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Error downloading update: {e}"))?;

    let total_bytes = resp
        .content_length()
        .or(expected_size)
        .unwrap_or(0);

    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut file = File::create(dest).map_err(|e| format!("Failed to create temporary file: {e}"))?;

    let mut downloaded_bytes: u64 = 0;
    let mut head = Vec::with_capacity(16);
    let mut last_pct: i64 = -1;

    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("Error downloading update: {e}"))?
    {
        if head.len() < 16 {
            let take = (16 - head.len()).min(chunk.len());
            head.extend_from_slice(&chunk[..take]);
        }
        file.write_all(&chunk)
            .map_err(|e| format!("Error writing update: {e}"))?;
        downloaded_bytes += chunk.len() as u64;

        let percent = if total_bytes > 0 {
            ((downloaded_bytes as f64 / total_bytes as f64) * 100.0).clamp(0.0, 100.0)
        } else {
            0.0
        };
        let pct_int = percent.floor() as i64;
        if pct_int != last_pct || downloaded_bytes == total_bytes {
            last_pct = pct_int;
            app.emit(
                "app:update_progress",
                AppUpdateProgress {
                    downloaded_bytes,
                    total_bytes,
                    percent,
                },
            );
        }
    }

    file.flush().map_err(|e| e.to_string())?;
    drop(file);

    if let Some(size) = expected_size.filter(|size| *size > 0)
        && downloaded_bytes != size
    {
        return Err(format!("Update size mismatch: {downloaded_bytes} of {size} bytes."));
    }
    if let Err(err) = validate_downloaded_binary(&head, downloaded_bytes, std::env::consts::OS) {
        let _ = std::fs::remove_file(dest);
        return Err(err);
    }

    Ok(())
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn cached_android_apk_matches(
    apk_path: &Path,
    meta_path: &Path,
    asset_url: &str,
    expected_size: Option<u64>,
) -> bool {
    use std::io::Read;

    let Ok(recorded_url) = std::fs::read_to_string(meta_path) else {
        return false;
    };
    if recorded_url.trim() != asset_url.trim() {
        return false;
    }
    let Ok(meta) = std::fs::metadata(apk_path) else {
        return false;
    };
    let len = meta.len();
    if let Some(exp) = expected_size.filter(|&s| s > 0)
        && len != exp
    {
        return false;
    }
    let Ok(mut f) = File::open(apk_path) else {
        return false;
    };
    let mut head = [0u8; 4];
    if f.read_exact(&mut head).is_err() {
        return false;
    }
    validate_downloaded_binary(&head, len, "android").is_ok()
}

pub async fn download_and_install_update(
    app: &AppHandle,
    cache_dir: &Path,
    asset_url: &str,
    expected_size: Option<u64>,
) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        let _ = cache_dir;
        let appimage_path = current_appimage_path()
            .ok_or_else(|| "Automatic installation is only available when running via AppImage.".to_string())?;
        let parent = appimage_path
            .parent()
            .ok_or_else(|| "Invalid AppImage directory.".to_string())?;
        let file_name = appimage_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("NuvioDesktop-Rust.AppImage");
        let tmp_path = parent.join(format!(".{file_name}.{}.tmp", std::process::id()));

        if let Err(err) = download_update_to(app, asset_url, &tmp_path, expected_size).await {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(err);
        }

        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp_path, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| format!("Failed to set executable permission: {e}"))?;

        if let Err(err) = std::fs::rename(&tmp_path, &appimage_path) {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(format!("Failed to replace the AppImage: {err}"));
        }

        Command::new(&appimage_path)
            .spawn()
            .map_err(|e| format!("Updated, but restarting the AppImage failed: {e}"))?;
        Ok(())
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;

        let updates_dir = cache_dir.join("updates");
        if asset_url.to_ascii_lowercase().contains(".msi") {
            let msi_path = updates_dir.join(format!("NuvioDesktop-Rust.{}.msi", std::process::id()));
            if let Err(err) = download_update_to(app, asset_url, &msi_path, expected_size).await {
                let _ = std::fs::remove_file(&msi_path);
                return Err(err);
            }
            Command::new("msiexec.exe")
                .args(["/i", &msi_path.to_string_lossy(), "/norestart"])
                .spawn()
                .map_err(|e| format!("Failed to open MSI installer: {e}"))?;
            return Ok(());
        }

        let current_exe =
            std::env::current_exe().map_err(|e| format!("Failed to locate executable: {e}"))?;
        let new_exe = updates_dir.join(format!("NuvioDesktop-Rust.{}.new.exe", std::process::id()));

        if let Err(err) = download_update_to(app, asset_url, &new_exe, expected_size).await {
            let _ = std::fs::remove_file(&new_exe);
            return Err(err);
        }

        let script_path = updates_dir.join(format!("apply-update-{}.cmd", std::process::id()));
        let pid = std::process::id();
        let script = format!(
            "@echo off\r\n\
            set \"PID={pid}\"\r\n\
            set \"SRC={}\"\r\n\
            set \"DST={}\"\r\n\
            set /a TRIES=0\r\n\
            :waitloop\r\n\
            set /a TRIES+=1\r\n\
            if %TRIES% GTR 40 goto replace\r\n\
            tasklist /FI \"PID eq %PID%\" 2>NUL | find /I \"%PID%\" >NUL\r\n\
            if not errorlevel 1 (\r\n\
              timeout /T 1 /NOBREAK >NUL\r\n\
              goto waitloop\r\n\
            )\r\n\
            :replace\r\n\
            move /Y \"%SRC%\" \"%DST%\" >NUL 2>&1\r\n\
            if errorlevel 1 (\r\n\
              copy /Y \"%SRC%\" \"%DST%\" >NUL 2>&1\r\n\
              del /F /Q \"%SRC%\" >NUL 2>&1\r\n\
            )\r\n\
            start \"\" \"%DST%\"\r\n\
            del /F /Q \"%~f0\" >NUL 2>&1\r\n",
            new_exe.display(),
            current_exe.display()
        );
        std::fs::write(&script_path, script)
            .map_err(|e| format!("Failed to prepare update script: {e}"))?;

        Command::new("cmd.exe")
            .args(["/C", &script_path.to_string_lossy()])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("Failed to start Windows update: {e}"))?;
        Ok(())
    }

    #[cfg(target_os = "android")]
    {
        // The APK stays in the app cache because the system installer only reads
        // the file after the intent is accepted (FileProvider in the manifest).
        let updates_dir = cache_dir.join("updates");
        let apk_path = updates_dir.join("nuvio-update.apk");
        let meta_path = updates_dir.join("nuvio-update.meta");
        if cached_android_apk_matches(&apk_path, &meta_path, asset_url, expected_size) {
            let total_bytes = std::fs::metadata(&apk_path).map(|m| m.len()).unwrap_or(0);
            let _ = app.emit(
                "app:update_progress",
                AppUpdateProgress {
                    downloaded_bytes: total_bytes,
                    total_bytes,
                    percent: 100.0,
                },
            );
            return crate::android_apk::install_apk(app, &apk_path).await;
        }
        if let Err(err) = download_update_to(app, asset_url, &apk_path, expected_size).await {
            let _ = std::fs::remove_file(&apk_path);
            let _ = std::fs::remove_file(&meta_path);
            return Err(err);
        }
        let _ = std::fs::write(&meta_path, asset_url.trim());
        crate::android_apk::install_apk(app, &apk_path).await
    }

    #[cfg(all(
        not(target_os = "linux"),
        not(target_os = "windows"),
        not(target_os = "android")
    ))]
    {
        let _ = (app, cache_dir, asset_url, expected_size);
        Err("Automatic update is not supported on this platform.".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::{
        GITHUB_LATEST_RELEASE_URL, GitHubAsset, MSI_MAGIC, cached_android_apk_matches,
        is_allowed_download_url, is_newer_version, parse_semver, release_url_value,
        select_platform_asset, select_windows_asset, updates_enabled_value,
        validate_downloaded_binary,
    };

    #[test]
    fn parses_opt_out_and_release_api_override() {
        assert!(updates_enabled_value(None));
        assert!(updates_enabled_value(Some("0")));
        assert!(!updates_enabled_value(Some("1")));
        assert!(!updates_enabled_value(Some(" TRUE ")));
        assert_eq!(release_url_value(None), GITHUB_LATEST_RELEASE_URL);
        assert_eq!(release_url_value(Some("   ")), GITHUB_LATEST_RELEASE_URL);
        assert_eq!(
            release_url_value(Some(" http://127.0.0.1:8799/releases/latest ")),
            "http://127.0.0.1:8799/releases/latest"
        );
    }

    #[test]
    fn parses_and_compares_semver_tags() {
        assert!(parse_semver("v0.0.4").is_some());
        assert!(is_newer_version("0.0.4", "v0.0.5"));
        assert!(is_newer_version("0.0.4", "0.1.0"));
        assert!(is_newer_version("0.0.4-rc.1", "0.0.4"));
        assert!(!is_newer_version("0.0.4", "v0.0.4"));
        assert!(!is_newer_version("0.0.4", "v0.0.3"));
        assert!(!is_newer_version("0.0.4", "v0.0.4-beta"));
        assert!(is_newer_version("0.0.4", "v0.0.5-beta"));
        // Date-based versions (YYYY.M.PATCH), also across the old 0.1.x scheme.
        assert!(is_newer_version("0.1.13", "v2026.12.0"));
        assert!(is_newer_version("2026.12.0", "v2026.12.1"));
        assert!(is_newer_version("2026.12.9", "v2027.1.0"));
        assert!(is_newer_version("2026.12.9", "v2027.1.0-beta"));
        assert!(!is_newer_version("2026.12.1", "v2026.12.0"));
        assert!(!is_newer_version("2026.12.0", "v2026.12.0"));
        assert!(!is_newer_version("2026.12.0", "2026.12"));
    }

    #[test]
    fn selects_expected_linux_and_windows_assets() {
        let assets = vec![
            GitHubAsset {
                name: "NuvioDesktop-Rust.exe".to_string(),
                browser_download_url: "https://github.com/fenixflix1/Nuvio-Rust/releases/download/v0.0.5/NuvioDesktop-Rust.exe".to_string(),
                size: 12_000_000,
            },
            GitHubAsset {
                name: "NuvioDesktop-Rust-x64.msi".to_string(),
                browser_download_url: "https://github.com/fenixflix1/Nuvio-Rust/releases/download/v0.0.5/NuvioDesktop-Rust-x64.msi".to_string(),
                size: 24_000_000,
            },
            GitHubAsset {
                name: "NuvioDesktop-Rust-x86_64.AppImage".to_string(),
                browser_download_url: "https://github.com/fenixflix1/Nuvio-Rust/releases/download/v0.0.5/NuvioDesktop-Rust-x86_64.AppImage".to_string(),
                size: 40_000_000,
            },
        ];

        assert_eq!(
            select_platform_asset(&assets, "linux", "x86_64").map(|a| a.name.as_str()),
            Some("NuvioDesktop-Rust-x86_64.AppImage")
        );
        assert_eq!(
            select_windows_asset(&assets, false).map(|a| a.name.as_str()),
            Some("NuvioDesktop-Rust.exe")
        );
        assert_eq!(
            select_windows_asset(&assets, true).map(|a| a.name.as_str()),
            Some("NuvioDesktop-Rust-x64.msi")
        );
    }

    #[test]
    fn uses_own_release_repo_and_selects_its_windows_exe() {
        assert!(GITHUB_LATEST_RELEASE_URL.contains("/repos/cronner/nuvio-rust/releases/latest"));
        let assets = vec![
            GitHubAsset {
                name: "Nuvio-rust-2026.12.0-windows-x64.zip".to_string(),
                browser_download_url: "https://github.com/cronner/nuvio-rust/releases/download/v2026.12.0/Nuvio-rust-2026.12.0-windows-x64.zip".to_string(),
                size: 50_000_000,
            },
            GitHubAsset {
                name: "Nuvio-rust-2026.12.0-windows-x64.exe".to_string(),
                browser_download_url: "https://github.com/cronner/nuvio-rust/releases/download/v2026.12.0/Nuvio-rust-2026.12.0-windows-x64.exe".to_string(),
                size: 87_000_000,
            },
        ];
        let picked = select_windows_asset(&assets, false).expect("exe asset");
        assert_eq!(picked.name, "Nuvio-rust-2026.12.0-windows-x64.exe");
        // Releases also carry the Inno Setup installer: list it first to make
        // sure the self-updater never picks it over the portable exe.
        let with_setup = vec![
            GitHubAsset {
                name: "Nuvio-rust-2026.12.2-windows-x64-setup.exe".to_string(),
                browser_download_url: "https://github.com/cronner/nuvio-rust/releases/download/v2026.12.2/Nuvio-rust-2026.12.2-windows-x64-setup.exe".to_string(),
                size: 30_000_000,
            },
            GitHubAsset {
                name: "Nuvio-rust-2026.12.2-windows-x64.exe".to_string(),
                browser_download_url: "https://github.com/cronner/nuvio-rust/releases/download/v2026.12.2/Nuvio-rust-2026.12.2-windows-x64.exe".to_string(),
                size: 87_000_000,
            },
            GitHubAsset {
                name: "Nuvio-rust-2026.12.2-windows-x64.zip".to_string(),
                browser_download_url: "https://github.com/cronner/nuvio-rust/releases/download/v2026.12.2/Nuvio-rust-2026.12.2-windows-x64.zip".to_string(),
                size: 50_000_000,
            },
        ];
        for prefer_msi in [false, true] {
            let picked = select_windows_asset(&with_setup, prefer_msi).expect("portable exe");
            assert_eq!(picked.name, "Nuvio-rust-2026.12.2-windows-x64.exe");
        }
        assert!(is_allowed_download_url(&picked.browser_download_url));
        assert_eq!(
            select_windows_asset(&assets, true).map(|a| a.name.as_str()),
            Some("Nuvio-rust-2026.12.0-windows-x64.exe")
        );
    }

    #[test]
    fn validates_download_urls_and_binary_headers() {
        assert!(is_allowed_download_url(
            "https://github.com/fenixflix1/Nuvio-Rust/releases/download/v0.0.5/NuvioDesktop-Rust.exe"
        ));
        assert!(!is_allowed_download_url("http://github.com/foo"));
        assert!(!is_allowed_download_url("https://evil.example.com/payload.exe"));

        assert!(validate_downloaded_binary(b"\x7fELF\x02\x01", 2_000_000, "linux").is_ok());
        assert!(validate_downloaded_binary(b"<html>404", 2_000_000, "linux").is_err());
        assert!(validate_downloaded_binary(b"MZ\x90\x00", 2_000_000, "windows").is_ok());
        assert!(validate_downloaded_binary(&MSI_MAGIC, 2_000_000, "windows").is_ok());
        assert!(validate_downloaded_binary(b"MZ\x90\x00", 128, "windows").is_err());
        assert!(validate_downloaded_binary(b"PK\x03\x04\x14", 2_000_000, "android").is_ok());
        assert!(validate_downloaded_binary(b"<html>404", 2_000_000, "android").is_err());
    }

    #[test]
    fn selects_android_apk_assets() {
        let assets = vec![
            GitHubAsset {
                name: "Nuvio-Android-universal.apk".to_string(),
                browser_download_url: "https://github.com/fenixflix1/Nuvio-Rust/releases/download/v0.0.8/Nuvio-Android-universal.apk".to_string(),
                size: 40_000_000,
            },
            GitHubAsset {
                name: "Nuvio-Android-arm64.apk".to_string(),
                browser_download_url: "https://github.com/fenixflix1/Nuvio-Rust/releases/download/v0.0.8/Nuvio-Android-arm64.apk".to_string(),
                size: 30_000_000,
            },
        ];

        assert_eq!(
            select_platform_asset(&assets, "android", "aarch64").map(|a| a.name.as_str()),
            Some("Nuvio-Android-arm64.apk")
        );
        assert_eq!(
            select_platform_asset(&assets, "android", "x86_64").map(|a| a.name.as_str()),
            Some("Nuvio-Android-universal.apk")
        );
    }

    #[test]
    fn reuses_cached_android_apk_only_when_url_size_and_header_match() {
        let dir = std::env::temp_dir().join(format!("nuvio-apk-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let apk = dir.join("nuvio-update.apk");
        let meta = dir.join("nuvio-update.meta");
        let url = "https://github.com/fenixflix1/Nuvio-Rust/releases/download/v0.0.9/Nuvio-Android-arm64.apk";

        let mut payload = vec![b'P', b'K', 0x03, 0x04];
        payload.resize(super::MIN_BINARY_BYTES as usize + 16, 0u8);
        std::fs::write(&apk, &payload).unwrap();
        std::fs::write(&meta, url).unwrap();

        assert!(cached_android_apk_matches(&apk, &meta, url, Some(payload.len() as u64)));
        assert!(!cached_android_apk_matches(&apk, &meta, url, Some(payload.len() as u64 + 1)));
        assert!(!cached_android_apk_matches(&apk, &meta, "https://github.com/other/app.apk", None));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
