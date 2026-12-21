# Changelog

Alle vigtige ændringer i Nuvio-rust står her.
Formatet følger [Keep a Changelog](https://keepachangelog.com/da/1.1.0/).

## [0.1.12] - 2026-12-21

Første GitHub-release af den native klient.

### Tilføjet

- Nativt Slint-UI i Rust (ingen WebView) med mørkt tema, ikoner i sidebar,
  knapper og afspiller.
- SVG-ikoner i `ui-native/icons/` og `Ico`-global i Slint.
- Crash-beskyttelse: Slint-kald og timer-tick kører i `guard(...)`, så en
  panic logges i `crash.log` uden at lukke appen. Mutex-låse tåler nu en
  forgiftet lås.
- Mediekontroller (Windows SMTC), medietaster og musens sideknapper.
- Afspiller-kontrolbar: play/pause, ±10 s, lydstyrke, lydspor, undertekster,
  hastighed, undertekstforsinkelse, Auto Sync, fuldskærm og luk.
- Søgehistorik, bibliotek og set-markering.
- Dansk og engelsk UI på alle skærme, fejl og statuslinjer.
- Buffer-indstillinger under Indstillinger → Buffer: bufferstørrelse
  (36–768 MB) og forspring (10–60 s). Standard er 192 MB og 30 s. Værdierne
  sendes til mpv som `demuxer-max-bytes`, `demuxer-max-back-bytes`,
  `demuxer-readahead-secs` og `cache-secs`, så forspringet også gælder for
  netværksstreams. 384/768 MB dækker 4K-remux med høj datatakt.
- `AGENTS.md`, `CHANGELOG.md`, CI og release-workflow til Windows.

### Ændret

- Afspilleren sender handlinger fra UI-tråden (pause, seek, lyd, spor m.m.) som
  asynkrone mpv-kommandoer, så et langsomt seek ikke kan blokere vinduet.
- Den indlejrede afspiller giver netværksstreams en fast timeout på 20 s, og
  mpv genoptager korte afbrydelser automatisk.
- Den byggede Windows-exe hedder nu `nuvio-rust.exe` (før `nuvio-desktop.exe`).
  CI og release-workflowet bruger det nye navn.

### Rettet

- Fejl- og statusbeskeder følger sprogskiftet.
- Appens navn og gæstenavn vises korrekt på begge sprog.
- Afspiller-vinduets titel oversættes.
