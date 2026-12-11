// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

use console::{Key, Term};
use std::io::{self, BufRead, IsTerminal, Write};
use zownload_core::contract::{Format, Quality};

const DEFAULT_VIDEO_HEIGHTS: [u32; 4] = [1080, 720, 480, 360];
const DEFAULT_AUDIO_BITRATES: [u32; 4] = [320, 256, 192, 128];

#[derive(Debug, PartialEq, Eq)]
pub enum SelectAction {
    Move(usize),
    Confirm(usize),
    Cancel,
    Noop,
}

pub fn apply_select_key(selected: usize, len: usize, key: &Key) -> SelectAction {
    if len == 0 {
        return SelectAction::Cancel;
    }
    match key {
        Key::ArrowUp | Key::Char('k') => {
            let next = if selected == 0 { len - 1 } else { selected - 1 };
            SelectAction::Move(next)
        }
        Key::ArrowDown | Key::Char('j') => SelectAction::Move((selected + 1) % len),
        Key::Home => SelectAction::Move(0),
        Key::End => SelectAction::Move(len - 1),
        Key::Enter => SelectAction::Confirm(selected),
        Key::Escape => SelectAction::Cancel,
        _ => SelectAction::Noop,
    }
}

struct CursorGuard<'a> {
    term: &'a Term,
}

impl<'a> CursorGuard<'a> {
    fn new(term: &'a Term) -> Self {
        let _ = term.hide_cursor();
        Self { term }
    }
}

impl Drop for CursorGuard<'_> {
    fn drop(&mut self) {
        let _ = self.term.show_cursor();
    }
}

fn read_line_trimmed<R: BufRead>(reader: &mut R) -> io::Result<String> {
    let mut line = String::new();
    let count = reader.read_line(&mut line)?;
    if count == 0 {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "input cancelled",
        ));
    }
    Ok(line.trim().to_owned())
}

pub fn prompt_url<R: BufRead, W: Write>(reader: &mut R, writer: &mut W) -> io::Result<String> {
    loop {
        write!(writer, "URL: ")?;
        writer.flush()?;
        let input = read_line_trimmed(reader)?;
        if !input.is_empty() {
            return Ok(input);
        }
        writeln!(writer, "Please enter a valid URL.")?;
    }
}

fn write_option_lines(term: &Term, options: &[String], selected: usize) -> io::Result<()> {
    for (idx, option) in options.iter().enumerate() {
        let prefix = if idx == selected { ">" } else { " " };
        term.write_line(&format!("{prefix} {option}"))?;
    }
    Ok(())
}

pub fn select_option(
    label: &str,
    options: &[String],
    default_index: usize,
) -> io::Result<Option<usize>> {
    if options.is_empty() {
        return Ok(None);
    }
    let default = default_index.min(options.len() - 1);
    let term = Term::stderr();
    if !term.is_term() || !io::stdin().is_terminal() {
        let stdin = io::stdin();
        let stderr = io::stderr();
        let mut reader = io::BufReader::new(stdin.lock());
        let mut writer = io::BufWriter::new(stderr.lock());
        return select_option_from_reader(&mut reader, &mut writer, label, options, default);
    }

    let _cursor = CursorGuard::new(&term);
    let mut selected = default;
    term.write_line(label)?;
    write_option_lines(&term, options, selected)?;

    loop {
        let key = match term.read_key() {
            Ok(key) => key,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {
                let _ = term.clear_last_lines(options.len() + 1);
                return Ok(None);
            }
            Err(error) => {
                let _ = term.clear_last_lines(options.len() + 1);
                return Err(error);
            }
        };

        match apply_select_key(selected, options.len(), &key) {
            SelectAction::Move(next) if next != selected => {
                selected = next;
                term.clear_last_lines(options.len())?;
                write_option_lines(&term, options, selected)?;
            }
            SelectAction::Move(_) | SelectAction::Noop => {}
            SelectAction::Confirm(idx) => {
                term.clear_last_lines(options.len() + 1)?;
                term.write_line(&format!("{label} {}", options[idx]))?;
                return Ok(Some(idx));
            }
            SelectAction::Cancel => {
                term.clear_last_lines(options.len() + 1)?;
                return Ok(None);
            }
        }
    }
}

