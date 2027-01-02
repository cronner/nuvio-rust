//! Indstillingsskema til Nuvio TV.
//!
//! Samme sektioner, labels og forklaringer som desktop-appen. Skemaet er ren
//! logik uden UI, så det kan enhedstestes og bruges af TV-UI'et. Rækkerne
//! redigerer den samme `DesktopSettings`, som desktop-appen gemmer, så
//! indstillingerne er fælles.

use crate::DesktopSettings;

/// Hvordan en indstillingsrække opføre sig i TV-UI'et.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Valg vist som chips. Venstre/højre skifter.
    Chips,
    /// Til/fra. OK eller venstre/højre skifter.
    Toggle,
    /// Tekstfelt. OK åbner skrivefelttet.
    Text,
    /// Handling (knap). OK udfører den.
    Action,
    /// Skrivebeskyttet oplysning.
    Info,
    /// Valg med mange muligheder (fx sprog). Venstre/højre/OK cykler.
    Select,
}

#[derive(Clone, Copy, Debug)]
pub struct ChoiceDef {
    pub key: &'static str,
    pub da: &'static str,
    pub en: &'static str,
}

#[derive(Clone, Copy, Debug)]
pub struct RowDef {
    pub id: &'static str,
    pub kind: Kind,
    pub label_da: &'static str,
    pub label_en: &'static str,
    pub note_da: &'static str,
    pub note_en: &'static str,
    /// Kun tekstfelter: kun tal tilladt.
    pub numeric: bool,
    /// Kun tekstfelter: skjul værdien (nøgler og adgangskoder).
    pub secret: bool,
    pub choices: &'static [ChoiceDef],
}

#[derive(Clone, Copy, Debug)]
pub struct SectionDef {
    pub key: &'static str,
    pub label_da: &'static str,
    pub label_en: &'static str,
    pub rows: &'static [RowDef],
}

/// En række klar til at vise i TV-UI'et.
#[derive(Clone, Debug, PartialEq)]
pub struct RowView {
    pub id: &'static str,
    pub kind: Kind,
    pub label: String,
    pub value: String,
    pub value_label: String,
    pub note: String,
    pub choices: Vec<(String, String)>,
    pub secret: bool,
    pub numeric: bool,
}

const fn chips(
    id: &'static str,
    label_da: &'static str,
    label_en: &'static str,
    note_da: &'static str,
    note_en: &'static str,
    choices: &'static [ChoiceDef],
) -> RowDef {
    RowDef {
        id,
        kind: Kind::Chips,
        label_da,
        label_en,
        note_da,
        note_en,
        numeric: false,
        secret: false,
        choices,
    }
}

const fn select(
    id: &'static str,
    label_da: &'static str,
    label_en: &'static str,
    note_da: &'static str,
    note_en: &'static str,
    choices: &'static [ChoiceDef],
) -> RowDef {
    RowDef {
        id,
        kind: Kind::Select,
        label_da,
        label_en,
        note_da,
        note_en,
        numeric: false,
        secret: false,
        choices,
    }
}

const fn toggle(
    id: &'static str,
    label_da: &'static str,
    label_en: &'static str,
    note_da: &'static str,
    note_en: &'static str,
) -> RowDef {
    RowDef {
        id,
        kind: Kind::Toggle,
        label_da,
        label_en,
        note_da,
        note_en,
        numeric: false,
        secret: false,
        choices: &[],
    }
}

const fn text(
    id: &'static str,
    label_da: &'static str,
    label_en: &'static str,
    note_da: &'static str,
    note_en: &'static str,
    numeric: bool,
    secret: bool,
) -> RowDef {
    RowDef {
        id,
        kind: Kind::Text,
        label_da,
        label_en,
        note_da,
        note_en,
        numeric,
        secret,
        choices: &[],
    }
}

const fn action(
    id: &'static str,
    label_da: &'static str,
    label_en: &'static str,
    note_da: &'static str,
    note_en: &'static str,
) -> RowDef {
    RowDef {
        id,
        kind: Kind::Action,
        label_da,
        label_en,
        note_da,
        note_en,
        numeric: false,
        secret: false,
        choices: &[],
    }
}

const fn info(
    id: &'static str,
    label_da: &'static str,
    label_en: &'static str,
    note_da: &'static str,
    note_en: &'static str,
) -> RowDef {
    RowDef {
        id,
        kind: Kind::Info,
        label_da,
        label_en,
        note_da,
        note_en,
        numeric: false,
        secret: false,
        choices: &[],
    }
}

const C_THEME: &[ChoiceDef] = &[
    ChoiceDef { key: "gold", da: "Gold", en: "Gold" },
    ChoiceDef { key: "jade", da: "Jade", en: "Jade" },
    ChoiceDef { key: "arcticblue", da: "ArcticBlue", en: "ArcticBlue" },
];

const C_DA_EN: &[ChoiceDef] = &[
    ChoiceDef { key: "da", da: "Dansk", en: "Danish" },
    ChoiceDef { key: "en", da: "Engelsk", en: "English" },
];

/// SPDX-style ISO 639-2 codes, the same codes desktop-appen gemmer.
const C_LANG: &[ChoiceDef] = &[
    ChoiceDef { key: "", da: "Automatisk", en: "Automatic" },
    ChoiceDef { key: "dan", da: "Dansk", en: "Danish" },
    ChoiceDef { key: "eng", da: "Engelsk", en: "English" },
    ChoiceDef { key: "nor", da: "Norsk", en: "Norwegian" },
    ChoiceDef { key: "swe", da: "Svensk", en: "Swedish" },
    ChoiceDef { key: "deu", da: "Tysk", en: "German" },
    ChoiceDef { key: "fra", da: "Fransk", en: "French" },
    ChoiceDef { key: "spa", da: "Spansk", en: "Spanish" },
    ChoiceDef { key: "ita", da: "Italiensk", en: "Italian" },
    ChoiceDef { key: "nld", da: "Hollandsk", en: "Dutch" },
    ChoiceDef { key: "pol", da: "Polsk", en: "Polish" },
    ChoiceDef { key: "por", da: "Portugisisk", en: "Portuguese" },
    ChoiceDef { key: "fin", da: "Finsk", en: "Finnish" },
    ChoiceDef { key: "jpn", da: "Japansk", en: "Japanese" },
    ChoiceDef { key: "kor", da: "Koreansk", en: "Korean" },
    ChoiceDef { key: "zho", da: "Kinesisk", en: "Chinese" },
    ChoiceDef { key: "rus", da: "Russisk", en: "Russian" },
    ChoiceDef { key: "tur", da: "Tyrkisk", en: "Turkish" },
];

