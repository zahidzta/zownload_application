// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

use crate::progress::FileDownloadBar;
use reqwest::{blocking::Client, redirect::Policy};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    env,
    fs::{self, File},
    io::{self, Read, Write},
    path::{Component, Path},
    time::Duration,
};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};
use url::Url;
use zip::ZipArchive;
use zownload_core::engine::{self, EnginePaths};

pub const OFFICIAL_YT_DLP_API: &str = "https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest";
pub const OFFICIAL_ENGINE_PACK_API: &str =
    "https://api.github.com/repos/zahidzta/zownload_application/releases/latest";
pub const OFFICIAL_ENGINE_RELEASES_LIST_API: &str =
    "https://api.github.com/repos/zahidzta/zownload_application/releases?per_page=20";

const MANIFEST_FILENAME: &str = "cli-engine.json";
const MAX_JSON_BYTES: u64 = 256 * 1024;
const MAX_RELEASES_LIST_BYTES: u64 = 1024 * 1024;
const MAX_SUMS_BYTES: u64 = 64 * 1024;
const MAX_DOWNLOAD_BYTES: u64 = 256 * 1024 * 1024;
const MAX_ZIP_ENTRIES: usize = 4096;
const MAX_ZIP_UNCOMPRESSED: u64 = 512 * 1024 * 1024;
const HTTP_TIMEOUT: Duration = Duration::from_secs(30);

#[cfg(target_os = "windows")]
pub const YT_DLP_ASSET_NAME: &str = "yt-dlp_win.zip";
#[cfg(target_os = "linux")]
pub const YT_DLP_ASSET_NAME: &str = "yt-dlp_linux.zip";
#[cfg(target_os = "macos")]
pub const YT_DLP_ASSET_NAME: &str = "yt-dlp_macos";