pub fn select_option_from_reader<R: BufRead, W: Write>(
    reader: &mut R,
    writer: &mut W,
    label: &str,
    options: &[String],
    default_index: usize,
) -> io::Result<Option<usize>> {
    if options.is_empty() {
        return Ok(None);
    }
    let default = default_index.min(options.len() - 1);
    loop {
        writeln!(writer, "{label}")?;
        for (idx, option) in options.iter().enumerate() {
            writeln!(writer, "  {}) {option}", idx + 1)?;
        }
        write!(
            writer,
            "Choose [1-{}] (default {}): ",
            options.len(),
            default + 1
        )?;
        writer.flush()?;

        let raw = read_line_trimmed(reader)?;
        if raw.is_empty() {
            return Ok(Some(default));
        }
        if let Ok(choice) = raw.parse::<usize>() {
            if let Some(index) = choice.checked_sub(1).filter(|&i| i < options.len()) {
                return Ok(Some(index));
            }
        }
        writeln!(writer, "Invalid option.")?;
    }
}

pub fn available_video_heights(heights: &[u32]) -> Vec<u32> {
    let mut list: Vec<u32> = heights
        .iter()
        .copied()
        .filter(|&h| (1..=4320).contains(&h))
        .collect();
    list.sort_unstable_by(|a, b| b.cmp(a));
    list.dedup();
    if list.is_empty() {
        DEFAULT_VIDEO_HEIGHTS.to_vec()
    } else {
        list
    }
}

pub fn available_audio_bitrates(bitrates: &[u32]) -> Vec<u32> {
    let mut list: Vec<u32> = bitrates
        .iter()
        .copied()
        .filter(|b| matches!(b, 128 | 192 | 256 | 320))
        .collect();
    list.sort_unstable_by(|a, b| b.cmp(a));
    list.dedup();
    if list.is_empty() {
        DEFAULT_AUDIO_BITRATES.to_vec()
    } else {
        list
    }
}

fn format_options() -> Vec<String> {
    vec!["video (mp4)".to_owned(), "audio (mp3)".to_owned()]
}

fn single_quality_options(
    format: Format,
    heights: &[u32],
    bitrates: &[u32],
) -> (String, Vec<String>, Vec<Quality>) {
    match format {
        Format::Mp4 => {
            let list = available_video_heights(heights);
            let labels = list.iter().map(|h| format!("{h}p")).collect();
            let qualities = list
                .into_iter()
                .map(|height| Quality::Video { height })
                .collect();
            ("Video quality:".to_owned(), labels, qualities)
        }
        Format::Mp3 => {
            let list = available_audio_bitrates(bitrates);
            let labels = list.iter().map(|b| format!("{b} kbps")).collect();
            let qualities = list
                .into_iter()
                .map(|bitrate| Quality::Audio { bitrate })
                .collect();
            ("Audio quality:".to_owned(), labels, qualities)
        }
    }
}

fn playlist_zip_options() -> Vec<String> {
    vec!["Folder".to_owned(), ".zip archive".to_owned()]
}

fn playlist_quality_options() -> Vec<String> {
    vec!["Best available".to_owned(), "Smallest size".to_owned()]
}

pub fn prompt_format() -> io::Result<Option<Format>> {
    let options = format_options();
    Ok(select_option("Format:", &options, 0)?.map(|idx| match idx {
        0 => Format::Mp4,
        _ => Format::Mp3,
    }))
}

#[cfg(test)]
pub fn prompt_format_io<R: BufRead, W: Write>(
    reader: &mut R,
    writer: &mut W,
) -> io::Result<Option<Format>> {
    let options = format_options();
    Ok(
        select_option_from_reader(reader, writer, "Format:", &options, 0)?.map(|idx| match idx {
            0 => Format::Mp4,
            _ => Format::Mp3,
        }),
    )
}

pub fn prompt_single_quality(
    format: Format,
    heights: &[u32],
    bitrates: &[u32],
) -> io::Result<Option<Quality>> {
    let (label, options, qualities) = single_quality_options(format, heights, bitrates);
    Ok(select_option(&label, &options, 0)?.map(|idx| qualities[idx].clone()))
}

