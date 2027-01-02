# AGENTS.md

Guide for AI coding agents (and humans) working on this repository.

## Project in one paragraph

Nuvio-rust is a native Windows desktop client for Nuvio (movies and series).
It is a Rust workspace: a Slint UI in `apps/nuvio-desktop` talks to a backend
in the same crate and in `crates/*`. Playback uses libmpv (`libmpv-2.dll`),
which `build.rs` embeds into the exe as gzip. Catalog and stream data come from
Stremio-style addons. Live TV plays M3U playlists, Xtream Codes and Stalker
portals, with an optional XMLTV guide. Accounts use Supabase. The UI is bilingual: Danish
(default) and English. Do not add Portuguese or any other language.

The project builds on [fenixflix1/Nuvio-Rust](https://github.com/fenixflix1/Nuvio-Rust)
and uses logic and `libmpv-2.dll` from
[NuvioMedia/NuvioDesktop](https://github.com/NuvioMedia/NuvioDesktop).
License: GPL-3.0-or-later (see `LICENSE`).

## Quick facts

| Item | Value |
| --- | --- |
| Target | Windows 10/11, x64 (Linux overlay exists behind `cfg(target_os = "linux")`, but releases are Windows only) |
| Toolchain | `stable-x86_64-pc-windows-msvc` (pinned in `rust-toolchain.toml`) |
| Edition | Rust 2024 |
| UI | Slint `=1.19.1`, style `fluent-dark`, no WebView |
| Playback | libmpv via hand-written FFI in `player.rs` (`libloading`, no bindgen) |
| Binary | `target/release/nuvio-rust.exe` (package `nuvio-desktop`, lib `nuvio_desktop_lib`) |
| Version | `[workspace.package]` in the root `Cargo.toml` (currently 2027.1.2; `YYYY.M.PATCH` release-date versions) |
| Database | `%APPDATA%\NuvioRust\nuvio.sqlite3` (SQLite, WAL) |
| Cache | `%LOCALAPPDATA%\NuvioRust\Cache` (redb + `img_cache/`) |
| Crash log | `%LOCALAPPDATA%\NuvioRust\crash.log` |
| Unpacked libmpv | `%LOCALAPPDATA%\NuvioDesktop\runtime\<version>\libmpv-2.dll` |

## Build and check

```bash
export PATH="$HOME/.cargo/bin:$PATH"   # only if cargo is not on PATH in Git Bash
cargo build --release -p nuvio-desktop
./target/release/nuvio-rust.exe
```

- `libs/libmpv-2.dll` must exist for a full build; override the path with the
  env var `NUVIO_EMBED_LIBMPV_PATH`. Without the DLL the build still succeeds
  with a cargo warning, but playback does not work. The DLL is not in git
  (`libs/*.dll` is ignored). Both `ci.yml` and the release workflow download
  it from
  [shinchiro/mpv-winbuild-cmake](https://github.com/shinchiro/mpv-winbuild-cmake)
  and build with `NUVIO_EMBED_LIBMPV_PATH`, so the exe from CI and from a
  release has the embedded player.
- `build.rs` also embeds `icons/icon.ico` with `rc.exe` from the Windows SDK
  (override with `RC_EXE`).
- The release build should have no compiler warnings (the build script only
  warns when `libmpv-2.dll` is missing). Do not add new ones.
- A release build takes about 1 minute when dependencies are cached.
- Nuvio TV: `cargo build --release -p nuvio-desktop --bin nuvio-tv` (Windows
  preview) eller `bash apps/nuvio-desktop/android-tv/build-apk.sh` (APK;
  kræver `JAVA_HOME` til JDK 17+, `ANDROID_HOME` med platform 35,
  build-tools 35, NDK 29 og cmake 3.22.1 samt
  `rustup target add aarch64-linux-android armv7-linux-androideabi`).
  Scriptet bygger en universal-APK med både arm64-v8a og armeabi-v7a, pakker og signerer selv
  APK'en, fordi cargo-apk2 ikke kan bruge versionsnumre som `2026.12.8`
  (major > 255 i versionCode). Android-delen er `#[cfg(target_os = "android")]`
  i `tv.rs`, `src/lib.rs`, `src/player.rs` og `src/player_assets.rs`; Java-
  kilderne i `android-tv/java/com/nuvio/tv/` kan kun kompileres af Android-
  workflowet (der er ingen Android SDK/JDK/NDK på Windows-maskinen).
- Whenever Nuvio-rust gets new features or improvements, always also build the
  Android TV APK and put it on the same GitHub release. The release workflow
  does this automatically in the `build-android-tv` job and attaches
  `Nuvio-TV-<version>-android-tv-universal.apk` (arm64-v8a + armeabi-v7a),
  the fixed copy `Nuvio-TV-android-tv.apk` (for the `releases/latest/download`
  link) and later `SHA256SUMS`; build locally with
  `bash apps/nuvio-desktop/android-tv/build-apk.sh`. Keep the signing key in
  `apps/nuvio-desktop/android-tv/debug.keystore` unchanged so a new APK can
  update an installed one.
- Run the tests that cover your change (see below) and one build. Do not run
  the whole test suite or browser/UI automation for a routine change unless
  the change needs it.

## Tests

```bash
cargo test --release --workspace --lib     # 303 unit tests
cargo test --release -p nuvio-desktop --lib video_options::tests
cargo test --release -p nuvio-desktop --lib player::player_tests
cargo test --release -p nuvio-desktop --lib live_tv_tests   # Live TV catalog store
cargo test --release -p nuvio-integrations floppy   # Floppy client
cargo test --release -p nuvio-integrations live_tv  # Live TV parsers/clients
cargo test --release -p nuvio-desktop floppy         # Floppy sync/queue
cargo test --release -p nuvio-integrations trakt   # Trakt client
cargo test --release -p nuvio-integrations simkl   # Simkl client
cargo test --release -p nuvio-desktop tracking     # Trakt/Simkl auth, sync and merge
```

- Test binaries live in `target/release/build/<crate>/<hash>/out/`.
- `player::player_tests::bundled_libmpv_accepts_buffer_and_network_options`
  loads `libs/libmpv-2.dll` (path relative to `CARGO_MANIFEST_DIR`) and checks
  that the bundled libmpv accepts the mpv options we pass. It needs the DLL.
- There are no UI tests. Verify UI changes by running the app and looking at
  the affected screens when possible. Say clearly in your report what you saw
  and what you did not see.
- Tests must not depend on the user's real database or external network
  services. Use temp dirs, in-memory data or local test servers, and never
  point a test at `%APPDATA%\NuvioRust`.

## Repository map

| Path | Contents |
| --- | --- |
| `Cargo.toml` / `Cargo.lock` | Workspace members, version, shared dependencies; lockfile is committed |
| `rust-toolchain.toml` | Pinned MSVC toolchain |
| `.github/workflows/ci.yml` | Release build on push/PR, fetches libmpv, uploads `nuvio-rust.exe` |
| `.github/workflows/release.yml` | Tag `v*` release: checks tag/version, fetches libmpv, builds, zips, builds the Inno Setup installer, creates GitHub Release with CHANGELOG notes, `SHA256SUMS` and the Android TV APKs (universal arm64+armv7 and fixed copy); `build-android-tv` builds both Rust Android targets; `update-website` runs `.github/scripts/update-site-release.mjs` and commits version/date/links/sizes to `docs/index.html` on `main` |
| `installer/nuvio-rust.iss` | Inno Setup 6 script for the per-user Windows installer (`Nuvio-rust-<version>-windows-x64-setup.exe`) |
| `apps/nuvio-desktop/Cargo.toml` | App package; `[[bin]] name = "nuvio-rust"`, `[lib] name = "nuvio_desktop_lib"` |
| `apps/nuvio-desktop/build.rs` | Embeds libmpv (gzip), compiles `ui-native/app.slint`, embeds the Windows icon |
| `apps/nuvio-desktop/src/main.rs` | Entry point (`nuvio_desktop_lib::run()`) |
| `apps/nuvio-desktop/src/tv.rs` | Nuvio TV (Android TV) UI: login (officiel/privat server), sider (bl.a. Live TV), indstillinger, event-handlere, selvopdatering, afspiller-hændelser (fremskridt, undertekster, næste afsnit), Trakt/Simkl/Floppy, `android_main`, `launch_player` og JNI til `PlayerActivity`/`setSubtitles` |
| `apps/nuvio-desktop/src/tv_settings.rs` | TV-indstillingsskema: syv sektioner, labels/noter, `rows_for`/`set_value` (enhedstests) |
| `apps/nuvio-desktop/src/tv_main.rs` | Windows-preview af TV-UI'et (`[[bin]] name = "nuvio-tv"`); `--demo`/`NUVIO_TV_DEMO=1` viser eksempeldata uden login/server |
| `apps/nuvio-desktop/tv-preview.cmd` | Dobbelklik på Windows: starter `target\release\nuvio-tv.exe --demo` (eller `cargo run --release ... -- --demo`) |
| `apps/nuvio-desktop/ui-tv/app.slint` | TV-UI til fjernbetjening; `build.rs` kompilerer den til `OUT_DIR/tv_ui.rs` |
| `apps/nuvio-desktop/android-tv/` | Android TV-projekt: `AndroidManifest.xml`, `java/com/nuvio/tv/{MainActivity,PlayerActivity,ApkInstaller,ApkProvider}.java` (`PlayerActivity` har undertekst-overlay, lydspor, spol/pause og `nativeEvent` tilbage til Rust; `ApkInstaller`/`ApkProvider` åbner installationsvinduet til selvopdatering), `res/` (ikon, banner, tekster, tema), `build-apk.sh` (bygger universal arm64+armv7-APK og signerer den) og `debug.keystore` (fast debug-signeringsnøgle) |
| `apps/nuvio-desktop/src/lib.rs` | Backend: auth, Supabase, addons, catalogs, streams, commands, `launch_mpv_external`, `list_gpu_adapters`; `run()` only forwards to `ui_native::run()` |
| `apps/nuvio-desktop/src/ui_native.rs` | Native UI glue and real startup (`ui_native::run()`): state (`Ctl`), labels (`L`), views, adaptive tick timer (33 ms busy / 200 ms idle, woken by `UiSender` and `bridge.rs`), Slint callbacks, `guard(...)` |
| `apps/nuvio-desktop/src/ui_native_win.rs` | Win32 FFI: hosts the mpv child window, hooks mouse/keys/wheel, geometry, system tray icon and menu, `local_date_at` (`SystemTimeToTzSpecificLocalTime`) |
| `apps/nuvio-desktop/src/floppy.rs` | Floppy tracker sync: connection settings, pending scrobble queue, per-profile sync state and mirrors, snapshot/feed apply, local mirror helpers |
| `apps/nuvio-desktop/src/tracking.rs` | Trakt and Simkl tracking: device/PIN sign-in, token refresh, scrobble, pending watched push queue, watched/progress pull with per-provider mirrors |
| `apps/nuvio-desktop/src/player.rs` | libmpv loading, embedded DLL extraction, mpv options, session, commands, events (~2,500 lines) |
| `apps/nuvio-desktop/src/video_options.rs` | `PlaybackOptions` / `VideoOptions`: mpv options, buffer presets, GPU adapter, upscaling, custom mpv.conf |
| `apps/nuvio-desktop/src/bridge.rs` | Native replacement for the Tauri bits the backend used: `AppHandle`, `UiEvent` channel (`Json` for `emit`, typed `PlayerState` from `emit_player_state` so the 5 Hz mpv updates skip serde_json), `FromApp` state access |
| `apps/nuvio-desktop/src/crash_log.rs` | Panic hook, `crash.log`, `note()` event log |
| `apps/nuvio-desktop/src/media_controls.rs` | Windows SMTC media controls |
| `apps/nuvio-desktop/src/player_assets.rs` | Subtitle cue parsing (AutoSync-liste og tidslinje med start/slut til TV-afspilleren, valgfri SDH-fjernelse) |
| `apps/nuvio-desktop/src/{services,connected,skip,plugins_repo,metrics,updater}.rs` | Addon/service calls, connected-account and skip-chapter settings types, plugin repo, metrics, GitHub updater |
| `apps/nuvio-desktop/src/player_overlay_linux.rs` | Linux-only overlay (not part of Windows releases) |
| `apps/nuvio-desktop/ui-native/app.slint` | Entire Slint UI: components, global `L` (labels), global `Ico` (icons), views, `AppWindow`, `PlayerBar` (~5,000 lines) |
| `apps/nuvio-desktop/ui-native/theme.slint` | Shared `Theme` global: colours (background, surface, border, text, muted, accent, positive, negative), radii and control heights |
| `apps/nuvio-desktop/ui-native/icons/*.svg` | Bundled line icons (white `#ECECF2`, play/pause dark `#111114`) |
| `apps/nuvio-desktop/icons/` | App icon (`icon.png`, `icon.ico`) |
| `apps/nuvio-desktop/ui/player-ui/*`, `apps/nuvio-desktop/ui/assets/jetbrains_sans_*.ttf` | Legacy player assets. The fonts are embedded by the `app.slint` imports; `player-ui/*` is not used by the Windows UI. Do not delete or move |
| `apps/nuvio-desktop/ui/` (rest), `gen/`, `capabilities/`, `tauri*.json` | Legacy Tauri/WebView leftovers (old JS UI, old configs). Not built, not used by the native app. Do not edit |
| `apps/nuvio-desktop/docs/` | Two old Portuguese notes about mobile parity, not user documentation |
| `crates/nuvio-*` | Workspace library crates (see below) |
| `docs/` | GitHub Pages website (https://cronner.github.io/nuvio-rust, served from `main` `/docs`): `index.html`, `style.css`, `site.js`, `assets/`, `fonts/`, `screenshots/` (1280×830 window captures: PNG for README, WebP for the site) |
| `README.md`, `CHANGELOG.md`, `PLAN.md` | User docs, changelog (Danish, Keep a Changelog), status/ideas |
| `refs/` | Local reference sources (official Nuvio desktop etc.), ignored by git, not part of the build |
| `libs/libmpv-2.dll` | Local libmpv DLL for embedding, ignored by git |

`target/`, `dist/`, `refs/`, `libs/*.dll`, `*.sqlite3`, `*.redb`, `*.pdb` and
the tool folders `.freebuff/` and `.cloud-attachments/` are ignored by git.

The website in `docs/` is plain HTML, CSS and JavaScript in Danish with the
same facts as `README.md`. `docs/index.html` holds static fallback download
links, sizes, version and date for 2027.1.2; `docs/site.js` replaces them
with the latest GitHub Release at runtime. Bump the fallback values and asset
links in `docs/index.html` when a release is cut, and keep `docs/index.html`
in step with user-facing changes.

## Architecture

### Startup and UI loop

1. `main.rs` calls `nuvio_desktop_lib::run()`, which only forwards to
   `ui_native::run()` (`ui_native.rs`). That function is the real startup:
2. `ui_native::run()` installs the crash hook and tracing, builds the tokio
   runtime, resolves `AppPaths`, opens `KvStore` (SQLite) and `CacheStore`
   (redb), loads settings, configures DNS, creates `AppState`, sets up the
   bridge channel, and starts the metrics monitor.
3. It then creates the Slint windows `AppWindow` and `PlayerBar`, applies
   labels to both, loads icons into both `Ico` globals, wires callbacks and
   starts the adaptive tick timer (`TimerMode::Repeated`).
4. Background work sends `Msg` values to the UI thread. `UiSender` wakes the
   timer to 33 ms when a message arrives; while anything is animating or
   loading (player, banners, spinners, pending images) `Ctl::tick()` runs every
   33 ms, otherwise it slows to 200 ms. `Ctl::tick()` applies pending messages
   to the Slint properties, so all UI mutation happens on one thread.
5. Slint callbacks call `Ctl` methods (wrapped in `guard(...)`); long work
   (network, Supabase, addon calls) is spawned off the UI thread.
6. `bridge.rs` gives the backend `AppHandle` (event channel) and `FromApp`
   (global state access) without Tauri.

### Library crates

| Crate | Responsibility |
| --- | --- |
| `nuvio-core` | Re-exports the other crates as `storage`, `supabase`, `integrations`, `plugins`, `p2p` |
| `nuvio-storage` | `AppPaths`, `KvStore` (SQLite `kv_store`), `CacheStore` (redb), crypto (AES-GCM, PBKDF2, HMAC, SHA-256), DNS-over-HTTPS resolver |
| `nuvio-supabase` | Supabase client: auth/session, server discovery (`.well-known/nuvio`), profiles, addon/progress sync, realtime WebSocket, JWT expiry and PGRST303 handling |
| `nuvio-integrations` | Stremio-style addons (manifest, catalog, meta, stream, subtitles), TMDB, Trakt, Simkl, MDBList, debrid, Floppy tracker client, Live TV (`live_tv.rs`: M3U, Xtream, Stalker, XMLTV) |
| `nuvio-plugins` | QuickJS plugin runtime (`rquickjs`), DOM bridge, plugin args/stream results, TMDB prefetch and IMDb→TMDB mapping |
| `nuvio-p2p` | Loader for the optional native P2P engine library and tracker defaults |

### Data and files on disk

- SQLite table `kv_store(namespace, key, value, updated_at)` with namespaces
  such as `auth`, `desktop_settings`, `profiles`, `addons`,
  `addon_manifests_cache`, `watch_progress`, `library`, `search_history`,
  `watched` and `diagnostics`.
- Settings: `desktop_settings` / `config/<user>/<profile_index>` (guest is
  `config/guest/1`). `DesktopSettings` holds the `playback` block
  (`gpu_adapter`, `cache_mb`, `readahead_secs`, `upscale`, `svp`, …) and many
  UI options. Read with `load_settings_inner`, save through the `Ctl` helpers
  (for example `save_playback_edit`), never by direct SQL from the app.
- Profiles: `profiles` / `list_json` holds the Nuvio profiles pulled by
  `pull_profiles` at sign-in and refreshed at startup in `get_auth_status`
  (a non-empty list replaces the cache via `adopt_pulled_profiles`, so new
  profiles from another device show up; `AuthStatusResponse.profiles`); `profiles` /
  `active_index` is the active profile. `select_profile(state, profile_index)`
  validates the index (`set_active_profile`) and returns a local
  `AuthStatusResponse` from `auth_status_from_kv` without network calls.
  Windows (`Ctl::pick_profile` -> `apply_profile_login`) and TV
  (`Tvm::activate_profile`) reload every per-profile part after a switch:
  settings, language/theme, account card, Floppy/Trakt/Simkl state, Home,
  Continue, library, watched, Live TV and addons. On a real switch
  `select_profile` calls `clear_local_profile_cache`: the shared local cache
  keys (`watched/keys_json`, `watched/times_json`, `library/items_json`,
  `watch_progress/entries_json`, `addons/installed_json`) are removed so the
  new profile's cloud pulls start clean instead of uploading the old
  profile's data; pending sync rows stay per profile. Windows guards async
  results with `Ctl.profile_epoch` (`HomeAck`, `WatchedKeys`,
  `LibraryPulled`, `Addons`) and bumps `home_catalog_gen`; TV uses
  `Tvm.profile_gen` for `HomeStarted`, `ContinueStarted`, `ProfileLibrary`,
  `ProfileAddons` and `ProfileWatched`, pulls library, cloud addons and
  watched keys in `spawn_profile_sync`, starts Continue after watched keys
  and restarts Home when cloud addons arrive. Backend pulls also skip local
  writes when the active profile changed while the request was in flight.
  Profile PINs (`NuvioProfile.pin_enabled`) are not prompted yet. The Windows
  player closes first so progress saves to the old profile. Windows shows the
  switcher in a sidebar popup above the account card (when profiles > 0; with
  one profile it still shows the profile and Kontoindstillinger) and
  as chips in the Settings → System account card (when profiles > 1). TV has the `PAGE_PROFILES`
  list page: shown at startup when profiles > 1, and opened by Settings →
  System → "Skift profil…" (that row is hidden when there is only one
  profile).
- Addons: `addons` / `installed_json` is a JSON array of
  `{manifest_url, manifest, enabled}`; manifests are cached in
  `addon_manifests_cache` keyed by manifest URL.
- Live TV: `live_tv` / `catalog/<profile_settings_key>` stores one
  `LiveCatalog` JSON per profile: source fields (`source_type`
  `m3u`/`xtream`/`stalker`, M3U URL/guide URL or local file name and text,
  Xtream server/user/password, Stalker portal/MAC/user/token), the parsed
  `channels`, `favorites` and `recent` channel ids, `guide_url` and the parsed
  XMLTV `guide` (keyed by channel id and display-name alias). Read and written
  with `load_live_catalog` / `save_live_catalog` in `lib.rs`. The catalog is
  local to the profile and is not synced to Nuvio cloud; sign-out and profile
  switches reset the in-memory state (`reset_live_state`) and reload the
  catalog for the new profile.
- Watch progress, library, watched keys and search history are JSON values in
  their own namespaces. Addons are read and written with `load_addons_inner` /
  `save_addons_inner` in `lib.rs`; settings with `load_settings_inner` and the
  `Ctl` save helpers in `ui_native.rs`.
- Nuvio account sync (in `lib.rs`): watched pulls all snapshot pages of 900,
  stores the server delta cursor per user and profile in `sync_state`
  (`watched_<pid>_<uid>`) and applies `sync_pull_watched_items_delta`;
  library pulls pages of 500 and pushes normalized server fields (`name`,
  `poster_shape`, `added_at`, …); failed watched/library/progress/addon
  pushes are queued   (`watched_pending_*`, `library_pending_*`, `progress_pending_*`,
  `addons_pending_*`) and retried before the next pull. Watch progress is
  saved and pushed by `save_progress` only when the snapshot changes
  (`progress_snapshot_changed`), so a paused player keeps its old
  `last_watched` and cannot overwrite newer progress from another player.
  Opening a detail or streams page calls `sync_progress_for_playback`, which
  pulls the server's progress into the local store (ignoring pending ops
  older than the cloud copy) and merges newer progress from the official
  desktop app (`import_official_progress_into_local`); imported official
  progress is also pushed to the server (`import_official_progress_to_cloud`).
  Unpausing also triggers that refresh; `progress:synced` moves playback
  forward (`should_adopt_remote_progress`) when newer progress from another
  player is further ahead, and does not change an explicit start-at-0 target.
  `start_play` uses the newest local resume position (except an explicit
  start at 0). On exit (`exit_from_tray`, also used for a normal window close
  through the shell hook) `save_progress(true)` runs and
  `flush_progress_pending_now` delivers queued updates with a short timeout.
  `sync_addons_from_cloud` pulls cloud addons on login. `owner_uid` in
  `sync_state` (set by `ensure_sync_account` on sign-in) clears local sync
  stores when a different account signs in; first sync against an empty
  cloud account uploads local watched/library/addons instead of wiping them.
- Floppy tracker sync (`crates/nuvio-integrations/src/floppy.rs` and
  `apps/nuvio-desktop/src/floppy.rs`): manual server URL + app token in
  Settings → Floppy. The card shows a status badge (`L.floppy-connected`,
  `L.floppy-not-connected`, `L.floppy-connecting` or
  `L.floppy-connection-error`) driven by derived `SettingsView` properties
  (`floppy-badge-label`, `floppy-badge-tone`, `floppy-status-color`) from
  `floppy-connected`, `floppy-busy` and `floppy-status-tone`
  (`ok`/`warn`/`error`/`muted`, set in
  `render_floppy_status`; `floppy_diag_is_clean` keeps it green only when
  there are no failed deliveries, nothing behind and no last error). The
  diagnostics live only in `Ctl.floppy_conn_diag`: `floppy::connect` returns
  them, and `floppy::connection_summary` (via `spawn_floppy_diag` /
  `Msg::FloppyDiag` with `floppy_diag_gen` stale-reply guard) refreshes them
  from Settings when missing and after every successful sync, so connection
  count and warnings survive a restart. While connected the form is hidden
  and the card shows the server, "Token er gemt og skjult", "Synkroniser nu"
  and "Afbryd"; disconnect first to change server/token.
  `FloppyStatus::Syncing` shows "Synkroniserer…" only for the manual sync
  button (`floppy_sync_now(true)`); background syncs keep the status line.
  Default token scopes are `scrobble:write progress:read
  progress:write watchlist:read watchlist:write catalog:read sync:read`.
  Outbound playback scrobbles (start/pause/stop) and manual watched/unwatched
  marks go through a per-profile pending queue (`sync_state/floppy_pending_<pid>`)
  with `client_event_id` + `Idempotency-Key`; permanent 400/404 errors drop,
  network/5xx/auth errors stay for retry (cap 500). Inbound watched state and
  resume progress use sync contract 2 (`bootstrap`, snapshots, feeds) and land
  in the shared local `watched` and `watch_progress` stores. Sync state and
  mirrors are per profile in `sync_state/floppy_sync_<pid>`; the fingerprint
  resets on a changed URL/token or SyncReset. `toggle_watched_item` takes
  `manual` (UI true, auto-mark at playback completion false); cloud watched and
  progress sync preserve Floppy-mirrored entries via `preserve_floppy_watched`
  and `replace_local_progress_with_cloud`. Auto sync runs every 60 s while
  connected; Settings shows diagnostics from `GET /api/v1/sync/connections/`.
  Saved titles/library are not synced to Floppy.
- Trakt and Simkl tracking (`crates/nuvio-integrations/src/trakt.rs`,
  `simkl.rs` and `apps/nuvio-desktop/src/tracking.rs`): two cards under
  Settings → Tjenester with the same layout as Floppy (status badge from
  `trakt-badge-*` / `simkl-badge-*`, status line from
  `render_tracking_status`, code panel while waiting for approval). The user
  brings their own API app: Trakt Client ID + Client Secret (+ optional
  Redirect URI, default `urn:ietf:wg:oauth:2.0:oob`) with the device-code
  flow (`POST /oauth/device/code`, poll `POST /oauth/device/token`: 400
  pending, 410 expired, 418 denied, 429 slow down) and browser page
  `https://trakt.tv/activate`; Simkl Client ID with the PIN flow
  (`GET /oauth/pin`, poll `GET /oauth/pin/{user_code}`: `result == "OK"` +
  `access_token` approved, `KO` without `device_code` pending, non-blank
  `device_code` expired, page `https://simkl.com/pin`). The browser opens
  with `win::open_url` (ShellExecuteW in `ui_native_win.rs`, only http/https);
  "Åbn browser" repeats it and "Annuller" bumps `tracking_cancel`
  (`Arc<AtomicU64>`) so the poll loop stops; `tracking_gen` drops stale
  replies. After sign-in the card hides the form and shows the account name,
  "Synkroniser nu" and "Afbryd", plus three per-provider switches:
  `scrobble`, `sync_watched` and `sync_progress` (`TraktSettings` /
  `SimklSettings` in `DesktopSettings`, saved through `tracking::set_toggle`;
  all default on). Tokens live per profile in `sync_state/trakt_auth_<pid>`
  and `simkl_auth_<pid>`; `trakt_token` refreshes the Trakt token when it
  expires within 6 hours (`POST /oauth/token`, `grant_type=refresh_token`)
  and clears the auth on 400/401/403. Refreshes are serialized by
  `TRAKT_REFRESH_LOCK` and re-read the stored auth first, because the
  refresh token is single-use and a scrobble can race a sync. 401/403 from
  an API call clears the auth and shows "…-forbindelsen er udløbet. Forbind
  igen.". Disconnect
  clears the token, pending ops and that provider's mirrors; Trakt tokens
  are revoked best-effort (`POST /oauth/revoke`). Scrobbles: start/pause/stop
  are sent directly from `Ctl::tracking_on_state` / `tracking_finish_playback`
  through `tracking::scrobble` when `has_scrobble` is true (progress =
  position/duration; a stop under 1 % that is not completed is sent as pause
  like Floppy; a failed stop at ≥ 80 % queues a watched push as fallback).
  Watched changes from `toggle_watched_item` (manual and auto-mark) are
  queued per profile in `sync_state/tracking_pending_<pid>`
  (  `enqueue_watch_change`, same item replaces the previous op, cap 300) and
  flushed right away (`flush_pending` removes the sent op by value, so an op
  queued while the request was in flight stays queued; Trakt `POST /sync/history` /
  `/sync/history/remove`, Simkl `POST /sync/history` / `/sync/history/remove`;
  body builders `trakt::history_body` and `simkl::simkl_history_body` send
  `shows[].seasons[].episodes[]` for single episodes; permanent 4xx drops,
  network/5xx keeps the op, 401/403 drops the provider's ops). Items map to
  Trakt/Simkl ids by IMDb (`tt…`) or `tmdb:<id>`; other ids are skipped.
  `sync_now` (every 60 s while connected, plus "Synkroniser nu") pulls Trakt
  `GET /sync/watched/movies?extended=full`, `/sync/watched/shows?extended=progress`
  and `/sync/playback?extended=full`, and Simkl `GET /sync/all-items`
  (`get_all_items_typed`: only episodes with `watched_at` count; completed
  movies and completed anime movies without seasons count) and
  `GET /sync/playback`. Resume entries need a duration: an existing local
  entry's duration is preferred, else the provider runtime in minutes
  (`movie.runtime`, or `show.runtime` as the typical episode runtime for
  series); rows without either, or at or above 90 %
  (`CONTINUE_COMPLETE_FRACTION`), are skipped. Mirrors are per
  provider in `sync_state/tracking_state_<pid>` (`trakt_watched`,
  `trakt_progress`, `simkl_watched`, `simkl_progress`): remote rows add and
  update local entries, a key the provider dropped is removed locally only
  when the local timestamp still matches the mirror, the other provider does
  not claim it, and no pending unwatch / `official_ignored_json` entry
  (`w:<key>`, `p:<pkey>`) says otherwise; a local resume point saved while
  the sync runs is kept. Cloud watched and progress sync preserve
  tracker-mirrored entries via the same `preserve_floppy_watched` and
  `replace_local_progress_with_cloud` hooks as Floppy. `on_tracking_synced`
  reloads progress, watched keys, Fortsæt and an open detail page when local
  data changed; the active profile switch in `on_auth` and sign-out clear
  the per-profile card state. Errors from `tracking.rs` are codes
  (`trakt_auth_expired`, `trakt_expired`, `trakt_denied`,
  `trakt_missing_credentials`, `simkl_*`, `not_configured`,
  `trakt_request_failed: …`) mapped to Danish/English in
  `tracking_error_text`.
- System tray (Windows only; `tray_enabled`, `close_to_tray` in `DesktopSettings`): Settings
  → Systembakke toggles a `Shell_NotifyIconW` icon registered on the main
  window (`ui_native_win.rs`, embedded icon resource id 1, callback
  `WM_APP + 1`). With `tray_enabled` on, `WM_SYSCOMMAND` `SC_MINIMIZE` and
  (when `close_to_tray` is on) `WM_CLOSE` send `Msg::Tray(TrayAction::Hide)`.
  The window is hidden with Win32 `ShowWindow(SW_HIDE)` (`win::hide_main`),
  not Slint's `Window::hide()`, because hiding the last Slint window ends the
  event loop. Hiding is armed only when `TRAY_ADDED` is true (icon actually
  registered); when `Shell_NotifyIconW` fails, `set_tray_enabled` returns
  false and leaves the setting off. Left click or the menu item "Åbn Nuvio-rust" sends
  `TrayAction::Show` (`win::show_and_focus` + `show_bar()`); "Afslut" removes
  the icon and calls `request_exit(0)`. The icon re-registers on
  `TaskbarCreated` after an Explorer restart, `WM_QUERYENDSESSION` bypasses
  close-to-tray, and `run()` calls `win::tray_remove` after the event loop.
  Tray menu labels follow the UI language (`win::set_tray_lang`). Single instance (Windows): `run()` first calls `win::claim_single_instance()`, which claims the session mutex `Local\NuvioRustSingleInstance` and registers the message `NuvioRustRestoreWindow`. When another copy holds the mutex, the new process calls `win::signal_running_instance()` (`AllowSetForegroundWindow(ASFW_ANY)` + `PostMessageW(HWND_BROADCAST, ...)`) and returns before it opens SQLite/redb, so it never panics on the locked cache. The running main window handles the message in its wndproc and sends `TrayAction::Show`, which brings back a window hidden in the tray or behind other windows.

### Playback pipeline

1. A stream row delivers a URL (plus optional headers) and
   `VideoOptions` built from the saved playback settings.
2. `player.rs` (`MpvApi::load`) tries libmpv in this order: the
   `NUVIO_LIBMPV_PATH` env var; `libmpv-2.dll` / `mpv-2.dll` next to the exe;
   `<exe>/runtime/`; `<exe>/native/`; the embedded gzip DLL, unpacked once to
   `%LOCALAPPDATA%\NuvioDesktop\runtime\<version>\libmpv-2.dll` (folder name
   is hard-coded, not derived from the exe name); bare DLL names on `PATH`;
   `C:\Program Files (x86)\Nuvio\app\native\`; `C:\Program Files\Nuvio\app\native\`;
   `C:\msys64\ucrt64\bin\`.
3. `create_and_init_mpv` tries these Windows setups in order and logs the one
   that works: `vo=gpu-next,gpu` + `hwdec=auto`, `vo=gpu` + `gpu-context=d3d11`
   + `hwdec=d3d11va`, then `vo=gpu` + `gpu-context=win` + `hwdec=auto`.
   `d3d11-adapter` is set when `gpu_adapter` is configured (Indstillinger → GPU
   til video; adapter names come from the Windows registry via
   `list_gpu_adapters`).
4. Fixed mpv options (among others): `osc=no`, `osd-level=0`, input bindings
   off (we handle input ourselves), `keep-open=yes`, `idle=yes`,
   `force-window=immediate`, `gpu-hwdec-interop=auto`,
   `vd-lavc-software-fallback=yes`, `vd-lavc-threads=0`, `force-seekable=yes`,
   `volume-max=200`, `cache=auto`, `cache-on-disk=no`, `audio-buffer=0.5`,
   `sub-ass-override=yes`.
5. Buffer and network options: `VideoOptions::buffer_options()` returns
   `demuxer-max-bytes`, `demuxer-max-back-bytes`, `demuxer-readahead-secs`
   and `cache-secs` from one place. Indstillinger → Video adds
   `audio-channels=stereo` + `audio-normalize-downmix=yes` (downmix) and
   `target-colorspace-hint=yes` (HDR passthrough), plus explicit `vo` /
   `hwdec` overrides (`gpu-next`/`gpu`, `no`/`auto-safe`) that replace the
   default attempt; an explicit hwdec choice also suppresses SVP's
   `hwdec=auto-copy`. The embedded player adds
   `network-timeout=20` and
   `stream-lavf-o=reconnect=1,reconnect_streamed=1,reconnect_delay_max=5`.
  Live TV with a live buffer also sets `pause=yes` before the file loads
  (see Buffer presets).
   An option the libmpv build rejects is logged to `crash.log`
   (`player: option key=value afvist: …`). On success the log has
   `player: mpv klar (vo=…, hwdec=…): buffer {n}MiB frem/{m}MiB tilbage,
   forudlæsning {s}s`.
6. `launch_mpv_external` (in `lib.rs`) starts an external `mpv`/`mpv.exe`
   (`mpv_path` setting) with the user's extra options, the same
   `buffer_options()` flags and `--d3d11-adapter` when set. Network timeout and
   reconnect flags are embedded-player only, because old external mpv builds
   may reject them.
7. UI-thread mpv calls use the async helpers (`mpv_cmd_async`,
   `mpv_set_prop_async`) so a slow seek cannot block the window. `play()` and
   `stop()` are still synchronous; keep new heavy work off the UI thread.
   The event thread builds the state payload with `build_payload`; the
   overlay JS string (`build_update_js`: two JSON serializations plus a
   `format!`) is only built under `#[cfg(target_os = "linux")]` because the
   Windows player has no overlay window.
8. The player bar is a second Slint window (`PlayerBar` in `app.slint`), but
   it must behave like part of the main window, not a separate floating
   window. `win::hook_bar_window` (`ui_native_win.rs`) makes it an owned
   window of the main window (`GWLP_HWNDPARENT`), removes `WS_EX_APPWINDOW`,
   sets `WS_EX_TOOLWINDOW` (no taskbar button, not in Alt+Tab) and clears
   `WS_EX_TOPMOST`; `PlayerBar` has no `always-on-top`. `layout_bar` stores
   the bar height with `win::set_bar_height(h)`, and `sync_player` (called
   straight from the shell window procedure on `WM_ENTERSIZEMOVE`,
   `WM_EXITSIZEMOVE`, `WM_WINDOWPOSCHANGED`, `WM_SIZE` and `WM_MOVE`) keeps
   the bar on the bottom edge of the client area with the client width
   (`max(cw, 200)`) and the stored height clamped to `ch.max(80)`, the same
   rules as `layout_bar`, and resizes the video host and mpv's child window
   to the client size. Window moves run inside Windows' modal loop, where
   Slint's event loop (and `tick_player`) is blocked; without `sync_player`
   the bar stays behind at the old position until the drag ends. A border
   resize with the player open must NOT use the modal loop: the modal loop
   also keeps the Slint layout (`win-w`, `bar-k`, `bar-pad`, `bar-compact`)
   at the old size until the button is released. `WM_NCLBUTTONDOWN` with a
   resize hit code (`HTLEFT`..`HTBOTTOMRIGHT`) starts `begin_size_drag`
   instead: it captures the mouse; `WM_MOUSEMOVE` calls `size_drag_step`
   (moves the dragged edges, clamps to `MIN_MAIN_W`/`MIN_MAIN_H` at the
   window DPI, calls `SetWindowPos` on the main window) and `WM_LBUTTONUP` /
   `WM_CAPTURECHANGED` ends it. The Slint event loop keeps running during
   that drag, so `tick_player` -> `layout_bar` reflows the controls live.
   Because `DefWindowProc` is not called for the press, the arm brings the
   main window to the foreground itself when it is not already; Esc
   (`WM_KEYDOWN` with `VK_ESCAPE` while a drag is active) calls
   `cancel_size_drag` (restores the start rect, releases capture), and a
   second press on the border during the drag (`WM_LBUTTONDOWN` /
   `WM_LBUTTONDBLCLK` on the shell) is swallowed. Snap-to-edge from Windows'
   modal sizing loop is lost for this border drag; accepted trade-off.
   `close_player` calls `win::release_bar()`. The hooks turn video clicks, keys and the
   mouse wheel into player actions. `player_key_action` maps the player
   keys (Space, arrows, M, F/Enter, Esc), and they are handled on the video
   host, on the bar and on the main window while a video plays: clicking the
   bar (e.g. the volume slider) or the main title bar moves keyboard focus
   to that window, and the shortcuts must still work. `WM_CLOSE` on the bar
   (Alt+F4 while the controls have focus) is forwarded to the main window so
   the app closes; otherwise Windows only hides the bar window and the
   player keeps running without controls. Keyboard and mouse bindings are
   listed in `README.md`. With no video playing, the main-window hook
   (`KIND_SHELL`) handles Ctrl+F (Search with focus), Ctrl+1..6 (pages;
   2 = Search) and Alt+Left (Back, arrives as `WM_SYSKEYDOWN`); other keys
   fall through to Slint. Windows reports AltGr as Ctrl+Alt, so the Ctrl+F
   and Ctrl+1..6 checks require Ctrl without Alt: AltGr characters such as
   @ (AltGr+2 on a Danish keyboard) reach the focused text field instead of
   acting as shortcuts. `Ctl::focus_search` sets `search_focus_pending`
   and `tick` bumps `search-focus-tick`, which `SearchView` watches with
   `changed focus-tick => { search-edit.focus(); }` once the page is shown.
   On the video host, with hold-to-speed on (`win::set_hold_to_speed`),
   `WM_LBUTTONDOWN` captures the mouse and arms a 350 ms timer
   (`TIMER_HOLD_SPEED`): release before the timer is a pause click, else
   `WM_TIMER` sends `HoldSpeedStart` and release sends `HoldSpeedEnd`.
   With the setting off a press sends `TogglePause` at once.
   `HoldSpeedStart` saves the normal speed in `hold_prev_speed` (live mpv
   speed updates are ignored while holding) and plays at
   `normalize_hold_speed` (0.25x-4x, default 2x); `HoldSpeedEnd` restores
   the saved speed.
   The hooks also count activity: clicks, the wheel,
   keys, and `WM_SIZE` / `WM_MOVE` / `WM_ENTERSIZEMOVE` / `WM_EXITSIZEMOVE`
   on the main window touch the idle timer, and `WM_ENTERSIZEMOVE` queues
   `VideoAction::ShowBar` (a hidden bar comes back when the drag ends). Real
   mouse movement is sampled in `tick_player` with `win::cursor_pos()`;
   `WM_MOUSEMOVE` is not used because Windows sends synthetic moves when
   another window hides or appears under the cursor (e.g. the bar itself).
   The video host is a STATIC window, whose default hit-test is
   `HTTRANSPARENT`: real mouse clicks and moves would pass through to the
   main window below instead of the host hook. The host hook therefore
   answers `WM_NCHITTEST` with `HTCLIENT` (the mpv child is disabled, so the
   hit test goes to the host). A double click on the video sends
   `TogglePause` again (undoing the first click's pause) and then
   `ToggleFullscreen`. `tick_player` shows the bar again on any new activity
   while a video plays. Visibility follows the pointer: real mouse movement
   over the visible player (`win::cursor_on_player`, `WindowFromPoint` +
   `GetAncestor` checked against the main window, bar and next-episode card;
   motion outside the player does not count, so the bar does not appear or
   stay up while the mouse moves on another monitor)
   reveals the bar in windowed and fullscreen mode, also while paused, and
   also when another app is the foreground window without activating the app
   (`inactive_bar`). Clicking another app hides an active bar at once; a bar
   revealed by hovering an inactive player is hidden as soon as the pointer
   leaves the player. The bar stays up while the cursor is over the bar
   (`last_bar_geom` from the tick's `layout_bar(force, Some(geom))`; the tick
   reads the client geometry once), a menu is open, something loads or the
   bar is dragged (`!self.bar.get_dragging() || win::size_drag_active()`, so
   a border resize drag keeps the bar up and reflowing). Once the pointer
   has been over the player while the bar is visible (`Ctl.bar_hover_seen`,
   cleared in `hide_player_bar` and when a play starts), the bar hides at
   once when the pointer leaves the player (not over video, bar or
   next-episode card: `pointer_on_player` is false; only with real client
   geometry so the non-Windows stubs keep the old rule), unless a menu or
   the "Still watching?" prompt is open, something loads or the bar is
   dragged. A bar shown while the pointer is already away (keyboard
   shortcuts, right-click ShowBar, title-bar move) and a pointer resting
   over the video hide it after 4 s without mouse movement
   (`player_bar_should_hide`), even when the video is paused. Independent of
   the bar, the mouse pointer over the video hides after `hide_mouse_secs`
   (Settings → Playback, default 4 s, 0 = off, snapped to the chips with
   `hide_mouse_secs_value`) without activity: the rule is
   `mouse_should_hide`, and `win::cursor_on_video` requires the topmost
   window under the pointer to be the main window (not the bar or the
   next-episode card), so the pointer stays visible over controls, menus
   (`player_menu` / "Still watching?"), loading, drags, an inactive app and
   hidden windows. `tick_player` calls `win::set_cursor_hidden`, which sets
   `CURSOR_HIDDEN` and refreshes the window under the pointer; the wndproc
   answers `WM_SETCURSOR` on the video host, mpv's drawing child and the
   shell client with `SetCursor(0)` while hidden, so the picture keeps no
   pointer until movement or leaving the video shows it again.
   `release_subclass`, `install_subclass` and `close_player` reset it. The
   control bar window is layered (`WS_EX_LAYERED` + `LWA_ALPHA`): `layout_bar`
   calls `win::set_bar_transparency` with `pref_controls_transparency`
   (Settings → Playback → Player chips 0–80 %, stored as
   `controls_transparency`, default 0 = solid, snapped to the chips with
   `controls_transparency_value`), and passes 0 % while a menu or
   the "Still watching?" prompt is open so they stay opaque. The bar is
   hidden when `main_visible` is false. The bar height, row, buttons,
   padding, breakpoints, banner and subtitle panel all come from
   `bar_tier_for(log_cw, pref_bar_scale)` (Settings → Playback → Player
   chips Kompakt / Standard / Stor, stored as `bar_scale`, default 100,
   snapped to `BAR_SCALE_PRESETS` with `bar_scale_value`): it divides the
   width by the chosen scale before `bar_tier`, so the whole bar scales
   evenly and a large bar turns compact (icon-only menu buttons) at the
   same point where a standard bar would on a narrower window. `tick_player` also follows the real
   client size (`win::client_geometry`, physical pixels), so the video
   surface keeps filling the window during a resize (or the area returned by
   `video_rect` while the subtitle menu is open).
9. Next episode: `init_next_episode` (called from `start_play`) finds the
   next episode with `flatten_episodes` + `next_episode_after` (the same
   order as the official player: all seasons, sorted by season/episode;
   `parse_episode_groups` is shared with `apply_detail`). From the detail
   page it uses `self.detail`; otherwise it fetches metadata in the
   background (`Msg::NextEp` -> `on_next_ep_meta`, ignored when the player
   closed or moved on). `set_next_episode` fills the card ("S1 E2 • title",
   still/backdrop) and sets `next_aired` with `has_episode_aired` (official
   rule: missing or unreadable date = aired, else YYYY-MM-DD must not be
   after today, `win::local_date`). Only an aired episode shows the bar's
   "Næste afsnit" pill (`bar.has-next`). The card honors the
   `next_episode_enabled` setting.
   `NextBanner` (`app.slint`) is a third Slint window: an owned borderless
   tool window like the bar (`hook_banner_window`, `KIND_BAR`), 292 px wide
   and 62 px tall (77 px with `has-status`); a right swipe of 60 px calls
   `dismissed` -> `VideoAction::DismissNext`.
   `update_banner` shows it in the last 1 % of episodes longer than 60 s
   (official default threshold 99 %, `NEXT_EPISODE_THRESHOLD`) or when the
   video ended, and while a next-episode search or countdown runs. A
   dismissed card stays hidden at the threshold for that episode. It is
   hidden while a menu is open, the main window is hidden or the app is not
   the active window (same rule as the bar); `position_banner` places it
   above the bar's area in the bottom-right corner with the bar's right
   padding, and `sync_player` moves it during window moves and resizes.
   `request_next_episode` (bar pill, card click, N key; official
   `playNextEpisode`) keeps the video playing, shows "Finding source…" and
   runs `start_stream_search` with its own generation
   (`NEXT_SEARCH_GEN_BASE`; `streams:addon` events land in
   `next_candidates` via `stream_choices`). It registers the generation with
   `begin_stream_search_keeping(..., &[sources_gen])` so an in-flight Sources
   search keeps running instead of being cancelled. `decide_next_episode` (on
   `streams:done`, search timeout or `Msg::NextStreamAck` error) picks a
   playable non-magnet stream with the same `behaviorHints.bingeGroup` as
   the stream now playing (`current_binge_group`, set in `start_play`;
   official default manual mode with `preferBingeGroup`), then counts down
   3-2-1 ("Playing via X in Ns…") and calls `start_next_episode` ->
   `start_play` with the player left open. Without a matching stream it
   falls back to `open_next_streams` (close player, streams page). Swipe
   right calls `dismiss_next_banner` (cancel search/countdown, hide card for
   this episode; the bar pill restarts the flow). Official desktop uses the
   same WebView `controls.js` card (292 px, thumb 78x44, header/title/status,
   Play pill).
   `set_banner_region` rounds its corners with a Win32 window region
   (`CreateRoundRectRgn`);    `hook_banner_window` clears
   `WS_THICKFRAME | WS_MAXIMIZEBOX | WS_CAPTION | WS_SYSMENU |
   WS_MINIMIZEBOX` (with `SWP_FRAMECHANGED`), otherwise Windows draws a
   white "Nuvio" caption strip over the top of the card at small sizes.

10. Windows default audio device: the embedded player follows a change of
    the Windows default playback device (for example speakers to a headset).
    `audio_output_watch::AudioOutputWatch` in `player.rs` (hand-written Core
    Audio COM FFI: `IMMDeviceEnumerator::GetDefaultAudioEndpoint(eRender,
    eConsole)` and `IMMDevice::GetId`, polled at most every 250 ms) runs in
    the mpv event thread; on Windows its idle `mpv_wait_event` timeout is
    0.25 s so the poll keeps running while playback is idle. The decision
    logic is the `AudioFollow` state machine (`tick` takes mpv's `aid` and
    `audio-device`, and whether a new default was seen, and returns an
    `AudioFollowAction`: `Reload`, `Select`, `Retry` or `None`; tested in
    `audio_follow_tests`). About 400 ms after a new default device id appears
    (`AUDIO_FOLLOW_SETTLE`) it does nothing when `audio-device` is not `auto`
    (a device pinned in a custom mpv.conf wins), otherwise the event thread
    sends `ao-reload` so mpv reopens its audio output on the new default
    device. When mpv dropped the audio track during the switch (`aid` is
    `no`, unless the user had turned audio off before the switch) the last
    selected track id is selected again with `aid`, which reopens the audio
    output; 1.2 s later (`AUDIO_FOLLOW_VERIFY`) a missing track is retried up
    to two times (`AUDIO_FOLLOW_RETRIES`). Each step writes a `player: …` note
    to `crash.log`. The external mpv launch path is not affected.
    Audio output can also be pinned in the Audio menu: `EmbeddedPlayer::audio_outputs`
    parses mpv's `audio-device-list` (a node property, so `get_prop_string`
    returns JSON; `parse_audio_device_list` keeps `auto` and names with `/`,
    i.e. `wasapi/{guid}` devices, and drops entries such as `openal`) and
    `audio_device` reads the `audio-device` property. The player bar's
    `audio-outputs` model (built by `build_audio_output_model`, `TrackItem`
    rows where `auto` is shown as "Standard (Windows)"/"Default (Windows)")
    is filled by `refresh_audio_outputs` when the Audio menu opens; while menu
    1 is open, `sync_bar_models` compares a snapshot signature
    (`audio_output_snapshot_sig`, devices + current device) with
    `audio_output_sig` and updates the chips when it changes, so a device
    plugged in or removed shows up without reopening the menu.
    `BarAct::AudioOutputPicked` re-reads the snapshot, ignores a pick that
    equals the current device, and checks any other pick against a fresh
    device list: a vanished device is not applied or saved (a
    `player: audio-device=… findes ikke` note in `crash.log`; the chips are
    refreshed and the current output kept). A valid pick calls
    `player_set_audio_device` (`set_audio_device`: `mpv_set_prop` on
    `audio-device`, mpv reopens the audio output on the new device; an error
    is noted in `crash.log` and the current output kept), stores the pick in
    `DesktopSettings.audio_output` (empty = `auto`) and rebuilds the chips
    via `apply_audio_outputs`. `player_play_native` passes the saved device
    to `play()`, which sets
    `audio-device` before `loadfile` only when the device is in the current
    list; otherwise it writes a `player: audio-device=…` note to `crash.log`
    and keeps `auto`. A pinned device makes the follow logic above skip the
    device (as with a custom mpv.conf); picking "Standard (Windows)" stores
    empty and sets `auto` again. The external mpv launch path does not use
    the saved audio output.

### Buffer presets

- Defined once in `video_options.rs`: `CACHE_MB_PRESETS = [36, 96, 192, 384, 768]`,
  `READAHEAD_SECS_PRESETS = [10, 20, 30, 60]`, `LIVE_BUFFER_SECS_PRESETS =
  [0, 5, 10, 15, 30]`, `DEFAULT_CACHE_MB = 192`, `DEFAULT_READAHEAD_SECS =
  30`, `DEFAULT_LIVE_BUFFER_SECS = 10`.
- Values saved by older builds are snapped to the nearest preset with
  `snap_cache_mb` / `snap_readahead_secs` / `snap_live_buffer_secs`; the UI
  highlights the snapped value.
- Live TV-buffer (seconds behind live, 0 = Off/Fra): live playback passes
  `live=true` to `player_play_native`, which applies
  `VideoOptions::live_buffer_secs` (the snapped live buffer; it is not
  clamped to the read-ahead setting because live has its own). The embedded
  player sets `pause=yes` at mpv init and, for live playback with a buffer,
  builds the options with `VideoOptions::live_buffer_options()`, which passes
  `cache-secs` and `demuxer-readahead-secs` = the live buffer instead of the
  read-ahead setting, so the cache fills to that many seconds and no further
  (otherwise playback would start further behind than chosen). It watches
  `demuxer-cache-time` in the player event thread; when the cache reaches the
  target, the thread clears `pause` so playback starts that many seconds
  behind live. If the cache stops growing for 3 s or the wait exceeds
  target + 8 s, playback starts anyway with the cache it has. If mpv rejects
  the `pause` call, the thread retries on the next tick. Both outcomes are
  logged to `crash.log`. While the buffer fills, the payload reports
  `loading` (not paused). The state rules live in `LivePrefill` (`player.rs`,
  tested in `live_prefill_tests`); the event thread only acts on the
  `LivePrefillAction` its `tick` returns. VOD passes 0 and the external mpv path does not
  apply the live buffer.
- Back buffer size is `(cache_mb / 4).clamp(12, 128)` MiB. The largest preset
  therefore uses 768 MiB forward + 128 MiB back.
- `demuxer-readahead-secs` only covers local files; for network streams mpv
  lets `cache-secs` override it, so the read-ahead setting is passed as both.
- Sizing guide: 192 MB / 30 s covers 4K streaming and 4K WEB-DL; 384 MB / 30 s
  or 768 MB / 60 s covers 4K remux at roughly 80–100 Mbps.
- The preset buttons in `app.slint` are hard-coded to match the Rust
  constants; change both together (and the tests in `video_options.rs`).

## UI rules

- Poster memory: decoded images are only kept for the page that is showing.
  `Ctl::sync_page_images` (called from `tick`) runs `clear_page_images` on the
  page that was left (grids, Continue rows, detail backdrop/episodes/cast are
  reset to `Image::default()` and their URLs removed from `Ctl.images`) and
  `restore_page_images` on the new page (loads cached images and re-queues the
  rest from the disk cache). `on_image` patches only the active page, drops
  results whose cache entry is gone, and page builders (`rebuild_home`,
  `rebuild_library`, `push_search_section`, the detail builders, `cw_row`) take
  a load flag so hidden pages do not request images. `open_detail` drops the
  previous detail images first (`clear_detail_images`), and
  `drop_search_results` drops the old search images. Keep this when adding a
  new image-bearing page or a new `self.page = ...` path; the player's
  `next_thumb_url` entry is kept when a page is cleared. On Nuvio TV, `rebuild`
  requests only the rows/cards in the visible window (plus a small forward
  buffer); `decode_scaled_rgba` uses `tv_poster_decode_width(scale)`,
  `MAX_TV_IMAGES` caps the cache with LRU eviction (`evict_images`), and
  `images`/`img_requested`/`img_last_used` are cleared on profile switch, sign
  out, and when a page without posters is shown.
- All UI lives in `apps/nuvio-desktop/ui-native/app.slint`. Rust sets data via
  properties, models and the two exported globals:
  - `L`: every user-visible string. Fill it in `apply_labels()` /
    `player_labels()` in `ui_native.rs` for BOTH Danish and English. If you
    add a label, add the property to `L`, set it in both branches, and use it
    in the `.slint` file. Never hardcode user-visible English or Danish text in
    `app.slint` except the app name `Nuvio-rust`, symbols like `-10s`, and
    neutral punctuation.
  - `Ico`: bundled icons. Load new icons in `load_icons()` (both the main
    window and the `PlayerBar` get their own copy because Slint globals are
    per component instance). Player icons are SVGs in `ui-native/icons/`.
    `back10.svg` and `forward10.svg` were drawn for this UI so the digits stay
    readable at 24 px: a 1.9 px ring (open on the left for back, on the right for forward) with a
    filled arrowhead at the top and the "10" (stroked "1" plus an oval "0",
    cap height about 8 px) inside the ring with clear space around it. The bar
    shows them at 26 px (`icon-size: 26px * root.bar-k`, like the official
    `--side-icon`) in 40 px `RoundButton`s. Check the glyph at real size before
    editing; keep the digits inside the inner radius and away from the
    arrowhead.
- Font: JetBrains Sans is embedded at compile time by the three
  `import "../ui/assets/jetbrains_sans_*.ttf";` lines at the top of
  `app.slint` and used through `default-font-family: "JetBrains Sans"` on both
  windows (same font as the official Nuvio app).
- Theme: `ui-native/theme.slint` exports the `Theme` global (imported by
  `app.slint`). Use `Theme.surface`, `Theme.muted`, `Theme.negative`,
  `Theme.radius-card`, `Theme.radius-control`, etc. for new colours, radii and
  control heights instead of adding one-off literals. Cards use
  `Theme.surface`, `Theme.radius-card` (14 px) and `Theme.border`; buttons and
  inputs are 42 px tall, compact/toolbar buttons 36 px and small icon buttons
  34 px. The colour properties (`bg`, `sidebar`, `surface`, `surface_alt`,
  `accent`) are `in-out` and set from Rust by `apply_theme_global` in
  `ui_native.rs`, using `theme_palette` / `normalize_ui_theme` in `lib.rs`:
  Gold (default), Jade, ArcticBlue, and the AMOLED switch for a pure black
  background. `run()` applies the saved theme before the first frame. This
  covers the main window; `PlayerBar` keeps fixed colours.
- Minimum main window is 960×620 (logical pixels, scaled by DPI) via
  `MIN_MAIN_W` / `MIN_MAIN_H` in `ui_native_win.rs`; keep every page usable at
  that size.
- Reusable components: `PrimaryButton` (white, dark text/icon), `GhostButton`
  (dark, light text/icon; `active` = translucent light with border, `danger` =
  red tint; both 42 px tall, `fs` 14 px), `RoundButton` (round icon button;
  `primary` = white circle with dark icon, for the player's play/pause),
  `PillButton` (icon + optional text pill for the player menus), `ChoiceChip`
  (white pill with dark text for a selected option in settings and season
  lists), `Spinner` (rotating loading arc), `StatusBadge` (dot + label pill for
  connection states such as Konto and Floppy) and `VolumeBar` (custom 0..2
  volume slider with mute in `PlayerBar`).
  Buttons take `icon` + `has-icon`; text needs room next to the icon.
- Account actions: the account card at the bottom of the sidebar is a button
  (`account-ta` TouchArea in `AppSidebar`, 46 px tall, same radius as
  `NavButton`). Its inner `HorizontalLayout` needs
  `cross-axis-alignment: center;` (`alignment` only controls the horizontal
  axis), or the fixed-height logo circle and trailing icon stick to the top
  edge. Clicking the card never signs out: it calls `open-account`, which
  opens the quick profile picker when there are profiles, and otherwise sets
  `settings-section = "system"` and navigates to page 6 (the account card
  under Indstillinger → System). The trailing icon is
  `Ico.chevron-right`. Indstillinger → System → Konto has the account
  buttons: white "Log ind" (`L.btn-sign-in`) for guests (calls `sign-out`,
  which clears the guest state and shows the login page) and red "Log ud"
  (`L.sign-out`) for signed-in users. "Log ud" needs a confirmation: the
  first click sets `SettingsView.sign-out-confirm` and swaps the button for a
  red-tinted box with `L.sign-out-confirm` ("Er du sikker på, at du vil logge
  ud?" / "Are you sure you want to sign out?") and two buttons, "Log ud"
  (calls `sign-out`) and `L.cancel` ("Annuller" / "Cancel", clears the flag).
  `AppWindow.sign-out-busy` (bound two-way into `SettingsView`) is set in
  `Ctl::do_sign_out` and cleared in `Msg::SignOut` and `reset_session_data`;
  while it is true the confirmation box stays up with `L.signing-out`
  ("Logger ud…" / "Signing out…") and the buttons are disabled, so sign-out
  cannot fire twice. `changed section` and "Annuller" clear the flag, so a
  pending confirmation never shows on another settings sub-page. The Konto
  card shows the server connection like
  Floppy: `account-connected` (from `Ctl.account_connected`, set in
  `on_auth` from `st.signed_in` and cleared in `reset_session_data`)
  switches the gray "Ikke forbundet" badge and "Log ind" for a green
  "Forbundet" badge, the server box (`account-server`, set in
  `fill_settings` from `discovery_url` or `backend_url` with
  `/.well-known/nuvio` stripped by `Ctl::server_display_url`) and
  "Log ud". The shared `StatusBadge` takes the label and a tone
  (`ok`/`error`/`warn`/`muted`); labels are `L.account-connected` and
  `L.account-not-connected`.
- Scroll gutters: the Fluent `ScrollView` scrollbar (14 px) floats over the
  right edge of the viewport. Lists whose rows carry a play button, count or
  check mark give the inner `VerticalLayout` of the `ScrollView`
  `padding-right: 14px` (or `max(14px, 14px * root.bar-k)` in `PlayerBar`), so
  the scrollbar never covers the rows.
- Hover polish: cards, buttons and rows animate `background`, `border-color`
  or `transform-scale` with `animate ... { duration: 120–260ms; easing: ease-out; }`.
  Avoid animating layout widths/heights of text; Slint's layout pass keeps
  fixed geometry stable.
- Player bar geometry: `PlayerBar` is 60 px tall at `bar-k` 1.0 (14 px top
  band holding the 14 px seek hit line + 40 px single controls row + 6 px
  bottom padding; Live TV centers the 40 px row with 10 px top/bottom padding
  and has no seek line; `PLAYER_BAR_H` in `ui_native.rs` matches `bar-h` in
  `app.slint`), 600 px when a menu is open (660 px for the Sources menu), and as tall as
  the client area when the subtitle menu (`menu == 2`) is open, so the
  subtitle box reaches the top edge like the official Nuvio subtitle modal
  (the height is `ch` in `layout_bar` while the menu is open). The Subtitle
  menu is a left-docked rail panel next to the video (like the official
  Nuvio subtitle rails): `menu-box` starts at x 0 with width
  `menu-panel-w` (`subtitle_panel_w(log_cw, k)` = `min(640 * k, 52 % of
  the window width)` logical px, set in `layout_bar`). `win::set_bar_shape`
  (`ui_native_win.rs`, called on every `layout_bar` call) sticks the shape
  (window size, `panel_px`, 60 px * k * scale bottom strip) into atomics
  and cuts the video area right of the panel and above the strip out of
  the full-size bar window region with `CombineRgn` `RGN_DIFF`, so the
  Slint window keeps full-width bottom controls; identical shapes are
  skipped by `BAR_REGION_KEY`, so a DPI move that changes the logical
  panel/strip pixels without changing the physical size re-applies it.
  `sync_player` re-applies the region after it moves or resizes the bar
  window; `tick_player` takes the same rectangle from `video_area`
  (`Ctl::video_rect`), sends it to `player_set_bounds_native` and calls
  `win::place_video` (video host + mpv's drawing child; `sync_player` uses
  the same helper during the modal move/resize loop), so mpv scales the
  picture and its centred subtitles into the visible area right of the panel
  and above the strip (instead of hiding them behind the panel); with the
  menu closed the
  video fills the client area again. The visible video is the real video
  surface and receives the normal player clicks (pause, double-click
  fullscreen, wheel volume) while the menu stays open, so the user can
  see and steer playback (e.g. pause on a line) while capturing subtitle
  text. `release_bar` clears the panel atomics and the shape key;
  `subtitle_panel_w` and `video_area` are tested in `player_bar_tests`.
  The bar is an owned, non-topmost window of the main window; it always
  spans the client width (`w = cw.max(200)`) and
  sits on its bottom edge. While the user drags or resizes the window,
  `sync_player` in `ui_native_win.rs` keeps it glued there with the client
  width and the `BAR_H` height from `layout_bar` clamped to `ch.max(80)`
  (same rules as `layout_bar`). Everything sits on one row: transport
  (±10 s / play / +10 s, or channel up/down on Live TV), volume (mute, slider,
  percent), the title group (LIVE badge, title and meta on one line; the
  nested `HorizontalLayout` has `horizontal-stretch: 1` so it takes the free
  space between the fixed groups and `alignment: start` so the items keep
  their preferred sizes on the left and the rest of the cell stays empty;
  both texts elide), time, status, skip and next-episode pills, the menu
  pills, the aspect pill and close. Stretch rule: Slint box layouts sum the
  stretch of their children and a non-pinned cell can end up with a non-zero
  stretch, so every fixed cell in the row (transport, volume, time, status,
  skip, next, menu buttons, aspect, close) sets `horizontal-stretch: 0`
  explicitly; only the title group keeps `horizontal-stretch: 1`. Without
  the pins a fixed group takes part of the free space and pushes the title
  group right. Inside the title group the title Text has
  `horizontal-stretch: 1` only to set the shrink order: the title elides
  before the meta, while `alignment: start` keeps both at their preferred
  size when there is room. Double-click on the free row area (`row-ta`, the
  whole 40 px row behind the controls) toggles maximize/restore. Inner
  horizontal layouts need `cross-axis-alignment:
  center;` (`alignment` only controls the main axis), or fixed-height buttons
  sit at the top of the row. Bar tiers (`bar_tier`): ≥ 1440 px `k` 1.12,
  pad 28, full pills; ≥ 1160 px `k` 1.0, pad 24, full pills; ≥ 900 px `k`
  0.92, pad 20, compact; else `k` 0.86, pad 14, compact. In compact mode
  (`bar-compact`) the menus switch to round icon-only buttons, the volume
  slider narrows to 56 px and the volume percent label is hidden. `layout_bar`
  mirrors `app.window().is_fullscreen()` into the bar's `fullscreen`
  property: in fullscreen the button shows `labels.exit-fullscreen` and
  `Ico.fullscreen-exit` (`icons/fullscreen-exit.svg`). Dragging the seek bar
  sends `seek-preview(fraction)` (no seek, and `on_bar` must not refocus the
  video while dragging or Slint loses the pointer grab); `SeekTo` seeks and
  refreshes the bar; the seek buttons call `push_bar_state` right away for
  instant feedback. `start_play` resets `sub_delay_ms` and the bar's delay
  text. Player menu lists (`audio-tracks`, `subtitle-langs`,
  `subtitle-options`, `speed-options`, `resize-options`) are assigned
  through `sync_bar_models()` with content signatures
  (`audio_model_sig`, `subs_model_sig`, `speed_model_sig`,
  `resize_model_sig`, `fnv1a` + `fnv_tracks`): `push_bar_state` runs on
  every player state update (5 Hz),
  and a fresh `VecModel` each time re-lays out the open menu (and can reset
  its scroll position). `audio-outputs` (Audio menu chips) is the
  exception: it is set when the Audio menu opens and re-synced by
  `sync_bar_models` only while menu 1 is open (snapshot signature). `push_bar_state`
  guards only the `format!`-backed
  strings (`status_text`, `vol_text`, `speed_text`), updates the pos/dur
  labels once per whole second (`last_pos_secs`, `last_dur_secs`), and plain
  setters (`paused`, `buffered`, `position`, `duration`) rely on Slint
  skipping equal values. The `PillButton` inner padding/spacing scale with
  its `k` property, which every bar/menu pill sets to `root.bar-k`.
  `PlayerStatePayload` arrives typed via `UiEvent::PlayerState`, and
  `apply_player_state` maps `MediaTrack` to the UI's `TrackDto`.
- Picture fit in the player (official `PlayerResizeMode`): the control row
  has an Aspect pill (`PillButton`, icon `ui-native/icons/aspect.svg` =
  `Ico.aspect`, label = the current mode in `resize-text`) that opens menu 6
  (`PlayerLabels.aspect-title`, "Billedformat"/"Aspect"). It sits at the
  right end of the row, after the menu buttons and before the close button;
  the title text elides instead. `resize-options` is a `TrackItem`
  list built by `build_resize_model` (Fit/"Tilpas", Fill/"Fyld", Zoom,
  Stretch/"Stræk" - the official's four resize modes), kept in step by
  `resize_mode_label` and `RESIZE_MODES` (one label table, mode ids),
  `sync_bar_models` via `resize_model_sig` (mode + language); the menu
  also shows `PlayerLabels.aspect-hint`. `BarAct::ResizePicked` normalizes
  the id (`player::normalize_resize_mode`), calls `player_set_resize_mode`
  (`EmbeddedPlayer::set_resize_mode` -> `apply_resize_mode`: `keepaspect`
  and `panscan` on the running mpv), saves `DesktopSettings.resize_mode`
  (Zoom = panscan 0.5 as in the official Android engine; the official
  desktop bridges use panscan 1.0 for both Fill and Zoom),
  and re-syncs the bar; a failed call is noted in `crash.log` and nothing
  is saved. `resize_mode_props`: fit = `keepaspect=yes, panscan=0.0`,
  fill = `yes, 1.0`, zoom = `yes, 0.5`, stretch = `no, 0.0`; an empty or
  unknown saved value falls back to fit. `player_play_native` passes the
  saved mode to `play()`, which applies it before `loadfile`;
  `begin_live_play` and `start_play_at` load it into
  `Ctl.player_resize_mode`. External mpv is not affected.
- Sources in the player (official `PlayerSourcesPanel`): the right menu group
  has a "Kilder"/"Sources" button (menu 4; icon `ui-native/icons/source.svg`,
  pill label `PlayerLabels.sources`; `PlayerLabels.subtitles` is the short
  "Tekst"/"Subs" so all five pills fit). Opening menu 4 calls
  `open_sources_menu`: an already loaded list is shown again without a new
  search (official `loadSources` without forced refresh), while an empty
  list calls `start_sources_search`, which runs `start_stream_search` for
  `play_target` with its own generation range (`SOURCES_SEARCH_GEN_BASE`),
  accepts `streams:addon`/`streams:done` while the player is open, and fills
  the `sources` model (new `SourceItem` struct) plus `source-filters`
  (`StreamCat`, shown only with more than one addon). `Genindlæs`
  (`BarAct::SourcesReload`) always clears and refetches. `StreamGroupDto.order`
  is copied to `StreamChoice.addon_order`; incoming rows are merged with
  `extend_stream_choices`, which drops duplicate hashes/links and sorts by
  quality bucket, score and addon order. `rebuild_sources_model`
  marks the current source via `current_source_index` (exact URL, else one
  unique addon+provider+name+detail match) and shows the "Spiller"/"Playing"
  chip; `SourceRow` reuses `active_source` matching on reload. Row text is
  collapsed with `source_row_text` (the multi-line description would overflow
  the compact row). `sources` and `source-filters` are persistent models
  (`sources_model`, `source_filters_model`, created in `run()` and set once on
  the bar); `rebuild_sources_model` syncs them in place with `sync_model`
  (prefix/suffix diff → `set_row_data`/`insert`/`remove`), so addon replies
  patch the existing rows instead of resetting the repeater and the list.
  The current row is exposed via `sources-scroll-row`; the derived
  `sources-scroll-y` is the offset that puts it one row below the top
  (`(row - 1) * 68px * bar-k`; 68 px = SourceRow 62 px + 6 px gap). The
  Sources rows stay in the tree while the menu is closed (`if (root.menu ==
  4 || root.menu == 0)`), so `changed menu` can place `sources_scroll` in
  the same frame the menu opens using that laid-out height (official
  scroll-to-current); closing to menu 0 keeps the position, and opening
  another menu resets the shared ScrollView to the top. Streaming results
  and `streams:done` never bump `sources-scroll-tick`, so the list stays
  still while it fills in place and manual scrolling is kept. Only
  `request_sources_scroll` in `open_sources_menu` (loaded list, no search
  running: fallback after layout, e.g. a list that changed while the bar
  was hidden) and on a filter pick (`BarAct::SourcesFilterPicked`) bumps
  the tick; the one-shot `PlayerBar` timer (`sources_scroll_timer`, 40 ms)
  stops itself after the jump and when the menu closes and sets
  `sources-scroll-y`. `sources_scroll_row` is `-1` while the playing
  source is not in the list; the timer then leaves the scroll position
  alone. While rows are visible, the loading hint ("Henter kilder…") sits
  in the menu title row, not in the scrolling list, so the rows do not
  move when loading ends.
  The menu panel (`menu_panel`) stays in the element tree
  with `visible: root.menu != 0` so the timer can reach the ScrollView by id.
  Slint keeps `visible: false` elements in the layout, and the fluent
  `ScrollView` has a 50 px `min-height` that wins over `max-height`, so while
  the subtitle menu (`menu == 2`) is open `sources_scroll` collapses with
  `min-height: 0px`, `max-height: 0px` and no stretch; the language and option
  rails then get the remaining height above the bar instead of ending early
  and cutting the selected option row.
  The panel shows `source_context_label` ("S1E2 • title" or movie title), a
  "Genindlæs" button and loading/error/empty states. Selecting
  a row (`BarAct::SourcesPicked`) calls `switch_source`: it saves progress,
  closes the menu and calls `start_play_at(target, choice, Some(position))`
  so `resolved_play_start` keeps the exact playback position; volume, speed
  and pause state are restored after the restart. In `player.rs`,
  `start_position` is the single rule for the `start` seek; `CachedPlayerState`
  starts its `position_secs` from it and ignores an unavailable `time-pos`
  report, so payloads sent while the new file loads report the start
  position to every consumer (bar, SMTC, overlay). `apply_player_state` also
  routes mpv's position through `next_play_position`, which never moves
  backward while `loading` is on (a missing or pre-seek `time-pos` cannot
  pull it down to 0:00). The bar therefore keeps showing the start position
  during the load, and a source switch made while the new source still loads
  continues from the same position. `start_play_at` (wrapped
  by `start_play`) resets the Sources state on episode/source starts;
  `close_player_inner` clears `play_target`/`active_source` and cancels the
  search. Tests live in `player_sources_tests` in `ui_native.rs`.
- Addon subtitles: `player_fetch_addon_subtitles` queries all enabled addons
  with the `subtitles` resource. It passes OpenSubtitles extras
  (`build_subtitle_extra`: `videoHash`, `videoSize`, `filename`) built from
  the stream's `behaviorHints` or computed with
  `compute_opensubtitles_hash_with_headers` (HEAD, with a Range 0-0 probe
  fallback, then first/last 64 KiB). The hash probe is bounded to 5 s.
  `start_play` bumps `subs_gen`, sets `addon_subs_loading`, and
  `Msg::AddonSubs` drops stale results and clears the flag (also on error).
  When no installed addon returns subtitles, it falls back to
  `https://opensubtitles-v3.strem.io` via `fetch_opensubtitles` (no API
  key). `AddonSubtitle.label` carries
  `movieReleaseName`/`subtitleFileName`. Do not add a duplicate built-in
  result when an installed addon already returned tracks.
- Subtitle menu grouped by language (legacy player's language-first modal):
  `build_subtitle_menu` turns the embedded tracks (non-external
  `player_subs`, with `TrackDto.codec`/`forced` from `MediaTrack`) and the
  addon subtitles into options grouped by `subtitle_group_key` (English
  language name in lowercase, so `dan`/`da`/`dansk`/`da-DK` share `danish`;
  `__unknown__` for empty/`und`). `subtitle_language_label` strips region
  subtags (`en-US`, `es-MX`, `es-419`) except the region-specific labels
  (`es-la`, `zh-cn`/`zh-tw`/`zh-hk`) and resolves full English or
  Danish language names (`Spanish`, `Spansk`) through `PLAYBACK_LANGUAGES`. `subtitle_group_rank` orders the rows:
  Danish, English, the rest alphabetically by shown label, unknown last.
  `subtitle-langs` (`SubtitleLangItem { key, label, count, selected }`) is
  the Off row (`key = "__off__"`) plus one row per language with its option
  count (shown as the `TrackRow.count` badge); `subtitle-options`
  (`SubtitleOptionItem { id, source, title, meta, selected }`) holds the
  options of the active language, and `subtitle-options-empty` carries the
  empty-state text ("Subtitles are off." / "Loading subtitles…" /
  "No subtitles found."). Option rows (`SubtitleOptionRow`) show the source
  chip ("Indbygget"/"Embedded" or the addon name), the title (track title
  or release label, falling back to the language/addon name) and meta
  ("Tvunget"/"Forced" and the codec for embedded tracks). `Ctl.sub_lang_key`
  is the picked language row (empty follows the selected subtitle's
  language); `pick_subtitle_lang` only changes the shown language, while
  the Off row calls `pick_subtitle("-1")`. `pick_subtitle` stores the
  picked option's language in `sub_lang_key`; playback start and
  `close_player_inner` clear it. `subs_model_sig` hashes `sub_lang_key`,
  `addon_subs_loading` and the codec/forced track fields.
- Auto Sync (subtitle menu): `sub_sync_capture` stores `sync_captured_ms` and
  `sub_sync_load` downloads cues via `player_load_subtitle_cues` using
  `active_play_headers` (the stream headers from `start_play`);
  `fetch_subtitle_text_with_headers` trims headers and drops empty values and
  `Range` before the request. Manual delay buttons call `clear_sync_pick`, so
  a picked row and its applied delay never contradict a manual edit.
  `push_sync_state` lists the cues within ±300 s of the captured time
  (`SUB_SYNC_WINDOW_MS`) in playback order, up to 200 (`SUB_SYNC_CUE_MAX`):
  when the window holds more, the closest lines are kept; with no line in
  the window the closest lines are offered (`nearby_cue_indices`). They are
  two-line `CueRow`s in a scrollable list (`cues-h`: two rows = 96 px
  minimum, 320 px maximum, leaving room for the rails below), plus a
  status line for captured time or applied delay. The rows live in a
  persistent `sync_cues_model` (`VecModel<CueItem>`), written by
  `update_cue_model`: when id, time and text are unchanged only a changed
  selection flag is written in place (keeping the list's scroll position
  and avoiding a rebuild of up to 200 rows); a different row set calls
  `set_vec`, bumps `sync-cues-reset-tick`, and the `CueList` ScrollView then
  jumps back to the top (`content-y = 0px`), so a new capture or reload
  starts at the top while a pick keeps the position. `update_cue_model`
  returns whether it replaced the rows and is tested in
  `auto_sync_tests`. Picking a cue in `sub_sync_apply_cue` sets delay =
  captured time − cue start
  (`auto_sync_delay_ms`, clamped to ±300 s `SUB_DELAY_LIMIT_MS`; no fixed
  compensation, the same rule as the legacy player), marks the row
  (`sync_selected_cue`, `sync_applied_ms`), and keeps the list open for
  another pick; the status line then shows both captured time and delay.
  `start_play_at` and `begin_live_play` reset `sub_delay_ms` and the bar
  text and also call `player_set_subtitle_delay(state, 0)` to keep mpv's
  `sub-delay` in sync (each play creates a fresh mpv, so this is defensive).
  `nearby_cue_indices` and `auto_sync_delay_ms` are tested in
  `auto_sync_tests`; `subtitle_group_key`/`subtitle_group_rank` in
  `subtitle_label_tests`. `player_assets.rs` parses SRT, WebVTT,
  ASS (honouring the `Format:` line) and TTML/DFXP into `SubtitleCueItem`;
  parser tests live in that file. The OpenSubtitles v3 helper lives in
  `crates/nuvio-integrations/src/addons.rs`: `OPEN_SUBTITLES_V3_BASE`,
  `open_subtitles_url`, `build_subtitle_extra`, `fetch_opensubtitles`,
  `fetch_subtitle_text_with_headers` and
  `compute_opensubtitles_hash_with_headers` (HEAD, Range 0-0 probe, then
  first/last 64 KiB; keeps stream headers except `Range`).
- Rows of option buttons use `FlexboxLayout` with
  `flex-wrap: FlexboxLayoutWrap.wrap;` (the property is `flex-wrap` and the
  enum value is `FlexboxLayoutWrap.wrap`, not `wrap`), so they wrap in narrow
  windows. `ChoiceChip` preset buttons are 104 px wide; GPU adapter 240 px.
- Streams page (`StreamsView`): the list is grouped by quality. Rust
  `stream_quality` reads "4K", "1440p", "1080p", "720p", "SD" or "other"
  from the stream name/title/description (best tag wins).
  `STREAM_QUALITIES` is the single bucket table (best first) used by
  `rebuild_streams_model` and `pick_stream_quality`.
  `rebuild_streams_model` fills two models: `streams_model` (rows: a header
  row with `header` + `count-text`, then the cards of that category) and
  `streams_cats_model` (filter chips "Alle" + each non-empty category; the
  `StreamCat.count` number is shown in parentheses in a muted colour, e.g.
  "4K (5)", so it cannot be read as part of the quality). Both models are
  synced in place with `sync_model` (prefix/suffix diff → `set_row_data`,
  `insert`, `remove`), so addon replies that arrive while the page loads
  patch the existing cards instead of resetting the repeater and the
  list; `sync_model` is tested in `player_sources_tests`. `pick_stream_quality`
  sets `streams_filter` (key "" = all, reset in `open_streams`); cards keep
  their index in `streams`, so `pick_stream`
  still works under a filter. `split_stream_detail` splits the raw lines:
  plain lines go into `detail` and short emoji-prefixed info lines (size,
  language flag) are split at their emojis (`stream_emoji_segments`) into
  the muted `meta` line; an emoji-led line with several emoji-separated
  facts (for example "📦 2.74 GB ⚡ 12 Mbps 🎞️ HEVC") counts as info too,
  even when it is longer than 32 characters. `display_stream_detail` turns
  raw release lines into a short card text: lines that repeat the
  page/episode title (`streams_ctx` or `play_target`), carry an episode code
  or file extension, or look like "Title (year)" are reduced to technical
  tags from `stream_word_tag` / `stream_pair_tag` (codec, source, HDR,
  audio; max 6, tags already in the stream name are skipped; "DV", "HDR10+"
  and "HDR 10" are recognized); short notes are kept (max 2).
  `rebuild_streams_model` and `rebuild_sources_model` use it for the shown
  text. `StreamChoice.detail` and `StreamChoice.meta` keep the split raw
  parts, and `current_source_index` compares both so sources that differ only
  in size or language stay distinct. Stream cards hide an empty `detail`
  (max 2 lines) or `meta` line. The name column is 240 px preferred (shrinks
  to 160 px) and wraps to two lines; the per-row `quality` pill is hidden
  for "other" and below 700 px view width. The title in the header is a click
  target (`title-picked` -> `streams-title-picked` ->
  `Ctl::streams_open_detail`) that opens the title's detail page through
  `streams_detail_target` (media type from `card_content_type`, meta id from
  `PlayTarget.detail_id`, else `content_id`; Continue cards carry their
  resolved `detail_id` via `cw_detail_id`). When the previous history entry
  is the detail page of the same title, the click calls `nav_back()` instead
  of opening a second copy. Leaving the streams page cancels a running
  search; `nav_show(PAGE_STREAMS)` starts it again with
  `restart_streams_search` while `streams_loading` is still set, so the list
  never returns to a dead spinner (it clears the loaded rows and the quality
  filter so results are not added twice). The header title is capped at
  `title-cap` (`max(220px, root.width - 420px)`) and elided beyond that.
  Tests live in `stream_display_tests` and
  `player_sources_tests::streams_title_opens_the_series_or_movie_page`.
- Colors: background `#0D0D0D`, surfaces `#111112` (sidebar) / `#161619` /
  `#1B1B1F`, borders `rgba(255, 255, 255, 0.06–0.10)`, primary text `#F5F7F8`,
  muted `#969CA3`, accent yellow `#F0C75E`, positive green `#6FE3A1`. Keep the
  dark theme consistent with the official Nuvio desktop app (`ui/styles.css`).
- Catalog grids use fixed poster widths like the official Nuvio desktop app:
  `card-w` in `HomeView` / `SearchView` / `LibraryView` is 176 px (160 px
  below 900 px view width, 140 px below 700 px). `SectionView` and the recent
  search row wrap with `FlexboxLayout` (`flex-wrap:
  FlexboxLayoutWrap.wrap`); Rust puts all cards of a section in one model row
  (`CardGrid`, `SearchView` / `LibraryView`). Cards never grow when the
  window is maximized. Home catalog sections keep up to
  `HOME_SECTION_MAX_ITEMS = 50` previews (Cinemeta's whole page; the cache
  signature is prefixed `v2#` so older 20-item caches refetch) and show the
  first 20 titles (or all, when the catalog has fewer) rounded up to full
  rows: `SectionView.cols` (cards per row
  at its actual width) reports through `cols-changed` → `HomeView` →
  `AppWindow.home-cols-changed` → `Ctl::on_home_cols_changed`; `tick` applies
  a changed count and calls `rebuild_home`, which slices each section with
  `home_section_show_count` so extra previews fill the last row and no empty
  slots appear at the right on wide windows. `home_cols_for_window` mirrors
  the layout (sidebar rail 68, padding 64, card 176/160/140, gap 16; the
  scrollbar overlays the content and is not subtracted) until the first
  report. `CardItem.watched` shows the `WatchedBadge`
  (white check circle, also used on watched episode thumbnails) in the
  top-right corner of watched posters (Home, Search, Library; key is the
  content id via `card_watched`). `refresh_watched_cards` updates the flag in
  place through `CardGrid::set_watched` (keeps scroll) from `on_watched_keys`
  when the set changes and from the movie auto-mark in `save_progress`.
- Continue-watching cards use the `ContinueItem` model and `ContinueCard`: a
  16:9 landscape tile (artwork cover, dark bottom fade, code/title/episode
  bottom-left, status badge top-right, progress line). The top-right status
  badge follows the official Nuvio cards (`cw_badge` in `ui_native.rs`):
  in-progress cards show the time left (`37 min tilbage` / `37m left`,
  `1 t 39 min tilbage` / `1h 39m left`, whole hours keep the minutes:
  `1 t 0 min tilbage` / `1h 0m left`; unknown duration shows no badge,
  never a percentage). Next Up cards show `Nyt afsnit`/`New Episode`
  on the blue `#1D4ED8` badge when the next episode aired after the seed was
  finished and within 60 days (`CW_RELEASE_ALERT_WINDOW_MS`; `Ny sæson`/`New
  Season` on amber `#B45309` when the next `season` differs from
  `seed_season`), `Sendes 21. jan. 2027` / `Airs 21 Jan 2027`
  (today/tomorrow/in N days within a week; `released_ms`, converted with
  `utc_day_of` because date-only air dates are midnight UTC) while the air
  date is upcoming, else `Næste`/`Next Up`; finished cards show
  `Set`/`Watched`. `release_alert` is computed at display time in `cw_badge`
  from `released_ms`, `seed_at` and the current time, so cached cards switch
  to `Nyt afsnit` when the episode airs. Time-left and air-date badges use
  `rgba(13, 13, 13, 0.80)`. `ContinueItem.badge-tone` selects the color (`0`
  dark, `1` blue, `2` amber) in `ContinueCard`. Width is
  `clamp((root.width - 100px) / 3, 240px, 345px)`, matching the official Nuvio
  card (345 × 194 px); the 8 px slack keeps three tiles on one line. Rust prefers landscape art in `rebuild_cw`:
  `artwork` → `background` → `poster`.
  The title text on a Continue card is a click target that opens the title's
  page (`title-picked` -> `continue-title-picked(key)` -> `Ctl::on_continue_title_picked`
  -> `open_continue_detail`, using `cw_detail_target`); the rest of the card
  keeps `on_card_picked`. Tested in
  `cw_badge_tests::continue_card_title_opens_the_series_or_movie_page`.
- Sidebar item "Fortsæt" (`L.nav-continue`, `Ico.continue-watching`) opens the
  dedicated Continue page `PAGE_CONTINUE = 8` (`ContinueView`). It shows the
  same `continue-cards` model as the Home section in a full wrapping grid,
  with `continue-loading` (spinner, only while no old cards are shown),
  `continue-empty`, and a refresh button (`continue-refresh` -> `refresh_cw`).
  `start_continue_watching` sends the list as one snapshot right after the
  progress pull, built from local progress and cached metadata only (no addon
  `/meta` is awaited). The snapshot reads the cache with `CacheStore::peek`
  (no expiry-eviction writes before the list is emitted), and seed cache
  writes derived from cached meta happen after `home:continue-watching-done`:
  `home:continue-watching-item` cards are
  staged in `cw_stage` (by generation and order) and swapped into `cw_cards`
  on `home:continue-watching-done`; rebuilding on every arriving card made
  the grid reflow through partial lists and the artwork jump left and back
  (also on the Home Fortsæt section). The swap skips `rebuild_cw` when the
  cards are unchanged. Missing or stale `/meta` lookups run in the background
  (`continue_meta_v1`, 6 h fresh, plus the long-lived `continue_meta_last_v1`
  used for the instant snapshot) and arrive as
  `home:continue-watching-update { gen, card }`; the UI patches that slot in
  place (`cw_row` + `set_row_data`, matched by `cw_key` through `cw_by_key`),
  so no card moves, and an empty title shows the loading text. Finished-series
  seeds resolve from the `continue_seed_v4:<id>:<season>:<episode>` cache
  (v4 cards carry the next episode's air date plus the seed's finish time
  and season for the badges; seed timestamps checked; older than 6 h
  revalidates) or cached meta; cold
  or stale seeds resolve in the background and can send one
  `home:continue-watching-plan { gen, items }` with the complete list — same
  slots and order patch rows in place, a real membership/order change rebuilds
  the grid. A failed seed lookup (`SeedLookup::Failed`, e.g. offline or
  timeout) keeps the previous card and the cached seed, so it never removes a
  Next Up/"Set" card; a cold seed that fails is not cached and retries on the
  next refresh. A next-up card only uses the episode still when the episode
  has aired (`released_ms` present and past); an unreleased or "TBA" next
  episode uses the backdrop or poster at once, because Cinemeta's
  `episodes.metahub.space` still URL answers 404. Resolved seed stills are
  verified with `image_url_ok` and fall back to backdrop/poster when they fail;
  a still taken from cached meta also starts a background seed job (`needs_job`)
  so it is verified once before the v2 seed cache is saved as fresh. In the UI
  a failed Continue image URL also switches the tile to the next candidate
  (`retry_cw_image`, backdrop then poster) and `cw_row` skips URLs that already
  failed. `home:continue-watching-done` carries `seeds_pending`: while true an
  empty list keeps its spinner and Home does not show its empty state;
  `home:continue-watching-settled { gen }` clears it when all seed lookups
  are done. Background events from an older generation are ignored by
  `cw_gen`. `update_home_flags` counts a pending visible refresh or pending
  seeds as content so Home does not flash its empty state.
  `start_continue_watching` keeps up to `CONTINUE_WATCHING_LIMIT = 300`
  in-progress titles (newest unfinished entry per content id, position > 0,
  and under 90 % complete) and pulls up to the same number from
  `sync_pull_watch_progress`. Finished series (>= 90 % progress plus synced
  watched history with `watched`/`times_json`) also produce Next Up cards
  (`kind = "next"`, max 15) and recently finished cards (`kind = "done"`,
  90 days, max 12). Home shows the first `HOME_CONTINUE_LIMIT = 9` cards via
  `home-continue-cards`; the Continue page shows all cards. Settings → Home & calendar
  (`L.settings-home`) lists `HomeLayoutItem` rows: the pseudo-key `continue`
  (Fortsæt) plus one row per enabled non-search catalog (key
  `addon_id:type:catalog_id`, `home_catalog_registry` in `lib.rs`; the subtitle
  shows the addon and localized movie/series), in `home_section_order`, with
  `home_hidden_sections` for hidden rows. Keys of disabled addons stay at the
  end of both lists so their layout comes back when re-enabled. Commands
  `home_layout`, `home_layout_move`, `home_layout_toggle`, `home_layout_reset`
  return `HomeLayoutPayload` (`rows` with `visible` and `over_limit`,
  `continue_visible`, `continue_index`, `all_hidden`) and save through
  `save_settings`; Home fetches at most `HOME_CATALOG_LIMIT = 18` catalog
  sections (`start_home_catalogs` hides/sorts catalogs from the same fields;
  Fortsæt is kept out of its cache signature, so moving or hiding only Fortsæt
  keeps the cached rows). `HomeView` renders Fortsæt at `home-continue-index`
  (`home-continue-visible` hides it) straight from the payload; when every row
  is off, the empty state says Home is hidden by choice. Playback started
  from the Continue page returns to it when the player closes
  (`streams_from_page`). `start_continue_watching` also merges the official
  Nuvio desktop app's local data on the same PC
  (`%APPDATA%\Nuvio\nuvio_watch_progress.properties` key
  `watch_progress_<profile_index>` and `nuvio_watched.properties` key
  `watched_<profile_index>`) with a small Java-properties parser
  (`parse_java_properties`, cached by file path, mtime and size). It is used
  only when a signed-in session's user id matches the official
  `nuvio_profiles.properties` userId and the backend URL matches
  `server_configuration.properties` (guests and signed-out accounts never
  read it). Progress is merged by progress key (newest `last_watched` wins)
  and watched keys/times are added to the seed lookup in memory. Items the
  user removes in Nuvio-rust are remembered in
  `sync_state/official_ignored_json` so older official local copies do not
  bring them back; official activity newer than the removal still wins.
  Official `isCompleted` entries without a duration count as finished.
  Cards for the same title saved under different content ids (for example a
  `tmdb:` entry from sync and an IMDb `tt` entry from the library/catalog)
  collapse into one card: `apply_cw_meta_fields` stores the meta `id` in
  `detail_id`, `cached_tmdb_imdb` fills it from the cached `tmdb_imdb_v2`
  mapping when `/meta` is not cached yet, and `build_continue_slots` keeps the
  newest in-progress card per `detail_id` and lets only a newer finished seed
  replace it. The backend and `ui_native.rs` share `continue_key` for the
  `cw|…` key. A background progress metadata update that changes the card list
  emits `home:continue-watching-plan` with `seeds_pending`, and `CwPlanDto`
  applies both fields so the duplicate card is removed without a manual
  refresh.
- `start_continue_watching` in `lib.rs` resolves card meta by id. For a
  `tmdb:<id>` content id (synced from other devices) no addon cache matches,
  so `resolve_tmdb_imdb` maps it to an IMDb id: TMDB API with
  `tmdb_api_key`, else Wikidata P4983/P4947 → P345 via WDQS, with the QLever
  mirror as fallback when WDQS fails or returns 429 (the `WIKI_UA` constant
  needs the project URL; Wikimedia throttles UAs without contact info).
  Lookups are serialized (`tmdb_lookup_gate`), hits cached for 7 days in
  `CacheStore` (`tmdb_imdb_v2:…`), misses for 15 minutes. The addon `/meta`
  lookup is retried with `tt…`. Keep the card's `content_id` unchanged;
  click still plays through the stream addon with `tmdb_id`. For cards that
  came from this tmdb fallback, `apply_cw_meta` also drops an episode still
  that does not load (`image_url_ok`; metahub stills for some series 404)
  and falls back to `background` → `poster`.
- Live TV page: sidebar item "Live TV" (`L.nav-live`, `Ico.live-tv`) opens
  `PAGE_LIVE = 10` (`LiveView`). Sources: M3U URL, a local M3U file chosen
  with `win::pick_playlist_file` (`LiveSourceRequest::M3uLocal`), Xtream Codes
  (`player_api.php`) or a Stalker/MAG portal (handshake, profile, channel
  list). Parsers and clients live in `crates/nuvio-integrations/src/live_tv.rs`
  (`parse_playlist`, `parse_xmltv`, `load_xtream`, `load_stalker`,
  `stalker_create_link`, `fetch_live_document` with 30 s timeout and the final
  URL as base for relative playlist URLs; `channel_id(url)` gives stable ids).
  `load_xtream` turns an HTTP 401/403 from `player_api.php` into "The server
  refused the login. Check the username and password." (`xtream_login_error`;
  Danish "Serveren afviste login. Tjek brugernavn og adgangskode."); other
  statuses keep "The server returned HTTP ….".
  `lib.rs` wraps them in `load_live_source`, `refresh_live_source`,
  `load_live_guide` and `live_play_link`, run off the UI thread via
  `Msg::LiveLoaded`, `Msg::LiveGuide` and `Msg::LiveLink`. The catalog is
  saved only when the source yields channels; a failed guide fetch keeps the
  channel list (`LiveLoadResult.guide_error`) and reuses an existing guide
  for the same `guide_url`. Favorites and recents survive a refresh when the
  channel still exists. `Ctl` fields: `live_catalog`, `live_loading`,
  `live_guide_loading`, `live_show_guide`, `live_editing`, `live_filter`
  (`""`, `fav:`, `rec:`, `grp:<group>`), `live_query`, `live_visible_ids` and
  the models `live_model` (`LiveChannelItem`), `live_filters_model`
  (`LiveFilterItem`), `live_guide_model` (`LiveGuideRow`). The channel list is
  a `ListView` (virtualized: playlists can hold thousands of channels).
  `rebuild_live_channels` builds the group sidebar rows (All, Favorites,
  Recent, groups), filters by name/group (`live_visible_channels`, shared
  with the guide), puts the 1-based channel number, the programme on now
  with time range and progress bar (`live_progress`), the next programme
  (`live_now_next`) and "no programme information" in the TiviMate-style
  channel row, marks the playing channel and requests 96 px logos only for
  the first `LIVE_LOGO_LIMIT = 250` rows and favorites; `on_image` patches
  ready channel logos in place with `set_row_data` in both models. Recents
  keep the newest 100 ids. The guide toggle shows a TiviMate-style TV guide
  grid for the channels in the active filter/search (not only favorites):
  the time axis runs from the local midnight of the current day
  (`live_local_midnight`) to the end of the guide data, at least 24 hours
  ahead, at `GUIDE_PX_PER_MIN = 3.0` px per minute (30 min = 90 px), with
  half-hour ticks on `live_ruler_model` (`LiveRulerTick`); one row per
  channel with a pinned channel cell (number, logo, name) and programme
  blocks (`LiveGuideBlock`) at their pixel offset (`live_guide_block_span`,
  clipped to the span, at least 4 px; subtitle or description shown when
  wider than 150 px; live blocks have an accent outline and progress bar,
  past blocks are dimmed). `rebuild_live_guide(reset)` fills
  `live-guide-total-w/now-x/now-label/jump/shift` and bumps `live-guide-rev`;
  the Slint side keeps `guide-scroll-x`, jumps so "now" sits 60 px from the
  left edge on reset, shifts by the origin delta when the day rolls over,
  and pans by dragging the ruler (`TouchArea.pointer-event` + `mouse-x`),
  the wheel over the ruler, the horizontal wheel over the rows, or the
  toolbar arrows and "Nu" (`L.live-now`). Guide entries match by tvg-id/EPG
  id first, then by channel name alias; rows without EPG show
  `L.live-no-info` and a guide without data shows `live-guide-empty`.
  `tick()` rebuilds the visible live view when the minute changes (progress
  bars, now pill and line). All text is in `L` (`live-*` labels, Danish and
  English).
  Live playback (`begin_live_play`, `play_live_channel`, `zap_live_channel`):
  channels start in the embedded player through `player_play_native(url,
  headers, None, ..., live=true, ...)`; `Ctl::live_play: Option<LivePlayInfo>` marks live mode
  while `Ctl::play` stays `None`. Stalker channels fetch a fresh link first
  (`live_play_link` -> `stalker_create_link`, renewed token saved). Starting a
  movie or series clears `live_play` (`start_play_at`); switching live
  channels keeps the player bar open and clears episode state. Live mode
  never saves progress, never loads subtitles, IntroDB/skip segments or next
  episode, and keeps hold-to-speed off (`win::set_hold_to_speed(false)`;
  `sync_playback_prefs` and `toggle_hold_to_speed` respect live mode).
  `PlayerBar.live` hides the seek bar (shows a LIVE badge), the ±10 s buttons
  (replaced by previous/next channel: `BarAct::PrevChannel`/`NextChannel` ->
  `zap_live_channel`, wrapping in `live_visible_ids`; keyboard Page Up/Page
  Down map to `VideoAction::PrevChannel`/`NextChannel` in
  `ui_native_win.rs::player_key_action`) and the speed and Sources pills;
  `on_bar` ignores seek/chapter/skip/next actions and `on_video_action` ignores
  `SeekRelative`, `NextEpisode` and `HoldSpeedStart` while `live_play` is set.
  Every `play_live_channel` and `start_play_at` bumps `live_link_gen`, so a
  slow Stalker link reply never hijacks a newer channel or a VOD playback.
  Guide fetches and Stalker token renewals reload the saved catalog after the
  network wait before saving (they never write back a stale snapshot), and
  `on_live_loaded` merges favorites/recents toggled while a load ran;
  `on_live_guide` replaces only the guide. Closing the player returns to `PAGE_LIVE`
  (`streams_from_page == PAGE_LIVE`). With the external player enabled the
  channel opens there and `live_status` reports it. Esc cancels source
  editing, then closes the guide, then goes back. Tests: `live_tv_tests` in
  `lib.rs` and `live_tv::tests` in `crates/nuvio-integrations/src/live_tv.rs`.
- Kalender page: sidebar item "Kalender" (`L.nav-calendar`, `Ico.calendar`)
  opens `PAGE_CALENDAR = 9` (`CalendarView`). Two saved settings in
  `DesktopSettings` pick the sources: `calendar_include_watching` (default
  true: `Ctl.cw_cards` series cards plus `Ctl.progress` entries with
  position > 0) and `calendar_include_library` (default false: series from
  `library/items_json`, read through `load_local_library_inner`). Settings →
  Kalender toggles both (`L.settings-calendar`, `L.calendar-include-*-label`;
  callbacks `toggle_calendar_include_watching` /
  `toggle_calendar_include_library`, mirrored into `Ctl` fields).
  `calendar_targets` passes both sources to the pure
  `build_calendar_targets` (`calendar_library_series` skips movies and uses
  `added_at`; entries with the same content id merge once), newest first,
  capped at `CALENDAR_MAX_SERIES = 60`. `apply_calendar_settings` mirrors
  the active profile's switches into `Ctl`/Slint and runs from
  `fill_settings`, `on_auth` and `reset_session_data`;
  `on_library_pulled` refreshes the calendar (or clears `calendar_sig`) when
  Library is enabled. `start_calendar` in
  `lib.rs` fetches each series `/meta` via `fetch_continue_meta`
  (concurrency 4, JoinSet), keeps episodes from 9 days back to 130 days
  ahead (`CALENDAR_FETCH_PAST_DAYS`, `CALENDAR_FETCH_FUTURE_DAYS`), season
  > 0, deduped by season/episode, then `merge_calendar_schedules` merges
  schedules that resolved to the same `detail_id` (e.g. `tmdb:<id>` in
  Continue and `tt…` in Library). Dates are converted to local days with
  `win::local_date_at` (`SystemTimeToTzSpecificLocalTime`; UTC fallback on
  other platforms). The UI shows a 42-cell month grid starting Monday
  (`CalendarMonthPanel`) and the selected day's episodes
  (`CalendarDayPanel`), with month arrows, "I dag", "Opdater" and a "Næste
  afsnit" jump when the day is empty; below 860 px the day panel stacks
  under the grid in a `ScrollView`. Clicking an episode calls
  `open_detail("series", id)`; `detail_return_page` and `on_escape` return
  to the calendar. Refreshes happen on page entry when the target signature
  changed, when data is older than `CALENDAR_REFRESH_TTL` (5 min), or on
  "Opdater" (force, which also skips the 6-hour `/meta` cache); old entries
  stay visible while loading and stale replies are dropped by
  `calendar_gen`. `start_calendar(state, targets, fresh)` returns
  `CalendarPayload` (`series` plus `unresolved`), so the page tells "no
  series yet", "could not load" and "no upcoming episodes" apart and lists
  unresolved series in the summary. Date helpers
  (`civil_from_days`/`days_from_civil`, `build_calendar_cells`,
  `build_calendar_entries`) and `calendar_tests` live in `ui_native.rs` and
  `lib.rs`.
- Detail page enrichment (`DetailView`): `apply_detail_extras` in
  `ui_native.rs` reads the metadata that `fetch_meta_details` already
  enriches through `services.enrich` (TMDB/MDBList) and fills the extra
  properties: facts line (country, age rating, localized status, up to two
  networks/studios), crew line, rating pills (`externalRatings` through
  `detail_rating_pill`, plus a TMDB pill from `tmdbRating`/`vote_average`
  when MDBList has no TMDB row), cast tiles (`castMembers`, photos loaded through
  `image_for` and patched in `on_image`), trailer buttons (`trailers`;
  YouTube keys validated and opened in the default browser through
  `on_detail_trailer`) and poster grids "Mere som dette"/"Samling"
  (`tmdbSimilar`/`tmdbCollection` rendered through a `CardGrid` stored in
  `Ctl.detail_grid`; cards use `m|<type>|<id>` keys and open the detail page
  through `on_card_picked`). The grids are not part of the details flow:
  `DetailView` shows fixed tabs under the hero whenever `extra-sections` is
  non-empty — a `ChoiceChip` "Overblik"/"Overview" (`L.detail-tab-overview`)
  plus one chip per `extra-sections` title ("Mere som dette", collection
  name). `tab-index` comes from `AppWindow.detail-tab` (`Ctl.detail_tab`);
  `tab-picked(index)` -> `AppWindow.detail-tab-picked` ->
  `Ctl::pick_detail_tab`, which clamps with `detail_tab_for(index, sections)`
  (0 = details, 1.. = section index + 1). Tab 0 shows the details blocks;
  for series the episode list follows right after the rating pills, before
  trailers and cast, so the next episode is near the top; another tab
  shows only that `SectionView` with
  `show-header: false` (the tab chip names it), so the poster grids appear
  only when the user picks them. The tab row stays fixed above the ScrollView
  and `changed tab-index` sets `detail-scroll.content-y = 0px`, so a tab pick
  starts at the top of the new content. `clear_detail_extras` resets the tab
  to 0 and `apply_detail_extras` re-clamps it after rebuilding the sections.
  Without TMDB the page falls back to the fields Cinemeta already returns:
  `country`, `director`, `writer` (string or array), `cast` (plain names
  shown as initial tiles without a role) and `trailers` without names
  (numbered "Trailer 2", "Trailer 3").
  `open_detail` clears the extras with `clear_detail_extras`.
  `apply_detail` passes the parsed seasons through `detail_visible_seasons`:
  season 0 ("Ekstra"/"Specials") is shown only when `DesktopSettings.show_specials`
  is on (default off). The switch "Vis »Ekstra«-sæson"/"Show the “Specials”
  season" sits in Settings → Afsnit og spring (card "Afsnit på detaljesiden"/
  "Episodes on the detail page"): `SettingsView.show-specials-toggle` ->
  `AppWindow.show-specials-toggle` -> `toggle_show_specials`, which saves the
  setting and calls `rebuild_detail_seasons` (re-parses `detail_meta.videos`,
  keeps the selected season by number via `detail_season_index`, then
  `show_detail_seasons` refreshes chips, episode list and the play/resume
  line; `apply_detail` and `pick_lang` use the same helper).
  `DetailData.seasons` holds only the visible seasons, so `detail_play`,
  `detail_resume_target`/`series_resume`, `init_next_episode` and
  `on_next_ep_meta` skip specials while the switch is off. Tests:
  `detail_seasons_tests` (ui_native.rs) and `specials_settings_tests` (lib.rs).
  `refresh_detail_flags` also sets `detail-progress-text` from
  `detail_resume_target` ("Fortsæt S1E4 · 12 min tilbage" using
  `cw_time_left_label`). `series_resume`/`detail_resume_target` skip
  episodes in `watched`, and `detail_play` resumes the `detail_resume_target`
  episode first so the Fortsæt button and the line agree. Each episode row
  has a watched check button:
  `EpisodesList`/`DetailView` callback `episode-watched(key)` ->
  `AppWindow.detail-episode-watched` -> `toggle_detail_episode_watched`,
  which calls `toggle_watched_item` with the episode's season/episode;
  `Msg::WatchedToggled` reloads watched keys and `on_watched_keys` updates
  the changed row in place via `refresh_detail_episode_watched` (the episode
  list keeps its scroll position).
  Settings → Tjenester (TMDB/MDBList API keys) saves
  through `save_services`, enables `services.tmdb_enabled` /
  `services.mdblist_enabled` when a key is entered, requests TMDB metadata in
  English (`en-US`), and reloads an open detail page. Tests for the pure
  helpers live in `detail_extras_tests`.
- Settings → Afspilning writes the existing playback preference fields in
  `DesktopSettings` through `save_playback_pref_edit` (the older
  `save_playback_edit` only edits the `playback` block):
  `preferred_audio_lang` / `preferred_sub_lang` and
  `secondary_preferred_audio_lang` / `secondary_preferred_sub_lang` (trimmed,
  lowercased; the secondary values are joined by `join_lang_prefs` into
  `alang`/`slang`), `auto_subtitle_select`, `subtitle_strip_sdh`, `night_mode`
  (`""`/`low`/`medium`/`high`), `next_episode_enabled`,
  `external_player_enabled` and `mpv_path`. `video_options_for` in `lib.rs`
  already maps these to mpv options (`alang`/`slang`, `sub-auto=no`,
  `sub-filter-sdh`, `af=dynaudnorm=…`); changes apply to the next playback.
  The four language fields are `LangPicker`s in Slint instead of text fields:
  they show human names (`playback_lang_display`) and open a panel with the
  Automatisk/Ingen chip, a search field and a wrapped chip cloud (no nested
  scroll view: the wheel always scrolls the settings page). Rust owns the
  choices in `PLAYBACK_LANGUAGES` (every language `subtitle_language_label`
  knows, as `(code, English name, Danish name)`); `playback_lang_options`
  returns all of them sorted by the shown name (`lang-options` prop).
  `filter_playback_lang_options` keeps the open panel short: an empty query
  shows the common languages (`PLAYBACK_COMMON_CODES`) plus the currently
  selected one, a non-empty query lists every match, and the "Vis alle
  sprog"/"Show all languages" chip (`all = true`) lists all of them via
  `playback_lang_options`. Each search word must match the code, the English
  name, the Danish name (`lang_search_fold` spells out æ/ø/å) or an alias
  via `playback_lang_selected`, so "tysk", "german", "hr" and "iw" all
  work. `LangPicker` keeps its own `query` text and a `show-all` flag, and
  calls `query-changed(query, selected, all)` on open and on edits ->
  `SettingsView.lang-search` -> `AppWindow.settings-pref-search` ->
  `search_pref_langs`, which sets the filtered `lang-options`; opening a
  picker clears the query and the show-all flag. The chip cloud is a
  `FlexboxLayout` with `min-width: 0px; preferred-width: 0px;
  horizontal-stretch: 1` so it wraps inside its column and never widens it.
  `fill_settings` does not set `lang-options` (only an open picker shows
  options, and opening it requests the list), and picking the UI language
  closes any open picker (`open-pref = ""`) so the next open refills it in
  the new language. `playback_lang_selected` maps stored values and
  older aliases (`en`, `hr`, `zh-hant`, ...) to the
  picker code through `subtitle_language_label`, and marks the active chip.
  Picking a chip calls `pick_pref_lang` through `settings-pref-picked(kind,
  code)` (kind `audio`, `sub`, `audio2` or `sub2`) and saves at once; an empty
  code means Automatisk/Ingen. `video_options::expand_single_lang_token` adds
  mpv fallbacks for `zhc`/`yue` and `azb`. The mpv path field is shown only while
  `external-player-enabled` is on and saves through
  `settings-save-playback(path)` -> `save_mpv_path` (Gem button). The Gem
  path no longer writes any language fields.
  The Undertekststil card on the Undertekster sub-page edits
  `subtitle_style` (preset `font_size_sp`
  16/20/24/28 via `pick_subtitle_size`/`normalize_subtitle_size`, `bold`,
  `outline_enabled`, `shadow_enabled`); those handlers also push the style to
  the running player with `state.player.apply_subtitle_style`. Save feedback
  and errors from every settings card are shown in `settings-status`
  (`SettingsView.status-text`), which sits next to the "Indstillinger" heading
  on every sub-page.
- Settings sub-pages (`SettingsView` in `app.slint`): the page is split into
  seven sub-pages picked from a 190 px rail on the left (`SettingsNavRow`,
  40 px rows; the active one is filled with `Theme.accent` with dark bold
  text, hover uses `Theme.surface-alt`): Udseende og sprog (theme, UI language,
  description language), Afspilning (Sprog og spor, Afspiller, Video, GPU,
  Buffer), Undertekster (Undertekstvalg, Undertekststil), Afsnit og spring
  (Afsnit på detaljesiden, Næste afsnit, Spring over), Hjem og kalender, Tjenester (TMDB og MDBList,
  Floppy, Trakt, Simkl, Addons) and System (Systembakke, Server, Konto, Om). The picked key
  (`look`, `playback`, `subtitles`, `episodes`, `home`, `services`, `system`)
  is `SettingsView.section`, bound two-way to `AppWindow.settings-section`
  (default `"look"`) so it survives leaving the page; `changed section`
  closes an open language picker (`open-pref = ""`), clears `status-text`
  (bound two-way to `AppWindow.settings-status`, so a status from the old
  sub-page does not show on the new one) and scrolls the content back to the
  top (`settings_scroll.content-y = 0px`). Only the active
  sub-page's cards are instantiated (`if (root.section == "...") :
  VerticalLayout`); `root.status-text` sits next to the heading so it stays
  visible on every sub-page. Card titles and rail labels come from `L.*` labels set in
  `apply_labels`: `settings-theme-title`, `settings-lang-tracks`,
  `settings-player`, `settings-sub-options`, `settings-next-card`,
  `settings-skip-card`, `settings-api-keys` and the rail labels
  `settings-appearance`, `settings-playback`, `settings-sec-subtitles`,
  `settings-sec-episodes`, `settings-sec-home`, `settings-services`,
  `settings-sec-system`. Every sub-page starts with a short comment in the
  `app.slint` source (Danish/English name and what it holds). The next-episode
  switch is `L.next-episode-label` ("Foreslå næste afsnit"/"Suggest next
  episode") inside the "Næste afsnit" card. The Video card's hardware
  decoding and video output chip groups each have a muted explanation note
  (`L.video-hwdec-note`, `L.video-output-note`) that says what Automatisk,
  Sikker, Fra, gpu-next and gpu do.
- Sidebar (`AppSidebar` in `app.slint`): always the 68 px icon rail
  (`Theme.sidebar-rail`), like the official Nuvio desktop sidebar
  (`refs/nuvio-desktop-ref` `DesktopHoverSidebar`: the content always starts
  after the collapsed width and hover opens the sidebar over the page).
  `AppSidebar.open` is `ta.has-hover || nav-*.hovered || account-ta.has-hover`:
  Slint reports `has-hover` only on the topmost `TouchArea`, so every
  `NavButton` exposes `out property <bool> hovered` (its own `TouchArea`) and
  `ta` covers the rest of the rail (logo, spacer, gaps). While open the hover
  area is the expanded sidebar (0..192 px), so it stays open until the pointer
  leaves it. The width animates 180 ms between `Theme.sidebar-rail` (68 px)
  and `Theme.sidebar-expanded` (192 px) with `clip: true`. `NavButton` has one
  layout for both states: a fixed 28 px icon slot at the same x (icon centre
  34 px from the edge, `active` accent bar kept) and a label shown with
  `show-label: root.open`, so the click and hover targets never move while the
  sidebar animates (the earlier compact/expanded layouts moved the rows and
  made the hover flicker). The logo row has a fixed 40 px height, shows only
  the logo when collapsed and reveals the 22 px wordmark with `overflow:
  clip` (no elide) as the sidebar opens; the account card keeps the logo
  circle in place and shows the label and the chevron icon when open
  (clicking it opens Settings → System, see Account actions above). In
  `AppWindow` the page content is drawn first (`x: Theme.sidebar-rail`, width
  `parent.width - self.x`) and `AppSidebar` on top, so the hover expansion
  overlays the page instead of moving it. `home_cols_for_window` uses the
  68 px rail.
- Library: `LibraryView` has a search field (`library-query`), a count line
  (`library-summary`: "24 titler" / "Viser 3 af 24") and sort chips
  (`library-sort`: `added` default order, `title` A-Å/A-Z, `year` newest
  first, `rating` highest first). `on_library_query_changed` /
  `pick_library_sort` in `ui_native.rs` rebuild the grid through
  `rebuild_library`, which lowercases the query once, filters with
  `library_matches_query` (case-insensitive title match) and sorts each
  group (`danish_sort_key`, Æ/Ø/Å after Z, for `title`; `parse_year` on
  `release_info` and `parse_rating` on `imdb_rating`/`rating`; missing values
  last and title as tie-breaker). `rebuild_library` sets the
  `library-searching` prop from `!query.trim().is_empty()`, and the empty
  state shows `L.library-no-results` only while that prop is true.
  `on_library_query_changed` also clears a stale `library-status` error.
  `reset_session_data` clears the query, the summary, the searching flag and
  the sort. Search history cards have a × button (`history-removed` ->
  `on_search_history_removed`). Tests live in `playback_library_tests`; the
  mpv mapping helpers are tested in `playback_language_tests` in `lib.rs`.
  Other unit-test modules: in `ui_native.rs` `calendar_tests`,
  `cw_badge_tests`, `home_grid_tests`, `account_tests`, `floppy_status_tests`,
  `subtitle_label_tests`, `stream_display_tests`, `progress_tests`,
  `player_sources_tests`,
  `player_bar_tests`, `auto_sync_tests`, `context_menu_tests`,
  `detail_extras_tests`, `playback_library_tests`, `playback_lang_tests`; in
  `lib.rs`
  `insights_tests`, `tray_settings_tests`, `descriptions_tests`, `sync_tests`,
  `continue_tests`, `home_layout_tests`, `calendar_tests`, `live_tv_tests`,
  `subtitle_source_tests`, `playback_language_tests`; plus `mod tests` in
  `player_assets.rs`, `services.rs`, `floppy.rs`, `tracking.rs`,
  `video_options.rs`, `updater.rs`, `tv.rs` (plakatrevision og
  dekodingsbredde), `crates/nuvio-integrations/src/addons.rs`,
  `crates/nuvio-integrations/src/trakt.rs`,
  `crates/nuvio-integrations/src/simkl.rs` and
  `crates/nuvio-integrations/src/live_tv.rs`.
- Context menus: `PosterCard`, `EpisodesList` rows and `ContinueCard` wrap
  their content in Slint's `ContextMenuArea { Menu { MenuItem/MenuSeparator } }`
  (native Windows popup through `muda`, shown synchronously on the Slint
  thread). Popup menus use the dark theme: `win::enable_dark_menus()`
  (`ui_native_win.rs`, called at the start of `run()`; no-op stub on other
  platforms) sets uxtheme's preferred app mode to ForceDark (undocumented
  ordinals 135/136) and `apply_dark_window` (from `install_shell_hook`)
  calls AllowDarkModeForWindow (ordinal 133) plus
  `SetWindowTheme(hwnd, "DarkMode_Explorer", null)`, so the context menus
  draw dark like the rest of the app. Menu titles are `L.ctx-*` labels set
  in both languages in
  `apply_labels`: `ctx-add-library` / `ctx-remove-library`,
  `ctx-mark-watched` / `ctx-mark-unwatched` and `ctx-cw-remove`.
  `PosterCard` emits `context-action(action)` and sends `m|<type>|<id>` keys
  up through `SectionView`, `HomeView`, `SearchView`, `LibraryView`,
  `DetailView` (TMDB "Mere som dette"/"Samling") and `HomeContinueSection`
  to `AppWindow.card-context-action(key, action)` -> `Ctl::card_context_action`.
  Poster cards show "Tilføj/Fjern fra bibliotek", a separator and
  "Markér som set/uset". The action is an explicit goal: `card_context_goal`
  maps `watch`/`unwatch`/`library`/`unlibrary` to `CardContextGoal` and the
  handler compares it with `self.card_watched(id)` or `self.library_ids` and
  skips unchanged actions, so a stale menu never toggles the wrong way.
  Library changes reuse `library_payload_for` and `Msg::LibraryToggled(id,
  res)` -> `on_library_toggled` (add/remove, library push, refresh). Cards
  carry `CardItem.in-library` (set in `rebuild_home`, `push_search_section`,
  `rebuild_library` and `detail_meta_cards`; updated in place by
  `refresh_library_cards` / `CardGrid::set_in_library` from
  `load_library_local` and `on_library_pulled`) so the label flips between
  `ctx-add-library` and `ctx-remove-library`.
  `EpisodesList` rows emit `episode-context-action(key, action)` ->
  `AppWindow.episode-context-action` -> `Ctl::episode_context_action` with
  `watched_goal` and `toggle_watched_item(manual = true)`; rows already in
  `self.watched` with the wanted state are skipped and `Msg::WatchedToggled`
  updates the row in place (scroll kept).
  Continue cards carry `ContinueItem.kind` (`progress` / `next` / `done`,
  set in `cw_row`). `kind != "done"` has a menu: `progress` shows "Markér
  som set" and "Fjern fra Fortsæt", `next` only "Markér som set". The
  card key starts with `cw|` and `card_context_action` forwards it to
  `continue_context_action`: `watch` marks the movie/episode watched (when
  not already) and clears the title's progress, `remove` only clears
  progress; both run `Msg::ContinueAction` -> `on_continue_action`, which
  reloads progress and watched keys and calls `refresh_cw`.
  `clear_watch_progress_for_content` in `lib.rs` removes the local entries
  of a title, adds `p:<progress_key>` to `official_ignored_json`, records a
  pending delete and calls `delete_watch_progress` (6 s timeout); pending
  deletes stay queued when the call fails. Floppy progress inbound
  (`apply_progress_snapshot` / `apply_progress_feed` in `floppy.rs`) skips
  rows whose `watched_at` is not newer than the `p:<progress_key>` entry in
  `official_ignored_json` (`progress_row_suppressed`), so a full Floppy
  snapshot does not bring a removed Continue card back; newer Floppy
  activity from another device still wins. Tests: `context_menu_tests` in
  `ui_native.rs`,
  `sync_tests::clear_progress_for_content_removes_only_that_title` in
  `lib.rs`, and
  `floppy::tests::removed_progress_stays_removed_until_floppy_sees_newer_activity`.
- Errors shown to the user go through `Ctl::err()` and `translate_error_da`
  / `translate_network_da` in `ui_native.rs` so they follow the selected
  language. Add new English backend error strings to the translation table
  there.
- Cinemeta ships English catalog names and English descriptions only (it has
  no language option). In the Danish UI `localized_catalog_name` in `lib.rs`
  translates its catalog names by id (`top` → "Populært", `year` → "Nyt",
  `imdbRating` → "Udvalgte", `last-videos` → "Seneste videoer",
  `calendar-videos` → "Kalendervideoer"); other addons keep their manifest
  names. Home headings add the type ("Populært · Film"; `home_section_title`),
  Settings → Home & calendar rows use the base name (`apply_home_layout`), and search
  sections use "Name - Film/Serier" (`push_search_section`). Raw titles stay
  in the cache and are localized at display time, so a UI language switch
  updates them without refetching. Descriptions (`fetch_meta_details`, cache
  `meta_details_v2`): when `effective_description_lang` is `da`,
  `localize_description` first tries Danish Wikipedia via IMDb id
  (`wiki_desc_da_v1:{tt}`); if no article exists (or the lookup fails), it
  machine-translates the English text to Danish through
  `translate.googleapis.com/translate_a/single` (`translate_to_danish`, one
  request at a time via `translate_gate`, results cached 30 days under
  `desc_da_tr_v1:<fnv(content id)>:<fnv(source)>`; `parse_translation_response`
  reads the nested segments). If translation fails too, the English text is
  kept and the meta cache retries after 120 s. Episode descriptions are
  translated on demand for the shown season by `translate_episode_overviews`
  (cache id `<content id>|ep|<season>|<episode>` under the same
  `desc_da_tr_v1` prefix; `spawn_season_overview_translations` in
  `ui_native.rs` runs it from `apply_detail_season`, and
  `on_episode_overviews` updates the rows in place when descriptions are
  Danish). Changing the Descriptions setting reloads the open detail page
  through `reload_detail_meta`. Home headings build their type label with
  `Ctl::t`.

## Crash safety

- The app installs a global panic hook (`crash_log::install()`) that writes
  every panic with backtrace to `%LOCALAPPDATA%\NuvioRust\crash.log`.
- Slint callbacks and the `tick()` timer run inside `guard(...)`
  (`catch_unwind`), so one bad event does not close the app.
- Do not use `.unwrap()` / `.expect()` on runtime data in UI or event code.
  For mutex guards use `.lock().unwrap_or_else(|e| e.into_inner())` so a
  poisoned lock cannot crash the next caller. `expect` is fine only for
  startup invariants (window creation, event loop).
- Clean up `RefCell` borrows before calling back into UI code.
- `crash_log::note()` is the place for important player lifecycle events
  (mpv ready, rejected options); keep messages short and free of secrets
  (stream URLs with tokens, passwords, auth headers).

## Working on the user's machine (Windows)

- Never stop the official `Nuvio.exe`. Only the dev build `nuvio-rust.exe`
  (formerly `nuvio-desktop.exe`) may be closed or restarted. The official app
  may be playing on another monitor; leave its processes, files and windows
  alone.
- Shell: Git Bash. Backslashes are escapes in bash, so write paths with
  forward slashes. Native tools that take `/switch` arguments need
  `MSYS2_ARG_CONV_EXCL='*'` (for example
  `MSYS2_ARG_CONV_EXCL='*' taskkill.exe /F /PID <pid>`). Write longer
  PowerShell as a `.ps1` file and run it with
  `powershell.exe -NoProfile -ExecutionPolicy Bypass -File script.ps1`.
- Stopping the dev app: `WM_CLOSE`/`taskkill` without `/F` does not always
  end it; verify with `Get-Process nuvio-rust` and use `taskkill /F` on that
  PID only. Never kill by image name patterns that could match `Nuvio.exe`.
- The app database lives in `%APPDATA%\NuvioRust\nuvio.sqlite3` (SQLite, WAL).
  Back it up with the SQLite backup API (or copy it with the app closed)
  before any live test that changes data (login/logout, library, addons,
  progress, settings) and restore it afterwards. After restoring, delete
  `nuvio.sqlite3-wal` and `nuvio.sqlite3-shm` if present, then verify the
  contents (for example the `desktop_settings` row and the installed addons).
- Live UI tests: prefer background clicks/typing where they work; Slint text
  fields usually need `delivery_mode: "foreground"` typing. Do not steal focus
  from the user more than necessary. State in your report what you actually
  viewed and what you did not.
- GPU measurements: compare apps only when both run on the same adapter.
  Process GPU engine counters (`\GPU Engine(*)\Utilization Percentage`,
  `\GPU Process Memory(*)\...`) include the adapter LUID in the instance name.
  In our 1080p test the discrete AMD Radeon RX 9070 XT gave far lower CPU and
  3D-engine load than the integrated Intel UHD 770 for the same playback.
- Put temporary files (logs, backups, screenshots not meant for the repo) in
  `%TEMP%`, not in the project, and remove them when done.
- Do not run `git push`, reset, or deploy unless the user asks.

## Code style

- Rust 2024 edition. `gen` is a reserved keyword; use `run_id` or string keys
  like `"gen"`.
- Follow the surrounding code style; keep functions focused. Comments and log
  messages are a mix of Danish and English like the existing code; match the
  file you edit. User-facing strings still go through `L` in both languages.
- No new crates unless the workspace already uses them. Win32 calls are
  hand-written FFI in `ui_native_win.rs` / `player.rs`; do not add the
  `windows` crate for a small call.
- Keep changes focused; do not refactor unrelated code. Rustfmt-style
  formatting, 4-space indent, trailing commas in multi-line lists.
- Update `CHANGELOG.md` for user-visible changes (under the current version
  section, in Danish, Keep a Changelog headings: Tilføjet / Ændret / Rettet).
- Update `README.md` when behavior, commands, file locations or features that
  it documents change. `README.md` and `.github/workflows/release.yml` use
  CRLF line endings; preserve them when editing.

## CI, release and versioning

- Version numbers follow the release date like the Sharkord client and Home
  Assistant: `YYYY.M.PATCH` in `[workspace.package]` in the root `Cargo.toml`.
  The first release in a month ends in `.0` (`2026.12.0`), and each later
  release in the same month bumps the last number (`2026.12.1`, ...). Tags
  are `v<version>` (`v2026.12.0`); the app version text, asset names and
  release tag all come from the same workspace version.
- `.github/workflows/ci.yml`: on pushes to `main`/`master`, on pull requests
  and on manual dispatch, downloads `mpv-dev-x86_64-*.7z` from
  `shinchiro/mpv-winbuild-cmake`, extracts `libmpv-2.dll` to `dist-win/`,
  builds with `NUVIO_EMBED_LIBMPV_PATH` on `windows-latest` so the artifact
  has the embedded player, and uploads `target/release/nuvio-rust.exe` as
  artifact `nuvio-rust-windows-x64`.
- `.github/workflows/release.yml`: on tag `v*` (or manual dispatch) it
  downloads `mpv-dev-x86_64-*.7z` from `shinchiro/mpv-winbuild-cmake`, extracts
  `libmpv-2.dll`, builds with `NUVIO_EMBED_LIBMPV_PATH`, creates
  `dist/Nuvio-rust-<ver>-windows-x64.zip` (contains `nuvio-rust.exe`,
  `README.md`, `LICENSE`), copies the exe to
  `dist/Nuvio-rust-<ver>-windows-x64.exe`, builds the installer
  `dist/Nuvio-rust-<ver>-windows-x64-setup.exe` from `installer/nuvio-rust.iss`
  with `/DMyAppVersion=<ver>` (Inno Setup 6 is preinstalled on the GitHub
  `windows-latest` runner; the step falls back to `choco install innosetup`),
  and on a tag creates the GitHub Release with all three files. On tags it
  first checks that the `Cargo.toml`
  version is `YYYY.M.PATCH` and that `v<tag>` matches `[workspace.package]
  version` (a mismatch would make the updater offer the same version again),
  and it builds the release body from the matching `## [<version>]` section
  in `CHANGELOG.md` (the section is required).
- Manual release checklist:
  1. Bump the version in the root `Cargo.toml` under `[workspace.package]`
     following `YYYY.M.PATCH` (all crates inherit `version.workspace = true`).
  2. Update `CHANGELOG.md`.
  3. `cargo build --release -p nuvio-desktop` must pass without new warnings.
  4. Run the unit tests that cover the change.
  5. Check the screens affected by the change in the running app.
  6. Commit, tag `v<version>` and push.
- Automatic updates come from this project's own GitHub repository
  `cronner/nuvio-rust` (`GITHUB_LATEST_RELEASE_URL` in `updater.rs`). At
  startup `ui_native::run()` calls `spawn_update_check`. A newer release shows
  `UpdateBar` above every page, also the login page (`update-banner-visible`,
  `update-title-text`, `update-banner-status`, `update-progress`) and the
  status plus buttons in Settings → About (`update-status`,
  `update-can-install`). `Opdater` calls `install_app_update`, which downloads
  the release `.exe`, starts the cmd script that waits for this process,
  replaces the exe and restarts it, and quits the app. `Senere` hides the bar
  for this session (`update-dismissed`); the check button in Settings runs
  `spawn_update_check` again. A failed check is retried every 30 s while
  the login page is showing (`UPDATE_RETRY_MS`, `update_retry_at_ms` in
  `tick`), because logged-out users have no Settings card to retry from;
  a successful check clears the retry. The login card passes
  `compact: root.height < 680px` to `LoginView` (tight padding and spacing)
  so the 52 px update bar and the whole login card fit at the 960x620
  minimum window. `NUVIO_DISABLE_UPDATES=1` disables check and
  install; Settings then says that automatic updates are disabled and hides
  the check button (`update-enabled`). `NUVIO_UPDATE_API_URL` overrides the
  release API for local tests.
  A 404 (no release yet) counts as no update. The GitHub repository must be
  public for unauthenticated checks. The `.github/workflows/release.yml`
  assets (`Nuvio-rust-<ver>-windows-x64.exe` and `.zip`) are selected
  automatically; only the exe is needed because libmpv is embedded.
  `select_windows_asset` skips `-setup.exe`/installer assets and prefers the
  portable `Nuvio-rust-<ver>-windows-x64.exe`, so the installer attached to
  the same release is never downloaded for a self-update.
- Installer (`installer/nuvio-rust.iss`, Inno Setup 6): installs per user
  (`PrivilegesRequired=lowest`, `DefaultDirName={autopf}\Nuvio-rust`, i.e.
  `%LOCALAPPDATA%\Programs\Nuvio-rust`) with no admin prompt, so the
  self-updater can replace `nuvio-rust.exe` in place. It installs
  `nuvio-rust.exe` and `LICENSE`, adds a Start Menu shortcut and an optional
  desktop shortcut (task `desktopicon`), launches the app after a normal
  install (`postinstall`), and shows the wizard in Danish or English
  (`compiler:Languages\Danish.isl`, `compiler:Default.isl`). User data
  (`%APPDATA%\NuvioRust`, cache and unpacked libmpv) is left in place on
  uninstall. The `AppId` GUID identifies the app for upgrades and uninstall
  and must not change. Compile locally:
  `ISCC.exe /DMyAppVersion=<version> installer\nuvio-rust.iss` (output goes
  to `dist/`).

## Common tasks

- **New UI label**: add the property to global `L` in `app.slint`, set it in
  `apply_labels()` (or `player_labels()`) for Danish and English, then use
  `L.name` in the layout. Remove labels that no longer have a use in both
  `app.slint` and `apply_labels()` / `player_labels()`.
- **New icon**: add an SVG to `ui-native/icons/` (white line icon, 24×24
  viewBox), add an `image` property to `Ico`, load it in `load_icons()` for
  both the main window and the player bar.
- **New saved setting**: playback options live in
  `video_options::PlaybackOptions` (field `playback` on `DesktopSettings` in
  `lib.rs`; the struct has container-level `#[serde(default)]` and a manual
  `impl Default`, so add the field there with a default). Other
  `DesktopSettings` fields use per-field `#[serde(default)]`, with
  `#[serde(skip_serializing_if = "Option::is_none")]` for optional data. Map
  new mpv-related fields in `video_options.rs`, load them in `fill_settings()`
  and save through a `Ctl` helper (snapshot + `save_playback_edit` pattern).
- **New mpv option**: put it in `VideoOptions` (shared method such as
  `buffer_options()` when both embedded and external mpv should get it),
  apply it in `create_and_init_mpv`, and extend
  `bundled_libmpv_accepts_buffer_and_network_options` if it is an option the
  bundled libmpv must accept.
- **New unit test**: add `#[cfg(test)] mod tests` next to the code; keep it
  free of network and real user data.

## Known pitfalls

- `player.rs` contains literal NUL bytes in byte-string literals, so
  ripgrep/code_search silently skips it ("binary file matches"). Use
  `grep -a` in the terminal when searching that file, and be careful with
  editors that normalize NUL bytes.
- Slint globals (`L`, `Ico`) are per component instance: the `PlayerBar`
  window needs its own labels and icons loaded.
- For `FlexboxLayout`, the wrapping property is `flex-wrap` with
  `FlexboxLayoutWrap.wrap`; plain `wrap` does not compile.
- The old package name `nuvio-desktop` is kept on purpose (`cargo build -p
  nuvio-desktop`, crate path `apps/nuvio-desktop`); only the built exe is named
  `nuvio-rust.exe`.
- Never edit the database while the app is running; WAL files make partial
  copies inconsistent.

## License and credits

GPL-3.0-or-later. Based on work by fenixflix1/Nuvio-Rust and
NuvioMedia/NuvioDesktop; libmpv is GPL/LGPL software from the mpv project.
Keep the license headers and the attribution in `README.md` intact.
