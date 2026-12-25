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
| Version | `[workspace.package]` in the root `Cargo.toml` (currently 2026.12.1; `YYYY.M.PATCH` release-date versions) |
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
- Run the tests that cover your change (see below) and one build. Do not run
  the whole test suite or browser/UI automation for a routine change unless
  the change needs it.

## Tests

```bash
cargo test --release --workspace --lib     # 183 unit tests at 2026.12.1
cargo test --release -p nuvio-desktop --lib video_options::tests
cargo test --release -p nuvio-desktop --lib player::player_tests
cargo test --release -p nuvio-integrations floppy   # Floppy client
cargo test --release -p nuvio-desktop floppy         # Floppy sync/queue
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
| `.github/workflows/release.yml` | Tag `v*` release: checks tag/version, fetches libmpv, builds, zips, creates GitHub Release with CHANGELOG notes |
| `apps/nuvio-desktop/Cargo.toml` | App package; `[[bin]] name = "nuvio-rust"`, `[lib] name = "nuvio_desktop_lib"` |
| `apps/nuvio-desktop/build.rs` | Embeds libmpv (gzip), compiles `ui-native/app.slint`, embeds the Windows icon |
| `apps/nuvio-desktop/src/main.rs` | Entry point (`nuvio_desktop_lib::run()`) |
| `apps/nuvio-desktop/src/lib.rs` | Backend: auth, Supabase, addons, catalogs, streams, commands, `launch_mpv_external`, `list_gpu_adapters`; `run()` only forwards to `ui_native::run()` |
| `apps/nuvio-desktop/src/ui_native.rs` | Native UI glue and real startup (`ui_native::run()`): state (`Ctl`), labels (`L`), views, adaptive tick timer (33 ms busy / 200 ms idle, woken by `UiSender` and `bridge.rs`), Slint callbacks, `guard(...)` |
| `apps/nuvio-desktop/src/ui_native_win.rs` | Win32 FFI: hosts the mpv child window, hooks mouse/keys/wheel, geometry, system tray icon and menu, `local_date_at` (`SystemTimeToTzSpecificLocalTime`) |
| `apps/nuvio-desktop/src/floppy.rs` | Floppy tracker sync: connection settings, pending scrobble queue, per-profile sync state and mirrors, snapshot/feed apply, local mirror helpers |
| `apps/nuvio-desktop/src/player.rs` | libmpv loading, embedded DLL extraction, mpv options, session, commands, events (~2,500 lines) |
| `apps/nuvio-desktop/src/video_options.rs` | `PlaybackOptions` / `VideoOptions`: mpv options, buffer presets, GPU adapter, upscaling, custom mpv.conf |
| `apps/nuvio-desktop/src/bridge.rs` | Native replacement for the Tauri bits the backend used: `AppHandle`, `UiEvent` channel (`Json` for `emit`, typed `PlayerState` from `emit_player_state` so the 5 Hz mpv updates skip serde_json), `FromApp` state access |
| `apps/nuvio-desktop/src/crash_log.rs` | Panic hook, `crash.log`, `note()` event log |
| `apps/nuvio-desktop/src/media_controls.rs` | Windows SMTC media controls |
| `apps/nuvio-desktop/src/player_assets.rs` | Subtitle cue parsing |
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
| `nuvio-integrations` | Stremio-style addons (manifest, catalog, meta, stream, subtitles), TMDB, Trakt, Simkl, MDBList, debrid, Floppy tracker client |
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
  Tray menu labels follow the UI language (`win::set_tray_lang`).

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
   fall through to Slint. `Ctl::focus_search` sets `search_focus_pending`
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
   bar is dragged (`!self.bar.get_dragging()`); otherwise it hides after 4 s
   without mouse movement (`player_bar_idle_hidden`), even when the pointer
   rests over the video or the video is paused. The bar is hidden when
   `main_visible` is false. `tick_player` also follows the real client
   size (`win::client_geometry`, physical pixels), so the video surface
   keeps filling the window during a resize.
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
   `next_candidates` via `stream_choices`). `decide_next_episode` (on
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
  (`account-ta` TouchArea in `AppWindow`, 46 px tall, same radius as
  `NavButton`). Its inner `HorizontalLayout` needs
  `cross-axis-alignment: center;` (`alignment` only controls the horizontal
  axis), or the fixed-height logo circle and action icon stick to the top
  edge. Clicking the card calls `sign-out`: a guest goes to the login page
  (sign in, sign up or continue as guest); a signed-in user logs out. The
  trailing icon is `Ico.login` (guest) or `Ico.logout` (signed in).
  Indstillinger → Konto has its own buttons: white "Log ind"
  (`L.btn-sign-in`) for guests and red "Log ud" (`L.sign-out`) for
  signed-in users. The Konto card shows the server connection like
  Floppy: `account-connected` (from `Ctl.account_connected`, set in
  `on_auth` from `st.signed_in` and cleared in `reset_session_data`)
  switches the gray "Ikke forbundet" badge and "Log ind" for a green
  "Forbundet" badge, the server box (`account-server`, set in
  `fill_settings` from `discovery_url` or `backend_url` with
  `/.well-known/nuvio` stripped by `Ctl::server_display_url`) and
  "Log ud". The shared `StatusBadge` takes the label and a tone
  (`ok`/`error`/`warn`/`muted`); labels are `L.account-connected` and
  `L.account-not-connected`.
- Hover polish: cards, buttons and rows animate `background`, `border-color`
  or `transform-scale` with `animate ... { duration: 120–260ms; easing: ease-out; }`.
  Avoid animating layout widths/heights of text; Slint's layout pass keeps
  fixed geometry stable.
- Player bar geometry: `PlayerBar` is 148 px tall at `bar-k` 1.0 (144 px of
  rows + padding is tight; the extra 4 px absorbs JetBrains Sans line height),
  600 px when a menu is open, and 720 px when the subtitle menu shows the
  Auto Sync cue list (`sync_list` in `layout_bar`, so all five rows and the
  track list stay visible). The bar is an owned, non-topmost window of
  the main window; it always spans the client width (`w = cw.max(200)`) and
  sits on its bottom edge. While the user drags or resizes the window,
  `sync_player` in `ui_native_win.rs` keeps it glued there with the client
  width and the `BAR_H` height from `layout_bar` clamped to `ch.max(80)`
  (same rules as `layout_bar`). The controls row is split into three fixed
  cells: left `(width - center-w) / 2`, center `center-w`, right the rest.
  The transport layout sits in the center cell, so it is in true center of
  the bar without overlapping the volume or menu groups. Inner horizontal
  layouts need `cross-axis-alignment: center;` (`alignment` only controls the
  main axis), or fixed-height buttons sit at the top of the row. In compact
  mode (`bar-compact`, below 900 logical px) the menus switch to round
  icon-only buttons and the volume percent label is hidden. `layout_bar`
  mirrors `app.window().is_fullscreen()` into the bar's `fullscreen`
  property: in fullscreen the button shows `labels.exit-fullscreen` and
  `Ico.fullscreen-exit` (`icons/fullscreen-exit.svg`). Dragging the seek bar
  sends `seek-preview(fraction)` (no seek, and `on_bar` must not refocus the
  video while dragging or Slint loses the pointer grab); `SeekTo` seeks and
  refreshes the bar; the seek buttons call `push_bar_state` right away for
  instant feedback. `start_play` resets `sub_delay_ms` and the bar's delay
  text. Player menu lists (`audio-tracks`, `subtitle-tracks`,
  `speed-options`) are assigned through `sync_bar_models()` with content
  signatures (`audio_model_sig`, `subs_model_sig`, `speed_model_sig`, `fnv1a`
  + `fnv_tracks`): `push_bar_state` runs on every player state update (5 Hz),
  and a fresh `VecModel` each time re-lays out the open menu (and can reset
  its scroll position). `push_bar_state` guards only the `format!`-backed
  strings (`status_text`, `vol_text`, `speed_text`), updates the pos/dur
  labels once per whole second (`last_pos_secs`, `last_dur_secs`), and plain
  setters (`paused`, `buffered`, `position`, `duration`) rely on Slint
  skipping equal values. The `PillButton` inner padding/spacing scale with
  its `k` property, which every bar/menu pill sets to `root.bar-k`.
  `PlayerStatePayload` arrives typed via `UiEvent::PlayerState`, and
  `apply_player_state` maps `MediaTrack` to the UI's `TrackDto`.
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
  is copied to `StreamChoice.addon_order`; incoming rows are sorted by it so
  rows and filter chips keep the installed addon order. `rebuild_sources_model`
  marks the current source via `current_source_index` (exact URL, else one
  unique addon+provider+name+detail match) and shows the "Spiller"/"Playing"
  chip; `SourceRow` reuses `active_source` matching on reload. Row text is
  collapsed with `source_row_text` (the multi-line description would overflow
  the compact row). The current row is exposed via `sources-scroll-row` and
  `request_sources_scroll` bumps `sources-scroll-tick`; the `PlayerBar` timer
  scrolls the `sources_scroll` ScrollView to that row after layout (official
  scroll-to-current). The menu panel (`menu_panel`) stays in the element tree
  with `visible: root.menu != 0` so the timer can reach the ScrollView by id.
  The panel shows `source_context_label` ("S1E2 • title" or movie title), a
  "Genindlæs" button and loading/error/empty states. Selecting
  a row (`BarAct::SourcesPicked`) calls `switch_source`: it saves progress,
  closes the menu and calls `start_play_at(target, choice, Some(position))`
  so `resolved_play_start` keeps the exact playback position; volume, speed
  and pause state are restored after the restart. `start_play_at` (wrapped
  by `start_play`) resets the Sources state on episode/source starts;
  `close_player_inner` clears `play_target`/`active_source` and cancels the
  search. Tests live in `player_sources_tests` in `ui_native.rs`.
- Addon subtitles: `player_fetch_addon_subtitles` queries all enabled addons
  with the `subtitles` resource. It passes OpenSubtitles extras
  (`build_subtitle_extra`: `videoHash`, `videoSize`, `filename`) built from
  the stream's `behaviorHints` or computed with
  `compute_opensubtitles_hash_with_headers` (HEAD, with a Range 0-0 probe
  fallback, then first/last 64 KiB). The hash probe is bounded to 5 s.
  `start_play` bumps `subs_gen` and `Msg::AddonSubs` drops stale results.
  When no installed addon returns subtitles, it falls back to
  `https://opensubtitles-v3.strem.io` via `fetch_opensubtitles` (no API
  key). `AddonSubtitle.label` carries
  `movieReleaseName`/`subtitleFileName`; `build_sub_model` shows readable
  language names (`subtitle_language_label`) and the release. Do not add a
  duplicate built-in result when an installed addon already returned tracks.