const C_NIGHT: &[ChoiceDef] = &[
    ChoiceDef { key: "off", da: "Fra", en: "Off" },
    ChoiceDef { key: "low", da: "Lav", en: "Low" },
    ChoiceDef { key: "medium", da: "Mellem", en: "Medium" },
    ChoiceDef { key: "high", da: "Høj", en: "High" },
];

const C_FIT: &[ChoiceDef] = &[
    ChoiceDef { key: "fit", da: "Tilpas", en: "Fit" },
    ChoiceDef { key: "fill", da: "Fyld", en: "Fill" },
    ChoiceDef { key: "zoom", da: "Zoom", en: "Zoom" },
    ChoiceDef { key: "stretch", da: "Stræk", en: "Stretch" },
];

const C_HWDEC: &[ChoiceDef] = &[
    ChoiceDef { key: "auto", da: "Automatisk", en: "Automatic" },
    ChoiceDef { key: "safe", da: "Sikker", en: "Safe" },
    ChoiceDef { key: "off", da: "Fra", en: "Off" },
];

const C_VIDEO_OUTPUT: &[ChoiceDef] = &[
    ChoiceDef { key: "auto", da: "Automatisk", en: "Automatic" },
    ChoiceDef { key: "gpu-next", da: "gpu-next", en: "gpu-next" },
    ChoiceDef { key: "gpu", da: "gpu", en: "gpu" },
];

const C_SUB_COLOR: &[ChoiceDef] = &[
    ChoiceDef { key: "white", da: "Hvid", en: "White" },
    ChoiceDef { key: "yellow", da: "Gul", en: "Yellow" },
    ChoiceDef { key: "green", da: "Grøn", en: "Green" },
    ChoiceDef { key: "cyan", da: "Lyseblå", en: "Light blue" },
];

const C_OUTLINE_COLOR: &[ChoiceDef] = &[
    ChoiceDef { key: "black", da: "Sort", en: "Black" },
    ChoiceDef { key: "white", da: "Hvid", en: "White" },
];

const C_SUB_POS: &[ChoiceDef] = &[
    ChoiceDef { key: "low", da: "Lav", en: "Low" },
    ChoiceDef { key: "mid", da: "Mellem", en: "Middle" },
    ChoiceDef { key: "high", da: "Høj", en: "High" },
];

const C_SUB_FONT: &[ChoiceDef] = &[
    ChoiceDef { key: "default", da: "Standard", en: "Default" },
    ChoiceDef { key: "segoe", da: "Segoe UI", en: "Segoe UI" },
    ChoiceDef { key: "arial", da: "Arial", en: "Arial" },
    ChoiceDef { key: "verdana", da: "Verdana", en: "Verdana" },
];

const C_THRESHOLD: &[ChoiceDef] = &[
    ChoiceDef { key: "0", da: "Ved 99 %", en: "At 99%" },
    ChoiceDef { key: "60", da: "1 min før slut", en: "1 min before end" },
    ChoiceDef { key: "120", da: "2 min før slut", en: "2 min before end" },
    ChoiceDef { key: "180", da: "3 min før slut", en: "3 min before end" },
];

const NOTE_LANG_SAVE: (&str, &str) = (
    "Vælg sprog til lyd og undertekster. De gemmes straks og gælder næste afspilning.",
    "Choose languages for audio and subtitles. They save at once and apply to the next playback.",
);
const NOTE_SUB_STYLE: (&str, &str) = (
    "Størrelse, farver, placering og skrifttype på undertekster i den indbyggede afspiller. Ændringer gemmes og slår igennem med det samme.",
    "Size, colors, position and font of subtitles in the built-in player. Changes are saved and apply immediately.",
);

const LOOK_ROWS: &[RowDef] = &[
    chips(
        "theme",
        "Tema",
        "Theme",
        "Tema til baggrund og accentfarve. AMOLED gør baggrunden helt sort.",
        "Theme for background and accent color. AMOLED makes the background pure black.",
        C_THEME,
    ),
    toggle(
        "amoled_black",
        "AMOLED-sort",
        "AMOLED black",
        "Helt sort baggrund til OLED-skærme.",
        "Pure black background for OLED screens.",
    ),
    chips(
        "app_language",
        "Sprog",
        "Language",
        "Sproget i appen.",
        "The language of the app.",
        C_DA_EN,
    ),
    chips(
        "description_lang",
        "Beskrivelser",
        "Descriptions",
        "Sprog for de lange beskrivelser.",
        "Language for the long descriptions.",
        C_DA_EN,
    ),
];

