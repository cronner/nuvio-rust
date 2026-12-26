//! Live TV sources: M3U playlists, Xtream Codes, Stalker Portal and XMLTV EPG.
//!
//! Ported from the legacy web UI (`apps/nuvio-desktop/ui/live-formats.js`) and
//! the criteria in `LIVE_TV_AND_BACKUP.md`. Fetching and parsing stay off the
//! UI thread. Error strings are short English sentences and never contain the
//! URL, credentials or tokens, so they are safe to show and log.

use crate::default_http_client;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Duration;
use url::Url;

pub const DEFAULT_UA: &str = "VLC/3.0.0 LibVLC/3.0.0";
pub const STALKER_UA: &str = "Mozilla/5.0 (QtEmbedded; U; Linux; MAG254; en) AppleWebKit/533.3 (KHTML, like Gecko) MAG200 stbapp ver: 4 rev: 2721 Mobile Safari/533.3";

/// One playable live channel from any source.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LiveChannel {
    pub id: String,
    pub name: String,
    pub url: String,
    #[serde(default)]
    pub group: String,
    #[serde(default)]
    pub logo: String,
    #[serde(default)]
    pub epg: String,
    #[serde(default)]
    pub headers: HashMap<String, String>,
    /// Raw Stalker command (`create_link` needs it to get a fresh URL).
    #[serde(default)]
    pub stalker_command: String,
}

/// One programme in the XMLTV guide (times are unix ms UTC).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct LiveProgramme {
    pub start: i64,
    pub stop: i64,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub subtitle: String,
    #[serde(default)]
    pub desc: String,
    #[serde(default)]
    pub category: String,
}

/// Guide programmes keyed by channel id and channel display-name aliases.
pub type LiveGuide = BTreeMap<String, Vec<LiveProgramme>>;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct M3uPlaylist {
    pub channels: Vec<LiveChannel>,
    /// XMLTV guide URL advertised by the playlist (`url-tvg` / `x-tvg-url`).
    pub guide: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XtreamLoad {
    pub channels: Vec<LiveChannel>,
    pub guide_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StalkerLoad {
    pub channels: Vec<LiveChannel>,
    pub token: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StalkerLink {
    pub url: String,
    pub token: String,
    pub headers: HashMap<String, String>,
}

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

/// Deterministic FNV-1a 64-bit channel id (16 lowercase hex chars).
pub fn channel_id(url: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &byte in url.as_bytes() {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

fn default_headers() -> HashMap<String, String> {
    HashMap::from([("User-Agent".to_string(), DEFAULT_UA.to_string())])
}

/// Resolves `value` (absolute or relative to `base`) and keeps only HTTP(S).
fn resolve_http(value: &str, base: Option<&str>) -> Option<String> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    let parsed = match base.map(str::trim).filter(|b| !b.is_empty()) {
        Some(b) => Url::parse(b).ok()?.join(value).ok()?,
        None => Url::parse(value).ok()?,
    };
    matches!(parsed.scheme(), "http" | "https").then(|| parsed.to_string())
}

fn json_text(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        _ => String::new(),
    }
}

/// First non-null value among `keys`.
fn pick_field<'a>(obj: &'a Value, keys: &[&str]) -> Option<&'a Value> {
    keys.iter()
        .filter_map(|key| obj.get(*key))
        .find(|v| !v.is_null())
}

/// `String(obj.a || obj.b || "").trim()`-style lookup: first non-empty value.
fn first_text_trimmed(obj: &Value, keys: &[&str]) -> String {
    for key in keys {
        if let Some(v) = obj.get(*key) {
            let text = json_text(v);
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
    }
    String::new()
}

fn hex_val(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Percent-decodes `input`. `plus_as_space` matches `URLSearchParams`
/// (`+` is a space); `decodeURIComponent` does not convert `+`.
fn percent_decode(input: &str, plus_as_space: bool) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' if plus_as_space => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                match (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                    (Some(hi), Some(lo)) => {
                        out.push((hi << 4) | lo);
                        i += 3;
                    }
                    _ => {
                        out.push(b'%');
                        i += 1;
                    }
                }
            }
            byte => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

/// JavaScript `encodeURIComponent`-compatible percent-encoding.
fn encode_component(input: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(input.len());
    for &byte in input.as_bytes() {
        let ch = byte as char;
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.' | '!' | '~' | '*' | '\'' | '(' | ')') {
            out.push(ch);
        } else {
            out.push('%');
            out.push(HEX[(byte >> 4) as usize] as char);
            out.push(HEX[(byte & 0x0F) as usize] as char);
        }
    }
    out
}

// ---------------------------------------------------------------------------
// M3U playlists
// ---------------------------------------------------------------------------

/// `key="value"` pairs with lowercased keys (same rule as the legacy web UI).
fn parse_quoted_attrs(line: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let bytes = line.as_bytes();
    let mut i = 0;
    while i + 1 < bytes.len() {
        if bytes[i] == b'=' && bytes[i + 1] == b'"' {
            let mut ks = i;
            while ks > 0
                && (bytes[ks - 1].is_ascii_alphanumeric()
                    || bytes[ks - 1] == b'_'
                    || bytes[ks - 1] == b'-')
            {
                ks -= 1;
            }
            if ks < i
                && let Some(rel_end) = line[i + 2..].find('"')
            {
                let key = line[ks..i].to_ascii_lowercase();
                let value = &line[i + 2..i + 2 + rel_end];
                out.insert(key, value.to_string());
                i = i + 2 + rel_end + 1;
                continue;
            }
        }
        i += 1;
    }
    out
}

/// Channel name from `#EXTINF:`: the text after the first comma outside quotes.
fn extinf_name(line: &str) -> String {
    let mut cleaned = String::with_capacity(line.len());
    let mut in_quotes = false;
    for ch in line.chars() {
        if ch == '"' {
            in_quotes = !in_quotes;
            continue;
        }
        if !in_quotes {
            cleaned.push(ch);
        }
    }
    match cleaned.split_once(',') {
        Some((_, rest)) => rest.trim().to_string(),
        None => String::new(),
    }
}

fn is_likely_category_heading(name: &str) -> bool {
    let normalized = name.trim();
    if normalized.chars().count() < 8 {
        return false;
    }
    let leading = normalized.chars().take_while(|c| *c == '#').count();
    if leading == 0 {
        return false;
    }
    let rest = &normalized[leading..];
    let rest_trimmed = rest.trim_end();
    let trailing = rest_trimmed.chars().rev().take_while(|c| *c == '#').count();
    if trailing == 0 || trailing >= rest.len() {
        return false;
    }
    let inner = &rest[..rest.len() - trailing];
    !inner.trim().is_empty()
}

fn looks_like_direct_video_url(url: &str) -> bool {
    let without_fragment = url.split('#').next().unwrap_or("");
    let without_query = without_fragment.split('?').next().unwrap_or("");
    let lower = without_query.to_ascii_lowercase();
    if lower.ends_with(".m3u") || lower.ends_with(".m3u8") {
        return false;
    }
    [
        ".mp4", ".mkv", ".webm", ".mov", ".avi", ".ts", ".mpeg", ".mpg",
    ]
    .iter()
    .any(|ext| lower.ends_with(ext))
}

