const invoke = (cmd, args = {}) => window.__TAURI__.core.invoke(cmd, args);
const listen = (event, cb) => window.__TAURI__.event.listen(event, cb);

const desktopPresentation = /Windows|Linux/i.test(navigator.userAgent)
  && !/Android|webOS|web0S/i.test(navigator.userAgent) && !window.webOS;
document.documentElement.classList.toggle('desktop-presentation', desktopPresentation);

const THEMES = [
  { id: 'white', label: 'Original', color: '#F5F5F5' },
  { id: 'gold', label: 'Gold', color: '#E8A91C' },
  { id: 'jade', label: 'Jade', color: '#22D37C' },
  { id: 'rose_gold', label: 'Rose Gold', color: '#EC70A9' },
  { id: 'arctic_blue', label: 'Arctic Blue', color: '#3185F5' },
  { id: 'graphite', label: 'Graphite', color: '#AAB2BE' },
  { id: 'crimson', label: 'Crimson', color: '#E53935' },
  { id: 'ocean', label: 'Ocean', color: '#1E88E5' },
  { id: 'violet', label: 'Violet', color: '#8E24AA' },
  { id: 'emerald', label: 'Emerald', color: '#43A047' },
  { id: 'amber', label: 'Amber', color: '#FB8C00' },
  { id: 'rose', label: 'Rose', color: '#D81B60' },
  { id: 'custom', label: 'Custom', color: 'conic-gradient(#E8A91C,#22D37C,#3185F5,#EC70A9,#E8A91C)' },
];

const ADDON_PUZZLE_SVG = '<svg viewBox="0 0 24 24" width="18" height="18"><path fill="currentColor" d="M20.5 11H19V7a2 2 0 0 0-2-2h-4V3.5a2.5 2.5 0 0 0-5 0V5H4a2 2 0 0 0-1.99 2v3.8h1.5a2.7 2.7 0 0 1 0 5.4H2V20a2 2 0 0 0 2 2h3.8v-1.5a2.7 2.7 0 0 1 5.4 0V22H17a2 2 0 0 0 2-2v-4h1.5a2.5 2.5 0 0 0 0-5"/></svg>';
const SVG_UP = '<svg viewBox="0 0 24 24" width="18" height="18"><path fill="currentColor" d="M4 12l1.41 1.41L11 7.83V20h2V7.83l5.58 5.59L20 12l-8-8z"/></svg>';
const SVG_DOWN = '<svg viewBox="0 0 24 24" width="18" height="18"><path fill="currentColor" d="M20 12l-1.41-1.41L13 16.17V4h-2v12.17l-5.58-5.59L4 12l8 8z"/></svg>';
const SVG_REFRESH = '<svg viewBox="0 0 24 24" width="18" height="18"><path fill="currentColor" d="M17.65 6.35A7.958 7.958 0 0 0 12 4c-4.42 0-7.99 3.58-7.99 8s3.57 8 7.99 8c3.73 0 6.84-2.55 7.73-6h-2.08A5.99 5.99 0 0 1 12 18c-3.31 0-6-2.69-6-6s2.69-6 6-6c1.66 0 3.14.69 4.22 1.78L13 11h7V4z"/></svg>';
const SVG_CONFIG = '<svg viewBox="0 0 24 24" width="18" height="18"><path fill="currentColor" d="M19.14 12.94c.04-.3.06-.61.06-.94c0-.32-.02-.64-.07-.94l2.03-1.58a.49.49 0 0 0 .12-.61l-1.92-3.32a.488.488 0 0 0-.59-.22l-2.39.96c-.5-.38-1.03-.7-1.62-.94l-.36-2.54a.484.484 0 0 0-.48-.41h-3.84c-.24 0-.43.17-.47.41l-.36 2.54c-.59.24-1.13.57-1.62.94l-2.39-.96c-.22-.08-.47 0-.59.22L2.74 8.87c-.12.21-.08.47.12.61l2.03 1.58c-.05.3-.09.63-.09.94s.02.64.07.94l-2.03 1.58a.49.49 0 0 0-.12.61l1.92 3.32c.12.22.37.29.59.22l2.39-.96c.5.38 1.03.7 1.62.94l.36 2.54c.05.24.24.41.48.41h3.84c.24 0 .44-.17.47-.41l.36-2.54c.59-.24 1.13-.56 1.62-.94l2.39.96c.22.08.47 0 .59-.22l1.92-3.32c.12-.22.07-.47-.12-.61zM12 15.6c-1.98 0-3.6-1.62-3.6-3.6s1.62-3.6 3.6-3.6s3.6 1.62 3.6 3.6s-1.62 3.6-3.6 3.6"/></svg>';
const SVG_DELETE = '<svg viewBox="0 0 24 24" width="18" height="18"><path fill="currentColor" d="M6 19c0 1.1.9 2 2 2h8c1.1 0 2-.9 2-2V7H6zM19 4h-3.5l-1-1h-5l-1 1H5v2h14z"/></svg>';

const DEFAULT_SUBTITLE_STYLE = {
  fontSizeSp: 20,
  outlineEnabled: true,
  bold: false,
  bottomOffset: 24,
  textColor: '#FFFFFFFF',
  outlineColor: '#FF000000',
  backgroundColor: '#00000000',
  shadowEnabled: true,
  shadowOpacity: 75,
  shadowSize: 2,
  fontName: null,
  fontId: 'default',
};

const SUBTITLE_FONTS = [
  { id: 'default', label: 'Default', mpvFont: null, cssFamily: '"JetBrains Sans", system-ui, sans-serif' },
  { id: 'sans', label: 'Sans-serif', mpvFont: 'sans-serif', cssFamily: 'sans-serif' },
  { id: 'serif', label: 'Serif', mpvFont: 'serif', cssFamily: 'serif' },
  { id: 'mono', label: 'Monospace', mpvFont: 'monospace', cssFamily: 'monospace' },
];

const SUBTITLE_SWATCHES = [
  '#FFFFFFFF', '#FFFFD54F', '#FF81D4FA', '#FFA5D6A7', '#FFEF9A9A', '#FF111111', '#00000000',
];

const RESIZE_MODES = ['Fit', 'Fill', 'Zoom', 'Stretch'];

let isSignUp = false;
let devicePollTimer = null;
let heroTimer = null;
let heroItems = [];
let heroIdx = 0;
let authState = null;
let serverConfig = null;
let appSettings = null;
let previousTab = 'home';
const navHistory = [];
let homeSectionsMap = new Map();
let cwItemsMap = new Map();
let cwCardsCache = [];
let activeCatalog = null;
let activeMetaContext = null;

let libraryRawItems = [];
let librarySet = new Set();
let watchedSet = new Set();
let libraryListMode = false;

let streamGroups = [];
let activeStreamFilter = 'all';
let activeStreamCtx = null;
let activeScrapers = [];
let streamUnlistenAddon = null;
let streamUnlistenDone = null;
let streamUnlistenScrapers = null;
let homeUnlistenSection = null;
let homeUnlistenDone = null;
let cwUnlistenItem = null;

let hoverPreviewTimer = null;
let hoverPreviewItem = null;
let switchingProfile = false;
let homeDomSuspended = false;

const mainViewportEl = document.getElementById('main-viewport');
mainViewportEl.addEventListener(
  'scroll',
  () => {
    if (hoverPreviewItem || !hoverPopupEl.classList.contains('hidden')) {
      hideHoverPreview();
    }

    if (activeTabName() === 'details') {
      updateDetailScrollDim();
    }

    if (
      activeTabName() === 'search'
      && mainViewportEl.scrollTop + mainViewportEl.clientHeight >= mainViewportEl.scrollHeight - 260
    ) {
      maybeInfiniteDiscover();
    }
  },
  { passive: true },
);

function esc(v) {
  return String(v ?? '')
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;');
}

function optimizePosterUrl(url, targetWidth = 342) {
  if (!url || typeof url !== 'string') return '';
  if (url.includes('image.tmdb.org/t/p/')) {
    return url.replace(/\/t\/p\/(w\d+|original)\//, `/t/p/w${targetWidth}/`);
  }
  return url;
}

function optimizeBackdropUrl(url, targetWidth = 1280) {
  if (!url || typeof url !== 'string') return '';
  if (url.includes('image.tmdb.org/t/p/')) {
    return url.replace(/\/t\/p\/(w\d+|original)\//, `/t/p/w${targetWidth}/`);
  }
  return url;
}

function setBoundedMapEntry(map, key, value, maxSize) {
  if (map.has(key)) map.delete(key);
  map.set(key, value);
  while (map.size > maxSize) {
    const oldest = map.keys().next().value;
    if (oldest === undefined) break;
    map.delete(oldest);
  }
}

function releaseElementImages(el) {
  if (!el) return;
  el.querySelectorAll('img').forEach((img) => {
    img.removeAttribute('src');
    img.src = '';
  });
  el.innerHTML = '';
}

function showToast(message) {
  if (!message) return;
  const host = document.getElementById('toast-host');
  const el = document.createElement('div');
  el.className = 'nuvio-toast';
  el.textContent = message;
  host.appendChild(el);
  setTimeout(() => {
    el.style.opacity = '0';
    el.style.transition = 'opacity 0.25s';
    setTimeout(() => el.remove(), 260);
  }, 2600);
}

function confirmDialog(title, message) {
  return new Promise((resolve) => {
    const modal = document.getElementById('nuvio-confirm-modal');
    document.getElementById('confirm-modal-title').textContent = title || 'Confirm';
    document.getElementById('confirm-modal-msg').textContent = message || '';
    modal.classList.remove('hidden');

    const yesBtn = document.getElementById('btn-confirm-yes');
    const noBtn = document.getElementById('btn-confirm-no');

    const finish = (ans) => {
      modal.classList.add('hidden');
      yesBtn.onclick = null;
      noBtn.onclick = null;
      resolve(ans);
    };
    yesBtn.onclick = () => finish(true);
    noBtn.onclick = () => finish(false);
  });
}

function contrastOnHex(hex) {
  const clean = String(hex || '#FFFFFF').replace('#', '');
  if (clean.length < 6) return '#111111';
  const r = parseInt(clean.slice(0, 2), 16) || 0;
  const g = parseInt(clean.slice(2, 4), 16) || 0;
  const b = parseInt(clean.slice(4, 6), 16) || 0;
  const lum = (0.299 * r + 0.587 * g + 0.114 * b) / 255;
  return lum > 0.58 ? '#111111' : '#FFFFFF';
}

const ratingProviders = {
  imdb: 'IMDb',
  tmdb: 'TMDB',
  tomatoes: 'Rotten Tomatoes',
  metacritic: 'Metacritic',
  trakt: 'Trakt',
  letterboxd: 'Letterboxd',
  audience: 'Audience rating',
  mal: 'MyAnimeList',
};
document.getElementById('rating-providers').innerHTML = Object.entries(ratingProviders)
  .map(([key, label]) => `\r\n    <label class="toggle-row">\r\n      <span>${label}</span>\r\n      <span class="nuvio-switch"><input type="checkbox" data-provider="${key}" /><span class="nuvio-switch-track"></span></span>\r\n    </label>`)
  .join('');

function discordActivity() {
  const prefs = appSettings?.services;
  if (!prefs?.discord_enabled) return null;
  const type = prefs.discord_style === 'playing' ? 0 : 3;
  const view = document.querySelector('.view.active')?.id;
  if (view === 'view-player') {
    const ctx = activePlayerCtx;
    if (!ctx?.latestState?.active || ctx.latestState.ended) return null;
    const episode = ctx.episode != null && prefs.episode_name
      ? [`T${ctx.season ?? 1} E${ctx.episode}`, ctx.episodeTitle].filter(Boolean).join(' · ') : '';
    const status = ctx.latestState.paused ? 'Paused' : 'Watching';
    const assets = {};
    if (/^https?:\/\//i.test(ctx.poster || '')) {
      assets.large_image = prefs.portrait
        ? `https://wsrv.nl/?${new URLSearchParams({url: ctx.poster, w: 512, h: 512, fit: 'contain', cbg: 'black'})}` : ctx.poster;
    }
    if (prefs.episode_image && ctx.episode != null && /^https?:\/\//i.test(ctx.episodeThumbnail || '')) {
      assets.small_image = ctx.episodeThumbnail;
    }
    const timestamps = !ctx.latestState.paused && ctx.discordStart
      ? { start: ctx.discordStart } : undefined;
    return { type, timestamps, details: (ctx.title || 'Nuvio').slice(0, 120),
      state: (episode ? (ctx.latestState.paused ? `Paused · ${episode}` : episode) : status).slice(0, 120), assets };
  }
  if (view !== 'view-app' || prefs.discord_scope === 'playback') return null;
  const tab = activeTabName();
  const section = {home: 'Home', search: 'Search', discover: 'Catalogs', library: 'Library',
    settings: 'Settings', streams: 'Sources', catalog: 'Catalog', details: activeMetaContext?.name || 'Details'};
  return { type, details: `Navigating · ${section[tab] || 'Nuvio'}`.slice(0, 120) };
}

let sentPresence = 'null';
let sendingPresence = false;
let discordConnected = false;
let discordStatusText = '';
function setDiscordStatus(text, connected = false) {
  discordConnected = Boolean(connected);
  if (text === discordStatusText) return;
  discordStatusText = text;
  const el = document.getElementById('discord-presence-status');
  if (el) el.textContent = text;
}

function renderDiscordReport(report, { showDetails = false } = {}) {
  if (!report) return;
  console.info('[discord]', report);
  const el = document.getElementById('discord-diagnostic');
  if (!el) return;
  const lines = [];
  const sockets = Array.isArray(report.sockets) ? report.sockets : [];
  lines.push(sockets.length ? `Discord IPC channels found: ${sockets.length}` : 'Discord IPC channels found: none');
  sockets.forEach((path) => lines.push(`  ${path}`));
  if (report.endpoint) lines.push(`Channel used: ${report.endpoint}`);
  if (report.handshake) lines.push(`Handshake: ${report.handshake}`);
  if (report.activity) lines.push(`Activity: ${report.activity}`);
  if (Array.isArray(report.details) && report.details.length) {
    lines.push('', 'Steps:');
    report.details.forEach((line) => lines.push(`  ${line}`));
  }
  el.textContent = lines.join('\n');
  if (showDetails) el.hidden = false;
}

async function syncDiscord(force = false) {
  // Discord er fjernet fra denne klient.
  return;
  if (sendingPresence || !appSettings) return;
  sendingPresence = true;
  try {
    if (!appSettings.services?.discord_enabled) {
      if (sentPresence !== 'null') {
        sentPresence = 'null';
        await invoke('discord_presence', { activity: null }).catch(() => {});
      }
      setDiscordStatus('Disabled.', false);
      return;
    }
    let activity = discordActivity();
    let key = JSON.stringify(activity);
    let report = null;
    while (key !== sentPresence || (force && activity)) {
      report = await invoke('discord_presence', { activity });
      sentPresence = key;
      force = false;
      if (!report?.ok) break;
      activity = discordActivity();
      key = JSON.stringify(activity);
    }
    if (report && !report.ok) {
      sentPresence = 'null';
      renderDiscordReport(report, { showDetails: true });
      setDiscordStatus(report.message || 'Could not publish Discord presence.', false);
      return;
    }
    if (report) renderDiscordReport(report);
    setDiscordStatus(
      sentPresence === 'null'
        ? 'Connected to Discord — no activity right now.'
        : `Connected to Discord — ${report?.activity || 'showing your activity'}.`,
      true,
    );
  } catch (error) {
    sentPresence = 'null';
    setDiscordStatus(`Failed to call the Discord connector: ${String(error)}`, false);
  } finally {
    sendingPresence = false;
  }
}
// Refresh connected sessions every 30s and retry disconnected sessions faster (every 8s) so opening Discord connects quickly.
setInterval(() => {
  if (appSettings?.services?.discord_enabled && !discordConnected) syncDiscord(true);
}, 8000);
setInterval(() => {
  if (appSettings?.services?.discord_enabled || discordConnected) syncDiscord(true);
}, 30000);

function renderRuntimeMetrics(metrics) {
  const el = document.getElementById('runtime-metrics');
  if (!el || !metrics) return;
  console.info('[metrics]', metrics);
  const lines = [];
  lines.push(metrics.debugBuild
    ? 'Build: debug (CPU and memory well above release)'
    : 'Build: release');
  (metrics.processes || []).forEach((proc) => {
    const label = proc.pid === metrics.appPid ? `${proc.name} (app)` : proc.name;
    lines.push(`${label} · pid ${proc.pid} · ${proc.rssMb.toFixed(1)} MB (peak ${proc.peakMb.toFixed(1)} MB) · ${proc.cpuPercent.toFixed(1)}% CPU · ${proc.threads} threads`);
  });
  lines.push('', `Total: ${metrics.totalRssMb.toFixed(1)} MB · ${metrics.totalCpuPercent.toFixed(1)}% CPU`);
  const player = metrics.player;
  if (player) {
    const size = player.width && player.height ? `${player.width}x${player.height}` : 'unknown resolution';
    const fps = player.fps ? ` @ ${player.fps.toFixed(2)} fps` : '';
    const vo = player.vo ? `VO ${player.vo}` : '';
    const scaler = player.scale
      ? `upscale ${player.scale}${player.sigmoidUpscaling ? ' + sigmoid' : ''}`
      : '';
    lines.push(`Player: hwdec=${player.hwdecCurrent || 'desconhecido'} · ${player.videoCodec || '?'} ${player.pixelFormat || ''}`.trim() + ` · ${size}${fps} · cache ${Number(player.cacheSecs || 0).toFixed(1)} s · dropped frames ${player.droppedFrames || 0}` + [vo, scaler].filter(Boolean).map((part) => ` · ${part}`).join(''));
  } else {
    lines.push('Player: no active playback.');
  }
  const growth = metrics.growth;
  if (growth && growth.samples > 1) {
    const sign = (value) => `${value >= 0 ? '+' : ''}${value.toFixed(1)}`;
    lines.push('', `Monitored session: ${growth.firstSampleAgeMinutes.toFixed(0)} min (${growth.samples} samples)`);
    lines.push(`Change: total ${sign(growth.totalGrowthMb)} MB · app ${sign(growth.appGrowthMb)} MB · WebKit ${sign(growth.webkitGrowthMb)} MB`);
    if (growth.recentMb?.length > 3) {
      const max = Math.max(...growth.recentMb);
      const points = growth.recentMb.map((v) => Math.round((v / max) * 8));
      lines.push(`Curve (min→now): ${points.map((n) => '▁▂▃▄▅▆▇█'[Math.min(7, n)]).join('')}`);
    }
    if (growth.totalGrowthMb > 150) {
      lines.push('Warning: memory rose by more than 150 MB in this session — send this measurement with your report.');
    }
  } else {
    lines.push('', 'Memory monitor: collecting first sample (every 30 s).');
  }
  if (metrics.note) lines.push('', metrics.note);
  el.textContent = lines.join('\n');
  el.hidden = false;
}

document.getElementById('btn-runtime-metrics')?.addEventListener('click', async (event) => {
  const button = event.currentTarget;
  button.disabled = true;
  button.textContent = 'Measuring…';
  try {
    renderRuntimeMetrics(await invoke('runtime_metrics'));
  } catch (error) {
    const el = document.getElementById('runtime-metrics');
    if (el) {
      el.textContent = `Failed to measure: ${String(error)}`;
      el.hidden = false;
    }
  } finally {
    button.disabled = false;
    button.textContent = 'Measure now';
  }
});

document.getElementById('btn-discord-connect')?.addEventListener('click', async (event) => {
  const button = event.currentTarget;
  button.disabled = true;
  button.textContent = 'Connecting…';
  try {
    const toggle = document.querySelector('[data-service="discord_enabled"]');
    if (toggle && !toggle.checked) {
      toggle.checked = true;
      const services = readServicesFromForm();
      await persistSettingsPatch({ services });
    }
    sentPresence = 'null';
    await syncDiscord(true);
    if (discordConnected) {
      showToast('Connected to Discord!');
    } else {
      showToast('Open Discord (or arRPC) on your PC to connect.');
    }
  } finally {
    button.disabled = false;
    button.textContent = 'Connect now';
  }
});

function showView(id) {
  if (id === "view-auth" || id === "view-profiles") clearConnectedSession();
  document.querySelectorAll('.view').forEach((v) => v.classList.remove('active'));
  document.getElementById(id).classList.add('active');
  syncDiscord();
}

function activeTabName() {
  return document.querySelector('.tab-panel.active')?.id?.replace('tab-', '') || 'home';
}

function releaseInactiveTabDom(leavingTab, nextTab) {
  let freed = false;
  if (leavingTab === 'home' && nextTab !== 'home') {
    if (typeof stopAllCollectionGifs === 'function') stopAllCollectionGifs();
    if (heroTimer) {
      clearInterval(heroTimer);
      heroTimer = null;
    }
    freed = true;
  }
  if (leavingTab === 'details' && nextTab !== 'streams' && nextTab !== 'person') {
    detailRevealObserver?.disconnect();
    detailRevealObserver = null;
    releaseElementImages(document.getElementById('detail-screen-backdrop'));
    releaseElementImages(document.getElementById('detail-hero-wrapper'));
    releaseElementImages(document.getElementById('detail-body-wrapper'));
    freed = true;
  }
  if (leavingTab === 'streams' && nextTab !== 'streams') {
    const streamsList = document.getElementById('streams-list');
    if (streamsList?.childElementCount) {
      streamsList.innerHTML = '';
      freed = true;
    }
  }
  if (leavingTab === 'person' && nextTab !== 'person') {
    releaseElementImages(document.getElementById('person-hero-wrapper'));
    releaseElementImages(document.getElementById('person-body-wrapper'));
    freed = true;
  }
  if (leavingTab === 'catalog' && nextTab !== 'details' && nextTab !== 'catalog') {
    releaseElementImages(document.getElementById('catalog-full-grid'));
    const catBar = document.querySelector('#tab-catalog .catalog-top-bar');
    if (catBar) {
      catBar.classList.remove('has-cover');
      catBar.style.removeProperty('--catalog-cover-url');
    }
    freed = true;
  }
  if (freed) {
    invoke('trim_memory').catch(() => {});
  }
}

// Durante o player, libera os elementos DOM e imagens pesadas das abas em segundo plano
// mantendo heroItems, cwItemsMap, homeCollections e homeSectionsMap leves na memória.
function suspendBackgroundDomForPlayback() {
  if (typeof stopAllCollectionGifs === 'function') stopAllCollectionGifs();
  if (typeof stopCollectionGifObservers === 'function') stopCollectionGifObservers();
  if (heroTimer) {
    clearInterval(heroTimer);
    heroTimer = null;
  }
  const ids = [
    'home-hero-container',
    'home-cw-container',
    'home-collections-container',
    'home-catalogs-container',
    'streams-list',
    'detail-screen-backdrop',
    'detail-hero-wrapper',
    'detail-body-wrapper',
    'catalog-full-grid',
    'person-hero-wrapper',
    'person-body-wrapper',
  ];
  for (const id of ids) {
    const el = document.getElementById(id);
    if (el) releaseElementImages(el);
  }
  homeDomSuspended = true;
  invoke('trim_memory').catch(() => {});
}

function restoreHomeDomFromMemory() {
  if (!homeDomSuspended) return;
  homeDomSuspended = false;
  if (heroItems.length && appSettings?.show_hero !== false) {
    renderHero();
  }
  if (cwItemsMap.size) {
    renderContinueWatchingRow();
  }
  if (typeof renderHomeCollections === 'function') {
    renderHomeCollections();
  }
  const shelvesContainer = document.getElementById('home-catalogs-container');
  if (shelvesContainer && homeSectionsMap.size && !shelvesContainer.childElementCount) {
    renderHomeSectionsChunked(shelvesContainer, Array.from(homeSectionsMap.values()), homeRunGen);
  }
}

function snapshotMetaPreview(meta) {
  if (!meta?.id) return null;
  return {
    id: meta.id,
    type: meta.type || 'movie',
    name: meta.name || meta.title || '',
    poster: meta.poster || '',
    background: meta.background || '',
  };
}

function setTab(tab, opts = {}) {
  if (tab === 'live' && appSettings?.live_tv_enabled === false) {
    tab = 'home';
  }
  const cur = activeTabName();
  if (opts.resetHistory) {
    navHistory.length = 0;
  } else if (cur && cur !== tab && !opts.fromBack) {
    const snap = (cur === 'details' || cur === 'streams') ? snapshotMetaPreview(activeMetaContext) : null;
    const top = navHistory[navHistory.length - 1];
    if (!top || top.tab !== cur || top.meta?.id !== snap?.id) {
      navHistory.push({ tab: cur, meta: snap });
      if (navHistory.length > 16) navHistory.shift();
    }
  }
  if (cur && cur !== 'details' && cur !== 'streams' && cur !== 'catalog' && cur !== 'insights') {
    previousTab = cur;
  }
  hideHoverPreview();
  closeContextMenu();
  if (typeof closeNuvioDropdown === 'function') closeNuvioDropdown();
  document.getElementById('detail-floating-header')?.classList.remove('is-visible');
  if (cur && cur !== tab) {
    releaseInactiveTabDom(cur, tab);
  }
  document.querySelectorAll('.sidebar-item, .topnav-item').forEach((b) => {
    b.classList.toggle('active', b.dataset.tab === tab);
  });
  document.getElementById('btn-sidebar-profile').classList.toggle('active', tab === 'settings');
  document.querySelectorAll('.tab-panel').forEach((p) => {
    p.classList.toggle('active', p.id === `tab-${tab}`);
  });
  if (tab === 'details' && activeMetaContext && !document.getElementById('detail-hero-wrapper')?.childElementCount) {
    renderDetailsScreen(activeMetaContext, activeMetaContext.full || null);
  }
  if (tab === 'home' && !playerActive) {
    if (homeDomSuspended) {
      restoreHomeDomFromMemory();
    } else if (heroItems.length && appSettings?.show_hero !== false && !heroTimer) {
      renderHero();
    }
  }
  // A página de streams ocupa a tela inteira no celular (sem a barra de abas).
  document.body.classList.toggle('streams-screen-open', tab === 'streams');
  if (tab !== 'streams' && !playerActive && partyLive.active) {
    reportPartyPlayerStatus('browsing', '');
  }
  syncDiscord();
  mainViewportEl.scrollTo({ top: 0 });
  if (tab === 'settings' && !opts.keepSettingsDetail) {
    document.querySelector('.settings-layout')?.classList.remove('mobile-detail-open');
  }
  if (tab === 'live') window.openLiveTv();
  if (tab === 'library') { refreshLibrary(); renderFollowingSection(); }
  if (tab === 'search') {
    renderRecentSearches();
    if (!discoverItems.length && discoverCatalogs.length) syncDiscoverSelection();
  }
  if (tab === 'insights' && typeof loadProfileInsights === 'function') loadProfileInsights();
}

function returnToSeries(ctx) {
  const fromStreams = activeTabName() === 'streams';
  const last = navHistory.at(-1);
  if (fromStreams && last?.tab === 'details' && last.meta?.id === ctx.contentId) navHistory.pop();
  if (activeMetaContext?.id === ctx.contentId) {
    setTab('details', { fromBack: fromStreams });
  } else {
    return openDetailsPage({ id: ctx.contentId, type: 'series', name: ctx.title, poster: ctx.poster }, { fromBack: fromStreams });
  }
}

function navigateBackTab(fallbackTab = 'home') {
  const cur = activeTabName();
  if (cur === 'streams' && !isAndroidWebView() && activeStreamCtx?.mediaType === 'series' && activeStreamCtx.contentId) {
    return returnToSeries(activeStreamCtx);
  }
  while (navHistory.length) {
    const entry = navHistory.pop();
    if (!entry) continue;
    if (entry.tab === cur && entry.meta?.id === activeMetaContext?.id) continue;
    if (entry.tab === 'details' && entry.meta) {
      if (activeMetaContext?.id !== entry.meta.id || !document.getElementById('detail-hero-wrapper')?.childElementCount) {
        openDetailsPage(entry.meta, { fromBack: true });
      } else {
        setTab('details', { fromBack: true });
      }
      return;
    }
    setTab(entry.tab, { fromBack: true });
    return;
  }
  if (cur === 'streams' && activeMetaContext) {
    setTab('details', { fromBack: true });
  } else if (cur === 'person' && activeMetaContext) {
    setTab('details', { fromBack: true });
  } else if (cur === 'insights') {
    setTab(previousTab || 'library', { fromBack: true });
  } else {
    setTab(previousTab || fallbackTab || 'home', { fromBack: true });
  }
}

function handleBackNavigation() {
  const episodeActions = document.getElementById('episode-actions');
  if (episodeActions.open) {
    episodeActions.close();
    return;
  }
  if (typeof openNuvioDropdownState !== 'undefined' && openNuvioDropdownState) {
    closeNuvioDropdown();
    return;
  }
  if (!hoverPopupEl.classList.contains('hidden')) {
    hideHoverPreview();
    return;
  }
  if (miniPlayerActive) {
    exitMiniPlayer();
    return;
  }
  if (document.getElementById('view-party')?.classList.contains('active')) {
    showView('view-app');
    return;
  }
  if (!document.getElementById('poster-context-overlay').classList.contains('hidden')) {
    closeContextMenu();
    return;
  }
  const mobileFilterSheet = document.getElementById('mobile-filter-sheet');
  if (mobileFilterSheet && !mobileFilterSheet.classList.contains('hidden')) {
    mobileFilterSheet.classList.add('hidden');
    return;
  }
  const pluginModal = document.getElementById('plugin-settings-modal');
  if (pluginModal && !pluginModal.classList.contains('hidden')) {
    pluginModal.classList.add('hidden');
    return;
  }
  if (!document.getElementById('nuvio-confirm-modal').classList.contains('hidden')) {
    document.getElementById('btn-confirm-no').click();
    return;
  }
  if (!document.getElementById('custom-server-modal').classList.contains('hidden')) {
    document.getElementById('custom-server-modal').classList.add('hidden');
    return;
  }
  const updateModal = document.getElementById('app-update-modal');
  if (updateModal && !updateModal.classList.contains('hidden')) {
    hideAppUpdateModal();
    return;
  }
  if (playerActive) {
    if (playerSettingsOpen) {
      openPlayerSettings(false);
      return;
    }
    if (activePlayerCtx?.iframeModalOpen) {
      activePlayerCtx.closeModalsToken += 1;
      activePlayerCtx.iframeModalOpen = false;
      pushPlayerControls();
      return;
    }
    closeEmbeddedPlayer();
    return;
  }
  const cur = activeTabName();
  if (cur === 'settings') {
    if (document.getElementById('sec-cloud')?.classList.contains('active')) {
      selectSettingsSection('connected', { openMobileDetail: true });
      return;
    }
    const layoutEl = document.querySelector('.settings-layout');
    if (layoutEl?.classList.contains('mobile-detail-open')) {
      layoutEl.classList.remove('mobile-detail-open');
      mainViewportEl.scrollTo({ top: 0 });
      return;
    }
    if (navHistory.length) {
      navigateBackTab('home');
      return;
    }
  }
  if (cur === 'streams' || cur === 'person' || cur === 'insights' || cur === 'details' || cur === 'catalog') {
    navigateBackTab(cur === 'insights' ? 'library' : 'home');
  }
}

window.addEventListener('mouseup', (e) => {
  if (e.button === 3) {
    e.preventDefault();
    handleBackNavigation();
  }
});

window.addEventListener('keydown', (e) => {
  if (playerActive && (e.code === 'Space' || e.key === ' ') && !isAndroidWebView()
      && !e.ctrlKey && !e.altKey && !e.metaKey && !playerSettingsOpen
      && !activePlayerCtx?.iframeModalOpen
      && !e.target.closest?.('input:not([type="range"]), textarea, select, [contenteditable="true"]')) {
    e.preventDefault();
    if (!e.repeat) document.getElementById('btn-player-playpause').click();
    return;
  }
  if (e.key === 'Escape') {
    handleBackNavigation();
  }
});

function formatClock(secs) {
  if (!Number.isFinite(secs) || secs < 0) return '00:00';
  const total = Math.floor(secs);
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  const mm = String(m).padStart(2, '0');
  const ss = String(s).padStart(2, '0');
  return h > 0 ? `${h}:${mm}:${ss}` : `${mm}:${ss}`;
}

function libKey(id, type) {
  return `${type || 'movie'}:${id || ''}`;
}

function epWatchKey(contentId, season, episode) {
  if (season == null || episode == null) return String(contentId || '');
  return `${contentId}:${season}:${episode}`;
}

// --- AUTH SCREEN ---
function serverAllowsTvLogin() {
  return !serverConfig || !serverConfig.is_custom || Boolean(serverConfig.capabilities?.tv_login);
}

function serverAllowsWatchParty() {
  return !serverConfig || !serverConfig.is_custom || Boolean(serverConfig.capabilities?.watch_party);
}

function applyServerConfig(server) {
  serverConfig = server || null;
  if (server?.backend_url) {
    document.getElementById('auth-server-pill').textContent = server.backend_url.replace(/^https?:\/\//, '');
  }
  document.getElementById('device-link-area')?.classList.toggle('hidden', isSignUp || !serverAllowsTvLogin());
  document.getElementById('btn-open-group-session')?.classList.toggle('hidden', !serverAllowsWatchParty());
}

function syncAuthModeUi() {
  document.getElementById('auth-heading').textContent = isSignUp ? 'Create account' : 'Welcome back';
  document.getElementById('auth-subtitle').textContent = isSignUp
    ? 'Sign up to sync your data on all devices'
    : 'Sign in to access your library and watch history';
  document.getElementById('btn-auth-submit').textContent = isSignUp ? 'Create account' : 'Sign in';
  document.getElementById('auth-toggle-prompt').textContent = isSignUp
    ? 'Already have an account?'
    : 'Don\'t have an account?';
  document.getElementById('btn-auth-toggle-mode').textContent = isSignUp ? 'Sign in' : 'Create account';
  document.getElementById('device-link-area').classList.toggle('hidden', isSignUp || !serverAllowsTvLogin());
}

document.getElementById('btn-auth-toggle-mode').addEventListener('click', () => {
  isSignUp = !isSignUp;
  cancelDeviceLink();
  document.getElementById('auth-error').classList.add('hidden');
  syncAuthModeUi();
});

document.getElementById('btn-toggle-pass').addEventListener('click', () => {
  const input = document.getElementById('auth-password');
  input.type = input.type === 'password' ? 'text' : 'password';
});

document.getElementById('btn-auth-submit').addEventListener('click', async () => {
  const email = document.getElementById('auth-email').value.trim();
  const password = document.getElementById('auth-password').value;
  const errEl = document.getElementById('auth-error');
  const btn = document.getElementById('btn-auth-submit');
  errEl.classList.add('hidden');
  if (!email || password.length < 6) {
    errEl.textContent = 'Enter a valid email and password (minimum 6 characters).';
    errEl.classList.remove('hidden');
    return;
  }
  btn.disabled = true;
  const prevLabel = btn.textContent;
  btn.textContent = isSignUp ? 'Creating account…' : 'Signing in…';
  try {
    const res = await invoke(isSignUp ? 'sign_up_email' : 'sign_in_email', { email, password });
    await handleAuthenticated(res);
  } catch (e) {
    errEl.textContent = String(e);
    errEl.classList.remove('hidden');
  } finally {
    btn.disabled = false;
    btn.textContent = prevLabel;
  }
});

['auth-email', 'auth-password'].forEach((id) => {
  document.getElementById(id)?.addEventListener('keydown', (e) => {
    if (e.key === 'Enter') {
      e.preventDefault();
      document.getElementById('btn-auth-submit')?.click();
    }
  });
});

document.getElementById('btn-auth-guest').addEventListener('click', async () => {
  const errEl = document.getElementById('auth-error');
  errEl.classList.add('hidden');
  try {
    const res = await invoke('continue_as_guest');
    await enterMainApp(res);
  } catch (e) {
    errEl.textContent = String(e);
    errEl.classList.remove('hidden');
  }
});

function cancelDeviceLink() {
  if (devicePollTimer) {
    clearInterval(devicePollTimer);
    devicePollTimer = null;
  }
  document.getElementById('device-link-waiting').classList.add('hidden');
  document.getElementById('device-link-area').classList.toggle('hidden', isSignUp || !serverAllowsTvLogin());
}

document.getElementById('btn-device-link').addEventListener('click', async () => {
  const errEl = document.getElementById('auth-error');
  errEl.classList.add('hidden');
  try {
    const info = await invoke('start_device_link');
    document.getElementById('device-link-area').classList.add('hidden');
    document.getElementById('device-link-waiting').classList.remove('hidden');
    document.getElementById('device-link-code').textContent = info.user_code;
    const urlEl = document.getElementById('device-link-url');
    urlEl.href = info.verification_uri_complete;
    urlEl.textContent = info.verification_uri_complete.replace(/^https?:\/\//, '').split('?')[0];
    document.getElementById('device-link-status').textContent = 'Waiting for approval…';

    const intervalMs = Math.max(2, Math.min(10, info.poll_interval_seconds || 5)) * 1000;
    devicePollTimer = setInterval(async () => {
      try {
        const poll = await invoke('poll_device_link', {
          deviceCode: info.device_code,
          nonce: info.nonce,
        });
        if (poll.status === 'approved' && poll.auth) {
          cancelDeviceLink();
          await handleAuthenticated(poll.auth);
        } else if (poll.status !== 'pending') {
          document.getElementById('device-link-status').textContent = `Status: ${poll.status}`;
          clearInterval(devicePollTimer);
          devicePollTimer = null;
        }
      } catch (err) {
        document.getElementById('device-link-status').textContent = String(err);
      }
    }, intervalMs);
  } catch (e) {
    errEl.textContent = String(e);
    errEl.classList.remove('hidden');
  }
});

document.getElementById('btn-device-link-cancel').addEventListener('click', cancelDeviceLink);

document.getElementById('btn-server-menu').addEventListener('click', (e) => {
  e.stopPropagation();
  document.getElementById('server-menu-dropdown').classList.toggle('hidden');
});
document.addEventListener('click', () => {
  document.getElementById('server-menu-dropdown').classList.add('hidden');
});
function applyConfiguredServer(srv) {
  cancelDeviceLink();
  applyServerConfig(srv);
  if (authState) {
    authState = {
      ...authState,
      signed_in: false,
      is_guest: false,
      email: null,
      user_id: null,
      profiles: [],
      server: srv,
    };
  }
}

document.getElementById('btn-use-official-server').addEventListener('click', async () => {
  try {
    const srv = await invoke('configure_server', { serverUrl: null });
    applyConfiguredServer(srv);
    showToast('Connected to the official server.');
  } catch (e) {
    showToast(String(e));
  }
});
document.getElementById('btn-open-custom-server').addEventListener('click', () => {
  document.getElementById('custom-server-modal').classList.remove('hidden');
});
document.getElementById('btn-custom-server-cancel').addEventListener('click', () => {
  document.getElementById('custom-server-modal').classList.add('hidden');
});
document.getElementById('btn-custom-server-connect').addEventListener('click', async () => {
  const url = document.getElementById('custom-server-input').value.trim();
  const err = document.getElementById('custom-server-error');
  err.classList.add('hidden');
  if (!url) {
    err.textContent = 'Enter a server URL.';
    err.classList.remove('hidden');
    return;
  }
  try {
    const srv = await invoke('configure_server', { serverUrl: url });
    applyConfiguredServer(srv);
    document.getElementById('custom-server-modal').classList.add('hidden');
    showToast('Custom server configured.');
  } catch (e) {
    err.textContent = String(e);
    err.classList.remove('hidden');
  }
});

// --- PROFILES ---
async function handleAuthenticated(status) {
  authState = status;
  if (status.profiles && status.profiles.length > 0) {
    renderProfilePicker(status.profiles);
    showView('view-profiles');
  } else {
    await enterMainApp(status);
  }
}

function addonCatalogSignature(addons) {
  return (addons || [])
    .filter((a) => a.enabled)
    .flatMap((a) => (a.manifest?.catalogs || [])
      .filter((c) => !(c.extra || []).some((e) => e.name === 'search' && e.is_required))
      .map((c) => `${a.manifest_url}|${c.type}|${c.id}`))
    .slice(0, 18)
    .join(';');
}

async function switchToProfile(idx, fromPicker) {
  if (switchingProfile) return;
  switchingProfile = true;
  await pendingSettingsSave;
  if (libraryCollections) libraryCollections.open = false;
  clearAccountCollections();
  document.getElementById('profile-switcher-stack')?.classList.add('hidden');
  window.resetBackupEditor?.();
  authState.active_profile_index = idx;
  if (fromPicker) {
    showView('view-app');
  }
  updateProfileUi();
  updateAccountSettingsUi();
  document.getElementById('home-catalogs-container').innerHTML = '';
  document.getElementById('home-cw-container').classList.add('hidden');
  if (typeof clearHomeCollections === 'function') clearHomeCollections();
  try {
    await invoke('select_profile', { profileIndex: idx });
    applySettingsToUi(await invoke('load_settings'));
    if (activeTabName() === 'live') window.openLiveTv();
    const homeTask = refreshHomeProgressive(false);
    const simklTask = simklLoadProfile();
    await Promise.all([
      homeTask,
      simklTask,
      refreshWatchedKeys(),
      refreshLibraryState(),
      refreshFollowedPeople(),
      refreshAddons(),
      refreshPluginsState(),
      refreshContinueWatching(),
    ]);
  } finally {
    switchingProfile = false;
  }
}

function profileAvatarUrl(profile) {
  return [profile?.avatar_url, profile?.avatarUrl, profile?.avatar_id]
    .map(value => typeof value === 'string' ? value.trim() : '')
    .find(value => /^(https?:\/\/|data:image\/)/i.test(value)) || profile?.avatar_url || '';
}

function renderProfilePicker(profiles) {
  const grid = document.getElementById('profiles-grid');
  grid.innerHTML = profiles.map((p) => `\r\n    <button class="profile-card" data-profile-index="${p.profile_index}">\r\n      <div class="profile-avatar-lg" style="background:${esc(p.avatar_color_hex || '#1E88E5')}">\r\n        ${profileAvatarUrl(p) ? `<img referrerpolicy="no-referrer" src="${esc(profileAvatarUrl(p))}" alt="" onerror="this.remove()" />` : esc((p.name || 'P').charAt(0).toUpperCase())}\r\n      </div>\r\n      <span>${esc(p.name || `Profile ${p.profile_index}`)}</span>\r\n    </button>\r\n  `).join('');

  grid.querySelectorAll('[data-profile-index]').forEach((btn) => {
    btn.addEventListener('click', () => {
      switchToProfile(Number(btn.dataset.profileIndex), true);
    });
  });
}

document.getElementById('btn-profiles-signout').addEventListener('click', async () => {
  ++simklGeneration;
  simklAccount = {};
  await invoke('sign_out');
  showView('view-auth');
});

function homeSnapshotKey() {
  return `nuvio_home_snapshot_p${authState?.active_profile_index || 1}`;
}

function readHomeSnapshot() {
  try {
    const parsed = JSON.parse(localStorage.getItem(homeSnapshotKey()) || 'null');
    return Array.isArray(parsed) && parsed.length ? parsed : null;
  } catch {
    return null;
  }
}

function writeHomeSnapshot() {
  try {
    const list = Array.from(homeSectionsMap.values()).sort((a, b) => a.order - b.order);
    if (!list.length) return;
    localStorage.setItem(homeSnapshotKey(), JSON.stringify(list));
  } catch {
    // Quota/storage errors are non-fatal
  }
}

// Ajustes → Layout → Home layout: define de qual catálogo vem o hero.
// Vazio/"auto" = primeira linha da Home (comportamento antigo).
function heroSectionAllowed(sec) {
  const source = appSettings?.home_hero_source || 'auto';
  if (!source || source === 'auto') return true;
  return sec.key === source;
}

function applyHeroFromSection(sec) {
  if (!heroSectionAllowed(sec)) return false;
  const source = appSettings?.home_hero_source || 'auto';
  const isAuto = !source || source === 'auto';
  if (isAuto && heroItems.length) return false;
  const candidates = (sec.items || []).filter((i) => i.banner || i.poster).slice(0, 8);
  if (!candidates.length) return false;
  heroItems = candidates;
  heroIdx = 0;
  renderHero();
  return true;
}

function renderHomeSectionsChunked(shelvesContainer, sections, gen, onHeroReady) {
  if (!sections || !sections.length) return;
  const sorted = [...sections].sort((a, b) => a.order - b.order);

  const applySection = (sec) => {
    if (gen !== homeRunGen) return;
    document.getElementById('home-loading-note')?.remove();
    const prev = homeSectionsMap.get(sec.order);
    const sameContent = prev && catalogSectionDigest(prev) === catalogSectionDigest(sec);
    homeSectionsMap.set(sec.order, sec);

    if (applyHeroFromSection(sec) && onHeroReady) onHeroReady();

    if (!sameContent || !shelvesContainer.querySelector(`.shelf-section[data-order="${sec.order}"]`)) {
      appendShelfOrdered(shelvesContainer, sec);
    }
  };

  // Paint hero + top 4 visible shelves immediately in frame 0, then remaining in chunks
  const immediateCount = Math.min(4, sorted.length);
  for (let i = 0; i < immediateCount; i += 1) {
    applySection(sorted[i]);
  }
  if (sorted.length <= immediateCount) return;

  let idx = immediateCount;
  const pump = () => {
    if (gen !== homeRunGen) return;
    const end = Math.min(idx + 4, sorted.length);
    for (; idx < end; idx += 1) {
      applySection(sorted[idx]);
    }
    if (idx < sorted.length) {
      requestAnimationFrame(pump);
    }
  };
  requestAnimationFrame(pump);
}

async function enterMainApp(status) {
  window.resetBackupEditor?.();
  applySettingsToUi(await invoke('load_settings'));
  if (libraryCollections) libraryCollections.open = false;
  clearAccountCollections();
  authState = status;
  showView('view-app');
  updateProfileUi();
  updateAccountSettingsUi();
  logUiTiming(`boot: vista principal aberta em +${Math.round(performance.now())} ms`);

  // Renderiza o último snapshot local na hora enquanto busca/revalida em paralelo.
  const cachedAddonsTask = invoke('list_addons').catch(() => []);
  const homeTask = refreshHomeProgressive(false);
  const cachedAddons = await cachedAddonsTask;
  const preSyncSig = addonCatalogSignature(cachedAddons);
  if (cachedAddons.length) renderAddonsList(cachedAddons);

  const profileSyncTask = (status.signed_in && status.active_profile_index != null)
    ? invoke('select_profile', { profileIndex: status.active_profile_index })
      .then((synced) => {
        renderAddonsList(synced);
        if (addonCatalogSignature(synced) !== preSyncSig) {
          return refreshHomeProgressive(true);
        }
      })
      .catch((error) => {
        console.error('Failed to sync profile addons', error);
      })
    : refreshAddons();

  const simklTask = simklLoadProfile().then(() => {
    if (simklUses('library') || simklUses('progress')) {
      return simklRefreshViews();
    }
  });

  await Promise.all([
    homeTask,
    profileSyncTask,
    simklTask,
    refreshWatchedKeys(),
    refreshLibraryState().then(() => {
      preloadLibraryCalendar();
    }),
    refreshContinueWatching(),
  ]);
  setTimeout(() => {
    refreshFollowedPeople();
    refreshPluginsState();
  }, 60);
  if (appSettings?.services?.discord_enabled) {
    syncDiscord(true);
    setTimeout(() => syncDiscord(true), 3000);
    setTimeout(() => syncDiscord(true), 8000);
  }
}

function updateProfileUi() {
  const profiles = authState?.profiles || [];
  const active = profiles.find((p) => p.profile_index === authState?.active_profile_index) || profiles[0];
  const name = active?.name || 'Local';
  const color = active?.avatar_color_hex || 'var(--accent)';
  const avatarInner = profileAvatarUrl(active)
    ? `<img referrerpolicy="no-referrer" src="${esc(profileAvatarUrl(active))}" alt="" onerror="this.remove()" />`
    : esc(name.charAt(0).toUpperCase());

  const sbAvatar = document.getElementById('sidebar-avatar');
  sbAvatar.style.background = color;
  sbAvatar.innerHTML = avatarInner;
  document.getElementById('sidebar-profile-name').textContent = name;

  const tnAvatar = document.getElementById('topnav-avatar');
  tnAvatar.style.background = color;
  tnAvatar.innerHTML = avatarInner;
  document.getElementById('topnav-profile-name').textContent = name;

  const stack = document.getElementById('profile-switcher-stack');
  const activeIdx = authState?.active_profile_index;
  stack.innerHTML = profiles.length
    ? '<div class="switcher-title">Switch profile</div>' + profiles.map((p) => {
      const isActive = p.profile_index === activeIdx;
      const label = p.name || `Profile ${p.profile_index}`;
      const avatar = profileAvatarUrl(p)
        ? `<img referrerpolicy="no-referrer" src="${esc(profileAvatarUrl(p))}" alt="" onerror="this.remove()" />`
        : esc(label.charAt(0).toUpperCase());
      return `\r\n        <button class="switcher-row${isActive ? ' active' : ''}" data-switch-idx="${p.profile_index}" type="button">\r\n          <span class="mini-avatar" style="background:${esc(p.avatar_color_hex || '#1E88E5')}">${avatar}</span>\r\n          <span class="switcher-name">${esc(label)}</span>\r\n          ${isActive ? '<span class="switcher-check" aria-hidden="true">✓</span>' : ''}\r\n        </button>\r\n      `;
    }).join('')
    : '<div class="switcher-title">No profile found</div>';
  stack.querySelectorAll('[data-switch-idx]').forEach((btn) => {
    btn.addEventListener('click', () => {
      stack.classList.add('hidden');
      switchToProfile(Number(btn.dataset.switchIdx), false);
    });
  });
}

function positionProfileSwitcher(anchor) {
  const stack = document.getElementById('profile-switcher-stack');
  const trigger = anchor || document.getElementById('btn-sidebar-profile');
  if (!stack || !trigger) return;
  const rect = trigger.getBoundingClientRect();
  const margin = 10;
  stack.classList.remove('hidden');
  const width = stack.offsetWidth;
  const height = stack.offsetHeight;
  let left;
  let top;
  if (trigger.id === 'btn-topnav-profile') {
    left = rect.right - width;
    top = rect.bottom + 8;
  } else {
    left = rect.right + margin;
    top = rect.top;
  }
  // No celular o gatilho fica na barra inferior: abre o menu acima dele, sem
  // cobrir a navegação (antes o toque caía em Ajustes quando o popup saía da tela).
  if (rect.bottom > window.innerHeight - 80) {
    left = Math.min(Math.max(12, rect.left), Math.max(12, window.innerWidth - width - 12));
    top = rect.top - height - margin;
  }
  if (left + width > window.innerWidth - 12) left = Math.max(12, rect.left - width - margin);
  left = Math.max(12, left);
  if (top + height > window.innerHeight - 12) top = Math.max(12, window.innerHeight - height - 12);
  stack.style.left = `${Math.round(left)}px`;
  stack.style.top = `${Math.round(top)}px`;
}

function setProfileSwitcherOpen(open, anchor) {
  const stack = document.getElementById('profile-switcher-stack');
  if (!stack) return;
  if (open) positionProfileSwitcher(anchor);
  else stack.classList.add('hidden');
}

const mobileNavigation = window.matchMedia('(max-width: 720px), (hover: none) and (pointer: coarse)');
function syncProfileButtonTitle() {
  document.getElementById('btn-sidebar-profile').title = mobileNavigation.matches ? 'Settings' : 'Switch profile';
}
mobileNavigation.addEventListener('change', syncProfileButtonTitle);
syncProfileButtonTitle();

document.getElementById('btn-sidebar-profile').addEventListener('click', (event) => {
  event.stopPropagation();
  if (mobileNavigation.matches) {
    setTab('settings');
    return;
  }
  const stack = document.getElementById('profile-switcher-stack');
  setProfileSwitcherOpen(stack.classList.contains('hidden'), event.currentTarget);
});

document.addEventListener('click', (event) => {
  const stack = document.getElementById('profile-switcher-stack');
  if (!stack || stack.classList.contains('hidden')) return;
  if (stack.contains(event.target) || event.target.closest?.('#btn-sidebar-profile, #btn-topnav-profile')) return;
  stack.classList.add('hidden');
});

document.addEventListener('keydown', (event) => {
  if (event.key === 'Escape') document.getElementById('profile-switcher-stack')?.classList.add('hidden');
});

window.addEventListener('resize', () => {
  document.getElementById('profile-switcher-stack')?.classList.add('hidden');
});

document.getElementById('btn-topnav-profile').addEventListener('click', (event) => {
  event.stopPropagation();
  if (!authState?.profiles?.length) return;
  // Quick switch popup (like NuvioMobile-Enhanced's profile tab); the full
  // picker stays available from Ajustes → Trocar perfil.
  setProfileSwitcherOpen(true, event.currentTarget);
});

// --- VOLTAR DO ANDROID ---
// Sem um listener de "back-button" o Tauri fecha a atividade; com ele, o app
// navega de volta (detalhes → lista anterior, player → tela anterior, etc.).
async function registerAndroidBackButton() {
  const tauri = window.__TAURI__;
  if (!tauri) return;
  // Tauri 2.9+ expõe oficialmente o botão voltar do Android em app.onBackButtonPress.
  // (Ouvir "app/back-button" via addPluginListener não registra nada e o sistema
  //  não sabe que o app quer tratar o voltar.)
  try {
    if (typeof tauri.app?.onBackButtonPress === 'function') {
      await tauri.app.onBackButtonPress(() => { handleBackNavigation(); });
      return;
    }
  } catch (error) {
    console.warn('back-button (onBackButtonPress) unavailable', error);
  }
  const core = tauri.core;
  if (!core?.addPluginListener) return;
  for (const eventName of ['back-button', 'backButton']) {
    try {
      await core.addPluginListener('app', eventName, () => { handleBackNavigation(); });
      return;
    } catch {
      // Tenta o próximo nome; no desktop não existe nenhum dos dois.
    }
  }
}

// --- CARDS DE RASTREAMENTO (SIMKL / MDBLIST) ---
// Padrão do Nuvio Mobile: cartão fechado com logo, status e seta.
function initTrackerCards() {
  const cards = Array.from(document.querySelectorAll('.tracker-card'));
  if (!cards.length) return;
  const startOpen = false;
  cards.forEach((card) => {
    const head = card.querySelector('[data-tracker-toggle]');
    if (!head) return;
    const setOpen = (open) => {
      card.classList.toggle('is-open', open);
      head.setAttribute('aria-expanded', open ? 'true' : 'false');
    };
    setOpen(startOpen);
    head.addEventListener('click', () => setOpen(!card.classList.contains('is-open')));
  });
}
initTrackerCards();

document.querySelectorAll('.sidebar-item, .topnav-item').forEach((btn) => {
  btn.addEventListener('click', () => setTab(btn.dataset.tab, { resetHistory: true }));
});

// --- WATCHED & LIBRARY STATE ---
let mdblistLibraryCache = { lists: [], items: [], error: null };
let mdblistProgressCache = { watchedKeys: [], cards: [], error: null };
let mdblistProgressTask = null;
let mdblistScrobbleQueue = Promise.resolve();

function activeLibrarySource() {
  const src = appSettings?.library_source;
  if (src === 'mdblist') return 'mdblist';
  if (src === 'simkl') return simklAccount?.connected ? 'simkl' : 'default';
  if (src === 'default') return 'default';
  if (simklAccount?.connected && simklAccount?.sources?.library === 'simkl') return 'simkl';
  return 'default';
}

function activeProgressSource() {
  const src = appSettings?.progress_source;
  if (src === 'mdblist') return 'mdblist';
  if (src === 'simkl') return simklAccount?.connected ? 'simkl' : 'default';
  if (src === 'default') return 'default';
  if (simklAccount?.connected && simklAccount?.sources?.progress === 'simkl') return 'simkl';
  return 'default';
}

function mdblistMatchesCard(card, id) {
  if (!card || !id) return false;
  if (card.content_id === id) return true;
  const ids = card.media_ids || {};
  if (/^tt\d+$/.test(id)) return String(ids.imdb || '') === id;
  const parts = /^(imdb|tmdb|tvdb|trakt):(.+)$/.exec(id);
  return parts ? String(ids[parts[1]] || '') === parts[2] : false;
}

function clearMdblistState() {
  mdblistLibraryCache = { lists: [], items: [], error: null };
  mdblistProgressCache = { watchedKeys: [], cards: [], error: null };
  mdblistProgressTask = null;
}

function refreshMdblistProgress(force = false) {
  if (mdblistProgressTask && !force) return mdblistProgressTask;
  const task = invoke('mdblist_progress_sync', { force: Boolean(force) })
    .then((snap) => {
      mdblistProgressCache = {
        watchedKeys: Array.isArray(snap?.watched_keys) ? snap.watched_keys : [],
        cards: Array.isArray(snap?.continue_watching) ? snap.continue_watching : [],
        error: null,
      };
      return mdblistProgressCache;
    })
    .catch((e) => {
      mdblistProgressCache = { watchedKeys: [], cards: [], error: String(e) };
      throw e;
    })
    .finally(() => {
      if (mdblistProgressTask === task) mdblistProgressTask = null;
    });
  mdblistProgressTask = task;
  return task;
}

function mdblistSendScrobble(ctx, st, stop = false) {
  if (activeProgressSource() !== 'mdblist' || !ctx?.contentId || !st || st.loading || !(st.duration_secs > 10)) return;
  if (ctx.mediaType !== 'movie' && (ctx.season == null || ctx.episode == null)) return;
  const action = stop || st.ended ? 'stop' : st.paused ? 'pause' : 'start';
  const percent = Math.min(100, Math.max(0, (100 * st.position_secs) / st.duration_secs));
  if (ctx.mdblistLastAction === 'stop') return mdblistScrobbleQueue;
  if (ctx.mdblistLastAction === action && (action !== 'start' || Date.now() - (ctx.mdblistAt || 0) < 60000)) {
    return;
  }
  ctx.mdblistAt = Date.now();
  ctx.mdblistLastAction = action;
  mdblistScrobbleQueue = mdblistScrobbleQueue.then(async () => {
    if (activeProgressSource() !== 'mdblist') return;
    await invoke('mdblist_scrobble', {
      action,
      mediaType: ctx.mediaType === 'movie' ? 'movie' : 'series',
      id: ctx.contentId,
      season: ctx.season ?? null,
      episode: ctx.episode ?? null,
      progress: percent,
    });
    if (action === 'stop') {
      await refreshMdblistProgress(true).catch(() => {});
      await Promise.all([refreshWatchedKeys(), refreshContinueWatching()]);
      refreshPosterWatchedBadges();
    }
  }).catch((e) => {
    if (ctx.mdblistLastAction === action) ctx.mdblistLastAction = null;
    if (!ctx.mdblistErrorShown) {
      ctx.mdblistErrorShown = true;
      showToast('Failed to send playback to MDBList. ' + String(e));
    }
  });
  return mdblistScrobbleQueue;
}

async function refreshWatchedKeys() {
  try {
    const source = activeProgressSource();
    if (source === 'mdblist') {
      await refreshMdblistProgress(false);
      watchedSet = new Set(mdblistProgressCache.watchedKeys || []);
      return;
    }
    const keys = source === 'simkl' ? simklWatchedKeys() : await invoke('list_watched_keys');
    watchedSet = new Set(keys || []);
  } catch {
    // Non-fatal
  }
}

async function refreshLibraryState(force = false) {
  try {
    if (typeof refreshLibraryStatusMap === 'function') await refreshLibraryStatusMap(force);
    const source = activeLibrarySource();
    if (source === 'mdblist') {
      const snap = await invoke('mdblist_library_sync', { force: Boolean(force) });
      mdblistLibraryCache = {
        lists: Array.isArray(snap?.lists) ? snap.lists : [],
        items: Array.isArray(snap?.items) ? snap.items : [],
        error: null,
      };
      libraryRawItems = mdblistLibraryCache.items;
      librarySet = new Set(libraryRawItems.map((it) => libKey(it.content_id || it.id, it.content_type || it.type)));
      for (const item of libraryRawItems) {
        for (const [k, v] of Object.entries(item.media_ids || {})) {
          if (v && k !== 'slug') {
            librarySet.add(libKey(k === 'imdb' ? String(v) : `${k}:${v}`, item.content_type));
          }
        }
      }
      return;
    }

    mdblistLibraryCache = { lists: [], items: [], error: null };
    const items = source === 'simkl' ? simklLibrary() : await invoke('pull_account_library');
    libraryRawItems = Array.isArray(items) ? items : [];
    librarySet = new Set(libraryRawItems.map((it) => libKey(it.content_id || it.id, it.content_type || it.type)));
    if (source === 'simkl') {
      for (const item of libraryRawItems) {
        for (const [k,id] of Object.entries(item.media.ids || {})) {
          if (id && k !== 'slug') librarySet.add(libKey(k === 'imdb' ? id : k + ':' + id, item.content_type));
        }
      }
    }
  } catch (e) {
    mdblistLibraryCache = { lists: [], items: [], error: String(e) };
    libraryRawItems = [];
    librarySet = new Set();
  }
}

async function toggleItemLibrary(meta) {
  const payload = {
    content_id: meta.id,
    content_type: meta.type || 'movie',
    name: meta.name || meta.title || 'Untitled',
    poster: meta.poster || null,
    background: meta.banner || meta.background || null,
    logo: meta.logo || null,
    description: meta.description || null,
    release_info: meta.release_info || meta.releaseInfo || null,
    imdb_rating: meta.imdb_rating || meta.imdbRating || null,
    added_at: Date.now(),
  };
  let saved;
  const source = activeLibrarySource();
  if (source === 'mdblist') {
    saved = !librarySet.has(libKey(meta.id, meta.type));
    const listSelect = document.getElementById('library-mdblist-list');
    const selectedList = listSelect && !listSelect.classList.contains('hidden') ? listSelect.value : 'watchlist';
    const targetList = selectedList === 'all' ? 'watchlist' : selectedList;
    try {
      await invoke('mdblist_library_mutate', {
        listKey: targetList,
        action: saved ? 'add' : 'remove',
        mediaType: meta.type || 'movie',
        id: meta.id,
      });
    } catch (e) {
      showToast(String(e));
      return !saved;
    }
    await refreshLibraryState(true);
    showToast(saved ? 'Added to MDBList' : 'Removed from MDBList');
    return saved;
  }
  if (source === 'simkl') {
    saved = !librarySet.has(libKey(meta.id,meta.type));
    if (!saved && !(await confirmDialog('Remove from Simkl?', 'Simkl will also remove this title\'s history when you remove it from your list.'))) return true;
    try { await simklMutate(saved ? 'library_add' : 'remove', meta.id, meta.type, saved ? {to:'plantowatch'} : {}); }
    catch(e) {showToast(String(e)); return !saved;}
  } else {
    saved = await invoke('toggle_library_item', { item: payload });
    // Biblioteca nativa: entra como "Planejando assistir" e perde o status ao sair.
    if (typeof setLibraryItemStatus === 'function') {
      await setLibraryItemStatus(
        { content_id: meta.id, content_type: meta.type || 'movie' },
        saved ? 'planned' : null,
        { silent: true, skipTrackers: true }
      );
    }
  }
  await refreshLibraryState();
  showToast(saved ? 'Added to Library' : 'Removed from Library');
  return saved;
}

async function toggleItemWatched(contentId, contentType, title, season = null, episode = null) {
  const progressSource = activeProgressSource();
  if (progressSource === 'mdblist') {
    const key = epWatchKey(contentId, season, episode);
    const watched = !watchedSet.has(key);
    try {
      await invoke('mdblist_watched_mutate', {
        remove: !watched,
        mediaType: contentType === 'movie' ? 'movie' : 'series',
        id: contentId,
        season: season ?? null,
        episode: episode ?? null,
      });
      await refreshMdblistProgress(true);
      await refreshWatchedKeys();
      showToast(watched ? 'Marked as watched on MDBList' : 'Marked as unwatched on MDBList');
      return watched;
    } catch (e) {
      showToast(String(e));
      return !watched;
    }
  }
  if (progressSource === 'simkl') {
    const key = epWatchKey(contentId,season,episode);
    const watched = !watchedSet.has(key);
    const fields = season != null && episode != null
      ? {seasons:[{number:season, episodes:[{number:episode}]}], ...(simklFindEntry(contentId)?.bucket === 'anime' ? {use_tvdb_anime_seasons:true} : {})}
      : watched && contentType === 'series' ? {status:'completed'} : {};
    try {
      await simklMutate(watched ? 'history_add' : 'history_remove', contentId,contentType,fields);
      await refreshWatchedKeys();
      return watched;
    } catch(e) {showToast(String(e)); return !watched;}
  }
  const watched = await invoke('toggle_watched_item', {
    contentId,
    contentType: contentType || 'movie',
    title: title || contentId,
    season,
    episode,
  });
  const key = epWatchKey(contentId, season, episode);
  if (watched) watchedSet.add(key);
  else watchedSet.delete(key);
  // Concluir um filme (ou a série inteira) move o título para "Concluído"
  // na biblioteca e nos serviços conectados.
  if (watched && season == null && episode == null && typeof syncLibraryStatusFromWatch === 'function') {
    syncLibraryStatusFromWatch(contentId, contentType || 'movie', { completed: true }).catch(() => {});
  }
  showToast(watched ? 'Marked as watched' : 'Marked as unwatched');
  return watched;
}

// --- HOVER PREVIEW & RIGHT-CLICK CONTEXT MENU ---
function hideHoverPreview() {
  clearTimeout(hoverPreviewTimer);
  hoverPreviewTimer = null;
  hoverPreviewItem = null;
  document.getElementById('hover-preview-popup')?.classList.add('hidden');
}

function hoverTypeLabel(mediaType) {
  const t = String(mediaType || '').toLowerCase();
  if (t === 'series' || t === 'tv') return 'Series';
  if (t === 'anime') return 'Anime';
  if (t === 'movie') return 'Movie';
  return t ? t.charAt(0).toUpperCase() + t.slice(1) : '';
}

function renderHoverPreviewContent(popup, item, meta) {
  const m = meta || {};
  const inLib = librarySet.has(libKey(item.id, item.type));
  const isWatched = watchedSet.has(item.id);
  const horizontalArtwork = optimizeBackdropUrl(m.background || m.banner || m.landscapePoster || item.banner || '', 780);
  const artwork = horizontalArtwork || optimizePosterUrl(item.poster || m.poster || '', 500);
  const isPosterFallback = !horizontalArtwork && Boolean(artwork);
  const logo = m.logo || item.logo || '';
  const title = m.name || item.name || '';
  const release = m.releaseInfo || item.release_info || '';
  const imdb = m.imdbRating || item.imdb_rating || '';
  const genres = Array.isArray(m.genres) && m.genres.length
    ? m.genres
    : (Array.isArray(item.genres) ? item.genres : []);
  const desc = m.description || item.description || '';
  const metaParts = [
    hoverTypeLabel(m.type || item.type),
    release,
    imdb ? `IMDb ${imdb}` : '',
  ].filter(Boolean);

  const icoCheck = '<svg viewBox="0 0 24 24" width="16" height="16"><path fill="currentColor" d="m9 16.2-3.5-3.5 1.4-1.4L9 13.4l7.1-7.1 1.4 1.4z"/></svg>';
  const icoPlus = '<svg viewBox="0 0 24 24" width="17" height="17"><path fill="currentColor" d="M19 13h-6v6h-2v-6H5v-2h6V5h2v6h6z"/></svg>';
  const icoArrow = '<svg viewBox="0 0 24 24" width="15" height="15"><path fill="currentColor" d="M12 4l-1.41 1.41L16.17 11H4v2h12.17l-5.58 5.59L12 20l8-8z"/></svg>';

  popup.innerHTML = `\r\n    <div class="hover-preview-media">\r\n      ${artwork ? `<img class="hover-preview-bg ${isPosterFallback ? 'is-poster-fallback' : ''}" src="${esc(artwork)}" alt="" />` : ''}\r\n      <div class="hover-preview-media-scrim"></div>\r\n      ${isWatched ? `<span class="hover-preview-watched-pill" title="Watched">${icoCheck}</span>` : ''}\r\n      ${logo ? `<img class="hover-preview-logo" src="${esc(logo)}" alt="${esc(title)}" />` : `<div class="hover-preview-media-title">${esc(title)}</div>`}\r\n    </div>\r\n    <div class="hover-preview-body">\r\n      ${metaParts.length ? `<div class="hover-preview-meta-line">${esc(metaParts.join(' • '))}</div>` : ''}\r\n      ${genres.length ? `<div class="hover-preview-genres">${esc(genres.slice(0, 3).join(' • '))}</div>` : ''}\r\n      ${desc ? `<div class="hover-preview-desc">${esc(desc)}</div>` : ''}\r\n      <div class="hover-preview-actions">\r\n        <button class="btn-accent hover-preview-primary-btn" id="hp-open-btn" type="button"><span>View details</span>${icoArrow}</button>\r\n        <button class="hover-preview-icon-btn ${isWatched ? 'is-active' : ''}" id="hp-watch-btn" type="button" title="${isWatched ? 'Mark as unwatched' : 'Mark as watched'}" aria-label="Mark as watched">${icoCheck}</button>\r\n        <button class="hover-preview-icon-btn ${inLib ? 'is-active' : ''}" id="hp-lib-btn" type="button" title="${inLib ? 'Remove from library' : 'Add to library'}" aria-label="Library">${inLib ? icoCheck : icoPlus}</button>\r\n      </div>\r\n    </div>\r\n  `;

  document.getElementById('hp-open-btn').onclick = () => {
    hideHoverPreview();
    openDetailsPage(item);
  };
  document.getElementById('hp-watch-btn').onclick = async (e) => {
    const btn = e.currentTarget;
    const watched = await toggleItemWatched(item.id, item.type, title);
    btn.classList.toggle('is-active', watched);
    btn.title = watched ? 'Mark as unwatched' : 'Mark as watched';
    const mediaEl = popup.querySelector('.hover-preview-media');
    const existingPill = mediaEl?.querySelector('.hover-preview-watched-pill');
    if (watched && mediaEl && !existingPill) {
      mediaEl.insertAdjacentHTML('beforeend', `<span class="hover-preview-watched-pill" title="Watched">${icoCheck}</span>`);
    } else if (!watched && existingPill) {
      existingPill.remove();
    }
  };
  document.getElementById('hp-lib-btn').onclick = async (e) => {
    const btn = e.currentTarget;
    const saved = await toggleItemLibrary(item);
    btn.classList.toggle('is-active', saved);
    btn.innerHTML = saved ? icoCheck : icoPlus;
    btn.title = saved ? 'Remove from library' : 'Add to library';
  };
}

function showHoverPreviewForCard(cardEl, item) {
  if (!appSettings?.hover_preview_enabled) return;
  const popup = document.getElementById('hover-preview-popup');
  const rect = cardEl.getBoundingClientRect();
  const pw = 400;
  let left = rect.left + rect.width / 2 - pw / 2;
  left = Math.max(18, Math.min(window.innerWidth - pw - 18, left));
  let top = rect.top - 18;
  if (top + 350 > window.innerHeight - 16) {
    top = Math.max(16, window.innerHeight - 366);
  }

  popup.style.left = `${left}px`;
  popup.style.top = `${top}px`;

  const cachedMeta = getCachedMetaDetails(item.type, item.id);
  renderHoverPreviewContent(popup, item, cachedMeta);
  popup.classList.remove('hidden');

  if (!cachedMeta && item.id && item.type) {
    fetchMetaDetailsCached(item.type, item.id)
      .then((meta) => {
        if (meta && hoverPreviewItem === item && !popup.classList.contains('hidden')) {
          renderHoverPreviewContent(popup, item, meta);
        }
      })
      .catch(() => {});
  }
}

const hoverPopupEl = document.getElementById('hover-preview-popup');
hoverPopupEl.addEventListener('mouseleave', hideHoverPreview);

document.getElementById('episode-actions').addEventListener('click', event => {
  if (event.target !== event.currentTarget) return;
  const rect = event.target.getBoundingClientRect();
  if (event.clientX < rect.left || event.clientX > rect.right || event.clientY < rect.top || event.clientY > rect.bottom) event.target.close();
});

function closeContextMenu() {
  document.getElementById('poster-context-overlay')?.classList.add('hidden');
}

document.getElementById('poster-context-overlay').addEventListener('click', (e) => {
  if (e.target.id === 'poster-context-overlay') closeContextMenu();
});

function animateCardDisintegrate(cardEl) {
  if (!cardEl || !isMobileLayout()) return Promise.resolve();
  if (window.matchMedia?.('(prefers-reduced-motion: reduce)')?.matches) return Promise.resolve();
  cardEl.classList.add('nv-card-disintegrating');
  return new Promise((resolve) => setTimeout(resolve, 420));
}

function openPosterContextMenu(item, extraActions = [], sourceEl = null) {
  hideHoverPreview();
  const overlay = document.getElementById('poster-context-overlay');
  const card = document.getElementById('poster-context-card');
  const inLib = librarySet.has(libKey(item.id, item.type));
  const isWatched = watchedSet.has(item.id);
  const artUrl = item.poster || item.banner || '';
  const isLandscape = !item.poster && !!item.banner;
  const libStatus = inLib && typeof libraryItemStatus === 'function'
    ? libraryItemStatus({ content_id: item.id, content_type: item.type, entry: item.entry })
    : null;

  const icoInfo = '<svg viewBox="0 0 24 24" width="18" height="18"><path fill="currentColor" d="M11 7h2v2h-2zm0 4h2v6h-2zm1-9C6.48 2 2 6.48 2 12s4.48 10 10 10 10-4.48 10-10S17.52 2 12 2"/></svg>';
  const icoPlay = '<svg viewBox="0 0 24 24" width="18" height="18"><path fill="currentColor" d="M8 5v14l11-7z"/></svg>';
  const icoLib = inLib
    ? '<svg viewBox="0 0 24 24" width="18" height="18"><path fill="currentColor" d="m9 16.2-3.5-3.5 1.4-1.4L9 13.4l7.1-7.1 1.4 1.4z"/></svg>'
    : '<svg viewBox="0 0 24 24" width="18" height="18"><path fill="currentColor" d="M19 13h-6v6h-2v-6H5v-2h6V5h2v6h6z"/></svg>';
  const icoWatch = isWatched
    ? '<svg viewBox="0 0 24 24" width="18" height="18"><path fill="currentColor" d="M12 4.5C7 4.5 2.73 7.61 1 12c1.73 4.39 6 7.5 11 7.5s9.27-3.11 11-7.5c-1.73-4.39-6-7.5-11-7.5M12 17a5 5 0 1 1 0-10 5 5 0 0 1 0 10"/></svg>'
    : '<svg viewBox="0 0 24 24" width="18" height="18"><path fill="currentColor" d="M12 6.5c3.79 0 7.17 2.13 8.82 5.5-1.65 3.37-5.03 5.5-8.82 5.5S4.83 15.37 3.18 12C4.83 8.63 8.21 6.5 12 6.5m0-2C7 4.5 2.73 7.61 1 12c1.73 4.39 6 7.5 11 7.5s9.27-3.11 11-7.5c-1.73-4.39-6-7.5-11-7.5"/></svg>';
  const icoAct = '<svg viewBox="0 0 24 24" width="18" height="18"><path fill="currentColor" d="M19 6.41 17.59 5 12 10.59 6.41 5 5 6.41 10.59 12 5 17.59 6.41 19 12 13.41 17.59 19 19 17.59 13.41 12z"/></svg>';

  card.innerHTML = `\r\n    ${artUrl ? `<div class="context-zoom-poster-wrap ${isLandscape ? 'landscape' : ''}"><img src="${esc(artUrl)}" alt="" draggable="false" /></div>` : ''}\r\n    <div class="context-zoom-meta">\r\n      <div class="context-zoom-title">${esc(item.name || item.title)}</div>\r\n      ${item.release_info || item.type ? `<div class="context-zoom-sub">${esc(item.release_info || item.type)}</div>` : ''}\r\n    </div>\r\n    <div class="context-zoom-menu">\r\n      <button class="context-action-item" data-ctx-act="details">${icoInfo}<span>Open Details</span></button>\r\n      <button class="context-action-item" data-ctx-act="streams">${icoPlay}<span>Search Streams</span></button>\r\n      <button class="context-action-item" data-ctx-act="library">${icoLib}<span>${inLib ? 'Remove from Library' : 'Save to Library'}</span></button>\r\n      <button class="context-action-item" data-ctx-act="watched">${icoWatch}<span>${isWatched ? 'Mark as Unwatched' : 'Mark as Watched'}</span></button>\r\n      ${libStatus && typeof LIBRARY_STATUS_DEFS !== 'undefined' ? `\r\n        <label class="context-action-item context-status-row">\r\n          <span>Section</span>\r\n          <select data-ctx-status>\r\n            ${LIBRARY_STATUS_DEFS.map((def) => `<option value="${def.id}"${def.id === libStatus ? ' selected' : ''}>${esc(def.label)}</option>`).join('')}\r\n          </select>\r\n        </label>\r\n      ` : ''}\r\n      ${extraActions.map((act, i) => `<button class="context-action-item ${act.danger ? 'danger' : ''}" data-extra-idx="${i}">${icoAct}<span>${esc(act.label)}</span></button>`).join('')}\r\n    </div>\r\n  `;

  overlay.classList.remove('hidden');
  if (sourceEl && isMobileLayout() && !window.matchMedia?.('(prefers-reduced-motion: reduce)')?.matches) {
    const r = sourceEl.getBoundingClientRect();
    const cr = card.getBoundingClientRect();
    if (r.width > 0 && cr.width > 0) {
      const dx = (r.left + r.width / 2) - (cr.left + cr.width / 2);
      const dy = (r.top + r.height / 2) - (cr.top + cr.height / 2);
      const scale = Math.max(0.35, Math.min(0.85, r.width / cr.width));
      card.animate(
        [
          { opacity: 0.35, transform: `translate(${dx}px, ${dy}px) scale(${scale})` },
          { opacity: 1, transform: 'translate(0px, 0px) scale(1)' },
        ],
        { duration: 240, easing: 'cubic-bezier(0.2, 0.8, 0.2, 1)' },
      );
    }
  }

  card.querySelector('[data-ctx-act="details"]').onclick = () => {
    closeContextMenu();
    openDetailsPage(item);
  };
  card.querySelector('[data-ctx-act="streams"]').onclick = () => {
    closeContextMenu();
    openStreamsScreen({
      mediaType: item.type || 'movie',
      videoId: item.video_id || item.id,
      contentId: item.id,
      title: item.name || item.title,
      logo: item.logo || '',
      background: item.banner || item.poster || '',
      poster: item.poster || '',
      episode: item.episode || null,
      resumePositionSecs: item.resumePositionSecs || 0,
    });
  };
  card.querySelector('[data-ctx-act="library"]').onclick = async () => {
    closeContextMenu();
    if (inLib && activeTabName() === 'library' && sourceEl) {
      await animateCardDisintegrate(sourceEl);
    }
    await toggleItemLibrary(item);
    if (activeTabName() === 'library') refreshLibrary();
  };
  card.querySelector('[data-ctx-act="watched"]').onclick = async () => {
    closeContextMenu();
    await toggleItemWatched(item.id, item.type, item.name || item.title, null, null);
    refreshPosterWatchedBadges();
  };
  card.querySelector('[data-ctx-status]')?.addEventListener('change', async (event) => {
    const nextStatus = event.target.value;
    closeContextMenu();
    if (typeof setLibraryItemStatus === 'function') await setLibraryItemStatus(item, nextStatus);
    if (activeTabName() === 'library') renderFilteredLibrary();
  });
  card.querySelectorAll('[data-extra-idx]').forEach((btn) => {
    btn.onclick = () => {
      closeContextMenu();
      extraActions[Number(btn.dataset.extraIdx)]?.onClick?.();
    };
  });
}

function refreshPosterWatchedBadges() {
  document.querySelectorAll('.poster-card').forEach((card) => {
    const wrap = card.querySelector('.poster-img-wrap');
    if (!wrap) return;
    const isWatched = watchedSet.has(card.dataset.metaId);
    const existing = wrap.querySelector('.watched-badge');
    if (isWatched && !existing) {
      wrap.insertAdjacentHTML('beforeend', '<span class="watched-badge" title="Watched">&#10003;</span>');
    } else if (!isWatched && existing) {
      existing.remove();
    }
  });
}

// --- CONTINUE WATCHING ---
async function refreshContinueWatching() {
  if (cwUnlistenItem) { cwUnlistenItem(); cwUnlistenItem = null; }
  cwItemsMap.clear();
  const wrap = document.getElementById('home-cw-container');
  wrap.classList.add('hidden');
  wrap.innerHTML = '';

  const progressSource = activeProgressSource();
  if (progressSource === 'mdblist') {
    try {
      await refreshMdblistProgress(false);
      (mdblistProgressCache.cards || []).forEach((card, index) => cwItemsMap.set(index, card));
      renderContinueWatchingRow();
      return;
    } catch (error) {
      console.warn('[continue-watching] falha ao carregar MDBList:', error);
    }
  } else if (progressSource === 'simkl') {
    const cards = simklProgressCards();
    // Simkl escolhido como fonte, mas sem snapshot sincronizado (conta
    // desconectada/token expirado): cai para o progresso do Nuvio.
    if (cards.length || simklAccount.snapshot) {
      cards.forEach((card, index) => cwItemsMap.set(index, card));
      renderContinueWatchingRow();
      return;
    }
  }
  cwUnlistenItem = await listen('home:continue-watching-item', (event) => {
    const { order, card } = event.payload;
    cwItemsMap.set(order, card);
    renderContinueWatchingRow();
  });

  try {
    const ack = await invoke('start_continue_watching');
    if (ack && !ack.total) console.info('[continue-watching] nenhum item em progresso retornado');
  } catch (error) {
    console.warn('[continue-watching] falha ao carregar o progresso:', error);
  }
}

function renderContinueWatchingRow() {
  const wrap = document.getElementById('home-cw-container');
  cwCardsCache = Array.from(cwItemsMap.entries())
    .sort((a, b) => a[0] - b[0])
    .map(([, card]) => card);

  if (!cwCardsCache.length) {
    wrap.classList.add('hidden');
    wrap.innerHTML = '';
    syncMobileHeroHeight();
    return;
  }

  const style = appSettings?.cw_style || 'card';
  const styleClass = style === 'wide' ? 'cw-wide' : (style === 'poster' ? 'cw-poster' : '');

  wrap.classList.remove('hidden');
  wrap.innerHTML = `\r\n    <div class="shelf-header">\r\n      <div class="shelf-title-btn" style="cursor:default;">Continue Watching</div>\r\n    </div>\r\n    <div class="shelf-row">\r\n      ${cwCardsCache.map((c, idx) => {
        const subParts = [];
        if (c.season != null && c.episode != null) {
          subParts.push(`T${c.season} E${c.episode}`);
        } else {
          subParts.push(c.content_type === 'series' ? 'Series' : 'Movie');
        }
        if (c.episode_title) subParts.push(c.episode_title);
        // Arte horizontal sempre que existir: o poster vertical dentro de um cartão
        // 16:9 fica cortado e esticado.
        const horizontalArt = (c.artwork && c.artwork !== c.poster ? c.artwork : '') || c.background || '';
        const rawImg = style === 'poster'
          ? (c.poster || c.artwork || '')
          : (horizontalArt || c.poster || c.artwork || '');
        const imgUrl = optimizePosterUrl(rawImg, style === 'poster' ? 342 : 500);
        // A arte do cartão é o episódio que estás a retomar (não é spoiler) e
        // deve aparecer nítida mesmo com "Desfocar miniaturas" ligado.
        return `\r\n          <button class="cw-card ${styleClass}" data-cw-idx="${idx}">\r\n            ${imgUrl ? `<img src="${esc(imgUrl)}" alt="${esc(c.title)}" loading="lazy" decoding="async" draggable="false" />` : ''}\r\n            <div class="cw-scrim"></div>\r\n            ${c.remaining_minutes ? `<span class="cw-badge-top">Left ${c.remaining_minutes}m</span>` : ''}\r\n            <div class="cw-meta">\r\n              <div class="cw-title">${esc(c.title)}</div>\r\n              <div class="cw-sub">${esc(subParts.join(' • '))}</div>\r\n            </div>\r\n            <div class="cw-progress-track">\r\n              <div class="cw-progress-fill" style="width:${c.progress_percent}%"></div>\r\n            </div>\r\n          </button>\r\n        `;
      }).join('')}\r\n    </div>\r\n  `;

  wireHorizontalShelfDrag(wrap);
  wrap.querySelectorAll('[data-cw-idx]').forEach((btn) => {
    const idx = Number(btn.dataset.cwIdx);
    const c = cwCardsCache[idx];
    const openCw = () => openStreamsScreen({
      mediaType: c.content_type,
      videoId: c.video_id || c.content_id,
      contentId: c.content_id,
      title: c.title,
      logo: c.logo || '',
      background: c.background || c.artwork || '',
      poster: c.poster || '',
      resumePositionSecs: Math.max(0, (c.position_ms || 0) / 1000),
      episode: c.season != null && c.episode != null ? {
        season: c.season,
        episode: c.episode,
        title: c.episode_title || '',
        thumbnail: c.artwork || '',
      } : null,
    });

    btn.addEventListener('click', () => {
      const shelfRow = btn.closest('.shelf-row');
      if (shelfRow?.dataset.suppressClick) return;
      openCw();
    });

    const openCwContext = () => {
      const progressKey = c.season != null && c.episode != null
        ? `${c.content_id}_s${c.season}e${c.episode}`
        : c.content_id;
      openPosterContextMenu({
        id: c.content_id,
        video_id: c.video_id,
        type: c.content_type,
        name: c.title,
        poster: c.poster || '',
        banner: c.background || c.artwork || '',
        logo: c.logo || '',
        resumePositionSecs: Math.max(0, (c.position_ms || 0) / 1000),
        episode: c.season != null ? { season: c.season, episode: c.episode, title: c.episode_title || '' } : null,
      }, [
        {
          label: 'Remove from Continue Watching',
          danger: true,
          onClick: async () => {
            await animateCardDisintegrate(btn);
            const progressSource = activeProgressSource();
            if (progressSource === 'mdblist') {
              try {
                await invoke('mdblist_scrobble', {
                  action: 'clear',
                  mediaType: c.content_type === 'movie' ? 'movie' : 'series',
                  id: c.content_id,
                  season: c.season ?? null,
                  episode: c.episode ?? null,
                  progress: null,
                });
                await refreshMdblistProgress(true);
                await refreshContinueWatching();
              } catch (e) { showToast(String(e)); }
              return;
            }
            if (progressSource === 'simkl') {
              try {await simklRequest('remove_progress', c.simkl_session); await simklSync(); await refreshContinueWatching();}
              catch(e) {showToast(String(e));}
              return;
            }
            await invoke('remove_watch_progress', { progressKey });
            cwItemsMap.forEach((val, key) => {
              if (val.content_id === c.content_id) cwItemsMap.delete(key);
            });
            renderContinueWatchingRow();
            showToast('Removed from Continue Watching');
          },
        },
      ], btn);
    };

    btn.addEventListener('contextmenu', (e) => {
      e.preventDefault();
      openCwContext();
    });

    let cwHoldTimer = null;
    let cwHoldStart = null;
    btn.addEventListener('touchstart', (e) => {
      if (!isMobileLayout() || e.touches.length !== 1) return;
      const t = e.touches[0];
      cwHoldStart = { x: t.clientX, y: t.clientY };
      cwHoldTimer = setTimeout(() => {
        cwHoldTimer = null;
        openCwContext();
      }, 420);
    }, { passive: true });
    btn.addEventListener('touchmove', (e) => {
      if (!cwHoldTimer || !cwHoldStart || !e.touches.length) return;
      const t = e.touches[0];
      if (Math.hypot(t.clientX - cwHoldStart.x, t.clientY - cwHoldStart.y) > 10) {
        clearTimeout(cwHoldTimer);
        cwHoldTimer = null;
      }
    }, { passive: true });
    const clearCwHold = () => {
      if (cwHoldTimer) { clearTimeout(cwHoldTimer); cwHoldTimer = null; }
      cwHoldStart = null;
    };
    btn.addEventListener('touchend', clearCwHold, { passive: true });
    btn.addEventListener('touchcancel', clearCwHold, { passive: true });
  });
  syncMobileHeroHeight();
}

// --- HOME PROGRESSIVE LOADING ---
// Tempos do arranque vão para o crash.log via comando `frontend_log`.
function logUiTiming(message) {
  invoke('frontend_log', { message }).catch(() => {});
}

let homeRunGen = 0;

function catalogSectionDigest(sec) {
  return `${sec.key}|${sec.title}|${(sec.items || []).map((i) => `${i.id}:${i.poster || ''}`).join(',')}`;
}

async function refreshHomeProgressive(force = false) {
  const gen = ++homeRunGen;
  const homeStartedAt = performance.now();
  const sinceHome = () => Math.round(performance.now() - homeStartedAt);
  logUiTiming(`home: inicio (pagina aberta ha ${Math.round(homeStartedAt)} ms)`);
  if (homeUnlistenSection) { homeUnlistenSection(); homeUnlistenSection = null; }
  if (homeUnlistenDone) { homeUnlistenDone(); homeUnlistenDone = null; }

  const heroContainer = document.getElementById('home-hero-container');
  const shelvesContainer = document.getElementById('home-catalogs-container');
  const hadSections = homeSectionsMap.size > 0 && !force;
  let heroLogged = false;
  const logHeroOnce = () => {
    if (!heroLogged) {
      heroLogged = true;
      logUiTiming(`home: hero em ${sinceHome()} ms`);
    }
  };

  if (!hadSections) {
    homeSectionsMap.clear();
    heroItems = [];
    heroIdx = 0;
    const localSnap = !force ? readHomeSnapshot() : null;
    if (localSnap) {
      renderHomeSectionsChunked(shelvesContainer, localSnap, gen, logHeroOnce);
    } else {
      shelvesContainer.innerHTML = '<div class="muted" id="home-loading-note">Loading catalogs…</div>';
    }
  }
  if (typeof refreshHomeCollections === 'function') refreshHomeCollections();

  homeUnlistenSection = await listen('home:section', (event) => {
    if (gen !== homeRunGen) return;
    const sec = event.payload;
    document.getElementById('home-loading-note')?.remove();
    const prev = homeSectionsMap.get(sec.order);
    const sameContent = prev && catalogSectionDigest(prev) === catalogSectionDigest(sec);
    homeSectionsMap.set(sec.order, sec);

    if (applyHeroFromSection(sec)) logHeroOnce();

    if (!sameContent || !shelvesContainer.querySelector(`.shelf-section[data-order="${sec.order}"]`)) {
      appendShelfOrdered(shelvesContainer, sec);
    }
  });

  homeUnlistenDone = await listen('home:done', () => {
    if (gen !== homeRunGen) return;
    document.getElementById('home-loading-note')?.remove();
    logUiTiming(`home: pronto em ${sinceHome()} ms (${homeSectionsMap.size} secoes)`);
    // Home layout: remove linhas de catálogos ocultos/removidos que ficaram do snapshot.
    shelvesContainer.querySelectorAll('.shelf-section').forEach((el) => {
      if (!homeSectionsMap.has(Number(el.dataset.order))) el.remove();
    });
    if (homeSectionsMap.size === 0) {
      renderEmptyHome(heroContainer, shelvesContainer);
    } else {
      writeHomeSnapshot();
    }
  });

  const ack = await invoke('start_home_catalogs', { force: Boolean(force) });
  if (gen !== homeRunGen) return;
  if (ack.cached_sections?.length) {
    renderHomeSectionsChunked(shelvesContainer, ack.cached_sections, gen, logHeroOnce);
    writeHomeSnapshot();
  }
  logUiTiming(`home: pedido aceite em ${sinceHome()} ms (${ack.total} catalogos)`);
  if (ack.total === 0) {
    renderEmptyHome(heroContainer, shelvesContainer);
  }
}

function renderEmptyHome(heroContainer, shelvesContainer) {
  heroContainer.innerHTML = `\r\n    <div class="hero-frame" style="min-height:320px;height:340px;">\r\n      <div class="hero-scrim-left"></div>\r\n      <div class="hero-scrim-bottom"></div>\r\n      <div class="hero-content">\r\n        <img src="assets/app_logo_wordmark.png" alt="Nuvio" class="hero-logo" style="max-height:48px;" />\r\n        <h2 class="hero-title" style="font-size:28px;">No catalog loaded yet</h2>\r\n        <p class="hero-desc">Sign in to your Nuvio account or install a Stremio addon in Settings → Addons to fill your home screen.</p>\r\n        <button class="btn-accent" id="btn-empty-go-addons">Open Addons</button>\r\n      </div>\r\n    </div>`;
  document.getElementById('btn-empty-go-addons')?.addEventListener('click', () => {
    setTab('settings');
    selectSettingsSection('addons');
  });
  shelvesContainer.innerHTML = '';
}

function appendShelfOrdered(shelvesContainer, sec, sectionsMap = homeSectionsMap) {
  const wrapper = document.createElement('div');
  wrapper.className = 'shelf-section';
  wrapper.dataset.order = String(sec.order);
  const previewItems = sec.searchQuery ? sec.items.slice(0, 20) : sec.items;
  wrapper.innerHTML = `\r\n    <div class="shelf-header">\r\n      <button class="shelf-title-btn" data-open-order="${sec.order}">\r\n        <span>${esc(sec.title)}</span>\r\n        <span class="muted" style="font-weight:400;font-size:13px;">• ${esc(sec.addon_name)}</span>\r\n      </button>\r\n      <button class="view-all-pill" data-open-order="${sec.order}" title="View full catalog">\r\n        <svg viewBox="0 0 24 24" width="18" height="18"><path fill="currentColor" d="M8.59 16.59L13.17 12L8.59 7.41L10 6l6 6l-6 6z"/></svg>\r\n      </button>\r\n    </div>\r\n    <div class="shelf-row">\r\n      ${previewItems.map((item) => renderPosterCard(item)).join('')}\r\n    </div>\r\n  `;

  const existingWrapper = shelvesContainer.querySelector(`.shelf-section[data-order="${sec.order}"]`);
  if (existingWrapper) {
    existingWrapper.replaceWith(wrapper);
  } else {
    const existing = Array.from(shelvesContainer.children);
    const nextSibling = existing.find((el) => Number(el.dataset.order) > sec.order);
    if (nextSibling) {
      shelvesContainer.insertBefore(wrapper, nextSibling);
    } else {
      shelvesContainer.appendChild(wrapper);
    }
  }

  wrapper.querySelectorAll('[data-open-order]').forEach((btn) => {
    btn.addEventListener('click', () => {
      const target = sectionsMap.get(Number(btn.dataset.openOrder));
      if (target) openFullCatalog(target);
    });
  });

  wireHorizontalShelfDrag(wrapper);
  wirePosterInteractions(wrapper);
}

function wireHorizontalShelfDrag(container) {
  container.querySelectorAll('.shelf-row').forEach((row) => {
    if (row.dataset.dragWired) return;
    row.dataset.dragWired = '1';

    let tracking = false;
    let locked = null; // 'x' | 'y' | null
    let pointerId = -1;
    let startX = 0;
    let startY = 0;
    let lastX = 0;
    let lastTs = 0;
    let velocity = 0;
    let flingRaf = 0;
    let moveRaf = 0;
    let pendingDx = 0;

    const stopFling = () => {
      if (flingRaf) {
        cancelAnimationFrame(flingRaf);
        flingRaf = 0;
      }
      row.classList.remove('is-scrolling');
    };

    const startFling = () => {
      stopFling();
      if (Math.abs(velocity) < 0.4) return;
      row.classList.add('is-scrolling');
      let prev = performance.now();
      const maxScroll = Math.max(0, row.scrollWidth - row.clientWidth);
      const step = (now) => {
        const dt = Math.min(32, Math.max(4, now - prev));
        prev = now;
        row.scrollLeft += velocity * (dt / 16.67);
        velocity *= Math.pow(0.92, dt / 16.67);
        if (Math.abs(velocity) < 0.35 || row.scrollLeft <= 0 || row.scrollLeft >= maxScroll) {
          stopFling();
          return;
        }
        flingRaf = requestAnimationFrame(step);
      };
      flingRaf = requestAnimationFrame(step);
    };

    row.addEventListener('dragstart', (e) => e.preventDefault());

    row.addEventListener('pointerdown', (e) => {
      if (e.button !== 0) return;
      stopFling();
      if (moveRaf) {
        cancelAnimationFrame(moveRaf);
        moveRaf = 0;
      }
      pendingDx = 0;
      tracking = true;
      locked = null;
      pointerId = e.pointerId;
      startX = e.clientX;
      startY = e.clientY;
      lastX = e.clientX;
      lastTs = performance.now();
      velocity = 0;
    });

    row.addEventListener('pointermove', (e) => {
      if (!tracking || e.pointerId !== pointerId) return;
      const dxTotal = e.clientX - startX;
      const dyTotal = e.clientY - startY;

      if (!locked) {
        if (Math.abs(dyTotal) > 6 && Math.abs(dyTotal) > Math.abs(dxTotal)) {
          locked = 'y';
          tracking = false;
          return;
        }
        if (Math.abs(dxTotal) > 6 && Math.abs(dxTotal) >= Math.abs(dyTotal)) {
          locked = 'x';
          row.classList.add('dragging');
          try { row.setPointerCapture(pointerId); } catch {}
        } else {
          return;
        }
      }

      const now = performance.now();
      const stepDx = e.clientX - lastX;
      const dt = Math.max(1, now - lastTs);
      velocity = (-stepDx / dt) * 16.67 * 0.75 + velocity * 0.25;
      lastX = e.clientX;
      lastTs = now;

      pendingDx += stepDx;
      if (!moveRaf) {
        moveRaf = requestAnimationFrame(() => {
          row.scrollLeft -= pendingDx;
          pendingDx = 0;
          moveRaf = 0;
        });
      }
    });

    const endDrag = (e) => {
      if (!tracking && locked !== 'x') return;
      if (e.pointerId !== pointerId) return;
      const wasHoriz = locked === 'x';
      tracking = false;
      locked = null;
      row.classList.remove('dragging');
      if (moveRaf) {
        cancelAnimationFrame(moveRaf);
        moveRaf = 0;
        if (pendingDx !== 0) {
          row.scrollLeft -= pendingDx;
          pendingDx = 0;
        }
      }
      try {
        if (row.hasPointerCapture(pointerId)) row.releasePointerCapture(pointerId);
      } catch {}
      if (wasHoriz) {
        row.dataset.suppressClick = '1';
        setTimeout(() => delete row.dataset.suppressClick, 60);
        startFling();
      }
    };

    row.addEventListener('pointerup', endDrag);
    row.addEventListener('pointercancel', endDrag);

    row.addEventListener(
      'wheel',
      (e) => {
        if (Math.abs(e.deltaX) > 0) {
          stopFling();
          row.scrollLeft += e.deltaX;
        } else if (e.shiftKey && Math.abs(e.deltaY) > 0) {
          stopFling();
          e.preventDefault();
          row.scrollLeft += e.deltaY;
        }
      },
      { passive: false },
    );
  });
}

async function openFullCatalog(sec) {
  const catalogRef = {
    manifestUrl: sec.manifest_url,
    mediaType: sec.media_type,
    catalogId: sec.catalog_id,
    title: sec.title,
    addonName: sec.addon_name,
    genre: sec.genre || null,
    searchQuery: sec.searchQuery || null,
    items: [...(sec.items || [])],
  };
  activeCatalog = catalogRef;
  document.getElementById('catalog-page-title').textContent = sec.title;
  document.getElementById('catalog-page-sub').textContent = sec.addon_name;
  document.getElementById('catalog-full-status').textContent = '';
  setTab('catalog');
  renderFullCatalogGrid();
  document.getElementById('btn-catalog-load-more').classList.toggle('hidden', activeCatalog.items.length < 10);

  if (!sec.sources && !sec.searchQuery && sec.manifest_url && (sec.items?.length || 0) >= 20) {
    invoke('load_catalog_page', {
      manifestUrl: sec.manifest_url,
      mediaType: sec.media_type,
      catalogId: sec.catalog_id,
      skip: 0,
      genre: sec.genre || null,
      search: null,
    }).then((fullPage) => {
      if (activeCatalog !== catalogRef || !Array.isArray(fullPage) || fullPage.length <= catalogRef.items.length) return;
      const seen = new Set(catalogRef.items.map((x) => `${x.type}:${x.id}`));
      let added = false;
      for (const item of fullPage) {
        const k = `${item.type}:${item.id}`;
        if (!seen.has(k)) {
          seen.add(k);
          catalogRef.items.push(item);
          added = true;
        }
      }
      if (added) {
        renderFullCatalogGrid();
        document.getElementById('btn-catalog-load-more').classList.toggle('hidden', catalogRef.items.length < 10);
      }
    }).catch(() => {});
  }
}

function renderFullCatalogGrid() {
  const grid = document.getElementById('catalog-full-grid');
  grid.innerHTML = activeCatalog.items.map((it) => renderPosterCard(it)).join('');
  wirePosterInteractions(grid);
}

document.getElementById('btn-catalog-back').addEventListener('click', () => navigateBackTab());

document.getElementById('btn-catalog-load-more').addEventListener('click', async () => {
  if (!activeCatalog) return;
  if (activeCatalog.sources) {
    if (typeof loadMoreCollectionFolder === 'function') await loadMoreCollectionFolder();
    return;
  }
  const btn = document.getElementById('btn-catalog-load-more');
  const status = document.getElementById('catalog-full-status');
  btn.disabled = true;
  status.textContent = 'Loading more titles…';
  try {
    const more = await invoke('load_catalog_page', {
      manifestUrl: activeCatalog.manifestUrl,
      mediaType: activeCatalog.mediaType,
      catalogId: activeCatalog.catalogId,
      skip: activeCatalog.items.length,
      genre: activeCatalog.genre,
      search: activeCatalog.searchQuery || null,
    });
    if (!more.length) {
      btn.classList.add('hidden');
      status.textContent = 'End of catalog.';
    } else {
      const seen = new Set(activeCatalog.items.map((x) => `${x.type}:${x.id}`));
      for (const item of more) {
        if (!seen.has(`${item.type}:${item.id}`)) activeCatalog.items.push(item);
      }
      renderFullCatalogGrid();
      status.textContent = '';
    }
  } catch (e) {
    status.textContent = String(e);
  } finally {
    btn.disabled = false;
  }
});

function renderPosterCard(item) {
  const watched = watchedSet.has(item.id);
  const posterSrc = optimizePosterUrl(item.poster);
  return `\r\n    <button class="poster-card" data-meta-id="${esc(item.id)}" data-meta-type="${esc(item.type)}" data-meta-name="${esc(item.name)}" data-meta-poster="${esc(item.poster || '')}" data-meta-banner="${esc(item.banner || '')}" data-meta-logo="${esc(item.logo || '')}" data-meta-desc="${esc(item.description || '')}" data-meta-release="${esc(item.release_info || '')}" data-meta-imdb="${esc(item.imdb_rating || '')}">\r\n      <div class="poster-img-wrap">\r\n        ${item.poster ? `<img class="poster-img" src="${esc(posterSrc)}" alt="${esc(item.name)}" loading="lazy" decoding="async" draggable="false" />` : ''}\r\n        ${watched ? '<span class="watched-badge" title="Watched">&#10003;</span>' : ''}\r\n      </div>\r\n      <div class="poster-name">${esc(item.name)}</div>\r\n      ${item.release_info ? `<div class="poster-sub">${esc(item.release_info)}</div>` : ''}\r\n    </button>\r\n  `;
}

const heroBackdropCache = new Map();
const heroBackdropPending = new Set();
const heroMetaCache = new Map();
const heroMetaRetryAt = new Map();
const metaDetailsCache = new Map();
const metaDetailsPending = new Map();

function heroCacheKey(itemOrType, maybeId) {
  if (itemOrType && typeof itemOrType === 'object') {
    return `${itemOrType.type || 'movie'}:${itemOrType.id}`;
  }
  return `${itemOrType || 'movie'}:${maybeId}`;
}

function resolveHeroLogoUrl(item) {
  if (!item) return '';
  if (item.logo) return item.logo;
  const imdbCandidate = [item.imdbId, item.imdb_id, item.id]
    .find((v) => /^tt\d+$/i.test(String(v || '').trim()));
  return imdbCandidate
    ? `https://images.metahub.space/logo/medium/${String(imdbCandidate).trim()}/img`
    : '';
}

function wireHeroLogoFallback(logoImg, title) {
  if (!logoImg) return;
  logoImg.addEventListener('error', () => {
    const heading = document.createElement('h1');
    heading.className = 'hero-title';
    heading.textContent = title || '';
    logoImg.replaceWith(heading);
  }, { once: true });
}

function resolvedHeroItem(item) {
  if (!item) return item;
  const cached = heroMetaCache.get(heroCacheKey(item));
  if (!cached) return item;
  return {
    ...item,
    logo: cached.logo || item.logo,
    imdbId: cached.imdbId || item.imdbId,
    release_info: cached.release_info || item.release_info,
    description: cached.description || item.description,
    banner: cached.background || cached.banner || item.banner,
    genres: (Array.isArray(cached.genres) && cached.genres.length) ? cached.genres : item.genres,
    imdb_rating: cached.imdbRating || item.imdb_rating,
    runtime: cached.runtime || item.runtime,
    status: cached.status || item.status,
    ageRating: cached.ageRating || item.ageRating,
    language: cached.language || item.language,
    externalRatings: cached.externalRatings || item.externalRatings,
  };
}

function getCachedMetaDetails(mediaType, id) {
  if (!id) return null;
  return metaDetailsCache.get(`${mediaType || 'movie'}:${id}`) || null;
}

function cacheMetaDetails(mediaType, id, meta) {
  if (!id || !meta || typeof meta !== 'object') return;
  const key = `${mediaType || 'movie'}:${id}`;
  setBoundedMapEntry(metaDetailsCache, key, meta, 12);
}

function fetchMetaDetailsCached(mediaType, id) {
  const key = `${mediaType || 'movie'}:${id}`;
  const cached = metaDetailsCache.get(key);
  if (cached) return Promise.resolve(cached);
  if (metaDetailsPending.has(key)) return metaDetailsPending.get(key);
  const req = invoke('fetch_meta_details', { mediaType, id })
    .then((meta) => {
      cacheMetaDetails(mediaType, id, meta);
      return meta;
    })
    .finally(() => metaDetailsPending.delete(key));
  metaDetailsPending.set(key, req);
  return req;
}

function isMobileLayout() {
  return window.innerWidth <= 720;
}

function applyHeroBackdrop(itemId, url, itemType = '') {
  const cur = heroItems[heroIdx % (heroItems.length || 1)];
  if (!cur || cur.id !== itemId || (itemType && (cur.type || 'movie') !== itemType) || !url) return;
  const frame = document.querySelector('#home-hero-container .hero-frame');
  if (!frame) return;
  let img = frame.querySelector('.hero-bg');
  if (!img) {
    img = document.createElement('img');
    img.className = 'hero-bg';
    img.alt = '';
    frame.insertBefore(img, frame.firstChild);
  }
  img.dataset.backdrop = url;
  if (isMobileLayout() && img.dataset.poster) return;
  if (img.getAttribute('src') !== url) img.src = url;
}

function applyHeroMeta(itemId, itemType) {
  const cur = heroItems[heroIdx % (heroItems.length || 1)];
  if (!cur || cur.id !== itemId || (cur.type || 'movie') !== (itemType || 'movie')) return;
  const resolved = resolvedHeroItem(cur);
  const frame = document.querySelector('#home-hero-container .hero-frame');
  if (!frame) return;
  const logoUrl = resolveHeroLogoUrl(resolved);
  if (logoUrl) {
    const curLogo = frame.querySelector('.hero-logo');
    const curTitle = frame.querySelector('.hero-title');
    if (curTitle) {
      const img = document.createElement('img');
      img.className = 'hero-logo';
      img.src = logoUrl;
      img.alt = resolved.name || '';
      img.decoding = 'async';
      wireHeroLogoFallback(img, resolved.name || '');
      curTitle.replaceWith(img);
    } else if (curLogo && curLogo.getAttribute('src') !== logoUrl) {
      curLogo.src = logoUrl;
    }
  }
  const metaHost = frame.querySelector('.hero-meta-row');
  if (metaHost) {
    metaHost.innerHTML = buildHeroMetaHtml(resolved, isMobileLayout());
    const ratingHost = metaHost.querySelector('[data-hero-ratings-host]');
    if (ratingHost) populateHeroRatings(ratingHost, resolved);
  }
  const descEl = frame.querySelector('.hero-desc');
  if (descEl && resolved.description && !descEl.textContent) {
    descEl.textContent = resolved.description;
  }
}

function prefetchHeroSlide(item) {
  if (!item?.id) return;
  const key = heroCacheKey(item);
  if ((heroBackdropCache.has(key) && heroMetaCache.has(key)) || heroBackdropPending.has(key)) return;
  const retryAt = heroMetaRetryAt.get(key) || 0;
  if (retryAt && Date.now() < retryAt) return;
  heroBackdropPending.add(key);
  fetchMetaDetailsCached(item.type, item.id)
    .then((meta) => {
      heroMetaRetryAt.delete(key);
      const url = optimizeBackdropUrl(meta?.background || meta?.banner || '', 1280);
      setBoundedMapEntry(heroBackdropCache, key, url, 16);
      if (meta && typeof meta === 'object') {
        const ageRating = meta.ageRating
          || meta.age_rating
          || meta.app_extras?.certificationLocal
          || meta.certification
          || meta.app_extras?.certification
          || meta.rated
          || meta.mpaa
          || '';
        const rel = meta.releaseInfo
          || meta.release_info
          || (meta.released ? String(meta.released).slice(0, 10) : '')
          || '';
        setBoundedMapEntry(heroMetaCache, key, {
          logo: String(meta.logo || meta.logo_url || meta.app_extras?.logo || '').trim(),
          imdbId: String(meta.imdb_id || meta.imdbId || '').trim(),
          release_info: String(rel || '').trim(),
          description: meta.description || '',
          background: url,
          genres: Array.isArray(meta.genres) ? meta.genres : [],
          imdbRating: meta.imdbRating || meta.imdb_rating || meta.rating || '',
          runtime: meta.runtime || '',
          status: meta.status || '',
          ageRating: String(ageRating || '').trim(),
          language: String(meta.language || meta.original_language || '').trim(),
          externalRatings: Array.isArray(meta.externalRatings) ? meta.externalRatings : null,
        }, 16);
      }
      applyHeroBackdrop(item.id, url, item.type || 'movie');
      applyHeroMeta(item.id, item.type);
    })
    .catch(() => {
      // Não trava em branco para sempre se a rede oscilou no Android: tenta novamente em 15s.
      setBoundedMapEntry(heroMetaRetryAt, key, Date.now() + 15000, 16);
    })
    .finally(() => heroBackdropPending.delete(key));
}

function prefetchHeroBackdrops() {
  if (!heroItems.length) return;
  const curIdx = heroIdx % heroItems.length;
  prefetchHeroSlide(heroItems[curIdx]);
  if (heroItems.length > 1) {
    setTimeout(() => {
      if (heroItems.length > 1) {
        prefetchHeroSlide(heroItems[(curIdx + 1) % heroItems.length]);
      }
    }, 450);
  }
}

function syncMobileHeroHeight() {
  const root = document.getElementById('home-hero-container');
  if (!root) return;
  if (!isMobileLayout()) {
    root.style.removeProperty('--mobile-hero-height');
    return;
  }
  const vh = window.innerHeight || 720;
  const base = Math.min(760, Math.max(360, Math.round(vh * 0.82)));
  const hasCw = cwCardsCache.length > 0;
  // Reserva altura para o início de Continuar Assistindo + pílula inferior na primeira dobra
  const reserve = hasCw ? 204 : 0;
  const maxAllowed = Math.max(340, vh - reserve);
  const finalH = Math.max(340, Math.min(base, maxAllowed));
  root.style.setProperty('--mobile-hero-height', `${finalH}px`);
}

function formatHeroImdb(raw) {
  const num = parseFloat(String(raw ?? '').replace(',', '.').trim());
  if (!Number.isFinite(num) || num <= 0) return '';
  return num.toFixed(1);
}

// 2 linhas de metadados no padrão HomeHeroMetaRows.kt (Desktop & Mobile)
function buildHeroMetaHtml(item, _mobile) {
  const rawType = String(item.type || '').trim().toLowerCase();
  const isSeries = rawType === 'series' || rawType === 'tv';
  const typeLabel = isSeries ? 'Series' : (rawType === 'movie' ? 'Movie' : (rawType ? rawType[0].toUpperCase() + rawType.slice(1) : 'Movie'));
  const genres = Array.isArray(item.genres) ? item.genres : [];
  const runtime = item.runtime ? (formatDetailRuntime(item.runtime) || item.runtime) : '';
  const release = item.release_info ? formatDetailReleaseDate(item.release_info) : '';
  const ageRating = String(item.ageRating || '').trim();
  const statusUpper = formatDetailStatus(item.status, isSeries).trim().toUpperCase();
  const badgeParts = [ageRating, statusUpper].filter(Boolean);
  const languageUpper = String(item.language || '').trim().toUpperCase();
  const extRatings = Array.isArray(item.externalRatings) ? item.externalRatings : [];
  const imdb = extRatings.length === 0 ? formatHeroImdb(item.imdb_rating) : '';
  const primaryImdb = (!isSeries && badgeParts.length === 0) ? imdb : '';
  const secondaryImdb = !primaryImdb ? imdb : '';

  const line1Parts = [typeLabel, genres[0], runtime, release].filter(Boolean)
    .map((part) => `<span>${esc(part)}</span>`);
  if (primaryImdb) {
    line1Parts.push(`<span class="imdb-chip"><img src="assets/rating_imdb.png" alt="IMDb" /> ${esc(primaryImdb)}</span>`);
  }
  const line1Html = `<div class="hero-meta-line">${line1Parts.join('<span class="hero-meta-dot"></span>')}</div>`;

  const line2Parts = [];
  if (badgeParts.length) {
    line2Parts.push(`\r\n      <span class="hero-status-pill">\r\n        <span>${esc(badgeParts[0])}</span>\r\n        ${badgeParts[1] ? `<span class="hero-status-divider"></span><span>${esc(badgeParts[1])}</span>` : ''}\r\n      </span>\r\n    `);
  }
  if (secondaryImdb) {
    line2Parts.push(`<span class="imdb-chip"><img src="assets/rating_imdb.png" alt="IMDb" /> ${esc(secondaryImdb)}</span>`);
  }
  if (languageUpper) {
    line2Parts.push(`<span>${esc(languageUpper)}</span>`);
  }
  const line2Html = line2Parts.length
    ? `<div class="hero-meta-line">${line2Parts.join('<span class="hero-meta-dot"></span>')}</div>`
    : '';
  const ratingsHtml = `<div class="hero-meta-ratings" data-hero-ratings-host>${ratingBadges(extRatings.slice(0, 3))}</div>`;
  return `${line1Html}${line2Html}${ratingsHtml}`;
}

function renderHero() {
  if (heroTimer) clearInterval(heroTimer);
  const container = document.getElementById('home-hero-container');
  if (!heroItems.length || appSettings?.show_hero === false) {
    container.innerHTML = '';
    return;
  }
  syncMobileHeroHeight();
  const draw = () => {
    const rawItem = heroItems[heroIdx % heroItems.length];
    const item = resolvedHeroItem(rawItem);
    const key = heroCacheKey(rawItem);
    // Desktop uses horizontal backdrop; mobile portrait hero uses centered poster like Nuvio Mobile.
    const cachedBackdrop = heroBackdropCache.get(key);
    const desktopBg = optimizeBackdropUrl(cachedBackdrop || item.banner || (cachedBackdrop === '' ? item.poster : '') || '', 1280);
    const mobile = isMobileLayout();
    const bg = mobile ? (optimizePosterUrl(item.poster, 500) || desktopBg) : desktopBg;
    const heroLogo = resolveHeroLogoUrl(item);
    const metaHtml = buildHeroMetaHtml(item, mobile);
    prefetchHeroSlide(rawItem);
    if (heroItems.length > 1) prefetchHeroSlide(heroItems[(heroIdx + 1) % heroItems.length]);
    container.innerHTML = `\r\n      <div class="hero-frame">\r\n        ${bg ? `<img class="hero-bg" src="${esc(bg)}" data-poster="${esc(item.poster || '')}" data-backdrop="${esc(desktopBg)}" decoding="async" alt="" />` : ''}\r\n        <div class="hero-scrim-top"></div>\r\n        <div class="hero-scrim-left"></div>\r\n        <div class="hero-scrim-bottom"></div>\r\n        <div class="hero-circle-top-right">\r\n          <button class="detail-action-circle-btn" id="btn-hero-open-circle" title="View details">\r\n            <svg viewBox="0 0 24 24" width="20" height="20"><path fill="currentColor" d="M8.59 16.59L13.17 12L8.59 7.41L10 6l6 6l-6 6z"/></svg>\r\n          </button>\r\n        </div>\r\n        <div class="hero-content">\r\n          ${heroLogo ? `<img class="hero-logo" src="${esc(heroLogo)}" decoding="async" alt="${esc(item.name)}" />` : `<h1 class="hero-title">${esc(item.name)}</h1>`}\r\n          <div class="hero-meta-row">${metaHtml}</div>\r\n          ${item.description ? `<p class="hero-desc">${esc(item.description)}</p>` : ''}\r\n          ${heroItems.length > 1 ? `<div class="hero-dots hero-dots-inline">${heroItems.map((_, idx) => `<button class="hero-dot ${idx === heroIdx ? 'active' : ''}" data-hero-dot="${idx}"></button>`).join('')}</div>` : ''}\r\n        </div>\r\n        <div class="hero-dots">\r\n          ${heroItems.map((_, idx) => `<button class="hero-dot ${idx === heroIdx ? 'active' : ''}" data-hero-dot="${idx}"></button>`).join('')}\r\n        </div>\r\n      </div>\r\n    `;
    const logoImg = container.querySelector('.hero-logo');
    wireHeroLogoFallback(logoImg, item.name || '');
    const ratingHost = container.querySelector('[data-hero-ratings-host]');
    if (ratingHost) populateHeroRatings(ratingHost, item);
    document.getElementById('btn-hero-open-circle').addEventListener('click', (ev) => {
      ev.stopPropagation();
      openDetailsPage(item);
    });
    container.querySelectorAll('[data-hero-dot]').forEach((dot) => {
      dot.addEventListener('click', (ev) => {
        ev.stopPropagation();
        heroIdx = Number(dot.dataset.heroDot);
        draw();
      });
    });

    const frame = container.querySelector('.hero-frame');
    let suppressTap = false;
    if (frame) {
      frame.addEventListener('click', (e) => {
        if (suppressTap || e.target.closest('[data-hero-dot], button')) return;
        openDetailsPage(item);
      });
    }
    if (frame && mobile) {
      let swipeStartX = 0;
      let swipeStartY = 0;
      let swipeDx = 0;
      let swipeMode = null;
      const bgEl = frame.querySelector('.hero-bg');
      const contentEl = frame.querySelector('.hero-content');

      frame.addEventListener('touchstart', (e) => {
        if (e.touches.length !== 1) return;
        swipeStartX = e.touches[0].clientX;
        swipeStartY = e.touches[0].clientY;
        swipeDx = 0;
        swipeMode = null;
        suppressTap = false;
      }, { passive: true });

      frame.addEventListener('touchmove', (e) => {
        if (e.touches.length !== 1) return;
        const dx = e.touches[0].clientX - swipeStartX;
        const dy = e.touches[0].clientY - swipeStartY;
        if (!swipeMode) {
          if (Math.abs(dx) > 10 && Math.abs(dx) > Math.abs(dy)) swipeMode = 'x';
          else if (Math.abs(dy) > 10) swipeMode = 'y';
        }
        if (swipeMode === 'x' && heroItems.length > 1) {
          swipeDx = dx;
          suppressTap = true;
          if (bgEl) {
            bgEl.style.transition = 'none';
            bgEl.style.transform = `translate3d(${dx * 0.08}px, 0, 0) scale(1.04)`;
          }
          if (contentEl) {
            contentEl.style.transition = 'none';
            contentEl.style.transform = `translate3d(${dx * 0.22}px, 0, 0)`;
            contentEl.style.opacity = String(Math.max(0.45, 1 - Math.abs(dx) / 360));
          }
        }
      }, { passive: true });

      const finishSwipe = () => {
        if (swipeMode !== 'x') return;
        const threshold = (frame.clientWidth || 360) * 0.16;
        if (Math.abs(swipeDx) > threshold && heroItems.length > 1) {
          heroIdx = (heroIdx + (swipeDx < 0 ? 1 : -1) + heroItems.length) % heroItems.length;
          draw();
        } else {
          if (bgEl) {
            bgEl.style.transition = 'transform 220ms cubic-bezier(0.2, 0, 0, 1)';
            bgEl.style.transform = '';
          }
          if (contentEl) {
            contentEl.style.transition = 'transform 220ms cubic-bezier(0.2, 0, 0, 1), opacity 220ms ease';
            contentEl.style.transform = '';
            contentEl.style.opacity = '';
          }
        }
        swipeMode = null;
      };
      frame.addEventListener('touchend', finishSwipe, { passive: true });
      frame.addEventListener('touchcancel', finishSwipe, { passive: true });
    }
  };
  draw();
  prefetchHeroBackdrops();
  heroTimer = setInterval(() => {
    if (activeTabName() !== 'home' || playerActive) return;
    heroIdx = (heroIdx + 1) % heroItems.length;
    draw();
  }, 8000);
}

function cardToItem(card) {
  return {
    id: card.dataset.metaId,
    type: card.dataset.metaType,
    name: card.dataset.metaName,
    poster: card.dataset.metaPoster,
    banner: card.dataset.metaBanner,
    logo: card.dataset.metaLogo,
    description: card.dataset.metaDesc,
    release_info: card.dataset.metaRelease,
    imdb_rating: card.dataset.metaImdb,
  };
}

let posterDelegationReady = false;
let hoverActiveCard = null;
function wirePosterInteractions(_root) {
  if (posterDelegationReady) return;
  posterDelegationReady = true;
  let posterSuppressClick = false;

  mainViewportEl.addEventListener('click', (e) => {
    if (posterSuppressClick) return;
    if (e.target.closest('[data-unfollow-key]')) return;
    const castCard = e.target.closest('.cast-portrait-card[data-person-name], .following-person-card[data-person-name]');
    if (castCard) {
      hideHoverPreview();
      openPersonPage({
        id: castCard.dataset.personId,
        name: castCard.dataset.personName || '',
        photo: castCard.dataset.personPhoto || '',
      });
      return;
    }
    const card = e.target.closest('.poster-card');
    if (!card) return;
    const shelfRow = card.closest('.shelf-row');
    if (shelfRow?.dataset.suppressClick) return;
    hideHoverPreview();
    openDetailsPage(cardToItem(card));
  });

  mainViewportEl.addEventListener('keydown', (e) => {
    if (e.key !== 'Enter' && e.key !== ' ') return;
    if (e.target.closest('[data-unfollow-key]')) return;
    const castCard = e.target.closest('.cast-portrait-card[data-person-name], .following-person-card[data-person-name]');
    if (!castCard) return;
    e.preventDefault();
    openPersonPage({
      id: castCard.dataset.personId,
      name: castCard.dataset.personName || '',
      photo: castCard.dataset.personPhoto || '',
    });
  });

  mainViewportEl.addEventListener('contextmenu', (e) => {
    const card = e.target.closest('.poster-card:not(.following-person-card)');
    if (!card) return;
    e.preventDefault();
    openPosterContextMenu(cardToItem(card), [], card);
  });

  // Toque longo no celular abre o zoom overlay com ações (PosterZoomActionOverlay)
  let posterHoldTimer = null;
  let posterHoldStart = null;
  mainViewportEl.addEventListener('touchstart', (e) => {
    if (!isMobileLayout() || e.touches.length !== 1) return;
    const card = e.target.closest('.poster-card:not(.following-person-card)');
    if (!card) return;
    const t = e.touches[0];
    posterHoldStart = { x: t.clientX, y: t.clientY };
    posterSuppressClick = false;
    posterHoldTimer = setTimeout(() => {
      posterHoldTimer = null;
      posterSuppressClick = true;
      openPosterContextMenu(cardToItem(card), [], card);
    }, 420);
  }, { passive: true });
  mainViewportEl.addEventListener('touchmove', (e) => {
    if (!posterHoldTimer || !posterHoldStart || !e.touches.length) return;
    const t = e.touches[0];
    if (Math.hypot(t.clientX - posterHoldStart.x, t.clientY - posterHoldStart.y) > 10) {
      clearTimeout(posterHoldTimer);
      posterHoldTimer = null;
    }
  }, { passive: true });
  const clearPosterHold = () => {
    if (posterHoldTimer) { clearTimeout(posterHoldTimer); posterHoldTimer = null; }
    posterHoldStart = null;
    if (posterSuppressClick) setTimeout(() => { posterSuppressClick = false; }, 120);
  };
  mainViewportEl.addEventListener('touchend', clearPosterHold, { passive: true });
  mainViewportEl.addEventListener('touchcancel', clearPosterHold, { passive: true });

  let hoverPrefetchTimer = null;
  mainViewportEl.addEventListener('pointerover', (e) => {
    const card = e.target.closest('.poster-card:not(.following-person-card)');
    if (card?.dataset.metaId && card?.dataset.metaType) {
      clearTimeout(hoverPrefetchTimer);
      const { metaType, metaId } = card.dataset;
      hoverPrefetchTimer = setTimeout(() => {
        fetchMetaDetailsCached(metaType, metaId).catch(() => {});
      }, 180);
    }
    if (!appSettings?.hover_preview_enabled) return;
    if (!card || card === hoverActiveCard) return;
    const shelfRow = card.closest('.shelf-row');
    if (shelfRow && (shelfRow.classList.contains('dragging') || shelfRow.classList.contains('is-scrolling'))) return;
    hoverActiveCard = card;
    clearTimeout(hoverPreviewTimer);
    const item = cardToItem(card);
    hoverPreviewItem = item;
    hoverPreviewTimer = setTimeout(() => {
      if (hoverPreviewItem === item && hoverActiveCard === card) {
        showHoverPreviewForCard(card, item);
      }
    }, 680);
  });

  mainViewportEl.addEventListener('pointerout', (e) => {
    const card = e.target.closest('.poster-card');
    if (!card || (e.relatedTarget && card.contains(e.relatedTarget))) return;
    if (hoverActiveCard === card) hoverActiveCard = null;
    clearTimeout(hoverPreviewTimer);
    clearTimeout(hoverPrefetchTimer);
    setTimeout(() => {
      if (!hoverPopupEl.matches(':hover') && !hoverActiveCard) hideHoverPreview();
    }, 120);
  });
}

// --- FULL-SCREEN PERSON (ACTOR) SCREEN ---
let activePersonContext = null;
const _followedHydrating = new Set();

function normalizeFollowedPerson(raw) {
  if (typeof raw === 'string') {
    const trimmed = raw.trim();
    if (!trimmed) return null;
    return /^\d+$/.test(trimmed)
      ? { id: trimmed, name: '', photo: '', role: '' }
      : { id: '', name: trimmed, photo: '', role: '' };
  }
  if (!raw || typeof raw !== 'object') return null;
  const id = String(raw.id || '').trim();
  const name = String(raw.name || '').trim();
  if (!id && !name) return null;
  return {
    id,
    name,
    photo: String(raw.photo || '').trim(),
    role: String(raw.role || '').trim(),
  };
}

function sameFollowedPerson(a, b) {
  if (!a || !b) return false;
  if (a.id && b.id && String(a.id) === String(b.id)) return true;
  if (a.name && b.name && a.name.toLowerCase() === b.name.toLowerCase()) return true;
  return false;
}

function dedupeFollowedList(items) {
  const out = [];
  for (const raw of items || []) {
    const entry = normalizeFollowedPerson(raw);
    if (!entry) continue;
    const idx = out.findIndex((existing) => sameFollowedPerson(existing, entry));
    if (idx === -1) {
      out.push(entry);
    } else {
      out[idx] = {
        id: out[idx].id || entry.id,
        name: out[idx].name || entry.name,
        photo: out[idx].photo || entry.photo,
        role: out[idx].role || entry.role,
      };
    }
  }
  return out;
}

function activeFollowedProfileIndex() {
  return (typeof authState !== 'undefined' && authState?.active_profile_index) || 1;
}

function followedPeopleStorageKey() {
  return `nuvio_followed_people_p${activeFollowedProfileIndex()}`;
}

function readFollowedPeopleLocal() {
  try {
    return dedupeFollowedList(JSON.parse(localStorage.getItem(followedPeopleStorageKey()) || '[]'));
  } catch {
    return [];
  }
}

let followedPeopleList = readFollowedPeopleLocal();
let pendingFollowedSave = Promise.resolve();

function saveFollowedPeopleLocal() {
  try {
    localStorage.setItem(followedPeopleStorageKey(), JSON.stringify(followedPeopleList));
    localStorage.removeItem('nuvio_followed_people');
  } catch {}
}

function persistFollowedPeople() {
  saveFollowedPeopleLocal();
  const snapshot = followedPeopleList.slice();
  pendingFollowedSave = pendingFollowedSave
    .catch(() => {})
    .then(() => invoke('save_followed_people', { people: snapshot }))
    .catch(() => {});
  return pendingFollowedSave;
}

function findFollowedIndex(person) {
  const target = normalizeFollowedPerson(person);
  if (!target) return -1;
  return followedPeopleList.findIndex((item) => sameFollowedPerson(item, target));
}

function isPersonFollowed(person) {
  return findFollowedIndex(person) !== -1;
}

function toggleFollowPerson(person) {
  const entry = normalizeFollowedPerson(person);
  if (!entry) return false;
  const idx = findFollowedIndex(entry);
  if (idx !== -1) {
    followedPeopleList.splice(idx, 1);
    persistFollowedPeople();
    return false;
  }
  followedPeopleList.unshift(entry);
  persistFollowedPeople();
  return true;
}

function syncFollowedPersonMeta(person) {
  const entry = normalizeFollowedPerson(person);
  if (!entry) return;
  const idx = findFollowedIndex(entry);
  if (idx === -1) return;
  const cur = followedPeopleList[idx];
  const next = {
    id: entry.id || cur.id,
    name: entry.name || cur.name,
    photo: entry.photo || cur.photo,
    role: entry.role || cur.role,
  };
  if (
    next.id !== cur.id ||
    next.name !== cur.name ||
    next.photo !== cur.photo ||
    next.role !== cur.role
  ) {
    followedPeopleList[idx] = next;
    persistFollowedPeople();
  }
}

async function refreshFollowedPeople() {
  await pendingFollowedSave.catch(() => {});
  let dbList = null;
  try {
    const res = await invoke('list_followed_people');
    if (Array.isArray(res)) dbList = dedupeFollowedList(res);
  } catch {}
  followedPeopleList = dbList !== null ? dbList : readFollowedPeopleLocal();
  saveFollowedPeopleLocal();
  if (activeTabName() === 'library') renderFollowingSection();
}

async function hydrateMissingFollowedPhotos() {
  const pending = followedPeopleList.filter((p) => (!p.photo || !p.name) && !_followedHydrating.has(p.id || p.name));
  if (!pending.length) return;
  let updated = false;
  for (const p of pending) {
    const hydKey = p.id || p.name;
    _followedHydrating.add(hydKey);
    try {
      const data = await invoke('person_details', {
        personId: Number(p.id) || null,
        name: p.name || null,
      });
      if (data && (data.name || data.profile || data.id)) {
        syncFollowedPersonMeta({
          id: String(data.id || p.id || ''),
          name: data.name || p.name || '',
          photo: data.profile || p.photo || '',
          role: personRoleLabel(data),
        });
        updated = true;
      }
    } catch {
      // TMDB key absent or network failure; leave placeholder intact
    }
  }
  if (updated && activeTabName() === 'library') {
    renderFollowingSection();
  }
}

const notifiedPeople = new Set();
let personUi = { tab: 'filmography', type: 'all', sort: 'date', view: 'grid' };

const PP_ICONS = {
  back: '<svg viewBox="0 0 24 24" width="20" height="20"><path fill="currentColor" d="M15.41 7.41L14 6l-6 6l6 6l1.41-1.41L10.83 12z"/></svg>',
  plus: '<svg viewBox="0 0 24 24" width="18" height="18"><path fill="currentColor" d="M19 13h-6v6h-2v-6H5v-2h6V5h2v6h6z"/></svg>',
  check: '<svg viewBox="0 0 24 24" width="18" height="18"><path fill="currentColor" d="M9 16.17L4.83 12l-1.42 1.41L9 19L21 7l-1.41-1.41z"/></svg>',
  bell: '<svg viewBox="0 0 24 24" width="19" height="19"><path fill="currentColor" d="M12 22a2 2 0 0 0 2-2h-4a2 2 0 0 0 2 2m6-6V11c0-3.07-1.64-5.64-4.5-6.32V4a1.5 1.5 0 0 0-3 0v.68C7.63 5.36 6 7.92 6 11v5l-2 2v1h16v-1z"/></svg>',
  share: '<svg viewBox="0 0 24 24" width="19" height="19"><path fill="currentColor" d="M18 16.08c-.76 0-1.44.3-1.96.77L8.91 12.7c.05-.23.09-.46.09-.7s-.04-.47-.09-.7l7.05-4.11c.54.5 1.25.81 2.04.81a3 3 0 1 0-3-3c0 .24.04.47.09.7L8.04 9.81A3 3 0 0 0 6 9a3 3 0 1 0 0 6c.79 0 1.5-.31 2.04-.81l7.12 4.16c-.05.21-.08.43-.08.65a2.92 2.92 0 1 0 2.92-2.92"/></svg>',
  cake: '<svg viewBox="0 0 24 24" width="18" height="18"><path fill="currentColor" d="M19 4h-1V2h-2v2H8V2H6v2H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2V6a2 2 0 0 0-2-2m0 16H5V10h14zm0-12H5V6h14z"/></svg>',
  pin: '<svg viewBox="0 0 24 24" width="18" height="18"><path fill="currentColor" d="M12 2a7 7 0 0 0-7 7c0 5.25 7 13 7 13s7-7.75 7-13a7 7 0 0 0-7-7m0 9.5A2.5 2.5 0 1 1 14.5 9 2.5 2.5 0 0 1 12 11.5"/></svg>',
  film: '<svg viewBox="0 0 24 24" width="18" height="18"><path fill="currentColor" d="M18 4l2 4h-3l-2-4h-2l2 4h-3l-2-4H8l2 4H7L5 4H4a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2V4z"/></svg>',
  grid: '<svg viewBox="0 0 24 24" width="17" height="17"><path fill="currentColor" d="M3 3h8v8H3zm10 0h8v8h-8zM3 13h8v8H3zm10 0h8v8h-8z"/></svg>',
  list: '<svg viewBox="0 0 24 24" width="17" height="17"><path fill="currentColor" d="M3 5h18v2H3zm0 6h18v2H3zm0 6h18v2H3z"/></svg>',
};

function personAgeLabel(birthday, deathday) {
  if (!birthday) return '';
  const born = new Date(birthday);
  if (Number.isNaN(born.getTime())) return '';
  const end = deathday ? new Date(deathday) : new Date();
  if (Number.isNaN(end.getTime())) return '';
  let age = end.getFullYear() - born.getFullYear();
  const month = end.getMonth() - born.getMonth();
  if (month < 0 || (month === 0 && end.getDate() < born.getDate())) age -= 1;
  return age > 0 ? `${age} years` : '';
}

function personBornLabel(birthday, deathday) {
  if (!birthday) return '';
  const born = new Date(`${birthday}T12:00:00`);
  if (Number.isNaN(born.getTime())) return birthday;
  const date = born.toLocaleDateString(window.nuvioI18n?.getLang?.() === 'en' ? 'en-US' : 'da-DK', { day: '2-digit', month: 'short', year: 'numeric' });
  const age = personAgeLabel(birthday, deathday);
  return age ? `${date} (${age})` : date;
}

function personRoleLabel(data) {
  if (data.knownFor === 'Acting') return data.gender === 1 ? 'Actress' : 'Actor';
  if (data.knownFor === 'Directing') return 'Directing';
  if (data.knownFor === 'Writing') return 'Writing';
  if (data.knownFor === 'Production') return 'Production';
  return data.knownFor || 'Cast';
}

function ppPosterSrc(url) {
  return typeof optimizePosterUrl === 'function' ? optimizePosterUrl(url) : url;
}

function renderPersonCreditCard(item) {
  const rating = Number(item.rating) > 0 ? `★ ${Number(item.rating).toFixed(1)}` : '';
  const kind = item.type === 'movie' ? 'Movie' : 'Series';
  const sub = [item.year, kind].filter(Boolean).join(' • ');
  return `\r\n    <button class="poster-card pp-card" data-meta-id="${esc(item.id)}" data-meta-type="${esc(item.type)}" data-meta-name="${esc(item.name)}" data-meta-poster="${esc(item.poster || '')}" data-meta-banner="${esc(item.banner || '')}" data-meta-desc="" data-meta-release="${esc(item.year || '')}" data-meta-imdb="">\r\n      <div class="poster-img-wrap">\r\n        ${item.poster ? `<img src="${esc(ppPosterSrc(item.poster))}" alt="${esc(item.name)}" loading="lazy" decoding="async" draggable="false" />` : ''}\r\n      </div>\r\n      <div class="pp-card-info">\r\n        <div class="pp-card-title"><span class="pp-card-name">${esc(item.name)}</span>${rating ? `<span class="pp-rating">${rating}</span>` : ''}</div>\r\n        <div class="pp-card-sub">${esc(sub)}</div>\r\n        ${item.character ? `<div class="pp-card-char">como ${esc(item.character)}</div>` : ''}\r\n      </div>\r\n    </button>\r\n  `;
}

function personVisibleCredits(credits) {
  let list = credits.slice();
  if (personUi.type !== 'all') list = list.filter((c) => c.type === personUi.type);
  if (personUi.sort === 'date') {
    list.sort((a, b) => (Number(b.year) || 0) - (Number(a.year) || 0));
  } else if (personUi.sort === 'date-asc') {
    list.sort((a, b) => (Number(a.year) || 9999) - (Number(b.year) || 9999));
  } else {
    list.sort((a, b) => (Number(b.rating) || 0) - (Number(a.rating) || 0));
  }
  return list;
}

function renderPersonCredits() {
  const grid = document.getElementById('pp-credits-grid');
  if (!grid) return;
  const credits = Array.isArray(activePersonContext?.full?.credits) ? activePersonContext.full.credits : [];
  const list = personVisibleCredits(credits);
  grid.className = `pp-grid ${personUi.view === 'list' ? 'list' : ''}`;
  grid.innerHTML = list.length
    ? list.map(renderPersonCreditCard).join('')
    : `<div class="muted">${credits.length ? 'No titles in this filter.' : 'Loading filmography…'}</div>`;
  const count = document.getElementById('pp-credits-count');
  if (count) count.textContent = credits.length ? `${list.length} titles` : '';
}

async function openPersonPage(person) {
  const id = String(person?.id || '').trim();
  const personName = String(person?.name || '').trim();
  if (!id && !personName) {
    showToast('Cast not identified on TMDB.');
    return;
  }
  activePersonContext = { ...person, id };
  personUi = { tab: 'filmography', type: 'all', sort: 'date', view: 'grid' };
  setTab('person');
  renderPersonScreen(person, null);
  if (activeTabName() !== 'person') return;
  try {
    const data = await invoke('person_details', { personId: Number(id) || null, name: personName || null });
    if (activePersonContext?.id === id && activePersonContext?.name === person.name && activeTabName() === 'person') {
      activePersonContext.full = data;
      renderPersonScreen(person, data);
    }
  } catch (error) {
    showToast(String(error));
  }
}

function renderPersonScreen(preview, data) {
  const d = data || {};
  const resolvedId = String(d.id || preview.id || '').trim();
  const personKey = String(resolvedId || preview.name);
  const name = d.name || preview.name || 'Cast';
  const photo = d.profile || preview.photo || '';
  const bigPhoto = d.profileLarge || photo;
  const credits = Array.isArray(d.credits) ? d.credits : [];
  const backdrop = credits.filter((c) => c.banner)[0]?.banner || '';
  const role = personRoleLabel(d);
  if (data && (resolvedId || name)) {
    syncFollowedPersonMeta({ id: resolvedId, name, photo, role });
  }
  const birthYear = d.birthday ? Number(d.birthday.slice(0, 4)) : 0;
  const yearFloor = birthYear > 1900 ? birthYear : 1920;
  const years = credits.map((c) => Number(c.year)).filter((y) => y >= yearFloor);
  const sinceYear = years.length ? Math.min(...years) : null;
  const biography = String(d.biography || '').trim();
  const following = isPersonFollowed({ id: resolvedId, name });
  const notified = notifiedPeople.has(personKey);

  const infoRows = [
    d.birthday && [PP_ICONS.cake, 'Birth', personBornLabel(d.birthday, d.deathday)],
    d.placeOfBirth && [PP_ICONS.pin, 'Local', d.placeOfBirth],
    credits.length && [PP_ICONS.film, 'Credits', `${credits.length} titles${sinceYear ? ` • since ${sinceYear}` : ''}`],
  ].filter(Boolean);

  const heroWrap = document.getElementById('person-hero-wrapper');
  const bodyWrap = document.getElementById('person-body-wrapper');
  if (!heroWrap) return;
  if (bodyWrap) bodyWrap.innerHTML = '';

  heroWrap.innerHTML = `\r\n    <div class="pp-page">\r\n      ${backdrop ? `<img class="pp-bg-banner" src="${esc(backdrop)}" alt="" />` : ''}\r\n      ${bigPhoto ? `<img class="pp-bg-photo" src="${esc(bigPhoto)}" alt="" />` : ''}\r\n      <div class="pp-bg-scrim"></div>\r\n      <button class="circle-back-btn pp-back" id="btn-person-back" title="Back" type="button">${PP_ICONS.back}</button>\r\n      <div class="pp-layout">\r\n        <aside class="pp-side">\r\n          <div class="pp-id">\r\n            <div class="pp-avatar">${photo ? `<img src="${esc(photo)}" alt="${esc(name)}" draggable="false" />` : esc(name.charAt(0).toUpperCase())}</div>\r\n            <div class="pp-id-text">\r\n              <h1 class="pp-name">${esc(name)}</h1>\r\n              <div class="pp-role">${esc(role)}</div>\r\n            </div>\r\n          </div>\r\n          <div class="pp-actions">\r\n            <button class="pp-follow ${following ? 'active' : ''}" id="btn-person-follow" type="button">${following ? PP_ICONS.check : PP_ICONS.plus}<span>${following ? 'Following' : 'Follow'}</span></button>\r\n            <button class="pp-circle ${notified ? 'active' : ''}" id="btn-person-bell" type="button" title="Notifications">${PP_ICONS.bell}</button>\r\n            <button class="pp-circle" id="btn-person-homepage" type="button" title="Open on TMDB">${PP_ICONS.share}</button>\r\n          </div>\r\n          ${infoRows.length ? `<div class="pp-card-box pp-info">\r\n            ${infoRows.map(([icon, label, value]) => `<div class="pp-info-row"><span class="pp-info-icon">${icon}</span><span class="pp-info-label">${esc(label)}</span><strong>${esc(value)}</strong></div>`).join('')}\r\n          </div>` : ''}\r\n          ${biography ? `<div class="pp-card-box pp-bio-box">\r\n            <h3>Biography</h3>\r\n            <p class="pp-bio clamped" id="person-bio">${esc(biography)}</p>\r\n            <button class="pp-more" id="btn-person-bio" type="button">Read more ⌄</button>\r\n          </div>` : ''}\r\n        </aside>\r\n        <main class="pp-main">\r\n          <div class="pp-tabs" role="tablist">\r\n            <button class="pp-tab ${personUi.tab === 'overview' ? 'active' : ''}" data-person-tab="overview" type="button">Overview</button>\r\n            <button class="pp-tab ${personUi.tab === 'filmography' ? 'active' : ''}" data-person-tab="filmography" type="button">Filmography</button>\r\n          </div>\r\n          <section class="pp-panel" id="pp-panel-overview" ${personUi.tab === 'overview' ? '' : 'hidden'}>\r\n            <h2 class="pp-title">Best known</h2>\r\n            <div class="pp-grid" id="pp-known-grid"></div>\r\n          </section>\r\n          <section class="pp-panel" id="pp-panel-filmography" ${personUi.tab === 'filmography' ? '' : 'hidden'}>\r\n            <div class="pp-head">\r\n              <h2 class="pp-title">Filmography <span class="pp-count" id="pp-credits-count"></span></h2>\r\n              <div class="pp-controls">\r\n                <select class="pp-select" id="pp-filter-type" aria-label="Filter by type">\r\n                  <option value="all" ${personUi.type === 'all' ? 'selected' : ''}>All</option>\r\n                  <option value="movie" ${personUi.type === 'movie' ? 'selected' : ''}>Movies</option>\r\n                  <option value="series" ${personUi.type === 'series' ? 'selected' : ''}>Series</option>\r\n                </select>\r\n                <select class="pp-select" id="pp-sort" aria-label="Sort">\r\n                  <option value="date" ${personUi.sort === 'date' ? 'selected' : ''}>Newest</option>\r\n                  <option value="date-asc" ${personUi.sort === 'date-asc' ? 'selected' : ''}>Oldest</option>\r\n                  <option value="rating" ${personUi.sort === 'rating' ? 'selected' : ''}>Best rating</option>\r\n                </select>\r\n                <div class="pp-view-toggle">\r\n                  <button class="${personUi.view === 'grid' ? 'active' : ''}" data-person-view="grid" type="button" title="Grid">${PP_ICONS.grid}</button>\r\n                  <button class="${personUi.view === 'list' ? 'active' : ''}" data-person-view="list" type="button" title="List">${PP_ICONS.list}</button>\r\n                </div>\r\n              </div>\r\n            </div>\r\n            <div class="pp-grid" id="pp-credits-grid"></div>\r\n          </section>\r\n        </main>\r\n      </div>\r\n    </div>\r\n  `;

  const known = credits.slice().sort((a, b) => (Number(b.rating) || 0) - (Number(a.rating) || 0)).slice(0, 12);
  const knownGrid = document.getElementById('pp-known-grid');
  if (knownGrid) knownGrid.innerHTML = known.map(renderPersonCreditCard).join('');
  renderPersonCredits();

  document.getElementById('btn-person-back').addEventListener('click', () => {
    navigateBackTab();
  });
  document.getElementById('btn-person-follow').addEventListener('click', () => {
    const nowFollowing = toggleFollowPerson({ id: resolvedId, name, photo, role });
    showToast(nowFollowing ? `Following ${name}.` : `Unfollowed ${name}.`);
    renderPersonScreen(preview, data);
  });
  document.getElementById('btn-person-bell').addEventListener('click', () => {
    const was = notifiedPeople.has(personKey);
    if (was) notifiedPeople.delete(personKey); else notifiedPeople.add(personKey);
    showToast(was ? 'Notifications off.' : `You will be notified about ${name}.`);
    renderPersonScreen(preview, data);
  });
  document.getElementById('btn-person-homepage').addEventListener('click', () => {
    const url = d.homepage || (d.id ? `https://www.themoviedb.org/person/${d.id}` : '');
    if (url) invoke('open_external_url', { url }).catch((e) => showToast(String(e)));
  });
  document.getElementById('btn-person-bio')?.addEventListener('click', (e) => {
    const p = document.getElementById('person-bio');
    const clamped = p.classList.toggle('clamped');
    e.currentTarget.textContent = clamped ? 'Read more ⌄' : 'Show less ⌃';
  });
  heroWrap.querySelectorAll('[data-person-tab]').forEach((tab) => {
    tab.addEventListener('click', () => {
      personUi.tab = tab.dataset.personTab;
      heroWrap.querySelectorAll('[data-person-tab]').forEach((o) => o.classList.toggle('active', o === tab));
      document.getElementById('pp-panel-overview').hidden = personUi.tab !== 'overview';
      document.getElementById('pp-panel-filmography').hidden = personUi.tab !== 'filmography';
    });
  });
  document.getElementById('pp-filter-type').addEventListener('change', (e) => {
    personUi.type = e.target.value;
    renderPersonCredits();
  });
  document.getElementById('pp-sort').addEventListener('change', (e) => {
    personUi.sort = e.target.value;
    renderPersonCredits();
  });
  heroWrap.querySelectorAll('[data-person-view]').forEach((btn) => {
    btn.addEventListener('click', () => {
      personUi.view = btn.dataset.personView;
      heroWrap.querySelectorAll('[data-person-view]').forEach((o) => o.classList.toggle('active', o === btn));
      renderPersonCredits();
    });
  });
}

// --- FULL-SCREEN META DETAILS SCREEN (MetaDetailsScreen.kt) ---
function formatDetailStatus(status, isSeries) {
  const raw = String(status || '').trim();
  if (!raw) return '';
  switch (raw.toLowerCase()) {
    case 'released': return 'Released';
    case 'ended': return 'Ended';
    case 'returning series':
    case 'continuing': return 'Airing';
    case 'current': return 'Current';
    case 'canceled':
    case 'cancelled': return isSeries ? 'Canceled' : 'Dropped';
    case 'planned': return 'Planned';
    case 'in production': return 'In production';
    case 'post production': return 'Post-production';
    case 'rumored': return 'Rumored';
    case 'pilot': return 'Pilot';
    default: return raw;
  }
}

function formatDetailRuntime(rawRuntime) {
  const raw = String(rawRuntime || '').trim();
  if (!raw) return '';
  let mins = 0;
  const hMatch = raw.match(/(\d+)\s*h/i);
  const mMatch = raw.match(/(\d+)\s*m/i);
  if (hMatch || mMatch) {
    mins = (hMatch ? Number(hMatch[1]) * 60 : 0) + (mMatch ? Number(mMatch[1]) : 0);
  } else {
    const colon = raw.match(/^(\d+)\s*:\s*(\d{1,2})$/);
    if (colon) mins = Number(colon[1]) * 60 + Number(colon[2]);
    else if (/^\d+$/.test(raw)) mins = Number(raw);
  }
  if (!Number.isFinite(mins) || mins <= 0) return raw;
  const h = Math.floor(mins / 60);
  const m = mins % 60;
  if (h > 0 && m > 0) return `${h}h ${m}m`;
  if (h > 0) return `${h}h`;
  return `${m}m`;
}

function formatDetailReleaseDate(raw) {
  const text = String(raw || '').trim();
  if (!text) return '';
  if (/^\d{4}$/.test(text)) return text;
  const iso = text.match(/^(\d{4})-(\d{2})-(\d{2})/);
  if (!iso) return text;
  const d = new Date(Number(iso[1]), Number(iso[2]) - 1, Number(iso[3]));
  if (Number.isNaN(d.getTime())) return text;
  return d.toLocaleDateString(window.nuvioI18n?.getLang?.() === 'en' ? 'en-US' : 'da-DK', { day: 'numeric', month: 'short', year: 'numeric' });
}

function normalizePersonRole(role) {
  const r = String(role || '').trim();
  if (!r) return '';
  const low = r.toLowerCase();
  if (low === 'director') return 'Director';
  if (low === 'creator') return 'Creator';
  if (low === 'writer' || low === 'screenplay') return 'Writer';
  return r;
}

function extractDetailPeople(m) {
  const dirs = [];
  const dirSeen = new Map();
  const actors = [];
  const actorSeen = new Map();

  const pushEntry = (target, seen, entry, fallbackRole = '') => {
    if (!entry) return;
    const isObj = typeof entry === 'object';
    const name = String(isObj ? (entry.name || '') : entry).trim();
    if (!name) return;
    const role = normalizePersonRole(isObj ? (entry.character || entry.role || fallbackRole) : fallbackRole);
    let photo = isObj ? (entry.photo || entry.profile || entry.image || entry.profile_path || '') : '';
    if (photo && photo.startsWith('/')) photo = `https://image.tmdb.org/t/p/w185${photo}`;
    const id = isObj ? String(entry.id || entry.tmdbId || '').trim() : '';
    const key = target === actors ? name.toLowerCase() : `${name.toLowerCase()}|${role.toLowerCase()}`;
    if (seen.has(key)) {
      const prev = seen.get(key);
      if (!prev.character && role) prev.character = role;
      if (!prev.photo && photo) prev.photo = photo;
      if (!prev.id && id) prev.id = id;
      return;
    }
    const item = { id, name, character: role, photo };
    seen.set(key, item);
    target.push(item);
  };

  if (Array.isArray(m.app_extras?.creators)) {
    m.app_extras.creators.forEach((c) => pushEntry(dirs, dirSeen, c, 'Creator'));
  }
  if (Array.isArray(m.app_extras?.directors)) {
    m.app_extras.directors.forEach((d) => pushEntry(dirs, dirSeen, d, 'Director'));
  }
  if (Array.isArray(m.director)) {
    m.director.forEach((d) => pushEntry(dirs, dirSeen, d, 'Director'));
  } else if (typeof m.director === 'string' && m.director.trim()) {
    m.director.split(',').forEach((d) => pushEntry(dirs, dirSeen, d.trim(), 'Director'));
  }

  const linkedCast = Array.isArray(m.links)
    ? m.links.filter((link) => /^(cast|actors?)$/i.test(link?.category)).map((link) => link.name)
    : [];
  const rawCast = [m.castMembers, m.credits_cast, m.app_extras?.cast, m.cast, linkedCast]
    .flatMap((source) => Array.isArray(source) ? source : typeof source === 'string' ? source.split(',') : []);
  rawCast.forEach((c) => {
    const isObj = typeof c === 'object';
    const name = String(isObj ? (c?.name || '') : (c || '')).trim();
    const role = normalizePersonRole(isObj ? (c?.character || c?.role || '') : '');
    const key = `${name.toLowerCase()}|${role.toLowerCase()}`;
    if (dirSeen.has(key)) {
      pushEntry(dirs, dirSeen, c, role);
    } else {
      pushEntry(actors, actorSeen, c, '');
    }
  });

  return [...dirs, ...actors];
}

function extractProductionCompanies(m, isSeries) {
  const parseList = (val) => {
    if (Array.isArray(val)) {
      return val.map((c) => (typeof c === 'string'
        ? { name: c.trim(), logo: '', id: '' }
        : { name: String(c?.name || '').trim(), logo: c?.logo || c?.logoUrl || '', id: c?.id || c?.tmdbId || '' }))
        .filter((c) => c.name);
    }
    if (typeof val === 'string' && val.trim()) {
      return val.split(',').map((s) => ({ name: s.trim(), logo: '', id: '' })).filter((c) => c.name);
    }
    return [];
  };
  const prod = parseList(m.productionCompanies).length
    ? parseList(m.productionCompanies)
    : (parseList(m.app_extras?.productionCompanies).length ? parseList(m.app_extras?.productionCompanies) : parseList(m.production));
  const net = parseList(m.networkCompanies).length
    ? parseList(m.networkCompanies)
    : (parseList(m.app_extras?.networks).length ? parseList(m.app_extras?.networks) : parseList(m.networks));
  const chosen = isSeries ? (net.length ? net : prod) : (prod.length ? prod : net);
  if (!isSeries) {
    const withLogo = chosen.filter((c) => c.logo);
    return (withLogo.length ? withLogo : chosen).slice(0, 6);
  }
  return chosen.slice(0, 6);
}

function localizeTrailerCategory(rawType) {
  const t = String(rawType || '').trim();
  if (!t) return 'Trailer';
  switch (t.toLowerCase()) {
    case 'trailer': return 'Trailer';
    case 'teaser': return 'Teaser';
    case 'clip': return 'Clip';
    case 'featurette': return 'Featurette';
    case 'behind the scenes': return 'Behind the scenes';
    case 'bloopers': return 'Bloopers';
    default: return t;
  }
}

function extractYoutubeKey(item) {
  const direct = String(item?.key || item?.source || '').trim();
  if (direct && /^[A-Za-z0-9_-]{6,20}$/.test(direct)) return direct;
  const url = String(item?.url || '').trim();
  const match = url.match(/(?:youtube\.com\/watch\?v=|youtu\.be\/|youtube\.com\/embed\/)([A-Za-z0-9_-]{6,20})/i);
  return match ? match[1] : '';
}

function extractDetailTrailers(m, fallbackTitle, fallbackRelease) {
  const raw = [
    ...(Array.isArray(m.trailers) ? m.trailers : []),
    ...(Array.isArray(m.trailerStreams) ? m.trailerStreams : []),
  ];
  const seen = new Set();
  const out = [];
  raw.forEach((tr) => {
    if (!tr || typeof tr !== 'object') return;
    const key = extractYoutubeKey(tr);
    const url = tr.url || (key ? `https://www.youtube.com/watch?v=${key}` : '');
    if (!key && !url) return;
    const dedupe = key || url;
    if (seen.has(dedupe)) return;
    seen.add(dedupe);
    const category = localizeTrailerCategory(tr.type);
    const titleText = String(tr.name || tr.title || '').trim() || `${category} - ${fallbackTitle}`;
    const rawYear = String(tr.publishedAt || tr.published_at || tr.year || fallbackRelease || '').trim();
    const yearMatch = rawYear.match(/\b(\d{4})\b/);
    out.push({
      key,
      url,
      category,
      name: titleText,
      year: yearMatch ? yearMatch[1] : '',
      thumb: key ? `https://img.youtube.com/vi/${key}/hqdefault.jpg` : '',
    });
  });
  return out;
}

function renderDetailsLoading() {
  const backdropEl = document.getElementById('detail-screen-backdrop');
  if (backdropEl) backdropEl.innerHTML = '';
  const heroWrap = document.getElementById('detail-hero-wrapper');
  if (heroWrap) {
    heroWrap.innerHTML = `\r\n      <div class="detail-loading-stage">\r\n        <div class="detail-top-bar">\r\n          <button class="circle-back-btn" id="btn-detail-back" title="Back">\r\n            <svg viewBox="0 0 24 24" width="20" height="20"><path fill="currentColor" d="M15.41 7.41L14 6l-6 6l6 6l1.41-1.41L10.83 12z"/></svg>\r\n          </button>\r\n        </div>\r\n        <div class="detail-loading-spinner" aria-label="Loading details"></div>\r\n      </div>\r\n    `;
    document.getElementById('btn-detail-back')?.addEventListener('click', () => navigateBackTab());
  }
  const bodyWrap = document.getElementById('detail-body-wrapper');
  if (bodyWrap) bodyWrap.innerHTML = '';
}

async function openDetailsPage(preview, opts = {}) {
  activeMetaContext = { ...preview, full: null };
  setTab('details', { fromBack: Boolean(opts.fromBack) });

  const cached = getCachedMetaDetails(preview.type, preview.id);
  if (cached) {
    activeMetaContext.full = cached;
    renderDetailsScreen(preview, cached);
    return;
  }

  renderDetailsLoading();

  try {
    const meta = await fetchMetaDetailsCached(preview.type, preview.id);
    if (activeMetaContext?.id === preview.id) {
      activeMetaContext.full = meta;
      renderDetailsScreen(preview, meta);
    }
  } catch {
    if (activeMetaContext?.id === preview.id) {
      renderDetailsScreen(preview, null);
    }
  }
}

function findCwResumeForContent(contentId) {
  const src = activeProgressSource();
  if (src === 'simkl') return cwCardsCache.find((c) => simklProgressMatches(c, contentId)) || null;
  if (src === 'mdblist') return cwCardsCache.find((c) => mdblistMatchesCard(c, contentId)) || null;
  return cwCardsCache.find((c) => c.content_id === contentId) || null;
}

// Revela as seções do detalhe conforme entram na tela (fade + slide suave).
let detailRevealObserver = null;

function armDetailReveal(wrap) {
  if (!wrap) return;
  const sections = Array.from(wrap.children)
    .filter((el) => el.matches('section, .detail-episodes-shell'));
  if (!sections.length) return;
  const reduceMotion = window.matchMedia?.('(prefers-reduced-motion: reduce)')?.matches;
  if (reduceMotion || typeof IntersectionObserver !== 'function') {
    sections.forEach((s) => s.classList.add('nv-in'));
    return;
  }
  detailRevealObserver?.disconnect();
  try {
    detailRevealObserver = new IntersectionObserver((entries) => {
      entries.forEach((entry) => {
        if (!entry.isIntersecting) return;
        entry.target.classList.add('nv-in');
        detailRevealObserver?.unobserve(entry.target);
      });
    }, { root: mainViewportEl, rootMargin: '0px 0px -6% 0px', threshold: 0.01 });
  } catch {
    sections.forEach((s) => s.classList.add('nv-in'));
    return;
  }
  sections.forEach((section, idx) => {
    section.classList.add('nv-reveal');
    section.style.setProperty('--nv-delay', `${Math.min(idx, 4) * 45}ms`);
    detailRevealObserver.observe(section);
  });
  // Rede de segurança: se nada for revelado (painel oculto/observer bloqueado),
  // as seções aparecem mesmo assim em vez de ficarem invisíveis.
  setTimeout(() => {
    if (!sections.some((s) => s.classList.contains('nv-in'))) {
      sections.forEach((s) => s.classList.add('nv-in'));
    }
  }, 1500);
}

function updateDetailScrollDim() {
  const dim = document.getElementById('detail-scroll-dim');
  const hero = document.querySelector('#tab-details .detail-hero');
  if (!dim || !hero) return;
  if (document.getElementById('tab-details')?.classList.contains('is-mobile-detail')) {
    dim.style.opacity = '0';
    return;
  }
  const heroH = hero.offsetHeight || 660;
  const progress = Math.min(1, Math.max(0, (mainViewportEl?.scrollTop || 0) / (heroH * 0.75)));
  const mode = appSettings?.detail_bg_mode || 'cinematic';
  const maxAlpha = mode === 'normal' ? 0.86 : 0.36;
  dim.style.opacity = (progress * maxAlpha).toFixed(3);
}

function renderDetailsScreen(preview, meta) {
  const m = meta || {};
  const title = m.name || preview.name || 'Untitled';
  const rawBg = m.background || preview.banner || m.poster || '';
  const bg = desktopPresentation
    ? rawBg.replace(/(image\.tmdb\.org\/t\/p\/)w\d+\//, '$1original/')
    : optimizeBackdropUrl(rawBg, 1280);
  const isMobileDetail = !desktopPresentation && (isMobileLayout() || isAndroidWebView());
  document.getElementById('tab-details')?.classList.toggle('is-mobile-detail', isMobileDetail);
  const backdropEl = document.getElementById('detail-screen-backdrop');
  if (backdropEl) {
    backdropEl.innerHTML = `\r\n      ${bg ? `<img class="detail-screen-bg" src="${esc(bg)}" decoding="async" alt="" />` : ''}\r\n      <div class="detail-scrim-side"></div>\r\n      <div class="detail-scroll-dim" id="detail-scroll-dim"></div>\r\n    `;
  }
  const logo = m.logo || preview.logo || '';
  const desc = m.description || preview.description || '';
  const release = m.releaseInfo || preview.release_info || '';
  const imdb = formatHeroImdb(m.imdbRating || preview.imdb_rating || '');
  const runtime = formatDetailRuntime(m.runtime || '');
  const resolvedTmdbId = m.moviedb_id || m.tmdb_id || preview.tmdbId || null;
  const ageRating = String(m.ageRating || m.app_extras?.certificationLocal || m.certification || m.app_extras?.certification || '').trim();
  const genres = Array.isArray(m.genres) ? m.genres : [];
  const videos = Array.isArray(m.videos) ? m.videos : [];
  const isSeriesLike = preview.type === 'series' || videos.some((v) => v.season != null || v.episode != null);
  const statusLabel = formatDetailStatus(m.status, isSeriesLike);
  const seasonInfo = new Map((m.tmdbSeasons || []).map((s) => [s.number, s]));
  const seasons = [...new Set([
    ...videos.map((v) => v.season ?? 1),
    ...(appSettings?.services?.tmdb_episodes ? seasonInfo.keys() : []),
  ])].sort((a, b) => a - b);
  const numberedSeasonCount = seasons.filter((s) => s > 0).length;
  const seasonCountLabel = numberedSeasonCount > 0
    ? (numberedSeasonCount === 1 ? '1 season' : `${numberedSeasonCount} seasons`)
    : '';
  const cast = extractDetailPeople(m);
  const companies = extractProductionCompanies(m, isSeriesLike);
  const trailers = extractDetailTrailers(m, title, release);

  // Linha de fatos + créditos no padrão do Nuvio Mobile (ano • temporadas • duração • classificação • IMDb)
  const releaseYear = (String(release).match(/\b(?:19|20)\d{2}\b/) || [''])[0];
  const roleNames = (matcher) => cast
    .filter((c) => matcher.test(String(c.character || '')))
    .map((c) => c.name)
    .filter(Boolean);
  const writerNames = (() => {
    const raw = m.writers;
    const list = Array.isArray(raw) ? raw : (typeof raw === 'string' ? raw.split(',') : []);
    const names = list
      .map((w) => String(typeof w === 'object' ? (w?.name || '') : w).trim())
      .filter(Boolean);
    return names.length ? names : roleNames(/^writer$/i);
  })();
  const creditPlural = { Director: 'Directors', Writer: 'Writers', Creator: 'Creators' };
  const creditLines = (isSeriesLike
    ? [['Creator', roleNames(/^creator$/i)], ['Writer', writerNames]]
    : [['Director', roleNames(/^director$/i)], ['Writer', writerNames]])
    .filter(([, names]) => names.length)
    .map(([label, names]) => [names.length > 1 ? creditPlural[label] : label, names.slice(0, 3).join(', ')]);
  const genreLine = genres.slice(0, isMobileDetail ? 3 : 4).join(' • ');
  const badgeParts = [ageRating, statusLabel ? statusLabel.toUpperCase() : ''].filter(Boolean);
  const extRatingsHtml = ratingBadges(m.externalRatings);
  const showDetailImdb = imdb && !(appSettings?.services?.mdblist_enabled && Array.isArray(m.externalRatings) && m.externalRatings.length);

  const inLib = librarySet.has(libKey(preview.id, preview.type));
  const titleWatched = watchedSet.has(preview.id);
  const cwResume = findCwResumeForContent(preview.id);

  let defaultPlayId = preview.id.startsWith('tmdb:') && m.imdb_id ? m.imdb_id : preview.id;
  let defaultPlayLabel = cwResume ? 'Resume' : 'Watch';
  let defaultEpisodeInfo = null;
  let resumeSecs = cwResume ? Math.max(0, (cwResume.position_ms || 0) / 1000) : 0;

  if (videos.length > 0) {
    let chosenEp = null;
    if (cwResume?.video_id) {
      chosenEp = videos.find((v) => v.id === cwResume.video_id)
        || videos.find((v) => v.season === cwResume.season && (v.episode ?? v.number) === cwResume.episode);
    }
    if (!chosenEp) {
      chosenEp = videos.find((v) => (v.season ?? 1) > 0) || videos[0];
      if (!cwResume || cwResume.video_id !== chosenEp.id) resumeSecs = 0;
    }
    defaultPlayId = chosenEp.id || preview.id;
    const s = chosenEp.season ?? 1;
    const e = chosenEp.episode ?? chosenEp.number ?? 1;
    defaultPlayLabel = `${cwResume?.video_id === chosenEp.id ? 'Resume' : 'Watch'} T${s} E${e}`;
    defaultEpisodeInfo = chosenEp;
  }

  const factsRowHtml = `\r\n    <div class="detail-meta-chips detail-fact-row">\r\n      ${releaseYear ? `<span class="detail-fact-year">${esc(releaseYear)}</span>` : (release ? `<span class="detail-fact-year">${esc(formatDetailReleaseDate(release))}</span>` : '')}\r\n      ${seasonCountLabel ? `<span class="detail-fact-item">${esc(seasonCountLabel)}</span>` : ''}\r\n      ${runtime ? `<span class="detail-fact-item">${esc(runtime)}</span>` : ''}\r\n      ${desktopPresentation ? (ageRating ? `<span class="detail-age-badge">${esc(ageRating)}</span>` : '') : badgeParts.length ? `\r\n        <span class="hero-status-pill">\r\n          <span>${esc(badgeParts[0])}</span>\r\n          ${badgeParts[1] ? `<span class="hero-status-divider"></span><span>${esc(badgeParts[1])}</span>` : ''}\r\n        </span>\r\n      ` : ''}\r\n      ${showDetailImdb ? `<span class="imdb-chip"><img src="assets/rating_imdb.png" alt="IMDb" /> ${esc(imdb)}</span>` : ''}\r\n      ${desktopPresentation ? '' : extRatingsHtml}\r\n    </div>\r\n    ${desktopPresentation && extRatingsHtml ? `<div class="desktop-detail-ratings">${extRatingsHtml}</div>` : ''}\r\n  `;
  const creditsHtml = creditLines.length ? `\r\n    <div class="detail-credit-lines">\r\n      ${creditLines.map(([label, value]) => `\r\n        <p class="detail-credit-line"><span class="detail-credit-label">${esc(label)}:</span> ${esc(value)}</p>\r\n      `).join('')}\r\n    </div>\r\n  ` : '';
  const synopsisHtml = desc ? `\r\n    <div class="detail-synopsis-wrap">\r\n      <p class="detail-synopsis clamped" id="detail-synopsis">${esc(desc)}</p>\r\n      <button class="link-btn detail-synopsis-toggle" id="btn-toggle-synopsis">${isMobileDetail ? 'Show more ▾' : 'See more'}</button>\r\n    </div>\r\n  ` : '';
  const actionsRowHtml = `\r\n    <div class="detail-actions-row">\r\n      <button class="detail-play-btn" id="btn-detail-play">\r\n        <svg viewBox="0 0 24 24" width="20" height="20"><path fill="currentColor" d="M8 5v14l11-7z"/></svg>\r\n        <span>${esc(defaultPlayLabel)}</span>\r\n      </button>\r\n      <button class="detail-circle-action ${inLib ? 'active' : ''}" id="btn-detail-library" title="${inLib ? 'Remove from Library' : 'Save to Library'}">${inLib ? '&#10003;' : '+'}</button>\r\n      <div class="detail-more-actions">\r\n        <button class="detail-circle-action ${titleWatched ? 'active' : ''}" id="btn-detail-watched" title="${titleWatched ? 'Mark as unwatched' : 'Mark as watched'}">\r\n          <svg viewBox="0 0 24 24" width="18" height="18"><path fill="currentColor" d="M12 4.5C7 4.5 2.73 7.61 1 12c1.73 4.39 6 7.5 11 7.5s9.27-3.11 11-7.5c-1.73-4.39-6-7.5-11-7.5M12 17a5 5 0 1 1 0-10 5 5 0 0 1 0 10m0-8a3 3 0 1 0 0 6 3 3 0 0 0 0-6"/></svg>\r\n        </button>\r\n        ${videos.length > 1 ? `\r\n          <button class="detail-circle-action" id="btn-detail-shuffle" title="Random episode">\r\n            <svg viewBox="0 0 24 24" width="18" height="18"><path fill="currentColor" d="M10.59 9.17 5.41 4 4 5.41l5.17 5.17zM14.5 4l2.04 2.04L4 18.59 5.41 20 17.96 7.46 20 9.5V4zm.33 9.41-1.41 1.41 3.13 3.13L14.5 20H20v-5.5l-2.04 2.04z"/></svg>\r\n          </button>\r\n        ` : ''}\r\n        ${trailers.length ? `\r\n          <button class="detail-circle-action" id="btn-detail-trailer" title="Watch Trailer">\r\n            <svg viewBox="0 0 24 24" width="18" height="18"><path fill="currentColor" d="M18 4l2 4h-3l-2-4h-2l2 4h-3l-2-4H8l2 4H7L5 4H4a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2V4z"/></svg>\r\n          </button>\r\n        ` : ''}\r\n      </div>\r\n      <button class="detail-circle-action detail-more-toggle" id="btn-detail-more" type="button" aria-label="More actions" aria-expanded="false" title="More actions">⋯</button>\r\n    </div>\r\n  `;

  const heroWrap = document.getElementById('detail-hero-wrapper');
  heroWrap.innerHTML = `\r\n    <div class="detail-hero">\r\n      <div class="detail-top-bar">\r\n        <button class="circle-back-btn" id="btn-detail-back" title="Back">\r\n          <svg viewBox="0 0 24 24" width="20" height="20"><path fill="currentColor" d="M15.41 7.41L14 6l-6 6l6 6l1.41-1.41L10.83 12z"/></svg>\r\n        </button>\r\n      </div>\r\n      <div class="detail-hero-content">\r\n        ${logo ? `<img class="detail-logo" src="${esc(logo)}" decoding="async" alt="${esc(title)}" />` : `<h1 class="detail-title">${esc(title)}</h1>`}\r\n        ${isMobileDetail ? `\r\n          ${genreLine ? `<div class="detail-genres">${esc(genreLine)}</div>` : ''}\r\n        ` : `\r\n          ${factsRowHtml}\r\n          ${genreLine ? `<div class="detail-genres">${esc(genreLine)}</div>` : ''}\r\n          ${desktopPresentation ? '' : creditsHtml}\r\n          ${synopsisHtml}\r\n          ${actionsRowHtml}\r\n        `}\r\n      </div>\r\n    </div>\r\n  `;

  const detailLogoImg = heroWrap.querySelector('.detail-logo');
  if (detailLogoImg) {
    detailLogoImg.addEventListener('error', () => {
      const heading = document.createElement('h1');
      heading.className = 'detail-title';
      heading.textContent = title;
      detailLogoImg.replaceWith(heading);
    }, { once: true });
  }

  document.getElementById('btn-detail-back').addEventListener('click', () => navigateBackTab());
  document.getElementById('btn-detail-floating-back')?.addEventListener('click', () => navigateBackTab());
  const floatingTitle = document.getElementById('detail-floating-title');
  if (floatingTitle) floatingTitle.textContent = title;
  const floatingLibBtn = document.getElementById('btn-detail-floating-library');
  if (floatingLibBtn) {
    floatingLibBtn.classList.toggle('active', inLib);
    floatingLibBtn.innerHTML = inLib ? '&#10003;' : '+';
    floatingLibBtn.onclick = () => document.getElementById('btn-detail-library')?.click();
  }
  const detailBodyEl = document.getElementById('detail-body-wrapper');
  if (detailBodyEl && isMobileDetail) {
    detailBodyEl.classList.remove('mobile-entering');
    void detailBodyEl.offsetWidth;
    detailBodyEl.classList.add('mobile-entering');
  }

  const bodyWrap = document.getElementById('detail-body-wrapper');
  // Cada seção é montada separada e depois ordenada conforme Ajustes → Layout →
  // Tela de detalhes (igual ao MetaScreenSectionKey/MetaScreenSettings do NuvioMobile).
  const detailBlocks = {};
  if (isMobileDetail) {
    detailBlocks.actions = `<section class="detail-mobile-actions-block">${actionsRowHtml}</section>`;
    detailBlocks.overview = `<section class="detail-mobile-overview-block">${factsRowHtml}${creditsHtml}${synopsisHtml}</section>`;
  }
  if (seasons.length > 0) {
    const defaultSeason = seasons.find((s) => s > 0) ?? seasons[0];
    const desktopSeasons = !isAndroidWebView() && !window.webOS;
    const displayedSeasons = desktopSeasons ? [...seasons.filter(s => s !== 0), ...seasons.filter(s => s === 0)] : seasons;
    detailBlocks.episodes = `\r\n      <div class="detail-episodes-shell">\r\n        <div class="detail-seasons-header ${desktopSeasons ? 'desktop-seasons' : ''}">\r\n          <h3 class="detail-section-title detail-seasons-heading">Seasons</h3>\r\n          <div class="season-pills" id="detail-season-pills" style="margin-bottom:0;">\r\n            ${displayedSeasons.map((s) => {
              const seasonPoster = !desktopSeasons && optimizePosterUrl(seasonInfo.get(s)?.poster || m.poster || preview.poster || bg, 185);
              const hasExplicitPoster = Boolean(seasonInfo.get(s)?.poster);
              return `<button class="season-pill ${s === defaultSeason ? 'active' : ''}" aria-pressed="${s === defaultSeason}" data-season="${s}">${seasonPoster ? `<img class="season-thumb ${hasExplicitPoster ? '' : 'season-thumb-fallback'}" src="${esc(seasonPoster)}" loading="lazy" decoding="async" alt="" />` : ''}<span class="season-pill-label">${s === 0 ? 'Specials' : `Season ${s}`}</span></button>`;
            }).join('')}\r\n          </div>\r\n          <button class="season-view-toggle" id="btn-season-view-toggle" type="button" aria-label="Switch season view">Posters</button>\r\n        </div>\r\n        <div class="detail-ep-meta-bar" id="detail-ep-meta-bar">\r\n          <span id="detail-ep-count"></span>\r\n        </div>\r\n        <div class="episodes-grid shelf-row${(desktopSeasons || (isMobileDetail && !window.webOS)) ? ' overlay-episodes' : ''}${(typeof detailEpisodeStyle === 'function' ? detailEpisodeStyle() : 'horizontal') === 'list' ? ' is-list' : ''}" id="detail-episodes-grid"></div>\r\n      </div>\r\n    `;
  }

  if (companies.length > 0) {
    const prodTitle = isSeriesLike ? 'Networks' : 'Production';
    detailBlocks.production = `\r\n      <section class="production-section">\r\n        <h3 class="detail-section-title">${prodTitle}</h3>\r\n        <div class="production-chips-row">\r\n          ${companies.map((c) => `\r\n            <div class="production-chip" title="${esc(c.name)}">\r\n              ${c.logo ? `<img src="${esc(c.logo)}" alt="${esc(c.name)}" loading="lazy" draggable="false" />` : `<span>${esc(c.name)}</span>`}\r\n            </div>\r\n          `).join('')}\r\n        </div>\r\n      </section>\r\n    `;
  }

  if (cast.length > 0) {
    detailBlocks.cast = `\r\n      <section>\r\n        <h3 class="detail-section-title">Cast</h3>\r\n        <div class="cast-row shelf-row">\r\n          ${cast.slice(0, 24).map((c) => {
            const actorName = c.name || '';
            const character = c.character || '';
            const photo = optimizePosterUrl(c.photo || '', 185);
            const personId = c.id || '';
            const personAttrs = actorName
              ? ` data-person-id="${esc(personId)}" data-person-name="${esc(actorName)}" data-person-photo="${esc(photo)}" role="button" tabindex="0"`
              : '';
            return `\r\n              <div class="cast-portrait-card"${personAttrs}>\r\n                <div class="cast-avatar-circle">\r\n                  ${photo ? `<img src="${esc(photo)}" alt="${esc(actorName)}" loading="lazy" decoding="async" draggable="false" />` : esc(actorName.charAt(0).toUpperCase())}\r\n                </div>\r\n                <div class="cast-actor-name">${esc(actorName)}</div>\r\n                ${character ? `<div class="cast-char-name">${esc(character)}</div>` : ''}\r\n              </div>\r\n            `;
          }).join('')}\r\n        </div>\r\n      </section>\r\n    `;
  }

  let trailerGroups = null;
  let defaultTrailerCategory = '';
  if (trailers.length > 0) {
    trailerGroups = new Map();
    trailers.forEach((tr) => {
      if (!trailerGroups.has(tr.category)) trailerGroups.set(tr.category, []);
      trailerGroups.get(tr.category).push(tr);
    });
    const categories = Array.from(trailerGroups.keys());
    defaultTrailerCategory = categories.find((c) => c.toLowerCase() === 'trailer') || categories[0];
    detailBlocks.trailers = `\r\n      <section class="detail-trailers-section">\r\n        <div class="trailer-header-row">\r\n          <h3 class="detail-section-title">Trailers</h3>\r\n          <div class="trailer-cat-wrap">\r\n            <select id="detail-trailer-category" class="trailer-cat-select" aria-label="Trailer category">\r\n              ${categories.map((cat) => `<option value="${esc(cat)}"${cat === defaultTrailerCategory ? ' selected' : ''} data-nv-menu-label="${esc(cat)} (${trailerGroups.get(cat).length})">${esc(cat)}</option>`).join('')}\r\n            </select>\r\n            <svg class="trailer-cat-chevron" viewBox="0 0 24 24" width="16" height="16"><path fill="currentColor" d="M7.41 8.59 12 13.17l4.59-4.58L18 10l-6 6-6-6z"/></svg>\r\n          </div>\r\n        </div>\r\n        <div class="shelf-row detail-trailers-row" id="detail-trailers-row"></div>\r\n      </section>\r\n    `;
  }

  const infoRows = [
    ...(desktopPresentation ? creditLines : []),
    statusLabel && ['Status', statusLabel],
    release && ['Release information', formatDetailReleaseDate(release)],
    runtime && ['Duration', runtime],
    ageRating && ['Rating', ageRating],
    m.country && ['Country of origin', m.country],
    m.language && ['Original language', String(m.language).toUpperCase()],
  ].filter(Boolean);

  if (infoRows.length > 0) {
    const infoTitle = isSeriesLike ? 'Series details' : 'Movie details';
    detailBlocks.details = `\r\n      <section>\r\n        <h3 class="detail-section-title">${infoTitle}</h3>\r\n        <div class="detail-info-table">\r\n          ${infoRows.map(([k, v]) => `\r\n            <div class="detail-info-row">\r\n              <span class="detail-info-label">${esc(k)}</span>\r\n              <span class="detail-info-value">${esc(v)}</span>\r\n            </div>\r\n          `).join('')}\r\n        </div>\r\n      </section>\r\n    `;
  }

  if (!isSeriesLike) {
    detailBlocks.collection = metadataLandscapeShelf(m.collectionName || 'Collection', m.tmdbCollection);
  }
  if (typeof simklUses !== 'function' || !simklUses('similar')) {
    detailBlocks.similar = metadataLandscapeShelf('More like this', m.tmdbSimilar);
  }
  bodyWrap.innerHTML = typeof orderedDetailHtml === 'function'
    ? orderedDetailHtml(detailBlocks)
    : Object.values(detailBlocks).join('');

  // Conecta sinopse e ações tanto no herói (desktop) quanto no corpo (celular/Android)
  const detailsTabRoot = document.getElementById('tab-details');
  const synopsisEl = document.getElementById('detail-synopsis');
  const toggleSynopsisBtn = document.getElementById('btn-toggle-synopsis');
  if (synopsisEl && toggleSynopsisBtn) {
    requestAnimationFrame(() => {
      if (synopsisEl.scrollHeight <= synopsisEl.clientHeight + 2) {
        toggleSynopsisBtn.hidden = true;
      }
    });
  }
  if (typeof detailSectionEnabled === 'function') {
    if (!detailSectionEnabled('actions')) {
      detailsTabRoot?.querySelector('.detail-actions-row')?.style.setProperty('display', 'none');
    }
    if (!detailSectionEnabled('overview')) {
      detailsTabRoot?.querySelector('#detail-synopsis')?.style.setProperty('display', 'none');
      detailsTabRoot?.querySelector('#btn-toggle-synopsis')?.style.setProperty('display', 'none');
    }
  }
  const moreToggle = document.getElementById('btn-detail-more');
  moreToggle?.addEventListener('click', () => {
    const row = moreToggle.closest('.detail-actions-row');
    if (!row) return;
    const expanded = row.classList.toggle('expanded');
    moreToggle.setAttribute('aria-expanded', expanded ? 'true' : 'false');
  });
  toggleSynopsisBtn?.addEventListener('click', (e) => {
    const p = document.getElementById('detail-synopsis');
    if (!p) return;
    const btn = e.currentTarget;
    const wasClamped = p.classList.contains('clamped');
    const startHeight = p.getBoundingClientRect().height;
    const reduceMotion = window.matchMedia?.('(prefers-reduced-motion: reduce)')?.matches;
    p.style.maxHeight = 'none';
    p.classList.toggle('clamped', !wasClamped);
    const endHeight = p.getBoundingClientRect().height;
    if (reduceMotion) {
      p.style.maxHeight = '';
    } else {
      p.style.maxHeight = `${startHeight}px`;
      p.style.transition = 'max-height 0.34s cubic-bezier(0.22, 1, 0.36, 1)';
      void p.offsetHeight;
      p.style.maxHeight = `${endHeight}px`;
      const clear = () => {
        p.style.maxHeight = wasClamped ? `${endHeight}px` : '';
        p.style.transition = '';
        p.removeEventListener('transitionend', clear);
      };
      p.addEventListener('transitionend', clear);
    }
    btn.textContent = isMobileDetail
      ? (wasClamped ? 'Show less ▴' : 'Show more ▾')
      : (wasClamped ? 'Show less' : 'See more');
  });
  document.getElementById('btn-detail-shuffle')?.addEventListener('click', () => {
    const pool = videos.filter((v) => (v.season ?? 1) > 0);
    const list = pool.length ? pool : videos;
    const picked = list[Math.floor(Math.random() * list.length)];
    if (!picked) return;
    openStreamsScreen({
      mediaType: preview.type,
      videoId: picked.id || preview.id,
      contentId: preview.id,
      tmdbId: resolvedTmdbId ? String(resolvedTmdbId) : null,
      title,
      logo,
      background: bg,
      poster: m.poster || preview.poster || '',
      episode: picked,
      videos,
      resumePositionSecs: 0,
    });
  });
  document.getElementById('btn-detail-trailer')?.addEventListener('click', () => {
    const tr = trailers[0];
    if (tr?.url) invoke('open_external_url', { url: tr.url }).catch((e) => showToast(String(e)));
  });
  document.getElementById('btn-detail-library')?.addEventListener('click', async (e) => {
    const btn = e.currentTarget;
    const saved = await toggleItemLibrary({
      id: preview.id,
      type: preview.type,
      name: title,
      poster: m.poster || preview.poster || '',
      banner: bg,
      logo,
      description: desc,
      release_info: release,
      imdb_rating: imdb,
    });
    btn.classList.toggle('active', saved);
    btn.innerHTML = saved ? '&#10003;' : '+';
    if (floatingLibBtn) {
      floatingLibBtn.classList.toggle('active', saved);
      floatingLibBtn.innerHTML = saved ? '&#10003;' : '+';
    }
  });
  document.getElementById('btn-detail-watched')?.addEventListener('click', async (e) => {
    const btn = e.currentTarget;
    const watched = await toggleItemWatched(preview.id, preview.type, title, null, null);
    btn.classList.toggle('active', watched);
    refreshPosterWatchedBadges();
  });
  document.getElementById('btn-detail-play')?.addEventListener('click', () => {
    openStreamsScreen({
      mediaType: preview.type,
      videoId: defaultPlayId,
      contentId: preview.id,
      tmdbId: resolvedTmdbId ? String(resolvedTmdbId) : null,
      title,
      logo,
      background: bg,
      poster: m.poster || preview.poster || '',
      episode: defaultEpisodeInfo,
      videos,
      resumePositionSecs: resumeSecs,
    });
  });

  // Alterna Temporadas entre pôsteres e texto (SeasonViewMode do Nuvio Mobile)
  const seasonViewToggle = document.getElementById('btn-season-view-toggle');
  const seasonPills = document.getElementById('detail-season-pills');
  if (seasonPills?.parentElement.classList.contains('desktop-seasons')) bindHorizontalDragScroll(seasonPills);
  if (seasonViewToggle && seasonPills) {
    try {
      if (localStorage.getItem('nuvio-season-view') === 'text') seasonPills.classList.add('is-text');
    } catch {}
    const syncSeasonViewLabel = () => {
      seasonViewToggle.textContent = seasonPills.classList.contains('is-text') ? 'Text' : 'Posters';
    };
    syncSeasonViewLabel();
    seasonViewToggle.addEventListener('click', () => {
      const isText = seasonPills.classList.toggle('is-text');
      try { localStorage.setItem('nuvio-season-view', isText ? 'text' : 'posters'); } catch {}
      syncSeasonViewLabel();
    });
  }

  updateDetailScrollDim();
  simklRenderDetails(preview, bodyWrap);
  armDetailReveal(bodyWrap);

  const missingPhotoCards = Array.from(bodyWrap.querySelectorAll('.cast-portrait-card'))
    .filter((card) => !card.dataset.personPhoto && card.dataset.personName);
  if (missingPhotoCards.length > 0 && appSettings?.tmdb_api_key) {
    const names = [...new Set(missingPhotoCards.map((c) => c.dataset.personName))].slice(0, 18);
    invoke('resolve_people_photos', { names }).then((resolved) => {
      if (!resolved || !bodyWrap.isConnected || activeMetaContext?.id !== preview.id) return;
      missingPhotoCards.forEach((card) => {
        const entry = resolved[card.dataset.personName];
        if (!entry) return;
        if (entry.id && !card.dataset.personId) card.dataset.personId = String(entry.id);
        if (entry.photo) {
          card.dataset.personPhoto = entry.photo;
          const circle = card.querySelector('.cast-avatar-circle');
          if (circle && !circle.querySelector('img')) {
            circle.innerHTML = `<img src="${esc(entry.photo)}" alt="${esc(card.dataset.personName)}" loading="lazy" draggable="false" />`;
          }
        }
      });
    }).catch(() => {});
  }

  if (trailerGroups && defaultTrailerCategory) {
    const trailersRow = document.getElementById('detail-trailers-row');
    const trailerSelect = document.getElementById('detail-trailer-category');
    const renderTrailersForCategory = (cat) => {
      const items = trailerGroups.get(cat) || [];
      trailersRow.innerHTML = items.map((tr, idx) => `\r\n        <button class="trailer-card" data-trailer-idx="${idx}" type="button">\r\n          <div class="trailer-thumb-wrap">\r\n            ${tr.thumb ? `<img src="${esc(tr.thumb)}" alt="${esc(tr.name)}" loading="lazy" draggable="false" />` : ''}\r\n            <div class="trailer-thumb-scrim"></div>\r\n          </div>\r\n          <div class="trailer-card-title">${esc(tr.name)}</div>\r\n          ${tr.year ? `<div class="trailer-card-year">${esc(tr.year)}</div>` : ''}\r\n        </button>\r\n      `).join('');
      trailersRow.querySelectorAll('.trailer-card').forEach((btn) => {
        btn.addEventListener('click', () => {
          if (trailersRow.dataset.suppressClick) return;
          const tr = items[Number(btn.dataset.trailerIdx)];
          if (tr?.url) invoke('open_external_url', { url: tr.url }).catch((e) => showToast(String(e)));
        });
      });
    };
    renderTrailersForCategory(defaultTrailerCategory);
    trailerSelect?.addEventListener('change', (e) => renderTrailersForCategory(e.target.value));
    if (trailerSelect) {
      // Usa o dropdown do app (Menu.kt) em vez do menu nativo do WebKit/GTK
      document.querySelectorAll('.nv-dropdown-menu[data-nv-for="detail-trailer-category"]').forEach((menu) => menu.remove());
      if (openNuvioDropdownState?.selectEl === trailerSelect) closeNuvioDropdown();
      upgradeNuvioChipSelect(trailerSelect);
    }
  }

  if (seasons.length > 0 && document.getElementById('detail-episodes-grid')) {
    const requestedSeasons = new Set();
    let currentSeason = seasons.find((s) => s > 0) ?? seasons[0];
    const nowTs = Date.now();

    const renderSeasonEpisodes = (seasonNum) => {
      currentSeason = seasonNum;
      const eps = videos.filter(v => (v.season ?? 1) === seasonNum);
      const countEl = document.getElementById('detail-ep-count');
      if (countEl) countEl.textContent = `${eps.length} episode${eps.length === 1 ? '' : 's'}`;

      const grid = document.getElementById('detail-episodes-grid');
      if (seasonInfo.has(seasonNum) && appSettings?.services?.tmdb_episodes && !requestedSeasons.has(seasonNum)) {
        requestedSeasons.add(seasonNum);
        invoke('tmdb_season_episodes', { series: Number(resolvedTmdbId), season: seasonNum })
          .then(rows => {
            if (!grid.isConnected || !rows.length) return;
            mergeSeasonEpisodes(videos, rows, preview, m);
            if (!defaultEpisodeInfo) {
              defaultEpisodeInfo = videos.find(v => v.season > 0) || videos[0];
              defaultPlayId = defaultEpisodeInfo.id;
              document.querySelector('#btn-detail-play span').textContent =
                `Watch T${defaultEpisodeInfo.season} E${defaultEpisodeInfo.episode}`;
            }
            if (currentSeason === seasonNum) renderSeasonEpisodes(seasonNum);
          }).catch(() => requestedSeasons.delete(seasonNum));
      }
      const overlayCards = grid.matches('.overlay-episodes:not(.is-list)');
      grid.innerHTML = eps.map((ep, idx) => {
        const epNum = ep.episode ?? ep.number ?? idx + 1;
        const thumb = ep.thumbnail || bg;
        const epWatched = watchedSet.has(epWatchKey(preview.id, seasonNum, epNum));
        const releasedTs = ep.released ? Date.parse(ep.released) : NaN;
        const notReleased = Number.isFinite(releasedTs) && releasedTs > nowTs;
        const blurred = appSettings?.blur_unwatched_episodes && !epWatched;
        const airLabel = ep.released ? formatDetailReleaseDate(ep.released) : '';
        const imdb = Number(ep.imdb_rating ?? ep.imdbRating);
        const epRatingRaw = imdb > 0 ? imdb : ep.rating ?? ep.vote_average;
        const runtime = String(ep.runtime ?? '').trim();
        const duration = /^\d+$/.test(runtime) ? (Number(runtime) > 0 ? runtime + 'm' : '') : runtime;
        const episodeTag = `<span class="episode-ep-tag">T${seasonNum} E${epNum}</span>`;
        const epRating = epRatingRaw && Number(epRatingRaw) > 0 ? Number(epRatingRaw).toFixed(1) : '';
        return `\r\n          <button class="episode-card${thumb ? '' : ' no-thumb'}" data-ep-idx="${idx}">\r\n            <div class="episode-thumb-wrap">\r\n              ${thumb ? `<img class="${blurred ? 'blurred-img' : ''}" src="${esc(thumb)}" alt="" loading="lazy" decoding="async" draggable="false" />` : ''}\r\n              ${overlayCards ? '' : episodeTag}\r\n              ${notReleased ? '<span class="episode-unavail-badge">Coming soon</span>' : ''}\r\n              ${epWatched ? '<span class="watched-badge" title="Watched">&#10003;</span>' : ''}\r\n            </div>\r\n            <div class="episode-card-body">\r\n              ${overlayCards ? episodeTag : ''}\r\n              <div class="episode-card-title">${esc(ep.title || ep.name || `Episode ${epNum}`)}</div>\r\n              ${!overlayCards && (airLabel || epRating) ? `<div class="episode-card-meta">${airLabel ? `<span>${esc(airLabel)}</span>` : ''}${epRating ? `<span class="episode-card-rating">★ ${esc(epRating)}</span>` : ''}</div>` : ''}\r\n              ${ep.overview || ep.description ? `<div class="episode-card-desc">${esc(ep.overview || ep.description)}</div>` : ''}\r\n              ${overlayCards && (duration || epRating || airLabel) ? `<div class="episode-overlay-meta">\r\n                ${duration ? `<span>${esc(duration)}</span>` : ''}\r\n                ${epRating ? `<span class="episode-overlay-rating">${imdb > 0 ? '<img src="assets/rating_imdb.png" alt="IMDb">' : '★'} ${esc(epRating)}</span>` : ''}\r\n                ${airLabel ? `<span class="episode-overlay-date">${esc(airLabel)}</span>` : ''}\r\n              </div>` : ''}\r\n            </div>\r\n          </button>\r\n        `;
      }).join('');

      grid.querySelectorAll('[data-ep-idx]').forEach((card) => {
        const ep = eps[Number(card.dataset.epIdx)];
        const epNum = ep.episode ?? ep.number ?? 1;
        const play = () => {
          openStreamsScreen({
            mediaType: preview.type,
            videoId: ep.id || preview.id,
            contentId: preview.id,
            tmdbId: resolvedTmdbId ? String(resolvedTmdbId) : null,
            title,
            logo,
            background: bg,
            poster: m.poster || preview.poster || '',
            episode: ep,
            videos,
            resumePositionSecs: 0,
          });
        };
        const dialog = document.getElementById('episode-actions');
        let holdTimer;
        let held = false;
        let origin;
        const stopHold = () => clearTimeout(holdTimer);
        const openActions = () => {
          stopHold();
          if (!card.isConnected || dialog.open) return;
          held = true;
          const numberOf = v => v.episode ?? v.number ?? 1;
          const seasonOf = v => v.season ?? 1;
          const watched = v => watchedSet.has(epWatchKey(preview.id, seasonOf(v), numberOf(v)));
          const previous = videos.filter(v => seasonOf(v) < seasonNum ||
            (seasonOf(v) === seasonNum && numberOf(v) < epNum));
          const seasonLabel = seasonNum === 0 ? 'Specials' : `Season ${seasonNum}`;
          dialog.querySelector('h3').textContent = ep.title || ep.name || `Episode ${epNum}`;
          dialog.querySelector('p').textContent = `T${seasonNum} E${epNum} • ${seasonLabel}`;
          const list = dialog.querySelector('.episode-action-list');
          list.replaceChildren();
          const action = (icon, label, run) => {
            const button = document.createElement('button');
            const symbol = document.createElement('span');
            symbol.setAttribute('aria-hidden', 'true');
            symbol.textContent = icon;
            button.append(symbol, label);
            button.onclick = async () => {
              dialog.close();
              try { await run(); } catch (error) { showToast(String(error)); }
            };
            list.append(button);
          };
          const watchAction = (icon, subject, group, plural) => {
            if (!group.length) return;
            const target = !group.every(watched);
            const state = (target ? '' : 'no ') + plural;
            action(icon, `Mark ${subject}as ${state}`, async () => {
              for (const v of group) {
                if (watched(v) === target) continue;
                const result = await toggleItemWatched(preview.id, preview.type, title, seasonOf(v), numberOf(v));
                if (result !== target) break;
              }
              if (grid.isConnected) renderSeasonEpisodes(currentSeason);
            });
          };
          watchAction('✓', '', [ep], 'watched');
          watchAction('✓✓', 'previous ', previous, 'watched');
          watchAction('☷', seasonLabel + ' ', eps, seasonNum === 0 ? 'watched' : 'watched');
          action('▶', 'Play manually', play);
          dialog.showModal();
        };
        card.addEventListener('pointerdown', e => {
          held = false;
          stopHold();
          origin = { x: e.clientX, y: e.clientY };
          if (e.button === 0) holdTimer = setTimeout(openActions, 500);
        });
        card.addEventListener('pointermove', e => {
          if (origin && Math.hypot(e.clientX - origin.x, e.clientY - origin.y) > 8) stopHold();
        });
        for (const event of ['pointerup', 'pointercancel', 'pointerleave']) card.addEventListener(event, stopHold);
        card.addEventListener('contextmenu', e => { e.preventDefault(); openActions(); });
        card.addEventListener('click', e => {
          if (!dialog.open && !(held && e.detail) && !grid.dataset.suppressClick) play();
          held = false;
        });
      });
    };

    document.getElementById('detail-season-pills').querySelectorAll('[data-season]').forEach((pill) => {
      pill.addEventListener('click', () => {
        seasonPills.querySelectorAll('.season-pill').forEach(p => {
          p.classList.toggle('active', p === pill);
          p.setAttribute('aria-pressed', String(p === pill));
        });
        renderSeasonEpisodes(Number(pill.dataset.season));
      });
    });

    renderSeasonEpisodes(currentSeason);
  }
  wireHorizontalShelfDrag(bodyWrap);
}

// --- STREAMS PARSER & SCREEN (StreamsTabletLayout.kt) ---
function parseStreamBadges(stream) {
  const txt = `${stream.name || ''} ${stream.title || ''} ${stream.description || ''}`;
  const pills = [];
  const res = txt.match(/\b(2160p|4K|UHD|1080p|FHD|720p|480p)\b/i);
  if (res) pills.push(res[1].toUpperCase());
  if (/\b(DV|Dolby[\s.]?Vision)\b/i.test(txt)) pills.push('DV');
  if (/\b(HDR10\+?|HDR)\b/i.test(txt)) pills.push('HDR');
  if (/\b(HEVC|H\.?265|x265)\b/i.test(txt)) pills.push('HEVC');
  if (/\b(Atmos|TrueHD|DDP|DTS-HD|AAC)\b/i.test(txt)) pills.push('AUDIO');
  if (/\b(Dublado|PT-?BR|Dual)\b/i.test(txt)) pills.push('PT-BR');
  const sizeMatch = txt.match(/(\d+(?:[.,]\d+)?\s*(?:GB|MB))/i);
  const formattedSize = sizeMatch ? sizeMatch[1].toUpperCase() : '';
  return { pills: [...new Set(pills)], formattedSize };
}

// --- SELEÇÃO DE STREAMS (paridade com StreamsSettings do NuvioMobile) ---
const DEFAULT_STREAM_SELECT_REGEX = '(?i)(TorBox)?.*(1080p|FHD|720p|480p).*(BluRay|WEB-DL|WEBRip).*(Dublado|Dual|PT-BR|PTBR).*(Dolby Atmos|Atmos|Dolby Vision|DoVi|HDR10[+]?|HDR)?';
const LAST_STREAM_CACHE_KEY = 'nuvio:last_stream_cache:v1';

let currentStreamEntries = [];
let currentStreamPlay = null;
let streamAutoPlayDone = false;
let streamFallbackChain = null;
let streamChainStarting = false;

function streamEntryUrl(entry) {
  const st = entry?.stream || {};
  return st.url || (st.infoHash ? `magnet:?xt=urn:btih:${st.infoHash}` : '');
}

function streamEntrySearchText(entry) {
  const st = entry?.stream || {};
  return [st.name, st.title, st.description, st.behaviorHints?.filename].filter(Boolean).join('\n');
}

function streamMediaKey(ctx) {
  return [
    ctx?.mediaType || '',
    ctx?.videoId || ctx?.contentId || '',
    ctx?.season ?? ctx?.episode?.season ?? '',
    ctx?.episode?.episode ?? ctx?.episode ?? '',
  ].join('|');
}

function readLastStreamCache() {
  try { return JSON.parse(localStorage.getItem(LAST_STREAM_CACHE_KEY) || '{}') || {}; } catch { return {}; }
}

function writeLastStreamCache(all) {
  try { localStorage.setItem(LAST_STREAM_CACHE_KEY, JSON.stringify(all)); } catch {}
}

function lastStreamCacheHours() {
  return Math.max(1, Number(appSettings?.last_stream_cache_hours) || 24);
}

function getCachedLastStream(ctx) {
  const entry = readLastStreamCache()[streamMediaKey(ctx)];
  if (!entry?.url || !entry?.ts) return null;
  if (Date.now() - Number(entry.ts) > lastStreamCacheHours() * 3600000) return null;
  return entry;
}

function rememberLastStream(ctx, entry) {
  if (!appSettings?.reuse_last_stream || !ctx || !entry?.url) return;
  const all = readLastStreamCache();
  all[streamMediaKey(ctx)] = {
    url: entry.url,
    name: entry.name || '',
    addonId: entry.addonId || '',
    ts: Date.now(),
  };
  writeLastStreamCache(all);
}

function forgetLastStream(ctx, url) {
  const all = readLastStreamCache();
  const key = streamMediaKey(ctx);
  if (!all[key] || (url && all[key].url !== url)) return;
  delete all[key];
  writeLastStreamCache(all);
}

// A regex do NuvioMobile aceita o prefixo inline (?i); no JS vira a flag "i".
function streamSelectRegex() {
  const raw = String(appSettings?.stream_select_regex || DEFAULT_STREAM_SELECT_REGEX);
  const ignoreCase = /^\(\?i\)/.test(raw);
  try { return new RegExp(raw.replace(/^\(\?i\)/, ''), ignoreCase ? 'i' : ''); } catch { return null; }
}

function pickStreamForAutoPlay(ctx) {
  const entries = currentStreamEntries.filter((entry) => streamEntryUrl(entry));
  if (!entries.length) return null;
  if (appSettings?.reuse_last_stream) {
    const cached = getCachedLastStream(ctx);
    if (cached) {
      const hit = entries.find((entry) => streamEntryUrl(entry) === cached.url);
      if (hit) return { entry: hit, entries, cached: true };
    }
  }
  if (!appSettings?.auto_select_stream) return null;
  const re = streamSelectRegex();
  if (!re) return null;
  const hit = entries.find((entry) => re.test(streamEntrySearchText(entry)));
  return hit ? { entry: hit, entries, cached: false } : null;
}

// Primeiro a stream escolhida, depois as demais que casam com a regex, até o limite configurado.
function fallbackStreamChain(first, entries) {
  const extra = Math.max(0, Number(appSettings?.fallback_source_count ?? 2) || 0);
  const re = streamSelectRegex();
  const rest = entries.filter((entry) => entry !== first);
  const matching = re ? rest.filter((entry) => re.test(streamEntrySearchText(entry))) : [];
  const ordered = matching.concat(rest.filter((entry) => !matching.includes(entry)));
  return [first].concat(ordered.slice(0, extra));
}

function maybeAutoPlayStream(ctx) {
  if (streamAutoPlayDone || playerActive) return;
  if (!activeStreamCtx || activeStreamCtx !== ctx) return;
  const pick = pickStreamForAutoPlay(ctx);
  if (!pick || !currentStreamPlay) return;
  streamAutoPlayDone = true;
  const chainEntries = appSettings?.fallback_next_source
    ? fallbackStreamChain(pick.entry, pick.entries)
    : [pick.entry];
  streamFallbackChain = { ctx, entries: chainEntries, index: 0, current: pick.entry, started: false, timer: null };
  if (pick.cached) showToast('Playing the last used stream…');
  startStreamChainEntry(0);
}

function startStreamChainEntry(index) {
  const chain = streamFallbackChain;
  if (!chain || !chain.entries[index] || !currentStreamPlay) {
    streamFallbackChain = null;
    return;
  }
  chain.index = index;
  chain.current = chain.entries[index];
  chain.started = false;
  clearTimeout(chain.timer);
  const timeoutSecs = Math.max(5, Number(appSettings?.source_start_timeout_secs) || 20);
  chain.timer = setTimeout(() => {
    if (streamFallbackChain !== chain || chain.started) return;
    tryNextStreamSource();
  }, timeoutSecs * 1000);
  streamChainStarting = true;
  try {
    currentStreamPlay(chain.current, false);
  } finally {
    streamChainStarting = false;
  }
}

function tryNextStreamSource() {
  const chain = streamFallbackChain;
  if (!chain) return;
  clearTimeout(chain.timer);
  chain.timer = null;
  if (chain.current) forgetLastStream(chain.ctx, streamEntryUrl(chain.current));
  const next = chain.index + 1;
  if (!appSettings?.fallback_next_source || next >= chain.entries.length) {
    streamFallbackChain = null;
    return;
  }
  showToast('Previous source failed. Trying the next one…');
  startStreamChainEntry(next);
}

function markStreamSourceReady() {
  const chain = streamFallbackChain;
  if (!chain) return;
  chain.started = true;
  clearTimeout(chain.timer);
  chain.timer = null;
}

function notifyStreamSourceFailed() {
  if (streamFallbackChain) tryNextStreamSource();
}

function bindHorizontalDragScroll(el) {
  if (!el || el.dataset.dragBound === '1') return;
  el.dataset.dragBound = '1';
  let down = false;
  let moved = false;
  let captured = false;
  let startX = 0;
  let startLeft = 0;

  el.addEventListener('pointerdown', (e) => {
    if (e.button !== 0 || e.pointerType === 'touch') return;
    down = true;
    moved = false;
    captured = false;
    startX = e.clientX;
    startLeft = el.scrollLeft;
  });
  el.addEventListener('pointermove', (e) => {
    if (!down) return;
    const dx = e.clientX - startX;
    if (!moved && Math.abs(dx) > 5) {
      moved = true;
      el.classList.add('dragging');
      if (!captured && el.setPointerCapture) {
        try { el.setPointerCapture(e.pointerId); captured = true; } catch {}
      }
    }
    if (moved) el.scrollLeft = startLeft - dx;
  });
  const endDrag = (e) => {
    if (!down) return;
    down = false;
    el.classList.remove('dragging');
    if (captured && el.releasePointerCapture) {
      try { el.releasePointerCapture(e.pointerId); } catch {}
      captured = false;
    }
  };
  el.addEventListener('pointerup', endDrag);
  el.addEventListener('pointercancel', endDrag);
  el.addEventListener('click', (e) => {
    if (moved) {
      e.preventDefault();
      e.stopPropagation();
      moved = false;
    }
  }, true);
  el.addEventListener('wheel', (e) => {
    if (el.scrollWidth <= el.clientWidth) return;
    if (Math.abs(e.deltaY) > Math.abs(e.deltaX)) {
      el.scrollLeft += e.deltaY;
      e.preventDefault();
    }
  }, { passive: false });
}

function closeStreamActionsPopup() {
  document.getElementById('stream-actions-popup')?.classList.add('hidden');
}

document.addEventListener('pointerdown', (e) => {
  const popup = document.getElementById('stream-actions-popup');
  if (popup && !popup.classList.contains('hidden') && !popup.contains(e.target)) {
    closeStreamActionsPopup();
  }
});

document.addEventListener('keydown', (e) => {
  if (e.key === 'Escape') closeStreamActionsPopup();
});

async function openStreamsScreen(ctx) {
  if (streamUnlistenAddon) { streamUnlistenAddon(); streamUnlistenAddon = null; }
  if (streamUnlistenDone) { streamUnlistenDone(); streamUnlistenDone = null; }
  if (streamUnlistenScrapers) { streamUnlistenScrapers(); streamUnlistenScrapers = null; }
  closeStreamActionsPopup();

  activeStreamCtx = ctx;
  streamGroups = [];
  activeStreamFilter = 'all';
  activeScrapers = [];
  currentStreamEntries = [];
  currentStreamPlay = null;
  streamAutoPlayDone = false;
  streamFallbackChain = null;

  setTab('streams');
  reportPartyPlayerStatus('choosing', partyStreamMediaKey());
  const streamsBgMode = appSettings?.streams_bg_mode || 'cover';
  const artwork = streamsBgMode === 'default'
    ? ''
    : (ctx.background || ctx.poster || ctx.episode?.thumbnail || '');
  document.getElementById('streams-bg-image').style.backgroundImage = artwork ? `url("${artwork}")` : 'none';
  document.getElementById('streams-screen-root').classList.toggle('streams-bg-plain', !artwork);

  const episode = ctx.episode;
  const episodeName = episode?.title || episode?.name || '';
  const summary = document.getElementById('streams-meta-summary');
  summary.innerHTML = `\r\n    <div class="streams-meta-title">${esc(ctx.title)}</div>\r\n    ${episode ? `<div class="streams-meta-show" title="${esc(episodeName)}"><span class="streams-meta-kicker">T${esc(String(episode.season ?? 1))} E${esc(String(episode.episode ?? episode.number ?? 1))}</span>${episodeName ? ` – ${esc(episodeName)}` : ''}</div>` : ''}\r\n  `;
  if (ctx.logo) {
    const title = summary.firstElementChild;
    const logo = new Image();
    logo.className = 'streams-meta-logo';
    logo.alt = ctx.title || '';
    logo.onload = () => title.replaceWith(logo);
    logo.src = ctx.logo;
  }

  const bannerEl = document.getElementById('streams-resume-banner');
  if (ctx.resumePositionSecs && ctx.resumePositionSecs > 5) {
    // No celular o horário aparece como "0:13" (sem zero à esquerda), igual ao NuvioMobile.
    bannerEl.textContent = `Resume from ${formatClock(ctx.resumePositionSecs).replace(/^0(?=\d:)/, '')}`;
    bannerEl.classList.remove('hidden');
  } else {
    bannerEl.classList.add('hidden');
  }

  document.getElementById('streams-filter-row').innerHTML = '';
  document.getElementById('streams-active-scrapers').classList.add('hidden');
  document.getElementById('streams-cards-list').innerHTML = '';
  document.getElementById('streams-status-bar').textContent = 'Searching streams…';

  streamUnlistenScrapers = await listen('streams:active_scrapers', (event) => {
    activeScrapers = Array.isArray(event.payload) ? event.payload : [];
    renderActiveScrapersRow();
  });

  streamUnlistenAddon = await listen('streams:addon', (event) => {
    streamGroups.push(event.payload);
    streamGroups.sort((a, b) => (a.order ?? 0) - (b.order ?? 0));
    renderStreamsView(ctx, true);
  });

  streamUnlistenDone = await listen('streams:done', () => {
    activeScrapers = [];
    renderActiveScrapersRow();
    renderStreamsView(ctx, false);
    maybeAutoPlayStream(ctx);
  });

  renderStreamsView(ctx, true);

  const ack = await invoke('start_stream_search', {
    mediaType: ctx.mediaType,
    id: ctx.videoId,
    tmdbId: ctx.tmdbId || null,
    season: ctx.episode?.season ?? null,
    episode: ctx.episode?.episode ?? ctx.episode?.number ?? null,
  });
  if (ack.total === 0) {
    document.getElementById('streams-status-bar').textContent = 'No active addon or plugin supports streams for this ID.';
  }
}

function renderActiveScrapersRow() {
  const el = document.getElementById('streams-active-scrapers');
  if (!activeScrapers.length) {
    el.classList.add('hidden');
    el.innerHTML = '';
    return;
  }
  const prevScroll = document.getElementById('active-scrapers-carousel')?.scrollLeft || 0;
  el.classList.remove('hidden');
  el.innerHTML = `\r\n    <div class="active-scrapers-title">Active scrapers (${activeScrapers.length})</div>\r\n    <div class="active-scrapers-row" id="active-scrapers-carousel">\r\n      ${activeScrapers.map((name) => `<span class="scraper-shimmer-chip">${esc(name)}</span>`).join('')}\r\n    </div>\r\n  `;
  const row = document.getElementById('active-scrapers-carousel');
  if (row) {
    row.scrollLeft = prevScroll;
    bindHorizontalDragScroll(row);
  }
}

document.getElementById('btn-streams-back').addEventListener('click', () => {
  navigateBackTab();
});

function renderStreamsView(ctx, stillSearching) {
  const filterRow = document.getElementById('streams-filter-row');
  const statusEl = document.getElementById('streams-status-bar');
  const listEl = document.getElementById('streams-cards-list');
  const prevFilterScroll = filterRow.scrollLeft;
  // No celular os cards seguem o layout do NuvioMobile: título, linhas de detalhe e chip de tamanho.
  const mobileStreams = isMobileLayout() || isAndroidWebView();

  const totalCount = streamGroups.reduce((acc, g) => acc + g.streams.length, 0);
  // No celular o "Buscando…" fica em cada addon, não numa linha solta acima da lista.
  statusEl.textContent = totalCount === 0
    ? (stillSearching ? (mobileStreams && streamGroups.length ? '' : 'Searching addons…') : 'No stream found in the active addons.')
    : (!mobileStreams && stillSearching ? `Loading ${totalCount} stream(s)…` : '');

  filterRow.innerHTML = [
    `<button class="streams-refresh-btn ${stillSearching ? 'spin-icon' : ''}" id="btn-streams-refresh" title="Update streams">${SVG_REFRESH}</button>`,
    `<button class="streams-provider-pill ${activeStreamFilter === 'all' ? 'active' : ''}" data-filter="all">All</button>`,
    ...streamGroups.map((g) => `<button class="streams-provider-pill ${activeStreamFilter === g.addon_id ? 'active' : ''}" data-filter="${esc(g.addon_id)}">${esc(g.addon_name)}</button>`),
  ].join('');
  filterRow.scrollLeft = prevFilterScroll;
  bindHorizontalDragScroll(filterRow);

  document.getElementById('btn-streams-refresh')?.addEventListener('click', () => openStreamsScreen(ctx));
  filterRow.querySelectorAll('[data-filter]').forEach((btn) => {
    btn.addEventListener('click', () => {
      activeStreamFilter = btn.dataset.filter;
      renderStreamsView(ctx, stillSearching);
    });
  });

  const showLogo = appSettings?.show_addon_logo !== false;
  const showSize = appSettings?.show_file_size_badge !== false;

  const visibleGroups = streamGroups.filter(
    (g) => activeStreamFilter === 'all' || g.addon_id === activeStreamFilter,
  );
  const flatStreams = [];
  listEl.innerHTML = visibleGroups.map((g) => {
    // Um logo por grupo: a mesma imagem em cada card só multiplicava nós
    // e decodificações no DOM (as requisições já eram deduplicadas pelo cache).
    const groupLogoHtml = g.addon_logo
      ? `<img src="${esc(g.addon_logo)}" alt="" decoding="async" loading="lazy" onerror="this.style.display='none';this.nextElementSibling.style.display='flex';" /><span class="stream-group-logo-fallback" style="display:none;">${ADDON_PUZZLE_SVG}</span>`
      : `<span class="stream-group-logo-fallback">${ADDON_PUZZLE_SVG}</span>`;
    const cardsHtml = g.streams.map((s) => {
      const idx = flatStreams.length;
      flatStreams.push({ stream: s, group: g });
      const streamTitle = (s.name || '').trim() || (s.title || '').split('\n')[0] || g.addon_name;
      const desc = (s.description || (s.name ? s.title : '') || s.url || '').trim();
      const playable = s.url || (s.infoHash ? `magnet:?xt=urn:btih:${s.infoHash}` : '');
      const { formattedSize } = parseStreamBadges(s);
      const lines = desc.split('\n').map((line) => line.trim()).filter(Boolean);
      return `\r\n        <button class="stream-card-btn stream-card-mobile" data-stream-idx="${idx}" ${playable ? '' : 'disabled'}>\r\n          <div class="stream-card-title">${esc(streamTitle)}</div>\r\n          ${lines.length ? `<div class="stream-card-lines">${lines.map((line) => `<span>${esc(line)}</span>`).join('')}</div>` : ''}\r\n          ${showSize && formattedSize ? `<span class="stream-card-size">TAMANHO ${esc(formattedSize)}</span>` : ''}\r\n        </button>\r\n      `;
    }).join('');
    const searchingHere = stillSearching && g.streams.length === 0;
    return `\r\n      <div class="stream-group-block">\r\n        <div class="stream-group-header">\r\n          <span class="stream-group-title">\r\n            ${showLogo ? `<span class="stream-group-logo">${groupLogoHtml}</span>` : ''}\r\n            <span>${esc(g.addon_name)}</span>\r\n          </span>\r\n          ${searchingHere ? '<span class="stream-group-searching">Searching…</span>' : ''}\r\n        </div>\r\n        <div class="stream-group-cards">${cardsHtml}</div>\r\n      </div>\r\n    `;
  }).join('') + (stillSearching && activeScrapers.length
    ? activeScrapers
      .filter((name) => !visibleGroups.some((g) => g.addon_name.toLowerCase() === String(name).toLowerCase()))
      .map((name) => `\r\n      <div class="stream-group-block stream-group-pending">\r\n        <div class="stream-group-header"><span>${esc(name)}</span><span class="stream-group-searching">Searching…</span></div>\r\n      </div>`).join('')
    : '');

  const formatAudioOptionLabel = (group, stream) => {
    const head = ((stream.name || stream.title || '').split('\n')[0] || '').trim();
    const sub = ((stream.description || stream.title || '').split('\n').find((line) => line.trim() && line.trim() !== head) || '').trim();
    const raw = `[${group.addon_name}] ${head || sub || 'Stream'}${sub && head && !head.includes(sub) ? ` • ${sub}` : ''}`;
    return raw.length > 68 ? `${raw.slice(0, 65)}...` : raw;
  };

  const audioSourceEl = document.getElementById('streams-audio-source');
  const audioSelect = document.getElementById('streams-audio-source-select');
  const audioClearBtn = document.getElementById('btn-streams-audio-clear');
  const syncAudioSourceUi = () => {
    const hasCustom = Boolean(ctx.audioSourceUrl);
    audioSourceEl?.classList.toggle('has-custom-audio', hasCustom);
    audioClearBtn?.classList.toggle('hidden', !hasCustom);
  };
  if (audioSourceEl && audioSelect) {
    const seenUrls = new Set();
    const audioOptions = [];
    for (const group of streamGroups) {
      for (const stream of group.streams || []) {
        if (!stream.url || seenUrls.has(stream.url)) continue;
        seenUrls.add(stream.url);
        audioOptions.push({ url: stream.url, label: formatAudioOptionLabel(group, stream) });
      }
    }
    // Recurso de desktop (`libmpv` audio-add / `--audio-file`): oculto no WebView Android.
    const canDualAudio = audioOptions.length > 1 && !isAndroidWebView();
    audioSourceEl.classList.toggle('hidden', !canDualAudio);
    if (canDualAudio) {
      upgradeNuvioChipSelect(audioSelect);
      const chosen = ctx.audioSourceUrl && audioOptions.some((option) => option.url === ctx.audioSourceUrl)
        ? ctx.audioSourceUrl
        : '';
      const nextSig = audioOptions.map((o) => `${o.url}\t${o.label}`).join('\n');
      if (audioSelect.dataset.optionsSig !== nextSig) {
        audioSelect.dataset.optionsSig = nextSig;
        audioSelect.innerHTML = [
          '<option value="">Stream audio</option>',
          ...audioOptions.map((option) => `<option value="${esc(option.url)}">${esc(option.label)}</option>`),
        ].join('');
      }
      if (audioSelect.value !== chosen) audioSelect.value = chosen;
      ctx.audioSourceUrl = chosen;
      syncAudioSourceUi();
      audioSelect.onchange = () => {
        ctx.audioSourceUrl = audioSelect.value;
        syncAudioSourceUi();
        showToast(audioSelect.value
          ? 'Separate audio is active. Now click the video you want to watch.'
          : 'Audio returns to the selected stream.');
      };
      if (audioClearBtn) {
        audioClearBtn.onclick = () => {
          ctx.audioSourceUrl = '';
          audioSelect.value = '';
          syncAudioSourceUi();
          showToast('Audio returns to the selected stream.');
        };
      }
    } else {
      delete audioSelect.dataset.optionsSig;
      audioSelect.innerHTML = '';
      audioSelect.onchange = null;
      if (audioClearBtn) audioClearBtn.onclick = null;
      ctx.audioSourceUrl = '';
      syncAudioSourceUi();
    }
  }

  const playEntry = (s, g, url, headers, epSubtitle, forceExternal) => {
    // Um clique manual encerra qualquer cadeia de fallback pendente.
    if (!streamChainStarting && streamFallbackChain) {
      clearTimeout(streamFallbackChain.timer);
      streamFallbackChain = null;
    }
    rememberLastStream(ctx, {
      url,
      name: ((s.name || s.title || '').split('\n')[0] || '').trim() || g.addon_name,
      addonId: g.addon_id,
    });
    const extraAudio = ctx.audioSourceUrl && ctx.audioSourceUrl !== url ? ctx.audioSourceUrl : null;
    if (forceExternal) {
      launchConnectedExternal(url, headers, s, ctx, extraAudio)
        .catch((err) => showToast(String(err)));
      return;
    }
    startInAppPlayback({
      fileIdx: s.fileIdx,
      url,
      headers,
      title: ctx.title,
      subtitle: epSubtitle,
      mediaType: ctx.mediaType,
      contentId: ctx.contentId || ctx.videoId,
      videoId: ctx.videoId,
      tmdbId: ctx.tmdbId || null,
      season: ctx.season ?? ctx.episode?.season ?? null,
      episode: typeof ctx.episode === 'number'
        ? ctx.episode
        : (ctx.episode?.episode ?? ctx.episode?.number ?? null),
      episodeThumbnail: ctx.episode?.thumbnail || '',
      episodeTitle: ctx.episode?.title || ctx.episode?.name || '',
      episodeOverview: ctx.episode?.overview || ctx.episode?.description || '',
      background: ctx.background || '',
      poster: ctx.poster || '',
      logo: ctx.logo || '',
      streamTitle: s.name || s.title || g.addon_name,
      providerName: g.addon_name,
      providerLogo: g.addon_logo || '',
      addonId: g.addon_id,
      startSecs: ctx.resumePositionSecs || 0,
      videos: ctx.videos || [],
      audioUrl: extraAudio,
    });
  };

  // A seleção automática usa exatamente o mesmo fluxo do clique no card.
  currentStreamEntries = flatStreams;
  currentStreamPlay = (entry, forceExternal) => {
    const s = entry.stream;
    const g = entry.group;
    const headers = s.behaviorHints?.proxyHeaders?.request || null;
    const epSubtitle = ctx.episode
      ? `T${ctx.episode.season ?? 1} E${ctx.episode.episode ?? ctx.episode.number ?? 1} • ${ctx.episode.title || ctx.episode.name || ''}`
      : (s.name || '');
    playEntry(s, g, streamEntryUrl(entry), headers, epSubtitle, Boolean(forceExternal));
  };

  listEl.querySelectorAll('[data-stream-idx]').forEach((btn) => {
    const entry = flatStreams[Number(btn.dataset.streamIdx)];
    const s = entry.stream;
    const g = entry.group;
    const url = s.url || `magnet:?xt=urn:btih:${s.infoHash}`;
    const headers = s.behaviorHints?.proxyHeaders?.request || null;
    const epSubtitle = ctx.episode
      ? `T${ctx.episode.season ?? 1} E${ctx.episode.episode ?? ctx.episode.number ?? 1} • ${ctx.episode.title || ctx.episode.name || ''}`
      : (s.name || '');

    btn.addEventListener('click', () => {
      playEntry(s, g, url, headers, epSubtitle, Boolean(appSettings?.external_player_enabled));
    });

    btn.addEventListener('contextmenu', (e) => {
      e.preventDefault();
      if (!url) return;
      const popup = document.getElementById('stream-actions-popup');
      if (!popup) return;
      const icoCopy = '<svg viewBox="0 0 24 24" width="16" height="16"><path fill="currentColor" d="M16 1H4a2 2 0 0 0-2 2v14h2V3h12zm3 4H8a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h11a2 2 0 0 0 2-2V7a2 2 0 0 0-2-2m0 16H8V7h11z"/></svg>';
      const icoExt = '<svg viewBox="0 0 24 24" width="16" height="16"><path fill="currentColor" d="M14 3v2h3.59l-9.83 9.83l1.41 1.41L19 6.41V10h2V3m-2 16H5V5h7V3H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-7h-2z"/></svg>';
      const icoInt = '<svg viewBox="0 0 24 24" width="16" height="16"><path fill="currentColor" d="M8 5v14l11-7z"/></svg>';
      const icoAudio = '<svg viewBox="0 0 24 24" width="16" height="16"><path fill="currentColor" d="M12 3a9 9 0 0 0-9 9v7c0 1.1.9 2 2 2h3v-7H5v-2a7 7 0 0 1 14 0v2h-3v7h3c1.1 0 2-.9 2-2v-7a9 9 0 0 0-9-9"/></svg>';
      const canSetAudio = !isAndroidWebView() && Boolean(s.url);
      popup.innerHTML = `\r\n        <button type="button" class="stream-action-row" data-sa="copy">${icoCopy}<span>Copy link</span></button>\r\n        <button type="button" class="stream-action-row" data-sa="internal">${icoInt}<span>Open in internal player</span></button>\r\n        <button type="button" class="stream-action-row" data-sa="external">${icoExt}<span>Open in external player</span></button>\r\n        ${canSetAudio ? `<button type="button" class="stream-action-row" data-sa="audio">${icoAudio}<span>Use as separate audio</span></button>` : ''}\r\n      `;
      popup.classList.remove('hidden');
      const pw = popup.offsetWidth || 244;
      const ph = popup.offsetHeight || 164;
      const left = Math.max(8, Math.min(e.clientX, window.innerWidth - pw - 8));
      const top = Math.max(8, Math.min(e.clientY, window.innerHeight - ph - 8));
      popup.style.left = `${left}px`;
      popup.style.top = `${top}px`;

      popup.querySelector('[data-sa="copy"]').onclick = async () => {
        closeStreamActionsPopup();
        await navigator.clipboard?.writeText(url);
        showToast('Stream link copied');
      };
      popup.querySelector('[data-sa="internal"]').onclick = () => {
        closeStreamActionsPopup();
        playEntry(s, g, url, headers, epSubtitle, false);
      };
      popup.querySelector('[data-sa="external"]').onclick = () => {
        closeStreamActionsPopup();
        playEntry(s, g, url, headers, epSubtitle, true);
      };
      const audioAction = popup.querySelector('[data-sa="audio"]');
      if (audioAction) {
        audioAction.onclick = () => {
          closeStreamActionsPopup();
          ctx.audioSourceUrl = s.url;
          if (audioSelect) audioSelect.value = s.url;
          syncAudioSourceUi();
          showToast('Separate audio set. Now click the video to watch.');
        };
      }
    });
  });
}

// --- EMBEDDED IN-APP LIBMPV PLAYER + OFFICIAL OVERLAY CONTROLLER ---
let playerStateUnlisten = null;
let playerUiEventUnlisten = null;
let playerCurrentPaused = false;
let playerSeeking = false;
let playerActive = false;
let partyLive = { active: false, members: [], playback: null, serverOffsetMs: 0, chatMessages: [], chatUnread: 0, chatReady: false };
let lastPartyReport = 0;
let lastPartyReportPos = -1;
let lastPartyReportPaused = null;
let lastPartySyncCheck = 0;
let partySyncGuardUntil = 0;
let partyLastAppliedSeq = null;
let lastPartyWaiting = false;
let lastPartyStatusSent = '';
let partyNotice = { text: '', token: 0, pillUntil: 0 };

function decodePartyBase64Url(encoded) {
  const pad = '='.repeat((4 - (encoded.length % 4)) % 4);
  const b64 = (encoded + pad).replace(/-/g, '+').replace(/_/g, '/');
  const bin = atob(b64);
  const bytes = Uint8Array.from(bin, (c) => c.charCodeAt(0));
  return new TextDecoder().decode(bytes);
}

function newPartyClientId() {
  const chars = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789';
  let out = '';
  for (let i = 0; i < 20; i += 1) {
    out += chars.charAt(Math.floor(Math.random() * chars.length));
  }
  return out;
}

function formatPartyChatRows(messages, members) {
  const byId = new Map((members || []).map((m) => [m.id, m]));
  const gapMs = 5 * 60 * 1000;
  return (messages || []).map((msg, idx, arr) => {
    const prev = idx > 0 ? arr[idx - 1] : null;
    const next = idx + 1 < arr.length ? arr[idx + 1] : null;
    const showTime = !prev || ((Number(msg.sentAt) || 0) - (Number(prev.sentAt) || 0)) > gapMs;
    const nextShowsTime = Boolean(next) && ((Number(next.sentAt) || 0) - (Number(msg.sentAt) || 0)) > gapMs;
    const author = msg.memberId || msg.name || '';
    const prevAuthor = prev ? (prev.memberId || prev.name || '') : '';
    const nextAuthor = next ? (next.memberId || next.name || '') : '';
    const member = byId.get(msg.memberId);
    const displayName = msg.name || member?.name || 'Guest';
    const ts = Number(msg.sentAt) || 0;
    const timeStr = showTime && ts > 0
      ? new Date(ts).toLocaleTimeString(window.nuvioI18n?.getLang?.() === 'en' ? 'en-US' : 'da-DK', { hour: '2-digit', minute: '2-digit' })
      : '';
    return {
      key: msg.key || String(msg.id || idx),
      memberId: msg.memberId || '',
      name: displayName,
      initial: displayName.charAt(0).toUpperCase(),
      imageUrl: msg.avatarUrl || member?.avatar || '',
      color: msg.avatarColor || member?.color || '#1E88E5',
      body: msg.body || '',
      time: timeStr,
      mine: Boolean(msg.mine),
      sent: Boolean(msg.sent),
      failed: Boolean(msg.failed),
      startsGroup: showTime || prevAuthor !== author,
      endsGroup: !next || nextShowsTime || nextAuthor !== author,
      showTime,
    };
  });
}

function activePartyProfile() {
  const profiles = authState?.profiles || [];
  return profiles.find((p) => p.profile_index === authState?.active_profile_index) || profiles[0];
}

function partyIdentity() {
  return {
    displayName: activePartyProfile()?.name || 'You',
    avatarUrl: profileAvatarUrl(activePartyProfile()) || null,
    avatarColor: activePartyProfile()?.avatar_color_hex || null,
  };
}

function partyMediaKey() {
  const c = activePlayerCtx;
  if (!c) return '';
  return [String(c.mediaType || '').toLowerCase(), c.contentId || c.videoId || '', c.season ?? '', c.episode ?? ''].join('|');
}

function isPartyMediaCompatible(expected, candidate) {
  if (!expected || !candidate || expected === candidate) return true;
  const e = String(expected).split('|');
  const c = String(candidate).split('|');
  if (e.length >= 4 && c.length >= 4) {
    const eType = e[0] === 'tv' ? 'series' : e[0];
    const cType = c[0] === 'tv' ? 'series' : c[0];
    if (eType !== cType || e[2] !== c[2] || e[3] !== c[3]) return false;
    const eTmdb = e[1].startsWith('tmdb:');
    const cTmdb = c[1].startsWith('tmdb:');
    const eImdb = e[1].startsWith('tt');
    const cImdb = c[1].startsWith('tt');
    if ((eTmdb && cImdb) || (eImdb && cTmdb)) return true;
  }
  return false;
}

function partyStreamMediaKey() {
  if (playerActive && activePlayerCtx) return partyMediaKey();
  const s = activeStreamCtx;
  if (!s) return '';
  const ep = typeof s.episode === 'number' ? s.episode : (s.episode?.episode ?? s.episode?.number ?? '');
  const sea = s.season ?? s.episode?.season ?? '';
  return [String(s.mediaType || '').toLowerCase(), s.contentId || s.videoId || '', sea ?? '', ep ?? ''].join('|');
}

function reportPartyPlayerStatus(status, mediaKey = null) {
  if (!partyLive.active) {
    lastPartyStatusSent = '';
    return;
  }
  const key = mediaKey !== null ? mediaKey : (playerActive ? partyMediaKey() : partyStreamMediaKey());
  const sig = `${partyLive.code || ''}|${status}|${key}`;
  if (sig === lastPartyStatusSent) return;
  lastPartyStatusSent = sig;
  invoke('party_set_status', { status, mediaKey: key || null }).catch(() => {});
}

function partyMediaFromCtx() {
  const c = activePlayerCtx;
  if (!c) return null;
  return {
    type: c.mediaType || 'movie',
    meta_id: c.contentId || c.videoId || '',
    meta_type: c.mediaType || 'movie',
    video_id: c.videoId || null,
    season: c.season ?? null,
    episode: c.episode ?? null,
    title: c.title || c.name || c.streamTitle || 'Watching together',
    episode_title: c.episodeTitle || null,
    poster: c.poster || null,
    background: c.background || null,
  };
}

function watchPartyState() {
  const profile = activePartyProfile();
  const partyLang = window.nuvioI18n?.getLang?.() === 'en' ? 'en' : 'da';
  const trParty = (text) => window.nuvioI18n?.translate?.(text) || text;
  const name = profile?.name || 'You';
  const members = partyLive.members || [];
  const max = Number(partyLive.maxMembers) || 3;
  const active = Boolean(partyLive.active);
  const isHost = Boolean(partyLive.isHost);
  const pillActive = active && partyNotice.pillUntil > Date.now() && partyNotice.text;
  const waitingNames = (partyLive.waitingFor || []).filter(Boolean);
  const waitingMsg = waitingNames.length
    ? `Waiting for ${waitingNames.join(', ')} to choose/load the player…`
    : '';
  const activeToastMsg = partyLive.error || (partyNotice.token && partyNotice.pillUntil > Date.now() ? partyNotice.text : '');
  const activeToastToken = partyLive.error ? (partyLive.errorToken || 0) : (partyNotice.token || 0);
  const memberStatusLabel = (m) => {
    if (m.status === 'choosing') return 'Choosing player';
    if (m.status === 'loading') return 'Loading';
    if (m.status === 'buffering') return 'Buffering';
    return m.isHost ? 'Host' : 'Ready';
  };
  return {
    available: serverAllowsWatchParty(),
    active,
    isHost,
    canEnd: isHost,
    hostOnly: Boolean(partyLive.hostOnly),
    connected: Boolean(partyLive.connected),
    code: partyLive.code || '',
    maxMembers: max,
    seatsLabel: active ? `${members.length} of ${max}` : '',
    nowWatching: partyLive.title || '',
    pillPinned: active,
    pillMessage: active ? (waitingMsg || (pillActive ? partyNotice.text : `Watching together · ${partyLive.code || ''}`)) : '',
    message: activeToastMsg,
    messageToken: activeToastToken,
    members: members.map((m) => {
      const isSelf = Boolean(partyLive.memberId && m.id === partyLive.memberId);
      const rawName = m.name || 'Guest';
      return {
        id: m.id,
        name: isSelf ? `${rawName}${partyLang === 'en' ? ' (you)' : ' (dig)'}` : rawName,
        initial: rawName.charAt(0).toUpperCase(),
        color: m.color || '#1E88E5',
        imageUrl: m.avatar || '',
        presence: partyLive.connected ? 'online' : 'offline',
        status: trParty(memberStatusLabel(m)),
        isHost: Boolean(m.isHost),
        canRemove: Boolean(isHost && !isSelf),
        removeTitle: trParty(`Remove ${rawName}`),
      };
    }),
    chat: {
      unread: Number(partyLive.chatUnread) || 0,
      ready: active,
      messages: formatPartyChatRows(partyLive.chatMessages || [], members),
    },
    profile: {
      name,
      initial: name.charAt(0).toUpperCase(),
      color: profile?.avatar_color_hex || '#1E88E5',
      imageUrl: profileAvatarUrl(profile),
    },
    labels: {
      title: 'Watch party',
      close: 'Close',
      startTitle: 'Watch together',
      startDescription: 'Create a room and invite anyone to watch with you, with synced playback.',
      startAction: 'Create room',
      joinPlaceholder: 'Room code',
      joinAction: 'Sign in',
      experimental: 'Experimental feature',
      codeLabel: 'Room code',
      reconnecting: 'Reconnecting…',
      copyInvite: 'Copy code',
      openSeat: 'Invite participant',
      host: 'Host',
      hostOnlyTitle: 'Only the host controls',
      hostOnlyDescription: 'Prevents guests from pausing or seeking the video.',
      hostOnlyNote: 'Only the host can control playback.',
      shareTitle: 'Share playback',
      shareDescription: 'Shows the room what you are watching.',
      catchUp: 'Sync with host',
      watchWithParty: 'Watch with the room',
      leave: 'Leave room',
      end: 'End room',
      endTitle: 'End Watch party?',
      endMessage: 'All participants will be disconnected.',
      cancel: 'Cancel',
      remove: 'Remove',
      removeMessage: 'Remove this participant from the room?',
      tabParty: 'Room',
      tabChat: 'Chat',
      chatPlaceholder: 'Message…',
      chatSend: 'Submit',
      chatEmptyTitle: 'No messages',
      chatEmptyMessage: 'Chat with people in the room.',
      chatNotSent: 'Not sent. Tap to resend.',
      chatNewMessages: 'New messages',
    },
    startNote: '',
  };
}

function renderPartySettings() {
  const status = document.getElementById('party-status');
  const pageActive = document.getElementById('party-page-active');
  const codeRow = document.getElementById('party-code-row');
  const code = document.getElementById('party-code');
  const membersRow = document.getElementById('party-members-row');
  const members = document.getElementById('party-members');
  const activeRow = document.getElementById('party-active-row');
  const endBtn = document.getElementById('btn-party-end');
  if (!status) return;
  const view = partyLive;
  if (pageActive) pageActive.hidden = !view.active && !view.error;
  if (view.active) {
    const count = (view.members || []).length;
    const partyEn = window.nuvioI18n?.getLang?.() === 'en';
    const activeRoomLabel = view.title || (partyEn ? 'active room' : 'aktivt rum');
    status.textContent = view.isHost
      ? `You are the host · ${activeRoomLabel}${view.connected ? '' : ' · reconnecting…'}`
      : `In the room${view.title ? ` · ${view.title}` : ''}${view.connected ? '' : ' · reconnecting…'}`;
    codeRow.hidden = false;
    code.textContent = view.code || '';
    membersRow.hidden = false;
    members.textContent = (view.members || [])
      .map((m) => `${m.name}${m.isHost ? (partyEn ? ' (host)' : ' (vært)') : ''}`)
      .join(' · ') || `${count} participant(s)`;
    activeRow.hidden = false;
    endBtn.hidden = !view.isHost;
    if (!view.isHost && view.hostOnly) status.textContent += ' · only the host controls';
  } else {
    status.textContent = view.error || 'No active room.';
    codeRow.hidden = true;
    membersRow.hidden = true;
    activeRow.hidden = true;
  }
}

function formatPartyClock(secs) {
  const total = Math.max(0, Math.floor(Number(secs) || 0));
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  const pad = (n) => String(n).padStart(2, '0');
  return h > 0 ? `${h}:${pad(m)}:${pad(s)}` : `${m}:${pad(s)}`;
}

function partyActionNoticeText(prev, next, view) {
  if (!prev || !next || !next.memberId || next.memberId === view.memberId) return '';
  if ((prev.mediaKey || '') !== (next.mediaKey || '')) return '';
  const actor = (view.members || []).find((m) => m.id === next.memberId)?.name || 'Someone';
  if (Boolean(prev.paused) !== Boolean(next.paused)) {
    return next.paused ? `${actor} pausou` : `${actor} retomou`;
  }
  const prevElapsed = prev.paused ? 0 : Math.max(0, (Number(next.atMs) || 0) - (Number(prev.atMs) || 0)) * (Number(prev.rate) || 1);
  const prevExpected = (Number(prev.positionMs) || 0) + prevElapsed;
  if (Math.abs((Number(next.positionMs) || 0) - prevExpected) > 2000) {
    return `${actor} moved to ${formatPartyClock((Number(next.positionMs) || 0) / 1000)}`;
  }
  return '';
}

function applyPartyState(view) {
  if (!view) return;
  const previousError = partyLive.error || '';
  if (partyLive.active && view.active && partyLive.code === view.code) {
    const prevMembers = partyLive.members || [];
    const nextMembers = view.members || [];
    const prevIds = new Set(prevMembers.map((m) => m.id));
    const nextIds = new Set(nextMembers.map((m) => m.id));
    const joined = nextMembers.find((m) => !prevIds.has(m.id) && m.id !== view.memberId);
    const left = prevMembers.find((m) => !nextIds.has(m.id) && m.id !== view.memberId);
    if (joined) {
      partyNotice = { text: `${joined.name || 'Someone'} joined the room.`, token: Date.now(), pillUntil: Date.now() + 4000 };
    } else if (left) {
      partyNotice = { text: `${left.name || 'Someone'} left the room.`, token: Date.now(), pillUntil: Date.now() + 4000 };
    } else {
      const actionMsg = partyActionNoticeText(partyLive.playback, view.playback, view);
      if (actionMsg) {
        partyNotice = { text: actionMsg, token: Date.now(), pillUntil: Date.now() + 3000 };
      }
    }
  } else if (!view.active) {
    partyNotice = { text: '', token: 0, pillUntil: 0 };
    partyLastAppliedSeq = null;
    lastPartyReportPos = -1;
    lastPartyReportPaused = null;
    lastPartyWaiting = false;
    lastPartyStatusSent = '';
  }
  partyLive = {
    ...view,
    errorToken: view.error && view.error !== previousError ? Date.now() : partyLive.errorToken,
  };
  renderPartySettings();
  if (playerActive) pushPlayerControls();
  if (!view.active && playerActive) {
    invoke('player_set_speed', { speed: 1 }).catch(() => {});
    return;
  }
  syncPartyPlayback(view, true);
}

// Follow party playback (PartySync.kt): pause + seek on >0.35s paused drift, seek on >1.2s playing drift, rate nudge below that.
function syncPartyPlayback(view, fromRemote = false) {
  if (!view?.active) return;
  if (!playerActive || !activePlayerCtx) return;
  const st = activePlayerCtx.latestState;
  if (!st || !st.active || st.loading) return;
  const playback = view.playback;
  if (!playback || !playback.atMs) return;
  const isWaiting = Boolean(playback.waiting) || Boolean(view.waitingFor && view.waitingFor.length > 0);
  const waitingChanged = isWaiting !== lastPartyWaiting;
  const isOriginator = Boolean(playback.memberId && view.memberId && playback.memberId === view.memberId);
  if (isOriginator && !isWaiting && !waitingChanged && (partyLastAppliedSeq !== null || view.isHost)) return;
  if (!isWaiting && !waitingChanged && view.hostOnly && playback.memberId && view.hostMemberId && playback.memberId !== view.hostMemberId) return;

  const key = partyMediaKey();
  if (playback.mediaKey && key && !isPartyMediaCompatible(playback.mediaKey, key)) {
    if (fromRemote) notifyPlayerToast('The host is on another episode.');
    return;
  }

  lastPartyWaiting = isWaiting;
  const playbackIdentity = `${playback.seq ?? ''}:${playback.memberId ?? ''}`;
  const isNewEvent = playbackIdentity !== partyLastAppliedSeq;
  if (fromRemote && isNewEvent) partyLastAppliedSeq = playbackIdentity;

  const rate = Number(playback.rate) || 1;
  const serverNow = Date.now() + (Number(view.serverOffsetMs) || 0);
  const effectivePaused = isWaiting || Boolean(playback.paused);
  const elapsed = effectivePaused ? 0 : Math.max(0, serverNow - Number(playback.atMs)) * rate;
  const target = Math.max(0, (Number(playback.positionMs) + elapsed) / 1000);
  const current = Number(st.position_secs) || 0;
  const drift = target - current;

  if (effectivePaused) {
    if (!st.paused) {
      partySyncGuardUntil = Date.now() + 900;
      invoke('player_set_paused', { paused: true }).catch(() => {});
    }
    if (Math.abs(drift) > 0.35) {
      partySyncGuardUntil = Date.now() + 900;
      invoke('player_seek', { secs: target }).catch(() => {});
    }
    if ((Number(st.speed) || 1) !== rate) {
      invoke('player_set_speed', { speed: rate }).catch(() => {});
    }
    return;
  }

  if (st.paused) {
    partySyncGuardUntil = Date.now() + 900;
    invoke('player_set_paused', { paused: false }).catch(() => {});
  }
  if (Math.abs(drift) > 1.2) {
    partySyncGuardUntil = Date.now() + 900;
    invoke('player_seek', { secs: target }).catch(() => {});
  } else if (Math.abs(drift) > 0.2) {
    invoke('player_set_speed', { speed: drift > 0 ? rate * 1.05 : rate * 0.95 }).catch(() => {});
  } else if (Math.abs(drift) < 0.08 && Math.abs((Number(st.speed) || 1) - rate) > 0.01) {
    invoke('player_set_speed', { speed: rate }).catch(() => {});
  }
}

function partyReportTick(state, force = false) {
  if (!partyLive.active || !state || !state.active || state.loading) return;
  if (partyLive.waitingFor?.length || partyLive.playback?.waiting) return;
  const canControl = Boolean(!partyLive.hostOnly || partyLive.isHost);
  if (!canControl) return;
  if (!force && Date.now() < partySyncGuardUntil) return;
  const now = Date.now();
  const posSecs = Number(state.position_secs) || 0;
  const paused = Boolean(state.paused);
  const rate = Number(state.speed) || 1;
  const pausedChanged = lastPartyReportPaused !== null && lastPartyReportPaused !== paused;
  const dtSecs = lastPartyReport > 0 ? Math.max(0, (now - lastPartyReport) / 1000) : 0;
  const expectedPos = lastPartyReportPos < 0
    ? posSecs
    : (lastPartyReportPaused ? lastPartyReportPos : lastPartyReportPos + dtSecs * rate);
  const jumped = lastPartyReportPos >= 0 && Math.abs(posSecs - expectedPos) > 1.5;
  if (!force && lastPartyReportPos >= 0 && !pausedChanged && !jumped && now - lastPartyReport < 8000) return;
  lastPartyReport = now;
  lastPartyReportPos = posSecs;
  lastPartyReportPaused = paused;
  invoke('party_report_playback', {
    positionMs: Math.round(posSecs * 1000),
    paused,
    rate,
    mediaKey: partyMediaKey(),
  }).catch(() => {});
}

async function partyCreate() {
  const media = partyMediaFromCtx();
  if (!media) {
    showToast('Open a video before you create the room.');
    return;
  }
  const status = document.getElementById('party-status');
  if (status) status.textContent = 'Creating room…';
  try {
    lastPartyStatusSent = '';
    applyPartyState(await invoke('party_create', { ...partyIdentity(), media }));
    if (playerActive && activePlayerCtx?.latestState?.active) {
      const st = activePlayerCtx.latestState;
      reportPartyPlayerStatus(st.loading ? (activePlayerCtx.hadFirstReady ? 'buffering' : 'loading') : 'ready', partyMediaKey());
      if (!st.loading) partyReportTick(st, true);
    }
  } catch (error) {
    const msg = String(error);
    if (status) status.textContent = msg;
    partyLive = { ...partyLive, error: msg, errorToken: Date.now() };
    if (playerActive) pushPlayerControls();
  }
}

async function partyJoinByCode(rawCode) {
  const code = String(rawCode || '').trim().toUpperCase();
  if (code.length < 4) {
    showToast('Enter the room code.');
    return;
  }
  const status = document.getElementById('party-status');
  if (status) status.textContent = 'Joining…';
  try {
    const view = await invoke('party_join', { code, ...partyIdentity() });
    lastPartyStatusSent = '';
    applyPartyState(view);
    if (playerActive && activePlayerCtx?.latestState?.active) {
      const st = activePlayerCtx.latestState;
      reportPartyPlayerStatus(st.loading ? (activePlayerCtx.hadFirstReady ? 'buffering' : 'loading') : 'ready', partyMediaKey());
    } else if (!playerActive && view?.media?.meta_id) {
      const m = view.media;
      const mediaType = m.meta_type || m.type || 'movie';
      const meta = await invoke('fetch_meta_details', { mediaType, id: m.meta_id }).catch(() => null);
      const videos = Array.isArray(meta?.videos) ? meta.videos : [];
      const epObj = (m.season != null && m.episode != null)
        ? (videos.find((v) => Number(v.season) === Number(m.season) && Number(v.episode ?? v.number) === Number(m.episode))
          || { season: m.season, episode: m.episode, title: m.episode_title || '' })
        : null;
      openStreamsScreen({
        mediaType,
        contentId: m.meta_id,
        videoId: m.video_id || m.meta_id,
        tmdbId: meta?.tmdb_id || null,
        season: m.season ?? null,
        episode: epObj,
        title: meta?.name || m.title || view.title || 'Watching together',
        poster: meta?.poster || m.poster || '',
        background: meta?.background || meta?.banner || m.background || '',
        logo: meta?.logo || '',
        videos,
        resumePositionSecs: 0,
      });
    } else if (activeTabName() === 'streams') {
      reportPartyPlayerStatus('choosing', partyStreamMediaKey());
    }
    return true;
  } catch (error) {
    const msg = String(error);
    if (status) status.textContent = msg;
    partyLive = { ...partyLive, error: msg, errorToken: Date.now() };
    if (playerActive) pushPlayerControls();
    return false;
  }
}

listen('party:state', (event) => applyPartyState(event.payload)).catch(() => {});
async function partyRefreshStatus() {
  try { applyPartyState(await invoke('party_status')); } catch { /* offline */ }
}

document.getElementById('btn-party-leave')?.addEventListener('click', async () => {
  try { await invoke('party_leave'); } catch (error) { showToast(String(error)); }
  partyRefreshStatus();
});
document.getElementById('btn-party-end')?.addEventListener('click', async () => {
  try { await invoke('party_end'); } catch (error) { showToast(String(error)); }
  partyRefreshStatus();
});
invoke('party_status').then(applyPartyState).catch(() => {});

/* Group session: join-by-code page (Settings → Group session) */
function partyPageInputs() {
  return Array.from(document.querySelectorAll('#party-code-boxes .party-code-box'));
}

function partyPageCode() {
  return partyPageInputs().map((el) => el.value.trim()).join('').toUpperCase();
}

function syncPartyPageEnter() {
  const btn = document.getElementById('btn-party-page-enter');
  if (btn) btn.disabled = partyPageCode().length < 6;
}

function openGroupSessionPage() {
  if (!serverAllowsWatchParty()) return;
  const avatar = document.getElementById('party-page-avatar-self');
  if (avatar) {
    const active = (authState?.profiles || []).find((p) => p.profile_index === authState?.active_profile_index)
      || (authState?.profiles || [])[0];
    avatar.textContent = String(active?.name || 'N').trim().charAt(0).toUpperCase() || 'N';
    avatar.style.background = active?.avatar_color_hex || '';
  }
  partyPageInputs().forEach((el) => { el.value = ''; });
  const err = document.getElementById('party-page-error');
  if (err) err.textContent = '';
  syncPartyPageEnter();
  renderPartySettings();
  showView('view-party');
  setTimeout(() => partyPageInputs()[0]?.focus(), 40);
}

async function partyPageEnterClick() {
  const code = partyPageCode();
  if (code.length < 6) return;
  const btn = document.getElementById('btn-party-page-enter');
  const err = document.getElementById('party-page-error');
  btn.disabled = true;
  btn.textContent = 'Joining…';
  err.textContent = '';
  const ok = await partyJoinByCode(code);
  btn.textContent = 'Sign in';
  if (ok) {
    showView('view-app');
    showToast('You joined the group session.');
    return;
  }
  btn.disabled = false;
  err.textContent = partyLive.error || 'Could not sign in. Check the code and try again.';
}

partyPageInputs().forEach((input, index, all) => {
  input.addEventListener('input', () => {
    const raw = input.value.replace(/[^a-zA-Z0-9]/g, '').toUpperCase();
    if (!raw) {
      input.value = '';
      syncPartyPageEnter();
      return;
    }
    const chars = raw.split('');
    input.value = chars[0];
    let cursor = index + 1;
    for (const ch of chars.slice(1)) {
      if (cursor >= all.length) break;
      all[cursor].value = ch;
      cursor += 1;
    }
    if (cursor < all.length) all[cursor].focus();
    else all[all.length - 1].blur();
    syncPartyPageEnter();
  });
  input.addEventListener('keydown', (event) => {
    if (event.key === 'Backspace' && !input.value && index > 0) {
      event.preventDefault();
      all[index - 1].value = '';
      all[index - 1].focus();
      syncPartyPageEnter();
    } else if (event.key === 'ArrowLeft' && index > 0) {
      event.preventDefault();
      all[index - 1].focus();
    } else if (event.key === 'ArrowRight' && index < all.length - 1) {
      event.preventDefault();
      all[index + 1].focus();
    } else if (event.key === 'Enter') {
      event.preventDefault();
      partyPageEnterClick();
    }
  });
  input.addEventListener('paste', (event) => {
    const text = String(event.clipboardData?.getData('text') || '').replace(/[^a-zA-Z0-9]/g, '').toUpperCase();
    if (!text) return;
    event.preventDefault();
    all.forEach((el, i) => { el.value = text[i] || ''; });
    syncPartyPageEnter();
    all[Math.min(text.length, all.length - 1)].focus();
  });
});

document.getElementById('btn-party-page-enter')?.addEventListener('click', partyPageEnterClick);
document.getElementById('btn-party-page-back')?.addEventListener('click', () => showView('view-app'));
document.getElementById('btn-open-group-session')?.addEventListener('click', openGroupSessionPage);
document.getElementById('btn-open-connected-services')?.addEventListener('click', () => selectSettingsSection('cloud'));
document.getElementById('btn-cloud-back')?.addEventListener('click', () => selectSettingsSection('connected'));
document.getElementById('btn-open-home-layout')?.addEventListener('click', () => selectSettingsSection('home-layout'));
document.getElementById('btn-home-layout-back')?.addEventListener('click', () => selectSettingsSection('layout'));
document.getElementById('btn-open-collections')?.addEventListener('click', () => {
  if (typeof syncCollectionsEditor === 'function') syncCollectionsEditor();
  selectSettingsSection('collections');
});
document.getElementById('btn-collections-back')?.addEventListener('click', () => selectSettingsSection('layout'));
document.getElementById('btn-open-continue-watching')?.addEventListener('click', () => selectSettingsSection('continue-watching'));
document.getElementById('btn-continue-watching-back')?.addEventListener('click', () => selectSettingsSection('layout'));
document.getElementById('btn-open-poster-card-style')?.addEventListener('click', () => selectSettingsSection('poster-card'));
document.getElementById('btn-poster-card-back')?.addEventListener('click', () => selectSettingsSection('layout'));
document.getElementById('btn-open-hover-preview')?.addEventListener('click', () => selectSettingsSection('hover-preview'));
document.getElementById('btn-hover-preview-back')?.addEventListener('click', () => selectSettingsSection('layout'));

let activePlayerCtx = null;

function getPlayerStageBounds() {
  const stage = document.getElementById('player-video-stage');
  const r = stage.getBoundingClientRect();
  return {
    x: Math.round(r.left),
    y: Math.round(r.top),
    w: Math.max(16, Math.round(r.width)),
    h: Math.max(16, Math.round(r.height)),
  };
}

function normalizeLangCode(v) {
  return String(v || '')
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '')
    .trim()
    .toLowerCase()
    .replace(/[_\s]+/g, '-')
    .replace(/-+/g, '-')
    .replace(/^-|-$/g, '');
}

const LANG_FAMILY_ALIASES = {
  pt: ['pt', 'por', 'pob', 'ptb', 'pt-br', 'ptbr', 'pt-pt', 'portugues', 'portuguese'],
  en: ['en', 'eng', 'en-us', 'en-gb', 'english', 'ingles'],
  ja: ['ja', 'jp', 'jpn', 'japanese', 'japones'],
  es: ['es', 'spa', 'es-la', 'es-419', 'es-es', 'spanish', 'espanhol', 'espanol', 'latino', 'castellano'],
  fr: ['fr', 'fre', 'fra', 'french', 'frances'],
  de: ['of', 'ger', 'deu', 'german', 'alemao'],
  it: ['it', 'ita', 'italian', 'italiano'],
  ko: ['ko', 'kor', 'korean', 'coreano'],
  zh: ['zh', 'zho', 'chi', 'zh-cn', 'zh-tw', 'chinese', 'chines'],
  ru: ['ru', 'rus', 'russian', 'russo'],
};

const LANG_CODE_TO_FAMILY = new Map(
  Object.entries(LANG_FAMILY_ALIASES).flatMap(([family, codes]) => codes.map((c) => [c, family]))
);

const PT_BR_TOKENS = new Set(['pt-br', 'ptbr', 'pob', 'ptb', 'brasil', 'brazil', 'brazilian', 'dublado', 'portugues-br', 'portuguese-br']);
const PT_PT_TOKENS = new Set(['pt-pt', 'portugal', 'europeu', 'european', 'iberico']);

function parseLangPreference(rawToken) {
  const norm = normalizeLangCode(rawToken);
  if (!norm || norm === 'und' || norm === 'unknown' || norm === '__unknown__') return null;
  if (PT_BR_TOKENS.has(norm) || norm.includes('brasil') || norm.includes('brazil') || norm.includes('dublado')) {
    return { token: norm, family: 'pt', variant: 'br' };
  }
  if (PT_PT_TOKENS.has(norm)) {
    return { token: norm, family: 'pt', variant: 'pt' };
  }
  const family = LANG_CODE_TO_FAMILY.get(norm) || LANG_CODE_TO_FAMILY.get(norm.split('-')[0]) || norm.split('-')[0];
  const variant = norm.includes('-') ? norm.split('-')[1] : '';
  return { token: norm, family, variant };
}

function titleMatchesTokens(title, tokens) {
  const clean = String(title || '')
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '')
    .toLowerCase();
  if (!clean) return false;
  return tokens.some((tok) => {
    const escaped = tok.replace(/[.*+?^${}()|[\]\\]/g, '\\$&').replace(/-/g, '[-_\\s]*');
    return new RegExp(`(?:^|[^a-z0-9])${escaped}(?:$|[^a-z0-9])`, 'i').test(clean);
  });
}

function scoreSingleTrackPreference(track, pref) {
  if (!pref) return 0;
  const trackLang = parseLangPreference(track?.lang);
  const title = track?.title || '';
  const isUnknownLang = !trackLang;

  if (pref.family === 'pt') {
    const hasBrTitle = titleMatchesTokens(title, ['pt-br', 'ptbr', 'pob', 'ptb', 'brasil', 'brazil', 'brazilian', 'dublado']);
    const hasPtPtTitle = titleMatchesTokens(title, ['pt-pt', 'portugal', 'europeu', 'european', 'iberico']);
    const hasPtTitle = hasBrTitle || hasPtPtTitle || titleMatchesTokens(title, ['portugues', 'portuguese', 'pt']);

    if (trackLang?.family === 'pt') {
      let score = 70;
      if (trackLang.variant === 'br') score += 30;
      else if (trackLang.variant === 'pt') score -= 15;
      if (hasBrTitle) score += pref.variant === 'pt' ? 5 : 25;
      if (hasPtPtTitle) score += pref.variant === 'pt' ? 30 : -15;
      return score;
    }
    if (isUnknownLang && hasPtTitle) {
      let score = 60;
      if (hasBrTitle) score += pref.variant === 'pt' ? 0 : 25;
      if (hasPtPtTitle) score += pref.variant === 'pt' ? 25 : -10;
      return score;
    }
    return 0;
  }

  if (trackLang?.family === pref.family) {
    let score = 75;
    if (pref.variant && trackLang.variant === pref.variant) score += 25;
    else if (pref.token === trackLang.token) score += 20;
    return score;
  }

  const familyTokens = LANG_FAMILY_ALIASES[pref.family] || [pref.token];
  const titleHints = familyTokens.filter((t) => t.length > 2);
  if (isUnknownLang && titleHints.length && titleMatchesTokens(title, titleHints)) {
    return 60;
  }
  return 0;
}

function findBestPreferredTrack(tracks, prefRaw) {
  if (!Array.isArray(tracks) || !tracks.length) return null;
  const prefs = String(prefRaw || '')
    .split(/[,;]+/)
    .map(parseLangPreference)
    .filter(Boolean);
  if (!prefs.length) return null;

  let best = null;
  for (const track of tracks) {
    let trackScore = 0;
    for (let i = 0; i < prefs.length; i += 1) {
      const s = scoreSingleTrackPreference(track, prefs[i]);
      if (s > 0) {
        trackScore = Math.max(trackScore, s + Math.max(0, 5 - i));
        break;
      }
    }
    if (trackScore <= 0) continue;
    if (!best || trackScore > best.score || (trackScore === best.score && track.selected && !best.track.selected)) {
      best = { track, score: trackScore };
    }
  }
  return best;
}

function languageLabelPt(code) {
  const norm = normalizeLangCode(code);
  if (!norm || norm === 'und' || norm === '__unknown__') return 'Unknown';
  try {
    return new Intl.DisplayNames([window.nuvioI18n?.getLang?.() === 'en' ? 'en-US' : 'da-DK'], { type: 'language' }).of(norm) || norm.toUpperCase();
  } catch {
    return norm.toUpperCase();
  }
}

function buildSubtitleModalData() {
  const builtIn = activePlayerCtx?.latestState?.subtitle_tracks || [];
  const addons = activePlayerCtx?.addonSubtitles || [];
  const groups = new Map();
  const options = [];

  for (const t of builtIn) {
    const langKey = normalizeLangCode(t.lang) || '__unknown__';
    const optId = `builtin:${t.id}`;
    const isSel = activePlayerCtx.activeSubOptionId === optId || (!activePlayerCtx.activeSubOptionId && t.selected);
    options.push({
      id: optId,
      kind: 'builtIn',
      languageKey: langKey,
      sourceLabel: 'Internal',
      title: t.title || languageLabelPt(langKey),
      metadata: t.forced ? 'Forced' : (t.codec || '').toUpperCase(),
      isSelected: isSel,
      isAutoSynced: false,
      index: Number(t.id),
    });
    const cur = groups.get(langKey) || { key: langKey, label: languageLabelPt(langKey), count: 0 };
    cur.count += 1;
    groups.set(langKey, cur);
  }

  addons.forEach((sub, idx) => {
    const langKey = normalizeLangCode(sub.lang) || '__unknown__';
    const optId = `addon:${sub.id || idx}`;
    const isSel = activePlayerCtx.activeSubOptionId === optId;
    options.push({
      id: optId,
      kind: 'addon',
      languageKey: langKey,
      sourceLabel: sub.addon_name || 'Addon',
      title: sub.addon_name || 'Online subtitle',
      metadata: sub.id || '',
      isSelected: isSel,
      isAutoSynced: isSel && activePlayerCtx.autoSyncedApplied,
      index: idx,
    });
    const cur = groups.get(langKey) || { key: langKey, label: languageLabelPt(langKey), count: 0 };
    cur.count += 1;
    groups.set(langKey, cur);
  });

  const selectedOpt = options.find((o) => o.isSelected);
  const langKeySel = selectedOpt ? selectedOpt.languageKey : '__off__';

  const subtitleLanguageItems = [
    { key: '__off__', label: 'Disabled', count: 0, isSelected: langKeySel === '__off__' },
    ...Array.from(groups.values()).map((g) => ({ ...g, isSelected: g.key === langKeySel })),
  ];

  return { subtitleLanguageItems, subtitleOptionItems: options, selectedLangKey: langKeySel, selectedOptionId: selectedOpt?.id || '' };
}

function buildSourceItemsForOverlay() {
  const all = [];
  const filters = [{ id: '', label: 'All', isLoading: false, hasError: false }];
  for (const g of streamGroups) {
    filters.push({ id: g.addon_id, label: g.addon_name, isLoading: false, hasError: false });
    for (const s of g.streams) {
      const url = s.url || (s.infoHash ? `magnet:?xt=urn:btih:${s.infoHash}` : '');
      const { pills, formattedSize } = parseStreamBadges(s);
      const badgeStr = [formattedSize, ...pills].filter(Boolean).join(' • ');
      all.push({
        index: all.length,
        label: (s.name || '').trim() || g.addon_name,
        subtitle: (s.description || s.title || '').trim(),
        addonName: g.addon_name,
        addonLogo: g.addon_logo || '',
        showAddonLogo: appSettings?.show_addon_logo !== false,
        filterId: g.addon_id,
        isCurrent: url === activePlayerCtx?.url,
        isEnabled: Boolean(url),
        badgePlacement: appSettings?.stream_badges_top !== false ? 'TOP' : 'BOTTOM',
        formattedSize: badgeStr,
        badges: [],
        _raw: { stream: s, group: g, url },
      });
    }
  }
  return { sourceFilters: filters, sourceItems: all };
}

function buildEpisodeItemsForOverlay() {
  const videos = activePlayerCtx?.videos || [];
  if (!videos.length) return { episodeSeasons: [], episodeItems: [] };
  const seasonNums = [...new Set(videos.map((v) => v.season ?? 1))].sort((a, b) => a - b);
  const curSeason = activePlayerCtx.season ?? (seasonNums.find((s) => s > 0) ?? seasonNums[0]);
  const episodeSeasons = seasonNums.map((s) => ({
    season: s,
    label: s === 0 ? 'Specials' : `Season ${s}`,
    isSelected: s === curSeason,
  }));
  const episodeItems = videos.map((v, idx) => {
    const s = v.season ?? 1;
    const e = v.episode ?? v.number ?? idx + 1;
    return {
      index: idx,
      season: s,
      episode: e,
      code: `T${s} E${e}`,
      title: v.title || v.name || `Episode ${e}`,
      overview: v.overview || v.description || '',
      thumbnail: v.thumbnail || activePlayerCtx.background || '',
      released: v.released ? String(v.released).slice(0, 10) : '',
      isWatched: watchedSet.has(epWatchKey(activePlayerCtx.contentId, s, e)),
      isCurrent: activePlayerCtx.videoId === v.id || (activePlayerCtx.season === s && activePlayerCtx.episode === e),
    };
  });
  return { episodeSeasons, episodeItems };
}

function computeNextEpisode(videos, curSeason, curEpisode) {
  if (!Array.isArray(videos) || !videos.length || curSeason == null || curEpisode == null) return null;
  const sorted = [...videos].sort((a, b) => ((a.season ?? 1) - (b.season ?? 1)) || ((a.episode ?? a.number ?? 0) - (b.episode ?? b.number ?? 0)));
  const idx = sorted.findIndex((v) => (v.season ?? 1) === curSeason && (v.episode ?? v.number) === curEpisode);
  return idx >= 0 && idx + 1 < sorted.length ? sorted[idx + 1] : null;
}

function buildPlayerControlsObject(extra = {}) {
  if (!playerActive || !activePlayerCtx) return null;
  const ctx = activePlayerCtx;
  const st = ctx.latestState || {};
  const subData = buildSubtitleModalData();
  const srcData = buildSourceItemsForOverlay();
  const epData = buildEpisodeItemsForOverlay();
  const cs = getComputedStyle(document.body);
  const accent = cs.getPropertyValue('--accent').trim() || '#F5F5F5';
  const accentVar = cs.getPropertyValue('--accent-variant').trim() || accent;
  const onAccent = cs.getPropertyValue('--on-accent').trim() || '#111111';
  const focus = cs.getPropertyValue('--focus-ring').trim() || '#FFFFFF';
  const isLoadingNow = st.loading !== undefined ? Boolean(st.loading) : true;

  const nextEp = ctx.nextEpisodeObj;
  const nextEpNum = nextEp ? (nextEp.episode ?? nextEp.number ?? 1) : null;
  const epStr = ctx.season != null && ctx.episode != null ? `T${ctx.season} E${ctx.episode}` : '';

  return {
    title: ctx.title || '',
    isLiveChannel: /^(channel|live|iptv)$/i.test(ctx.mediaType) ||
      /^(tv|cs:channel|channel|iptv):/i.test(ctx.contentId) ||
      (ctx.mediaType === 'tv' && !/^(tt|tmdb:|kitsu:)/i.test(ctx.contentId)),
    seekPreview: ctx.seekPreview,
    isAndroidPlayer: isAndroidWebView(),
    releaseYear: ctx.releaseYear,
    parentalWarnings: ctx.parentalWarnings,
    episodeText: ctx.subtitle || '',
    streamTitle: ctx.streamTitle || '',
    providerName: ctx.providerName || '',
    openingArtwork: optimizeBackdropUrl(ctx.background || ctx.poster || '', 780),
    openingLogo: ctx.logo || '',
    openingTitle: ctx.title || '',
    openingMessage: (!ctx.hadFirstFrame && isLoadingNow) ? 'Loading…' : '',
    showOpeningOverlay: Boolean(!ctx.hadFirstFrame && isLoadingNow),
    pauseOverlayEnabled: appSettings?.pause_overlay_enabled !== false,
    pauseOverlayWatchingLabel: 'You are watching',
    pauseOverlayLogo: ctx.logo || '',
    pauseOverlayEpisodeInfo: epStr,
    pauseOverlayEpisodeTitle: ctx.episodeTitle || '',
    pauseOverlayDescription: ctx.episodeOverview || '',
    resizeModeLabel: RESIZE_MODES[ctx.resizeMode % 4],
    playbackSpeedLabel: `${Number(st.speed || 1).toFixed(2).replace(/\.?0+$/, '')}x`,
    holdToSpeedEnabled: appSettings?.hold_to_speed_enabled !== false,
    holdToSpeedValue: appSettings?.hold_to_speed_value || 2.0,
    isFullscreen: ctx.isFullscreen || false,
    isInPip: Boolean(ctx.isInPip),
    isMobilePlayer: isAndroidWebView() || isMobileLayout(),
    pipLabel: 'Mini player (PiP)',
    lockLabel: 'Lock controls',
    unlockLabel: 'Unlock controls',
    playbackErrorTitle: 'Playback error',
    playbackErrorMessage: ctx.playbackErrorMessage || '',
    playbackErrorActionLabel: 'Back',
    chaptersLabel: 'Chapters',
    streamInfoLabel: 'Stream info',
    subtitlesLabel: 'Subtitles',
    audioLabel: 'Audio',
    sourcesLabel: 'Sources',
    episodesLabel: 'Episodes',
    showSources: true,
    showEpisodes: Boolean(epData.episodeItems.length || epData.episodeSeasons.length),
    externalPlayerLabel: 'External',
    playLabel: 'Play',
    pauseLabel: 'Pause',
    closeLabel: 'Close player',
    submitIntroLabel: 'Submit intro',
    videoSettingsLabel: 'Video settings',
    sourcesPanelTitle: 'Sources',
    episodesPanelTitle: 'Episodes',
    streamsPanelTitle: 'Streams',
    allFilterLabel: 'All',
    reloadLabel: 'Reload',
    backLabel: 'Back',
    panelCloseLabel: 'Close',
    cancelLabel: 'Cancel',
    playingLabel: 'Playing',
    noStreamsLabel: 'No streams found',
    noEpisodesLabel: 'No episodes available',
    submitIntroPanelTitle: 'Submit times',
    submitIntroSegmentTypeLabel: 'SEGMENT TYPE',
    submitIntroSegmentIntroLabel: 'Intro',
    submitIntroSegmentRecapLabel: 'Recap',
    submitIntroSegmentOutroLabel: 'Outro',
    submitIntroStartTimeLabel: 'START (MM:SS)',
    submitIntroEndTimeLabel: 'END (MM:SS)',
    submitIntroCaptureLabel: 'Capture',
    submitIntroSubmitLabel: 'Submit',
    chaptersPanelTitle: 'Chapters',
    speedPanelTitle: 'Playback Speed',
    normalSpeedLabel: '1x (Normal)',
    loadingStreamsLabel: 'Loading streams...',
    loadingSubtitlesLabel: 'Loading subtitles...',
    moreActionsLabel: 'More actions',
    fewerActionsLabel: 'Fewer actions',
    doneLabel: 'Done',
    fontImportLabel: 'Import font',
    fontRemoveLabel: 'Remove {name}',
    noSubtitleLinesFoundLabel: 'No subtitle lines found',
    p2pConsentTitle: 'P2P Streaming',
    p2pConsentEnableLabel: 'Enable P2P',
    p2pConsentCancelLabel: 'Cancel',
    chapterRemainingTemplate: '{time} left',
    audioTracksPanelTitle: 'Audio Tracks',
    noAudioTracksLabel: 'No audio tracks available',
    subtitlesPanelTitle: 'Subtitles',
    subtitleLanguagesLabel: 'Languages',
    noneLabel: 'Disabled',
    fetchSubtitlesLabel: 'Fetch subtitles from addons',
    subtitleDelayLabel: 'Subtitle Delay',
    resetLabel: 'Reset',
    autoSyncLabel: 'Auto sync',
    reloadSmallLabel: 'Reload',
    captureLineLabel: 'Capture line',
    selectAddonSubtitleFirstLabel: 'Select an addon subtitle first',
    loadingSubtitleLinesLabel: 'Loading lines…',
    fontSizeLabel: 'Font size',
    outlineLabel: 'Outline',
    boldLabel: 'Bold',
    fontLabel: 'Source',
    subtitleStyleTabLabel: 'Style',
    bottomOffsetLabel: 'Bottom height',
    colorLabel: 'Color',
    textOpacityLabel: 'Text opacity',
    outlineColorLabel: 'Outline color',
    backgroundColorLabel: 'Background color',
    backgroundOpacityLabel: 'Background opacity',
    shadowLabel: 'Shadow',
    shadowOpacityLabel: 'Shadow opacity',
    shadowSizeLabel: 'Shadow size',
    resetDefaultsLabel: 'Restore default',
    onLabel: 'On',
    offLabel: 'Off',
    autoSyncedLabel: 'Synced',
    themeAccentColor: accent,
    themeAccentStrongColor: accentVar,
    themeOnAccentColor: onAccent,
    themeFocusColor: focus,
    themeSelectedSurfaceColor: 'rgba(255, 255, 255, .14)',
    themeSelectedSurfaceHoverColor: 'rgba(255, 255, 255, .20)',
    themeSelectedRingColor: 'rgba(255, 255, 255, .35)',
    themeTimelineFillColor: accent,
    themeBufferingColor: accent,
    themeControlForegroundColor: '#FFFFFF',
    skipPromptVisible: Boolean(ctx.activeSkipInterval && !ctx.dismissedSkipKeys.has(ctx.activeSkipInterval.key)),
    skipPromptLabel: ctx.activeSkipInterval?.label || 'Skip intro',
    skipPromptStartMs: Math.round((ctx.activeSkipInterval?.startTime || 0) * 1000),
    skipPromptEndMs: Math.round((ctx.activeSkipInterval?.endTime || 0) * 1000),
    skipPromptDismissed: Boolean(ctx.activeSkipInterval && ctx.dismissedSkipKeys.has(ctx.activeSkipInterval.key)),
    nextEpisodeVisible: Boolean(appSettings?.next_episode_enabled !== false && nextEp && ctx.showNextEpisode),
    nextEpisodeHeaderLabel: 'Next episode',
    nextEpisodeTitle: nextEp ? `T${nextEp.season ?? 1} E${nextEpNum} • ${nextEp.title || nextEp.name || ''}` : '',
    nextEpisodeThumbnail: nextEp?.thumbnail || ctx.background || '',
    nextEpisodeThumbnailBlurred: Boolean(appSettings?.blur_unwatched_episodes),
    nextEpisodeStatus: ctx.nextEpisodeStatus || '',
    nextEpisodeActionLabel: 'Watch',
    nextEpisodePlayable: Boolean(nextEp),
    subtitleLanguageItems: subData.subtitleLanguageItems,
    subtitleOptionItems: subData.subtitleOptionItems,
    selectedSubtitleLanguageKey: subData.selectedLangKey,
    selectedSubtitleOptionId: subData.selectedOptionId,
    isLoadingAddonSubtitles: ctx.loadingAddonSubtitles,
    subtitleDelayMs: ctx.subtitleDelayMs,
    hasSelectedAddonSubtitle: ctx.selectedAddonIndex >= 0,
    subtitleAutoSyncCapturedPositionMs: ctx.capturedPosMs,
    subtitleAutoSyncCues: ctx.capturedCues,
    subtitleAutoSyncIsLoading: ctx.loadingCues,
    subtitleAutoSyncErrorMessage: ctx.cuesError || '',
    subtitleStyle: ctx.subtitleStyle,
    subtitleFonts: SUBTITLE_FONTS.map(({ id, label }) => ({ id, label })),
    subtitleColorSwatches: SUBTITLE_SWATCHES,
    subtitleOutlineColorSwatches: SUBTITLE_SWATCHES,
    sourceIsLoading: ctx.loadingSources,
    sourceFilters: srcData.sourceFilters,
    sourceItems: srcData.sourceItems,
    episodeSeasons: epData.episodeSeasons,
    episodeItems: epData.episodeItems,
    episodeStreamsVisible: ctx.episodeStreamsVisible,
    episodeStreamsIsLoading: ctx.loadingEpisodeStreams,
    selectedEpisodeLabel: ctx.selectedEpisodeLabel || '',
    episodeStreamFilters: ctx.episodeStreamFilters || [],
    episodeStreamItems: ctx.episodeStreamItems || [],
    blurUnwatchedEpisodes: Boolean(appSettings?.blur_unwatched_episodes),
    chapters: st.chapters || [],
    streamInfoSections: ctx.streamInfoSections || [],
    isSubmitIntroSubmitting: ctx.submittingIntro || false,
    submitIntroStatusMessage: ctx.submitIntroStatus || '',
    notificationMessage: ctx.notificationMsg || '',
    notificationToken: ctx.notificationToken || 0,
    closeModalsToken: ctx.closeModalsToken || 0,
    submitIntroSuccessToken: ctx.submitIntroSuccessToken || 0,
    controlsVisible: ctx.controlsVisible !== false,
    party: watchPartyState(),
    ...extra,
  };
}

let webviewControlsReady = false;
let webviewPendingControls = null;
let webviewPendingUpdate = null;

function getWebviewControlsWindow() {
  const frame = document.getElementById('webview-player-controls-frame');
  if (!frame || frame.hidden) return null;
  return frame.contentWindow || null;
}

function pushWebviewControlsObj(controlsObj) {
  if (!controlsObj) return;
  webviewPendingControls = controlsObj;
  const win = getWebviewControlsWindow();
  if (win && webviewControlsReady && typeof win.playerControls === 'function') {
    win.playerControls(controlsObj);
  }
}

function pushWebviewStateUpdate(st) {
  if (!st) return;
  const update = {
    duration: Number(st.duration_secs) || 0,
    position: Number(st.position_secs) || 0,
    bufferedPosition: Number(st.buffered_secs) || 0,
    paused: Boolean(st.paused),
    loading: Boolean(st.loading || st.buffering),
    volumeLevel: Math.max(0, Math.min(2, (Number(st.volume) ?? 100) / 100)),
    audioTracks: Array.isArray(st.audio_tracks) ? st.audio_tracks : [],
    subtitleTracks: Array.isArray(st.subtitle_tracks) ? st.subtitle_tracks : [],
  };
  webviewPendingUpdate = update;
  const win = getWebviewControlsWindow();
  if (win && webviewControlsReady && typeof win.playerUpdate === 'function') {
    win.playerUpdate(update);
  }
}

window.__nuvioIframePost = (msg) => {
  if (!msg || !msg.type) return;
  handlePlayerUiEvent({ event_type: String(msg.type), value: Number(msg.value) || 0 }).catch(() => {});
};

let gpuAdapterCache = null;
async function loadGpuAdapterOptions() {
  const sel = document.getElementById('set-gpu-adapter');
  if (!sel) return;
  if (!gpuAdapterCache) {
    try { gpuAdapterCache = await invoke('list_gpu_adapters'); } catch { gpuAdapterCache = []; }
  }
  const current = sel.value;
  const autoLabel = window.nuvioI18n ? window.nuvioI18n.translate('Automatic') : 'Automatic';
  sel.innerHTML = '';
  const auto = document.createElement('option');
  auto.value = '';
  auto.textContent = autoLabel;
  sel.appendChild(auto);
  for (const name of gpuAdapterCache || []) {
    const opt = document.createElement('option');
    opt.value = name;
    opt.textContent = name;
    sel.appendChild(opt);
  }
  if (current) sel.value = current;
}

// Oversaetter kun label-tekster i player-overlayet (ikke titler eller data).
function localizePlayerControls(obj) {
  const i18n = window.nuvioI18n;
  if (!i18n || !obj) return obj;
  const out = { ...obj };
  for (const key of Object.keys(out)) {
    const value = out[key];
    if (typeof value !== 'string' || !value) continue;
    if (/(Label|PanelTitle|ErrorTitle)$/.test(key) || key === 'p2pConsentTitle' || key === 'chapterRemainingTemplate') {
      out[key] = i18n.translate(value);
    }
  }
  if (out.party && out.party.labels && typeof out.party.labels === 'object') {
    const labels = { ...out.party.labels };
    for (const key of Object.keys(labels)) {
      if (typeof labels[key] === 'string' && labels[key]) labels[key] = i18n.translate(labels[key]);
    }
    out.party = { ...out.party, labels };
  }
  return out;
}

function pushPlayerControls(extra = {}) {
  const controlsObj = localizePlayerControls(buildPlayerControlsObject(extra));
  if (!controlsObj) return;
  if (activePlayerCtx?.mode === 'webview:html5') {
    pushWebviewControlsObj(controlsObj);
    return;
  }
  invoke('player_push_controls', { controlsJson: JSON.stringify(controlsObj) });
}

function notifyPlayerToast(msg) {
  if (!activePlayerCtx) return;
  activePlayerCtx.notificationMsg = msg;
  activePlayerCtx.notificationToken += 1;
  pushPlayerControls();
}

async function resolveSkipForActivePlayer() {
  const ctx = activePlayerCtx;
  if (!ctx || ctx.skipFetchInFlight) return;
  const chaps = ctx.latestState?.chapters || [];
  if (ctx.skipResolvedCount === 1 && chaps.length === 0) return;
  if (ctx.skipResolvedWithChapters && chaps.length > 0) return;
  ctx.skipFetchInFlight = true;
  if (chaps.length > 0) ctx.skipResolvedWithChapters = true;
  ctx.skipResolvedCount += 1;
  try {
    const intervals = await invoke('player_resolve_skip_intervals', {
      videoId: ctx.videoId,
      tmdbId: ctx.tmdbId || null,
      mediaType: ctx.mediaType || 'movie',
      season: ctx.season ?? null,
      episode: ctx.episode ?? null,
      chapters: chaps,
    });
    if (activePlayerCtx === ctx) {
      ctx.skipIntervals = Array.isArray(intervals) ? intervals : [];
      const pos = ctx.latestState?.position_secs || 0;
      const match = ctx.skipIntervals.find((iv) => pos >= iv.startTime && pos < iv.endTime - 0.5) || null;
      if ((match?.key || '') !== (ctx.activeSkipInterval?.key || '')) {
        ctx.activeSkipInterval = match;
        pushPlayerControls();
      }
    }
  } catch {
    // Non-fatal
  } finally {
    ctx.skipFetchInFlight = false;
  }
}

async function fetchAddonSubtitlesForPlayer() {
  const ctx = activePlayerCtx;
  if (!ctx) return;
  ctx.loadingAddonSubtitles = true;
  pushPlayerControls();
  try {
    const subs = await invoke('player_fetch_addon_subtitles', {
      mediaType: ctx.mediaType || 'movie',
      id: ctx.videoId,
      streamUrl: ctx.url,
    });
    if (activePlayerCtx === ctx) {
      ctx.addonSubtitles = Array.isArray(subs) ? subs : [];
      ctx.loadingAddonSubtitles = false;
      pushPlayerControls();
    }
  } catch {
    if (activePlayerCtx === ctx) {
      ctx.loadingAddonSubtitles = false;
      pushPlayerControls();
    }
  }
}

async function syncActivePlayerWatchProgress(force = false, ctxOverride = activePlayerCtx) {
  const ctx = ctxOverride;
  const st = ctx?.latestState;
  if (!ctx?.contentId || !st || st.duration_secs <= 10) return;
  if (activeProgressSource() !== 'default') return;
  const now = Date.now();
  if (!force && now - (ctx.lastProgressSyncMs || 0) < 25000) return;
  ctx.lastProgressSyncMs = now;

  const progressKey = ctx.season != null && ctx.episode != null
    ? `${ctx.contentId}_s${ctx.season}e${ctx.episode}`
    : ctx.contentId;

  const posMs = Math.round(st.position_secs * 1000);
  const durMs = Math.round(st.duration_secs * 1000);

  await invoke('upsert_watch_progress', {
    entry: {
      content_id: ctx.contentId,
      content_type: ctx.mediaType || 'movie',
      video_id: ctx.videoId,
      season: ctx.season ?? null,
      episode: ctx.episode ?? null,
      position: posMs,
      duration: durMs,
      last_watched: now,
      progress_key: progressKey,
    },
    syncRemote: true,
  }).catch(() => {});

  if (posMs / durMs >= 0.92 && !ctx.autoMarkedWatched) {
    ctx.autoMarkedWatched = true;
    const wk = epWatchKey(ctx.contentId, ctx.season, ctx.episode);
    if (!watchedSet.has(wk)) {
      toggleItemWatched(ctx.contentId, ctx.mediaType, ctx.title, ctx.season, ctx.episode).catch(() => {});
    }
  }
}

async function handlePlayerUiEvent({ event_type: type, value }) {
  const ctx = activePlayerCtx;
  if (!ctx) return;

  if (type === 'controlsReady') {
    if (activePlayerCtx?.mode === 'webview:html5') {
      webviewControlsReady = true;
      pushPlayerControls();
      if (webviewPendingUpdate) pushWebviewStateUpdate(activePlayerCtx.latestState);
    } else {
      pushPlayerControls();
    }
    return;
  }
  // Chrome visibility mirrors PlayerScreenRuntimeUi.handlePlayerControlsEvent (Kotlin host):
  // the page auto-hides itself, only the host can bring it back on pointer activity.
  if (type === 'cursorActivity' || type === 'keepChromeVisible') {
    if (!ctx.controlsVisible) {
      ctx.controlsVisible = true;
      pushPlayerControls();
    }
    return;
  }
  if (type === 'hideChrome') {
    ctx.controlsVisible = false;
    return;
  }
  if (type === 'toggleChrome') {
    ctx.controlsVisible = !ctx.controlsVisible;
    return;
  }
  if (
    type === 'setPlaybackState' ||
    type === 'setPlaybackStateQuiet' ||
    type === 'toggle' ||
    type === 'keyboardToggle' ||
    type === 'scrubFinish' ||
    type === 'seekBack' ||
    type === 'keyboardSeekBack' ||
    type === 'keyboardFineSeekBack' ||
    type === 'seekForward' ||
    type === 'keyboardSeekForward' ||
    type === 'keyboardFineSeekForward' ||
    type === 'setPlaybackSpeed' ||
    type === 'volumeChange' ||
    type === 'volumeChangeTemporary' ||
    type === 'keyboardVolumeUp' ||
    type === 'keyboardVolumeDown' ||
    type === 'setBrightness'
  ) {
    if (partyLive.active && partyLive.waitingFor?.length) {
      const v = getWebviewVideoEl();
      if (v) v.pause();
      else invoke('player_set_paused', { paused: true }).catch(() => {});
      notifyPlayerToast(`Waiting for ${partyLive.waitingFor.join(', ')} to choose/load the player.`);
      return;
    }
    if (partyLive.active && partyLive.hostOnly && !partyLive.isHost) {
      notifyPlayerToast('Only the host can control playback.');
      syncPartyPlayback(partyLive, false);
      return;
    }
    if (type === 'setPlaybackState') {
      ctx.controlsVisible = true;
    }
    const video = getWebviewVideoEl();
    if (video) {
      if (type === 'setPlaybackState' || type === 'setPlaybackStateQuiet') {
        const shouldPlay = value >= 0.5;
        if (shouldPlay) {
          if (video.ended) video.currentTime = 0;
          video.play().catch(() => {});
        } else {
          video.pause();
        }
      } else if (type === 'toggle' || type === 'keyboardToggle') {
        if (video.paused || video.ended) {
          if (video.ended) video.currentTime = 0;
          video.play().catch(() => {});
        } else {
          video.pause();
        }
      } else if (type === 'scrubFinish') {
        const secs = Math.max(0, value / 1000);
        if (Number.isFinite(video.duration) && video.duration > 0) {
          video.currentTime = Math.min(video.duration, secs);
        } else {
          video.currentTime = secs;
        }
      } else if (type === 'seekBack' || type === 'keyboardSeekBack') {
        video.currentTime = Math.max(0, (Number(video.currentTime) || 0) - 10);
      } else if (type === 'keyboardFineSeekBack') {
        video.currentTime = Math.max(0, (Number(video.currentTime) || 0) - 5);
      } else if (type === 'seekForward' || type === 'keyboardSeekForward') {
        const next = (Number(video.currentTime) || 0) + 10;
        video.currentTime = Number.isFinite(video.duration) && video.duration > 0 ? Math.min(video.duration, next) : next;
      } else if (type === 'keyboardFineSeekForward') {
        const next = (Number(video.currentTime) || 0) + 5;
        video.currentTime = Number.isFinite(video.duration) && video.duration > 0 ? Math.min(video.duration, next) : next;
      } else if (type === 'setPlaybackSpeed') {
        const rate = Math.min(4, Math.max(0.25, Number(value) || 1));
        video.playbackRate = rate;
        if (ctx.latestState) ctx.latestState.speed = rate;
        pushPlayerControls();
      } else if (type === 'volumeChange' || type === 'volumeChangeTemporary') {
        const vol = Math.max(0, Math.min(1, Number(value)));
        video.muted = vol <= 0.001;
        video.volume = vol;
      } else if (type === 'keyboardVolumeUp' || type === 'keyboardVolumeDown') {
        const delta = type === 'keyboardVolumeUp' ? 0.1 : -0.1;
        const next = Math.max(0, Math.min(1, (video.muted ? 0 : video.volume) + delta));
        video.muted = next <= 0.001;
        video.volume = next;
      } else if (type === 'setBrightness') {
        const scrim = document.getElementById('player-brightness-scrim');
        const level = Math.max(0.15, Math.min(1, Number(value) || 1));
        if (scrim) scrim.style.opacity = String(((1 - level) * 0.85).toFixed(3));
      }
    }
    const st = ctx.latestState;
    if (partyLive.active && st) {
      let nextPaused = Boolean(st.paused);
      let nextPos = Number(st.position_secs) || 0;
      let nextRate = Number(st.speed) || 1;
      if (type === 'setPlaybackState' || type === 'setPlaybackStateQuiet') nextPaused = value < 0.5;
      else if (type === 'toggle' || type === 'keyboardToggle') nextPaused = !nextPaused;
      else if (type === 'scrubFinish') nextPos = Math.max(0, value / 1000);
      else if (type === 'seekBack' || type === 'keyboardSeekBack') nextPos = Math.max(0, nextPos - 10);
      else if (type === 'seekForward' || type === 'keyboardSeekForward') nextPos = nextPos + 10;
      else if (type === 'setPlaybackSpeed') nextRate = Math.min(4, Math.max(0.25, value));
      partyReportTick({ ...st, paused: nextPaused, position_secs: nextPos, speed: nextRate }, true);
    }
    return;
  }
  if (type === 'back') {
    await closeEmbeddedPlayer();
    return;
  }
  if (type === 'partyStart') {
    await partyCreate();
    pushPlayerControls();
    return;
  }
  if (type.startsWith('partyJoinCode:')) {
    await partyJoinByCode(type.slice('partyJoinCode:'.length));
    pushPlayerControls();
    return;
  }
  if (type === 'partyCopyInvite') {
    if (partyLive.code) {
      navigator.clipboard?.writeText(partyLive.code).catch(() => {});
      notifyPlayerToast(`Code copied: ${partyLive.code}`);
    }
    return;
  }
  if (type === 'partyLeave') {
    try { await invoke('party_leave'); } catch (error) { showToast(String(error)); }
    await partyRefreshStatus();
    pushPlayerControls();
    return;
  }
  if (type === 'partyEnd') {
    try { await invoke('party_end'); } catch (error) { showToast(String(error)); }
    await partyRefreshStatus();
    pushPlayerControls();
    return;
  }
  if (type === 'partyCatchUp' || type === 'partyWatch') {
    partyLastAppliedSeq = null;
    syncPartyPlayback(partyLive, true);
    pushPlayerControls();
    return;
  }
  if (type === 'partyHostOnly') {
    try {
      applyPartyState(await invoke('party_set_host_only', { hostOnly: value >= 0.5 }));
      pushPlayerControls();
    } catch (error) { showToast(String(error)); }
    return;
  }
  if (type === 'partyChatVisible') {
    try { applyPartyState(await invoke('party_set_chat_open', { open: value >= 0.5 })); } catch {}
    return;
  }
  if (type.startsWith('partyChatSend:')) {
    const encoded = type.slice('partyChatSend:'.length);
    let body = '';
    try { body = decodePartyBase64Url(encoded); } catch { body = ''; }
    if (body.trim()) {
      try {
        applyPartyState(await invoke('party_send_message', { body, clientId: newPartyClientId() }));
      } catch (error) { showToast(String(error)); }
    }
    return;
  }
  if (type.startsWith('partyChatRetry:')) {
    const key = type.slice('partyChatRetry:'.length);
    try { applyPartyState(await invoke('party_retry_message', { key })); } catch (error) { showToast(String(error)); }
    return;
  }
  if (type.startsWith('partyRemoveMember:')) {
    const memberId = type.slice('partyRemoveMember:'.length);
    try { applyPartyState(await invoke('party_remove_member', { memberId })); } catch (error) { showToast(String(error)); }
    return;
  }
  if (type === 'playerModalState') {
    ctx.iframeModalOpen = value >= 0.5;
    return;
  }
  if (type === 'pictureInPicture') {
    await enterPictureInPicture();
    return;
  }
  if (type === 'toggleFullscreen') {
    if (isAndroidWebView() || isMobileLayout()) {
      await rotatePlayerToLandscape();
      return;
    }
    ctx.isFullscreen = await invoke('window_toggle_fullscreen').catch(() => ctx.isFullscreen);
    pushPlayerControls();
    return;
  }
  if (type === 'resize') {
    ctx.resizeMode = (ctx.resizeMode + 1) % 4;
    const video = getWebviewVideoEl();
    if (video) {
      applyWebviewVideoResizeMode(video, ctx.resizeMode);
      pushPlayerControls();
    } else {
      await invoke('player_set_resize_mode', { mode: ctx.resizeMode });
    }
    notifyPlayerToast(`Aspect ratio: ${RESIZE_MODES[ctx.resizeMode]}`);
    return;
  }
  if (type === 'externalPlayer') {
    await invoke('launch_mpv', { url: ctx.url, headers: ctx.headers || null, anime: playbackIsAnime(ctx) }).catch((e) => showToast(String(e)));
    return;
  }
  if (type === 'selectAudioTrack') {
    ctx.userSelectedAudio = true;
    if (value >= 0) await invoke('player_set_audio', { aid: String(Math.round(value)) });
    return;
  }
  if (type === 'selectBuiltInSubtitleTrack') {
    cancelSubtitleSync(ctx, true);
    ctx.userSelectedSub = true;
    const tid = Math.round(value);
    ctx.selectedAddonIndex = -1;
    ctx.activeAddonSub = null;
    if (getWebviewVideoEl()) clearWebviewSubtitles();
    if (tid < 0) {
      ctx.activeSubOptionId = '';
      await invoke('player_set_subtitle', { sid: 'no' });
      await invoke('player_set_subtitle_visible', { visible: false });
    } else {
      ctx.activeSubOptionId = `builtin:${tid}`;
      await invoke('player_set_subtitle', { sid: String(tid) });
      await invoke('player_set_subtitle_visible', { visible: true });
    }
    pushPlayerControls();
    return;
  }
  if (type === 'selectAddonSubtitle') {
    const idx = Math.round(value);
    const sub = ctx.addonSubtitles[idx];
    if (!sub) return;
    cancelSubtitleSync(ctx, true);
    ctx.userSelectedSub = true;
    ctx.selectedAddonIndex = idx;
    ctx.activeAddonSub = sub;
    ctx.activeSubOptionId = `addon:${sub.id || idx}`;
    ctx.autoSyncedApplied = false;
    if (getWebviewVideoEl()) {
      // Android: o WebView não tem faixas embutidas, então desenhamos a legenda
      // numa camada própria com o estilo escolhido (negrito, tamanho, cores).
      await loadWebviewSubtitleCues(sub);
      pushPlayerControls();
      return;
    }
    await invoke('player_clear_external_subtitles');
    await invoke('player_add_subtitle_url', { url: sub.url });
    if (appSettings.playback.subtitle_sync && activePlayerCtx === ctx && ctx.activeAddonSub === sub) beginSubtitleSync(ctx, sub);
    pushPlayerControls();
    return;
  }
  if (type === 'fetchAddonSubtitles') {
    await fetchAddonSubtitlesForPlayer();
    return;
  }
  if (type === 'subtitleDelayDelta') {
    cancelSubtitleSync(ctx);
    ctx.subtitleDelayMs += Math.round(value);
    const v = getWebviewVideoEl();
    if (v) renderWebviewSubtitles(v.currentTime);
    else await invoke('player_set_subtitle_delay', { delayMs: ctx.subtitleDelayMs });
    pushPlayerControls();
    return;
  }
  if (type === 'subtitleDelayReset') {
    cancelSubtitleSync(ctx);
    ctx.subtitleDelayMs = 0;
    const v = getWebviewVideoEl();
    if (v) renderWebviewSubtitles(v.currentTime);
    else await invoke('player_set_subtitle_delay', { delayMs: 0 });
    pushPlayerControls();
    return;
  }
  if (type === 'subtitleAutoSyncReload' || type === 'subtitleAutoSyncCapture') {
    if (!ctx.activeAddonSub) return;
    ctx.loadingCues = true;
    ctx.cuesError = '';
    pushPlayerControls();
    try {
      let cues = ctx.cuesCache.get(ctx.activeAddonSub.url);
      if (!cues) {
        cues = await invoke('player_load_subtitle_cues', { url: ctx.activeAddonSub.url });
        ctx.cuesCache.set(ctx.activeAddonSub.url, cues);
      }
      const posMs = Math.round((ctx.latestState?.position_secs || 0) * 1000);
      ctx.capturedPosMs = posMs;
      const nearby = cues.filter((c) => Math.abs(c.timeMs - posMs) <= 120000);
      ctx.capturedCues = (nearby.length ? nearby : cues).slice(0, 40);
      ctx.allCuesForLookup = cues;
    } catch (e) {
      ctx.cuesError = String(e);
    } finally {
      ctx.loadingCues = false;
      pushPlayerControls();
    }
    return;
  }
  if (type === 'subtitleAutoSyncCue') {
    const cueIdx = Math.round(value);
    const cue = (ctx.allCuesForLookup || ctx.capturedCues || []).find((c) => c.index === cueIdx);
    if (!cue || ctx.capturedPosMs < 0) return;
    cancelSubtitleSync(ctx);
    ctx.subtitleDelayMs = Math.round(ctx.capturedPosMs - cue.timeMs);
    ctx.autoSyncedApplied = true;
    await invoke('player_set_subtitle_delay', { delayMs: ctx.subtitleDelayMs });
    notifyPlayerToast(`Synced (${ctx.subtitleDelayMs} ms)`);
    return;
  }
  if (type.startsWith('subtitle') && await applySubtitleStyleEvent(type, value)) {
    return;
  }
  if (type === 'selectChapter') {
    const chap = ctx.latestState?.chapters?.[Math.round(value)];
    if (chap) {
      const v = getWebviewVideoEl();
      if (v) v.currentTime = chap.startMs / 1000;
      else await invoke('player_seek', { secs: chap.startMs / 1000 });
    }
    return;
  }
  if (type === 'skipInterval') {
    const iv = ctx.activeSkipInterval;
    if (iv) {
      ctx.dismissedSkipKeys.add(iv.key);
      const v = getWebviewVideoEl();
      if (v) v.currentTime = iv.endTime;
      else await invoke('player_seek', { secs: iv.endTime });
      ctx.activeSkipInterval = null;
      pushPlayerControls();
    }
    return;
  }
  if (type === 'selectSource') {
    const built = buildSourceItemsForOverlay();
    const sel = built.sourceItems[Math.round(value)]?._raw;
    if (sel?.url) {
      const keepSecs = ctx.latestState?.position_secs || 0;
      await startInAppPlayback({
        ...ctx,
        url: sel.url,
        fileIdx: sel.stream.fileIdx,
        headers: sel.stream.behaviorHints?.proxyHeaders?.request || null,
        streamTitle: sel.stream.name || sel.group.addon_name,
        providerName: sel.group.addon_name,
        providerLogo: sel.group.addon_logo || '',
        addonId: sel.group.addon_id,
        startSecs: keepSecs,
      });
    }
    return;
  }
  if (type === 'reloadSources') {
    if (activeStreamCtx) {
      ctx.loadingSources = true;
      pushPlayerControls();
      streamGroups = [];
      await invoke('start_stream_search', {
        mediaType: ctx.mediaType,
        id: ctx.videoId,
        tmdbId: ctx.tmdbId || null,
        season: ctx.season ?? null,
        episode: ctx.episode ?? null,
      });
      setTimeout(() => {
        if (activePlayerCtx === ctx) {
          ctx.loadingSources = false;
          pushPlayerControls();
        }
      }, 2200);
    }
    return;
  }
  if (type === 'backToEpisodes') {
    ctx.episodeStreamsVisible = false;
    pushPlayerControls();
    return;
  }
  if (type === 'selectEpisode' || type === 'reloadEpisodeStreams') {
    const ep = type === 'selectEpisode'
      ? (ctx.videos || [])[Math.round(value)]
      : ctx.pickedDrawerEpisode;
    if (!ep) return;
    ctx.pickedDrawerEpisode = ep;
    await loadPlayerDrawerEpisodeStreams(ep);
    return;
  }
  if (type === 'selectEpisodeStream') {
    const sel = ctx.episodeDrawerRaw?.[Math.round(value)];
    const ep = ctx.pickedDrawerEpisode;
    if (sel?.url && ep) {
      const s = ep.season ?? 1;
      const e = ep.episode ?? ep.number ?? 1;
      await startInAppPlayback({
        ...ctx,
        url: sel.url,
        fileIdx: sel.stream.fileIdx,
        headers: sel.stream.behaviorHints?.proxyHeaders?.request || null,
        videoId: ep.id || ctx.contentId,
        season: s,
        episode: e,
        episodeThumbnail: ep.thumbnail || '',
        episodeTitle: ep.title || ep.name || '',
        episodeOverview: ep.overview || ep.description || '',
        subtitle: `T${s} E${e} • ${ep.title || ep.name || ''}`,
        streamTitle: sel.stream.name || sel.group.addon_name,
        providerName: sel.group.addon_name,
        providerLogo: sel.group.addon_logo || '',
        addonId: sel.group.addon_id,
        startSecs: 0,
      });
    }
    return;
  }
  if (type === 'playNextEpisode' && ctx.nextEpisodeObj) {
    ctx.pickedDrawerEpisode = ctx.nextEpisodeObj;
    await loadPlayerDrawerEpisodeStreams(ctx.nextEpisodeObj, true);
    return;
  }
  if (type === 'submitIntroSegment') {
    ctx.submitDraft.segmentType = value === 1 ? 'recap' : (value === 2 ? 'outro' : 'intro');
    return;
  }
  if (type === 'submitIntroStart') {
    ctx.submitDraft.startSec = value;
    return;
  }
  if (type === 'submitIntroEnd') {
    ctx.submitDraft.endSec = value;
    return;
  }
  if (type === 'submitIntroCommit') {
    ctx.submittingIntro = true;
    ctx.submitIntroStatus = 'Sending segment…';
    pushPlayerControls();
    try {
      await invoke('player_submit_intro', {
        videoId: ctx.videoId,
        season: ctx.season ?? null,
        episode: ctx.episode ?? null,
        startSec: ctx.submitDraft.startSec,
        endSec: ctx.submitDraft.endSec,
        segmentType: ctx.submitDraft.segmentType,
      });
      ctx.submitIntroStatus = 'Sent successfully!';
      ctx.submitIntroSuccessToken += 1;
      ctx.closeModalsToken += 1;
      notifyPlayerToast('Segment sent!');
      ctx.skipResolvedCount = 0;
      resolveSkipForActivePlayer();
    } catch (e) {
      ctx.submitIntroStatus = String(e);
    } finally {
      ctx.submittingIntro = false;
      pushPlayerControls();
    }
    return;
  }
  if (type === 'streamInfo') {
    const mi = ctx.latestState?.media_info;
    const v = getWebviewVideoEl();
    ctx.streamInfoSections = [
      {
        title: 'Source',
        name: ctx.providerName || 'Stream',
        logo: ctx.providerLogo || '',
        subtitle: ctx.streamTitle || '',
      },
      mi ? {
        title: 'Media',
        items: [
          { label: 'Resolution', value: mi.width ? `${mi.width}x${mi.height}` : '-' },
          { label: 'Video', value: (mi.video_codec || '-').toUpperCase() },
          { label: 'Decoder', value: mi.hwdec || 'Software' },
          { label: 'Audio', value: `${(mi.audio_codec || '-').toUpperCase()} (${mi.audio_channels || '-'})` },
        ],
      } : (v ? {
        title: 'Media',
        items: [
          { label: 'Resolution', value: v.videoWidth ? `${v.videoWidth}x${v.videoHeight}` : '-' },
          { label: 'Player', value: 'Android WebView HTML5' },
        ],
      } : null),
    ].filter(Boolean);
    pushPlayerControls();
  }
}

async function applySubtitleStyleEvent(type, value) {
  const ctx = activePlayerCtx;
  const st = ctx.subtitleStyle;
  let changed = true;
  if (type === 'subtitleFontSizeDelta') st.fontSizeSp = Math.max(10, Math.min(42, st.fontSizeSp + Math.round(value)));
  else if (type === 'subtitleOutlineToggle') st.outlineEnabled = !st.outlineEnabled;
  else if (type === 'subtitleBoldToggle') st.bold = !st.bold;
  else if (type === 'subtitleBottomOffsetDelta') st.bottomOffset = Math.max(0, Math.min(120, st.bottomOffset + Math.round(value)));
  else if (type === 'subtitleShadowToggle') st.shadowEnabled = !st.shadowEnabled;
  else if (type === 'subtitleShadowOpacityDelta') st.shadowOpacity = Math.max(0, Math.min(100, st.shadowOpacity + Math.round(value)));
  else if (type === 'subtitleShadowSizeDelta') st.shadowSize = Math.max(0, Math.min(8, st.shadowSize + Math.round(value)));
  else if (type === 'subtitleTextOpacity') st.textColor = withAlphaPercent(st.textColor, value);
  else if (type === 'subtitleBackgroundOpacity') st.backgroundColor = withAlphaPercent(st.backgroundColor, value);
  else if (type === 'subtitleTextColor') st.textColor = SUBTITLE_SWATCHES[Math.round(value)] || st.textColor;
  else if (type === 'subtitleOutlineColor') st.outlineColor = SUBTITLE_SWATCHES[Math.round(value)] || st.outlineColor;
  else if (type === 'subtitleBackgroundColor') st.backgroundColor = SUBTITLE_SWATCHES[Math.round(value)] || st.backgroundColor;
  else if (type === 'subtitleFont') {
    const picked = SUBTITLE_FONTS[Math.round(value)] || SUBTITLE_FONTS[0];
    st.fontId = picked.id;
    st.fontName = picked.mpvFont;
  } else if (type === 'subtitleStyleReset') Object.assign(st, { ...DEFAULT_SUBTITLE_STYLE });
  else changed = false;

  if (!changed) return false;
  await invoke('player_apply_subtitle_style', { style: st }).catch(() => {});
  const overlay = document.getElementById('player-subtitle-overlay');
  if (overlay) applyWebviewSubtitleStyle(overlay, st);
  appSettings = appSettings || {};
  appSettings.subtitle_style = { ...st };
  persistSettingsPatch({ subtitle_style: appSettings.subtitle_style }).catch(() => {});
  pushPlayerControls();
  return true;
}

function withAlphaPercent(argb, pct) {
  const clean = String(argb || '#FFFFFFFF').replace('#', '').padStart(8, 'F');
  const alpha = Math.round((Math.max(0, Math.min(100, pct)) / 100) * 255).toString(16).padStart(2, '0').toUpperCase();
  return `#${alpha}${clean.slice(-6)}`;
}

async function loadPlayerDrawerEpisodeStreams(ep, autoPlayIfMatched = false) {
  const ctx = activePlayerCtx;
  if (!ctx) return;
  const s = ep.season ?? 1;
  const e = ep.episode ?? ep.number ?? 1;
  ctx.episodeStreamsVisible = true;
  ctx.loadingEpisodeStreams = true;
  ctx.selectedEpisodeLabel = `T${s} E${e} • ${ep.title || ep.name || ''}`;
  ctx.episodeStreamFilters = [];
  ctx.episodeStreamItems = [];
  ctx.episodeDrawerRaw = [];
  pushPlayerControls();

  const tempGroups = [];
  const u1 = await listen('streams:addon', (ev) => { tempGroups.push(ev.payload); });
  const u2 = await listen('streams:done', async () => {
    u1(); u2();
    if (activePlayerCtx !== ctx) return;
    tempGroups.sort((a, b) => (a.order ?? 0) - (b.order ?? 0));
    const items = [];
    const raw = [];
    const filters = [{ id: '', label: 'All', isLoading: false, hasError: false }];
    for (const g of tempGroups) {
      filters.push({ id: g.addon_id, label: g.addon_name, isLoading: false, hasError: false });
      for (const st of g.streams) {
        const url = st.url || (st.infoHash ? `magnet:?xt=urn:btih:${st.infoHash}` : '');
        const { pills, formattedSize } = parseStreamBadges(st);
        items.push({
          index: items.length,
          label: (st.name || '').trim() || g.addon_name,
          subtitle: (st.description || st.title || '').trim(),
          addonName: g.addon_name,
          addonLogo: g.addon_logo || '',
          showAddonLogo: appSettings?.show_addon_logo !== false,
          filterId: g.addon_id,
          isEnabled: Boolean(url),
          badgePlacement: appSettings?.stream_badges_top !== false ? 'TOP' : 'BOTTOM',
          formattedSize: [formattedSize, ...pills].filter(Boolean).join(' • '),
          badges: [],
        });
        raw.push({ stream: st, group: g, url });
      }
    }

    if (autoPlayIfMatched) {
      const preferred = raw.find((r) => r.url && r.group.addon_id === ctx.addonId) || raw.find((r) => r.url);
      if (preferred) {
        await startInAppPlayback({
          ...ctx,
          url: preferred.url,
          fileIdx: preferred.stream.fileIdx,
          headers: preferred.stream.behaviorHints?.proxyHeaders?.request || null,
          videoId: ep.id || ctx.contentId,
          season: s,
          episode: e,
          episodeThumbnail: ep.thumbnail || '',
          episodeTitle: ep.title || ep.name || '',
          episodeOverview: ep.overview || ep.description || '',
          subtitle: `T${s} E${e} • ${ep.title || ep.name || ''}`,
          streamTitle: preferred.stream.name || preferred.group.addon_name,
          providerName: preferred.group.addon_name,
          providerLogo: preferred.group.addon_logo || '',
          addonId: preferred.group.addon_id,
          startSecs: 0,
        });
        return;
      }
    }

    ctx.loadingEpisodeStreams = false;
    ctx.episodeStreamFilters = filters;
    ctx.episodeStreamItems = items;
    ctx.episodeDrawerRaw = raw;
    pushPlayerControls();
  });

  await invoke('start_stream_search', {
    mediaType: ctx.mediaType,
    id: ep.id || ctx.contentId,
    tmdbId: ctx.tmdbId || null,
    season: s,
    episode: e,
  });
}

function playbackIsAnime(ctx) {
  const id = ctx.contentId || ctx.videoId || '';
  if (ctx.mediaType === 'anime' || /^(kitsu|mal|anilist):/i.test(id)) return true;
  if (id !== activeMetaContext?.id) return false;
  const meta = activeMetaContext.full || activeMetaContext;
  const genres = Array.isArray(meta.genres) ? meta.genres : [];
  return genres.some(g => /^anime$/i.test(g)) ||
    (genres.some(g => /^(animation|animação)$/i.test(g)) && /japan|japão|日本|\bJP\b/i.test(meta.country || ''));
}

async function startInAppPlayback(req) {
  try { req = await resolveConnectedMedia(req); }
  catch (e) { showToast(String(e)); return; }
  if (activePlayerCtx) {
    await simklSendScrobble(activePlayerCtx, activePlayerCtx.latestState, true);
    await mdblistSendScrobble(activePlayerCtx, activePlayerCtx.latestState, true);
  }
  const progressSrc = activeProgressSource();
  const simklResume = !req.startSecs && (
    progressSrc === 'simkl'
      ? simklProgressCards().find(card =>
          simklProgressMatches(card, req.contentId) && (card.episode ?? null) === (req.episode ?? null) &&
            (card.season ?? null) === (req.season ?? null))
      : progressSrc === 'mdblist'
        ? (mdblistProgressCache.cards || []).find(card =>
            mdblistMatchesCard(card, req.contentId) && (card.episode ?? null) === (req.episode ?? null) &&
              (card.season ?? null) === (req.season ?? null))
        : null
  );
  await invoke('player_stop').catch(() => {});
  if (typeof stopAllCollectionGifs === 'function') stopAllCollectionGifs();
  if (heroTimer) {
    clearInterval(heroTimer);
    heroTimer = null;
  }
  playerActive = true;
  playerCurrentPaused = false;
  // Começou a assistir um título da biblioteca → seção "Assistindo".
  if (typeof syncLibraryStatusFromWatch === 'function' && req.contentId) {
    syncLibraryStatusFromWatch(req.contentId, req.mediaType, { completed: false }).catch(() => {});
  }

  const subStyleCopy = { ...DEFAULT_SUBTITLE_STYLE, ...(appSettings?.subtitle_style || {}) };
  const playerMeta = activeMetaContext?.id === req.contentId ? activeMetaContext : null;
  const release = req.release_info || playerMeta?.full?.releaseInfo || playerMeta?.release_info || '';
  activePlayerCtx = {
    ...req,
    releaseYear: String(release).match(/\b(?:19|20)\d{2}\b/)?.[0] || '',
    parentalWarnings: req.parentalWarnings || playerMeta?.full?.parentalWarnings || [],
    simklResumePercent: simklResume?.progress_percent || 0,
    seekPreview: null,
    seekPreviewAfter: 0,
    resizeMode: 0,
    isFullscreen: false,
    isInPip: false,
    hadFirstFrame: false,
    iframeModalOpen: false,
    addonSubtitles: [],
    loadingAddonSubtitles: false,
    activeAddonSub: null,
    selectedAddonIndex: -1,
    activeSubOptionId: '',
    subtitleDelayMs: 0,
    autoSyncedApplied: false,
    cuesCache: new Map(),
    capturedPosMs: -1,
    capturedCues: [],
    loadingCues: false,
    cuesError: '',
    subtitleStyle: subStyleCopy,
    skipIntervals: [],
    skipResolvedCount: 0,
    skipResolvedWithChapters: false,
    skipFetchInFlight: false,
    autoSkippedKeys: new Set(),
    dismissedSkipKeys: new Set(),
    activeSkipInterval: null,
    nextEpisodeObj: computeNextEpisode(req.videos, req.season, req.episode),
    showNextEpisode: false,
    episodeStreamsVisible: false,
    loadingEpisodeStreams: false,
    loadingSources: false,
    notificationToken: 0,
    closeModalsToken: 0,
    submitIntroSuccessToken: 0,
    submitDraft: { segmentType: 'intro', startSec: 0, endSec: 0 },
    prefAudioScore: 0,
    prefAudioSig: '',
    userSelectedAudio: false,
    prefSubScore: 0,
    prefSubSig: '',
    userSelectedSub: false,
    controlsVisible: true,
    lastProgressSyncMs: Date.now(),
    discordWatchedMs: 0,
    discordTickAt: 0,
    discordStart: null,
    latestState: null,
  };

  showView('view-player');
  suspendBackgroundDomForPlayback();
  // No celular o player abre em modo estendido, como no NuvioMobile.
  lockPlayerLandscape();
  reportPartyPlayerStatus('loading', partyMediaKey());
  const playerShell = document.getElementById('player-shell');
  playerShell.classList.remove('overlay-active', 'fallback-active');
  if (appSettings?.external_player_enabled) {
    playerShell.classList.add('fallback-active');
  }
  document.getElementById('player-title').textContent = req.title || 'Playing';
  document.getElementById('player-sub').textContent = req.subtitle || '';
  document.getElementById('player-stage-status').textContent = '';

  if (playerStateUnlisten) { playerStateUnlisten(); playerStateUnlisten = null; }
  if (playerUiEventUnlisten) { playerUiEventUnlisten(); playerUiEventUnlisten = null; }

  playerUiEventUnlisten = await listen('player:ui_event', (ev) => handlePlayerUiEvent(ev.payload));

  playerStateUnlisten = await listen('player:state', (event) => {
    const st = event.payload;
    if (!activePlayerCtx) return;
    const previousActive = activePlayerCtx.latestState?.active;
    const previousEnded = activePlayerCtx.latestState?.ended;
    const wasPaused = activePlayerCtx.latestState?.paused;
    const wasLoading = activePlayerCtx.latestState?.loading;
    activePlayerCtx.latestState = st;
    if (st.active) {
      if (!st.loading) activePlayerCtx.hadFirstReady = true;
      if (!st.loading) markStreamSourceReady();
      if (partyLive.active) {
        const memberStatus = st.loading ? (activePlayerCtx.hadFirstReady ? 'buffering' : 'loading') : 'ready';
        reportPartyPlayerStatus(memberStatus, partyMediaKey());
      }
    }
    if (wasLoading && !st.loading && partyLive.active) {
      partyLastAppliedSeq = null;
      syncPartyPlayback(partyLive, true);
    }
    partyReportTick(st, wasPaused !== undefined && Boolean(wasPaused) !== Boolean(st.paused));
    if (partyLive.active && Date.now() - lastPartySyncCheck >= 450) {
      lastPartySyncCheck = Date.now();
      syncPartyPlayback(partyLive, false);
    }
    if (st.active && !st.loading) loadSeekPreview(activePlayerCtx, st.duration_secs);
    if (!st.loading && st.active && st.duration_secs > 10 && activePlayerCtx.simklResumePercent) {
      const target = st.duration_secs * activePlayerCtx.simklResumePercent / 100;
      activePlayerCtx.simklResumePercent = 0;
      invoke('player_seek',{secs:target}).catch(e => showToast(String(e)));
    } else if (st.active || st.ended) {
      simklSendScrobble(activePlayerCtx,st);
      mdblistSendScrobble(activePlayerCtx, st);
    }
    observeSubtitleSync(activePlayerCtx, st);
    const nowMs = Date.now();
    const isWatching = Boolean(st.active && !st.paused && !st.loading && !st.ended);
    const wasWatching = Boolean(activePlayerCtx.discordTickAt);
    if (isWatching) {
      if (wasWatching) {
        activePlayerCtx.discordWatchedMs += Math.min(2000, Math.max(0, nowMs - activePlayerCtx.discordTickAt));
      }
      activePlayerCtx.discordTickAt = nowMs;
      if (!activePlayerCtx.discordStart || !wasWatching) {
        activePlayerCtx.discordStart = Math.floor((nowMs - activePlayerCtx.discordWatchedMs) / 1000);
      }
    } else if (wasWatching) {
      activePlayerCtx.discordWatchedMs += Math.min(2000, Math.max(0, nowMs - activePlayerCtx.discordTickAt));
      activePlayerCtx.discordTickAt = 0;
    }
    if (st.ended && !previousEnded && typeof syncLibraryStatusFromWatch === 'function') {
      const ctx = activePlayerCtx;
      // Filme terminado → Concluído. Em série, o título só conclui quando você
      // marca como assistido (senão cada episódio viraria "concluído").
      if (ctx.mediaType === 'movie' && ctx.contentId) {
        syncLibraryStatusFromWatch(ctx.contentId, 'movie', { completed: true }).catch(() => {});
      }
    }
    if (wasWatching !== isWatching || wasPaused !== st.paused || previousActive !== st.active || previousEnded !== st.ended) syncDiscord();
    updateFallbackPlayerUi(st);
    if (wasLoading !== undefined && Boolean(wasLoading) !== Boolean(st.loading)) {
      pushPlayerControls();
    }

    // Preferred audio & subtitle auto-selection independently once each track list populates
    if (!activePlayerCtx.userSelectedAudio && Array.isArray(st.audio_tracks) && st.audio_tracks.length) {
      const audSig = st.audio_tracks.map((t) => `${t.id}:${t.lang}:${t.title}`).join('|');
      if (audSig !== activePlayerCtx.prefAudioSig) {
        activePlayerCtx.prefAudioSig = audSig;
        const audMatch = findBestPreferredTrack(
          st.audio_tracks,
          appSettings?.preferred_audio_lang || 'por'
        );
        if (audMatch && audMatch.score > activePlayerCtx.prefAudioScore) {
          activePlayerCtx.prefAudioScore = audMatch.score;
          if (!audMatch.track.selected) {
            invoke('player_set_audio', { aid: String(audMatch.track.id) }).catch(() => {});
          }
        }
      }
    }
    if (!activePlayerCtx.userSelectedSub && Array.isArray(st.subtitle_tracks) && st.subtitle_tracks.length) {
      const subSig = st.subtitle_tracks.map((t) => `${t.id}:${t.lang}:${t.title}`).join('|');
      if (subSig !== activePlayerCtx.prefSubSig) {
        activePlayerCtx.prefSubSig = subSig;
        const subMatch = findBestPreferredTrack(
          st.subtitle_tracks,
          appSettings?.preferred_sub_lang || 'pt-br'
        );
        if (subMatch && subMatch.score > activePlayerCtx.prefSubScore) {
          activePlayerCtx.prefSubScore = subMatch.score;
          if (!subMatch.track.selected) {
            invoke('player_set_subtitle', { sid: String(subMatch.track.id) }).catch(() => {});
            activePlayerCtx.activeSubOptionId = `builtin:${subMatch.track.id}`;
          }
        }
      }
    }

    if (st.chapters?.length && !activePlayerCtx.skipResolvedWithChapters) {
      resolveSkipForActivePlayer();
    }

    // Active skip interval & Auto-skip logic
    if (appSettings?.skip_intro_enabled !== false && activePlayerCtx.skipIntervals.length) {
      const pos = st.position_secs || 0;
      const match = activePlayerCtx.skipIntervals.find((iv) => pos >= iv.startTime && pos < iv.endTime - 0.5) || null;
      if (match && !activePlayerCtx.autoSkippedKeys.has(match.key)) {
        const cat = match.skipType;
        const autoIntro = (cat === 'op' || cat === 'intro' || cat === 'mixed-op') && appSettings?.auto_skip_intro;
        const autoRecap = cat === 'recap' && appSettings?.auto_skip_recap;
        const autoOutro = (cat === 'ed' || cat === 'outro' || cat === 'credits' || cat === 'mixed-ed') && appSettings?.auto_skip_outro;
        if (autoIntro || autoRecap || autoOutro) {
          activePlayerCtx.autoSkippedKeys.add(match.key);
          invoke('player_seek', { secs: match.endTime });
          notifyPlayerToast(`Skipped: ${match.label}`);
          return;
        }
      }
      if ((match?.key || '') !== (activePlayerCtx.activeSkipInterval?.key || '')) {
        activePlayerCtx.activeSkipInterval = match;
        pushPlayerControls();
      }
    }

    // Next episode threshold
    const rem = (st.duration_secs || 0) - (st.position_secs || 0);
    const shouldShowNext = Boolean(activePlayerCtx.nextEpisodeObj && st.duration_secs > 60 && rem <= 42);
    if (shouldShowNext !== activePlayerCtx.showNextEpisode) {
      activePlayerCtx.showNextEpisode = shouldShowNext;
      pushPlayerControls();
    }

    if (wasPaused !== undefined && wasPaused !== st.paused) {
      syncActivePlayerWatchProgress(true);
    } else {
      syncActivePlayerWatchProgress(false);
    }
  });

  requestAnimationFrame(async () => {
    const b = getPlayerStageBounds();
    const initialObj = buildPlayerControlsObject();
    try {
      const mode = await invoke('player_play', {
        anime: playbackIsAnime(req),
        url: req.url,
        headers: req.headers || null,
        x: b.x,
        y: b.y,
        w: b.w,
        h: b.h,
        startSecs: req.startSecs || null,
        initialControlsJson: initialObj ? JSON.stringify(initialObj) : null,
        audioUrl: req.audioUrl || null,
      });
      if (mode.startsWith('embedded')) {
        const epLabel = activePlayerCtx?.season != null && activePlayerCtx?.episode != null
          ? `S${activePlayerCtx.season}E${activePlayerCtx.episode}` : '';
        const artist = [epLabel, activePlayerCtx?.episodeTitle || ''].filter(Boolean).join(' · ') || 'Nuvio';
        invoke('media_set_metadata', { title: activePlayerCtx?.title || req.title || 'Nuvio', artist }).catch(() => {});
      }
      if (mode === 'embedded:overlay') {
        playerShell.classList.remove('fallback-active', 'webview-overlay-active');
        playerShell.classList.add('overlay-active');
        invoke('player_set_bounds', getPlayerStageBounds());
        pushPlayerControls();
      } else if (mode === 'webview:html5') {
        if (activePlayerCtx) activePlayerCtx.mode = 'webview:html5';
        playerShell.classList.remove('fallback-active', 'overlay-active');
        playerShell.classList.add('webview-overlay-active');
        mountWebviewHtml5Player(req);
      } else if (mode.startsWith('external:')) {
        playerShell.classList.add('fallback-active');
        document.getElementById('player-stage-status').textContent = `Opened in external player (${mode})`;
      } else {
        playerShell.classList.add('fallback-active');
        document.getElementById('player-stage-status').textContent = '';
      }
      resolveSkipForActivePlayer();
      fetchAddonSubtitlesForPlayer();
    } catch (e) {
      playerShell.classList.add('fallback-active');
      document.getElementById('player-stage-status').textContent = String(e);
    }
  });
}

function getWebviewVideoEl() {
  return document.getElementById('webview-html5-video');
}

// --- ANDROID: ORIENTAÇÃO, LEGENDAS ESTILIZADAS, AJUSTES E MINI PLAYER ---
// No Android o player é o <video> do WebView (libmpv não existe lá). Tudo aqui
// funciona no WebView e degrada em silêncio onde a API não existe.

function isAndroidWebView() {
  return /Android/i.test(navigator.userAgent || '');
}

// O WebView do Android não implementa screen.orientation.lock: quem gira a tela é a Activity.
function setPlayerOrientationNative(mode) {
  return invoke('player_set_orientation', { mode }).catch(() => false);
}

function lockPlayerLandscape() {
  if (!isMobileLayout() && !isAndroidWebView()) return;
  setPlayerOrientationNative('landscape');
  try {
    const pending = screen.orientation?.lock?.('landscape');
    if (pending?.catch) pending.catch(() => {});
  } catch {}
}

function unlockPlayerOrientation() {
  setPlayerOrientationNative('unspecified');
  try {
    screen.orientation?.unlock?.();
  } catch {}
}

async function rotatePlayerToLandscape() {
  const target = window.innerWidth > window.innerHeight ? 'portrait' : 'landscape';
  if (await setPlayerOrientationNative(target)) {
    notifyPlayerToast(target === 'landscape' ? 'Extended screen (landscape).' : 'Screen back to portrait mode.');
    return;
  }
  let locked = false;
  try {
    await screen.orientation?.lock?.('landscape');
    locked = true;
  } catch {}
  if (!locked && document.documentElement.requestFullscreen) {
    try {
      await document.documentElement.requestFullscreen();
      await screen.orientation?.lock?.('landscape');
      locked = true;
    } catch {}
  }
  notifyPlayerToast(locked ? 'Screen rotated to extended mode.' : 'Turn your phone: the player follows the rotation.');
}

function argbToCss(value, fallback) {
  const hex = String(value || '').replace('#', '').trim();
  if (hex.length === 8) {
    const a = parseInt(hex.slice(0, 2), 16);
    const r = parseInt(hex.slice(2, 4), 16);
    const g = parseInt(hex.slice(4, 6), 16);
    const b = parseInt(hex.slice(6, 8), 16);
    if ([a, r, g, b].every((n) => Number.isFinite(n))) {
      return `rgba(${r}, ${g}, ${b}, ${Math.round((a / 255) * 1000) / 1000})`;
    }
    return fallback;
  }
  if (hex.length === 6) return `#${hex}`;
  return fallback;
}

function webviewSubtitleStyle(st) {
  const size = Math.max(10, Math.min(42, Number(st?.fontSizeSp) || 20)) * (miniPlayerActive ? 0.55 : 1);
  const outline = argbToCss(st?.outlineColor, '#000000');
  const shadows = [];
  if (st?.outlineEnabled !== false) {
    shadows.push(`-2px 0 0 ${outline}`, `2px 0 0 ${outline}`, `0 -2px 0 ${outline}`, `0 2px 0 ${outline}`);
  }
  if (st?.shadowEnabled !== false) {
    const opacity = Math.max(0, Math.min(100, Number(st?.shadowOpacity ?? 75))) / 100;
    shadows.push(`0 ${Math.max(1, Number(st?.shadowSize) || 2)}px ${Math.max(2, (Number(st?.shadowSize) || 2) * 3)}px rgba(0, 0, 0, ${opacity})`);
  }
  const fontMeta = SUBTITLE_FONTS.find((f) => f.id === st?.fontId) || SUBTITLE_FONTS[0];
  return {
    fontSize: `${size}px`,
    fontWeight: st?.bold ? '800' : '500',
    fontFamily: fontMeta?.cssFamily || 'inherit',
    color: argbToCss(st?.textColor, '#FFFFFF'),
    background: argbToCss(st?.backgroundColor, 'rgba(0, 0, 0, 0)'),
    textShadow: shadows.join(', ') || 'none',
    bottom: `${Math.max(0, Math.min(120, Number(st?.bottomOffset) || 24)) + 22}px`,
  };
}

function applyWebviewSubtitleStyle(el, st) {
  if (!el) return;
  const css = webviewSubtitleStyle(st);
  el.style.fontSize = css.fontSize;
  el.style.fontWeight = css.fontWeight;
  el.style.fontFamily = css.fontFamily;
  el.style.color = css.color;
  el.style.background = css.background;
  el.style.textShadow = css.textShadow;
  el.style.bottom = css.bottom;
}

let webviewSubCues = [];
let webviewSubToken = 0;

function clearWebviewSubtitles() {
  webviewSubToken += 1;
  webviewSubCues = [];
  const el = document.getElementById('player-subtitle-overlay');
  if (el) {
    el.textContent = '';
    el.classList.remove('is-visible');
  }
}

async function loadWebviewSubtitleCues(sub) {
  clearWebviewSubtitles();
  if (!sub?.url) return;
  const token = webviewSubToken;
  try {
    const cues = await invoke('player_load_subtitle_cues', { url: sub.url });
    if (token !== webviewSubToken) return;
    webviewSubCues = (Array.isArray(cues) ? cues : [])
      .map((cue) => ({
        timeMs: Number(cue.time_ms ?? cue.timeMs) || 0,
        text: String(cue.text || '').replace(/\{\\[^}]*\}/g, '').trim(),
      }))
      .filter((cue) => cue.text)
      .sort((a, b) => a.timeMs - b.timeMs);
    if (!webviewSubCues.length) {
      notifyPlayerToast('This subtitle has no recognized speech. Try another one.');
    } else {
      notifyPlayerToast(`Subtitle: ${sub.lang || sub.addon_name || 'selected'}`);
    }
  } catch (error) {
    notifyPlayerToast(`Failed to load subtitle: ${error}`);
  }
}

function renderWebviewSubtitles(currentTime) {
  const el = document.getElementById('player-subtitle-overlay');
  if (!el) return;
  const ctx = activePlayerCtx;
  if (!ctx || miniPlayerActive) {
    if (el.classList.contains('is-visible')) {
      el.textContent = '';
      el.classList.remove('is-visible');
    }
    return;
  }
  applyWebviewSubtitleStyle(el, ctx.subtitleStyle);
  if (!webviewSubCues.length) {
    if (el.textContent) el.textContent = '';
    el.classList.remove('is-visible');
    return;
  }
  const delay = (Number(ctx.subtitleDelayMs) || 0) / 1000;
  const t = (Number(currentTime) || 0) - delay;
  let idx = -1;
  for (let i = 0; i < webviewSubCues.length; i += 1) {
    if (webviewSubCues[i].timeMs / 1000 <= t) idx = i;
    else break;
  }
  const cue = idx >= 0 ? webviewSubCues[idx] : null;
  const next = idx >= 0 ? webviewSubCues[idx + 1] : null;
  const withinCue = cue && (!next || t < next.timeMs / 1000) && (t - cue.timeMs / 1000) < 10;
  const text = withinCue ? cue.text : '';
  if (el.textContent !== text) el.textContent = text;
  el.classList.toggle('is-visible', Boolean(text));
}

let miniPlayerActive = false;

function enterMiniPlayer() {
  if (!playerActive || miniPlayerActive) return;
  const viewPlayer = document.getElementById('view-player');
  const viewApp = document.getElementById('view-app');
  if (!viewPlayer || !viewApp) return;
  miniPlayerActive = true;
  if (activePlayerCtx) {
    activePlayerCtx.isInPip = true;
    pushPlayerControls();
  }
  document.body.classList.add('mini-player-active');
  viewApp.classList.add('active');
  viewPlayer.classList.add('active', 'mini-player');
  document.getElementById('player-shell')?.classList.add('mobile-controls-hidden', 'pip-mode');
  const video = getWebviewVideoEl();
  if (video) video.play?.().catch(() => {});
  setTimeout(() => {
    if (playerActive) invoke('player_set_bounds', getPlayerStageBounds()).catch(() => {});
  }, 30);
  notifyPlayerToast('Mini player active. Use ⤢ to return to the player.');
}

function exitMiniPlayer(stop = false) {
  if (!miniPlayerActive) return;
  miniPlayerActive = false;
  document.body.classList.remove('mini-player-active');
  const viewPlayer = document.getElementById('view-player');
  viewPlayer?.classList.remove('mini-player');
  document.getElementById('player-shell')?.classList.remove('pip-mode');
  if (activePlayerCtx) {
    activePlayerCtx.isInPip = false;
    pushPlayerControls();
  }
  if (stop) {
    closeEmbeddedPlayer();
    return;
  }
  document.getElementById('view-app')?.classList.remove('active');
  viewPlayer?.classList.add('active');
  setMobilePlayerControlsVisible(true);
  setTimeout(() => {
    if (playerActive) invoke('player_set_bounds', getPlayerStageBounds()).catch(() => {});
  }, 30);
}

let playerSettingsOpen = false;

function syncPlayerSettingsSheet() {
  const ctx = activePlayerCtx;
  const st = ctx?.subtitleStyle || { ...DEFAULT_SUBTITLE_STYLE, ...(appSettings?.subtitle_style || {}) };
  const bold = document.getElementById('player-sub-bold');
  if (bold) bold.checked = Boolean(st.bold);
  const size = document.getElementById('player-sub-size');
  if (size) size.textContent = String(Math.round(Number(st.fontSizeSp) || 20));
}

function openPlayerSettings(open) {
  const sheet = document.getElementById('player-settings-sheet');
  if (!sheet) return;
  playerSettingsOpen = Boolean(open);
  sheet.hidden = !playerSettingsOpen;
  if (playerSettingsOpen) syncPlayerSettingsSheet();
}

function setPlayerSubtitleStyle(patch) {
  const ctx = activePlayerCtx;
  if (!ctx) return;
  ctx.subtitleStyle = { ...DEFAULT_SUBTITLE_STYLE, ...(ctx.subtitleStyle || {}), ...patch };
  const el = document.getElementById('player-subtitle-overlay');
  if (el) applyWebviewSubtitleStyle(el, ctx.subtitleStyle);
  invoke('player_apply_subtitle_style', { style: ctx.subtitleStyle }).catch(() => {});
  appSettings = appSettings || {};
  appSettings.subtitle_style = { ...(appSettings.subtitle_style || {}), ...patch };
  const saved = persistSettingsPatch({ subtitle_style: appSettings.subtitle_style });
  if (saved?.catch) saved.catch(() => {});
  syncPlayerSettingsSheet();
  pushPlayerControls();
}

function applyWebviewVideoResizeMode(video, mode) {
  if (!video) return;
  const m = Number(mode) % 4;
  video.style.transform = '';
  if (m === 1) {
    video.style.objectFit = 'cover';
  } else if (m === 2) {
    video.style.objectFit = 'cover';
    video.style.transform = 'scale(1.15)';
  } else if (m === 3) {
    video.style.objectFit = 'fill';
  } else {
    video.style.objectFit = 'contain';
  }
}

function mountWebviewControlsFrame() {
  const frame = document.getElementById('webview-player-controls-frame');
  if (!frame) return;
  webviewControlsReady = false;
  frame.hidden = false;
  if (!frame.dataset.loaded) {
    frame.addEventListener('load', () => {
      frame.dataset.loaded = '1';
      try {
        if (frame.contentWindow) {
          frame.contentWindow.__NUVIO_POST__ = (msg) => window.__nuvioIframePost(msg);
          if (typeof frame.contentWindow.playerControls === 'function' && webviewPendingControls) {
            webviewControlsReady = true;
            frame.contentWindow.playerControls(webviewPendingControls);
          }
          if (typeof frame.contentWindow.playerUpdate === 'function' && webviewPendingUpdate) {
            frame.contentWindow.playerUpdate(webviewPendingUpdate);
          }
        }
      } catch {}
    });
    frame.src = 'player-ui/controls.html';
  } else {
    try {
      if (frame.contentWindow) {
        frame.contentWindow.__NUVIO_POST__ = (msg) => window.__nuvioIframePost(msg);
        webviewControlsReady = typeof frame.contentWindow.playerControls === 'function';
        if (webviewControlsReady && webviewPendingControls) {
          frame.contentWindow.playerControls(webviewPendingControls);
        }
        if (webviewControlsReady && webviewPendingUpdate) {
          frame.contentWindow.playerUpdate(webviewPendingUpdate);
        }
      }
    } catch {}
  }
}

function teardownWebviewVideo() {
  webviewControlsReady = false;
  webviewPendingControls = null;
  webviewPendingUpdate = null;
  const frame = document.getElementById('webview-player-controls-frame');
  if (frame) {
    frame.hidden = true;
    try {
      if (frame.contentWindow?.playerControls) {
        frame.contentWindow.playerControls({ closeModalsToken: Date.now() });
      }
    } catch {}
  }
  const scrim = document.getElementById('player-brightness-scrim');
  if (scrim) scrim.style.opacity = '0';
  const video = getWebviewVideoEl();
  if (video) {
    try { video._dispose?.(); } catch {}
    try { video.pause(); } catch {}
    video.removeAttribute('src');
    video.load();
    video.remove();
  }
}

function mountWebviewHtml5Player(req) {
  teardownWebviewVideo();
  const stage = document.getElementById('player-video-stage');
  const statusEl = document.getElementById('player-stage-status');
  if (statusEl) statusEl.textContent = '';
  const video = document.createElement('video');
  video.id = 'webview-html5-video';
  video.className = 'webview-html5-video';
  video.playsInline = true;
  video.autoplay = true;
  video.preload = 'auto';
  video.src = req.url;
  applyWebviewVideoResizeMode(video, activePlayerCtx?.resizeMode || 0);

  let videoDisposed = false;
  video._dispose = () => {
    videoDisposed = true;
  };
  let isWaiting = true;
  let hasReadyData = false;
  let lastNotifiedLoading = true;

  const computeBufferedSecs = () => {
    try {
      const t = Number(video.currentTime) || 0;
      const b = video.buffered;
      for (let i = 0; i < b.length; i += 1) {
        if (t >= b.start(i) - 0.5 && t <= b.end(i)) {
          return b.end(i);
        }
      }
      if (b.length > 0) return b.end(b.length - 1);
    } catch {}
    return 0;
  };

  const emitWebviewState = () => {
    if (!activePlayerCtx || activePlayerCtx.mode !== 'webview:html5') return;
    const ctx = activePlayerCtx;
    const prevEnded = ctx.latestState?.ended;
    const prevPaused = ctx.latestState?.paused;
    const isLoading = (!hasReadyData || isWaiting) && !video.error && !video.ended;
    if (!isLoading) markStreamSourceReady();
    const st = {
      active: true,
      paused: video.paused,
      buffering: isWaiting && hasReadyData && !video.paused && !video.ended,
      loading: isLoading,
      ended: video.ended,
      position_secs: Number(video.currentTime) || 0,
      duration_secs: Number.isFinite(video.duration) ? video.duration : 0,
      buffered_secs: computeBufferedSecs(),
      volume: Math.round((video.muted ? 0 : video.volume) * 100),
      speed: video.playbackRate || 1,
      audio_tracks: [],
      subtitle_tracks: [],
      chapters: [],
    };
    ctx.latestState = st;
    updateFallbackPlayerUi(st);
    pushWebviewStateUpdate(st);
    renderWebviewSubtitles(video.currentTime);
    if (isLoading !== lastNotifiedLoading) {
      lastNotifiedLoading = isLoading;
      pushPlayerControls();
    }

    if (st.ended && !prevEnded && typeof syncLibraryStatusFromWatch === 'function') {
      if (ctx.mediaType === 'movie' && ctx.contentId) {
        syncLibraryStatusFromWatch(ctx.contentId, 'movie', { completed: true }).catch(() => {});
      }
    }

    if (appSettings?.skip_intro_enabled !== false && ctx.skipIntervals.length) {
      const pos = st.position_secs || 0;
      const match = ctx.skipIntervals.find((iv) => pos >= iv.startTime && pos < iv.endTime - 0.5) || null;
      if (match && !ctx.autoSkippedKeys.has(match.key)) {
        const cat = match.skipType;
        const autoIntro = (cat === 'op' || cat === 'intro' || cat === 'mixed-op') && appSettings?.auto_skip_intro;
        const autoRecap = cat === 'recap' && appSettings?.auto_skip_recap;
        const autoOutro = (cat === 'ed' || cat === 'outro' || cat === 'credits' || cat === 'mixed-ed') && appSettings?.auto_skip_outro;
        if (autoIntro || autoRecap || autoOutro) {
          ctx.autoSkippedKeys.add(match.key);
          video.currentTime = match.endTime;
          notifyPlayerToast(`Skipped: ${match.label}`);
          return;
        }
      }
      if ((match?.key || '') !== (ctx.activeSkipInterval?.key || '')) {
        ctx.activeSkipInterval = match;
        pushPlayerControls();
      }
    }

    const rem = (st.duration_secs || 0) - (st.position_secs || 0);
    const shouldShowNext = Boolean(ctx.nextEpisodeObj && st.duration_secs > 60 && rem <= 42);
    if (shouldShowNext !== ctx.showNextEpisode) {
      ctx.showNextEpisode = shouldShowNext;
      pushPlayerControls();
    }

    if (prevPaused !== undefined && prevPaused !== st.paused) {
      syncActivePlayerWatchProgress(true);
    } else {
      syncActivePlayerWatchProgress(false);
    }
    if (st.active || st.ended) {
      simklSendScrobble(ctx, st);
      mdblistSendScrobble(ctx, st);
    }
  };

  video.addEventListener('loadedmetadata', () => {
    if (videoDisposed || getWebviewVideoEl() !== video) return;
    if (statusEl) statusEl.textContent = '';
    if (activePlayerCtx?.playbackErrorMessage) {
      activePlayerCtx.playbackErrorMessage = '';
      pushPlayerControls();
    }
    if (req.startSecs && req.startSecs > 0 && Number.isFinite(video.duration)) {
      video.currentTime = Math.min(req.startSecs, Math.max(0, video.duration - 2));
    }
    emitWebviewState();
  });
  video.addEventListener('loadeddata', () => {
    if (videoDisposed || getWebviewVideoEl() !== video) return;
    hasReadyData = true;
    isWaiting = false;
    if (activePlayerCtx) {
      activePlayerCtx.hadFirstFrame = true;
      activePlayerCtx.playbackErrorMessage = '';
    }
    emitWebviewState();
  });
  video.addEventListener('canplay', () => {
    if (videoDisposed || getWebviewVideoEl() !== video) return;
    hasReadyData = true;
    isWaiting = false;
    if (activePlayerCtx) {
      activePlayerCtx.hadFirstFrame = true;
      activePlayerCtx.playbackErrorMessage = '';
    }
    emitWebviewState();
  });
  video.addEventListener('playing', () => {
    if (videoDisposed || getWebviewVideoEl() !== video) return;
    hasReadyData = true;
    isWaiting = false;
    if (statusEl) statusEl.textContent = '';
    if (activePlayerCtx) {
      activePlayerCtx.hadFirstFrame = true;
      activePlayerCtx.playbackErrorMessage = '';
    }
    emitWebviewState();
    scheduleMobilePlayerControlsHide();
  });
  video.addEventListener('pause', () => {
    if (videoDisposed || getWebviewVideoEl() !== video) return;
    emitWebviewState();
    syncActivePlayerWatchProgress(true);
    setMobilePlayerControlsVisible(true);
  });
  video.addEventListener('timeupdate', () => {
    if (videoDisposed || getWebviewVideoEl() !== video) return;
    if (video.readyState >= 3) {
      hasReadyData = true;
      isWaiting = false;
      if (activePlayerCtx) {
        activePlayerCtx.hadFirstFrame = true;
        if (activePlayerCtx.playbackErrorMessage) activePlayerCtx.playbackErrorMessage = '';
      }
    }
    emitWebviewState();
  });
  video.addEventListener('waiting', () => {
    if (videoDisposed || getWebviewVideoEl() !== video) return;
    isWaiting = true;
    emitWebviewState();
  });
  video.addEventListener('seeking', () => {
    if (videoDisposed || getWebviewVideoEl() !== video) return;
    isWaiting = true;
    emitWebviewState();
  });
  video.addEventListener('seeked', () => {
    if (videoDisposed || getWebviewVideoEl() !== video) return;
    if (video.readyState >= 3) isWaiting = false;
    emitWebviewState();
  });
  video.addEventListener('ended', () => {
    if (videoDisposed || getWebviewVideoEl() !== video) return;
    isWaiting = false;
    emitWebviewState();
    syncActivePlayerWatchProgress(true);
    setMobilePlayerControlsVisible(true);
  });
  video.addEventListener('error', () => {
    if (videoDisposed || getWebviewVideoEl() !== video || !video.getAttribute('src')) return;
    isWaiting = false;
    const msg = 'Format not supported by WebView. Try another stream.';
    if (statusEl) statusEl.textContent = msg;
    notifyStreamSourceFailed();
    if (activePlayerCtx) {
      activePlayerCtx.playbackErrorMessage = msg;
      pushPlayerControls();
    }
  });

  stage.prepend(video);
  mountWebviewControlsFrame();
  pushPlayerControls();
  emitWebviewState();
  video.play().catch(() => {});
}

let playbackWakeLock = null;
let requestingWakeLock = false;
function syncPlaybackWakeLock() {
  const st = activePlayerCtx?.latestState;
  const needed = playerActive && st?.active && !st.paused && !st.ended && !document.hidden;
  if (!needed) {
    playbackWakeLock?.release().catch(() => {});
    return;
  }
  if (navigator.wakeLock && !playbackWakeLock && !requestingWakeLock) {
    requestingWakeLock = true;
    navigator.wakeLock.request('screen').then(lock => {
      playbackWakeLock = lock;
      lock.addEventListener('release', () => {
        if (playbackWakeLock === lock) playbackWakeLock = null;
      });
      syncPlaybackWakeLock();
    }).catch(() => {}).finally(() => { requestingWakeLock = false; });
  }
}
document.addEventListener('visibilitychange', syncPlaybackWakeLock);

function updateFallbackPlayerUi(st) {
  syncPlaybackWakeLock();
  playerCurrentPaused = !!st.paused;
  if (document.getElementById('player-shell')?.classList.contains('overlay-active')) return;
  document.getElementById('btn-player-playpause').textContent = st.paused ? 'Play' : 'Pause';
  const mobPpIco = document.getElementById('ico-player-mobile-pp');
  if (mobPpIco) {
    mobPpIco.innerHTML = st.paused
      ? '<path fill="currentColor" d="M8 5v14l11-7z"/>'
      : '<path fill="currentColor" d="M6 19h4V5H6zm8-14v14h4V5z"/>';
  }
  document.getElementById('player-buffer-badge').textContent = st.buffering ? 'Buffering…' : '';
  document.getElementById('player-time-cur').textContent = formatClock(st.position_secs);
  document.getElementById('player-time-dur').textContent = formatClock(st.duration_secs);

  const seekEl = document.getElementById('player-seek');
  if (!playerSeeking && st.duration_secs > 0) {
    seekEl.max = st.duration_secs;
    seekEl.value = st.position_secs;
  }

  const audioSel = document.getElementById('player-audio-select');
  const audioKey = st.audio_tracks.map((t) => `${t.id}:${t.selected}`).join(',');
  if (audioSel.dataset.key !== audioKey) {
    audioSel.dataset.key = audioKey;
    audioSel.innerHTML = st.audio_tracks.length
      ? st.audio_tracks.map((t) => `<option value="${t.id}" ${t.selected ? 'selected' : ''}>Audio: ${esc(t.lang || t.title || `#${t.id}`)}</option>`).join('')
      : '<option value="auto">Audio: Auto</option>';
  }

  const subSel = document.getElementById('player-sub-select');
  const ctx = activePlayerCtx;
  const addons = ctx?.addonSubtitles || [];
  const activeAddon = ctx?.selectedAddonIndex ?? -1;
  const subKey = JSON.stringify([st.subtitle_tracks.map(t => [t.id, t.selected]), addons.map(a => a.url), activeAddon]);
  if (subSel.dataset.key !== subKey) {
    subSel.dataset.key = subKey;
    const none = activeAddon < 0 && !st.subtitle_tracks.some(t => t.selected);
    subSel.innerHTML = `<option value="-1" ${none ? 'selected' : ''}>Subtitles: Off</option>` +
      st.subtitle_tracks.map(t => `<option value="${t.id}" ${activeAddon < 0 && t.selected ? 'selected' : ''}>Sub: ${esc(t.lang || t.title || `#${t.id}`)}</option>`).join('') +
      addons.map((s, i) => `<option value="addon:${i}" ${activeAddon === i ? 'selected' : ''}>${esc(s.addon_name || 'Addon')} · ${esc(languageLabelPt(s.lang))}</option>`).join('');
  }
}

let closingEmbeddedPlayer = false;
async function closeEmbeddedPlayer() {
  fallbackSeekPreview.hide();
  if (!playerActive || closingEmbeddedPlayer) return;
  closingEmbeddedPlayer = true;
  const ctx = activePlayerCtx;
  const lastState = ctx?.latestState;
  const wasFullscreen = Boolean(ctx?.isFullscreen);

  try {
    if (miniPlayerActive) {
      miniPlayerActive = false;
      document.body.classList.remove('mini-player-active');
      document.getElementById('view-player')?.classList.remove('mini-player');
    }
    openPlayerSettings(false);
    clearWebviewSubtitles();
    unlockPlayerOrientation();
    if (mobilePlayerHideTimer) {
      clearTimeout(mobilePlayerHideTimer);
      mobilePlayerHideTimer = null;
    }
    teardownWebviewVideo();
    playerActive = false;
    activePlayerCtx = null;
    syncPlaybackWakeLock();
    document.getElementById('player-shell').classList.remove('overlay-active', 'fallback-active', 'webview-overlay-active', 'mobile-controls-hidden', 'pip-mode');
    if (playerStateUnlisten) { playerStateUnlisten(); playerStateUnlisten = null; }
    if (playerUiEventUnlisten) { playerUiEventUnlisten(); playerUiEventUnlisten = null; }

    await invoke('player_stop').catch(() => {});
    if (wasFullscreen) {
      await invoke('window_toggle_fullscreen').catch(() => {});
    }

    showView('view-app');
    if (!isAndroidWebView() && ctx?.mediaType === 'series' && ctx.contentId) {
      await returnToSeries(ctx);
    } else if (activeTabName() === 'streams' && activeMetaContext) {
      setTab('details');
    } else if (activeTabName() === 'home') {
      if (homeDomSuspended) restoreHomeDomFromMemory();
      else if (heroItems.length && appSettings?.show_hero !== false && !heroTimer) renderHero();
    } else if (activeTabName() === 'details' && activeMetaContext && !document.getElementById('detail-hero-wrapper')?.childElementCount) {
      renderDetailsScreen(activeMetaContext, activeMetaContext.full || null);
    }

    if (partyLive.active) {
      const inStreams = activeTabName() === 'streams';
      reportPartyPlayerStatus(inStreams ? 'choosing' : 'browsing', inStreams ? partyStreamMediaKey() : '');
    }

    Promise.allSettled([
      ctx ? Promise.resolve(simklSendScrobble(ctx, lastState, true)) : Promise.resolve(),
      ctx ? Promise.resolve(mdblistSendScrobble(ctx, lastState, true)) : Promise.resolve(),
      ctx ? syncActivePlayerWatchProgress(true, ctx) : Promise.resolve(),
    ]).finally(() => {
      refreshContinueWatching();
    });
  } finally {
    closingEmbeddedPlayer = false;
  }
}

window.addEventListener('resize', () => {
  if (!playerActive) return;
  invoke('player_set_bounds', getPlayerStageBounds());
  // Janela do PiP do Android é pequena: esconde as barras e deixa só o vídeo.
  const pipSized = miniPlayerActive || (window.innerWidth <= 560 && window.innerHeight <= 360);
  document.getElementById('player-shell')?.classList.toggle('pip-mode', pipSized);
  if (activePlayerCtx && Boolean(activePlayerCtx.isInPip) !== pipSized) {
    activePlayerCtx.isInPip = pipSized;
    pushPlayerControls();
  }
});

function blockFallbackControlIfPartyLocked() {
  if (partyLive.active && partyLive.waitingFor?.length) {
    invoke('player_set_paused', { paused: true }).catch(() => {});
    showToast(`Waiting for ${partyLive.waitingFor.join(', ')} to choose/load the player.`);
    return true;
  }
  if (partyLive.active && partyLive.hostOnly && !partyLive.isHost) {
    showToast('Only the host can control playback.');
    return true;
  }
  return false;
}

let mobilePlayerHideTimer = null;
function setMobilePlayerControlsVisible(visible) {
  const shell = document.getElementById('player-shell');
  if (!shell) return;
  if (mobilePlayerHideTimer) {
    clearTimeout(mobilePlayerHideTimer);
    mobilePlayerHideTimer = null;
  }
  shell.classList.toggle('mobile-controls-hidden', !visible);
  if (visible && isMobileLayout()) {
    scheduleMobilePlayerControlsHide();
  }
}

function scheduleMobilePlayerControlsHide() {
  if (mobilePlayerHideTimer) clearTimeout(mobilePlayerHideTimer);
  if (!isMobileLayout() || !playerActive) return;
  const v = getWebviewVideoEl();
  if (v && v.paused) return;
  mobilePlayerHideTimer = setTimeout(() => {
    const vid = getWebviewVideoEl();
    if (playerActive && isMobileLayout() && (!vid || !vid.paused)) {
      document.getElementById('player-shell')?.classList.add('mobile-controls-hidden');
    }
  }, 3500);
}

function pulseMobileSeek(dir) {
  const el = document.getElementById(dir < 0 ? 'player-mobile-seek-left' : 'player-mobile-seek-right');
  if (!el) return;
  el.classList.remove('is-active');
  void el.offsetWidth;
  el.classList.add('is-active');
  clearTimeout(el._hideTimer);
  el._hideTimer = setTimeout(() => el.classList.remove('is-active'), 550);
}

(() => {
  const stage = document.getElementById('player-video-stage');
  if (!stage) return;
  let lastTapAt = 0;
  let singleTapTimer = null;
  stage.addEventListener('click', (e) => {
    if (!isMobileLayout() || !playerActive) return;
    if (e.target.closest('button, select, input')) {
      scheduleMobilePlayerControlsHide();
      return;
    }
    const now = Date.now();
    const rect = stage.getBoundingClientRect();
    const relX = rect.width > 0 ? (e.clientX - rect.left) / rect.width : 0.5;
    if (now - lastTapAt < 290 && (relX <= 0.36 || relX >= 0.64)) {
      lastTapAt = 0;
      if (singleTapTimer) { clearTimeout(singleTapTimer); singleTapTimer = null; }
      const dir = relX <= 0.36 ? -1 : 1;
      document.getElementById(dir < 0 ? 'btn-player-back10' : 'btn-player-fwd10')?.click();
      pulseMobileSeek(dir);
      return;
    }
    lastTapAt = now;
    if (singleTapTimer) clearTimeout(singleTapTimer);
    singleTapTimer = setTimeout(() => {
      singleTapTimer = null;
      const shell = document.getElementById('player-shell');
      const hidden = shell?.classList.contains('mobile-controls-hidden');
      setMobilePlayerControlsVisible(Boolean(hidden));
    }, 260);
  });

  document.getElementById('btn-player-mobile-playpause')?.addEventListener('click', (e) => {
    e.stopPropagation();
    document.getElementById('btn-player-playpause')?.click();
    scheduleMobilePlayerControlsHide();
  });
  document.getElementById('btn-player-mobile-back10')?.addEventListener('click', (e) => {
    e.stopPropagation();
    document.getElementById('btn-player-back10')?.click();
    pulseMobileSeek(-1);
    scheduleMobilePlayerControlsHide();
  });
  document.getElementById('btn-player-mobile-fwd10')?.addEventListener('click', (e) => {
    e.stopPropagation();
    document.getElementById('btn-player-fwd10')?.click();
    pulseMobileSeek(1);
    scheduleMobilePlayerControlsHide();
  });
})();

document.getElementById('btn-player-back').addEventListener('click', closeEmbeddedPlayer);
document.getElementById('btn-player-playpause').addEventListener('click', () => {
  if (blockFallbackControlIfPartyLocked()) return;
  const v = getWebviewVideoEl();
  if (v) {
    if (v.paused) v.play().catch(() => {});
    else v.pause();
    return;
  }
  invoke('player_set_paused', { paused: !playerCurrentPaused });
});
document.getElementById('btn-player-back10').addEventListener('click', () => {
  if (blockFallbackControlIfPartyLocked()) return;
  const cur = Number(document.getElementById('player-seek').value) || 0;
  const next = Math.max(0, cur - 10);
  const v = getWebviewVideoEl();
  if (v) { v.currentTime = next; return; }
  invoke('player_seek', { secs: next });
});
document.getElementById('btn-player-fwd10').addEventListener('click', () => {
  if (blockFallbackControlIfPartyLocked()) return;
  const cur = Number(document.getElementById('player-seek').value) || 0;
  const next = cur + 10;
  const v = getWebviewVideoEl();
  if (v) { v.currentTime = next; return; }
  invoke('player_seek', { secs: next });
});

const seekInput = document.getElementById('player-seek');
const fallbackSeekPreview = bindSeekPreview(seekInput, () => activePlayerCtx?.seekPreview, () => Number(seekInput.max) * 1000);
seekInput.addEventListener('keyup', ev => {
  if (['ArrowLeft','ArrowRight','Home','End','PageUp','PageDown'].includes(ev.key)) fallbackSeekPreview.show('keyboard', Number(seekInput.value) * 1000);
});
seekInput.addEventListener('input', () => { playerSeeking = true; });
seekInput.addEventListener('change', () => {
  playerSeeking = false;
  if (blockFallbackControlIfPartyLocked()) return;
  const secs = Number(seekInput.value);
  const v = getWebviewVideoEl();
  if (v) { v.currentTime = secs; return; }
  invoke('player_seek', { secs });
});
document.getElementById('player-volume').addEventListener('input', (e) => {
  const vol = Number(e.target.value);
  const v = getWebviewVideoEl();
  if (v) { v.volume = Math.max(0, Math.min(1, vol / 100)); return; }
  invoke('player_set_volume', { volume: vol });
});
document.getElementById('player-speed-select').addEventListener('change', (e) => {
  const speed = Number(e.target.value);
  const v = getWebviewVideoEl();
  if (v) { v.playbackRate = speed; return; }
  invoke('player_set_speed', { speed });
});
document.getElementById('player-audio-select').addEventListener('change', (e) => {
  if (activePlayerCtx) activePlayerCtx.userSelectedAudio = true;
  invoke('player_set_audio', { aid: e.target.value });
});
document.getElementById('player-sub-select').addEventListener('change', (e) => {
  const option = e.target.value;
  const addon = option.startsWith('addon:');
  handlePlayerUiEvent({ event_type: addon ? 'selectAddonSubtitle' : 'selectBuiltInSubtitleTrack',
    value: Number(addon ? option.slice(6) : option) }).catch(error => notifyPlayerToast(String(error)));
});
document.getElementById('btn-player-fullscreen').addEventListener('click', () => {
  if (isAndroidWebView() || isMobileLayout()) {
    rotatePlayerToLandscape();
    return;
  }
  invoke('window_toggle_fullscreen').catch(() => {});
});

document.getElementById('btn-player-settings')?.addEventListener('click', () => {
  openPlayerSettings(!playerSettingsOpen);
});
document.getElementById('btn-player-settings-close')?.addEventListener('click', () => openPlayerSettings(false));
document.getElementById('player-settings-sheet')?.addEventListener('click', (event) => {
  if (event.target?.id === 'player-settings-sheet') openPlayerSettings(false);
});
document.getElementById('player-sub-bold')?.addEventListener('change', (event) => {
  setPlayerSubtitleStyle({ bold: Boolean(event.target.checked) });
});
document.getElementById('btn-player-sub-smaller')?.addEventListener('click', () => {
  const cur = Number(activePlayerCtx?.subtitleStyle?.fontSizeSp) || 20;
  setPlayerSubtitleStyle({ fontSizeSp: Math.max(10, cur - 2) });
});
document.getElementById('btn-player-sub-bigger')?.addEventListener('click', () => {
  const cur = Number(activePlayerCtx?.subtitleStyle?.fontSizeSp) || 20;
  setPlayerSubtitleStyle({ fontSizeSp: Math.min(42, cur + 2) });
});
document.getElementById('btn-player-rotate')?.addEventListener('click', () => rotatePlayerToLandscape());
// No Android o mini player é o PiP do sistema (janela que fica sobre outros apps).
async function enterPictureInPicture() {
  if (!playerActive) return;
  const native = await invoke('player_enter_pip').catch(() => false);
  if (native) {
    const video = getWebviewVideoEl();
    if (video) video.play?.().catch(() => {});
    document.getElementById('player-shell')?.classList.add('pip-mode');
    notifyPlayerToast('Android mini player active: the video continues outside the app.');
    return false;
  }
  enterMiniPlayer();
  return true;
}

document.getElementById('btn-player-pip')?.addEventListener('click', () => { enterPictureInPicture(); });
document.getElementById('btn-player-pip-sheet')?.addEventListener('click', () => {
  openPlayerSettings(false);
  enterPictureInPicture();
});
document.getElementById('btn-mini-expand')?.addEventListener('click', () => exitMiniPlayer());
document.getElementById('btn-mini-close')?.addEventListener('click', () => exitMiniPlayer(true));

// --- SEARCH & DISCOVER (100% Addons + Recent Searches + Dropdowns) ---
let searchSeq = 0;
let recentSearchOpen = false;
let searchDebounceTimer = null;
let searchListeners;
let activeSearchQuery = '';
const searchSectionsMap = new Map();

let discoverCatalogs = [];
let discoverSelectedType = null;
let discoverSelectedKey = null;
let discoverSelectedGenre = null;
let discoverItems = [];
let discoverSeen = new Set();
let discoverLoading = false;
let discoverRequest = 0;
let discoverHasMore = false;

const searchInputEl = document.getElementById('search-input');
const searchClearBtn = document.getElementById('btn-search-clear');

function recentSearchStorageKey() {
  return `nuvio_recent_searches_${authState?.active_profile_index || 1}`;
}

function loadRecentSearches() {
  try {
    const arr = JSON.parse(localStorage.getItem(recentSearchStorageKey()) || '[]');
    return Array.isArray(arr) ? arr : [];
  } catch {
    return [];
  }
}

function saveRecentSearch(q) {
  const clean = q.trim();
  if (clean.length < 2) return;
  const list = [clean, ...loadRecentSearches().filter((x) => x.toLowerCase() !== clean.toLowerCase())].slice(0, 10);
  localStorage.setItem(recentSearchStorageKey(), JSON.stringify(list));
  renderRecentSearches();
}

function renderRecentSearches() {
  const wrap = document.getElementById('recent-searches-wrap');
  if (!wrap) return;
  const hasQuery = searchInputEl.value.trim().length > 0;
  const list = loadRecentSearches();
  // Só aparece com a barra de pesquisa ativa e sem texto escrito.
  if (!recentSearchOpen || hasQuery || !list.length) {
    wrap.classList.add('hidden');
    wrap.innerHTML = '';
    return;
  }
  wrap.classList.remove('hidden');
  wrap.innerHTML = `\r\n    <div class="recent-searches-title">Recent searches</div>\r\n    ${list.map((q) => `\r\n      <div class="recent-search-row" data-recent-q="${esc(q)}">\r\n        <span class="recent-search-text">${esc(q)}</span>\r\n        <button type="button" data-del-recent="${esc(q)}" title="Remove" aria-label="Clear search">&times;</button>\r\n      </div>\r\n    `).join('')}\r\n  `;
  wrap.querySelectorAll('[data-recent-q]').forEach((row) => {
    row.addEventListener('click', (e) => {
      const del = e.target.closest('[data-del-recent]');
      if (del) {
        const next = loadRecentSearches().filter((x) => x !== del.dataset.delRecent);
        localStorage.setItem(recentSearchStorageKey(), JSON.stringify(next));
        renderRecentSearches();
        return;
      }
      recentSearchOpen = false;
      searchInputEl.value = row.dataset.recentQ;
      runSearch();
    });
  });
}

searchInputEl.addEventListener('focus', () => {
  recentSearchOpen = true;
  renderRecentSearches();
});
searchInputEl.addEventListener('blur', () => {
  // Pequeno atraso para o clique numa busca recente contar antes de fechar.
  setTimeout(() => {
    recentSearchOpen = false;
    renderRecentSearches();
  }, 120);
});
searchInputEl.addEventListener('keydown', (ev) => {
  if (ev.key !== 'Escape') return;
  recentSearchOpen = false;
  renderRecentSearches();
});
document.getElementById('recent-searches-wrap')?.addEventListener('mousedown', (ev) => {
  // Mantém o foco na barra para o painel não fechar ao clicar numa linha.
  ev.preventDefault();
});

function syncSearchModeUi() {
  const hasQuery = searchInputEl.value.trim().length > 0;
  searchClearBtn.classList.toggle('hidden', searchInputEl.value.length === 0);
  document.getElementById('search-results').classList.toggle('hidden', !hasQuery);
  document.getElementById('discover-section')?.classList.toggle('hidden', hasQuery);
  renderRecentSearches();
  if (!hasQuery) {
    document.getElementById('search-status').textContent = '';
  }
}

document.getElementById('btn-search-fullscreen')?.addEventListener('click', () => {
  invoke('window_toggle_fullscreen').catch(() => {});
});

document.getElementById('search-form').addEventListener('submit', (event) => {
  event.preventDefault();
  clearTimeout(searchDebounceTimer);
  runSearch();
});

function cancelAddonSearch() {
  const seq = ++searchSeq;
  activeSearchQuery = '';
  invoke('start_addon_search', { query: '', seq }).catch(console.error);
}

searchClearBtn.addEventListener('click', () => {
  clearTimeout(searchDebounceTimer);
  cancelAddonSearch();
  searchInputEl.value = '';
  searchSectionsMap.clear();
  document.getElementById('search-results').innerHTML = '';
  syncSearchModeUi();
  searchInputEl.focus();
});

searchInputEl.addEventListener('input', () => {
  syncSearchModeUi();
  clearTimeout(searchDebounceTimer);
  if (activeSearchQuery) cancelAddonSearch();
  searchSectionsMap.clear();
  document.getElementById('search-results').replaceChildren();
  if (searchInputEl.value.trim()) searchDebounceTimer = setTimeout(runSearch, 350);
});

async function runSearch() {
  const query = searchInputEl.value.trim();
  const status = document.getElementById('search-status');
  const resultsEl = document.getElementById('search-results');
  syncSearchModeUi();
  if (!query || query === activeSearchQuery) return;

  activeSearchQuery = query;
  saveRecentSearch(query);
  const seq = ++searchSeq;
  searchSectionsMap.clear();
  resultsEl.innerHTML = '';
  status.textContent = 'Searching addons…';

  try {
    searchListeners ||= Promise.all([
      listen('search:section', (event) => {
        const payload = event.payload;
        if (payload.seq !== searchSeq) return;
        const sec = { ...payload.section, searchQuery: activeSearchQuery };
        searchSectionsMap.set(sec.order, sec);
        status.textContent = '';
        appendShelfOrdered(resultsEl, sec, searchSectionsMap);
      }),
      listen('search:done', (event) => {
        const payload = event.payload;
        if (payload.seq !== searchSeq) return;
        status.textContent = searchSectionsMap.size ? '' : payload.total === 0
          ? 'No active addon has a catalog that supports search.'
          : 'No results found in the installed addons.';
      }),
    ]);
    await searchListeners;
    if (seq !== searchSeq) return;
    const ack = await invoke('start_addon_search', { query, seq });
    if (ack.total === 0 && seq === searchSeq) {
      status.textContent = 'No active addon has a catalog that supports search.';
    }
  } catch (e) {
    if (seq === searchSeq) {
      activeSearchQuery = '';
      status.textContent = String(e);
    }
  }
}

function catalogSupportsDiscover(cat) {
  const extra = cat.extra || [];
  if (extra.some((p) => p.name === 'search' && p.is_required)) return false;
  return extra.every((p) => {
    if (p.name === 'genre') return !p.is_required || (p.options && p.options.length > 0);
    if (p.name === 'skip' || p.name === 'search') return true;
    return !p.is_required;
  });
}

function discoverTypeLabel(t) {
  switch (String(t || '').toLowerCase()) {
    case 'movie': return 'Movies';
    case 'series': return 'Series';
    case 'anime': return 'Anime';
    case 'channel': return 'Channels';
    case 'tv': return 'TV';
    default: return t ? t.charAt(0).toUpperCase() + t.slice(1) : '';
  }
}

function initDiscoverFromAddons(addons) {
  discoverCatalogs = [];
  for (const addon of (addons || [])) {
    if (!addon.enabled) continue;
    for (const cat of (addon.manifest?.catalogs || [])) {
      if (!catalogSupportsDiscover(cat)) continue;
      const genreProp = (cat.extra || []).find((p) => p.name === 'genre');
      discoverCatalogs.push({
        key: `${addon.manifest.id}:${cat.type}:${cat.id}`,
        addonName: addon.manifest.name,
        manifestUrl: addon.manifest_url,
        type: cat.type,
        catalogId: cat.id,
        catalogName: cat.name,
        genreOptions: genreProp?.options || [],
        genreRequired: !!genreProp?.is_required,
      });
    }
  }

  const types = [...new Set(discoverCatalogs.map((c) => c.type))];
  if (!discoverSelectedType || !types.includes(discoverSelectedType)) {
    discoverSelectedType = types[0] || null;
  }
  if (activeTabName() === 'search') syncDiscoverSelection();
}

function syncDiscoverSelection() {
  const typeSelectEl = document.getElementById('discover-type-select');
  const catSelectEl = document.getElementById('discover-catalog-select');
  const genreSelectEl = document.getElementById('discover-genre-select');
  const ctxLabelEl = document.getElementById('discover-context-label');
  const gridEl = document.getElementById('discover-grid');
  const statusEl = document.getElementById('discover-status');
  const loadMoreBtn = document.getElementById('btn-discover-load-more');

  const types = [...new Set(discoverCatalogs.map((c) => c.type))];
  if (!types.length) {
    ++discoverRequest;
    discoverLoading = false;
    discoverHasMore = false;
    if (typeSelectEl) {
      typeSelectEl.innerHTML = '<option value="">Type</option>';
      typeSelectEl.disabled = true;
    }
    if (catSelectEl) {
      catSelectEl.innerHTML = '<option value="">Catalog</option>';
      catSelectEl.disabled = true;
    }
    if (genreSelectEl) {
      genreSelectEl.innerHTML = '<option value="">All genres</option>';
      genreSelectEl.disabled = true;
    }
    ctxLabelEl.textContent = '';
    gridEl.innerHTML = '';
    loadMoreBtn.classList.add('hidden');
    statusEl.textContent = 'Install or enable addons with catalogs to explore.';
    return;
  }

  if (typeSelectEl) {
    typeSelectEl.disabled = false;
    typeSelectEl.innerHTML = types.map((t) =>
      `<option value="${esc(t)}" ${t === discoverSelectedType ? 'selected' : ''}>${esc(discoverTypeLabel(t))}</option>`,
    ).join('');
    typeSelectEl.onchange = () => {
      discoverSelectedType = typeSelectEl.value;
      discoverSelectedKey = null;
      discoverSelectedGenre = null;
      syncDiscoverSelection();
    };
  }

  const filteredCats = discoverCatalogs.filter((c) => c.type === discoverSelectedType);
  if (!discoverSelectedKey || !filteredCats.some((c) => c.key === discoverSelectedKey)) {
    discoverSelectedKey = filteredCats[0]?.key || null;
  }
  const activeCat = filteredCats.find((c) => c.key === discoverSelectedKey) || null;

  if (catSelectEl) {
    catSelectEl.disabled = filteredCats.length === 0;
    catSelectEl.innerHTML = filteredCats.map((c) =>
      `<option value="${esc(c.key)}" ${c.key === discoverSelectedKey ? 'selected' : ''}>${esc(c.catalogName)}</option>`,
    ).join('');
    catSelectEl.onchange = () => {
      discoverSelectedKey = catSelectEl.value;
      discoverSelectedGenre = null;
      syncDiscoverSelection();
    };
  }

  if (genreSelectEl) {
    if (activeCat?.genreOptions?.length) {
      if (activeCat.genreRequired && (!discoverSelectedGenre || !activeCat.genreOptions.includes(discoverSelectedGenre))) {
        discoverSelectedGenre = activeCat.genreOptions[0];
      } else if (discoverSelectedGenre && !activeCat.genreOptions.includes(discoverSelectedGenre)) {
        discoverSelectedGenre = null;
      }
      const opts = activeCat.genreRequired ? activeCat.genreOptions : ['__all__', ...activeCat.genreOptions];
      genreSelectEl.innerHTML = opts.map((g) => {
        const val = g === '__all__' ? '' : g;
        const label = g === '__all__' ? 'All genres' : g;
        const isSel = (val || null) === discoverSelectedGenre;
        return `<option value="${esc(val)}" ${isSel ? 'selected' : ''}>${esc(label)}</option>`;
      }).join('');
      genreSelectEl.disabled = opts.length <= 1 && !activeCat.genreRequired;
      genreSelectEl.onchange = () => {
        discoverSelectedGenre = genreSelectEl.value || null;
        syncDiscoverSelection();
      };
    } else {
      discoverSelectedGenre = null;
      genreSelectEl.innerHTML = '<option value="">All genres</option>';
      genreSelectEl.disabled = true;
    }
  }

  ctxLabelEl.textContent = activeCat
    ? `${activeCat.addonName} • ${discoverTypeLabel(activeCat.type)}${discoverSelectedGenre ? ` • ${discoverSelectedGenre}` : ''}`
    : '';

  loadDiscoverPage(true);
}

const DISCOVER_MEM_CACHE_TTL_MS = 10 * 60 * 1000;
const discoverPageMemCache = new Map();
const discoverPageInFlight = new Map();

function fetchCatalogPageCached(params) {
  const cacheKey = `${params.manifestUrl}|${params.mediaType}|${params.catalogId}|${params.skip || 0}|${params.genre || ''}`;
  const hit = discoverPageMemCache.get(cacheKey);
  if (hit && Date.now() - hit.at < DISCOVER_MEM_CACHE_TTL_MS) {
    return Promise.resolve(hit.items);
  }
  if (discoverPageInFlight.has(cacheKey)) {
    return discoverPageInFlight.get(cacheKey);
  }
  const req = invoke('load_catalog_page', params)
    .then((items) => {
      if (Array.isArray(items) && items.length) {
        if (discoverPageMemCache.has(cacheKey)) discoverPageMemCache.delete(cacheKey);
        discoverPageMemCache.set(cacheKey, { at: Date.now(), items });
        while (discoverPageMemCache.size > 60) {
          const oldest = discoverPageMemCache.keys().next().value;
          if (!oldest) break;
          discoverPageMemCache.delete(oldest);
        }
      }
      return items;
    })
    .finally(() => discoverPageInFlight.delete(cacheKey));
  discoverPageInFlight.set(cacheKey, req);
  return req;
}

function maybeInfiniteDiscover() {
  if (!discoverLoading && discoverHasMore) {
    loadDiscoverPage(false);
  }
}

async function loadDiscoverPage(reset) {
  const activeCat = discoverCatalogs.find((c) => c.key === discoverSelectedKey);
  if (!activeCat || (!reset && discoverLoading)) return;
  const request = ++discoverRequest;
  discoverLoading = true;

  const gridEl = document.getElementById('discover-grid');
  const statusEl = document.getElementById('discover-status');
  const loadBtn = document.getElementById('btn-discover-load-more');
  gridEl.dataset.catalogType = activeCat.type;
  const skipVal = reset ? 0 : discoverItems.length;
  const reqParams = {
    manifestUrl: activeCat.manifestUrl,
    mediaType: activeCat.type,
    catalogId: activeCat.catalogId,
    skip: skipVal,
    genre: discoverSelectedGenre,
    search: null,
  };
  const cacheKey = `${reqParams.manifestUrl}|${reqParams.mediaType}|${reqParams.catalogId}|${reqParams.skip}|${reqParams.genre || ''}`;
  const hasWarmCache = discoverPageMemCache.has(cacheKey);

  if (reset) {
    discoverItems = [];
    discoverSeen.clear();
    gridEl.innerHTML = '';
    if (!hasWarmCache) statusEl.textContent = 'Loading catalog…';
  }
  loadBtn.disabled = true;

  try {
    const page = await fetchCatalogPageCached(reqParams);
    if (request !== discoverRequest) return;
    const added = [];
    for (const item of page) {
      const k = `${item.type}:${item.id}`;
      if (!discoverSeen.has(k)) {
        discoverSeen.add(k);
        discoverItems.push(item);
        added.push(item);
      }
    }
    if (added.length) {
      const frag = document.createElement('div');
      frag.innerHTML = added.map((it) => renderPosterCard(it)).join('');
      wirePosterInteractions(frag);
      while (frag.firstElementChild) gridEl.appendChild(frag.firstElementChild);
    }
    discoverHasMore = page.length >= 10 && added.length > 0;
    loadBtn.classList.toggle('hidden', !discoverHasMore);
    statusEl.textContent = discoverItems.length ? `${discoverItems.length} item(s)` : 'No items in this catalog.';
    if (discoverHasMore && reset) {
      setTimeout(() => {
        if (request === discoverRequest) {
          fetchCatalogPageCached({ ...reqParams, skip: discoverItems.length }).catch(() => {});
        }
      }, 300);
    }
  } catch (e) {
    if (request !== discoverRequest) return;
    statusEl.textContent = String(e);
    discoverHasMore = false;
    loadBtn.classList.add('hidden');
  } finally {
    if (request === discoverRequest) {
      discoverLoading = false;
      loadBtn.disabled = false;
    }
  }
}

document.getElementById('btn-discover-load-more').addEventListener('click', () => loadDiscoverPage(false));

// --- LIBRARY (LibraryScreen.kt filters & layout toggle) ---
let librarySubTab = 'saved';
const libraryCloudState = {
  items: [],
  loaded: false,
  loading: false,
  error: '',
  provider: 'all',
  type: 'all',
  query: '',
  reqId: 0,
};

function isLibraryMobileMode() {
  return (appSettings?.library_style || 'mobile') !== 'classic';
}

function syncLibraryStyleUi() {
  const mobileMode = isLibraryMobileMode();
  document.body.classList.toggle('library-mobile-mode', mobileMode);
  const styleBtn = document.getElementById('btn-library-style');
  if (styleBtn) {
    const isClassic = (appSettings?.library_style || 'mobile') === 'classic';
    styleBtn.textContent = isClassic ? 'Mode: Simkl' : 'Mode: Classic';
    styleBtn.classList.toggle('is-classic', isClassic);
    styleBtn.title = isClassic
      ? 'Library in Simkl mode (click to use the Classic library)'
      : 'Original Classic library (click to use Simkl mode)';
  }
  const layoutBtn = document.getElementById('btn-library-layout');
  if (layoutBtn) {
    layoutBtn.classList.toggle('is-active', libraryListMode);
    layoutBtn.title = libraryListMode ? 'Show as shelves' : 'Show as grid';
    layoutBtn.innerHTML = libraryListMode
      ? '<svg viewBox="0 0 24 24" width="18" height="18"><path fill="currentColor" d="M3 5h18v5H3zm0 9h18v5H3z"/></svg>'
      : '<svg viewBox="0 0 24 24" width="18" height="18"><path fill="currentColor" d="M3 3v8h8V3zm6 6H5V5h4zm-6 4v8h8v-8zm6 6H5v-4h4zm4-16v8h8V3zm6 6h-4V5h4zm-6 4v8h8v-8zm6 6h-4v-4h4z"/></svg>';
  }
}

function setLibrarySubTab(nextTab) {
  librarySubTab = (nextTab === 'following' || nextTab === 'calendar' || nextTab === 'cloud') ? nextTab : 'saved';
  document.querySelectorAll('[data-library-tab]').forEach((btn) => {
    const active = btn.dataset.libraryTab === librarySubTab;
    btn.classList.toggle('active', active);
    btn.setAttribute('aria-selected', active ? 'true' : 'false');
  });
  document.getElementById('btn-library-calendar')?.classList.toggle('is-active', librarySubTab === 'calendar');
  const savedPanel = document.getElementById('library-panel-saved');
  const cloudPanel = document.getElementById('library-panel-cloud');
  const followingPanel = document.getElementById('library-panel-following');
  const calendarPanel = document.getElementById('library-panel-calendar');
  if (savedPanel) savedPanel.hidden = librarySubTab !== 'saved';
  if (cloudPanel) cloudPanel.hidden = librarySubTab !== 'cloud';
  if (followingPanel) followingPanel.hidden = librarySubTab !== 'following';
  if (calendarPanel) calendarPanel.hidden = librarySubTab !== 'calendar';
  if (librarySubTab === 'cloud') {
    loadLibraryCloudTab();
  } else if (librarySubTab === 'following') {
    renderFollowingSection();
  } else if (librarySubTab === 'calendar') {
    loadLibraryCalendar();
  } else {
    renderFilteredLibrary();
  }
}

document.querySelectorAll('[data-library-tab]').forEach((btn) => {
  btn.addEventListener('click', () => setLibrarySubTab(btn.dataset.libraryTab));
});

// --- LIBRARY CALENDAR (Desktop-first release planner) ---
const LIBRARY_CALENDAR_CACHE_KEY = 'nuvio-library-calendar-v6';
const LIBRARY_CALENDAR_TTL_MS = 3 * 60 * 60 * 1000;
const LIBRARY_CALENDAR_MAX_SERIES = 120;
const LIBRARY_CALENDAR_LOOKBACK_DAYS = 7;
const LIBRARY_CALENDAR_WINDOW_DAYS = 210;
function calendarLocale() {
  return window.nuvioI18n?.getLang?.() === 'en' ? 'en-US' : 'da-DK';
}

function calendarMonthName(date, style = 'long') {
  const name = date.toLocaleDateString(calendarLocale(), { month: style });
  return name.charAt(0).toUpperCase() + name.slice(1);
}

function calendarWeekdayNames() {
  const locale = calendarLocale();
  return Array.from({ length: 7 }, (_, i) => new Date(2024, 0, 1 + i).toLocaleDateString(locale, { weekday: 'short' }));
}
let libraryCalendarLoading = false;
let libraryCalendarPromise = null;
let libraryCalendarPromiseSig = '';
// No celular começa na lista (títulos legíveis); no desktop, no mês.
const libraryCalendarState = {
  rows: [],
  month: null,
  selected: null,
  view: window.matchMedia('(max-width: 760px)').matches ? 'list' : 'month',
  scope: 'all',
  query: '',
};
const CALENDAR_CHEVRON_LEFT = '<svg viewBox="0 0 24 24" width="18" height="18"><path fill="currentColor" d="M15.41 16.59 14 18l-6-6 6-6 1.41 1.41L10.83 12z"/></svg>';
const CALENDAR_CHEVRON_RIGHT = '<svg viewBox="0 0 24 24" width="18" height="18"><path fill="currentColor" d="M8.59 16.59 10 18l6-6-6-6-1.41 1.41L13.17 12z"/></svg>';
const CALENDAR_REFRESH_SVG = '<svg viewBox="0 0 24 24" width="16" height="16"><path fill="currentColor" d="M17.65 6.35A7.958 7.958 0 0 0 12 4c-4.42 0-7.99 3.58-7.99 8s3.57 8 7.99 8c3.73 0 6.84-2.55 7.73-6h-2.08A5.99 5.99 0 0 1 12 18c-3.31 0-6-2.69-6-6s2.69-6 6-6c1.66 0 3.14.69 4.22 1.78L13 11h7V4z"/></svg>';

function readLibraryCalendarCache() {
  try {
    return JSON.parse(localStorage.getItem(LIBRARY_CALENDAR_CACHE_KEY) || 'null');
  } catch {
    return null;
  }
}

function librarySeriesForCalendar() {
  const seen = new Set();
  const out = [];
  for (const it of libraryRawItems) {
    const type = String(it.content_type || it.type || '').toLowerCase();
    if (type !== 'series' && type !== 'tv' && type !== 'show') continue;
    const id = String(it.content_id || it.id || '').trim();
    if (!id || seen.has(id)) continue;
    seen.add(id);
    out.push({ id, name: it.name || it.title || id, poster: it.poster || '' });
  }
  return out;
}

function calendarParseDay(iso) {
  const date = new Date(`${String(iso || '').slice(0, 10)}T00:00:00`);
  return Number.isNaN(date.getTime()) ? null : date;
}

function calendarDayKey(date) {
  return `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, '0')}-${String(date.getDate()).padStart(2, '0')}`;
}

function calendarStartOfMonth(date) {
  return new Date(date.getFullYear(), date.getMonth(), 1);
}

function calendarMonthTitle(date) {
  return `${calendarMonthName(date)} ${date.getFullYear()}`;
}

function calendarLongDate(date) {
  const text = date.toLocaleDateString(calendarLocale(), { weekday: 'long', day: 'numeric', month: 'long' });
  return text.charAt(0).toUpperCase() + text.slice(1);
}

function calendarRelativeLabel(date) {
  const today = new Date();
  today.setHours(0, 0, 0, 0);
  const diff = Math.round((date - today) / 86400000);
  if (diff < 0) return 'Already available';
  if (diff === 0) return 'Today';
  if (diff === 1) return 'Tomorrow';
  return calendarLocale() === 'en-US' ? `In ${diff} days` : `Om ${diff} dage`;
}

function calendarShortDayLabel(iso) {
  const d = calendarParseDay(iso);
  if (!d) return '';
  return d.toLocaleDateString(calendarLocale(), { weekday: 'short', day: 'numeric', month: 'short' });
}

function calendarScheduleNote(row) {
  const parts = [];
  if (row.streamingDate && row.tvDate && row.streamingDate !== row.tvDate) {
    parts.push(`Streaming: ${calendarShortDayLabel(row.streamingDate)}`);
    parts.push(`TV: ${calendarShortDayLabel(row.tvDate)}`);
  } else if (row.streamingDate && row.platform) {
    parts.push(`${row.platform} · ${calendarShortDayLabel(row.streamingDate)}`);
  } else if (row.tvDate && row.network) {
    parts.push(`TV (${row.network}) · ${calendarShortDayLabel(row.tvDate)}`);
  }
  return parts.join(' • ');
}

function isCalendarEpisodeWatched(row) {
  if (!row.id || !row.season || !row.episode) return false;
  return watchedSet.has(`${row.id}:${row.season}:${row.episode}`)
    || (row.imdbId ? watchedSet.has(`${row.imdbId}:${row.season}:${row.episode}`) : false);
}

function calendarReleaseLabel(row) {
  const code = row.season > 0 ? `T${row.season}E${row.episode}` : `Ep. ${row.episode}`;
  return row.episodeTitle ? `${code} · ${row.episodeTitle}` : code;
}

function collectHintedCalendarTmdbIds(series, stored) {
  const ids = {};
  for (const item of series) {
    const inline = /^tmdb:(\d+)$/.exec(item.id);
    if (inline) {
      ids[item.id] = Number(inline[1]);
      continue;
    }
    const cached = Number(stored?.[item.id]);
    if (cached > 0) ids[item.id] = cached;
  }
  return ids;
}

function renderLibraryCalendarStateCard(wrap, message, showRetry = true) {
  if (!wrap) return;
  wrap.innerHTML = `\r\n    <div class="library-calendar-shell is-desktop-cal cal-state-card">\r\n      <div class="cal-state-body">\r\n        <h3 class="calendar-month">Premiere calendar</h3>\r\n        <p class="cal-state-msg">${esc(message)}</p>\r\n        ${showRetry ? '<button type="button" class="calendar-today-btn" data-calendar-refresh>Refresh calendar</button>' : ''}\r\n      </div>\r\n    </div>`;
  wrap.querySelector('[data-calendar-refresh]')?.addEventListener('click', () => {
    loadLibraryCalendar(true);
  });
}

function renderLibraryCalendarSkeleton(wrap, seriesCount) {
  if (!wrap) return;
  const now = new Date();
  const skeletonCells = Array.from({ length: 35 }, () => '<span class="calendar-cell cal-skeleton-cell"></span>').join('');
  wrap.innerHTML = `\r\n    <div class="library-calendar-shell is-desktop-cal is-loading">\r\n      <div class="cal-desktop-toolbar">\r\n        <div class="cal-toolbar-left">\r\n          <h3 class="calendar-month">${esc(calendarMonthTitle(calendarStartOfMonth(now)))}</h3>\r\n          <div class="cal-stats-row">\r\n            <span class="cal-stat-pill is-highlight">Loading ${seriesCount} ${seriesCount === 1 ? 'series' : 'series'} in parallel…</span>\r\n          </div>\r\n        </div>\r\n      </div>\r\n      <div class="cal-month-split">\r\n        <section class="calendar-main">\r\n          <div class="calendar-weekdays">\r\n            ${calendarWeekdayNames().map((label) => `<span class="calendar-weekday">${label}</span>`).join('')}\r\n          </div>\r\n          <div class="calendar-grid">${skeletonCells}</div>\r\n        </section>\r\n        <aside class="calendar-agenda">\r\n          <div class="calendar-agenda-head">\r\n            <div>\r\n              <h3 class="calendar-agenda-title">Syncing official dates…</h3>\r\n              <span class="calendar-agenda-date">Searching TMDB and TVMaze at the same time</span>\r\n            </div>\r\n          </div>\r\n          <div class="cal-skeleton-list">\r\n            <div class="cal-skeleton-row"></div>\r\n            <div class="cal-skeleton-row"></div>\r\n            <div class="cal-skeleton-row"></div>\r\n          </div>\r\n        </aside>\r\n      </div>\r\n    </div>`;
}

function buildLibraryCalendarRows(items, tmdbIds) {
  const byId = new Map();
  const byTmdb = new Map();
  for (const item of librarySeriesForCalendar()) {
    byId.set(item.id, item);
    const id = Number(tmdbIds?.[item.id]);
    if (id > 0 && !byTmdb.has(id)) byTmdb.set(id, item);
  }
  const today = new Date();
  today.setHours(0, 0, 0, 0);
  const start = new Date(today.getTime() - LIBRARY_CALENDAR_LOOKBACK_DAYS * 86400000);
  const end = new Date(today.getTime() + LIBRARY_CALENDAR_WINDOW_DAYS * 86400000);
  const seen = new Set();
  const dated = [];
  const undated = [];
  for (const it of Array.isArray(items) ? items : []) {
    const series = (it.id ? byId.get(String(it.id)) : null) || byTmdb.get(Number(it.tmdb_id));
    const date = calendarParseDay(it.released);
    // Episódios já listados mas ainda sem data vão para o fim da agenda.
    if (!date && !it.undated) continue;
    const row = {
      date,
      day: date ? calendarDayKey(date) : '',
      poster: it.poster || series?.poster || '',
      backdrop: it.backdrop || '',
      name: series?.name || it.name || '',
      id: series?.id || it.id || '',
      imdbId: it.imdb_id || '',
      tmdbId: Number(it.tmdb_id) || 0,
      season: Number(it.season) || 0,
      episode: Number(it.episode) || 0,
      episodeTitle: it.title || '',
      overview: it.overview || '',
      streamingDate: it.streaming_date || '',
      tvDate: it.tv_date || '',
      airstamp: it.airstamp || '',
      platform: it.platform || '',
      network: it.network || '',
      scheduleDays: Array.isArray(it.schedule_days) ? it.schedule_days : [],
      undated: !date,
    };
    const key = `${row.id || row.tmdbId}:${row.day}:${row.season}:${row.episode}`;
    if (seen.has(key)) continue;
    seen.add(key);
    if (!date) undated.push(row);
    else if (date >= start && date <= end) dated.push(row);
  }
  dated.sort((a, b) => a.date - b.date || a.name.localeCompare(b.name));
  undated.sort((a, b) => a.name.localeCompare(b.name) || a.episode - b.episode);
  return [...dated, ...undated];
}

function renderLibraryCalendar(items, tmdbIds) {
  const wrap = document.getElementById('library-calendar');
  if (!wrap) return;
  libraryCalendarState.rows = buildLibraryCalendarRows(items, tmdbIds);
  if (!libraryCalendarState.rows.length) {
    renderLibraryCalendarStateCard(wrap, 'No premieres announced in the current period for the series in your library.');
    return;
  }
  const today = new Date();
  today.setHours(0, 0, 0, 0);
  const todayKey = calendarDayKey(today);
  const firstDated = libraryCalendarState.rows.find((row) => !row.undated);
  libraryCalendarState.selected = libraryCalendarState.rows.some((row) => row.day === todayKey)
    ? todayKey
    : (firstDated?.day || todayKey);
  libraryCalendarState.month = calendarStartOfMonth(
    calendarParseDay(libraryCalendarState.selected) || today,
  );
  drawLibraryCalendar();
}

function calendarEpisodeCode(row) {
  return row.season > 0 ? `T${row.season}E${row.episode}` : `Ep. ${row.episode}`;
}

function calendarWeekStart(date) {
  const d = new Date(date.getFullYear(), date.getMonth(), date.getDate());
  const offset = (d.getDay() + 6) % 7;
  d.setDate(d.getDate() - offset);
  return d;
}

function calendarWeekRangeLabel(weekStart) {
  const weekEnd = new Date(weekStart.getFullYear(), weekStart.getMonth(), weekStart.getDate() + 6);
  const startLabel = `${weekStart.getDate()} ${calendarMonthName(weekStart, 'short')}`;
  const endLabel = `${weekEnd.getDate()} ${calendarMonthName(weekEnd, 'short')} ${weekEnd.getFullYear()}`;
  return `${startLabel} – ${endLabel}`;
}

function drawLibraryCalendar() {
  const wrap = document.getElementById('library-calendar');
  const allRows = libraryCalendarState.rows;
  if (!wrap || !allRows.length) return;

  const q = libraryCalendarState.query.trim().toLowerCase();
  const today = new Date();
  today.setHours(0, 0, 0, 0);
  const todayKey = calendarDayKey(today);
  const tomorrowKey = calendarDayKey(new Date(today.getTime() + 86400000));
  const weekStartOfToday = calendarWeekStart(today);
  const weekStartKey = calendarDayKey(weekStartOfToday);
  const weekEndKey = calendarDayKey(new Date(weekStartOfToday.getTime() + 6 * 86400000));
  const next7EndKey = calendarDayKey(new Date(today.getTime() + 7 * 86400000));
  const scope = libraryCalendarState.scope || 'all';

  let rows = allRows;
  if (scope === 'week') {
    rows = rows.filter((r) => r.day && r.day >= weekStartKey && r.day <= weekEndKey);
  } else if (scope === 'next7') {
    rows = rows.filter((r) => r.day && r.day >= todayKey && r.day <= next7EndKey);
  }
  if (q) {
    rows = rows.filter((r) =>
      r.name.toLowerCase().includes(q)
      || r.episodeTitle.toLowerCase().includes(q)
      || r.platform.toLowerCase().includes(q)
      || r.network.toLowerCase().includes(q)
    );
  }

  const month = libraryCalendarState.month || calendarStartOfMonth(today);
  const monthKey = `${month.getFullYear()}-${String(month.getMonth() + 1).padStart(2, '0')}`;
  const selected = libraryCalendarState.selected || todayKey;
  const view = libraryCalendarState.view || 'month';

  const byDayAll = new Map();
  for (const row of rows) {
    if (!row.day) continue;
    if (!byDayAll.has(row.day)) byDayAll.set(row.day, []);
    byDayAll.get(row.day).push(row);
  }

  let monthCount = 0;
  let todayCount = 0;
  let weekCount = 0;
  for (const row of rows) {
    if (!row.day) continue;
    if (row.day.startsWith(monthKey)) monthCount += 1;
    if (row.day === todayKey) todayCount += 1;
    if (row.day >= weekStartKey && row.day <= weekEndKey) weekCount += 1;
  }

  const datedRows = rows.filter((row) => row.date);
  const undatedRows = rows.filter((row) => row.undated);
  const firstMonth = calendarStartOfMonth(datedRows.length ? datedRows[0].date : today);
  const lastMonth = calendarStartOfMonth(datedRows.length ? datedRows[datedRows.length - 1].date : today);
  const canPrev = view === 'week' ? true : month.getTime() > firstMonth.getTime();
  const canNext = view === 'week' ? true : month.getTime() < lastMonth.getTime();

  const calendarItemHtml = (row, compact = false) => {
    const note = calendarScheduleNote(row);
    const serviceBadge = row.platform || row.network;
    const watched = isCalendarEpisodeWatched(row);
    return `\r\n    <button class="calendar-item${compact ? ' is-compact' : ''}${watched ? ' is-watched' : ''}" type="button" data-calendar-id="${esc(row.id)}" data-calendar-name="${esc(row.name)}" data-calendar-poster="${esc(row.poster)}">\r\n      <span class="calendar-item-art">\r\n        ${row.backdrop || row.poster ? `<img src="${esc(row.backdrop || row.poster)}" alt="" loading="lazy" decoding="async" />` : ''}\r\n      </span>\r\n      <span class="calendar-item-body">\r\n        <span class="calendar-item-top">\r\n          <span class="calendar-item-name">${esc(row.name)}</span>\r\n          ${serviceBadge ? `<span class="cal-platform-pill">${esc(serviceBadge)}</span>` : ''}\r\n          ${watched ? '<span class="cal-watched-pill" title="Episode watched">&#10003;</span>' : ''}\r\n        </span>\r\n        <span class="calendar-item-ep">${esc(calendarReleaseLabel(row))}</span>\r\n        ${note ? `<span class="calendar-item-schedule">${esc(note)}</span>` : ''}\r\n        ${!compact && row.overview ? `<span class="calendar-item-overview">${esc(row.overview)}</span>` : ''}\r\n      </span>\r\n      <span class="calendar-item-chevron">${CALENDAR_CHEVRON_RIGHT}</span>\r\n    </button>`;
  };

  const selectedDateObj = calendarParseDay(selected) || today;
  const activeWeekStart = calendarWeekStart(selectedDateObj);

  const headingTitle = view === 'week'
    ? calendarWeekRangeLabel(activeWeekStart)
    : calendarMonthTitle(month);

  const statsHtml = [
    `<span class="cal-stat-pill">${monthCount} ${monthCount === 1 ? (calendarLocale() === 'en-US' ? 'episode' : 'afsnit') : (calendarLocale() === 'en-US' ? 'episodes' : 'afsnit')} ${calendarLocale() === 'en-US' ? 'in' : 'i'} ${calendarMonthName(month).toLowerCase()}</span>`,
    todayCount ? `<span class="cal-stat-pill is-highlight">${todayCount} hoje</span>` : '',
    weekCount ? `<span class="cal-stat-pill">${weekCount} this week</span>` : '',
  ].filter(Boolean).join('');

  let mainBodyHtml = '';

  if (view === 'month') {
    const firstOfMonth = new Date(month.getFullYear(), month.getMonth(), 1);
    const daysInMonth = new Date(month.getFullYear(), month.getMonth() + 1, 0).getDate();
    const lead = (firstOfMonth.getDay() + 6) % 7;
    const cells = [];
    for (let i = 0; i < lead; i += 1) cells.push('<span class="calendar-cell is-empty"></span>');
    for (let day = 1; day <= daysInMonth; day += 1) {
      const key = `${monthKey}-${String(day).padStart(2, '0')}`;
      const list = byDayAll.get(key) || [];
      const cls = ['calendar-cell'];
      if (list.length) cls.push('has-release');
      if (key === todayKey) cls.push('is-today');
      if (key === selected) cls.push('is-selected');
      const chipsHtml = list.slice(0, 3).map((row) => `\r\n        <span class="cal-day-chip" title="${esc(`${row.name} — ${calendarReleaseLabel(row)}`)}">\r\n          ${row.poster ? `<img src="${esc(row.poster)}" alt="" loading="lazy" decoding="async" />` : '<span class="cal-day-chip-dot"></span>'}\r\n          <span class="cal-day-chip-name">${esc(row.name)}</span>\r\n          <span class="cal-day-chip-ep">${esc(calendarEpisodeCode(row))}</span>\r\n        </span>\r\n      `).join('');
      const overflowHtml = list.length > 3
        ? `<span class="cal-day-more">+${list.length - 3} more</span>`
        : '';
      cells.push(`\r\n        <button type="button" class="${cls.join(' ')}" data-calendar-day="${key}">\r\n          <span class="calendar-cell-head">\r\n            <span class="calendar-cell-num">${day}</span>\r\n            ${key === todayKey ? '<span class="cal-cell-today-tag">Today</span>' : ''}\r\n          </span>\r\n          <span class="cal-cell-events">${chipsHtml}${overflowHtml}</span>\r\n        </button>`);
    }
    while (cells.length % 7 !== 0) cells.push('<span class="calendar-cell is-empty"></span>');

    const selectedDayRows = byDayAll.get(selected) || [];
    const upcomingAfterSelected = rows.filter((r) => r.day && r.day > selected).slice(0, 24);
    const upcomingGroups = [];
    for (const row of upcomingAfterSelected) {
      const last = upcomingGroups[upcomingGroups.length - 1];
      if (last && last.day === row.day) last.rows.push(row);
      else upcomingGroups.push({ day: row.day, rows: [row] });
    }

    mainBodyHtml = `\r\n      <div class="cal-month-split">\r\n        <section class="calendar-main">\r\n          <div class="calendar-weekdays">\r\n            ${calendarWeekdayNames().map((label) => `<span class="calendar-weekday">${label}</span>`).join('')}\r\n          </div>\r\n          <div class="calendar-grid">${cells.join('')}</div>\r\n        </section>\r\n        <aside class="calendar-agenda">\r\n          <div class="calendar-agenda-head">\r\n            <div>\r\n              <h3 class="calendar-agenda-title">${esc(calendarLongDate(selectedDateObj))}</h3>\r\n              <span class="calendar-agenda-date">${selectedDayRows.length ? `${selectedDayRows.length} ${selectedDayRows.length === 1 ? 'premiere on this day' : 'premieres on this day'}` : 'No episodes on this day'}</span>\r\n            </div>\r\n            ${selected <= tomorrowKey ? `<span class="calendar-day-now">${esc(calendarRelativeLabel(selectedDateObj))}</span>` : ''}\r\n          </div>\r\n          <div class="calendar-list">\r\n            ${selectedDayRows.length
              ? `<div class="calendar-day-items">${selectedDayRows.map((r) => calendarItemHtml(r)).join('')}</div>`
              : '<div class="calendar-empty">Select a highlighted day or see upcoming releases below.</div>'}\r\n            ${upcomingGroups.length ? `\r\n              <div class="cal-upcoming-divider">Next days</div>\r\n              ${upcomingGroups.map((group) => {
                const date = calendarParseDay(group.day);
                const near = group.day <= tomorrowKey;
                return `\r\n                <section class="calendar-day-group">\r\n                  <header class="calendar-day-head">\r\n                    <h4 class="calendar-day-title">${esc(calendarLongDate(date))}</h4>\r\n                    ${near ? `<span class="calendar-day-now">${esc(calendarRelativeLabel(date))}</span>` : ''}\r\n                  </header>\r\n                  <div class="calendar-day-items">${group.rows.map((r) => calendarItemHtml(r, true)).join('')}</div>\r\n                </section>`;
              }).join('')}\r\n            ` : ''}\r\n            ${undatedRows.length ? `\r\n              <details class="cal-undated-drawer">\r\n                <summary>Date to be announced (${undatedRows.length})</summary>\r\n                <div class="calendar-day-items">${undatedRows.map((r) => calendarItemHtml(r, true)).join('')}</div>\r\n              </details>` : ''}\r\n          </div>\r\n        </aside>\r\n      </div>`;
  } else if (view === 'week') {
    const cols = [];
    for (let i = 0; i < 7; i += 1) {
      const d = new Date(activeWeekStart.getFullYear(), activeWeekStart.getMonth(), activeWeekStart.getDate() + i);
      const key = calendarDayKey(d);
      const dayRows = byDayAll.get(key) || [];
      const isToday = key === todayKey;
      const isSelected = key === selected;
      cols.push(`\r\n        <div class="cal-week-col${isToday ? ' is-today' : ''}${isSelected ? ' is-selected' : ''}" data-calendar-day="${key}">\r\n          <div class="cal-week-col-head">\r\n            <span class="cal-week-col-dow">${calendarWeekdayNames()[i]}</span>\r\n            <span class="cal-week-col-date">${d.getDate()} ${calendarMonthName(d, 'short')}</span>\r\n            ${isToday ? '<span class="calendar-day-now">Today</span>' : ''}\r\n          </div>\r\n          <div class="cal-week-col-list">\r\n            ${dayRows.length ? dayRows.map((row) => `\r\n              <button type="button" class="cal-week-card calendar-item" data-calendar-id="${esc(row.id)}" data-calendar-name="${esc(row.name)}" data-calendar-poster="${esc(row.poster)}">\r\n                ${row.backdrop || row.poster ? `<div class="cal-week-card-art"><img src="${esc(row.backdrop || row.poster)}" alt="" loading="lazy" decoding="async" /></div>` : ''}\r\n                <div class="cal-week-card-body">\r\n                  <span class="cal-week-card-code">${esc(calendarEpisodeCode(row))}</span>\r\n                  <strong class="cal-week-card-name">${esc(row.name)}</strong>\r\n                  ${row.episodeTitle ? `<span class="cal-week-card-ep">${esc(row.episodeTitle)}</span>` : ''}\r\n                </div>\r\n              </button>\r\n            `).join('') : '<div class="cal-week-empty">—</div>'}\r\n          </div>\r\n        </div>`);
    }
    mainBodyHtml = `<div class="cal-week-board">${cols.join('')}</div>`;
  } else {
    const groups = [];
    for (const row of datedRows) {
      const last = groups[groups.length - 1];
      if (last && last.day === row.day) last.rows.push(row);
      else groups.push({ day: row.day, rows: [row] });
    }
    mainBodyHtml = `\r\n      <div class="cal-timeline-list">\r\n        ${groups.map((group) => {
          const date = calendarParseDay(group.day);
          const near = group.day <= tomorrowKey;
          return `\r\n          <section class="cal-timeline-group">\r\n            <header class="calendar-day-head">\r\n              <h4 class="calendar-day-title">${esc(calendarLongDate(date))}</h4>\r\n              ${near ? `<span class="calendar-day-now">${esc(calendarRelativeLabel(date))}</span>` : ''}\r\n            </header>\r\n            <div class="cal-timeline-grid">${group.rows.map((r) => calendarItemHtml(r)).join('')}</div>\r\n          </section>`;
        }).join('')}\r\n        ${undatedRows.length ? `\r\n          <section class="cal-timeline-group">\r\n            <header class="calendar-day-head"><h4 class="calendar-day-title">Date to be announced</h4></header>\r\n            <div class="cal-timeline-grid">${undatedRows.map((r) => calendarItemHtml(r, true)).join('')}</div>\r\n          </section>` : ''}\r\n        ${!groups.length && !undatedRows.length ? '<div class="calendar-empty">No episodes found for the current filter.</div>' : ''}\r\n      </div>`;
  }

  wrap.innerHTML = `\r\n    <div class="library-calendar-shell is-desktop-cal">\r\n      <div class="cal-desktop-toolbar">\r\n        <div class="cal-toolbar-left">\r\n          <h3 class="calendar-month">${esc(headingTitle)}</h3>\r\n          <div class="cal-stats-row">${statsHtml}</div>\r\n          <div class="cal-scope-pills" role="group" aria-label="Calendar period">\r\n            <button type="button" class="cal-scope-btn${scope === 'all' ? ' active' : ''}" data-calendar-scope="all">All</button>\r\n            <button type="button" class="cal-scope-btn${scope === 'week' ? ' active' : ''}" data-calendar-scope="week">This week</button>\r\n            <button type="button" class="cal-scope-btn${scope === 'next7' ? ' active' : ''}" data-calendar-scope="next7">Next 7 days</button>\r\n          </div>\r\n        </div>\r\n        <div class="cal-toolbar-right">\r\n          <input type="search" class="cal-search-input" id="cal-series-filter" placeholder="Filter series or platform…" value="${esc(libraryCalendarState.query)}" />\r\n          <div class="cal-view-switch" role="tablist" aria-label="Calendar view mode">\r\n            <button type="button" class="cal-view-btn${view === 'month' ? ' active' : ''}" data-calendar-view="month">Month</button>\r\n            <button type="button" class="cal-view-btn${view === 'week' ? ' active' : ''}" data-calendar-view="week">Week</button>\r\n            <button type="button" class="cal-view-btn${view === 'list' ? ' active' : ''}" data-calendar-view="list">List</button>\r\n          </div>\r\n          <div class="calendar-nav">\r\n            <button type="button" class="calendar-today-btn" data-calendar-today>Today</button>\r\n            <button type="button" class="calendar-nav-btn" data-calendar-nav="-1" aria-label="Previous" ${canPrev ? '' : 'disabled'}>${CALENDAR_CHEVRON_LEFT}</button>\r\n            <button type="button" class="calendar-nav-btn" data-calendar-nav="1" aria-label="Next" ${canNext ? '' : 'disabled'}>${CALENDAR_CHEVRON_RIGHT}</button>\r\n            <button type="button" class="calendar-nav-btn" data-calendar-refresh title="Refresh calendar" aria-label="Refresh calendar">${CALENDAR_REFRESH_SVG}</button>\r\n          </div>\r\n        </div>\r\n      </div>\r\n      ${mainBodyHtml}\r\n    </div>`;

  wrap.querySelectorAll('[data-calendar-view]').forEach((btn) => {
    btn.addEventListener('click', () => {
      libraryCalendarState.view = btn.dataset.calendarView || 'month';
      drawLibraryCalendar();
    });
  });

  wrap.querySelectorAll('[data-calendar-scope]').forEach((btn) => {
    btn.addEventListener('click', () => {
      libraryCalendarState.scope = btn.dataset.calendarScope || 'all';
      drawLibraryCalendar();
    });
  });

  const filterInput = wrap.querySelector('#cal-series-filter');
  if (filterInput) {
    filterInput.addEventListener('input', (e) => {
      const caret = e.target.selectionStart;
      libraryCalendarState.query = e.target.value;
      drawLibraryCalendar();
      const restored = document.getElementById('cal-series-filter');
      if (restored) {
        restored.focus();
        if (caret != null) restored.setSelectionRange(caret, caret);
      }
    });
  }

  wrap.querySelector('[data-calendar-refresh]')?.addEventListener('click', () => {
    loadLibraryCalendar(true);
  });

  wrap.querySelectorAll('[data-calendar-nav]').forEach((btn) => {
    btn.addEventListener('click', () => {
      const delta = Number(btn.dataset.calendarNav) || 0;
      if (!delta) return;
      if (libraryCalendarState.view === 'week') {
        const cur = calendarParseDay(libraryCalendarState.selected) || today;
        const next = new Date(cur.getFullYear(), cur.getMonth(), cur.getDate() + delta * 7);
        libraryCalendarState.selected = calendarDayKey(next);
        libraryCalendarState.month = calendarStartOfMonth(next);
      } else {
        libraryCalendarState.month = new Date(month.getFullYear(), month.getMonth() + delta, 1);
      }
      drawLibraryCalendar();
    });
  });

  wrap.querySelector('[data-calendar-today]')?.addEventListener('click', () => {
    libraryCalendarState.selected = todayKey;
    libraryCalendarState.month = calendarStartOfMonth(today);
    drawLibraryCalendar();
  });

  wrap.querySelectorAll('[data-calendar-day]').forEach((el) => {
    el.addEventListener('click', (e) => {
      if (e.target.closest('.calendar-item')) return;
      libraryCalendarState.selected = el.dataset.calendarDay;
      drawLibraryCalendar();
    });
  });

  wrap.querySelectorAll('.calendar-item').forEach((el) => {
    el.addEventListener('click', () => {
      const id = el.dataset.calendarId;
      if (!id) return;
      openDetailsPage({ id, type: 'series', name: el.dataset.calendarName || '', poster: el.dataset.calendarPoster || '' });
    });
  });
}

async function loadLibraryCalendar(force = false, opts = {}) {
  const background = Boolean(opts?.background);
  const wrap = document.getElementById('library-calendar');
  const status = document.getElementById('library-calendar-status');
  const series = librarySeriesForCalendar();
  if (!series.length) {
    if (!background) {
      renderLibraryCalendarStateCard(wrap, 'There are no series in your library for the calendar yet.', false);
      if (status) status.textContent = '';
    }
    return;
  }

  const limited = series.slice(0, LIBRARY_CALENDAR_MAX_SERIES);
  const signature = limited.map((s) => s.id).join(',');
  const cached = readLibraryCalendarCache();
  const cacheFresh = !force
    && cached?.signature === signature
    && Array.isArray(cached.items)
    && Date.now() - Number(cached.at || 0) < LIBRARY_CALENDAR_TTL_MS
    && (cached.items.length > 0 || cached.emptyOk === true);

  if (cacheFresh) {
    if (!background || librarySubTab === 'calendar') {
      renderLibraryCalendar(cached.items, cached.tmdbIds);
      if (status) status.textContent = '';
    }
    return;
  }

  if (!background && wrap && !wrap.querySelector('.cal-desktop-toolbar')) {
    renderLibraryCalendarSkeleton(wrap, limited.length);
    if (status) status.textContent = '';
  }

  // Se o pré-carregamento em paralelo com a biblioteca já estiver rodando, aguarda a mesma requisição.
  if (libraryCalendarPromise && libraryCalendarPromiseSig === signature && !force) {
    await libraryCalendarPromise;
    if (!background || librarySubTab === 'calendar') {
      const updated = readLibraryCalendarCache();
      if (updated?.signature === signature && Array.isArray(updated.items)) {
        renderLibraryCalendar(updated.items, updated.tmdbIds);
      }
      if (status) status.textContent = '';
    }
    return;
  }

  libraryCalendarLoading = true;
  libraryCalendarPromiseSig = signature;
  const runPromise = (async () => {
    const hintedIds = collectHintedCalendarTmdbIds(limited, cached?.tmdbIds);
    const today = new Date();
    today.setHours(0, 0, 0, 0);
    const lookback = new Date(today.getTime() - LIBRARY_CALENDAR_LOOKBACK_DAYS * 86400000);
    const seriesPayload = limited.map((s) => ({
      id: s.id,
      name: s.name,
      tmdbId: Number(hintedIds?.[s.id]) || null,
      imdbId: /^tt\d+$/i.test(s.id) ? s.id : null,
      poster: s.poster || null,
    }));

    let failed = false;
    const items = (await invoke('calendar_episodes', {
      series: seriesPayload,
      from: calendarDayKey(lookback),
      force,
    }).catch((err) => {
      console.error('Failed to load calendar:', err);
      failed = true;
      return [];
    })) || [];

    const tmdbIds = { ...hintedIds };
    for (const it of items) {
      const tid = Number(it?.tmdb_id);
      if (it?.id && tid > 0) tmdbIds[String(it.id)] = tid;
    }

    if (!failed) {
      try {
        localStorage.setItem(LIBRARY_CALENDAR_CACHE_KEY, JSON.stringify({
          signature,
          at: Date.now(),
          tmdbIds,
          items,
          emptyOk: items.length === 0,
        }));
      } catch {}
    }

    if (!background || librarySubTab === 'calendar') {
      if (failed && !items.length) {
        renderLibraryCalendarStateCard(wrap, 'Could not load the calendar now. Try to refresh.');
      } else {
        renderLibraryCalendar(items, tmdbIds);
      }
      if (status) status.textContent = '';
    }
  })().finally(() => {
    if (libraryCalendarPromise === runPromise) {
      libraryCalendarPromise = null;
      libraryCalendarLoading = false;
    }
  });

  libraryCalendarPromise = runPromise;
  await runPromise;
}

function preloadLibraryCalendar() {
  if (!librarySeriesForCalendar().length) return;
  loadLibraryCalendar(false, { background: true }).catch(() => {});
}

function toggleLibraryCalendar() {
  setLibrarySubTab(librarySubTab === 'calendar' ? 'saved' : 'calendar');
}

document.getElementById('btn-library-calendar')?.addEventListener('click', toggleLibraryCalendar);

document.getElementById('btn-library-layout')?.addEventListener('click', () => {
  libraryListMode = !libraryListMode;
  syncLibraryStyleUi();
  renderFilteredLibrary();
  renderFollowingSection();
});

document.getElementById('btn-library-style')?.addEventListener('click', async () => {
  const nextStyle = (appSettings?.library_style || 'mobile') === 'classic' ? 'mobile' : 'classic';
  await persistSettingsPatch({ library_style: nextStyle });
  syncLibraryStyleUi();
  renderFilteredLibrary();
});

async function loadLibraryCloudTab(force = false) {
  const listEl = document.getElementById('library-cloud-list');
  const filtersEl = document.getElementById('library-cloud-filters');
  if (!listEl) return;
  if (!appSettings?.connected?.library) {
    if (filtersEl) filtersEl.innerHTML = '';
    listEl.innerHTML = `\r\n      <div class="library-empty-state">\r\n        <h3 class="library-empty-title">Cloud library disabled</h3>\r\n        <p class="library-empty-msg">Enable Cloud Library and connect Torbox or Premiumize in Settings → Connected services.</p>\r\n        <button type="button" class="btn-accent" data-cloud-open-settings>Open Connected services</button>\r\n      </div>`;
    listEl.querySelector('[data-cloud-open-settings]')?.addEventListener('click', () => {
      setTab('settings');
      selectSettingsSection('connected');
    });
    return;
  }
  if (libraryCloudState.loaded && !force) {
    renderLibraryCloudTab();
    return;
  }
  const reqId = ++libraryCloudState.reqId;
  libraryCloudState.loading = true;
  libraryCloudState.error = '';
  listEl.innerHTML = '<div class="muted" style="padding:18px 4px;">Loading cloud files…</div>';
  try {
    const accounts = await invoke('connected_accounts');
    const providers = ['torbox', 'premiumize'].filter((p) => accounts?.[p]);
    if (!providers.length) {
      if (reqId !== libraryCloudState.reqId) return;
      libraryCloudState.items = [];
      libraryCloudState.loaded = true;
      libraryCloudState.loading = false;
      renderLibraryCloudTab(false);
      return;
    }
    const results = await Promise.allSettled(providers.map((provider) => invoke('connected_files', { provider })));
    if (reqId !== libraryCloudState.reqId) return;
    const items = [];
    results.forEach((res, idx) => {
      const providerId = providers[idx];
      const providerName = providerId === 'torbox' ? 'Torbox' : 'Premiumize';
      if (res.status === 'fulfilled' && Array.isArray(res.value)) {
        for (const file of res.value) {
          items.push({ ...file, providerId, providerName });
        }
      }
    });
    libraryCloudState.items = items;
    libraryCloudState.loaded = true;
  } catch (e) {
    if (reqId === libraryCloudState.reqId) libraryCloudState.error = String(e);
  } finally {
    if (reqId === libraryCloudState.reqId) {
      libraryCloudState.loading = false;
      renderLibraryCloudTab(true);
    }
  }
}

function renderLibraryCloudTab(hasAccounts = true) {
  const listEl = document.getElementById('library-cloud-list');
  const filtersEl = document.getElementById('library-cloud-filters');
  if (!listEl) return;
  if (!hasAccounts) {
    if (filtersEl) filtersEl.innerHTML = '';
    listEl.innerHTML = `\r\n      <div class="library-empty-state">\r\n        <h3 class="library-empty-title">No account connected</h3>\r\n        <p class="library-empty-msg">Connect your Torbox or Premiumize account to browse cloud files.</p>\r\n        <button type="button" class="btn-accent" data-cloud-open-settings>Connect account</button>\r\n      </div>`;
    listEl.querySelector('[data-cloud-open-settings]')?.addEventListener('click', () => {
      setTab('settings');
      selectSettingsSection('connected');
    });
    return;
  }
  const providers = [...new Set(libraryCloudState.items.map((x) => x.providerId))];
  if (filtersEl) {
    filtersEl.innerHTML = [
      { id: 'all', label: 'All providers' },
      ...providers.map((p) => ({ id: p, label: p === 'torbox' ? 'Torbox' : 'Premiumize' })),
    ].map((opt) => `\r\n      <button type="button" class="library-filter-chip ${libraryCloudState.provider === opt.id ? 'active' : ''}" data-cloud-prov="${esc(opt.id)}">${esc(opt.label)}</button>\r\n    `).join('');
    filtersEl.querySelectorAll('[data-cloud-prov]').forEach((btn) => {
      btn.addEventListener('click', () => {
        libraryCloudState.provider = btn.dataset.cloudProv || 'all';
        renderLibraryCloudTab(true);
      });
    });
  }
  const q = (libraryCloudState.query || '').trim().toLowerCase();
  const filtered = libraryCloudState.items.filter((item) => {
    if (libraryCloudState.provider !== 'all' && item.providerId !== libraryCloudState.provider) return false;
    if (q && !String(item.name || '').toLowerCase().includes(q)) return false;
    return true;
  });
  if (!filtered.length) {
    listEl.innerHTML = `\r\n      <div class="library-empty-state">\r\n        <h3 class="library-empty-title">${libraryCloudState.error ? 'Failed to load cloud' : 'No files found'}</h3>\r\n        <p class="library-empty-msg">${esc(libraryCloudState.error || 'No videos available with the current filters.')}</p>\r\n      </div>`;
    return;
  }
  listEl.innerHTML = filtered.map((file, idx) => `\r\n    <div class="cloud-lib-card">\r\n      <div class="cloud-lib-row">\r\n        <div class="cloud-lib-copy">\r\n          <div class="cloud-lib-title">${esc(file.name || 'File')}</div>\r\n          <div class="cloud-lib-sub">${esc(file.providerName)}${file.size ? ` • ${(Number(file.size) / (1024 * 1024 * 1024)).toFixed(2)} GB` : ''}</div>\r\n        </div>\r\n        <button type="button" class="cloud-lib-play" data-cloud-play-idx="${idx}" title="Play">\r\n          <svg viewBox="0 0 24 24" width="18" height="18"><path fill="currentColor" d="M8 5v14l11-7z"/></svg>\r\n        </button>\r\n      </div>\r\n    </div>\r\n  `).join('');
  listEl.querySelectorAll('[data-cloud-play-idx]').forEach((btn) => {
    btn.addEventListener('click', async () => {
      const file = filtered[Number(btn.dataset.cloudPlayIdx)];
      if (!file) return;
      btn.disabled = true;
      try {
        const url = await invoke('connected_play', { file });
        if (appSettings?.external_player_enabled) {
          await invoke('launch_mpv', { url, headers: null, anime: false });
        } else {
          await startInAppPlayback({ url, title: file.name || 'Cloud', providerName: file.providerName, mediaType: 'video', videos: [] });
        }
      } catch (e) {
        showToast(String(e));
      } finally {
        btn.disabled = false;
      }
    });
  });
}

document.getElementById('btn-refresh-cloud-library')?.addEventListener('click', () => loadLibraryCloudTab(true));
document.getElementById('library-cloud-search')?.addEventListener('input', (e) => {
  libraryCloudState.query = e.target.value || '';
  renderLibraryCloudTab(true);
});

['library-filter-q', 'library-filter-type', 'library-filter-watched', 'library-sort', 'library-mdblist-list'].forEach((id) => {
  const el = document.getElementById(id);
  if (!el) return;
  el.addEventListener('input', renderFilteredLibrary);
  el.addEventListener('change', renderFilteredLibrary);
});

['following-filter-q', 'following-filter-role', 'following-sort'].forEach((id) => {
  const el = document.getElementById(id);
  if (!el) return;
  el.addEventListener('input', renderFollowingSection);
  el.addEventListener('change', renderFollowingSection);
});

document.getElementById('btn-refresh-library')?.addEventListener('click', refreshLibrary);

const libraryCollections = document.getElementById('library-collections');
const libraryCollectionsList = document.getElementById('library-collections-list');
const libraryCollectionsStatus = document.getElementById('library-collections-status');
let collectionsRequest = 0;
let collectionCatalogRequest = 0;

libraryCollections?.addEventListener('toggle', () => {
  if (libraryCollections.open) refreshAccountCollections();
  else clearAccountCollections();
});

function clearAccountCollections() {
  collectionsRequest++;
  libraryCollectionsList?.replaceChildren();
  if (libraryCollectionsStatus) libraryCollectionsStatus.textContent = '';
}

async function refreshAccountCollections() {
  clearAccountCollections();
  const request = collectionsRequest;
  libraryCollectionsStatus.textContent = 'Loading collections…';
  try {
    const [collections, addons] = await Promise.all([
      invoke('pull_account_collections'),
      invoke('list_addons'),
    ]);
    if (request !== collectionsRequest) return;

    const enabledAddons = addons.filter((addon) => addon.enabled);
    for (const collection of collections) {
      const section = document.createElement('section');
      const heading = document.createElement('h3');
      heading.textContent = collection.title || 'Collection';
      section.append(heading);
      for (const folder of collection.folders || []) {
        const row = document.createElement('div');
        row.className = 'library-controls-row';
        const label = document.createElement('span');
        label.textContent = folder.title || 'Folder';
        row.append(label);
        const sources = folder.sources?.length ? folder.sources : (folder.catalogSources || []);
        for (const source of sources) {
          if (source.provider && source.provider.toLowerCase() !== 'addon') continue;
          const addon = enabledAddons.find((candidate) => candidate.manifest.id === source.addonId);
          const catalog = addon?.manifest.catalogs?.find(
            (candidate) => candidate.id === source.catalogId && candidate.type === source.type
          );
          if (!catalog) continue;

          const genre = source.genre?.trim();
          const button = document.createElement('button');
          button.className = 'btn-ghost';
          button.textContent = [catalog.name || catalog.id, genre].filter(
            (part) => part && part.toLowerCase() !== 'none'
          ).join(' · ');
          button.addEventListener('click', async () => {
            const catalogRequest = ++collectionCatalogRequest;
            button.disabled = true;
            libraryCollectionsStatus.textContent = 'Loading catalog…';
            try {
              const params = {
                manifestUrl: addon.manifest_url,
                mediaType: catalog.type,
                catalogId: catalog.id,
                genre: genre && genre.toLowerCase() !== 'none' ? genre : null,
              };
              const items = await invoke('load_catalog_page', params);
              if (request !== collectionsRequest || catalogRequest !== collectionCatalogRequest ||
                  !libraryCollections.open || activeTabName() !== 'library') return;
              libraryCollectionsStatus.textContent = items.length ? '' : 'The catalog returned no titles.';
              if (items.length) openFullCatalog({
                title: folder.title || catalog.name,
                addon_name: addon.manifest.name,
                manifest_url: params.manifestUrl,
                media_type: params.mediaType,
                catalog_id: params.catalogId,
                genre: params.genre,
                items,
              });
            } catch {
              if (request === collectionsRequest && catalogRequest === collectionCatalogRequest) {
                libraryCollectionsStatus.textContent = 'Could not open the catalog.';
              }
            } finally {
              button.disabled = false;
            }
          });
          row.append(button);
        }
        if (row.childElementCount === 1) {
          const unavailable = document.createElement('span');
          unavailable.className = 'muted';
          unavailable.textContent = 'No active addon catalog for this folder.';
          row.append(unavailable);
        }
        section.append(row);
      }
      libraryCollectionsList.append(section);
    }
    libraryCollectionsStatus.textContent = collections.length ? '' : 'No collections synced in this profile.';
  } catch {
    if (request === collectionsRequest) {
      libraryCollectionsStatus.textContent = 'Could not load this profile\'s collections.';
    }
  }
}

function renderFollowingSection() {
  const grid = document.getElementById('library-following-grid');
  const heading = document.getElementById('library-following-heading');
  const status = document.getElementById('library-status');
  const followingChip = document.querySelector('[data-library-tab="following"]');
  if (followingChip) {
    followingChip.textContent = followedPeopleList.length ? `Following (${followedPeopleList.length})` : 'Following';
  }
  if (!grid) return;

  const q = (document.getElementById('following-filter-q')?.value || '').trim().toLowerCase();
  const roleF = document.getElementById('following-filter-role')?.value || 'all';
  const sortF = document.getElementById('following-sort')?.value || 'recent';

  let list = [...followedPeopleList];
  if (q) {
    list = list.filter((p) => (p.name || p.id || '').toLowerCase().includes(q) || (p.role || '').toLowerCase().includes(q));
  }
  if (roleF === 'actor') {
    list = list.filter((p) => !p.role || /ator|atriz|acting|elenco/i.test(p.role));
  } else if (roleF === 'crew') {
    list = list.filter((p) => p.role && !/ator|atriz|acting|elenco/i.test(p.role));
  }
  if (sortF === 'name') {
    list.sort((a, b) => (a.name || a.id || '').localeCompare(b.name || b.id || ''));
  }

  if (heading) heading.style.display = list.length ? '' : 'none';
  if (librarySubTab === 'following' && status) {
    status.textContent = `${list.length} people followed`;
  }

  const cardsHtml = list.map((p) => {
    const displayName = p.name || (p.id ? `Actor #${p.id}` : 'Cast');
    const roleLabel = p.role || 'Cast';
    const keyAttr = esc(p.id || p.name);
    return `\r\n      <div class="poster-card following-person-card" data-person-id="${esc(p.id)}" data-person-name="${esc(p.name)}" data-person-photo="${esc(p.photo)}" role="button" tabindex="0" title="${esc(displayName)}">\r\n        <div class="poster-img-wrap">\r\n          ${p.photo ? `<img class="following-person-img" src="${esc(p.photo)}" alt="${esc(displayName)}" loading="lazy" decoding="async" draggable="false" />` : `<div class="following-person-placeholder">${esc(displayName.charAt(0).toUpperCase())}</div>`}\r\n          <button class="following-unfollow-btn" data-unfollow-key="${keyAttr}" type="button" title="Unfollow ${esc(displayName)}" aria-label="Unfollow ${esc(displayName)}">×</button>\r\n        </div>\r\n        <div class="poster-name">${esc(displayName)}</div>\r\n        <div class="poster-sub">${esc(roleLabel)}</div>\r\n      </div>\r\n    `;
  }).join('');

  if (!cardsHtml) {
    grid.className = '';
    grid.innerHTML = '<div class="muted">You do not follow anyone yet. Open a title, click an actor and tap Follow.</div>';
  } else if (libraryListMode) {
    grid.className = 'poster-grid following-poster-grid';
    grid.innerHTML = cardsHtml;
  } else {
    grid.className = 'shelf-row';
    grid.innerHTML = cardsHtml;
    wireHorizontalShelfDrag(grid.parentElement);
  }

  grid.querySelectorAll('[data-unfollow-key]').forEach((btn) => {
    btn.addEventListener('click', (e) => {
      e.stopPropagation();
      const card = btn.closest('.following-person-card');
      const name = card?.dataset.personName || 'Actor';
      toggleFollowPerson({ id: card?.dataset.personId || '', name: card?.dataset.personName || '' });
      showToast(`Unfollowed ${name}.`);
      renderFollowingSection();
    });
  });

  wirePosterInteractions(grid);
  hydrateMissingFollowedPhotos();
}

async function refreshLibrary() {
  if (libraryCollections?.open) refreshAccountCollections();
  const status = document.getElementById('library-status');
  if (librarySubTab === 'saved' && status) {
    status.textContent = 'Syncing library…';
  }
  preloadLibraryCalendar();
  await refreshLibraryState(true);
  renderFilteredLibrary();
  preloadLibraryCalendar();
}

function libraryItemToCard(it) {
  return renderPosterCard({
    id: it.content_id || it.id || '',
    type: it.content_type || it.type || 'movie',
    name: it.name || 'Item',
    poster: it.poster || '',
    banner: it.background || it.poster || '',
    logo: it.logo || '',
    description: it.description || '',
    release_info: it.release_info || '',
    imdb_rating: it.imdb_rating || '',
  });
}

const mobileLibraryFiltersState = {
  section: 'all',
  type: 'all',
  genre: 'all',
  year: 'all',
  watched: 'all',
};

function closeMobileFilterSheet() {
  document.getElementById('mobile-filter-sheet')?.classList.add('hidden');
}

document.getElementById('mobile-filter-sheet')?.addEventListener('click', (e) => {
  if (e.target.id === 'mobile-filter-sheet') closeMobileFilterSheet();
});

function openMobileFilterSheet(title, options, selectedValue, onSelect) {
  const sheet = document.getElementById('mobile-filter-sheet');
  const titleEl = document.getElementById('mobile-filter-sheet-title');
  const optsEl = document.getElementById('mobile-filter-sheet-options');
  if (!sheet || !titleEl || !optsEl) return;
  titleEl.textContent = title;
  optsEl.innerHTML = options.map((opt) => {
    const active = String(opt.value) === String(selectedValue);
    return `\r\n      <button type="button" class="mobile-filter-option ${active ? 'active' : ''}" data-sheet-val="${esc(opt.value)}">\r\n        <span>${esc(opt.label)}</span>\r\n        ${active ? '<span>&#10003;</span>' : ''}\r\n      </button>\r\n    `;
  }).join('');
  optsEl.querySelectorAll('[data-sheet-val]').forEach((btn) => {
    btn.addEventListener('click', () => {
      closeMobileFilterSheet();
      onSelect(btn.dataset.sheetVal);
    });
  });
  sheet.classList.remove('hidden');
}

function renderMobileLibraryFilters(baseItems, source) {
  const host = document.getElementById('library-mobile-filters');
  if (!host) return;
  if (!isLibraryMobileMode() || !baseItems.length) {
    host.innerHTML = '';
    return;
  }

  const sortSelect = document.getElementById('library-sort');
  const mdbSelect = document.getElementById('library-mdblist-list');
  const sortOptions = sortSelect
    ? Array.from(sortSelect.options).map((o) => ({ value: o.value, label: o.textContent }))
    : [{ value: 'recent', label: 'Recently added' }];
  const curSort = sortSelect?.value || 'recent';
  const curSortLabel = sortOptions.find((o) => o.value === curSort)?.label || 'Sort';

  if (!libraryListMode) {
    host.innerHTML = `\r\n      <div class="library-filter-chip-row">\r\n        <button type="button" class="library-filter-chip" data-lib-chip="sort">\r\n          <span>${esc(curSortLabel)}</span>\r\n          <span class="library-filter-chip-caret">&#9662;</span>\r\n        </button>\r\n      </div>\r\n    `;
    host.querySelector('[data-lib-chip="sort"]')?.addEventListener('click', () => {
      openMobileFilterSheet('Sort', sortOptions, curSort, (val) => {
        if (sortSelect) sortSelect.value = val;
        renderFilteredLibrary();
      });
    });
    return;
  }

  const statusCounts = new Map();
  const typeCounts = new Map();
  const genresSet = new Set();
  const yearsSet = new Set();
  for (const it of baseItems) {
    if (source !== 'mdblist' && typeof libraryItemStatus === 'function') {
      const st = libraryItemStatus(it);
      statusCounts.set(st, (statusCounts.get(st) || 0) + 1);
    }
    const t = String(it.content_type || it.type || 'movie').toLowerCase();
    const normT = (t === 'tv' || t === 'show') ? 'series' : t;
    typeCounts.set(normT, (typeCounts.get(normT) || 0) + 1);
    const gs = Array.isArray(it.genres) ? it.genres : [];
    for (const g of gs) {
      const clean = String(g || '').trim();
      if (clean) genresSet.add(clean);
    }
    const yr = String(it.release_info || '').match(/\b(?:19|20)\d{2}\b/)?.[0];
    if (yr) yearsSet.add(yr);
  }

  const statusOptions = (source !== 'mdblist' && typeof LIBRARY_STATUS_DEFS !== 'undefined')
    ? [
        { value: 'all', label: `All sections (${baseItems.length})` },
        ...LIBRARY_STATUS_DEFS
          .filter((def) => (statusCounts.get(def.id) || 0) > 0)
          .map((def) => ({ value: def.id, label: `${def.label} (${statusCounts.get(def.id) || 0})` })),
      ]
    : [];
  if (statusOptions.length && !statusOptions.some((o) => o.value === mobileLibraryFiltersState.section)) {
    mobileLibraryFiltersState.section = 'all';
  }
  const curSectionLabel = mobileLibraryFiltersState.section === 'all'
    ? 'All sections'
    : (LIBRARY_STATUS_DEFS.find((d) => d.id === mobileLibraryFiltersState.section)?.label || 'Section');

  const typeLabelMap = { movie: 'Movies', series: 'Series', other: 'Other' };
  const typeOptions = [
    { value: 'all', label: `All types (${baseItems.length})` },
    ...Array.from(typeCounts.entries()).map(([k, count]) => ({
      value: k,
      label: `${typeLabelMap[k] || k} (${count})`,
    })),
  ];
  if (!typeOptions.some((o) => o.value === mobileLibraryFiltersState.type)) {
    mobileLibraryFiltersState.type = 'all';
  }
  const curTypeLabel = mobileLibraryFiltersState.type === 'all'
    ? 'All types'
    : (typeLabelMap[mobileLibraryFiltersState.type] || mobileLibraryFiltersState.type);

  const genreList = Array.from(genresSet).sort((a, b) => a.localeCompare(b));
  const yearList = Array.from(yearsSet).sort((a, b) => Number(b) - Number(a));
  if (mobileLibraryFiltersState.genre !== 'all' && !genresSet.has(mobileLibraryFiltersState.genre)) {
    mobileLibraryFiltersState.genre = 'all';
  }
  if (mobileLibraryFiltersState.year !== 'all' && !yearsSet.has(mobileLibraryFiltersState.year)) {
    mobileLibraryFiltersState.year = 'all';
  }

  const watchedOptions = [
    { value: 'all', label: 'All' },
    { value: 'watched', label: 'Watched' },
    { value: 'unwatched', label: 'Unwatched' },
  ];
  const curWatchLabel = watchedOptions.find((o) => o.value === mobileLibraryFiltersState.watched)?.label || 'All';

  const hasMdbLists = source === 'mdblist' && mdbSelect && !mdbSelect.classList.contains('hidden');
  const mdbOptions = hasMdbLists
    ? Array.from(mdbSelect.options).map((o) => ({ value: o.value, label: o.textContent }))
    : [];
  const curMdbLabel = hasMdbLists
    ? (mdbOptions.find((o) => o.value === mdbSelect.value)?.label || 'List')
    : '';

  host.innerHTML = `\r\n    <div class="library-filter-chip-row">\r\n      ${hasMdbLists ? `\r\n        <button type="button" class="library-filter-chip active" data-lib-chip="list">\r\n          <span>${esc(curMdbLabel)}</span>\r\n          <span class="library-filter-chip-caret">&#9662;</span>\r\n        </button>\r\n      ` : ''}\r\n      ${!hasMdbLists && statusOptions.length > 1 ? `\r\n        <button type="button" class="library-filter-chip ${mobileLibraryFiltersState.section !== 'all' ? 'active' : ''}" data-lib-chip="section">\r\n          <span>${esc(curSectionLabel)}</span>\r\n          <span class="library-filter-chip-caret">&#9662;</span>\r\n        </button>\r\n      ` : ''}\r\n      <button type="button" class="library-filter-chip ${mobileLibraryFiltersState.type !== 'all' ? 'active' : ''}" data-lib-chip="type">\r\n        <span>${esc(curTypeLabel)}</span>\r\n        <span class="library-filter-chip-caret">&#9662;</span>\r\n      </button>\r\n      <button type="button" class="library-filter-chip" data-lib-chip="sort">\r\n        <span>${esc(curSortLabel)}</span>\r\n        <span class="library-filter-chip-caret">&#9662;</span>\r\n      </button>\r\n    </div>\r\n    <div class="library-filter-chip-row">\r\n      ${genreList.length ? `\r\n        <button type="button" class="library-filter-chip ${mobileLibraryFiltersState.genre !== 'all' ? 'active' : ''}" data-lib-chip="genre">\r\n          <span>Genre: ${esc(mobileLibraryFiltersState.genre === 'all' ? 'All' : mobileLibraryFiltersState.genre)}</span>\r\n          <span class="library-filter-chip-caret">&#9662;</span>\r\n        </button>\r\n      ` : ''}\r\n      ${yearList.length ? `\r\n        <button type="button" class="library-filter-chip ${mobileLibraryFiltersState.year !== 'all' ? 'active' : ''}" data-lib-chip="year">\r\n          <span>Year: ${esc(mobileLibraryFiltersState.year === 'all' ? 'All' : mobileLibraryFiltersState.year)}</span>\r\n          <span class="library-filter-chip-caret">&#9662;</span>\r\n        </button>\r\n      ` : ''}\r\n      <button type="button" class="library-filter-chip ${mobileLibraryFiltersState.watched !== 'all' ? 'active' : ''}" data-lib-chip="watched">\r\n        <span>Watched: ${esc(curWatchLabel)}</span>\r\n        <span class="library-filter-chip-caret">&#9662;</span>\r\n      </button>\r\n    </div>\r\n  `;

  host.querySelector('[data-lib-chip="list"]')?.addEventListener('click', () => {
    openMobileFilterSheet('List', mdbOptions, mdbSelect.value, (val) => {
      mdbSelect.value = val;
      renderFilteredLibrary();
    });
  });
  host.querySelector('[data-lib-chip="section"]')?.addEventListener('click', () => {
    openMobileFilterSheet('Section', statusOptions, mobileLibraryFiltersState.section, (val) => {
      mobileLibraryFiltersState.section = val;
      renderFilteredLibrary();
    });
  });
  host.querySelector('[data-lib-chip="type"]')?.addEventListener('click', () => {
    openMobileFilterSheet('Type', typeOptions, mobileLibraryFiltersState.type, (val) => {
      mobileLibraryFiltersState.type = val;
      renderFilteredLibrary();
    });
  });
  host.querySelector('[data-lib-chip="sort"]')?.addEventListener('click', () => {
    openMobileFilterSheet('Sort', sortOptions, curSort, (val) => {
      if (sortSelect) sortSelect.value = val;
      renderFilteredLibrary();
    });
  });
  host.querySelector('[data-lib-chip="genre"]')?.addEventListener('click', () => {
    const opts = [{ value: 'all', label: 'All' }, ...genreList.map((g) => ({ value: g, label: g }))];
    openMobileFilterSheet('Genre', opts, mobileLibraryFiltersState.genre, (val) => {
      mobileLibraryFiltersState.genre = val;
      renderFilteredLibrary();
    });
  });
  host.querySelector('[data-lib-chip="year"]')?.addEventListener('click', () => {
    const opts = [{ value: 'all', label: 'All' }, ...yearList.map((y) => ({ value: y, label: y }))];
    openMobileFilterSheet('Year', opts, mobileLibraryFiltersState.year, (val) => {
      mobileLibraryFiltersState.year = val;
      renderFilteredLibrary();
    });
  });
  host.querySelector('[data-lib-chip="watched"]')?.addEventListener('click', () => {
    openMobileFilterSheet('Watched', watchedOptions, mobileLibraryFiltersState.watched, (val) => {
      mobileLibraryFiltersState.watched = val;
      renderFilteredLibrary();
    });
  });
}

function renderFilteredLibrary() {
  const status = document.getElementById('library-status');
  const grid = document.getElementById('library-grid');
  if (!grid) return;

  const source = activeLibrarySource();
  const mdbListSelect = document.getElementById('library-mdblist-list');
  if (mdbListSelect) {
    const lists = mdblistLibraryCache.lists || [];
    if (source === 'mdblist' && lists.length) {
      const prev = mdbListSelect.value;
      const opts = [{ key: 'all', name: 'All lists' }, ...lists];
      const nextSig = opts.map((o) => `${o.key}:${o.name}`).join('|');
      if (mdbListSelect.dataset.sig !== nextSig) {
        mdbListSelect.dataset.sig = nextSig;
        mdbListSelect.innerHTML = opts.map((o) => `<option value="${esc(o.key)}">${esc(o.name)}</option>`).join('');
        mdbListSelect.value = opts.some((o) => o.key === prev) ? prev : 'watchlist';
      }
      mdbListSelect.classList.remove('hidden');
    } else {
      mdbListSelect.classList.add('hidden');
    }
  }

  syncLibraryStyleUi();
  const q = (document.getElementById('library-filter-q')?.value || '').trim().toLowerCase();
  const libMobileMode = isLibraryMobileMode();
  const typeF = libMobileMode && libraryListMode
    ? mobileLibraryFiltersState.type
    : (document.getElementById('library-filter-type')?.value || 'all');
  const watchF = libMobileMode && libraryListMode
    ? mobileLibraryFiltersState.watched
    : (document.getElementById('library-filter-watched')?.value || 'all');
  const genreF = libMobileMode && libraryListMode ? mobileLibraryFiltersState.genre : 'all';
  const yearF = libMobileMode && libraryListMode ? mobileLibraryFiltersState.year : 'all';
  const sectionF = libMobileMode && libraryListMode ? mobileLibraryFiltersState.section : 'all';
  const sortF = document.getElementById('library-sort')?.value || 'recent';
  const listF = source === 'mdblist' && mdbListSelect && !mdbListSelect.classList.contains('hidden')
    ? mdbListSelect.value
    : 'all';

  let baseItems = [...libraryRawItems];
  if (listF && listF !== 'all') {
    baseItems = baseItems.filter((it) => it.list_key === listF);
  } else if (source === 'mdblist') {
    const seen = new Set();
    baseItems = baseItems.filter((it) => {
      const k = libKey(it.content_id || it.id, it.content_type || it.type);
      if (seen.has(k)) return false;
      seen.add(k);
      return true;
    });
  }
  renderMobileLibraryFilters(baseItems, source);

  let items = [...baseItems];
  if (q) {
    items = items.filter((it) => (it.name || '').toLowerCase().includes(q));
  }
  if (typeF !== 'all') {
    items = items.filter((it) => {
      const t = String(it.content_type || it.type || 'movie').toLowerCase();
      const norm = (t === 'tv' || t === 'show') ? 'series' : t;
      return norm === typeF;
    });
  }
  if (genreF !== 'all') {
    items = items.filter((it) => Array.isArray(it.genres) && it.genres.some((g) => String(g).trim() === genreF));
  }
  if (yearF !== 'all') {
    items = items.filter((it) => (String(it.release_info || '').match(/\b(?:19|20)\d{2}\b/)?.[0] || '') === yearF);
  }
  if (watchF === 'watched') {
    items = items.filter((it) => watchedSet.has(it.content_id || it.id));
  } else if (watchF === 'unwatched') {
    items = items.filter((it) => !watchedSet.has(it.content_id || it.id));
  }

  if (sortF === 'oldest') {
    items.sort((a, b) => (Number(a.added_at) || 0) - (Number(b.added_at) || 0));
    if (items.every((it) => !it.added_at)) items.reverse();
  } else if (sortF === 'title') {
    items.sort((a, b) => (a.name || '').localeCompare(b.name || ''));
  } else if (sortF === 'title_desc') {
    items.sort((a, b) => (b.name || '').localeCompare(a.name || ''));
  } else if (sortF === 'year') {
    items.sort((a, b) => (parseInt(b.release_info, 10) || 0) - (parseInt(a.release_info, 10) || 0));
  } else {
    if (items.some((it) => Number(it.added_at) > 0)) {
      items.sort((a, b) => (Number(b.added_at) || 0) - (Number(a.added_at) || 0));
    }
  }

  if (librarySubTab === 'saved' && status) {
    status.textContent = `${items.length} item(s) in the library`;
  }

  if (!items.length) {
    grid.className = 'library-shelves';
    const emptyMsg = source === 'mdblist' && mdblistLibraryCache.error
      ? mdblistLibraryCache.error
      : 'No titles found in the library.';
    grid.innerHTML = `\r\n      <div class="library-empty-state">\r\n        <span class="library-empty-icon" aria-hidden="true">\r\n          <svg viewBox="0 0 24 24" width="26" height="26"><path fill="currentColor" d="M4 4h6v6H4zm10 0h6v6h-6zM4 14h6v6H4zm10 0h6v6h-6z"/></svg>\r\n        </span>\r\n        <h3 class="library-empty-title">Nothing here yet</h3>\r\n        <p class="library-empty-msg">${esc(emptyMsg)}</p>\r\n        <button type="button" class="btn-ghost" data-library-retry>Try again</button>\r\n      </div>`;
    grid.querySelector('[data-library-retry]')?.addEventListener('click', (ev) => {
      const btn = ev.currentTarget;
      btn.disabled = true;
      btn.textContent = 'Updating…';
      Promise.resolve(refreshLibrary()).catch(() => {}).finally(() => {
        btn.disabled = false;
        btn.textContent = 'Try again';
      });
    });
    return;
  }

  const containerClass = libraryListMode ? 'poster-grid' : 'shelf-row';
  const previewLimit = libMobileMode && !libraryListMode ? 18 : Infinity;
  grid.className = 'library-shelves';

  // Biblioteca nativa (e Simkl): seções por status, como no NuvioMobile.
  if (source !== 'mdblist' && typeof renderLibraryStatusSections === 'function') {
    grid.innerHTML = renderLibraryStatusSections(items, {
      containerClass,
      previewLimit,
      sortF,
      showViewAll: libMobileMode && !libraryListMode,
      statusFilter: sectionF,
    });
    grid.querySelectorAll('[data-lib-status-viewall]').forEach((btn) => {
      btn.addEventListener('click', () => {
        mobileLibraryFiltersState.section = btn.dataset.libStatusViewall || 'all';
        libraryListMode = true;
        renderFilteredLibrary();
      });
    });
    if (!libraryListMode) wireHorizontalShelfDrag(grid);
    wirePosterInteractions(grid);
    return;
  }

  const buckets = [
    { key: 'movie', title: 'Movies', list: [] },
    { key: 'series', title: 'Series', list: [] },
    { key: 'other', title: 'Other', list: [] },
  ];
  for (const it of items) {
    const t = String(it.content_type || it.type || 'movie').toLowerCase();
    if (t === 'movie') buckets[0].list.push(it);
    else if (t === 'series' || t === 'tv' || t === 'show') buckets[1].list.push(it);
    else buckets[2].list.push(it);
  }
  grid.innerHTML = buckets
    .filter((b) => b.list.length > 0)
    .map((b) => {
      const visibleList = b.list.slice(0, previewLimit);
      const hasViewAll = libMobileMode && !libraryListMode && b.list.length > previewLimit;
      return `\r\n        <section class="library-shelf-section">\r\n          <div class="library-shelf-header">\r\n            <h3 class="library-shelf-title">${esc(b.title)}</h3>\r\n            ${hasViewAll ? `\r\n              <button type="button" class="view-all-pill" data-lib-viewall="${esc(b.key)}" title="View all in grid">\r\n                <svg viewBox="0 0 24 24" width="18" height="18"><path fill="currentColor" d="M8.59 16.59L13.17 12L8.59 7.41L10 6l6 6l-6 6z"/></svg>\r\n              </button>\r\n            ` : ''}\r\n          </div>\r\n          <div class="${containerClass}">${visibleList.map(libraryItemToCard).join('')}</div>\r\n        </section>\r\n      `;
    }).join('');

  grid.querySelectorAll('[data-lib-viewall]').forEach((btn) => {
    btn.addEventListener('click', () => {
      mobileLibraryFiltersState.type = btn.dataset.libViewall || 'all';
      libraryListMode = true;
      renderFilteredLibrary();
    });
  });

  if (!libraryListMode) wireHorizontalShelfDrag(grid);
  wirePosterInteractions(grid);
}

// --- SETTINGS ---
function selectSettingsSection(id, { openMobileDetail = true } = {}) {
  if (!id) return;
  if (id === "connected" || id === "cloud") refreshConnectedAccounts();
  if (id === "system") refreshDiagnostics();
  const sidebarKey = id === 'cloud' ? 'connected' : id;
  document.querySelectorAll('.settings-cat-btn').forEach((b) => {
    b.classList.toggle('active', b.dataset.settingsSec === sidebarKey);
  });
  document.querySelectorAll('.settings-section').forEach((s) => {
    s.classList.toggle('active', s.id === `sec-${id}`);
  });
  if (openMobileDetail) {
    document.querySelector('.settings-layout')?.classList.add('mobile-detail-open');
    mainViewportEl.scrollTo({ top: 0 });
  }
  if (id === 'simkl' && typeof window.refreshMdblistAccountCard === 'function') {
    window.refreshMdblistAccountCard(true);
  }
}

document.querySelectorAll('.settings-cat-btn').forEach((btn) => {
  btn.addEventListener('click', () => {
    if (btn.dataset.settingsSec) selectSettingsSection(btn.dataset.settingsSec);
  });
});

document.getElementById('btn-settings-mobile-back')?.addEventListener('click', () => {
  document.querySelector('.settings-layout')?.classList.remove('mobile-detail-open');
  mainViewportEl.scrollTo({ top: 0 });
});

document.getElementById('settings-search-input').addEventListener('input', (e) => {
  const q = e.target.value.trim().toLowerCase();
  document.querySelectorAll('.settings-cat-btn').forEach((btn) => {
    btn.classList.toggle('hidden', Boolean(q) && !btn.textContent.toLowerCase().includes(q));
  });
  document.querySelectorAll('.settings-cat-group').forEach((group) => {
    const anyVisible = Array.from(group.querySelectorAll('.settings-cat-btn')).some((b) => !b.classList.contains('hidden'));
    group.classList.toggle('hidden', !anyVisible);
  });
});

function updateAccountSettingsUi() {
  document.getElementById('set-account-status').textContent = authState?.signed_in ? 'Connected' : 'Guest (Local)';
  document.getElementById('set-account-email').textContent = authState?.email || '-';
  const active = (authState?.profiles || []).find((p) => p.profile_index === authState?.active_profile_index);
  document.getElementById('set-account-profile').textContent = active?.name || 'Local';
}

function openSettingsProfilePicker() {
  if (authState?.profiles?.length) {
    renderProfilePicker(authState.profiles);
    showView('view-profiles');
  } else {
    showToast('No profile available to switch to.');
  }
}
for (const id of ['btn-switch-profile-screen', 'btn-settings-switch-profile']) {
  document.getElementById(id).addEventListener('click', openSettingsProfilePicker);
}

document.getElementById('btn-sign-out').addEventListener('click', async () => {
  ++simklGeneration;
  simklAccount = {};
  await invoke('sign_out');
  showView('view-auth');
});

function applySettingsToUi(s, patch = null) {
  appSettings = s;
  if (typeof renderDetailLayoutSettings === 'function') renderDetailLayoutSettings();
  if (typeof renderHomeLayoutSettings === 'function') renderHomeLayoutSettings();
  if (!patch || patch.connected || patch.seekr) applyConnectedPreferences(s);
  if (patch?.services) applyServiceForm(s);
  const libSrcSelect = document.getElementById('library-source-select');
  if (libSrcSelect) {
    libSrcSelect.value = activeLibrarySource();
  }
  const progSrcSelect = document.getElementById('progress-source-select');
  if (progSrcSelect) {
    progSrcSelect.value = activeProgressSource();
  }
  if (typeof window.refreshMdblistAccountCard === 'function') {
    window.refreshMdblistAccountCard(false);
  }
  const theme = s.theme || 'white';
  document.body.dataset.theme = theme;
  if (theme === 'custom' && Array.isArray(s.custom_theme_colors)) {
    const c0 = s.custom_theme_colors[0] || '#FFFFFF';
    const c1 = s.custom_theme_colors[1] || '#B8BEC5';
    document.body.style.setProperty('--accent', c0);
    document.body.style.setProperty('--accent-variant', c1);
    document.body.style.setProperty('--focus-ring', c0);
    document.body.style.setProperty('--on-accent', contrastOnHex(c0));
  } else {
    document.body.style.removeProperty('--accent');
    document.body.style.removeProperty('--accent-variant');
    document.body.style.removeProperty('--focus-ring');
    document.body.style.removeProperty('--on-accent');
  }

  document.body.classList.toggle('amoled', !!s.amoled_black);
  document.getElementById('toggle-amoled').checked = !!s.amoled_black;

  const appLangSel = document.getElementById('set-app-language');
  const nextLang = s.app_language === 'en' ? 'en' : 'da';
  if (appLangSel && appLangSel.value !== nextLang) appLangSel.value = nextLang;
  if (window.nuvioI18n && window.nuvioI18n.getLang() !== nextLang) window.nuvioI18n.setLang(nextLang);

  const colors = s.custom_theme_colors || ['#FFFFFF', '#B8BEC5', '#6E7178'];
  document.getElementById('custom-color-0').value = colors[0] || '#FFFFFF';
  document.getElementById('custom-color-1').value = colors[1] || '#B8BEC5';
  document.getElementById('custom-color-2').value = colors[2] || '#6E7178';
  document.getElementById('custom-theme-editor').classList.toggle('hidden', theme !== 'custom');

  // Navigation bar vs sidebar
  const topNavMode = !isAndroidWebView() && s.nav_style === 'top_bar';
  const shellEl = document.getElementById('desktop-shell');
  const topnavEl = document.getElementById('desktop-topnav');
  const sidebarEl = document.getElementById('desktop-sidebar');
  shellEl.classList.toggle('top-nav-mode', topNavMode);
  topnavEl.dataset.mode = s.nav_mode || 'adaptive';
  topnavEl.classList.toggle('hidden', !topNavMode);
  sidebarEl.classList.toggle('hidden', topNavMode);
  sidebarEl.classList.toggle('nav-expanded', s.nav_mode === 'expanded');
  sidebarEl.classList.toggle('nav-compact', s.nav_mode === 'compact');

  document.getElementById('set-nav-style').value = s.nav_style || 'sidebar';
  document.getElementById('set-nav-mode').value = s.nav_mode || 'adaptive';
  const libStyleEl = document.getElementById('set-library-style');
  if (libStyleEl) libStyleEl.value = s.library_style || 'mobile';
  syncLibraryStyleUi();
  syncLiveTvVisibility(s.live_tv_enabled);
  document.getElementById('set-show-hero').checked = s.show_hero !== false;
  document.getElementById('set-hover-preview').checked = s.hover_preview_enabled !== false;
  document.getElementById('set-blur-episodes').checked = !!s.blur_unwatched_episodes;
  document.getElementById('set-show-addon-logo').checked = s.show_addon_logo !== false;
  document.getElementById('set-show-size-badge').checked = s.show_file_size_badge !== false;
  syncCwStyleOptions(s.cw_style || 'card');
  document.getElementById('set-detail-bg-mode').value = s.detail_bg_mode || 'cinematic';
  document.getElementById('set-streams-bg-mode').value = s.streams_bg_mode || 'cover';
  const dnsProv = document.getElementById('set-dns-provider');
  const dnsCustom = document.getElementById('set-dns-custom');
  const dnsCustomRow = document.getElementById('dns-custom-row');
  if (dnsProv) dnsProv.value = s.dns_provider || 'cloudflare';
  if (dnsCustom) dnsCustom.value = s.dns_custom || '';
  if (dnsCustomRow) dnsCustomRow.hidden = (dnsProv?.value || 'cloudflare') !== 'custom';

  if (!patch || patch.playback) applyPlaybackForm(s);
  if (!patch || patch.services) applyServiceForm(s);
  syncDiscord();
  renderThemeSwatches(theme);
}

function applyPlaybackForm(s) {
  document.getElementById('set-external-player').checked = !!s.external_player_enabled;
  document.getElementById('set-pause-overlay').checked = s.pause_overlay_enabled !== false;
  document.getElementById('set-next-ep').checked = s.next_episode_enabled !== false;
  document.getElementById('set-hold-speed').checked = s.hold_to_speed_enabled !== false;
  document.getElementById('set-hold-speed-val').value = String(s.hold_to_speed_value || 2);
  setLangSelect('set-pref-audio', s.preferred_audio_lang || '');
  setLangSelect('set-pref-sub', s.preferred_sub_lang || '');
  setLangSelect('set-secondary-audio', s.secondary_preferred_audio_lang || '');
  setLangSelect('set-secondary-sub', s.secondary_preferred_sub_lang || '');
  const autoSubEl = document.getElementById('set-auto-sub');
  if (autoSubEl) {
    autoSubEl.checked = s.auto_subtitle_select !== false;
    autoSubEl.disabled = document.getElementById('set-pref-sub').value === 'none';
  }
  const subSdhEl = document.getElementById('set-sub-sdh');
  if (subSdhEl) subSdhEl.checked = Boolean(s.subtitle_strip_sdh);
  const nightModeEl = document.getElementById('set-night-mode');
  if (nightModeEl) nightModeEl.value = s.night_mode || '';
  document.getElementById('set-mpv-path').value = s.mpv_path || '';
  document.querySelectorAll('[data-playback]').forEach(el => {
    const value = s.playback[el.dataset.playback];
    if (el.type === 'checkbox') el.checked = value;
    else el.value = value;
  });
  loadGpuAdapterOptions().then(() => {
    const gpuSel = document.getElementById('set-gpu-adapter');
    if (gpuSel) gpuSel.value = s.playback?.gpu_adapter || '';
  });

  const reuseLastEl = document.getElementById('set-reuse-last-stream');
  if (reuseLastEl) reuseLastEl.checked = Boolean(s.reuse_last_stream);
  const cacheHoursEl = document.getElementById('set-last-stream-cache');
  if (cacheHoursEl) cacheHoursEl.value = String(s.last_stream_cache_hours || 24);
  const autoSelectEl = document.getElementById('set-auto-select-stream');
  if (autoSelectEl) autoSelectEl.checked = Boolean(s.auto_select_stream);
  const selectRegexEl = document.getElementById('set-stream-select-regex');
  if (selectRegexEl) selectRegexEl.value = s.stream_select_regex || DEFAULT_STREAM_SELECT_REGEX;
  const fallbackEl = document.getElementById('set-fallback-next-source');
  if (fallbackEl) fallbackEl.checked = s.fallback_next_source !== false;
  const fallbackCountEl = document.getElementById('set-fallback-source-count');
  if (fallbackCountEl) fallbackCountEl.value = String(s.fallback_source_count ?? 2);
  const startTimeoutEl = document.getElementById('set-source-start-timeout');
  if (startTimeoutEl) startTimeoutEl.value = String(s.source_start_timeout_secs || 20);

  document.getElementById('set-skip-enabled').checked = s.skip_intro_enabled !== false;
  document.getElementById('set-autoskip-intro').checked = !!s.auto_skip_intro;
  document.getElementById('set-autoskip-recap').checked = !!s.auto_skip_recap;
  document.getElementById('set-autoskip-outro').checked = !!s.auto_skip_outro;
  document.getElementById('set-aniskip').checked = s.aniskip_enabled !== false;
  document.getElementById('set-introdb-url').value = s.introdb_url || '';
  document.getElementById('set-introdb-key').value = s.introdb_api_key || '';

  const subSt = s.subtitle_style || DEFAULT_SUBTITLE_STYLE;
  document.getElementById('set-sub-size').value = subSt.fontSizeSp ?? 20;
  document.getElementById('set-sub-bold').checked = !!subSt.bold;
  document.getElementById('set-sub-outline').checked = subSt.outlineEnabled !== false;
  document.getElementById('set-sub-shadow').checked = subSt.shadowEnabled !== false;
}

function applyServiceForm(s) {
  document.getElementById('set-tmdb-key').value = s.tmdb_api_key || '';
  document.querySelectorAll('[data-service]').forEach(el => {
    const value = s.services[el.dataset.service];
    if (el.type === 'checkbox') el.checked = value;
    else el.value = value;
  });
  document.querySelectorAll('[data-provider]').forEach(el => {
    el.checked = s.services.providers.includes(el.dataset.provider);
  });
}

let pendingSettingsSave = Promise.resolve();
function persistSettingsPatch(patch, expectedProfile = null) {
  expectedProfile ??= 'config/' + (authState?.user_id || 'guest') + '/' + (authState?.active_profile_index || 1);
  const saved = pendingSettingsSave.then(async () => {
    const settings = await invoke('load_settings');
    Object.assign(settings, patch);
    await invoke('save_settings', { settings, expectedProfile });
    applySettingsToUi(settings, patch);
    return settings;
  });
  pendingSettingsSave = saved.catch(() => {});
  return saved;
}

// --- Formato dos cards de "Continuar Assistindo" ---
const CW_STYLE_OPTIONS = ['card', 'wide', 'poster'];

function syncCwStyleOptions(style) {
  const active = CW_STYLE_OPTIONS.includes(style) ? style : 'card';
  document.querySelectorAll('[data-cw-style]').forEach((btn) => {
    const isActive = btn.dataset.cwStyle === active;
    btn.classList.toggle('active', isActive);
    btn.setAttribute('aria-pressed', isActive ? 'true' : 'false');
  });
}

document.querySelectorAll('[data-cw-style]').forEach((btn) => {
  btn.addEventListener('click', async () => {
    const style = btn.dataset.cwStyle;
    if (!CW_STYLE_OPTIONS.includes(style)) return;
    syncCwStyleOptions(style);
    renderContinueWatchingRow();
    await persistSettingsPatch({ cw_style: style });
  });
});

document.getElementById('toggle-amoled').addEventListener('change', (e) => {
  persistSettingsPatch({ amoled_black: e.target.checked });
});

document.getElementById('set-app-language')?.addEventListener('change', (e) => {
  const raw = e.target.value;
  const lang = raw === 'en' ? 'en' : 'da';
  if (window.nuvioI18n) window.nuvioI18n.setLang(lang);
  persistSettingsPatch({ app_language: lang });
});

document.getElementById('btn-auth-lang')?.addEventListener('click', () => {
  const cur = window.nuvioI18n?.getLang() || 'da';
  const next = cur === 'en' ? 'da' : 'en';
  if (window.nuvioI18n) window.nuvioI18n.setLang(next);
  if (authState?.signed_in || authState?.is_guest) {
    persistSettingsPatch({ app_language: next }).catch(() => {});
  }
});

function renderThemeSwatches(currentTheme) {
  const wrap = document.getElementById('theme-swatches');
  wrap.innerHTML = THEMES.map((t) => `\r\n    <button type="button" class="nv-row nv-theme-row ${t.id === currentTheme ? 'active' : ''}" data-theme-id="${t.id}">\r\n      <span class="nv-theme-dot" style="background:${t.color};"></span>\r\n      <span class="nv-copy"><span class="nv-title">${t.label}</span></span>\r\n      <span class="nv-theme-check">${t.id === currentTheme ? '✓' : ''}</span>\r\n    </button>\r\n  `).join('');
  wrap.querySelectorAll('[data-theme-id]').forEach((btn) => {
    btn.addEventListener('click', () => persistSettingsPatch({ theme: btn.dataset.themeId }));
  });
}

document.getElementById('btn-apply-custom-theme').addEventListener('click', () => {
  persistSettingsPatch({
    theme: 'custom',
    custom_theme_colors: [
      document.getElementById('custom-color-0').value,
      document.getElementById('custom-color-1').value,
      document.getElementById('custom-color-2').value,
    ],
  });
  showToast('Custom theme applied.');
});

function syncLiveTvVisibility(enabled) {
  const show = enabled !== false;
  document.body.classList.toggle('hide-live-tv', !show);
  const toggle = document.getElementById('set-live-tv-enabled');
  if (toggle) toggle.checked = show;
  if (!show && activeTabName() === 'live') {
    setTab('home', { resetHistory: true });
  }
}

[
  ['set-nav-style', 'nav_style', 'value'],
  ['set-nav-mode', 'nav_mode', 'value'],
  ['set-library-style', 'library_style', 'value'],
  ['set-live-tv-enabled', 'live_tv_enabled', 'checked'],
  ['set-show-hero', 'show_hero', 'checked'],
  ['set-hover-preview', 'hover_preview_enabled', 'checked'],
  ['set-blur-episodes', 'blur_unwatched_episodes', 'checked'],
  ['set-show-addon-logo', 'show_addon_logo', 'checked'],
  ['set-show-size-badge', 'show_file_size_badge', 'checked'],
  ['set-detail-bg-mode', 'detail_bg_mode', 'value'],
  ['set-streams-bg-mode', 'streams_bg_mode', 'value'],
].forEach(([elId, key, prop]) => {
  document.getElementById(elId)?.addEventListener('change', async (e) => {
    if (key === 'live_tv_enabled') syncLiveTvVisibility(e.target.checked);
    await persistSettingsPatch({ [key]: e.target[prop] });
    if (key === 'show_hero') renderHero();
    if (key === 'blur_unwatched_episodes') renderContinueWatchingRow();
    if (key === 'library_style') {
      syncLibraryStyleUi();
      renderFilteredLibrary();
    }
  });
});

document.getElementById('btn-save-settings').addEventListener('click', async () => {
  await persistSettingsPatch({
    external_player_enabled: document.getElementById('set-external-player').checked,
    pause_overlay_enabled: document.getElementById('set-pause-overlay').checked,
    next_episode_enabled: document.getElementById('set-next-ep').checked,
    hold_to_speed_enabled: document.getElementById('set-hold-speed').checked,
    hold_to_speed_value: Number(document.getElementById('set-hold-speed-val').value) || 2.0,
    preferred_audio_lang: langValueForBackend(document.getElementById('set-pref-audio').value),
    preferred_sub_lang: langValueForBackend(document.getElementById('set-pref-sub').value),
    secondary_preferred_audio_lang: langValueForBackend(document.getElementById('set-secondary-audio').value),
    secondary_preferred_sub_lang: langValueForBackend(document.getElementById('set-secondary-sub').value),
    auto_subtitle_select: document.getElementById('set-auto-sub').checked,
    subtitle_strip_sdh: document.getElementById('set-sub-sdh').checked,
    night_mode: document.getElementById('set-night-mode').value,
    reuse_last_stream: document.getElementById('set-reuse-last-stream').checked,
    last_stream_cache_hours: Number(document.getElementById('set-last-stream-cache').value) || 24,
    auto_select_stream: document.getElementById('set-auto-select-stream').checked,
    stream_select_regex: document.getElementById('set-stream-select-regex').value.trim() || DEFAULT_STREAM_SELECT_REGEX,
    fallback_next_source: document.getElementById('set-fallback-next-source').checked,
    fallback_source_count: Number(document.getElementById('set-fallback-source-count').value) || 0,
    source_start_timeout_secs: Number(document.getElementById('set-source-start-timeout').value) || 20,
    playback: {
      ...Object.fromEntries(Array.from(document.querySelectorAll('[data-playback]'), el =>
        [el.dataset.playback, el.type === 'checkbox' ? el.checked : el.value])),
      gpu_adapter: document.getElementById('set-gpu-adapter')?.value || '',
    },
    mpv_path: document.getElementById('set-mpv-path').value.trim(),
    skip_intro_enabled: document.getElementById('set-skip-enabled').checked,
    auto_skip_intro: document.getElementById('set-autoskip-intro').checked,
    auto_skip_recap: document.getElementById('set-autoskip-recap').checked,
    auto_skip_outro: document.getElementById('set-autoskip-outro').checked,
    aniskip_enabled: document.getElementById('set-aniskip').checked,
    introdb_url: document.getElementById('set-introdb-url').value.trim(),
    introdb_api_key: document.getElementById('set-introdb-key').value.trim(),
    subtitle_style: {
      ...(appSettings?.subtitle_style || DEFAULT_SUBTITLE_STYLE),
      fontSizeSp: Number(document.getElementById('set-sub-size').value) || 20,
      bold: document.getElementById('set-sub-bold').checked,
      outlineEnabled: document.getElementById('set-sub-outline').checked,
      shadowEnabled: document.getElementById('set-sub-shadow').checked,
    },
  });
  document.getElementById('settings-status').textContent = 'Saved!';
  showToast('Playback settings saved.');
});

// "Nenhuma" já significa sem legenda: desliga e trava a seleção automática.
document.getElementById('set-pref-sub').addEventListener('change', (e) => {
  const autoEl = document.getElementById('set-auto-sub');
  const none = e.target.value === 'none';
  autoEl.disabled = none;
  if (none) autoEl.checked = false;
});

// Preenche um select de idioma aceitando valores antigos que não estão na lista.
function setLangSelect(id, value) {
  const el = document.getElementById(id);
  if (!el) return;
  const val = String(value || '');
  if (val && !Array.from(el.options).some((option) => option.value === val)) {
    const option = document.createElement('option');
    option.value = val;
    option.textContent = val;
    el.appendChild(option);
  }
  el.value = val;
}

// Opções sentinela do mobile não são códigos de idioma: traduz antes de salvar.
function langValueForBackend(value) {
  const raw = String(value || '').trim();
  if (raw === 'device') return (navigator.language || 'pt-BR').toLowerCase();
  if (raw === 'original' || raw === 'forced' || raw === 'none') return '';
  return raw;
}

function readServicesFromForm() {
  const services = { ...(appSettings?.services || {}) };
  document.querySelectorAll('[data-service]').forEach((el) => {
    services[el.dataset.service] = el.type === 'checkbox' ? el.checked : el.value.trim();
  });
  services.providers = Array.from(document.querySelectorAll('[data-provider]:checked'), (el) => el.dataset.provider);
  return services;
}

const DISCORD_SERVICE_KEYS = new Set([
  'discord_enabled',
  'discord_style',
  'discord_scope',
  'portrait',
  'episode_image',
  'episode_name',
]);

document.querySelectorAll('[data-service]').forEach((el) => {
  if (!DISCORD_SERVICE_KEYS.has(el.dataset.service)) return;
  el.addEventListener('change', async () => {
    // O mesmo ajuste aparece em mais de uma tela (ex.: Discord Rich Presence em Avançado e em Discord).
    // Espelha o valor antes de ler o formulário, senão readServicesFromForm pega o campo duplicado antigo.
    document.querySelectorAll(`[data-service="${el.dataset.service}"]`).forEach((peer) => {
      if (peer === el) return;
      if (peer.type === 'checkbox') peer.checked = el.checked;
      else peer.value = el.value;
    });
    const services = readServicesFromForm();
    try {
      await persistSettingsPatch({ services });
      sentPresence = 'null';
      await syncDiscord(true);
      if (el.dataset.service === 'discord_enabled') {
        showToast(services.discord_enabled ? 'Discord Rich Presence enabled.' : 'Discord Rich Presence disabled.');
      }
    } catch {
      showToast('Could not save the Discord option.');
    }
  });
});

// Integrações (TMDB/MDBList) salvam sozinhas ao mudar, para não perder a opção ao fechar o app.
async function persistServiceForm() {
  const services = readServicesFromForm();
  const tmdbKey = document.getElementById('set-tmdb-key')?.value.trim() || '';
  const status = document.getElementById('services-status');
  try {
    await persistSettingsPatch({ tmdb_api_key: tmdbKey, services });
    if (status) status.textContent = 'Saved!';
    heroRatings.clear();
    renderHero();
  } catch {
    showToast('Could not save integrations.');
  }
}

document.querySelectorAll('[data-service]').forEach((el) => {
  if (DISCORD_SERVICE_KEYS.has(el.dataset.service)) return;
  el.addEventListener('change', persistServiceForm);
});
document.querySelectorAll('[data-provider]').forEach((el) => {
  el.addEventListener('change', persistServiceForm);
});
document.getElementById('set-tmdb-key')?.addEventListener('change', persistServiceForm);


document.getElementById('set-dns-provider')?.addEventListener('change', async (e) => {
  const provider = e.target.value || 'cloudflare';
  const customRow = document.getElementById('dns-custom-row');
  if (customRow) customRow.hidden = provider !== 'custom';
  await persistSettingsPatch({
    dns_provider: provider,
    dns_custom: document.getElementById('set-dns-custom')?.value.trim() || '',
  });
  showToast(`DNS changed to ${provider.toUpperCase()}.`);
});

document.getElementById('btn-save-dns')?.addEventListener('click', async () => {
  const status = document.getElementById('dns-status');
  const provider = document.getElementById('set-dns-provider')?.value || 'custom';
  const custom = document.getElementById('set-dns-custom')?.value.trim() || '';
  await persistSettingsPatch({ dns_provider: provider, dns_custom: custom });
  if (status) status.textContent = 'DNS saved!';
});

document.getElementById('btn-clear-cw-cache')?.addEventListener('click', async () => {
  await invoke('clear_continue_watching_cache');
  const cs = document.getElementById('cache-status');
  if (cs) cs.textContent = 'Cache cleared.';
  refreshContinueWatching();
});

// --- ADDONS MANAGER ---
function toConfigureUrl(manifestUrl) {
  return String(manifestUrl || '').replace(/\/manifest\.json(?:\?.*)?$/i, '/configure');
}

function renderAddonSummary(manifest) {
  const resources = (manifest.resources || []).map((r) => r.name).join(', ');
  const types = (manifest.types || []).map((t) => t.charAt(0).toUpperCase() + t.slice(1)).join(' / ');
  const parts = [types, resources].filter(Boolean);
  if (manifest.behavior_hints?.p2p) parts.push('P2P');
  return parts.join(' • ');
}

function renderAddonsList(list) {
  initDiscoverFromAddons(list);
  homeCatalogRegistry = buildHomeCatalogRegistry(list);
  document.getElementById('addons-stat-total').textContent = String(list.length);
  document.getElementById('addons-stat-active').textContent = String(list.filter((a) => a.enabled).length);
  document.getElementById('addons-stat-catalogs').textContent = String(
    list.filter((a) => a.enabled).reduce((acc, a) => acc + (a.manifest.catalogs?.length || 0), 0),
  );

  const root = document.getElementById('addons-list');
  const statusEl = document.getElementById('addon-status');

  root.innerHTML = list.map((a, index) => {
    const m = a.manifest;
    const hints = m.behavior_hints || {};
    const configurable = !!(hints.configurable || hints.configuration_required);
    const configUrl = toConfigureUrl(a.manifest_url);
    const logoUrl = m.logo_url || '';
    const iconHtml = logoUrl
      ? `<img src="${esc(logoUrl)}" alt="" decoding="async" draggable="false" onerror="this.style.display='none';this.parentElement.classList.add('is-fallback');this.nextElementSibling.style.display='flex';" /><span style="display:none;align-items:center;justify-content:center;">${ADDON_PUZZLE_SVG}</span>`
      : ADDON_PUZZLE_SVG;

    return `\r\n      <div class="nv-row nv-addon-row ${a.enabled ? '' : 'is-disabled'}">\r\n        <span class="addon-icon-badge ${logoUrl ? '' : 'is-fallback'}" title="${esc(a.manifest_url)}">${iconHtml}</span>\r\n        <span class="nv-copy">\r\n          <span class="nv-addon-title">\r\n            <strong class="nv-addon-name">${esc(m.name)}</strong>\r\n            <span class="addon-version">v${esc(m.version)}</span>\r\n          </span>\r\n          ${m.description ? `<span class="nv-desc">${esc(m.description)}</span>` : ''}\r\n          <span class="addon-badges-row">\r\n            <span class="addon-info-badge ${a.enabled ? 'ok' : ''}">${a.enabled ? 'Active' : 'Disabled'}</span>\r\n            <span class="addon-info-badge">${(m.resources || []).length} resource(s)</span>\r\n            <span class="addon-info-badge">${(m.catalogs || []).length} catalog(s)</span>\r\n            ${configurable ? '<span class="addon-info-badge">Configurable</span>' : ''}\r\n            ${hints.p2p ? '<span class="addon-info-badge">P2P</span>' : ''}\r\n          </span>\r\n          <span class="nv-addon-footer">\r\n            <span class="addon-meta-summary">${esc(renderAddonSummary(m))}</span>\r\n            <span class="addon-actions-row">\r\n              <button class="addon-icon-btn" data-move-addon="${esc(a.manifest_url)}" data-delta="-1" title="Move up" ${index === 0 ? 'disabled' : ''}>${SVG_UP}</button>\r\n              <button class="addon-icon-btn" data-move-addon="${esc(a.manifest_url)}" data-delta="1" title="Move down" ${index === list.length - 1 ? 'disabled' : ''}>${SVG_DOWN}</button>\r\n              <button class="addon-icon-btn primary" data-refresh-addon="${esc(a.manifest_url)}" title="Update manifest">${SVG_REFRESH}</button>\r\n              ${configurable ? `<button class="addon-icon-btn" data-config-addon="${esc(configUrl)}" title="Configure addon">${SVG_CONFIG}</button>` : ''}\r\n              <button class="addon-icon-btn danger" data-del-addon="${esc(a.manifest_url)}" data-addon-name="${esc(m.name)}" title="Remove addon">${SVG_DELETE}</button>\r\n            </span>\r\n          </span>\r\n        </span>\r\n        <label class="nuvio-switch" title="${a.enabled ? 'Desativar addon' : 'Ativar addon'}">\r\n          <input type="checkbox" data-toggle-addon="${esc(a.manifest_url)}" ${a.enabled ? 'checked' : ''} />\r\n          <span class="nuvio-switch-track"></span>\r\n        </label>\r\n      </div>\r\n    `;
  }).join('') || '<div class="nv-note">No addons installed.</div>';

  root.querySelectorAll('[data-toggle-addon]').forEach((input) => {
    input.addEventListener('change', async () => {
      try {
        const updated = await invoke('toggle_addon', { manifestUrl: input.dataset.toggleAddon, enabled: input.checked });
        renderAddonsList(updated);
        refreshHomeProgressive(true);
      } catch (e) {
        statusEl.textContent = String(e);
      }
    });
  });

  root.querySelectorAll('[data-move-addon]').forEach((btn) => {
    btn.addEventListener('click', async () => {
      try {
        const updated = await invoke('move_addon', { manifestUrl: btn.dataset.moveAddon, delta: Number(btn.dataset.delta) });
        renderAddonsList(updated);
        refreshHomeProgressive(true);
      } catch (e) {
        statusEl.textContent = String(e);
      }
    });
  });

  root.querySelectorAll('[data-refresh-addon]').forEach((btn) => {
    btn.addEventListener('click', async () => {
      statusEl.textContent = 'Updating manifest…';
      try {
        const updated = await invoke('refresh_addon', { manifestUrl: btn.dataset.refreshAddon });
        statusEl.textContent = 'Addon updated.';
        renderAddonsList(updated);
        refreshHomeProgressive(true);
      } catch (e) {
        statusEl.textContent = String(e);
      }
    });
  });

  root.querySelectorAll('[data-config-addon]').forEach((btn) => {
    btn.addEventListener('click', () => {
      invoke('open_external_url', { url: btn.dataset.configAddon }).catch((e) => { statusEl.textContent = String(e); });
    });
  });

  root.querySelectorAll('[data-del-addon]').forEach((btn) => {
    btn.addEventListener('click', async () => {
      const ok = await confirmDialog('Remove Addon', `Do you want to remove "${btn.dataset.addonName}"?`);
      if (!ok) return;
      const updated = await invoke('remove_addon', { manifestUrl: btn.dataset.delAddon });
      renderAddonsList(updated);
      refreshHomeProgressive(true);
      showToast('Addon removed.');
    });
  });

  renderHomeLayoutSettings();
}

async function refreshAddons() {
  const list = await invoke('list_addons');
  renderAddonsList(list);
}

// --- HOME LAYOUT (Ajustes → Layout → Home layout) ---
// Paridade com NuvioMobile: ordem das linhas, linhas ocultas e catálogo do hero.
let homeCatalogRegistry = [];

const HOME_ICON_UP = '<svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><path fill="currentColor" d="M12 5l6 7h-4v7h-4v-7H6z"/></svg>';
const HOME_ICON_DOWN = '<svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><path fill="currentColor" d="M12 19l-6-7h4V5h4v7h4z"/></svg>';
const HOME_ICON_EYE = '<svg viewBox="0 0 24 24" width="17" height="17" aria-hidden="true"><path fill="currentColor" d="M12 5c-5 0-9 4.5-10 7 1 2.5 5 7 10 7s9-4.5 10-7c-1-2.5-5-7-10-7m0 11a4 4 0 1 1 0-8 4 4 0 0 1 0 8m0-2a2 2 0 1 0 0-4 2 2 0 0 0 0 4"/></svg>';
const HOME_ICON_EYE_OFF = '<svg viewBox="0 0 24 24" width="17" height="17" aria-hidden="true"><path fill="currentColor" d="M2 4.3 3.3 3 21 20.7 19.7 22l-2.6-2.6A11 11 0 0 1 12 20C7 20 3 15.5 2 13a12 12 0 0 1 4.2-5.1zM12 6c5 0 9 4.4 10 6.9a12 12 0 0 1-3 3.9L15.6 13a4 4 0 0 0-5.1-5.1L8.5 6.4A11 11 0 0 1 12 6"/></svg>';

function buildHomeCatalogRegistry(list) {
  const out = [];
  for (const addon of list || []) {
    if (!addon.enabled || !addon.manifest) continue;
    for (const cat of addon.manifest.catalogs || []) {
      if ((cat.extra || []).some((e) => e.name === 'search' && e.is_required)) continue;
      const key = `${addon.manifest.id}:${cat.type}:${cat.id}`;
      if (out.some((entry) => entry.key === key)) continue;
      out.push({
        key,
        title: cat.name || cat.id,
        type: cat.type,
        addonName: addon.manifest.name || '',
      });
    }
  }
  return out;
}

function homeLayoutSettings() {
  const s = appSettings || {};
  const known = new Set(homeCatalogRegistry.map((entry) => entry.key));
  const rawOrder = Array.isArray(s.home_section_order) ? s.home_section_order : [];
  const order = rawOrder.filter((key) => known.has(key));
  for (const entry of homeCatalogRegistry) {
    if (!order.includes(entry.key)) order.push(entry.key);
  }
  const hidden = (Array.isArray(s.home_hidden_sections) ? s.home_hidden_sections : [])
    .filter((key) => known.has(key));
  const heroRaw = s.home_hero_source || 'auto';
  const hero = heroRaw !== 'auto' && known.has(heroRaw) && !hidden.includes(heroRaw) ? heroRaw : 'auto';
  return { order, hidden, hero };
}

function saveHomeLayoutPatch(patch) {
  return persistSettingsPatch(patch).then(() => {
    const status = document.getElementById('home-sections-status');
    if (status) status.textContent = 'Saved.';
    // A ordem/visibilidade mudou: recarrega as linhas para refletir na Home.
    heroItems = [];
    heroIdx = 0;
    return refreshHomeProgressive(true);
  }).catch((error) => {
    const status = document.getElementById('home-sections-status');
    if (status) status.textContent = String(error);
  });
}

function moveHomeSection(key, direction) {
  const { order } = homeLayoutSettings();
  const index = order.indexOf(key);
  if (index < 0) return;
  const target = direction === 'up' ? index - 1 : index + 1;
  if (target < 0 || target >= order.length) return;
  const next = [...order];
  [next[index], next[target]] = [next[target], next[index]];
  saveHomeLayoutPatch({ home_section_order: next }).then(renderHomeLayoutSettings);
}

function toggleHomeSection(key) {
  const { hidden } = homeLayoutSettings();
  const next = hidden.includes(key) ? hidden.filter((item) => item !== key) : [...hidden, key];
  saveHomeLayoutPatch({ home_hidden_sections: next }).then(renderHomeLayoutSettings);
}

function renderHomeLayoutSettings() {
  const list = document.getElementById('home-sections-list');
  const heroSelect = document.getElementById('set-home-hero-source');
  if (!list || !heroSelect) return;
  const { order, hidden, hero } = homeLayoutSettings();
  const defs = new Map(homeCatalogRegistry.map((entry) => [entry.key, entry]));

  const heroOptions = ['<option value="auto">Automatic (first track)</option>'];
  for (const key of order) {
    const def = defs.get(key);
    if (!def || hidden.includes(key)) continue;
    heroOptions.push(`<option value="${esc(key)}">${esc(def.title)} • ${esc(def.addonName)}</option>`);
  }
  heroSelect.innerHTML = heroOptions.join('');
  heroSelect.value = hero;

  if (!order.length) {
    list.innerHTML = '<div class="nv-note">No catalog found. Install or enable an addon in Settings → Addons.</div>';
    return;
  }

  list.innerHTML = order.map((key, index) => {
    const def = defs.get(key) || { title: key, addonName: '' };
    const isHidden = hidden.includes(key);
    return `\r\n      <div class="nv-order-row${isHidden ? ' is-off' : ''}" data-home-section="${esc(key)}">\r\n        <span class="nv-order-index">${index + 1}</span>\r\n        <span class="nv-copy">\r\n          <span class="nv-title">${esc(def.title)}</span>\r\n          <span class="nv-desc">${esc(def.addonName)}${hero === key ? ' • hero' : ''}</span>\r\n        </span>\r\n        <span class="nv-order-actions">\r\n          <button type="button" data-order-move="up" title="Move up" aria-label="Move up" ${index === 0 ? 'disabled' : ''}>${HOME_ICON_UP}</button>\r\n          <button type="button" data-order-move="down" title="Move down" aria-label="Move down" ${index === order.length - 1 ? 'disabled' : ''}>${HOME_ICON_DOWN}</button>\r\n          <button type="button" data-order-toggle class="nv-order-eye${isHidden ? '' : ' is-on'}" aria-pressed="${isHidden ? 'false' : 'true'}" title="${isHidden ? 'Show row' : 'Hide row'}">${isHidden ? HOME_ICON_EYE_OFF : HOME_ICON_EYE}</button>\r\n        </span>\r\n      </div>\r\n    `;
  }).join('');

  list.querySelectorAll('[data-home-section]').forEach((row) => {
    const key = row.dataset.homeSection;
    row.querySelector('[data-order-move="up"]')?.addEventListener('click', () => moveHomeSection(key, 'up'));
    row.querySelector('[data-order-move="down"]')?.addEventListener('click', () => moveHomeSection(key, 'down'));
    row.querySelector('[data-order-toggle]')?.addEventListener('click', () => toggleHomeSection(key));
  });
}

document.getElementById('set-home-hero-source')?.addEventListener('change', (e) => {
  saveHomeLayoutPatch({ home_hero_source: e.target.value || 'auto' });
});

// --- POSTER CARD STYLE (largura e raio dos pôsteres da Home) ---
const POSTER_CARD_STYLE_KEY = 'nuvio:poster-card-style';
const POSTER_SIZE_OPTIONS = ['compact', 'dense', 'default', 'balanced'];
const POSTER_RADIUS_OPTIONS = ['square', 'rounded', 'pill'];

function posterCardStyleState() {
  let stored = {};
  try { stored = JSON.parse(localStorage.getItem(POSTER_CARD_STYLE_KEY) || '{}') || {}; } catch { stored = {}; }
  if (stored.size === 'large') stored.size = 'balanced';
  return {
    size: POSTER_SIZE_OPTIONS.includes(stored.size) ? stored.size : 'default',
    radius: POSTER_RADIUS_OPTIONS.includes(stored.radius) ? stored.radius : 'rounded',
  };
}

const posterSample = document.getElementById('poster-size-sample');
function updatePosterMeasurements() {
  const { width, height } = posterSample.getBoundingClientRect();
  if (!width) return;
  const radius = parseFloat(getComputedStyle(posterSample).borderTopLeftRadius);
  const unit = isAndroidWebView() ? 'dp' : 'px';
  document.getElementById('poster-measures').textContent =
    `Width: ${Math.round(width)} ${unit}\nHeight: ${Math.round(height)} ${unit}\nCorner radius: ${radius} ${unit}`;
}
new ResizeObserver(updatePosterMeasurements).observe(posterSample);

function applyPosterCardStyle() {
  const { size, radius } = posterCardStyleState();
  document.body.dataset.posterSize = size;
  document.body.dataset.posterRadius = radius;
  updatePosterMeasurements();
  document.querySelectorAll('button[data-poster-size]').forEach((btn) => {
    const active = btn.dataset.posterSize === size;
    btn.classList.toggle('active', active);
    btn.setAttribute('aria-pressed', active ? 'true' : 'false');
  });
  document.querySelectorAll('button[data-poster-radius]').forEach((btn) => {
    const active = btn.dataset.posterRadius === radius;
    btn.classList.toggle('active', active);
    btn.setAttribute('aria-pressed', active ? 'true' : 'false');
  });
}

function savePosterCardStyle(patch) {
  const next = { ...posterCardStyleState(), ...patch };
  try { localStorage.setItem(POSTER_CARD_STYLE_KEY, JSON.stringify(next)); } catch {}
  applyPosterCardStyle();
}

document.querySelectorAll('button[data-poster-size]').forEach((btn) => {
  btn.addEventListener('click', () => savePosterCardStyle({ size: btn.dataset.posterSize }));
});
document.querySelectorAll('button[data-poster-radius]').forEach((btn) => {
  btn.addEventListener('click', () => savePosterCardStyle({ radius: btn.dataset.posterRadius }));
});
applyPosterCardStyle();

document.getElementById('btn-home-sections-reset')?.addEventListener('click', () => {
  saveHomeLayoutPatch({
    home_section_order: [],
    home_hidden_sections: [],
    home_hero_source: 'auto',
  }).then(() => {
    renderHomeLayoutSettings();
    const status = document.getElementById('home-sections-status');
    if (status) status.textContent = 'Reset to default.';
  });
});

document.getElementById('btn-add-addon').addEventListener('click', async () => {
  const url = document.getElementById('addon-url-input').value.trim();
  const status = document.getElementById('addon-status');
  if (!url) return;
  status.textContent = 'Installing addon…';
  try {
    const installed = await invoke('add_addon', { manifestUrl: url });
    status.textContent = `Installed: ${installed.manifest.name}`;
    document.getElementById('addon-url-input').value = '';
    await Promise.all([refreshAddons(), refreshHomeProgressive(true)]);
  } catch (e) {
    status.textContent = String(e);
  }
});

// --- PLUGINS REPOSITORY MANAGER ---
function renderPluginsUi(ps) {
  document.getElementById('plugins-stat-repos').textContent = String(ps.repositories?.length || 0);
  document.getElementById('plugins-stat-scrapers').textContent = String(ps.scrapers?.length || 0);
  document.getElementById('plugins-stat-enabled').textContent = String((ps.scrapers || []).filter((s) => s.enabled).length);
  document.getElementById('toggle-plugins-enabled').checked = ps.plugins_enabled !== false;

  const reposEl = document.getElementById('plugin-repos-list');
  reposEl.innerHTML = (ps.repositories || []).map((r) => `\r\n    <div class="nv-row nv-addon-row">\r\n      <span class="nv-copy">\r\n        <span class="nv-addon-title">\r\n          <strong class="nv-addon-name">${esc(r.name)}</strong>\r\n          <span class="addon-version">v${esc(r.version)}</span>\r\n        </span>\r\n        <span class="nv-desc">${esc(r.manifest_url)}</span>\r\n        ${r.description ? `<span class="nv-desc">${esc(r.description)}</span>` : ''}\r\n        <span class="addon-meta-summary">${r.scraper_count} scraper(s)</span>\r\n      </span>\r\n      <span class="addon-actions-row">\r\n        <button class="addon-icon-btn" data-refresh-repo="${esc(r.manifest_url)}" title="Update repository">${SVG_REFRESH}</button>\r\n        <button class="addon-icon-btn danger" data-del-repo="${esc(r.manifest_url)}" data-repo-name="${esc(r.name)}" title="Remove repository">${SVG_DELETE}</button>\r\n      </span>\r\n    </div>\r\n  `).join('') || '<div class="nv-note">No plugin repository added.</div>';

  reposEl.querySelectorAll('[data-refresh-repo]').forEach((b) => {
    b.onclick = async () => {
      document.getElementById('plugin-repo-status').textContent = 'Updating repository…';
      try {
        renderPluginsUi(await invoke('refresh_plugin_repo', { manifestUrl: b.dataset.refreshRepo }));
        document.getElementById('plugin-repo-status').textContent = 'Repository updated.';
      } catch (e) {
        document.getElementById('plugin-repo-status').textContent = String(e);
      }
    };
  });

  reposEl.querySelectorAll('[data-del-repo]').forEach((b) => {
    b.onclick = async () => {
      if (!(await confirmDialog('Remove Repository', `Remove "${b.dataset.repoName}"?`))) return;
      renderPluginsUi(await invoke('remove_plugin_repo', { manifestUrl: b.dataset.delRepo }));
    };
  });

  const scrapersEl = document.getElementById('plugin-scrapers-list');
  scrapersEl.innerHTML = (ps.scrapers || []).map((s) => `\r\n    <div class="nv-row nv-addon-row ${s.enabled ? '' : 'is-disabled'}">\r\n      <span class="nv-copy">\r\n        <span class="nv-addon-title">\r\n          <strong class="nv-addon-name">${esc(s.name)}</strong>\r\n          <span class="addon-version">v${esc(s.version)}</span>\r\n        </span>\r\n        <span class="nv-desc">${esc((s.supported_types || []).join(', ') || 'movie, tv')}</span>\r\n        ${s.description ? `<span class="nv-desc">${esc(s.description)}</span>` : ''}\r\n      </span>\r\n      <span class="nv-addon-side">\r\n        ${s.has_settings ? `<button class="addon-icon-btn" data-config-scraper="${esc(s.id)}" data-scraper-name="${esc(s.name)}" title="Provider settings">${SVG_CONFIG}</button>` : ''}\r\n        <button class="btn-ghost nv-mini-btn" data-test-scraper="${esc(s.id)}">Test</button>\r\n        <label class="nuvio-switch">\r\n          <input type="checkbox" data-toggle-scraper="${esc(s.id)}" ${s.enabled ? 'checked' : ''} />\r\n          <span class="nuvio-switch-track"></span>\r\n        </label>\r\n      </span>\r\n    </div>\r\n  `).join('') || '<div class="nv-note">No scraper installed.</div>';

  scrapersEl.querySelectorAll('[data-toggle-scraper]').forEach((input) => {
    input.onchange = async () => {
      renderPluginsUi(await invoke('toggle_plugin_scraper', { scraperId: input.dataset.toggleScraper, enabled: input.checked }));
    };
  });
  scrapersEl.querySelectorAll('[data-test-scraper]').forEach((btn) => {
    btn.onclick = async () => {
      const st = document.getElementById('plugin-repo-status');
      st.textContent = `Testing scraper ${btn.dataset.testScraper}…`;
      try {
        const res = await invoke('test_plugin_scraper', { scraperId: btn.dataset.testScraper });
        st.textContent = `${res.length} stream(s) returned in the test.`;
      } catch (e) {
        st.textContent = String(e);
      }
    };
  });
  scrapersEl.querySelectorAll('[data-config-scraper]').forEach((btn) => {
    btn.onclick = () => openPluginSettingsModal(btn.dataset.configScraper, btn.dataset.scraperName || btn.dataset.configScraper);
  });
}

async function openPluginSettingsModal(scraperId, scraperName) {
  const modal = document.getElementById('plugin-settings-modal');
  const titleEl = document.getElementById('plugin-settings-title');
  const bodyEl = document.getElementById('plugin-settings-body');
  const cancelBtn = document.getElementById('btn-plugin-settings-cancel');
  const saveBtn = document.getElementById('btn-plugin-settings-save');
  if (!modal || !bodyEl) return;

  titleEl.textContent = `Settings · ${scraperName}`;
  bodyEl.innerHTML = '<div class="nv-note">Loading provider options…</div>';
  saveBtn.disabled = true;
  modal.classList.remove('hidden');

  const closeModal = () => modal.classList.add('hidden');
  cancelBtn.onclick = closeModal;
  modal.onclick = (e) => {
    if (e.target === modal) closeModal();
  };

  try {
    const res = await invoke('get_plugin_settings_layout', { scraperId });
    const layout = Array.isArray(res?.layout) ? res.layout : [];
    const draft = { ...(res?.values && typeof res.values === 'object' ? res.values : {}) };

    if (!layout.length) {
      bodyEl.innerHTML = '<div class="nv-note">This provider exposed no configurable options.</div>';
      return;
    }

    bodyEl.innerHTML = '';
    for (const field of layout) {
      if (!field || typeof field !== 'object') continue;
      const type = String(field.type || 'info');
      const key = String(field.key || '');
      const label = String(field.label || '');
      const desc = field.description ? String(field.description) : '';

      if (type === 'header') {
        const h = document.createElement('h4');
        h.className = 'plugin-setting-header';
        h.textContent = label;
        bodyEl.appendChild(h);
      } else if (type === 'info') {
        const p = document.createElement('p');
        p.className = 'plugin-setting-desc';
        p.textContent = label;
        bodyEl.appendChild(p);
      } else if (type === 'text' && key) {
        const wrap = document.createElement('div');
        wrap.className = 'plugin-setting-field';
        const lbl = document.createElement('label');
        lbl.textContent = label;
        const input = document.createElement('input');
        input.type = field.isPassword ? 'password' : 'text';
        input.placeholder = String(field.placeholder || '');
        input.value = String(draft[key] ?? field.defaultValue ?? '');
        input.addEventListener('input', () => {
          draft[key] = input.value;
        });
        wrap.append(lbl, input);
        if (desc) {
          const p = document.createElement('p');
          p.className = 'plugin-setting-desc';
          p.textContent = desc;
          wrap.appendChild(p);
        }
        bodyEl.appendChild(wrap);
      } else if (type === 'select' && key) {
        const options = Array.isArray(field.options) ? field.options : [];
        const current = String(draft[key] ?? field.defaultValue ?? '');
        if (!(key in draft)) draft[key] = current;

        const wrap = document.createElement('div');
        wrap.className = 'plugin-setting-field';
        const lbl = document.createElement('label');
        lbl.textContent = label;
        const select = document.createElement('select');
        for (const opt of options) {
          const optEl = document.createElement('option');
          optEl.value = String(opt?.value ?? '');
          optEl.textContent = String(opt?.label ?? opt?.value ?? '');
          optEl.selected = optEl.value === current;
          select.appendChild(optEl);
        }
        select.addEventListener('change', () => {
          draft[key] = select.value;
        });
        wrap.append(lbl, select);
        if (desc) {
          const p = document.createElement('p');
          p.className = 'plugin-setting-desc';
          p.textContent = desc;
          wrap.appendChild(p);
        }
        bodyEl.appendChild(wrap);
      } else if (type === 'toggle' && key) {
        const current = key in draft ? Boolean(draft[key]) : Boolean(field.defaultValue);
        if (!(key in draft)) draft[key] = current;

        const row = document.createElement('label');
        row.className = 'toggle-row plugin-setting-toggle';
        const copy = document.createElement('span');
        copy.className = 'plugin-setting-toggle-copy';
        const titleSpan = document.createElement('span');
        titleSpan.textContent = label;
        copy.appendChild(titleSpan);
        if (desc) {
          const descSpan = document.createElement('span');
          descSpan.className = 'plugin-setting-desc';
          descSpan.textContent = desc;
          copy.appendChild(descSpan);
        }

        const sw = document.createElement('span');
        sw.className = 'nuvio-switch';
        const cb = document.createElement('input');
        cb.type = 'checkbox';
        cb.checked = current;
        cb.addEventListener('change', () => {
          draft[key] = cb.checked;
        });
        const track = document.createElement('span');
        track.className = 'nuvio-switch-track';
        sw.append(cb, track);

        row.append(copy, sw);
        bodyEl.appendChild(row);
      }
    }

    saveBtn.disabled = false;
    saveBtn.onclick = async () => {
      saveBtn.disabled = true;
      try {
        await invoke('save_plugin_scraper_settings', { scraperId, settings: draft });
        showToast('Provider settings saved.');
        closeModal();
      } catch (e) {
        showToast(String(e));
      } finally {
        saveBtn.disabled = false;
      }
    };
  } catch (e) {
    bodyEl.innerHTML = `<div class="auth-error">${esc(String(e))}</div>`;
  }
}

async function refreshPluginsState() {
  try {
    renderPluginsUi(await invoke('list_plugins_state'));
  } catch {
    // Ignore
  }
}

document.getElementById('toggle-plugins-enabled').addEventListener('change', async (e) => {
  renderPluginsUi(await invoke('set_plugins_enabled', { enabled: e.target.checked, groupByRepo: null }));
});

document.getElementById('btn-add-plugin-repo').addEventListener('click', async () => {
  const url = document.getElementById('plugin-repo-url-input').value.trim();
  const status = document.getElementById('plugin-repo-status');
  if (!url) return;
  status.textContent = 'Adding repository…';
  try {
    const updated = await invoke('add_plugin_repo', { manifestUrl: url });
    document.getElementById('plugin-repo-url-input').value = '';
    status.textContent = 'Repository installed!';
    renderPluginsUi(updated);
  } catch (e) {
    status.textContent = String(e);
  }
});

document.getElementById('btn-run-plugin')?.addEventListener('click', async () => {
  const status = document.getElementById('plugin-status');
  const out = document.getElementById('plugin-results');
  status.textContent = 'Running script…';
  try {
    const streams = await invoke('run_js_plugin', {
      code: document.getElementById('plugin-code').value,
      tmdbId: document.getElementById('plugin-tmdb-id').value,
      mediaType: document.getElementById('plugin-media-type').value,
      season: null,
      episode: null,
    });
    status.textContent = `${streams.length} stream(s)`;
    out.innerHTML = streams.map((s) => `\r\n      <div class="nv-row">\r\n        <span class="nv-copy">\r\n          <span class="nv-addon-name">${esc(s.name || 'Stream')}</span>\r\n          <span class="nv-desc">${esc(s.title || s.url)}</span>\r\n        </span>\r\n        <button class="btn-accent" data-plugin-play="${esc(s.url)}" data-plugin-title="${esc(s.title || s.name || '')}">Watch</button>\r\n      </div>\r\n    `).join('') || '<div class="nv-note">No stream returned.</div>';
    out.querySelectorAll('[data-plugin-play]').forEach((b) => {
      b.addEventListener('click', () => startInAppPlayback({
        url: b.dataset.pluginPlay,
        title: b.dataset.pluginTitle || 'Plugin Stream',
        subtitle: '',
        contentId: 'plugin-test',
        videoId: 'plugin-test',
      }));
    });
  } catch (e) {
    status.textContent = String(e);
  }
});

async function refreshDiagnostics() {
  const versionEl = document.getElementById('set-app-version');
  try {
    const d = await invoke('get_diagnostics');
    if (versionEl) {
      const releaseName = d?.version === '0.1.11' ? ' · Frame' : '';
      versionEl.textContent = d?.version ? `v${d.version}${releaseName}` : '—';
    }
    const box = document.getElementById('diag-box');
    if (box) {
      box.textContent =
        `Version: ${d.version ? `v${d.version}` : '-'}\nOS: ${d.os} (${d.arch})\nConfig: ${d.config_dir}\nCache: ${d.cache_dir}\nSQLite: ${d.sqlite_ok} | Redb: ${d.redb_ok}\nmpv: ${d.mpv_available}\nEngine (${d.engine_library_name}): found=${d.engine_found} api=${d.engine_api_version ?? '-'} libtorrent=${d.engine_backend_version ?? '-'}`;
    }
  } catch (error) {
    if (versionEl && versionEl.textContent === '—') versionEl.textContent = '—';
    console.warn('diagnostics unavailable', error);
  }
}

// --- NUVIO CUSTOM CHIP DROPDOWNS ---
const NV_DROPDOWN_CHEVRON = '<svg viewBox="0 0 24 24" class="nv-chip-trigger-chevron" aria-hidden="true"><path fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" d="M6 9l6 6 6-6"/></svg>';
const NV_DROPDOWN_CHECK = '<svg viewBox="0 0 24 24" class="nv-dropdown-check" aria-hidden="true"><path fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" d="M20 6L9 17l-5-5"/></svg>';
let openNuvioDropdownState = null;

function closeNuvioDropdown() {
  if (!openNuvioDropdownState) return;
  openNuvioDropdownState.wrap.classList.remove('is-open');
  openNuvioDropdownState.trigger.setAttribute('aria-expanded', 'false');
  openNuvioDropdownState.menu.classList.add('hidden');
  openNuvioDropdownState = null;
}

function positionNuvioDropdownMenu(trigger, menu) {
  const rect = trigger.getBoundingClientRect();
  const margin = 12;
  menu.style.minWidth = `${Math.max(240, Math.round(rect.width))}px`;
  menu.style.left = `${margin}px`;
  menu.style.top = `${Math.round(rect.bottom + 8)}px`;
  const menuRect = menu.getBoundingClientRect();
  const maxLeft = Math.max(margin, window.innerWidth - menuRect.width - margin);
  const preferredLeft = trigger.classList.contains('nv-setting-trigger')
    ? rect.right - menuRect.width
    : rect.left;
  const left = Math.min(Math.max(margin, preferredLeft), maxLeft);
  let top = rect.bottom + 8;
  if (top + menuRect.height > window.innerHeight - margin && rect.top - menuRect.height - 8 >= margin) {
    top = rect.top - menuRect.height - 8;
  }
  menu.style.left = `${Math.round(left)}px`;
  menu.style.top = `${Math.round(top)}px`;
}

function upgradeNuvioChipSelect(selectEl) {
  if (!selectEl || selectEl.dataset.nvDropdownUpgraded) return;
  selectEl.dataset.nvDropdownUpgraded = '1';
  selectEl.classList.add('is-upgraded');

  const isSettingSelect = !selectEl.classList.contains('nuvio-chip-select')
    && (selectEl.classList.contains('nv-value') || Boolean(selectEl.closest('#tab-settings')));

  const wrap = document.createElement('div');
  wrap.className = isSettingSelect
    ? `nv-chip-dropdown nv-setting-dropdown${selectEl.classList.contains('nv-value-wide') ? ' is-wide' : ''}`
    : 'nv-chip-dropdown';
  const trigger = document.createElement('button');
  trigger.type = 'button';
  trigger.className = isSettingSelect ? 'nv-setting-trigger' : 'nv-chip-trigger';
  trigger.setAttribute('aria-haspopup', 'listbox');
  trigger.setAttribute('aria-expanded', 'false');
  const labelSpan = document.createElement('span');
  labelSpan.className = 'nv-chip-trigger-label';
  trigger.append(labelSpan);
  trigger.insertAdjacentHTML('beforeend', NV_DROPDOWN_CHEVRON);

  const menu = document.createElement('div');
  menu.className = selectEl.classList.contains('streams-audio-chip-select')
    ? 'nv-dropdown-menu is-wide-menu hidden'
    : 'nv-dropdown-menu hidden';
  if (selectEl.id) menu.dataset.nvFor = selectEl.id;
  menu.setAttribute('role', 'listbox');

  selectEl.insertAdjacentElement('afterend', wrap);
  wrap.append(trigger);
  document.body.append(menu);

  const sync = (forceMenu = false) => {
    const opts = Array.from(selectEl.options || []);
    const selected = opts.find((o) => o.value === selectEl.value) || opts[0];
    const nextLabel = selected ? selected.textContent : '';
    if (labelSpan.textContent !== nextLabel) labelSpan.textContent = nextLabel;
    trigger.disabled = !!selectEl.disabled || opts.length === 0;
    wrap.classList.toggle('hidden', selectEl.classList.contains('hidden'));
    if (!forceMenu && menu.classList.contains('hidden')) return;
    menu.innerHTML = opts.map((opt) => {
      const isSel = opt.value === selectEl.value;
      return `\r\n        <button type="button" class="nv-dropdown-option${isSel ? ' is-selected' : ''}" role="option" aria-selected="${isSel ? 'true' : 'false'}" data-nv-opt="${esc(opt.value)}">\r\n          <span class="nv-dropdown-option-label">${esc(opt.dataset.nvMenuLabel || opt.textContent)}</span>\r\n          ${isSel ? NV_DROPDOWN_CHECK : ''}\r\n        </button>`;
    }).join('');
    menu.querySelectorAll('[data-nv-opt]').forEach((btn) => {
      btn.addEventListener('click', (ev) => {
        ev.preventDefault();
        ev.stopPropagation();
        const nextVal = btn.dataset.nvOpt;
        const changed = selectEl.value !== nextVal;
        selectEl.value = nextVal;
        closeNuvioDropdown();
        if (changed) selectEl.dispatchEvent(new Event('change', { bubbles: true }));
      });
    });
  };

  const valueDesc = Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, 'value');
  if (valueDesc?.configurable !== false) {
    Object.defineProperty(selectEl, 'value', {
      configurable: true,
      get() { return valueDesc.get.call(this); },
      set(val) {
        const prev = valueDesc.get.call(this);
        valueDesc.set.call(this, val);
        if (prev !== valueDesc.get.call(this) || !menu.classList.contains('hidden')) {
          sync(false);
        }
      },
    });
  }

  trigger.addEventListener('click', (ev) => {
    ev.preventDefault();
    ev.stopPropagation();
    if (trigger.disabled) return;
    if (openNuvioDropdownState?.selectEl === selectEl) {
      closeNuvioDropdown();
      return;
    }
    closeNuvioDropdown();
    sync(true);
    menu.classList.remove('hidden');
    wrap.classList.add('is-open');
    trigger.setAttribute('aria-expanded', 'true');
    positionNuvioDropdownMenu(trigger, menu);
    openNuvioDropdownState = { selectEl, wrap, trigger, menu };
  });

  const syncClosed = () => sync(false);
  selectEl.addEventListener('change', syncClosed);
  selectEl.addEventListener('nv-i18n-sync', syncClosed);
  const observer = new MutationObserver(syncClosed);
  observer.observe(selectEl, { childList: true, attributes: true, attributeFilter: ['disabled', 'class'] });
  sync(false);
}

function initNuvioChipDropdowns() {
  document.querySelectorAll('select.nuvio-chip-select, #tab-settings select.nv-value, #tab-settings select[data-service="tmdb_language"]').forEach(upgradeNuvioChipSelect);
  document.addEventListener('click', (ev) => {
    if (openNuvioDropdownState && !openNuvioDropdownState.wrap.contains(ev.target) && !openNuvioDropdownState.menu.contains(ev.target)) {
      closeNuvioDropdown();
    }
  });
  document.addEventListener('keydown', (ev) => {
    if (ev.key === 'Escape') closeNuvioDropdown();
  });
  window.addEventListener('resize', closeNuvioDropdown);
  document.getElementById('main-viewport')?.addEventListener('scroll', closeNuvioDropdown, { passive: true });
}

// --- APP UPDATER (GITHUB RELEASES) ---
let activeUpdateInfo = null;
let updateCheckInFlight = false;
let updateProgressUnlisten = null;
let updateBootChecked = false;

function formatBytesMb(bytes) {
  if (!bytes || bytes <= 0) return '0 MB';
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function showAppUpdateModal(info) {
  activeUpdateInfo = info;
  const modal = document.getElementById('app-update-modal');
  const verEl = document.getElementById('app-update-version');
  const notesEl = document.getElementById('app-update-notes');
  const progressWrap = document.getElementById('app-update-progress-wrap');
  const progressFill = document.getElementById('app-update-progress-fill');
  const progressLabel = document.getElementById('app-update-progress-label');
  const errEl = document.getElementById('app-update-error');
  const installBtn = document.getElementById('btn-update-install');
  const laterBtn = document.getElementById('btn-update-later');
  const releaseBtn = document.getElementById('btn-update-release');
  if (!modal) return;

  verEl.textContent = `v${info.currentVersion} → v${info.latestVersion}`;
  if (info.releaseNotes) {
    notesEl.textContent = info.releaseNotes;
    notesEl.classList.remove('hidden');
  } else {
    notesEl.textContent = '';
    notesEl.classList.add('hidden');
  }

  progressWrap.classList.add('hidden');
  progressFill.style.width = '0%';
  progressLabel.textContent = 'Preparing download…';
  errEl.textContent = '';
  errEl.classList.add('hidden');

  const canInstall = Boolean(info.canSelfInstall && info.assetUrl);
  installBtn.classList.toggle('hidden', !canInstall);
  installBtn.disabled = false;
  const assetName = (info.assetName || '').toLowerCase();
  if (assetName.endsWith('.appimage') || assetName.endsWith('.exe')) {
    installBtn.textContent = 'Download and restart';
  } else {
    installBtn.textContent = 'Download and open installer';
  }
  laterBtn.disabled = false;
  releaseBtn.disabled = false;

  modal.classList.remove('hidden');
}

function hideAppUpdateModal(dismissCurrent = false) {
  if (dismissCurrent && activeUpdateInfo?.latestVersion) {
    try { sessionStorage.setItem('nuvio_dismissed_update', activeUpdateInfo.latestVersion); } catch {}
  }
  document.getElementById('app-update-modal')?.classList.add('hidden');
}

async function checkForAppUpdates({ silent = true } = {}) {
  if (updateCheckInFlight) return;
  updateCheckInFlight = true;
  const statusEl = document.getElementById('app-update-status');
  const checkBtn = document.getElementById('btn-check-updates');
  if (!silent && statusEl) statusEl.textContent = 'Checking for updates…';
  if (!silent && checkBtn) checkBtn.disabled = true;

  try {
    const info = await invoke('check_app_update');
    if (statusEl) {
      statusEl.textContent = info.updateAvailable
        ? `New version available: v${info.latestVersion} (current: v${info.currentVersion}).`
        : `You are already on the latest version (v${info.currentVersion}).`;
    }
    if (info.updateAvailable) {
      let dismissed = null;
      try { dismissed = sessionStorage.getItem('nuvio_dismissed_update'); } catch {}
      if (!silent || dismissed !== info.latestVersion) {
        showAppUpdateModal(info);
      }
    } else if (!silent) {
      showToast(`You are already on the latest version (v${info.currentVersion}).`);
    }
  } catch (e) {
    if (statusEl && !silent) statusEl.textContent = String(e);
    if (!silent) showToast(String(e));
  } finally {
    updateCheckInFlight = false;
    if (checkBtn) checkBtn.disabled = false;
  }
}

document.getElementById('btn-check-updates')?.addEventListener('click', () => {
  checkForAppUpdates({ silent: false });
});

document.getElementById('btn-update-later')?.addEventListener('click', () => {
  hideAppUpdateModal(true);
});

document.getElementById('btn-update-release')?.addEventListener('click', () => {
  if (activeUpdateInfo?.releaseUrl) {
    invoke('open_external_url', { url: activeUpdateInfo.releaseUrl }).catch((e) => showToast(String(e)));
  }
});

document.getElementById('btn-update-install')?.addEventListener('click', async () => {
  if (!activeUpdateInfo?.assetUrl) return;
  const progressWrap = document.getElementById('app-update-progress-wrap');
  const progressFill = document.getElementById('app-update-progress-fill');
  const progressLabel = document.getElementById('app-update-progress-label');
  const errEl = document.getElementById('app-update-error');
  const installBtn = document.getElementById('btn-update-install');
  const laterBtn = document.getElementById('btn-update-later');

  errEl.classList.add('hidden');
  progressWrap.classList.remove('hidden');
  installBtn.disabled = true;
  laterBtn.disabled = true;
  installBtn.textContent = 'Downloading…';

  if (updateProgressUnlisten) {
    updateProgressUnlisten();
    updateProgressUnlisten = null;
  }
  try {
    updateProgressUnlisten = await listen('app:update_progress', (ev) => {
      const p = ev.payload || {};
      const pct = Math.max(0, Math.min(100, Math.floor(p.percent || 0)));
      progressFill.style.width = `${pct}%`;
      if (pct === 100) {
        progressLabel.textContent = 'Download complete. Preparing installation…';
        return;
      }
      progressLabel.textContent = p.totalBytes > 0
        ? `Downloading update: ${pct}% (${formatBytesMb(p.downloadedBytes)} / ${formatBytesMb(p.totalBytes)})`
        : `Downloading update: ${formatBytesMb(p.downloadedBytes)}`;
    });
    await invoke('install_app_update', {
      assetUrl: activeUpdateInfo.assetUrl,
      assetSize: activeUpdateInfo.assetSize ?? null,
    });
    // No Android o app não fecha: o instalador do sistema abre por cima.
    progressFill.style.width = '100%';
    progressLabel.textContent = 'Download complete. Confirm the Android installation.';
    installBtn.disabled = false;
    installBtn.textContent = 'Install again';
    laterBtn.disabled = false;
    showToast('Download complete. Confirm the Android installation.');
  } catch (e) {
    errEl.textContent = String(e);
    errEl.classList.remove('hidden');
    installBtn.disabled = false;
    laterBtn.disabled = false;
    installBtn.textContent = String(e).includes('Allow from this source') ? 'Install now' : 'Try again';
  } finally {
    if (updateProgressUnlisten) {
      updateProgressUnlisten();
      updateProgressUnlisten = null;
    }
  }
});

// --- BOOT ---
// --- HEADER FLUTUANTE, BARRA RETRÁTIL, PARALLAX E HERO STRETCH (celular) ---
(() => {
  let lastScrollY = 0;
  let navAccum = 0;
  let navCollapsed = false;
  let stretchStartY = 0;
  let stretchActive = false;
  let stretchPx = 0;

  const setNavCollapsed = (collapsed) => {
    const mode = document.documentElement.dataset.androidNav;
    if (mode && mode !== 'adaptive') collapsed = mode === 'compact';
    if (navCollapsed === collapsed) return;
    navCollapsed = collapsed;
    document.getElementById('desktop-sidebar')?.classList.toggle('nav-collapsed', collapsed);
  };

  if (isAndroidWebView()) {
    const root = document.documentElement;
    const modes = { adaptive: 'Adaptive', expanded: 'Always expanded', compact: 'Always compact', classic: 'Classic' };
    const savedMode = localStorage.getItem('android-nav-mode');
    const sheet = document.getElementById('android-nav-sheet');
    const preview = document.getElementById('android-nav-preview');
    const choices = document.getElementById('android-nav-modes');
    const glow = document.getElementById('android-nav-glow');
    const summaryEl = document.getElementById('android-nav-summary');

    // Hide desktop-only navigation rows once at init (avoids document-wide :has() recalcs on mode/glow toggle)
    const navStyleRow = document.getElementById('set-nav-style')?.closest('.nv-row');
    const navModeRow = document.getElementById('set-nav-mode')?.closest('.nv-row');
    const navGroupLabel = navStyleRow?.closest('.nv-group')?.querySelector('.nv-group-label');
    navStyleRow?.classList.add('android-nav-desktop-hidden');
    navModeRow?.classList.add('android-nav-desktop-hidden');
    navGroupLabel?.classList.add('android-nav-desktop-hidden');

    // Keep <dialog> directly under <body> so Android WebView top-layer scrolling/tap events never trap it
    if (sheet && sheet.parentElement !== document.body) {
      document.body.append(sheet);
    }

    root.dataset.androidNav = Object.hasOwn(modes, savedMode) ? savedMode : 'compact';
    glow.checked = localStorage.getItem('android-nav-glow') === 'true';
    document.getElementById('android-nav-group').hidden = false;
    choices.innerHTML = Object.entries(modes).map(([key, label]) =>
      `<button type="button" data-mode="${key}">${label}</button>`).join('');
    const icons = [['home', 'Home'], ['search', 'Search'], ['library', 'Library'], ['profile', 'Profile']];
    preview.innerHTML = icons.map(([icon, label], index) =>
      `<button type="button" aria-label="${label}" aria-pressed="${index === 3}"><svg viewBox="0 0 24 24" aria-hidden="true"><use href="#nav-${icon}"/></svg><span>${label}</span></button>`).join('');
    const refreshNav = () => {
      const mode = root.dataset.androidNav;
      root.classList.toggle('android-nav-glow', glow.checked);
      const nextSummary = modes[mode] + ' · Glow ' + (glow.checked ? 'enabled' : 'disabled');
      if (summaryEl && summaryEl.textContent !== nextSummary) {
        summaryEl.textContent = nextSummary;
      }
      for (const button of choices.children) {
        const pressed = String(button.dataset.mode === mode);
        if (button.getAttribute('aria-pressed') !== pressed) button.setAttribute('aria-pressed', pressed);
      }
      setNavCollapsed(mode === 'compact');
      preview.classList.toggle('compact', mode === 'compact');
    };
    choices.onclick = event => {
      const btn = event.target.closest('button[data-mode]');
      if (!btn) return;
      const nextMode = btn.dataset.mode;
      if (root.dataset.androidNav === nextMode) return;
      root.dataset.androidNav = nextMode;
      localStorage.setItem('android-nav-mode', nextMode);
      refreshNav();
    };
    glow.onchange = () => {
      localStorage.setItem('android-nav-glow', String(glow.checked));
      refreshNav();
    };
    preview.onclick = event => {
      const selected = event.target.closest('button');
      if (!selected) return;
      for (const button of preview.children) button.setAttribute('aria-pressed', String(button === selected));
      if (root.dataset.androidNav === 'adaptive') preview.classList.toggle('compact');
    };
    sheet?.addEventListener('click', (event) => {
      if (event.target === sheet && sheet.open) sheet.close();
    });
    sheet?.addEventListener('close', () => {
      document.body.classList.remove('android-nav-sheet-open');
    });
    document.getElementById('android-nav-open').onclick = () => {
      if (!sheet || sheet.open) return;
      document.body.classList.add('android-nav-sheet-open');
      sheet.showModal();
    };
    refreshNav();
  }

  const applyStretch = (px) => {
    stretchPx = Math.max(0, Math.min(120, px));
    const onHome = document.getElementById('tab-home')?.classList.contains('active');
    const onDetails = document.getElementById('tab-details')?.classList.contains('active');
    const frame = onHome
      ? document.querySelector('#home-hero-container .hero-frame')
      : (onDetails ? document.querySelector('#detail-hero-wrapper .detail-hero') : null);
    const bg = onHome
      ? document.querySelector('#home-hero-container .hero-bg')
      : (onDetails ? document.querySelector('#detail-screen-backdrop .detail-screen-bg') : null);
    if (!frame && !bg) return;
    const zoom = 1 + stretchPx / 420;
    if (bg) {
      bg.style.transition = stretchPx > 0 ? 'none' : 'transform 320ms cubic-bezier(0.22, 1, 0.36, 1)';
      bg.style.transform = stretchPx > 0 ? `scale(${zoom.toFixed(4)})` : '';
    }
    if (frame) {
      frame.style.transition = stretchPx > 0 ? 'none' : 'transform 320ms cubic-bezier(0.22, 1, 0.36, 1)';
      frame.style.transform = stretchPx > 0 ? `scaleY(${(1 + stretchPx / 900).toFixed(4)})` : '';
    }
  };

  mainViewportEl?.addEventListener('scroll', () => {
    const y = mainViewportEl.scrollTop;
    const header = document.getElementById('detail-floating-header');
    const onDetails = document.getElementById('tab-details')?.classList.contains('active');
    const onHome = document.getElementById('tab-home')?.classList.contains('active');
    const onSearch = document.getElementById('tab-search')?.classList.contains('active');
    const searchTitleEl = document.querySelector('#tab-search .search-screen-title');
    if (searchTitleEl) {
      const hasQuery = Boolean(document.getElementById('search-input')?.value?.trim());
      const discoverTop = document.getElementById('discover-section')?.offsetTop || 180;
      searchTitleEl.textContent = onSearch && !hasQuery && y > Math.max(80, discoverTop - 60)
        ? 'Discover'
        : 'Search';
    }
    if (header) {
      const heroH = document.querySelector('#tab-details .detail-hero')?.offsetHeight || 250;
      const threshold = document.getElementById('tab-details')?.classList.contains('is-mobile-detail')
        ? Math.max(140, heroH - 96)
        : 140;
      header.classList.toggle('is-visible', Boolean(onDetails) && y > threshold);
    }

    if (!isMobileLayout()) {
      setNavCollapsed(false);
      return;
    }

    const delta = y - lastScrollY;
    lastScrollY = y;
    if (y <= 12) {
      navAccum = 0;
      setNavCollapsed(false);
    } else if (delta !== 0) {
      if ((delta > 0 && navAccum < 0) || (delta < 0 && navAccum > 0)) navAccum = 0;
      navAccum += delta;
      if (navAccum > 36) { setNavCollapsed(true); navAccum = 0; }
      else if (navAccum < -24) { setNavCollapsed(false); navAccum = 0; }
    }

    if (window.matchMedia?.('(prefers-reduced-motion: reduce)')?.matches) return;
    if (stretchPx > 0) return;
    if (onHome) {
      const bg = document.querySelector('#home-hero-container .hero-bg');
      if (bg) {
        const clamped = Math.min(340, Math.max(0, y));
        const sc = 1 + clamped * 0.00025;
        bg.style.transition = 'none';
        bg.style.transform = `translate3d(0, ${(clamped * 0.28).toFixed(1)}px, 0) scale(${sc.toFixed(4)})`;
      }
    } else if (onDetails) {
      const bg = document.querySelector('#detail-screen-backdrop .detail-screen-bg');
      if (bg) {
        const clamped = Math.min(360, Math.max(0, y));
        bg.style.transition = 'none';
        bg.style.transform = `translate3d(0, ${(clamped * 0.35).toFixed(1)}px, 0) scale(1.06)`;
      }
    }
  }, { passive: true });

  mainViewportEl?.addEventListener('touchstart', (e) => {
    if (!isMobileLayout() || e.touches.length !== 1) return;
    if (window.matchMedia?.('(prefers-reduced-motion: reduce)')?.matches) return;
    if (mainViewportEl.scrollTop <= 1) {
      stretchStartY = e.touches[0].clientY;
      stretchActive = true;
    } else {
      stretchActive = false;
    }
  }, { passive: true });

  mainViewportEl?.addEventListener('touchmove', (e) => {
    if (!stretchActive || !isMobileLayout() || e.touches.length !== 1) return;
    if (mainViewportEl.scrollTop > 1) {
      stretchActive = false;
      if (stretchPx > 0) applyStretch(0);
      return;
    }
    const dy = e.touches[0].clientY - stretchStartY;
    if (dy > 6) {
      applyStretch((dy - 6) * 0.42);
    }
  }, { passive: true });

  const endStretch = () => {
    if (!stretchActive && stretchPx <= 0) return;
    stretchActive = false;
    if (stretchPx > 0) applyStretch(0);
  };
  mainViewportEl?.addEventListener('touchend', endStretch, { passive: true });
  mainViewportEl?.addEventListener('touchcancel', endStretch, { passive: true });

  let lastMobileState = isMobileLayout();
  window.addEventListener('resize', () => {
    const nowMobile = isMobileLayout();
    syncMobileHeroHeight();
    syncLibraryStyleUi();
    if (nowMobile !== lastMobileState) {
      lastMobileState = nowMobile;
      setNavCollapsed(false);
      renderHero();
      if (activeTabName() === 'library') renderFilteredLibrary();
    }
  });
})();

(async function boot() {
  const bootFallbackTimer = setTimeout(() => {
    if (!document.querySelector('.view.active')) {
      showView('view-auth');
    }
  }, 1500);

  let status = null;
  try {
    initNuvioChipDropdowns();
    for (let i = 0; i < 40 && !window.__TAURI__?.core?.invoke; i += 1) {
      await new Promise((r) => setTimeout(r, 50));
    }
    registerAndroidBackButton();
    const [settings, authRes] = await Promise.all([
      invoke('load_settings'),
      invoke('get_auth_status'),
    ]);
    applySettingsToUi(settings);
    status = authRes;
    authState = status;
    applyServerConfig(status.server);
  } catch (e) {
    console.error('boot failed', e);
  }

  try {
    if (status && (status.signed_in || status.is_guest)) {
      await enterMainApp(status);
    } else {
      showView('view-auth');
    }
  } catch (e) {
    console.error('enterMainApp failed', e);
    showView('view-auth');
  } finally {
    clearTimeout(bootFallbackTimer);
  }

  if (!updateBootChecked) {
    updateBootChecked = true;
    setTimeout(() => checkForAppUpdates({ silent: true }), 2500);
  }
})();
