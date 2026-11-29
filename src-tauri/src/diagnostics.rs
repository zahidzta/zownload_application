// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

//! Local-only rotating diagnostics under `<app_data>/logs/`.
//!
//! No telemetry or remote log upload exists anywhere in Zownload. Logs stay on
//! the local device, redact credentials/tokens before hitting disk, and cap
//! total storage to 3 files x 2 MiB.

use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Component, Path, PathBuf},
    sync::{Mutex, OnceLock},
};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

pub const LOG_DIR_NAME: &str = "logs";
pub const LOG_FILE_NAME: &str = "zownload.log";
pub const MAX_LOG_BYTES: u64 = 2 * 1024 * 1024;
pub const MAX_LOG_FILES: usize = 3;
const MAX_MESSAGE_CHARS: usize = 4096;

const SENSITIVE_KEYS: &[&str] = &[
    "authorization",
    "set-cookie",
    "cookie",
    "access_token",
    "refresh_token",
    "id_token",
    "token",
    "api_key",
    "apikey",
    "x-api-key",
    "client_secret",
    "secret",
    "keystore_password",
    "key_password",
    "password",
    "passwd",
    "pwd",
    "passphrase",
    "signature",
    "sig",
    "lsig",
    "auth",
    "session_id",
    "session",
    "credentials",
    "credential",
    "private_key",
    "minisign_key",
];

const SENSITIVE_FLAGS: &[&str] = &[
    "--cookies-from-browser",
    "--cookies",
    "--password",
    "--username",
    "--netrc-location",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Info,
    Warn,
    Error,
}

impl Level {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Info => "INFO",
            Self::Warn => "WARN",
            Self::Error => "ERROR",
        }
    }
}

pub fn log_dir(app_data: &Path) -> PathBuf {
    app_data.join(LOG_DIR_NAME)
}

pub struct DiagnosticsLogger {
    log_path: PathBuf,
    max_bytes: u64,
    max_files: usize,
    lock: Mutex<()>,
}

static LOGGER: OnceLock<DiagnosticsLogger> = OnceLock::new();

pub fn init(app_data: &Path) -> io::Result<()> {
    let logger = DiagnosticsLogger::new(app_data)?;
    let _ = LOGGER.set(logger);
    Ok(())
}

pub fn log_info(component: &str, message: impl AsRef<str>) {
    if let Some(logger) = LOGGER.get() {
        logger.log(Level::Info, component, message.as_ref());
    }
}

pub fn log_warn(component: &str, message: impl AsRef<str>) {
    if let Some(logger) = LOGGER.get() {
        logger.log(Level::Warn, component, message.as_ref());
    }
}

pub fn log_error(component: &str, message: impl AsRef<str>) {
    if let Some(logger) = LOGGER.get() {
        logger.log(Level::Error, component, message.as_ref());
    }
}

impl DiagnosticsLogger {
    pub fn new(app_data: &Path) -> io::Result<Self> {
        Self::with_limits(app_data, MAX_LOG_BYTES, MAX_LOG_FILES)
    }

    pub fn with_limits(app_data: &Path, max_bytes: u64, max_files: usize) -> io::Result<Self> {
        if !app_data.is_absolute()
            || app_data
                .components()
                .any(|component| matches!(component, Component::ParentDir))
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "diagnostics log directory must be a clean absolute path",
            ));
        }
        if max_bytes == 0 || max_files == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "diagnostics limits must be positive",
            ));
        }
        let dir = log_dir(app_data);
        fs::create_dir_all(&dir)?;
        Ok(Self {
            log_path: dir.join(LOG_FILE_NAME),
            max_bytes,
            max_files,
            lock: Mutex::new(()),
        })
    }

    pub fn log_path(&self) -> &Path {
        &self.log_path
    }

    pub fn log(&self, level: Level, component: &str, message: &str) {
        let timestamp = OffsetDateTime::now_utc()
            .format(&Rfc3339)
            .unwrap_or_else(|_| "1970-01-01T00:00:00Z".into());
        let clean_component = sanitize_single_line(component);
        let clean_message = redact_sensitive(message);
        let line = format!(
            "{timestamp} [{}] [{clean_component}] {clean_message}\n",
            level.as_str()
        );

        let _guard = self
            .lock
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let current_size = fs::metadata(&self.log_path).map(|m| m.len()).unwrap_or(0);
        if current_size > 0 && current_size.saturating_add(line.len() as u64) > self.max_bytes {
            let _ = self.rotate_locked();
        }
        if let Ok(mut file) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.log_path)
        {
            let _ = file.write_all(line.as_bytes());
        }
    }

    fn rotate_locked(&self) -> io::Result<()> {
        if self.max_files <= 1 {
            match fs::remove_file(&self.log_path) {
                Ok(()) => return Ok(()),
                Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
                Err(error) => return Err(error),
            }
        }

        let oldest = rotated_path(&self.log_path, self.max_files - 1);
        if oldest.exists() {
            fs::remove_file(&oldest)?;
        }
        for index in (1..self.max_files - 1).rev() {
            let src = rotated_path(&self.log_path, index);
            if src.exists() {
                let dst = rotated_path(&self.log_path, index + 1);
                fs::rename(src, dst)?;
            }
        }
        if self.log_path.exists() {
            fs::rename(&self.log_path, rotated_path(&self.log_path, 1))?;
        }
        Ok(())
    }
}