#[cfg(test)]
pub fn prompt_single_quality_io<R: BufRead, W: Write>(
    reader: &mut R,
    writer: &mut W,
    format: Format,
    heights: &[u32],
    bitrates: &[u32],
) -> io::Result<Option<Quality>> {
    let (label, options, qualities) = single_quality_options(format, heights, bitrates);
    Ok(
        select_option_from_reader(reader, writer, &label, &options, 0)?
            .map(|idx| qualities[idx].clone()),
    )
}

pub fn prompt_playlist_zip() -> io::Result<Option<bool>> {
    let options = playlist_zip_options();
    Ok(select_option("Playlist output:", &options, 0)?.map(|idx| idx == 1))
}

#[cfg(test)]
pub fn prompt_playlist_zip_io<R: BufRead, W: Write>(
    reader: &mut R,
    writer: &mut W,
) -> io::Result<Option<bool>> {
    let options = playlist_zip_options();
    Ok(
        select_option_from_reader(reader, writer, "Playlist output:", &options, 0)?
            .map(|idx| idx == 1),
    )
}

pub fn prompt_playlist_quality() -> io::Result<Option<Quality>> {
    let options = playlist_quality_options();
    Ok(
        select_option("Quality:", &options, 0)?.map(|idx| match idx {
            0 => Quality::Max,
            _ => Quality::Min,
        }),
    )
}

#[cfg(test)]
pub fn prompt_playlist_quality_io<R: BufRead, W: Write>(
    reader: &mut R,
    writer: &mut W,
) -> io::Result<Option<Quality>> {
    let options = playlist_quality_options();
    Ok(
        select_option_from_reader(reader, writer, "Quality:", &options, 0)?.map(|idx| match idx {
            0 => Quality::Max,
            _ => Quality::Min,
        }),
    )
}

