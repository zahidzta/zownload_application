// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

//! Navigation guard and allowlisted system-browser handoff for FR-62 developer links.

use tauri::{
    plugin::{Builder, TauriPlugin},
    Runtime,
};

pub(crate) const AUTHOR_GITHUB_URL: &str = "https://github.com/zahidzta";
pub(crate) const REPOSITORY_URL: &str = "https://github.com/zahidzta/zownload_application";

pub(crate) fn is_allowed_developer_url(raw: &str) -> bool {
    matches!(raw, AUTHOR_GITHUB_URL | REPOSITORY_URL)
}

pub(crate) fn should_allow_webview_navigation(url: &url::Url) -> bool {
    if matches!(url.scheme(), "tauri" | "asset" | "about") {
        return true;
    }
    if matches!(url.host_str(), Some("tauri.localhost" | "asset.localhost")) {
        return true;
    }
    #[cfg(debug_assertions)]
    if matches!(url.host_str(), Some("localhost" | "127.0.0.1")) {
        return true;
    }
    false
}

#[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
pub(crate) fn open_in_system_browser(raw: &str) -> Result<(), String> {
    use std::process::{Command, Stdio};

    if !is_allowed_developer_url(raw) {
        return Err("external URL is outside the developer allowlist".into());
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        Command::new("rundll32.exe")
            .args(["url.dll,FileProtocolHandler", raw])
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| format!("could not launch system browser: {error}"))?;
    }

    #[cfg(target_os = "linux")]
    {
        Command::new("xdg-open")
            .arg(raw)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| format!("could not launch system browser: {error}"))?;
    }

    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(raw)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| format!("could not launch system browser: {error}"))?;
    }

    Ok(())
}

pub(crate) fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("external_links")
        .on_navigation(|webview, url| {
            if should_allow_webview_navigation(url) {
                return true;
            }
            let target = url.as_str().to_owned();
            if is_allowed_developer_url(&target) {
                #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
                if let Err(error) = open_in_system_browser(&target) {
                    crate::diagnostics::log_warn(
                        "external-links",
                        format!("could not open developer link: {error}"),
                    );
                }
                #[cfg(target_os = "android")]
                {
                    use tauri::Manager;
                    if let Some(engine) = webview
                        .app_handle()
                        .try_state::<std::sync::Arc<crate::engine::AndroidEngine<R>>>()
                    {
                        let engine = std::sync::Arc::clone(engine.inner());
                        std::thread::spawn(move || {
                            if let Err(error) = engine.open_external_url(&target) {
                                crate::diagnostics::log_warn(
                                    "external-links",
                                    format!(
                                        "could not open developer link on Android: {:?}",
                                        error.detail
                                    ),
                                );
                            }
                        });
                    }
                }
                #[cfg(not(target_os = "android"))]
                let _ = webview;
            } else {
                let _ = webview;
            }
            false
        })
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allowlists_only_exact_developer_urls() {
        assert!(is_allowed_developer_url(AUTHOR_GITHUB_URL));
        assert!(is_allowed_developer_url(REPOSITORY_URL));

        assert!(!is_allowed_developer_url("http://github.com/zahidzta"));
        assert!(!is_allowed_developer_url("https://github.com/zahidzta/"));
        assert!(!is_allowed_developer_url(
            "https://github.com/zahidzta?tab=repositories"
        ));
        assert!(!is_allowed_developer_url(
            "https://github.com/zahidzta/zownload_application#readme"
        ));
        assert!(!is_allowed_developer_url(
            "https://github.com/zahidzta/other_repo"
        ));
        assert!(!is_allowed_developer_url("https://example.com/"));
    }

    #[test]
    fn permits_only_app_origins_inside_webview() {
        assert!(should_allow_webview_navigation(
            &url::Url::parse("tauri://localhost/index.html").unwrap()
        ));
        assert!(should_allow_webview_navigation(
            &url::Url::parse("http://tauri.localhost/").unwrap()
        ));
        assert!(should_allow_webview_navigation(
            &url::Url::parse("https://tauri.localhost/").unwrap()
        ));
        assert!(should_allow_webview_navigation(
            &url::Url::parse("asset://localhost/icon.png").unwrap()
        ));
        assert!(should_allow_webview_navigation(
            &url::Url::parse("about:blank").unwrap()
        ));
        assert!(!should_allow_webview_navigation(
            &url::Url::parse(AUTHOR_GITHUB_URL).unwrap()
        ));
        assert!(!should_allow_webview_navigation(
            &url::Url::parse("https://example.com/").unwrap()
        ));
    }
}
