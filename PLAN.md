# Status og næste skridt

## Status

- Nativt Slint-UI kører på Windows 11 (MSVC) og er erstatningsklar til
  hverdagsbrug: Hjem, Søg, Bibliotek, Fortsæt, Kalender, Live TV, Detalje,
  Streams, Addons, Indstillinger, Login og Afspiller.
- libmpv indlejres i exe-filen og pakkes ud ved første afspilning.
- UI findes på dansk og engelsk. Dansk er standard.
- GPU til video vælges i Indstillinger → Afspilning (`d3d11-adapter`).
  Buffer og forudlæsning vælges samme sted.
- Udseende: temaerne Gold, Jade og ArcticBlue samt AMOLED-sort vælges i
  Indstillinger → Udseende. Farverne sættes på Slint-globalen `Theme`
  (baggrund, sidepanel, flader og accent) og skifter straks i hovedvinduet.
  Afspillerens kontrolbar beholder faste farver.
- Indstillinger er delt op i syv undermenuer i en liste til venstre: Udseende,
  Afspilning, Undertekster, Afsnit og spring, Hjem og kalender, Tjenester og
  System. Kun den valgte undermenus kort vises, og valget huskes, til appen
  lukkes.
- Venstre menu er altid en smal ikonbjælke (68 px) som i den officielle
  Nuvio-app; den glider ud over siden (192 px), når musen er over den.
- Tastatur i hovedvinduet: Ctrl+F åbner Søg med markøren i søgefeltet,
  Ctrl+1…6 skifter side (Hjem, Søg, Bibliotek, Fortsæt, Kalender,
  Indstillinger), og Alt+Venstre går tilbage.
- Afspilning: lyd- og undertekstsprog (første og andet valg) i vælgere med
  alle 79 sprog, sprognavne, de mest brugte sprog først og søgefelt,
  automatisk undertekstvalg, fjern
  SDH-markeringer, nattilstand,
  næste afsnit-kort og -knap, ekstern mpv, undertekststil (størrelse, fed,
  kant, skygge, baggrundsboks, tekstfarve, kantfarve, lodret placering og
  skrifttype) og Auto Sync til undertekster.
- Videoindstillinger i Indstillinger → Afspilning: hardwaredekoding (automatisk,
  sikker, fra), videoudgang (automatisk, gpu-next, gpu), nedmix til stereo
  (`audio-channels=stereo`), HDR til skærmen (`target-colorspace-hint`) og
  hold museknappen nede på videoen for at afspille i 2x, mens du holder
  (`hold_to_speed_enabled`, `hold_to_speed_value`). Valgene gælder næste
  afspilning og sendes også til ekstern mpv.
- Afspiller: IntroDB springer intro, recap, outro og eftertekster over
  (knap i kontrolbaren og auto-skip pr. type), kapitler fra videoen i en
  Kapitler-menu, billedformat i kontrolbaren (Tilpas, Fyld, Zoom og Stræk,
  huskes mellem afspilninger), lydforsinkelse i Lyd-menuen (huskes mellem
  afspilninger),
  auto-afspilning af næste afsnit ved 99 % eller 1-3 min før slut og
  "Ser du stadig?" efter 2-6 auto-afspillede afsnit med 60 s
  nedtælling.
- Live TV: M3U-lister (URL eller lokal fil), Xtream Codes og Stalker/MAG-
  portaler med XMLTV-guide. Kanaler kan søges, filtreres på gruppe,
  favoritter og seneste (gemt pr. profil). Kanalisten og TV-guiden er bygget
  som i TiviMate: gruppeliste til venstre, kanalrækker med nummer, logo,
  aktuel program med tidsrum og fremdriftslinje samt næste program, og en
  TV-guide med tidslinje, programblokke og "Nu"-linje for alle kanaler i
  den valgte gruppe eller søgning.
  Live-kanaler afspilles i den indbyggede afspiller med LIVE-mærke og
  forrige/næste kanal-knapper, uden tidslinje, fremdrift eller næste afsnit.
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
  \"Sendes …\", \"Næste\", \"Set\"), Next Up og billed-fallback. Klik på
  titlen på et kort åbner titlens detaljeside.
- Trakt og Simkl (Indstillinger → Tjenester): forbind med Trakt
  device-kode (egen API-app: Client ID, Client Secret og Redirect URI)
  eller Simkl PIN (Client ID). Hver tjeneste har tre kontakter: scrobble
  under afspilning (start/pause/stop), synkroniser set-historik (træk og
  skub) og synkroniser positioner i Fortsæt. Token og synk-tilstand gemmes
  pr. profil, og appen synkroniserer automatisk hvert minut.
- Konto-synkronisering (Supabase), Floppy-, Trakt- og Simkl-synkronisering og
  fremdrifts-synk.
- Windows-mediekontroller (SMTC), medietaster og musens sideknapper virker.
- Systembakke (Windows) med \"Åbn Nuvio-rust\" og \"Afslut\".
- Automatisk opdateringstjek mod GitHub Releases.
- Installationsprogram til Windows (Inno Setup) med genvej i Startmenuen,
  valgfri skrivebordsgenvej og afinstallation; udgives sammen med zip-filen
  og exe-filen.
- Crash-log med panic-hook og `guard(...)` omkring UI-hændelser.

## Næste skridt (idéer)

- Resten af udseendet: app-ikon, sidepanel/topbar-navigation,
  hover-forhåndsvisning og plakat-tilpasning.
- Profiler: flere profiler, avatar, PIN, baggrund og husk sidste profil.
- Samlinger: egne samlinger/mapper fastgjort på Hjem.
- Downloads: offline, pause/genoptag og åbn mappe.
- Plugins-side i Indstillinger: QuickJS-runtime og `plugins_repo` virker,
  men der er ingen UI til at slå plugins til/fra eller konfigurere dem.
- Discord Rich Presence.
- Trailere i appen (pt. åbnes de i browseren).
- Flere videoindstillinger: forældrevejledning, RTX-skalering og DV7→HEVC.
- Auto-valg/genbrug/fallback af kilder: felterne `reuse_last_stream`,
  `auto_select_stream`, `stream_select_regex`, `fallback_*` og
  `source_start_timeout_secs` findes i `DesktopSettings`, men bruges ikke.
  Stream-timeout og genbrug af sidste binge group hører også her.