const PLAYBACK_ROWS: &[RowDef] = &[
    select(
        "preferred_audio_lang",
        "Lydsprog (første valg)",
        "Audio language (first choice)",
        NOTE_LANG_SAVE.0,
        NOTE_LANG_SAVE.1,
        C_LANG,
    ),
    select(
        "preferred_sub_lang",
        "Undertekstsprog (første valg)",
        "Subtitle language (first choice)",
        "",
        "",
        C_LANG,
    ),
    select(
        "secondary_preferred_audio_lang",
        "Lydsprog (andet valg)",
        "Audio language (second choice)",
        "",
        "",
        C_LANG,
    ),
    select(
        "secondary_preferred_sub_lang",
        "Undertekstsprog (andet valg)",
        "Subtitle language (second choice)",
        "",
        "",
        C_LANG,
    ),
    chips(
        "night_mode",
        "Nattilstand (lydniveau)",
        "Night mode (volume)",
        "Gør stille lyde højere og høje lyde lavere (lydnormalisering). Gælder næste afspilning.",
        "Makes quiet sounds louder and loud sounds quieter (volume normalization). Applies to the next playback.",
        C_NIGHT,
    ),
    chips(
        "resize_mode",
        "Billedtilpasning",
        "Picture fit",
        "Hvordan billedet fylder skærmen: Tilpas viser hele billedet, Fyld og Zoom skærer kanterne, Stræk fylder hele skærmen.",
        "How the picture fills the screen: Fit shows the whole picture, Fill and Zoom crop the edges, Stretch fills the whole screen.",
        C_FIT,
    ),
    toggle(
        "reuse_last_stream",
        "Brug sidste virkende kilde",
        "Reuse last working stream",
        "Vælg den sidste kilde, der virkede, automatisk næste gang.",
        "Pick the last stream that worked automatically next time.",
    ),
    toggle(
        "fallback_next_source",
        "Prøv næste kilde ved fejl",
        "Try next stream on error",
        "Prøv den næste kilde, hvis den valgte ikke starter.",
        "Try the next stream if the selected one does not start.",
    ),
    toggle(
        "show_file_size_badge",
        "Vis filstørrelse",
        "Show file size",
        "Vis filstørrelse på stream-kort.",
        "Show file size on stream cards.",
    ),
    toggle(
        "show_addon_logo",
        "Vis addon-logo",
        "Show add-on logo",
        "Vis addon-logo på stream-kort.",
        "Show the add-on logo on stream cards.",
    ),
    toggle(
        "stream_badges_top",
        "Stream-badges øverst",
        "Stream badges on top",
        "Vis kvalitets- og sprogbadges øverst på stream-kort.",
        "Show quality and language badges at the top of stream cards.",
    ),
    toggle(
        "remember_audio_delay",
        "Husk lydforsinkelse",
        "Remember audio delay",
        "Gem lydforsinkelsen mellem afspilninger.",
        "Keep the audio delay between playback sessions.",
    ),
    chips(
        "video_hwdec",
        "Hardwaredekoding",
        "Hardware decoding",
        "Automatisk vælger den bedste metode. Sikker bruger kun kendte, sikre metoder. Fra afspiller alt i software.",
        "Automatic picks the best method. Safe uses only known, safe methods. Off plays everything in software.",
        C_HWDEC,
    ),
    chips(
        "video_output",
        "Videoudgang",
        "Video output",
        "gpu-next er nyere og giver bedst HDR og farver. gpu er ældre og virker på flere grafikkort. Automatisk prøver gpu-next først og bruger gpu som reserve.",
        "gpu-next is newer and gives the best HDR and colors. gpu is older and works on more graphics cards. Automatic tries gpu-next first and falls back to gpu.",
        C_VIDEO_OUTPUT,
    ),
    toggle(
        "video_hdr",
        "HDR til skærmen",
        "HDR passthrough",
        "Sender HDR-metadata til en HDR-skærm. Kræver understøttet videoudgang og skærm.",
        "Sends HDR metadata to an HDR display. Needs a supported video output and screen.",
    ),
    toggle(
        "video_downmix",
        "Nedmix til stereo",
        "Downmix to stereo",
        "Mixer alle lydspor ned til to kanaler (stereo). Gælder næste afspilning.",
        "Mixes all audio tracks down to two channels (stereo). Applies to the next playback.",
    ),
];

const SUBTITLE_ROWS: &[RowDef] = &[
    toggle(
        "auto_subtitle_select",
        "Vælg undertekst automatisk",
        "Auto-select subtitles",
        "Vælg en undertekst ud fra det valgte sprog, når videoen starter. Sproget vælges under Afspilning.",
        "Choose a subtitle from the selected language when the video starts. Pick the language under Playback.",
    ),
    toggle(
        "subtitle_strip_sdh",
        "Fjern SDH-markeringer",
        "Strip SDH markers",
        "Fjerner fx [lydeffekter] og (musik) fra undertekster.",
        "Removes e.g. [sound effects] and (music) from subtitles.",
    ),
    text(
        "sub_size",
        "Tekststørrelse",
        "Text size",
        NOTE_SUB_STYLE.0,
        NOTE_SUB_STYLE.1,
        true,
        false,
    ),
    toggle("sub_bold", "Fed tekst", "Bold text", "", ""),
    toggle("sub_outline", "Kant om teksten", "Text outline", "", ""),
    toggle("sub_shadow", "Skygge", "Shadow", "", ""),
    toggle("sub_bg", "Baggrundsboks", "Background box", "", ""),
    chips("sub_color", "Tekstfarve", "Text color", "", "", C_SUB_COLOR),
    chips(
        "sub_outline_color",
        "Kantfarve",
        "Outline color",
        "",
        "",
        C_OUTLINE_COLOR,
    ),
    chips(
        "sub_pos",
        "Lodret placering",
        "Vertical position",
        "",
        "",
        C_SUB_POS,
    ),
    chips("sub_font", "Skrifttype", "Font", "", "", C_SUB_FONT),
];

const EPISODE_ROWS: &[RowDef] = &[
    toggle(
        "show_specials",
        "Vis »Ekstra«-sæson",
        "Show the “Specials” season",
        "Vis specials og bonusafsnit som sæsonen »Ekstra« under Afsnit på en series side.",
        "Show specials and bonus episodes as the “Specials” season under Episodes on a series page.",
    ),
    toggle(
        "blur_unwatched_episodes",
        "Slør usete afsnit",
        "Blur unwatched episodes",
        "Slør billedet af de afsnit, du ikke har set endnu.",
        "Blur the artwork of episodes you have not watched yet.",
    ),
    toggle(
        "next_episode_enabled",
        "Foreslå næste afsnit",
        "Suggest next episode",
        "Vis kort og knap til næste afsnit sidst i et afsnit.",
        "Show the next-episode card and button at the end of an episode.",
    ),
    toggle(
        "auto_play_next_episode",
        "Afspil næste afsnit automatisk",
        "Auto-play next episode",
        "Start næste afsnit automatisk, når et afsnit er slut.",
        "Start the next episode automatically when an episode ends.",
    ),
    chips(
        "next_episode_threshold_secs",
        "Start næste afsnit",
        "Start next episode",
        "Hvornår næste afsnit starter.",
        "When the next episode starts.",
        C_THRESHOLD,
    ),
    toggle(
        "still_watching_enabled",
        "Ser du stadig?",
        "Still watching?",
        "Spørg efter flere automatisk afspillede afsnit og stop, hvis du ikke svarer.",
        "Ask after several auto-played episodes and stop if you do not answer.",
    ),
    text(
        "still_watching_threshold",
        "Afsnit før »Ser du stadig?«",
        "Episodes before “Still watching?”",
        "Antal automatisk afspillede afsnit før spørgsmålet (2 til 10).",
        "Number of auto-played episodes before the question (2 to 10).",
        true,
        false,
    ),
    toggle(
        "skip_intro_enabled",
        "Spring over",
        "Skip",
        "Tænder også «Spring over»-knappen i afspilleren. Gælder intro, recap og outro.",
        "Also turns on the Skip button in the player. Covers intro, recap and outro.",
    ),
    toggle("auto_skip_intro", "Spring intro over", "Skip intro", "", ""),
    toggle("auto_skip_recap", "Spring recap over", "Skip recap", "", ""),
    toggle("auto_skip_outro", "Spring outro over", "Skip outro", "", ""),
    toggle(
        "aniskip_enabled",
        "AniSkip",
        "AniSkip",
        "Brug AniSkip til at finde intro og outro i anime.",
        "Use AniSkip to find intros and outros in anime.",
    ),
    text("introdb_url", "IntroDB-URL", "IntroDB URL", "", "", false, false),
    text(
        "introdb_api_key",
        "IntroDB API-nøgle",
        "IntroDB API key",
        "",
        "",
        false,
        true,
    ),
];

