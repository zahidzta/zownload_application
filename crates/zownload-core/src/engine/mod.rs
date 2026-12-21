// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
    sync::atomic::AtomicBool,
    time::Duration,
};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};
#[cfg(any(target_os = "windows", target_os = "linux"))]
use zip::ZipArchive;

pub mod analysis;
pub(crate) mod lyrics;
pub mod process;
pub mod queue;
pub mod single;
pub(crate) mod site_fallbacks;
pub(crate) mod spotify;
pub mod updater;
pub mod zip_output;

pub const YT_DLP_VERSION: &str = "2026.08.19";
#[cfg(target_os = "windows")]
pub const YT_DLP_HASH: &str = "30b4c14aafab6082becff7881e41b76df46dc43ea7633479410a91e29da492bf";
#[cfg(target_os = "windows")]
const FFMPEG_HASH: &str = "085792ff4ca417fc5b97a182b7cbe5164f4d40d03db8cd28a2ff8dd468474cdc";
#[cfg(target_os = "windows")]
const QUICKJS_HASH: &str = "54c14e5daf8165ced474a1e19b7be6e38d56e3d94412867ea6651a1c7cbc074b";
#[cfg(target_os = "linux")]
pub const YT_DLP_HASH: &str = "32e72032766bef9199d99d15beb69fd52e46df8f8b06f0d8745db59e04d339e9";
#[cfg(target_os = "linux")]
const FFMPEG_HASH: &str = "9cf7a8b7c78c09d74491cc8d601f88acae33ac50c3f6bbbf86b2b9b5b2fdac38";
#[cfg(target_os = "linux")]
const QUICKJS_HASH: &str = "50263177cb921024aabc0807a31d71be7fa3c22f0c5824c3c6a2d1cf920f300c";
#[cfg(target_os = "macos")]
pub const YT_DLP_HASH: &str = "0f192b7ec147ab6288885d6351d9ab67367640029b4377576ef46dd79cf7b202";
#[cfg(target_os = "macos")]
const FFMPEG_HASH: &str = "0000000000000000000000000000000000000000000000000000000000000000";
#[cfg(target_os = "macos")]
const FFPROBE_HASH: &str = "0000000000000000000000000000000000000000000000000000000000000000";
#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
const QUICKJS_HASH: &str = "554102a8a9c0d0c5e24cd138ad7a790f330fd926310c01009265589a446ef90a";
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
const QUICKJS_HASH: &str = "fba79a316a53ed58a17709a39c173218f8bc825831094b6033ce0510a713bb43";
const PROBE_TIMEOUT: Duration = Duration::from_secs(10);
#[cfg(any(target_os = "windows", target_os = "linux"))]
const MAX_ARCHIVE_ENTRIES: usize = 4096;
#[cfg(any(target_os = "windows", target_os = "linux"))]
const MAX_ARCHIVE_UNCOMPRESSED_BYTES: u64 = 256 * 1024 * 1024;

#[cfg(target_os = "windows")]
pub(crate) const YT_DLP_ASSET: &str = "yt-dlp_win.zip";
#[cfg(target_os = "linux")]
pub(crate) const YT_DLP_ASSET: &str = "yt-dlp_linux.zip";
#[cfg(target_os = "macos")]
pub(crate) const YT_DLP_ASSET: &str = "yt-dlp_macos";
#[cfg(any(target_os = "windows", target_os = "linux"))]
pub(crate) const YT_DLP_DIRNAME: &str = "yt-dlp";
#[cfg(target_os = "windows")]
pub(crate) const YT_DLP_ARCHIVE_FILENAME: &str = "yt-dlp_win.zip";
#[cfg(target_os = "linux")]
pub(crate) const YT_DLP_ARCHIVE_FILENAME: &str = "yt-dlp_linux.zip";
#[cfg(target_os = "windows")]
pub(crate) const YT_DLP_FILENAME: &str = "yt-dlp.exe";
#[cfg(target_os = "linux")]
pub(crate) const YT_DLP_FILENAME: &str = "yt-dlp_linux";
#[cfg(target_os = "macos")]
pub(crate) const YT_DLP_FILENAME: &str = "yt-dlp";
#[cfg(target_os = "windows")]
const FFMPEG_FILENAME: &str = "ffmpeg.exe";
#[cfg(any(target_os = "linux", target_os = "macos"))]
const FFMPEG_FILENAME: &str = "ffmpeg";
#[cfg(target_os = "macos")]
const FFPROBE_FILENAME: &str = "ffprobe";
#[cfg(target_os = "windows")]
const QUICKJS_FILENAME: &str = "qjs.exe";
#[cfg(any(target_os = "linux", target_os = "macos"))]
const QUICKJS_FILENAME: &str = "qjs";
#[cfg(any(target_os = "windows", target_os = "linux"))]
pub(crate) const CANDIDATE_FILENAME: &str = "candidate.zip";
#[cfg(target_os = "macos")]
pub(crate) const CANDIDATE_FILENAME: &str = "candidate";
#[cfg(any(target_os = "windows", target_os = "linux"))]
pub(crate) const CANDIDATE_DOWNLOAD_FILENAME: &str = "candidate-download.zip";
#[cfg(target_os = "macos")]
pub(crate) const CANDIDATE_DOWNLOAD_FILENAME: &str = "candidate-download";

pub struct BaselineHashes<'a> {
    pub yt_dlp: &'a str,
    pub ffmpeg: &'a str,
    pub quickjs: &'a str,
    #[cfg(target_os = "macos")]
    pub ffprobe: &'a str,
}

type Hashes<'a> = BaselineHashes<'a>;

const BASELINE_HASHES: BaselineHashes<'static> = BaselineHashes {
    yt_dlp: YT_DLP_HASH,
    ffmpeg: FFMPEG_HASH,
    quickjs: QUICKJS_HASH,
    #[cfg(target_os = "macos")]
    ffprobe: FFPROBE_HASH,
};

#[derive(Debug)]
pub enum EngineStatus {
    Ready(EnginePaths),
    Unavailable(String),
}

#[derive(Clone, Debug)]
pub(crate) struct ResourcePaths {
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    pub(crate) yt_dlp_archive: PathBuf,
    #[cfg(target_os = "macos")]
    pub(crate) yt_dlp: PathBuf,
    pub(crate) ffmpeg: PathBuf,
    pub(crate) quickjs: PathBuf,
    #[cfg(target_os = "macos")]
    pub(crate) ffprobe: PathBuf,
}

impl ResourcePaths {
    pub(crate) fn in_dir(dir: &Path) -> Self {
        Self {
            #[cfg(any(target_os = "windows", target_os = "linux"))]
            yt_dlp_archive: dir.join(YT_DLP_ARCHIVE_FILENAME),
            #[cfg(target_os = "macos")]
            yt_dlp: dir.join(YT_DLP_FILENAME),
            ffmpeg: dir.join(FFMPEG_FILENAME),
            quickjs: dir.join(QUICKJS_FILENAME),
            #[cfg(target_os = "macos")]
            ffprobe: dir.join(FFPROBE_FILENAME),
        }
    }

    #[cfg(any(target_os = "windows", target_os = "linux"))]
    fn entries<'a>(&'a self, hashes: &'a Hashes<'_>) -> [(&'a Path, &'a str); 3] {
        [
            (&self.yt_dlp_archive, hashes.yt_dlp),
            (&self.ffmpeg, hashes.ffmpeg),
            (&self.quickjs, hashes.quickjs),
        ]
    }

    #[cfg(target_os = "macos")]
    fn entries<'a>(&'a self, hashes: &'a Hashes<'_>) -> [(&'a Path, &'a str); 4] {
        [
            (&self.yt_dlp, hashes.yt_dlp),
            (&self.ffmpeg, hashes.ffmpeg),
            (&self.quickjs, hashes.quickjs),
            (&self.ffprobe, hashes.ffprobe),
        ]
    }
}

