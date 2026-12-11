// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

use crate::engine_manager::EngineInstaller;
use std::{
    env,
    path::{Path, PathBuf},
    process::Command,
};
use zownload_core::engine::{self, EnginePaths};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EngineSource {
    Explicit(PathBuf),
    CliManaged(PathBuf),
    DesktopReadOnly(PathBuf),
}

#[derive(Clone, Debug)]
pub struct ResolvedEngine {
    pub paths: EnginePaths,
    pub source: EngineSource,
}

pub fn cli_data_dir() -> Result<PathBuf, String> {
    #[cfg(target_os = "windows")]
    let base = env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .ok_or_else(|| "LOCALAPPDATA is not set; cannot locate CLI data directory".to_owned())?;
    #[cfg(target_os = "macos")]
    let base = env::var_os("HOME")
        .map(|home| PathBuf::from(home).join("Library/Application Support"))
        .ok_or_else(|| "HOME is not set; cannot locate CLI data directory".to_owned())?;
    #[cfg(all(unix, not(target_os = "macos")))]
    let base = env::var_os("XDG_DATA_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
        .ok_or_else(|| "neither XDG_DATA_HOME nor HOME is set".to_owned())?;

    Ok(base.join("zownload-cli"))
}

pub fn desktop_engine_dir() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    let base = env::var_os("LOCALAPPDATA").map(PathBuf::from)?;
    #[cfg(target_os = "macos")]
    let base = env::var_os("HOME").map(|home| PathBuf::from(home).join("Library/Application Support"))?;
    #[cfg(all(unix, not(target_os = "macos")))]
    let base = env::var_os("XDG_DATA_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))?;

    Some(base.join("com.zownload.app").join("engine"))
}

fn paths_for_dir(dir: &Path, cache_dir: &Path) -> EnginePaths {
    engine::engine_paths_in_dir(dir).with_cache_dir(cache_dir.to_path_buf())
}

fn binaries_exist(paths: &EnginePaths) -> bool {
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

fn effective_explicit_dir(explicit: Option<&Path>) -> Option<PathBuf> {
    explicit.map(Path::to_path_buf).or_else(|| {
        env::var_os("ZOWNLOAD_ENGINE_DIR")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    })
}

pub fn probe_existing_engine(
    explicit: Option<&Path>,
    data_dir: &Path,
) -> Result<Option<ResolvedEngine>, String> {
    let cache_dir = data_dir.join("yt-dlp-cache");

    if let Some(dir) = effective_explicit_dir(explicit) {
        let paths = paths_for_dir(&dir, &cache_dir);
        if !binaries_exist(&paths) {
            return Err(format!(
                "engine binaries not found in '{}'",
                dir.display()
            ));
        }
        engine::health_check(&paths).map_err(|reason| {
            format!(
                "engine in '{}' failed health check: {reason}",
                dir.display()
            )
        })?;
        return Ok(Some(ResolvedEngine {
            paths,
            source: EngineSource::Explicit(dir),
        }));
    }

    let cli_dir = data_dir.join("engine");
    let cli_paths = paths_for_dir(&cli_dir, &cache_dir);
    if binaries_exist(&cli_paths) && engine::health_check(&cli_paths).is_ok() {
        return Ok(Some(ResolvedEngine {
            paths: cli_paths,
            source: EngineSource::CliManaged(cli_dir),
        }));
    }

    if let Some(desktop_dir) = desktop_engine_dir() {
        let desktop_paths = paths_for_dir(&desktop_dir, &cache_dir);
        if binaries_exist(&desktop_paths) && engine::health_check(&desktop_paths).is_ok() {
            return Ok(Some(ResolvedEngine {
                paths: desktop_paths,
                source: EngineSource::DesktopReadOnly(desktop_dir),
            }));
        }
    }

    Ok(None)
}

pub fn resolve_or_install_engine(
    explicit: Option<&Path>,
    data_dir: &Path,
) -> Result<ResolvedEngine, String> {
    if let Some(resolved) = probe_existing_engine(explicit, data_dir)? {
        return Ok(resolved);
    }
    eprintln!("Engine not found locally. Downloading required components...");
    let installer = EngineInstaller::official()?;
    let paths = installer.install(data_dir, false, true)?;
    Ok(ResolvedEngine {
        paths,
        source: EngineSource::CliManaged(data_dir.join("engine")),
    })
}

pub fn probe_binary_version(path: &Path, flag: &str) -> Option<String> {
    let output = Command::new(path).arg(flag).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_engine_dir_errors_without_falling_back() {
        let root = env::temp_dir().join(format!("zownload-cli-eng-{}", uuid::Uuid::new_v4()));
        let err = probe_existing_engine(Some(&root.join("missing")), &root.join("data"))
            .unwrap_err();
        assert!(err.contains("engine binaries not found"));
        assert!(err.contains("missing"));
    }

    #[test]
    fn explicit_path_keeps_cache_dir_isolated_inside_cli_data() {
        let data_dir = PathBuf::from("/tmp/zownload-cli-data");
        let desktop = PathBuf::from("/tmp/com.zownload.app/engine");
        let paths = paths_for_dir(&desktop, &data_dir.join("yt-dlp-cache"));
        assert_eq!(paths.yt_dlp_cache_dir(), data_dir.join("yt-dlp-cache"));
        assert!(!paths.yt_dlp_cache_dir().starts_with(&desktop));
    }
}