const HOME_ROWS: &[RowDef] = &[
    toggle(
        "calendar_include_watching",
        "Igangværende serier",
        "In-progress series",
        "Tag serier, du er i gang med, med i kalenderen.",
        "Include series you are watching in the calendar.",
    ),
    toggle(
        "calendar_include_library",
        "Bibliotek",
        "Library",
        "Tag serier fra biblioteket med i kalenderen.",
        "Include series from the library in the calendar.",
    ),
];

const SERVICE_ROWS: &[RowDef] = &[
    toggle(
        "services_tmdb_enabled",
        "TMDB",
        "TMDB",
        "Hent ekstra data fra TMDB (cast, trailere og lignende titler) og MDBList (eksterne vurderinger). Indtast dine egne API-nøgler; de gemmes kun lokalt. Tøm et felt for at slå det fra.",
        "Fetch extra data from TMDB (cast, trailers and similar titles) and MDBList (external ratings). Enter your own API keys; they are stored locally only. Clear a field to turn it off.",
    ),
    text(
        "tmdb_api_key",
        "TMDB API-nøgle (v3)",
        "TMDB API key (v3)",
        "",
        "",
        false,
        true,
    ),
    toggle("services_mdblist_enabled", "MDBList", "MDBList", "", ""),
    text(
        "services_mdblist_key",
        "MDBList API-nøgle",
        "MDBList API key",
        "",
        "",
        false,
        true,
    ),
    toggle(
        "floppy_enabled",
        "Floppy",
        "Floppy",
        "Forbind din Floppy-server for at synkronisere med den.",
        "Connect your Floppy server to sync with it.",
    ),
    text("floppy_server_url", "Server", "Server", "", "", false, false),
    text("floppy_token", "App-token", "App token", "", "", false, true),
    action(
        "floppy_connect",
        "Forbind Floppy",
        "Connect Floppy",
        "Tjekker server og token og forbinder Floppy på dette TV.",
        "Checks the server and token and connects Floppy on this TV.",
    ),
    action(
        "floppy_sync",
        "Synkroniser Floppy nu",
        "Sync Floppy now",
        "Henter set-historik og positioner fra Floppy med det samme.",
        "Fetches watched history and positions from Floppy right away.",
    ),
    action(
        "floppy_disconnect",
        "Afbryd Floppy",
        "Disconnect Floppy",
        "Fjerner Floppy-forbindelsen på dette TV.",
        "Removes the Floppy connection on this TV.",
    ),
    text(
        "trakt_client_id",
        "Trakt Client ID",
        "Trakt Client ID",
        "Din egen Trakt-apps Client ID og Client Secret. Gemmes kun på dette TV.",
        "Your own Trakt app Client ID and Client Secret. Stored on this TV only.",
        false,
        false,
    ),
    text(
        "trakt_client_secret",
        "Trakt Client Secret",
        "Trakt Client Secret",
        "",
        "",
        false,
        true,
    ),
    toggle(
        "trakt_scrobble",
        "Trakt: scrobble",
        "Trakt: scrobble",
        "Send start, pause og stop til Trakt under afspilning.",
        "Send start, pause and stop to Trakt while playing.",
    ),
    toggle(
        "trakt_sync_watched",
        "Trakt: set-historik",
        "Trakt: watched history",
        "Synkroniser set-historik med Trakt.",
        "Sync watched history with Trakt.",
    ),
    toggle(
        "trakt_sync_progress",
        "Trakt: positioner",
        "Trakt: positions",
        "Synkroniser positioner i Fortsæt med Trakt.",
        "Sync Continue positions with Trakt.",
    ),
    action(
        "trakt_connect",
        "Forbind Trakt",
        "Connect Trakt",
        "Skriv Client ID og Client Secret ovenfor. Trakt viser en kode, du skriver på trakt.tv/activate.",
        "Enter the Client ID and Client Secret above. Trakt shows a code to enter at trakt.tv/activate.",
    ),
    text(
        "simkl_client_id",
        "Simkl Client ID",
        "Simkl Client ID",
        "Din egen Simkl-apps Client ID. Gemmes kun på dette TV.",
        "Your own Simkl app Client ID. Stored on this TV only.",
        false,
        false,
    ),
    toggle(
        "simkl_scrobble",
        "Simkl: scrobble",
        "Simkl: scrobble",
        "Send start, pause og stop til Simkl under afspilning.",
        "Send start, pause and stop to Simkl while playing.",
    ),
    toggle(
        "simkl_sync_watched",
        "Simkl: set-historik",
        "Simkl: watched history",
        "Synkroniser set-historik med Simkl.",
        "Sync watched history with Simkl.",
    ),
    toggle(
        "simkl_sync_progress",
        "Simkl: positioner",
        "Simkl: positions",
        "Synkroniser positioner i Fortsæt med Simkl.",
        "Sync Continue positions with Simkl.",
    ),
    action(
        "simkl_connect",
        "Forbind Simkl",
        "Connect Simkl",
        "Skriv Client ID ovenfor. Simkl viser en PIN-kode, du skriver på simkl.com/pin.",
        "Enter the Client ID above. Simkl shows a PIN code to enter at simkl.com/pin.",
    ),
];

const SYSTEM_ROWS: &[RowDef] = &[
    info("account", "Konto", "Account", "", ""),
    action(
        "server_change",
        "Skift server…",
        "Change server…",
        "Skift server og log ind igen. Nulstil bruger den officielle server.",
        "Change server and sign in again. Reset uses the official server.",
    ),
    action(
        "server_reset",
        "Nulstil til officiel server",
        "Reset to official server",
        "Bruger den officielle Nuvio-server.",
        "Uses the official Nuvio server.",
    ),
    action(
        "switch_profile",
        "Skift profil…",
        "Switch profile…",
        "Skift profil. Hver profil har sit eget bibliotek, Fortsæt og indstillinger.",
        "Switch profile. Each profile has its own library, Continue list and settings.",
    ),
    action(
        "refresh_profiles",
        "Opdater profiler",
        "Refresh profiles",
        "Henter profiler og navne igen fra kontoen uden at genstarte appen.",
        "Fetch profiles and names again from the account without restarting the app.",
    ),
    action(
        "update",
        "Opdater app",
        "Update app",
        "Tjek for en ny version og hent den direkte på TV'et.",
        "Check for a new version and download it directly on the TV.",
    ),
    action(
        "sign_out",
        "Log ud",
        "Sign out",
        "Logger ud af kontoen (eller afslutter gæstetilstand).",
        "Sign out of the account (or end guest mode).",
    ),
    info("version", "Version", "Version", "", ""),
];

