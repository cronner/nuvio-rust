'use strict';

const profileBackup = (() => {
  const mappings = [
    ['tmdb_settings', 'tmdb_api_key', 'tmdb_api_key', 'string'],
    ['tmdb_settings', 'tmdb_language', 'services.tmdb_language', 'string'],
    ['tmdb_settings', 'tmdb_enabled', 'services.tmdb_enabled', 'boolean'],
    ['mdblist_settings', 'mdblist_enabled', 'services.mdblist_enabled', 'boolean'],
    ['mdblist_settings', 'mdblist_api_key', 'services.mdblist_key', 'string'],
    ['tmdb_settings', 'tmdb_use_trailers', 'services.tmdb_trailers', 'boolean'],
    ['tmdb_settings', 'tmdb_use_artwork', 'services.tmdb_images', 'boolean'],
    ['tmdb_settings', 'tmdb_use_basic_info', 'services.tmdb_text', 'boolean'],
    ['tmdb_settings', 'tmdb_use_details', 'services.tmdb_details', 'boolean'],
    ['tmdb_settings', 'tmdb_use_credits', 'services.tmdb_credits', 'boolean'],
    ['tmdb_settings', 'tmdb_use_productions', 'services.tmdb_productions', 'boolean'],
    ['tmdb_settings', 'tmdb_use_networks', 'services.tmdb_networks', 'boolean'],
    ['tmdb_settings', 'tmdb_use_episodes', 'services.tmdb_episodes', 'boolean'],
    ['tmdb_settings', 'tmdb_use_season_posters', 'services.tmdb_season_posters', 'boolean'],
    ['tmdb_settings', 'tmdb_use_more_like_this', 'services.tmdb_similar', 'boolean'],
    ['tmdb_settings', 'tmdb_use_collections', 'services.tmdb_collections', 'boolean'],
    ['theme_settings', 'amoled_enabled', 'amoled_black', 'boolean'],
    ['theme_settings', 'selected_theme', 'theme', 'string'],
    ['theme_settings', 'custom_theme_first_color', 'custom_theme_colors.0', 'string'],
    ['theme_settings', 'custom_theme_second_color', 'custom_theme_colors.1', 'string'],
    ['player_settings', 'hold_to_speed_enabled', 'hold_to_speed_enabled', 'boolean'],
    ['player_settings', 'hold_to_speed_value', 'hold_to_speed_value', 'float'],
    ['player_settings', 'skip_intro_enabled', 'skip_intro_enabled', 'boolean'],
    ['player_settings', 'stream_reuse_last_link_enabled', 'reuse_last_stream', 'boolean'],
    ['player_settings', 'stream_reuse_last_link_cache_hours', 'last_stream_cache_hours', 'int'],
    ['player_settings', 'subtitle_text_color', 'subtitle_style.textColor', 'string'],
    ['player_settings', 'subtitle_background_color', 'subtitle_style.backgroundColor', 'string'],
    ['player_settings', 'subtitle_outline_color', 'subtitle_style.outlineColor', 'string'],
    ['player_settings', 'subtitle_outline_enabled', 'subtitle_style.outlineEnabled', 'boolean'],
    ['player_settings', 'subtitle_bold', 'subtitle_style.bold', 'boolean'],
    ['player_settings', 'subtitle_font_size_sp', 'subtitle_style.fontSizeSp', 'int'],
    ['player_settings', 'subtitle_bottom_offset', 'subtitle_style.bottomOffset', 'int'],
    ['player_settings', 'external_player_enabled', 'external_player_enabled', 'boolean'],
    ['player_settings', 'preferred_audio_language', 'preferred_audio_lang', 'string'],
    ['player_settings', 'secondary_preferred_audio_language', 'secondary_preferred_audio_lang', 'string'],
    ['player_settings', 'preferred_subtitle_language', 'preferred_sub_lang', 'string'],
    ['player_settings', 'secondary_preferred_subtitle_language', 'secondary_preferred_sub_lang', 'string'],
  ];
  const object = v => v !== null && typeof v === 'object' && !Array.isArray(v);
  function parse(text, settings) {
    const blob = JSON.parse(text.trim());
    if (!object(blob) || !object(blob.features)) throw Error('Invalid backup structure.');
    if ((blob.version ?? 3) !== 3) throw Error('Incompatible backup version.');
    for (const [key, value] of Object.entries(blob.features)) {
      if (key.endsWith('_payload') && typeof value !== 'string') throw Error('Invalid field: ' + key);
      if (key.endsWith('_settings') && !object(value)) throw Error('Invalid field: ' + key);
    }
    const patch = { mobile_backup: blob };
    for (const [group, key, field, type] of mappings) {
      const entry = blob.features[group]?.[key];
      if (entry === undefined) continue;
      const valid = type === 'int' ? Number.isSafeInteger(entry?.value)
        : type === 'float' ? Number.isFinite(entry?.value) : typeof entry?.value === type;
      if (entry?.type !== type || !valid) throw Error('Invalid preference: ' + key);
      let value = entry.value;
      if (field === 'theme') {
        value = value.toLowerCase();
        if (!THEMES.some(t => t.id === value)) continue;
      }
      const [section, part] = field.split('.');
      if (part === undefined) patch[field] = value;
      else {
        if (section === 'custom_theme_colors' && !/^#[0-9a-f]{6}$/i.test(value)) continue;
        patch[section] ||= Array.isArray(settings[section]) ? [...settings[section]] : { ...settings[section] };
        patch[section][part] = value;
      }
    }
    return patch;
  }
  function serialize(settings) {
    const blob = JSON.parse(JSON.stringify(settings.mobile_backup || { version: 3, features: {} }));
    for (const [group, key, field, type] of mappings) {
      const section = blob.features[group] ||= {};
      const [name, part] = field.split('.');
      let value = part === undefined ? settings[name] : settings[name]?.[part];
      if (value === undefined) continue;
      if (type === 'int') value = Math.round(value);
      if (field === 'theme') {
        if (section[key] && !THEMES.some(t => t.id === section[key].value.toLowerCase())) continue;
        value = (value || 'white').toUpperCase();
      }
      section[key] = { type, value };
    }
    return JSON.stringify(blob, null, 2);
  }
  return { parse, serialize };
})();

(() => {
  const el = id => document.getElementById('backup-' + id);
  const owner = () => 'config/' + (authState?.user_id || 'guest') + '/' + (authState?.active_profile_index || 1);
  let editorOwner;
  function close() {
    editorOwner = null;
    el('editor').hidden = true; el('json').value = ''; el('status').textContent = '';
  }
  window.resetBackupEditor = close;
  function editor(text, importing) {
    editorOwner = owner();
    el('editor').hidden = false; el('json').value = text; el('json').readOnly = !importing;
    el('apply').hidden = !importing; el('json').focus();
  }
  async function apply(text, expected) {
    const patch = profileBackup.parse(text, appSettings);
    if (expected !== owner()) throw Error('The active profile changed.');
    await persistSettingsPatch(patch, expected);
    close(); el('status').textContent = 'Backup imported.';
  }
  function handle(action) {
    return async () => {
      el('status').textContent = '';
      try { await action(); }
      catch (e) { el('status').textContent = e instanceof SyntaxError ? 'Invalid JSON.' : String(e.message || e); }
    };
  }
  el('save').onclick = handle(async () => {
    const saved = await invoke('save_profile_backup_file', { payload: profileBackup.serialize(appSettings) });
    if (saved) el('status').textContent = 'Backup saved.';
  });
  el('copy').onclick = handle(async () => {
    const text = profileBackup.serialize(appSettings);
    editor(text, false);
    try { await navigator.clipboard.writeText(text); }
    catch {
      el('json').select();
      if (!document.execCommand('copy')) throw Error('Use Ctrl+C to copy the selected JSON.');
    }
    el('status').textContent = 'Backup copied.';
  });
  el('open').onclick = () => el('file').click();
  el('file').onchange = handle(async () => {
    const file = el('file').files[0], expected = owner();
    el('file').value = '';
    if (file) await apply(await file.text(), expected);
  });
  el('paste').onclick = () => editor('', true);
  el('apply').onclick = handle(() => apply(el('json').value, editorOwner));
  el('close').onclick = close;
})();