- Auto Sync (subtitle menu): `sub_sync_capture` stores `sync_captured_ms` and
  `sub_sync_load` downloads cues via `player_load_subtitle_cues` using
  `active_play_headers` (the stream headers from `start_play`);
  `fetch_subtitle_text_with_headers` trims headers and drops empty values and
  `Range` before the request. Manual delay buttons call `clear_sync_pick`, so
  a picked row and its applied delay never contradict a manual edit.
  `push_sync_state` shows the five nearest cues by start-time distance
  (`SUB_SYNC_NEAREST_MAX = 5`) as two-line `CueRow`s (max 250 px, `cues-h`),
  plus a status line for captured time or applied delay. Picking a cue in
  `sub_sync_apply_cue` sets delay = captured - cue start - 300 ms, marks the
  row (`sync_selected_cue`, `sync_applied_ms`), and keeps the list open for
  another pick; the status line then shows both captured time and delay.
  `nearest_cue_indices` and `auto_sync_delay_ms` hold the sorting and delay
  rules (tested in `auto_sync_tests`). `player_assets.rs` parses SRT, WebVTT,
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
  "4K (5)", so it cannot be read as part of the quality). `pick_stream_quality`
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
  for "other" and below 700 px view width. Tests live in
  `stream_display_tests`.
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
  the layout (sidebar 232, padding 64, scrollbar 14, card 176/160/140, gap
  16) until the first report. `CardItem.watched` shows the `WatchedBadge`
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
  `seed_season`), `Udsendes 21. jan. 2027` / `Airs 21 Jan 2027`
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
  `home-continue-cards`; the Continue page shows all cards. Settings → Home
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
  `on_detail_trailer`) and poster sections "Mere som dette"/"Samling"
  (`tmdbSimilar`/`tmdbCollection` rendered through a `CardGrid` stored in
  `Ctl.detail_grid`; cards use `m|<type>|<id>` keys and open the detail page
  through `on_card_picked`). Without TMDB the page falls back to the fields
  Cinemeta already returns: `country`, `director`, `writer` (string or
  array), `cast` (plain names shown as initial tiles without a role) and
  `trailers` without names (numbered "Trailer 2", "Trailer 3").
  `open_detail` clears the extras with `clear_detail_extras`.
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
  `services.mdblist_enabled` when a key is entered, normalizes the inherited
  `pt-BR` TMDB language to `en-US`, and reloads an open detail page. Tests
  for the pure helpers live in `detail_extras_tests`.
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
  via `playback_lang_selected`, so "tysk", "german", "hr" and "pob" all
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
  older aliases (`pob`, `en`, `pt`, `hr`, `pt-pt`, `zh-hant`, ...) to the
  picker code through `subtitle_language_label`, and marks the active chip.
  Picking a chip calls `pick_pref_lang` through `settings-pref-picked(kind,
  code)` (kind `audio`, `sub`, `audio2` or `sub2`) and saves at once; an empty
  code means Automatisk/Ingen. `video_options::expand_single_lang_token` adds
  mpv fallbacks for `zhc`/`yue` and `azb`. The mpv path field is shown only while
  `external-player-enabled` is on and saves through
  `settings-save-playback(path)` -> `save_mpv_path` (Gem button). The Gem
  path no longer writes any language fields.
  The same card edits `subtitle_style` (preset `font_size_sp`
  16/20/24/28 via `pick_subtitle_size`/`normalize_subtitle_size`, `bold`,
  `outline_enabled`, `shadow_enabled`); those handlers also push the style to
  the running player with `state.player.apply_subtitle_style`. The card shows
  its status in `settings-playback-status`.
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
  `continue_tests`, `home_layout_tests`, `calendar_tests`,
  `subtitle_source_tests`, `playback_language_tests`; plus `mod tests` in
  `player_assets.rs`, `services.rs`, `floppy.rs`, `video_options.rs`,
  `updater.rs` and `crates/nuvio-integrations/src/addons.rs`.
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
  Settings → Home rows use the base name (`apply_home_layout`), and search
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
  `dist/Nuvio-rust-<ver>-windows-x64.exe`, and on a tag creates the GitHub
  Release with both files. On tags it first checks that the `Cargo.toml`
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
  `UpdateBar` above every page after login (`update-banner-visible`,
  `update-title-text`, `update-banner-status`, `update-progress`) and the
  status plus buttons in Settings → About (`update-status`,
  `update-can-install`). `Opdater` calls `install_app_update`, which downloads
  the release `.exe`, starts the cmd script that waits for this process,
  replaces the exe and restarts it, and quits the app. `Senere` hides the bar
  for this session (`update-dismissed`); the check button in Settings runs
  `spawn_update_check` again. `NUVIO_DISABLE_UPDATES=1` disables check and
  install; Settings then says that automatic updates are disabled and hides
  the check button (`update-enabled`). `NUVIO_UPDATE_API_URL` overrides the
  release API for local tests.
  A 404 (no release yet) counts as no update. The GitHub repository must be
  public for unauthenticated checks. The `.github/workflows/release.yml`
  assets (`Nuvio-rust-<ver>-windows-x64.exe` and `.zip`) are selected
  automatically; only the exe is needed because libmpv is embedded.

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