pub const SECTIONS: &[SectionDef] = &[
    SectionDef {
        key: "look",
        label_da: "Udseende og sprog",
        label_en: "Appearance & language",
        rows: LOOK_ROWS,
    },
    SectionDef {
        key: "playback",
        label_da: "Afspilning",
        label_en: "Playback",
        rows: PLAYBACK_ROWS,
    },
    SectionDef {
        key: "subtitles",
        label_da: "Undertekster",
        label_en: "Subtitles",
        rows: SUBTITLE_ROWS,
    },
    SectionDef {
        key: "episodes",
        label_da: "Afsnit og spring",
        label_en: "Episodes & skip",
        rows: EPISODE_ROWS,
    },
    SectionDef {
        key: "home",
        label_da: "Hjem og kalender",
        label_en: "Home & calendar",
        rows: HOME_ROWS,
    },
    SectionDef {
        key: "services",
        label_da: "Tjenester",
        label_en: "Services",
        rows: SERVICE_ROWS,
    },
    SectionDef {
        key: "system",
        label_da: "System",
        label_en: "System",
        rows: SYSTEM_ROWS,
    },
];

fn b01(v: bool) -> String {
    if v { "1".to_string() } else { "0".to_string() }
}

fn parse_bool(value: &str) -> Result<bool, String> {
    match value {
        "1" => Ok(true),
        "0" => Ok(false),
        _ => Err("Ugyldig værdi.".to_string()),
    }
}

fn lang_key(raw: &str) -> String {
    let v = raw.trim().to_ascii_lowercase();
    match v.as_str() {
        "" | "auto" => String::new(),
        "da" => "dan".to_string(),
        "en" => "eng".to_string(),
        "no" | "nb" | "nn" => "nor".to_string(),
        "sv" => "swe".to_string(),
        "de" => "deu".to_string(),
        "fr" => "fra".to_string(),
        "es" => "spa".to_string(),
        "it" => "ita".to_string(),
        "nl" => "nld".to_string(),
        "pl" => "pol".to_string(),
        "pt" => "por".to_string(),
        "fi" => "fin".to_string(),
        "ja" => "jpn".to_string(),
        "ko" => "kor".to_string(),
        "zh" => "zho".to_string(),
        "ru" => "rus".to_string(),
        "tr" => "tur".to_string(),
        _ => v,
    }
}

fn normalize_lang(value: &str) -> String {
    let v = value.trim().to_ascii_lowercase();
    if v == "auto" { String::new() } else { lang_key(&v) }
}

fn set_lang(slot: &mut String, value: &str) {
    *slot = normalize_lang(value);
}

fn normalize_resize(value: &str) -> &'static str {
    match value.trim().to_ascii_lowercase().as_str() {
        "fill" => "fill",
        "zoom" => "zoom",
        "stretch" => "stretch",
        _ => "fit",
    }
}

fn normalize_hwdec(value: &str) -> &'static str {
    match value.trim().to_ascii_lowercase().as_str() {
        "safe" => "safe",
        "off" => "off",
        _ => "auto",
    }
}

fn normalize_video_output(value: &str) -> &'static str {
    match value.trim().to_ascii_lowercase().as_str() {
        "gpu-next" => "gpu-next",
        "gpu" => "gpu",
        _ => "auto",
    }
}

/// Den gemte værdi for en række (nøgle, tal eller tekst).
pub fn value(id: &str, s: &DesktopSettings) -> String {
    match id {
        "theme" => crate::normalize_ui_theme(&s.theme).to_string(),
        "amoled_black" => b01(s.amoled_black),
        "app_language" => {
            if s.app_language.eq_ignore_ascii_case("en") {
                "en".to_string()
            } else {
                "da".to_string()
            }
        }
        "description_lang" => {
            if s.description_lang.eq_ignore_ascii_case("en") {
                "en".to_string()
            } else {
                "da".to_string()
            }
        }
        "preferred_audio_lang" => lang_key(&s.preferred_audio_lang),
        "preferred_sub_lang" => lang_key(&s.preferred_sub_lang),
        "secondary_preferred_audio_lang" => lang_key(&s.secondary_preferred_audio_lang),
        "secondary_preferred_sub_lang" => lang_key(&s.secondary_preferred_sub_lang),
        "night_mode" => match s.night_mode.trim().to_ascii_lowercase().as_str() {
            "low" => "low".to_string(),
            "medium" => "medium".to_string(),
            "high" => "high".to_string(),
            _ => "off".to_string(),
        },
        "resize_mode" => normalize_resize(&s.resize_mode).to_string(),
        "reuse_last_stream" => b01(s.reuse_last_stream),
        "fallback_next_source" => b01(s.fallback_next_source),
        "show_file_size_badge" => b01(s.show_file_size_badge),
        "show_addon_logo" => b01(s.show_addon_logo),
        "stream_badges_top" => b01(s.stream_badges_top),
        "remember_audio_delay" => b01(s.remember_audio_delay),
        "video_hwdec" => normalize_hwdec(&s.playback.hwdec).to_string(),
        "video_output" => normalize_video_output(&s.playback.video_output).to_string(),
        "video_hdr" => b01(s.playback.hdr_passthrough),
        "video_downmix" => b01(s.playback.downmix),
        "auto_subtitle_select" => b01(s.auto_subtitle_select),
        "subtitle_strip_sdh" => b01(s.subtitle_strip_sdh),
        "sub_size" => format!("{:.0}", s.subtitle_style.font_size_sp.clamp(10.0, 60.0)),
        "sub_bold" => b01(s.subtitle_style.bold),
        "sub_outline" => b01(s.subtitle_style.outline_enabled),
        "sub_shadow" => b01(s.subtitle_style.shadow_enabled),
        "sub_bg" => {
            let c = s.subtitle_style.background_color.trim().to_ascii_uppercase();
            b01(!c.is_empty() && c != "#00000000")
        }
        "sub_color" => crate::subtitle_text_color_key(&s.subtitle_style.text_color).to_string(),
        "sub_outline_color" => {
            crate::subtitle_outline_color_key(&s.subtitle_style.outline_color).to_string()
        }
        "sub_pos" => crate::subtitle_position_key(s.subtitle_style.bottom_offset).to_string(),
        "sub_font" => {
            crate::subtitle_font_key(s.subtitle_style.font_name.as_deref()).to_string()
        }
        "show_specials" => b01(s.show_specials),
        "blur_unwatched_episodes" => b01(s.blur_unwatched_episodes),
        "next_episode_enabled" => b01(s.next_episode_enabled),
        "auto_play_next_episode" => b01(s.auto_play_next_episode),
        "next_episode_threshold_secs" => match s.next_episode_threshold_secs {
            60 => "60".to_string(),
            120 => "120".to_string(),
            180 => "180".to_string(),
            _ => "0".to_string(),
        },
        "still_watching_enabled" => b01(s.still_watching_enabled),
        "still_watching_threshold" => s.still_watching_threshold.clamp(2, 10).to_string(),
        "skip_intro_enabled" => b01(s.skip_intro_enabled),
        "auto_skip_intro" => b01(s.auto_skip_intro),
        "auto_skip_recap" => b01(s.auto_skip_recap),
        "auto_skip_outro" => b01(s.auto_skip_outro),
        "aniskip_enabled" => b01(s.aniskip_enabled),
        "introdb_url" => s.introdb_url.clone(),
        "introdb_api_key" => s.introdb_api_key.clone(),
        "calendar_include_watching" => b01(s.calendar_include_watching),
        "calendar_include_library" => b01(s.calendar_include_library),
        "services_tmdb_enabled" => b01(s.services.tmdb_enabled),
        "tmdb_api_key" => s.tmdb_api_key.clone(),
        "services_mdblist_enabled" => b01(s.services.mdblist_enabled),
        "services_mdblist_key" => s.services.mdblist_key.clone(),
        "floppy_enabled" => b01(s.floppy.enabled),
        "floppy_server_url" => s.floppy.server_url.clone(),
        "floppy_token" => s.floppy.token.clone(),
        "trakt_client_id" => s.trakt.client_id.clone(),
        "trakt_client_secret" => s.trakt.client_secret.clone(),
        "trakt_scrobble" => b01(s.trakt.scrobble),
        "trakt_sync_watched" => b01(s.trakt.sync_watched),
        "trakt_sync_progress" => b01(s.trakt.sync_progress),
        "simkl_client_id" => s.simkl.client_id.clone(),
        "simkl_scrobble" => b01(s.simkl.scrobble),
        "simkl_sync_watched" => b01(s.simkl.sync_watched),
        "simkl_sync_progress" => b01(s.simkl.sync_progress),
        _ => String::new(),
    }
}