fn first_line_has_prefix(line: &str, prefix: &[u8]) -> bool {
    line.as_bytes()
        .get(..prefix.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
}

fn hls_single_channel(base: &str) -> Result<M3uPlaylist, String> {
    let err = || "For this HLS manifest, enter the stream URL.".to_string();
    if base.trim().is_empty() {
        return Err(err());
    }
    let resolved = resolve_http(base, None).ok_or_else(err)?;
    let name = Url::parse(&resolved)
        .ok()
        .and_then(|url| {
            url.path_segments()
                .and_then(|mut segments| segments.next_back().map(str::to_string))
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Live stream".to_string());
    Ok(M3uPlaylist {
        channels: vec![LiveChannel {
            id: channel_id(&resolved),
            name,
            url: resolved,
            group: "Direct stream".to_string(),
            logo: String::new(),
            epg: String::new(),
            headers: default_headers(),
            stalker_command: String::new(),
        }],
        guide: String::new(),
    })
}

/// Parses an M3U/M3U8 channel list. `base` is the playlist URL (resolves
/// relative references and lets a standalone HLS manifest become one channel).
pub fn parse_playlist(text: &str, base: Option<&str>) -> Result<M3uPlaylist, String> {
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let base = base.map(str::trim).filter(|b| !b.is_empty());

    // A standalone HLS manifest (master or media playlist) is ONE stream: its
    // EXTINF variants are never channels.
    if lines.iter().any(|line| first_line_has_prefix(line, b"#EXT-X-")) {
        return hls_single_channel(base.unwrap_or(""));
    }

    let first_line = lines.first().copied().unwrap_or("");
    let has_m3u_header = first_line_has_prefix(first_line, b"#EXTM3U");

    let mut meta: HashMap<String, String> = HashMap::new();
    let mut name = String::new();
    let mut ext_grp = String::new();
    let mut headers = default_headers();
    let mut channels: Vec<LiveChannel> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    for &line in &lines {
        if line.is_empty() {
            continue;
        }
        if line.starts_with("#EXTINF:") {
            meta = parse_quoted_attrs(line);
            name = extinf_name(line);
            ext_grp.clear();
        } else if first_line_has_prefix(line, b"#EXTGRP:") {
            ext_grp = line[8..].trim().to_string();
        } else if first_line_has_prefix(line, b"#EXTVLCOPT:http-") {
            let lower = line.to_ascii_lowercase();
            if let Some(eq) = line.find('=') {
                let key_part = &lower[..eq];
                let which = if key_part.starts_with("#extvlcopt:")
                    && key_part.ends_with("http-user-agent")
                {
                    Some("User-Agent")
                } else if key_part.starts_with("#extvlcopt:")
                    && key_part.ends_with("http-referrer")
                {
                    Some("Referer")
                } else {
                    None
                };
                if let Some(header_name) = which {
                    let value = line[eq + 1..].trim();
                    if !value.is_empty() && !value.contains(['\r', '\n']) {
                        headers.insert(header_name.to_string(), value.to_string());
                    }
                }
            }
        } else if !line.starts_with('#') {
            let (address, options) = match line.split_once('|') {
                Some((a, o)) => (a, o),
                None => (line, ""),
            };
            if !options.is_empty() {
                for pair in options.split('&') {
                    if pair.is_empty() {
                        continue;
                    }
                    let (raw_key, raw_value) = match pair.split_once('=') {
                        Some((k, v)) => (k, v),
                        None => (pair, ""),
                    };
                    let key = percent_decode(raw_key, true).unwrap_or_default();
                    let value = percent_decode(raw_value, true).unwrap_or_default();
                    let canonical = ["User-Agent", "Referer", "Origin", "Cookie", "Authorization"]
                        .iter()
                        .find(|c| c.eq_ignore_ascii_case(key.trim()));
                    if let Some(canonical) = canonical
                        && !value.is_empty()
                        && !value.contains(['\r', '\n'])
                    {
                        headers.insert((*canonical).to_string(), value);
                    }
                }
            }
            let candidate = address
                .trim()
                .get(..7)
                .is_some_and(|_| {
                    first_line_has_prefix(address.trim(), b"http://")
                        || first_line_has_prefix(address.trim(), b"https://")
                })
                || has_m3u_header
                || !name.is_empty();
            let url = if candidate {
                resolve_http(address, base)
            } else {
                None
            };
            let channel_name = if !name.is_empty() {
                name.trim().to_string()
            } else if let Some(tvg_name) = meta.get("tvg-name").map(|s| s.trim()) {
                if !tvg_name.is_empty() {
                    tvg_name.to_string()
                } else {
                    "Live stream".to_string()
                }
            } else {
                "Live stream".to_string()
            };
            if let Some(url) = url
                && !seen.contains(&url)
                && !is_likely_category_heading(&channel_name)
            {
                let group = ["group-title", "tvg-group"]
                    .iter()
                    .filter_map(|key| meta.get(*key))
                    .map(|s| s.trim())
                    .find(|s| !s.is_empty())
                    .map(str::to_string)
                    .unwrap_or_else(|| ext_grp.clone());
                let logo = meta
                    .get("tvg-logo")
                    .and_then(|v| resolve_http(v, base))
                    .unwrap_or_default();
                let epg = meta
                    .get("tvg-id")
                    .map(|s| s.trim().to_string())
                    .unwrap_or_default();
                seen.insert(url.clone());
                channels.push(LiveChannel {
                    id: channel_id(&url),
                    name: channel_name,
                    url,
                    group,
                    logo,
                    epg,
                    headers: std::mem::replace(&mut headers, default_headers()),
                    stalker_command: String::new(),
                });
            }
            meta.clear();
            name.clear();
            ext_grp.clear();
            headers = default_headers();
        }
    }

    if channels.is_empty()
        && let Some(b) = base
        && looks_like_direct_video_url(b)
    {
        let decoded = Url::parse(b).ok().and_then(|url| {
            let last = url.path().rsplit('/').next().unwrap_or("");
            percent_decode(last, false)
        });
        let channel_name = decoded
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Live stream".to_string());
        channels.push(LiveChannel {
            id: channel_id(b),
            name: channel_name,
            url: b.to_string(),
            group: "Direct stream".to_string(),
            logo: String::new(),
            epg: String::new(),
            headers: default_headers(),
            stalker_command: String::new(),
        });
    }

    let head = parse_quoted_attrs(first_line);
    let guide_raw = ["url-tvg", "x-tvg-url"]
        .iter()
        .filter_map(|key| head.get(*key))
        .map(|s| s.trim())
        .find(|s| !s.is_empty())
        .map(|s| s.split(',').next().unwrap_or("").trim())
        .unwrap_or("");
    let guide = resolve_http(guide_raw, base).unwrap_or_default();

    Ok(M3uPlaylist { channels, guide })
}

// ---------------------------------------------------------------------------
// XMLTV EPG
// ---------------------------------------------------------------------------

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Parses an XMLTV timestamp (`YYYYMMDDHHMMSS` with optional seconds and
/// optional ` +HHMM`/` -HHMM` offset; no offset means UTC) to unix ms.
pub fn xmltv_time_ms(value: &str) -> Option<i64> {
    let s = value.trim();
    let bytes = s.as_bytes();
    let mut digits = 0;
    while digits < bytes.len() && bytes[digits].is_ascii_digit() {
        digits += 1;
    }
    if digits != 12 && digits != 14 {
        return None;
    }
    let num = |from: usize, to: usize| -> i64 { s[from..to].parse::<i64>().ok().unwrap_or(0) };
    let year = num(0, 4);
    let month = num(4, 6);
    let day = num(6, 8);
    let hour = num(8, 10);
    let minute = num(10, 12);
    let second = if digits == 14 { num(12, 14) } else { 0 };
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let mut offset_minutes: i64 = 0;
    let rest = &s[digits..];
    if !rest.is_empty() {
        let rest = rest.trim_start();
        let rbytes = rest.as_bytes();
        if rbytes.len() != 5 || !(rbytes[0] == b'+' || rbytes[0] == b'-') {
            return None;
        }
        if !rbytes[1..].iter().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let hh = rest[1..3].parse::<i64>().ok()?;
        let mm = rest[3..5].parse::<i64>().ok()?;
        offset_minutes = (hh * 60 + mm) * if rbytes[0] == b'-' { -1 } else { 1 };
    }
    let days = days_from_civil(year, month, day);
    let utc_secs = days * 86_400 + hour * 3600 + (minute - offset_minutes) * 60 + second;
    Some(utc_secs * 1000)
}

fn decode_xml_entities(input: &str) -> String {
    if !input.contains('&') {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        let after = &rest[pos + 1..];
        if let Some(end) = after.find(';').filter(|end| *end <= 12) {
            let entity = &after[..end];
            let decoded = match entity {
                "amp" => Some('&'.to_string()),
                "lt" => Some('<'.to_string()),
                "gt" => Some('>'.to_string()),
                "quot" => Some('"'.to_string()),
                "apos" => Some('\''.to_string()),
                _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                    u32::from_str_radix(&entity[2..], 16)
                        .ok()
                        .and_then(char::from_u32)
                        .map(|c| c.to_string())
                }
                _ if entity.starts_with('#') => entity[1..]
                    .parse::<u32>()
                    .ok()
                    .and_then(char::from_u32)
                    .map(|c| c.to_string()),
                _ => None,
            };
            if let Some(ref text) = decoded {
                out.push_str(text);
                rest = &after[end + 1..];
                continue;
            }
        }
        out.push('&');
        rest = after;
    }
    out.push_str(rest);
    out
}

/// XML text with CDATA sections kept raw and entities decoded elsewhere.
fn clean_xml_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    loop {
        if let Some(start) = rest.find("<![CDATA[") {
            out.push_str(&decode_xml_entities(&rest[..start]));
            let after = &rest[start + 9..];
            if let Some(end) = after.find("]]>") {
                out.push_str(&after[..end]);
                rest = &after[end + 3..];
            } else {
                out.push_str(after);
                break;
            }
        } else {
            out.push_str(&decode_xml_entities(rest));
            break;
        }
    }
    out.trim().to_string()
}

/// Index of the `>` that closes the start tag that begins at `start` (`<`).
fn find_tag_end(text: &str, start: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut quote: Option<u8> = None;
    let mut i = start + 1;
    while i < bytes.len() {
        let b = bytes[i];
        match quote {
            Some(q) => {
                if b == q {
                    quote = None;
                }
            }
            None => {
                if b == b'"' || b == b'\'' {
                    quote = Some(b);
                } else if b == b'>' {
                    return Some(i);
                }
            }
        }
        i += 1;
    }
    None
}

/// Finds the next `<name ...>...</name>` element at or after byte `from`.
/// Returns `(element_start, content_start, content_end, element_end, start_tag)`.
fn find_xml_element<'a>(
    text: &'a str,
    from: usize,
    name: &str,
) -> Option<(usize, usize, usize, usize, &'a str)> {
    if from >= text.len() {
        return None;
    }
    let open_needle = format!("<{name}");
    let close_needle = format!("</{name}");
    let bytes = text.as_bytes();
    let mut pos = from;
    while let Some(rel) = text[pos..].find(&open_needle) {
        let start = pos + rel;
        let after = start + open_needle.len();
        let valid = matches!(
            bytes.get(after),
            Some(b) if b.is_ascii_whitespace() || *b == b'>' || *b == b'/'
        );
        if !valid {
            pos = start + 1;
            continue;
        }
        let tag_end = find_tag_end(text, start)?;
        let start_tag = &text[start..=tag_end];
        if start_tag.trim_end().ends_with("/>") {
            return Some((start, tag_end + 1, tag_end + 1, tag_end + 1, start_tag));
        }
        let content_start = tag_end + 1;
        let close_rel = text[content_start..].find(&close_needle)?;
        let content_end = content_start + close_rel;
        let close_gt = text[content_end..].find('>')? + content_end;
        return Some((start, content_start, content_end, close_gt + 1, start_tag));
    }
    None
}

/// Attribute map of a start tag (single or double quotes, entities decoded).
fn parse_tag_attrs(tag: &str) -> HashMap<String, String> {
    let mut attrs = HashMap::new();
    let bytes = tag.as_bytes();
    let mut i = 0;
    // Skip `<` and the tag name.
    while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    while i < bytes.len() {
        while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b'/') {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] == b'>' {
            break;
        }
        let ks = i;
        while i < bytes.len()
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'='
            && bytes[i] != b'>'
            && bytes[i] != b'/'
        {
            i += 1;
        }
        let key = &tag[ks..i];
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'=' {
            if !key.is_empty() {
                attrs.insert(key.to_string(), String::new());
            }
            continue;
        }
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let quote = bytes[i];
        let raw = if quote == b'"' || quote == b'\'' {
            i += 1;
            let vs = i;
            while i < bytes.len() && bytes[i] != quote {
                i += 1;
            }
            let raw = &tag[vs..i];
            if i < bytes.len() {
                i += 1;
            }
            raw
        } else {
            let vs = i;
            while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' {
                i += 1;
            }
            &tag[vs..i]
        };
        if !key.is_empty() {
            attrs.insert(key.to_string(), decode_xml_entities(raw));
        }
    }
    attrs
}

