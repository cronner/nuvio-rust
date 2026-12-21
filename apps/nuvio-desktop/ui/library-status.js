// Seções de status da Biblioteca (equivalente ao NuvioMobile, mas nativo).
// Planejando assistir, Assistindo, Concluído, Em espera e Cancelado, com
// transição automática ao assistir/terminar e sincronização com o Simkl.

const LIBRARY_STATUS_DEFS = [
  { id: 'watching', label: 'Watching', simkl: 'watching', tone: 'watching' },
  { id: 'planned', label: 'Planning to watch', simkl: 'plantowatch', tone: 'planned' },
  { id: 'completed', label: 'Completed', simkl: 'completed', tone: 'completed' },
  { id: 'on_hold', label: 'On hold', simkl: 'hold', tone: 'hold' },
  { id: 'dropped', label: 'Dropped', simkl: 'dropped', tone: 'dropped' },
];

const LIBRARY_STATUS_IDS = LIBRARY_STATUS_DEFS.map((def) => def.id);
const SIMKL_TO_LIBRARY_STATUS = { watching: 'watching', plantowatch: 'planned', completed: 'completed', hold: 'on_hold', dropped: 'dropped' };
const LIBRARY_TO_SIMKL_STATUS = Object.fromEntries(
  LIBRARY_STATUS_DEFS.map((def) => [def.id, def.simkl])
);

let libraryStatusMap = {};
let libraryStatusMapLoaded = false;

function libraryStatusKey(id, type) {
  return `${String(id || '').trim()}|${String(type || 'movie').trim().toLowerCase()}`;
}

function libraryStatusDef(status) {
  return LIBRARY_STATUS_DEFS.find((def) => def.id === status) || null;
}

function libraryStatusLabel(status) {
  if (!status) return 'Planning to watch';
  return libraryStatusDef(status)?.label || 'Planning to watch';
}

function normalizeLibraryStatus(raw) {
  const value = String(raw || '').trim().toLowerCase();
  if (!value) return null;
  if (LIBRARY_STATUS_IDS.includes(value)) return value;
  return SIMKL_TO_LIBRARY_STATUS[value] || null;
}

async function refreshLibraryStatusMap(force = false) {
  if (libraryStatusMapLoaded && !force) return libraryStatusMap;
  try {
    const map = await invoke('library_status_map');
    libraryStatusMap = map && typeof map === 'object' ? map : {};
  } catch {
    libraryStatusMap = {};
  }
  libraryStatusMapLoaded = true;
  return libraryStatusMap;
}

function storedLibraryStatus(id, type) {
  if (!id) return null;
  const direct = libraryStatusMap[libraryStatusKey(id, type)];
  if (direct) return direct;
  // Aceita aliases (imdb:/tmdb:/tvdb:) gravados por outra ficha do mesmo título.
  const raw = String(id);
  const prefix = /^(imdb|tmdb|tvdb|trakt):(.+)$/.exec(raw);
  if (!prefix) {
    const imdb = libraryStatusMap[libraryStatusKey(`imdb:${raw}`, type)];
    return imdb || null;
  }
  return null;
}

// Status efetivo do item: o que o usuário escolheu > o que o serviço informa >
// heurística pelo histórico (assistido → Concluído, em andamento → Assistindo).
function libraryItemStatus(item) {
  if (!item) return 'planned';
  const id = item.content_id || item.id || '';
  const type = item.content_type || item.type || 'movie';
  const stored = normalizeLibraryStatus(storedLibraryStatus(id, type));
  if (stored) return stored;

  const trackerRaw = item.entry?.status || item.status || item.watch_status || '';
  const tracker = normalizeLibraryStatus(trackerRaw);
  if (tracker) return tracker;

  if (id && typeof watchedSet !== 'undefined' && watchedSet?.has(id)) return 'completed';
  if (id && typeof findCwResumeForContent === 'function' && findCwResumeForContent(id)) return 'watching';
  return 'planned';
}

function sortLibraryStatusItems(list, sortF) {
  const items = [...list];
  const ts = (it) => Number(it.added_at) || 0;
  if (sortF === 'oldest') items.sort((a, b) => ts(a) - ts(b));
  else if (sortF === 'title') items.sort((a, b) => String(a.name || '').localeCompare(String(b.name || '')));
  else if (sortF === 'title_desc') items.sort((a, b) => String(b.name || '').localeCompare(String(a.name || '')));
  else if (sortF === 'year') items.sort((a, b) => (parseInt(b.release_info, 10) || 0) - (parseInt(a.release_info, 10) || 0));
  else if (items.some((it) => ts(it) > 0)) items.sort((a, b) => ts(b) - ts(a));
  return items;
}

