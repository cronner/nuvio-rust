// Home "Collections": custom groups of catalogs shown as folders, with covers and hover GIFs.
let homeCollections = [];
let homeCollectionsRequest = 0;
let collectionFolderRequest = 0;
let collectionsAddons = [];
let accountCollections = [];
let localCollections = [];
const LOCAL_COLLECTIONS_KEY = 'nuvio.collections.local';

function folderSources(folder) {
  return Array.isArray(folder.sources) && folder.sources.length
    ? folder.sources
    : Array.isArray(folder.catalogSources) ? folder.catalogSources : [];
}

// Resolve as fontes da pasta em fontes executáveis. Aceita `addon` e `tmdb`
// (TmdbCollectionSourceType do NuvioMobile) e devolve, em `resolved.issues`, o
// motivo de cada fonte que não pôde ser usada — antes isso sumia em silêncio e a
// pasta "não abria".
function resolveCollectionSources(folder, addons) {
  const resolved = [];
  const issues = [];
  for (const source of folderSources(folder)) {
    const provider = String(source.provider || 'addon').toLowerCase();

    if (provider === 'tmdb') {
      const tmdbSourceType = String(source.tmdbSourceType || source.tmdb_source_type || 'DISCOVER').toUpperCase();
      const mediaRaw = String(source.mediaType || source.media_type || source.type || 'movie').toLowerCase();
      const mediaType = mediaRaw === 'tv' || mediaRaw === 'series' ? 'series' : 'movie';
      const tmdbId = source.tmdbId ?? source.tmdb_id ?? null;
      const key = `tmdb:${tmdbSourceType}:${tmdbId || ''}:${mediaType}`;
      if (resolved.some((item) => item.key === key)) continue;
      resolved.push({
        key,
        provider: 'tmdb',
        addonName: 'TMDB',
        tmdbSourceType,
        tmdbId,
        mediaType,
        sortBy: source.sortBy || source.sort_by || 'popularity.desc',
        withGenres: source.withGenres || source.with_genres
          || (Array.isArray(source.genres) ? source.genres.join(',') : source.genres) || null,
        year: source.year || null,
        genre: null,
        skip: 0,
        hasMore: false,
      });
      continue;
    }

    if (provider === 'trakt') {
      issues.push('Trakt is not supported in folders yet');
      continue;
    }

    const addon = (addons || []).find((candidate) => candidate.enabled
      && (candidate.manifest?.id === source.addonId || candidate.manifest_url === source.addonId));
    const catalog = addon?.manifest?.catalogs?.find(
      (candidate) => candidate.id === source.catalogId && (!source.type || candidate.type === source.type)
    );
    if (!addon) {
      issues.push(`addon ${source.addonId || 'unknown'} is not active`);
      continue;
    }
    if (!catalog) {
      issues.push(`catalog ${source.catalogId || '?'} does not exist in ${addon.manifest?.name || 'addon'}`);
      continue;
    }
    const genre = source.genre && String(source.genre).toLowerCase() !== 'none' ? String(source.genre).trim() : null;
    const key = `${addon.manifest.id}:${catalog.type}:${catalog.id}:${genre || ''}`;
    if (resolved.some((item) => item.key === key)) continue;
    resolved.push({
      key,
      provider: 'addon',
      addonName: addon.manifest.name,
      manifestUrl: addon.manifest_url,
      mediaType: catalog.type,
      catalogId: catalog.id,
      catalogName: catalog.name || catalog.id,
      genre,
      skip: 0,
      hasMore: false,
    });
  }
  resolved.issues = issues;
  return resolved;
}

function collectionSourcePayload(source) {
  return {
    tmdbSourceType: source.tmdbSourceType,
    tmdbId: source.tmdbId,
    mediaType: source.mediaType,
    sortBy: source.sortBy,
    withGenres: source.withGenres,
    year: source.year,
  };
}

function fetchCollectionSourcePage(source, skip) {
  if (source.provider === 'tmdb') {
    return invoke('tmdb_folder_items', { source: collectionSourcePayload(source), skip });
  }
  return invoke('load_catalog_page', {
    manifestUrl: source.manifestUrl,
    mediaType: source.mediaType,
    catalogId: source.catalogId,
    skip,
    genre: source.genre,
    search: null,
  });
}

