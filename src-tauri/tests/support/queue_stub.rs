// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

//! Deterministic yt-dlp stand-in for the Windows queue integration test.
use std::{
    env,
    fs::{self, OpenOptions},
    io::{self, Write},
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("-nostdin") {
        // The MP4 finishing pass copies streams and updates tags. The queue
        // lifecycle test only needs its output file, so copy the stub media.
        let input = &args[args.iter().position(|arg| arg == "-i").unwrap() + 1];
        fs::copy(input, args.last().unwrap()).unwrap();
        return;
    }
    if args.contains(&"--flat-playlist".into()) {
        assert_eq!(args[args.len() - 2], "--");
        let url = args.last().unwrap();
        let names: &[&str] = if url.ends_with("all-failed") {
            &["fail", "fail2"]
        } else if url.ends_with("duplicates") {
            &["first", "first"]
        } else if url.ends_with("fatal") {
            &["first", "diskfull", "second"]
        } else if url.ends_with("mixed") {
            &["first", "fail", "second"]
        } else {
            &["first", "second"]
        };
        let entries = names.iter().map(|name| format!("{{\"title\":\"{name}\",\"webpage_url\":\"https://example.com/entry/{name}\"}}")).collect::<Vec<_>>().join(",");
        println!("{{\"_type\":\"playlist\",\"title\":\"Playlist\",\"entries\":[{entries}]}}");
        return;
    }
    assert!(args.contains(&"--no-playlist".into()));
    let url = if let Some(pos) = args.iter().position(|arg| arg == "--load-info-json") {
        let info = fs::read_to_string(&args[pos + 1]).unwrap();
        let marker = "\"webpage_url\":\"";
        info.split(marker)
            .nth(1)
            .and_then(|rest| rest.split('"').next())
            .unwrap_or("https://example.com/cached")
            .to_owned()
    } else {
        args.last().unwrap().clone()
    };
    let id = url.rsplit('/').next().unwrap();
    if args.contains(&"--dump-single-json".into()) {
        println!("{{\"id\":\"{id}\",\"title\":\"{id}\",\"ext\":\"mp4\",\"formats\":[{{\"ext\":\"mp4\",\"height\":240,\"vcodec\":\"h264\"}}]}}");
        return;
    }
    if id == "diskfull" {
        eprintln!("ERROR: No space left on device");
        std::process::exit(1);
    }
    if id.starts_with("fail") {
        eprintln!("ERROR: simulated source failure");
        std::process::exit(4);
    }
    let output = PathBuf::from(&args[args.iter().position(|arg| arg == "-o").unwrap() + 1].replace("%(ext)s", "mp4"));
    if args.iter().any(|arg| arg == "--write-info-json") {
        let info_path = output.parent().unwrap().join("source.info.json");
        fs::write(
            info_path,
            format!("{{\"id\":\"{id}\",\"title\":\"{id}\",\"ext\":\"mp4\",\"height\":240,\"formats\":[{{\"ext\":\"mp4\",\"height\":240,\"vcodec\":\"h264\"}}]}}"),
        )
        .unwrap();
    }
    let partial = output.with_extension("mp4.part");
    let offset = partial.metadata().map(|file| file.len()).unwrap_or(0);
    if offset == 0 {
        fs::write(&partial, b"1234567890").unwrap();
        println!("ZP1|{id}|downloading|10|20");
        io::stdout().flush().unwrap();
        if id == "hold-for-pause" {
            // Keep the pause/resume integration test deterministic even on a
            // busy runner. The test's supervisor should stop this process.
            let deadline = Instant::now() + Duration::from_secs(15);
            while Instant::now() < deadline {
                thread::sleep(Duration::from_millis(20));
            }
            panic!("pause test did not stop the held download");
        }
        thread::sleep(Duration::from_millis(700));
    } else {
        assert_eq!(offset, 10, "resume must see the saved byte offset");
    }
    let total = env::var("ZOWNLOAD_QUEUE_STUB_BYTES")
        .ok().and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(20).clamp(20, 8 * 1024 * 1024);
    let tail = vec![b'a'; total - 10];
    OpenOptions::new().append(true).open(&partial).unwrap().write_all(&tail).unwrap();
    println!("ZP1|{id}|finished|20|20");
    println!("ZP2|Metadata|started");
    io::stdout().flush().unwrap();
    fs::rename(partial, output).unwrap();
}