#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
pub const ENGINE_PACK_ASSET_NAME: &str = "zownload-engine-windows-x64.zip";
#[cfg(all(target_os = "windows", target_arch = "aarch64"))]
pub const ENGINE_PACK_ASSET_NAME: &str = "zownload-engine-windows-arm64.zip";
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub const ENGINE_PACK_ASSET_NAME: &str = "zownload-engine-linux-x64.zip";
#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
pub const ENGINE_PACK_ASSET_NAME: &str = "zownload-engine-linux-arm64.zip";
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
pub const ENGINE_PACK_ASSET_NAME: &str = "zownload-engine-macos-arm64.zip";
#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
pub const ENGINE_PACK_ASSET_NAME: &str = "zownload-engine-macos-x64.zip";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CliEngineManifest {
    pub yt_dlp_version: String,
    pub yt_dlp_sha256: String,
    pub tools_release: String,
    pub tools_sha256: String,
    pub installed_at: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum UpdateReport {
    UpToDate { version: String },
    Updated { previous: String, current: String },
}

#[derive(Deserialize)]
struct GitHubRelease {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<GitHubAsset>,
}

#[derive(Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Clone, Debug)]
struct ReleaseCandidate {
    version: String,
    asset_url: String,
    sums_url: String,
}

pub struct EngineInstaller {
    client: Client,
    yt_dlp_api: String,
    tools_api: String,
    tools_list_api: Option<String>,
    strict_official: bool,
}

pub fn is_official_github_url(url: &Url) -> bool {
    url.scheme() == "https"
        && matches!(
            url.host_str(),
            Some(
                "github.com"
                    | "api.github.com"
                    | "release-assets.githubusercontent.com"
                    | "objects.githubusercontent.com"
            )
        )
}

impl EngineInstaller {
    pub fn official() -> Result<Self, String> {
        let custom_yt = env::var("ZOWNLOAD_YT_DLP_RELEASE_API")
            .ok()
            .filter(|s| !s.trim().is_empty());
        let custom_tools = env::var("ZOWNLOAD_ENGINE_RELEASE_API")
            .ok()
            .filter(|s| !s.trim().is_empty());
        let strict = custom_yt.is_none() && custom_tools.is_none();
        let list_fallback = custom_tools
            .is_none()
            .then(|| OFFICIAL_ENGINE_RELEASES_LIST_API.to_owned());
        let mut installer = Self::with_endpoints(
            custom_yt.unwrap_or_else(|| OFFICIAL_YT_DLP_API.to_owned()),
            custom_tools.unwrap_or_else(|| OFFICIAL_ENGINE_PACK_API.to_owned()),
            strict,
        )?;
        installer.tools_list_api = list_fallback;
        Ok(installer)
    }

    pub fn with_endpoints(
        yt_dlp_api: String,
        tools_api: String,
        strict_official: bool,
    ) -> Result<Self, String> {
        let policy = Policy::custom(move |attempt| {
            if attempt.previous().len() >= 5
                || (strict_official && !is_official_github_url(attempt.url()))
            {
                attempt.error("release redirect rejected")
            } else {
                attempt.follow()
            }
        });
        let client = Client::builder()
            .tls_backend_rustls()
            .redirect(policy)
            .timeout(HTTP_TIMEOUT)
            .user_agent("zownload-cli")
            .build()
            .map_err(|error| format!("failed to build HTTP client: {error}"))?;
        Ok(Self {
            client,
            yt_dlp_api,
            tools_api,
            tools_list_api: None,
            strict_official,
        })
    }

    #[cfg(test)]
    pub fn with_list_fallback(mut self, list_api: String) -> Self {
        self.tools_list_api = Some(list_api);
        self
    }

    pub fn install(
        &self,
        data_dir: &Path,
        force: bool,
        show_progress: bool,
    ) -> Result<EnginePaths, String> {
        self.install_with_check(data_dir, force, show_progress, engine::health_check)
    }

    pub fn install_with_check(
        &self,
        data_dir: &Path,
        force: bool,
        show_progress: bool,
        check: impl Fn(&EnginePaths) -> Result<(), String>,
    ) -> Result<EnginePaths, String> {
        fs::create_dir_all(data_dir).map_err(|error| error.to_string())?;
        let active_dir = data_dir.join("engine");
        let active_paths = engine::engine_paths_in_dir(&active_dir);
        if !force && binaries_present(&active_paths) && check(&active_paths).is_ok() {
            return Ok(active_paths);
        }

        let yt_release =
            self.fetch_candidate(&self.yt_dlp_api, YT_DLP_ASSET_NAME, "SHA2-256SUMS")?;
        let tools_release = match self
            .fetch_candidate(&self.tools_api, ENGINE_PACK_ASSET_NAME, "SHA256SUMS")
            .or_else(|first_err| match &self.tools_list_api {
                Some(list_api) => {
                    self.fetch_candidate_from_list(list_api, ENGINE_PACK_ASSET_NAME, "SHA256SUMS")
                }
                None => Err(first_err),
            }) {
            Ok(candidate) => candidate,
            Err(reason) => {
                return Err(format!(
                    "{reason}\nCould not download prebuilt engine pack '{ENGINE_PACK_ASSET_NAME}'. Install Zownload Desktop or pass --engine-dir <DIR>."
                ));
            }
        };

        let id = uuid::Uuid::new_v4();
        let stage_root = data_dir.join(format!(".engine-stage-{id}"));
        let downloads_dir = stage_root.join("downloads");
        let staged_engine = stage_root.join("engine");
        let backup_dir = data_dir.join(format!(".engine-backup-{id}"));
        fs::create_dir_all(&downloads_dir).map_err(|error| error.to_string())?;
        fs::create_dir_all(&staged_engine).map_err(|error| error.to_string())?;

        let result = (|| -> Result<EnginePaths, String> {
            let yt_sums = self.fetch_text(&yt_release.sums_url, MAX_SUMS_BYTES)?;
            let yt_expected_hash = parse_sha256_sums(&yt_sums, YT_DLP_ASSET_NAME)?;

            let tools_sums = self.fetch_text(&tools_release.sums_url, MAX_SUMS_BYTES)?;
            let tools_expected_hash = parse_sha256_sums(&tools_sums, ENGINE_PACK_ASSET_NAME)?;

            let yt_file = downloads_dir.join(YT_DLP_ASSET_NAME);
            self.download_file(
                &yt_release.asset_url,
                &yt_file,
                "Downloading yt-dlp",
                show_progress,
            )?;
            let yt_actual_hash = sha256_file(&yt_file)?;
            if yt_actual_hash != yt_expected_hash {
                return Err(format!(
                    "yt-dlp checksum mismatch (expected {yt_expected_hash}, got {yt_actual_hash})"
                ));
            }

            let tools_file = downloads_dir.join(ENGINE_PACK_ASSET_NAME);
            self.download_file(
                &tools_release.asset_url,
                &tools_file,
                "Downloading ffmpeg + quickjs",
                show_progress,
            )?;
            let tools_actual_hash = sha256_file(&tools_file)?;
            if tools_actual_hash != tools_expected_hash {
                return Err(format!(
                    "engine pack checksum mismatch (expected {tools_expected_hash}, got {tools_actual_hash})"
                ));
            }

            let staged_paths = engine::engine_paths_in_dir(&staged_engine);
            #[cfg(any(target_os = "windows", target_os = "linux"))]
            {
                let yt_dir = staged_engine.join("yt-dlp");
                fs::create_dir_all(&yt_dir).map_err(|error| error.to_string())?;
                safe_extract_zip(&yt_file, &yt_dir)?;
            }
            #[cfg(target_os = "macos")]
            {
                fs::copy(&yt_file, &staged_paths.yt_dlp).map_err(|error| error.to_string())?;
            }

            safe_extract_zip(&tools_file, &staged_engine)?;
            mark_paths_executable(&staged_paths)?;
            check(&staged_paths)?;

            let manifest = CliEngineManifest {
                yt_dlp_version: yt_release.version,
                yt_dlp_sha256: yt_actual_hash,
                tools_release: tools_release.version,
                tools_sha256: tools_actual_hash,
                installed_at: current_rfc3339()?,
            };
            write_manifest(&staged_engine.join(MANIFEST_FILENAME), &manifest)?;

            if active_dir.exists() {
                fs::rename(&active_dir, &backup_dir)
                    .map_err(|error| format!("could not back up previous engine: {error}"))?;
            }
            if let Err(error) = fs::rename(&staged_engine, &active_dir) {
                if backup_dir.exists() {
                    let _ = fs::rename(&backup_dir, &active_dir);
                }
                return Err(format!("could not activate engine: {error}"));
            }

            Ok(active_paths.with_cache_dir(data_dir.join("yt-dlp-cache")))
        })();

        let _ = fs::remove_dir_all(&stage_root);
        if backup_dir.exists() && active_dir.exists() {
            let _ = fs::remove_dir_all(&backup_dir);
        }
        result
    }

    pub fn update_yt_dlp(
        &self,
        data_dir: &Path,
        show_progress: bool,
    ) -> Result<UpdateReport, String> {
        self.update_yt_dlp_with_check(data_dir, show_progress, engine::health_check)
    }

    pub fn update_yt_dlp_with_check(
        &self,
        data_dir: &Path,
        show_progress: bool,
        check: impl Fn(&EnginePaths) -> Result<(), String>,
    ) -> Result<UpdateReport, String> {
        let active_dir = data_dir.join("engine");
        let active_paths = engine::engine_paths_in_dir(&active_dir);
        if !binaries_present(&active_paths) {
            return Err("CLI engine is not installed. Run 'zownload engine install' first.".into());
        }

        let manifest_path = active_dir.join(MANIFEST_FILENAME);
        let mut manifest = read_manifest(&manifest_path).ok();
        let current_version = manifest
            .as_ref()
            .map(|m| m.yt_dlp_version.clone())
            .or_else(|| {
                crate::engine_resolve::probe_binary_version(&active_paths.yt_dlp, "--version")
            })
            .unwrap_or_else(|| "0.0.0".to_owned());

        let candidate =
            self.fetch_candidate(&self.yt_dlp_api, YT_DLP_ASSET_NAME, "SHA2-256SUMS")?;
        if !engine::newer(&candidate.version, &current_version) {
            return Ok(UpdateReport::UpToDate {
                version: current_version,
            });
        }

        let id = uuid::Uuid::new_v4();
        let stage_root = data_dir.join(format!(".yt-dlp-stage-{id}"));
        fs::create_dir_all(&stage_root).map_err(|error| error.to_string())?;

        let result = (|| -> Result<UpdateReport, String> {
            let sums = self.fetch_text(&candidate.sums_url, MAX_SUMS_BYTES)?;
            let expected_hash = parse_sha256_sums(&sums, YT_DLP_ASSET_NAME)?;

            let downloaded = stage_root.join(YT_DLP_ASSET_NAME);
            self.download_file(
                &candidate.asset_url,
                &downloaded,
                "Downloading yt-dlp update",
                show_progress,
            )?;
            let actual_hash = sha256_file(&downloaded)?;
            if actual_hash != expected_hash {
                return Err(format!(
                    "yt-dlp checksum mismatch (expected {expected_hash}, got {actual_hash})"
                ));
            }

            #[cfg(any(target_os = "windows", target_os = "linux"))]
            let staged_yt_target = stage_root.join("yt-dlp");
            #[cfg(target_os = "macos")]
            let staged_yt_target = stage_root.join("yt-dlp");

            #[cfg(any(target_os = "windows", target_os = "linux"))]
            {
                fs::create_dir_all(&staged_yt_target).map_err(|error| error.to_string())?;
                safe_extract_zip(&downloaded, &staged_yt_target)?;
            }
            #[cfg(target_os = "macos")]
            {
                fs::copy(&downloaded, &staged_yt_target).map_err(|error| error.to_string())?;
            }

            let mut probe_paths = active_paths.clone();
            #[cfg(any(target_os = "windows", target_os = "linux"))]
            {
                let bin_name = active_paths
                    .yt_dlp
                    .file_name()
                    .ok_or_else(|| "invalid yt-dlp filename".to_owned())?;
                probe_paths.yt_dlp = staged_yt_target.join(bin_name);
            }
            #[cfg(target_os = "macos")]
            {
                probe_paths.yt_dlp = staged_yt_target.clone();
            }

            set_executable(&probe_paths.yt_dlp)?;
            check(&probe_paths)?;

            #[cfg(any(target_os = "windows", target_os = "linux"))]
            let active_yt_target = active_dir.join("yt-dlp");
            #[cfg(target_os = "macos")]
            let active_yt_target = active_paths.yt_dlp.clone();

            let backup_yt_target = active_dir.join(format!(".yt-dlp-backup-{id}"));
            if active_yt_target.exists() {
                fs::rename(&active_yt_target, &backup_yt_target)
                    .map_err(|error| format!("could not back up previous yt-dlp: {error}"))?;
            }
            if let Err(error) = fs::rename(&staged_yt_target, &active_yt_target) {
                if backup_yt_target.exists() {
                    let _ = fs::rename(&backup_yt_target, &active_yt_target);
                }
                return Err(format!("could not activate updated yt-dlp: {error}"));
            }
            if backup_yt_target.exists() {
                let _ = remove_path(&backup_yt_target);
            }

            let updated_manifest = match manifest.take() {
                Some(mut existing) => {
                    existing.yt_dlp_version = candidate.version.clone();
                    existing.yt_dlp_sha256 = actual_hash;
                    existing.installed_at = current_rfc3339()?;
                    existing
                }
                None => CliEngineManifest {
                    yt_dlp_version: candidate.version.clone(),
                    yt_dlp_sha256: actual_hash,
                    tools_release: "unknown".to_owned(),
                    tools_sha256: String::new(),
                    installed_at: current_rfc3339()?,
                },
            };
            write_manifest(&manifest_path, &updated_manifest)?;

            Ok(UpdateReport::Updated {
                previous: current_version,
                current: candidate.version,
            })
        })();

        let _ = fs::remove_dir_all(&stage_root);
        result
    }

    fn fetch_candidate(
        &self,
        endpoint: &str,
        asset_name: &str,
        sums_name: &str,
    ) -> Result<ReleaseCandidate, String> {
        let body = self.fetch_bytes(endpoint, MAX_JSON_BYTES)?;
        let release: GitHubRelease = serde_json::from_slice(&body)
            .map_err(|error| format!("invalid release JSON: {error}"))?;
        self.candidate_from_release(&release, asset_name, sums_name)
    }

    fn fetch_candidate_from_list(
        &self,
        endpoint: &str,
        asset_name: &str,
        sums_name: &str,
    ) -> Result<ReleaseCandidate, String> {
        let body = self.fetch_bytes(endpoint, MAX_RELEASES_LIST_BYTES)?;
        let releases: Vec<GitHubRelease> = serde_json::from_slice(&body)
            .map_err(|error| format!("invalid releases list JSON: {error}"))?;
        for release in &releases {
            if let Ok(candidate) = self.candidate_from_release(release, asset_name, sums_name) {
                return Ok(candidate);
            }
        }
        Err(format!(
            "no published release contains '{asset_name}' and '{sums_name}'"
        ))
    }

    fn candidate_from_release(
        &self,
        release: &GitHubRelease,
        asset_name: &str,
        sums_name: &str,
    ) -> Result<ReleaseCandidate, String> {
        if release.draft || release.prerelease {
            return Err("latest release is draft or prerelease".into());
        }
        let asset_url = find_unique_asset(&release.assets, asset_name)?;
        let sums_url = find_unique_asset(&release.assets, sums_name)?;
        self.validate_url(&asset_url)?;
        self.validate_url(&sums_url)?;
        Ok(ReleaseCandidate {
            version: release.tag_name.clone(),
            asset_url,
            sums_url,
        })
    }

    fn validate_url(&self, raw: &str) -> Result<(), String> {
        let parsed = Url::parse(raw).map_err(|error| format!("invalid URL '{raw}': {error}"))?;
        if self.strict_official && !is_official_github_url(&parsed) {
            return Err(format!("rejected non-official download host: {raw}"));
        }
        Ok(())
    }

    fn fetch_bytes(&self, url: &str, limit: u64) -> Result<Vec<u8>, String> {
        let parsed = Url::parse(url).map_err(|error| format!("invalid URL '{url}': {error}"))?;
        if self.strict_official && !is_official_github_url(&parsed) {
            return Err(format!("rejected non-official endpoint: {url}"));
        }
        let response = self
            .client
            .get(url)
            .send()
            .and_then(|resp| resp.error_for_status())
            .map_err(|error| format!("request failed for {url}: {error}"))?;
        let mut bytes = Vec::new();
        let read = response
            .take(limit + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| format!("failed reading response from {url}: {error}"))?;
        if read as u64 > limit {
            return Err(format!("response from {url} exceeded size limit"));
        }
        Ok(bytes)
    }

    fn fetch_text(&self, url: &str, limit: u64) -> Result<String, String> {
        let bytes = self.fetch_bytes(url, limit)?;
        String::from_utf8(bytes).map_err(|_| format!("non-UTF-8 response from {url}"))
    }

    fn download_file(
        &self,
        url: &str,
        target: &Path,
        label: &str,
        show_progress: bool,
    ) -> Result<(), String> {
        let parsed = Url::parse(url).map_err(|error| format!("invalid URL '{url}': {error}"))?;
        if self.strict_official && !is_official_github_url(&parsed) {
            return Err(format!("rejected non-official download URL: {url}"));
        }
        let mut response = self
            .client
            .get(url)
            .send()
            .and_then(|resp| resp.error_for_status())
            .map_err(|error| format!("download failed for {url}: {error}"))?;
        let total = response.content_length();
        let bar = show_progress.then(|| FileDownloadBar::new(label, total));

        let mut file = File::create(target).map_err(|error| error.to_string())?;
        let mut downloaded: u64 = 0;
        let mut buf = [0u8; 64 * 1024];
        loop {
            let n = response
                .read(&mut buf)
                .map_err(|error| format!("download read failed: {error}"))?;
            if n == 0 {
                break;
            }
            downloaded = downloaded.saturating_add(n as u64);
            if downloaded > MAX_DOWNLOAD_BYTES {
                if let Some(pb) = bar.as_ref() {
                    pb.finish();
                }
                return Err(format!("asset exceeded {MAX_DOWNLOAD_BYTES} byte limit"));
            }
            file.write_all(&buf[..n])
                .map_err(|error| error.to_string())?;
            if let Some(pb) = bar.as_ref() {
                pb.set_position(downloaded);
            }
        }
        if let Some(pb) = bar.as_ref() {
            pb.finish();
        }
        file.flush().map_err(|error| error.to_string())?;
        file.sync_all().map_err(|error| error.to_string())
    }
}

fn find_unique_asset(assets: &[GitHubAsset], name: &str) -> Result<String, String> {
    let matches: Vec<&GitHubAsset> = assets.iter().filter(|asset| asset.name == name).collect();
    if matches.len() != 1 {
        return Err(format!("release must contain exactly one '{name}' asset"));
    }
    Ok(matches[0].browser_download_url.clone())
}

pub fn parse_sha256_sums(body: &str, filename: &str) -> Result<String, String> {
    let mut found: Option<String> = None;
    for raw_line in body.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let Some((digest_raw, name_raw)) = line.split_once(char::is_whitespace) else {
            continue;
        };
        let name = name_raw.trim().trim_start_matches('*');
        if name != filename {
            continue;
        }
        let digest = digest_raw.trim().to_ascii_lowercase();
        if digest.len() != 64 || !digest.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(format!("invalid SHA-256 digest for '{filename}'"));
        }
        if found.is_some() {
            return Err(format!("duplicate checksum entries for '{filename}'"));
        }
        found = Some(digest);
    }
    found.ok_or_else(|| format!("checksum missing for '{filename}'"))
}

