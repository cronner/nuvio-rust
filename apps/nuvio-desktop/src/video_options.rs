use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Valgmuligheder i Indstillinger → Buffer (samme liste som knapperne i UI'et).
/// 192 MB og opefter dækker 4K; 384/768 MB dækker 4K-remux med høj datatakt.
pub const CACHE_MB_PRESETS: [u32; 5] = [36, 96, 192, 384, 768];
pub const READAHEAD_SECS_PRESETS: [u32; 4] = [10, 20, 30, 60];
/// Live-buffer i sekunder bagud i forhold til live (0 = Fra). Værdien snappes
/// til listen som de øvrige buffer-valg.
pub const LIVE_BUFFER_SECS_PRESETS: [u32; 5] = [0, 5, 10, 15, 30];
pub const DEFAULT_CACHE_MB: u32 = 192;
pub const DEFAULT_READAHEAD_SECS: u32 = 30;
pub const DEFAULT_LIVE_BUFFER_SECS: u32 = 10;

/// Lægger en gemt værdi på den nærmeste gyldige bufferstørrelse.
pub fn snap_cache_mb(value: u32) -> u32 {
    snap_to_preset(value, &CACHE_MB_PRESETS)
}

/// Lægger en gemt værdi på det nærmeste gyldige forudlæsning i sekunder.
pub fn snap_readahead_secs(value: u32) -> u32 {
    snap_to_preset(value, &READAHEAD_SECS_PRESETS)
}

/// Lægger en gemt værdi på det nærmeste gyldige live-buffer i sekunder.
pub fn snap_live_buffer_secs(value: u32) -> u32 {
    snap_to_preset(value, &LIVE_BUFFER_SECS_PRESETS)
}

/// Gyldige valg for hardware decoding i Indstillinger.
pub fn normalize_hwdec(key: &str) -> &'static str {
    match key.trim().to_ascii_lowercase().as_str() {
        "safe" => "safe",
        "off" => "off",
        _ => "auto",
    }
}

/// Gyldige valg for video output i Indstillinger.
pub fn normalize_video_output(key: &str) -> &'static str {
    match key.trim().to_ascii_lowercase().as_str() {
        "gpu-next" => "gpu-next",
        "gpu" => "gpu",
        _ => "auto",
    }
}

/// Hastighed mens museknappen holdes nede paa videoen (mpv `speed`).
/// Ugyldig eller uden for 0,25x-4x giver 2x (standarden).
pub fn normalize_hold_speed(value: f64) -> f64 {
    if value.is_finite() && value > 0.0 {
        value.clamp(0.25, 4.0)
    } else {
        2.0
    }
}

