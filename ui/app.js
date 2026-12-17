'use strict';
/* Glass Launcher – interfejs (czysty JS, bez bundlera) */
(() => {

const api = window.api;
const reportUi = (level, msg) => { try { api.invoke('ui:log', { level, msg }); } catch { /* nic */ } };
window.addEventListener('error', (e) => reportUi('error', `${e.message} (${(e.filename || '').split('/').pop()}:${e.lineno})`));
window.addEventListener('unhandledrejection', (e) => reportUi('error', 'Nieobsłużony błąd: ' + (e.reason && (e.reason.stack || e.reason.message) || e.reason)));
const $ = (sel, el = document) => el.querySelector(sel);

// ---------------------------------------------------------------- narzędzia DOM
function h(tag, attrs, ...kids) {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs || {})) {
    if (v == null || v === false) continue;
    if (k === 'class') el.className = v;
    else if (k.startsWith('on')) el.addEventListener(k.slice(2).toLowerCase(), v);
    else if (v === true) el.setAttribute(k, '');
    else el.setAttribute(k, v);
  }
  for (const c of kids.flat(Infinity)) {
    if (c == null || c === false) continue;
    el.append(c instanceof Node ? c : document.createTextNode(String(c)));
  }
  return el;
}

const ICONS = {
  library: '<rect x="3.5" y="3.5" width="7" height="7" rx="2"/><rect x="13.5" y="3.5" width="7" height="7" rx="2"/><rect x="3.5" y="13.5" width="7" height="7" rx="2"/><rect x="13.5" y="13.5" width="7" height="7" rx="2"/>',
  add: '<path d="M12 4v11m0 0 4-4m-4 4-4-4M5 19.5h14"/>',
  console: '<path d="M4.5 7l5 5-5 5M12.5 18h7"/>',
  settings: '<path d="M4 7h9M18 7h2M4 17h3M12 17h8"/><circle cx="15.5" cy="7" r="2.3"/><circle cx="9.5" cy="17" r="2.3"/>',
  play: '<path d="M8 5.2v13.6a.8.8 0 0 0 1.2.7l11-6.8a.8.8 0 0 0 0-1.4l-11-6.8A.8.8 0 0 0 8 5.2z" fill="currentColor" stroke="none"/>',
  stop: '<rect x="6" y="6" width="12" height="12" rx="2.5" fill="currentColor" stroke="none"/>',
  folder: '<path d="M3.5 7.5A2 2 0 0 1 5.5 5.5h3.6l2 2.2h7.4a2 2 0 0 1 2 2v7.8a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2z"/>',
  more: '<circle cx="12" cy="5.5" r="1.6" fill="currentColor" stroke="none"/><circle cx="12" cy="12" r="1.6" fill="currentColor" stroke="none"/><circle cx="12" cy="18.5" r="1.6" fill="currentColor" stroke="none"/>',
  trash: '<path d="M4.5 7h15M9.5 7V5h5v2M6.5 7l.8 12h9.4l.8-12M10 11v5M14 11v5"/>',
  wrench: '<path d="M14.5 6.5a4 4 0 0 0 4.9 4.9l-9.6 9.6a2.1 2.1 0 0 1-3-3zM14.5 6.5A4 4 0 0 1 19.4 4l-2.6 2.6 1.4 1.4L20.8 5.4a4 4 0 0 1-1.4 6"/>',
  sliders: '<path d="M4 7h9M18 7h2M4 17h3M12 17h8"/><circle cx="15.5" cy="7" r="2.3"/><circle cx="9.5" cy="17" r="2.3"/>',
  search: '<circle cx="11" cy="11" r="6.5"/><path d="m20 20-3.8-3.8"/>',
  alert: '<path d="M12 4 3 19.5h18z"/><path d="M12 10v4.5M12 17.2v.1"/>',
  gem: '<path d="M6.5 4h11l3.5 5-9 11L3 9z"/><path d="M3 9h18M9.5 4 8 9l4 11 4-11-1.5-5"/>',
  copy: '<rect x="8.5" y="8.5" width="11" height="11" rx="2.5"/><path d="M15.5 8.5v-1a2.5 2.5 0 0 0-2.5-2.5H7A2.5 2.5 0 0 0 4.5 7.5V13a2.5 2.5 0 0 0 2.5 2.5h1.5"/>',
  eraser: '<path d="m8 18-3.3-3.3a1.8 1.8 0 0 1 0-2.5L12.5 4.4a1.8 1.8 0 0 1 2.5 0l4.6 4.6a1.8 1.8 0 0 1 0 2.5L13 18zM8 18h11"/>',
  eye: '<path d="M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12z"/><circle cx="12" cy="12" r="2.8"/>',
  external: '<path d="M14 4.5h5.5V10M19.5 4.5 11 13M17 14v4a1.5 1.5 0 0 1-1.5 1.5h-9A1.5 1.5 0 0 1 5 18V9A1.5 1.5 0 0 1 6.5 7.5H10"/>',
  check: '<path d="m5 12.5 4.5 4.5L19 7.5"/>',
  x: '<path d="M6 6l12 12M18 6 6 18"/>',
  compass: '<circle cx="12" cy="12" r="8.5"/><path d="m15.5 8.5-2 5-5 2 2-5z"/>',
  plus: '<path d="M12 5v14M5 12h14"/>',
  back: '<path d="M14.5 6 8.5 12l6 6"/>',
  cube: '<path d="M12 3.5 19.5 8v8L12 20.5 4.5 16V8z"/><path d="M4.5 8 12 12.5 19.5 8M12 12.5v8"/>',
  'cloud-up': '<path d="M7 18.5a4.5 4.5 0 0 1-.6-8.96A6 6 0 0 1 18 9.5a4.5 4.5 0 0 1-.5 9"/><path d="M12 19.5v-8m0 0-3 3m3-3 3 3"/>',
  'cloud-down': '<path d="M7 18.5a4.5 4.5 0 0 1-.6-8.96A6 6 0 0 1 18 9.5a4.5 4.5 0 0 1-.5 9"/><path d="M12 11.5v8m0 0-3-3m3 3 3-3"/>',
  'cloud-sync': '<path d="M7 18.5a4.5 4.5 0 0 1-.6-8.96A6 6 0 0 1 18 9.5a4.5 4.5 0 0 1-.5 9"/><path d="M9.5 13.5h5l-1.5-1.5M14.5 16.5h-5l1.5 1.5"/>',
  refresh: '<path d="M19.5 12a7.5 7.5 0 1 1-2.3-5.4M19.5 4.5v4h-4"/>',
  gamepad: '<rect x="3" y="7" width="18" height="11" rx="4"/><path d="M8 10.5v4M6 12.5h4M15.5 11.5h.01M18 14h.01"/>',
  'arrow-up': '<path d="M12 19V5m0 0-5 5m5-5 5 5"/>',
  'arrow-down': '<path d="M12 5v14m0 0 5-5m-5 5-5-5"/>',
  user: '<circle cx="12" cy="8.5" r="3.8"/><path d="M4.5 20a7.5 7.5 0 0 1 15 0"/>',
  info: '<circle cx="12" cy="12" r="8.5"/><path d="M12 11v5.5M12 7.8v.1"/>',
  server: '<rect x="4" y="4.5" width="16" height="6" rx="2"/><rect x="4" y="13.5" width="16" height="6" rx="2"/><path d="M8 7.5h.01M8 16.5h.01"/>',
  history: '<path d="M4 12a8 8 0 1 0 2.6-5.9M4 4.5v4h4"/><path d="M12 8v4.2l2.8 1.8"/>',
  download: '<path d="M12 4v11m0 0 4-4m-4 4-4-4M5 19.5h14"/>',
  chevron: '<path d="m9 6 6 6-6 6"/>',
  image: '<rect x="3.5" y="4.5" width="17" height="15" rx="3"/><circle cx="9" cy="10" r="1.7"/><path d="m4 17 5-4.5 3.5 3 3-2.5L20 17"/>',
  clock: '<circle cx="12" cy="12" r="8.5"/><path d="M12 7.5V12l3 2"/>',
};
function svg(name, extra = '') {
  const t = document.createElement('template');
  const filled = name === 'play' || name === 'stop' || name === 'more';
  t.innerHTML = `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" ${extra}>${ICONS[name] || ''}</svg>`;
  void filled;
  return t.content.firstChild;
}

// ---------------------------------------------------------------- stan
const S = {
  view: 'library',
  config: { account: { type: 'offline', name: 'Gracz' } },
  instances: [],
  paths: {},
  totalRam: 8192,
  task: null,
  running: null,
  logs: [],
  gameLines: [], gameReady: false, gameSince: 0, launching: null, settingsTab: 'account', animate: false,
  openInstance: null,
  packUpd: {}, snaps: {}, servers: [], srvStatus: {}, queue: [], sel: new Set(), shots: {},
  lib: { q: '', sort: 'recent', collapsed: new Set() },
  instTab: 'mod',
  instFilter: '',
  mods: {},
  meta: { mc: null, loaders: {} },
  discover: { source: '', kind: 'modpack', query: '', sort: 'popular', results: [], total: 0, loading: false, error: '', key: '', ctxInst: null, onlyCompatible: true, token: 0 },
};

// ---------------------------------------------------------------- formatowanie
const LOC = () => (window.I18N && window.I18N.lang === 'en' ? 'en-GB' : 'pl-PL');
const plural = (n, one, few, many) => (n === 1 ? one : n % 10 >= 2 && n % 10 <= 4 && (n % 100 < 12 || n % 100 > 14) ? few : many);
const fmtDate = (iso) => { try { return new Date(iso).toLocaleDateString(LOC(), { day: 'numeric', month: 'short', year: 'numeric' }); } catch { return ''; } };
const fmtCompact = (n) => new Intl.NumberFormat(LOC(), { notation: 'compact', maximumFractionDigits: 1 }).format(n || 0);
const fmtBytes = (b) => {
  if (b >= 1073741824) return (b / 1073741824).toLocaleString(LOC(), { maximumFractionDigits: 1 }) + ' GB';
  if (b >= 1048576) return Math.round(b / 1048576).toLocaleString(LOC()) + ' MB';
  return Math.max(1, Math.round(b / 1024)).toLocaleString(LOC()) + ' KB';
};
const fmtGb = (mb) => (mb / 1024).toLocaleString(LOC(), { maximumFractionDigits: 1, minimumFractionDigits: 1 }) + ' GB';
const loaderName = (l) => ({ forge: 'Forge', neoforge: 'NeoForge', fabric: 'Fabric', quilt: 'Quilt' }[String(l).toLowerCase()] || l);
function cmpVersions(a, b) {
  const pa = a.split('.').map(Number), pb = b.split('.').map(Number);
  for (let i = 0; i < Math.max(pa.length, pb.length); i++) { const d = (pb[i] || 0) - (pa[i] || 0); if (d) return d; }
  return 0;
}

// ---------------------------------------------------------------- komunikacja z procesem głównym
async function call(channel, arg, opts = {}) {
  const r = await api.invoke(channel, arg);
  if (!r.ok) {
    if (opts.quiet) { /* błąd pokaże wywołujący */ }
    else if (r.cancelled) toast('Anulowano.', 'warn');
    else toast(r.error || 'Nieznany błąd', 'error', { label: 'Szczegóły', run: () => setView('console') });
    const err = new Error(r.error);
    err.cancelled = r.cancelled;
    throw err;
  }
  return r.data;
}

// ---------------------------------------------------------------- toasty / menu / modal
function toast(text, kind = 'info', action) {
  const el = h('div', { class: 'toast ' + kind, role: 'alert' }, h('p', {}, text), action && h('button', { onclick: () => { action.run(); el.remove(); } }, action.label));
  $('#toasts').append(el);
  setTimeout(() => { el.classList.add('leaving'); setTimeout(() => el.remove(), 280); }, kind === 'error' ? 9000 : 6000);
}

let openMenuEl = null;
function closeMenu() { if (openMenuEl) { openMenuEl.remove(); openMenuEl = null; } }
function openMenu(anchor, items) {
  closeMenu();
  const menu = h('div', { class: 'menu', role: 'menu' }, items.map((it) =>
    h('button', { class: it.danger ? 'danger' : '', role: 'menuitem', onclick: () => { closeMenu(); it.run(); } }, svg(it.icon), it.label)));
  document.body.append(menu);
  const r = anchor.getBoundingClientRect();
  const mh = menu.offsetHeight, mw = menu.offsetWidth;
  menu.style.left = Math.min(window.innerWidth - mw - 12, Math.max(12, r.right - mw)) + 'px';
  menu.style.top = (r.bottom + 8 + mh > window.innerHeight ? Math.max(12, r.top - mh - 8) : r.bottom + 8) + 'px';
  openMenuEl = menu;
  setTimeout(() => document.addEventListener('mousedown', function off(e) {
    if (!menu.contains(e.target)) { closeMenu(); document.removeEventListener('mousedown', off, true); }
  }, true), 0);
}

function openModal(build) {
  const root = $('#modal-root');
  const overlay = h('div', { class: 'overlay' });
  const modal = h('div', { class: 'modal glass', role: 'dialog', 'aria-modal': 'true' });
  const prevFocus = document.activeElement;
  const onKey = (e) => {
    if (e.key === 'Escape') { close(); return; }
    if (e.key !== 'Tab') return;
    const f = [...modal.querySelectorAll('button, input, select, textarea, summary, [tabindex]:not([tabindex="-1"])')].filter((x) => !x.disabled && !x.hidden && x.offsetParent !== null);
    if (!f.length) return;
    const first = f[0], last = f[f.length - 1];
    if (!modal.contains(document.activeElement)) { e.preventDefault(); first.focus(); }
    else if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last.focus(); }
    else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus(); }
  };
  const close = () => { overlay.remove(); document.removeEventListener('keydown', onKey); try { if (prevFocus && prevFocus.isConnected) prevFocus.focus(); } catch { /* brak */ } };
  overlay.addEventListener('mousedown', (e) => { if (e.target === overlay) close(); });
  document.addEventListener('keydown', onKey);
  build(modal, close);
  overlay.append(modal);
  root.append(overlay);
  const title = modal.querySelector('h2');
  if (title) modal.setAttribute('aria-label', title.textContent);
  setTimeout(() => { if (!modal.contains(document.activeElement)) { const f = modal.querySelector('input:not([type=checkbox]), textarea') || modal.querySelector('.btn.primary, .btn'); if (f) f.focus(); } }, 40);
  return close;
}

// ---------------------------------------------------------------- komponenty
function logoEl(url, name, emoji, hue) {
  const letter = emoji || (name || '?').trim().charAt(0).toUpperCase();
  const ph = () => h('div', { class: 'ph' + (emoji ? ' emoji' : ''), style: hue != null ? `background:linear-gradient(135deg,hsl(${hue} 62% 46%),hsl(${(hue + 48) % 360} 58% 36%))` : null }, letter);
  const box = h('div', { class: 'logo' });
  if (url) {
    const img = h('img', { src: url, alt: '', referrerpolicy: 'no-referrer', loading: 'lazy' });
    img.addEventListener('error', () => img.replaceWith(ph()));
    box.append(img);
  } else box.append(ph());
  return box;
}
const chip = (text, kind = '') => h('span', { class: 'chip ' + kind }, text);

function dropdown({ items, value, onChange, placeholder = 'Wybierz…', disabled = false }) {
  const wrap = h('div', { class: 'dd' });
  const current = items.find((i) => String(i.value) === String(value));
  const btn = h('button', { class: 'dd-btn', type: 'button', 'aria-haspopup': 'listbox', disabled }, current ? current.label : placeholder);
  let panel = null;
  const close = () => { if (panel) { panel.remove(); panel = null; document.removeEventListener('mousedown', outside, true); } };
  const outside = (e) => { if (!wrap.contains(e.target)) close(); };
  btn.addEventListener('click', () => {
    if (panel) return close();
    panel = h('div', { class: 'dd-panel', role: 'listbox' }, items.map((it) =>
      h('button', {
        class: 'dd-item', type: 'button', role: 'option', 'aria-selected': String(it.value) === String(value) ? 'true' : 'false',
        onclick: () => { close(); onChange(it.value); },
      }, it.label, it.sub && h('small', {}, it.sub))));
    panel.addEventListener('keydown', (e) => {
      const els = [...panel.querySelectorAll('.dd-item')];
      const i = els.indexOf(document.activeElement);
      if (e.key === 'ArrowDown') { e.preventDefault(); els[Math.min(els.length - 1, i + 1)]?.focus(); }
      if (e.key === 'ArrowUp') { e.preventDefault(); els[Math.max(0, i - 1)]?.focus(); }
      if (e.key === 'Escape') { e.stopPropagation(); close(); btn.focus(); }
    });
    wrap.append(panel);
    document.addEventListener('mousedown', outside, true);
    const sel = panel.querySelector('[aria-selected=true]') || panel.firstChild;
    sel?.scrollIntoView({ block: 'center' });
    sel?.focus();
  });
  wrap.append(btn);
  return wrap;
}

function rangeControl({ min, max, step, value, onInput, format }) {
  const out = h('span', {}, format(value));
  const input = h('input', { type: 'range', min, max, step, value });
  const paint = () => input.style.setProperty('--p', ((input.value - min) / (max - min)) * 100 + '%');
  input.addEventListener('input', () => { out.textContent = format(Number(input.value)); paint(); onInput(Number(input.value)); });
  paint();
  return { out, input };
}

function toggle(checked, onChange, label) {
  const b = h('button', { class: 'switch', type: 'button', role: 'switch', 'aria-checked': String(!!checked), 'aria-label': label });
  b.addEventListener('click', () => { const v = b.getAttribute('aria-checked') !== 'true'; b.setAttribute('aria-checked', String(v)); onChange(v); });
  return b;
}

function pageHead(title, sub, right) {
  return h('div', { class: 'page-head' }, h('div', {}, h('h1', {}, title), sub && h('p', {}, sub)), right);
}

function debounce(fn, ms) { let t; return (...a) => { clearTimeout(t); t = setTimeout(() => fn(...a), ms); }; }
const saveConfig = debounce(async (patch) => { try { S.config = await call('config:set', patch); renderRail(); } catch {} }, 350);

// ---------------------------------------------------------------- nawigacja
const NAV = [
  { id: 'game', label: 'Gra', icon: 'gamepad' },
  { id: 'library', label: 'Biblioteka', icon: 'library' },
  { id: 'discover', label: 'Odkrywaj', icon: 'compass' },
  { id: 'saves', label: 'Zapisy', icon: 'cloud-sync' },
  { id: 'servers', label: 'Serwery', icon: 'server' },
  { id: 'console', label: 'Konsola', icon: 'console' },
  { id: 'settings', label: 'Ustawienia', icon: 'settings' },
];
const G = { timer: null, paint: null };
function setView(v, opts = {}) {
  if (v === 'instance') { S.openInstance = opts.id || S.openInstance; S.instTab = opts.tab || 'mod'; S.instFilter = ''; }
  S.view = v; S.animate = true; closeMenu(); renderRail(); renderView();
}

function avatarEl(name, size = 44) {
  const box = h('span', { class: 'av', style: `--s:${size}px` });
  const letter = (name || 'G').charAt(0).toUpperCase();
  const img = h('img', { src: `https://minotar.net/helm/${encodeURIComponent(name || 'Steve')}/${Math.min(160, size * 2)}.png`, alt: '', referrerpolicy: 'no-referrer' });
  img.addEventListener('error', () => { img.remove(); box.textContent = letter; });
  box.append(img);
  return box;
}

function accountBody(afterChange, showMs = true) {
  const box = h('div', {});
  const paint = () => {
    const c = S.config, acc = c.account || {}, isMs = acc.type === 'microsoft';
    const err = h('div', { class: 'acct-err' });
    const act = async (ch, arg) => {
      err.textContent = '';
      try { const r = await call(ch, arg, { quiet: true }); S.config = r.config || r; renderRail(); if (afterChange) afterChange(); paint(); }
      catch (e) { err.textContent = e.message || 'Błąd'; }
    };
    const row = (name, sub, active, pick, remove) => h('div', { class: 'acct-row' + (active ? ' active' : '') },
      h('button', { class: 'acct-pick', onclick: pick, title: name }, avatarEl(name, 34), h('span', { class: 'acct-t' }, h('b', {}, name), h('small', {}, sub)), active ? svg('check') : null),
      remove ? h('button', { class: 'acct-x', 'aria-label': 'Usuń nick ' + name, title: 'Usuń z listy', onclick: (e) => { e.stopPropagation(); remove(); } }, svg('x')) : null);
    const nicks = [...(c.nicks || [])];
    if (!isMs && acc.name && !nicks.includes(acc.name)) nicks.unshift(acc.name);
    const input = h('input', { class: 'field', placeholder: 'Nowy nick (3–16 znaków)', maxlength: 16, spellcheck: 'false', 'aria-label': 'Nowy nick' });
    const add = () => { if (input.value.trim()) act('auth:offline', { name: input.value }); };
    input.addEventListener('keydown', (e) => { if (e.key === 'Enter') add(); });
    box.replaceChildren(
      c.msProfile && showMs ? h('div', {}, h('div', { class: 'acct-sec' }, 'Konto Microsoft'), row(c.msProfile.name, 'Gra online', isMs, () => act('auth:useMicrosoft'))) : null,
      h('div', {}, h('div', { class: 'acct-sec' }, 'Nicki offline'),
        nicks.length ? h('div', { class: 'nick-list' }, nicks.map((n) => row(n, 'Gra jednoosobowa', !isMs && acc.name === n, () => act('auth:offline', { name: n }), () => act('auth:removeNick', { name: n })))) : h('p', { class: 'hint', style: 'margin:6px 8px' }, 'Brak zapisanych nicków.'),
        h('div', { class: 'acct-add' }, input, h('button', { class: 'btn icon-btn', 'aria-label': 'Dodaj nick', title: 'Dodaj i użyj', onclick: add }, svg('plus')))),
      err);
  };
  paint();
  return box;
}

function openAccount(anchor) {
  const was = openMenuEl && openMenuEl.classList.contains('acct-pop');
  closeMenu();
  if (was) return;
  const pop = h('div', { class: 'acct-pop glass', role: 'dialog', 'aria-label': 'Konto i nicki' },
    accountBody(() => {}),
    h('div', { class: 'acct-foot' }, h('button', { class: 'btn small ghost', onclick: () => { closeMenu(); S.settingsTab = 'account'; setView('settings'); } }, svg('settings'), 'Ustawienia konta')));
  document.body.append(pop);
  const r = anchor.getBoundingClientRect();
  pop.style.left = (r.right + 14) + 'px';
  pop.style.bottom = Math.max(12, window.innerHeight - r.bottom) + 'px';
  anchor.classList.add('open');
  openMenuEl = pop;
  setTimeout(() => document.addEventListener('mousedown', function off(e) {
    if (!pop.isConnected) { document.removeEventListener('mousedown', off, true); return; }
    if (!pop.contains(e.target) && !anchor.contains(e.target)) { closeMenu(); document.removeEventListener('mousedown', off, true); }
  }, true), 0);
}

