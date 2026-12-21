'use strict';

const liveFormats = (() => {
  const defaultHeaders = { 'User-Agent': 'VLC/3.0.0 LibVLC/3.0.0' };
  const STALKER_USER_AGENT =
    'Mozilla/5.0 (QtEmbedded; U; Linux; MAG254; en) AppleWebKit/533.3 (KHTML, like Gecko) MAG200 stbapp ver: 4 rev: 2721 Mobile Safari/533.3';

  function http(value, base) {
    if (!value) return '';
    try {
      const url = new URL(String(value).trim(), base || undefined);
      return ['http:', 'https:'].includes(url.protocol) ? url.href : '';
    } catch {
      return '';
    }
  }

  function attrs(line) {
    return Object.fromEntries(
      Array.from(String(line || '').matchAll(/([\w-]+)="([^"]*)"/g), m => [m[1].toLowerCase(), m[2]])
    );
  }

  function isLikelyCategoryHeading(name) {
    const normalized = String(name || '').trim();
    return normalized.length >= 8 && /^\s*#+\s*.+\s*#+\s*$/.test(normalized);
  }

  function looksLikeDirectVideoUrl(url) {
    const normalized = String(url || '').split('#')[0].split('?')[0].toLowerCase();
    if (normalized.endsWith('.m3u') || normalized.endsWith('.m3u8')) return false;
    return ['.mp4', '.mkv', '.webm', '.mov', '.avi', '.ts', '.mpeg', '.mpg'].some(ext => normalized.endsWith(ext));
  }

  function playlist(rawText, base) {
    const text = String(rawText || '').replace(/^\uFEFF/, '');
    const lines = text.trim().split(/\r?\n/).map(s => s.trim());
    if (lines.some(line => /^#EXT-X-/i.test(line))) {
      if (!base) throw Error('For this HLS manifest, enter the stream URL.');
      let fallbackName = 'Live stream';
      try {
        fallbackName = new URL(base).pathname.split('/').pop() || 'Live stream';
      } catch {}
      return {
        channels: [{ name: fallbackName, url: base, group: 'Direct stream', headers: { ...defaultHeaders } }],
        guide: '',
      };
    }

    let meta = {};
    let name = '';
    let extGrp = '';
    let headers = { ...defaultHeaders };
    const channels = [];
    const seen = new Set();

    for (const line of lines) {
      if (!line) continue;
      if (line.startsWith('#EXTINF:')) {
        meta = attrs(line);
        name = line.replace(/"[^"]*"/g, '').split(',').slice(1).join(',').trim();
        extGrp = '';
      } else if (/^#EXTGRP:/i.test(line)) {
        extGrp = line.slice(8).trim();
      } else if (/^#EXTVLCOPT:http-(user-agent|referrer)=/i.test(line)) {
        const eq = line.indexOf('=');
        const val = line.slice(eq + 1).trim();
        if (val && !/[\r\n]/.test(val)) {
          headers[line.slice(0, eq).toLowerCase().endsWith('referrer') ? 'Referer' : 'User-Agent'] = val;
        }
      } else if (!line.startsWith('#')) {
        const [address, options] = line.split('|');
        if (options) {
          for (const [key, value] of new URLSearchParams(options)) {
            const canonical = ['User-Agent', 'Referer', 'Origin', 'Cookie', 'Authorization']
              .find(h => h.toLowerCase() === key.toLowerCase());
            if (canonical && !/[\r\n]/.test(value)) headers[canonical] = value;
          }
        }
        const candidate = /^https?:\/\//i.test(address) || /^#EXTM3U/i.test(lines[0] || '') || Boolean(name);
        const url = candidate && http(address, base);
        const channelName = (name || meta['tvg-name'] || 'Live stream').trim();
        if (url && !seen.has(url) && !isLikelyCategoryHeading(channelName)) {
          channels.push({
            url,
            name: channelName,
            group: (meta['group-title'] || meta['tvg-group'] || extGrp || '').trim(),
            logo: http(meta['tvg-logo'], base),
            epg: (meta['tvg-id'] || '').trim(),
            headers,
          });
          seen.add(url);
        }
        meta = {};
        name = '';
        extGrp = '';
        headers = { ...defaultHeaders };
      }
    }

    if (!channels.length && base && looksLikeDirectVideoUrl(base)) {
      let fallbackName = 'Live stream';
      try {
        fallbackName = decodeURIComponent(new URL(base).pathname.split('/').pop() || '') || 'Live stream';
      } catch {}
      channels.push({
        url: base,
        name: fallbackName,
        group: 'Direct stream',
        logo: '',
        epg: '',
        headers: { ...defaultHeaders },
      });
    }

    const head = attrs(lines[0] || '');
    const guideRaw = (head['url-tvg'] || head['x-tvg-url'] || '').split(',')[0];
    return { channels, guide: http(guideRaw, base) };
  }

  async function xtream(source, fetchDoc) {
    const address = http(source.url);
    if (!address) throw Error('Enter an HTTP or HTTPS URL for the server.');
    const server = new URL(address);
    server.search = '';
    server.hash = '';
    server.pathname = server.pathname.replace(/\/player_api\.php\/?$/i, '').replace(/\/?$/, '/');
    const api = new URL('player_api.php', server);
    api.search = new URLSearchParams({ username: source.user, password: source.pass });

    async function request(action) {
      const endpoint = new URL(api);
      endpoint.searchParams.set('action', action);
      const data = JSON.parse((await fetchDoc(endpoint.href)).body);
      if (!Array.isArray(data)) {
        if (data && Array.isArray(data.data)) return data.data;
        throw Error('Invalid Xtream response. Check the credentials.');
      }
      return data;
    }

    const [groups, streams] = await Promise.all([
      request('get_live_categories'),
      request('get_live_streams'),
    ]);
    const categories = new Map(
      groups.map(g => [String(g.category_id ?? g.id), String(g.category_name || g.name || '').trim()])
    );
    const channels = [];
    const seen = new Set();
    for (const stream of streams) {
      const id = stream.stream_id ?? stream.id;
      if (id == null || !stream.name) continue;
      const path = [source.user, source.pass, String(id)].map(encodeURIComponent).join('/');
      const ext = String(stream.container_extension || 'ts').trim().replace(/^\./, '') || 'ts';
      const url = http(stream.direct_source) || new URL('live/' + path + '.' + encodeURIComponent(ext), server).href;
      if (seen.has(url)) continue;
      seen.add(url);
      channels.push({
        url,
        name: String(stream.name).trim(),
        group: categories.get(String(stream.category_id)) || '',
        epg: String(stream.epg_channel_id || stream.tvg_id || '').trim(),
        logo: http(stream.stream_icon || stream.logo),
        headers: { ...defaultHeaders },
      });
    }
    const guide = new URL('xmltv.php', server);
    guide.search = api.search;
    return { channels, guide: guide.href };
  }

  // --- Stalker Portal (ported from LiveTvRepositoryStalker in NuvioMobile-Enhanced) ---
  function normalizeStalker(source) {
    const rawUrl = String(source.url || '').trim().replace(/\/+$/, '');
    return {
      url: rawUrl,
      mac: String(source.mac || '').trim().toUpperCase(),
      user: String(source.user || '').trim(),
      pass: String(source.pass || '').trim(),
    };
  }

  function stalkerPortalEndpoint(portalUrl) {
    const normalized = String(portalUrl || '').trim().replace(/\/+$/, '');
    if (/portal\.php$/i.test(normalized) || /portal\.php\?/i.test(normalized)) {
      return normalized;
    }
    return normalized + '/portal.php';
  }

  function stalkerPortalBaseUrl(portalUrl) {
    const raw = String(portalUrl || '').trim();
    const idx = raw.toLowerCase().indexOf('/portal.php');
    const base = (idx >= 0 ? raw.slice(0, idx) : raw).replace(/\/+$/, '');
    return base + '/c/';
  }

  function stalkerBaseHeaders(settings) {
    return {
      'User-Agent': STALKER_USER_AGENT,
      'X-User-Agent': 'Model: MAG254; Link: Ethernet',
      'Referer': stalkerPortalBaseUrl(settings.url),
      'Cookie': `mac=${settings.mac}; stb_lang=en; timezone=UTC`,
    };
  }

  function stalkerPlaybackHeaders(settings, token) {
    const headers = stalkerBaseHeaders(settings);
    if (token) headers['Authorization'] = `Bearer ${token}`;
    return headers;
  }

  function toStalkerPlayableUrl(cmd) {
    return String(cmd || '')
      .trim()
      .replace(/^ffmpeg\s+/i, '')
      .replace(/^auto\s+/i, '')
      .split(/\s+/)[0]
      .trim();
  }

  async function stalkerRequest(settings, token, type, action, extraParams, fetchDoc) {
    const endpoint = stalkerPortalEndpoint(settings.url);
    const params = new URLSearchParams();
    params.set('type', type);
    params.set('action', action);
    params.set('JsHttpRequest', '1-xml');
    if (token) params.set('token', token);
    if (settings.user) params.set('login', settings.user);
    if (settings.pass) params.set('password', settings.pass);
    if (extraParams) {
      for (const [k, v] of Object.entries(extraParams)) {
        if (v !== undefined && v !== null) params.set(k, String(v));
      }
    }
    const sep = endpoint.includes('?') ? '&' : '?';
    const url = endpoint + sep + params.toString();
    const headers = stalkerBaseHeaders(settings);
    if (token) headers['Authorization'] = `Bearer ${token}`;
    const doc = await fetchDoc(url, headers);
    const parsed = JSON.parse(doc.body);
    return parsed && typeof parsed.js === 'object' && parsed.js !== null ? parsed.js : parsed;
  }

  async function stalkerHandshake(rawSettings, fetchDoc) {
    const settings = normalizeStalker(rawSettings);
    const js = await stalkerRequest(settings, '', 'stb', 'handshake', null, fetchDoc);
    const token = String(js?.token || '').trim();
    if (!token) throw Error('Stalker Portal token unavailable.');
    return { settings, token };
  }

  async function stalkerLoad(rawSettings, fetchDoc) {
    const settings = normalizeStalker(rawSettings);
    if (!http(settings.url) || !settings.mac) {
      throw Error('Enter an HTTP/HTTPS portal URL and the MAC address.');
    }
    const { token } = await stalkerHandshake(settings, fetchDoc);
    const genresJs = await stalkerRequest(settings, token, 'itv', 'get_genres', null, fetchDoc).catch(() => null);
    const genres = new Map();
    const genreList = Array.isArray(genresJs?.data) ? genresJs.data : (Array.isArray(genresJs) ? genresJs : []);
    for (const g of genreList) {
      const id = String(g?.id ?? g?.alias ?? '').trim();
      const title = String(g?.title || g?.name || '').trim();
      if (id && title) genres.set(id, title);
    }

    const playbackHeaders = stalkerPlaybackHeaders(settings, token);
    const channels = [];
    const seen = new Set();

    for (let page = 1; page <= 20; page += 1) {
      const pageJs = await stalkerRequest(
        settings,
        token,
        'itv',
        'get_ordered_list',
        { p: String(page) },
        fetchDoc
      );
      const data = Array.isArray(pageJs?.data) ? pageJs.data : [];
      if (!data.length) break;

      for (let i = 0; i < data.length; i += 1) {
        const item = data[i];
        if (!item || typeof item !== 'object') continue;
        const name = String(item.name || item.title || '').trim();
        const command = String(item.cmd || item.mc_cmd || item.url || '').trim();
        if (!name || !command) continue;
        const streamUrl = toStalkerPlayableUrl(command);
        if (!streamUrl) continue;
        const id = String(item.id || `stalker-${page}-${i}-${streamUrl}`);
        if (seen.has(id)) continue;
        seen.add(id);
        const genreId = String(item.tv_genre_id ?? item.genre_id ?? '').trim();
        channels.push({
          id,
          url: streamUrl,
          name,
          group: genres.get(genreId) || '',
          epg: String(item.xmltv_id || item.tvg_id || '').trim(),
          logo: http(item.logo || item.logo_url, stalkerPortalBaseUrl(settings.url)),
          headers: playbackHeaders,
          stalkerCommand: command,
        });
      }
    }

    return { channels, guide: '', token, settings };
  }

  async function stalkerCreateLink(rawSettings, token, command, fetchDoc) {
    const settings = normalizeStalker(rawSettings);
    let activeToken = token;
    if (!activeToken) {
      activeToken = (await stalkerHandshake(settings, fetchDoc)).token;
    }
    const call = async (tok) => {
      const js = await stalkerRequest(settings, tok, 'itv', 'create_link', { cmd: command }, fetchDoc);
      const raw = String(js?.cmd || js?.url || js?.stream_url || '').trim();
      const resolved = toStalkerPlayableUrl(raw);
      return { resolved, token: tok };
    };
    try {
      const res = await call(activeToken);
      if (res.resolved) {
        return { url: res.resolved, token: res.token, headers: stalkerPlaybackHeaders(settings, res.token) };
      }
    } catch {}
    // Retry once with a fresh handshake in case token expired
    const refreshed = await stalkerHandshake(settings, fetchDoc);
    const retry = await call(refreshed.token);
    return {
      url: retry.resolved || toStalkerPlayableUrl(command),
      token: refreshed.token,
      headers: stalkerPlaybackHeaders(settings, refreshed.token),
    };
  }

  // --- XMLTV EPG ---
  function xmlTime(value) {
    const m = /^(\d{4})(\d\d)(\d\d)(\d\d)(\d\d)(\d\d)?(?:\s*([+-])(\d\d)(\d\d))?$/.exec(String(value || '').trim());
    if (!m) return NaN;
    const offset = ((+m[8] || 0) * 60 + (+m[9] || 0)) * (m[7] === '-' ? -1 : 1);
    return Date.UTC(+m[1], +m[2] - 1, +m[3], +m[4], +m[5] - offset, +m[6] || 0);
  }

  function programmes(text) {
    const doc = new DOMParser().parseFromString(text, 'application/xml');
    if (doc.documentElement.localName !== 'tv') throw Error('Invalid XMLTV guide.');
    const schedules = Object.create(null);
    const now = Date.now();
    const horizon = now + 48 * 3600000;

    for (const item of doc.querySelectorAll('programme')) {
      const start = xmlTime(item.getAttribute('start'));
      const stop = xmlTime(item.getAttribute('stop'));
      const ch = (item.getAttribute('channel') || '').trim();
      if (!ch || !Number.isFinite(start) || !Number.isFinite(stop)) continue;
      if (stop > now - 3600000 && start < horizon) {
        const entry = {
          start,
          stop,
          title: item.querySelector('title')?.textContent?.trim() || '',
          subtitle: item.querySelector('sub-title')?.textContent?.trim() || '',
          desc: item.querySelector('desc')?.textContent?.trim() || '',
          category: item.querySelector('category')?.textContent?.trim() || '',
        };
        (schedules[ch] ||= []).push(entry);
      }
    }

    for (const list of Object.values(schedules)) {
      list.sort((a, b) => a.start - b.start);
    }

    for (const channel of doc.querySelectorAll('channel')) {
      const entries = schedules[channel.id];
      if (!entries) continue;
      for (const label of channel.querySelectorAll('display-name')) {
        const key = (label.textContent || '').trim();
        if (key) schedules[key] ||= entries;
      }
    }

    return schedules;
  }

  return {
    playlist,
    xtream,
    stalkerLoad,
    stalkerCreateLink,
    normalizeStalker,
    programmes,
    xmlTime,
    isLikelyCategoryHeading,
  };
})();