/// Lægger `value` på det nærmeste tal i `presets` (det første ved lige afstand).
pub(crate) fn snap_to_preset(value: u32, presets: &[u32]) -> u32 {
    presets
        .iter()
        .copied()
        .min_by_key(|preset| preset.abs_diff(value))
        .unwrap_or(value)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PlaybackOptions {
    pub subtitle_sync: bool,
    pub thorough_sync: bool,
    pub upscale: String,
    pub upscale_mode: String,
    pub svp: bool,
    pub custom_enabled: bool,
    pub custom_config: String,
    /// Navn paa det grafikkort mpv skal bruge (d3d11-adapter). Tom = automatisk.
    pub gpu_adapter: String,
    /// Bufferstørrelse i MiB (mpv `demuxer-max-bytes`). Snappes til `CACHE_MB_PRESETS`.
    pub cache_mb: u32,
    /// Sekunder mpv læser frem. Sættes som både `demuxer-readahead-secs`
    /// (lokale filer) og `cache-secs` (netværk, hvor cache-secs ellers
    /// overstyrer readahead-secs). Snappes til `READAHEAD_SECS_PRESETS`.
    pub readahead_secs: u32,
    /// Live TV: hvor mange sekunder afspilningen starter bagud i forhold til
    /// live, så netværksudsving ikke giver hak. 0 = Fra (spil ved live-kanten).
    /// Snappes til `LIVE_BUFFER_SECS_PRESETS`.
    pub live_buffer_secs: u32,
    /// Hardware decoding: "auto" (standardkæden), "safe" eller "off".
    pub hwdec: String,
    /// Video output: "auto", "gpu-next" eller "gpu".
    pub video_output: String,
    /// Mix alle lydspor ned til stereo (mpv `audio-channels=stereo`).
    pub downmix: bool,
    /// Send HDR-metadata videre til skærmen (mpv `target-colorspace-hint`).
    pub hdr_passthrough: bool,
}

impl Default for PlaybackOptions {
    fn default() -> Self {
        Self {
            subtitle_sync: false,
            thorough_sync: true,
            upscale: "off".into(),
            upscale_mode: "soft".into(),
            svp: false,
            custom_enabled: false,
            custom_config: String::new(),
            gpu_adapter: String::new(),
            cache_mb: DEFAULT_CACHE_MB,
            readahead_secs: DEFAULT_READAHEAD_SECS,
            live_buffer_secs: DEFAULT_LIVE_BUFFER_SECS,
            hwdec: "auto".into(),
            video_output: "auto".into(),
            downmix: false,
            hdr_passthrough: false,
        }
    }
}

/// Upscale filters that the built-in player only applies after it knows the
/// real height of the source (see `player::apply_upscale_for_height`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpscalePlan {
    pub scaler: &'static str,
}

pub struct VideoOptions {
    pub options: Vec<(&'static str, &'static str)>,
    pub config: Option<PathBuf>,
    pub alang: Option<String>,
    pub slang: Option<String>,
    pub upscale: Option<UpscalePlan>,
    pub gpu_adapter: Option<String>,
    pub cache_mb: u32,
    pub readahead_secs: u32,
    /// Live-buffer i sekunder bagud (0 = ingen). Kun live-afspilning.
    pub live_buffer_secs: u32,
    /// Eksplicit video output fra Indstillinger (None = standardkæden).
    pub vo: Option<String>,
    /// Eksplicit hardware decoding ("no" eller "auto-safe"), None = standard.
    pub hwdec: Option<String>,
}

