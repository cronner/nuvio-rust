// Layout da tela de detalhes — paridade com o NuvioMobile
// (Ajustes → Layout → Tela de detalhes: ordem/visibilidade das seções e estilo
// dos episódios em cartões horizontais ou lista).

const DETAIL_SECTION_DEFS = [
  { id: 'actions', label: 'Actions', desc: 'Watch, trailer, library and random episode.', fixed: true },
  { id: 'overview', label: 'Overview', desc: 'Synopsis, credits and header ratings.', fixed: true },
  { id: 'episodes', label: 'Episodes', desc: 'Seasons and episodes.' },
  { id: 'production', label: 'Production', desc: 'Studios and networks.' },
  { id: 'cast', label: 'Cast', desc: 'Actors and characters.' },
  { id: 'trailers', label: 'Trailers', desc: 'Trailers, teasers and extras.' },
  { id: 'details', label: 'Details', desc: 'Status, duration, rating, country and language.' },
  { id: 'collection', label: 'Collection', desc: 'Other movies from the same TMDB collection.' },
  { id: 'similar', label: 'More like this', desc: 'TMDB recommendations.' },
];

const DETAIL_SECTION_IDS = DETAIL_SECTION_DEFS.map((def) => def.id);

function detailSectionDef(id) {
  return DETAIL_SECTION_DEFS.find((def) => def.id === id) || null;
}

function detailLayoutSettings() {
  const settings = appSettings || {};
  const rawOrder = Array.isArray(settings.detail_sections) ? settings.detail_sections : [];
  const order = rawOrder.filter((id) => DETAIL_SECTION_IDS.includes(id));
  // Seções novas (ou nunca configuradas) entram no fim, na ordem padrão.
  for (const id of DETAIL_SECTION_IDS) {
    if (!order.includes(id)) order.push(id);
  }
  const hidden = (Array.isArray(settings.detail_hidden_sections) ? settings.detail_hidden_sections : [])
    .filter((id) => DETAIL_SECTION_IDS.includes(id));
  const episodeStyle = settings.episode_card_style === 'list' ? 'list' : 'horizontal';
  return { order, hidden, episodeStyle };
}

function detailSectionEnabled(id) {
  const { hidden } = detailLayoutSettings();
  return !hidden.includes(id);
}

// Monta o corpo da tela de detalhes na ordem escolhida, pulando seções ocultas
// e vazias. `blocks` é um mapa id -> HTML.
function orderedDetailHtml(blocks) {
  const { order, hidden } = detailLayoutSettings();
  return order
    .filter((id) => !hidden.includes(id))
    .map((id) => blocks[id] || '')
    .join('');
}

function detailEpisodeStyle() {
  return detailLayoutSettings().episodeStyle;
}

function applyDetailEpisodeStyleToGrid(grid) {
  if (!grid) return;
  grid.classList.toggle('is-list', detailEpisodeStyle() === 'list');
}

function syncDetailEpisodeStyleButtons() {
  const isList = detailEpisodeStyle() === 'list';
  document.querySelectorAll('[data-episode-style]').forEach((btn) => {
    btn.classList.toggle('active', btn.dataset.episodeStyle === (isList ? 'list' : 'horizontal'));
    btn.setAttribute('aria-pressed', btn.classList.contains('active') ? 'true' : 'false');
  });
  document.querySelectorAll('.episodes-grid').forEach(applyDetailEpisodeStyleToGrid);
}

async function saveDetailLayoutPatch(patch) {
  if (typeof persistSettingsPatch !== 'function') return;
  try {
    await persistSettingsPatch(patch);
    const status = document.getElementById('detail-sections-status');
    if (status) status.textContent = 'Saved.';
  } catch (error) {
    const status = document.getElementById('detail-sections-status');
    if (status) status.textContent = String(error);
  }
}