function renderRail() {
  const rail = $('#rail');
  const active = S.view === 'instance' ? 'library' : S.view;
  const acc = S.config.account || { name: 'Gracz' };
  const btn = h('button', { class: 'avatar-btn', 'data-tip': `Konto: ${acc.name || 'Gracz'}`, 'aria-label': 'Konto i nicki' }, avatarEl(acc.name, 46));
  btn.addEventListener('click', () => openAccount(btn));
  rail.replaceChildren(
    ...NAV.filter((n) => n.id !== 'game' || S.running || S.launching).map((n) => h('button', { class: 'nav' + (active === n.id ? ' active' : ''), 'data-tip': n.label, 'aria-label': n.label, onclick: () => (n.id === 'discover' ? openDiscover({}) : setView(n.id)), 'aria-current': active === n.id ? 'page' : null },
      svg(n.icon), n.id === 'game' ? h('i', { class: 'pulse' }) : null)),
    h('div', { class: 'spacer' }), btn);
}

function renderView() {
  const view = $('#view');
  clearInterval(G.timer); G.paint = null;
  view.scrollTop = 0;
  const el = ({ library: viewLibrary, discover: viewDiscover, instance: viewInstance, saves: viewSaves, servers: viewServers, game: viewGame, console: viewConsole, settings: viewSettings })[S.view]();
  if (S.animate) {
    el.classList.add('view-enter');
    el.querySelectorAll('.grid, .wlist, .pgrid, .mlist').forEach((g) => [...g.children].forEach((c, i) => c.style.setProperty('--i', Math.min(i, 9))));
    S.animate = false;
  }
  view.replaceChildren(el);
  syncBusy();
  renderTask();
  renderBanner();
  if (S.view === 'console') { const pre = $('#log'); if (pre) pre.scrollTop = pre.scrollHeight; }
}

function syncBusy() {
  const v = $('#view'); if (v) v.setAttribute('aria-busy', String(Boolean(S.task)));
  document.querySelectorAll('[data-idle]').forEach((b) => {
    b.disabled = b.dataset.idle === 'game' ? Boolean(S.task) || Boolean(S.running) : false;
  });
}

// ---------------------------------------------------------------- wspólne dla instancji
const ORIGINS = { curseforge: 'CurseForge', modrinth: 'Modrinth', custom: 'Własna instancja' };
const KIND_FOLDERS = { mod: 'mods', shader: 'shaderpacks', resourcepack: 'resourcepacks' };
const KIND_LABELS = { modpack: 'Paczki', mod: 'Mody', shader: 'Shadery', resourcepack: 'Zasoby' };
const modsWord = (n) => plural(n, 'mod', 'mody', 'modów');
const accentOf = (inst) => (inst.accent != null ? inst.accent : hueOf(inst.id));
function hueOf(s) { let x = 0; for (const c of String(s)) x = (x * 31 + c.charCodeAt(0)) % 360; return x; }
function relTime(ts) {
  if (!ts) return 'Jeszcze nie grano';
  const days = Math.floor((Date.now() - ts) / 86400000);
  if (days <= 0) return 'Grano dziś';
  if (days === 1) return 'Grano wczoraj';
  if (days < 30) return `Grano ${days} dni temu`;
  return 'Grano ' + fmtDate(ts);
}
const instById = (id) => S.instances.find((i) => i.id === id);
const loaderLabel = (inst) => (inst.loader ? `${loaderName(inst.loader.type)} ${inst.loader.version}` : 'Vanilla');

async function loadMods(id) {
  try { S.mods[id] = await call('mods:list', { id }, { quiet: true }); } catch { S.mods[id] = S.mods[id] || []; }
  return S.mods[id];
}

async function play_(inst, join) {
  S.launching = inst.id; S.gameLines = []; S.gameReady = false;
  setView('game');
  try { await call('instance:play', { id: inst.id, join }); } catch { /* błąd pokazany */ }
  if (!S.running) { S.launching = null; if (S.view === 'game') setView('library'); else renderRail(); }
}
async function repair(inst) {
  try {
    const res = await call('instance:repair', { id: inst.id });
    toast(res.failures.length ? `Naprawiono, ale ${res.failures.length} ${plural(res.failures.length, 'plik wymaga', 'pliki wymagają', 'plików wymaga')} ręcznego pobrania (lista w Konsoli).` : (res.repaired ? `Naprawiono ${res.repaired} ${plural(res.repaired, 'plik', 'pliki', 'plików')}.` : 'Wszystkie pliki są na miejscu.'), res.failures.length ? 'warn' : 'ok');
  } catch {}
}
function confirmDelete(inst) {
  openModal((m, close) => m.append(
    h('h2', {}, 'Usunąć tę instancję?'),
    h('p', {}, `„${inst.name}” zostanie skasowana razem ze światami, modami i konfiguracją. Tego nie da się cofnąć.`),
    h('div', { class: 'foot' },
      h('button', { class: 'btn', onclick: close }, 'Anuluj'),
      h('button', { class: 'btn danger', onclick: async () => { close(); try { await call('instance:delete', { id: inst.id }); toast('Usunięto instancję.', 'ok'); if (S.view === 'instance') setView('library'); } catch {} } }, svg('trash'), 'Usuń'))));
}
function instanceMenu(anchor, inst) {
  openMenu(anchor, [
    { icon: 'sliders', label: 'Ustawienia instancji', run: () => setView('instance', { id: inst.id, tab: 'settings' }) },
    { icon: 'gem', label: 'Wygląd i grupa…', run: () => openAppearance(inst) },
    { icon: 'copy', label: 'Duplikuj…', run: () => openDuplicate(inst) },
    { icon: 'folder', label: 'Otwórz folder gry', run: () => call('instance:folder', { id: inst.id }).catch(() => {}) },
    { icon: 'wrench', label: 'Sprawdź i napraw pliki', run: () => repair(inst) },
    { icon: 'history', label: 'Migawki i cofanie zmian', run: () => setView('instance', { id: inst.id, tab: 'snapshots' }) },
    { icon: 'arrow-up', label: 'Eksportuj instancję…', run: () => openExport(inst) },
    { icon: 'trash', label: 'Usuń instancję', danger: true, run: () => confirmDelete(inst) },
  ]);
}
function playButton(inst, big = true) {
  return S.running === inst.id
    ? h('button', { class: 'btn danger play' + (big ? ' big' : ''), onclick: (e) => { e.stopPropagation(); call('instance:stop').catch(() => {}); } }, svg('stop'), 'Zamknij grę')
    : h('button', { class: 'btn primary play' + (big ? ' big' : ''), 'data-idle': 'game', onclick: (e) => { e.stopPropagation(); play_(inst); } }, svg('play'), 'Graj');
}

// ---------------------------------------------------------------- widok: biblioteka
function viewLibrary() {
  const n = S.instances.length;
  const root = h('div', {});
  root.append(pageHead('Biblioteka',
    n ? `${n} ${plural(n, 'instancja gotowa', 'instancje gotowe', 'instancji gotowych')} do gry.` : 'Twoje instancje Minecrafta w jednym miejscu.',
    n ? h('div', { class: 'actions' },
      h('button', { class: 'btn', onclick: openImport }, svg('download'), 'Importuj'),
      h('button', { class: 'btn', onclick: () => openDiscover({ kind: 'modpack' }) }, svg('compass'), 'Znajdź paczkę'),
      h('button', { class: 'btn primary', onclick: openCreate }, svg('plus'), 'Nowa instancja')) : null));
  if (!n) {
    root.append(h('div', { class: 'empty glass' },
      h('div', { class: 'gem' }, svg('gem')),
      h('h2', {}, 'Zacznijmy grać'),
      h('p', {}, 'Wybierz gotową paczkę modów z CurseForge albo Modrinth, albo zbuduj własną instancję od zera. Launcher sam pobierze Minecrafta, Javę i resztę.'),
      h('div', { class: 'cta' },
        h('button', { class: 'btn primary big', onclick: () => openDiscover({ kind: 'modpack' }) }, svg('compass'), 'Znajdź paczkę'),
        h('button', { class: 'btn big', onclick: openCreate }, svg('plus'), 'Utwórz własną instancję'),
        h('button', { class: 'btn big', onclick: openImport }, svg('download'), 'Importuj'))));
    return root;
  }
  const q = h('input', { class: 'field', placeholder: 'Szukaj instancji…', value: S.lib.q, 'aria-label': 'Szukaj instancji', spellcheck: 'false' });
  const sortHost = h('div', { class: 'dd-host sort' });
  const paintSort = () => sortHost.replaceChildren(dropdown({ items: LIB_SORTS, value: S.lib.sort, onChange: (v) => { S.lib.sort = v; try { localStorage.setItem('glass.sort', v); } catch { /* brak pamięci */ } paintSort(); paintGrid(); } }));
  paintSort();
  const box = h('div', { id: 'lib-grid' });
  const paintGrid = () => { box.replaceChildren(...libGrid()); syncBusy(); if (S.animate === false) { /* bez animacji przy filtrowaniu */ } };
  q.addEventListener('input', () => { S.lib.q = q.value; paintGrid(); });
  root.append(h('div', { class: 'toolbar lib-tools' }, h('div', { class: 'field-wrap grow' }, svg('search'), q), sortHost));
  root.append(box);
  paintGrid();
  return root;
}

const LIB_SORTS = [{ value: 'recent', label: 'Ostatnio grane' }, { value: 'name', label: 'Nazwa A–Z' }, { value: 'playtime', label: 'Czas gry' }, { value: 'created', label: 'Data utworzenia' }];
function libGrid() {
  const q = S.lib.q.trim().toLowerCase();
  const cmp = { recent: (a, b) => (b.lastPlayed || 0) - (a.lastPlayed || 0), name: (a, b) => a.name.localeCompare(b.name, 'pl'), playtime: (a, b) => (b.playSeconds || 0) - (a.playSeconds || 0), created: (a, b) => (b.created || 0) - (a.created || 0) }[S.lib.sort] || (() => 0);
  const list = S.instances.filter((i) => !q || `${i.name} ${i.mcVersion} ${loaderLabel(i)} ${i.group || ''}`.toLowerCase().includes(q)).sort(cmp);
  const newTile = h('button', { class: 'tile new', onclick: openCreate }, h('div', { class: 'plus' }, svg('plus')), h('div', {}, h('b', {}, 'Nowa instancja'), h('span', {}, 'Wybierz wersję i loader')));
  if (!list.length) return [h('div', { class: 'empty small glass' }, h('div', { class: 'gem' }, svg('search')), h('h3', {}, 'Nic nie pasuje'), h('p', {}, `Żadna instancja nie pasuje do „${S.lib.q}”.`), h('button', { class: 'btn', onclick: () => { S.lib.q = ''; renderView(); } }, 'Wyczyść wyszukiwanie'))];
  const groups = [...new Set(S.instances.map((i) => i.group).filter(Boolean))].sort((a, b) => a.localeCompare(b, 'pl'));
  if (!groups.length) return [h('div', { class: 'grid tiles' }, list.map(instanceTile), q ? null : newTile)];
  const out = [];
  for (const g of [...groups, '']) {
    const items = list.filter((i) => (i.group || '') === g);
    if (!items.length) continue;
    const key = g || '\u0000';
    const closed = S.lib.collapsed.has(key);
    out.push(h('section', { class: 'lib-group' + (closed ? ' closed' : '') },
      h('button', { class: 'group-title', 'aria-expanded': String(!closed), onclick: () => { closed ? S.lib.collapsed.delete(key) : S.lib.collapsed.add(key); $('#lib-grid').replaceChildren(...libGrid()); syncBusy(); } }, svg('chevron'), h('span', {}, g || 'Bez grupy'), h('i', {}, String(items.length))),
      closed ? null : h('div', { class: 'grid tiles' }, items.map(instanceTile))));
  }
  if (!q) out.push(h('div', { class: 'grid tiles' }, newTile));
  return out;
}

function instanceTile(inst, idx = 0) {
  const running = S.running === inst.id;
  const more = h('button', { class: 'btn icon-btn ghost more', 'aria-label': 'Więcej opcji', title: 'Więcej opcji' }, svg('more'));
  more.addEventListener('click', (e) => { e.stopPropagation(); instanceMenu(more, inst); });
  const stats = h('div', { class: 't-stats' },
    h('span', {}, ORIGINS[inst.origin] || 'CurseForge'),
    inst.modCount ? h('span', {}, svg('cube'), `${inst.modCount} ${modsWord(inst.modCount)}`) : null,
    inst.warnings ? h('span', { class: 'warn' }, svg('alert'), `${inst.warnings} ${plural(inst.warnings, 'problem', 'problemy', 'problemów')}`) : null,
    packUpdAvailable(inst) ? h('span', { class: 'upd', title: 'Dostępna nowa wersja paczki' }, svg('arrow-up'), 'Aktualizacja') : null,
    h('span', {}, svg('clock'), running ? 'Gra działa' : relTime(inst.lastPlayed)));
  const tile = h('article', { class: 'tile glass' + (running ? ' running' : ''), style: `--h:${accentOf(inst)}`, tabindex: '0', role: 'button', 'aria-label': `Otwórz instancję ${inst.name}` },
    h('div', { class: 't-top' }, logoEl(inst.logo, inst.name, inst.emoji, inst.accent != null ? inst.accent : null),
      h('div', { class: 't-name' }, h('h3', { title: inst.name }, inst.name), h('span', { title: `${loaderLabel(inst)} · Minecraft ${inst.mcVersion}` }, `${loaderLabel(inst)} · ${inst.mcVersion}`)),
      more),
    stats,
    playButton(inst, false));
  tile.addEventListener('click', () => setView('instance', { id: inst.id }));
  tile.addEventListener('keydown', (e) => { if (e.key === 'Enter' && e.target === tile) setView('instance', { id: inst.id }); });
  return tile;
}

// ---------------------------------------------------------------- widok: strona instancji
function viewInstance() {
  const inst = instById(S.openInstance);
  if (!inst) { queueMicrotask(() => setView('library')); return h('div'); }
  loadMods(inst.id).then(() => { if (S.view === 'instance' && S.openInstance === inst.id) renderInstPane(); });
  const more = h('button', { class: 'btn icon-btn', 'aria-label': 'Więcej opcji', title: 'Więcej opcji' }, svg('more'));
  more.addEventListener('click', () => instanceMenu(more, inst));
  const hue = accentOf(inst);
  const head = h('section', { class: 'inst-head glass', style: `--h:${hue}` },
    logoEl(inst.logo, inst.name, inst.emoji, inst.accent != null ? inst.accent : null),
    h('div', { class: 'grow' },
      h('h1', {}, inst.name),
      h('div', { class: 'chips' }, inst.group ? chip(inst.group, 'diamond') : null, chip(inst.mcVersion, 'accent'), chip(loaderLabel(inst), inst.loader ? 'diamond' : ''), chip(ORIGINS[inst.origin] || 'CurseForge'),
        inst.packVersion && inst.origin !== 'custom' ? chip(inst.packVersion) : null),
      h('p', { class: 'played' }, relTime(inst.lastPlayed) + (inst.playSeconds ? ` · łącznie ${fmtPlay(inst.playSeconds)} gry` : ''))),
    h('div', { class: 'head-actions' }, playButton(inst), more));
  const root = h('div', {}, h('button', { class: 'back', onclick: () => setView('library') }, svg('back'), 'Biblioteka'), head, h('div', { id: 'inst-banner' }), h('div', { id: 'inst-tabs' }), h('div', { id: 'inst-pane' }));
  queueMicrotask(renderInstPane);
  checkPackUpdate(inst).then(() => { if (S.view === 'instance' && S.openInstance === inst.id) { const b = $('#inst-banner'); if (b) b.replaceChildren(...[packBanner(inst)].filter(Boolean)); } });
  return root;
}

function renderInstPane() {
  const inst = instById(S.openInstance);
  const tabsBox = $('#inst-tabs'), pane = $('#inst-pane');
  if (!inst || !tabsBox || !pane) return;
  const rows = S.mods[inst.id] || [];
  const cnt = (k) => rows.filter((r) => r.kind === k).length;
  const tabs = [
    { id: 'mod', label: 'Mody', n: cnt('mod') }, { id: 'shader', label: 'Shadery', n: cnt('shader') }, { id: 'resourcepack', label: 'Zasoby', n: cnt('resourcepack') }, { id: 'screens', label: 'Zrzuty' }, { id: 'snapshots', label: 'Migawki' }, { id: 'settings', label: 'Ustawienia' },
  ];
  tabsBox.replaceChildren(h('div', { class: 'tabs', role: 'tablist' }, tabs.map((t) =>
    h('button', { class: 'tab' + (S.instTab === t.id ? ' active' : ''), role: 'tab', tabindex: S.instTab === t.id ? '0' : '-1', 'aria-selected': String(S.instTab === t.id), onclick: () => { S.instTab = t.id; S.instFilter = ''; S.sel.clear(); renderInstPane(); }, onkeydown: tabKeys },
      t.label, t.n ? h('i', {}, String(t.n)) : null))));
  const banner = $('#inst-banner');
  if (banner) banner.replaceChildren(...[packBanner(inst)].filter(Boolean));
  pane.replaceChildren(S.instTab === 'settings' ? settingsPane(inst) : S.instTab === 'snapshots' ? snapshotsPane(inst) : S.instTab === 'screens' ? screensPane(inst) : contentPane(inst, S.instTab));
  syncBusy();
}

let paintBulk = () => {};
async function bulk(inst, action) {
  const items = [...S.sel].map((k) => { const i = k.indexOf('/'); return { folder: k.slice(0, i), fileName: k.slice(i + 1) }; });
  if (!items.length) return;
  try {
    const r = await call('mods:bulk', { id: inst.id, action, items });
    S.sel.clear();
    await loadMods(inst.id);
    toast(`${{ enable: 'Włączono', disable: 'Wyłączono', remove: 'Usunięto' }[action]}: ${r.done}.` + (r.failed.length ? ` Nie udało się: ${r.failed.length}.` : ''), r.failed.length ? 'warn' : 'ok');
    if (S.view === 'instance') renderInstPane();
  } catch { /* błąd pokazany */ }
}
function openModInfo(r) {
  openModal((m, close) => {
    const body = h('div', { class: 'imp-body' }, spinner('Pobieram opis…'));
    const sub = [r.version, r.source === 'modrinth' ? 'Modrinth' : 'CurseForge', fmtBytes(r.size || 0)].filter(Boolean).join(' · ');
    m.append(h('div', { class: 'line' }, logoEl(r.icon, r.name), h('div', { class: 'grow' }, h('h2', {}, r.name), h('p', { class: 'hint', style: 'margin:2px 0 0' }, sub))), body,
      h('div', { class: 'foot' }, r.url ? h('button', { class: 'btn', onclick: () => api.invoke('shell:external', { url: r.url }) }, svg('external'), 'Strona projektu') : null, h('button', { class: 'btn ghost', onclick: close }, 'Zamknij')));
    call('mods:info', { source: r.source, kind: r.kind, projectId: r.projectId }, { quiet: true }).then((c) => {
      body.replaceChildren(h('p', { class: 'desc-text' }, c.summary || 'Brak opisu.'),
        h('div', { class: 'chips' }, c.author ? chip('Autor: ' + c.author) : null, c.downloads ? chip(fmtCompact(c.downloads) + ' pobrań') : null),
        h('p', { class: 'hint' }, 'Opis pochodzi od autora projektu i jest w jego oryginalnym języku (często angielskim).'));
    }).catch((e) => body.replaceChildren(h('p', { class: 'hint' }, 'Nie udało się pobrać opisu: ' + (e.message || 'błąd sieci'))));
  });
}

function contentPane(inst, kind) {
  const all = (S.mods[inst.id] || []).filter((r) => r.kind === kind);
  const q = (S.instFilter || '').toLowerCase();
  const rows = q ? all.filter((r) => (r.name + ' ' + r.fileName).toLowerCase().includes(q)) : all;
  const word = { mod: ['mody', 'modów', 'mod'], shader: ['shadery', 'shaderów', 'shader'], resourcepack: ['paczki zasobów', 'paczek zasobów', 'paczkę zasobów'] }[kind];
  const off = all.filter((r) => !r.enabled).length;
  const pane = h('div', { class: 'content-pane' });
  const filter = h('input', { class: 'field', placeholder: 'Filtruj listę…', value: S.instFilter || '', 'aria-label': 'Filtruj listę' });
  const list = h('div', { class: 'mlist' });
  const paint = () => {
    const qq = (filter.value || '').toLowerCase();
    S.instFilter = filter.value;
    const vis = qq ? all.filter((r) => (r.name + ' ' + r.fileName).toLowerCase().includes(qq)) : all;
    list.replaceChildren(...(vis.length ? vis.map((r) => modRow(inst, r)) : [h('p', { class: 'hint', style: 'margin:18px 6px' }, 'Nic nie pasuje do filtra.')]));
  };
  filter.addEventListener('input', paint);
  pane.append(h('div', { class: 'toolbar' },
    all.length ? h('div', { class: 'field-wrap grow' }, svg('search'), filter) : h('div', { class: 'grow' }),
    kind === 'mod' && all.length ? h('button', { class: 'btn', 'data-idle': 'game', onclick: () => openModUpdates(inst) }, svg('arrow-up'), 'Aktualizacje') : null,
    h('button', { class: 'btn', onclick: () => call('instance:folder', { id: inst.id, sub: KIND_FOLDERS[kind] }).catch(() => {}) }, svg('folder'), 'Folder'),
    h('button', { class: 'btn primary', 'data-idle': '1', onclick: () => openDiscover({ kind, inst }) }, svg('plus'), `Dodaj ${kind === 'mod' ? 'mody' : kind === 'shader' ? 'shadery' : 'zasoby'}`)));
  if (kind === 'mod' && !inst.loader) {
    pane.append(h('div', { class: 'notice glass' }, svg('alert'), h('p', {}, 'Ta instancja nie ma loadera (czysty Minecraft), więc mody w niej nie zadziałają. Utwórz nową instancję z Fabric, Quilt, Forge lub NeoForge.'),
      h('button', { class: 'btn', onclick: openCreate }, 'Nowa instancja')));
  }
  const unk = kind === 'mod' ? all.filter((r) => !r.tracked).length : 0;
  if (unk) pane.append(h('div', { class: 'notice glass' }, svg('info'), h('p', {}, `${unk} ${plural(unk, 'plik został dodany', 'pliki zostały dodane', 'plików zostało dodanych')} ręcznie – launcher nie zna ich pochodzenia, więc nie sprawdzi ich pod kątem aktualizacji ani uszkodzeń. Mody pobieraj tylko ze sprawdzonych źródeł (CurseForge, Modrinth), bo plik .jar ma pełny dostęp do Twojego komputera.`)));
  if (kind === 'shader') pane.append(h('p', { class: 'hint' }, 'Shadery wymagają moda Iris (Fabric/Quilt) albo Oculus (Forge) – dodaj go w zakładce Mody.'));
  if (!all.length) {
    pane.append(h('div', { class: 'empty small glass' },
      h('div', { class: 'gem' }, svg(kind === 'mod' ? 'cube' : 'gem')),
      h('h3', {}, kind === 'mod' ? 'Tu jeszcze nie ma modów' : kind === 'shader' ? 'Brak shaderów' : 'Brak paczek zasobów'),
      h('p', {}, 'Możesz je wyszukać w CurseForge lub Modrinth — launcher dobierze wersje pasujące do tej instancji i doda wymagane zależności.'),
      h('button', { class: 'btn primary', 'data-idle': '1', onclick: () => openDiscover({ kind, inst }) }, svg('compass'), 'Przeglądaj')));
    return pane;
  }
  const bulkBar = h('div', { class: 'bulk', role: 'region', 'aria-label': 'Akcje dla zaznaczonych' });
  paintBulk = () => {
    const n = S.sel.size;
    bulkBar.classList.toggle('show', n > 0);
    bulkBar.replaceChildren(h('b', {}, `Zaznaczono: ${n}`),
      h('button', { class: 'btn small', onclick: () => bulk(inst, 'enable') }, 'Włącz'),
      h('button', { class: 'btn small', onclick: () => bulk(inst, 'disable') }, 'Wyłącz'),
      h('button', { class: 'btn small danger', 'data-idle': 'game', onclick: () => askModal({ title: `Usunąć zaznaczone (${n})?`, body: ['Pliki zostaną usunięte z dysku. Mody pobrane z CurseForge i Modrinth możesz dodać ponownie, pliki dodane ręcznie – nie.'], confirm: 'Usuń', danger: true, onConfirm: () => bulk(inst, 'remove') }) }, svg('trash'), 'Usuń'),
      h('button', { class: 'btn small ghost', onclick: () => { S.sel.clear(); renderInstPane(); } }, 'Odznacz'));
    syncBusy();
  };
  const selAll = all.length > 1 ? h('label', { class: 'selall' }, h('input', { type: 'checkbox', 'aria-label': 'Zaznacz wszystkie widoczne', onchange: (e) => {
    const qq = (filter.value || '').toLowerCase();
    const vis = qq ? all.filter((r) => (r.name + ' ' + r.fileName).toLowerCase().includes(qq)) : all;
    vis.forEach((r) => (e.target.checked ? S.sel.add(r.folder + '/' + r.fileName) : S.sel.delete(r.folder + '/' + r.fileName)));
    paint(); paintBulk();
  } }), `${all.length} ${all.length === 1 ? word[2] : word[0]}${off ? `, wyłączone: ${off}` : ''}`) : null;
  pane.append(h('div', { class: 'list-head' }, selAll || h('span', { class: 'summary-line' }, `${all.length} ${word[2]}`)), bulkBar, list);
  paint(); paintBulk();
  void rows;
  return pane;
}

