// Logos das avaliações no padrão do NuvioMobile: cada nota traz a marca do site
// (IMDb, TMDB, Rotten Tomatoes, Metacritic, Letterboxd, Trakt e pipoca do público).
const RATING_BADGE_LOGOS = {
  imdb: '<img class="meta-badge-logo" src="assets/rating_imdb.png" alt="" loading="lazy" decoding="async" />',
  tmdb: '<img class="meta-badge-logo" src="assets/rating_tmdb.png" alt="" loading="lazy" decoding="async" />',
  tomatoes: '<svg class="meta-badge-logo" viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="14" r="7.5" fill="#FA320A"/><path fill="#3BAA35" d="M12 3c1.8 0 3.4.8 4.4 2 .4.5.2 1-.4 1.1L14 6.7l2.3 1.3c.4.3.4.8 0 1.1-1.1.9-2.4 1.4-4.3 1.4s-3.2-.5-4.3-1.4c-.4-.3-.4-.8 0-1.1L10 6.7 7.9 6.1c-.6-.1-.8-.6-.4-1.1C8.6 3.8 10.2 3 12 3"/></svg>',
  letterboxd: '<svg class="meta-badge-logo" viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="11" fill="#14181C"/><circle cx="7.4" cy="12" r="3.4" fill="#FF8000"/><circle cx="16.6" cy="12" r="3.4" fill="#00E054"/><circle cx="12" cy="12" r="3.4" fill="#40BCF4"/></svg>',
  trakt: '<svg class="meta-badge-logo" viewBox="0 0 24 24" aria-hidden="true"><rect width="24" height="24" rx="5" fill="#ED1C24"/><path fill="#fff" d="M5 7h14v3h-5v8h-4v-8H5z"/></svg>',
  audience: '<svg class="meta-badge-logo" viewBox="0 0 24 24" aria-hidden="true"><path fill="#F5C518" d="M4 9h16l-1.6 12H5.6z"/><path fill="#111" d="M8 11h2v8H8zm6 0h2v8h-2z"/></svg>',
};

// Verde/amarelo/vermelho como o Metascore e o Tomatometer do app oficial.
function ratingBadgeTone(source, value) {
  if (source !== 'metacritic' && source !== 'tomatoes') return '';
  if (value >= 61) return ' is-good';
  if (value >= 40) return ' is-mixed';
  return ' is-bad';
}

function ratingBadges(ratings) {
  if (!Array.isArray(ratings)) return '';
  return ratings.filter(r => ratingProviders[r.source] && Number.isFinite(r.value))
    .map(r => {
      const label = ratingProviders[r.source];
      // Letterboxd sempre com uma casa ("4,0"), como no app oficial.
      const value = r.value.toLocaleString(window.nuvioI18n?.getLang?.() === 'en' ? 'en-US' : 'da-DK', {
        maximumFractionDigits: 1,
        minimumFractionDigits: r.source === 'letterboxd' ? 1 : 0,
      });
      const suffix = r.maximum === 100 ? '%' : '';
      const tone = ratingBadgeTone(r.source, r.value);
      // Metacritic é só o círculo colorido com a nota, como no mobile.
      if (r.source === 'metacritic') {
        return `<span class="meta-badge meta-badge-metacritic${tone}" title="${esc(label)} ${value}"><span class="meta-badge-score">${esc(value)}</span></span>`;
      }
      const logo = RATING_BADGE_LOGOS[r.source] || '';
      const name = logo ? '' : `<span class="meta-badge-name">${esc(label)}</span>`;
      return `<span class="meta-badge meta-badge-${esc(r.source)}${tone}" title="${esc(label)} ${value}${suffix}">${logo}${name}<span class="meta-badge-value">${esc(value)}${suffix}</span></span>`;
    }).join('');
}

const heroRatings = new Map();

async function populateHeroRatings(element, item) {
  const prefs = appSettings?.services;
  if (!prefs?.mdblist_enabled || !prefs.mdblist_hero || !element) return;
  const key = JSON.stringify([item.type, item.id]);
  if (!heroRatings.has(key)) {
    if (heroRatings.size >= 24) heroRatings.delete(heroRatings.keys().next().value);
    heroRatings.set(key, invoke('hero_ratings', { kind: item.type, id: item.id })
      .catch(() => { heroRatings.delete(key); return []; }));
  }
  const badges = ratingBadges(await heroRatings.get(key));
  if (badges && element.isConnected) element.insertAdjacentHTML('beforeend', badges);
}

function metadataShelf(label, items) {
  if (!items?.length) return '';
  return `<section><h3>${esc(label)}</h3><div class="shelf-row">${items.map(renderPosterCard).join('')}</div></section>`;
}

function metadataLandscapeShelf(label, items) {
  if (!items?.length) return '';
  return `<section class="detail-rail-section"><h3 class="detail-section-title">${esc(label)}</h3><div class="shelf-row detail-landscape-row">${items.map((item) => {
    const watched = watchedSet.has(item.id);
    const imgSrc = optimizeBackdropUrl(item.banner || item.poster || '', 780);
    return `\r\n      <button class="poster-card detail-landscape-card" data-meta-id="${esc(item.id)}" data-meta-type="${esc(item.type)}" data-meta-name="${esc(item.name)}" data-meta-poster="${esc(item.poster || '')}" data-meta-banner="${esc(item.banner || '')}" data-meta-logo="${esc(item.logo || '')}" data-meta-desc="${esc(item.description || '')}" data-meta-release="${esc(item.release_info || '')}" data-meta-imdb="${esc(item.imdb_rating || '')}">\r\n        <div class="poster-img-wrap detail-landscape-wrap">\r\n          ${imgSrc ? `<img src="${esc(imgSrc)}" alt="${esc(item.name)}" loading="lazy" decoding="async" draggable="false" />` : ''}\r\n          ${watched ? '<span class="watched-badge" title="Watched">&#10003;</span>' : ''}\r\n        </div>\r\n        <div class="poster-name">${esc(item.name)}</div>\r\n      </button>\r\n    `;
  }).join('')}</div></section>`;
}

function mergeSeasonEpisodes(videos, rows, preview, meta) {
  for (const row of rows) {
    const ep = videos.find(v => (v.season ?? 1) === row.season && (v.episode ?? v.number) === row.episode);
    if (ep) {
      for (const [key, value] of Object.entries(row)) {
        if (value != null && value !== '') ep[key] = value;
      }
    } else {
      videos.push({ ...row, id: `${meta.imdb_id || preview.id}:${row.season}:${row.episode}` });
    }
  }
}
