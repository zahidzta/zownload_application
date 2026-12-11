// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

//! Site-specific metadata and media fallbacks when upstream yt-dlp web clients
//! require login or fail without browser impersonation.

use reqwest::blocking::Client;
use serde::Deserialize;
use serde_json::Value;
use std::{io::Read, time::Duration};
use url::Url;

const CHROME_UA: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/136.0.0.0 Safari/537.36";
const MAX_MEDIAEMBED_BYTES: usize = 512 * 1024;
const MAX_OEMBED_BYTES: usize = 64 * 1024;
const MAX_MPD_BYTES: usize = 256 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FallbackTarget {
    pub url: String,
    pub referer: Option<String>,
    pub title: Option<String>,
    pub author: Option<String>,
    pub thumbnail: Option<String>,
    pub duration_sec: Option<f64>,
    pub extractor_key: Option<String>,
    pub id: Option<String>,
}

fn host_matches(url: &Url, domain: &str) -> bool {
    let Some(host) = url.host_str() else {
        return false;
    };
    let host = host.to_ascii_lowercase();
    host == domain || host.ends_with(&format!(".{domain}"))
}

pub(crate) fn is_tiktok_url(url: &Url) -> bool {
    host_matches(url, "tiktok.com")
}

pub(crate) fn is_vimeo_url(url: &Url) -> bool {
    let Some(host) = url.host_str() else {
        return false;
    };
    matches!(
        host.to_ascii_lowercase().as_str(),
        "vimeo.com" | "www.vimeo.com"
    )
}

pub(crate) fn is_reddit_url(url: &Url) -> bool {
    host_matches(url, "reddit.com") || host_matches(url, "redd.it")
}

fn extract_vimeo_id_from_stderr(stderr_text: &str) -> Option<String> {
    let marker = "[vimeo]";
    for line in stderr_text.lines() {
        let Some(pos) = line.find(marker) else {
            continue;
        };
        let rest = line[pos + marker.len()..].trim_start();
        let digits: String = rest.chars().take_while(|ch| ch.is_ascii_digit()).collect();
        if (5..=20).contains(&digits.len()) && rest[digits.len()..].starts_with(':') {
            return Some(digits);
        }
    }
    None
}

fn extract_vimeo_id_from_url(url: &Url) -> Option<String> {
    url.path_segments()?.find_map(|segment| {
        if (5..=20).contains(&segment.len()) && segment.bytes().all(|b| b.is_ascii_digit()) {
            Some(segment.to_owned())
        } else {
            None
        }
    })
}

pub(crate) fn resolve_vimeo_embed(input_url: &Url, stderr: &[u8]) -> Option<FallbackTarget> {
    if !is_vimeo_url(input_url) {
        return None;
    }
    let stderr_text = String::from_utf8_lossy(stderr);
    let lowered = stderr_text.to_ascii_lowercase();
    if !lowered.contains("the web client only works when logged-in") {
        return None;
    }
    let id = extract_vimeo_id_from_stderr(&stderr_text)
        .or_else(|| extract_vimeo_id_from_url(input_url))?;
    Some(FallbackTarget {
        url: format!("https://player.vimeo.com/video/{id}"),
        referer: Some("https://vimeo.com/".into()),
        title: None,
        author: None,
        thumbnail: None,
        duration_sec: None,
        extractor_key: Some("Vimeo".into()),
        id: Some(id),
    })
}

fn extract_reddit_id_from_stderr(stderr_text: &str) -> Option<String> {
    let marker = "[Reddit]";
    for line in stderr_text.lines() {
        let Some(pos) = line.find(marker) else {
            continue;
        };
        let rest = line[pos + marker.len()..].trim_start();
        let token: String = rest
            .chars()
            .take_while(|ch| ch.is_ascii_alphanumeric())
            .collect();
        if (5..=12).contains(&token.len()) && rest[token.len()..].starts_with(':') {
            return Some(token);
        }
    }
    None
}

fn extract_reddit_id_from_url(url: &Url) -> Option<String> {
    let mut segments = url.path_segments()?;
    while let Some(seg) = segments.next() {
        if seg == "comments" {
            if let Some(id) = segments.next() {
                if (5..=12).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric()) {
                    return Some(id.to_owned());
                }
            }
        }
    }
    if url
        .host_str()
        .is_some_and(|h| h.eq_ignore_ascii_case("redd.it"))
    {
        if let Some(id) = url.path_segments().and_then(|mut s| s.next()) {
            if (5..=12).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric()) {
                return Some(id.to_owned());
            }
        }
    }
    None
}

