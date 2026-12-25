# Status og næste skridt

## Status

- Nativt Slint-UI kører på Windows 11 (MSVC) og er erstatningsklar til
  hverdagsbrug: Hjem, Søg, Bibliotek, Fortsæt, Kalender, Detalje, Streams,
  Addons, Indstillinger, Login og Afspiller.
- libmpv indlejres i exe-filen og pakkes ud ved første afspilning.
- UI findes på dansk og engelsk. Dansk er standard.
- GPU til video vælges i Indstillinger → GPU til video (`d3d11-adapter`).
  Buffer og forspring vælges i Indstillinger → Buffer.
- Afspilning: lyd- og undertekstsprog (første og andet valg) i vælgere med
  alle 79 sprog, sprognavne, de mest brugte sprog først og søgefelt,
  automatisk undertekstvalg, fjern
  SDH-markeringer, nattilstand,
  næste afsnit-kort og -knap, ekstern mpv, undertekststil (størrelse, fed,
  kant, skygge) og Auto Sync til undertekster.
- Afspiller: IntroDB springer intro, recap, outro og eftertekster over
  (knap i kontrolbaren og auto-skip pr. type), kapitler fra videoen i en
  Kapitler-menu, lydforsinkelse i Lyd-menuen (huskes mellem afspilninger),
  auto-afspilning af næste afsnit ved 99 % eller 1-3 min før slut og
  "Husker du stadig ser du?" efter 2-6 auto-afspillede afsnit med 60 s
  nedtælling.
- Kilder i afspilleren: listen over streams til det, der spilles, med
  markering af den aktive kilde, filtre pr. addon, genindlæsning og skift
  uden at miste positionen.
- Undertekster: OpenSubtitles v3 som automatisk fallback, når ingen
  undertekst-addon giver resultater.
- Højreklik-menuer på plakatkort (bibliotek, set/uset), afsnit (set/uset)
  og Fortsæt-kort (markér som set; fjern fra Fortsæt på kort i gang) med
  mørkt tema.
- Detaljeside med TMDB/MDBList-berigelse: fakta, cast, vurderinger, trailere
  (åbner i browseren), \"Mere som dette\" og filmserien.
- Fortsæt-kort med statusmærker (tid tilbage, \"Nyt afsnit\", \"Ny sæson\",
  \"Udsendes …\", \"Næste\", \"Set\"), Next Up og billed-fallback.
- Konto-synkronisering (Supabase), Floppy-synkronisering og fremdrifts-synk.
- Windows-mediekontroller (SMTC), medietaster og musens sideknapper virker.
- Systembakke (Windows) med \"Åbn Nuvio-rust\" og \"Afslut\".
- Automatisk opdateringstjek mod GitHub Releases.
- Crash-log med panic-hook og `guard(...)` omkring UI-hændelser.

## Næste skridt (idéer)

- Flere tastaturgenveje i hovedvinduet (fokus på søgning, navigation).
- Flere undertekstvalg i Indstillinger: baggrundsfarve, tekstfarve,
  kantfarve, lodret placering og skrifttype (mpv-delen findes allerede i
  `apply_subtitle_style`).
- Flere temaer (fx de officielle Nuvio-temaer: Gold, Jade, ArcticBlue) og
  AMOLED-sort, app-ikon, sidepanel/topbar-navigation, hover-forhåndsvisning
  og plakat-tilpasning.
- Profiler: flere profiler, avatar, PIN, baggrund og husk sidste profil.
- Samlinger: egne samlinger/mapper fastgjort på Hjem.
- Downloads: offline, pause/genoptag og åbn mappe.
- Trakt og Simkl: log ind og synkronisering (klienterne ligger i
  `crates/nuvio-integrations`).
- Plugins-side i Indstillinger: QuickJS-runtime og `plugins_repo` virker,
  men der er ingen UI til at slå plugins til/fra eller konfigurere dem.
- Discord Rich Presence.
- Trailere i appen (pt. åbnes de i browseren).
- Flere videoindstillinger: hold-for-hastighed, forældrevejledning,
  hardware decoding, video output, RTX-skalering/HDR, DV7→HEVC og downmix.
- Auto-valg/genbrug/fallback af kilder: felterne `reuse_last_stream`,
  `auto_select_stream`, `stream_select_regex`, `fallback_*` og
  `source_start_timeout_secs` findes i `DesktopSettings`, men bruges ikke.
  Stream-timeout og genbrug af sidste binge group hører også her.
- Ryd op i gamle Tauri-rester (`apps/nuvio-desktop/ui`, `gen`,
  `capabilities`, `tauri*.json`).
