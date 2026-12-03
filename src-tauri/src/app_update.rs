// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

//! Separate, persisted discovery and installation for signed desktop app updates
//! and Android GitHub Release APK discovery/link handoff.

use crate::contract::AppUpdateInfo;
use serde::{Deserialize, Serialize};
#[cfg(any(target_os = "linux", all(test, not(target_os = "android"))))]
use std::io::Read;
#[cfg(target_os = "linux")]
use std::process::{Command, Stdio};
#[cfg(any(
    target_os = "windows",
    target_os = "linux",
    all(test, not(target_os = "android"))
))]
use std::time::Duration;
use std::{
    fs::{self, File},
    io::Write,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Manager};
#[cfg(any(target_os = "windows", target_os = "linux"))]
use tauri_plugin_updater::UpdaterExt;
use url::Url;

const CHECK_INTERVAL: i64 = 24 * 60 * 60;
const STATUS_FILE: &str = "app-update.json";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AppUpdateState {
    #[serde(default)]
    checked_at: Option<i64>,
    #[serde(default)]
    latest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    latest_url: Option<String>,
    #[serde(default)]
    error: Option<String>,
}

impl AppUpdateState {
    fn info(&self, current: String) -> AppUpdateInfo {
        let update_available = self
            .latest
            .as_deref()
            .is_some_and(|latest| stable_version_is_newer(latest, &current));
        AppUpdateInfo {
            current,
            latest: self.latest.clone(),
            update_available,
            checked_at: self.checked_at,
            error: self.error.clone(),
        }
    }
}

fn status_path(data: &Path) -> std::path::PathBuf {
    data.join(STATUS_FILE)
}

fn read_state(data: &Path) -> Result<AppUpdateState, String> {
    let path = status_path(data);
    match fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|error| error.to_string()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(AppUpdateState::default()),
        Err(error) => Err(format!("{}: {error}", path.display())),
    }
}

fn write_state(data: &Path, state: &AppUpdateState) -> Result<(), String> {
    fs::create_dir_all(data).map_err(|error| error.to_string())?;
    let path = status_path(data);
    let temporary = data.join(format!("{STATUS_FILE}.tmp"));
    let mut file = File::create(&temporary).map_err(|error| error.to_string())?;
    serde_json::to_writer_pretty(&mut file, state).map_err(|error| error.to_string())?;
    file.write_all(b"\n").map_err(|error| error.to_string())?;
    file.sync_all().map_err(|error| error.to_string())?;
    drop(file);
    fs::rename(temporary, path).map_err(|error| error.to_string())
}

fn check_is_due(checked_at: Option<i64>, now: i64) -> bool {
    checked_at.is_none_or(|last| now.saturating_sub(last) >= CHECK_INTERVAL)
}

fn stable_version_is_newer(candidate: &str, current: &str) -> bool {
    fn parts(value: &str) -> Option<[u64; 3]> {
        let value = value.strip_prefix('v').unwrap_or(value);
        if value.contains('-') || value.contains('+') {
            return None;
        }
        let mut numbers = value.split('.').map(str::parse::<u64>);
        Some([
            numbers.next()?.ok()?,
            numbers.next()?.ok()?,
            numbers.next()?.ok()?,
        ])
        .filter(|_| numbers.next().is_none())
    }
    matches!((parts(candidate), parts(current)), (Some(new), Some(old)) if new > old)
}

#[cfg(target_os = "windows")]
fn target_for_bundle(bundle: &str) -> Result<String, String> {
    if !matches!(bundle, "nsis" | "msi") {
        return Err(format!("unsupported Windows updater bundle: {bundle}"));
    }
    Ok(format!("windows-{}-{bundle}", std::env::consts::ARCH))
}

#[cfg(target_os = "windows")]
fn installed_target() -> Result<String, String> {
    let bundle = tauri::utils::platform::bundle_type()
        .map(|kind| kind.to_string())
        .or_else(|| cfg!(debug_assertions).then(|| "nsis".to_owned()))
        .ok_or_else(|| "could not determine the installed Windows bundle type".to_owned())?;
    target_for_bundle(&bundle)
}