function renderCollectionFolderHeader(collection, folder, sources, issues) {
  const header = document.querySelector('#tab-catalog .catalog-top-bar');
  if (!header) return;
  const cover = folder.coverImageUrl || folder.heroBackdropUrl || '';
  if (cover) {
    header.style.setProperty('--catalog-cover-url', `url("${String(cover).replace(/"/g, '%22')}")`);
    header.classList.add('has-cover');
  } else {
    header.classList.remove('has-cover');
    header.style.removeProperty('--catalog-cover-url');
  }
  const sub = document.getElementById('catalog-page-sub');
  if (sub) {
    const chips = [
      ...sources.map((source) => `<span class="catalog-source-chip">${esc(source.addonName || 'Addon')}</span>`),
      ...issues.map((issue) => `<span class="catalog-source-chip is-warning" title="${esc(issue)}">${esc(issue)}</span>`),
    ].join('');
    const desc = folder.description ? `<span class="catalog-folder-desc">${esc(folder.description)}</span>` : '';
    sub.innerHTML = `<span class="catalog-folder-collection">${esc(collection.title || 'Collection')}</span>${chips ? `<span class="catalog-source-chips">${chips}</span>` : ''}${desc}`;
  }
}

function collectionTileShape(folder) {
  // NuvioMobile: tileShape default é "poster"; aceita também portrait/landscape/square.
  const shape = String(folder.tileShape || folder.tile_shape || 'poster').toUpperCase();
  if (shape === 'POSTER' || shape === 'PORTRAIT') return 'portrait';
  if (shape === 'SQUARE') return 'square';
  return 'landscape';
}

// No NuvioMobile o GIF da pasta é a própria imagem do card e anima quando o card
// está visível (o Coil toca GIF/WebP animado; aqui usamos <img>/<video>).
let collectionGifObserver = null;
const activeCollectionGifs = new Set();

function disposeCollectionMediaEl(el) {
  if (!el) return;
  if (el.tagName === 'VIDEO') {
    try { el.pause(); } catch {}
    el.removeAttribute('src');
    try { el.load(); } catch {}
  } else {
    el.removeAttribute('src');
    el.src = '';
  }
  el.remove();
}

function stopAllCollectionGifs() {
  Array.from(activeCollectionGifs).forEach((entry) => {
    entry.stop(true);
  });
  activeCollectionGifs.clear();
}

function collectionGifObserverInstance() {
  if (typeof IntersectionObserver !== 'function') return null;
  if (!collectionGifObserver) {
    collectionGifObserver = new IntersectionObserver((entries) => {
      for (const entry of entries) {
        const tile = entry.target;
        if (entry.isIntersecting) tile.__startCollectionGif?.();
        else tile.__stopCollectionGif?.(true);
      }
    }, { threshold: 0.35 });
  }
  return collectionGifObserver;
}

function stopCollectionGifObservers() {
  stopAllCollectionGifs();
  if (!collectionGifObserver) return;
  collectionGifObserver.disconnect();
  collectionGifObserver = null;
}

function prefersReducedMotion() {
  return Boolean(window.matchMedia?.('(prefers-reduced-motion: reduce)')?.matches);
}

function optimizeCollectionImage(url, shape) {
  const clean = String(url || '').trim();
  if (!clean) return '';
  if (typeof optimizeBackdropUrl === 'function') {
    return optimizeBackdropUrl(clean, shape === 'portrait' ? 500 : 780);
  }
  return clean;
}

function collectionGifMedia(url) {
  const clean = String(url || '').trim();
  if (!clean) return null;
  const videoUrl = /\.gifv($|\?)/i.test(clean)
    ? clean.replace(/\.gifv($|\?)/i, '.mp4$1')
    : /\.(mp4|webm|m4v)($|\?)/i.test(clean) ? clean : '';
  if (videoUrl) {
    const video = document.createElement('video');
    video.muted = true;
    video.loop = true;
    video.playsInline = true;
    video.preload = 'metadata';
    video.src = videoUrl;
    return video;
  }
  const image = document.createElement('img');
  image.src = clean;
  image.alt = '';
  image.loading = 'lazy';
  image.decoding = 'async';
  return image;
}

