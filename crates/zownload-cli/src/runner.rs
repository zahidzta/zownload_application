// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

use crate::{
    args::{CliArgs, Command, EngineAction, MediaKind},
    engine_manager::{EngineInstaller, UpdateReport},
    engine_resolve::{self, EngineSource},
    progress::{AnalysisSpinner, DownloadProgress},
    prompt,
};
use std::{
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};
use zownload_core::{
    contract::{AnalyzeResult, AppError, DownloadRequest, Format},
    engine::{
        analysis::{self, AnalyzedPayload},
        process::Supervisor,
        single,
        zip_output::ZipOutput,
        EnginePaths,
    },
    format_display_title,
    persistence::paths::DownloadPaths,
    playlist::PlaylistSnapshot,
};

#[derive(Debug)]
pub enum CliError {
    Cancelled,
    Message(String),
}

impl From<io::Error> for CliError {
    fn from(error: io::Error) -> Self {
        Self::Message(error.to_string())
    }
}

impl From<AppError> for CliError {
    fn from(error: AppError) -> Self {
        Self::Message(format_app_error(&error))
    }
}

fn format_app_error(error: &AppError) -> String {
    match error
        .detail
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(detail) => detail.to_owned(),
        None => format!("error: {:?}", error.code),
    }
}

pub fn resolve_output_dir(output: Option<&Path>, cwd: &Path) -> Result<PathBuf, String> {
    let base = match output {
        Some(path) if path.is_absolute() => path.to_path_buf(),
        Some(path) => cwd.join(path),
        None => cwd.to_path_buf(),
    };
    fs::create_dir_all(&base)
        .map_err(|error| format!("could not create directory '{}': {error}", base.display()))?;
    Ok(base)
}

