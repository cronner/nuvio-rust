use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubtitleCueItem {
    pub index: usize,
    pub time_ms: i64,
    pub time_label: String,
    pub text: String,
}

/// En undertekstlinje med både start- og sluttid, klar til visning i den
/// indbyggede Android TV-afspiller.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SubtitleCueSpan {
    pub start_ms: i64,
    pub end_ms: i64,
    pub text: String,
}

struct RawCue {
    start_ms: i64,
    end_ms: Option<i64>,
    text: String,
}

/// Parses SRT, WebVTT, ASS/SSA, or TTML/DFXP subtitle text into sorted cue entries for AutoSync.
pub fn parse_subtitle_cues(raw: &str) -> Vec<SubtitleCueItem> {
    parse_raw_cues(raw)
        .into_iter()
        .enumerate()
        .map(|(index, cue)| SubtitleCueItem {
            index,
            time_ms: cue.start_ms,
            time_label: format_cue_clock(cue.start_ms),
            text: cue.text,
        })
        .collect()
}

/// Som `parse_subtitle_cues`, men beholder sluttiden og kan fjerne
/// SDH-markeringer som `[musik]` og `(grin)`.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(crate) fn parse_subtitle_spans(raw: &str, strip_sdh: bool) -> Vec<SubtitleCueSpan> {
    let mut cues = parse_raw_cues(raw);
    if strip_sdh {
        for cue in &mut cues {
            cue.text = strip_sdh_markers(&cue.text);
        }
        cues.retain(|cue| !cue.text.is_empty());
    }
    let count = cues.len();
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let start = cues[i].start_ms.max(0);
        // Mangler sluttiden (eller er den ugyldig), vises linjen indtil den
        // næste begynder, dog højst otte sekunder.
        let fallback = if i + 1 < count {
            cues[i + 1].start_ms.min(start + 8000)
        } else {
            start + 5000
        };
        let end = match cues[i].end_ms {
            Some(end) if end > start => end,
            _ => fallback.max(start + 500),
        };
        out.push(SubtitleCueSpan {
            start_ms: start,
            end_ms: end,
            text: cues[i].text.clone(),
        });
    }
    out
}