fn xml_child_text(inner: &str, name: &str) -> String {
    match find_xml_element(inner, 0, name) {
        Some((_, content_start, content_end, _, _)) => {
            clean_xml_text(&inner[content_start..content_end])
        }
        None => String::new(),
    }
}

fn xml_root_name(text: &str) -> Option<&str> {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let lt = i + text[i..].find('<')?;
        let after = lt + 1;
        match bytes.get(after).copied() {
            Some(b'?') => {
                i = after + text[after..].find("?>")? + 2;
            }
            Some(b'!') => {
                if text[after..].starts_with("!--") {
                    i = after + 3 + text[after + 3..].find("-->")? + 3;
                } else {
                    let mut j = after + 1;
                    let mut depth: i32 = 0;
                    while j < bytes.len() {
                        match bytes[j] {
                            b'[' => depth += 1,
                            b']' => depth -= 1,
                            b'>' if depth <= 0 => {
                                j += 1;
                                break;
                            }
                            _ => {}
                        }
                        j += 1;
                    }
                    i = j;
                }
            }
            Some(c) if c.is_ascii_alphabetic() => {
                let start = after;
                let mut j = start;
                while j < bytes.len()
                    && !bytes[j].is_ascii_whitespace()
                    && bytes[j] != b'>'
                    && bytes[j] != b'/'
                {
                    j += 1;
                }
                return Some(&text[start..j]);
            }
            _ => i = after,
        }
    }
    None
}

/// Parses an XMLTV guide. Keeps programmes from one hour ago to 48 hours
/// ahead (relative to `now_ms`) and maps `<channel>` display names to the same
/// schedule as the channel id.
pub fn parse_xmltv(text: &str, now_ms: i64) -> Result<LiveGuide, String> {
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    if xml_root_name(text) != Some("tv") {
        return Err("Invalid XMLTV guide.".to_string());
    }
    let mut schedules: LiveGuide = BTreeMap::new();
    let horizon = now_ms + 48 * 3_600_000;
    let earliest_stop = now_ms - 3_600_000;

    let mut idx = 0;
    while let Some((_, cs, ce, end, start_tag)) = find_xml_element(text, idx, "programme") {
        idx = end.max(idx + 1);
        let attrs = parse_tag_attrs(start_tag);
        let channel = attrs.get("channel").map(|s| s.trim()).unwrap_or("");
        if channel.is_empty() {
            continue;
        }
        let Some(start) = attrs.get("start").and_then(|v| xmltv_time_ms(v)) else {
            continue;
        };
        let Some(stop) = attrs.get("stop").and_then(|v| xmltv_time_ms(v)) else {
            continue;
        };
        if stop <= earliest_stop || start >= horizon {
            continue;
        }
        let inner = &text[cs..ce];
        let entry = LiveProgramme {
            start,
            stop,
            title: xml_child_text(inner, "title"),
            subtitle: xml_child_text(inner, "sub-title"),
            desc: xml_child_text(inner, "desc"),
            category: xml_child_text(inner, "category"),
        };
        schedules
            .entry(channel.to_string())
            .or_default()
            .push(entry);
    }
    for list in schedules.values_mut() {
        list.sort_by_key(|p| p.start);
    }

    let mut cidx = 0;
    while let Some((_, cs, ce, end, start_tag)) = find_xml_element(text, cidx, "channel") {
        cidx = end.max(cidx + 1);
        let attrs = parse_tag_attrs(start_tag);
        let Some(id) = attrs.get("id").map(|s| s.trim()).filter(|s| !s.is_empty()) else {
            continue;
        };
        let Some(entries) = schedules.get(id).cloned() else {
            continue;
        };
        let inner = &text[cs..ce];
        let mut from = 0;
        while let Some((_, dcs, dce, dend, _)) = find_xml_element(inner, from, "display-name") {
            from = dend.max(from + 1);
            let label = clean_xml_text(&inner[dcs..dce]);
            if !label.is_empty() && !schedules.contains_key(&label) {
                schedules.insert(label, entries.clone());
            }
        }
    }

    Ok(schedules)
}

// ---------------------------------------------------------------------------
// HTTP
// ---------------------------------------------------------------------------

/// GET a document with a 30 s timeout. Sends [`DEFAULT_UA`] unless `headers`
/// has a User-Agent. Returns `(body, final_url)`; errors never include the
/// URL or credentials.
pub async fn fetch_live_document(
    url: &str,
    headers: &HashMap<String, String>,
) -> Result<(String, String), String> {
    fetch_live_document_status(url, headers)
        .await
        .map_err(|err| err.message)
}

/// Failure of [`fetch_live_document_status`]: the HTTP status when the server
/// answered with a non-success code, and the short error sentence.
struct LiveFetchError {
    status: Option<u16>,
    message: String,
}

impl LiveFetchError {
    fn plain(message: &str) -> Self {
        Self {
            status: None,
            message: message.to_string(),
        }
    }
}

/// Like [`fetch_live_document`], but keeps the HTTP status of a non-success
/// response so callers can tell a refused login (401/403) from other errors.
async fn fetch_live_document_status(
    url: &str,
    headers: &HashMap<String, String>,
) -> Result<(String, String), LiveFetchError> {
    let parsed = Url::parse(url.trim()).map_err(|_| LiveFetchError::plain("Invalid URL."))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(LiveFetchError::plain("Invalid URL."));
    }
    let mut map = HeaderMap::new();
    let mut has_ua = false;
    for (key, value) in headers {
        let key = key.trim();
        let value = value.trim();
        if key.is_empty() || value.is_empty() || value.contains(['\r', '\n']) {
            continue;
        }
        let (Ok(name), Ok(val)) = (
            HeaderName::from_bytes(key.as_bytes()),
            HeaderValue::from_str(value),
        ) else {
            continue;
        };
        if name == reqwest::header::USER_AGENT {
            has_ua = true;
        }
        map.insert(name, val);
    }
    if !has_ua && let Ok(val) = HeaderValue::from_str(DEFAULT_UA) {
        map.insert(reqwest::header::USER_AGENT, val);
    }
    let client =
        default_http_client().map_err(|_| LiveFetchError::plain("HTTP client unavailable."))?;
    let resp = client
        .get(parsed)
        .headers(map)
        .timeout(Duration::from_secs(30))
        .send()
        .await
        .map_err(|e| {
            if e.is_timeout() {
                LiveFetchError::plain("The server did not respond in time.")
            } else {
                LiveFetchError::plain("Could not fetch the document.")
            }
        })?;
    let status = resp.status();
    let final_url = resp.url().to_string();
    if !status.is_success() {
        let code = status.as_u16();
        return Err(LiveFetchError {
            status: Some(code),
            message: format!("The server returned HTTP {code}."),
        });
    }
    let body = resp
        .text()
        .await
        .map_err(|_| LiveFetchError::plain("Could not read the response."))?;
    Ok((body, final_url))
}