#[cfg(target_os = "linux")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LinuxBundle {
    AppImage,
    Deb,
}

#[cfg(target_os = "linux")]
fn linux_bundle(appimage: Option<&std::ffi::OsStr>) -> LinuxBundle {
    if appimage.is_some_and(|path| !path.is_empty()) {
        LinuxBundle::AppImage
    } else {
        LinuxBundle::Deb
    }
}

#[cfg(target_os = "linux")]
fn installed_linux_bundle() -> LinuxBundle {
    linux_bundle(std::env::var_os("APPIMAGE").as_deref())
}

#[cfg(any(target_os = "linux", target_os = "android", test))]
#[derive(Deserialize)]
struct GithubRelease {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<GithubReleaseAsset>,
}

#[cfg(any(target_os = "linux", target_os = "android", test))]
#[derive(Deserialize)]
struct GithubReleaseAsset {
    name: String,
    browser_download_url: String,
}

#[cfg(any(target_os = "linux", target_os = "android", test))]
const GITHUB_RELEASES_API: &str =
    "https://api.github.com/repos/zahidzta/zownload_application/releases/latest";

#[cfg(any(target_os = "linux", target_os = "android", test))]
fn validate_github_asset_url(
    value: &str,
    tag: &str,
    name: &str,
    expected_label: &str,
) -> Result<(), String> {
    let url = Url::parse(value).map_err(|error| error.to_string())?;
    let expected_path = format!("/zahidzta/zownload_application/releases/download/{tag}/{name}");
    if url.scheme() != "https"
        || url.host_str() != Some("github.com")
        || url.path() != expected_path
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(format!(
            "release asset URL is outside the expected GitHub {expected_label}"
        ));
    }
    Ok(())
}

#[cfg(any(target_os = "linux", all(test, not(target_os = "android"))))]
fn fetch_latest_github_release(api_url: &str) -> Result<GithubRelease, String> {
    const MAX_RESPONSE: u64 = 512 * 1024;
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|error| error.to_string())?;
    let response = client
        .get(api_url)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", "Zownload app updater")
        .send()
        .map_err(|error| error.to_string())?
        .error_for_status()
        .map_err(|error| error.to_string())?;
    if response
        .content_length()
        .is_some_and(|size| size > MAX_RESPONSE)
    {
        return Err("GitHub release metadata is too large".into());
    }
    let mut bytes = Vec::new();
    response
        .take(MAX_RESPONSE + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() as u64 > MAX_RESPONSE {
        return Err("GitHub release metadata is too large".into());
    }
    serde_json::from_slice(&bytes).map_err(|error| error.to_string())
}

#[cfg(target_os = "linux")]
fn is_amd64_deb(name: &str, version: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let amd64 = format!("_{version}_amd64.deb");
    let x86_64 = format!("_{version}_x86_64.deb");
    name.ends_with(amd64.as_str()) || name.ends_with(x86_64.as_str())
}

#[cfg(target_os = "linux")]
fn validate_deb_download_url(value: &str, tag: &str, name: &str) -> Result<(), String> {
    validate_github_asset_url(value, tag, name, ".deb asset")
}

#[cfg(target_os = "linux")]
fn select_deb_asset(release: &GithubRelease) -> Result<(String, String), String> {
    if release.draft || release.prerelease {
        return Err("latest release is not stable".into());
    }
    let version = release
        .tag_name
        .strip_prefix("app-v")
        .ok_or_else(|| "latest release has an unexpected tag".to_owned())?;
    if !stable_version_is_newer(version, "0.0.0") {
        return Err("latest release has an invalid stable version".into());
    }
    let matches = release
        .assets
        .iter()
        .filter(|asset| is_amd64_deb(&asset.name, version))
        .collect::<Vec<_>>();
    if matches.len() != 1 {
        return Err("latest release needs one x86_64 .deb asset".into());
    }
    let asset = matches[0];
    validate_deb_download_url(&asset.browser_download_url, &release.tag_name, &asset.name)?;
    Ok((version.to_owned(), asset.browser_download_url.clone()))
}