function modRow(inst, r) {
  const sw = toggle(r.enabled, async (v) => {
    try { await call('mods:toggle', { id: inst.id, folder: r.folder, fileName: r.fileName, enabled: v }); r.enabled = v; row.classList.toggle('off', !v); }
    catch { sw.setAttribute('aria-checked', String(r.enabled)); }
  }, (r.enabled ? 'Wyłącz ' : 'Włącz ') + r.name);
  const key = r.folder + '/' + r.fileName;
  const pick = h('input', { type: 'checkbox', class: 'mpick', 'aria-label': 'Zaznacz ' + r.name, checked: S.sel.has(key) });
  pick.addEventListener('change', () => { pick.checked ? S.sel.add(key) : S.sel.delete(key); row.classList.toggle('picked', pick.checked); paintBulk(); });
  const del = h('button', { class: 'btn icon-btn ghost', title: 'Usuń', 'aria-label': 'Usuń ' + r.name, 'data-idle': 'game' }, svg('trash'));
  del.addEventListener('click', () => {
    const run = async () => { try { await call('mods:remove', { id: inst.id, folder: r.folder, fileName: r.fileName }); S.mods[inst.id] = S.mods[inst.id].filter((x) => x !== r); renderInstPane(); toast(`Usunięto „${r.name}”.`, 'ok'); } catch {} };
    if (r.tracked) return run();
    openModal((m, close) => m.append(h('h2', {}, 'Usunąć plik?'), h('p', {}, `„${r.fileName}” został dodany ręcznie – po usunięciu nie da się go automatycznie odzyskać.`),
      h('div', { class: 'foot' }, h('button', { class: 'btn', onclick: close }, 'Anuluj'), h('button', { class: 'btn danger', onclick: () => { close(); run(); } }, svg('trash'), 'Usuń'))));
  });
  const site = r.url ? h('button', { class: 'btn icon-btn ghost', title: 'Otwórz stronę projektu', 'aria-label': 'Otwórz stronę projektu', onclick: () => api.invoke('shell:external', { url: r.url }) }, svg('external')) : null;
  const info = r.tracked && r.projectId ? h('button', { class: 'btn icon-btn ghost', title: 'Szczegóły', 'aria-label': 'Szczegóły: ' + r.name, onclick: () => openModInfo(r) }, svg('info')) : null;
  const row = h('div', { class: 'mrow' + (r.enabled ? '' : ' off') + (S.sel.has(key) ? ' picked' : '') },
    pick,
    logoEl(r.icon, r.name),
    h('div', { class: 'mi' }, h('b', { title: r.name }, r.name), h('span', { title: r.fileName }, [r.version, r.fileName].filter(Boolean).join(' · '))),
    h('div', { class: 'chips' },
      r.source ? chip(r.source === 'modrinth' ? 'Modrinth' : 'CurseForge') : null,
      r.dep ? h('span', { class: 'chip', title: 'Dodany automatycznie, bo wymaga go inny mod' }, 'zależność') : null,
      r.missing ? h('span', { class: 'chip warn', title: 'Pliku nie ma na dysku. Użyj „Sprawdź i napraw pliki”.' }, 'brak pliku') : null,
      r.size ? chip(fmtBytes(r.size)) : null),
    info, site, sw, del);
  return row;
}

function settingsPane(inst) {
  const max = Math.max(2048, Math.min(S.totalRam, 32768));
  let ram = inst.ram || S.config.ram || 4096;
  const nameF = h('input', { class: 'field', value: inst.name, maxlength: 60 });
  const argsF = h('input', { class: 'field', value: inst.javaArgs || '', placeholder: 'Puste = ustawienia globalne' });
  const rc = rangeControl({ min: 1024, max, step: 512, value: Math.min(ram, max), format: fmtGb, onInput: (v) => { ram = v; } });
  const wF = h('input', { class: 'field num', type: 'number', min: '320', max: '7680', placeholder: 'szer.', value: inst.width || '', 'aria-label': 'Szerokość okna' });
  const hF = h('input', { class: 'field num', type: 'number', min: '320', max: '7680', placeholder: 'wys.', value: inst.height || '', 'aria-label': 'Wysokość okna' });
  const fsT = h('input', { type: 'checkbox', checked: Boolean(inst.fullscreen) });
  const javaF = h('input', { class: 'field', value: inst.javaPath || '', placeholder: 'Domyślnie: wbudowana Java launchera', spellcheck: 'false', 'aria-label': 'Ścieżka do java.exe' });
  const envF = h('textarea', { class: 'field mono', rows: '3', placeholder: 'np. __GL_THREADED_OPTIMIZATIONS=0', spellcheck: 'false', 'aria-label': 'Zmienne środowiskowe' }, inst.env || '');
  const preF = h('input', { class: 'field mono', value: inst.preLaunch || '', maxlength: 600, spellcheck: 'false', 'aria-label': 'Polecenie przed startem' });
  const postF = h('input', { class: 'field mono', value: inst.postExit || '', maxlength: 600, spellcheck: 'false', 'aria-label': 'Polecenie po zamknięciu' });
  const hint = h('div', { class: 'ram-hint' });
  ramHint(inst, hint, async (mb) => { try { await call('instance:update', { id: inst.id, patch: { ram: mb } }); toast(`Ustawiono ${fmtGb(mb)} RAM.`, 'ok'); if (S.view === 'instance') renderView(); } catch { /* błąd pokazany */ } });
  return h('div', { class: 'settings narrow' },
    h('section', { class: 'panel glass' },
      h('h2', {}, 'Ustawienia instancji'),
      h('div', { class: 'kv' },
        h('span', {}, 'Minecraft'), h('b', {}, inst.mcVersion),
        h('span', {}, 'Loader'), h('b', {}, loaderLabel(inst)),
        h('span', {}, 'Java'), h('b', {}, String(inst.javaMajor)),
        h('span', {}, 'Pochodzenie'), h('b', {}, ORIGINS[inst.origin] || 'CurseForge'),
        h('span', {}, 'Czas gry'), h('b', {}, fmtPlay(inst.playSeconds || 0))),
      h('div', {}, h('label', { class: 'lbl' }, 'Nazwa'), nameF),
      h('div', { class: 'rangebox' }, h('div', { class: 'val' }, h('span', {}, 'Pamięć RAM'), rc.out), rc.input, hint),
      h('div', {}, h('label', { class: 'lbl' }, 'Dodatkowe argumenty Javy'), argsF),
      h('div', {}, h('label', { class: 'lbl' }, 'Rozdzielczość okna gry'), h('div', { class: 'line res' }, wF, h('span', { class: 'x' }, '×'), hF, h('label', { class: 'inline' }, fsT, 'Pełny ekran')), h('p', { class: 'hint' }, 'Puste pola = domyślny rozmiar okna Minecrafta.')),
      h('div', {}, h('label', { class: 'lbl' }, 'Własna Java (opcjonalnie)'), h('div', { class: 'line' }, h('div', { class: 'grow' }, javaF), h('button', { class: 'btn', type: 'button', onclick: async () => { try { const p = await call('dialog:pick', { kind: 'exe' }, { quiet: true }); if (p) javaF.value = p; } catch { /* anulowano */ } } }, svg('folder'), 'Wybierz…')),
        h('p', { class: 'hint' }, `Puste = launcher użyje własnej Javy ${inst.javaMajor} pobranej do folderu danych. Wskaż java.exe tylko, jeśli wiesz, czego potrzebujesz.`)),
      h('details', { class: 'help adv' }, h('summary', {}, 'Zaawansowane: zmienne środowiskowe i polecenia'),
        h('div', { class: 'notice glass' }, svg('alert'), h('p', {}, 'Polecenia przed startem i po zamknięciu gry wykonują się na Twoim komputerze z Twoimi uprawnieniami. Wpisuj tylko to, co rozumiesz – nigdy poleceń od osoby, której nie znasz. Te pola nie są przenoszone w eksporcie ani importowanych instancjach.')),
        h('div', {}, h('label', { class: 'lbl' }, 'Zmienne środowiskowe (jedna na linię: NAZWA=wartość)'), envF),
        h('div', {}, h('label', { class: 'lbl' }, 'Polecenie przed startem gry (max 60 s, błąd przerywa start)'), preF),
        h('div', {}, h('label', { class: 'lbl' }, 'Polecenie po zamknięciu gry (max 120 s)'), postF)),
      h('div', { class: 'line' }, h('button', { class: 'btn primary', onclick: async () => {
        try { await call('instance:update', { id: inst.id, patch: { name: nameF.value, ram, javaArgs: argsF.value, width: wF.value.trim() ? Number(wF.value) : 0, height: hF.value.trim() ? Number(hF.value) : 0, fullscreen: fsT.checked, javaPath: javaF.value, env: envF.value, preLaunch: preF.value, postExit: postF.value } }); toast('Zapisano.', 'ok'); if (S.view === 'instance') renderView(); } catch {}
      } }, 'Zapisz zmiany'), h('button', { class: 'btn', onclick: () => openAppearance(inst) }, svg('gem'), 'Wygląd i grupa'), h('button', { class: 'btn', onclick: () => openDuplicate(inst) }, svg('copy'), 'Duplikuj'))),
    h('section', { class: 'panel glass' },
      h('h2', {}, 'Narzędzia'),
      h('p', { class: 'desc' }, 'Sprawdzenie porównuje wszystkie pliki Minecrafta, Javy, loadera i modów z oryginałami i dociąga to, czego brakuje. Odbywa się też automatycznie przed każdym startem gry.'),
      h('div', { class: 'line wrap' },
        h('button', { class: 'btn', 'data-idle': '1', onclick: () => repair(inst) }, svg('wrench'), 'Sprawdź i napraw pliki'),
        h('button', { class: 'btn', onclick: () => call('instance:folder', { id: inst.id }).catch(() => {}) }, svg('folder'), 'Otwórz folder gry'),
        h('button', { class: 'btn', onclick: () => openExport(inst) }, svg('arrow-up'), 'Eksportuj'),
        h('button', { class: 'btn danger', onclick: () => confirmDelete(inst) }, svg('trash'), 'Usuń instancję'))));
}

// ---------------------------------------------------------------- widok: odkrywaj
const DISC_KINDS = ['modpack', 'mod', 'shader', 'resourcepack'];
const SORTS = [{ value: 'popular', label: 'Popularne' }, { value: 'downloads', label: 'Najczęściej pobierane' }, { value: 'updated', label: 'Ostatnio aktualizowane' }];

function openDiscover({ kind, inst, query } = {}) {
  const D = S.discover;
  D.ctxInst = inst ? inst.id : null;
  D.kind = inst ? (kind && kind !== 'modpack' ? kind : 'mod') : (kind || D.kind || 'modpack');
  if (D.ctxInst && D.kind === 'modpack') D.kind = 'mod';
  D.query = query || ''; D.key = '';
  if (inst) loadMods(inst.id);
  setView('discover');
}

function discoverCtx() {
  const D = S.discover;
  const inst = D.ctxInst ? instById(D.ctxInst) : null;
  return { inst, mc: inst && D.onlyCompatible ? inst.mcVersion : '', loader: inst && D.onlyCompatible && D.kind === 'mod' && inst.loader ? inst.loader.type : '' };
}

function viewDiscover() {
  const D = S.discover;
  const { inst } = discoverCtx();
  if (D.ctxInst && !inst) D.ctxInst = null;
  const root = h('div', { class: 'discover' });
  root.append(pageHead(inst ? `Dodaj do: ${inst.name}` : 'Odkrywaj',
    inst ? 'Pokazujemy treści zgodne z tą instancją; wymagane zależności dodamy za Ciebie.' : 'Gotowe paczki, mody, shadery i zasoby z CurseForge i Modrinth.'));
  // źródło + rodzaj
  const sourceSeg = segmented([{ value: 'curseforge', label: 'CurseForge' }, { value: 'modrinth', label: 'Modrinth' }], D.source, (v) => { D.source = v; try { localStorage.setItem('glass.source', v); } catch {} D.key = ''; renderView(); });
  const kinds = (inst ? DISC_KINDS.filter((k) => k !== 'modpack') : DISC_KINDS).map((k) => ({ value: k, label: KIND_LABELS[k] }));
  const kindSeg = segmented(kinds, D.kind, (v) => { D.kind = v; D.key = ''; renderView(); }, 'kinds');
  root.append(h('div', { class: 'disc-bar' }, kindSeg, sourceSeg));
  if (inst) {
    root.append(h('div', { class: 'ctx-chip glass' },
      h('div', { class: 'grow' }, h('b', {}, inst.name), h('span', {}, ` ${inst.mcVersion} · ${loaderLabel(inst)}`)),
      h('label', { class: 'ctx-switch' }, toggle(D.onlyCompatible, (v) => { D.onlyCompatible = v; D.key = ''; discoverLoad(true); }, 'Tylko zgodne z instancją'), 'Tylko zgodne'),
      h('button', { class: 'btn small', onclick: () => { D.ctxInst = null; D.key = ''; renderView(); } }, svg('x'), 'Wyjdź z instancji'),
      h('button', { class: 'btn small primary', onclick: () => setView('instance', { id: inst.id, tab: D.kind === 'mod' ? 'mod' : D.kind }) }, 'Gotowe')));
  }
  // wyszukiwarka
  const input = h('input', { class: 'field', placeholder: D.kind === 'modpack' ? 'Szukaj paczek albo wklej link do CurseForge / Modrinth…' : `Szukaj: ${KIND_LABELS[D.kind].toLowerCase()}… (lub wklej link)`, value: D.query, spellcheck: 'false', 'aria-label': 'Szukaj' });
  const looksUrl = (s) => /^https?:\/\/|curseforge\.com|modrinth\.com/i.test(s.trim());
  const typed = debounce(() => { if (!looksUrl(input.value)) discoverLoad(true); }, 380);
  input.addEventListener('input', () => { D.query = input.value; typed(); });
  input.addEventListener('keydown', (e) => { if (e.key === 'Enter') { D.query = input.value; discoverLoad(true); } });
  input.addEventListener('paste', () => setTimeout(() => { D.query = input.value; if (looksUrl(input.value)) discoverLoad(true); }, 0));
  const sortDd = dropdown({ items: SORTS, value: D.sort, onChange: (v) => { D.sort = v; discoverLoad(true); } });
  root.append(h('div', { class: 'search-row glass' }, h('div', { class: 'field-wrap' }, svg('search'), input), h('div', { class: 'sort' }, sortDd)));
  root.append(h('div', { id: 'disc-results' }));
  queueMicrotask(() => {
    const key = JSON.stringify([D.source, D.kind, D.query.trim(), D.sort, D.ctxInst, D.onlyCompatible]);
    if (D.key !== key) discoverLoad(true); else renderDiscoverResults();
  });
  return root;
}

function segmented(items, value, onChange, cls = '') {
  return h('div', { class: 'seg ' + cls, role: 'tablist' }, items.map((it) =>
    h('button', { class: 'seg-btn' + (String(it.value) === String(value) ? ' active' : ''), type: 'button', role: 'tab', 'aria-selected': String(String(it.value) === String(value)), onclick: () => onChange(it.value) }, it.label)));
}

async function discoverLoad(reset) {
  const D = S.discover;
  const tok = ++D.token;
  D.key = JSON.stringify([D.source, D.kind, D.query.trim(), D.sort, D.ctxInst, D.onlyCompatible]);
  if (reset) { D.results = []; D.total = 0; }
  D.error = '';
  if (D.source === 'curseforge' && !S.config.curseforgeApiKey && !/modrinth\.com/i.test(D.query)) { D.loading = false; renderDiscoverResults(); return; }
  D.loading = true; renderDiscoverResults();
  const f = discoverCtx();
  try {
    const r = await call('discover:search', { source: D.source, kind: D.kind, query: D.query.trim(), offset: reset ? 0 : D.results.length, limit: 24, sort: D.sort, mc: f.mc, loader: f.loader }, { quiet: true });
    if (tok !== D.token) return;
    if (r.type === 'link') {
      D.loading = false; D.key = ''; renderDiscoverResults();
      openDetail(r.card, { version: r.version });
      return;
    }
    D.results = reset ? r.results : D.results.concat(r.results);
    D.total = r.total;
  } catch (e) { if (tok !== D.token) return; D.error = e.message || 'Nie udało się pobrać listy.'; }
  D.loading = false;
  renderDiscoverResults();
}

let moreObserver = null;
function renderDiscoverResults() {
  const box = $('#disc-results');
  if (!box) return;
  const D = S.discover;
  const { inst } = discoverCtx();
  if (moreObserver) { moreObserver.disconnect(); moreObserver = null; }
  box.replaceChildren();
  if (D.source === 'curseforge' && !S.config.curseforgeApiKey) {
    box.append(h('div', { class: 'notice glass' }, svg('alert'),
      h('p', {}, 'CurseForge wymaga darmowego klucza API. Dodaj go w ustawieniach albo przełącz się na Modrinth, który działa bez klucza.'),
      h('button', { class: 'btn', onclick: () => { D.source = 'modrinth'; D.key = ''; renderView(); } }, 'Użyj Modrinth'),
      h('button', { class: 'btn primary', onclick: () => setView('settings') }, 'Ustawienia')));
    return;
  }
  if (D.error) {
    box.append(h('div', { class: 'notice glass err' }, svg('alert'), h('p', {}, D.error),
      h('button', { class: 'btn', onclick: () => discoverLoad(true) }, 'Spróbuj ponownie'),
      h('button', { class: 'btn', onclick: () => setView('console') }, 'Konsola')));
    return;
  }
  if (D.loading && !D.results.length) {
    box.append(h('div', { class: 'pgrid' }, Array.from({ length: 9 }, () => h('div', { class: 'pcard glass skeleton' }, h('i'), h('div', {}, h('b'), h('span'), h('span'))))));
    return;
  }
  if (!D.results.length) {
    box.append(h('div', { class: 'empty small glass' }, h('div', { class: 'gem' }, svg('search')), h('h3', {}, 'Nic nie znaleziono'),
      h('p', {}, inst && D.onlyCompatible ? `Nie ma wyników pasujących do ${inst.mcVersion}${D.kind === 'mod' && inst.loader ? ' i ' + loaderName(inst.loader.type) : ''}. Spróbuj innej frazy albo wyłącz „Tylko zgodne”.` : 'Spróbuj innej frazy lub przełącz źródło.')));
    return;
  }
  const have = new Set((inst ? S.mods[inst.id] || [] : []).filter((r) => r.projectId).map((r) => (r.source || 'curseforge') + ':' + r.projectId));
  box.append(h('div', { class: 'pgrid' }, D.results.map((c) => projectCard(c, have.has(c.source + ':' + c.id)))));
  if (D.results.length < D.total) {
    const more = h('button', { class: 'btn more', onclick: () => discoverLoad(false) }, D.loading ? h('span', { class: 'spinner', style: 'margin:0' }) : null, D.loading ? 'Ładuję…' : `Załaduj więcej (${D.results.length} z ${D.total})`);
    box.append(h('div', { class: 'more-row' }, more));
    if ('IntersectionObserver' in window) {
      moreObserver = new IntersectionObserver((es) => { if (es[0].isIntersecting && !S.discover.loading) discoverLoad(false); }, { root: $('#view'), rootMargin: '400px' });
      moreObserver.observe(more);
    }
  }
}

function projectCard(c, installed) {
  return h('button', { class: 'pcard glass', onclick: () => openDetail(c) },
    logoEl(c.logo, c.name),
    h('div', { class: 'pc-body' },
      h('div', { class: 'pc-title' }, h('b', { title: c.name }, c.name), installed ? chip('Zainstalowano', 'diamond') : null),
      h('span', { class: 'pc-author' }, c.author ? `autor: ${c.author}` : '\u00a0'),
      h('p', {}, c.summary || '—'),
      h('div', { class: 'chips' }, chip(`${fmtCompact(c.downloads)} pobrań`), c.source === 'modrinth' ? chip('Modrinth') : chip('CurseForge'))));
}

