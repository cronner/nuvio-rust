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
- **Fortsæt**: selvstændigt menupunkt i sidepanelet med alle titler, du er i gang med, plus "Næste" (næste afsnit) og "Set" (helt sete serier inden for 90 dage). Hjem viser de første 9 kort. Fortsæt læser også den officielle Nuvio desktop-apps lokale fremskridt og set-historik på samme pc, når man er logget ind på samme konto og server. Under Indstillinger → Hjem vælger man, hvilke sektioner der vises på Hjem (Fortsæt og kataloger), og i hvilken rækkefølge.
- **Kalender**: månedskalender og dagsliste med kommende afsnit for de serier, du er i gang med, og serier fra dit bibliotek. Under Indstillinger → Kalender vælger du, om Igangværende serier (standard til) og Bibliotek (standard fra) skal være med. Klik på et afsnit åbner seriens detaljeside.
- **Søg**: søgning på film og serier med gemt søgehistorik.
- **Opdatering**: appen tjekker GitHub for en ny release ved opstart og viser en bjælke med "Opdater".
- **Detalje**: backdrop, beskrivelse, sæsoner og afsnit, bibliotek og
  set-markering.
- Set-markerede film og serier har et hak i øverste højre hjørne af
  plakaten.
- **Streams**: streams fra addons, klar til afspilning i den indbyggede
  libmpv-afspiller.
- **Afspiller**: play/pause, spring ±10 s, lydstyrke, lydspor, undertekster,
  hastighed, undertekstforsinkelse, Auto Sync (hent tekstlinjer og vælg den
  linje der passer til tiden), fuldskærm og en kontrolbar der kan maksimeres
  med dobbeltklik. Klik på videoen skifter mellem play og pause. I et
  almindeligt vindue bliver kontrolbaren liggende, så længe musen er over
  videoen; i fuldskærm vises den, når musen rører sig, og skjules efter 4
  sekunder uden bevægelse. Kontrolbaren skjules, når et andet program er det
  aktive vindue. Knapperne på kontrolbaren følger med, mens man trækker i
  vinduets kanter.
- **GPU til video**: vælg adapter i Indstillinger → GPU til video (sendes til
  mpv som `d3d11-adapter`).
- **Buffer**: vælg bufferstørrelse (36–768 MB) og forspring (10–60 s) i
  Indstillinger → Buffer. Standard er 192 MB og 30 s; 384/768 MB dækker 4K
  med høj datatakt (remux). Større buffer giver mere ro på ustabile netværk.
- **Mediekontroller**: Windows SMTC og medietaster på tastaturet.
- **Addons**: tilføj, fjern, slå til/fra, skift rækkefølge og opdater via
  manifest-URL.
- **Konto**: log ind med Nuvio-konto eller fortsæt som gæst. Når du er logget ind,
  viser Konto-kortet under Indstillinger et grønt "Forbundet"-mærke og
  serveradressen; som gæst viser det "Ikke forbundet". Server-URL kan
  skiftes. Set-markering, "Fortsæt med at se", bibliotek og addons
  synkroniseres med kontoen (set-historik i sider à 900 med delta, bibliotek
  i sider à 500). Ændringer, der ikke kan sendes, prøves igen ved næste
  synkronisering.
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
| ← / → | Spring −10 s / +10 s |
| ↑ / ↓ | Lydstyrke +5 % / −5 % |
| M | Slå lyd fra/til |
| N eller Shift+N | Næste afsnit (søger kilde, ellers streamlisten) |
| F eller Enter | Fuldskærm |
| Esc | Luk afspilleren |
| Højreklik | Vis kontrolbaren |
| Dobbeltklik | Fuldskærm |
| Musehjul | Lydstyrke |

I et almindeligt vindue bliver kontrolbaren liggende, så længe musen er
over videoen. I fuldskærm vises den, når musen rører sig, og skjules efter
4 sekunder uden bevægelse.

Hovedvinduet:

| Handling | Effekt |
| --- | --- |
| Esc | Tilbage, eller luk afspilleren hvis den er åben |
| Musens sideknapper | Tilbage / frem |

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