#[cfg(target_os = "linux")]
fn fetch_latest_deb() -> Result<(String, String), String> {
    let release = fetch_latest_github_release(GITHUB_RELEASES_API)?;
    select_deb_asset(&release)
}

#[cfg(target_os = "linux")]
async fn fetch_latest_deb_async() -> Result<(String, String), String> {
    tauri::async_runtime::spawn_blocking(fetch_latest_deb)
        .await
        .map_err(|error| error.to_string())?
}

#[cfg(target_os = "linux")]
fn open_deb_download(url: &str, version: &str) -> Result<(), String> {
    let parsed = Url::parse(url).map_err(|error| error.to_string())?;
    let name = parsed
        .path_segments()
        .and_then(|mut segments| segments.next_back())
        .ok_or_else(|| "saved .deb link has no asset name".to_owned())?;
    validate_deb_download_url(url, &format!("app-v{version}"), name)?;
    if !is_amd64_deb(name, version) {
        return Err("saved update link is not an x86_64 .deb asset".into());
    }
    Command::new("xdg-open")
        .arg(parsed.as_str())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("could not open the .deb download link: {error}"))?;
    Ok(())
}

#[cfg(any(target_os = "android", test))]
fn is_arm64_apk(name: &str, version: &str) -> bool {
    name == format!("Zownload_{version}_arm64-v8a.apk")
}

#[cfg(any(target_os = "android", test))]
fn validate_apk_download_url(value: &str, tag: &str, name: &str) -> Result<(), String> {
    validate_github_asset_url(value, tag, name, "arm64-v8a .apk asset")
}

#[cfg(any(target_os = "android", test))]
fn select_apk_asset(release: &GithubRelease) -> Result<(String, String), String> {
    if release.draft || release.prerelease {
        return Err("latest release is not stable".into());
    }
    let version = release
        .tag_name
        .strip_prefix("app-v")
        .ok_or_else(|| "latest release has an unexpected tag".to_owned())?;
    if !stable_version_is_newer(version, "0.0.0") {
        return Err("latest release has an invalid stable version".into());
    }
    let apk_assets = release
        .assets
        .iter()
        .filter(|asset| asset.name.to_ascii_lowercase().ends_with(".apk"))
        .collect::<Vec<_>>();
    if apk_assets.len() != 1 {
        return Err("latest release needs exactly one arm64-v8a .apk asset".into());
    }
    let asset = apk_assets[0];
    if !is_arm64_apk(&asset.name, version) {
        return Err("latest release APK does not match Zownload_<version>_arm64-v8a.apk".into());
    }
    validate_apk_download_url(&asset.browser_download_url, &release.tag_name, &asset.name)?;
    Ok((version.to_owned(), asset.browser_download_url.clone()))
}

#[cfg(any(target_os = "android", test))]
fn select_newer_apk_asset(
    release: &GithubRelease,
    current: &str,
) -> Result<Option<(String, String)>, String> {
    if release.draft || release.prerelease {
        return Err("latest release is not stable".into());
    }
    let version = release
        .tag_name
        .strip_prefix("app-v")
        .ok_or_else(|| "latest release has an unexpected tag".to_owned())?;
    if !stable_version_is_newer(version, "0.0.0") {
        return Err("latest release has an invalid stable version".into());
    }
    if !stable_version_is_newer(version, current) {
        return Ok(None);
    }
    select_apk_asset(release).map(Some)
}

#[cfg(all(test, not(target_os = "android")))]
fn fetch_latest_apk_from(api_url: &str) -> Result<(String, String), String> {
    let release = fetch_latest_github_release(api_url)?;
    select_apk_asset(&release)
}

#[cfg(any(target_os = "android", test))]
fn android_releases_api(data: &Path) -> String {
    #[cfg(debug_assertions)]
    {
        let override_path = data.join("app-update-fixture-url.txt");
        if let Ok(raw) = fs::read_to_string(&override_path) {
            let trimmed = raw.trim();
            if let Ok(url) = Url::parse(trimmed) {
                if url.scheme() == "http"
                    && matches!(url.host_str(), Some("127.0.0.1" | "localhost"))
                    && url.port().is_some()
                {
                    return trimmed.to_owned();
                }
            }
        }
    }
    #[cfg(not(debug_assertions))]
    let _ = data;
    GITHUB_RELEASES_API.to_owned()
}