fn parse_raw_cues(raw: &str) -> Vec<RawCue> {
    let cleaned = raw
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let sample: String = cleaned
        .chars()
        .take(4096)
        .collect::<String>()
        .to_ascii_lowercase();
    let mut cues = if sample.contains("[events]") && sample.contains("dialogue:") {
        parse_ass_cues(&cleaned)
    } else if (sample.contains("<tt") || sample.contains("ttml")) && sample.contains("<p") {
        parse_ttml_cues(&cleaned)
    } else {
        parse_timed_text_cues(&cleaned)
    };
    cues.sort_by_key(|cue| cue.start_ms);
    // Ugyldige eller manglende sluttider gøres til `None`, så de kan udfyldes
    // ud fra næste linje.
    for cue in &mut cues {
        if let Some(end) = cue.end_ms
            && end <= cue.start_ms
        {
            cue.end_ms = None;
        }
    }
    cues
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn strip_sdh_markers(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut depth_square = 0usize;
    let mut depth_round = 0usize;
    for ch in input.chars() {
        match ch {
            '[' => depth_square += 1,
            ']' => depth_square = depth_square.saturating_sub(1),
            '(' => depth_round += 1,
            ')' => depth_round = depth_round.saturating_sub(1),
            _ if depth_square == 0 && depth_round == 0 => out.push(ch),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// SRT and WebVTT share `start --> end` timing lines. Scanning line by line
/// also skips WebVTT headers, NOTE/STYLE blocks and cue ids without breaking on
/// blank lines that contain spaces.
fn parse_timed_text_cues(text: &str) -> Vec<RawCue> {
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let timing = |line: &str| -> Option<(i64, Option<i64>)> {
        let (start_raw, end_raw) = line.split_once("-->")?;
        let start_ms = parse_timestamp_ms(start_raw.trim())?;
        Some((start_ms, parse_timestamp_ms(end_raw.trim())))
    };
    let mut cues = Vec::new();
    let mut i = 0usize;
    while i < lines.len() {
        let Some((start_ms, end_ms)) = timing(lines[i]) else {
            i += 1;
            continue;
        };
        if let Some(end_ms) = end_ms
            && end_ms <= start_ms
        {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        let mut parts: Vec<&str> = Vec::new();
        while j < lines.len() && !lines[j].is_empty() && timing(lines[j]).is_none() {
            parts.push(lines[j]);
            j += 1;
        }
        let body = strip_tags_and_ass(&parts.join(" "));
        if !body.is_empty() {
            cues.push(RawCue {
                start_ms,
                end_ms,
                text: body,
            });
        }
        i = j.max(i + 1);
    }
    cues
}

fn strip_prefix_ci<'a>(input: &'a str, prefix: &str) -> Option<&'a str> {
    let head = input.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| &input[prefix.len()..])
}

/// ASS/SSA events. Reads the `Format:` line so custom field orders work,
/// instead of assuming the default ten columns with Text at the end.
fn parse_ass_cues(text: &str) -> Vec<RawCue> {
    let mut cues = Vec::new();
    let mut in_events = false;
    let mut field_count = 10usize;
    let mut start_idx = 1usize;
    let mut end_idx = 2usize;
    let mut text_idx = 9usize;
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.eq_ignore_ascii_case("[Events]") {
            in_events = true;
            field_count = 10;
            start_idx = 1;
            end_idx = 2;
            text_idx = 9;
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_events = false;
            continue;
        }
        if !in_events {
            continue;
        }
        if let Some(rest) = strip_prefix_ci(line, "Format:") {
            let fields: Vec<String> = rest
                .split(',')
                .map(|field| field.trim().to_ascii_lowercase())
                .collect();
            if !fields.is_empty() {
                field_count = fields.len();
                start_idx = fields.iter().position(|f| f == "start").unwrap_or(1);
                end_idx = fields.iter().position(|f| f == "end").unwrap_or(2);
                text_idx = fields
                    .iter()
                    .position(|f| f == "text")
                    .unwrap_or(field_count.saturating_sub(1));
            }
            continue;
        }
        let Some(rest) = strip_prefix_ci(line, "Dialogue:") else {
            continue;
        };
        let columns = field_count.max(text_idx + 1);
        let parts: Vec<&str> = rest.splitn(columns, ',').collect();
        if parts.len() <= start_idx || parts.len() <= text_idx {
            continue;
        }
        let Some(start_ms) = parse_timestamp_ms(parts[start_idx].trim()) else {
            continue;
        };
        let end_ms = parts.get(end_idx).and_then(|v| parse_timestamp_ms(v.trim()));
        if let Some(end_ms) = end_ms
            && end_ms <= start_ms
        {
            continue;
        }
        let body = strip_tags_and_ass(parts[text_idx]);
        if !body.is_empty() {
            cues.push(RawCue {
                start_ms,
                end_ms,
                text: body,
            });
        }
    }
    cues
}

fn parse_ttml_cues(text: &str) -> Vec<RawCue> {
    let lower = text.to_ascii_lowercase();
    let mut cues = Vec::new();
    let mut pos = 0usize;
    while let Some(rel) = lower[pos..].find("<p") {
        let open = pos + rel;
        let after = open + 2;
        let boundary_ok = lower[after..]
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_whitespace() || c == '>');
        if !boundary_ok {
            pos = after;
            continue;
        }
        let Some(tag_end_rel) = lower[after..].find('>') else {
            break;
        };
        let tag_end = after + tag_end_rel;
        if text[..tag_end].ends_with('/') {
            pos = tag_end + 1;
            continue;
        }
        let Some(close_rel) = lower[tag_end + 1..].find("</p>") else {
            break;
        };
        let close = tag_end + 1 + close_rel;
        let attrs = &text[after..tag_end];
        let body_raw = &text[tag_end + 1..close];
        pos = close + 4;
        let Some(start_raw) = attr_value(attrs, "begin").or_else(|| attr_value(attrs, "start")) else {
            continue;
        };
        let Some(start_ms) = parse_ttml_timestamp(start_raw) else {
            continue;
        };
        let end_ms = attr_value(attrs, "end").and_then(parse_ttml_timestamp);
        if let Some(end_ms) = end_ms
            && end_ms <= start_ms
        {
            continue;
        }
        let body = strip_tags_and_ass(body_raw);
        if !body.is_empty() {
            cues.push(RawCue {
                start_ms,
                end_ms,
                text: body,
            });
        }
    }
    cues
}

