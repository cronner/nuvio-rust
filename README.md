# Nuvio-rust

En let Nuvio-klient til Windows, skrevet i Rust med et nativt Slint-UI og
indbygget libmpv. Målet er lavere CPU- og RAM-forbrug end den officielle
Nuvio Desktop, som kører i en WebView.

Projektet bygger på [fenixflix1/Nuvio-Rust](https://github.com/fenixflix1/Nuvio-Rust)
og bruger logik og `libmpv-2.dll` fra
[NuvioMedia/NuvioDesktop](https://github.com/NuvioMedia/NuvioDesktop).

Licens: GPL-3.0-or-later. Se `LICENSE`.

![Hjem](docs/screenshots/home.png)

| Detalje | Indstillinger |
| --- | --- |
| ![Detalje](docs/screenshots/detail.png) | ![Indstillinger](docs/screenshots/settings.png) |
| **Addons** | **Login** |
| ![Addons](docs/screenshots/addons.png) | ![Login](docs/screenshots/login.png) |

## Funktioner

- Nativt UI i Rust med Slint. Ingen WebView, ingen browserproces.
- **Hjem**: kataloger fra installerede addons og "Fortsæt med at se".
- **Søg**: søgning på film og serier med gemt søgehistorik.
- **Detalje**: backdrop, beskrivelse, sæsoner og afsnit, bibliotek og
  set-markering.
- **Streams**: streams fra addons, klar til afspilning i den indbyggede
  libmpv-afspiller.
- **Afspiller**: play/pause, spring ±10 s, lydstyrke, lydspor, undertekster,
  hastighed, undertekstforsinkelse, Auto Sync (hent tekstlinjer og vælg den
  linje der passer til tiden), fuldskærm og en kontrolbar der kan maksimeres
  med dobbeltklik.
- **GPU til video**: vælg adapter i Indstillinger → GPU til video (sendes til
  mpv som `d3d11-adapter`).
- **Buffer**: vælg bufferstørrelse (36–768 MB) og forspring (10–60 s) i
  Indstillinger → Buffer. Standard er 192 MB og 30 s; 384/768 MB dækker 4K
  med høj datatakt (remux). Større buffer giver mere ro på ustabile netværk.
- **Mediekontroller**: Windows SMTC og medietaster på tastaturet.
- **Addons**: tilføj, fjern, slå til/fra, skift rækkefølge og opdater via
  manifest-URL.
- **Konto**: log ind med Nuvio-konto eller fortsæt som gæst. Server-URL kan
  skiftes.
- **Sprog**: dansk og engelsk. Dansk er standard.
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

GitHub Actions bygger og pakker automatisk en Windows-zip, når du pusher et
tag der starter med `v` (for eksempel `v0.1.12`). Workflowet ligger i
`.github/workflows/release.yml`.

Ved manuel release:

1. Ret versionsnummeret i `Cargo.toml` under `[workspace.package]`.
2. Byg med `cargo build --release -p nuvio-desktop`.
3. Pak `target/release/nuvio-rust.exe`, `README.md` og `LICENSE` i en zip.
4. Opret et GitHub Release med tag `v<version>` og upload zip-filen.

## Tastatur og mus

Afspilleren (video):

| Handling | Effekt |
| --- | --- |
| Klik eller Space | Play/pause |
| ← / → | Spring −10 s / +10 s |
| ↑ / ↓ | Lydstyrke +5 % / −5 % |
| M | Slå lyd fra/til |
| F eller Enter | Fuldskærm |
| Esc | Luk afspilleren |
| Højreklik | Vis kontrolbaren |
| Dobbeltklik | Fuldskærm |
| Musehjul | Lydstyrke |

Hovedvinduet:

| Handling | Effekt |
| --- | --- |
| Esc | Tilbage, eller luk afspilleren hvis den er åben |
| Musens sideknapper | Tilbage / frem |

## Opdateringer

Appen henter ikke automatisk opdateringer fra upstream-repoet, fordi det ville
overskrive denne exe. Sæt miljøvariablen `NUVIO_UPSTREAM_UPDATES=1` for at slå
opdateringstjek mod upstream til igen.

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
