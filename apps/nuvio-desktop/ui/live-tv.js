'use strict';

(() => {
  const el = id => document.getElementById('live-' + id);
  const t = (key, vars) => (window.nuvioI18n ? window.nuvioI18n.t(key, vars) : key);

  const profileKey = () => JSON.stringify([authState?.user_id || 'guest', authState?.active_profile_index || 1]);

  const dbPromise = new Promise((resolve, reject) => {
    const request = indexedDB.open('nuvio-live-tv', 1);
    request.onupgradeneeded = () => request.result.createObjectStore('catalogs');
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });

  async function storage(key, value) {
    const database = await dbPromise;
    return new Promise((resolve, reject) => {
      const tx = database.transaction('catalogs', value !== undefined ? 'readwrite' : 'readonly');
      const store = tx.objectStore('catalogs');
      const request = value !== undefined ? store.put(value, key) : store.get(key);
      tx.oncomplete = () => resolve(request.result);
      tx.onabort = () => reject(tx.error);
    });
  }

  function parsePlaylist(text, base) {
    return new Promise((resolve, reject) => {
      const worker = new Worker('live-playlist-worker.js');
      worker.onmessage = ({ data }) => {
        worker.terminate();
        if (data.error) reject(Error(data.error));
        else resolve(data.result);
      };
      worker.onerror = () => {
        worker.terminate();
        reject(Error(t('live.err_parse')));
      };
      worker.postMessage({ text, base });
    });
  }

  const fetchDoc = (url, headers = null) => invoke('live_tv_document', headers ? { url, headers } : { url });

  const PAGE_SIZE = 120;
  const GUIDE_PAGE_MS = 24 * 3600 * 1000;

  let catalog = null;
  let owner = null;
  let generation = 0;
  let limit = PAGE_SIZE;
  let activeFilter = 'all'; // 'all' | 'favorites' | 'recent'
  let activeSubView = 'main'; // 'main' | 'settings' | 'guide'
  let activeProviderTab = 'm3u'; // 'm3u' | 'stalker' | 'xtream'
  let showQuickSource = true;
  let isLoadingSource = false;
  let guidePageOffset = 0;

  const TV_ICON_SVG =
    '<svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true"><path fill="currentColor" d="M21 5H3c-1.1 0-2 .9-2 2v10c0 1.1.9 2 2 2h5v2h8v-2h5c1.1 0 2-.9 2-2V7c0-1.1-.9-2-2-2m0 12H3V7h18z"/></svg>';
  const PLAY_ICON_SVG =
    '<svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true"><path fill="currentColor" d="M8 5v14l11-7z"/></svg>';

  function defaultCatalog() {
    return {
      sourceType: 'm3u',
      source: { type: 'url', url: '', guide: '' },
      stalker: { url: '', mac: '', user: '', pass: '', token: '', guide: '' },
      xtream: { url: '', user: '', pass: '', guide: '' },
      localPlaylistText: '',
      localFileName: '',
      channels: [],
      favorites: [],
      recent: [],
      recentChannel: null,
      guideUrl: '',
      guide: {},
    };
  }

  function normalizeCatalog(saved) {
    const base = defaultCatalog();
    if (!saved || typeof saved !== 'object') return base;
    const merged = {
      ...base,
      ...saved,
      source: { ...base.source, ...(saved.source || {}) },
      stalker: { ...base.stalker, ...(saved.stalker || {}) },
      xtream: { ...base.xtream, ...(saved.xtream || {}) },
      channels: Array.isArray(saved.channels) ? saved.channels : [],
      favorites: Array.isArray(saved.favorites) ? saved.favorites : [],
      recent: Array.isArray(saved.recent) ? saved.recent : [],
      guide: saved.guide && typeof saved.guide === 'object' ? saved.guide : {},
    };
    if (!saved.sourceType) {
      if (merged.source.type === 'xtream') merged.sourceType = 'xtream';
      else if (merged.source.type === 'stalker') merged.sourceType = 'stalker';
      else merged.sourceType = 'm3u';
    }
    if (merged.sourceType === 'xtream' && !merged.xtream.url && merged.source.url) {
      merged.xtream.url = merged.source.url;
      merged.xtream.user = merged.source.user || '';
      merged.xtream.pass = merged.source.pass || '';
      merged.xtream.guide = merged.source.guide || '';
    }
    if (!merged.recentChannel && merged.recent.length && merged.channels.length) {
      const match = merged.channels.find(c => c.url === merged.recent[0]);
      if (match) {
        merged.recentChannel = {
          url: match.url,
          name: match.name,
          logo: match.logo || '',
          group: match.group || '',
          epg: match.epg || '',
          headers: match.headers,
          stalkerCommand: match.stalkerCommand || '',
        };
      }
    }
    return merged;
  }

  function saveCatalog() {
    if (!catalog || !owner) return Promise.resolve();
    return storage(owner, catalog).catch(() => {
      setStatus(t('live.err_save'), true);
    });
  }

  function setStatus(message, isError = false, loading = false) {
    const row = el('status-row');
    const msg = el('status');
    const spinner = el('spinner');
    if (row) row.hidden = !message && !loading;
    if (spinner) spinner.hidden = !loading;
    if (msg) {
      msg.textContent = message || '';
      msg.classList.toggle('is-error', Boolean(isError));
    }
  }

  function setFormError(formKey, message) {
    const errEl = el(formKey + '-error');
    if (!errEl) return;
    errEl.hidden = !message;
    errEl.textContent = message || '';
  }

  function clearAllFormErrors() {
    setFormError('quick', '');
    setFormError('settings-m3u', '');
    setFormError('stalker', '');
    setFormError('xtream', '');
  }

  function setLoadingState(loading) {
    isLoadingSource = loading;
    for (const btnId of ['quick-load', 'quick-choose-file', 'settings-m3u-load', 'settings-m3u-file', 'stalker-load', 'xtream-load']) {
      const btn = el(btnId);
      if (btn) btn.disabled = loading;
    }
    if (loading) {
      setStatus(t('live.loading'), false, true);
    }
  }

  function createLogoNode(logoUrl, className) {
    const box = document.createElement('div');
    box.className = className;
    if (logoUrl) {
      const img = document.createElement('img');
      img.loading = 'lazy';
      img.alt = '';
      img.src = logoUrl;
      img.onerror = () => {
        box.innerHTML = TV_ICON_SVG;
      };
      box.append(img);
    } else {
      box.innerHTML = TV_ICON_SVG;
    }
    return box;
  }

  function getProgrammeEntries(channel) {
    if (!catalog?.guide) return [];
    const candidates = [channel.epg, channel.name].filter(Boolean);
    for (const key of candidates) {
      const list = catalog.guide[key];
      if (Array.isArray(list) && list.length) return list;
    }
    return [];
  }

  function getCurrentProgramme(channel, now = Date.now()) {
    const entries = getProgrammeEntries(channel);
    return entries.find(p => p.start <= now && now < p.stop) || null;
  }

  function formatTime(epochMs) {
    try {
      const lang = window.nuvioI18n?.getLang() === 'en' ? 'en-US' : 'da-DK';
      return new Intl.DateTimeFormat(lang, { hour: '2-digit', minute: '2-digit' }).format(new Date(epochMs));
    } catch {
      const d = new Date(epochMs);
      return String(d.getHours()).padStart(2, '0') + ':' + String(d.getMinutes()).padStart(2, '0');
    }
  }

  function switchSubView(viewName) {
    activeSubView = viewName;
    el('main-view').hidden = viewName !== 'main';
    el('settings-view').hidden = viewName !== 'settings';
    el('guide-view').hidden = viewName !== 'guide';
    if (viewName === 'settings') {
      syncSettingsForms();
      setProviderTab(catalog?.sourceType || 'm3u');
    } else if (viewName === 'guide') {
      guidePageOffset = 0;
      renderGuide();
    }
  }

  function setProviderTab(provider) {
    activeProviderTab = ['m3u', 'stalker', 'xtream'].includes(provider) ? provider : 'm3u';
    document.querySelectorAll('.live-provider-tab').forEach(btn => {
      const active = btn.dataset.liveProvider === activeProviderTab;
      btn.classList.toggle('active', active);
      btn.setAttribute('aria-selected', String(active));
    });
    el('panel-m3u').hidden = activeProviderTab !== 'm3u';
    el('panel-stalker').hidden = activeProviderTab !== 'stalker';
    el('panel-xtream').hidden = activeProviderTab !== 'xtream';
  }

  function syncSettingsForms() {
    if (!catalog) return;
    const hasChannels = catalog.channels.length > 0;
    el('url').value = catalog.source?.url || '';
    el('guide').value = catalog.source?.guide || catalog.guideUrl || '';
    el('settings-m3u-url').value = catalog.source?.url || '';
    el('settings-m3u-guide').value = catalog.source?.guide || catalog.guideUrl || '';

    el('stalker-url').value = catalog.stalker?.url || '';
    el('stalker-mac').value = catalog.stalker?.mac || '';
    el('stalker-user').value = catalog.stalker?.user || '';
    el('stalker-pass').value = catalog.stalker?.pass || '';
    el('stalker-guide').value = catalog.stalker?.guide || '';

    el('xtream-url').value = catalog.xtream?.url || '';
    el('xtream-user').value = catalog.xtream?.user || '';
    el('xtream-pass').value = catalog.xtream?.pass || '';
    el('xtream-guide').value = catalog.xtream?.guide || '';

    el('quick-disconnect').hidden = !hasChannels;
    el('settings-m3u-disconnect').hidden = !(hasChannels && catalog.sourceType === 'm3u');
    el('stalker-disconnect').hidden = !(hasChannels && catalog.sourceType === 'stalker');
    el('xtream-disconnect').hidden = !(hasChannels && catalog.sourceType === 'xtream');
  }

  function syncHeaderAndVisibility() {
    if (!catalog) return;
    const hasChannels = catalog.channels.length > 0;
    el('btn-guide').hidden = !hasChannels;
    el('btn-refresh').hidden = !hasChannels;
    el('btn-toggle-source').hidden = !hasChannels;

    const badge = el('source-badge');
    if (badge) {
      badge.hidden = !hasChannels;
      if (hasChannels) {
        const key =
          catalog.sourceType === 'stalker'
            ? 'live.source_stalker'
            : catalog.sourceType === 'xtream'
              ? 'live.source_xtream'
              : 'live.source_m3u';
        badge.textContent = t(key);
      }
    }

    el('quick-card').hidden = !(showQuickSource || !hasChannels);
    el('browser').hidden = !hasChannels;
    el('empty-state').hidden = hasChannels || !el('quick-card').hidden;
    syncSettingsForms();
  }

  function populateGroups() {
    const groupSelect = el('group');
    if (!groupSelect || !catalog) return;
    const prev = groupSelect.value;
    const groups = [...new Set(catalog.channels.map(c => c.group).filter(Boolean))].sort((a, b) =>
      a.localeCompare(b)
    );
    groupSelect.replaceChildren(new Option(t('live.all_categories'), ''));
    for (const g of groups) {
      groupSelect.add(new Option(g, g));
    }
    if (prev && groups.includes(prev)) groupSelect.value = prev;
    groupSelect.dispatchEvent(new CustomEvent('nv-i18n-sync'));
  }

  async function playChannel(channel) {
    if (!catalog || owner !== profileKey() || !channel) return;
    const playbackOwner = owner;

    let resolved = channel;
    if (catalog.sourceType === 'stalker' && channel.stalkerCommand) {
      try {
        setStatus(t('live.loading'), false, true);
        const linkRes = await liveFormats.stalkerCreateLink(
          catalog.stalker,
          catalog.stalker.token,
          channel.stalkerCommand,
          fetchDoc
        );
        if (playbackOwner !== profileKey()) return;
        if (linkRes.token) catalog.stalker.token = linkRes.token;
        resolved = {
          ...channel,
          url: linkRes.url || channel.url,
          headers: linkRes.headers || channel.headers,
        };
      } catch (err) {
        setStatus(String(err?.message || err), true, false);
        return;
      } finally {
        setStatus('', false, false);
      }
    }

    const recentKey = channel.url;
    catalog.recent = [recentKey, ...catalog.recent.filter(u => u !== recentKey)].slice(0, 100);
    catalog.recentChannel = {
      url: channel.url,
      name: channel.name,
      logo: channel.logo || '',
      group: channel.group || '',
      epg: channel.epg || '',
      headers: resolved.headers || channel.headers || null,
      stalkerCommand: channel.stalkerCommand || '',
    };
    await saveCatalog();
    renderRecentCard();
    if (activeFilter === 'recent') renderChannels();

    const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(resolved.url));
    const id = Array.from(new Uint8Array(digest), b => b.toString(16).padStart(2, '0')).join('');
    if (playbackOwner !== profileKey()) return;

    const currentProg = getCurrentProgramme(channel);
    const subtitle = [channel.group, currentProg?.title].filter(Boolean).join(' · ');

    startInAppPlayback({
      url: resolved.url,
      headers: resolved.headers,
      title: channel.name,
      subtitle,
      mediaType: 'channel',
      contentId: 'iptv:' + id,
      poster: channel.logo || '',
    });
  }

  function renderRecentCard() {
    const card = el('recent-card');
    if (!card || !catalog) return;
    const recent = catalog.recentChannel;
    if (!recent || !recent.url) {
      card.hidden = true;
      return;
    }
    const matched = catalog.channels.find(c => c.url === recent.url || (recent.stalkerCommand && c.stalkerCommand === recent.stalkerCommand));
    const display = matched
      ? { ...recent, name: matched.name, logo: matched.logo || recent.logo, group: matched.group || recent.group, epg: matched.epg || recent.epg }
      : recent;

    card.hidden = false;
    const logoBox = el('recent-logo');
    if (logoBox) {
      const nextLogo = createLogoNode(display.logo, 'live-recent-logo');
      nextLogo.id = 'live-recent-logo';
      logoBox.replaceWith(nextLogo);
    }
    el('recent-name').textContent = display.name || '';
    const prog = getCurrentProgramme(display);
    const groupText = [display.group, prog?.title].filter(Boolean).join(' · ');
    el('recent-group-row').hidden = !groupText;
    el('recent-group').textContent = groupText;

    const triggerPlay = () => playChannel(matched || display);
    card.onclick = triggerPlay;
    card.onkeydown = e => {
      if (e.key === 'Enter' || e.key === ' ') {
        e.preventDefault();
        triggerPlay();
      }
    };
  }

  function renderChannels() {
    if (!catalog || owner !== profileKey()) return;
    const term = (el('search').value || '').trim().toLowerCase();
    const group = el('group').value || '';
    const favSet = new Set(catalog.favorites);
    const recentOrder = new Map(catalog.recent.map((url, idx) => [url, idx]));

    el('search-clear').hidden = !term;

    const filtered = catalog.channels.filter(c => {
      if (group && c.group !== group) return false;
      if (term && !c.name.toLowerCase().includes(term) && !(c.group || '').toLowerCase().includes(term)) return false;
      if (activeFilter === 'favorites' && !favSet.has(c.url)) return false;
      if (activeFilter === 'recent' && !recentOrder.has(c.url)) return false;
      return true;
    });

    if (activeFilter === 'recent') {
      filtered.sort((a, b) => recentOrder.get(a.url) - recentOrder.get(b.url));
    }

    el('count').textContent =
      filtered.length === 1
        ? t('live.channel_count_one')
        : t('live.channel_count', { count: filtered.length });

    const listEl = el('list');
    const emptyFilterEl = el('empty-filter');
    const emptyFilterTextEl = el('empty-filter-text');

    if (!filtered.length) {
      listEl.replaceChildren();
      emptyFilterEl.hidden = false;
      emptyFilterTextEl.textContent =
        activeFilter === 'favorites' ? t('live.no_favorites') : t('live.no_channels_found');
      el('more').hidden = true;
      return;
    }

    emptyFilterEl.hidden = true;
    const fragment = document.createDocumentFragment();
    const now = Date.now();

    for (const channel of filtered.slice(0, limit)) {
      const isFav = favSet.has(channel.url);
      const card = document.createElement('div');
      card.className = 'live-channel-card';

      const mainBtn = document.createElement('button');
      mainBtn.type = 'button';
      mainBtn.className = 'live-channel-main';
      mainBtn.setAttribute('aria-label', t('live.play_aria', { name: channel.name }));
      mainBtn.onclick = () => playChannel(channel);

      const logoNode = createLogoNode(channel.logo, 'live-channel-logo');

      const info = document.createElement('div');
      info.className = 'live-channel-info';

      const titleEl = document.createElement('div');
      titleEl.className = 'live-channel-name';
      titleEl.textContent = channel.name;

      const metaEl = document.createElement('div');
      metaEl.className = 'live-channel-meta';
      const programme = getCurrentProgramme(channel, now);
      metaEl.textContent = [channel.group, programme ? `${formatTime(programme.start)} · ${programme.title}` : '']
        .filter(Boolean)
        .join(' · ');

      info.append(titleEl);
      if (metaEl.textContent) info.append(metaEl);

      mainBtn.append(logoNode, info);

      const starBtn = document.createElement('button');
      starBtn.type = 'button';
      starBtn.className = 'live-star-btn' + (isFav ? ' is-fav' : '');
      starBtn.textContent = isFav ? '★' : '☆';
      starBtn.setAttribute('aria-label', t('live.favorite_aria', { name: channel.name }));
      starBtn.setAttribute('aria-pressed', String(isFav));
      starBtn.onclick = e => {
        e.stopPropagation();
        catalog.favorites = isFav
          ? catalog.favorites.filter(u => u !== channel.url)
          : [...catalog.favorites, channel.url];
        saveCatalog();
        renderChannels();
      };

      const playBadge = document.createElement('button');
      playBadge.type = 'button';
      playBadge.className = 'live-play-circle';
      playBadge.innerHTML = PLAY_ICON_SVG;
      playBadge.setAttribute('aria-label', t('live.play_aria', { name: channel.name }));
      playBadge.onclick = () => playChannel(channel);

      card.append(mainBtn, starBtn, playBadge);
      fragment.append(card);
    }

    listEl.replaceChildren(fragment);
    el('more').hidden = filtered.length <= limit;
  }

  function renderGuide() {
    if (!catalog) return;
    const favSet = new Set(catalog.favorites);
    const favChannels = catalog.channels.filter(c => favSet.has(c.url));
    const now = Date.now();
    const hourFloor = Math.floor(now / 3600000) * 3600000;
    const pageStart = hourFloor + guidePageOffset * GUIDE_PAGE_MS;
    const pageEnd = pageStart + GUIDE_PAGE_MS;

    let maxStop = hourFloor + GUIDE_PAGE_MS;
    for (const c of favChannels) {
      for (const p of getProgrammeEntries(c)) {
        if (p.stop > maxStop) maxStop = p.stop;
      }
    }
    const maxOffset = Math.max(0, Math.floor((maxStop - hourFloor - 1) / GUIDE_PAGE_MS));
    if (guidePageOffset > maxOffset) guidePageOffset = maxOffset;

    el('guide-window-label').textContent =
      guidePageOffset === 0
        ? t('live.guide_next_24h')
        : t('live.guide_hour_range', { start: guidePageOffset * 24, end: (guidePageOffset + 1) * 24 });
    el('guide-fav-count').textContent =
      favChannels.length === 1
        ? t('live.guide_fav_count_one')
        : t('live.guide_fav_count', { count: favChannels.length });

    el('guide-earlier').disabled = guidePageOffset <= 0;
    el('guide-now').disabled = guidePageOffset === 0;
    el('guide-later').disabled = guidePageOffset >= maxOffset;

    const timeline = el('guide-timeline');
    const emptyEl = el('guide-empty');

    if (!favChannels.length) {
      timeline.replaceChildren();
      emptyEl.hidden = false;
      return;
    }

    emptyEl.hidden = true;
    const frag = document.createDocumentFragment();

    for (const channel of favChannels) {
      const row = document.createElement('div');
      row.className = 'live-guide-channel';

      const head = document.createElement('div');
      head.className = 'live-guide-channel-head';

      const left = document.createElement('div');
      left.className = 'live-guide-channel-id';
      const logo = createLogoNode(channel.logo, 'live-channel-logo');
      const nameWrap = document.createElement('div');
      const title = document.createElement('strong');
      title.textContent = channel.name;
      nameWrap.append(title);
      if (channel.group) {
        const grp = document.createElement('div');
        grp.className = 'live-channel-meta';
        grp.textContent = channel.group;
        nameWrap.append(grp);
      }
      left.append(logo, nameWrap);

      const watchBtn = document.createElement('button');
      watchBtn.type = 'button';
      watchBtn.className = 'live-continue-pill';
      watchBtn.innerHTML = PLAY_ICON_SVG + '<span>' + t('live.guide_watch_live') + '</span>';
      watchBtn.onclick = () => playChannel(channel);

      head.append(left, watchBtn);
      row.append(head);

      const programmes = getProgrammeEntries(channel).filter(p => p.stop > pageStart && p.start < pageEnd);
      const progList = document.createElement('div');
      progList.className = 'live-guide-programmes';

      if (!programmes.length) {
        const none = document.createElement('div');
        none.className = 'live-guide-empty-prog';
        none.textContent = t('live.guide_no_programmes');
        progList.append(none);
      } else {
        for (const p of programmes.slice(0, 18)) {
          const isLive = p.start <= now && now < p.stop;
          const item = document.createElement('button');
          item.type = 'button';
          item.className = 'live-guide-prog' + (isLive ? ' is-live' : '');
          item.onclick = () => playChannel(channel);

          const top = document.createElement('div');
          top.className = 'live-guide-prog-top';
          const time = document.createElement('span');
          time.className = 'live-guide-prog-time';
          time.textContent = `${formatTime(p.start)} – ${formatTime(p.stop)}`;
          top.append(time);

          if (isLive) {
            const liveBadge = document.createElement('span');
            liveBadge.className = 'live-guide-badge';
            liveBadge.textContent = t('live.guide_live_now');
            top.append(liveBadge);
          }

          const pTitle = document.createElement('div');
          pTitle.className = 'live-guide-prog-title';
          pTitle.textContent = p.title || channel.name;

          item.append(top, pTitle);
          if (p.subtitle || p.desc) {
            const pDesc = document.createElement('div');
            pDesc.className = 'live-guide-prog-desc';
            pDesc.textContent = p.subtitle || p.desc;
            item.append(pDesc);
          }
          progList.append(item);
        }
      }

      row.append(progList);
      frag.append(row);
    }

    timeline.replaceChildren(frag);
  }

  async function commitLoadedCatalog({ sourceType, sourcePatch, stalkerPatch, xtreamPatch, localText, localFileName, channels, guideUrl, errorFormKey }) {
    if (!channels || !channels.length) {
      throw Error(t('live.err_no_channels'));
    }
    const next = {
      ...catalog,
      sourceType,
      source: sourcePatch ? { ...catalog.source, ...sourcePatch } : catalog.source,
      stalker: stalkerPatch ? { ...catalog.stalker, ...stalkerPatch } : catalog.stalker,
      xtream: xtreamPatch ? { ...catalog.xtream, ...xtreamPatch } : catalog.xtream,
      localPlaylistText: localText !== undefined ? localText : (sourceType === 'm3u' ? catalog.localPlaylistText : ''),
      localFileName: localFileName !== undefined ? localFileName : (sourceType === 'm3u' ? catalog.localFileName : ''),
      channels,
      guideUrl: guideUrl || '',
      guide: {},
    };

    const currentOwner = owner;
    await storage(currentOwner, next);
    if (currentOwner !== profileKey()) return;

    catalog = next;
    showQuickSource = false;
    limit = PAGE_SIZE;
    clearAllFormErrors();
    if (errorFormKey) setFormError(errorFormKey, '');
    populateGroups();
    syncHeaderAndVisibility();
    renderRecentCard();
    renderChannels();
    switchSubView('main');
    setStatus(t('live.status_loaded', { count: channels.length }), false, false);

    if (guideUrl) {
      try {
        const doc = await fetchDoc(guideUrl);
        const guide = liveFormats.programmes(doc.body);
        if (owner === profileKey() && catalog === next) {
          catalog.guide = guide;
          await saveCatalog();
          renderRecentCard();
          renderChannels();
          if (activeSubView === 'guide') renderGuide();
        }
      } catch {
        if (owner === profileKey() && catalog === next) {
          setStatus(
            t('live.status_loaded', { count: channels.length }) + ' · ' + t('live.err_guide_unavailable'),
            false,
            false
          );
        }
      }
    }
  }

  async function loadM3uUrl(urlValue, guideValue, errorFormKey) {
    const key = owner;
    const run = ++generation;
    const active = () => key === profileKey() && run === generation;
    const url = String(urlValue || '').trim();
    const customGuide = String(guideValue || '').trim();

    clearAllFormErrors();
    if (!/^https?:\/\//i.test(url)) {
      const msg = t('live.err_invalid_url');
      setFormError(errorFormKey, msg);
      return;
    }

    setLoadingState(true);
    try {
      const doc = await fetchDoc(url);
      const parsed = await parsePlaylist(doc.body, doc.url);
      if (!active()) return;
      await commitLoadedCatalog({
        sourceType: 'm3u',
        sourcePatch: { type: 'url', url, guide: customGuide },
        localText: '',
        localFileName: '',
        channels: parsed.channels,
        guideUrl: customGuide || parsed.guide,
        errorFormKey,
      });
    } catch (err) {
      if (active()) {
        const msg = err instanceof SyntaxError ? t('live.err_invalid_response') : String(err?.message || err);
        setFormError(errorFormKey, msg);
        setStatus('', false, false);
      }
    } finally {
      if (active()) setLoadingState(false);
    }
  }

  async function loadM3uLocalFile(file, guideValue, errorFormKey) {
    const key = owner;
    const run = ++generation;
    const active = () => key === profileKey() && run === generation;
    const customGuide = String(guideValue || '').trim();

    clearAllFormErrors();
    if (!file) {
      setFormError(errorFormKey, t('live.err_select_file'));
      return;
    }

    setLoadingState(true);
    try {
      const text = await file.text();
      const parsed = await parsePlaylist(text, '');
      if (!active()) return;
      await commitLoadedCatalog({
        sourceType: 'm3u',
        sourcePatch: { type: 'file', url: '', guide: customGuide },
        localText: text,
        localFileName: file.name || 'playlist.m3u',
        channels: parsed.channels,
        guideUrl: customGuide || parsed.guide,
        errorFormKey,
      });
    } catch (err) {
      if (active()) {
        const msg = String(err?.message || err);
        setFormError(errorFormKey, msg);
        setStatus('', false, false);
      }
    } finally {
      if (active()) setLoadingState(false);
    }
  }

  async function loadStalkerSource(raw, errorFormKey) {
    const key = owner;
    const run = ++generation;
    const active = () => key === profileKey() && run === generation;

    clearAllFormErrors();
    const norm = liveFormats.normalizeStalker(raw);
    if (!/^https?:\/\//i.test(norm.url) || !norm.mac) {
      setFormError(errorFormKey, t('live.err_stalker_fields'));
      return;
    }

    setLoadingState(true);
    try {
      const result = await liveFormats.stalkerLoad(norm, fetchDoc);
      if (!active()) return;
      const customGuide = String(raw.guide || '').trim();
      await commitLoadedCatalog({
        sourceType: 'stalker',
        stalkerPatch: { ...result.settings, token: result.token, guide: customGuide },
        channels: result.channels,
        guideUrl: customGuide || result.guide,
        errorFormKey,
      });
    } catch (err) {
      if (active()) {
        const msg = err instanceof SyntaxError ? t('live.err_invalid_response') : String(err?.message || err);
        setFormError(errorFormKey, msg);
        setStatus('', false, false);
      }
    } finally {
      if (active()) setLoadingState(false);
    }
  }

  async function loadXtreamSource(raw, errorFormKey) {
    const key = owner;
    const run = ++generation;
    const active = () => key === profileKey() && run === generation;

    clearAllFormErrors();
    const source = {
      url: String(raw.url || '').trim(),
      user: String(raw.user || '').trim(),
      pass: String(raw.pass || '').trim(),
      guide: String(raw.guide || '').trim(),
    };
    if (!/^https?:\/\//i.test(source.url) || !source.user || !source.pass) {
      setFormError(errorFormKey, t('live.err_xtream_fields'));
      return;
    }

    setLoadingState(true);
    try {
      const result = await liveFormats.xtream(source, fetchDoc);
      if (!active()) return;
      await commitLoadedCatalog({
        sourceType: 'xtream',
        xtreamPatch: source,
        channels: result.channels,
        guideUrl: source.guide || result.guide,
        errorFormKey,
      });
    } catch (err) {
      if (active()) {
        const msg = err instanceof SyntaxError ? t('live.err_invalid_response') : String(err?.message || err);
        setFormError(errorFormKey, msg);
        setStatus('', false, false);
      }
    } finally {
      if (active()) setLoadingState(false);
    }
  }

  async function refreshCurrentSource() {
    if (!catalog || isLoadingSource) return;
    if (catalog.sourceType === 'xtream' && catalog.xtream?.url) {
      await loadXtreamSource(catalog.xtream, 'xtream');
    } else if (catalog.sourceType === 'stalker' && catalog.stalker?.url) {
      await loadStalkerSource(catalog.stalker, 'stalker');
    } else if (catalog.source?.type === 'file' && catalog.localPlaylistText) {
      const key = owner;
      const run = ++generation;
      setLoadingState(true);
      try {
        const parsed = await parsePlaylist(catalog.localPlaylistText, '');
        if (key !== profileKey() || run !== generation) return;
        await commitLoadedCatalog({
          sourceType: 'm3u',
          channels: parsed.channels,
          guideUrl: catalog.source?.guide || parsed.guide,
        });
      } catch (err) {
        setStatus(String(err?.message || err), true, false);
      } finally {
        setLoadingState(false);
      }
    } else if (catalog.source?.url) {
      await loadM3uUrl(catalog.source.url, catalog.source.guide, 'quick');
    }
  }

  async function disconnectCurrentPlaylist() {
    if (!catalog || owner !== profileKey()) return;
    catalog.channels = [];
    catalog.guide = {};
    catalog.guideUrl = '';
    catalog.source = { type: 'url', url: '', guide: '' };
    catalog.localPlaylistText = '';
    catalog.localFileName = '';
    catalog.sourceType = 'm3u';
    if (catalog.stalker) catalog.stalker.token = '';
    showQuickSource = true;
    clearAllFormErrors();
    await saveCatalog();
    populateGroups();
    syncHeaderAndVisibility();
    renderRecentCard();
    renderChannels();
    switchSubView('main');
    setStatus(t('live.status_disconnected'), false, false);
  }

  // --- Event bindings ---
  el('btn-settings').onclick = () => switchSubView('settings');
  el('settings-back').onclick = () => switchSubView('main');
  el('btn-guide').onclick = () => switchSubView('guide');
  el('guide-back').onclick = () => switchSubView('main');
  el('btn-refresh').onclick = () => refreshCurrentSource();
  el('btn-toggle-source').onclick = () => {
    showQuickSource = !showQuickSource;
    syncHeaderAndVisibility();
  };
  el('empty-open-settings').onclick = () => switchSubView('settings');

  document.querySelectorAll('.live-provider-tab').forEach(btn => {
    btn.addEventListener('click', () => {
      clearAllFormErrors();
      setProviderTab(btn.dataset.liveProvider);
    });
  });

  // Quick M3U form
  el('quick-form').onsubmit = e => {
    e.preventDefault();
    loadM3uUrl(el('url').value, el('guide').value, 'quick');
  };
  el('quick-choose-file').onclick = () => {
    el('file').dataset.targetForm = 'quick';
    el('file').click();
  };
  el('quick-disconnect').onclick = disconnectCurrentPlaylist;

  // Settings M3U form
  el('m3u-settings-form').onsubmit = e => {
    e.preventDefault();
    loadM3uUrl(el('settings-m3u-url').value, el('settings-m3u-guide').value, 'settings-m3u');
  };
  el('settings-m3u-file').onclick = () => {
    el('file').dataset.targetForm = 'settings-m3u';
    el('file').click();
  };
  el('settings-m3u-disconnect').onclick = disconnectCurrentPlaylist;

  el('file').onchange = () => {
    const file = el('file').files[0];
    const formKey = el('file').dataset.targetForm || 'quick';
    const guideVal = formKey === 'settings-m3u' ? el('settings-m3u-guide').value : el('guide').value;
    el('file').value = '';
    if (file) loadM3uLocalFile(file, guideVal, formKey);
  };

  // Stalker Portal form
  el('stalker-form').onsubmit = e => {
    e.preventDefault();
    loadStalkerSource(
      {
        url: el('stalker-url').value,
        mac: el('stalker-mac').value,
        user: el('stalker-user').value,
        pass: el('stalker-pass').value,
        guide: el('stalker-guide').value,
      },
      'stalker'
    );
  };
  el('stalker-disconnect').onclick = disconnectCurrentPlaylist;

  // Xtream form
  el('xtream-form').onsubmit = e => {
    e.preventDefault();
    loadXtreamSource(
      {
        url: el('xtream-url').value,
        user: el('xtream-user').value,
        pass: el('xtream-pass').value,
        guide: el('xtream-guide').value,
      },
      'xtream'
    );
  };
  el('xtream-disconnect').onclick = disconnectCurrentPlaylist;

  // Filters & search
  document.querySelectorAll('[data-live-filter]').forEach(btn => {
    btn.addEventListener('click', () => {
      activeFilter = btn.dataset.liveFilter || 'all';
      document.querySelectorAll('[data-live-filter]').forEach(b => b.classList.toggle('active', b === btn));
      limit = PAGE_SIZE;
      renderChannels();
    });
  });

  el('search').oninput = () => {
    limit = PAGE_SIZE;
    renderChannels();
  };
  el('search-clear').onclick = () => {
    el('search').value = '';
    limit = PAGE_SIZE;
    renderChannels();
  };
  el('group').onchange = () => {
    limit = PAGE_SIZE;
    renderChannels();
  };
  el('more').onclick = () => {
    limit += PAGE_SIZE;
    renderChannels();
  };

  // Guide navigation
  el('guide-earlier').onclick = () => {
    if (guidePageOffset > 0) {
      guidePageOffset -= 1;
      renderGuide();
    }
  };
  el('guide-now').onclick = () => {
    guidePageOffset = 0;
    renderGuide();
  };
  el('guide-later').onclick = () => {
    guidePageOffset += 1;
    renderGuide();
  };

  // Re-render dynamic localized labels on language switch
  if (window.nuvioI18n) {
    window.nuvioI18n.onChange(() => {
      if (!catalog) return;
      populateGroups();
      syncHeaderAndVisibility();
      renderRecentCard();
      renderChannels();
      if (activeSubView === 'guide') renderGuide();
    });
  }

  // Periodic EPG current-programme refresh
  setInterval(() => {
    if (typeof activeTabName === 'function' && activeTabName() === 'live' && catalog) {
      renderRecentCard();
      renderChannels();
      if (activeSubView === 'guide') renderGuide();
    }
  }, 60000);

  window.openLiveTv = async () => {
    const key = profileKey();
    const run = ++generation;
    owner = key;
    catalog = null;
    limit = PAGE_SIZE;
    activeFilter = 'all';
    document.querySelectorAll('[data-live-filter]').forEach(b => b.classList.toggle('active', b.dataset.liveFilter === 'all'));
    el('search').value = '';
    el('list').replaceChildren();
    el('more').hidden = true;
    clearAllFormErrors();
    setStatus('', false, false);
    switchSubView('main');

    try {
      const saved = await storage(key);
      if (run !== generation || key !== profileKey()) return;
      catalog = normalizeCatalog(saved);
      showQuickSource = catalog.channels.length === 0;
      populateGroups();
      syncHeaderAndVisibility();
      renderRecentCard();
      renderChannels();
    } catch {
      if (run === generation && key === profileKey()) {
        catalog = defaultCatalog();
        showQuickSource = true;
        syncHeaderAndVisibility();
        setStatus(t('live.err_open_db'), true, false);
      }
    }
  };
})();