function moveDetailSection(id, direction) {
  const { order } = detailLayoutSettings();
  const index = order.indexOf(id);
  if (index < 0) return;
  const target = direction === 'up' ? index - 1 : index + 1;
  if (target < 0 || target >= order.length) return;
  if (detailSectionDef(order[target])?.fixed || detailSectionDef(id)?.fixed) return;
  const next = [...order];
  [next[index], next[target]] = [next[target], next[index]];
  saveDetailLayoutPatch({ detail_sections: next }).then(() => {
    renderDetailLayoutSettings();
    document.querySelector(`[data-detail-section="${id}"] .detail-grip`)?.focus();
  });
}

function toggleDetailSection(id) {
  const { hidden } = detailLayoutSettings();
  const next = hidden.includes(id) ? hidden.filter((item) => item !== id) : [...hidden, id];
  saveDetailLayoutPatch({ detail_hidden_sections: next }).then(renderDetailLayoutSettings);
}

function renderDetailLayoutSettings() {
  const list = document.getElementById('detail-sections-list');
  if (!list) return;
  const { order, hidden } = detailLayoutSettings();
  // Editable sections come first in settings. Fixed sections retain their display order.
  const rows = [...order.filter(id => !detailSectionDef(id).fixed), ...order.filter(id => detailSectionDef(id).fixed)];
  list.innerHTML = rows.map(id => {
    const def = detailSectionDef(id);
    const visible = !hidden.includes(id);
    return `<div class="nv-row" data-detail-section="${id}">\r\n      <span class="nv-copy"><span class="nv-title">${def.label}</span>\r\n        <span class="nv-desc">${def.desc}${def.fixed ? ' (stays at top)' : ''}</span>\r\n        <small>${visible ? 'Visible' : 'Hidden'}</small>\r\n      </span>\r\n      <label class="nuvio-switch"><input type="checkbox" aria-label="Show ${def.label}" ${visible ? 'checked' : ''}><span class="nuvio-switch-track"></span></label>\r\n      ${def.fixed ? '' : `<button class="detail-grip" type="button" aria-label="Reorder ${def.label}" title="Drag or use the up and down arrow keys">☰</button>`}\r\n    </div>`;
  }).join('');

  list.querySelectorAll('[data-detail-section]').forEach(row => {
    const id = row.dataset.detailSection;
    row.querySelector('input').onchange = () => toggleDetailSection(id);
    const grip = row.querySelector('.detail-grip');
    if (!grip) return;
    grip.onkeydown = event => {
      if (!['ArrowUp', 'ArrowDown'].includes(event.key)) return;
      event.preventDefault();
      moveDetailSection(id, event.key === 'ArrowUp' ? 'up' : 'down');
    };
    grip.onpointerdown = event => {
      if (event.button === 0) grip.setPointerCapture(event.pointerId);
    };
    grip.onpointerup = event => {
      if (!grip.hasPointerCapture(event.pointerId)) return;
      const target = document.elementFromPoint(event.clientX, event.clientY)?.closest('[data-detail-section]');
      if (!target || !list.contains(target) || target === row || detailSectionDef(target.dataset.detailSection).fixed) return;
      const next = [...order];
      next.splice(next.indexOf(id), 1);
      next.splice(order.indexOf(target.dataset.detailSection), 0, id);
      saveDetailLayoutPatch({ detail_sections: next }).then(renderDetailLayoutSettings);
    };
  });

  syncDetailEpisodeStyleButtons();
}

document.querySelectorAll('[data-episode-style]').forEach((btn) => {
  btn.addEventListener('click', () => {
    saveDetailLayoutPatch({ episode_card_style: btn.dataset.episodeStyle }).then(syncDetailEpisodeStyleButtons);
  });
});

document.getElementById('btn-detail-sections-reset')?.addEventListener('click', () => {
  saveDetailLayoutPatch({
    detail_sections: [...DETAIL_SECTION_IDS],
    detail_hidden_sections: [],
  }).then(() => {
    renderDetailLayoutSettings();
    const status = document.getElementById('detail-sections-status');
    if (status) status.textContent = 'Reset to default.';
  });
});