#[cfg(target_os = "android")]
async fn fetch_latest_apk_release_async(
    app: &AppHandle,
    data: &Path,
) -> Result<GithubRelease, String> {
    let api_url = android_releases_api(data);
    let engine = app
        .try_state::<std::sync::Arc<crate::engine::AndroidEngine<tauri::Wry>>>()
        .ok_or_else(|| "Android engine bridge is unavailable".to_owned())?;
    let engine = std::sync::Arc::clone(engine.inner());
    let body = tauri::async_runtime::spawn_blocking(move || {
        engine.fetch_latest_app_release(&api_url).map_err(|error| {
            error
                .detail
                .unwrap_or_else(|| "could not fetch GitHub release metadata".to_owned())
        })
    })
    .await
    .map_err(|error| error.to_string())??;
    serde_json::from_str(&body).map_err(|error| error.to_string())
}

#[cfg(target_os = "android")]
async fn open_android_apk_download(
    app: &AppHandle,
    url: &str,
    version: &str,
) -> Result<(), String> {
    let expected_name = format!("Zownload_{version}_arm64-v8a.apk");
    validate_apk_download_url(url, &format!("app-v{version}"), &expected_name)?;
    let engine = app
        .try_state::<std::sync::Arc<crate::engine::AndroidEngine<tauri::Wry>>>()
        .ok_or_else(|| "Android engine bridge is unavailable".to_owned())?;
    let engine = std::sync::Arc::clone(engine.inner());
    let target = url.to_owned();
    tauri::async_runtime::spawn_blocking(move || engine.open_external_url(&target))
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| {
            error
                .detail
                .unwrap_or_else(|| "could not open the APK download link".to_owned())
        })
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
fn updater_builder(app: &AppHandle) -> Result<tauri_plugin_updater::UpdaterBuilder, String> {
    let mut builder = app.updater_builder().timeout(Duration::from_secs(30));
    #[cfg(target_os = "windows")]
    {
        builder = builder.target(installed_target()?);
    }
    #[cfg(target_os = "linux")]
    {
        if installed_linux_bundle() != LinuxBundle::AppImage {
            return Err("Tauri updater is enabled only for AppImage installs".into());
        }
        let target = tauri_plugin_updater::target()
            .ok_or_else(|| "Tauri updater is unavailable for this Linux target".to_owned())?;
        builder = builder.target(target);
    }

    // A debug-only endpoint override lets the native updater use a loopback fixture.
    #[cfg(debug_assertions)]
    if let Ok(endpoint) = std::env::var("ZOWNLOAD_TEST_UPDATER_ENDPOINT") {
        let endpoint = Url::parse(&endpoint).map_err(|error| error.to_string())?;
        builder = builder
            .endpoints(vec![endpoint])
            .map_err(|error| error.to_string())?;
    }

    Ok(builder)
}

fn now_unix_seconds() -> Result<i64, String> {
    let duration = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| error.to_string())?;
    i64::try_from(duration.as_secs()).map_err(|error| error.to_string())
}