#[derive(Clone, Debug)]
pub struct EnginePaths {
    pub yt_dlp: PathBuf,
    pub ffmpeg: PathBuf,
    pub quickjs: PathBuf,
    #[cfg(target_os = "macos")]
    pub ffprobe: PathBuf,
    pub cache_dir: Option<PathBuf>,
}

impl EnginePaths {
    pub fn in_dir(dir: &Path) -> Self {
        Self {
            #[cfg(any(target_os = "windows", target_os = "linux"))]
            yt_dlp: dir.join(YT_DLP_DIRNAME).join(YT_DLP_FILENAME),
            #[cfg(target_os = "macos")]
            yt_dlp: dir.join(YT_DLP_FILENAME),
            ffmpeg: dir.join(FFMPEG_FILENAME),
            quickjs: dir.join(QUICKJS_FILENAME),
            #[cfg(target_os = "macos")]
            ffprobe: dir.join(FFPROBE_FILENAME),
            cache_dir: None,
        }
    }

    pub fn with_cache_dir(mut self, dir: PathBuf) -> Self {
        self.cache_dir = Some(dir);
        self
    }

    /// App data root directory, derived from `ffmpeg` (two levels down at `<app_data>/engine/ffmpeg`).
    pub fn app_data_dir(&self) -> Option<PathBuf> {
        self.ffmpeg
            .parent()
            .and_then(Path::parent)
            .map(Path::to_path_buf)
    }

    #[cfg(any(target_os = "windows", target_os = "linux"))]
    pub(crate) fn yt_dlp_dir(&self) -> Option<PathBuf> {
        self.ffmpeg.parent().map(|dir| dir.join(YT_DLP_DIRNAME))
    }

    /// App-private yt-dlp cache directory, derived from `ffmpeg` (always
    /// directly under `<app_data>/engine/`) unless explicitly overridden.
    pub fn yt_dlp_cache_dir(&self) -> PathBuf {
        self.cache_dir.clone().unwrap_or_else(|| {
            self.ffmpeg
                .parent()
                .map(|dir| dir.join("yt-dlp-cache"))
                .unwrap_or_else(|| PathBuf::from("yt-dlp-cache"))
        })
    }

    #[cfg(target_os = "macos")]
    fn entries<'a>(&'a self, hashes: &'a Hashes<'_>) -> [(&'a Path, &'a str); 4] {
        [
            (&self.yt_dlp, hashes.yt_dlp),
            (&self.ffmpeg, hashes.ffmpeg),
            (&self.quickjs, hashes.quickjs),
            (&self.ffprobe, hashes.ffprobe),
        ]
    }
}