// ---- szczegóły projektu + wybór wersji + dodanie
function openDetail(card, opts = {}) {
  const D = S.discover;
  const isPack = card.kind === 'modpack';
  const initial = !isPack ? (D.ctxInst && instById(D.ctxInst)) || null : null;
  openModal((m, close) => {
    m.classList.add('wide');
    const st = { inst: initial, versions: null, loading: true, error: '', mc: null, verId: null, name: card.name };
    const body = h('div', { class: 'detail-body' });
    const compatible = (i) => card.kind !== 'mod' || Boolean(i.loader);
    if (!isPack && !st.inst) st.inst = S.instances.filter(compatible)[0] || null;

    const load = async () => {
      st.loading = true; st.error = ''; st.versions = null; draw();
      try {
        const arg = { source: card.source, kind: card.kind, projectId: card.id };
        if (!isPack && st.inst) { arg.mc = st.inst.mcVersion; if (card.kind === 'mod' && st.inst.loader) arg.loader = st.inst.loader.type; }
        const list = await call('discover:versions', arg, { quiet: true });
        st.versions = list;
        const pre = opts.version && list.find((v) => v.id === opts.version);
        if (isPack) {
          const mcs = packMcs(list);
          const first = pre || list[0];
          st.mc = first ? ([...first.mcVersions].sort(cmpVersions)[0] || 'other') : mcs[0];
          st.verId = first ? first.id : null;
        } else st.verId = (pre || list.find((v) => v.release === 'Release') || list[0] || {}).id || null;
      } catch (e) { st.error = e.message; }
      st.loading = false; draw();
    };
    const packMcs = (list) => [...new Set(list.flatMap((v) => (v.mcVersions.length ? v.mcVersions : ['other'])))].sort((a, b) => (a === 'other' ? 1 : b === 'other' ? -1 : cmpVersions(a, b)));

    function draw() {
      const parts = [];
      if (st.loading) parts.push(h('p', { class: 'hint' }, h('span', { class: 'spinner' }), 'Pobieram listę wersji…'));
      else if (st.error) parts.push(h('div', { class: 'notice glass err' }, svg('alert'), h('p', {}, st.error), h('button', { class: 'btn', onclick: load }, 'Spróbuj ponownie')));
      else if (isPack) parts.push(...packControls());
      else parts.push(...contentControls());
      body.replaceChildren(...parts);
      syncBusy();
    }

    function verItems(list) {
      return list.map((v) => ({ value: v.id, label: v.name, sub: `${v.loaders.map(loaderName).join(', ') || 'bez loadera'} · ${v.release} · ${fmtDate(v.date)}` }));
    }

    function packControls() {
      const list = st.versions || [];
      const mcs = packMcs(list);
      const forMc = list.filter((v) => (st.mc === 'other' ? !v.mcVersions.length : v.mcVersions.includes(st.mc)));
      const ver = forMc.find((v) => v.id === st.verId) || forMc[0];
      if (ver) st.verId = ver.id;
      if (!list.length) return [h('p', { class: 'empty-files' }, 'Ta paczka nie ma plików do pobrania.')];
      const mcDd = dropdown({ items: mcs.map((v) => ({ value: v, label: v === 'other' ? 'Inna wersja' : `Minecraft ${v}`, sub: `${list.filter((x) => (v === 'other' ? !x.mcVersions.length : x.mcVersions.includes(v))).length} wersji paczki` })), value: st.mc, onChange: (v) => { st.mc = v; st.verId = null; draw(); } });
      const verDd = dropdown({ items: verItems(forMc), value: ver?.id, placeholder: 'Brak plików', onChange: (v) => { st.verId = v; draw(); } });
      const nameF = h('input', { class: 'field', value: st.name, maxlength: 60, 'aria-label': 'Nazwa instancji' });
      nameF.addEventListener('input', () => { st.name = nameF.value; });
      return [
        h('div', { class: 'pickers' }, h('div', {}, h('label', { class: 'lbl' }, 'Wersja Minecrafta'), mcDd), h('div', {}, h('label', { class: 'lbl' }, 'Wersja paczki'), verDd)),
        ver ? h('div', { class: 'picker-meta' }, ...ver.loaders.map((l) => chip(loaderName(l), 'diamond')), chip(ver.release, ver.release === 'Release' ? 'accent' : 'warn'), chip(fmtDate(ver.date)), ver.size ? chip(fmtBytes(ver.size)) : null) : null,
        h('div', { class: 'install-row' },
          h('div', { class: 'field-col' }, h('label', { class: 'lbl' }, 'Nazwa instancji'), nameF),
          h('button', { class: 'btn primary big', 'data-idle': '1', disabled: !ver, onclick: () => { close(); installPack(card, ver, st.name); } }, svg('add'), 'Zainstaluj')),
        h('p', { class: 'hint' }, 'Powstanie nowa instancja z Minecraftem, Javą, loaderem i wszystkimi modami tej paczki.'),
      ];
    }

    function contentControls() {
      const out = [];
      const insts = S.instances.filter(compatible);
      if (st.inst && !compatible(st.inst)) {
        return [h('div', { class: 'notice glass' }, svg('alert'), h('p', {}, `„${st.inst.name}” nie ma loadera, więc mody w niej nie zadziałają. Wybierz instancję z Fabric, Quilt, Forge lub NeoForge.`), h('button', { class: 'btn primary', onclick: () => { close(); openCreate(); } }, 'Utwórz instancję z loaderem'))];
      }
      if (!S.instances.length) {
        return [h('div', { class: 'notice glass' }, svg('alert'), h('p', {}, 'Najpierw potrzebujesz instancji, do której można to dodać.'), h('button', { class: 'btn primary', onclick: () => { close(); openCreate(); } }, 'Utwórz instancję'))];
      }
      if (!insts.length) {
        return [h('div', { class: 'notice glass' }, svg('alert'), h('p', {}, 'Mody wymagają instancji z loaderem (Fabric, Quilt, Forge lub NeoForge). Twoje instancje są czyste.'), h('button', { class: 'btn primary', onclick: () => { close(); openCreate(); } }, 'Utwórz instancję z loaderem'))];
      }
      const instDd = dropdown({ items: insts.map((i) => ({ value: i.id, label: i.name, sub: `${i.mcVersion} · ${loaderLabel(i)}` })), value: st.inst?.id, onChange: (v) => { st.inst = instById(v); load(); } });
      out.push(h('div', {}, h('label', { class: 'lbl' }, 'Dodaj do instancji'), initial && D.ctxInst ? h('div', { class: 'ctx-static' }, h('b', {}, st.inst.name), h('span', {}, ` ${st.inst.mcVersion} · ${loaderLabel(st.inst)}`)) : instDd));
      const list = st.versions || [];
      if (!list.length) {
        out.push(h('div', { class: 'notice glass' }, svg('alert'), h('p', {}, `Ten projekt nie ma wersji dla Minecrafta ${st.inst.mcVersion}${card.kind === 'mod' && st.inst.loader ? ' i ' + loaderName(st.inst.loader.type) : ''}. Wybierz inną instancję albo poszukaj alternatywy.`)));
        return out;
      }
      const ver = list.find((v) => v.id === st.verId) || list[0];
      const verDd = dropdown({ items: verItems(list), value: ver.id, onChange: (v) => { st.verId = v; draw(); } });
      out.push(h('div', {}, h('label', { class: 'lbl' }, 'Wersja'), verDd));
      out.push(h('div', { class: 'picker-meta' }, ...ver.loaders.map((l) => chip(loaderName(l), 'diamond')), chip(ver.release, ver.release === 'Release' ? 'accent' : 'warn'), chip(fmtDate(ver.date)), ver.size ? chip(fmtBytes(ver.size)) : null,
        ver.deps?.length && card.kind === 'mod' ? chip(`+ ${ver.deps.length} ${plural(ver.deps.length, 'wymagana zależność', 'wymagane zależności', 'wymaganych zależności')}`, 'warn') : null));
      out.push(h('div', { class: 'install-row' }, h('div', { class: 'grow' }),
        h('button', { class: 'btn primary big', 'data-idle': '1', onclick: () => { close(); addToInstance(card, ver, st.inst); } }, svg('add'), `Dodaj do „${st.inst.name.length > 22 ? st.inst.name.slice(0, 21) + '…' : st.inst.name}”`)));
      return out;
    }

    m.append(
      h('div', { class: 'detail-head' }, logoEl(card.logo, card.name),
        h('div', { class: 'grow' }, h('h2', {}, card.name),
          h('div', { class: 'by' }, card.author && h('span', {}, `autor: ${card.author}`), chip(`${fmtCompact(card.downloads)} pobrań`), chip(card.source === 'modrinth' ? 'Modrinth' : 'CurseForge', 'accent'),
            card.url && h('button', { class: 'link', onclick: () => api.invoke('shell:external', { url: card.url }) }, 'Otwórz stronę'))),
        h('button', { class: 'btn icon-btn ghost', 'aria-label': 'Zamknij', onclick: close }, svg('x'))),
      h('p', { class: 'summary' }, card.summary),
      body,
    );
    load();
  });
}

async function installPack(card, ver, name) {
  try {
    const res = await call('pack:install', { source: card.source, projectId: card.id, versionId: ver.id, name: (name || '').trim() || card.name, title: card.name });
    const inst = res.instance;
    toast(res.failures.length ? `Zainstalowano „${inst.name}”, ale ${res.failures.length} ${plural(res.failures.length, 'plik wymaga', 'pliki wymagają', 'plików wymaga')} ręcznego pobrania (lista w Konsoli).` : `Gotowe! „${inst.name}” czeka w bibliotece.`, res.failures.length ? 'warn' : 'ok',
      { label: res.failures.length ? 'Konsola' : 'Graj', run: () => (res.failures.length ? setView('console') : (setView('instance', { id: inst.id }), play_(inst))) });
    setView('instance', { id: inst.id });
  } catch { /* anulowano lub błąd – toast już pokazany */ }
}

async function addToInstance(card, ver, inst) {
  try {
    const res = await call('mods:add', { id: inst.id, source: card.source, kind: card.kind, projectId: card.id, versionId: ver.id, title: card.name });
    await loadMods(inst.id);
    const deps = res.deps.length ? ` (+ ${res.deps.length} ${plural(res.deps.length, 'zależność', 'zależności', 'zależności')}: ${res.deps.slice(0, 3).join(', ')}${res.deps.length > 3 ? '…' : ''})` : '';
    if (res.failures.length) toast(`Nie udało się pobrać: ${res.failures.map((f) => f.name).join(', ')}. Szczegóły w Konsoli.`, 'warn', { label: 'Konsola', run: () => setView('console') });
    else toast(`Dodano „${card.name}” do „${inst.name}”${deps}.`, 'ok', { label: 'Pokaż', run: () => setView('instance', { id: inst.id, tab: card.kind }) });
    if (S.view === 'discover') { S.discover.key = ''; renderDiscoverResults(); }
    else if (S.view === 'instance') renderInstPane();
  } catch { /* toast już pokazany */ }
}

// ---------------------------------------------------------------- kreator nowej instancji
async function ensureMcVersions() {
  if (!S.meta.mc) S.meta.mc = await call('meta:mcVersions', {}, { quiet: true });
  return S.meta.mc;
}
async function loaderVersions(type, mc) {
  const k = type + '|' + mc;
  if (!S.meta.loaders[k]) S.meta.loaders[k] = call('meta:loaders', { type, mc }, { quiet: true }).catch(() => []);
  return S.meta.loaders[k];
}
const LOADERS = [
  { id: '', label: 'Vanilla', hint: 'Czysty Minecraft, bez modów.' },
  { id: 'fabric', label: 'Fabric', hint: 'Lekki i szybko aktualizowany – najlepszy do nowych wersji.' },
  { id: 'quilt', label: 'Quilt', hint: 'Fork Fabrica; uruchamia też większość modów Fabric.' },
  { id: 'forge', label: 'Forge', hint: 'Klasyczny loader z największą bazą starszych modów.' },
  { id: 'neoforge', label: 'NeoForge', hint: 'Następca Forge dla nowszych wersji (1.20.1+).' },
];

function openCreate() {
  openModal((m, close) => {
    m.classList.add('wide');
    const st = { name: '', nameTouched: false, mc: null, snap: false, loader: 'fabric', lver: '', avail: {}, list: [], loading: true, lvers: [] };
    const body = h('div', { class: 'wizard' });
    const autoName = () => `Minecraft ${st.mc || ''}${st.loader ? ' ' + loaderName(st.loader) : ''}`.trim();

    async function loadLoaders() {
      st.lvers = []; st.avail = {};
      const types = ['fabric', 'quilt', 'forge', 'neoforge'];
      const lists = await Promise.all(types.map((t) => loaderVersions(t, st.mc)));
      types.forEach((t, i) => { st.avail[t] = lists[i].length > 0; });
      if (st.loader && !st.avail[st.loader]) st.loader = '';
      st.lvers = st.loader ? await loaderVersions(st.loader, st.mc) : [];
      st.lver = (st.lvers.find((l) => l.recommended) || st.lvers[0] || {}).version || '';
      draw();
    }

    function draw() {
      if (st.loading) { body.replaceChildren(h('p', { class: 'hint' }, h('span', { class: 'spinner' }), 'Pobieram listę wersji Minecrafta…')); return; }
      if (!st.list.length) { body.replaceChildren(h('div', { class: 'notice glass err' }, svg('alert'), h('p', {}, 'Nie udało się pobrać listy wersji Minecrafta. Sprawdź połączenie (Ustawienia → Test połączenia).'), h('button', { class: 'btn', onclick: init }, 'Spróbuj ponownie'))); return; }
      if (!st.nameTouched) st.name = autoName();
      const vers = st.list.filter((v) => v.type === 'release' || (st.snap && v.type === 'snapshot'));
      const nameF = h('input', { class: 'field', value: st.name, maxlength: 60, 'aria-label': 'Nazwa instancji' });
      nameF.addEventListener('input', () => { st.name = nameF.value; st.nameTouched = true; createBtn.disabled = !st.name.trim(); });
      const mcDd = dropdown({ items: vers.map((v, i) => ({ value: v.id, label: v.id, sub: i === 0 && v.type === 'release' ? 'najnowsza wersja' : v.type === 'snapshot' ? 'snapshot' : '' })), value: st.mc, onChange: (v) => { st.mc = v; st.loading = false; loadLoaders(); } });
      const lvDd = st.loader ? dropdown({ items: st.lvers.map((l) => ({ value: l.version, label: l.version, sub: l.recommended ? 'zalecana' : l.stable ? '' : 'wersja testowa' })), value: st.lver, onChange: (v) => { st.lver = v; draw(); } }) : null;
      const createBtn = h('button', { class: 'btn primary big', 'data-idle': '1', disabled: !st.name.trim(), onclick: async () => {
        close();
        try {
          const res = await call('instance:create', { name: st.name.trim(), mc: st.mc, loader: st.loader ? { type: st.loader, version: st.lver } : null });
          const inst = res.instance;
          toast(`Gotowe! „${inst.name}” jest gotowa – dodaj mody albo od razu zagraj.`, 'ok', { label: 'Graj', run: () => play_(inst) });
          setView('instance', { id: inst.id });
        } catch { /* toast już pokazany */ }
      } }, svg('plus'), 'Utwórz instancję');
      const loaderBtns = LOADERS.map((l) => {
        const off = Boolean(l.id) && st.avail[l.id] === false;
        return h('button', { class: 'lbtn' + (st.loader === l.id ? ' active' : '') + (off ? ' off' : ''), type: 'button', disabled: off, title: off ? `${l.label} nie wspiera Minecrafta ${st.mc}` : l.hint,
          onclick: async () => { st.loader = l.id; st.lvers = l.id ? await loaderVersions(l.id, st.mc) : []; st.lver = (st.lvers.find((x) => x.recommended) || st.lvers[0] || {}).version || ''; draw(); } },
        h('b', {}, l.label), h('span', {}, off ? 'brak dla tej wersji' : l.id === '' ? 'bez modów' : ''));
      });
      const cur = LOADERS.find((l) => l.id === st.loader);
      body.replaceChildren(
        h('div', {}, h('label', { class: 'lbl' }, '1. Wersja Minecrafta'),
          h('div', { class: 'pickers one' }, mcDd, h('label', { class: 'check' }, toggle(st.snap, (v) => { st.snap = v; draw(); }, 'Pokaż snapshoty'), 'Pokaż snapshoty'))),
        h('div', {}, h('label', { class: 'lbl' }, '2. Loader modów'), h('div', { class: 'lgrid' }, loaderBtns), h('p', { class: 'hint', style: 'margin:10px 4px 0' }, cur?.hint || '')),
        st.loader ? h('div', {}, h('label', { class: 'lbl' }, `Wersja ${loaderName(st.loader)}`), lvDd) : null,
        h('div', {}, h('label', { class: 'lbl' }, '3. Nazwa instancji'), nameF),
        h('div', { class: 'foot' }, h('button', { class: 'btn', onclick: close }, 'Anuluj'), createBtn));
    }

    async function init() {
      st.loading = true; draw();
      try {
        st.list = await ensureMcVersions();
        const latest = st.list.find((v) => v.type === 'release');
        st.mc = st.mc || (latest && latest.id);
        st.loading = false;
        await loadLoaders();
      } catch { st.loading = false; st.list = []; draw(); }
    }
    m.append(h('div', { class: 'detail-head' }, h('div', { class: 'grow' }, h('h2', {}, 'Nowa instancja'), h('p', { class: 'hint', style: 'margin:4px 0 0' }, 'Pusta instancja z wybraną wersją Minecrafta i opcjonalnym loaderem. Mody dodasz później jednym kliknięciem.')),
      h('button', { class: 'btn icon-btn ghost', 'aria-label': 'Zamknij', onclick: close }, svg('x'))), body);
    init();
  });
}

// ---------------------------------------------------------------- widok: konsola
function lineClass(l) {
  const lvl = l.match(/^\d\d:\d\d:\d\d (ERROR|WARN |INFO |DEBUG)/);
  if (lvl) {
    if (lvl[1] === 'ERROR') return 'ln-err';
    if (lvl[1] === 'WARN ') return 'ln-warn';
    if (lvl[1] === 'DEBUG') return 'ln-dim';
    if (/INFO  *(✓|▶)|INFO  *=== /.test(l)) return 'ln-ok';
  }
  if (l.startsWith('✗') || /\b(ERROR|FATAL)\b|Exception/.test(l)) return 'ln-err';
  if (l.startsWith('⚠') || /\bWARN\b/.test(l)) return 'ln-warn';
  if (l.startsWith('✓') || l.startsWith('▶')) return 'ln-ok';
  if (l.startsWith('[installer]') || l.startsWith('■')) return 'ln-dim';
  return '';
}
function logNode(l) { return h('span', { class: lineClass(l) }, l + '\n'); }

function viewConsole() {
  const pre = h('pre', { id: 'log', tabindex: '0', 'aria-label': 'Dziennik launchera' }, S.logs.map(logNode));
  return h('div', {},
    pageHead('Konsola', 'Dziennik instalacji i wyjście gry. Przyda się, gdy coś pójdzie nie tak.',
      h('div', { class: 'actions' },
        h('button', { class: 'btn', onclick: () => call('shell:openLogs').catch(() => {}) }, svg('folder'), 'Folder logów'),
        h('button', { class: 'btn', onclick: () => { navigator.clipboard.writeText(S.logs.join('\n')); toast('Skopiowano dziennik.', 'ok'); } }, svg('copy'), 'Kopiuj'),
        h('button', { class: 'btn', onclick: () => { S.logs = []; $('#log')?.replaceChildren(); } }, svg('eraser'), 'Wyczyść'))),
    h('div', { class: 'console glass' }, pre));
}
function appendLog(line) {
  if (line.includes('[gra]')) {
    S.gameLines.push(line.replace(/^.*?\[gra\]\s*/, ''));
    if (S.gameLines.length > 300) S.gameLines.splice(0, 100);
    if (!S.gameReady && /Sound engine started|OpenAL initialized|Created: \d+x\d+/.test(line)) S.gameReady = true;
    if (S.view === 'game' && G.paint) G.paint();
  }
  S.logs.push(line);
  if (S.logs.length > 3000) S.logs.splice(0, S.logs.length - 3000);
  const pre = $('#log');
  if (pre && S.view === 'console') {
    const stick = pre.scrollHeight - pre.scrollTop - pre.clientHeight < 60;
    pre.append(logNode(line));
    if (stick) pre.scrollTop = pre.scrollHeight;
  }
}

// ---------------------------------------------------------------- widok: zapisy (synchronizacja z GitHub)
const SV = { local: null, status: null, error: '', started: false };
const SV_STATES = {
  synced: { label: 'Zsynchronizowane', kind: 'diamond' },
  push: { label: 'Zmiany do wysłania', kind: 'accent' },
  pull: { label: 'Nowsze w chmurze', kind: 'accent' },
  conflict: { label: 'Konflikt', kind: 'warn' },
  local_only: { label: 'Tylko na tym komputerze', kind: '' },
  remote_only: { label: 'Tylko w chmurze', kind: '' },
  unknown: { label: 'Nie sprawdzono', kind: '' },
};
const BIG_BYTES = 500 * 1048576;
const svConnected = () => Boolean(S.config.githubConnected);
const fmtWhen = (ts) => {
  if (!ts) return '—';
  const d = new Date(ts);
  return d.toLocaleDateString(LOC(), { day: 'numeric', month: 'short', year: 'numeric' }) + ', ' + d.toLocaleTimeString(LOC(), { hour: '2-digit', minute: '2-digit' });
};

function svRows() {
  if (SV.status) {
    return SV.status.worlds.map((w) => ({
      key: w.key, name: w.name, instId: w.instanceId, instName: w.instanceName || w.slug, instMc: w.instanceMc, state: w.state,
      local: w.local, remote: w.remote, lsize: w.localSize, lfiles: w.localFiles, lmtime: w.localMtime, rsize: w.remoteSize, rfiles: w.remoteFiles,
      push: w.push, pull: w.pull, lastSynced: w.lastSynced, meta: w.remoteMeta, bad: w.bad,
    }));
  }
  return (SV.local || []).map((w) => ({
    key: w.key, name: w.name, instId: w.instanceId, instName: w.instanceName, instMc: w.mc, state: 'unknown', local: true, remote: false,
    lsize: w.size, lfiles: w.files, lmtime: w.mtime, lastSynced: w.lastSynced, valid: w.valid,
  }));
}

async function svLoadLocal() {
  try { SV.local = await call('saves:list', null, { quiet: true }); } catch { SV.local = SV.local || []; }
}
async function svRefresh(deep = false) {
  SV.error = ''; SV.loading = true;
  if (S.view === 'saves') renderView();
  if (svConnected()) {
    try { SV.status = await call('sync:status', { deep }, { quiet: true }); }
    catch (e) { if (e.cancelled) toast('Anulowano.', 'warn'); else SV.error = e.message; }
  }
  await svLoadLocal();
  SV.loading = false; SV.at = Date.now();
  if (S.view === 'saves') renderView();
}

function askModal({ title, body, confirm, danger, extra, onConfirm }) {
  openModal((modal, close) => {
    const go = h('button', { class: 'btn ' + (danger ? 'danger' : 'primary'), onclick: () => { close(); onConfirm(); } }, confirm);
    const chk = extra && h('label', { class: 'chk' }, h('input', { type: 'checkbox', onchange: (e) => { go.disabled = !e.target.checked; } }), extra);
    if (extra) go.disabled = true;
    modal.append(h('h2', {}, title), ...body.map((b) => (typeof b === 'string' ? h('p', {}, b) : b)), chk,
      h('div', { class: 'foot' }, h('button', { class: 'btn ghost', onclick: close }, 'Anuluj'), go));
  });
}