/// Skriver en ny værdi ind i indstillingerne. Afviser ugyldige tal og nøgler.
pub fn set_value(id: &str, s: &mut DesktopSettings, new_value: &str) -> Result<(), String> {
    match id {
        "theme" => {
            let key = new_value.trim().to_ascii_lowercase();
            if !matches!(key.as_str(), "gold" | "jade" | "arcticblue") {
                return Err("Ukendt tema.".to_string());
            }
            s.theme = key;
        }
        "amoled_black" => s.amoled_black = parse_bool(new_value)?,
        "app_language" => {
            s.app_language = if new_value == "en" { "en" } else { "da" }.to_string();
        }
        "description_lang" => {
            s.description_lang = if new_value == "en" { "en" } else { "da" }.to_string();
        }
        "preferred_audio_lang" => set_lang(&mut s.preferred_audio_lang, new_value),
        "preferred_sub_lang" => set_lang(&mut s.preferred_sub_lang, new_value),
        "secondary_preferred_audio_lang" => {
            set_lang(&mut s.secondary_preferred_audio_lang, new_value)
        }
        "secondary_preferred_sub_lang" => {
            set_lang(&mut s.secondary_preferred_sub_lang, new_value)
        }
        "night_mode" => {
            s.night_mode = match new_value.trim().to_ascii_lowercase().as_str() {
                "low" => "low".to_string(),
                "medium" => "medium".to_string(),
                "high" => "high".to_string(),
                _ => String::new(),
            };
        }
        "resize_mode" => s.resize_mode = normalize_resize(new_value).to_string(),
        "reuse_last_stream" => s.reuse_last_stream = parse_bool(new_value)?,
        "fallback_next_source" => s.fallback_next_source = parse_bool(new_value)?,
        "show_file_size_badge" => s.show_file_size_badge = parse_bool(new_value)?,
        "show_addon_logo" => s.show_addon_logo = parse_bool(new_value)?,
        "stream_badges_top" => s.stream_badges_top = parse_bool(new_value)?,
        "remember_audio_delay" => s.remember_audio_delay = parse_bool(new_value)?,
        "video_hwdec" => {
            s.playback.hwdec = normalize_hwdec(new_value).to_string();
        }
        "video_output" => {
            s.playback.video_output = normalize_video_output(new_value).to_string();
        }
        "video_hdr" => s.playback.hdr_passthrough = parse_bool(new_value)?,
        "video_downmix" => s.playback.downmix = parse_bool(new_value)?,
        "auto_subtitle_select" => s.auto_subtitle_select = parse_bool(new_value)?,
        "subtitle_strip_sdh" => s.subtitle_strip_sdh = parse_bool(new_value)?,
        "sub_size" => {
            let size: f64 = new_value
                .trim()
                .replace(',', ".")
                .parse()
                .map_err(|_| "Skriv et tal mellem 10 og 60.".to_string())?;
            if !(10.0..=60.0).contains(&size) {
                return Err("Størrelsen skal være mellem 10 og 60.".to_string());
            }
            s.subtitle_style.font_size_sp = size.round();
        }
        "sub_bold" => s.subtitle_style.bold = parse_bool(new_value)?,
        "sub_outline" => s.subtitle_style.outline_enabled = parse_bool(new_value)?,
        "sub_shadow" => s.subtitle_style.shadow_enabled = parse_bool(new_value)?,
        "sub_bg" => {
            s.subtitle_style.background_color = if parse_bool(new_value)? {
                "#99000000".to_string()
            } else {
                "#00000000".to_string()
            };
        }
        "sub_color" => {
            s.subtitle_style.text_color = crate::subtitle_text_color_hex(new_value).to_string();
        }
        "sub_outline_color" => {
            s.subtitle_style.outline_color =
                crate::subtitle_outline_color_hex(new_value).to_string();
        }
        "sub_pos" => {
            s.subtitle_style.bottom_offset = crate::subtitle_position_offset(new_value);
        }
        "sub_font" => {
            s.subtitle_style.font_name = crate::subtitle_font_name(new_value);
        }
        "show_specials" => s.show_specials = parse_bool(new_value)?,
        "blur_unwatched_episodes" => s.blur_unwatched_episodes = parse_bool(new_value)?,
        "next_episode_enabled" => s.next_episode_enabled = parse_bool(new_value)?,
        "auto_play_next_episode" => s.auto_play_next_episode = parse_bool(new_value)?,
        "next_episode_threshold_secs" => {
            let secs: u32 = new_value
                .trim()
                .parse()
                .map_err(|_| "Ugyldigt valg.".to_string())?;
            if !matches!(secs, 0 | 60 | 120 | 180) {
                return Err("Ugyldigt valg.".to_string());
            }
            s.next_episode_threshold_secs = secs;
        }
        "still_watching_enabled" => s.still_watching_enabled = parse_bool(new_value)?,
        "still_watching_threshold" => {
            let n: u32 = new_value
                .trim()
                .parse()
                .map_err(|_| "Skriv et tal mellem 2 og 10.".to_string())?;
            if !(2..=10).contains(&n) {
                return Err("Skriv et tal mellem 2 og 10.".to_string());
            }
            s.still_watching_threshold = n;
        }
        "skip_intro_enabled" => s.skip_intro_enabled = parse_bool(new_value)?,
        "auto_skip_intro" => s.auto_skip_intro = parse_bool(new_value)?,
        "auto_skip_recap" => s.auto_skip_recap = parse_bool(new_value)?,
        "auto_skip_outro" => s.auto_skip_outro = parse_bool(new_value)?,
        "aniskip_enabled" => s.aniskip_enabled = parse_bool(new_value)?,
        "introdb_url" => s.introdb_url = new_value.trim().to_string(),
        "introdb_api_key" => s.introdb_api_key = new_value.trim().to_string(),
        "calendar_include_watching" => s.calendar_include_watching = parse_bool(new_value)?,
        "calendar_include_library" => s.calendar_include_library = parse_bool(new_value)?,
        "services_tmdb_enabled" => s.services.tmdb_enabled = parse_bool(new_value)?,
        "tmdb_api_key" => {
            s.tmdb_api_key = new_value.trim().to_string();
            if s.tmdb_api_key.is_empty() {
                s.services.tmdb_enabled = false;
            }
        }
        "services_mdblist_enabled" => s.services.mdblist_enabled = parse_bool(new_value)?,
        "services_mdblist_key" => {
            s.services.mdblist_key = new_value.trim().to_string();
            if s.services.mdblist_key.is_empty() {
                s.services.mdblist_enabled = false;
            }
        }
        "floppy_enabled" => s.floppy.enabled = parse_bool(new_value)?,
        "floppy_server_url" => s.floppy.server_url = new_value.trim().to_string(),
        "floppy_token" => s.floppy.token = new_value.trim().to_string(),
        "trakt_client_id" => s.trakt.client_id = new_value.trim().to_string(),
        "trakt_client_secret" => s.trakt.client_secret = new_value.trim().to_string(),
        "trakt_scrobble" => s.trakt.scrobble = parse_bool(new_value)?,
        "trakt_sync_watched" => s.trakt.sync_watched = parse_bool(new_value)?,
        "trakt_sync_progress" => s.trakt.sync_progress = parse_bool(new_value)?,
        "simkl_client_id" => s.simkl.client_id = new_value.trim().to_string(),
        "simkl_scrobble" => s.simkl.scrobble = parse_bool(new_value)?,
        "simkl_sync_watched" => s.simkl.sync_watched = parse_bool(new_value)?,
        "simkl_sync_progress" => s.simkl.sync_progress = parse_bool(new_value)?,
        _ => return Err("Ukendt indstilling.".to_string()),
    }
    Ok(())
}