// ---------------------------------------------------------------------------
// Xtream Codes
// ---------------------------------------------------------------------------

/// Normalizes an Xtream server address: strips a pasted `player_api.php`
/// suffix, query and fragment, and ends with a slash.
pub fn normalize_xtream_server(raw: &str) -> Option<String> {
    let url = Url::parse(raw.trim()).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    let path = url.path().to_string();
    let lower = path.to_ascii_lowercase();
    let stripped = if lower.ends_with("/player_api.php/") {
        &path[..path.len() - "/player_api.php/".len()]
    } else if lower.ends_with("/player_api.php") {
        &path[..path.len() - "/player_api.php".len()]
    } else {
        path.as_str()
    };
    let mut base = stripped.to_string();
    if !base.ends_with('/') {
        base.push('/');
    }
    let prefix = &url[..url::Position::BeforePath];
    Some(format!("{prefix}{base}"))
}

fn xtream_api_url(server: &str, user: &str, pass: &str, action: Option<&str>) -> Option<String> {
    let mut url = Url::parse(&format!("{server}player_api.php")).ok()?;
    {
        let mut pairs = url.query_pairs_mut();
        pairs.append_pair("username", user);
        pairs.append_pair("password", pass);
        if let Some(action) = action {
            pairs.append_pair("action", action);
        }
    }
    Some(url.to_string())
}

fn xtream_array(raw: &str) -> Result<Vec<Value>, String> {
    let err = || "Invalid Xtream response. Check the credentials.".to_string();
    let data: Value = serde_json::from_str(raw).map_err(|_| err())?;
    match data {
        Value::Array(items) => Ok(items),
        Value::Object(mut map) => match map.remove("data") {
            Some(Value::Array(items)) => Ok(items),
            _ => Err(err()),
        },
        _ => Err(err()),
    }
}

/// Pure channel builder for the two Xtream API responses.
pub fn xtream_build_channels(
    server_url: &str,
    user: &str,
    pass: &str,
    categories_json: &str,
    streams_json: &str,
) -> Result<XtreamLoad, String> {
    let server = normalize_xtream_server(server_url)
        .ok_or_else(|| "Enter an HTTP or HTTPS URL for the server.".to_string())?;
    let categories_raw = xtream_array(categories_json)?;
    let streams_raw = xtream_array(streams_json)?;

    let mut categories: HashMap<String, String> = HashMap::new();
    for group in &categories_raw {
        if !group.is_object() {
            continue;
        }
        let id = pick_field(group, &["category_id", "id"]).map(json_text);
        let name = first_text_trimmed(group, &["category_name", "name"]);
        if let Some(id) = id.filter(|id| !id.is_empty()) {
            categories.insert(id, name);
        }
    }

    let mut channels: Vec<LiveChannel> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for stream in &streams_raw {
        if !stream.is_object() {
            continue;
        }
        let Some(id_value) = pick_field(stream, &["stream_id", "id"]) else {
            continue;
        };
        let id = json_text(id_value);
        let name = first_text_trimmed(stream, &["name"]);
        if id.is_empty() || name.is_empty() {
            continue;
        }
        let direct = stream
            .get("direct_source")
            .map(json_text)
            .and_then(|v| resolve_http(&v, None));
        let url = match direct {
            Some(url) => url,
            None => {
                let path = [user, pass, id.as_str()]
                    .iter()
                    .map(|part| encode_component(part))
                    .collect::<Vec<_>>()
                    .join("/");
                let ext_raw = first_text_trimmed(stream, &["container_extension"]);
                let ext_clean = ext_raw.trim_start_matches('.').trim();
                let ext = if ext_clean.is_empty() { "ts" } else { ext_clean };
                format!("{server}live/{path}.{}", encode_component(ext))
            }
        };
        if !seen.insert(url.clone()) {
            continue;
        }
        let category_key = pick_field(stream, &["category_id"]).map(json_text);
        let group = category_key
            .and_then(|key| categories.get(&key).cloned())
            .unwrap_or_default();
        let epg = first_text_trimmed(stream, &["epg_channel_id", "tvg_id"]);
        let logo = stream
            .get("stream_icon")
            .and_then(|v| resolve_http(&json_text(v), None))
            .or_else(|| {
                stream
                    .get("logo")
                    .and_then(|v| resolve_http(&json_text(v), None))
            })
            .unwrap_or_default();
        channels.push(LiveChannel {
            id: channel_id(&url),
            name,
            url,
            group,
            logo,
            epg,
            headers: default_headers(),
            stalker_command: String::new(),
        });
    }

    let guide_url = Url::parse(&server)
        .ok()
        .map(|mut url| {
            url.set_path(&format!("{}xmltv.php", url.path()));
            url.set_query(None);
            url.set_fragment(None);
            {
                let mut pairs = url.query_pairs_mut();
                pairs.append_pair("username", user);
                pairs.append_pair("password", pass);
            }
            url.to_string()
        })
        .unwrap_or_default();

    Ok(XtreamLoad {
        channels,
        guide_url,
    })
}

/// Loads the live categories and streams of an Xtream account.
pub async fn load_xtream(server_url: &str, user: &str, pass: &str) -> Result<XtreamLoad, String> {
    let server = normalize_xtream_server(server_url)
        .ok_or_else(|| "Enter an HTTP or HTTPS URL for the server.".to_string())?;
    let user = user.trim();
    let pass = pass.trim();
    let cat_url = xtream_api_url(&server, user, pass, Some("get_live_categories"))
        .ok_or_else(|| "Invalid server URL.".to_string())?;
    let streams_url = xtream_api_url(&server, user, pass, Some("get_live_streams"))
        .ok_or_else(|| "Invalid server URL.".to_string())?;
    let empty = HashMap::new();
    let (categories, streams) = tokio::join!(
        fetch_live_document_status(&cat_url, &empty),
        fetch_live_document_status(&streams_url, &empty)
    );
    let (categories_body, _) = categories.map_err(xtream_login_error)?;
    let (streams_body, _) = streams.map_err(xtream_login_error)?;
    xtream_build_channels(&server, user, pass, &categories_body, &streams_body)
}

/// Xtream servers answer 401/403 when the username or password is wrong, so
/// that case gets its own message instead of the generic HTTP status one.
fn xtream_login_error(err: LiveFetchError) -> String {
    match err.status {
        Some(401 | 403) => {
            "The server refused the login. Check the username and password.".to_string()
        }
        _ => err.message,
    }
}

// ---------------------------------------------------------------------------
// Stalker Portal
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct StalkerSettings {
    url: String,
    mac: String,
    user: String,
    pass: String,
}

fn normalize_stalker(url: &str, mac: &str, user: &str, pass: &str) -> StalkerSettings {
    StalkerSettings {
        url: url.trim().trim_end_matches('/').to_string(),
        mac: mac.trim().to_uppercase(),
        user: user.trim().to_string(),
        pass: pass.trim().to_string(),
    }
}

fn stalker_portal_endpoint(portal_url: &str) -> String {
    let normalized = portal_url.trim().trim_end_matches('/');
    let lower = normalized.to_ascii_lowercase();
    if lower.ends_with("portal.php") || lower.contains("portal.php?") {
        normalized.to_string()
    } else {
        format!("{normalized}/portal.php")
    }
}

fn stalker_portal_base_url(portal_url: &str) -> String {
    let raw = portal_url.trim();
    let lower = raw.to_ascii_lowercase();
    let base = match lower.find("/portal.php") {
        Some(idx) => &raw[..idx],
        None => raw,
    };
    let base = base.trim_end_matches('/');
    // A portal URL entered with the /c/ path ("http://host:8080/c/") must not
    // turn into ".../c/c/" in the Referer or the relative URL base.
    let base = if base.to_ascii_lowercase().ends_with("/c") {
        &base[..base.len() - 2]
    } else {
        base
    };
    format!("{}/c/", base)
}

fn stalker_base_headers(settings: &StalkerSettings) -> HashMap<String, String> {
    HashMap::from([
        ("User-Agent".to_string(), STALKER_UA.to_string()),
        (
            "X-User-Agent".to_string(),
            "Model: MAG254; Link: Ethernet".to_string(),
        ),
        ("Referer".to_string(), stalker_portal_base_url(&settings.url)),
        (
            "Cookie".to_string(),
            format!("mac={}; stb_lang=en; timezone=UTC", settings.mac),
        ),
    ])
}