function reportPush(r) {
  const n = r.pushed.length;
  if (n) toast(`Wysłano do GitHub: ${n} ${plural(n, 'świat', 'światy', 'światów')}${r.files ? ` (${r.files} ${plural(r.files, 'plik', 'pliki', 'plików')}, ${fmtBytes(r.bytes)})` : ''}.`, 'ok');
  for (const [k, why] of r.skipped) toast(`Pominięto „${k.split('/')[1] || k}”: ${why}.`, 'warn');
  if (!n && !r.skipped.length) toast('Nic do wysłania.', 'info');
}

async function svPush(keys, force = []) {
  try { reportPush(await call('sync:push', { keys, force }, { quiet: true })); }
  catch (e) { if (e.cancelled) toast('Anulowano.', 'warn'); else toast(e.message, 'error'); }
  await svRefresh(false);
}

async function svPull(row, opts = {}) {
  const arg = { key: row.key, instId: opts.instId || row.instId || '', mode: opts.copy ? 'copy' : 'replace', confirmOverwrite: Boolean(opts.confirmOverwrite), allowVersionMismatch: Boolean(opts.allowVersionMismatch) };
  try {
    const r = await call('sync:pull', arg, { quiet: true });
    toast(`Pobrano świat „${r.name}” (${r.files} ${plural(r.files, 'plik', 'pliki', 'plików')}, ${fmtBytes(r.bytes)}).` + (r.backup ? ' Poprzednia wersja jest w kopii zapasowej.' : ''), 'ok');
  } catch (e) {
    if (e.cancelled) toast('Anulowano.', 'warn');
    else if (/^LOCAL_CHANGES/.test(e.message)) { await svRefresh(false); const fresh = svRows().find((x) => x.key === row.key); return svConflict(fresh || row); }
    else toast(e.message, 'error');
  }
  await svRefresh(false);
}

function svInstancePicker(row, then) {
  if (S.instances.length === 0) { toast('Najpierw utwórz instancję, do której trafi ten świat.', 'warn'); return; }
  let chosen = row.instId || S.instances.find((i) => i.name && row.key.startsWith(i.name.toLowerCase().slice(0, 4)))?.id || S.instances[0].id;
  openModal((modal, close) => {
    const dd = dropdown({ items: S.instances.map((i) => ({ value: i.id, label: i.name, sub: `Minecraft ${i.mcVersion || ''}` })), value: chosen, onChange: (v) => { chosen = v; } });
    modal.append(h('h2', {}, 'Do której instancji?'),
      h('p', {}, `Świat „${row.name}” nie ma jeszcze miejsca na tym komputerze. Wybierz instancję, w której chcesz w niego grać.`),
      row.meta?.mc ? h('p', {}, `Zapisany w Minecrafcie ${row.meta.mc}${row.meta.loader ? ' · ' + row.meta.loader : ''}.`) : null,
      dd, h('div', { class: 'foot' }, h('button', { class: 'btn ghost', onclick: close }, 'Anuluj'), h('button', { class: 'btn primary', onclick: () => { close(); then(chosen); } }, 'Dalej')));
  });
}

function svConfirmPull(row, instId) {
  const inst = instById(instId) || { name: row.instName, mcVersion: row.instMc };
  const mismatch = row.meta?.mc && inst.mcVersion && row.meta.mc !== inst.mcVersion;
  const replacing = row.local;
  const body = [
    `Pobiorę ${row.pull?.files ?? row.rfiles} ${plural(row.pull?.files ?? row.rfiles, 'plik', 'pliki', 'plików')} (${fmtBytes(row.pull?.bytes ?? row.rsize)}) do instancji „${inst.name}”.`,
    replacing ? 'Aktualna wersja tego świata zostanie zastąpiona wersją z chmury. Wszystko, co miałoby zniknąć lub się zmienić, trafi najpierw do kopii zapasowej w folderze danych launchera (Ustawienia → Zapisy → folder kopii).' : 'Świat zostanie dodany do instancji. Nic na tym komputerze nie zostanie nadpisane.',
  ];
  if (row.meta) body.push(`Ostatnio wysłany z komputera „${row.meta.device?.name || '?'}”, ${fmtWhen(Date.parse(row.meta.time))}.`);
  if (mismatch) body.push(h('div', { class: 'notice glass err' }, svg('alert'), h('p', {}, `Ten świat zapisano w Minecrafcie ${row.meta.mc}, a instancja „${inst.name}” to ${inst.mcVersion}. Otwarcie świata w starszej wersji może go uszkodzić.`)));
  askModal({ title: replacing ? 'Pobrać i zastąpić?' : 'Pobrać świat?', body, confirm: 'Pobierz', extra: mismatch ? 'Rozumiem ryzyko i chcę mimo to pobrać' : null,
    onConfirm: () => svPull(row, { instId, allowVersionMismatch: mismatch, confirmOverwrite: false }) });
}

function svConflict(row) {
  openModal((modal, close) => {
    const side = (title, lines) => h('div', { class: 'side' }, h('b', {}, title), ...lines.map((l) => h('span', {}, l)));
    const opt = (title, desc, run, cls = '') => h('button', { class: 'opt ' + cls, onclick: () => { close(); run(); } }, h('b', {}, title), h('span', {}, desc));
    modal.append(h('h2', {}, `Konflikt: ${row.name}`),
      h('p', {}, 'Ten świat zmieniono i na tym komputerze, i w chmurze (albo nie wiadomo, która wersja jest nowsza). Launcher nigdy nie łączy dwóch wersji świata automatycznie – wybierz, co zachować. Żadna opcja nie kasuje danych bezpowrotnie.'),
      h('div', { class: 'sides' },
        side('Ten komputer', [`${row.lfiles} plików · ${fmtBytes(row.lsize)}`, `Zmieniono: ${fmtWhen(row.lmtime)}`]),
        side('GitHub', [`${row.rfiles} plików · ${fmtBytes(row.rsize)}`, row.meta ? `Z komputera „${row.meta.device?.name || '?'}”` : '', row.meta ? fmtWhen(Date.parse(row.meta.time)) : ''].filter(Boolean))),
      opt('Zachowaj obie wersje', `Pobiorę wersję z chmury jako osobny świat „${row.name} (GitHub …)”. Twoja lokalna zostaje nietknięta. Potem sam zdecydujesz, którą wysłać.`, () => svPull(row, { copy: true }), 'rec'),
      opt('Użyj wersji z chmury', 'Lokalna wersja trafi do kopii zapasowej i zostanie zastąpiona wersją z GitHub.', () => svConfirmReplace(row)),
      opt('Użyj wersji z tego komputera', 'Wyślę ją na GitHub jako nowy commit. Wersja z chmury zostaje w historii repozytorium (można ją odzyskać).', () => askModal({ title: 'Nadpisać wersję w chmurze?', body: ['Wersja z GitHub zostanie zastąpiona wersją z tego komputera. Stara wersja pozostanie w historii commitów repozytorium.'], confirm: 'Wyślij i nadpisz', onConfirm: () => svPush([row.key], [row.key]) })),
      h('div', { class: 'foot' }, h('button', { class: 'btn ghost', onclick: close }, 'Zamknij')));
  });
}
function svConfirmReplace(row) {
  const inst = instById(row.instId) || { name: row.instName, mcVersion: row.instMc };
  const mismatch = row.meta?.mc && inst.mcVersion && row.meta.mc !== inst.mcVersion;
  askModal({ title: 'Zastąpić lokalny świat?', body: [`Lokalna wersja „${row.name}” trafi do kopii zapasowej (${fmtBytes(row.lsize)}), a na jej miejsce zostanie pobrana wersja z GitHub.`,
    mismatch ? h('div', { class: 'notice glass err' }, svg('alert'), h('p', {}, `Świat zapisano w Minecrafcie ${row.meta.mc}, a instancja to ${inst.mcVersion}.`)) : null].filter(Boolean),
  confirm: 'Zastąp', danger: true, extra: mismatch ? 'Rozumiem ryzyko niezgodnej wersji' : null,
  onConfirm: () => svPull(row, { confirmOverwrite: true, allowVersionMismatch: mismatch }) });
}

function svPushAction(row) {
  const go = () => svPush([row.key]);
  if ((row.push?.bytes || row.lsize) > BIG_BYTES) {
    askModal({ title: 'Duża wysyłka', body: [`Do wysłania: ${fmtBytes(row.push?.bytes || row.lsize)}. GitHub ma limity rozmiaru repozytoriów (zalecane do kilku GB), a wysyłka może potrwać dłuższą chwilę. Kontynuować?`], confirm: 'Wyślij', onConfirm: go });
  } else go();
}

function svMismatch(row) {
  const inst = instById(row.instId);
  return Boolean(row.meta?.mc && (inst?.mcVersion || row.instMc) && row.meta.mc !== (inst?.mcVersion || row.instMc));
}

/** Jedno kliknięcie: co zrobić z tym światem. */
function svPlan(row) {
  const who = row.meta?.device?.name ? `„${row.meta.device.name}”` : 'chmury';
  const when = row.meta?.time ? fmtWhen(Date.parse(row.meta.time)) : '';
  switch (row.state) {
    case 'local_only': return { dir: 'up', text: `Nowy świat – jeszcze go nie ma w chmurze · ${fmtBytes(row.lsize)}`, label: 'Wyślij', run: () => svPushAction(row) };
    case 'push': return { dir: 'up', text: `${row.push.files} ${plural(row.push.files, 'zmieniony plik', 'zmienione pliki', 'zmienionych plików')} (${fmtBytes(row.push.bytes)}) do wysłania`, label: 'Wyślij', run: () => svPushAction(row) };
    case 'pull': return { dir: 'down', text: `Nowsza wersja z ${who}${when ? ', ' + when : ''} · ${row.pull.files} ${plural(row.pull.files, 'plik', 'pliki', 'plików')} (${fmtBytes(row.pull.bytes)})`, label: 'Pobierz', run: () => svPullQuick(row) };
    case 'remote_only': return { dir: 'down', text: `Jest tylko w chmurze · ${fmtBytes(row.rsize)}${row.meta?.device?.name ? ' · z ' + who : ''}`, label: 'Pobierz', run: () => (row.instId ? svPullQuick(row) : svInstancePicker(row, (id) => svConfirmPull(row, id))) };
    case 'conflict': return { dir: 'conflict', text: 'Zmieniony na obu komputerach – wybierz, którą wersję zachować', label: 'Rozwiąż', run: () => svConflict(row) };
    case 'synced': return { dir: 'ok', text: `Aktualny${row.lastSynced ? ' · synchronizacja ' + fmtWhen(row.lastSynced) : ''}`, label: '', run: null };
    default: return { dir: 'none', text: row.local ? `${fmtBytes(row.lsize)} · ${row.lfiles} ${plural(row.lfiles, 'plik', 'pliki', 'plików')}` : '', label: '', run: null };
  }
}
/** Pobranie bez dodatkowych pytań, gdy nic lokalnego nie zginie (backup i tak powstaje). Niezgodna wersja MC → pytamy. */
function svPullQuick(row) {
  if (svMismatch(row)) return svConfirmPull(row, row.instId);
  return svPull(row, { instId: row.instId });
}

function svRow(row) {
  const pl = svPlan(row);
  const icon = { up: 'arrow-up', down: 'arrow-down', conflict: 'alert', ok: 'check', none: 'cloud-sync' }[pl.dir];
  const items = [];
  if (row.instId) items.push({ icon: 'folder', label: 'Otwórz folder zapisów', run: () => call('instance:folder', { id: row.instId, sub: 'saves' }).catch(() => {}) });
  if (row.local && row.remote && row.state !== 'conflict') items.push({ icon: 'cloud-up', label: 'Wymuś wysłanie mojej wersji', run: () => askModal({ title: 'Nadpisać wersję w chmurze?', body: ['Wersja z GitHub zostanie zastąpiona wersją z tego komputera. Stara pozostaje w historii commitów.'], confirm: 'Wyślij i nadpisz', onConfirm: () => svPush([row.key], [row.key]) }) });
  if (row.remote) items.push({ icon: 'trash', label: 'Usuń z chmury…', danger: true, run: () => askModal({ title: 'Usunąć świat z GitHub?', body: [`„${row.name}” zniknie z bieżącej wersji repozytorium. Twoja lokalna kopia zostaje, a dane pozostają w historii commitów na GitHubie.`], confirm: 'Usuń z chmury', danger: true, onConfirm: async () => { try { await call('sync:deleteRemote', { key: row.key }, { quiet: true }); toast('Usunięto z chmury.', 'ok'); } catch (e) { toast(e.message, 'error'); } await svRefresh(false); } }) });
  const more = items.length ? h('button', { class: 'btn icon-btn ghost', 'aria-label': 'Więcej', title: 'Więcej', onclick: (e) => openMenu(e.currentTarget, items) }, svg('more')) : null;
  const sub = [row.instName, row.instMc].filter(Boolean).join(' · ');
  const warn = row.bad ? 'W chmurze są pliki o niebezpiecznych nazwach – pobieranie zablokowane.' : row.local && row.valid === false ? 'Brak pliku level.dat – to może nie być świat.' : '';
  return h('div', { class: `wrow glass s-${row.state}` },
    h('div', { class: 'wdir' }, svg(icon)),
    h('div', { class: 'winfo' }, h('b', { title: row.name }, row.name), h('span', { title: sub }, sub), h('span', { class: 'what', title: pl.text }, warn || pl.text)),
    h('div', { class: 'wact' }, pl.run ? h('button', { class: 'btn small ' + (pl.dir === 'conflict' ? 'warn-btn' : 'primary'), 'data-idle': 'game', onclick: pl.run }, svg(pl.dir === 'conflict' ? 'alert' : pl.dir === 'up' ? 'arrow-up' : 'arrow-down'), pl.label) : null, more));
}

async function svPushAll(rows) {
  const keys = rows.filter((r) => r.state === 'push' || r.state === 'local_only').map((r) => r.key);
  const bytes = rows.filter((r) => keys.includes(r.key)).reduce((a, r) => a + (r.push?.bytes || r.lsize || 0), 0);
  if (bytes > BIG_BYTES) return askModal({ title: 'Duża wysyłka', body: [`Do wysłania: ${fmtBytes(bytes)}. Może to potrwać dłuższą chwilę. Kontynuować?`], confirm: 'Wyślij', onConfirm: () => svPush(keys) });
  return svPush(keys);
}
async function svPullAll(rows) {
  const list = rows.filter((r) => (r.state === 'pull' || r.state === 'remote_only') && r.instId && !r.bad && !svMismatch(r));
  let ok = 0;
  for (const r of list) {
    try { await call('sync:pull', { key: r.key, instId: r.instId, mode: 'replace', confirmOverwrite: false, allowVersionMismatch: false }, { quiet: true }); ok++; }
    catch (e) { if (e.cancelled) { toast('Anulowano.', 'warn'); break; } toast(`„${r.name}”: ${e.message.replace(/^LOCAL_CHANGES: /, '')}`, 'error'); }
  }
  if (ok) toast(`Pobrano ${ok} ${plural(ok, 'świat', 'światy', 'światów')}.`, 'ok');
  const skipped = rows.filter((r) => (r.state === 'pull' || r.state === 'remote_only') && !list.includes(r)).length;
  if (skipped) toast(`${skipped} ${plural(skipped, 'świat wymaga', 'światy wymagają', 'światów wymaga')} Twojej decyzji (wybór instancji lub inna wersja Minecrafta).`, 'warn');
  await svRefresh(false);
}

function viewSaves() {
  const root = h('div', {});
  if (!SV.started) { SV.started = true; svLoadLocal().then(() => { if (S.view === 'saves') renderView(); }); }
  if (svConnected() && !SV.loading && (!SV.at || Date.now() - SV.at > 30000)) { SV.at = Date.now(); queueMicrotask(() => svRefresh(false)); }
  const rows = svRows();
  const up = rows.filter((r) => r.state === 'push' || r.state === 'local_only');
  const down = rows.filter((r) => r.state === 'pull' || r.state === 'remote_only');
  const bad = rows.filter((r) => r.state === 'conflict');
  const refresh = h('button', { class: 'btn', 'data-idle': 'game', onclick: () => { SV.at = Date.now(); svRefresh(true); } }, svg('refresh'), 'Odśwież');
  root.append(pageHead('Zapisy', 'Twoje światy z wszystkich instancji. Wysyłaj je do prywatnego repozytorium GitHub i graj dalej na innym komputerze.', svConnected() ? refresh : null));

  if (!svConnected()) {
    root.append(h('div', { class: 'sync-hero glass' }, h('div', { class: 'big-ic' }, svg('cloud-up')),
      h('div', { class: 'grow' }, h('h2', {}, 'Synchronizacja jest wyłączona'), h('p', {}, 'Dodaj nazwę użytkownika i token GitHub – launcher założy prywatne repozytorium na Twoje światy.')),
      h('button', { class: 'btn primary', onclick: () => { S.settingsTab = 'sync'; setView('settings'); } }, 'Skonfiguruj')));
  } else {
    const c = S.config;
    let heroCls = '', title, text;
    if (SV.error) { heroCls = 'bad'; title = 'Nie udało się sprawdzić chmury'; text = SV.error; }
    else if (SV.loading && !SV.status) { title = 'Sprawdzam chmurę…'; text = 'Porównuję światy z repozytorium.'; }
    else if (!SV.status) { title = 'Zapisy'; text = 'Kliknij Odśwież, aby porównać z chmurą.'; }
    else if (!up.length && !down.length && !bad.length) { title = 'Wszystko jest zsynchronizowane'; text = 'Możesz spokojnie przesiąść się na drugi komputer.'; }
    else { heroCls = 'attn'; title = bad.length ? 'Są światy wymagające decyzji' : 'Czeka synchronizacja'; text = 'Poniżej widzisz, co zostanie wysłane lub pobrane. Każdy świat synchronizujesz jednym kliknięciem.'; }
    root.append(h('div', { class: `sync-hero glass ${heroCls}` },
      h('div', { class: 'big-ic' }, SV.loading ? h('span', { class: 'spinner', style: 'margin:0;width:26px;height:26px' }) : svg(SV.error ? 'alert' : heroCls ? 'cloud-sync' : 'check')),
      h('div', { class: 'grow' }, h('h2', {}, title), h('p', {}, text),
        h('div', { class: 'chips' }, chip(`${c.githubUser}/${c.githubRepo}`, 'accent'), chip('prywatne ✓', 'diamond'), chip(`Komputer: ${c.deviceName || 'ten'}`),
          up.length ? chip(`↑ ${up.length} do wysłania`, 'accent') : null, down.length ? chip(`↓ ${down.length} do pobrania`, 'diamond') : null, bad.length ? chip(`${bad.length} ${plural(bad.length, 'konflikt', 'konflikty', 'konfliktów')}`, 'warn') : null)),
      h('div', { class: 'line wrap' },
        down.length ? h('button', { class: 'btn', 'data-idle': 'game', onclick: () => svPullAll(svRows()) }, svg('arrow-down'), `Pobierz wszystko (${down.length})`) : null,
        up.length ? h('button', { class: 'btn primary', 'data-idle': 'game', onclick: () => svPushAll(svRows()) }, svg('arrow-up'), `Wyślij wszystko (${up.length})`) : null)));
    if (S.running) root.append(h('div', { class: 'notice glass' }, svg('alert'), h('p', {}, 'Gra jest uruchomiona – synchronizacja jest zablokowana, dopóki jej nie zamkniesz.')));
  }

  if (!rows.length) {
    if (!SV.loading) root.append(h('div', { class: 'empty glass' }, h('div', { class: 'gem' }, svg('cloud-up')), h('h2', {}, 'Nie ma jeszcze żadnych światów'), h('p', {}, 'Zagraj w dowolnej instancji – świat pojawi się tutaj i będzie można go zsynchronizować.')));
    return root;
  }
  const order = { conflict: 0, pull: 1, remote_only: 1, push: 2, local_only: 2, unknown: 3, synced: 4 };
  const groups = new Map();
  for (const r of rows) { const k = r.instName || '—'; if (!groups.has(k)) groups.set(k, []); groups.get(k).push(r); }
  for (const [name, list] of groups) {
    root.append(h('h2', { class: 'sv-group' }, name, h('small', {}, ` · ${list.length} ${plural(list.length, 'świat', 'światy', 'światów')}`)),
      h('div', { class: 'wlist' }, ...list.sort((a, b) => (order[a.state] - order[b.state]) || ((b.lmtime || 0) - (a.lmtime || 0))).map(svRow)));
  }
  return root;
}

function githubPanel() {
  const cfg = S.config;
  const user = h('input', { class: 'field', value: cfg.githubUser || '', placeholder: 'Nazwa użytkownika GitHub', spellcheck: 'false', autocomplete: 'off', 'aria-label': 'Użytkownik GitHub' });
  const repo = h('input', { class: 'field', value: cfg.githubRepo || 'glass-launcher-saves', placeholder: 'Nazwa repozytorium', spellcheck: 'false', 'aria-label': 'Repozytorium' });
  const token = h('input', { class: 'field', type: 'password', placeholder: cfg.githubConnected ? '•••••••• zapisany (puste = bez zmian)' : 'Wklej token (PAT)', spellcheck: 'false', autocomplete: 'off', 'aria-label': 'Token GitHub' });
  const device = h('input', { class: 'field', value: cfg.deviceName || '', placeholder: 'Nazwa tego komputera, np. PC-dom', maxlength: 40, 'aria-label': 'Nazwa komputera' });
  const msg = h('div', { class: 'sv-msg' });
  const doConnect = async (makePrivate) => {
    msg.replaceChildren();
    btn.disabled = true; btn.textContent = 'Łączę…';
    try {
      const r = await call('sync:connect', { user: user.value, repo: repo.value, token: token.value, deviceName: device.value, makePrivate }, { quiet: true });
      S.config = r.config; SV.status = null; SV.started = false;
      toast(r.result.created ? 'Połączono – utworzyłem prywatne repozytorium.' : 'Połączono z repozytorium (prywatne ✓).', 'ok');
      renderRail(); renderView();
    } catch (e) {
      btn.disabled = false; btn.textContent = cfg.githubConnected ? 'Zapisz i sprawdź' : 'Połącz';
      const pub = /^PUBLIC_REPO:/.test(e.message);
      msg.replaceChildren(h('div', { class: 'notice glass err' }, svg('alert'), h('p', {}, e.message.replace(/^PUBLIC_REPO: /, '')),
        pub ? h('button', { class: 'btn', onclick: () => doConnect(true) }, 'Ustaw jako prywatne') : null));
    }
  };
  const btn = h('button', { class: 'btn primary', onclick: () => doConnect(false) }, cfg.githubConnected ? 'Zapisz i sprawdź' : 'Połącz');
  return h('section', { class: 'panel glass' },
    h('h2', {}, 'Synchronizacja zapisów (GitHub)'),
    h('p', { class: 'desc' }, 'Światy trafiają do PRYWATNEGO repozytorium na Twoim koncie. Launcher odmówi pracy z repozytorium publicznym. Cała komunikacja idzie przez Chromium (WebView2), a token jest zapisany tylko w folderze launchera' + ' (w Windows zaszyfrowany kontem użytkownika).'),
    cfg.githubConnected ? h('div', { class: 'chips' }, chip('Połączono', 'diamond'), chip(`${cfg.githubUser}/${cfg.githubRepo}`, 'accent')) : null,
    h('div', {}, h('label', { class: 'lbl' }, 'Użytkownik'), user),
    h('div', {}, h('label', { class: 'lbl' }, 'Repozytorium (utworzę je jako prywatne, jeśli nie istnieje)'), repo),
    h('div', {}, h('label', { class: 'lbl' }, 'Token dostępu (PAT)'), token),
    h('div', {}, h('label', { class: 'lbl' }, 'Nazwa tego komputera (widoczna przy wersjach w chmurze)'), device),
    msg,
    h('div', { class: 'line wrap' }, btn,
      cfg.githubConnected ? h('button', { class: 'btn', onclick: async () => { try { S.config = await call('sync:disconnect'); SV.status = null; toast('Odłączono. Token usunięty z launchera; światy i repozytorium bez zmian.', 'ok'); renderRail(); renderView(); } catch {} } }, 'Odłącz i usuń token') : null,
      h('button', { class: 'btn', onclick: () => call('sync:openBackups').catch(() => {}) }, svg('folder'), 'Folder kopii zapasowych')),
    h('details', { class: 'help' }, h('summary', {}, 'Jak zdobyć token?'),
      h('ol', { class: 'steps' },
        h('li', {}, 'GitHub → Settings → Developer settings → Personal access tokens → Fine-grained tokens → Generate new token.'),
        h('li', {}, 'Repository access: „All repositories” (launcher sam założy repo) albo „Only select repositories” – wtedy najpierw utwórz puste PRYWATNE repozytorium i wybierz je.'),
        h('li', {}, 'Permissions → Repository: Administration = Read and write, Contents = Read and write. (Klasyczny token: zakres „repo”.)'),
        h('li', {}, 'Wklej token powyżej i kliknij „Połącz”. Na drugim komputerze zrób to samo z tym samym użytkownikiem i repozytorium.')),
      h('div', { style: 'margin-top:12px' }, h('button', { class: 'btn small', onclick: () => api.invoke('shell:external', { url: 'https://github.com/settings/personal-access-tokens/new' }) }, svg('external'), 'Utwórz token na GitHub'))));
}

