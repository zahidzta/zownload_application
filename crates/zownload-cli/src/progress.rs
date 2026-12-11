// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

use indicatif::{ProgressBar, ProgressStyle};
use std::{sync::Mutex, time::Duration};
use zownload_core::engine::single::Observation;

pub struct AnalysisSpinner {
    bar: ProgressBar,
}

impl AnalysisSpinner {
    pub fn start(message: &str) -> Self {
        let bar = ProgressBar::new_spinner();
        let style = ProgressStyle::with_template("{spinner} {msg}")
            .unwrap_or_else(|_| ProgressStyle::default_spinner())
            .tick_strings(&["-", "\\", "|", "/"]);
        bar.set_style(style);
        bar.set_message(message.to_owned());
        bar.enable_steady_tick(Duration::from_millis(120));
        Self { bar }
    }

    pub fn finish(self) {
        self.bar.finish_and_clear();
    }
}

pub struct FileDownloadBar {
    bar: ProgressBar,
}

impl FileDownloadBar {
    pub fn new(label: &str, total: Option<u64>) -> Self {
        let bar = match total {
            Some(len) if len > 0 => {
                let pb = ProgressBar::new(len);
                let style = ProgressStyle::with_template(
                    "{msg} [{bar:25}] {percent:>3}% {bytes}/{total_bytes}",
                )
                .unwrap_or_else(|_| ProgressStyle::default_bar())
                .progress_chars("=> ");
                pb.set_style(style);
                pb
            }
            _ => {
                let pb = ProgressBar::new_spinner();
                let style = ProgressStyle::with_template("{msg} {bytes}")
                    .unwrap_or_else(|_| ProgressStyle::default_spinner());
                pb.set_style(style);
                pb
            }
        };
        bar.set_message(label.to_owned());
        Self { bar }
    }

    pub fn set_position(&self, pos: u64) {
        self.bar.set_position(pos);
    }

    pub fn finish(&self) {
        self.bar.finish_and_clear();
    }
}

pub struct DownloadProgress {
    state: Mutex<ProgressState>,
}

struct ProgressState {
    bar: ProgressBar,
    known_total: bool,
    title_shown: bool,
    post_processing: bool,
}

impl DownloadProgress {
    pub fn new() -> Self {
        let bar = ProgressBar::new(100);
        bar.set_style(percent_style());
        Self {
            state: Mutex::new(ProgressState {
                bar,
                known_total: false,
                title_shown: false,
                post_processing: false,
            }),
        }
    }

    pub fn observe(&self, observation: Observation) {
        let Ok(mut guard) = self.state.lock() else {
            return;
        };
        match observation {
            Observation::Title(title) => {
                if !guard.title_shown && !title.trim().is_empty() {
                    guard.title_shown = true;
                    guard.bar.println(title);
                }
            }
            Observation::Downloaded {
                bytes,
                total,
                percent,
            } => {
                if total > 0 {
                    if !guard.known_total {
                        guard.known_total = true;
                        guard.bar.set_style(bytes_style());
                    }
                    guard.bar.set_length(total);
                    guard.bar.set_position(bytes.min(total));
                } else {
                    if guard.known_total {
                        guard.known_total = false;
                        guard.bar.set_style(percent_style());
                    }
                    guard.bar.set_length(100);
                    let scaled = percent.clamp(0.0, 100.0).round() as u64;
                    guard.bar.set_position(scaled);
                }
            }
            Observation::PostProcessing => {
                if !guard.post_processing {
                    guard.post_processing = true;
                    let style = ProgressStyle::with_template("{spinner} {msg}")
                        .unwrap_or_else(|_| ProgressStyle::default_spinner())
                        .tick_strings(&["-", "\\", "|", "/"]);
                    guard.bar.set_style(style);
                    guard.bar.set_message("Processing...");
                    guard.bar.enable_steady_tick(Duration::from_millis(120));
                }
            }
        }
    }

    pub fn finish(&self) {
        if let Ok(guard) = self.state.lock() {
            guard.bar.finish_and_clear();
        }
    }
}

fn bytes_style() -> ProgressStyle {
    ProgressStyle::with_template("[{bar:30}] {percent:>3}% {bytes}/{total_bytes}")
        .unwrap_or_else(|_| ProgressStyle::default_bar())
        .progress_chars("=> ")
}

fn percent_style() -> ProgressStyle {
    ProgressStyle::with_template("[{bar:30}] {percent:>3}%")
        .unwrap_or_else(|_| ProgressStyle::default_bar())
        .progress_chars("=> ")
}