fn choice_label<'a>(choices: &'a [ChoiceDef], key: &str, en: bool) -> Option<&'a str> {
    choices
        .iter()
        .find(|c| c.key == key)
        .map(|c| if en { c.en } else { c.da })
}

/// Bygger rækkerne for én sektion, klar til visning.
pub fn rows_for(section_key: &str, s: &DesktopSettings, en: bool) -> Vec<RowView> {
    let Some(section) = SECTIONS.iter().find(|sec| sec.key == section_key) else {
        return Vec::new();
    };
    section
        .rows
        .iter()
        .map(|def| {
            let current = value(def.id, s);
            let label = if en { def.label_en } else { def.label_da }.to_string();
            let note = if en { def.note_en } else { def.note_da }.to_string();
            let mut choices: Vec<(String, String)> = Vec::new();
            let mut value_label = String::new();
            match def.kind {
                Kind::Chips | Kind::Select => {
                    for c in def.choices {
                        choices.push((
                            c.key.to_string(),
                            if en { c.en } else { c.da }.to_string(),
                        ));
                    }
                    if !def.choices.iter().any(|c| c.key == current) {
                        // En gemt værdi, der ikke står i listen (fx et andet
                        // sprog fra desktop), vises stadig, så den kan vælges.
                        choices.push((current.clone(), current.to_uppercase()));
                    }
                    value_label = choice_label(def.choices, &current, en)
                        .map(str::to_string)
                        .unwrap_or_else(|| current.to_uppercase());
                }
                Kind::Toggle => {
                    let on = current == "1";
                    value_label = if on {
                        if en { "On" } else { "Til" }.to_string()
                    } else if en {
                        "Off".to_string()
                    } else {
                        "Fra".to_string()
                    };
                }
                Kind::Text => {
                    if def.secret && !current.is_empty() {
                        value_label = "••••••••".to_string();
                    } else {
                        value_label = current.clone();
                    }
                }
                Kind::Action | Kind::Info => {}
            }
            RowView {
                id: def.id,
                kind: def.kind,
                label,
                value: current,
                value_label,
                note,
                choices,
                secret: def.secret,
                numeric: def.numeric,
            }
        })
        .collect()
}

/// Find rækkens definition (til skrivefelter og valg).
pub fn row_def(id: &str) -> Option<&'static RowDef> {
    SECTIONS
        .iter()
        .flat_map(|s| s.rows.iter())
        .find(|r| r.id == id)
}