pub fn parse_quality_flag(
    raw: &str,
    format: Format,
    is_playlist: bool,
    heights: &[u32],
    bitrates: &[u32],
) -> Result<Quality, String> {
    let normalized = raw.trim().to_ascii_lowercase();
    if is_playlist {
        return match normalized.as_str() {
            "max" | "best" => Ok(Quality::Max),
            "min" | "worst" => Ok(Quality::Min),
            _ => Err(format!(
                "invalid quality for playlist '{raw}': use 'max' or 'min'"
            )),
        };
    }

    match format {
        Format::Mp4 => {
            let options = available_video_heights(heights);
            if matches!(normalized.as_str(), "max" | "best") {
                return Ok(Quality::Video { height: options[0] });
            }
            if matches!(normalized.as_str(), "min" | "worst") {
                return Ok(Quality::Video {
                    height: *options.last().unwrap_or(&360),
                });
            }
            let num = normalized.strip_suffix('p').unwrap_or(&normalized);
            let height = num
                .parse::<u32>()
                .map_err(|_| format!("invalid video quality: '{raw}'"))?;
            if options.contains(&height) {
                Ok(Quality::Video { height })
            } else {
                let avail = options
                    .iter()
                    .map(|h| format!("{h}p"))
                    .collect::<Vec<_>>()
                    .join(", ");
                Err(format!(
                    "resolution {height}p is not available. Options: {avail}"
                ))
            }
        }
        Format::Mp3 => {
            let options = available_audio_bitrates(bitrates);
            if matches!(normalized.as_str(), "max" | "best") {
                return Ok(Quality::Audio {
                    bitrate: options[0],
                });
            }
            if matches!(normalized.as_str(), "min" | "worst") {
                return Ok(Quality::Audio {
                    bitrate: *options.last().unwrap_or(&128),
                });
            }
            let num = normalized
                .strip_suffix("kbps")
                .or_else(|| normalized.strip_suffix('k'))
                .unwrap_or(&normalized)
                .trim();
            let bitrate = num
                .parse::<u32>()
                .map_err(|_| format!("invalid audio bitrate: '{raw}'"))?;
            if options.contains(&bitrate) {
                Ok(Quality::Audio { bitrate })
            } else {
                let avail = options
                    .iter()
                    .map(|b| format!("{b}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                Err(format!(
                    "audio bitrate {bitrate} kbps is not available. Options: {avail}"
                ))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn apply_select_key_handles_arrows_wrap_vim_home_end_enter_and_escape() {
        assert_eq!(apply_select_key(0, 3, &Key::ArrowUp), SelectAction::Move(2));
        assert_eq!(
            apply_select_key(2, 3, &Key::ArrowDown),
            SelectAction::Move(0)
        );
        assert_eq!(
            apply_select_key(1, 3, &Key::Char('k')),
            SelectAction::Move(0)
        );
        assert_eq!(
            apply_select_key(1, 3, &Key::Char('j')),
            SelectAction::Move(2)
        );
        assert_eq!(apply_select_key(2, 4, &Key::Home), SelectAction::Move(0));
        assert_eq!(apply_select_key(0, 4, &Key::End), SelectAction::Move(3));
        assert_eq!(
            apply_select_key(1, 3, &Key::Enter),
            SelectAction::Confirm(1)
        );
        assert_eq!(apply_select_key(1, 3, &Key::Escape), SelectAction::Cancel);
        assert_eq!(apply_select_key(1, 3, &Key::Char('x')), SelectAction::Noop);
    }

    #[test]
    fn prompt_url_retries_on_blank_line_in_english() {
        let mut input = Cursor::new(b"\n   \nhttps://example.com/watch\n");
        let mut output = Vec::new();
        let url = prompt_url(&mut input, &mut output).unwrap();
        assert_eq!(url, "https://example.com/watch");
        let text = String::from_utf8(output).unwrap();
        assert!(text.contains("Please enter a valid URL."));
    }

    #[test]
    fn non_tty_fallback_prompts_work_in_english() {
        let mut out = Vec::new();
        assert_eq!(
            prompt_format_io(&mut Cursor::new(b"x\n2\n"), &mut out).unwrap(),
            Some(Format::Mp3)
        );
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("Invalid option."));

        let mut out = Vec::new();
        let q = prompt_single_quality_io(
            &mut Cursor::new(b"2\n"),
            &mut out,
            Format::Mp4,
            &[480, 1080, 720],
            &[],
        )
        .unwrap();
        assert_eq!(q, Some(Quality::Video { height: 720 }));
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("1) 1080p"));
        assert!(text.contains("2) 720p"));

        let mut out = Vec::new();
        assert_eq!(
            prompt_playlist_zip_io(&mut Cursor::new(b"\n"), &mut out).unwrap(),
            Some(false)
        );
        assert_eq!(
            prompt_playlist_zip_io(&mut Cursor::new(b"2\n"), &mut out).unwrap(),
            Some(true)
        );

        let mut out = Vec::new();
        assert_eq!(
            prompt_playlist_quality_io(&mut Cursor::new(b"1\n"), &mut out).unwrap(),
            Some(Quality::Max)
        );
        assert_eq!(
            prompt_playlist_quality_io(&mut Cursor::new(b"2\n"), &mut out).unwrap(),
            Some(Quality::Min)
        );
    }

    #[test]
    fn parse_quality_flag_supports_heights_bitrates_best_min_and_english_errors() {
        assert_eq!(
            parse_quality_flag("1080p", Format::Mp4, false, &[720, 1080], &[]).unwrap(),
            Quality::Video { height: 1080 }
        );
        assert_eq!(
            parse_quality_flag("best", Format::Mp4, false, &[720, 1080], &[]).unwrap(),
            Quality::Video { height: 1080 }
        );
        assert_eq!(
            parse_quality_flag("320", Format::Mp3, false, &[], &[128, 320]).unwrap(),
            Quality::Audio { bitrate: 320 }
        );
        assert_eq!(
            parse_quality_flag("min", Format::Mp3, true, &[], &[]).unwrap(),
            Quality::Min
        );
        assert!(
            parse_quality_flag("480p", Format::Mp4, false, &[720, 1080], &[])
                .unwrap_err()
                .contains("not available")
        );
        assert!(parse_quality_flag("720p", Format::Mp4, true, &[], &[])
            .unwrap_err()
            .contains("invalid quality for playlist"));
    }
}