fn build_http_client() -> Option<Client> {
    Client::builder()
        .timeout(Duration::from_secs(15))
        .user_agent(CHROME_UA)
        .build()
        .ok()
}

fn fetch_bounded(client: &Client, url: &str, max_bytes: usize) -> Option<Vec<u8>> {
    let resp = client.get(url).send().ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let mut buf = Vec::with_capacity(max_bytes.min(32 * 1024));
    let mut reader = resp.take((max_bytes + 1) as u64);
    reader.read_to_end(&mut buf).ok()?;
    if buf.len() > max_bytes {
        buf.truncate(max_bytes);
    }
    Some(buf)
}

fn unescape_html_amp(raw: &str) -> String {
    raw.replace("&amp;", "&")
}

fn extract_vreddit_manifest_url(html: &str) -> Option<String> {
    extract_vreddit_matching(html, "DASHPlaylist.mpd")
        .or_else(|| extract_vreddit_matching(html, "HLSPlaylist.m3u8"))
}

fn extract_vreddit_matching(html: &str, marker: &str) -> Option<String> {
    let prefix = "https://v.redd.it/";
    let mut search_start = 0;
    while let Some(rel) = html[search_start..].find(prefix) {
        let abs = search_start + rel;
        let end = html[abs..]
            .find(|ch: char| {
                matches!(ch, '"' | '\'' | '<' | '>' | '\\') || ch.is_ascii_whitespace()
            })
            .map_or(html.len(), |offset| abs + offset);
        let candidate = &html[abs..end];
        if candidate.contains(marker) {
            return Some(unescape_html_amp(candidate));
        }
        search_start = end;
    }
    None
}

#[derive(Deserialize)]
struct RedditOembed {
    title: Option<String>,
    author_name: Option<String>,
    html: Option<String>,
}

fn extract_canonical_reddit_path(oembed_html: &str, post_id: &str) -> Option<String> {
    let prefix = "https://www.reddit.com";
    let needle = format!("/comments/{post_id}/");
    let mut start = 0;
    while let Some(rel) = oembed_html[start..].find(prefix) {
        let abs = start + rel + prefix.len();
        let end = oembed_html[abs..]
            .find(|ch: char| matches!(ch, '"' | '\'' | '<' | '>') || ch.is_ascii_whitespace())
            .map_or(oembed_html.len(), |offset| abs + offset);
        let path = &oembed_html[abs..end];
        if path.contains(&needle) {
            return Some(path.to_owned());
        }
        start = end;
    }
    None
}

fn extract_poster_url(embed_html: &str) -> Option<String> {
    let marker = "poster=\"";
    let pos = embed_html.find(marker)?;
    let rest = &embed_html[pos + marker.len()..];
    let end = rest.find('"')?;
    let candidate = unescape_html_amp(rest[..end].trim());
    if candidate.starts_with("https://") || candidate.starts_with("http://") {
        Some(candidate)
    } else {
        None
    }
}

pub(crate) fn parse_iso8601_duration(value: &str) -> Option<f64> {
    let body = value.trim().strip_prefix("PT")?;
    if body.is_empty() {
        return None;
    }
    let mut total = 0.0_f64;
    let mut num_start = 0;
    let mut matched_any = false;
    for (idx, ch) in body.char_indices() {
        if ch.is_ascii_digit() || ch == '.' {
            continue;
        }
        let amount = body[num_start..idx].parse::<f64>().ok()?;
        match ch {
            'H' => total += amount * 3600.0,
            'M' => total += amount * 60.0,
            'S' => total += amount,
            _ => return None,
        }
        matched_any = true;
        num_start = idx + ch.len_utf8();
    }
    if !matched_any || num_start != body.len() || !total.is_finite() || total <= 0.0 {
        return None;
    }
    Some(total)
}

fn extract_mpd_duration(mpd_xml: &str) -> Option<f64> {
    let marker = "mediaPresentationDuration=\"";
    let pos = mpd_xml.find(marker)?;
    let rest = &mpd_xml[pos + marker.len()..];
    let end = rest.find('"')?;
    parse_iso8601_duration(&rest[..end])
}