pub fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file = File::open(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf).map_err(|error| error.to_string())?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

pub fn safe_extract_zip(archive_path: &Path, target_dir: &Path) -> Result<(), String> {
    let file = File::open(archive_path).map_err(|error| error.to_string())?;
    let mut archive = ZipArchive::new(file).map_err(|error| format!("invalid zip: {error}"))?;
    if archive.len() > MAX_ZIP_ENTRIES {
        return Err("zip archive has too many entries".into());
    }

    let mut total_bytes: u64 = 0;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|error| error.to_string())?;
        if entry
            .unix_mode()
            .is_some_and(|mode| (mode & 0o170000) == 0o120000)
        {
            return Err("zip archive contains unsupported symlink".into());
        }
        let Some(relative) = entry.enclosed_name() else {
            return Err("zip archive contains unsafe path".into());
        };
        if relative.components().any(|c| {
            matches!(
                c,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        }) {
            return Err("zip archive contains path traversal".into());
        }
        let dest = target_dir.join(relative);
        if entry.is_dir() {
            fs::create_dir_all(&dest).map_err(|error| error.to_string())?;
            continue;
        }
        total_bytes = total_bytes.saturating_add(entry.size());
        if total_bytes > MAX_ZIP_UNCOMPRESSED {
            return Err("zip archive uncompressed size exceeded limit".into());
        }
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let mut out = File::create(&dest).map_err(|error| error.to_string())?;
        let mut remaining = entry.by_ref().take(MAX_ZIP_UNCOMPRESSED + 1);
        let copied = io::copy(&mut remaining, &mut out).map_err(|error| error.to_string())?;
        if copied > entry.size().max(MAX_ZIP_UNCOMPRESSED) || copied > MAX_ZIP_UNCOMPRESSED {
            return Err("zip entry exceeded uncompressed limit".into());
        }
        out.sync_all().map_err(|error| error.to_string())?;
    }
    Ok(())
}