pub fn sanitize_folder_name(title: &str) -> String {
    let sanitized: String = title
        .chars()
        .map(|ch| match ch {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let trimmed = sanitized.trim().trim_end_matches(['.', ' ']);
    if trimmed.is_empty() {
        "playlist".to_owned()
    } else {
        trimmed.to_owned()
    }
}

pub fn ensure_playlist_folder(parent: &Path, playlist_title: &str) -> io::Result<PathBuf> {
    let base_name = sanitize_folder_name(playlist_title);
    let first = parent.join(&base_name);
    if !first.exists() || first.is_dir() {
        fs::create_dir_all(&first)?;
        return Ok(first);
    }
    for suffix in 2..10_000u32 {
        let candidate = parent.join(format!("{base_name} ({suffix})"));
        if !candidate.exists() || candidate.is_dir() {
            fs::create_dir_all(&candidate)?;
            return Ok(candidate);
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "could not create folder for playlist",
    ))
}

fn format_duration(seconds: u64) -> String {
    let hours = seconds / 3600;
    let mins = (seconds % 3600) / 60;
    let secs = seconds % 60;
    if hours > 0 {
        format!("{hours}:{mins:02}:{secs:02}")
    } else {
        format!("{mins}:{secs:02}")
    }
}

fn resolve_format(requested: Option<MediaKind>, audio_only: bool) -> Result<Format, CliError> {
    if audio_only {
        match requested {
            Some(MediaKind::Video) => Err(CliError::Message(
                "This URL is audio-only and cannot be downloaded as video (mp4). Use audio (mp3) instead."
                    .into(),
            )),
            Some(MediaKind::Audio) | None => Ok(Format::Mp3),
        }
    } else {
        match requested {
            Some(kind) => Ok(kind.into()),
            None => prompt::prompt_format()?.ok_or(CliError::Cancelled),
        }
    }
}

fn check_cancelled(cancel: &AtomicBool) -> Result<(), CliError> {
    if cancel.load(Ordering::SeqCst) {
        Err(CliError::Cancelled)
    } else {
        Ok(())
    }
}

pub fn run(args: CliArgs, cancel: Arc<AtomicBool>) -> Result<(), CliError> {
    let data_dir = engine_resolve::cli_data_dir().map_err(CliError::Message)?;
    if let Some(Command::Engine { action }) = args.command {
        return run_engine_command(action, args.engine_dir.as_deref(), &data_dir);
    }

    let cwd = env::current_dir().map_err(|e| CliError::Message(e.to_string()))?;
    let output_dir = resolve_output_dir(args.output.as_deref(), &cwd).map_err(CliError::Message)?;
    fs::create_dir_all(&data_dir)?;

    let resolved = engine_resolve::resolve_or_install_engine(args.engine_dir.as_deref(), &data_dir)
        .map_err(CliError::Message)?;
    let paths = resolved.paths;
    let supervisor = Supervisor::install().map_err(|e| CliError::Message(e.to_string()))?;

    let url = match args.url.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(value) => value.to_owned(),
        None => {
            let stdin = io::stdin();
            let stdout = io::stdout();
            let mut reader = io::BufReader::new(stdin.lock());
            let mut writer = io::BufWriter::new(stdout.lock());
            prompt::prompt_url(&mut reader, &mut writer)?
        }
    };

    check_cancelled(&cancel)?;

    let spinner = AnalysisSpinner::start("Analyzing...");
    let (analysis_result, _) =
        analysis::analyze_with_cache_data(&paths, &supervisor, &url, &cancel);
    spinner.finish();
    check_cancelled(&cancel)?;
    let payload: AnalyzedPayload = analysis_result?;

    check_cancelled(&cancel)?;

    match payload.result {
        AnalyzeResult::Single {
            url,
            title,
            author,
            duration_sec,
            video_heights,
            audio_output_bitrates,
            ..
        } => {
            let display = format_display_title(Some(&author), &title);
            let shown_title = if display.is_empty() { &title } else { &display };
            if duration_sec > 0 {
                println!("{shown_title} ({})", format_duration(duration_sec));
            } else {
                println!("{shown_title}");
            }

            let audio_only = video_heights.is_empty() && !audio_output_bitrates.is_empty();
            let format = resolve_format(args.kind, audio_only)?;
            let quality = match args.quality.as_deref() {
                Some(raw) => prompt::parse_quality_flag(
                    raw,
                    format,
                    false,
                    &video_heights,
                    &audio_output_bitrates,
                )
                .map_err(CliError::Message)?,
                None => {
                    prompt::prompt_single_quality(format, &video_heights, &audio_output_bitrates)?
                        .ok_or(CliError::Cancelled)?
                }
            };

            check_cancelled(&cancel)?;

            run_single_download(
                &paths,
                &supervisor,
                &data_dir,
                &output_dir,
                DownloadRequest {
                    url,
                    format,
                    quality,
                    is_playlist: false,
                },
                payload.single_json.as_deref(),
                &cancel,
            )
        }
        AnalyzeResult::Playlist {
            url,
            title,
            item_count,
            audio_only,
            ..
        } => {
            let playlist_title = if title.trim().is_empty() {
                "playlist".to_owned()
            } else {
                title
            };
            println!("Playlist: {playlist_title} ({item_count} items)");

            let use_zip = match args.zip_override() {
                Some(value) => value,
                None => prompt::prompt_playlist_zip()?.ok_or(CliError::Cancelled)?,
            };
            let format = resolve_format(args.kind, audio_only.unwrap_or(false))?;
            let quality = match args.quality.as_deref() {
                Some(raw) => prompt::parse_quality_flag(raw, format, true, &[], &[])
                    .map_err(CliError::Message)?,
                None => prompt::prompt_playlist_quality()?.ok_or(CliError::Cancelled)?,
            };

            check_cancelled(&cancel)?;

            let (resolved_title, snapshot) = match payload.playlist {
                Some((raw_title, snapshot)) => (
                    if raw_title.trim().is_empty() {
                        playlist_title
                    } else {
                        raw_title
                    },
                    snapshot,
                ),
                None => {
                    let spinner = AnalysisSpinner::start("Fetching playlist items...");
                    let expanded = analysis::expand_playlist(&paths, &supervisor, &url, &cancel);
                    spinner.finish();
                    check_cancelled(&cancel)?;
                    expanded?
                }
            };

            run_playlist_download(
                &paths,
                &supervisor,
                &data_dir,
                &output_dir,
                DownloadRequest {
                    url,
                    format,
                    quality,
                    is_playlist: true,
                },
                &resolved_title,
                &snapshot,
                use_zip,
                &cancel,
            )
        }
    }
}

fn run_engine_command(
    action: EngineAction,
    explicit_dir: Option<&Path>,
    data_dir: &Path,
) -> Result<(), CliError> {
    match action {
        EngineAction::Status => {
            match engine_resolve::probe_existing_engine(explicit_dir, data_dir)
                .map_err(CliError::Message)?
            {
                Some(resolved) => {
                    let (source_label, dir) = match &resolved.source {
                        EngineSource::Explicit(d) => ("explicit (--engine-dir)", d),
                        EngineSource::CliManaged(d) => ("cli-managed", d),
                        EngineSource::DesktopReadOnly(d) => ("desktop (read-only)", d),
                    };
                    let yt_ver =
                        engine_resolve::probe_binary_version(&resolved.paths.yt_dlp, "--version")
                            .unwrap_or_else(|| "unknown".into());
                    let ff_ver =
                        engine_resolve::probe_binary_version(&resolved.paths.ffmpeg, "-version")
                            .unwrap_or_else(|| "unknown".into());
                    println!("Engine status: ready");
                    println!("Source: {source_label}");
                    println!("Directory: {}", dir.display());
                    println!("yt-dlp: {} ({yt_ver})", resolved.paths.yt_dlp.display());
                    println!("ffmpeg: {} ({ff_ver})", resolved.paths.ffmpeg.display());
                    println!("quickjs: {}", resolved.paths.quickjs.display());
                    #[cfg(target_os = "macos")]
                    println!("ffprobe: {}", resolved.paths.ffprobe.display());
                    println!("Cache: {}", resolved.paths.yt_dlp_cache_dir().display());
                }
                None => {
                    println!("Engine status: not installed");
                    println!(
                        "CLI engine directory: {}",
                        data_dir.join("engine").display()
                    );
                    println!("Run 'zownload engine install' to download it.");
                }
            }
            Ok(())
        }
        EngineAction::Install { force } => {
            let installer = EngineInstaller::official().map_err(CliError::Message)?;
            let paths = installer
                .install(data_dir, force, true)
                .map_err(CliError::Message)?;
            println!(
                "Engine ready: {}",
                paths.ffmpeg.parent().unwrap_or_else(|| data_dir).display()
            );
            Ok(())
        }
        EngineAction::Update => {
            let cli_engine = data_dir.join("engine");
            if !cli_engine.exists() {
                if let Ok(Some(resolved)) = engine_resolve::probe_existing_engine(None, data_dir) {
                    if let EngineSource::DesktopReadOnly(dir) = resolved.source {
                        return Err(CliError::Message(format!(
                            "currently using Zownload Desktop engine read-only ({}). Run 'zownload engine install' for a CLI-managed engine or update inside Zownload Desktop.",
                            dir.display()
                        )));
                    }
                }
            }
            let installer = EngineInstaller::official().map_err(CliError::Message)?;
            match installer
                .update_yt_dlp(data_dir, true)
                .map_err(CliError::Message)?
            {
                UpdateReport::UpToDate { version } => {
                    println!("yt-dlp is already up to date ({version}).");
                }
                UpdateReport::Updated { previous, current } => {
                    println!("Updated yt-dlp: {previous} -> {current}");
                }
            }
            Ok(())
        }
    }
}

fn run_single_download(
    paths: &EnginePaths,
    supervisor: &Supervisor,
    data_dir: &Path,
    output_dir: &Path,
    request: DownloadRequest,
    cached_info: Option<&[u8]>,
    cancel: &AtomicBool,
) -> Result<(), CliError> {
    let queue_id = uuid::Uuid::new_v4().to_string();
    let mut disk = DownloadPaths::new(&queue_id, data_dir, Some(output_dir), output_dir)
        .map_err(|e| CliError::Message(e.to_string()))?;

    let progress = Arc::new(DownloadProgress::new());
    let observer = Arc::clone(&progress);
    let result = single::run_single_with_cache(
        paths,
        supervisor,
        &mut disk,
        data_dir,
        &queue_id,
        &request,
        cached_info,
        cancel,
        Arc::new(move |obs| observer.observe(obs)),
        &mut |_| Ok(()),
    );
    progress.finish();
    let _ = disk.clean_owned(data_dir);
    check_cancelled(cancel)?;

    let completed = result?;
    println!("Done: {}", completed.path.display());
    let _ = io::stdout().flush();
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn run_playlist_download(
    paths: &EnginePaths,
    supervisor: &Supervisor,
    data_dir: &Path,
    output_dir: &Path,
    request: DownloadRequest,
    playlist_title: &str,
    snapshot: &PlaylistSnapshot,
    use_zip: bool,
    cancel: &AtomicBool,
) -> Result<(), CliError> {
    let queue_id = uuid::Uuid::new_v4().to_string();
    let target_dir = if use_zip {
        output_dir.to_path_buf()
    } else {
        ensure_playlist_folder(output_dir, playlist_title)?
    };
    let mut disk = DownloadPaths::new(&queue_id, data_dir, Some(&target_dir), &target_dir)
        .map_err(|e| CliError::Message(e.to_string()))?;

    let mut zip = if use_zip {
        Some(ZipOutput::open(
            &disk.output_dir,
            &disk.work_dir,
            playlist_title,
        )?)
    } else {
        None
    };

    let total = snapshot.entries.len();
    let mut succeeded = 0usize;
    let mut failed = 0usize;

    for (index, entry) in snapshot.entries.iter().enumerate() {
        if cancel.load(Ordering::SeqCst) {
            if let Some(archive) = zip.as_ref() {
                let _ = archive.remove_incomplete();
            }
            let _ = disk.clean_owned(data_dir);
            return Err(CliError::Cancelled);
        }

        let label = if entry.title.trim().is_empty() {
            entry.url.as_str()
        } else {
            entry.title.as_str()
        };
        println!("[{}/{}] {}", index + 1, total, label);

        let progress = Arc::new(DownloadProgress::new());
        let observer = Arc::clone(&progress);
        let entry_result = single::run_playlist_entry(
            paths,
            supervisor,
            &mut disk,
            data_dir,
            &queue_id,
            &request,
            entry,
            index,
            playlist_title,
            cancel,
            Arc::new(move |obs| observer.observe(obs)),
            &mut |_| Ok(()),
            use_zip,
        );
        progress.finish();

        match entry_result {
            Ok(completed) => {
                if let Some(archive) = zip.as_mut() {
                    if let Err(err) = archive.append_entry(index, &completed.title, &completed.path)
                    {
                        failed += 1;
                        eprintln!("  Failed to append to .zip: {err}");
                    } else {
                        succeeded += 1;
                    }
                    let _ = fs::remove_dir_all(disk.work_dir.join(format!("entry-{index}")));
                } else {
                    succeeded += 1;
                    let _ = fs::remove_dir_all(disk.work_dir.join(format!("entry-{index}")));
                }
            }
            Err(error) => {
                if cancel.load(Ordering::SeqCst) {
                    if let Some(archive) = zip.as_ref() {
                        let _ = archive.remove_incomplete();
                    }
                    let _ = disk.clean_owned(data_dir);
                    return Err(CliError::Cancelled);
                }
                failed += 1;
                eprintln!("  Item {} failed: {}", index + 1, format_app_error(&error));
                let _ = fs::remove_dir_all(disk.work_dir.join(format!("entry-{index}")));
            }
        }
    }

    if let Some(mut archive) = zip {
        let finalized = archive.finalize();
        let _ = disk.clean_owned(data_dir);
        match finalized? {
            Some(zip_path) => {
                println!(
                    "Done: {} ({succeeded} succeeded, {failed} failed)",
                    zip_path.display()
                );
                Ok(())
            }
            None => Err(CliError::Message(
                "no playlist items could be downloaded".to_owned(),
            )),
        }
    } else {
        let _ = disk.clean_owned(data_dir);
        if succeeded == 0 {
            Err(CliError::Message(
                "no playlist items could be downloaded".to_owned(),
            ))
        } else {
            println!(
                "Done: {} ({succeeded} succeeded, {failed} failed)",
                target_dir.display()
            );
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_output_dir_defaults_to_cwd_and_joins_relative_paths() {
        let root = env::temp_dir().join(format!("zownload-cli-out-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();

        let default_dir = resolve_output_dir(None, &root).unwrap();
        assert_eq!(default_dir, root);

        let relative = resolve_output_dir(Some(Path::new("sub/out")), &root).unwrap();
        assert_eq!(relative, root.join("sub/out"));
        assert!(relative.is_dir());

        let abs_target = root.join("abs");
        let absolute = resolve_output_dir(Some(&abs_target), &root).unwrap();
        assert_eq!(absolute, abs_target);
        assert!(absolute.is_dir());

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn sanitize_folder_name_replaces_invalid_chars_and_handles_empty() {
        assert_eq!(
            sanitize_folder_name("My:Playlist/2026*?"),
            "My_Playlist_2026__"
        );
        assert_eq!(sanitize_folder_name("   ...  "), "playlist");
        assert_eq!(sanitize_folder_name("Music"), "Music");
    }

    #[test]
    fn ensure_playlist_folder_avoids_file_collision() {
        let root = env::temp_dir().join(format!("zownload-cli-pldir-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("Mix"), b"not a directory").unwrap();

        let folder = ensure_playlist_folder(&root, "Mix").unwrap();
        assert_eq!(folder, root.join("Mix (2)"));
        assert!(folder.is_dir());

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn resolve_format_handles_audio_only_items() {
        assert_eq!(resolve_format(None, true).unwrap(), Format::Mp3);
        assert_eq!(
            resolve_format(Some(MediaKind::Audio), true).unwrap(),
            Format::Mp3
        );
        let err = resolve_format(Some(MediaKind::Video), true).unwrap_err();
        match err {
            CliError::Message(msg) => assert!(msg.contains("audio-only")),
            CliError::Cancelled => panic!("expected error message"),
        }
        assert_eq!(
            resolve_format(Some(MediaKind::Video), false).unwrap(),
            Format::Mp4
        );
        assert_eq!(
            resolve_format(Some(MediaKind::Audio), false).unwrap(),
            Format::Mp3
        );
    }
}