fn attr_value<'a>(attrs: &'a str, name: &str) -> Option<&'a str> {
    let lower = attrs.to_ascii_lowercase();
    let mut pos = 0usize;
    while let Some(rel) = lower[pos..].find(name) {
        let at = pos + rel;
        let before_ok = attrs[..at]
            .chars()
            .next_back()
            .is_none_or(|c| c.is_ascii_whitespace());
        let after = at + name.len();
        let after_ok = after < attrs.len()
            && attrs[after..]
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_whitespace() || c == '=');
        if before_ok && after_ok {
            let rest = attrs[after..].trim_start();
            if let Some(rest) = rest.strip_prefix('=') {
                let rest = rest.trim_start();
                let quote = rest.chars().next()?;
                if quote == '"' || quote == '\'' {
                    let body = &rest[1..];
                    return body.find(quote).map(|end| &body[..end]);
                }
            }
        }
        pos = after.max(pos + 1);
    }
    None
}

fn parse_ttml_timestamp(input: &str) -> Option<i64> {
    let token = input.split_whitespace().next()?;
    if let Some(ms) = parse_timestamp_ms(token) {
        return Some(ms.max(0));
    }
    let parts: Vec<&str> = token.split(':').collect();
    if parts.len() == 4 {
        let h = parts[0].parse::<i64>().ok()?;
        let m = parts[1].parse::<i64>().ok()?;
        let s = parts[2].parse::<i64>().ok()?;
        let frames = parts[3].split('.').next()?.parse::<i64>().ok()?;
        return Some((h * 3_600_000 + m * 60_000 + s * 1_000 + frames * 1_000 / 30).max(0));
    }
    if parts.len() > 1 {
        return None;
    }
    let split = token.find(|c: char| c.is_ascii_alphabetic())?;
    let (number, unit) = token.split_at(split);
    let value = number.parse::<f64>().ok()?;
    let multiplier = match unit.to_ascii_lowercase().as_str() {
        "h" => 3_600_000.0,
        "m" => 60_000.0,
        "s" => 1_000.0,
        "ms" => 1.0,
        _ => return None,
    };
    Some(((value * multiplier).round() as i64).max(0))
}

fn parse_timestamp_ms(input: &str) -> Option<i64> {
    let token = input.split_whitespace().next()?.replace(',', ".");
    let parts: Vec<&str> = token.split(':').collect();
    let (h, m, s) = match parts.len() {
        3 => (
            parts[0].parse::<i64>().ok()?,
            parts[1].parse::<i64>().ok()?,
            parts[2].parse::<f64>().ok()?,
        ),
        2 => (
            0,
            parts[0].parse::<i64>().ok()?,
            parts[1].parse::<f64>().ok()?,
        ),
        _ => return None,
    };
    Some(((h * 3600 + m * 60) * 1000) + (s * 1000.0).round() as i64)
}

fn decode_entities(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        let after = &rest[pos..];
        if let Some(semi) = after.find(';').filter(|&i| i <= 12) {
            let entity = &after[1..semi];
            let decoded = match entity {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some(' '),
                _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                    u32::from_str_radix(&entity[2..], 16)
                        .ok()
                        .and_then(char::from_u32)
                }
                _ if entity.starts_with('#') => entity[1..]
                    .parse::<u32>()
                    .ok()
                    .and_then(char::from_u32),
                _ => None,
            };
            if let Some(ch) = decoded {
                out.push(ch);
                rest = &after[semi + 1..];
                continue;
            }
        }
        out.push('&');
        rest = &after[1..];
    }
    out.push_str(rest);
    out
}