fn stalker_playback_headers(settings: &StalkerSettings, token: &str) -> HashMap<String, String> {
    let mut headers = stalker_base_headers(settings);
    if !token.is_empty() {
        headers.insert("Authorization".to_string(), format!("Bearer {token}"));
    }
    headers
}

fn strip_lead_command<'a>(input: &'a str, command: &str) -> &'a str {
    let trimmed = input.trim_start();
    let bytes = trimmed.as_bytes();
    let cmd_bytes = command.as_bytes();
    if bytes.len() > cmd_bytes.len()
        && bytes[..cmd_bytes.len()].eq_ignore_ascii_case(cmd_bytes)
        && bytes[cmd_bytes.len()].is_ascii_whitespace()
    {
        return trimmed[cmd_bytes.len()..].trim_start();
    }
    trimmed
}

/// `ffmpeg http://…` / `auto http://…` -> the first URL token.
fn to_stalker_playable_url(command: &str) -> String {
    let trimmed = command.trim();
    let step = strip_lead_command(trimmed, "ffmpeg");
    let step = strip_lead_command(step, "auto");
    step.split_whitespace().next().unwrap_or("").to_string()
}

async fn stalker_request(
    settings: &StalkerSettings,
    token: &str,
    kind: &str,
    action: &str,
    extra: &[(&str, &str)],
) -> Result<Value, String> {
    let endpoint = stalker_portal_endpoint(&settings.url);
    let mut url = Url::parse(&endpoint).map_err(|_| "Invalid portal URL.".to_string())?;
    {
        let mut pairs = url.query_pairs_mut();
        pairs.append_pair("type", kind);
        pairs.append_pair("action", action);
        pairs.append_pair("JsHttpRequest", "1-xml");
        if !token.is_empty() {
            pairs.append_pair("token", token);
        }
        if !settings.user.is_empty() {
            pairs.append_pair("login", &settings.user);
        }
        if !settings.pass.is_empty() {
            pairs.append_pair("password", &settings.pass);
        }
        for (key, value) in extra {
            pairs.append_pair(key, value);
        }
    }
    let headers = stalker_playback_headers(settings, token);
    let (body, _) = fetch_live_document(url.as_str(), &headers).await?;
    let parsed: Value =
        serde_json::from_str(&body).map_err(|_| "Invalid portal response.".to_string())?;
    match parsed.get("js") {
        Some(js) if js.is_object() => Ok(js.clone()),
        _ => Ok(parsed),
    }
}

async fn stalker_handshake(settings: &StalkerSettings) -> Result<String, String> {
    let js = stalker_request(settings, "", "stb", "handshake", &[]).await?;
    let token = js
        .get("token")
        .map(json_text)
        .unwrap_or_default()
        .trim()
        .to_string();
    if token.is_empty() {
        return Err("Stalker Portal token unavailable.".to_string());
    }
    Ok(token)
}

/// Loads the channel list of a Stalker Portal (handshake, genres, paged list).
pub async fn load_stalker(
    url: &str,
    mac: &str,
    user: &str,
    pass: &str,
) -> Result<StalkerLoad, String> {
    let settings = normalize_stalker(url, mac, user, pass);
    if resolve_http(&settings.url, None).is_none() || settings.mac.is_empty() {
        return Err("Enter an HTTP/HTTPS portal URL and the MAC address.".to_string());
    }
    let token = stalker_handshake(&settings).await?;

    let mut genres: HashMap<String, String> = HashMap::new();
    if let Ok(js) = stalker_request(&settings, &token, "itv", "get_genres", &[]).await {
        let list = match js.get("data") {
            Some(Value::Array(items)) => Some(items.clone()),
            _ if js.is_array() => js.as_array().cloned(),
            _ => None,
        };
        if let Some(list) = list {
            for genre in &list {
                if !genre.is_object() {
                    continue;
                }
                let id = pick_field(genre, &["id", "alias"])
                    .map(json_text)
                    .unwrap_or_default()
                    .trim()
                    .to_string();
                let title = first_text_trimmed(genre, &["title", "name"]);
                if !id.is_empty() && !title.is_empty() {
                    genres.insert(id, title);
                }
            }
        }
    }

    let playback_headers = stalker_playback_headers(&settings, &token);
    let portal_base = stalker_portal_base_url(&settings.url);
    let mut channels: Vec<LiveChannel> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    for page in 1..=20usize {
        let page_arg = page.to_string();
        let page_js = stalker_request(
            &settings,
            &token,
            "itv",
            "get_ordered_list",
            &[("p", &page_arg)],
        )
        .await?;
        let data = page_js
            .get("data")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        if data.is_empty() {
            break;
        }
        for (i, item) in data.iter().enumerate() {
            if !item.is_object() {
                continue;
            }
            let name = first_text_trimmed(item, &["name", "title"]);
            let command = first_text_trimmed(item, &["cmd", "mc_cmd", "url"]);
            if name.is_empty() || command.is_empty() {
                continue;
            }
            let stream_url = to_stalker_playable_url(&command);
            if stream_url.is_empty() {
                continue;
            }
            let item_id = item
                .get("id")
                .map(json_text)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| format!("stalker-{page}-{i}-{stream_url}"));
            if !seen.insert(item_id.clone()) {
                continue;
            }
            let genre_id = pick_field(item, &["tv_genre_id", "genre_id"])
                .map(json_text)
                .unwrap_or_default();
            let group = genres.get(genre_id.trim()).cloned().unwrap_or_default();
            let epg = first_text_trimmed(item, &["xmltv_id", "tvg_id"]);
            let logo = item
                .get("logo")
                .and_then(|v| resolve_http(&json_text(v), Some(&portal_base)))
                .or_else(|| {
                    item.get("logo_url")
                        .and_then(|v| resolve_http(&json_text(v), Some(&portal_base)))
                })
                .unwrap_or_default();
            channels.push(LiveChannel {
                id: format!("stalker:{item_id}"),
                name,
                url: stream_url,
                group,
                logo,
                epg,
                headers: playback_headers.clone(),
                stalker_command: command,
            });
        }
    }

    Ok(StalkerLoad { channels, token })
}