fn rotated_path(base: &Path, index: usize) -> PathBuf {
    let mut name = base.as_os_str().to_os_string();
    name.push(format!(".{index}"));
    PathBuf::from(name)
}

fn sanitize_single_line(input: &str) -> String {
    input
        .chars()
        .map(|ch| if ch == '\r' || ch == '\n' { ' ' } else { ch })
        .collect()
}

fn is_word_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-'
}

fn redact_url_userinfo(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0;
    let lower = input.to_ascii_lowercase();
    while cursor < input.len() {
        let rest_lower = &lower[cursor..];
        let scheme_rel = match (rest_lower.find("https://"), rest_lower.find("http://")) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };
        let Some(rel) = scheme_rel else {
            out.push_str(&input[cursor..]);
            break;
        };
        let scheme_start = cursor + rel;
        let scheme_len = if lower[scheme_start..].starts_with("https://") {
            8
        } else {
            7
        };
        let auth_start = scheme_start + scheme_len;
        let authority_end = input[auth_start..]
            .find(|ch: char| ch == '/' || ch == '?' || ch == '#' || ch.is_whitespace())
            .map_or(input.len(), |offset| auth_start + offset);
        let authority = &input[auth_start..authority_end];
        if let Some(at_rel) = authority.rfind('@') {
            out.push_str(&input[cursor..auth_start]);
            out.push_str("[REDACTED]@");
            out.push_str(&authority[at_rel + 1..]);
        } else {
            out.push_str(&input[cursor..authority_end]);
        }
        cursor = authority_end;
    }
    out
}

fn redact_bearer_and_basic(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let lower = input.to_ascii_lowercase();
    let mut cursor = 0;
    while cursor < input.len() {
        let matched = ["bearer ", "basic "]
            .iter()
            .find(|prefix| lower[cursor..].starts_with(*prefix));
        if let Some(prefix) = matched {
            let at_boundary = cursor == 0 || !is_word_char(bytes[cursor - 1]);
            if at_boundary {
                let mut val_start = cursor + prefix.len();
                while val_start < input.len() && bytes[val_start].is_ascii_whitespace() {
                    val_start += 1;
                }
                let mut val_end = val_start;
                while val_end < input.len()
                    && !bytes[val_end].is_ascii_whitespace()
                    && !matches!(
                        bytes[val_end],
                        b'"' | b'\'' | b',' | b';' | b')' | b']' | b'}'
                    )
                {
                    val_end += 1;
                }
                if val_end > val_start {
                    out.push_str(&input[cursor..cursor + prefix.len()]);
                    out.push_str("[REDACTED]");
                    cursor = val_end;
                    continue;
                }
            }
        }
        let ch = input[cursor..].chars().next().unwrap();
        out.push(ch);
        cursor += ch.len_utf8();
    }
    out
}

