# Status og næste skridt

## Status

- Nativt Slint-UI kører på Windows 11 (MSVC) og erstatningsklar til
  hverdagsbrug: Hjem, Søg, Bibliotek, Detalje, Streams, Addons, Indstillinger,
  Login og Afspiller.
- libmpv indlejres i exe-filen og pakkes ud ved første afspilning.
- UI findes på dansk og engelsk. Dansk er standard.
- GPU til video vælges i Indstillinger → GPU til video (`d3d11-adapter`).
- Windows-mediekontroller (SMTC), medietaster og musens sideknapper virker.
- Crash-log med panic-hook og `guard(...)` omkring UI-hændelser.

## Næste skridt (idéer)

- Flere tastaturgenveje i hovedvinduet (fokus på søgning, navigation).
- Undertekst-indstillinger (skriftstørrelse, baggrund) i Indstillinger.
- Automatisk opdateringstjek mod GitHub Releases.
- Flere temaer (fx de officielle Nuvio-temaer: Gold, Jade, ArcticBlue).
- Ryd op i gamle Tauri-rester (`apps/nuvio-desktop/ui`, `gen`,
  `capabilities`, `tauri*.json`).