/// Asks the portal for a fresh playable link for a channel command. Retries
/// once with a new handshake when the stored token expired.
pub async fn stalker_create_link(
    url: &str,
    mac: &str,
    user: &str,
    pass: &str,
    token: &str,
    command: &str,
) -> Result<StalkerLink, String> {
    let settings = normalize_stalker(url, mac, user, pass);
    let command = command.trim();
    let mut active_token = token.trim().to_string();
    if active_token.is_empty() {
        active_token = stalker_handshake(&settings).await?;
    }
    let call = |tok: String| {
        let settings = settings.clone();
        let command = command.to_string();
        async move {
            let js = stalker_request(&settings, &tok, "itv", "create_link", &[("cmd", &command)])
                .await?;
            let raw = first_text_trimmed(&js, &["cmd", "url", "stream_url"]);
            Ok::<(String, String), String>((to_stalker_playable_url(&raw), tok))
        }
    };
    if let Ok((resolved, tok)) = call(active_token.clone()).await
        && !resolved.is_empty()
    {
        let headers = stalker_playback_headers(&settings, &tok);
        return Ok(StalkerLink {
            url: resolved,
            token: tok,
            headers,
        });
    }
    // The stored token may have expired: handshake again and retry once.
    let refreshed = stalker_handshake(&settings).await?;
    let (resolved, tok) = call(refreshed.clone()).await?;
    let url = if resolved.is_empty() {
        to_stalker_playable_url(command)
    } else {
        resolved
    };
    let headers = stalker_playback_headers(&settings, &tok);
    Ok(StalkerLink {
        url,
        token: tok,
        headers,
    })
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn headers_of(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect()
    }

    #[test]
    fn channel_id_is_stable_and_unique() {
        let a = channel_id("http://example.test/a.m3u8");
        let b = channel_id("http://example.test/b.m3u8");
        assert_eq!(a.len(), 16);
        assert_eq!(a, channel_id("http://example.test/a.m3u8"));
        assert_ne!(a, b);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn m3u_parses_groups_attributes_headers_and_guide() {
        let playlist = "\u{FEFF}#EXTM3U url-tvg=\"http://epg.test/guide.xml,http://epg.test/other.xml\"\r\n\
#EXTINF:-1 tvg-id=\"dr1\" tvg-logo=\"logos/dr1.png\" group-title=\"Nyheder\",DR 1\r\n\
#EXTVLCOPT:http-user-agent=CustomUA/1.0\r\n\
#EXTVLCOPT:http-referrer=http://ref.test/\r\n\
http://stream.test/dr1.m3u8\r\n\
#EXTINF:-1 tvg-name=\"TV 2\" group-title=\"Underholdning\",TV 2 HD\r\n\
#EXTGRP:Fallback gruppe\r\n\
channels/tv2.m3u8|User-Agent=PipeUA&Referer=http%3A%2F%2Fpipe.test%2F&Origin=http%3A%2F%2Forigin.test\r\n\
#EXTINF:-1,DR 2\r\n\
http://stream.test/dr2.m3u8\r\n";
        let parsed = parse_playlist(playlist, Some("http://lists.test/tv/index.m3u")).unwrap();
        assert_eq!(parsed.guide, "http://epg.test/guide.xml");
        assert_eq!(parsed.channels.len(), 3);

        let dr1 = &parsed.channels[0];
        assert_eq!(dr1.name, "DR 1");
        assert_eq!(dr1.group, "Nyheder");
        assert_eq!(dr1.epg, "dr1");
        assert_eq!(dr1.logo, "http://lists.test/tv/logos/dr1.png");
        assert_eq!(dr1.url, "http://stream.test/dr1.m3u8");
        assert_eq!(
            dr1.headers.get("User-Agent").map(String::as_str),
            Some("CustomUA/1.0")
        );
        assert_eq!(
            dr1.headers.get("Referer").map(String::as_str),
            Some("http://ref.test/")
        );

        let tv2 = &parsed.channels[1];
        assert_eq!(tv2.name, "TV 2 HD");
        assert_eq!(tv2.group, "Underholdning");
        assert_eq!(tv2.url, "http://lists.test/tv/channels/tv2.m3u8");
        assert_eq!(
            tv2.headers.get("User-Agent").map(String::as_str),
            Some("PipeUA")
        );
        assert_eq!(
            tv2.headers.get("Referer").map(String::as_str),
            Some("http://pipe.test/")
        );
        assert_eq!(
            tv2.headers.get("Origin").map(String::as_str),
            Some("http://origin.test")
        );

        let dr2 = &parsed.channels[2];
        assert_eq!(dr2.name, "DR 2");
        assert_eq!(dr2.group, "");
        assert_eq!(
            dr2.headers.get("User-Agent").map(String::as_str),
            Some(DEFAULT_UA)
        );
        let ids: HashSet<&str> = parsed.channels.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids.len(), 3);
    }

    #[test]
    fn m3u_skips_duplicate_urls_category_headings_and_relative_without_base() {
        let playlist = "#EXTM3U\n\
#EXTINF:-1,### SPORTS CHANNELS ###\n\
http://stream.test/heading.m3u8\n\
#EXTINF:-1,DR 1\n\
http://stream.test/dr1.m3u8\n\
#EXTINF:-1,DR 1 again\n\
http://stream.test/dr1.m3u8\n\
#EXTINF:-1,DR 1 query differs\n\
http://stream.test/dr1.m3u8?x=1\n\
#EXTINF:-1,Relative\n\
relative/channel.m3u8\n";
        let parsed = parse_playlist(playlist, None).unwrap();
        let names: Vec<&str> = parsed.channels.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, vec!["DR 1", "DR 1 query differs"]);
        assert_eq!(parsed.guide, "");
    }

    #[test]
    fn m3u_hls_master_manifest_is_one_channel() {
        let manifest = "#EXTM3U\n\
#EXT-X-VERSION:3\n\
#EXT-X-STREAM-INF:BANDWIDTH=1280000,RESOLUTION=640x360\n\
low/index.m3u8\n\
#EXT-X-STREAM-INF:BANDWIDTH=2560000,RESOLUTION=1280x720\n\
high/index.m3u8\n";
        let base = "http://cdn.test/live/channel-a/master.m3u8";
        let parsed = parse_playlist(manifest, Some(base)).unwrap();
        assert_eq!(parsed.channels.len(), 1);
        let ch = &parsed.channels[0];
        assert_eq!(ch.url, base);
        assert_eq!(ch.name, "master.m3u8");
        assert_eq!(ch.group, "Direct stream");
        assert_eq!(
            ch.headers.get("User-Agent").map(String::as_str),
            Some(DEFAULT_UA)
        );
        assert!(parse_playlist(manifest, None).is_err());
    }

    #[test]
    fn m3u_media_manifest_is_one_channel_and_not_variants() {
        let manifest = "#EXTM3U\n\
#EXT-X-TARGETDURATION:6\n\
#EXTINF:6.0,\n\
seg1.ts\n\
#EXTINF:6.0,\n\
seg2.ts\n";
        let base = "http://cdn.test/live/channel-b/index.m3u8";
        let parsed = parse_playlist(manifest, Some(base)).unwrap();
        assert_eq!(parsed.channels.len(), 1);
        assert_eq!(parsed.channels[0].url, base);
        assert_eq!(parsed.channels[0].name, "index.m3u8");
    }

    #[test]
    fn m3u_direct_video_url_falls_back_to_single_channel() {
        let parsed = parse_playlist("not a playlist, just text", Some("http://cdn.test/Vikings%20S01E01.mp4?token=1")).unwrap();
        assert_eq!(parsed.channels.len(), 1);
        let ch = &parsed.channels[0];
        assert_eq!(ch.name, "Vikings S01E01.mp4");
        assert_eq!(ch.url, "http://cdn.test/Vikings%20S01E01.mp4?token=1");
        assert_eq!(ch.group, "Direct stream");
        // A plain .m3u8 URL is an HLS manifest, not a direct video file.
        let hls = parse_playlist("", Some("http://cdn.test/live/index.m3u8")).unwrap();
        assert!(hls.channels.is_empty());
    }

    #[test]
    fn m3u_header_guide_alias_and_plain_direct_fallback() {
        // No #EXTM3U header, no EXTINF name -> tvg-name, and no guide.
        let playlist = "#EXTINF:-1 tvg-name=\"Fallback Name\"\n\
http://stream.test/x.ts\n";
        let parsed = parse_playlist(playlist, None).unwrap();
        assert_eq!(parsed.channels.len(), 1);
        assert_eq!(parsed.channels[0].name, "Fallback Name");
        assert_eq!(parsed.guide, "");

        // A relative media URL with no #EXTM3U header and no channel name is
        // not treated as a channel (same rule as the legacy web UI).
        let odd = "#EXTINF:-1\n\
relative.ts\n";
        let parsed = parse_playlist(odd, Some("http://lists.test/p.m3u")).unwrap();
        assert!(parsed.channels.is_empty());
    }

    #[test]
    fn xmltv_time_parses_offsets_and_rejects_garbage() {
        let utc = xmltv_time_ms("20261225200000 +0000").unwrap();
        assert_eq!(utc, 1_798_228_800_000);
        assert_eq!(xmltv_time_ms("20261225200000").unwrap(), utc);
        assert_eq!(xmltv_time_ms("202612252000").unwrap(), utc);
        assert_eq!(xmltv_time_ms("20261225210000 +0100").unwrap(), utc);
        assert_eq!(xmltv_time_ms("20261225150000-0500").unwrap(), utc);
        assert_eq!(xmltv_time_ms("20261225200000 -0130").unwrap(), utc + 90 * 60_000);
        assert_eq!(xmltv_time_ms("19700101000000 +0000").unwrap(), 0);
        assert_eq!(xmltv_time_ms("nonsense"), None);
        assert_eq!(xmltv_time_ms("20261225200000 +01"), None);
        assert_eq!(xmltv_time_ms("20261325200000"), None);
        assert_eq!(xmltv_time_ms("20261225200000 +0100 trailing"), None);
    }

    #[test]
    fn xmltv_parses_programmes_entities_horizon_and_aliases() {
        let now = 1_798_228_800_000i64; // 2026-12-25T20:00:00Z
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<!-- guide -->
<tv generator-info-name="test">
  <channel id="dr1"><display-name>DR 1</display-name><display-name>DR1 HD</display-name></channel>
  <channel id="empty"><display-name>Empty</display-name></channel>
  <programme start="20261225203000 +0100" stop="20261225213000 +0100" channel="dr1">
    <title>Nyheder &amp; sport</title>
    <sub-title><![CDATA[Live <nu>]]></sub-title>
    <desc>Aftenens &#x2013; nyheder</desc>
    <category>News</category>
  </programme>
  <programme start="20261225190000 +0000" stop="20261225200000 +0000" channel="dr1">
    <title>Før nyhederne</title>
  </programme>
  <programme start="20261225220000 +0000" stop="20261225230000 +0000" channel="dr1">
    <title>Sent</title>
  </programme>
  <programme start="20261220120000 +0000" stop="20261220130000 +0000" channel="dr1">
    <title>Too old</title>
  </programme>
  <programme start="20261228120000 +0000" stop="20261228130000 +0000" channel="dr1">
    <title>Too far ahead</title>
  </programme>
  <programme start="20261225220000 +0000" stop="20261225230000 +0000" channel="nope">
    <title>Unknown channel</title>
  </programme>
</tv>"#;
        let guide = parse_xmltv(xml, now).unwrap();
        let dr1 = guide.get("dr1").expect("dr1 schedule");
        let titles: Vec<&str> = dr1.iter().map(|p| p.title.as_str()).collect();
        assert_eq!(
            titles,
            vec!["Før nyhederne", "Nyheder & sport", "Sent"]
        );
        let first = &dr1[1];
        assert_eq!(first.start, now - 1_800_000);
        assert_eq!(first.stop, now + 1_800_000);
        assert_eq!(first.subtitle, "Live <nu>");
        assert_eq!(first.desc, "Aftenens – nyheder");
        assert_eq!(first.category, "News");
        assert_eq!(dr1[0].start, now - 3_600_000);
        assert!(guide.get("DR 1").is_some());
        assert_eq!(guide.get("DR 1").unwrap().len(), 3);
        assert!(guide.get("DR1 HD").is_some());
        assert!(guide.get("Empty").is_none());
        assert!(guide.get("nope").is_some());
    }

    #[test]
    fn xmltv_rejects_non_tv_root() {
        assert!(parse_xmltv("<html><body>no</body></html>", 0).is_err());
        assert!(parse_xmltv("not xml at all", 0).is_err());
        assert!(parse_xmltv("<?xml version=\"1.0\"?><tv></tv>", 0).is_ok());
        assert!(parse_xmltv("<!DOCTYPE tv SYSTEM \"xmltv.dtd\"><tv></tv>", 0).is_ok());
    }

    #[test]
    fn xtream_normalizes_server_url() {
        assert_eq!(
            normalize_xtream_server("http://server.test:8080/player_api.php?username=a#x").as_deref(),
            Some("http://server.test:8080/")
        );
        assert_eq!(
            normalize_xtream_server("https://server.test/sub/player_api.php/").as_deref(),
            Some("https://server.test/sub/")
        );
        assert_eq!(
            normalize_xtream_server(" http://server.test/live ").as_deref(),
            Some("http://server.test/live/")
        );
        assert_eq!(normalize_xtream_server("ftp://server.test"), None);
        assert_eq!(normalize_xtream_server("not a url"), None);
    }

    #[test]
    fn xtream_builds_direct_and_constructed_urls() {
        let categories = r#"[
            {"category_id": "1", "category_name": " Sport "},
            {"category_id": "2", "category_name": ""}
        ]"#;
        let streams = r#"[
            {"stream_id": 10, "name": " DR 1 ", "category_id": "1", "epg_channel_id": "dr1",
             "stream_icon": "http://img.test/dr1.png", "direct_source": "http://direct.test/dr1.m3u8"},
            {"stream_id": "11", "name": "TV 2", "category_id": 2, "tvg_id": "tv2",
             "container_extension": ".m3u8", "stream_icon": "logos/tv2.png"},
            {"stream_id": 12, "name": "TV 2 duplicate", "category_id": "1", "tvg_id": "tv2b"},
            {"stream_id": 13, "name": "", "category_id": "1"},
            {"stream_id": 14, "name": "Bad direct", "category_id": "1", "direct_source": "notaurl"},
            {"stream_id": 15, "name": "Direct duplicate", "direct_source": "http://direct.test/dr1.m3u8"}
        ]"#;
        let out = xtream_build_channels(
            "http://xt.test:8080/player_api.php?username=u",
            "user name",
            "p@ss/w",
            categories,
            streams,
        )
        .unwrap();
        assert_eq!(out.guide_url, "http://xt.test:8080/xmltv.php?username=user+name&password=p%40ss%2Fw");
        let names: Vec<&str> = out.channels.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, vec!["DR 1", "TV 2", "TV 2 duplicate", "Bad direct"]);

        let dr1 = &out.channels[0];
        assert_eq!(dr1.url, "http://direct.test/dr1.m3u8");
        assert_eq!(dr1.group, "Sport");
        assert_eq!(dr1.epg, "dr1");
        assert_eq!(dr1.logo, "http://img.test/dr1.png");
        assert_eq!(
            dr1.headers.get("User-Agent").map(String::as_str),
            Some(DEFAULT_UA)
        );
        assert_eq!(dr1.id, channel_id(&dr1.url));

        // Constructed URL with encoded path segments; empty category name = "".
        let tv2 = &out.channels[1];
        assert_eq!(
            tv2.url,
            "http://xt.test:8080/live/user%20name/p%40ss%2Fw/11.m3u8"
        );
        assert_eq!(tv2.group, "");
        assert_eq!(tv2.epg, "tv2");
        assert_eq!(tv2.logo, "");
        // Default extension ts when container_extension is missing.
        let dup = &out.channels[2];
        assert_eq!(
            dup.url,
            "http://xt.test:8080/live/user%20name/p%40ss%2Fw/12.ts"
        );
        // Invalid direct_source falls back to the constructed URL.
        let bad = &out.channels[3];
        assert_eq!(
            bad.url,
            "http://xt.test:8080/live/user%20name/p%40ss%2Fw/14.ts"
        );
        // Same playback URL as DR 1 was deduplicated, not listed again.
        assert_eq!(out.channels.len(), 4);
    }

    #[test]
    fn xtream_response_errors_and_data_wrapper() {
        let err = xtream_build_channels("http://xt.test", "u", "p", "{}", "[]").unwrap_err();
        assert_eq!(err, "Invalid Xtream response. Check the credentials.");
        let err = xtream_build_channels("http://xt.test", "u", "p", "not json", "[]").unwrap_err();
        assert_eq!(err, "Invalid Xtream response. Check the credentials.");
        let wrapped = r#"{"data":[{"category_id":1,"category_name":"News"}]}"#;
        let streams = r#"{"data":[{"stream_id":1,"name":"One","category_id":1}]}"#;
        let out = xtream_build_channels("http://xt.test/", "u", "p", wrapped, streams).unwrap();
        assert_eq!(out.channels.len(), 1);
        assert_eq!(out.channels[0].group, "News");
        assert_eq!(out.channels[0].url, "http://xt.test/live/u/p/1.ts");
        assert_eq!(out.guide_url, "http://xt.test/xmltv.php?username=u&password=p");
        assert!(xtream_build_channels("ftp://xt.test", "u", "p", "[]", "[]").is_err());
    }

    /// Tiny HTTP server for local tests: `handler` gets the first request line
    /// and returns `(status, body)`.
    async fn start_test_server(
        handler: impl Fn(&str) -> (u16, String) + Send + Sync + 'static,
    ) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;
        let handler = std::sync::Arc::new(handler);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                let handler = handler.clone();
                tokio::spawn(async move {
                    let mut buf = Vec::new();
                    let mut tmp = [0u8; 2048];
                    loop {
                        let Ok(n) = socket.read(&mut tmp).await else {
                            return;
                        };
                        if n == 0 {
                            break;
                        }
                        buf.extend_from_slice(&tmp[..n]);
                        if buf.windows(4).any(|w| w == b"\r\n\r\n") {
                            break;
                        }
                    }
                    let request = String::from_utf8_lossy(&buf).into_owned();
                    let first = request.lines().next().unwrap_or("").to_string();
                    let (status, body) = handler(&first);
                    let reply = format!(
                        "HTTP/1.1 {status} Test\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = socket.write_all(reply.as_bytes()).await;
                    let _ = socket.shutdown().await;
                });
            }
        });
        format!("http://{addr}")
    }

    #[tokio::test]
    async fn load_xtream_fetches_both_actions_from_local_server() {
        let requests = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let seen = requests.clone();
        let base = start_test_server(move |line| {
            seen.lock().unwrap().push(line.to_string());
            if line.contains("action=get_live_categories") {
                (
                    200,
                    r#"[{"category_id":"7","category_name":"Films"}]"#.to_string(),
                )
            } else if line.contains("action=get_live_streams") {
                (
                    200,
                    r#"[{"stream_id":55,"name":"Kanal 55","category_id":"7","container_extension":"ts"}]"#.to_string(),
                )
            } else {
                (404, "no".to_string())
            }
        })
        .await;

        let out = load_xtream(&format!("{base}/player_api.php?old=1"), "alice", "s3cret").await.unwrap();
        assert_eq!(out.channels.len(), 1);
        let ch = &out.channels[0];
        assert_eq!(ch.name, "Kanal 55");
        assert_eq!(ch.group, "Films");
        assert_eq!(ch.url, format!("{base}/live/alice/s3cret/55.ts"));
        assert_eq!(out.guide_url, format!("{base}/xmltv.php?username=alice&password=s3cret"));

        let seen = requests.lock().unwrap();
        assert_eq!(seen.len(), 2);
        for line in seen.iter() {
            assert!(line.starts_with("GET /player_api.php?"), "{line}");
            assert!(line.contains("username=alice"), "{line}");
            assert!(line.contains("password=s3cret"), "{line}");
        }
        assert!(seen.iter().any(|l| l.contains("action=get_live_categories")));
        assert!(seen.iter().any(|l| l.contains("action=get_live_streams")));
    }

    #[tokio::test]
    async fn xtream_invalid_credentials_from_local_server_keeps_short_error() {
        let base = start_test_server(|_| (200, "<html>login failed</html>".to_string())).await;
        let err = load_xtream(&base, "alice", "secretpw").await.unwrap_err();
        assert_eq!(err, "Invalid Xtream response. Check the credentials.");
        assert!(!err.contains("alice") && !err.contains("secretpw") && !err.contains("127.0.0.1"));
    }

    #[tokio::test]
    async fn xtream_refused_login_reports_credentials_not_http_status() {
        let base = start_test_server(|_| (403, String::new())).await;
        let err = load_xtream(&base, "alice", "secretpw").await.unwrap_err();
        assert_eq!(
            err,
            "The server refused the login. Check the username and password."
        );
        assert!(!err.contains("alice") && !err.contains("secretpw") && !err.contains("127.0.0.1"));
    }

    #[tokio::test]
    async fn xtream_other_http_errors_keep_the_status_message() {
        let base = start_test_server(|_| (502, "bad gateway".to_string())).await;
        let err = load_xtream(&base, "alice", "secretpw").await.unwrap_err();
        assert_eq!(err, "The server returned HTTP 502.");
    }

    #[test]
    fn stalker_portal_base_url_does_not_double_c() {
        assert_eq!(
            stalker_portal_base_url("http://portal.test:8080"),
            "http://portal.test:8080/c/"
        );
        assert_eq!(
            stalker_portal_base_url("http://portal.test:8080/c/"),
            "http://portal.test:8080/c/"
        );
        assert_eq!(
            stalker_portal_base_url("http://portal.test:8080/c/portal.php"),
            "http://portal.test:8080/c/"
        );
        assert_eq!(
            stalker_portal_base_url("http://portal.test:8080/portal.php"),
            "http://portal.test:8080/c/"
        );
        assert_eq!(
            stalker_portal_endpoint("http://portal.test:8080/c/"),
            "http://portal.test:8080/c/portal.php"
        );
    }

    #[tokio::test]
    async fn load_stalker_and_create_link_against_local_server() {
        let requests = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let seen = requests.clone();
        let base = start_test_server(move |line| {
            seen.lock().unwrap().push(line.to_string());
            let body = if line.contains("action=handshake") {
                r#"{"js":{"token":"tok-1"}}"#.to_string()
            } else if line.contains("action=get_genres") {
                r#"{"js":{"data":[{"id":"3","title":"Nyheder"}]}}"#.to_string()
            } else if line.contains("action=get_ordered_list") && line.contains("p=1") {
                r#"{"js":{"data":[
                    {"id":"101","name":"DR 1","cmd":"ffmpeg http://cdn.test/live/dr1.mp4","tv_genre_id":"3","xmltv_id":"dr1","logo":"/logos/dr1.png"},
                    {"id":"102","name":"TV 2","cmd":"auto http://cdn.test/live/tv2.m3u8","tv_genre_id":"99"}
                ]}}"#
                .to_string()
            } else if line.contains("action=get_ordered_list") {
                r#"{"js":{"data":[]}}"#.to_string()
            } else if line.contains("action=create_link") {
                r#"{"js":{"cmd":"ffmpeg http://cdn.test/fresh/dr1.m3u8"}}"#.to_string()
            } else {
                "{}".to_string()
            };
            (200, body)
        })
        .await;

        let loaded = load_stalker(&format!("{base}/c/portal.php"), "aa:bb:cc:dd:ee:ff", "user1", "pass1")
            .await
            .unwrap();
        assert_eq!(loaded.token, "tok-1");
        assert_eq!(loaded.channels.len(), 2);

        let dr1 = &loaded.channels[0];
        assert_eq!(dr1.id, "stalker:101");
        assert_eq!(dr1.name, "DR 1");
        assert_eq!(dr1.url, "http://cdn.test/live/dr1.mp4");
        assert_eq!(dr1.group, "Nyheder");
        assert_eq!(dr1.epg, "dr1");
        assert_eq!(dr1.logo, format!("{base}/logos/dr1.png"));
        assert_eq!(dr1.stalker_command, "ffmpeg http://cdn.test/live/dr1.mp4");
        assert_eq!(
            dr1.headers.get("Authorization").map(String::as_str),
            Some("Bearer tok-1")
        );
        assert_eq!(
            dr1.headers.get("User-Agent").map(String::as_str),
            Some(STALKER_UA)
        );
        assert_eq!(
            dr1.headers.get("Cookie").map(String::as_str),
            Some("mac=AA:BB:CC:DD:EE:FF; stb_lang=en; timezone=UTC")
        );
        assert_eq!(
            dr1.headers.get("X-User-Agent").map(String::as_str),
            Some("Model: MAG254; Link: Ethernet")
        );
        // Portal URL with /c/ must not double the path in the Referer.
        let expected_referer = format!("{base}/c/");
        assert_eq!(
            dr1.headers.get("Referer").map(String::as_str),
            Some(expected_referer.as_str())
        );

        let tv2 = &loaded.channels[1];
        assert_eq!(tv2.url, "http://cdn.test/live/tv2.m3u8");
        assert_eq!(tv2.group, "");
        assert_eq!(tv2.id, "stalker:102");

        let link = stalker_create_link(
            &format!("{base}/c/portal.php"),
            "aa:bb:cc:dd:ee:ff",
            "user1",
            "pass1",
            "tok-1",
            dr1.stalker_command.as_str(),
        )
        .await
        .unwrap();
        assert_eq!(link.url, "http://cdn.test/fresh/dr1.m3u8");
        assert_eq!(link.token, "tok-1");
        assert_eq!(
            link.headers.get("Authorization").map(String::as_str),
            Some("Bearer tok-1")
        );

        let requests = requests.lock().unwrap();
        assert!(requests.iter().any(|l| l.contains("type=stb") && l.contains("action=handshake")));
        assert!(requests.iter().any(|l| l.starts_with("GET /c/portal.php?") && l.contains("token=tok-1")));
        assert!(requests.iter().any(|l| l.contains("action=get_ordered_list") && l.contains("p=2")));
        assert!(requests.iter().any(|l| l.contains("action=create_link") && l.contains("cmd=ffmpeg")));
        assert!(requests.iter().all(|l| !l.contains("token=tok-1") || l.contains("type=itv")));
    }

    #[tokio::test]
    async fn stalker_create_link_retries_with_fresh_handshake() {
        let base = start_test_server(|line| {
            if line.contains("action=handshake") {
                (200, r#"{"js":{"token":"new-token"}}"#.to_string())
            } else if line.contains("action=create_link") && line.contains("token=new-token") {
                (200, r#"{"js":{"cmd":"ffmpeg http://cdn.test/fresh.m3u8"}}"#.to_string())
            } else if line.contains("action=create_link") {
                (200, r#"{"js":{}}"#.to_string())
            } else {
                (500, "unexpected".to_string())
            }
        })
        .await;
        let link = stalker_create_link(
            &format!("{base}/portal.php"),
            "AA:BB:CC:DD:EE:FF",
            "",
            "",
            "expired-token",
            "ffmpeg http://cdn.test/old.m3u8",
        )
        .await
        .unwrap();
        assert_eq!(link.url, "http://cdn.test/fresh.m3u8");
        assert_eq!(link.token, "new-token");
        assert_eq!(
            link.headers.get("Authorization").map(String::as_str),
            Some("Bearer new-token")
        );
    }

    #[test]
    fn stalker_helpers_normalize_and_extract() {
        assert_eq!(to_stalker_playable_url("ffmpeg http://cdn.test/a.mp4"), "http://cdn.test/a.mp4");
        assert_eq!(to_stalker_playable_url("  AUTO   http://cdn.test/b.m3u8 extra"), "http://cdn.test/b.m3u8");
        assert_eq!(to_stalker_playable_url("http://cdn.test/c.ts"), "http://cdn.test/c.ts");
        assert_eq!(stalker_portal_endpoint("http://p.test/stalker_portal/"), "http://p.test/stalker_portal/portal.php");
        assert_eq!(stalker_portal_endpoint("http://p.test/portal.php"), "http://p.test/portal.php");
        assert_eq!(stalker_portal_base_url("http://p.test/stalker_portal/portal.php"), "http://p.test/stalker_portal/c/");
        assert_eq!(stalker_portal_base_url("http://p.test/"), "http://p.test/c/");
        assert_eq!(normalize_stalker(" http://p.test/ ", " aa:bb ", " u ", " p ").mac, "AA:BB");
        let settings = normalize_stalker("http://p.test/", "aa:bb", "", "");
        let headers = stalker_base_headers(&settings);
        assert_eq!(headers.get("Cookie").map(String::as_str), Some("mac=AA:BB; stb_lang=en; timezone=UTC"));
        // fetch helper rejects non-http URLs without any network access.
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let err = rt.block_on(fetch_live_document("file:///etc/passwd", &headers_of(&[]))).unwrap_err();
        assert_eq!(err, "Invalid URL.");
    }
}