pub(crate) async fn check_daily(app: &AppHandle) -> Result<AppUpdateInfo, String> {
    let data = app
        .path()
        .app_local_data_dir()
        .map_err(|error| error.to_string())?;
    let current = app.package_info().version.to_string();
    let now = now_unix_seconds()?;
    let mut state = read_state(&data)?;
    if check_is_due(state.checked_at, now) {
        // Persist the attempt first so a network error still respects the daily limit.
        state.checked_at = Some(now);
        state.error = None;
        write_state(&data, &state)?;
        #[cfg(target_os = "windows")]
        match updater_builder(app)?
            .build()
            .map_err(|error| error.to_string())?
            .check()
            .await
        {
            Ok(Some(update)) => {
                state.latest = Some(update.version.clone());
                state.latest_url = None;
                state.error = None;
            }
            Ok(None) => {
                state.latest = None;
                state.latest_url = None;
                state.error = None;
            }
            Err(error) => state.error = Some(error.to_string()),
        }
        #[cfg(target_os = "linux")]
        match installed_linux_bundle() {
            LinuxBundle::AppImage => match updater_builder(app)
                .and_then(|builder| builder.build().map_err(|error| error.to_string()))
            {
                Ok(updater) => match updater.check().await {
                    Ok(Some(update)) => {
                        state.latest = Some(update.version.clone());
                        state.latest_url = None;
                        state.error = None;
                    }
                    Ok(None) => {
                        state.latest = None;
                        state.latest_url = None;
                        state.error = None;
                    }
                    Err(error) => state.error = Some(error.to_string()),
                },
                Err(error) => state.error = Some(error),
            },
            LinuxBundle::Deb => match fetch_latest_deb_async().await {
                Ok((version, url)) => {
                    state.latest = Some(version);
                    state.latest_url = Some(url);
                    state.error = None;
                }
                Err(error) => state.error = Some(error),
            },
        }
        #[cfg(target_os = "android")]
        match fetch_latest_apk_release_async(app, &data)
            .await
            .and_then(|release| select_newer_apk_asset(&release, &current))
        {
            Ok(Some((version, url))) => {
                state.latest = Some(version);
                state.latest_url = Some(url);
                state.error = None;
            }
            Ok(None) => {
                state.latest = None;
                state.latest_url = None;
                state.error = None;
            }
            Err(error) => state.error = Some(error),
        }
        write_state(&data, &state)?;
    }
    Ok(state.info(current))
}