fn extract_reddit_subreddit_from_url(url: &Url) -> Option<String> {
    let mut segments = url.path_segments()?;
    while let Some(seg) = segments.next() {
        if seg == "r" {
            if let Some(sub) = segments.next() {
                if !sub.is_empty()
                    && sub.len() <= 64
                    && sub.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                {
                    return Some(sub.to_owned());
                }
            }
        }
    }
    None
}

fn resolve_reddit_shortlink(
    client: &Client,
    input_url: &Url,
) -> Option<(Option<String>, Option<String>)> {
    let resp = client.get(input_url.as_str()).send().ok()?;
    let final_url = resp.url();
    Some((
        extract_reddit_id_from_url(final_url),
        extract_reddit_subreddit_from_url(final_url),
    ))
}

pub(crate) fn resolve_reddit_media(input_url: &Url, stderr: &[u8]) -> Option<FallbackTarget> {
    if !is_reddit_url(input_url) {
        return None;
    }
    let stderr_text = String::from_utf8_lossy(stderr);
    let lowered = stderr_text.to_ascii_lowercase();
    if !lowered.contains("account authentication is required")
        && !lowered.contains("http error 403")
    {
        return None;
    }
    let client = build_http_client()?;
    let mut subreddit = extract_reddit_subreddit_from_url(input_url);
    let mut post_id = extract_reddit_id_from_stderr(&stderr_text)
        .or_else(|| extract_reddit_id_from_url(input_url));
    if post_id.is_none() || subreddit.is_none() {
        if let Some((resolved_id, resolved_sub)) = resolve_reddit_shortlink(&client, input_url) {
            if post_id.is_none() {
                post_id = resolved_id;
            }
            if subreddit.is_none() {
                subreddit = resolved_sub;
            }
        }
    }
    let post_id = post_id?;

    let mediaembed_url = format!("https://www.reddit.com/mediaembed/{post_id}");
    let mediaembed_bytes = fetch_bounded(&client, &mediaembed_url, MAX_MEDIAEMBED_BYTES)?;
    let mediaembed_html = String::from_utf8_lossy(&mediaembed_bytes);
    let manifest_url = extract_vreddit_manifest_url(&mediaembed_html)?;

    let oembed_target_url = if let Some(sub) = subreddit.as_deref() {
        format!("https://www.reddit.com/r/{sub}/comments/{post_id}/")
    } else {
        format!("https://www.reddit.com/comments/{post_id}/")
    };
    let oembed_url = format!("https://www.reddit.com/oembed?url={oembed_target_url}");
    let oembed = fetch_bounded(&client, &oembed_url, MAX_OEMBED_BYTES)
        .and_then(|bytes| serde_json::from_slice::<RedditOembed>(&bytes).ok());

    let title = oembed
        .as_ref()
        .and_then(|o| o.title.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let author = oembed
        .as_ref()
        .and_then(|o| o.author_name.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let canonical_path = oembed
        .as_ref()
        .and_then(|o| o.html.as_deref())
        .and_then(|html| extract_canonical_reddit_path(html, &post_id));

    let embed_url = if let Some(path) = canonical_path {
        format!("https://embed.reddit.com{path}")
    } else if let Some(sub) = subreddit.as_deref() {
        format!("https://embed.reddit.com/r/{sub}/comments/{post_id}/")
    } else {
        format!("https://embed.reddit.com/comments/{post_id}/")
    };
    let thumbnail = fetch_bounded(&client, &embed_url, MAX_MEDIAEMBED_BYTES)
        .and_then(|bytes| extract_poster_url(&String::from_utf8_lossy(&bytes)));

    let duration_sec = if manifest_url.contains("DASHPlaylist.mpd") {
        fetch_bounded(&client, &manifest_url, MAX_MPD_BYTES)
            .and_then(|bytes| extract_mpd_duration(&String::from_utf8_lossy(&bytes)))
    } else {
        None
    };

    Some(FallbackTarget {
        url: manifest_url,
        referer: None,
        title,
        author,
        thumbnail,
        duration_sec,
        extractor_key: Some("Reddit".into()),
        id: Some(post_id),
    })
}

pub(crate) fn resolve_fallback(input_url: &Url, stderr: &[u8]) -> Option<FallbackTarget> {
    resolve_vimeo_embed(input_url, stderr).or_else(|| resolve_reddit_media(input_url, stderr))
}

pub(crate) fn patch_analysis_json(bytes: &[u8], target: &FallbackTarget) -> Vec<u8> {
    let Ok(mut value) = serde_json::from_slice::<Value>(bytes) else {
        return bytes.to_vec();
    };
    let Some(obj) = value.as_object_mut() else {
        return bytes.to_vec();
    };
    if let Some(id) = &target.id {
        obj.insert("id".into(), Value::String(id.clone()));
    }
    if let Some(title) = &target.title {
        obj.insert("title".into(), Value::String(title.clone()));
    }
    if let Some(author) = &target.author {
        obj.insert("uploader".into(), Value::String(author.clone()));
    }
    if let Some(thumbnail) = &target.thumbnail {
        obj.insert("thumbnail".into(), Value::String(thumbnail.clone()));
    }
    if let Some(duration) = target.duration_sec {
        if let Some(number) = serde_json::Number::from_f64(duration) {
            obj.insert("duration".into(), Value::Number(number));
        }
    }
    if let Some(extractor_key) = &target.extractor_key {
        obj.insert("extractor_key".into(), Value::String(extractor_key.clone()));
    }
    serde_json::to_vec(&value).unwrap_or_else(|_| bytes.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn site_host_matchers_recognize_variants() {
        for url in [
            "https://www.tiktok.com/@user/video/123",
            "https://vm.tiktok.com/ZM123/",
            "https://tiktok.com/@user/video/123",
        ] {
            assert!(is_tiktok_url(&Url::parse(url).unwrap()), "{url}");
        }
        assert!(!is_tiktok_url(
            &Url::parse("https://nottiktok.com/1").unwrap()
        ));

        for url in [
            "https://vimeo.com/freewill/jazzinfernal",
            "https://www.vimeo.com/1246752032",
        ] {
            assert!(is_vimeo_url(&Url::parse(url).unwrap()), "{url}");
        }
        assert!(!is_vimeo_url(
            &Url::parse("https://player.vimeo.com/video/1246752032").unwrap()
        ));

        for url in [
            "https://www.reddit.com/r/WhoFeedsWhoHere/s/FbdVxfrhpm",
            "https://old.reddit.com/r/test/comments/1wey3kx/",
            "https://redd.it/1wey3kx",
        ] {
            assert!(is_reddit_url(&Url::parse(url).unwrap()), "{url}");
        }
        assert!(!is_reddit_url(
            &Url::parse("https://example.com/1").unwrap()
        ));
    }

    #[test]
    fn vimeo_embed_resolves_from_vanity_url_and_login_error() {
        let url =
            Url::parse("https://vimeo.com/freewill/jazzinfernal?share=copy&fl=cl&fe=ci").unwrap();
        let stderr =
            b"ERROR: [vimeo] 1246752032: The web client only works when logged-in. Use --cookies";
        let target = resolve_vimeo_embed(&url, stderr).expect("vimeo fallback");
        assert_eq!(target.url, "https://player.vimeo.com/video/1246752032");
        assert_eq!(target.referer.as_deref(), Some("https://vimeo.com/"));
        assert_eq!(target.id.as_deref(), Some("1246752032"));
        assert_eq!(target.extractor_key.as_deref(), Some("Vimeo"));
        assert!(target.title.is_none());

        let unrelated = b"ERROR: [vimeo] 1246752032: Video not found";
        assert!(resolve_vimeo_embed(&url, unrelated).is_none());
    }

    #[test]
    fn reddit_id_and_mediaembed_and_mpd_parsers_work() {
        let stderr = "WARNING: [Reddit] Session request failed: HTTP Error 403: Blocked\nERROR: [Reddit] 1wey3kx: Account authentication is required.";
        assert_eq!(
            extract_reddit_id_from_stderr(stderr).as_deref(),
            Some("1wey3kx")
        );
        assert_eq!(
            extract_reddit_id_from_url(
                &Url::parse("https://www.reddit.com/r/WhoFeedsWhoHere/comments/1wey3kx/slug/")
                    .unwrap()
            )
            .as_deref(),
            Some("1wey3kx")
        );

        let html = r#"
          <video src="https://v.redd.it/zm3d8lt9w7ph1/HLSPlaylist.m3u8?a=1&amp;v=1">
          <source src="https://v.redd.it/zm3d8lt9w7ph1/DASHPlaylist.mpd?a=2&amp;v=1&amp;f=sd">
        "#;
        assert_eq!(
            extract_vreddit_manifest_url(html).as_deref(),
            Some("https://v.redd.it/zm3d8lt9w7ph1/DASHPlaylist.mpd?a=2&v=1&f=sd")
        );

        let hls_only = r#"<source src="https://v.redd.it/abc/HLSPlaylist.m3u8?a=1&amp;v=1">"#;
        assert_eq!(
            extract_vreddit_manifest_url(hls_only).as_deref(),
            Some("https://v.redd.it/abc/HLSPlaylist.m3u8?a=1&v=1")
        );

        let embed = r#"<shreddit-player poster="https://external-preview.redd.it/thumb.jpeg?format=pjpg&amp;auto=webp"></shreddit-player>"#;
        assert_eq!(
            extract_poster_url(embed).as_deref(),
            Some("https://external-preview.redd.it/thumb.jpeg?format=pjpg&auto=webp")
        );

        assert_eq!(parse_iso8601_duration("PT32S"), Some(32.0));
        assert_eq!(parse_iso8601_duration("PT1M23.5S"), Some(83.5));
        assert_eq!(parse_iso8601_duration("PT1H2M3S"), Some(3723.0));
        assert_eq!(parse_iso8601_duration("bad"), None);
    }

    #[test]
    fn patch_analysis_json_preserves_vimeo_and_overrides_reddit() {
        let vimeo_raw = br#"{"id":"1246752032","title":"JAZZ INFERNAL","uploader":"Will Niava","duration":1008,"thumbnail":"https://i.vimeocdn.com/video/1"}"#;
        let vimeo_target = FallbackTarget {
            url: "https://player.vimeo.com/video/1246752032".into(),
            referer: Some("https://vimeo.com/".into()),
            title: None,
            author: None,
            thumbnail: None,
            duration_sec: None,
            extractor_key: Some("Vimeo".into()),
            id: Some("1246752032".into()),
        };
        let patched_vimeo: Value =
            serde_json::from_slice(&patch_analysis_json(vimeo_raw, &vimeo_target)).unwrap();
        assert_eq!(patched_vimeo["title"], "JAZZ INFERNAL");
        assert_eq!(patched_vimeo["uploader"], "Will Niava");
        assert_eq!(patched_vimeo["duration"], 1008);

        let reddit_raw =
            br#"{"id":"DASHPlaylist","title":"DASHPlaylist","extractor_key":"generic"}"#;
        let reddit_target = FallbackTarget {
            url: "https://v.redd.it/zm3d8lt9w7ph1/DASHPlaylist.mpd".into(),
            referer: None,
            title: Some("Some pretty decent beatboxing".into()),
            author: Some("Right_in_the_Crux".into()),
            thumbnail: Some("https://external-preview.redd.it/thumb.jpeg".into()),
            duration_sec: Some(32.0),
            extractor_key: Some("Reddit".into()),
            id: Some("1wey3kx".into()),
        };
        let patched_reddit: Value =
            serde_json::from_slice(&patch_analysis_json(reddit_raw, &reddit_target)).unwrap();
        assert_eq!(patched_reddit["id"], "1wey3kx");
        assert_eq!(patched_reddit["title"], "Some pretty decent beatboxing");
        assert_eq!(patched_reddit["uploader"], "Right_in_the_Crux");
        assert_eq!(
            patched_reddit["thumbnail"],
            "https://external-preview.redd.it/thumb.jpeg"
        );
        assert_eq!(patched_reddit["duration"], 32.0);
        assert_eq!(patched_reddit["extractor_key"], "Reddit");
    }

    #[test]
    fn reddit_subreddit_extraction_handles_share_and_comment_urls() {
        assert_eq!(
            extract_reddit_subreddit_from_url(
                &Url::parse("https://www.reddit.com/r/WhoFeedsWhoHere/s/FbdVxfrhpm").unwrap()
            )
            .as_deref(),
            Some("WhoFeedsWhoHere")
        );
        assert_eq!(
            extract_reddit_subreddit_from_url(
                &Url::parse("https://www.reddit.com/r/WhoFeedsWhoHere/comments/1wey3kx/slug/")
                    .unwrap()
            )
            .as_deref(),
            Some("WhoFeedsWhoHere")
        );
        assert_eq!(
            extract_reddit_subreddit_from_url(&Url::parse("https://redd.it/1wey3kx").unwrap()),
            None
        );
    }
}