fn set_executable(path: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = fs::metadata(path)
            .map_err(|error| format!("{}: {error}", path.display()))?
            .permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(path, permissions)
            .map_err(|error| format!("{}: {error}", path.display()))?;
    }
    #[cfg(target_os = "windows")]
    let _ = path;
    Ok(())
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct EngineManifest {
    yt_dlp: YtDlpManifest,
    baseline_app_version: String,
    #[serde(default)]
    failed_versions: Vec<String>,
    #[serde(default)]
    manual_retry_versions: Vec<String>,
    #[serde(default)]
    last_update_check: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pending_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reverted_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pending_sha256: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct YtDlpManifest {
    version: String,
    source: String,
    state: String,
    installed_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tree_sha256: Option<String>,
}

pub(crate) fn hash_file(path: &Path) -> Result<String, String> {
    let mut file = File::open(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut hash = Sha256::new();
    let mut chunk = [0u8; 64 * 1024];
    loop {
        let count = file.read(&mut chunk).map_err(|error| error.to_string())?;
        if count == 0 {
            break;
        }
        hash.update(&chunk[..count]);
    }
    Ok(format!("{:x}", hash.finalize()))
}

fn is_sha256_hex(value: Option<&str>) -> bool {
    value.is_some_and(|hash| hash.len() == 64 && hash.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

#[cfg_attr(not(any(target_os = "windows", target_os = "linux")), allow(dead_code))]
fn is_safe_relative_path(path: &Path) -> bool {
    let mut components = path.components().peekable();
    if components.peek().is_none() {
        return false;
    }
    components.all(|component| matches!(component, Component::Normal(_)))
}

#[cfg(unix)]
fn is_safe_in_tree_symlink(link_rel: &Path, target: &Path) -> bool {
    if target.as_os_str().is_empty() || target.is_absolute() {
        return false;
    }
    let mut depth = link_rel.parent().map_or(0usize, |parent| {
        parent
            .components()
            .filter(|component| matches!(component, Component::Normal(_)))
            .count()
    });
    for component in target.components() {
        match component {
            Component::CurDir => {}
            Component::Normal(_) => depth += 1,
            Component::ParentDir => {
                if depth == 0 {
                    return false;
                }
                depth -= 1;
            }
            Component::Prefix(_) | Component::RootDir => return false,
        }
    }
    true
}

fn collect_tree_entries(
    base: &Path,
    dir: &Path,
    entries: &mut Vec<(String, PathBuf)>,
) -> Result<(), String> {
    let read_dir = fs::read_dir(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    for entry in read_dir {
        let entry = entry.map_err(|error| format!("{}: {error}", dir.display()))?;
        let path = entry.path();
        let meta =
            fs::symlink_metadata(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        let rel = path
            .strip_prefix(base)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        let rel_norm = rel
            .components()
            .filter_map(|component| match component {
                Component::Normal(part) => Some(part.to_string_lossy().into_owned()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("/");
        if rel_norm.is_empty() {
            return Err(format!("invalid empty tree entry under {}", path.display()));
        }
        let kind = meta.file_type();
        entries.push((rel_norm, path.clone()));
        if kind.is_dir() && !kind.is_symlink() {
            collect_tree_entries(base, &path, entries)?;
        }
    }
    Ok(())
}

/// Deterministic SHA-256 hash over every directory, file, and safe symlink under `dir`.
pub fn hash_tree(dir: &Path) -> Result<String, String> {
    let root_meta =
        fs::symlink_metadata(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    if !root_meta.is_dir() || root_meta.file_type().is_symlink() {
        return Err(format!("expected a directory at {}", dir.display()));
    }
    let mut entries = Vec::new();
    collect_tree_entries(dir, dir, &mut entries)?;
    entries.sort_by(|left, right| left.0.cmp(&right.0));

    let mut hash = Sha256::new();
    let mut chunk = [0u8; 64 * 1024];
    for (rel_norm, path) in entries {
        let meta =
            fs::symlink_metadata(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        let kind = meta.file_type();
        if kind.is_symlink() {
            #[cfg(unix)]
            {
                let target =
                    fs::read_link(&path).map_err(|error| format!("{}: {error}", path.display()))?;
                let rel_path = Path::new(&rel_norm);
                if !is_safe_in_tree_symlink(rel_path, &target) {
                    return Err(format!("unsafe symlink in yt-dlp tree: {}", path.display()));
                }
                let target_str = target
                    .to_str()
                    .ok_or_else(|| format!("non-UTF-8 symlink target at {}", path.display()))?;
                hash.update(b"L\0");
                hash.update(rel_norm.as_bytes());
                hash.update(b"\0");
                hash.update(target_str.as_bytes());
                hash.update(b"\0");
            }
            #[cfg(not(unix))]
            {
                return Err(format!(
                    "symlinks are unsupported in yt-dlp tree: {}",
                    path.display()
                ));
            }
        } else if kind.is_dir() {
            hash.update(b"D\0");
            hash.update(rel_norm.as_bytes());
            hash.update(b"\0");
        } else if kind.is_file() {
            hash.update(b"F\0");
            hash.update(rel_norm.as_bytes());
            hash.update(b"\0");
            hash.update(meta.len().to_le_bytes());
            let mut file =
                File::open(&path).map_err(|error| format!("{}: {error}", path.display()))?;
            loop {
                let count = file.read(&mut chunk).map_err(|error| error.to_string())?;
                if count == 0 {
                    break;
                }
                hash.update(&chunk[..count]);
            }
        } else {
            return Err(format!(
                "unsupported entry type in yt-dlp tree: {}",
                path.display()
            ));
        }
    }
    Ok(format!("{:x}", hash.finalize()))
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
pub(crate) fn extract_yt_dlp_archive(
    archive_path: &Path,
    dest_dir: &Path,
) -> Result<PathBuf, String> {
    fs::create_dir_all(dest_dir)
        .map_err(|error| format!("create yt-dlp directory {}: {error}", dest_dir.display()))?;
    let file =
        File::open(archive_path).map_err(|error| format!("{}: {error}", archive_path.display()))?;
    let mut archive = ZipArchive::new(file)
        .map_err(|error| format!("invalid yt-dlp archive {}: {error}", archive_path.display()))?;
    if archive.len() > MAX_ARCHIVE_ENTRIES {
        return Err(format!(
            "yt-dlp archive exceeds entry limit ({} > {MAX_ARCHIVE_ENTRIES})",
            archive.len()
        ));
    }

    let mut total_bytes: u64 = 0;
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|error| format!("yt-dlp archive entry {index}: {error}"))?;
        let entry_name = entry
            .name()
            .map_err(|error| format!("yt-dlp archive entry {index}: {error}"))?
            .into_owned();
        let rel = entry
            .enclosed_name()
            .ok_or_else(|| format!("unsafe archive entry path: {entry_name}"))?;
        if !is_safe_relative_path(&rel) {
            return Err(format!("unsafe archive entry path: {entry_name}"));
        }
        let out_path = dest_dir.join(&rel);
        if entry.is_dir() {
            fs::create_dir_all(&out_path)
                .map_err(|error| format!("create directory {}: {error}", out_path.display()))?;
            continue;
        }
        if entry.is_symlink() {
            #[cfg(unix)]
            {
                let mut target_bytes = Vec::new();
                let read = (&mut entry)
                    .take(4097)
                    .read_to_end(&mut target_bytes)
                    .map_err(|error| format!("read symlink {entry_name}: {error}"))?;
                if read > 4096 {
                    return Err(format!("symlink target too long: {entry_name}"));
                }
                let target_str = String::from_utf8(target_bytes)
                    .map_err(|_| format!("non-UTF-8 symlink target: {entry_name}"))?;
                let target_path = Path::new(&target_str);
                if !is_safe_in_tree_symlink(&rel, target_path) {
                    return Err(format!("unsafe archive symlink target: {entry_name}"));
                }
                if let Some(parent) = out_path.parent() {
                    fs::create_dir_all(parent).map_err(|error| {
                        format!("create directory {}: {error}", parent.display())
                    })?;
                }
                std::os::unix::fs::symlink(target_path, &out_path)
                    .map_err(|error| format!("create symlink {}: {error}", out_path.display()))?;
                continue;
            }
            #[cfg(not(unix))]
            {
                return Err(format!(
                    "symlinks are unsupported in yt-dlp archive: {entry_name}"
                ));
            }
        }
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|error| format!("create directory {}: {error}", parent.display()))?;
        }
        let remaining = MAX_ARCHIVE_UNCOMPRESSED_BYTES.saturating_sub(total_bytes);
        let mut out_file = File::create(&out_path)
            .map_err(|error| format!("create extracted file {}: {error}", out_path.display()))?;
        let written = io::copy(&mut (&mut entry).take(remaining + 1), &mut out_file)
            .map_err(|error| format!("extract {}: {error}", out_path.display()))?;
        if written > remaining {
            return Err("yt-dlp archive exceeds maximum uncompressed size".into());
        }
        total_bytes += written;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = if entry.unix_mode().is_some_and(|mode| mode & 0o111 != 0) {
                0o755
            } else {
                0o644
            };
            drop(out_file);
            fs::set_permissions(&out_path, fs::Permissions::from_mode(mode))
                .map_err(|error| format!("set permissions {}: {error}", out_path.display()))?;
        }
    }

    let executable = dest_dir.join(YT_DLP_FILENAME);
    let exe_meta = fs::symlink_metadata(&executable).map_err(|error| {
        format!(
            "missing yt-dlp executable {}: {error}",
            executable.display()
        )
    })?;
    if !exe_meta.is_file() || exe_meta.file_type().is_symlink() {
        return Err(format!(
            "extracted yt-dlp entry is not a regular file: {}",
            executable.display()
        ));
    }
    set_executable(&executable)?;
    Ok(executable)
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
pub(crate) fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    let src_meta = fs::symlink_metadata(src)
        .map_err(|error| format!("missing directory {}: {error}", src.display()))?;
    if !src_meta.is_dir() || src_meta.file_type().is_symlink() {
        return Err(format!("expected directory at {}", src.display()));
    }
    copy_dir_inner(src, src, dst)
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
fn copy_dir_inner(root_src: &Path, current_src: &Path, current_dst: &Path) -> Result<(), String> {
    fs::create_dir_all(current_dst)
        .map_err(|error| format!("create directory {}: {error}", current_dst.display()))?;
    for entry in fs::read_dir(current_src)
        .map_err(|error| format!("read directory {}: {error}", current_src.display()))?
    {
        let entry =
            entry.map_err(|error| format!("read directory {}: {error}", current_src.display()))?;
        let src_path = entry.path();
        let dst_path = current_dst.join(entry.file_name());
        let meta = fs::symlink_metadata(&src_path)
            .map_err(|error| format!("{}: {error}", src_path.display()))?;
        let kind = meta.file_type();
        if kind.is_symlink() {
            #[cfg(unix)]
            {
                let rel = src_path
                    .strip_prefix(root_src)
                    .map_err(|error| format!("{}: {error}", src_path.display()))?;
                let target = fs::read_link(&src_path)
                    .map_err(|error| format!("{}: {error}", src_path.display()))?;
                if !is_safe_in_tree_symlink(rel, &target) {
                    return Err(format!(
                        "unsafe symlink in yt-dlp tree: {}",
                        src_path.display()
                    ));
                }
                std::os::unix::fs::symlink(target, &dst_path)
                    .map_err(|error| format!("copy symlink {}: {error}", dst_path.display()))?;
            }
            #[cfg(not(unix))]
            {
                let _ = (root_src, dst_path);
                return Err(format!(
                    "symlinks are unsupported in yt-dlp tree: {}",
                    src_path.display()
                ));
            }
        } else if kind.is_dir() {
            copy_dir_inner(root_src, &src_path, &dst_path)?;
        } else if kind.is_file() {
            fs::copy(&src_path, &dst_path)
                .map_err(|error| format!("copy {}: {error}", dst_path.display()))?;
        } else {
            return Err(format!(
                "unsupported entry type in yt-dlp tree: {}",
                src_path.display()
            ));
        }
    }
    Ok(())
}

fn verify_resources(paths: &ResourcePaths, hashes: &Hashes<'_>) -> Result<(), String> {
    for (path, expected) in paths.entries(hashes) {
        if hash_file(path)? != expected {
            return Err(format!("baseline checksum mismatch: {}", path.display()));
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn verify_files(paths: &EnginePaths, hashes: &Hashes<'_>) -> Result<(), String> {
    for (path, expected) in paths.entries(hashes) {
        if hash_file(path)? != expected {
            return Err(format!("baseline checksum mismatch: {}", path.display()));
        }
    }
    Ok(())
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
fn verify_tool_files(paths: &EnginePaths, hashes: &Hashes<'_>) -> Result<(), String> {
    for (path, expected) in [
        (&paths.ffmpeg, hashes.ffmpeg),
        (&paths.quickjs, hashes.quickjs),
    ] {
        if hash_file(path)? != expected {
            return Err(format!("baseline checksum mismatch: {}", path.display()));
        }
    }
    Ok(())
}

fn probe(path: &Path, args: &[&str], expected: &str) -> Result<(), String> {
    let supervisor = process::Supervisor::install().map_err(|error| error.to_string())?;
    let args = args
        .iter()
        .map(std::ffi::OsString::from)
        .collect::<Vec<_>>();
    let output = supervisor
        .run(path, &args, PROBE_TIMEOUT, 4096, &AtomicBool::new(false))
        .map_err(|error| format!("health probe failed for {}: {error}", path.display()))?;
    let value = String::from_utf8_lossy(&output.stdout);
    if !output.status.success() || !value.contains(expected) {
        return Err(format!(
            "health probe failed for {}: {}; {value}",
            path.display(),
            output.status
        ));
    }
    Ok(())
}

fn probe_version(path: &Path, expected: &str) -> Result<(), String> {
    let supervisor = process::Supervisor::install().map_err(|error| error.to_string())?;
    let output = supervisor
        .run(
            path,
            &["--version".into()],
            PROBE_TIMEOUT,
            4096,
            &AtomicBool::new(false),
        )
        .map_err(|error| format!("yt-dlp version probe failed: {error}"))?;
    if !output.status.success() || String::from_utf8_lossy(&output.stdout).trim() != expected {
        return Err(format!("yt-dlp version probe did not report {expected}"));
    }
    Ok(())
}

pub fn engine_paths_in_dir(dir: &Path) -> EnginePaths {
    EnginePaths::in_dir(dir)
}

pub fn health_check(paths: &EnginePaths) -> Result<(), String> {
    let supervisor = process::Supervisor::install().map_err(|error| error.to_string())?;
    let output = supervisor
        .run(
            &paths.yt_dlp,
            &["--version".into()],
            PROBE_TIMEOUT,
            4096,
            &AtomicBool::new(false),
        )
        .map_err(|error| format!("yt-dlp version probe failed: {error}"))?;
    if !output.status.success() || String::from_utf8_lossy(&output.stdout).trim().is_empty() {
        return Err("yt-dlp version probe returned empty output".into());
    }
    probe(&paths.ffmpeg, &["-version"], "ffmpeg version")?;
    probe(
        &paths.quickjs,
        &["-e", "print('quickjs-ready')"],
        "quickjs-ready",
    )?;
    #[cfg(target_os = "macos")]
    probe(&paths.ffprobe, &["-version"], "ffprobe version")?;
    Ok(())
}

pub(crate) fn pinned_health_check(paths: &EnginePaths, version: &str) -> Result<(), String> {
    probe_version(&paths.yt_dlp, version)?;
    probe(&paths.ffmpeg, &["-version"], "ffmpeg version 8.1.3")?;
    probe(
        &paths.quickjs,
        &["-e", "print('quickjs-ready')"],
        "quickjs-ready",
    )?;
    #[cfg(target_os = "macos")]
    probe(&paths.ffprobe, &["-version"], "ffprobe version 8.1.3")?;
    Ok(())
}

pub(crate) fn read_manifest(data: &Path) -> Result<EngineManifest, String> {
    let path = data.join("engine/engine.json");
    let bytes = fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    serde_json::from_slice(&bytes).map_err(|error| error.to_string())
}

pub(crate) fn write_manifest(data: &Path, manifest: &EngineManifest) -> Result<(), String> {
    let path = data.join("engine/engine.json");
    let temp = data.join("engine/engine.json.tmp");
    let mut file = File::create(&temp).map_err(|error| error.to_string())?;
    serde_json::to_writer_pretty(&mut file, manifest).map_err(|error| error.to_string())?;
    file.write_all(b"\n").map_err(|error| error.to_string())?;
    file.sync_all().map_err(|error| error.to_string())?;
    drop(file);
    fs::rename(&temp, &path).map_err(|error| error.to_string())
}

fn version_parts(value: &str) -> Option<Vec<u32>> {
    let parts = value
        .split('.')
        .map(str::parse::<u32>)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    (parts.len() == 3).then_some(parts)
}

pub fn newer(left: &str, right: &str) -> bool {
    match (version_parts(left), version_parts(right)) {
        (Some(left), Some(right)) => left > right,
        _ => false,
    }
}

fn active_is_healthy(
    paths: &EnginePaths,
    manifest: &EngineManifest,
    hashes: &Hashes<'_>,
    check: &impl Fn(&EnginePaths, &str) -> Result<(), String>,
) -> bool {
    yt_is_verified(paths, manifest, hashes)
        && hash_file(&paths.ffmpeg).is_ok_and(|hash| hash == hashes.ffmpeg)
        && hash_file(&paths.quickjs).is_ok_and(|hash| hash == hashes.quickjs)
        && {
            #[cfg(target_os = "macos")]
            {
                hash_file(&paths.ffprobe).is_ok_and(|hash| hash == hashes.ffprobe)
            }
            #[cfg(any(target_os = "windows", target_os = "linux"))]
            {
                true
            }
        }
        && check(paths, &manifest.yt_dlp.version).is_ok()
}

fn yt_is_verified(paths: &EnginePaths, manifest: &EngineManifest, _hashes: &Hashes<'_>) -> bool {
    if !matches!(manifest.yt_dlp.source.as_str(), "bundled" | "updated")
        || !matches!(manifest.yt_dlp.state.as_str(), "good" | "probation")
    {
        return false;
    }
    if manifest.yt_dlp.source == "bundled" && manifest.yt_dlp.version != YT_DLP_VERSION {
        return false;
    }
    if manifest.yt_dlp.source == "updated" && !is_sha256_hex(manifest.yt_dlp.sha256.as_deref()) {
        return false;
    }
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    {
        if !paths.yt_dlp.is_file() {
            return false;
        }
        let Some(expected_tree) = manifest
            .yt_dlp
            .tree_sha256
            .as_deref()
            .filter(|hash| is_sha256_hex(Some(hash)))
        else {
            return false;
        };
        paths
            .yt_dlp_dir()
            .is_some_and(|dir| hash_tree(&dir).is_ok_and(|actual| actual == expected_tree))
    }
    #[cfg(target_os = "macos")]
    {
        let expected = if manifest.yt_dlp.source == "bundled" {
            _hashes.yt_dlp
        } else {
            manifest.yt_dlp.sha256.as_deref().unwrap_or_default()
        };
        hash_file(&paths.yt_dlp).is_ok_and(|hash| hash == expected)
    }
}

fn make_manifest(app_version: &str) -> Result<EngineManifest, String> {
    let installed_at = OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .map_err(|error| error.to_string())?;
    Ok(EngineManifest {
        yt_dlp: YtDlpManifest {
            version: YT_DLP_VERSION.to_owned(),
            source: "bundled".to_owned(),
            state: "good".to_owned(),
            installed_at,
            sha256: None,
            tree_sha256: None,
        },
        baseline_app_version: app_version.to_owned(),
        failed_versions: Vec::new(),
        manual_retry_versions: Vec::new(),
        last_update_check: None,
        pending_version: None,
        reverted_version: None,
        pending_sha256: None,
    })
}

const YT_DLP_CACHE_MAX_BYTES: u64 = 32 * 1024 * 1024;
const YT_DLP_CACHE_MAX_FILES: usize = 256;

/// Ensure the app-private yt-dlp cache directory exists before running yt-dlp.
pub(crate) fn ensure_yt_dlp_cache_dir(paths: &EnginePaths) {
    let dir = paths.yt_dlp_cache_dir();
    if let Err(error) = fs::create_dir_all(&dir) {
        crate::diagnostics::log_warn(
            "engine",
            format!("could not create yt-dlp cache directory: {error}"),
        );
    }
}

/// Keep the app-private yt-dlp cache strictly bounded inside app data.
fn prune_yt_dlp_cache(cache_dir: &Path) {
    if !cache_dir.is_dir() {
        return;
    }
    let mut stack = vec![cache_dir.to_path_buf()];
    let mut total_bytes = 0u64;
    let mut total_files = 0usize;
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(meta) = fs::symlink_metadata(entry.path()) else {
                continue;
            };
            if meta.file_type().is_symlink() {
                continue;
            }
            if meta.is_dir() {
                stack.push(entry.path());
            } else if meta.is_file() {
                total_files += 1;
                total_bytes = total_bytes.saturating_add(meta.len());
                if total_bytes > YT_DLP_CACHE_MAX_BYTES || total_files > YT_DLP_CACHE_MAX_FILES {
                    let _ = fs::remove_dir_all(cache_dir);
                    let _ = fs::create_dir_all(cache_dir);
                    return;
                }
            }
        }
    }
}

fn clean_orphaned_stages(data: &Path) {
    let root = fs::canonicalize(data).ok();
    if let Ok(entries) = fs::read_dir(data) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if (name.starts_with(".engine-stage-") || name.starts_with(".engine-backup-"))
                && entry
                    .file_type()
                    .is_ok_and(|kind| kind.is_dir() && !kind.is_symlink())
                && root.as_ref().is_some_and(|root| {
                    fs::canonicalize(entry.path()).is_ok_and(|target| target.starts_with(root))
                })
            {
                let _ = fs::remove_dir_all(entry.path());
            }
        }
    }
}

fn prepare_with(
    resources: &Path,
    data: &Path,
    app_version: &str,
    hashes: &Hashes<'_>,
    check: impl Fn(&EnginePaths, &str) -> Result<(), String>,
    promote: impl Fn(&Path, &Path) -> std::io::Result<()>,
) -> Result<EnginePaths, String> {
    fs::create_dir_all(data).map_err(|error| error.to_string())?;
    let active = data.join("engine");
    // A crash between the two directory renames leaves only the previous set.
    if !active.exists() {
        let mut backups = fs::read_dir(data)
            .map_err(|error| error.to_string())?
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| {
                path.file_name()
                    .is_some_and(|name| name.to_string_lossy().starts_with(".engine-backup-"))
            })
            .collect::<Vec<_>>();
        backups.sort_by_key(|path| fs::metadata(path).and_then(|meta| meta.modified()).ok());
        if let Some(previous) = backups.pop() {
            fs::rename(previous, &active).map_err(|error| error.to_string())?;
        }
    }
    let active_paths = EnginePaths::in_dir(&active);
    let previous = read_manifest(data).ok();
    let healthy = previous
        .as_ref()
        .is_some_and(|manifest| active_is_healthy(&active_paths, manifest, hashes, &check));
    if healthy
        && previous
            .as_ref()
            .is_some_and(|manifest| manifest.baseline_app_version == app_version)
    {
        clean_orphaned_stages(data);
        prune_yt_dlp_cache(&active_paths.yt_dlp_cache_dir());
        return Ok(active_paths);
    }

    // Only the pinned installation resources may become an active engine.
    let source_resources = ResourcePaths::in_dir(resources);
    verify_resources(&source_resources, hashes)?;
    let id = uuid::Uuid::new_v4();
    let stage = data.join(format!(".engine-stage-{id}"));
    let backup = data.join(format!(".engine-backup-{id}"));
    fs::create_dir(&stage).map_err(|error| error.to_string())?;
    let result = (|| {
        let staged_paths = EnginePaths::in_dir(&stage);
        fs::copy(&source_resources.ffmpeg, &staged_paths.ffmpeg)
            .map_err(|error| error.to_string())?;
        fs::copy(&source_resources.quickjs, &staged_paths.quickjs)
            .map_err(|error| error.to_string())?;
        #[cfg(target_os = "macos")]
        fs::copy(&source_resources.ffprobe, &staged_paths.ffprobe)
            .map_err(|error| error.to_string())?;

        let mut manifest = previous.clone().unwrap_or(make_manifest(app_version)?);
        let retain_updated = previous
            .as_ref()
            .is_some_and(|old| yt_is_verified(&active_paths, old, hashes))
            && manifest.yt_dlp.source == "updated"
            && !newer(YT_DLP_VERSION, &manifest.yt_dlp.version);
        if retain_updated {
            #[cfg(any(target_os = "windows", target_os = "linux"))]
            {
                let active_dir = active_paths
                    .yt_dlp_dir()
                    .ok_or("active yt-dlp directory missing")?;
                let stage_dir = staged_paths
                    .yt_dlp_dir()
                    .ok_or("staged yt-dlp directory missing")?;
                copy_dir_recursive(&active_dir, &stage_dir)?;
            }
            #[cfg(target_os = "macos")]
            {
                fs::copy(&active_paths.yt_dlp, &staged_paths.yt_dlp)
                    .map_err(|error| error.to_string())?;
            }
        } else {
            if manifest.yt_dlp.source == "updated" && !healthy {
                manifest
                    .failed_versions
                    .push(manifest.yt_dlp.version.clone());
                manifest.reverted_version = Some(manifest.yt_dlp.version.clone());
            }
            manifest.yt_dlp = make_manifest(app_version)?.yt_dlp;
            #[cfg(any(target_os = "windows", target_os = "linux"))]
            {
                let stage_dir = staged_paths
                    .yt_dlp_dir()
                    .ok_or("staged yt-dlp directory missing")?;
                extract_yt_dlp_archive(&source_resources.yt_dlp_archive, &stage_dir)?;
                manifest.yt_dlp.tree_sha256 = Some(hash_tree(&stage_dir)?);
            }
            #[cfg(target_os = "macos")]
            {
                fs::copy(&source_resources.yt_dlp, &staged_paths.yt_dlp)
                    .map_err(|error| error.to_string())?;
            }
        }
        manifest.baseline_app_version = app_version.to_owned();
        if manifest.pending_version.is_some() {
            let pending = active.join("staging").join(CANDIDATE_FILENAME);
            if pending.is_file()
                && manifest
                    .pending_sha256
                    .as_deref()
                    .is_some_and(|hash| hash_file(&pending).is_ok_and(|actual| actual == hash))
            {
                fs::create_dir(stage.join("staging")).map_err(|error| error.to_string())?;
                fs::copy(pending, stage.join("staging").join(CANDIDATE_FILENAME))
                    .map_err(|error| error.to_string())?;
            } else {
                manifest.pending_version = None;
                manifest.pending_sha256 = None;
            }
        }
        #[cfg(any(target_os = "windows", target_os = "linux"))]
        {
            verify_tool_files(&staged_paths, hashes)?;
            if !yt_is_verified(&staged_paths, &manifest, hashes) {
                return Err("staged yt-dlp tree verification failed".into());
            }
        }
        #[cfg(target_os = "macos")]
        {
            if !retain_updated {
                verify_files(&staged_paths, hashes)?;
            } else {
                let expected = manifest
                    .yt_dlp
                    .sha256
                    .as_deref()
                    .ok_or("updated hash missing")?;
                if hash_file(&staged_paths.yt_dlp)? != expected {
                    return Err("updated copy changed during staging".into());
                }
                for (path, hash) in [
                    (&staged_paths.ffmpeg, hashes.ffmpeg),
                    (&staged_paths.quickjs, hashes.quickjs),
                    (&staged_paths.ffprobe, hashes.ffprobe),
                ] {
                    if hash_file(path)? != hash {
                        return Err("baseline tool checksum mismatch".into());
                    }
                }
            }
        }
        for path in [
            &staged_paths.yt_dlp,
            &staged_paths.ffmpeg,
            &staged_paths.quickjs,
        ] {
            set_executable(path)?;
        }
        #[cfg(target_os = "macos")]
        set_executable(&staged_paths.ffprobe)?;
        check(&staged_paths, &manifest.yt_dlp.version)?;
        let mut file =
            File::create(stage.join("engine.json")).map_err(|error| error.to_string())?;
        serde_json::to_writer_pretty(&mut file, &manifest).map_err(|error| error.to_string())?;
        file.write_all(b"\n").map_err(|error| error.to_string())?;
        file.sync_all().map_err(|error| error.to_string())?;
        // Windows cannot rename the staged directory while this handle is open.
        drop(file);

        if active.exists() {
            updater::rename_after_probe(&active, &backup).map_err(|error| error.to_string())?;
        }
        if let Err(error) = promote(&stage, &active) {
            if backup.exists() {
                updater::rename_after_probe(&backup, &active).map_err(|rollback| {
                    format!("activation failed: {error}; rollback failed: {rollback}")
                })?;
            }
            return Err(format!("activation failed: {error}"));
        }
        Ok(active_paths)
    })();
    if stage.exists() {
        let _ = fs::remove_dir_all(&stage);
    }
    if backup.exists() && active.exists() {
        let _ = fs::remove_dir_all(&backup);
    }
    result
}

pub fn bootstrap(resources: &Path, data: &Path, app_version: &str) -> EngineStatus {
    bootstrap_with_hashes(resources, data, app_version, &BASELINE_HASHES)
}

pub fn bootstrap_with_hashes(
    resources: &Path,
    data: &Path,
    app_version: &str,
    hashes: &BaselineHashes<'_>,
) -> EngineStatus {
    match prepare_with(
        resources,
        data,
        app_version,
        hashes,
        pinned_health_check,
        updater::rename_after_probe,
    ) {
        Ok(paths) => EngineStatus::Ready(paths),
        Err(reason) => EngineStatus::Unavailable(reason),
    }
}

#[cfg(all(test, any(target_os = "windows", target_os = "linux")))]
pub(crate) fn build_test_yt_dlp_zip(exe_bytes: &[u8], internal_bytes: &[u8]) -> Vec<u8> {
    use zip::{write::SimpleFileOptions, CompressionMethod, ZipWriter};
    let cursor = std::io::Cursor::new(Vec::new());
    let mut writer = ZipWriter::new(cursor);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    writer.add_directory("_internal", options).unwrap();
    writer.start_file("_internal/runtime.dat", options).unwrap();
    writer.write_all(internal_bytes).unwrap();
    writer.start_file(YT_DLP_FILENAME, options).unwrap();
    writer.write_all(exe_bytes).unwrap();
    writer.finish().unwrap().into_inner()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture {
        root: PathBuf,
        resources: PathBuf,
        data: PathBuf,
        hashes: Vec<String>,
    }

    impl Fixture {
        fn new() -> Self {
            let root =
                std::env::temp_dir().join(format!("zownload-engine-test-{}", uuid::Uuid::new_v4()));
            let resources = root.join("resources");
            let data = root.join("data");
            fs::create_dir_all(&resources).unwrap();
            let files = ResourcePaths::in_dir(&resources);
            #[cfg(any(target_os = "windows", target_os = "linux"))]
            let yt_path = {
                fs::write(
                    &files.yt_dlp_archive,
                    build_test_yt_dlp_zip(b"yt-dlp stub", b"runtime stub"),
                )
                .unwrap();
                &files.yt_dlp_archive
            };
            #[cfg(target_os = "macos")]
            let yt_path = {
                fs::write(&files.yt_dlp, b"yt-dlp stub").unwrap();
                &files.yt_dlp
            };
            fs::write(&files.ffmpeg, b"ffmpeg stub").unwrap();
            fs::write(&files.quickjs, b"quickjs stub").unwrap();
            #[cfg(target_os = "macos")]
            fs::write(&files.ffprobe, b"ffprobe stub").unwrap();
            let hashes = vec![
                hash_file(yt_path).unwrap(),
                hash_file(&files.ffmpeg).unwrap(),
                hash_file(&files.quickjs).unwrap(),
            ];
            #[cfg(target_os = "macos")]
            let hashes = {
                let mut hashes = hashes;
                hashes.push(hash_file(&files.ffprobe).unwrap());
                hashes
            };
            Self {
                root,
                resources,
                data,
                hashes,
            }
        }

        fn hashes(&self) -> Hashes<'_> {
            Hashes {
                yt_dlp: &self.hashes[0],
                ffmpeg: &self.hashes[1],
                quickjs: &self.hashes[2],
                #[cfg(target_os = "macos")]
                ffprobe: &self.hashes[3],
            }
        }

        fn prepare(&self, version: &str) -> Result<EnginePaths, String> {
            prepare_with(
                &self.resources,
                &self.data,
                version,
                &self.hashes(),
                |paths, _| {
                    assert!(paths.yt_dlp.starts_with(&self.data));
                    assert!(paths.ffmpeg.starts_with(&self.data));
                    assert!(paths.quickjs.starts_with(&self.data));
                    Ok(())
                },
                |from, to| fs::rename(from, to),
            )
        }
    }

    fn verify_active(paths: &EnginePaths, data: &Path, hashes: &Hashes<'_>) -> Result<(), String> {
        #[cfg(any(target_os = "windows", target_os = "linux"))]
        {
            verify_tool_files(paths, hashes)?;
            let manifest = read_manifest(data)?;
            if !yt_is_verified(paths, &manifest, hashes) {
                return Err("yt-dlp onedir tree verification failed".into());
            }
            Ok(())
        }
        #[cfg(target_os = "macos")]
        {
            let _ = data;
            verify_files(paths, hashes)
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_engine_uses_unix_names_and_universal_ytdlp_asset() {
        let paths = EnginePaths::in_dir(Path::new("Contents/Resources/binaries"));
        assert_eq!(YT_DLP_ASSET, "yt-dlp_macos");
        assert_eq!(
            paths.yt_dlp,
            PathBuf::from("Contents/Resources/binaries/yt-dlp")
        );
        assert_eq!(
            paths.ffmpeg,
            PathBuf::from("Contents/Resources/binaries/ffmpeg")
        );
        assert_eq!(
            paths.ffprobe,
            PathBuf::from("Contents/Resources/binaries/ffprobe")
        );
        assert_eq!(
            paths.quickjs,
            PathBuf::from("Contents/Resources/binaries/qjs")
        );
    }

    #[test]
    fn first_launch_writes_verified_copies_and_manifest_under_app_data() {
        let fixture = Fixture::new();
        let paths = fixture.prepare("0.0.1").unwrap();
        verify_active(&paths, &fixture.data, &fixture.hashes()).unwrap();
        let manifest = fs::read_to_string(fixture.data.join("engine/engine.json")).unwrap();
        let value: serde_json::Value = serde_json::from_str(&manifest).unwrap();
        assert_eq!(value["ytDlp"]["version"], YT_DLP_VERSION);
        assert_eq!(value["ytDlp"]["source"], "bundled");
        assert_eq!(value["ytDlp"]["state"], "good");
        assert!(value["ytDlp"]["installedAt"]
            .as_str()
            .unwrap()
            .ends_with('Z'));
        #[cfg(any(target_os = "windows", target_os = "linux"))]
        {
            assert!(value["ytDlp"]["treeSha256"].as_str().is_some());
            assert_eq!(
                fs::read(
                    fixture
                        .data
                        .join("engine")
                        .join(YT_DLP_DIRNAME)
                        .join("_internal/runtime.dat")
                )
                .unwrap(),
                b"runtime stub"
            );
            assert_eq!(
                paths.app_data_dir().as_deref(),
                Some(fixture.data.as_path())
            );
        }
        assert_eq!(value["baselineAppVersion"], "0.0.1");
        assert_eq!(value["failedVersions"], serde_json::json!([]));
        assert!(value["lastUpdateCheck"].is_null());
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        {
            use std::os::unix::fs::PermissionsExt;
            for path in [&paths.yt_dlp, &paths.ffmpeg, &paths.quickjs] {
                assert_ne!(fs::metadata(path).unwrap().permissions().mode() & 0o111, 0);
            }
            #[cfg(target_os = "macos")]
            assert_ne!(
                fs::metadata(&paths.ffprobe).unwrap().permissions().mode() & 0o111,
                0
            );
            for (path, expected) in
                ResourcePaths::in_dir(&fixture.resources).entries(&fixture.hashes())
            {
                assert_eq!(hash_file(path).unwrap(), expected);
            }
        }
    }

    #[test]
    fn healthy_reopen_uses_app_data_without_install_resources() {
        let fixture = Fixture::new();
        fixture.prepare("0.0.1").unwrap();
        let before = fs::read(fixture.data.join("engine/engine.json")).unwrap();
        fs::remove_dir_all(&fixture.resources).unwrap();
        fixture.prepare("0.0.1").unwrap();
        assert_eq!(
            fs::read(fixture.data.join("engine/engine.json")).unwrap(),
            before
        );
    }

    #[test]
    fn corrupt_active_copy_is_replaced_from_verified_resources() {
        let fixture = Fixture::new();
        let paths = fixture.prepare("0.0.1").unwrap();
        fs::write(&paths.yt_dlp, b"corrupt").unwrap();
        let paths = fixture.prepare("0.0.1").unwrap();
        verify_active(&paths, &fixture.data, &fixture.hashes()).unwrap();
    }

    #[cfg(any(target_os = "windows", target_os = "linux"))]
    #[test]
    fn tampered_internal_file_is_rejected_and_reextracted() {
        let fixture = Fixture::new();
        let paths = fixture.prepare("0.0.1").unwrap();
        let internal = paths.yt_dlp_dir().unwrap().join("_internal/runtime.dat");
        fs::write(&internal, b"tampered runtime").unwrap();
        let manifest = read_manifest(&fixture.data).unwrap();
        assert!(!yt_is_verified(&paths, &manifest, &fixture.hashes()));
        let paths = fixture.prepare("0.0.1").unwrap();
        assert_eq!(fs::read(&internal).unwrap(), b"runtime stub");
        verify_active(&paths, &fixture.data, &fixture.hashes()).unwrap();
    }

    #[cfg(any(target_os = "windows", target_os = "linux"))]
    #[test]
    fn extract_yt_dlp_archive_rejects_zip_slip() {
        use zip::{write::SimpleFileOptions, ZipWriter};
        let root = std::env::temp_dir().join(format!("zownload-zipslip-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let archive = root.join("bad.zip");
        let dest = root.join("dest/yt-dlp");
        {
            let file = File::create(&archive).unwrap();
            let mut writer = ZipWriter::new(file);
            writer
                .start_file("../escape.txt", SimpleFileOptions::default())
                .unwrap();
            writer.write_all(b"evil").unwrap();
            writer.finish().unwrap();
        }
        let err = extract_yt_dlp_archive(&archive, &dest).unwrap_err();
        assert!(err.contains("unsafe archive entry"));
        assert!(!root.join("dest/escape.txt").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_or_corrupt_resources_are_rejected_before_activation() {
        let fixture = Fixture::new();
        let resources = ResourcePaths::in_dir(&fixture.resources);
        #[cfg(any(target_os = "windows", target_os = "linux"))]
        let yt = &resources.yt_dlp_archive;
        #[cfg(target_os = "macos")]
        let yt = &resources.yt_dlp;
        fs::remove_file(yt).unwrap();
        assert!(fixture.prepare("0.0.1").is_err());
        assert!(!fixture.data.join("engine").exists());
        fs::write(yt, b"wrong").unwrap();
        assert!(fixture
            .prepare("0.0.1")
            .unwrap_err()
            .contains("checksum mismatch"));
        assert!(!fixture.data.join("engine").exists());
    }

    #[test]
    fn failed_probe_preserves_prior_healthy_set() {
        let fixture = Fixture::new();
        fixture.prepare("0.0.1").unwrap();
        let before = fs::read(fixture.data.join("engine/engine.json")).unwrap();
        let result = prepare_with(
            &fixture.resources,
            &fixture.data,
            "0.0.2",
            &fixture.hashes(),
            |_, _| Err("probe rejected candidate".into()),
            |from, to| fs::rename(from, to),
        );
        assert!(result.unwrap_err().contains("probe rejected"));
        assert_eq!(
            fs::read(fixture.data.join("engine/engine.json")).unwrap(),
            before
        );
        verify_active(
            &EnginePaths::in_dir(&fixture.data.join("engine")),
            &fixture.data,
            &fixture.hashes(),
        )
        .unwrap();
        assert_eq!(fs::read_dir(&fixture.data).unwrap().count(), 1);
    }

    #[test]
    fn failed_activation_rolls_back_prior_set() {
        let fixture = Fixture::new();
        fixture.prepare("0.0.1").unwrap();
        let before = fs::read(fixture.data.join("engine/engine.json")).unwrap();
        let result = prepare_with(
            &fixture.resources,
            &fixture.data,
            "0.0.2",
            &fixture.hashes(),
            |_, _| Ok(()),
            |_, _| Err(std::io::Error::other("simulated rename failure")),
        );
        assert!(result.unwrap_err().contains("activation failed"));
        assert_eq!(
            fs::read(fixture.data.join("engine/engine.json")).unwrap(),
            before
        );
        assert_eq!(fs::read_dir(&fixture.data).unwrap().count(), 1);
    }

    #[test]
    fn healthy_updated_copy_and_manifest_survive_restart_and_app_refresh() {
        let fixture = Fixture::new();
        let paths = fixture.prepare("0.0.1").unwrap();
        fs::write(&paths.yt_dlp, b"updated yt-dlp stub").unwrap();
        let mut manifest = read_manifest(&fixture.data).unwrap();
        manifest.yt_dlp.version = "2026.10.21".into();
        manifest.yt_dlp.source = "updated".into();
        manifest.yt_dlp.state = "probation".into();
        manifest.yt_dlp.sha256 = Some(hash_file(&paths.yt_dlp).unwrap());
        #[cfg(any(target_os = "windows", target_os = "linux"))]
        {
            manifest.yt_dlp.tree_sha256 = Some(hash_tree(&paths.yt_dlp_dir().unwrap()).unwrap());
        }
        manifest.failed_versions = vec!["2026.09.10".into()];
        manifest.last_update_check = Some("2026-10-28T10:00:00Z".into());
        write_manifest(&fixture.data, &manifest).unwrap();
        fixture.prepare("0.0.1").unwrap();
        assert_eq!(fs::read(&paths.yt_dlp).unwrap(), b"updated yt-dlp stub");
        fixture.prepare("0.0.2").unwrap();
        let restored = read_manifest(&fixture.data).unwrap();
        assert_eq!(restored.yt_dlp.version, "2026.10.21");
        assert_eq!(restored.yt_dlp.state, "probation");
        assert_eq!(restored.failed_versions, manifest.failed_versions);
        assert_eq!(restored.last_update_check, manifest.last_update_check);
        assert_eq!(restored.baseline_app_version, "0.0.2");
        assert_eq!(fs::read(&paths.yt_dlp).unwrap(), b"updated yt-dlp stub");
    }

    #[test]
    fn app_refresh_replaces_changed_tools_without_downgrading_updated_ytdlp() {
        let mut fixture = Fixture::new();
        let paths = fixture.prepare("0.0.1").unwrap();
        fs::write(&paths.yt_dlp, b"updated yt-dlp stub").unwrap();
        let mut manifest = read_manifest(&fixture.data).unwrap();
        manifest.yt_dlp.version = "2026.10.21".into();
        manifest.yt_dlp.source = "updated".into();
        manifest.yt_dlp.sha256 = Some(hash_file(&paths.yt_dlp).unwrap());
        #[cfg(any(target_os = "windows", target_os = "linux"))]
        {
            manifest.yt_dlp.tree_sha256 = Some(hash_tree(&paths.yt_dlp_dir().unwrap()).unwrap());
        }
        write_manifest(&fixture.data, &manifest).unwrap();
        let resources = ResourcePaths::in_dir(&fixture.resources);
        fs::write(&resources.ffmpeg, b"new ffmpeg").unwrap();
        fs::write(&resources.quickjs, b"new quickjs").unwrap();
        fixture.hashes[1] = hash_file(&resources.ffmpeg).unwrap();
        fixture.hashes[2] = hash_file(&resources.quickjs).unwrap();
        #[cfg(target_os = "macos")]
        {
            fs::write(&resources.ffprobe, b"new ffprobe").unwrap();
            fixture.hashes[3] = hash_file(&resources.ffprobe).unwrap();
        }
        fixture.prepare("0.0.2").unwrap();
        assert_eq!(fs::read(&paths.yt_dlp).unwrap(), b"updated yt-dlp stub");
        assert_eq!(fs::read(&paths.ffmpeg).unwrap(), b"new ffmpeg");
        assert_eq!(fs::read(&paths.quickjs).unwrap(), b"new quickjs");
        #[cfg(target_os = "macos")]
        assert_eq!(fs::read(&paths.ffprobe).unwrap(), b"new ffprobe");
    }

    #[test]
    fn bundled_date_version_wins_only_when_newer_than_active_update() {
        for (active_version, expected_source) in [
            ("2026.07.04", "bundled"),
            (YT_DLP_VERSION, "updated"),
            ("2026.10.21", "updated"),
        ] {
            let fixture = Fixture::new();
            let paths = fixture.prepare("0.0.1").unwrap();
            fs::write(&paths.yt_dlp, b"updated yt-dlp stub").unwrap();
            let mut manifest = read_manifest(&fixture.data).unwrap();
            manifest.yt_dlp.version = active_version.into();
            manifest.yt_dlp.source = "updated".into();
            manifest.yt_dlp.sha256 = Some(hash_file(&paths.yt_dlp).unwrap());
            #[cfg(any(target_os = "windows", target_os = "linux"))]
            {
                manifest.yt_dlp.tree_sha256 =
                    Some(hash_tree(&paths.yt_dlp_dir().unwrap()).unwrap());
            }
            write_manifest(&fixture.data, &manifest).unwrap();
            fixture.prepare("0.0.2").unwrap();
            assert_eq!(
                read_manifest(&fixture.data).unwrap().yt_dlp.source,
                expected_source,
                "active version {active_version}"
            );
        }
    }

    #[test]
    fn verified_pending_candidate_survives_app_version_refresh() {
        let fixture = Fixture::new();
        fixture.prepare("0.0.1").unwrap();
        let staging = fixture.data.join("engine/staging");
        fs::create_dir_all(&staging).unwrap();
        let candidate = staging.join(CANDIDATE_FILENAME);
        fs::write(&candidate, b"pending update").unwrap();
        let mut manifest = read_manifest(&fixture.data).unwrap();
        manifest.pending_version = Some("2026.10.21".into());
        manifest.pending_sha256 = Some(hash_file(&candidate).unwrap());
        write_manifest(&fixture.data, &manifest).unwrap();
        fixture.prepare("0.0.2").unwrap();
        assert_eq!(fs::read(&candidate).unwrap(), b"pending update");
        assert_eq!(
            read_manifest(&fixture.data)
                .unwrap()
                .pending_version
                .as_deref(),
            Some("2026.10.21")
        );
    }

    #[test]
    fn legacy_manifest_and_interrupted_directory_swap_recover() {
        let fixture = Fixture::new();
        fixture.prepare("0.0.1").unwrap();
        let manifest_path = fixture.data.join("engine/engine.json");
        let mut value: serde_json::Value =
            serde_json::from_slice(&fs::read(&manifest_path).unwrap()).unwrap();
        value.as_object_mut().unwrap().remove("pendingVersion");
        value.as_object_mut().unwrap().remove("revertedVersion");
        value.as_object_mut().unwrap().remove("pendingSha256");
        fs::write(&manifest_path, serde_json::to_vec(&value).unwrap()).unwrap();
        let backup = fixture.data.join(".engine-backup-interrupted");
        fs::rename(fixture.data.join("engine"), &backup).unwrap();
        let orphan = fixture.data.join(".engine-stage-orphan");
        fs::create_dir(&orphan).unwrap();
        fixture.prepare("0.0.1").unwrap();
        assert!(fixture.data.join("engine/engine.json").exists());
        assert!(!backup.exists());
        assert!(!orphan.exists());
    }

    #[test]
    fn corrupt_updated_copy_reverts_without_losing_failed_versions_or_clock() {
        let fixture = Fixture::new();
        let paths = fixture.prepare("0.0.1").unwrap();
        let mut manifest = read_manifest(&fixture.data).unwrap();
        manifest.yt_dlp.version = "2026.10.21".into();
        manifest.yt_dlp.source = "updated".into();
        manifest.yt_dlp.sha256 = Some("a".repeat(64));
        #[cfg(any(target_os = "windows", target_os = "linux"))]
        {
            manifest.yt_dlp.tree_sha256 = Some("b".repeat(64));
        }
        manifest.failed_versions.push("2026.09.10".into());
        manifest.last_update_check = Some("2026-10-28T10:00:00Z".into());
        write_manifest(&fixture.data, &manifest).unwrap();
        fs::write(&paths.yt_dlp, b"bad updated copy").unwrap();
        fixture.prepare("0.0.1").unwrap();
        let restored = read_manifest(&fixture.data).unwrap();
        assert_eq!(restored.yt_dlp.source, "bundled");
        assert!(restored.failed_versions.contains(&"2026.10.21".into()));
        assert!(restored.failed_versions.contains(&"2026.09.10".into()));
        assert_eq!(restored.last_update_check, manifest.last_update_check);
        verify_active(&paths, &fixture.data, &fixture.hashes()).unwrap();
    }

    #[test]
    fn date_versions_are_compared_numerically() {
        assert!(newer("2026.10.01", "2026.09.30"));
        assert!(!newer("2026.08.19", "2026.08.19"));
        assert!(!newer("2026.07.04", "2026.08.19"));
        assert!(!newer("malformed", "2026.08.19"));
    }

    #[test]
    fn real_pinned_resources_pass_health_checks_only_after_app_data_copy() {
        if std::env::var_os("ZOWNLOAD_TEST_REAL_ENGINE").is_none() {
            return;
        }
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../src-tauri");
        #[cfg(target_os = "windows")]
        let resources = root.join("resources/windows-engine");
        #[cfg(target_os = "linux")]
        let resources = root.join("resources/linux-engine");
        #[cfg(target_os = "macos")]
        let resources = root.join("resources/macos-engine");
        let data =
            std::env::temp_dir().join(format!("zownload-real-engine-{}", uuid::Uuid::new_v4()));
        let result = bootstrap(&resources, &data, "0.0.1");
        match result {
            EngineStatus::Ready(paths) => {
                assert!(paths.yt_dlp.starts_with(&data));
                assert!(paths.ffmpeg.starts_with(&data));
                assert!(paths.quickjs.starts_with(&data));
                #[cfg(target_os = "macos")]
                assert!(paths.ffprobe.starts_with(&data));
                verify_active(&paths, &data, &BASELINE_HASHES).unwrap();
            }
            EngineStatus::Unavailable(reason) => {
                panic!("real baseline health check failed: {reason}")
            }
        }
        fs::remove_dir_all(data).unwrap();
    }
}
