<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<!-- SPDX-FileCopyrightText: 2026 zahidzta -->

# Gate 6A-03 Evidence — Local Rotating Diagnostics, Strict CSP, and Zero Telemetry (`NFR-11`)

## Summary of Changes

1. **Local-only rotating diagnostics (`src-tauri/src/diagnostics.rs`):**
   - Stores logs strictly on-device under `<app_data>/logs/zownload.log` (`LOG_DIR_NAME = "logs"`, `LOG_FILE_NAME = "zownload.log"`).
   - Enforces path safety (rejects relative paths and `..` parent-directory traversal).
   - Caps log storage at `2 MiB` per file (`MAX_LOG_BYTES = 2 * 1024 * 1024`) across at most `3` files (`MAX_LOG_FILES = 3`: `zownload.log`, `zownload.log.1`, `zownload.log.2`), deleting older rotated files deterministically.
   - Redacts sensitive fields before writing to disk: URL userinfo (`http(s)://user:pass@...`), `Bearer`/`Basic` tokens, sensitive headers/query/JSON key-values (`authorization`, `cookie`, `token`, `api_key`, `secret`, `password`, etc.), sensitive CLI flags (`--cookies`, `--password`, etc.), and CR/LF line-injection characters.
   - Wired initialization in `src-tauri/src/lib.rs` and replaced production `eprintln!` calls in `src-tauri/src/lib.rs`, `src-tauri/src/commands/mod.rs`, `src-tauri/src/engine/queue.rs`, `src-tauri/src/engine/android.rs`, and `src-tauri/src/engine/android_queue.rs`.
2. **Strict Content Security Policy (`src-tauri/tauri.conf.json`):**
   - Replaced `"csp": null` with:
     `default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' https: data: blob: asset: http://asset.localhost; font-src 'self'; connect-src ipc: http://ipc.localhost https://ipc.localhost; object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors 'none'`
   - Allows Tauri v2 IPC across desktop WebViews and Android WebView, permits HTTPS/local thumbnails, and blocks remote scripts, `unsafe-eval`, wildcards, plugins, and external WebView `fetch`/XHR/WebSocket connections.
3. **Zero-telemetry audit (`scripts/gate-6a/verify.ps1 -Case diagnostics`):**
   - Scans JS/TS, Rust, Gradle, and Kotlin sources for banned analytics/telemetry SDKs and verifies `src/` contains no `fetch`, `XMLHttpRequest`, `WebSocket`, or `EventSource` calls, while preview thumbnails preserve `referrerPolicy="no-referrer"`.

## Verification (`V2`)

- Command: `powershell -NoProfile -File scripts/gate-6a/verify.ps1 -Case diagnostics`
- `cargo fmt --check --manifest-path src-tauri/Cargo.toml`: passed.
- `cargo test --manifest-path src-tauri/Cargo.toml diagnostics::tests`: 3 passed (`creates_log_file_under_app_data_logs_and_rejects_relative_or_traversal_paths`, `rotates_and_caps_at_three_files`, `redacts_tokens_passwords_cookies_headers_url_userinfo_and_newlines`).
- `cargo test --manifest-path src-tauri/Cargo.toml`: all unit and integration suites passed.
- `cargo check --manifest-path src-tauri/Cargo.toml --target aarch64-linux-android`: passed.
- `npm run build`, CSP validation, and static zero-telemetry audit: passed.
