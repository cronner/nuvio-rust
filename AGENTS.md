# AGENTS.md

Guide for AI coding agents (and humans) working on this repository.

## Project in one paragraph

Nuvio-rust is a native Windows desktop client for Nuvio (movies and series).
It is a Rust workspace: a Slint UI in `apps/nuvio-desktop` talks to a backend
in the same crate and in `crates/*`. Playback uses libmpv (`libmpv-2.dll`),
which `build.rs` embeds into the exe as gzip. Catalog and stream data come from
Stremio-style addons. Accounts use Supabase. The UI is bilingual: Danish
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
| Version | `[workspace.package]` in the root `Cargo.toml` (currently 0.1.12) |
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
  (`libs/*.dll` is ignored). The release workflow downloads it from
  [shinchiro/mpv-winbuild-cmake](https://github.com/shinchiro/mpv-winbuild-cmake);
  `ci.yml` builds without it (warning only).
- `build.rs` also embeds `icons/icon.ico` with `rc.exe` from the Windows SDK
  (override with `RC_EXE`).
- The release build prints many pre-existing warnings (about 234 at 0.1.12).
  Do not add new ones in code you touch.
  Do not add new ones in files you touch. Compare the count before and after.
- A release build takes about 1 minute when dependencies are cached.
- Run the tests that cover your change (see below) and one build. Do not run
  the whole test suite or browser/UI automation for a routine change unless
  the change needs it.

## Tests

```bash
cargo test --release --workspace --lib     # 55 unit tests, all pass at 0.1.12
cargo test --release -p nuvio-desktop --lib video_options::tests
cargo test --release -p nuvio-desktop --lib player::player_tests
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
| `.github/workflows/ci.yml` | Release build on push/PR, uploads `nuvio-rust.exe` |
| `.github/workflows/release.yml` | Tag `v*` release: fetches libmpv, builds, zips, creates GitHub Release |
| `apps/nuvio-desktop/Cargo.toml` | App package; `[[bin]] name = "nuvio-rust"`, `[lib] name = "nuvio_desktop_lib"` |
| `apps/nuvio-desktop/build.rs` | Embeds libmpv (gzip), compiles `ui-native/app.slint`, embeds the Windows icon |
| `apps/nuvio-desktop/src/main.rs` | Entry point (`nuvio_desktop_lib::run()`) |
| `apps/nuvio-desktop/src/lib.rs` | Backend: auth, Supabase, addons, catalogs, streams, commands, `launch_mpv_external`, `list_gpu_adapters`; `run()` only forwards to `ui_native::run()` |
| `apps/nuvio-desktop/src/ui_native.rs` | Native UI glue and real startup (`ui_native::run()`): state (`Ctl`), labels (`L`), views, 33 ms tick timer, Slint callbacks, `guard(...)` |
| `apps/nuvio-desktop/src/ui_native_win.rs` | Win32 FFI: hosts the mpv child window, hooks mouse/keys/wheel, geometry |
| `apps/nuvio-desktop/src/player.rs` | libmpv loading, embedded DLL extraction, mpv options, session, commands, events (~2,500 lines) |
| `apps/nuvio-desktop/src/video_options.rs` | `PlaybackOptions` / `VideoOptions`: mpv options, buffer presets, GPU adapter, upscaling, custom mpv.conf |
| `apps/nuvio-desktop/src/bridge.rs` | Native replacement for the Tauri bits the backend used: `AppHandle`, `UiEvent` channel, `FromApp` state access |
| `apps/nuvio-desktop/src/crash_log.rs` | Panic hook, `crash.log`, `note()` event log |
| `apps/nuvio-desktop/src/media_controls.rs` | Windows SMTC media controls |
| `apps/nuvio-desktop/src/player_assets.rs` | Subtitle cue parsing, fonts and `ui/player-ui/*` assets embedded at compile time |
| `apps/nuvio-desktop/src/{party,services,connected,live_tv,skip,simkl,mdblist_lib,plugins_repo,metrics,updater}.rs` | Watch party, addon/service calls, connected accounts, Live TV, intro/outro skip, Simkl, MDBList, plugin repo, metrics, upstream updater |
| `apps/nuvio-desktop/src/player_overlay_linux.rs` | Linux-only overlay (not part of Windows releases) |
| `apps/nuvio-desktop/ui-native/app.slint` | Entire Slint UI: components, global `L` (labels), global `Ico` (icons), views, `AppWindow`, `PlayerBar` (~2,900 lines) |
| `apps/nuvio-desktop/ui-native/icons/*.svg` | Bundled line icons (white `#ECECF2`, play/pause dark `#111114`) |
| `apps/nuvio-desktop/icons/` | App icon (`icon.png`, `icon.ico`) |
| `apps/nuvio-desktop/ui/player-ui/*`, `apps/nuvio-desktop/ui/assets/jetbrains_sans_*.ttf` | Compiled into the binary by `player_assets.rs` (`include_str!` / `include_bytes!`). Do not delete or move |
| `apps/nuvio-desktop/ui/` (rest), `gen/`, `capabilities/`, `tauri*.json` | Legacy Tauri/WebView leftovers (old JS UI, old configs). Not built, not used by the native app. Do not edit |
| `apps/nuvio-desktop/docs/` | Two old Portuguese notes about mobile parity, not user documentation |
| `crates/nuvio-*` | Workspace library crates (see below) |
| `docs/screenshots/` | Screenshots used in README (1280×830 window captures) |
| `README.md`, `CHANGELOG.md`, `PLAN.md` | User docs, changelog (Danish, Keep a Changelog), status/ideas |
| `refs/` | Local reference sources (official Nuvio desktop etc.), ignored by git, not part of the build |
| `libs/libmpv-2.dll` | Local libmpv DLL for embedding, ignored by git |

`target/`, `dist/`, `refs/`, `libs/*.dll`, `*.sqlite3`, `*.redb`, `*.pdb` and
the tool folders `.freebuff/` and `.cloud-attachments/` are ignored by git.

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
   starts the 33 ms timer.
4. Background work sends `Msg` values to the UI thread. `Ctl::tick()` runs
   every 33 ms (`TimerMode::Repeated`) and applies pending messages to the
   Slint properties, so all UI mutation happens on one thread.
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
| `nuvio-integrations` | Stremio-style addons (manifest, catalog, meta, stream, subtitles), TMDB, Trakt, Simkl, MDBList, debrid |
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
- Addons: `addons` / `installed_json` is a JSON array of
  `{manifest_url, manifest, enabled}`; manifests are cached in
  `addon_manifests_cache` keyed by manifest URL.
- Watch progress, library, watched keys and search history are JSON values in
  their own namespaces. Addons are read and written with `load_addons_inner` /
  `save_addons_inner` in `lib.rs`; settings with `load_settings_inner` and the
  `Ctl` save helpers in `ui_native.rs`.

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
   and `cache-secs` from one place. The embedded player adds
   `network-timeout=20` and
   `stream-lavf-o=reconnect=1,reconnect_streamed=1,reconnect_delay_max=5`.
   An option the libmpv build rejects is logged to `crash.log`
   (`player: option key=value afvist: …`). On success the log has
   `player: mpv klar (vo=…, hwdec=…): buffer {n}MiB frem/{m}MiB tilbage,
   forspring {s}s`.
6. `launch_mpv_external` (in `lib.rs`) starts an external `mpv`/`mpv.exe`
   (`mpv_path` setting) with the user's extra options, the same
   `buffer_options()` flags and `--d3d11-adapter` when set. Network timeout and
   reconnect flags are embedded-player only, because old external mpv builds
   may reject them.
7. UI-thread mpv calls use the async helpers (`mpv_cmd_async`,
   `mpv_set_prop_async`) so a slow seek cannot block the window. `play()` and
   `stop()` are still synchronous; keep new heavy work off the UI thread.
8. The player bar is a second Slint window (`PlayerBar` in `app.slint`); the
   Win32 backend hooks it with `win::hook_bar_window` (`ui_native_win.rs`),
   which turns video clicks, keys and the mouse wheel into player actions.
   Keyboard and mouse bindings are listed in `README.md`.

### Buffer presets

- Defined once in `video_options.rs`: `CACHE_MB_PRESETS = [36, 96, 192, 384, 768]`,
  `READAHEAD_SECS_PRESETS = [10, 20, 30, 60]`, `DEFAULT_CACHE_MB = 192`,
  `DEFAULT_READAHEAD_SECS = 30`.
- Values saved by older builds are snapped to the nearest preset with
  `snap_cache_mb` / `snap_readahead_secs`; the UI highlights the snapped value.
- Back buffer size is `(cache_mb / 4).clamp(12, 128)` MiB. The largest preset
  therefore uses 768 MiB forward + 128 MiB back.
- `demuxer-readahead-secs` only covers local files; for network streams mpv
  lets `cache-secs` override it, so the read-ahead setting is passed as both.
- Sizing guide: 192 MB / 30 s covers 4K streaming and 4K WEB-DL; 384 MB / 30 s
  or 768 MB / 60 s covers 4K remux at roughly 80–100 Mbps.
- The preset buttons in `app.slint` are hard-coded to match the Rust
  constants; change both together (and the tests in `video_options.rs`).

## UI rules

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
    per component instance).
- Reusable button components: `PrimaryButton` (white, dark text/icon) and
  `GhostButton` (dark, light text/icon; `active` = dark with white border,
  `danger` = red tint). Both take `icon` + `has-icon`. Text needs room next to
  the icon; check widths.
- Rows of option buttons use `FlexboxLayout` with
  `flex-wrap: FlexboxLayoutWrap.wrap;` (the property is `flex-wrap` and the
  enum value is `FlexboxLayoutWrap.wrap`, not `wrap`), so they wrap in narrow
  windows. Preset buttons are 110 px wide; GPU adapter buttons 240 px.
- Colors: background `#0D0D0F`, surfaces `#111116` / `#131318` / `#1D1D24`,
  borders `#24242D`, primary text `#F2F2F6`, muted `#9A9AA6`, accent yellow
  `#F0C75E`, positive green `#6FE3A1`. Keep the dark theme consistent with
  the official Nuvio desktop app.
- Errors shown to the user go through `Ctl::err()` and `translate_error_da`
  / `translate_network_da` in `ui_native.rs` so they follow the selected
  language. Add new English backend error strings to the translation table
  there.

## Crash safety

- The app installs a global panic hook (`crash_log::install()`) that writes
  every panic with backtrace to `%LOCALAPPDATA%\NuvioRust\crash.log`.
- Slint callbacks and the 33 ms `tick()` timer run inside `guard(...)`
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

- `.github/workflows/ci.yml`: on pushes to `main`/`master`, on pull requests
  and on manual dispatch, runs `cargo build --release -p nuvio-desktop` on
  `windows-latest` (without libmpv; the build only warns) and uploads
  `target/release/nuvio-rust.exe` as artifact `nuvio-rust-windows-x64`.
- `.github/workflows/release.yml`: on tag `v*` (or manual dispatch) it
  downloads `mpv-dev-x86_64-*.7z` from `shinchiro/mpv-winbuild-cmake`, extracts
  `libmpv-2.dll`, builds with `NUVIO_EMBED_LIBMPV_PATH`, creates
  `dist/Nuvio-rust-<ver>-windows-x64.zip` (contains `nuvio-rust.exe`,
  `README.md`, `LICENSE`), copies the exe to
  `dist/Nuvio-rust-<ver>-windows-x64.exe`, and on a tag creates the GitHub
  Release with both files.
- Manual release checklist:
  1. Bump the version in the root `Cargo.toml` under `[workspace.package]`
     (all crates inherit `version.workspace = true`).
  2. Update `CHANGELOG.md`.
  3. `cargo build --release -p nuvio-desktop` must pass without new warnings.
  4. Run the unit tests that cover the change.
  5. Check the screens affected by the change in the running app.
  6. Commit, tag `v<version>` and push.
- Automatic updates from upstream are off by default because they would
  overwrite this exe (`updater.rs`). `NUVIO_UPSTREAM_UPDATES=1` enables the
  upstream update check again.

## Common tasks

- **New UI label**: add the property to global `L` in `app.slint`, set it in
  `apply_labels()` (or `player_labels()`) for Danish and English, then use
  `L.name` in the layout.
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