// ---------------------------------------------------------------- widok: ustawienia
function viewSettings() {
  const cfg = S.config;
  const acc = cfg.account || { type: 'offline', name: 'Gracz' };
  const isMs = acc.type === 'microsoft';
  const tabs = [
    { id: 'account', label: 'Konto', icon: 'user' }, { id: 'game', label: 'Gra', icon: 'sliders' }, { id: 'sync', label: 'Zapisy w chmurze', icon: 'cloud-sync' },
    { id: 'sources', label: 'Źródła paczek', icon: 'compass' }, { id: 'data', label: 'Dane i diagnostyka', icon: 'folder' },
  ];
  const cur = tabs.some((t) => t.id === S.settingsTab) ? S.settingsTab : 'account';
  const row = (title, desc, control) => h('div', { class: 'srow' }, h('div', {}, h('b', {}, title), desc ? h('p', {}, desc) : null), control);

  const panes = {
    account: () => [
      h('section', { class: 'panel glass' }, h('h2', {}, 'Konto Microsoft'),
        h('p', { class: 'desc' }, 'Potrzebne do gry na serwerach online. Do gry jednoosobowej wystarczy nick offline.'),
        h('div', { class: 'srow' }, h('div', { class: 'line' }, avatarEl(cfg.msProfile?.name || acc.name, 44), h('div', { class: 'grow' }, h('b', {}, cfg.msProfile ? cfg.msProfile.name : 'Niezalogowany'), h('p', {}, cfg.msProfile ? (isMs ? 'Aktywne konto' : 'Zalogowany, aktywny jest nick offline') : 'Tryb offline'))),
          cfg.msProfile
            ? h('button', { class: 'btn', onclick: async () => { try { S.config = await call('auth:logout'); renderRail(); renderView(); } catch {} } }, 'Wyloguj')
            : h('button', { class: 'btn primary', onclick: async () => { try { const r = await call('auth:microsoft'); S.config = r.config; toast(`Zalogowano jako ${r.name}.`, 'ok'); renderRail(); renderView(); } catch {} } }, 'Zaloguj przez Microsoft'))),
      h('section', { class: 'panel glass' }, h('h2', {}, 'Nicki offline'),
        h('p', { class: 'desc' }, 'Zapisz kilka nicków i przełączaj je jednym kliknięciem. Tak samo działa menu pod awatarem w lewym panelu.'),
        accountBody(() => renderView(), false)),
    ],
    game: () => {
      const max = Math.max(2048, Math.min(S.totalRam, 32768));
      const rc = rangeControl({ min: 1024, max, step: 512, value: Math.min(cfg.ram || 4096, max), format: fmtGb, onInput: (v) => saveConfig({ ram: v }) });
      const args = h('input', { class: 'field', value: cfg.javaArgs || '', placeholder: 'Domyślnie: -XX:+UseG1GC …', spellcheck: 'false', 'aria-label': 'Argumenty Javy' });
      args.addEventListener('input', () => saveConfig({ javaArgs: args.value }));
      return [h('section', { class: 'panel glass' }, h('h2', {}, 'Wydajność'),
        h('div', { class: 'rangebox' }, h('div', { class: 'val' }, h('span', {}, 'Domyślna pamięć RAM'), rc.out), rc.input,
          h('p', { class: 'desc', style: 'margin:0' }, `Masz ${fmtGb(S.totalRam)} pamięci. Większe paczki zwykle potrzebują 6–8 GB. Każdą instancję można ustawić osobno.`)),
        h('div', {}, h('label', { class: 'lbl' }, 'Dodatkowe argumenty Javy'), args)),
      h('section', { class: 'panel glass' }, h('h2', {}, 'Flagi JVM'),
        h('p', { class: 'desc' }, 'Zoptymalizowany zestaw (G1GC) zmniejsza przycinki w grach z wieloma modami. Gdy dana Java go nie lubi, przełącz na podstawowy. Własne argumenty powyżej mają pierwszeństwo.'),
        segmented([{ value: 'tuned', label: 'Zoptymalizowane (zalecane)' }, { value: 'basic', label: 'Podstawowe' }], cfg.jvmProfile || 'tuned', async (v) => { try { S.config = await call('config:set', { jvmProfile: v }); renderView(); } catch { /* błąd pokazany */ } })),
      h('section', { class: 'panel glass' }, h('h2', {}, 'Zachowanie'),
        row('Zminimalizuj launcher po starcie gry', 'Okno wróci samo, gdy zamkniesz Minecrafta.', toggle(cfg.minimizeOnPlay !== false, (v) => saveConfig({ minimizeOnPlay: v }), 'Zminimalizuj launcher po starcie gry')),
        row('Język interfejsu / Interface language', 'Komunikaty techniczne z procesu głównego i opisy projektów mogą pozostać w oryginalnym języku.', segmented([{ value: 'pl', label: 'Polski' }, { value: 'en', label: 'English' }], cfg.lang || 'pl', async (v) => { try { S.config = await call('config:set', { lang: v }); window.I18N && window.I18N.set(v); renderRail(); renderView(); } catch { /* błąd pokazany */ } })))];
    },
    sync: () => [githubPanel()],
    sources: () => {
      const key = h('input', { class: 'field', type: 'password', value: cfg.curseforgeApiKey || '', placeholder: 'Wklej klucz API', spellcheck: 'false', autocomplete: 'off', 'aria-label': 'Klucz API CurseForge' });
      const eye = h('button', { class: 'btn icon-btn', type: 'button', 'aria-label': 'Pokaż lub ukryj klucz', onclick: () => { key.type = key.type === 'password' ? 'text' : 'password'; } }, svg('eye'));
      return [
        h('section', { class: 'panel glass' }, h('h2', {}, 'Modrinth'), h('p', { class: 'desc' }, 'Działa od razu, bez klucza i bez konfiguracji.'), h('div', {}, chip('Gotowe', 'diamond'))),
        h('section', { class: 'panel glass' }, h('h2', {}, 'CurseForge'),
          h('p', { class: 'desc' }, 'Potrzebny tylko do przeglądania CurseForge. Klucz jest darmowy i zapisuje się wyłącznie w folderze launchera.'),
          h('div', { class: 'line' }, h('div', { class: 'grow' }, key), eye),
          h('div', { class: 'line wrap' },
            h('button', { class: 'btn primary', onclick: async () => { try { S.config = await call('config:set', { curseforgeApiKey: key.value }); toast('Zapisano klucz.', 'ok'); renderRail(); } catch {} } }, 'Zapisz klucz'),
            h('button', { class: 'btn', onclick: () => api.invoke('shell:external', { url: 'https://console.curseforge.com/' }) }, svg('external'), 'Otwórz konsolę CurseForge')),
          h('details', { class: 'help' }, h('summary', {}, 'Jak zdobyć klucz?'),
            h('ol', { class: 'steps' }, h('li', {}, 'Zaloguj się na console.curseforge.com.'), h('li', {}, 'W menu wybierz „API keys”.'), h('li', {}, 'Skopiuj klucz i wklej go powyżej.'))))];
    },
    data: () => {
      const sizes = h('div', { class: 'sizes' }, h('span', { class: 'chip' }, h('span', { class: 'spinner', style: 'width:12px;height:12px;margin:0' }), 'Liczę rozmiar…'));
      api.invoke('storage:size').then((r) => {
        if (!r.ok || S.view !== 'settings') return;
        const d = r.data;
        sizes.replaceChildren(chip(`Razem ${fmtBytes(d.total)}`, 'accent'), chip(`Instancje ${fmtBytes(d.instances)}`), chip(`Minecraft ${fmtBytes(d.minecraft)}`), chip(`Java ${fmtBytes(d.runtime)}`));
      });
      const diagBtn = h('button', { class: 'btn primary', onclick: async () => {
        diagBtn.disabled = true; diagBtn.textContent = 'Testuję…';
        setView('console');
        try { const r = await call('net:diagnose'); toast(r.failed ? `Test zakończony: nieudanych prób: ${r.failed}. Szczegóły w Konsoli.` : 'Wszystkie połączenia działają.', r.failed ? 'warn' : 'ok'); } catch { /* toast pokazany */ }
      } }, 'Test połączenia');
      return [
        h('section', { class: 'panel glass' }, h('h2', {}, 'Dane launchera'),
          h('p', { class: 'desc' }, 'Wszystko – Java, Minecraft, mody i światy – leży w jednym folderze obok launchera. Żeby przenieść go na inny komputer lub pendrive, skopiuj cały folder.'),
          h('div', { class: 'path' }, S.paths.data || ''), sizes,
          h('div', {}, h('button', { class: 'btn', onclick: () => call('shell:openData').catch(() => {}) }, svg('folder'), 'Otwórz folder danych'))),
        h('section', { class: 'panel glass' }, h('h2', {}, 'O launcherze'),
          h('p', { class: 'desc' }, `Glass Launcher ${S.version || ''}. Aktualizacja podmienia tylko pliki programu – folder data/ zostaje nietknięty.`),
          (() => { const out = h('span', { class: 'desc', style: 'margin:0' }); const b = h('button', { class: 'btn', onclick: () => checkUpdateNow(b, out) }, 'Sprawdź aktualizacje'); return h('div', { class: 'line wrap' }, b, out); })(),
          row('Sprawdzaj aktualizacje przy starcie', 'Jedno zapytanie do GitHub po uruchomieniu. Nic nie jest instalowane bez Twojej zgody.', toggle(cfg.checkUpdates !== false, (v) => saveConfig({ checkUpdates: v }), 'Sprawdzaj aktualizacje')),
          h('div', {}, h('button', { class: 'btn ghost', onclick: () => api.invoke('shell:external', { url: REPO_URL }) }, svg('external'), 'Kod źródłowy na GitHub'))),
        h('section', { class: 'panel glass' }, h('h2', {}, 'Diagnostyka'),
          h('p', { class: 'desc' }, 'Gdy wyszukiwanie albo pobieranie nie działa, uruchom test sieci – opisze w Konsoli, co dokładnie zawodzi.'),
          h('div', { class: 'line wrap' }, diagBtn, h('button', { class: 'btn', onclick: () => call('shell:openLogs').catch(() => {}) }, svg('folder'), 'Folder logów')),
          row('Szczegółowe logowanie w Konsoli', 'Pokazuje każde żądanie sieciowe. Do pliku logu trafia ono zawsze.', toggle(Boolean(cfg.verboseLog), (v) => saveConfig({ verboseLog: v }), 'Szczegółowe logowanie')))];
    },
  };
  const nav = h('nav', { class: 'set-nav', 'aria-label': 'Sekcje ustawień' }, tabs.map((t) => h('button', { class: cur === t.id ? 'active' : '', onclick: () => { S.settingsTab = t.id; renderView(); } }, svg(t.icon), t.label)));
  return h('div', {}, pageHead('Ustawienia'), h('div', { class: 'set-layout' }, nav, h('div', { class: 'set-pane fade-swap' }, ...panes[cur]())));
}

