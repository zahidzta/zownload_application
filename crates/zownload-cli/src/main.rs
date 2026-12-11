// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

mod args;
mod engine_manager;
mod engine_resolve;
mod progress;
mod prompt;
mod runner;

use args::CliArgs;
use clap::Parser;
use runner::CliError;
use std::{
    process,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};

fn main() {
    let args = CliArgs::parse();
    let cancel = Arc::new(AtomicBool::new(false));
    let signal_flag = Arc::clone(&cancel);
    let _ = ctrlc::set_handler(move || {
        signal_flag.store(true, Ordering::SeqCst);
    });

    match runner::run(args, cancel) {
        Ok(()) => {}
        Err(CliError::Cancelled) => {
            eprintln!("Cancelled.");
            process::exit(130);
        }
        Err(CliError::Message(message)) => {
            eprintln!("Error: {message}");
            process::exit(1);
        }
    }
}