fn normalize_lang_token(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_dash = false;
    for ch in raw.trim().chars() {
        let lower = match ch {
            'á' | 'à' | 'â' | 'ã' | 'Á' | 'À' | 'Â' | 'Ã' => 'a',
            'é' | 'ê' | 'è' | 'É' | 'Ê' | 'È' => 'e',
            'í' | 'ì' | 'î' | 'Í' | 'Ì' | 'Î' => 'i',
            'ó' | 'ô' | 'õ' | 'ò' | 'Ó' | 'Ô' | 'Õ' | 'Ò' => 'o',
            'ú' | 'ù' | 'û' | 'ü' | 'Ú' | 'Ù' | 'Û' | 'Ü' => 'u',
            'ç' | 'Ç' => 'c',
            'ñ' | 'Ñ' => 'n',
            _ => ch.to_ascii_lowercase(),
        };
        if lower == '_' || lower.is_whitespace() || lower == '-' {
            if !out.is_empty() && !prev_dash {
                out.push('-');
                prev_dash = true;
            }
        } else if lower.is_ascii_alphanumeric() {
            out.push(lower);
            prev_dash = false;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out
}

fn expand_single_lang_token(token: &str) -> Vec<String> {
    let expanded: &[&str] = match token {
        "en-us" => &["en-us", "en", "eng"],
        "en-gb" => &["en-gb", "en", "eng"],
        "en" | "eng" | "english" => &["en", "eng"],
        "ja" | "jp" | "jpn" | "japanese" => &["jpn", "ja", "jp"],
        "es-la" | "es-419" | "latino" => &["es-la", "es-419", "spa", "es"],
        "es-es" | "castellano" => &["es-es", "spa", "es"],
        "es" | "spa" | "spanish" | "espanol" => {
            &["es-la", "es-419", "spa", "es", "es-es"]
        }
        "fr" | "fre" | "fra" | "french" => &["fra", "fre", "fr"],
        "de" | "ger" | "deu" | "german" => &["deu", "ger", "de"],
        "it" | "ita" | "italian" => &["ita", "it"],
        "ko" | "kor" | "korean" => &["kor", "ko"],
        "zh-cn" => &["zh-cn", "zho", "chi", "zh"],
        "zh-tw" => &["zh-tw", "zho", "chi", "zh"],
        "zh" | "zho" | "chi" | "chinese" => &["zho", "chi", "zh"],
        "zhc" | "yue" | "cantonese" => &["yue", "zhc", "zho", "chi", "zh"],
        "azb" => &["azb", "aze", "az"],
        "ru" | "rus" | "russian" => &["rus", "ru"],
        _ => {
            let mut list = vec![token.to_string()];
            if let Some((base, _)) = token.split_once('-')
                && !base.is_empty()
            {
                list.push(base.to_string());
            }
            return list;
        }
    };
    expanded.iter().map(|s| (*s).to_string()).collect()
}

/// Expands a user language preference (e.g. `"es-la"`, `"spa"`, `"es-la, eng"`)
/// into a deduplicated comma-separated mpv `alang`/`slang` priority list.
pub fn expand_mpv_lang_list(pref: &str) -> Option<String> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for raw_part in pref.split([',', ';']) {
        let token = normalize_lang_token(raw_part);
        if token.is_empty() {
            continue;
        }
        for code in expand_single_lang_token(&token) {
            if seen.insert(code.clone()) {
                out.push(code);
            }
        }
    }
    if out.is_empty() {
        None
    } else {
        Some(out.join(","))
    }
}

impl VideoOptions {
    pub fn with_languages(mut self, audio_lang: &str, sub_lang: &str) -> Self {
        self.alang = expand_mpv_lang_list(audio_lang);
        self.slang = expand_mpv_lang_list(sub_lang);
        self
    }

    /// Plads til at søge tilbage i MiB (mpv `demuxer-max-back-bytes`).
    /// Højst 128 MiB, så den største buffer (768 MiB) ikke også gemmer 192 MiB bagud.
    pub fn demuxer_max_back_mb(&self) -> u32 {
        (self.cache_mb / 4).clamp(12, 128)
    }

    /// Fælles buffer-optioner til både den indlejrede og den eksterne mpv:
    /// frem-buffer, tilbage-buffer, forudlæsning for lokale filer og forudlæsning for
    /// netværksstreams (`cache-secs` overstyrer `demuxer-readahead-secs`, når
    /// cachen er aktiv). Bruges til VOD og til den eksterne mpv.
    pub fn buffer_options(&self) -> [(&'static str, String); 4] {
        self.buffer_options_with_readahead(self.readahead_secs)
    }

    /// Buffer-optioner til en live-kanal i den indlejrede afspiller. Når
    /// live-bufferen er slået til (0 = Fra), er forudlæsningen det valgte
    /// antal sekunder i stedet for `readahead_secs`, så cachen fyldes
    /// præcist til forsinkelsen og ikke længere frem.
    pub fn live_buffer_options(&self) -> [(&'static str, String); 4] {
        let readahead_secs = if self.live_buffer_secs > 0 {
            self.live_buffer_secs
        } else {
            self.readahead_secs
        };
        self.buffer_options_with_readahead(readahead_secs)
    }

    fn buffer_options_with_readahead(&self, readahead_secs: u32) -> [(&'static str, String); 4] {
        [
            ("demuxer-max-bytes", format!("{}MiB", self.cache_mb)),
            (
                "demuxer-max-back-bytes",
                format!("{}MiB", self.demuxer_max_back_mb()),
            ),
            ("demuxer-readahead-secs", readahead_secs.to_string()),
            ("cache-secs", readahead_secs.to_string()),
        ]
    }
}

impl PlaybackOptions {
    pub fn prepare(&self, anime: bool, cache: &Path) -> Result<VideoOptions, String> {
        let mut options = Vec::new();
        // Upscaling stays out of `options`: `scale`/`cscale` also cost GPU and CPU
        // on sources at 1080p or higher, where there is no detail to recover. The
        // built-in player applies the filter when the source height is known; the
        // external mpv gets everything at once in `launch_mpv_external`.
        let upscale = if self.upscale == "always" || (self.upscale == "anime" && anime) {
            Some(UpscalePlan {
                scaler: match self.upscale_mode.as_str() {
                    "light" => "spline36",
                    "sharp" => "ewa_lanczossharp",
                    _ => "ewa_lanczos",
                },
            })
        } else {
            None
        };
        let hwdec = match normalize_hwdec(&self.hwdec) {
            "off" => Some("no".to_string()),
            "safe" => Some("auto-safe".to_string()),
            _ => None,
        };
        if self.svp {
            let socket = if cfg!(windows) {
                "mpvpipe"
            } else {
                "/tmp/mpvsocket"
            };
            options.extend([
                ("input-ipc-server", socket),
                ("hwdec-codecs", "all"),
                ("hr-seek-framedrop", "no"),
            ]);
            // SVP kraever auto-copy, men et eksplicit valg i Indstillinger vinder.
            if hwdec.is_none() {
                options.push(("hwdec", "auto-copy"));
            }
        }
        let config = if self.custom_enabled && !self.custom_config.trim().is_empty() {
            std::fs::create_dir_all(cache).map_err(|e| e.to_string())?;
            let path = cache.join("custom-mpv.conf");
            std::fs::write(&path, &self.custom_config).map_err(|e| e.to_string())?;
            Some(path)
        } else {
            None
        };
        let gpu_adapter = {
            let trimmed = self.gpu_adapter.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        };
        let cache_mb = snap_cache_mb(self.cache_mb);
        let readahead_secs = snap_readahead_secs(self.readahead_secs);
        let live_buffer_secs = snap_live_buffer_secs(self.live_buffer_secs);
        if self.downmix {
            options.extend([
                ("audio-channels", "stereo"),
                ("audio-normalize-downmix", "yes"),
            ]);
        }
        if self.hdr_passthrough {
            options.push(("target-colorspace-hint", "yes"));
        }
        let vo = match normalize_video_output(&self.video_output) {
            "gpu-next" => Some("gpu-next".to_string()),
            "gpu" => Some("gpu".to_string()),
            _ => None,
        };
        Ok(VideoOptions {
            options,
            config,
            alang: None,
            slang: None,
            upscale,
            gpu_adapter,
            cache_mb,
            readahead_secs,
            live_buffer_secs,
            vo,
            hwdec,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{
        DEFAULT_CACHE_MB, DEFAULT_LIVE_BUFFER_SECS, DEFAULT_READAHEAD_SECS, PlaybackOptions,
        expand_mpv_lang_list, normalize_hwdec, normalize_hold_speed, normalize_video_output,
        snap_cache_mb, snap_live_buffer_secs, snap_readahead_secs,
    };
    use std::path::Path;

    #[test]
    fn upscale_filters_wait_for_the_player_height_check() {
        let always = PlaybackOptions {
            upscale: "always".into(),
            upscale_mode: "sharp".into(),
            ..Default::default()
        };
        let prepared = always.prepare(false, Path::new(".")).expect("prepare");
        assert_eq!(
            prepared.upscale.map(|plan| plan.scaler),
            Some("ewa_lanczossharp")
        );
        assert!(prepared.options.iter().all(|(key, _)| *key != "scale"
            && *key != "cscale"
            && *key != "sigmoid-upscaling"));

        let anime_only = PlaybackOptions {
            upscale: "anime".into(),
            ..Default::default()
        };
        assert!(
            anime_only
                .prepare(false, Path::new("."))
                .expect("prepare")
                .upscale
                .is_none()
        );
        assert_eq!(
            anime_only
                .prepare(true, Path::new("."))
                .expect("prepare")
                .upscale
                .map(|plan| plan.scaler),
            Some("ewa_lanczos")
        );

        assert!(
            PlaybackOptions::default()
                .prepare(true, Path::new("."))
                .expect("prepare")
                .upscale
                .is_none()
        );
    }

    #[test]
    fn buffer_settings_default_to_192_mib_and_30_seconds() {
        let defaults = PlaybackOptions::default();
        assert_eq!(defaults.cache_mb, DEFAULT_CACHE_MB);
        assert_eq!(defaults.readahead_secs, DEFAULT_READAHEAD_SECS);
        assert_eq!(defaults.live_buffer_secs, DEFAULT_LIVE_BUFFER_SECS);

        let prepared = defaults.prepare(false, Path::new(".")).expect("prepare");
        assert_eq!(prepared.cache_mb, 192);
        assert_eq!(prepared.readahead_secs, 30);
        assert_eq!(prepared.live_buffer_secs, 10);
        assert_eq!(
            prepared.live_buffer_options(),
            [
                ("demuxer-max-bytes", "192MiB".to_string()),
                ("demuxer-max-back-bytes", "48MiB".to_string()),
                ("demuxer-readahead-secs", "10".to_string()),
                ("cache-secs", "10".to_string()),
            ]
        );
        assert_eq!(
            prepared.buffer_options(),
            [
                ("demuxer-max-bytes", "192MiB".to_string()),
                ("demuxer-max-back-bytes", "48MiB".to_string()),
                ("demuxer-readahead-secs", "30".to_string()),
                ("cache-secs", "30".to_string()),
            ]
        );
    }

    #[test]
    fn live_buffer_snaps_to_the_ui_presets_and_sets_the_live_delay() {
        assert_eq!(snap_live_buffer_secs(0), 0);
        assert_eq!(snap_live_buffer_secs(2), 0);
        assert_eq!(snap_live_buffer_secs(3), 5);
        assert_eq!(snap_live_buffer_secs(7), 5);
        assert_eq!(snap_live_buffer_secs(12), 10);
        assert_eq!(snap_live_buffer_secs(14), 15);
        assert_eq!(snap_live_buffer_secs(27), 30);
        assert_eq!(snap_live_buffer_secs(999), 30);

        // Fra = ingen forsinkelse.
        let off = PlaybackOptions {
            live_buffer_secs: 0,
            ..Default::default()
        }
        .prepare(false, Path::new("."))
        .expect("prepare");
        assert_eq!(off.live_buffer_secs, 0);
        // Fra bruger den almindelige forudlæsning til live også.
        assert_eq!(
            off.live_buffer_options()[2],
            ("demuxer-readahead-secs", "30".to_string())
        );
        assert_eq!(off.live_buffer_options()[3], ("cache-secs", "30".to_string()));

        // Live-bufferen har sin egen cache-secs og er ikke bundet af
        // forudlæsningen, som kun gælder film og serier.
        let live30 = PlaybackOptions {
            readahead_secs: 10,
            live_buffer_secs: 30,
            ..Default::default()
        }
        .prepare(false, Path::new("."))
        .expect("prepare");
        assert_eq!(live30.live_buffer_secs, 30);
        assert_eq!(live30.readahead_secs, 10);
        // VOD og ekstern mpv beholder forudlæsningen; live bruger live-bufferen.
        assert_eq!(live30.buffer_options()[3], ("cache-secs", "10".to_string()));
        assert_eq!(
            live30.live_buffer_options()[2],
            ("demuxer-readahead-secs", "30".to_string())
        );
        assert_eq!(
            live30.live_buffer_options()[3],
            ("cache-secs", "30".to_string())
        );

        // Gamle indstillinger uden feltet får standarden (10 s).
        let legacy: PlaybackOptions = serde_json::from_str(r#"{"upscale":"off"}"#).unwrap();
        assert_eq!(legacy.live_buffer_secs, DEFAULT_LIVE_BUFFER_SECS);
    }

    #[test]
    fn buffer_settings_snap_to_the_ui_presets() {
        assert_eq!(snap_cache_mb(0), 36);
        assert_eq!(snap_cache_mb(50), 36);
        assert_eq!(snap_cache_mb(70), 96);
        assert_eq!(snap_cache_mb(200), 192);
        assert_eq!(snap_cache_mb(500), 384);
        assert_eq!(snap_cache_mb(600), 768);
        assert_eq!(snap_cache_mb(99_999), 768);
        assert_eq!(snap_readahead_secs(0), 10);
        assert_eq!(snap_readahead_secs(26), 30);
        assert_eq!(snap_readahead_secs(46), 60);
        assert_eq!(snap_readahead_secs(999), 60);
    }

    #[test]
    fn buffer_settings_are_snapped_and_serialized_with_defaults() {
        let mut opts = PlaybackOptions {
            cache_mb: 0,
            readahead_secs: 100_000,
            ..Default::default()
        };
        let prepared = opts.prepare(false, Path::new(".")).expect("prepare");
        assert_eq!(prepared.cache_mb, 36);
        assert_eq!(prepared.readahead_secs, 60);
        let pairs = prepared.buffer_options();
        assert_eq!(pairs[0], ("demuxer-max-bytes", "36MiB".to_string()));
        // Back buffer har en fast bund, saa smaa buffere stadig kan soege tilbage.
        assert_eq!(pairs[1], ("demuxer-max-back-bytes", "12MiB".to_string()));
        assert_eq!(pairs[2], ("demuxer-readahead-secs", "60".to_string()));
        assert_eq!(pairs[3], ("cache-secs", "60".to_string()));

        opts.cache_mb = 200;
        let prepared = opts.prepare(false, Path::new(".")).expect("prepare");
        assert_eq!(prepared.cache_mb, 192);
        assert_eq!(prepared.demuxer_max_back_mb(), 48);

        // Stoerste buffer: bagud-bufferen er loftet paa 128 MiB (ikke 192).
        opts.cache_mb = 768;
        let prepared = opts.prepare(false, Path::new(".")).expect("prepare");
        assert_eq!(prepared.cache_mb, 768);
        assert_eq!(prepared.demuxer_max_back_mb(), 128);
        assert_eq!(
            prepared.buffer_options()[1],
            ("demuxer-max-back-bytes", "128MiB".to_string())
        );

        // Gamle indstillinger uden buffer-felter faar standardvaerdierne.
        let legacy: PlaybackOptions = serde_json::from_str(r#"{"upscale":"off"}"#).unwrap();
        assert_eq!(legacy.cache_mb, DEFAULT_CACHE_MB);
        assert_eq!(legacy.readahead_secs, DEFAULT_READAHEAD_SECS);
    }

    #[test]
    fn video_hwdec_and_output_choices_snap_to_supported_values() {
        assert_eq!(normalize_hwdec(""), "auto");
        assert_eq!(normalize_hwdec("safe"), "safe");
        assert_eq!(normalize_hwdec("OFF"), "off");
        assert_eq!(normalize_hwdec("weird"), "auto");
        assert_eq!(normalize_video_output(""), "auto");
        assert_eq!(normalize_video_output("gpu-next"), "gpu-next");
        assert_eq!(normalize_video_output("GPU"), "gpu");
        assert_eq!(normalize_video_output("weird"), "auto");
    }

    #[test]
    fn hold_speed_is_clamped_to_a_sane_range() {
        assert_eq!(normalize_hold_speed(2.0), 2.0);
        assert_eq!(normalize_hold_speed(0.0), 2.0);
        assert_eq!(normalize_hold_speed(-3.0), 2.0);
        assert_eq!(normalize_hold_speed(f64::NAN), 2.0);
        assert_eq!(normalize_hold_speed(f64::INFINITY), 2.0);
        assert_eq!(normalize_hold_speed(1e9), 4.0);
        assert_eq!(normalize_hold_speed(0.01), 0.25);
    }

    #[test]
    fn prepare_applies_hwdec_output_downmix_and_hdr() {
        let auto = PlaybackOptions::default()
            .prepare(false, Path::new("."))
            .expect("prepare");
        assert!(auto.vo.is_none());
        assert!(auto.hwdec.is_none());
        assert!(
            auto.options
                .iter()
                .all(|(k, _)| *k != "audio-channels" && *k != "target-colorspace-hint")
        );

        let tuned = PlaybackOptions {
            hwdec: "off".into(),
            video_output: "gpu-next".into(),
            downmix: true,
            hdr_passthrough: true,
            ..Default::default()
        }
        .prepare(false, Path::new("."))
        .expect("prepare");
        assert_eq!(tuned.vo.as_deref(), Some("gpu-next"));
        assert_eq!(tuned.hwdec.as_deref(), Some("no"));
        assert!(tuned.options.contains(&("audio-channels", "stereo")));
        assert!(tuned.options.contains(&("audio-normalize-downmix", "yes")));
        assert!(tuned.options.contains(&("target-colorspace-hint", "yes")));

        let safe = PlaybackOptions {
            hwdec: "safe".into(),
            video_output: "gpu".into(),
            ..Default::default()
        }
        .prepare(false, Path::new("."))
        .expect("prepare");
        assert_eq!(safe.vo.as_deref(), Some("gpu"));
        assert_eq!(safe.hwdec.as_deref(), Some("auto-safe"));

        // SVP's auto-copy viger for et eksplicit hwdec-valg.
        let svp_tuned = PlaybackOptions {
            svp: true,
            hwdec: "off".into(),
            ..Default::default()
        }
        .prepare(false, Path::new("."))
        .expect("prepare");
        assert_eq!(svp_tuned.hwdec.as_deref(), Some("no"));
        assert!(svp_tuned.options.iter().all(|(k, _)| *k != "hwdec"));
        let svp_default = PlaybackOptions {
            svp: true,
            ..Default::default()
        }
        .prepare(false, Path::new("."))
        .expect("prepare");
        assert!(svp_default.options.contains(&("hwdec", "auto-copy")));

        // Gamle indstillinger uden de nye felter faar standardvaerdierne.
        let legacy: PlaybackOptions = serde_json::from_str(r#"{"upscale":"off"}"#).unwrap();
        assert_eq!(legacy.hwdec, "auto");
        assert_eq!(legacy.video_output, "auto");
        assert!(!legacy.downmix);
        assert!(!legacy.hdr_passthrough);
    }

    #[test]
    fn expands_spanish_variants_for_mpv() {
        assert_eq!(
            expand_mpv_lang_list("es-la").as_deref(),
            Some("es-la,es-419,spa,es")
        );
        assert_eq!(
            expand_mpv_lang_list("es 419").as_deref(),
            Some("es-la,es-419,spa,es")
        );
        assert_eq!(
            expand_mpv_lang_list("Spanish").as_deref(),
            Some("es-la,es-419,spa,es,es-es")
        );
    }

    #[test]
    fn expands_multiple_languages_and_ignores_empty() {
        assert_eq!(expand_mpv_lang_list("   "), None);
        assert_eq!(
            expand_mpv_lang_list("es-la, eng").as_deref(),
            Some("es-la,es-419,spa,es,en,eng")
        );
        assert_eq!(
            expand_mpv_lang_list("ja").as_deref(),
            Some("jpn,ja,jp")
        );
        assert_eq!(
            expand_mpv_lang_list("zhc").as_deref(),
            Some("yue,zhc,zho,chi,zh")
        );
        assert_eq!(
            expand_mpv_lang_list("azb").as_deref(),
            Some("azb,aze,az")
        );
    }
}
