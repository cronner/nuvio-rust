use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubtitleCueItem {
    pub index: usize,
    pub time_ms: i64,
    pub time_label: String,
    pub text: String,
}

/// Parses SRT, WebVTT, or ASS/SSA subtitle text into sorted cue entries for AutoSync.
pub fn parse_subtitle_cues(raw: &str) -> Vec<SubtitleCueItem> {
    let cleaned = raw.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let mut cues = Vec::new();

    if cleaned.contains("[Events]") && cleaned.contains("Dialogue:") {
        for line in cleaned.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("Dialogue:") {
                let parts: Vec<&str> = rest.splitn(10, ',').collect();
                if parts.len() == 10
                    && let Some(start_ms) = parse_timestamp_ms(parts[1].trim())
                {
                    let text = strip_tags_and_ass(parts[9].trim());
                    if !text.is_empty() {
                        cues.push((start_ms, text));
                    }
                }
            }
        }
    } else {
        for block in cleaned.split("\n\n") {
            let lines: Vec<&str> = block
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .collect();
            let Some(arrow_idx) = lines.iter().position(|l| l.contains("-->")) else {
                continue;
            };
            let timing = lines[arrow_idx];
            let Some((start_str, _)) = timing.split_once("-->") else {
                continue;
            };
            let Some(start_ms) = parse_timestamp_ms(start_str.trim()) else {
                continue;
            };
            let text = strip_tags_and_ass(&lines[arrow_idx + 1..].join(" "));
            if !text.is_empty() {
                cues.push((start_ms, text));
            }
        }
    }

    cues.sort_by_key(|(ms, _)| *ms);
    cues.into_iter()
        .enumerate()
        .map(|(index, (time_ms, text))| SubtitleCueItem {
            index,
            time_ms,
            time_label: format_cue_clock(time_ms),
            text,
        })
        .collect()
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

fn strip_tags_and_ass(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_angle = false;
    let mut in_brace = false;
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        if ch == '<' {
            in_angle = true;
            i += 1;
            continue;
        }
        if ch == '>' && in_angle {
            in_angle = false;
            i += 1;
            continue;
        }
        if ch == '{' {
            in_brace = true;
            i += 1;
            continue;
        }
        if ch == '}' && in_brace {
            in_brace = false;
            i += 1;
            continue;
        }
        if !in_angle && !in_brace {
            if ch == '\\' && i + 1 < chars.len() && (chars[i + 1] == 'N' || chars[i + 1] == 'n') {
                out.push(' ');
                i += 2;
                continue;
            }
            out.push(ch);
        }
        i += 1;
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn format_cue_clock(ms: i64) -> String {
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