/// Sektionsnavne i rækkefølge: (nøgle, label).
pub fn section_labels(en: bool) -> Vec<(&'static str, &'static str)> {
    SECTIONS
        .iter()
        .map(|s| {
            (
                s.key,
                if en { s.label_en } else { s.label_da },
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracker_settings_map_both_ways() {
        let mut s = DesktopSettings::default();
        set_value("trakt_client_id", &mut s, "  abc  ").unwrap();
        set_value("trakt_client_secret", &mut s, "shh").unwrap();
        set_value("trakt_scrobble", &mut s, "1").unwrap();
        set_value("trakt_sync_watched", &mut s, "0").unwrap();
        set_value("trakt_sync_progress", &mut s, "1").unwrap();
        assert_eq!(s.trakt.client_id, "abc");
        assert_eq!(s.trakt.client_secret, "shh");
        assert!(s.trakt.scrobble);
        assert!(!s.trakt.sync_watched);
        assert!(s.trakt.sync_progress);
        assert_eq!(value("trakt_scrobble", &s), "1");
        set_value("simkl_client_id", &mut s, "simkl-id").unwrap();
        set_value("simkl_scrobble", &mut s, "1").unwrap();
        set_value("simkl_sync_watched", &mut s, "1").unwrap();
        set_value("simkl_sync_progress", &mut s, "0").unwrap();
        assert_eq!(s.simkl.client_id, "simkl-id");
        assert!(s.simkl.scrobble);
        assert_eq!(value("simkl_sync_progress", &s), "0");
        assert!(set_value("trakt_scrobble", &mut s, "måske").is_err());
        let ids: Vec<&str> = SYSTEM_ROWS.iter().map(|r| r.id).collect();
        assert!(ids.contains(&"update"));
        assert!(ids.contains(&"refresh_profiles"));
        assert!(SERVICE_ROWS.iter().any(|r| r.id == "trakt_connect"));
        assert!(SERVICE_ROWS.iter().any(|r| r.id == "simkl_connect"));
    }

    #[test]
    fn every_row_id_is_unique() {
        let mut seen = std::collections::HashSet::new();
        for sec in SECTIONS {
            assert!(!sec.rows.is_empty(), "sektion {} har ingen rækker", sec.key);
            for row in sec.rows {
                assert!(seen.insert(row.id), "dubleret række-id: {}", row.id);
                assert!(!row.label_da.is_empty());
                assert!(!row.label_en.is_empty());
            }
        }
        assert_eq!(SECTIONS.len(), 7);
    }

    #[test]
    fn theme_round_trip() {
        let mut s = DesktopSettings::default();
        assert_eq!(value("theme", &s), "gold");
        set_value("theme", &mut s, "jade").unwrap();
        assert_eq!(value("theme", &s), "jade");
        assert!(set_value("theme", &mut s, "neon").is_err());
        for r in rows_for("look", &s, false) {
            if r.id == "theme" {
                assert_eq!(r.value_label, "Jade");
                assert_eq!(r.choices.len(), 3);
            }
        }
    }

    #[test]
    fn subtitle_style_maps_both_ways() {
        let mut s = DesktopSettings::default();
        set_value("sub_color", &mut s, "yellow").unwrap();
        assert_eq!(value("sub_color", &s), "yellow");
        assert_eq!(s.subtitle_style.text_color, "#FFFFEB3B");
        set_value("sub_outline_color", &mut s, "white").unwrap();
        assert_eq!(value("sub_outline_color", &s), "white");
        set_value("sub_pos", &mut s, "high").unwrap();
        assert_eq!(s.subtitle_style.bottom_offset, 72);
        assert_eq!(value("sub_pos", &s), "high");
        set_value("sub_font", &mut s, "arial").unwrap();
        assert_eq!(value("sub_font", &s), "arial");
        assert_eq!(s.subtitle_style.font_name.as_deref(), Some("Arial"));
        set_value("sub_size", &mut s, "34").unwrap();
        assert_eq!(value("sub_size", &s), "34");
        assert!(set_value("sub_size", &mut s, "4").is_err());
        assert!(set_value("sub_size", &mut s, "abc").is_err());
        set_value("sub_bg", &mut s, "1").unwrap();
        assert_eq!(value("sub_bg", &s), "1");
        assert_eq!(s.subtitle_style.background_color, "#99000000");
    }

    #[test]
    fn toggles_numbers_and_keys() {
        let mut s = DesktopSettings::default();
        set_value("amoled_black", &mut s, "1").unwrap();
        assert!(s.amoled_black);
        assert!(set_value("amoled_black", &mut s, "måske").is_err());
        set_value("next_episode_threshold_secs", &mut s, "120").unwrap();
        assert_eq!(s.next_episode_threshold_secs, 120);
        assert!(set_value("next_episode_threshold_secs", &mut s, "30").is_err());
        set_value("still_watching_threshold", &mut s, "5").unwrap();
        assert_eq!(s.still_watching_threshold, 5);
        assert!(set_value("still_watching_threshold", &mut s, "1").is_err());

        s.services.tmdb_enabled = true;
        set_value("tmdb_api_key", &mut s, "key123").unwrap();
        assert_eq!(s.tmdb_api_key, "key123");
        assert_eq!(value("services_tmdb_enabled", &s), "1");
        set_value("tmdb_api_key", &mut s, "").unwrap();
        assert_eq!(value("services_tmdb_enabled", &s), "0");
    }

    #[test]
    fn languages_use_desktop_codes() {
        let mut s = DesktopSettings::default();
        assert_eq!(value("preferred_audio_lang", &s), "dan");
        set_value("preferred_audio_lang", &mut s, "eng").unwrap();
        assert_eq!(s.preferred_audio_lang, "eng");
        set_value("secondary_preferred_sub_lang", &mut s, "swe").unwrap();
        assert_eq!(s.secondary_preferred_sub_lang, "swe");
        set_value("secondary_preferred_sub_lang", &mut s, "auto").unwrap();
        assert_eq!(s.secondary_preferred_sub_lang, "");
        assert_eq!(value("secondary_preferred_sub_lang", &s), "");

        // Ukendt gemt værdi (fx fra desktop) vises og kan vælges.
        s.secondary_preferred_sub_lang = "tha".to_string();
        let rows = rows_for("playback", &s, false);
        let row = rows.iter().find(|r| r.id == "secondary_preferred_sub_lang").unwrap();
        assert!(row.choices.iter().any(|(k, _)| k == "tha"));
        assert_eq!(row.value_label, "THA");
    }

    #[test]
    fn system_rows_offer_profile_switch() {
        let ids: Vec<&str> = SYSTEM_ROWS.iter().map(|r| r.id).collect();
        let switch = ids.iter().position(|id| *id == "switch_profile").unwrap();
        let sign_out = ids.iter().position(|id| *id == "sign_out").unwrap();
        assert!(switch < sign_out);
    }

    #[test]
    fn value_labels_follow_language() {
        let mut s = DesktopSettings::default();
        set_value("sub_bold", &mut s, "1").unwrap();
        let da = rows_for("subtitles", &s, false);
        let bold = da.iter().find(|r| r.id == "sub_bold").unwrap();
        assert_eq!(bold.value_label, "Til");
        let en = rows_for("subtitles", &s, true);
        let bold = en.iter().find(|r| r.id == "sub_bold").unwrap();
        assert_eq!(bold.label, "Bold text");
        assert_eq!(bold.value_label, "On");
        let labels = section_labels(true);
        assert_eq!(labels[0].1, "Appearance & language");
        assert_eq!(labels[6].1, "System");
    }
}