function createCollectionTile(collection, folder, addons) {
  const tile = document.createElement('button');
  tile.type = 'button';
  tile.className = 'collection-folder';
  const shape = collectionTileShape(folder);
  tile.dataset.shape = shape;
  tile.title = folder.title || collection.title || '';

  const rawCoverUrl = folder.coverImageUrl || folder.heroBackdropUrl || '';
  const coverUrl = optimizeCollectionImage(rawCoverUrl, shape);
  // The provided custom covers already contain the logo; only overlay a logo
  // when the folder has no cover of its own.
  const logoUrl = coverUrl ? '' : (typeof optimizePosterUrl === 'function' ? optimizePosterUrl(folder.titleLogoUrl || '', 342) : (folder.titleLogoUrl || ''));
  const showTitle = !folder.hideTitle && !logoUrl;
  const gifAllowed = folder.focusGifEnabled !== false && folder.mobileFocusGifEnabled !== false && !prefersReducedMotion();
  const gifUrl = gifAllowed ? String(folder.focusGifUrl || '').trim() : '';

  const placeholder = () => {
    const fallback = document.createElement('span');
    fallback.className = 'collection-folder-placeholder';
    fallback.textContent = folder.coverEmoji || folder.title || collection.title || 'Collection';
    tile.prepend(fallback);
  };

  if (coverUrl) {
    const cover = document.createElement('img');
    cover.className = 'collection-folder-media';
    cover.src = coverUrl;
    cover.alt = '';
    cover.loading = 'lazy';
    cover.decoding = 'async';
    cover.draggable = false;
    // Crossfade do Coil no NuvioMobile: a capa entra suave em vez de aparecer seca.
    const revealCover = () => cover.classList.add('is-loaded');
    cover.addEventListener('load', revealCover, { once: true });
    if (cover.complete && cover.naturalWidth) revealCover();
    cover.addEventListener('error', () => {
      cover.remove();
      placeholder();
    }, { once: true });
    tile.append(cover);
  } else {
    placeholder();
  }

  const shade = document.createElement('span');
  shade.className = 'collection-folder-shade';
  tile.append(shade);

  if (logoUrl) {
    const logo = document.createElement('img');
    logo.className = 'collection-folder-logo';
    logo.src = logoUrl;
    logo.alt = folder.title || '';
    logo.loading = 'lazy';
    logo.decoding = 'async';
    logo.draggable = false;
    logo.addEventListener('error', () => {
      logo.remove();
      if (folder.hideTitle) return;
      const text = document.createElement('span');
      text.className = 'collection-folder-title';
      text.textContent = folder.title || '';
      tile.append(text);
    }, { once: true });
    tile.append(logo);
  } else if (showTitle) {
    const title = document.createElement('span');
    title.className = 'collection-folder-title';
    title.textContent = folder.title || '';
    tile.append(title);
  }

  if (gifUrl) {
    let gif = null;
    let dwellTimer = 0;
    let disposeTimer = 0;

    const unloadGif = () => {
      if (disposeTimer) {
        clearTimeout(disposeTimer);
        disposeTimer = 0;
      }
      if (gif) {
        disposeCollectionMediaEl(gif);
        gif = null;
      }
      activeCollectionGifs.delete(gifEntry);
    };

    const stop = (immediate = false) => {
      if (dwellTimer) {
        clearTimeout(dwellTimer);
        dwellTimer = 0;
      }
      if (!gif) {
        activeCollectionGifs.delete(gifEntry);
        return;
      }
      if (gif.tagName === 'VIDEO') {
        try { gif.pause(); } catch {}
      }
      gif.classList.remove('is-active');
      if (immediate) {
        unloadGif();
      } else if (!disposeTimer) {
        // Desanexa e zera o bitmap após o fade-out para não acumular dezenas de GIFs decodificados em RAM.
        disposeTimer = setTimeout(unloadGif, 220);
      }
    };

    const gifEntry = { stop };

    const mountAndPlay = () => {
      if (typeof activeTabName === 'function' && activeTabName() !== 'home') return;
      if (typeof playerActive !== 'undefined' && playerActive) return;
      if (!tile.isConnected) return;
      if (disposeTimer) {
        clearTimeout(disposeTimer);
        disposeTimer = 0;
      }
      const maxActive = typeof isMobileLayout === 'function' && isMobileLayout() ? 2 : 1;
      while (activeCollectionGifs.size >= maxActive) {
        const oldest = activeCollectionGifs.values().next().value;
        if (!oldest || oldest === gifEntry) break;
        oldest.stop(true);
      }
      if (!gif) {
        gif = collectionGifMedia(gifUrl);
        if (!gif) return;
        gif.className = 'collection-folder-gif';
        gif.addEventListener('load', () => gif?.classList.add('is-loaded'), { once: true });
        tile.insertBefore(gif, shade);
      }
      activeCollectionGifs.add(gifEntry);
      if (gif.tagName === 'VIDEO') gif.play().catch(() => {});
      gif.classList.add('is-active');
    };

    const start = () => {
      if (dwellTimer) clearTimeout(dwellTimer);
      if (typeof isMobileLayout === 'function' && isMobileLayout()) {
        mountAndPlay();
      } else {
        // Pequeno debounce ao passar o mouse evita baixar e decodificar vários GIFs pesados de passagem.
        dwellTimer = setTimeout(() => {
          dwellTimer = 0;
          mountAndPlay();
        }, 140);
      }
    };

    tile.__startCollectionGif = start;
    tile.__stopCollectionGif = stop;

    const observer = typeof isMobileLayout === 'function' && isMobileLayout() && !prefersReducedMotion()
      ? collectionGifObserverInstance()
      : null;
    if (observer) {
      // Celular: anima sozinho quando o card está na tela, descarregando ao sair da viewport.
      observer.observe(tile);
    } else {
      tile.addEventListener('pointerenter', start);
      tile.addEventListener('focus', start);
      tile.addEventListener('pointerleave', () => stop(false));
      tile.addEventListener('blur', () => stop(false));
    }
  }

  tile.addEventListener('click', () => {
    if (tile.closest('.shelf-row')?.dataset.suppressClick) return;
    openCollectionFolder(collection, folder, addons || collectionsAddons);
  });
  return tile;
}