pub fn set_executable(path: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(path)
            .map_err(|error| error.to_string())?
            .permissions();
        perms.set_mode(0o755);
        fs::set_permissions(path, perms).map_err(|error| error.to_string())?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

fn mark_paths_executable(paths: &EnginePaths) -> Result<(), String> {
    set_executable(&paths.yt_dlp)?;
    set_executable(&paths.ffmpeg)?;
    set_executable(&paths.quickjs)?;
    #[cfg(target_os = "macos")]
    set_executable(&paths.ffprobe)?;
    Ok(())
}

fn binaries_present(paths: &EnginePaths) -> bool {
    let base = paths.yt_dlp.is_file() && paths.ffmpeg.is_file() && paths.quickjs.is_file();
    #[cfg(target_os = "macos")]
    {
        base && paths.ffprobe.is_file()
    }
    #[cfg(not(target_os = "macos"))]
    {
        base
    }
}

pub fn read_manifest(path: &Path) -> Result<CliEngineManifest, String> {
    let bytes = fs::read(path).map_err(|error| error.to_string())?;
    serde_json::from_slice(&bytes).map_err(|error| error.to_string())
}

fn write_manifest(path: &Path, manifest: &CliEngineManifest) -> Result<(), String> {
    let temp = path.with_extension("json.tmp");
    let mut file = File::create(&temp).map_err(|error| error.to_string())?;
    serde_json::to_writer_pretty(&mut file, manifest).map_err(|error| error.to_string())?;
    file.write_all(b"\n").map_err(|error| error.to_string())?;
    file.sync_all().map_err(|error| error.to_string())?;
    drop(file);
    fs::rename(&temp, path).map_err(|error| error.to_string())
}

fn current_rfc3339() -> Result<String, String> {
    OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .map_err(|error| error.to_string())
}

fn remove_path(path: &Path) -> io::Result<()> {
    if path.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader},
        net::TcpListener,
        thread,
    };
    use zip::{write::SimpleFileOptions, CompressionMethod, ZipWriter};

    fn make_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let cursor = io::Cursor::new(Vec::new());
        let mut writer = ZipWriter::new(cursor);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        for (name, bytes) in entries {
            writer.start_file(*name, options).unwrap();
            writer.write_all(bytes).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    fn sha256_hex(bytes: &[u8]) -> String {
        format!("{:x}", Sha256::digest(bytes))
    }

    fn serve_routes(
        routes: Vec<(&'static str, Vec<u8>)>,
        expected_requests: usize,
    ) -> (String, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            for _ in 0..expected_requests {
                let (mut stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut req_line = String::new();
                reader.read_line(&mut req_line).unwrap();
                let path = req_line.split_whitespace().nth(1).unwrap_or("/");
                loop {
                    let mut header = String::new();
                    reader.read_line(&mut header).unwrap();
                    if header.trim().is_empty() {
                        break;
                    }
                }
                if let Some((_, body)) = routes.iter().find(|(p, _)| *p == path) {
                    let head = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    stream.write_all(head.as_bytes()).unwrap();
                    stream.write_all(body).unwrap();
                } else {
                    let head =
                        "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                    stream.write_all(head.as_bytes()).unwrap();
                }
            }
        });
        (format!("http://{addr}"), handle)
    }

    #[test]
    fn parse_sha256_sums_validates_format_and_uniqueness() {
        let hash = "a".repeat(64);
        let body = format!("{hash}  yt-dlp_win.zip\n{hash} *other.bin\n");
        assert_eq!(parse_sha256_sums(&body, "yt-dlp_win.zip").unwrap(), hash);
        assert_eq!(parse_sha256_sums(&body, "other.bin").unwrap(), hash);
        assert!(parse_sha256_sums(&body, "missing.bin").is_err());

        let dup = format!("{hash}  a.zip\n{hash}  a.zip\n");
        assert!(parse_sha256_sums(&dup, "a.zip").is_err());
        assert!(parse_sha256_sums("bad  a.zip\n", "a.zip").is_err());
    }

    #[test]
    fn official_github_url_allowlist_is_strict() {
        assert!(is_official_github_url(
            &Url::parse(OFFICIAL_YT_DLP_API).unwrap()
        ));
        assert!(is_official_github_url(
            &Url::parse("https://objects.githubusercontent.com/file.zip").unwrap()
        ));
        assert!(!is_official_github_url(
            &Url::parse("http://github.com/file.zip").unwrap()
        ));
        assert!(!is_official_github_url(
            &Url::parse("https://evil.example.com/file.zip").unwrap()
        ));
    }

    #[test]
    fn safe_extract_zip_rejects_path_traversal() {
        let root = env::temp_dir().join(format!("zownload-zip-slip-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let archive_path = root.join("bad.zip");
        let cursor = io::Cursor::new(Vec::new());
        let mut writer = ZipWriter::new(cursor);
        let options = SimpleFileOptions::default();
        writer.start_file("../escape.txt", options).unwrap();
        writer.write_all(b"evil").unwrap();
        let bytes = writer.finish().unwrap().into_inner();
        fs::write(&archive_path, bytes).unwrap();

        let err = safe_extract_zip(&archive_path, &root.join("out")).unwrap_err();
        assert!(err.contains("unsafe") || err.contains("traversal"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn loopback_install_verifies_checksums_writes_manifest_and_updates_yt_dlp() {
        let root = env::temp_dir().join(format!("zownload-cli-inst-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let data_dir = root.join("data");

        #[cfg(target_os = "windows")]
        let (yt_v1, yt_v2, tools_entries): (Vec<u8>, Vec<u8>, Vec<(&str, &[u8])>) = (
            make_zip(&[("yt-dlp.exe", b"yt1")]),
            make_zip(&[("yt-dlp.exe", b"yt2")]),
            vec![("ffmpeg.exe", b"ff"), ("qjs.exe", b"qjs")],
        );
        #[cfg(target_os = "linux")]
        let (yt_v1, yt_v2, tools_entries): (Vec<u8>, Vec<u8>, Vec<(&str, &[u8])>) = (
            make_zip(&[("yt-dlp_linux", b"yt1")]),
            make_zip(&[("yt-dlp_linux", b"yt2")]),
            vec![("ffmpeg", b"ff"), ("qjs", b"qjs")],
        );
        #[cfg(target_os = "macos")]
        let (yt_v1, yt_v2, tools_entries): (Vec<u8>, Vec<u8>, Vec<(&str, &[u8])>) = (
            b"yt1".to_vec(),
            b"yt2".to_vec(),
            vec![("ffmpeg", b"ff"), ("qjs", b"qjs"), ("ffprobe", b"fp")],
        );

        let tools_zip = make_zip(&tools_entries);
        let yt1_hash = sha256_hex(&yt_v1);
        let yt2_hash = sha256_hex(&yt_v2);
        let tools_hash = sha256_hex(&tools_zip);

        let yt1_sums = format!("{yt1_hash}  {YT_DLP_ASSET_NAME}\n").into_bytes();
        let yt2_sums = format!("{yt2_hash}  {YT_DLP_ASSET_NAME}\n").into_bytes();
        let tools_sums = format!("{tools_hash}  {ENGINE_PACK_ASSET_NAME}\n").into_bytes();

        let (base, handle) = serve_routes(vec![], 0);
        drop(handle);
        let _ = base;

        // Serve install + update routes from one local listener.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let base_url = format!("http://{addr}");

        let yt_release_1 = serde_json::json!({
            "tag_name": "2026.08.19",
            "draft": false,
            "prerelease": false,
            "assets": [
                {"name": YT_DLP_ASSET_NAME, "browser_download_url": format!("{base_url}/yt1")},
                {"name": "SHA2-256SUMS", "browser_download_url": format!("{base_url}/yt1-sums")}
            ]
        })
        .to_string()
        .into_bytes();

        let yt_release_2 = serde_json::json!({
            "tag_name": "2026.09.01",
            "draft": false,
            "prerelease": false,
            "assets": [
                {"name": YT_DLP_ASSET_NAME, "browser_download_url": format!("{base_url}/yt2")},
                {"name": "SHA2-256SUMS", "browser_download_url": format!("{base_url}/yt2-sums")}
            ]
        })
        .to_string()
        .into_bytes();

        let tools_release = serde_json::json!({
            "tag_name": "cli-v1",
            "draft": false,
            "prerelease": false,
            "assets": [
                {"name": ENGINE_PACK_ASSET_NAME, "browser_download_url": format!("{base_url}/tools")},
                {"name": "SHA256SUMS", "browser_download_url": format!("{base_url}/tools-sums")}
            ]
        })
        .to_string()
        .into_bytes();

        let server = thread::spawn(move || {
            let routes: Vec<(&str, Vec<u8>)> = vec![
                ("/yt-latest-1", yt_release_1),
                ("/yt-latest-2", yt_release_2),
                ("/tools-latest", tools_release),
                ("/yt1", yt_v1),
                ("/yt1-sums", yt1_sums),
                ("/yt2", yt_v2),
                ("/yt2-sums", yt2_sums),
                ("/tools", tools_zip),
                ("/tools-sums", tools_sums),
            ];
            for _ in 0..9 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut req_line = String::new();
                reader.read_line(&mut req_line).unwrap();
                let path = req_line.split_whitespace().nth(1).unwrap_or("/");
                loop {
                    let mut header = String::new();
                    reader.read_line(&mut header).unwrap();
                    if header.trim().is_empty() {
                        break;
                    }
                }
                let (_, body) = routes.iter().find(|(p, _)| *p == path).unwrap();
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                stream.write_all(head.as_bytes()).unwrap();
                stream.write_all(body).unwrap();
            }
        });

        let installer = EngineInstaller::with_endpoints(
            format!("{base_url}/yt-latest-1"),
            format!("{base_url}/tools-latest"),
            false,
        )
        .unwrap();
        let installed = installer
            .install_with_check(&data_dir, false, false, |p| {
                assert!(binaries_present(p));
                Ok(())
            })
            .unwrap();
        assert!(installed.yt_dlp.is_file());
        assert!(installed.ffmpeg.is_file());
        assert!(installed.quickjs.is_file());

        let manifest = read_manifest(&data_dir.join("engine").join(MANIFEST_FILENAME)).unwrap();
        assert_eq!(manifest.yt_dlp_version, "2026.08.19");
        assert_eq!(manifest.yt_dlp_sha256, yt1_hash);
        assert_eq!(manifest.tools_sha256, tools_hash);

        let updater = EngineInstaller::with_endpoints(
            format!("{base_url}/yt-latest-2"),
            format!("{base_url}/tools-latest"),
            false,
        )
        .unwrap();
        let report = updater
            .update_yt_dlp_with_check(&data_dir, false, |p| {
                assert_eq!(fs::read(&p.yt_dlp).unwrap(), b"yt2");
                Ok(())
            })
            .unwrap();
        assert_eq!(
            report,
            UpdateReport::Updated {
                previous: "2026.08.19".into(),
                current: "2026.09.01".into()
            }
        );
        assert_eq!(fs::read(&installed.yt_dlp).unwrap(), b"yt2");

        server.join().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn loopback_install_rejects_checksum_mismatch_before_activation() {
        let root = env::temp_dir().join(format!("zownload-cli-badhash-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let data_dir = root.join("data");

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let base_url = format!("http://{addr}");

        let yt_release = serde_json::json!({
            "tag_name": "2026.08.19",
            "draft": false,
            "prerelease": false,
            "assets": [
                {"name": YT_DLP_ASSET_NAME, "browser_download_url": format!("{base_url}/yt")},
                {"name": "SHA2-256SUMS", "browser_download_url": format!("{base_url}/yt-sums")}
            ]
        })
        .to_string()
        .into_bytes();

        let tools_release = serde_json::json!({
            "tag_name": "cli-v1",
            "draft": false,
            "prerelease": false,
            "assets": [
                {"name": ENGINE_PACK_ASSET_NAME, "browser_download_url": format!("{base_url}/tools")},
                {"name": "SHA256SUMS", "browser_download_url": format!("{base_url}/tools-sums")}
            ]
        })
        .to_string()
        .into_bytes();

        let bad_sums = format!("{}  {YT_DLP_ASSET_NAME}\n", "0".repeat(64)).into_bytes();
        let tools_sums = format!("{}  {ENGINE_PACK_ASSET_NAME}\n", "1".repeat(64)).into_bytes();

        let server = thread::spawn(move || {
            let routes: Vec<(&str, Vec<u8>)> = vec![
                ("/yt-latest", yt_release),
                ("/tools-latest", tools_release),
                ("/yt", b"tampered-yt".to_vec()),
                ("/yt-sums", bad_sums),
                ("/tools-sums", tools_sums),
            ];
            for _ in 0..5 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut req_line = String::new();
                reader.read_line(&mut req_line).unwrap();
                let path = req_line.split_whitespace().nth(1).unwrap_or("/");
                loop {
                    let mut header = String::new();
                    reader.read_line(&mut header).unwrap();
                    if header.trim().is_empty() {
                        break;
                    }
                }
                let (_, body) = routes.iter().find(|(p, _)| *p == path).unwrap();
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                stream.write_all(head.as_bytes()).unwrap();
                stream.write_all(body).unwrap();
            }
        });

        let installer = EngineInstaller::with_endpoints(
            format!("{base_url}/yt-latest"),
            format!("{base_url}/tools-latest"),
            false,
        )
        .unwrap();
        let err = installer
            .install_with_check(&data_dir, false, false, |_| Ok(()))
            .unwrap_err();
        assert!(err.contains("checksum mismatch"));
        assert!(!data_dir.join("engine").exists());

        server.join().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn loopback_install_falls_back_to_releases_list_when_latest_is_desktop_release() {
        let root = env::temp_dir().join(format!("zownload-cli-fallback-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let data_dir = root.join("data");

        #[cfg(target_os = "windows")]
        let (yt_bytes, tools_entries): (Vec<u8>, Vec<(&str, &[u8])>) = (
            make_zip(&[("yt-dlp.exe", b"yt1")]),
            vec![("ffmpeg.exe", b"ff"), ("qjs.exe", b"qjs")],
        );
        #[cfg(target_os = "linux")]
        let (yt_bytes, tools_entries): (Vec<u8>, Vec<(&str, &[u8])>) = (
            make_zip(&[("yt-dlp_linux", b"yt1")]),
            vec![("ffmpeg", b"ff"), ("qjs", b"qjs")],
        );
        #[cfg(target_os = "macos")]
        let (yt_bytes, tools_entries): (Vec<u8>, Vec<(&str, &[u8])>) = (
            b"yt1".to_vec(),
            vec![("ffmpeg", b"ff"), ("qjs", b"qjs"), ("ffprobe", b"fp")],
        );

        let tools_zip = make_zip(&tools_entries);
        let yt_hash = sha256_hex(&yt_bytes);
        let tools_hash = sha256_hex(&tools_zip);
        let yt_sums = format!("{yt_hash}  {YT_DLP_ASSET_NAME}\n").into_bytes();
        let tools_sums = format!("{tools_hash}  {ENGINE_PACK_ASSET_NAME}\n").into_bytes();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let base_url = format!("http://{addr}");

        let yt_release = serde_json::json!({
            "tag_name": "2026.08.19",
            "draft": false,
            "prerelease": false,
            "assets": [
                {"name": YT_DLP_ASSET_NAME, "browser_download_url": format!("{base_url}/yt")},
                {"name": "SHA2-256SUMS", "browser_download_url": format!("{base_url}/yt-sums")}
            ]
        })
        .to_string()
        .into_bytes();

        // Simulate /releases/latest returning a Desktop app-v1.1.0 release without CLI engine packs.
        let desktop_latest = serde_json::json!({
            "tag_name": "app-v1.1.0",
            "draft": false,
            "prerelease": false,
            "assets": [
                {"name": "Zownload_1.1.0_x64-setup.exe", "browser_download_url": format!("{base_url}/desktop.exe")}
            ]
        })
        .to_string()
        .into_bytes();

        // /releases?per_page=20 contains the desktop release first, then cli-v1.1.0.
        let releases_list = serde_json::json!([
            {
                "tag_name": "app-v1.1.0",
                "draft": false,
                "prerelease": false,
                "assets": [
                    {"name": "Zownload_1.1.0_x64-setup.exe", "browser_download_url": format!("{base_url}/desktop.exe")}
                ]
            },
            {
                "tag_name": "cli-v1.1.0",
                "draft": false,
                "prerelease": false,
                "assets": [
                    {"name": ENGINE_PACK_ASSET_NAME, "browser_download_url": format!("{base_url}/tools")},
                    {"name": "SHA256SUMS", "browser_download_url": format!("{base_url}/tools-sums")}
                ]
            }
        ])
        .to_string()
        .into_bytes();

        let server = thread::spawn(move || {
            let routes: Vec<(&str, Vec<u8>)> = vec![
                ("/yt-latest", yt_release),
                ("/tools-latest", desktop_latest),
                ("/tools-list", releases_list),
                ("/yt", yt_bytes),
                ("/yt-sums", yt_sums),
                ("/tools", tools_zip),
                ("/tools-sums", tools_sums),
            ];
            for _ in 0..7 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut req_line = String::new();
                reader.read_line(&mut req_line).unwrap();
                let path = req_line.split_whitespace().nth(1).unwrap_or("/");
                loop {
                    let mut header = String::new();
                    reader.read_line(&mut header).unwrap();
                    if header.trim().is_empty() {
                        break;
                    }
                }
                let (_, body) = routes.iter().find(|(p, _)| *p == path).unwrap();
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                stream.write_all(head.as_bytes()).unwrap();
                stream.write_all(body).unwrap();
            }
        });

        let installer = EngineInstaller::with_endpoints(
            format!("{base_url}/yt-latest"),
            format!("{base_url}/tools-latest"),
            false,
        )
        .unwrap()
        .with_list_fallback(format!("{base_url}/tools-list"));

        let paths = installer
            .install_with_check(&data_dir, false, false, |p| {
                assert!(binaries_present(p));
                Ok(())
            })
            .unwrap();
        assert!(paths.ffmpeg.is_file());
        let manifest = read_manifest(&data_dir.join("engine").join(MANIFEST_FILENAME)).unwrap();
        assert_eq!(manifest.tools_release, "cli-v1.1.0");

        server.join().unwrap();
        fs::remove_dir_all(root).unwrap();
    }
}
