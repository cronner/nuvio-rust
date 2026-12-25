# Nuvio-rust

En let Nuvio-klient til Windows, skrevet i Rust med et nativt Slint-UI og
indbygget libmpv. Målet er lavere CPU- og RAM-forbrug end den officielle
Nuvio Desktop, som kører i en WebView.

Projektet bygger på [fenixflix1/Nuvio-Rust](https://github.com/fenixflix1/Nuvio-Rust)
og bruger logik og `libmpv-2.dll` fra
[NuvioMedia/NuvioDesktop](https://github.com/NuvioMedia/NuvioDesktop).

Licens: GPL-3.0-or-later. Se `LICENSE`.

![Hjem](docs/screenshots/home.png)

| Fortsæt | Kalender |
| --- | --- |
| ![Fortsæt](docs/screenshots/continue.png) | ![Kalender](docs/screenshots/calendar.png) |
| **Detalje** | **Søg** |
| ![Detalje](docs/screenshots/detail.png) | ![Søg](docs/screenshots/search.png) |
| **Bibliotek** | **Indstillinger** |
| ![Bibliotek](docs/screenshots/library.png) | ![Indstillinger](docs/screenshots/settings.png) |
| **Addons** | **Login** |
| ![Addons](docs/screenshots/addons.png) | ![Login](docs/screenshots/login.png) |

## Funktioner

- Nativt UI i Rust med Slint. Ingen WebView, ingen browserproces.
- **Hjem**: kataloger fra installerede addons og "Fortsæt med at se".
  Hver katalogsektion viser de første 20 titler (eller alle, hvis kataloget har færre) og fylder sidste række ud med flere titler fra samme katalog (op til 50 pr. sektion), så der ikke står tomme pladser til højre på brede vinduer.
- **Fortsæt**: selvstændigt menupunkt i sidepanelet med alle titler, du er i gang med, plus "Næste" (næste afsnit) og "Set" (helt sete serier inden for 90 dage). Hjem viser de første 9 kort. Fortsæt læser også den officielle Nuvio desktop-apps lokale fremskridt og set-historik på samme pc, når man er logget ind på samme konto og server. Kortene viser status øverst til højre: tid tilbage (fx "37 min tilbage" og "1 t 39 min tilbage"), "Nyt afsnit" på blå eller "Ny sæson" på ravfarvet, når et afsnit er udkommet efter det sete, og "Udsendes 21. jan. 2027" for kommende afsnit. Under Indstillinger → Hjem vælger man, hvilke sektioner der vises på Hjem (Fortsæt og kataloger), og i hvilken rækkefølge.
- **Kalender**: månedskalender og dagsliste med kommende afsnit for de serier, du er i gang med, og serier fra dit bibliotek. Under Indstillinger → Kalender vælger du, om Igangværende serier (standard til) og Bibliotek (standard fra) skal være med. Klik på et afsnit åbner seriens detaljeside.
- **Søg**: søgning på film og serier med gemt søgehistorik. Fjern en enkelt
  søgning med ×-knappen på kortet.
- **Bibliotek**: søg i biblioteket mens du skriver, skift mellem standard,
  A-Å, år (nyeste først) og rating (højeste først), og se antal titler (fx
  "Viser 3 af 24"). Kortene viser ★ rating og årstal under titlen.
- **Højreklik**: højreklik på et plakatkort for at tilføje eller fjerne titlen
  fra biblioteket og for at markere den set eller uset. Højreklik på et afsnit
  på detaljesiden markerer afsnittet set eller uset, og højreklik på et
  Fortsæt-kort markerer titlen set eller fjerner kortet fra Fortsæt.
- **Opdatering**: appen tjekker GitHub for en ny release ved opstart og viser en bjælke med "Opdater".
- **Detalje**: backdrop, beskrivelse, sæsoner og afsnit, bibliotek og
  set-markering. Med TMDB-berigelse (Indstillinger → Tjenester) vises også
  land, aldersgrænse, status og studie/netværk, instruktør/skaber og
  forfattere, cast med billeder, trailere (åbner i standardbrowseren),
  eksterne vurderinger fra MDBList (og TMDB's egen vurdering, når TMDB er
  slået til) samt "Mere som dette" og filmserien fra TMDB. En linje viser
  hvor playback fortsætter (fx "Fortsæt S1E4 · 12 min tilbage"), og hvert
  afsnit har en afkrydsningsknap, så enkelte afsnit kan markeres sete.
  Fortsæt-knappen genoptager samme afsnit som linjen.
- **Tjenester**: under Indstillinger → Tjenester indtaster du din egen TMDB
  API-nøgle (v3) og/eller MDBList API-nøgle. Nøglerne gemmes kun lokalt, og
  berigelsen slås til automatisk, når en nøgle gemmes. Også uden TMDB vises
  land, instruktør/forfatter, cast og trailere fra addon'ens metadata (fx
  Cinemeta).
- Set-markerede film og serier har et hak i øverste højre hjørne af
  plakaten.
- **Streams**: streams fra addons, klar til afspilning i den indbyggede
  libmpv-afspiller. Hvert kort viser kun den relevante info: navn, kvalitet,
  størrelse og sprog samt korte tekniske mærker som "Blu-ray", "HEVC" og
  "Atmos", når addon'et giver dem. Gentagne titel-, afsnits- og
  filnavnlinjer og emojis i info-linjerne skjules.
- **Afspiller**: play/pause, spring ±10 s, lydstyrke, lydspor, undertekster,
  hastighed, undertekstforsinkelse, lydforsinkelse, Auto Sync (hent
  tekstlinjer og vælg den linje der passer til tiden), Kilder, kapitler,
  fuldskærm og en kontrolbar der kan maksimeres med dobbeltklik. En knap i
  kontrolbaren springer intro, recap, outro og eftertekster over via
  IntroDB (auto-skip kan slås til pr. type i Indstillinger → Afspilning).
  Videoens kapitler ligger i en Kapitler-menu. Næste afsnit kan afspilles
  automatisk ved 99 % eller 1-3 min før slut, og efter 2-6 automatisk
  afspillede afsnit kan appen spørge "Husker du stadig ser du?" med pause
  og 60 sekunders nedtælling. Kilder viser streamlisten for det afsnit eller
  den film, der spilles, med filter pr. addon, Genindlæs og markering af den
  kilde, der spiller. Et klik på en anden kilde skifter uden at miste
  afspilningspositionen. Listen huskes, når panelet åbnes igen, og ruller
  til den aktive kilde. Klik på videoen skifter mellem play og pause. Kontrolbaren
  vises, når musen bevæger sig over afspilleren – også i fuldskærm og mens
  videoen er sat på pause. Den bliver stående, så længe musen er over
  kontrolbaren eller en menu er åben, og skjules efter 4 sekunder uden
  musebevægelse, eller straks når et andet program bliver aktivt. Musen kan
  også vise kontrolbaren over en inaktiv afspiller uden at aktivere den.
  Knapperne på kontrolbaren følger med, mens man trækker i vinduets kanter.
- **Undertekster og OpenSubtitles**: undertekster fra installerede
  undertekst-addons og automatisk OpenSubtitles v3, når ingen addon giver
  resultater (kræver ingen konto eller API-nøgle). OpenSubtitles-hash
  (`videoHash`, `videoSize`, `filename`) hentes fra streamets `behaviorHints`
  eller beregnes automatisk, også for streams med headers. Undertekstmenuen
  viser sprognavne og udgivelsesnavn, så tracks i samme sprog kan skelnes.
- **Auto Sync**: pause ved en kendt replik, vælg en addon-undertekst, og tryk
  "Fang linje". Appen viser de nærmeste undertekstlinjer med tidsstempel og
  tekst, så du kan trykke på den rigtige linje og sætte forsinkelsen med det
  samme. Den valgte linje markeres, og status viser tidspunktet og den nye
  forsinkelse. Tekstlinjerne hentes med streamets headers, så det også virker
  for beskyttede undertekster.
- **GPU til video**: vælg adapter i Indstillinger → GPU til video (sendes til
  mpv som `d3d11-adapter`).
- **Buffer**: vælg bufferstørrelse (36–768 MB) og forspring (10–60 s) i
  Indstillinger → Buffer. Standard er 192 MB og 30 s; 384/768 MB dækker 4K
  med høj datatakt (remux). Større buffer giver mere ro på ustabile netværk.
- **Udseende**: vælg temaet Gold, Jade eller ArcticBlue og slå AMOLED-sort til
  under Indstillinger → Udseende. Farverne skifter straks i hovedvinduet.
- **Video**: under Indstillinger → Video vælger du hardwaredekoding
  (automatisk, sikker, fra) og videoudgang (automatisk, gpu-next, gpu), og du
  kan slå mix til stereo, HDR til skærmen og hold-for-hastighed til. Med
  hold-for-hastighed afspiller videoen i 2x, mens du holder venstre museknap
  nede på billedet.
- **Afspilning**: under Indstillinger → Afspilning vælger du lydsprog og
  undertekstsprog (første og andet valg) i en vælger med sprognavne, så du
  ikke skal skrive mpv-koder. Vælgeren har alle 79 sprog: først vises de mest
  brugte sprog plus det valgte, "Vis alle sprog" viser hele listen, og et
  søgefelt filtrerer straks efter både det danske og engelske navn samt koder
  (fx "tysk", "german" eller "hr"). Valget gemmes straks og gælder næste
  afspilning.
  Her er også automatisk undertekstvalg, fjern SDH-markeringer, nattilstand
  (fra, lav, mellem, høj), næste afsnit-kort og -knap, auto-afspilning af
  næste afsnit med tærskel, "Husker du stadig ser du?" med antal afsnit,
  auto-skip af intro/recap/outro, husk lydforsinkelse samt ekstern mpv med
  valgfri sti (feltet vises, når ekstern mpv er slået til, og gemmes med
  Gem). Under Undertekststil vælger du tekststørrelse (16/20/24/28), fed
  tekst, kant, skygge, baggrundsboks, tekstfarve, kantfarve, lodret
  placering og skrifttype; det gemmes straks og slår igennem med det samme.
- **Mediekontroller**: Windows SMTC og medietaster på tastaturet.
- **Addons**: tilføj, fjern, slå til/fra, skift rækkefølge og opdater via
  manifest-URL.
- **Konto**: log ind med Nuvio-konto eller fortsæt som gæst. Når du er logget ind,
  viser Konto-kortet under Indstillinger et grønt "Forbundet"-mærke og
  serveradressen; som gæst viser det "Ikke forbundet". Server-URL kan
  skiftes. Set-markering, "Fortsæt med at se", bibliotek og addons
  synkroniseres med kontoen (set-historik i sider à 900 med delta, bibliotek
  i sider à 500). Ændringer, der ikke kan sendes, prøves igen ved næste
  synkronisering. Afspillerens fremdrift sendes til Nuvio-serveren under
  afspilning og ved lukning, og den nyeste position hentes igen, når en
  detalje- eller streamside åbnes, og når afspilningen genoptages efter pause.
  Dermed bruges nyere fremdrift fra en anden afspiller frem for en gammel
  lokal position.
- **Floppy**: forbind til en selvhostet Floppy-server med server-URL og app-token under Indstillinger → Floppy. Når du er forbundet, viser kortet et grønt "Forbundet"-mærke, serveren og en grøn synkroniseringsstatus; Forbind-formularen skjules. Afspilning og manuelle set-markeringer sendes til Floppy, og Floppy-set-status og fremskridt vises i Fortsæt og på plakater. Synkroniserer automatisk hvert minut; "Synkroniser nu" henter straks.
- **Systembakke (Windows)**: slå "Ikon i systembakken" til under Indstillinger → Systembakke for at få et ikon i systembakken; så minimerer appen til systembakken. Slå "Luk til systembakken" til for også at skjule appen ved Luk. Venstreklik på ikonet åbner vinduet, og højreklik giver "Åbn Nuvio-rust" og "Afslut".
- **Sprog**: dansk og engelsk. Dansk er standard. I dansk UI har Cinemeta-katalogerne danske navne (fx "Populært · Film"), og film- og seriebeskrivelser er danske: først fra dansk Wikipedia, ellers automatisk oversat fra engelsk. Afsnitsbeskrivelser bliver også oversat til dansk, når en sæson vises.
- **Crash-log**: panics og hændelser skrives til `crash.log`.

## Krav

- Windows 10 eller 11, x64.
- Rust stable, `x86_64-pc-windows-msvc` (låst i `rust-toolchain.toml`).
- Visual Studio 2022 Build Tools med VCTools og Windows SDK.
- `libs/libmpv-2.dll` (Windows x64). Filer kan hentes fra
  [shinchiro/mpv-winbuild-cmake](https://github.com/shinchiro/mpv-winbuild-cmake)
  eller kopieres fra Nuvio Desktop.

## Byg og kør

```bash
cargo build --release -p nuvio-desktop
./target/release/nuvio-rust.exe
```

`build.rs` leder efter `libs/libmpv-2.dll` og indlejrer den i exe-filen, så
den pakkes ud ved første afspilning. Vil du bruge en anden fil, så sæt
`NUVIO_EMBED_LIBMPV_PATH` til dens sti:

```bash
NUVIO_EMBED_LIBMPV_PATH=C:/sti/libmpv-2.dll cargo build --release -p nuvio-desktop
```

## Release

GitHub Actions bygger og pakker automatisk en Windows-zip og en exe, når du
pusher et tag `v<version>`. Workflowet ligger i `.github/workflows/release.yml`.
Det tjekker, at tagget passer til versionen i `Cargo.toml`, og bruger afsnittet
for versionen i `CHANGELOG.md` som release-tekst.

Både release-workflowet og CI (`.github/workflows/ci.yml`) henter
`libmpv-2.dll` fra [shinchiro/mpv-winbuild-cmake](https://github.com/shinchiro/mpv-winbuild-cmake)
og bygger med `NUVIO_EMBED_LIBMPV_PATH`. Derfor har exe-filen fra både main
(CI-artefaktet) og en release den indbyggede afspiller.

Versionsnumre følger udgivelsesdatoen som Sharkord-klienten og Home
Assistant: `YYYY.M.PATCH`. Første release i en måned ender på `.0` (for
eksempel `2026.12.0`), og hver senere release i samme måned øger det sidste tal
(`2026.12.1`, `2026.12.2`, ...). Den eneste kilde er versionen i `Cargo.toml`.
Appen, exe-filen og release-filerne bruger den. Et tag hedder `v<version>`, for
eksempel `v2026.12.0`.

Sådan laver du en release:

1. Ret versionsnummeret i `Cargo.toml` under `[workspace.package]` efter
   reglen ovenfor.
2. Skriv ændringerne i `CHANGELOG.md` under `## [<version>]`.
3. Byg med `cargo build --release -p nuvio-desktop`, og kør de relevante tests.
4. Commit og push til `main`.
5. Opret og push tagget `v<version>`. Workflowet bygger og publicerer releasen
   med `Nuvio-rust-<version>-windows-x64.exe` og `.zip`.

## Tastatur og mus

Afspilleren (video og kontrolbar). Tastaturgenvejene virker, uanset om
videoen, kontrolbaren eller hovedvinduet har fokus. Mus virker kun på
videoen:

| Handling | Effekt |
| --- | --- |
| Klik eller Space | Play/pause |
| Hold venstre museknap | Afspil i 2x, mens du holder (kan slås fra i Indstillinger → Video) |
| ← / → | Spring −10 s / +10 s |
| ↑ / ↓ | Lydstyrke +5 % / −5 % |
| M | Slå lyd fra/til |
| N eller Shift+N | Næste afsnit (søger kilde, ellers streamlisten) |
| F eller Enter | Fuldskærm |
| Esc | Luk afspilleren |
| Højreklik | Vis kontrolbaren |
| Dobbeltklik | Fuldskærm |
| Musehjul | Lydstyrke |

Kontrolbaren vises, når musen bevæger sig over afspilleren – både i et almindeligt vindue og i fuldskærm, og også mens videoen er sat på pause eller over en inaktiv afspiller. Den bliver stående, så længe musen er over kontrolbaren eller en menu er åben, og skjules efter 4 sekunder uden musebevægelse, eller straks når et andet program bliver aktivt.

Hovedvinduet:

| Handling | Effekt |
| --- | --- |
| Esc | Tilbage, eller luk afspilleren hvis den er åben |
| Musens sideknapper | Tilbage / frem |
| Ctrl+F | Åbn Søg med markøren i søgefeltet |
| Ctrl+1…6 | Skift side: Hjem, Søg, Bibliotek, Fortsæt, Kalender, Indstillinger |
| Alt+← | Tilbage |

## Opdateringer

Appen tjekker GitHub-repoet `cronner/nuvio-rust` for en ny release ved opstart.
Er der en ny version, viser den en bjælke øverst med "Opdater" og "Senere".
Indstillinger → Om viser status og knapper. "Opdater" henter den nye exe,
udskifter den og genstarter appen. Repoet skal være offentligt, og der skal
være en publiceret GitHub Release. Ved en ny udgivelse skal versionen i
`Cargo.toml` hæves efter dato-reglen ovenfor, og der skal pushes et tag
`v<version>`, så release-workflowen bygger den rigtige exe. Sæt
`NUVIO_DISABLE_UPDATES=1` for at slå opdatering fra.

## Data og log

- Database og indstillinger: `%APPDATA%\NuvioRust\nuvio.sqlite3`
- Cache: `%LOCALAPPDATA%\NuvioRust\Cache`
- Udpakket libmpv: `%LOCALAPPDATA%\NuvioDesktop\runtime\<version>\libmpv-2.dll`
- Crash-log: `%LOCALAPPDATA%\NuvioRust\crash.log`

## Fejlfinding

- **Ingen billede eller lyd ved afspilning**: tjek at `libmpv-2.dll` blev
  fundet under byg (ellers står der en cargo-warning), og at GPU-valget i
  Indstillinger passer til maskinen.
- **Appen lukker uventet**: åbn `%LOCALAPPDATA%\NuvioRust\crash.log` og se den
  sidste `PANIC`-blok med fil, linje og backtrace.
- **Intet indhold på Hjem**: tjek at der er mindst ét aktivt addon under
  Indstillinger → Addons.

## Udvikling

Se `AGENTS.md` for retningslinjer for både mennesker og AI-agenter, og
`PLAN.md` for status og næste skridt. Ændringer står i `CHANGELOG.md`.