pub(crate) async fn install_available(app: &AppHandle) -> Result<(), String> {
    let data = app
        .path()
        .app_local_data_dir()
        .map_err(|error| error.to_string())?;
    let current = app.package_info().version.to_string();
    let state = read_state(&data)?;
    if !state.info(current).update_available {
        return Err("no stable app update is available".into());
    }
    #[cfg(target_os = "android")]
    {
        let release = fetch_latest_apk_release_async(app, &data).await?;
        let (latest, url) = select_apk_asset(&release)?;
        if Some(latest.as_str()) != state.latest.as_deref() {
            return Err("saved APK update is no longer available".into());
        }
        if state
            .latest_url
            .as_deref()
            .is_some_and(|saved| saved != url)
        {
            return Err("saved APK download link changed; check for updates again".into());
        }
        return open_android_apk_download(app, &url, &latest).await;
    }
    #[cfg(target_os = "linux")]
    if installed_linux_bundle() == LinuxBundle::Deb {
        let (latest, url) = fetch_latest_deb_async().await?;
        if Some(latest.as_str()) != state.latest.as_deref() {
            return Err("saved .deb update is no longer available".into());
        }
        if state
            .latest_url
            .as_deref()
            .is_some_and(|saved| saved != url)
        {
            return Err("saved .deb download link changed; check for updates again".into());
        }
        return open_deb_download(&url, &latest);
    }
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    {
        let updater = updater_builder(app)?
            .build()
            .map_err(|error| error.to_string())?;
        // Recheck the signed feed when the user acts; the UI's saved offer only
        // controls whether the install button is shown after a restart.
        let update = updater
            .check()
            .await
            .map_err(|error| error.to_string())?
            .filter(|update| Some(update.version.as_str()) == state.latest.as_deref())
            .ok_or_else(|| "saved app update is no longer available".to_owned())?;
        // Download verifies the updater signature before installation.
        let bytes = update
            .download(|_, _| {}, || {})
            .await
            .map_err(|error| error.to_string())?;
        #[cfg(target_os = "windows")]
        {
            app.state::<std::sync::Arc<crate::engine::process::Supervisor>>()
                .launch_installer(|| update.install(bytes))
                .map_err(|error| error.to_string())?
                .map_err(|error| error.to_string())
        }
        #[cfg(target_os = "linux")]
        {
            update.install(bytes).map_err(|error| error.to_string())?;
            // Stop the download queue before restarting into the installed AppImage.
            // Installing first keeps the current queue usable if installation fails.
            app.state::<std::sync::Arc<crate::engine::queue::QueueCoordinator>>()
                .close();
            app.restart();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_clock_is_separate_and_throttles_for_a_full_day() {
        assert!(check_is_due(None, 100_000));
        assert!(!check_is_due(Some(100_000), 100_000 + CHECK_INTERVAL - 1));
        assert!(check_is_due(Some(100_000), 100_000 + CHECK_INTERVAL));
        assert!(!check_is_due(Some(100_000), 99_999));
    }

    #[test]
    fn only_stable_newer_semver_versions_create_an_action() {
        let state = AppUpdateState {
            latest: Some("v1.2.0".into()),
            ..AppUpdateState::default()
        };
        assert!(state.info("1.1.9".into()).update_available);
        assert!(!state.info("1.2.0".into()).update_available);
        assert!(!stable_version_is_newer("1.3.0-beta.1", "1.2.0"));
        assert!(!stable_version_is_newer("1.2", "1.1.9"));
    }

    #[test]
    #[cfg(target_os = "windows")]
    fn custom_targets_keep_nsis_and_msi_releases_separate() {
        assert_eq!(target_for_bundle("nsis").unwrap(), "windows-x86_64-nsis");
        assert_eq!(target_for_bundle("msi").unwrap(), "windows-x86_64-msi");
        assert!(target_for_bundle("appimage").is_err());
    }

    #[test]
    fn update_action_survives_state_file_recreation() {
        let directory =
            std::env::temp_dir().join(format!("zownload-app-update-{}", uuid::Uuid::new_v4()));
        let state = AppUpdateState {
            checked_at: Some(1_800_000_000),
            latest: Some("1.2.0".into()),
            latest_url: Some("https://github.com/zahidzta/zownload_application/releases/download/app-v1.2.0/zownload_1.2.0_amd64.deb".into()),
            error: None,
        };
        write_state(&directory, &state).unwrap();
        let reloaded = read_state(&directory).unwrap();
        assert!(reloaded.info("1.1.0".into()).update_available);
        assert_eq!(reloaded.latest, state.latest);
        assert_eq!(reloaded.latest_url, state.latest_url);
        fs::remove_dir_all(directory).unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_update_path_separates_appimage_and_deb_installs() {
        assert_eq!(linux_bundle(None), LinuxBundle::Deb);
        assert_eq!(
            linux_bundle(Some(std::ffi::OsStr::new("/tmp/Zownload.AppImage"))),
            LinuxBundle::AppImage
        );
        assert_eq!(
            linux_bundle(Some(std::ffi::OsStr::new(""))),
            LinuxBundle::Deb
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn deb_release_selection_uses_the_exact_x64_package_asset() {
        let release = GithubRelease {
            tag_name: "app-v1.2.0".into(),
            draft: false,
            prerelease: false,
            assets: vec![
                GithubReleaseAsset {
                    name: "Zownload_1.2.0_amd64.deb".into(),
                    browser_download_url: "https://github.com/zahidzta/zownload_application/releases/download/app-v1.2.0/Zownload_1.2.0_amd64.deb".into(),
                },
                GithubReleaseAsset {
                    name: "Zownload_1.2.0_x86_64.AppImage".into(),
                    browser_download_url: "https://github.com/zahidzta/zownload_application/releases/download/app-v1.2.0/Zownload_1.2.0_x86_64.AppImage".into(),
                },
            ],
        };
        let selected = select_deb_asset(&release).unwrap();
        assert_eq!(selected.0, "1.2.0");
        assert!(selected.1.ends_with("Zownload_1.2.0_amd64.deb"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn deb_selection_rejects_wrong_architecture_duplicate_and_untrusted_links() {
        let wrong_arch = GithubRelease {
            tag_name: "app-v1.2.0".into(),
            draft: false,
            prerelease: false,
            assets: vec![GithubReleaseAsset {
                name: "Zownload_1.2.0_arm64.deb".into(),
                browser_download_url: "https://github.com/zahidzta/zownload_application/releases/download/app-v1.2.0/Zownload_1.2.0_arm64.deb".into(),
            }],
        };
        assert!(select_deb_asset(&wrong_arch).is_err());

        let duplicate = GithubRelease {
            assets: vec![
                GithubReleaseAsset {
                    name: "Zownload_1.2.0_amd64.deb".into(),
                    browser_download_url: "https://github.com/zahidzta/zownload_application/releases/download/app-v1.2.0/Zownload_1.2.0_amd64.deb".into(),
                },
                GithubReleaseAsset {
                    name: "zownload_1.2.0_x86_64.deb".into(),
                    browser_download_url: "https://github.com/zahidzta/zownload_application/releases/download/app-v1.2.0/zownload_1.2.0_x86_64.deb".into(),
                },
            ],
            ..wrong_arch
        };
        assert!(select_deb_asset(&duplicate).is_err());

        assert!(validate_deb_download_url(
            "https://evil.example/zownload_1.2.0_amd64.deb",
            "app-v1.2.0",
            "zownload_1.2.0_amd64.deb"
        )
        .is_err());
    }

    #[test]
    fn android_release_selection_accepts_single_arm64_apk_and_rejects_invalid_releases() {
        let valid = GithubRelease {
            tag_name: "app-v0.0.9".into(),
            draft: false,
            prerelease: false,
            assets: vec![
                GithubReleaseAsset {
                    name: "Zownload_0.0.9_arm64-v8a.apk".into(),
                    browser_download_url: "https://github.com/zahidzta/zownload_application/releases/download/app-v0.0.9/Zownload_0.0.9_arm64-v8a.apk".into(),
                },
                GithubReleaseAsset {
                    name: "Zownload_0.0.9_x64-setup.exe".into(),
                    browser_download_url: "https://github.com/zahidzta/zownload_application/releases/download/app-v0.0.9/Zownload_0.0.9_x64-setup.exe".into(),
                },
            ],
        };
        let selected = select_apk_asset(&valid).unwrap();
        assert_eq!(selected.0, "0.0.9");
        assert_eq!(
            selected.1,
            "https://github.com/zahidzta/zownload_application/releases/download/app-v0.0.9/Zownload_0.0.9_arm64-v8a.apk"
        );

        let draft = GithubRelease {
            draft: true,
            ..GithubRelease {
                tag_name: valid.tag_name.clone(),
                draft: false,
                prerelease: false,
                assets: vec![GithubReleaseAsset {
                    name: valid.assets[0].name.clone(),
                    browser_download_url: valid.assets[0].browser_download_url.clone(),
                }],
            }
        };
        assert!(select_apk_asset(&draft).is_err());

        let prerelease = GithubRelease {
            tag_name: "app-v0.0.9-rc.1".into(),
            draft: false,
            prerelease: true,
            assets: vec![GithubReleaseAsset {
                name: "Zownload_0.0.9-rc.1_arm64-v8a.apk".into(),
                browser_download_url: "https://github.com/zahidzta/zownload_application/releases/download/app-v0.0.9-rc.1/Zownload_0.0.9-rc.1_arm64-v8a.apk".into(),
            }],
        };
        assert!(select_apk_asset(&prerelease).is_err());

        let wrong_abi = GithubRelease {
            tag_name: "app-v0.0.9".into(),
            draft: false,
            prerelease: false,
            assets: vec![GithubReleaseAsset {
                name: "Zownload_0.0.9_armeabi-v7a.apk".into(),
                browser_download_url: "https://github.com/zahidzta/zownload_application/releases/download/app-v0.0.9/Zownload_0.0.9_armeabi-v7a.apk".into(),
            }],
        };
        assert!(select_apk_asset(&wrong_abi).is_err());

        let multiple_apks = GithubRelease {
            tag_name: "app-v0.0.9".into(),
            draft: false,
            prerelease: false,
            assets: vec![
                GithubReleaseAsset {
                    name: "Zownload_0.0.9_arm64-v8a.apk".into(),
                    browser_download_url: "https://github.com/zahidzta/zownload_application/releases/download/app-v0.0.9/Zownload_0.0.9_arm64-v8a.apk".into(),
                },
                GithubReleaseAsset {
                    name: "Zownload_0.0.9_universal.apk".into(),
                    browser_download_url: "https://github.com/zahidzta/zownload_application/releases/download/app-v0.0.9/Zownload_0.0.9_universal.apk".into(),
                },
            ],
        };
        assert!(select_apk_asset(&multiple_apks).is_err());

        let aab_only = GithubRelease {
            tag_name: "app-v0.0.9".into(),
            draft: false,
            prerelease: false,
            assets: vec![GithubReleaseAsset {
                name: "Zownload_0.0.9_arm64-v8a.aab".into(),
                browser_download_url: "https://github.com/zahidzta/zownload_application/releases/download/app-v0.0.9/Zownload_0.0.9_arm64-v8a.aab".into(),
            }],
        };
        assert!(select_apk_asset(&aab_only).is_err());

        assert!(validate_apk_download_url(
            "http://github.com/zahidzta/zownload_application/releases/download/app-v0.0.9/Zownload_0.0.9_arm64-v8a.apk",
            "app-v0.0.9",
            "Zownload_0.0.9_arm64-v8a.apk"
        )
        .is_err());
        assert!(validate_apk_download_url(
            "https://evil.example/Zownload_0.0.9_arm64-v8a.apk",
            "app-v0.0.9",
            "Zownload_0.0.9_arm64-v8a.apk"
        )
        .is_err());
        assert!(validate_apk_download_url(
            "https://github.com/zahidzta/zownload_application/releases/download/app-v0.0.9/Zownload_0.0.9_arm64-v8a.apk?download=1",
            "app-v0.0.9",
            "Zownload_0.0.9_arm64-v8a.apk"
        )
        .is_err());
    }

    #[cfg(not(target_os = "android"))]
    #[test]
    fn android_loopback_release_api_fetches_and_validates_apk_json() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let body = serde_json::json!({
            "tag_name": "app-v0.0.9",
            "draft": false,
            "prerelease": false,
            "assets": [{
                "name": "Zownload_0.0.9_arm64-v8a.apk",
                "browser_download_url": "https://github.com/zahidzta/zownload_application/releases/download/app-v0.0.9/Zownload_0.0.9_arm64-v8a.apk"
            }]
        })
        .to_string();

        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut req = [0u8; 1024];
            let _ = stream.read(&mut req);
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            stream.write_all(response.as_bytes()).unwrap();
        });

        let api_url = format!("http://{addr}/releases/latest");
        let (version, url) = fetch_latest_apk_from(&api_url).unwrap();
        assert_eq!(version, "0.0.9");
        assert_eq!(
            url,
            "https://github.com/zahidzta/zownload_application/releases/download/app-v0.0.9/Zownload_0.0.9_arm64-v8a.apk"
        );
        server.join().unwrap();

        let tmp = std::env::temp_dir().join(format!("zownload-5c-api-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&tmp).unwrap();
        fs::write(
            tmp.join("app-update-fixture-url.txt"),
            "https://evil.example/latest",
        )
        .unwrap();
        assert_eq!(android_releases_api(&tmp), GITHUB_RELEASES_API);
        fs::remove_dir_all(tmp).unwrap();
    }

    #[test]
    fn android_older_release_without_apk_is_treated_as_up_to_date() {
        let older = GithubRelease {
            tag_name: "app-v0.0.2".into(),
            draft: false,
            prerelease: false,
            assets: vec![GithubReleaseAsset {
                name: "Zownload_0.0.2_amd64.AppImage".into(),
                browser_download_url: "https://github.com/zahidzta/zownload_application/releases/download/app-v0.0.2/Zownload_0.0.2_amd64.AppImage".into(),
            }],
        };
        assert_eq!(select_newer_apk_asset(&older, "0.0.3").unwrap(), None);

        let newer_missing_apk = GithubRelease {
            tag_name: "app-v0.0.9".into(),
            ..older
        };
        assert!(select_newer_apk_asset(&newer_missing_apk, "0.0.3").is_err());
    }
}