fn redact_cli_flags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let lower = input.to_ascii_lowercase();
    let mut cursor = 0;
    while cursor < input.len() {
        let matched = SENSITIVE_FLAGS
            .iter()
            .find(|flag| lower[cursor..].starts_with(*flag));
        if let Some(flag) = matched {
            let after = cursor + flag.len();
            let before_ok = cursor == 0 || bytes[cursor - 1].is_ascii_whitespace();
            let sep_len = if after < input.len() && bytes[after] == b'=' {
                Some(1)
            } else if after < input.len() && bytes[after].is_ascii_whitespace() {
                Some(1)
            } else {
                None
            };
            if before_ok {
                if let Some(sep) = sep_len {
                    let mut val_start = after + sep;
                    while val_start < input.len() && bytes[val_start].is_ascii_whitespace() {
                        val_start += 1;
                    }
                    let val_end = if val_start < input.len()
                        && (bytes[val_start] == b'"' || bytes[val_start] == b'\'')
                    {
                        let quote = bytes[val_start];
                        let mut end = val_start + 1;
                        while end < input.len() && bytes[end] != quote {
                            end += 1;
                        }
                        if end < input.len() {
                            end + 1
                        } else {
                            end
                        }
                    } else {
                        let mut end = val_start;
                        while end < input.len() && !bytes[end].is_ascii_whitespace() {
                            end += 1;
                        }
                        end
                    };
                    if val_end > val_start {
                        out.push_str(&input[cursor..val_start]);
                        out.push_str("[REDACTED]");
                        cursor = val_end;
                        continue;
                    }
                }
            }
        }
        let ch = input[cursor..].chars().next().unwrap();
        out.push(ch);
        cursor += ch.len_utf8();
    }
    out
}

fn redact_key_values(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let lower = input.to_ascii_lowercase();
    let mut cursor = 0;

    while cursor < input.len() {
        let matched_key = SENSITIVE_KEYS
            .iter()
            .find(|key| lower[cursor..].starts_with(*key));
        if let Some(key) = matched_key {
            let before_ok = cursor == 0 || !is_word_char(bytes[cursor - 1]);
            let after_key = cursor + key.len();
            if before_ok && after_key < input.len() {
                // Handle JSON-style `"key": "value"` or `"key":"value"`.
                if cursor > 0 && bytes[cursor - 1] == b'"' && bytes[after_key] == b'"' {
                    let mut pos = after_key + 1;
                    while pos < input.len() && bytes[pos].is_ascii_whitespace() {
                        pos += 1;
                    }
                    if pos < input.len() && bytes[pos] == b':' {
                        pos += 1;
                        while pos < input.len() && bytes[pos].is_ascii_whitespace() {
                            pos += 1;
                        }
                        if pos < input.len() && bytes[pos] == b'"' {
                            let val_start = pos + 1;
                            let mut val_end = val_start;
                            while val_end < input.len() {
                                if bytes[val_end] == b'\\' && val_end + 1 < input.len() {
                                    val_end += 2;
                                    continue;
                                }
                                if bytes[val_end] == b'"' {
                                    break;
                                }
                                val_end += 1;
                            }
                            out.push_str(&input[cursor..val_start]);
                            out.push_str("[REDACTED]");
                            cursor = val_end;
                            continue;
                        }
                    }
                }

                // Handle `key=value` or `key: value`.
                let mut pos = after_key;
                while pos < input.len() && bytes[pos] == b' ' {
                    pos += 1;
                }
                if pos < input.len() && (bytes[pos] == b'=' || bytes[pos] == b':') {
                    let sep = bytes[pos];
                    pos += 1;
                    while pos < input.len() && bytes[pos] == b' ' {
                        pos += 1;
                    }
                    let val_start = pos;
                    let val_end = if val_start < input.len()
                        && (bytes[val_start] == b'"' || bytes[val_start] == b'\'')
                    {
                        let quote = bytes[val_start];
                        let mut end = val_start + 1;
                        while end < input.len() && bytes[end] != quote {
                            end += 1;
                        }
                        if end < input.len() {
                            end + 1
                        } else {
                            end
                        }
                    } else if sep == b':' && (*key == "cookie" || *key == "set-cookie") {
                        // Cookies can contain `;`-separated attributes up to whitespace/comma/newline.
                        let mut end = val_start;
                        while end < input.len()
                            && !bytes[end].is_ascii_whitespace()
                            && !matches!(bytes[end], b'"' | b'\'' | b',' | b')' | b']' | b'}')
                        {
                            end += 1;
                        }
                        end
                    } else {
                        let mut end = val_start;
                        while end < input.len()
                            && !bytes[end].is_ascii_whitespace()
                            && !matches!(
                                bytes[end],
                                b'&' | b';' | b',' | b'"' | b'\'' | b')' | b']' | b'}' | b'#'
                            )
                        {
                            end += 1;
                        }
                        end
                    };
                    if val_end > val_start {
                        out.push_str(&input[cursor..val_start]);
                        out.push_str("[REDACTED]");
                        cursor = val_end;
                        continue;
                    }
                }
            }
        }
        let ch = input[cursor..].chars().next().unwrap();
        out.push(ch);
        cursor += ch.len_utf8();
    }

    out
}

