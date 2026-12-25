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
- Baggrundsfarve til undertekster i Indstillinger (skriftstørrelse, fed,
  kant og skygge er allerede bygget).
- Flere temaer (fx de officielle Nuvio-temaer: Gold, Jade, ArcticBlue).
- Ryd op i gamle Tauri-rester (`apps/nuvio-desktop/ui`, `gen`,
  `capabilities`, `tauri*.json`).
- Skip intro/outro/recap (IntroDB/AniSkip): indstillingsfelterne findes i
  `lib.rs`, men `skip.rs` er kun en stub uden UI eller opslag.
- Kapitel-panel i afspilleren: `player.rs` læser mpvs kapitelliste, men den
  vises ikke i UI.
- Auto-valg/genbrug/fallback af kilder: felterne `reuse_last_stream`,
  `auto_select_stream`, `stream_select_regex`, `fallback_*` og
  `source_start_timeout_secs` findes i `DesktopSettings`, men bruges ikke.
- Lydforsinkelse i afspilleren og “husker du stadig ser?”-prompt.
- Plugins-side i Indstillinger: QuickJS-runtime og `plugins_repo` virker,
  men der er ingen UI til at slå plugins til/fra eller konfigurere dem.
- Større huller fra den officielle desktop-app: Trakt/Simkl, Debrid
  (Real-Debrid/TorBox/Premiumize), Discord Rich Presence, medieservere
  (Jellyfin/Plex/Emby/Silo), Usenet, P2P/torrent, Downloads og Live TV.