// ---------------------------------------------------------------- pasek zadań
let tb = null; // {mode, els}
const PHASES = [
  { test: /^Przygotowanie:/, steps: [['Java', 0, .075], ['Loader', .075, .28], ['Pliki Minecrafta', .28, .75], ['Mody', .75, .94], ['Logowanie', .94, 1]] },
  { test: /^Sprawdzanie plików/, steps: [['Java', 0, .08], ['Loader', .08, .3], ['Pliki Minecrafta', .3, .8], ['Mody', .8, 1]] },
  { test: /^Instalacja:/, steps: [['Pobranie paczki', 0, .075], ['Java i Minecraft', .075, .6], ['Mody', .6, .95], ['Konfiguracja', .95, 1]] },
  { test: /^Wysyłanie zapisów/, steps: [['Skanowanie', 0, .1], ['Wysyłanie plików', .1, .8], ['Commit', .8, 1]] },
  { test: /^Pobieranie zapisu/, steps: [['Łączenie', 0, .05], ['Pobieranie plików', .05, .9], ['Zapisywanie', .9, 1]] },
  { test: /^Sprawdzanie zapisów/, steps: [['Łączenie z GitHub', 0, .1], ['Porównywanie światów', .1, 1]] },
];
const fmtSpeed = (bps) => (bps >= 1048576 ? (bps / 1048576).toLocaleString(LOC(), { maximumFractionDigits: 1, minimumFractionDigits: 1 }) + ' MB/s' : Math.max(1, Math.round(bps / 1024)).toLocaleString(LOC()) + ' KB/s');
const fmtElapsed = (ms) => { const s = Math.floor(ms / 1000); return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`; };

/** Karta postępu: tytuł, bieżący krok z nazwą, szczegół od procesu głównego, segmenty kroków, pasek i czas. */
function taskCard(withTitle = true) {
  const title = h('span', { class: 't-title' });
  const cancel = h('button', { class: 'btn small', onclick: () => api.invoke('task:cancel') }, 'Anuluj');
  const phaseB = h('b'), phaseS = h('span');
  const steps = h('div', { class: 't-steps' }), names = h('div', { class: 't-names' });
  const fill = h('i'), pct = h('span', { class: 't-pct' });
  const bar = h('div', { class: 'bar', role: 'progressbar', 'aria-valuemin': '0', 'aria-valuemax': '100' }, fill);
  const metaL = h('span'), metaR = h('span');
  const queueBox = h('div', { class: 't-queue', hidden: true });
  const el = h('div', { class: 'tcard', style: 'display:grid;gap:12px' },
    withTitle ? h('div', { class: 't-head' }, title) : null,
    h('div', { class: 't-phase' }, phaseB, phaseS), steps, names,
    h('div', { class: 't-row' }, bar, pct, cancel), h('div', { class: 't-meta' }, metaL, metaR), queueBox);
  let key = '', t0 = 0, last = null, ticker = null;
  const tick = () => {
    if (!last) return;
    const dl = last.speed > 0 ? ` · ↓ ${fmtSpeed(last.speed)}` : '';
    metaR.textContent = 'Czas: ' + fmtElapsed(Date.now() - t0) + dl + (last.downloaded > 1048576 ? ` · pobrano ${fmtBytes(last.downloaded)}` : '');
    metaR.classList.toggle('dl', last.speed > 0);
  };
  const api_ = {
    el,
    stop() { clearInterval(ticker); },
    setQueue(q) {
      queueBox.hidden = !q.length || !withTitle;
      if (queueBox.hidden) return;
      queueBox.replaceChildren(h('b', {}, `W kolejce (${q.length})`), ...q.map((x) => h('div', { class: 'q-item' }, h('span', { title: x.title }, x.title), h('button', { class: 'btn icon-btn ghost', 'aria-label': 'Usuń z kolejki: ' + x.title, title: 'Usuń z kolejki', onclick: () => api.invoke('queue:cancel', { id: x.id }) }, svg('x')))));
    },
    update(t) {
      if (!t) return;
      last = t;
      if (key !== t.title) { key = t.title; t0 = Date.now(); clearInterval(ticker); ticker = setInterval(tick, 1000); }
      const p = Math.max(0, Math.min(100, Math.round(t.pct * 100)));
      const ph = (PHASES.find((x) => x.test.test(t.title)) || { steps: [] }).steps;
      title.textContent = t.title;
      if (ph.length) {
        let idx = ph.findIndex((x) => t.pct < x[2]); if (idx < 0) idx = ph.length - 1;
        if (steps.childElementCount !== ph.length || steps.dataset.k !== key) {
          steps.dataset.k = key;
          steps.replaceChildren(...ph.map(() => h('i')));
          names.replaceChildren(...ph.map((x) => h('span', { title: x[0] }, x[0])));
        }
        [...steps.children].forEach((e, n) => { e.className = n < idx ? 'done' : n === idx ? 'active' : ''; });
        [...names.children].forEach((e, n) => { e.className = n < idx ? 'done' : n === idx ? 'active' : ''; });
        phaseB.textContent = ph[idx][0];
        phaseS.textContent = t.label || '';
        metaL.textContent = `Krok ${idx + 1} z ${ph.length}`;
      } else {
        steps.replaceChildren(); names.replaceChildren();
        phaseB.textContent = t.label || 'Trwa…'; phaseS.textContent = '';
        metaL.textContent = '';
      }
      pct.textContent = p + '%';
      fill.style.width = p + '%';
      bar.setAttribute('aria-valuenow', String(p));
      cancel.hidden = !t.cancellable || !withTitle;
      tick();
    },
  };
  return api_;
}

let tcard = null, tmode = '';
function renderTask() {
  const el = $('#taskbar');
  const inGame = S.view === 'game';
  const mode = S.task && !(inGame && S.launching) ? 'task' : S.running && !inGame ? 'game' : '';
  if (mode !== tmode) {
    if (tcard) tcard.stop();
    tcard = null; tmode = mode;
    el.replaceChildren();
    if (!mode) { el.classList.add('hidden'); return; }
    el.classList.remove('hidden');
    el.style.animation = 'none'; void el.offsetWidth; el.style.animation = '';
    if (mode === 'task') { tcard = taskCard(); el.append(tcard.el); }
    else {
      const inst = instById(S.running);
      el.append(h('div', { class: 't-row' },
        h('span', { class: 't-title grow', style: 'flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap' }, h('span', { class: 'dot' }), `Gra działa: ${inst ? inst.name : S.running}`),
        h('button', { class: 'btn small', onclick: () => setView('game') }, svg('gamepad'), 'Pokaż'),
        h('button', { class: 'btn danger small', onclick: () => call('instance:stop').catch(() => {}) }, svg('stop'), 'Zamknij grę')));
    }
  }
  if (mode === 'task' && tcard) { tcard.update(S.task); tcard.setQueue(S.queue || []); }
}

// ---------------------------------------------------------------- widok: gra
function viewGame() {
  const id = S.running || S.launching;
  const inst = instById(id);
  if (!inst) { queueMicrotask(() => setView('library')); return h('div'); }
  const acc = S.config.account || { name: 'Gracz' };
  const pill = h('div', { class: 'status-pill' }), timeEl = h('div', { class: 'timer' }), timeSub = h('small');
  const stepper = h('div', { class: 'stepper' }), logBox = h('div', { class: 'mini-log' }), taskHolder = h('div');
  const card = taskCard(false);
  taskHolder.append(card.el);
  const stop = h('button', { class: 'btn danger big' }, svg('stop'), 'Zamknij grę');
  stop.addEventListener('click', () => (S.running ? call('instance:stop').catch(() => {}) : api.invoke('task:cancel')));
  const hero = h('section', { class: 'game-hero glass', style: `--h:${hueOf(inst.id)}` },
    logoEl(inst.logo, inst.name),
    h('div', { class: 'grow' }, pill, h('h1', { title: inst.name }, inst.name),
      h('div', { class: 'game-meta' }, chip(inst.mcVersion, 'accent'), chip(loaderLabel(inst), inst.loader ? 'diamond' : ''), h('span', { class: 'player-chip' }, avatarEl(acc.name, 24), h('span', {}, acc.name || 'Gracz')))),
    h('div', {}, timeEl, timeSub));
  let shown = -1;
  const paint = () => {
    const running = Boolean(S.running);
    const stage = S.task ? 0 : !running ? 1 : S.gameReady ? 3 : 2;
    pill.className = 'status-pill' + (stage === 3 ? ' ok' : '');
    pill.replaceChildren(h('i'), stage === 3 ? 'Jesteś w grze' : stage === 2 ? 'Minecraft się wczytuje…' : stage === 1 ? 'Uruchamiam Javę…' : 'Sprawdzam i przygotowuję pliki…');
    timeEl.textContent = running ? fmtElapsed(Date.now() - (S.gameSince || Date.now())) : 'Start';
    timeSub.textContent = running ? 'czas od uruchomienia' : 'przygotowanie gry';
    const last = S.gameLines[S.gameLines.length - 1] || '';
    const defs = [
      ['Sprawdzenie plików', stage > 0 ? 'Java, Minecraft, loader i mody w porządku' : (S.task?.label || 'Trwa weryfikacja…')],
      ['Start Javy', stage > 1 ? 'Proces gry uruchomiony' : stage === 1 ? 'Za chwilę pojawi się okno gry' : ''],
      ['Wczytywanie Minecrafta', stage === 2 ? (last.slice(0, 90) || 'Ładowanie modów i zasobów — przy dużych paczkach to nawet kilka minut') : stage > 2 ? 'Zasoby i mody wczytane' : ''],
      ['Gra działa', stage === 3 ? 'Miłej gry! Okno Minecrafta jest otwarte' : ''],
    ];
    stepper.replaceChildren(...defs.map((d, n) => h('div', { class: 'step' + (n < stage || stage === 3 && n === 3 ? ' done' : n === stage ? ' active' : '') },
      h('span', { class: 'dot-s' }, n < stage || (stage === 3 && n === 3) ? svg('check') : null), h('div', { class: 'grow' }, h('span', {}, d[0]), d[1] ? h('small', {}, d[1]) : null))));
    taskHolder.hidden = !S.task;
    if (S.task) card.update(S.task);
    if (S.gameLines.length !== shown) {
      shown = S.gameLines.length;
      const atEnd = logBox.scrollHeight - logBox.scrollTop - logBox.clientHeight < 40;
      logBox.replaceChildren(...(S.gameLines.length ? S.gameLines.slice(-60).map((l) => h('div', { class: /ERROR|Exception/.test(l) ? 'ln-err' : /WARN/.test(l) ? 'ln-warn' : '' }, l)) : [h('div', { class: 'dim' }, 'Tu pojawi się komunikat gry, gdy tylko wystartuje.')]));
      if (atEnd) logBox.scrollTop = logBox.scrollHeight;
    }
    stop.hidden = !(S.running || S.task);
    stop.lastChild.textContent = S.running ? 'Zamknij grę' : 'Anuluj start';
  };
  G.paint = paint; G.timer = setInterval(paint, 1000);
  const root = h('div', {}, pageHead('Gra', null), hero,
    h('div', { class: 'game-grid' },
      h('section', { class: 'game-card glass' }, h('h2', {}, 'Co się dzieje'), taskHolder, stepper),
      h('section', { class: 'game-card glass' }, h('h2', {}, 'Komunikaty gry'), logBox)),
    h('div', { class: 'game-actions' }, stop,
      h('button', { class: 'btn', onclick: () => setView('console') }, svg('console'), 'Pełna konsola'),
      h('button', { class: 'btn', onclick: () => call('instance:folder', { id: inst.id }).catch(() => {}) }, svg('folder'), 'Folder gry')),
    svConnected() ? h('div', { class: 'tip glass' }, svg('cloud-sync'), h('p', {}, 'Po zakończeniu gry wejdź w „Zapisy” i wyślij światy do chmury, żeby kontynuować na innym komputerze.')) : null);
  paint();
  return root;
}

// ---------------------------------------------------------------- start
// ================================================================ nowe funkcje (2.4)
const fmtPlay = (sec) => {
  sec = Math.round(sec || 0);
  if (sec < 60) return sec ? 'mniej niż minuta' : '0 min';
  const m = Math.floor(sec / 60), hh = Math.floor(m / 60);
  return hh ? `${hh} h ${m % 60} min` : `${m} min`;
};
const spinner = (text) => h('div', { class: 'wait' }, h('i', { class: 'spin' }), h('span', {}, text));

// ---- aktualizacja paczki
async function checkPackUpdate(inst, force) {
  if (!inst || inst.origin === 'custom' || (!inst.cf && !inst.mr)) return null;
  const cached = S.packUpd[inst.id];
  if (cached && !force && Date.now() - cached.at < 10 * 60 * 1000) return cached.info;
  try {
    const info = await call('update:checkPack', { id: inst.id }, { quiet: true });
    S.packUpd[inst.id] = { at: Date.now(), info };
    return info;
  } catch { return null; }
}
const packUpdAvailable = (inst) => Boolean(S.packUpd[inst.id] && S.packUpd[inst.id].info && S.packUpd[inst.id].info.available);

function packBanner(inst) {
  const info = S.packUpd[inst.id] && S.packUpd[inst.id].info;
  if (!info || !info.available || !info.latest) return null;
  return h('div', { class: 'banner glass' },
    h('div', { class: 'b-ico' }, svg('arrow-up')),
    h('div', { class: 'grow' }, h('b', {}, 'Dostępna nowa wersja paczki'),
      h('p', {}, `${info.current || 'Obecna wersja'} → ${info.latest.name}. Zobaczysz, co się zmieni, zanim cokolwiek ruszymy – a przed aktualizacją powstanie migawka do cofnięcia.`)),
    h('button', { class: 'btn primary', 'data-idle': 'game', onclick: () => openPackUpdate(inst) }, 'Zobacz zmiany'));
}

function diffList(title, items, kind) {
  if (!items.length) return null;
  const MAX = 8;
  const box = h('details', { class: 'diff ' + kind, open: kind !== 'unchanged' && items.length <= 12 }, h('summary', {}, h('b', {}, title), h('i', {}, String(items.length))),
    h('div', { class: 'diff-list' }, items.slice(0, 60).map((x, i) => h('div', { class: 'diff-row', style: i >= MAX ? '' : '' },
      h('span', { class: 'dn', title: x.name }, x.name),
      x.from && x.to ? h('span', { class: 'dv' }, `${x.from} → ${x.to}`) : h('span', { class: 'dv' }, x.to || x.from || '')))),
    items.length > 60 ? h('p', { class: 'hint' }, `…i ${items.length - 60} więcej`) : null);
  return box;
}

async function openPackUpdate(inst) {
  const info = (await checkPackUpdate(inst, true)) || (S.packUpd[inst.id] && S.packUpd[inst.id].info);
  if (!info || !info.supported) { toast('Ta instancja nie pochodzi z paczki, którą da się aktualizować.', 'warn'); return; }
  let versionId = (info.latest && info.latest.id) || '';
  let overwrite = false;
  openModal((m, close) => {
    m.classList.add('wide');
    const body = h('div', { class: 'upd-body' });
    const foot = h('div', { class: 'foot' });
    const paintChoose = () => {
      const items = info.versions.map((v) => ({ value: v.id, label: v.name + (v.id === info.currentId ? ' (obecna)' : ''), sub: [v.release !== 'Release' ? v.release : '', fmtDate(v.date)].filter(Boolean).join(' · ') }));
      body.replaceChildren(
        h('p', {}, `Obecna wersja: `, h('b', {}, info.current || '—')),
        h('div', {}, h('label', { class: 'lbl' }, 'Zaktualizuj do'), dropdown({ items, value: versionId, onChange: (v) => { versionId = v; paintChoose(); } })),
        h('p', { class: 'hint' }, 'Najpierw pokażemy listę zmian – nic nie zostanie zmienione, dopóki nie zatwierdzisz.'));
      foot.replaceChildren(h('button', { class: 'btn ghost', onclick: close }, 'Anuluj'),
        h('button', { class: 'btn primary', disabled: !versionId || versionId === info.currentId, onclick: preview }, 'Sprawdź zmiany'));
    };
    const preview = async () => {
      body.replaceChildren(spinner('Pobieram nową wersję paczki i porównuję mody…'));
      foot.replaceChildren(h('button', { class: 'btn ghost', onclick: () => { call('task:cancel').catch(() => {}); close(); } }, 'Anuluj'));
      let d;
      try { d = await call('update:pack', { id: inst.id, versionId, apply: false }); } catch { close(); return; }
      const mcChange = d.mcFrom !== d.mcTo;
      const ldChange = d.loaderFrom !== d.loaderTo;
      body.replaceChildren(
        h('div', { class: 'diff-sum' },
          h('div', { class: 'ds add' }, h('b', {}, String(d.added.length)), h('span', {}, 'nowe')),
          h('div', { class: 'ds upd' }, h('b', {}, String(d.updated.length)), h('span', {}, 'zaktualizowane')),
          h('div', { class: 'ds rem' }, h('b', {}, String(d.removed.length)), h('span', {}, 'usunięte')),
          h('div', { class: 'ds keep' }, h('b', {}, String(d.keptUser)), h('span', {}, 'Twoje zostają'))),
        (mcChange || ldChange) ? h('div', { class: 'notice glass' }, svg('alert'), h('p', {}, `Ta wersja zmienia ${mcChange ? `Minecrafta (${d.mcFrom} → ${d.mcTo})` : ''}${mcChange && ldChange ? ' i ' : ''}${ldChange ? `loader (${d.loaderFrom || 'brak'} → ${d.loaderTo || 'brak'})` : ''}. Światy zapisane w starszej wersji mogą się nie wczytać albo zostać zmodyfikowane – zrób kopię w Zapisach.`)) : null,
        diffList('Nowe', d.added, 'add'), diffList('Zaktualizowane', d.updated, 'upd'), diffList('Usunięte z paczki', d.removed, 'rem'),
        d.failures.length ? h('p', { class: 'hint warn' }, `${d.failures.length} ${plural(d.failures.length, 'plik', 'pliki', 'plików')} z nowej wersji trzeba będzie pobrać ręcznie.`) : null,
        h('label', { class: 'chk' }, h('input', { type: 'checkbox', onchange: (e) => { overwrite = e.target.checked; } }), 'Nadpisz też moje zmiany w konfiguracji ustawieniami z nowej wersji'),
        h('p', { class: 'hint' }, 'Twoje własne mody, światy i opcje gry zostają. Przed zmianą launcher zrobi migawkę, którą można przywrócić jednym kliknięciem.'));
      foot.replaceChildren(h('button', { class: 'btn ghost', onclick: close }, 'Anuluj'),
        h('button', { class: 'btn primary', 'data-idle': 'game', onclick: async () => {
          close();
          try {
            const r = await call('update:pack', { id: inst.id, versionId, apply: true, overwriteConfig: overwrite });
            delete S.packUpd[inst.id];
            await loadMods(inst.id);
            toast(`Paczka zaktualizowana do ${r.versionName}.`, 'ok', r.snapshot ? { label: 'Cofnij', run: () => restoreSnapshot(inst, r.snapshot) } : null);
            if (S.view === 'instance') { renderView(); }
          } catch { /* błąd pokazany */ }
        } }, svg('arrow-up'), 'Zaktualizuj paczkę'));
    };
    m.append(h('h2', {}, 'Aktualizacja paczki'), body, foot);
    paintChoose();
  });
}

// ---- aktualizacja modów
function openModUpdates(inst) {
  openModal((m, close) => {
    m.classList.add('wide');
    const body = h('div', { class: 'upd-body' }, spinner('Sprawdzam, czy są nowsze wersje modów…'));
    const foot = h('div', { class: 'foot' }, h('button', { class: 'btn ghost', onclick: close }, 'Zamknij'));
    m.append(h('h2', {}, 'Aktualizacje modów'), body, foot);
    call('update:checkMods', { id: inst.id }, { quiet: true }).then((list) => {
      if (!list.length) { body.replaceChildren(h('div', { class: 'empty small' }, h('div', { class: 'gem' }, svg('check')), h('h3', {}, 'Wszystko jest aktualne'), h('p', {}, `Mody w „${inst.name}” są w najnowszych wersjach pasujących do Minecrafta ${inst.mcVersion}.`))); return; }
      const sel = new Set(list.map((u) => u.fileName));
      const run = async (only) => {
        close();
        try {
          const r = await call('update:mods', { id: inst.id, only });
          await loadMods(inst.id);
          toast(r.updated.length ? `Zaktualizowano ${r.updated.length} ${modsWord(r.updated.length)}.` : 'Nic nie zaktualizowano.', r.failures.length ? 'warn' : 'ok', r.snapshot ? { label: 'Cofnij', run: () => restoreSnapshot(inst, r.snapshot) } : null);
          if (S.view === 'instance') renderInstPane();
        } catch { /* błąd pokazany */ }
      };
      const btn = h('button', { class: 'btn primary', 'data-idle': 'game', onclick: () => run([...sel]) }, svg('arrow-up'), `Zaktualizuj (${sel.size})`);
      const upd = () => { btn.lastChild.textContent = `Zaktualizuj (${sel.size})`; btn.disabled = !sel.size; };
      body.replaceChildren(h('p', {}, `Dostępne aktualizacje: ${list.length}. Wersje są dobrane do Minecrafta ${inst.mcVersion}${inst.loader ? ' i loadera ' + loaderName(inst.loader.type) : ''}. Przed zmianą powstanie migawka.`),
        h('div', { class: 'mlist' }, list.map((u) => h('label', { class: 'mrow upd' },
          h('input', { type: 'checkbox', checked: true, onchange: (e) => { e.target.checked ? sel.add(u.fileName) : sel.delete(u.fileName); upd(); } }),
          logoEl(u.icon, u.name), h('div', { class: 'mi' }, h('b', { title: u.name }, u.name), h('span', {}, `${u.current} → ${u.latest}`), u.changelog ? h('details', { class: 'chlog', onclick: (e) => e.stopPropagation() }, h('summary', {}, 'Co nowego'), h('pre', {}, u.changelog)) : null),
          u.release !== 'Release' ? chip(u.release, 'warn') : null))));
      foot.replaceChildren(h('button', { class: 'btn ghost', onclick: close }, 'Zamknij'), btn);
    }).catch((e) => { body.replaceChildren(h('div', { class: 'notice err glass' }, svg('alert'), h('p', {}, e.message || 'Nie udało się sprawdzić aktualizacji.'))); });
  });
}

// ---- migawki
async function restoreSnapshot(inst, id) {
  try { await call('snapshot:restore', { id: inst.id, snapshot: id }); await loadMods(inst.id); delete S.snaps[inst.id]; toast('Przywrócono migawkę.', 'ok'); if (S.view === 'instance') renderView(); } catch { /* błąd pokazany */ }
}
async function loadSnaps(inst) {
  try { S.snaps[inst.id] = await call('snapshot:list', { id: inst.id }, { quiet: true }); } catch { S.snaps[inst.id] = []; }
}
function snapshotsPane(inst) {
  const pane = h('div', { class: 'snap-pane' });
  const list = S.snaps[inst.id];
  if (!list) { loadSnaps(inst).then(() => { if (S.view === 'instance' && S.openInstance === inst.id && S.instTab === 'snapshots') renderInstPane(); }); pane.append(spinner('Wczytuję migawki…')); return pane; }
  pane.append(h('section', { class: 'panel glass' },
    h('h2', {}, 'Migawki instancji'),
    h('p', { class: 'desc' }, 'Migawka to kopia modów, konfiguracji, shaderów i opcji gry (bez światów – te są w Zapisach). Launcher robi ją sam przed aktualizacją paczki, aktualizacją modów i każdym przywracaniem, więc zawsze możesz wrócić do stanu, w którym wszystko działało.'),
    h('div', { class: 'line wrap' },
      h('button', { class: 'btn primary', 'data-idle': 'game', onclick: () => {
        const f = h('input', { class: 'field', placeholder: 'Np. „Działa z shaderami”', maxlength: 60 });
        openModal((m, close) => m.append(h('h2', {}, 'Nowa migawka'), h('p', {}, 'Dodaj krótki opis, żeby wiedzieć, do czego wracasz (opcjonalnie).'), f,
          h('div', { class: 'foot' }, h('button', { class: 'btn ghost', onclick: close }, 'Anuluj'),
            h('button', { class: 'btn primary', onclick: async () => { close(); try { await call('snapshot:create', { id: inst.id, reason: f.value }); delete S.snaps[inst.id]; toast('Migawka zapisana.', 'ok'); renderInstPane(); } catch { /* błąd pokazany */ } } }, 'Zapisz migawkę'))));
        setTimeout(() => f.focus(), 50);
      } }, svg('plus'), 'Zrób migawkę teraz'))));
  if (!list.length) { pane.append(h('div', { class: 'empty small glass' }, h('div', { class: 'gem' }, svg('history')), h('h3', {}, 'Brak migawek'), h('p', {}, 'Pojawią się tu automatycznie przy pierwszej aktualizacji.'))); return pane; }
  pane.append(h('div', { class: 'mlist' }, list.map((s) => {
    const del = h('button', { class: 'btn icon-btn ghost', title: 'Usuń migawkę', 'aria-label': 'Usuń migawkę', onclick: async () => { try { await call('snapshot:delete', { id: inst.id, snapshot: s.id }); delete S.snaps[inst.id]; renderInstPane(); } catch { /* błąd pokazany */ } } }, svg('trash'));
    return h('div', { class: 'mrow snap' },
      h('div', { class: 'logo snap-ico' }, svg('history')),
      h('div', { class: 'mi' }, h('b', { title: s.reason }, s.reason || 'Migawka'), h('span', {}, `${fmtWhen(s.created)} · ${s.mods} ${modsWord(s.mods)} · ${fmtBytes(s.size)}${s.packVersion ? ' · ' + s.packVersion : ''}`)),
      s.manual ? chip('ręczna') : null,
      h('button', { class: 'btn', 'data-idle': 'game', onclick: () => askModal({ title: 'Przywrócić tę migawkę?', body: [`Mody, konfiguracja i opcje wrócą do stanu z ${fmtWhen(s.created)}. Obecny stan zostanie najpierw zapisany jako osobna migawka, więc możesz to cofnąć. Światy nie są ruszane.`], confirm: 'Przywróć', onConfirm: () => restoreSnapshot(inst, s.id) }) }, svg('refresh'), 'Przywróć'),
      del);
  })));
  return pane;
}

// ---- eksport / import
function openExport(inst) {
  let fmt = 'glass', light = true, saves = false;
  openModal((m, close) => {
    const opts = h('div', { class: 'exp-opts' });
    const paint = () => opts.replaceChildren(
      segmented([{ value: 'glass', label: 'Glass (.zip)' }, { value: 'mrpack', label: 'Modrinth (.mrpack)' }], fmt, (v) => { fmt = v; paint(); }),
      h('p', { class: 'hint' }, fmt === 'glass' ? 'Pełny format launchera – zachowuje listę modów, ustawienia i (opcjonalnie) światy. Najlepszy do przenoszenia między swoimi komputerami.' : 'Standard czytany przez Modrinth App, Prism, ATLauncher i inne. Mody z CurseForge trafią do paczki jako pliki.'),
      h('label', { class: 'chk' }, h('input', { type: 'checkbox', checked: light, onchange: (e) => { light = e.target.checked; } }), 'Lekki plik – bez modów, które da się pobrać z internetu'),
      fmt === 'glass' ? h('label', { class: 'chk' }, h('input', { type: 'checkbox', checked: saves, onchange: (e) => { saves = e.target.checked; } }), 'Dołącz światy (zapisy)') : null);
    paint();
    m.append(h('h2', {}, `Eksport: ${inst.name}`), opts,
      h('div', { class: 'foot' }, h('button', { class: 'btn ghost', onclick: close }, 'Anuluj'),
        h('button', { class: 'btn primary', 'data-idle': 'game', onclick: async () => {
          close();
          try {
            const r = await call('transfer:export', { id: inst.id, format: fmt, light, saves });
            toast(`Gotowe: ${r.path.split(/[\\/]/).pop()} (${fmtBytes(r.size)}).`, 'ok', { label: 'Pokaż', run: () => call('transfer:openFolder', { which: 'export' }).catch(() => {}) });
          } catch { /* błąd pokazany */ }
        } }, svg('arrow-up'), 'Eksportuj')));
  });
}

function openImport() {
  openModal((m, close) => {
    m.classList.add('wide');
    const body = h('div', { class: 'imp-body' }, spinner('Szukam plików do zaimportowania…'));
    const scan = async () => {
      body.replaceChildren(spinner('Szukam plików do zaimportowania…'));
      let list = [];
      try { list = await call('transfer:scan', {}, { quiet: true }); } catch { /* pusta lista */ }
      body.replaceChildren(
        h('p', {}, 'Wybierz plik (.zip z eksportu Glass, .mrpack, paczka CurseForge .zip) albo folder instancji Prism/MultiMC – możesz też po prostu przeciągnąć go na okno launchera. Znalezione automatycznie instancje Prism/MultiMC pojawią się poniżej.'),
        list.length ? h('div', { class: 'mlist' }, list.map((c) => h('div', { class: 'mrow' },
          h('div', { class: 'logo snap-ico' }, svg('cube')),
          h('div', { class: 'mi' }, h('b', { title: c.name }, c.name), h('span', { title: c.path }, c.label)),
          h('button', { class: 'btn primary', 'data-idle': '1', onclick: async () => {
            close();
            try { const r = await call('transfer:import', { path: c.path }); toast(`Zaimportowano „${r.instance.name}”.`, 'ok'); setView('instance', { id: r.instance.id }); } catch { /* błąd pokazany */ }
          } }, 'Importuj')))) : h('div', { class: 'empty small' }, h('div', { class: 'gem' }, svg('download')), h('h3', {}, 'Nic tu jeszcze nie ma'), h('p', {}, 'Użyj „Wybierz plik…” albo przeciągnij paczkę na okno launchera.')));
    };
    m.append(h('h2', {}, 'Import instancji'), body,
      h('div', { class: 'foot' },
        h('button', { class: 'btn primary', onclick: () => pickAndImport('file', close) }, svg('download'), 'Wybierz plik…'),
        h('button', { class: 'btn', onclick: () => pickAndImport('folder', close) }, svg('folder'), 'Wybierz folder…'),
        h('button', { class: 'btn', onclick: () => call('transfer:openFolder', { which: 'import' }).catch(() => {}) }, svg('folder'), 'Folder importu'),
        h('button', { class: 'btn', onclick: scan }, svg('refresh'), 'Odśwież'),
        h('button', { class: 'btn ghost', onclick: close }, 'Zamknij')));
    scan();
  });
}

// ---- diagnoza crasha
function openCrash(data) {
  const inst = instById(data.id);
  const rep = data.report;
  openModal((m, close) => {
    m.classList.add('wide');
    const act = async (a) => {
      try {
        if (a.kind === 'ram') { await call('instance:update', { id: data.id, patch: { ram: a.arg.mb } }); toast(`Ustawiono ${fmtGb(a.arg.mb)} RAM. Spróbuj uruchomić grę ponownie.`, 'ok'); close(); }
        else if (a.kind === 'repair') { close(); if (inst) repair(inst); }
        else if (a.kind === 'search') { close(); if (inst) openDiscover({ kind: 'mod', inst, query: a.arg.query }); }
        else if (a.kind === 'disable') { await call('mods:toggle', { id: data.id, folder: 'mods', fileName: a.arg.fileName, enabled: false }); await loadMods(data.id); toast('Mod wyłączony. Spróbuj uruchomić grę ponownie.', 'ok'); close(); }
        else if (a.kind === 'clearJavaArgs') { await call('instance:update', { id: data.id, patch: { javaArgs: '' } }); toast('Usunięto własne argumenty Javy.', 'ok'); close(); }
        else if (a.kind === 'openCrash') await call('crash:openReport', { id: data.id, what: 'crash' });
        else if (a.kind === 'openLogs') await call('crash:openReport', { id: data.id, what: 'logs' });
        else if (a.kind === 'openMods') { close(); setView('instance', { id: data.id, tab: 'mod' }); }
      } catch { /* błąd pokazany */ }
    };
    const main = rep.findings.filter((f) => f.id !== 'report');
    m.append(
      h('div', { class: 'crash-head' }, h('div', { class: 'crash-ico' }, svg('alert')), h('div', {}, h('h2', {}, 'Gra się wywaliła'), h('p', {}, `${data.name}${rep.code != null ? ` · kod wyjścia ${rep.code}` : ''}`))),
      main.length ? h('div', { class: 'findings' }, main.map((f) => h('div', { class: 'finding ' + f.severity },
        h('div', {}, h('b', {}, f.title), h('p', {}, f.detail)),
        f.actions.length ? h('div', { class: 'line wrap' }, f.actions.map((a, i) => h('button', { class: 'btn' + (i === 0 ? ' primary' : ''), onclick: () => act(a) }, a.label))) : null)))
        : h('p', {}, 'Nie znalazłem konkretnej przyczyny. Poniżej koniec logu gry.'),
      rep.tail && rep.tail.length ? h('details', { class: 'diff' }, h('summary', {}, h('b', {}, 'Koniec logu gry')), h('pre', { class: 'mini-log' }, rep.tail.join('\n'))) : null,
      h('div', { class: 'foot' },
        rep.findings.some((f) => f.id === 'report') ? h('button', { class: 'btn', onclick: () => act({ kind: 'openCrash' }) }, svg('folder'), 'Raport awarii') : null,
        h('button', { class: 'btn', onclick: () => { close(); setView('instance', { id: data.id, tab: 'snapshots' }); } }, svg('history'), 'Cofnij zmiany (migawki)'),
        h('button', { class: 'btn ghost', onclick: close }, 'Zamknij')));
  });
}

// ---- rekomendacja RAM
async function ramHint(inst, box, onApply) {
  let r;
  try { r = await call('ram:recommend', { id: inst.id }, { quiet: true }); } catch { return; }
  const cur = inst.ram || S.config.ram || 4096;
  const text = r.mods ? `Dla ${r.mods} ${modsWord(r.mods)} i ${fmtGb(r.totalMb)} pamięci komputera zalecamy ${fmtGb(r.mb)}.` : `Dla czystej gry zalecamy ${fmtGb(r.mb)}.`;
  box.replaceChildren(svg('info'), h('span', {}, text), cur !== r.mb ? h('button', { class: 'btn', onclick: () => onApply(r.mb) }, 'Zastosuj') : h('b', { class: 'ok' }, 'Masz tyle ustawione'));
}

// ---- widok: serwery
async function loadServers() { try { S.servers = await call('servers:list', {}, { quiet: true }); } catch { S.servers = S.servers || []; } }
function pingAll() {
  (S.servers || []).forEach((s) => {
    S.srvStatus[s.id] = { loading: true };
    api.invoke('servers:ping', { address: s.address }).then((r) => { S.srvStatus[s.id] = r.ok ? r.data : { online: false, error: r.error }; if (S.view === 'servers') paintServers(); });
  });
}
function joinServer(s) {
  const inst = instById(s.instance) || [...S.instances].sort((a, b) => (b.lastPlayed || 0) - (a.lastPlayed || 0))[0];
  if (!inst) { toast('Najpierw utwórz instancję, którą uruchomię.', 'warn'); return; }
  play_(inst, s.address);
}
function paintServers() {
  const box = $('#srv-list');
  if (!box) return;
  const list = S.servers || [];
  if (!list.length) { box.replaceChildren(h('div', { class: 'empty small glass' }, h('div', { class: 'gem' }, svg('server')), h('h3', {}, 'Brak ulubionych serwerów'), h('p', {}, 'Dodaj adres serwera powyżej – zobaczysz, czy działa i ilu jest graczy, a „Dołącz” uruchomi grę i wejdzie od razu na serwer.'))); return; }
  box.replaceChildren(...list.map((s) => {
    const st = S.srvStatus[s.id] || {};
    const inst = instById(s.instance);
    const status = st.loading ? h('span', { class: 'chip' }, 'sprawdzam…') : st.online ? h('span', { class: 'chip ok' }, `${st.players.toLocaleString(LOC())}/${st.max.toLocaleString(LOC())} graczy · ${st.pingMs} ms`) : h('span', { class: 'chip warn', title: st.error || '' }, 'offline');
    return h('div', { class: 'srv glass' },
      h('div', { class: 'srv-ico ' + (st.online ? 'on' : '') }, svg('server')),
      h('div', { class: 'grow' }, h('h3', { title: s.name }, s.name),
        h('p', { class: 'srv-addr' }, s.address + (inst ? ` · ${inst.name}` : '')),
        st.online && st.motd ? h('p', { class: 'srv-motd', title: st.motd }, st.motd) : null),
      h('div', { class: 'chips' }, status, st.online && st.version ? chip(st.version) : null),
      h('div', { class: 'line' },
        h('button', { class: 'btn primary', 'data-idle': 'game', onclick: () => joinServer(s) }, svg('play'), 'Dołącz'),
        h('button', { class: 'btn icon-btn ghost', title: 'Odśwież status', 'aria-label': 'Odśwież status', onclick: () => { S.srvStatus[s.id] = { loading: true }; paintServers(); api.invoke('servers:ping', { address: s.address }).then((r) => { S.srvStatus[s.id] = r.ok ? r.data : { online: false, error: r.error }; paintServers(); }); } }, svg('refresh')),
        h('button', { class: 'btn icon-btn ghost', title: 'Usuń z listy', 'aria-label': 'Usuń z listy', onclick: async () => { try { S.servers = await call('servers:remove', { id: s.id }); paintServers(); } catch { /* błąd pokazany */ } } }, svg('trash'))));
  }));
  syncBusy();
}
function viewServers() {
  const nameF = h('input', { class: 'field', placeholder: 'Nazwa (opcjonalnie)', maxlength: 40 });
  const addrF = h('input', { class: 'field', placeholder: 'Adres, np. mc.example.pl lub mc.example.pl:25566' });
  let instSel = '';
  const ddHost = h('div', { class: 'dd-host' });
  const paintDd = () => ddHost.replaceChildren(dropdown({ items: [{ value: '', label: 'Ostatnio grana instancja' }, ...S.instances.map((i) => ({ value: i.id, label: i.name, sub: `${loaderLabel(i)} · ${i.mcVersion}` }))], value: instSel, onChange: (v) => { instSel = v; paintDd(); } }));
  paintDd();
  const add = async () => {
    try { S.servers = await call('servers:save', { name: nameF.value, address: addrF.value, instance: instSel }); nameF.value = ''; addrF.value = ''; pingAll(); paintServers(); } catch { /* błąd pokazany */ }
  };
  addrF.addEventListener('keydown', (e) => { if (e.key === 'Enter') add(); });
  const root = h('div', {}, pageHead('Serwery', 'Ulubione serwery z podglądem statusu i wejściem jednym kliknięciem.', h('div', { class: 'actions' }, h('button', { class: 'btn', id: 'srv-import', onclick: (e) => importServersMenu(e.currentTarget) }, svg('download'), 'Importuj z gry'))),
    h('section', { class: 'panel glass srv-add' }, h('div', { class: 'srv-form' }, nameF, addrF, ddHost, h('button', { class: 'btn primary', onclick: add }, svg('plus'), 'Dodaj'))),
    h('div', { id: 'srv-list', class: 'srv-list' }));
  loadServers().then(() => { paintServers(); pingAll(); });
  return root;
}

// ================================================================ 2.5
function tabKeys(e) {
  const keys = ['ArrowLeft', 'ArrowRight', 'Home', 'End'];
  if (!keys.includes(e.key)) return;
  const tabs = [...e.currentTarget.parentElement.querySelectorAll('[role=tab]')];
  let i = tabs.indexOf(e.currentTarget);
  i = e.key === 'Home' ? 0 : e.key === 'End' ? tabs.length - 1 : (i + (e.key === 'ArrowRight' ? 1 : -1) + tabs.length) % tabs.length;
  e.preventDefault();
  tabs[i].click();
  setTimeout(() => { const t = document.querySelector('[role=tab][aria-selected=true]'); if (t) t.focus(); }, 0);
}

const EMOJIS = ['⛏️', '🗡️', '🏰', '🌲', '🚀', '🔮', '🧪', '🐉', '🎮', '🔥', '❄️', '🌸'];
function openAppearance(inst) {
  openModal((m, close) => {
    let hue = inst.accent != null ? inst.accent : hueOf(inst.id);
    let custom = inst.accent != null;
    let emoji = inst.emoji || '';
    const prev = h('div', { class: 'ap-prev' });
    const emojiF = h('input', { class: 'field emoji-in', value: emoji, maxlength: 2, 'aria-label': 'Emoji instancji', placeholder: '—' });
    const groupF = h('input', { class: 'field', value: inst.group || '', maxlength: 40, list: 'groups-dl', placeholder: 'np. Survival, Z kumplami', 'aria-label': 'Grupa' });
    const dl = h('datalist', { id: 'groups-dl' }, [...new Set(S.instances.map((i) => i.group).filter(Boolean))].map((g) => h('option', { value: g })));
    const paint = () => prev.replaceChildren(h('div', { class: 'tile glass ap-tile', style: `--h:${hue}` }, h('div', { class: 't-top' }, logoEl(inst.logo, inst.name, emoji, custom ? hue : null), h('div', { class: 't-name' }, h('h3', {}, inst.name), h('span', {}, `${loaderLabel(inst)} · ${inst.mcVersion}`)))));
    const rc = rangeControl({ min: 0, max: 359, step: 1, value: hue, format: (v) => v + '°', onInput: (v) => { hue = v; custom = true; paint(); } });
    rc.input.classList.add('hue');
    emojiF.addEventListener('input', () => { emoji = emojiF.value; paint(); });
    paint();
    m.append(h('h2', {}, 'Wygląd i grupa'), prev,
      h('div', {}, h('label', { class: 'lbl' }, 'Kolor'), h('div', { class: 'rangebox' }, rc.input, h('div', { class: 'val' }, h('span', {}, 'Odcień'), rc.out))),
      h('div', {}, h('label', { class: 'lbl' }, 'Ikona (emoji), gdy paczka nie ma własnej'), h('div', { class: 'line wrap emoji-row' }, emojiF, EMOJIS.map((e) => h('button', { class: 'btn icon-btn ghost', type: 'button', 'aria-label': 'Emoji ' + e, onclick: () => { emoji = e; emojiF.value = e; paint(); } }, e)))),
      h('div', {}, h('label', { class: 'lbl' }, 'Grupa (porządkuje bibliotekę)'), groupF, dl),
      h('div', { class: 'foot' },
        h('button', { class: 'btn ghost', onclick: () => { hue = hueOf(inst.id); custom = false; emoji = ''; emojiF.value = ''; rc.input.value = hue; rc.input.dispatchEvent(new Event('input')); custom = false; paint(); } }, 'Domyślny wygląd'),
        h('button', { class: 'btn', onclick: close }, 'Anuluj'),
        h('button', { class: 'btn primary', onclick: async () => {
          try { await call('instance:update', { id: inst.id, patch: { accent: custom ? hue : null, emoji, group: groupF.value } }); close(); toast('Zapisano wygląd.', 'ok'); } catch { /* błąd pokazany */ }
        } }, 'Zapisz')));
  });
}

function openDuplicate(inst) {
  openModal((m, close) => {
    const nameF = h('input', { class: 'field', value: `${inst.name} (kopia)`, maxlength: 60, 'aria-label': 'Nazwa kopii' });
    const sv = h('input', { type: 'checkbox' });
    m.append(h('h2', {}, 'Duplikuj instancję'),
      h('p', {}, 'Kopia dostaje te same mody, konfigurację i opcje gry – dobra do testowania nowych modów bez ryzyka dla oryginału. Logi i zrzuty ekranu nie są kopiowane.'),
      h('div', {}, h('label', { class: 'lbl' }, 'Nazwa kopii'), nameF),
      h('label', { class: 'chk' }, sv, 'Skopiuj też światy (zajmie więcej miejsca)'),
      h('div', { class: 'foot' }, h('button', { class: 'btn ghost', onclick: close }, 'Anuluj'),
        h('button', { class: 'btn primary', onclick: async () => {
          close();
          try { const r = await call('instance:duplicate', { id: inst.id, name: nameF.value, saves: sv.checked }); toast(`Utworzono „${r.instance.name}”.`, 'ok'); setView('instance', { id: r.instance.id }); } catch { /* błąd pokazany */ }
        } }, svg('copy'), 'Duplikuj')));
    setTimeout(() => { nameF.focus(); nameF.select(); }, 30);
  });
}

// ---- galeria zrzutów ekranu
function screensPane(inst) {
  const pane = h('div', { class: 'content-pane' });
  const grid = h('div', { class: 'shots' });
  const more = h('button', { class: 'btn', hidden: true }, 'Pokaż więcej');
  const count = h('span', { class: 'summary-line grow' }, '');
  pane.append(h('div', { class: 'toolbar' }, count, h('button', { class: 'btn', onclick: () => call('screens:folder', { id: inst.id }).catch(() => {}) }, svg('folder'), 'Folder zrzutów')), grid, h('div', { class: 'line center' }, more));
  let list = [], shown = 0;
  const io = 'IntersectionObserver' in window ? new IntersectionObserver((ents) => ents.forEach((en) => {
    if (!en.isIntersecting) return;
    io.unobserve(en.target);
    const img = en.target.querySelector('img');
    api.invoke('screens:thumb', { id: inst.id, name: en.target.dataset.name }).then((r) => { if (r.ok) { img.src = r.data; en.target.classList.add('ready'); } else en.target.classList.add('bad'); });
  }), { rootMargin: '200px' }) : null;
  const addPage = () => {
    list.slice(shown, shown + 24).forEach((sh) => {
      const fig = h('button', { class: 'shot', 'data-name': sh.name, title: 'Otwórz w przeglądarce obrazów', 'aria-label': `Otwórz zrzut z ${fmtWhen(sh.mtime)}`, onclick: () => call('screens:open', { id: inst.id, name: sh.name }).catch(() => {}) }, h('img', { alt: '' }), h('span', {}, fmtWhen(sh.mtime)));
      grid.append(fig);
      if (io) io.observe(fig);
    });
    shown = Math.min(list.length, shown + 24);
    more.hidden = shown >= list.length;
    more.textContent = `Pokaż więcej (${list.length - shown})`;
  };
  more.addEventListener('click', addPage);
  grid.append(spinner('Wczytuję zrzuty…'));
  call('screens:list', { id: inst.id }, { quiet: true }).then((l) => {
    list = l; grid.replaceChildren();
    count.textContent = l.length ? `${l.length} ${plural(l.length, 'zrzut', 'zrzuty', 'zrzutów')}` : '';
    if (!l.length) { grid.replaceChildren(h('div', { class: 'empty small glass' }, h('div', { class: 'gem' }, svg('image')), h('h3', {}, 'Brak zrzutów ekranu'), h('p', {}, 'Zrobisz je w grze klawiszem F2 – pojawią się tutaj, a kliknięcie otworzy pełny obraz.'))); return; }
    addPage();
  }).catch(() => grid.replaceChildren(h('p', { class: 'hint' }, 'Nie udało się wczytać zrzutów.')));
  return pane;
}

// ---- import: wybór pliku / folderu / przeciągnięcie
async function importPath(path) {
  try { const r = await call('transfer:import', { path }); toast(`Zaimportowano „${r.instance.name}”.`, 'ok'); setView('instance', { id: r.instance.id }); } catch { /* błąd pokazany */ }
}
async function pickAndImport(kind, close) {
  let p = null;
  try { p = await call('dialog:pick', { kind }, { quiet: true }); } catch { /* anulowano */ }
  if (!p) return;
  close();
  importPath(p);
}
function onFilesDropped(paths) {
  if (!Array.isArray(paths) || !paths.length) return;
  const p = paths[0];
  const name = p.split(/[\\/]/).pop();
  askModal({ title: 'Zaimportować przeciągnięty element?', body: [`„${name}” – launcher rozpozna format (eksport Glass, .mrpack, paczka CurseForge .zip lub folder Prism/MultiMC) i utworzy z niego nową instancję. Pliki pozostaną na swoim miejscu.`], confirm: 'Importuj', onConfirm: () => importPath(p) });
}

// ---- serwery: import z gry
function importServersMenu(anchor) {
  const list = S.instances;
  if (!list.length) { toast('Najpierw utwórz instancję.', 'warn'); return; }
  openMenu(anchor, list.map((i) => ({ icon: 'cube', label: i.name, run: async () => {
    try { const r = await call('servers:importDat', { id: i.id }); S.servers = r.list; toast(r.added ? `Dodano ${r.added} ${plural(r.added, 'serwer', 'serwery', 'serwerów')} z „${i.name}”.` : 'Wszystkie serwery z tej instancji są już na liście.', r.added ? 'ok' : 'info'); pingAll(); paintServers(); } catch { /* błąd pokazany */ }
  } })));
}

// ---------------------------------------------------------------- aktualizacje launchera
const REPO_URL = 'https://github.com/MDevSolutions/glass-launcher';

function updBanner() {
  const u = S.appUpd;
  if (!u || !u.available) return null;
  return h('div', { class: 'banner glass', role: 'status' },
    h('div', { class: 'b-ico' }, svg('download')),
    h('div', { class: 'grow' }, h('b', {}, `Dostępna nowa wersja launchera: ${u.latest}`), h('p', {}, `Masz ${u.current}. Aktualizacja nie rusza Twoich światów, instancji ani ustawień.`)),
    h('button', { class: 'btn primary', onclick: () => openUpdate(u) }, 'Zobacz i zaktualizuj'));
}

function openUpdate(u) {
  openModal((modal, close) => {
    const notes = (u.notes || '').trim();
    const status = h('p', { class: 'desc', style: 'margin:0' });
    const go = h('button', { class: 'btn primary' }, svg('download'), 'Zaktualizuj teraz');
    const later = h('button', { class: 'btn ghost', onclick: close }, 'Później');
    go.onclick = async () => {
      go.disabled = true; later.disabled = true;
      status.textContent = 'Pobieram i sprawdzam paczkę… postęp widać na dolnym pasku.';
      try {
        const r = await call('selfupdate:install', {}, { quiet: true });
        S.appUpd = null; renderView();
        status.textContent = `Zainstalowano wersję ${r.version}. Uruchom ponownie launcher, żeby jej używać.`;
        go.replaceWith(h('button', { class: 'btn primary', onclick: async () => { try { await call('selfupdate:restart', {}, { quiet: true }); } catch (e) { toast(e.message, 'error'); } } }, 'Uruchom ponownie'));
        later.textContent = 'Zamknij'; later.disabled = false;
      } catch (e) {
        status.textContent = e.cancelled ? 'Anulowano. Nic nie zostało zmienione.' : e.message;
        go.disabled = false; later.disabled = false;
      }
    };
    modal.append(h('h2', {}, `Nowa wersja ${u.latest}`),
      h('p', { class: 'desc' }, `Aktualna wersja: ${u.current}${u.size ? ` · pobranie ${fmtBytes(u.size)}` : ''}`),
      h('pre', { class: 'relnotes' }, notes || 'Brak opisu zmian.'),
      ...(u.installable ? [] : [h('p', { class: 'desc' }, 'To wydanie nie ma zweryfikowalnej paczki, więc launcher nie zainstaluje go sam. Pobierz je ręcznie ze strony wydania.')]),
      status,
      h('div', { class: 'foot' },
        h('button', { class: 'btn ghost', onclick: () => api.invoke('shell:external', { url: u.page || REPO_URL + '/releases' }) }, svg('external'), 'Strona wydania'),
        later, ...(u.installable ? [go] : [])));
  });
}

async function checkUpdateNow(btn, out) {
  btn.disabled = true; out.textContent = 'Sprawdzam…';
  try {
    const u = await call('selfupdate:check', {}, { quiet: true });
    S.appUpd = u.available ? u : null;
    if (u.available) { out.textContent = `Dostępna wersja ${u.latest}.`; openUpdate(u); renderBanner(); }
    else out.textContent = `Masz najnowszą wersję (${u.current}).`;
  } catch (e) { out.textContent = e.message; }
  btn.disabled = false;
}

function renderBanner() {
  const view = $('#view'); if (!view || !view.firstElementChild) return;
  const old = view.querySelector(':scope > * > .banner.upd, :scope > .banner.upd'); if (old) old.remove();
  const b = updBanner(); if (!b || S.view === 'game' || S.view === 'console') return;
  b.classList.add('upd'); view.firstElementChild.prepend(b);
}

async function init() {
  $('#wc-min').onclick = () => api.win.minimize();
  $('#wc-max').onclick = () => api.win.toggleMaximize();
  $('#wc-close').onclick = () => api.win.close();

  api.on('task', (t) => {
    const wasBusy = Boolean(S.task);
    S.task = t;
    renderTask();
    if (S.view === 'game' && G.paint) G.paint();
    if (wasBusy !== Boolean(t)) syncBusy();
  });
  api.on('log', appendLog);
  api.on('game', (g) => {
    const was = S.running;
    S.running = g.id || null;
    S.launching = null;
    if (S.running) { S.gameSince = Date.now(); if (!was) { S.gameLines = S.gameLines || []; } setView('game'); return; }
    renderRail();
    if (was && S.view === 'game') setView('library');
    else if (S.view === 'library' || S.view === 'instance' || S.view === 'saves') renderView(); else { renderTask(); syncBusy(); }
  });
  api.on('instances', (list) => {
    S.instances = list;
    const typing = document.activeElement && /^(INPUT|TEXTAREA)$/.test(document.activeElement.tagName);
    if (S.view === 'library' || (S.view === 'instance' && !typing)) renderView();
  });
  api.on('crash', (c) => { S.crash = c; openCrash(c); });
  api.on('app:update', (u) => { S.appUpd = u; renderBanner(); toast(`Dostępna nowa wersja launchera: ${u.latest}.`, 'info', { label: 'Zobacz', run: () => openUpdate(u) }); });
  api.on('queue', (q) => { S.queue = q || []; renderTask(); });
  api.on('files:dropped', onFilesDropped);
  api.on('sync:hint', (t) => toast(t.text, 'info', { label: 'Zapisy', run: () => setView('saves') }));
  api.on('toast', (t) => toast(t.text, t.kind, t.view ? { label: 'Konsola', run: () => setView(t.view) } : null));

  try {
    const r = await api.invoke('state:get');
    if (!r.ok) throw new Error(r.error);
    const d = r.data;
    S.config = d.config; S.instances = d.instances; S.paths = d.paths; S.totalRam = d.totalRam;
    S.version = d.version; S.task = d.task; S.running = d.running; S.logs = d.logs; if (S.running) S.gameSince = Date.now();
    try { S.discover.source = localStorage.getItem('glass.source') || ''; } catch { /* brak pamięci */ }
    if (!S.discover.source) S.discover.source = d.config.curseforgeApiKey ? 'curseforge' : 'modrinth';
  } catch (e) {
    toast('Nie udało się wczytać stanu launchera: ' + e.message, 'error');
  }
  if (!S.discover.source) S.discover.source = 'modrinth';
  try { window.I18N && window.I18N.set((S.config && S.config.lang) || 'pl'); } catch { /* bez tłumaczeń */ }
  renderRail();
  renderView();
  renderTask();
  // po starcie po cichu sprawdź, czy paczki mają nowe wersje (po jednej, żeby nie obciążać sieci)
  setTimeout(async () => {
    for (const inst of [...S.instances]) {
      if (inst.origin === 'custom' || (!inst.cf && !inst.mr)) continue;
      const was = packUpdAvailable(inst);
      await checkPackUpdate(inst);
      if (!was && packUpdAvailable(inst) && S.view === 'library') renderView();
    }
  }, 2500);
}
init();
})();