fn strip_tags_and_ass(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while !rest.is_empty() {
        let Some(pos) = rest.find(['<', '{', '\\']) else {
            out.push_str(rest);
            break;
        };
        out.push_str(&rest[..pos]);
        let tail = &rest[pos..];
        if let Some(tag) = tail.strip_prefix('<') {
            if let Some(end) = tag.find('>') {
                let name = tag[..end].trim_start().to_ascii_lowercase();
                if name.starts_with("br") {
                    out.push(' ');
                }
                rest = &tag[end + 1..];
                continue;
            }
        } else if let Some(block) = tail.strip_prefix('{') {
            if let Some(end) = block.find('}') {
                rest = &block[end + 1..];
                continue;
            }
        } else if let Some(after_slash) = tail.strip_prefix('\\') {
            let mut chars = after_slash.chars();
            if let Some(next) = chars.next()
                && matches!(next, 'N' | 'n' | 'h')
            {
                out.push(' ');
                rest = &after_slash[next.len_utf8()..];
                continue;
            }
        }
        out.push_str(&tail[..1]);
        rest = &tail[1..];
    }
    decode_entities(&out)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) fn format_cue_clock(ms: i64) -> String {
    let total_secs = (ms.max(0) / 1000) as u64;
    let h = total_secs / 3600;
    let m = (total_secs % 3600) / 60;
    let s = total_secs % 60;
    if h > 0 {
        format!("{h:02}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_srt_and_strips_markup() {
        let raw = "1\r\n00:00:01,500 --> 00:00:03,000\r\n<i>Hello</i> {\\an8}world &amp; more\r\n\r\n2\r\n00:00:04,000 --> 00:00:05,000\r\nSecond line\r\n";
        let cues = parse_subtitle_cues(raw);
        assert_eq!(cues.len(), 2);
        assert_eq!(cues[0].time_ms, 1_500);
        assert_eq!(cues[0].time_label, "00:01");
        assert_eq!(cues[0].text, "Hello world & more");
        assert_eq!(cues[1].text, "Second line");
    }

    #[test]
    fn parses_vtt_with_notes_ids_and_settings() {
        let raw = "WEBVTT\n\nNOTE ignore this\n\ncue-id\n00:01.000 --> 00:02.500 align:start\n<v Bob>Hi there</v>\n\n00:03.000 --> 00:04.000\nNext line\n";
        let cues = parse_subtitle_cues(raw);
        assert_eq!(cues.len(), 2);
        assert_eq!(cues[0].time_ms, 1_000);
        assert_eq!(cues[0].text, "Hi there");
        assert_eq!(cues[1].time_ms, 3_000);
        assert_eq!(cues[1].text, "Next line");
    }

    #[test]
    fn parses_ass_with_format_line_and_skips_bad_ranges() {
        let raw = "[Script Info]\nTitle: Test\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:01.00,0:00:03.00,Default,,0,0,0,,{\\i1}Hello, world\\Nsecond line\nDialogue: 0,0:00:05.00,0:00:02.00,Default,,0,0,0,,Bad range\n";
        let cues = parse_subtitle_cues(raw);
        assert_eq!(cues.len(), 1);
        assert_eq!(cues[0].time_ms, 1_000);
        assert_eq!(cues[0].text, "Hello, world second line");
    }

    #[test]
    fn parses_ttml_with_offsets_entities_and_line_breaks() {
        let raw = "<?xml version=\"1.0\"?><tt xmlns=\"http://www.w3.org/ns/ttml\"><body><div><p begin=\"00:00:01.000\" end=\"00:00:03.000\">Tom &amp; Jerry<br/>line two</p><p begin=\"4s\" end=\"6s\">Next &lt;tag&gt;</p><p begin=\"00:00:07:15\" end=\"00:00:09:00\">Frames</p></div></body></tt>";
        let cues = parse_subtitle_cues(raw);
        assert_eq!(cues.len(), 3);
        assert_eq!(cues[0].time_ms, 1_000);
        assert_eq!(cues[0].text, "Tom & Jerry line two");
        assert_eq!(cues[1].time_ms, 4_000);
        assert_eq!(cues[1].text, "Next <tag>");
        assert_eq!(cues[2].time_ms, 7_500);
        assert_eq!(cues[2].text, "Frames");
    }

    #[test]
    fn formats_cue_clocks_for_minutes_and_hours() {
        assert_eq!(format_cue_clock(-1), "00:00");
        assert_eq!(format_cue_clock(61_000), "01:01");
        assert_eq!(format_cue_clock(3_661_000), "01:01:01");
    }

    #[test]
    fn spans_keep_end_times_and_strip_sdh() {
        let srt = "1\n00:00:01,000 --> 00:00:03,250\n[music] Hello (softly)\n\n2\n00:00:04,000 --> 00:00:05,000\nSecond\n";
        let spans = parse_subtitle_spans(srt, true);
        assert_eq!(spans.len(), 2);
        assert_eq!(spans[0].start_ms, 1_000);
        assert_eq!(spans[0].end_ms, 3_250);
        assert_eq!(spans[0].text, "Hello");
        assert_eq!(spans[1].text, "Second");

        let no_strip = parse_subtitle_spans(srt, false);
        assert_eq!(no_strip[0].text, "[music] Hello (softly)");

        let ass = "[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:02.00,0:00:04.50,Default,,0,0,0,,Hej\n";
        let spans = parse_subtitle_spans(ass, false);
        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].end_ms, 4_500);
    }

    #[test]
    fn spans_fill_missing_end_from_next_cue() {
        let vtt = "WEBVTT\n\n00:01.000 --> \nFirst\n\n00:03.000 --> 00:04.000\nSecond\n";
        let spans = parse_subtitle_spans(vtt, false);
        assert_eq!(spans.len(), 2);
        assert_eq!(spans[0].end_ms, 3_000);
        assert_eq!(spans[1].end_ms, 4_000);
    }
}