function renderHomeCollections() {
  const container = document.getElementById('home-collections-container');
  if (!container) return;
  stopCollectionGifObservers();
  if (typeof releaseElementImages === 'function') releaseElementImages(container);
  else container.replaceChildren();
  const collections = homeCollections.filter(
    (collection) => collection && Array.isArray(collection.folders) && collection.folders.length
  );
  if (!collections.length) {
    container.classList.add('hidden');
    return;
  }
  container.classList.remove('hidden');

  const ordered = [...collections].sort(
    (a, b) => Number(Boolean(b.pinToTop)) - Number(Boolean(a.pinToTop))
  );
  for (const collection of ordered) {
    const section = document.createElement('section');
    section.className = 'collection-section';
    const header = document.createElement('div');
    header.className = 'shelf-header';
    const heading = document.createElement('div');
    heading.className = 'shelf-title-btn collection-title';
    heading.textContent = collection.title || 'Collection';
    header.append(heading);
    section.append(header);

    const row = document.createElement('div');
    row.className = 'shelf-row collection-row';
    if (collection.focusGlowEnabled !== false) row.classList.add('has-glow');
    for (const folder of collection.folders) {
      if (!folder) continue;
      row.append(createCollectionTile(collection, folder, collectionsAddons));
    }
    section.append(row);
    container.append(section);
    wireHorizontalShelfDrag(section);
  }
}

