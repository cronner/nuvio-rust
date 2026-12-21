# Live TV and Backup & Import on Nuvio Desktop

## Desktop usage

Nuvio Mobile Enhanced accepts a remote M3U channel playlist, a local playlist file, or an Xtream server with a username and password. Open Live TV, choose the source, enter the URL or credentials (or select a file), then load the channels. A provider may use the .m3u8 extension for either a channel list or an HLS playback manifest. A channel list can populate a catalog. A standalone HLS manifest represents one playable stream, and its variants and segments should never appear as channels.

Open **Live TV** in either desktop navigation bar. Choose a playlist URL, a local file or Xtream, then select **Carregar canais**. You can enter an XMLTV guide URL or use the guide advertised by the playlist or Xtream server. The desktop caches channels, favorites, recent selections and guide data for each account and profile. A standalone remote HLS URL opens as one channel.

Open **Ajustes → Backup & Import** to transfer profile preferences. Mobile-compatible fields include supported themes, custom colors, AMOLED, playback language priorities, subtitle appearance, hold-to-speed, last-stream reuse and intro skipping. The importer retains additional mobile fields for re-export. A fresh desktop export contains the mapped preferences. IPTV sources and credentials stay in the local Live TV catalog. Keep backup files private because imported mobile fields can contain integration secrets.

The desktop was built on Linux. Automated browser checks used fixture playlists, Xtream responses and mobile-format JSON. Playback against a subscription and a round trip through an installed mobile app still need device verification.

## Live TV implementation criteria

1. Add the three source choices to Live TV. Run fetching and parsing outside the UI thread. Commit the new source only after it yields playable channels. A failed refresh should leave the last successful catalog available.
2. For remote and local M3U lists, pair each EXTINF channel record with its media URL. Retain the name, group-title, tvg-id, tvg-logo and supported playback headers. Resolve relative remote references against the playlist URL. Handle UTF-8 BOM, CRLF and missing optional metadata. Recognize HLS master and media manifests before interpreting EXTINF as channel metadata.
3. For Xtream, normalize the HTTP(S) server address, including a pasted player_api.php suffix. Call player_api.php with username, password and the get_live_categories and get_live_streams actions. Join streams to categories by category_id. Prefer a valid HTTP(S) direct_source. Otherwise construct /live/{username}/{password}/{stream_id}.{extension} with encoded path components and a default extension of ts. Deduplicate by playback URL and retain the channel logo and EPG identifier.
4. Support group filtering, favorites, recently watched channels and cached listings. Match XMLTV guide entries to channel identifiers and show current programming when available. A missing guide must still allow channel playback. Pass the selected stream and its headers to the desktop player. Keep passwords and credential-bearing URLs out of diagnostics.

## Backup & Import implementation criteria

| Settings action | Desktop behavior |
| --- | --- |
| Download Backup | Serialize the active profile and offer a save dialog with the suggested name `nuvio-backup.json`. |
| Import Backup File | Select a JSON file, read it as UTF-8 and submit it to the profile importer. |
| Copy Backup | Show the serialized JSON and allow copying the text to the clipboard. |
| Paste Backup JSON | Open an editable text dialog, accept pasted JSON and apply it through the same importer used for files. Keep the text available when validation fails. |

Mobile exports a profile settings document using MobileProfileSettingsBlob, whose version defaults to 3. Its features object mixes JSON objects such as player_settings with serialized strings such as nuvio_enhanced_settings_payload. Mirror the actual field names, types and omitted defaults in ProfileSettingsSync.kt. A blanket conversion of nested strings to objects breaks interoperability. The model has no dedicated Live TV source or channel-cache field. Treat restoring an IPTV subscription as a separate requirement from restoring profile preferences.

Map each supported field to the active desktop profile. Preserve mobile-only values for re-export, validate supported fields before applying changes, and report unsupported versions. Backups may contain integration secrets. Keep file and clipboard transfers user-initiated and exclude payloads from logs.

## Acceptance checks

- Load equivalent local and remote channel lists containing two groups and an HLS channel. Verify names, groups, logos and playback headers. Open a standalone HLS master and verify that its variants do not become catalog entries.
- Load a test Xtream account with one direct stream and one constructed URL. Verify category assignment and playback for both. Retry with invalid credentials and verify that the previous catalog survives.
- Export a mobile profile with a recognizable preference. Import it on desktop by file and by paste. Confirm the same visible setting in both cases and isolation from a second profile.
- Save and copy the desktop backup, compare the parsed documents and import the result on mobile. Verify the mapped preference and preservation of mobile-only fields. Cancel a file picker and submit malformed JSON. Both operations must preserve existing settings.

## Source references

- Mobile provider requests, source loading and parsing are in [LiveTvRepository.kt](https://github.com/AKRusso/NuvioMobile-Enhanced/blob/enhanced/composeApp/src/commonMain/kotlin/com/nuvio/app/features/livetv/LiveTvRepository.kt).
- Mobile backup controls are in [NuvioEnhancedSettingsPage.kt](https://github.com/AKRusso/NuvioMobile-Enhanced/blob/enhanced/composeApp/src/commonMain/kotlin/com/nuvio/app/features/settings/NuvioEnhancedSettingsPage.kt). The serialized contract and restore logic are in [ProfileSettingsSync.kt](https://github.com/AKRusso/NuvioMobile-Enhanced/blob/enhanced/composeApp/src/commonMain/kotlin/com/nuvio/app/core/sync/ProfileSettingsSync.kt).
- Desktop integration points include the [web UI](apps/nuvio-desktop/ui/app.js), [native player](apps/nuvio-desktop/src/player.rs) and [storage crate](crates/nuvio-storage).
