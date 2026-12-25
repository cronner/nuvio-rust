use serde::{Deserialize, Serialize};
use std::time::Duration;

pub const DEFAULT_INTRODB_URL: &str = "https://api.introdb.app";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkipChapter {
    pub start_ms: i64,
    pub end_ms: Option<i64>,
    pub title: String,
}

/// Kind of skippable segment from IntroDB. `Credits` is IntroDB's
/// `post_credits` segment (shown after the credits of a movie).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkipKind {
    Intro,
    Recap,
    Outro,
    Credits,
}

impl SkipKind {
    pub fn label_da(self) -> &'static str {
        match self {
            SkipKind::Intro => "Spring intro over",
            SkipKind::Recap => "Spring recap over",
            SkipKind::Outro => "Spring outro over",
            SkipKind::Credits => "Spring eftertekster over",
        }
    }

    pub fn label_en(self) -> &'static str {
        match self {
            SkipKind::Intro => "Skip intro",
            SkipKind::Recap => "Skip recap",
            SkipKind::Outro => "Skip outro",
            SkipKind::Credits => "Skip credits",
        }
    }

    /// True when the matching auto-skip flag is on. Outro and post-credit
    /// segments share the outro flag, like the official settings page.
    pub fn auto_enabled(self, auto_intro: bool, auto_recap: bool, auto_outro: bool) -> bool {
        match self {
            SkipKind::Intro => auto_intro,
            SkipKind::Recap => auto_recap,
            SkipKind::Outro | SkipKind::Credits => auto_outro,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SkipSegment {
    pub kind: SkipKind,
    pub start: f64,
    pub end: f64,
}

impl SkipSegment {
    pub fn contains(&self, pos: f64) -> bool {
        pos >= self.start && pos < self.end
    }
}

#[derive(Debug, Deserialize)]
struct IntroDbResponse {
    #[serde(default)]
    intro: Option<IntroDbSegment>,
    #[serde(default)]
    recap: Option<IntroDbSegment>,
    #[serde(default)]
    outro: Option<IntroDbSegment>,
    #[serde(default)]
    post_credits: Option<IntroDbSegment>,
}

#[derive(Debug, Deserialize)]
struct IntroDbSegment {
    #[serde(default)]
    start_sec: Option<f64>,
    #[serde(default)]
    end_sec: Option<f64>,
    #[serde(default)]
    start_ms: Option<i64>,
    #[serde(default)]
    end_ms: Option<i64>,
}

impl IntroDbSegment {
    fn bounds(&self) -> Option<(f64, f64)> {
        let start = self
            .start_sec
            .or_else(|| self.start_ms.map(|ms| ms as f64 / 1000.0))?;
        let end = self
            .end_sec
            .or_else(|| self.end_ms.map(|ms| ms as f64 / 1000.0))?;
        if !start.is_finite() || !end.is_finite() || start < 0.0 || end <= start {
            return None;
        }
        Some((start, end))
    }
}

/// Builds the IntroDB `/segments` URL for a series episode or a movie.
/// An empty base URL falls back to the public IntroDB service.
pub fn introdb_segments_url(
    base_url: &str,
    imdb_id: &str,
    season: Option<i32>,
    episode: Option<i32>,
) -> String {
    let base = base_url.trim().trim_end_matches('/');
    let base = if base.is_empty() {
        DEFAULT_INTRODB_URL
    } else {
        base
    };
    let imdb = imdb_id.trim();
    match (season, episode) {
        (Some(s), Some(e)) => {
            format!("{base}/segments?imdb_id={imdb}&season={s}&episode={e}")
        }
        _ => format!("{base}/segments?imdb_id={imdb}&is_movie=true"),
    }
}

/// Parses an IntroDB segments response into the segments our player can skip.
/// Unknown fields and invalid/missing segments are ignored.
pub fn parse_introdb_segments(body: &str) -> Vec<SkipSegment> {
    let Ok(resp) = serde_json::from_str::<IntroDbResponse>(body) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (kind, seg) in [
        (SkipKind::Recap, resp.recap),
        (SkipKind::Intro, resp.intro),
        (SkipKind::Outro, resp.outro),
        (SkipKind::Credits, resp.post_credits),
    ] {
        if let Some((start, end)) = seg.as_ref().and_then(IntroDbSegment::bounds) {
            out.push(SkipSegment { kind, start, end });
        }
    }
    out.sort_by(|a, b| a.start.partial_cmp(&b.start).unwrap_or(std::cmp::Ordering::Equal));
    out
}

/// The segment that covers `pos`, if any. Segments never overlap in
/// practice; a very small lead-in makes the skip button appear just before
/// the segment starts.
pub fn active_skip(segments: &[SkipSegment], pos: f64) -> Option<(usize, &SkipSegment)> {
    const LEAD_IN: f64 = 0.25;
    segments
        .iter()
        .enumerate()
        .find(|(_, seg)| (pos >= seg.start - LEAD_IN && pos < seg.start) || seg.contains(pos))
}

/// Downloads and parses the IntroDB segments for a title. Returns an empty
/// list when the service has no data; network errors are reported as `Err`.
pub async fn fetch_introdb_segments(
    base_url: &str,
    imdb_id: &str,
    season: Option<i32>,
    episode: Option<i32>,
) -> Result<Vec<SkipSegment>, String> {
    let imdb = imdb_id.trim();
    if !imdb.starts_with("tt") {
        return Ok(Vec::new());
    }
    let url = introdb_segments_url(base_url, imdb, season, episode);
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(6))
        .user_agent(format!("Nuvio-rust/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .get(&url)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("IntroDB HTTP {}", resp.status().as_u16()));
    }
    let body = resp.text().await.map_err(|e| e.to_string())?;
    Ok(parse_introdb_segments(&body))
}

#[cfg(test)]
mod skip_tests {
    use super::*;

    #[test]
    fn introdb_url_series_and_movie() {
        assert_eq!(
            introdb_segments_url("https://api.introdb.app/", "tt1234567", Some(2), Some(5)),
            "https://api.introdb.app/segments?imdb_id=tt1234567&season=2&episode=5"
        );
        assert_eq!(
            introdb_segments_url("  ", "tt7654321", None, None),
            "https://api.introdb.app/segments?imdb_id=tt7654321&is_movie=true"
        );
        assert_eq!(
            introdb_segments_url("https://intro.example", "tt1", Some(1), None),
            "https://intro.example/segments?imdb_id=tt1&is_movie=true"
        );
    }

    #[test]
    fn parses_introdb_segments_in_time_order() {
        let body = r#"{
            "imdb_id": "tt1234567", "season": 1, "episode": 2,
            "intro": {"start_sec": 60.5, "end_sec": 95.0, "confidence": 0.9},
            "recap": {"start_sec": 5.0, "end_sec": 25.0},
            "outro": {"start_ms": 2500000, "end_ms": 2620000},
            "post_credits": {"start_sec": 2700.0, "end_sec": 2740.0},
            "ignored_field": true
        }"#;
        let segs = parse_introdb_segments(body);
        assert_eq!(segs.len(), 4);
        assert_eq!(segs[0].kind, SkipKind::Recap);
        assert_eq!((segs[0].start, segs[0].end), (5.0, 25.0));
        assert_eq!(segs[1].kind, SkipKind::Intro);
        assert_eq!((segs[1].start, segs[1].end), (60.5, 95.0));
        assert_eq!(segs[2].kind, SkipKind::Outro);
        assert_eq!((segs[2].start, segs[2].end), (2500.0, 2620.0));
        assert_eq!(segs[3].kind, SkipKind::Credits);
    }

    #[test]
    fn ignores_invalid_segments_and_bad_json() {
        let body = r#"{
            "intro": {"start_sec": 92.0, "end_sec": 40.0},
            "recap": {"start_sec": 5.0},
            "outro": {"start_sec": 2400.0, "end_sec": 2520.0}
        }"#;
        let segs = parse_introdb_segments(body);
        assert_eq!(segs.len(), 1);
        assert_eq!(segs[0].kind, SkipKind::Outro);
        assert!(parse_introdb_segments("not json").is_empty());
        assert!(parse_introdb_segments("{}").is_empty());
    }

    #[test]
    fn active_skip_respects_bounds_and_lead_in() {
        let segs = vec![
            SkipSegment { kind: SkipKind::Recap, start: 5.0, end: 25.0 },
            SkipSegment { kind: SkipKind::Intro, start: 60.0, end: 95.0 },
        ];
        assert!(active_skip(&segs, 4.0).is_none());
        assert_eq!(active_skip(&segs, 4.8).map(|(i, _)| i), Some(0));
        assert_eq!(active_skip(&segs, 10.0).map(|(i, _)| i), Some(0));
        assert!(active_skip(&segs, 25.0).is_none());
        assert_eq!(active_skip(&segs, 59.9).map(|(i, _)| i), Some(1));
        assert!(active_skip(&segs, 95.0).is_none());
    }

    #[test]
    fn auto_skip_flags_match_segment_kinds() {
        assert!(SkipKind::Intro.auto_enabled(true, false, false));
        assert!(SkipKind::Recap.auto_enabled(false, true, false));
        assert!(SkipKind::Outro.auto_enabled(false, false, true));
        assert!(SkipKind::Credits.auto_enabled(false, false, true));
        assert!(!SkipKind::Intro.auto_enabled(false, true, true));
        assert!(!SkipKind::Outro.auto_enabled(true, true, false));
    }
}