function loadLocalCollections() {
  try {
    const raw = localStorage.getItem(LOCAL_COLLECTIONS_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    const list = Array.isArray(parsed) ? parsed : parsed && typeof parsed === 'object' ? [parsed] : [];
    return list.filter((item) => item && typeof item === 'object');
  } catch {
    return [];
  }
}

function mergeCollections(account, local) {
  const merged = Array.isArray(account) ? [...account] : [];
  const seenIds = new Set(merged.map((item) => item?.id).filter(Boolean));
  const seenTitles = new Set(merged.map((item) => String(item?.title || '').trim().toLowerCase()).filter(Boolean));
  for (const collection of local) {
    if (collection?.id && seenIds.has(collection.id)) continue;
    const title = String(collection?.title || '').trim().toLowerCase();
    if (title && seenTitles.has(title)) continue;
    merged.push(collection);
    if (collection?.id) seenIds.add(collection.id);
    if (title) seenTitles.add(title);
  }
  return merged;
}

function syncCollectionsEditor() {
  const area = document.getElementById('collections-json');
  if (area && document.activeElement !== area) {
    try {
      const localRaw = localStorage.getItem(LOCAL_COLLECTIONS_KEY) || '';
      area.value = localRaw || (accountCollections.length ? JSON.stringify(accountCollections, null, 2) : '');
    } catch {}
  }
  const count = document.getElementById('collections-account-count');
  if (count) {
    count.textContent = `${accountCollections.length} in the Nuvio account • ${localCollections.length} local`;
  }
  const listEl = document.getElementById('collections-account-list');
  if (listEl) {
    if (!accountCollections.length) {
      listEl.innerHTML = '';
    } else {
      listEl.innerHTML = accountCollections.map((col) => {
        const folderCount = Array.isArray(col?.folders) ? col.folders.length : 0;
        return `\r\n          <div class="nv-row">\r\n            <span class="nv-copy">\r\n              <span class="nv-title">${esc(col?.title || 'Collection')}</span>\r\n              <span class="nv-desc">${folderCount} folder${folderCount === 1 ? '' : 's'} • synced via Nuvio account</span>\r\n            </span>\r\n          </div>\r\n        `;
      }).join('');
    }
  }
}

async function refreshHomeCollections() {
  const container = document.getElementById('home-collections-container');
  if (!container) return;
  const request = ++homeCollectionsRequest;
  const [accountResult, addonsResult] = await Promise.allSettled([
    invoke('pull_account_collections'),
    invoke('list_addons'),
  ]);
  if (request !== homeCollectionsRequest) return;
  accountCollections = accountResult.status === 'fulfilled' && Array.isArray(accountResult.value)
    ? accountResult.value : [];
  collectionsAddons = addonsResult.status === 'fulfilled' && Array.isArray(addonsResult.value)
    ? addonsResult.value : [];
  localCollections = loadLocalCollections();
  homeCollections = mergeCollections(accountCollections, localCollections);
  renderHomeCollections();
  syncCollectionsEditor();
}

function clearHomeCollections() {
  ++homeCollectionsRequest;
  ++collectionFolderRequest;
  stopCollectionGifObservers();
  accountCollections = [];
  homeCollections = [];
  const container = document.getElementById('home-collections-container');
  if (container) {
    if (typeof releaseElementImages === 'function') releaseElementImages(container);
    else container.replaceChildren();
    container.classList.add('hidden');
  }
}

async function openCollectionFolder(collection, folder, addons) {
  const sources = resolveCollectionSources(folder, addons);
  const issues = sources.issues || [];
  const request = ++collectionFolderRequest;
  activeCatalog = {
    title: folder.title || collection.title || 'Collection',
    addonName: collection.title || 'Collection',
    sources,
    items: [],
    media_type: sources[0]?.mediaType || 'movie',
    manifestUrl: sources[0]?.manifestUrl,
    catalogId: sources[0]?.catalogId,
    genre: sources[0]?.genre,
  };
  document.getElementById('catalog-page-title').textContent = activeCatalog.title;
  renderCollectionFolderHeader(collection, folder, sources, issues);
  document.getElementById('catalog-full-status').textContent = sources.length ? 'Loading catalogs…' : '';
  document.getElementById('catalog-full-grid').innerHTML = '';
  document.getElementById('btn-catalog-load-more').classList.add('hidden');
  setTab('catalog');

  if (!sources.length) {
    // Antes isto só mostrava um toast e a pasta parecia "não abrir".
    document.getElementById('catalog-full-status').textContent = issues.length
      ? `This folder has no available sources: ${issues.join('; ')}.`
      : 'This folder has no sources configured.';
    return;
  }

  const pages = await Promise.allSettled(sources.map((source) => fetchCollectionSourcePage(source, 0)));
  if (request !== collectionFolderRequest) return;

  const seen = new Set();
  const failures = [];
  pages.forEach((result, index) => {
    const source = sources[index];
    if (result.status === 'rejected') {
      failures.push(`${source.addonName || 'source'}: ${String(result.reason?.message || result.reason || 'failed')}`);
      source.hasMore = false;
      return;
    }
    const page = Array.isArray(result.value) ? result.value : [];
    source.skip = page.length;
    source.hasMore = page.length >= (source.provider === 'tmdb' ? 20 : 10);
    for (const item of page) {
      if (!item) continue;
      const key = `${item.type}:${item.id}`;
      if (seen.has(key)) continue;
      seen.add(key);
      activeCatalog.items.push(item);
    }
  });
  renderFullCatalogGrid();
  const statusEl = document.getElementById('catalog-full-status');
  if (!activeCatalog.items.length) {
    const reasons = [...issues, ...failures];
    statusEl.textContent = reasons.length
      ? `No titles found. ${reasons.join('; ')}`
      : 'No titles found in this folder\'s sources.';
  } else if (failures.length) {
    statusEl.textContent = `Some sources failed — ${failures.join('; ')}`;
  } else {
    statusEl.textContent = '';
  }
  document.getElementById('btn-catalog-load-more').classList.toggle(
    'hidden', !sources.some((source) => source.hasMore)
  );
}

async function loadMoreCollectionFolder() {
  const catalog = activeCatalog;
  if (!catalog?.sources) return;
  const btn = document.getElementById('btn-catalog-load-more');
  const status = document.getElementById('catalog-full-status');
  const request = collectionFolderRequest;
  btn.disabled = true;
  status.textContent = 'Loading more titles…';
  try {
    const pending = catalog.sources.filter((source) => source.hasMore);
    const pages = await Promise.allSettled(pending.map((source) => fetchCollectionSourcePage(source, source.skip)));
    if (request !== collectionFolderRequest || catalog !== activeCatalog) return;

    const seen = new Set(catalog.items.map((item) => `${item.type}:${item.id}`));
    pages.forEach((result, index) => {
      const source = pending[index];
      const page = result.status === 'fulfilled' && Array.isArray(result.value) ? result.value : [];
      source.skip += page.length;
      source.hasMore = page.length >= (source.provider === 'tmdb' ? 20 : 10);
      for (const item of page) {
        const key = `${item.type}:${item.id}`;
        if (seen.has(key)) continue;
        seen.add(key);
        catalog.items.push(item);
      }
    });
    renderFullCatalogGrid();
    status.textContent = '';
    btn.classList.toggle('hidden', !catalog.sources.some((source) => source.hasMore));
  } catch (error) {
    status.textContent = String(error);
  } finally {
    btn.disabled = false;
  }
}

// Collections settings: local JSON import for groupings created outside the account.
function collectionsSettingsStatus(text) {
  const status = document.getElementById('collections-settings-status');
  if (status) status.textContent = text;
}

document.querySelector('[data-settings-sec="collections"]')?.addEventListener('click', () => {
  syncCollectionsEditor();
  collectionsSettingsStatus('');
});
document.getElementById('btn-open-collections')?.addEventListener('click', () => {
  syncCollectionsEditor();
  collectionsSettingsStatus('');
});

document.getElementById('btn-save-collections-json')?.addEventListener('click', async () => {
  const area = document.getElementById('collections-json');
  try {
    const text = area?.value.trim() || '';
    let valid = [];
    if (text) {
      const parsed = JSON.parse(text);
      const list = Array.isArray(parsed) ? parsed : parsed && typeof parsed === 'object' ? [parsed] : [];
      valid = list.filter((item) => item && typeof item === 'object' &&
        Array.isArray(item.folders) && item.folders.length > 0);
      if (!valid.length) throw new Error('no collection with folders was found.');
      localStorage.setItem(LOCAL_COLLECTIONS_KEY, JSON.stringify(valid, null, 2));
    } else {
      localStorage.removeItem(LOCAL_COLLECTIONS_KEY);
    }
    localCollections = valid;
    if (area) area.value = valid.length ? JSON.stringify(valid, null, 2) : '';

    if (typeof authState !== 'undefined' && authState?.signed_in) {
      collectionsSettingsStatus('Sending collections to the Nuvio account…');
      await invoke('push_account_collections', { collections: valid });
      localStorage.removeItem(LOCAL_COLLECTIONS_KEY);
      localCollections = [];
      accountCollections = valid;
      collectionsSettingsStatus(valid.length ? `Synced! ${valid.length} collection(s) in your Nuvio account.` : 'Account collections cleared.');
    } else {
      collectionsSettingsStatus(valid.length ? `Saved locally (${valid.length}). Sign in to your Nuvio account to sync.` : 'Local collections removed.');
    }
    await refreshHomeCollections();
  } catch (error) {
    collectionsSettingsStatus('Failed: ' + (error?.message || error));
  }
});

document.getElementById('btn-load-account-to-editor')?.addEventListener('click', () => {
  const area = document.getElementById('collections-json');
  if (!area) return;
  if (!accountCollections.length) {
    collectionsSettingsStatus('No collection found in your Nuvio account.');
    return;
  }
  area.value = JSON.stringify(accountCollections, null, 2);
  collectionsSettingsStatus(`Loaded ${accountCollections.length} account collection(s) in the editor.`);
});

document.getElementById('btn-clear-local-collections')?.addEventListener('click', () => {
  try { localStorage.removeItem(LOCAL_COLLECTIONS_KEY); } catch {}
  localCollections = [];
  const area = document.getElementById('collections-json');
  if (area) area.value = '';
  collectionsSettingsStatus('Local collections removed.');
  refreshHomeCollections();
});

document.getElementById('btn-reload-account-collections')?.addEventListener('click', async () => {
  collectionsSettingsStatus('Reloading collections…');
  await refreshHomeCollections();
  collectionsSettingsStatus('Collections updated.');
});

syncCollectionsEditor();