pub fn redact_sensitive(input: &str) -> String {
    let single_line = sanitize_single_line(input);
    let step1 = redact_url_userinfo(&single_line);
    let step2 = redact_bearer_and_basic(&step1);
    let step3 = redact_cli_flags(&step2);
    let redacted = redact_key_values(&step3);

    if redacted.chars().count() <= MAX_MESSAGE_CHARS {
        return redacted;
    }
    let truncated: String = redacted.chars().take(MAX_MESSAGE_CHARS).collect();
    format!("{truncated}...[truncated]")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!("zownload-diag-{tag}-{}", uuid::Uuid::new_v4()))
    }

    #[test]
    fn creates_log_file_under_app_data_logs_and_rejects_relative_or_traversal_paths() {
        assert_eq!(MAX_LOG_BYTES, 2 * 1024 * 1024);
        assert_eq!(MAX_LOG_FILES, 3);

        let relative = Path::new("relative/app_data");
        assert!(DiagnosticsLogger::new(relative).is_err());

        let root = temp_root("paths");
        let traversal = root.join("sub").join("..");
        assert!(DiagnosticsLogger::new(&traversal).is_err());

        let logger = DiagnosticsLogger::new(&root).unwrap();
        logger.log(Level::Info, "startup", "engine ready");

        let expected = root.join("logs").join("zownload.log");
        assert_eq!(logger.log_path(), expected.as_path());
        let content = fs::read_to_string(&expected).unwrap();
        assert!(content.contains("[INFO] [startup] engine ready"));

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn rotates_and_caps_at_three_files() {
        let root = temp_root("rotate");
        let max_bytes = 160;
        let logger = DiagnosticsLogger::with_limits(&root, max_bytes, MAX_LOG_FILES).unwrap();

        for i in 0..18 {
            logger.log(
                Level::Warn,
                "queue",
                &format!("entry-{i:02} padding-text-for-rotation-check-0123456789"),
            );
        }

        let dir = log_dir(&root);
        let active = dir.join("zownload.log");
        let r1 = dir.join("zownload.log.1");
        let r2 = dir.join("zownload.log.2");
        let r3 = dir.join("zownload.log.3");

        assert!(active.is_file());
        assert!(r1.is_file());
        assert!(r2.is_file());
        assert!(!r3.exists(), "rotation must cap at 3 files total");

        for file in [&active, &r1, &r2] {
            assert!(
                fs::metadata(file).unwrap().len() <= max_bytes,
                "{} exceeded byte limit",
                file.display()
            );
        }
        assert!(fs::read_to_string(&active).unwrap().contains("entry-17"));

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn redacts_tokens_passwords_cookies_headers_url_userinfo_and_newlines() {
        let root = temp_root("redact");
        let logger = DiagnosticsLogger::new(&root).unwrap();

        let raw = concat!(
            "request failed for https://alice:s3cr3t@example.com/watch?v=1&token=xyz789&api_key=k123\r\n",
            "Authorization: Bearer super_secret_jwt\n",
            "Proxy: Basic dXNlcjpwYXNz\n",
            "Cookie: sid=999\n",
            "{\"password\":\"p1\",\"refresh_token\": \"rt2\"}\n",
            "yt-dlp --cookies /tmp/cookies.txt --password hunter2"
        );

        logger.log(Level::Error, "engine", raw);
        let content = fs::read_to_string(logger.log_path()).unwrap();

        assert_eq!(
            content.lines().count(),
            1,
            "log entry must stay single-line"
        );
        for leaked in [
            "alice",
            "s3cr3t",
            "xyz789",
            "k123",
            "super_secret_jwt",
            "dXNlcjpwYXNz",
            "sid=999",
            "\"p1\"",
            "\"rt2\"",
            "/tmp/cookies.txt",
            "hunter2",
        ] {
            assert!(
                !content.contains(leaked),
                "sensitive fragment `{leaked}` leaked into log: {content}"
            );
        }
        assert!(content.contains("https://[REDACTED]@example.com/watch?v=1"));
        assert!(content.contains("[REDACTED]"));

        let _ = fs::remove_dir_all(root);
    }
}
