// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

use clap::{Parser, Subcommand, ValueEnum};
use std::path::PathBuf;
use zownload_core::contract::Format;

#[derive(Copy, Clone, Debug, PartialEq, Eq, ValueEnum)]
pub enum MediaKind {
    #[value(alias = "mp4")]
    Video,
    #[value(alias = "mp3")]
    Audio,
}

impl From<MediaKind> for Format {
    fn from(kind: MediaKind) -> Self {
        match kind {
            MediaKind::Video => Format::Mp4,
            MediaKind::Audio => Format::Mp3,
        }
    }
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Manage Zownload CLI engine binaries (yt-dlp, ffmpeg, quickjs)
    Engine {
        #[command(subcommand)]
        action: EngineAction,
    },
}

#[derive(Debug, Subcommand)]
pub enum EngineAction {
    /// Show active engine paths and versions
    Status,
    /// Download and verify engine binaries into CLI data directory
    Install {
        /// Reinstall even if a healthy CLI engine is already present
        #[arg(long)]
        force: bool,
    },
    /// Check for and install the latest yt-dlp release for the CLI engine
    Update,
}

#[derive(Debug, Parser)]
#[command(
    name = "zownload",
    version,
    about = "Download video and audio from the terminal.",
    subcommand_precedence_over_arg = true
)]
pub struct CliArgs {
    #[command(subcommand)]
    pub command: Option<Command>,

    /// Video or playlist URL to download
    pub url: Option<String>,

    /// Media type: video or audio
    #[arg(value_enum, ignore_case = true)]
    pub kind: Option<MediaKind>,

    /// Output directory (defaults to current working directory)
    #[arg(short = 'o', long = "output", value_name = "DIR")]
    pub output: Option<PathBuf>,

    /// Quality (e.g. 1080p, 720p, 320, 192, max, min)
    #[arg(short = 'q', long = "quality", value_name = "QUALITY")]
    pub quality: Option<String>,

    /// Package playlist as a .zip archive
    #[arg(long = "zip", conflicts_with = "no_zip")]
    pub zip: bool,

    /// Save playlist as a folder of files
    #[arg(long = "no-zip", conflicts_with = "zip")]
    pub no_zip: bool,

    /// Directory containing engine binaries (yt-dlp, ffmpeg, qjs; also ZOWNLOAD_ENGINE_DIR)
    #[arg(long = "engine-dir", global = true, value_name = "DIR")]
    pub engine_dir: Option<PathBuf>,
}

impl CliArgs {
    pub fn zip_override(&self) -> Option<bool> {
        if self.zip {
            Some(true)
        } else if self.no_zip {
            Some(false)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bare_invocation() {
        let args = CliArgs::try_parse_from(["zownload"]).unwrap();
        assert!(args.command.is_none());
        assert!(args.url.is_none());
        assert!(args.kind.is_none());
        assert!(args.output.is_none());
        assert!(args.quality.is_none());
        assert_eq!(args.zip_override(), None);
    }

    #[test]
    fn parses_url_and_positional_kind_case_insensitively() {
        let args =
            CliArgs::try_parse_from(["zownload", "https://example.com/v", "AUDIO"]).unwrap();
        assert_eq!(args.url.as_deref(), Some("https://example.com/v"));
        assert_eq!(args.kind, Some(MediaKind::Audio));

        let video =
            CliArgs::try_parse_from(["zownload", "https://example.com/v", "video"]).unwrap();
        assert_eq!(video.kind, Some(MediaKind::Video));
    }

    #[test]
    fn parses_output_quality_and_zip_flags() {
        let args = CliArgs::try_parse_from([
            "zownload",
            "https://example.com/p",
            "video",
            "-o",
            "./downloads",
            "-q",
            "720p",
            "--zip",
        ])
        .unwrap();
        assert_eq!(args.output, Some(PathBuf::from("./downloads")));
        assert_eq!(args.quality.as_deref(), Some("720p"));
        assert_eq!(args.zip_override(), Some(true));

        let no_zip = CliArgs::try_parse_from(["zownload", "--no-zip"]).unwrap();
        assert_eq!(no_zip.zip_override(), Some(false));
    }

    #[test]
    fn parses_engine_subcommands_with_global_engine_dir() {
        let status = CliArgs::try_parse_from(["zownload", "engine", "status"]).unwrap();
        assert!(matches!(
            status.command,
            Some(Command::Engine {
                action: EngineAction::Status
            })
        ));

        let install =
            CliArgs::try_parse_from(["zownload", "engine", "install", "--force"]).unwrap();
        assert!(matches!(
            install.command,
            Some(Command::Engine {
                action: EngineAction::Install { force: true }
            })
        ));

        let update = CliArgs::try_parse_from(["zownload", "engine", "update"]).unwrap();
        assert!(matches!(
            update.command,
            Some(Command::Engine {
                action: EngineAction::Update
            })
        ));

        let global_flag =
            CliArgs::try_parse_from(["zownload", "--engine-dir", "./eng", "engine", "status"])
                .unwrap();
        assert_eq!(global_flag.engine_dir, Some(PathBuf::from("./eng")));
        assert!(matches!(
            global_flag.command,
            Some(Command::Engine {
                action: EngineAction::Status
            })
        ));
    }

    #[test]
    fn rejects_conflicting_zip_flags() {
        assert!(CliArgs::try_parse_from(["zownload", "--zip", "--no-zip"]).is_err());
    }
}