// Seções por status. "Assistindo" só aparece quando existe algo assistindo.
function renderLibraryStatusSections(
  items,
  {
    containerClass = 'shelf-row',
    previewLimit = Infinity,
    sortF = 'recent',
    showViewAll = false,
    statusFilter = 'all',
  } = {},
) {
  const buckets = LIBRARY_STATUS_DEFS.map((def) => ({ def, list: [] }));
  for (const item of items) {
    const status = libraryItemStatus(item);
    const bucket = buckets.find((entry) => entry.def.id === status) || buckets[1];
    bucket.list.push(item);
  }

  return buckets
    .filter((bucket) => bucket.list.length > 0 && (statusFilter === 'all' || bucket.def.id === statusFilter))
    .map((bucket) => {
      const list = sortLibraryStatusItems(bucket.list, sortF);
      const visible = list.slice(0, previewLimit);
      const hasViewAll = showViewAll && list.length > previewLimit;
      return `\r\n        <section class="library-shelf-section library-status-section" data-library-status-section="${bucket.def.id}">\r\n          <div class="library-shelf-header">\r\n            <h3 class="library-shelf-title">\r\n              <span class="library-status-dot library-status-dot-${bucket.def.tone}" aria-hidden="true"></span>\r\n              ${esc(bucket.def.label)}\r\n              <span class="library-status-count">${list.length}</span>\r\n            </h3>\r\n            ${hasViewAll ? `\r\n              <button type="button" class="view-all-pill" data-lib-status-viewall="${bucket.def.id}" title="View all in grid">\r\n                <svg viewBox="0 0 24 24" width="18" height="18"><path fill="currentColor" d="M8.59 16.59L13.17 12L8.59 7.41L10 6l6 6l-6 6z"/></svg>\r\n              </button>\r\n            ` : ''}\r\n          </div>\r\n          <div class="${containerClass}">${visible.map(libraryItemToCard).join('')}</div>\r\n        </section>\r\n      `;
    })
    .join('');
}

// --- Sincronização com serviços conectados -------------------------------

function libraryTrackerTargets() {
  const targets = [];
  if (typeof simklUses === 'function' && simklUses('library') && typeof simklMutate === 'function') {
    targets.push('simkl');
  }
  return targets;
}

async function pushLibraryStatusToTrackers(item, status) {
  const id = item?.content_id || item?.id || '';
  const type = item?.content_type || item?.type || 'movie';
  if (!id || !status) return [];
  const results = [];
  if (libraryTrackerTargets().includes('simkl')) {
    const target = LIBRARY_TO_SIMKL_STATUS[status] || 'plantowatch';
    try {
      await simklMutate('library_add', id, type, { to: target });
      results.push('Simkl');
    } catch (error) {
      showToast(`Simkl: ${String(error)}`);
    }
  }
  return results;
}

// Aplica o status localmente + nos serviços conectados.
async function setLibraryItemStatus(item, status, { silent = false, skipTrackers = false } = {}) {
  const id = item?.content_id || item?.id || '';
  const type = item?.content_type || item?.type || 'movie';
  if (!id) return;
  const normalized = normalizeLibraryStatus(status);
  const key = libraryStatusKey(id, type);
  try {
    if (normalized) {
      libraryStatusMap[key] = normalized;
      await invoke('set_library_status', { key, status: normalized });
    } else {
      delete libraryStatusMap[key];
      await invoke('set_library_status', { key, status: null });
    }
  } catch (error) {
    if (!silent) showToast(String(error));
    return;
  }
  let synced = [];
  if (!skipTrackers && normalized) synced = await pushLibraryStatusToTrackers(item, normalized);
  if (!silent) {
    showToast(`Moved to “${libraryStatusLabel(normalized)}”${synced.length ? ` · synced with ${synced.join(', ')}` : ''}`);
  }
  if (activeTabName() === 'library') renderFilteredLibrary();
  return true;
}

// Chamado quando começa a assistir / termina. Só age se o título está na
// biblioteca (ou já tem status salvo).
async function syncLibraryStatusFromWatch(contentId, contentType, { completed = false } = {}) {
  try {
    await refreshLibraryStatusMap();
    const type = contentType || 'movie';
    const key = libraryStatusKey(contentId, type);
    const inLibrary = (typeof librarySet !== 'undefined' && librarySet?.has(libKey(contentId, type)))
      || Boolean(libraryStatusMap[key]);
    if (!inLibrary) return;
    const current = normalizeLibraryStatus(libraryStatusMap[key]);
    if (completed) {
      if (current === 'completed') return;
      await setLibraryItemStatus({ content_id: contentId, content_type: type }, 'completed', { silent: true });
      return;
    }
    if (!current || current === 'planned' || current === 'on_hold') {
      await setLibraryItemStatus({ content_id: contentId, content_type: type }, 'watching', { silent: true });
    }
  } catch {
    // silencioso: status é complemento, não deve atrapalhar a reprodução
  }
}
