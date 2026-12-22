'use strict';
/* Glass Launcher – user interface (plain JS, no bundler) */
(() => {

const api = window.api;
const reportUi = (level, msg) => { try { api.invoke('ui:log', { level, msg }); } catch { /* nothing */ } };
window.addEventListener('error', (e) => reportUi('error', `${e.message} (${(e.filename || '').split('/').pop()}:${e.lineno})`));
window.addEventListener('unhandledrejection', (e) => reportUi('error', 'Unhandled error: ' + (e.reason && (e.reason.stack || e.reason.message) || e.reason)));
const $ = (sel, el = document) => el.querySelector(sel);

// ---------------------------------------------------------------- DOM helpers
// append/prepend/replaceChildren would print "null" for null/false children – drop them
for (const m of ['append', 'prepend', 'replaceChildren']) {
  const orig = Element.prototype[m];
  Element.prototype[m] = function (...a) { return orig.apply(this, a.filter((x) => x != null && x !== false)); };
}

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

// ---------------------------------------------------------------- state
const S = {
  view: 'library',
  config: { account: { type: 'offline', name: 'Player' } },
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

// ---------------------------------------------------------------- formatting
const defaultLang = () => ((navigator.language || '').toLowerCase().startsWith('pl') ? 'pl' : 'en');
const LOC = () => (window.I18N && window.I18N.lang === 'pl' ? 'pl-PL' : 'en-GB');
const plural = (n, one, many) => (n === 1 ? one : many);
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

// ---------------------------------------------------------------- communication with the backend
async function call(channel, arg, opts = {}) {
  const r = await api.invoke(channel, arg);
  if (!r.ok) {
    if (opts.quiet) { /* the caller shows the error */ }
    else if (r.cancelled) toast('Cancelled.', 'warn');
    else toast(r.error || 'Unknown error', 'error', { label: 'Details', run: () => setView('console') });
    const err = new Error(r.error);
    err.cancelled = r.cancelled;
    throw err;
  }
  return r.data;
}

// ---------------------------------------------------------------- toasts / menu / modal
function toast(text, kind = 'info', action) {
  const ico = { error: 'alert', warn: 'alert', ok: 'check', info: 'info' }[kind] || 'info';
  let timer = 0;
  const dismiss = () => { clearTimeout(timer); el.classList.add('leaving'); setTimeout(() => el.remove(), 280); };
  const arm = () => { clearTimeout(timer); timer = setTimeout(dismiss, kind === 'error' ? 12000 : 6000); };
  const el = h('div', { class: 'toast ' + kind, role: kind === 'error' || kind === 'warn' ? 'alert' : 'status' },
    h('span', { class: 't-ico', 'aria-hidden': 'true' }, svg(ico)), h('p', {}, text),
    action && h('button', { class: 't-act', onclick: () => { action.run(); el.remove(); } }, action.label),
    h('button', { class: 't-x', 'aria-label': 'Dismiss', title: 'Dismiss', onclick: dismiss }, svg('x')));
  el.addEventListener('mouseenter', () => clearTimeout(timer));
  el.addEventListener('mouseleave', arm);
  const box = $('#toasts');
  box.append(el);
  while (box.children.length > 4) box.firstElementChild.remove();
  arm();
}

// rail tooltips: hide after a click until the pointer moves to a different item
{
  let clicked = null;
  document.addEventListener('click', (e) => { const n = e.target.closest && e.target.closest('[data-tip]'); if (n) { clicked = n.getAttribute('data-tip'); document.body.classList.add('tip-off'); } });
  document.addEventListener('mouseover', (e) => { const n = e.target.closest && e.target.closest('[data-tip]'); if (!n || n.getAttribute('data-tip') !== clicked) document.body.classList.remove('tip-off'); });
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
  const close = () => { overlay.remove(); document.removeEventListener('keydown', onKey); try { if (prevFocus && prevFocus.isConnected) prevFocus.focus(); } catch { /* none */ } };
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

// ---------------------------------------------------------------- components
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

function dropdown({ items, value, onChange, placeholder = 'Select…', disabled = false }) {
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
  const input = h('input', { type: 'range', min, max, step, value, 'aria-label': 'Memory (RAM)' });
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

// ---------------------------------------------------------------- navigation
const NAV = [
  { id: 'game', label: 'Game', icon: 'gamepad' },
  { id: 'library', label: 'Library', icon: 'library' },
  { id: 'discover', label: 'Discover', icon: 'compass' },
  { id: 'saves', label: 'Saves', icon: 'cloud-sync' },
  { id: 'servers', label: 'Servers', icon: 'server' },
  { id: 'console', label: 'Console', icon: 'console' },
  { id: 'settings', label: 'Settings', icon: 'settings' },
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
      catch (e) { err.textContent = e.message || 'Error'; }
    };
    const row = (name, sub, active, pick, remove) => h('div', { class: 'acct-row' + (active ? ' active' : '') },
      h('button', { class: 'acct-pick', onclick: pick, title: name }, avatarEl(name, 34), h('span', { class: 'acct-t' }, h('b', {}, name), h('small', {}, sub)), active ? svg('check') : null),
      remove ? h('button', { class: 'acct-x', 'aria-label': 'Remove nick ' + name, title: 'Remove from list', onclick: (e) => { e.stopPropagation(); remove(); } }, svg('x')) : null);
    const nicks = [...(c.nicks || [])];
    if (!isMs && acc.name && !nicks.includes(acc.name)) nicks.unshift(acc.name);
    const input = h('input', { class: 'field', placeholder: 'New nick (3–16 characters)', maxlength: 16, spellcheck: 'false', 'aria-label': 'New nick' });
    const add = () => { if (input.value.trim()) act('auth:offline', { name: input.value }); };
    input.addEventListener('keydown', (e) => { if (e.key === 'Enter') add(); });
    box.replaceChildren(
      c.msProfile && showMs ? h('div', {}, h('div', { class: 'acct-sec' }, 'Microsoft account'), row(c.msProfile.name, 'Online play', isMs, () => act('auth:useMicrosoft'))) : null,
      h('div', {}, h('div', { class: 'acct-sec' }, 'Offline nicks'),
        nicks.length ? h('div', { class: 'nick-list' }, nicks.map((n) => row(n, 'Single-player', !isMs && acc.name === n, () => act('auth:offline', { name: n }), () => act('auth:removeNick', { name: n })))) : h('p', { class: 'hint', style: 'margin:6px 8px' }, 'No saved nicks.'),
        h('div', { class: 'acct-add' }, input, h('button', { class: 'btn icon-btn', 'aria-label': 'Add nick', title: 'Add and use', onclick: add }, svg('plus')))),
      err);
  };
  paint();
  return box;
}

function openAccount(anchor) {
  const was = openMenuEl && openMenuEl.classList.contains('acct-pop');
  closeMenu();
  if (was) return;
  const pop = h('div', { class: 'acct-pop glass', role: 'dialog', 'aria-label': 'Account and nicks' },
    accountBody(() => {}),
    h('div', { class: 'acct-foot' }, h('button', { class: 'btn small ghost', onclick: () => { closeMenu(); S.settingsTab = 'account'; setView('settings'); } }, svg('settings'), 'Account settings')));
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
  const acc = S.config.account || { name: 'Player' };
  const btn = h('button', { class: 'avatar-btn', 'data-tip': `Account: ${acc.name || 'Player'}`, 'aria-label': 'Account and nicks' }, avatarEl(acc.name, 46));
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

// ---------------------------------------------------------------- shared instance helpers
const ORIGINS = { curseforge: 'CurseForge', modrinth: 'Modrinth', custom: 'Custom instance' };
const KIND_FOLDERS = { mod: 'mods', shader: 'shaderpacks', resourcepack: 'resourcepacks' };
const KIND_LABELS = { modpack: 'Modpacks', mod: 'Mods', shader: 'Shaders', resourcepack: 'Resource packs' };
const modsWord = (n) => plural(n, 'mod', 'mods');
const accentOf = (inst) => (inst.accent != null ? inst.accent : hueOf(inst.id));
function hueOf(s) { let x = 0; for (const c of String(s)) x = (x * 31 + c.charCodeAt(0)) % 360; return x; }
function relTime(ts) {
  if (!ts) return 'Never played';
  const days = Math.floor((Date.now() - ts) / 86400000);
  if (days <= 0) return 'Played today';
  if (days === 1) return 'Played yesterday';
  if (days < 30) return `Played ${days} days ago`;
  return 'Played ' + fmtDate(ts);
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
  try { await call('instance:play', { id: inst.id, join }); } catch { /* error already shown */ }
  if (!S.running) { S.launching = null; if (S.view === 'game') setView('library'); else renderRail(); }
}
async function repair(inst) {
  try {
    const res = await call('instance:repair', { id: inst.id });
    toast(res.failures.length ? `Repaired, but ${res.failures.length} ${plural(res.failures.length, 'file needs', 'files need')} to be downloaded manually (see the Console).` : (res.repaired ? `Repaired ${res.repaired} ${plural(res.repaired, 'file', 'files')}.` : 'All files are in place.'), res.failures.length ? 'warn' : 'ok');
  } catch {}
}
function confirmDelete(inst) {
  openModal((m, close) => m.append(
    h('h2', {}, 'Delete this instance?'),
    h('p', {}, `“${inst.name}” goes to the trash with its worlds, mods and configuration. It is kept there for 30 days, then removed for good.`),
    h('div', { class: 'foot' },
      h('button', { class: 'btn', onclick: close }, 'Cancel'),
      h('button', { class: 'btn danger', onclick: async () => { close(); try { await call('instance:delete', { id: inst.id }); toast('Instance deleted.', 'ok'); if (S.view === 'instance') setView('library'); } catch {} } }, svg('trash'), 'Delete'))));
}
function instanceMenu(anchor, inst) {
  openMenu(anchor, [
    { icon: 'sliders', label: 'Instance settings', run: () => setView('instance', { id: inst.id, tab: 'settings' }) },
    { icon: 'gem', label: 'Appearance and group…', run: () => openAppearance(inst) },
    { icon: 'copy', label: 'Duplicate…', run: () => openDuplicate(inst) },
    { icon: 'folder', label: 'Open game folder', run: () => call('instance:folder', { id: inst.id }).catch(() => {}) },
    { icon: 'wrench', label: 'Verify and repair files', run: () => repair(inst) },
    { icon: 'history', label: 'Snapshots and rollback', run: () => setView('instance', { id: inst.id, tab: 'snapshots' }) },
    { icon: 'arrow-up', label: 'Export instance…', run: () => openExport(inst) },
    { icon: 'trash', label: 'Delete instance', danger: true, run: () => confirmDelete(inst) },
  ]);
}
function playButton(inst, big = true) {
  return S.running === inst.id
    ? h('button', { class: 'btn danger play' + (big ? ' big' : ''), onclick: (e) => { e.stopPropagation(); call('instance:stop').catch(() => {}); } }, svg('stop'), 'Stop game')
    : h('button', { class: 'btn primary play' + (big ? ' big' : ''), 'data-idle': 'game', onclick: (e) => { e.stopPropagation(); play_(inst); } }, svg('play'), 'Play');
}

// ---------------------------------------------------------------- view: library
function viewLibrary() {
  const n = S.instances.length;
  const root = h('div', {});
  root.append(pageHead('Library',
    n ? `${n} ${plural(n, 'instance', 'instances')} ready to play.` : 'Your Minecraft instances in one place.',
    n ? h('div', { class: 'actions' },
      h('button', { class: 'btn', onclick: openImport }, svg('download'), 'Import'),
      h('button', { class: 'btn', onclick: () => openDiscover({ kind: 'modpack' }) }, svg('compass'), 'Find a modpack'),
      h('button', { class: 'btn primary', onclick: openCreate }, svg('plus'), 'New instance')) : null));
  if (!n) {
    root.append(h('div', { class: 'empty glass' },
      h('div', { class: 'gem' }, svg('gem')),
      h('h2', {}, 'Let’s get playing'),
      h('p', {}, 'Pick a ready-made modpack from CurseForge or Modrinth, or build your own instance from scratch. The launcher downloads Minecraft, Java and everything else for you.'),
      h('div', { class: 'cta' },
        h('button', { class: 'btn primary big', onclick: () => openDiscover({ kind: 'modpack' }) }, svg('compass'), 'Find a modpack'),
        h('button', { class: 'btn big', onclick: openCreate }, svg('plus'), 'Create your own instance'),
        h('button', { class: 'btn big', onclick: openImport }, svg('download'), 'Import'))));
    return root;
  }
  const q = h('input', { class: 'field', placeholder: 'Search instances…', value: S.lib.q, 'aria-label': 'Search instances', spellcheck: 'false' });
  const sortHost = h('div', { class: 'dd-host sort' });
  const paintSort = () => sortHost.replaceChildren(dropdown({ items: LIB_SORTS, value: S.lib.sort, onChange: (v) => { S.lib.sort = v; try { localStorage.setItem('glass.sort', v); } catch { /* no storage */ } paintSort(); paintGrid(); } }));
  paintSort();
  const box = h('div', { id: 'lib-grid' });
  const paintGrid = () => { box.replaceChildren(...libGrid()); syncBusy(); if (S.animate === false) { /* no animation while filtering */ } };
  q.addEventListener('input', () => { S.lib.q = q.value; paintGrid(); });
  root.append(h('div', { class: 'toolbar lib-tools' }, h('div', { class: 'field-wrap grow' }, svg('search'), q), sortHost));
  root.append(box);
  paintGrid();
  return root;
}

const LIB_SORTS = [{ value: 'recent', label: 'Recently played' }, { value: 'name', label: 'Name A–Z' }, { value: 'playtime', label: 'Play time' }, { value: 'created', label: 'Date created' }];
function libGrid() {
  const q = S.lib.q.trim().toLowerCase();
  const cmp = { recent: (a, b) => (b.lastPlayed || 0) - (a.lastPlayed || 0), name: (a, b) => a.name.localeCompare(b.name, LOC()), playtime: (a, b) => (b.playSeconds || 0) - (a.playSeconds || 0), created: (a, b) => (b.created || 0) - (a.created || 0) }[S.lib.sort] || (() => 0);
  const list = S.instances.filter((i) => !q || `${i.name} ${i.mcVersion} ${loaderLabel(i)} ${i.group || ''}`.toLowerCase().includes(q)).sort(cmp);
  const newTile = h('button', { class: 'tile new', onclick: openCreate }, h('div', { class: 'plus' }, svg('plus')), h('div', {}, h('b', {}, 'New instance'), h('span', {}, 'Choose a version and loader')));
  if (!list.length) return [h('div', { class: 'empty small glass' }, h('div', { class: 'gem' }, svg('search')), h('h3', {}, 'Nothing matches'), h('p', {}, `No instance matches “${S.lib.q}”.`), h('button', { class: 'btn', onclick: () => { S.lib.q = ''; renderView(); } }, 'Clear search'))];
  const groups = [...new Set(S.instances.map((i) => i.group).filter(Boolean))].sort((a, b) => a.localeCompare(b, LOC()));
  if (!groups.length) return [h('div', { class: 'grid tiles' }, list.map(instanceTile), q ? null : newTile)];
  const out = [];
  for (const g of [...groups, '']) {
    const items = list.filter((i) => (i.group || '') === g);
    if (!items.length) continue;
    const key = g || '\u0000';
    const closed = S.lib.collapsed.has(key);
    out.push(h('section', { class: 'lib-group' + (closed ? ' closed' : '') },
      h('button', { class: 'group-title', 'aria-expanded': String(!closed), onclick: () => { closed ? S.lib.collapsed.delete(key) : S.lib.collapsed.add(key); $('#lib-grid').replaceChildren(...libGrid()); syncBusy(); } }, svg('chevron'), h('span', {}, g || 'No group'), h('i', {}, String(items.length))),
      closed ? null : h('div', { class: 'grid tiles' }, items.map(instanceTile))));
  }
  if (!q) out.push(h('div', { class: 'grid tiles' }, newTile));
  return out;
}

function instanceTile(inst, idx = 0) {
  const running = S.running === inst.id;
  const more = h('button', { class: 'btn icon-btn ghost more', 'aria-label': 'More options', title: 'More options' }, svg('more'));
  more.addEventListener('click', (e) => { e.stopPropagation(); instanceMenu(more, inst); });
  const stats = h('div', { class: 't-stats' },
    h('span', {}, ORIGINS[inst.origin] || 'CurseForge'),
    inst.modCount ? h('span', {}, svg('cube'), `${inst.modCount} ${modsWord(inst.modCount)}`) : null,
    inst.warnings ? h('span', { class: 'warn' }, svg('alert'), `${inst.warnings} ${plural(inst.warnings, 'problem', 'problems')}`) : null,
    packUpdAvailable(inst) ? h('span', { class: 'upd', title: 'A new modpack version is available' }, svg('arrow-up'), 'Update') : null,
    h('span', {}, svg('clock'), running ? 'Game running' : relTime(inst.lastPlayed)));
  const tile = h('article', { class: 'tile glass' + (running ? ' running' : ''), style: `--h:${accentOf(inst)}`, tabindex: '0', role: 'button', 'aria-label': `Open instance ${inst.name}` },
    h('div', { class: 't-top' }, logoEl(inst.logo, inst.name, inst.emoji, inst.accent != null ? inst.accent : null),
      h('div', { class: 't-name' }, h('h3', { title: inst.name }, inst.name), h('span', { title: `${loaderLabel(inst)} · Minecraft ${inst.mcVersion}` }, `${loaderLabel(inst)} · ${inst.mcVersion}`)),
      more),
    stats,
    playButton(inst, false));
  tile.addEventListener('click', () => setView('instance', { id: inst.id }));
  tile.addEventListener('keydown', (e) => { if (e.key === 'Enter' && e.target === tile) setView('instance', { id: inst.id }); });
  return tile;
}

// ---------------------------------------------------------------- view: instance page
function viewInstance() {
  const inst = instById(S.openInstance);
  if (!inst) { queueMicrotask(() => setView('library')); return h('div'); }
  loadMods(inst.id).then(() => { if (S.view === 'instance' && S.openInstance === inst.id) renderInstPane(); });
  const more = h('button', { class: 'btn icon-btn', 'aria-label': 'More options', title: 'More options' }, svg('more'));
  more.addEventListener('click', () => instanceMenu(more, inst));
  const hue = accentOf(inst);
  const head = h('section', { class: 'inst-head glass', style: `--h:${hue}` },
    logoEl(inst.logo, inst.name, inst.emoji, inst.accent != null ? inst.accent : null),
    h('div', { class: 'grow' },
      h('h1', {}, inst.name),
      h('div', { class: 'chips' }, inst.group ? chip(inst.group, 'diamond') : null, chip(inst.mcVersion, 'accent'), chip(loaderLabel(inst), inst.loader ? 'diamond' : ''), chip(ORIGINS[inst.origin] || 'CurseForge'),
        inst.packVersion && inst.origin !== 'custom' ? chip(inst.packVersion) : null),
      h('p', { class: 'played' }, h('span', {}, relTime(inst.lastPlayed)), inst.playSeconds ? h('span', {}, `· ${fmtPlay(inst.playSeconds)} played in total`) : null)),
    h('div', { class: 'head-actions' }, playButton(inst), more));
  const root = h('div', {}, h('button', { class: 'back', onclick: () => setView('library') }, svg('back'), 'Library'), head, h('div', { id: 'inst-banner' }), h('div', { id: 'inst-tabs' }), h('div', { id: 'inst-pane' }));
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
    { id: 'mod', label: 'Mods', n: cnt('mod') }, { id: 'shader', label: 'Shaders', n: cnt('shader') }, { id: 'resourcepack', label: 'Resource packs', n: cnt('resourcepack') }, { id: 'screens', label: 'Screenshots' }, { id: 'snapshots', label: 'Snapshots' }, { id: 'settings', label: 'Settings' },
  ];
  tabsBox.replaceChildren(h('div', { class: 'tabs', role: 'tablist' }, tabs.map((t) =>
    h('button', { class: 'tab' + (S.instTab === t.id ? ' active' : ''), role: 'tab', tabindex: S.instTab === t.id ? '0' : '-1', 'aria-selected': String(S.instTab === t.id), onclick: () => { S.instTab = t.id; S.instFilter = ''; S.sel.clear(); renderInstPane(); }, onkeydown: tabKeys },
      t.label, t.n ? h('i', {}, String(t.n)) : null))));
  const banner = $('#inst-banner');
  if (banner) banner.replaceChildren(...[packBanner(inst)].filter(Boolean));
  pane.replaceChildren(S.instTab === 'settings' ? settingsPane(inst) : S.instTab === 'snapshots' ? snapshotsPane(inst) : S.instTab === 'screens' ? screensPane(inst) : contentPane(inst, S.instTab));
  syncBusy();
  trackStuckTabs();
}
function trackStuckTabs() {
  const v = $('#view'), t = $('#inst-tabs');
  if (!v || !t) return;
  if (v._stuckFn) v.removeEventListener('scroll', v._stuckFn);
  v._stuckFn = () => { const r = t.getBoundingClientRect(), vr = v.getBoundingClientRect(); t.classList.toggle('stuck', v.scrollTop > 0 && r.top <= vr.top + 8); };
  v.addEventListener('scroll', v._stuckFn, { passive: true });
}

let paintBulk = () => {};
async function bulk(inst, action) {
  const items = [...S.sel].map((k) => { const i = k.indexOf('/'); return { folder: k.slice(0, i), fileName: k.slice(i + 1) }; });
  if (!items.length) return;
  try {
    const r = await call('mods:bulk', { id: inst.id, action, items });
    S.sel.clear();
    await loadMods(inst.id);
    toast(`${{ enable: 'Enabled', disable: 'Disabled', remove: 'Deleted' }[action]}: ${r.done}.` + (r.failed.length ? ` Failed: ${r.failed.length}.` : ''), r.failed.length ? 'warn' : 'ok');
    if (S.view === 'instance') renderInstPane();
  } catch { /* error already shown */ }
}
function openModInfo(r) {
  openModal((m, close) => {
    const body = h('div', { class: 'imp-body' }, spinner('Fetching description…'));
    const sub = [r.version, r.source === 'modrinth' ? 'Modrinth' : 'CurseForge', fmtBytes(r.size || 0)].filter(Boolean).join(' · ');
    m.append(h('div', { class: 'line' }, logoEl(r.icon, r.name), h('div', { class: 'grow' }, h('h2', {}, r.name), h('p', { class: 'hint', style: 'margin:2px 0 0' }, sub))), body,
      h('div', { class: 'foot' }, r.url ? h('button', { class: 'btn', onclick: () => api.invoke('shell:external', { url: r.url }) }, svg('external'), 'Project page') : null, h('button', { class: 'btn ghost', onclick: close }, 'Close')));
    call('mods:info', { source: r.source, kind: r.kind, projectId: r.projectId }, { quiet: true }).then((c) => {
      body.replaceChildren(h('p', { class: 'desc-text' }, c.summary || 'No description.'),
        h('div', { class: 'chips' }, c.author ? chip('Author: ' + c.author) : null, c.downloads ? chip(fmtCompact(c.downloads) + ' downloads') : null),
        h('p', { class: 'hint' }, 'The description comes from the project author and is in its original language.'));
    }).catch((e) => body.replaceChildren(h('p', { class: 'hint' }, 'Could not fetch the description: ' + (e.message || 'network error'))));
  });
}

function contentPane(inst, kind) {
  const all = (S.mods[inst.id] || []).filter((r) => r.kind === kind);
  const q = (S.instFilter || '').toLowerCase();
  const rows = q ? all.filter((r) => (r.name + ' ' + r.fileName).toLowerCase().includes(q)) : all;
  const word = { mod: ['mod', 'mods'], shader: ['shader', 'shaders'], resourcepack: ['resource pack', 'resource packs'] }[kind];
  const off = all.filter((r) => !r.enabled).length;
  const pane = h('div', { class: 'content-pane' });
  const filter = h('input', { class: 'field', placeholder: 'Filter list…', value: S.instFilter || '', 'aria-label': 'Filter list' });
  const list = h('div', { class: 'mlist' });
  const paint = () => {
    const qq = (filter.value || '').toLowerCase();
    S.instFilter = filter.value;
    const vis = qq ? all.filter((r) => (r.name + ' ' + r.fileName).toLowerCase().includes(qq)) : all;
    list.replaceChildren(...(vis.length ? vis.map((r) => modRow(inst, r)) : [h('p', { class: 'hint', style: 'margin:18px 6px' }, 'Nothing matches the filter.')]));
  };
  filter.addEventListener('input', paint);
  pane.append(h('div', { class: 'toolbar' },
    all.length ? h('div', { class: 'field-wrap grow' }, svg('search'), filter) : h('div', { class: 'grow' }),
    kind === 'mod' && all.length ? h('button', { class: 'btn', 'data-idle': 'game', onclick: () => openModUpdates(inst) }, svg('arrow-up'), 'Updates') : null,
    h('button', { class: 'btn', onclick: () => call('instance:folder', { id: inst.id, sub: KIND_FOLDERS[kind] }).catch(() => {}) }, svg('folder'), 'Folder'),
    h('button', { class: 'btn primary', 'data-idle': '1', onclick: () => openDiscover({ kind, inst }) }, svg('plus'), `Add ${kind === 'mod' ? 'mods' : kind === 'shader' ? 'shaders' : 'resource packs'}`)));
  if (kind === 'mod' && !inst.loader) {
    pane.append(h('div', { class: 'notice glass' }, svg('alert'), h('p', {}, 'This instance has no loader (vanilla Minecraft), so mods will not work in it. Create a new instance with Fabric, Quilt, Forge or NeoForge.'),
      h('button', { class: 'btn', onclick: openCreate }, 'New instance')));
  }
  const unk = kind === 'mod' ? all.filter((r) => !r.tracked).length : 0;
  if (unk) pane.append(h('div', { class: 'notice glass' }, svg('info'), h('p', {}, `${unk} ${plural(unk, 'file was', 'files were')} added manually – the launcher does not know where ${plural(unk, 'it', 'they')} came from, so it will not check for updates or corruption. Only download mods from trusted sources (CurseForge, Modrinth), because a .jar file has full access to your computer.`)));
  if (kind === 'shader') pane.append(h('p', { class: 'hint' }, 'Shaders require the Iris mod (Fabric/Quilt) or Oculus (Forge) – add it in the Mods tab.'));
  if (!all.length) {
    pane.append(h('div', { class: 'empty small glass' },
      h('div', { class: 'gem' }, svg(kind === 'mod' ? 'cube' : 'gem')),
      h('h3', {}, kind === 'mod' ? 'No mods yet' : kind === 'shader' ? 'No shaders' : 'No resource packs'),
      h('p', {}, 'You can search for them on CurseForge or Modrinth – the launcher picks versions that match this instance and adds required dependencies.'),
      h('button', { class: 'btn primary', 'data-idle': '1', onclick: () => openDiscover({ kind, inst }) }, svg('compass'), 'Browse')));
    return pane;
  }
  const bulkBar = h('div', { class: 'bulk', role: 'region', 'aria-label': 'Actions for selected items' });
  paintBulk = () => {
    const n = S.sel.size;
    bulkBar.classList.toggle('show', n > 0);
    bulkBar.replaceChildren(h('b', {}, `Selected: ${n}`),
      h('button', { class: 'btn small', onclick: () => bulk(inst, 'enable') }, 'Enable'),
      h('button', { class: 'btn small', onclick: () => bulk(inst, 'disable') }, 'Disable'),
      h('button', { class: 'btn small danger', 'data-idle': 'game', onclick: () => askModal({ title: `Delete selected (${n})?`, body: ['The files will be deleted from disk. Mods downloaded from CurseForge and Modrinth can be added again; files you added manually cannot.'], confirm: 'Delete', danger: true, onConfirm: () => bulk(inst, 'remove') }) }, svg('trash'), 'Delete'),
      h('button', { class: 'btn small ghost', onclick: () => { S.sel.clear(); renderInstPane(); } }, 'Deselect'));
    syncBusy();
  };
  const selAll = all.length > 1 ? h('label', { class: 'selall' }, h('input', { type: 'checkbox', 'aria-label': 'Select all visible', onchange: (e) => {
    const qq = (filter.value || '').toLowerCase();
    const vis = qq ? all.filter((r) => (r.name + ' ' + r.fileName).toLowerCase().includes(qq)) : all;
    vis.forEach((r) => (e.target.checked ? S.sel.add(r.folder + '/' + r.fileName) : S.sel.delete(r.folder + '/' + r.fileName)));
    paint(); paintBulk();
  } }), `${all.length} ${plural(all.length, word[0], word[1])}${off ? `, disabled: ${off}` : ''}`) : null;
  pane.append(h('div', { class: 'list-head' }, selAll || h('span', { class: 'summary-line' }, `${all.length} ${plural(all.length, word[0], word[1])}`)), bulkBar, list);
  paint(); paintBulk();
  void rows;
  return pane;
}

function modRow(inst, r) {
  const sw = toggle(r.enabled, async (v) => {
    try { await call('mods:toggle', { id: inst.id, folder: r.folder, fileName: r.fileName, enabled: v }); r.enabled = v; row.classList.toggle('off', !v); }
    catch { sw.setAttribute('aria-checked', String(r.enabled)); }
  }, (r.enabled ? 'Disable ' : 'Enable ') + r.name);
  const key = r.folder + '/' + r.fileName;
  const pick = h('input', { type: 'checkbox', class: 'mpick', 'aria-label': 'Select ' + r.name, checked: S.sel.has(key) });
  pick.addEventListener('change', () => { pick.checked ? S.sel.add(key) : S.sel.delete(key); row.classList.toggle('picked', pick.checked); paintBulk(); });
  const del = h('button', { class: 'btn icon-btn ghost', title: 'Delete', 'aria-label': 'Delete ' + r.name, 'data-idle': 'game' }, svg('trash'));
  del.addEventListener('click', () => {
    const run = async () => { try { await call('mods:remove', { id: inst.id, folder: r.folder, fileName: r.fileName }); S.mods[inst.id] = S.mods[inst.id].filter((x) => x !== r); renderInstPane(); toast(`Deleted “${r.name}”.`, 'ok'); } catch {} };
    if (r.tracked) return run();
    openModal((m, close) => m.append(h('h2', {}, 'Delete file?'), h('p', {}, `“${r.fileName}” was added manually – once deleted it cannot be restored automatically.`),
      h('div', { class: 'foot' }, h('button', { class: 'btn', onclick: close }, 'Cancel'), h('button', { class: 'btn danger', onclick: () => { close(); run(); } }, svg('trash'), 'Delete'))));
  });
  const site = r.url ? h('button', { class: 'btn icon-btn ghost', title: 'Open project page', 'aria-label': 'Open project page', onclick: () => api.invoke('shell:external', { url: r.url }) }, svg('external')) : null;
  const info = r.tracked && r.projectId ? h('button', { class: 'btn icon-btn ghost', title: 'Details', 'aria-label': 'Details: ' + r.name, onclick: () => openModInfo(r) }, svg('info')) : null;
  const row = h('div', { class: 'mrow' + (r.enabled ? '' : ' off') + (S.sel.has(key) ? ' picked' : '') },
    pick,
    logoEl(r.icon, r.name),
    h('div', { class: 'mi' }, h('b', { title: r.name }, r.name), h('span', { title: r.fileName }, [r.version, r.fileName].filter(Boolean).join(' · '))),
    h('div', { class: 'chips' },
      r.source ? chip(r.source === 'modrinth' ? 'Modrinth' : 'CurseForge') : null,
      r.dep ? h('span', { class: 'chip', title: 'Added automatically because another mod requires it' }, 'dependency') : null,
      r.missing ? h('span', { class: 'chip warn', title: 'The file is missing from disk. Use “Verify and repair files”.' }, 'file missing') : null,
      r.size ? chip(fmtBytes(r.size)) : null),
    info, site, sw, del);
  return row;
}

function settingsPane(inst) {
  const max = Math.max(2048, Math.min(S.totalRam, 32768));
  let ram = inst.ram || S.config.ram || 4096;
  const nameF = h('input', { class: 'field', value: inst.name, maxlength: 60, 'aria-label': 'Instance name' });
  const argsF = h('input', { class: 'field', value: inst.javaArgs || '', placeholder: 'Empty = global settings' });
  const rc = rangeControl({ min: 1024, max, step: 512, value: Math.min(ram, max), format: fmtGb, onInput: (v) => { ram = v; } });
  rc.input.setAttribute('aria-label', 'RAM for this instance');
  const wF = h('input', { class: 'field num', type: 'number', min: '320', max: '7680', placeholder: 'width', value: inst.width || '', 'aria-label': 'Window width' });
  const hF = h('input', { class: 'field num', type: 'number', min: '320', max: '7680', placeholder: 'height', value: inst.height || '', 'aria-label': 'Window height' });
  const fsT = h('input', { type: 'checkbox', checked: Boolean(inst.fullscreen), 'aria-label': 'Fullscreen' });
  const javaF = h('input', { class: 'field', value: inst.javaPath || '', placeholder: 'Default: the launcher’s bundled Java', spellcheck: 'false', 'aria-label': 'Path to java.exe' });
  const envF = h('textarea', { class: 'field mono', rows: '3', placeholder: 'e.g. __GL_THREADED_OPTIMIZATIONS=0', spellcheck: 'false', 'aria-label': 'Environment variables' }, inst.env || '');
  const preF = h('input', { class: 'field mono', value: inst.preLaunch || '', maxlength: 600, spellcheck: 'false', 'aria-label': 'Command before launch' });
  const postF = h('input', { class: 'field mono', value: inst.postExit || '', maxlength: 600, spellcheck: 'false', 'aria-label': 'Command after exit' });
  const hint = h('div', { class: 'ram-hint' });
  ramHint(inst, hint, async (mb) => { try { await call('instance:update', { id: inst.id, patch: { ram: mb } }); toast(`Set ${fmtGb(mb)} of RAM.`, 'ok'); if (S.view === 'instance') renderView(); } catch { /* error already shown */ } });
  const rootS = h('div', { class: 'settings narrow' },
    h('section', { class: 'panel glass' },
      h('h2', {}, 'Instance settings'),
      h('div', { class: 'kv' },
        h('span', {}, 'Minecraft'), h('b', {}, inst.mcVersion),
        h('span', {}, 'Loader'), h('b', {}, loaderLabel(inst)),
        h('span', {}, 'Java'), h('b', {}, String(inst.javaMajor)),
        h('span', {}, 'Origin'), h('b', {}, ORIGINS[inst.origin] || 'CurseForge'),
        h('span', {}, 'Play time'), h('b', {}, fmtPlay(inst.playSeconds || 0))),
      h('div', {}, h('label', { class: 'lbl' }, 'Name'), nameF),
      h('div', { class: 'rangebox' }, h('div', { class: 'val' }, h('span', {}, 'RAM'), rc.out), rc.input, hint),
      h('div', {}, h('label', { class: 'lbl' }, 'Additional Java arguments'), argsF),
      h('div', {}, h('label', { class: 'lbl' }, 'Game window resolution'), h('div', { class: 'line res' }, wF, h('span', { class: 'x' }, '×'), hF, h('label', { class: 'inline' }, fsT, 'Fullscreen')), h('p', { class: 'hint' }, 'Empty fields = Minecraft’s default window size.')),
      h('div', {}, h('label', { class: 'lbl' }, 'Custom Java (optional)'), h('div', { class: 'line' }, h('div', { class: 'grow' }, javaF), h('button', { class: 'btn', type: 'button', onclick: async () => { try { const p = await call('dialog:pick', { kind: 'exe' }, { quiet: true }); if (p) javaF.value = p; } catch { /* cancelled */ } } }, svg('folder'), 'Choose…')),
        h('p', { class: 'hint' }, `Empty = the launcher uses its own Java ${inst.javaMajor} downloaded to the data folder. Point to a java.exe only if you know what you need.`)),
      h('details', { class: 'help adv' }, h('summary', {}, 'Advanced: environment variables and commands'),
        h('div', { class: 'notice glass' }, svg('alert'), h('p', {}, 'Commands before launch and after the game closes run on your computer with your permissions. Only enter what you understand – never commands from someone you do not know. These fields are not carried over in exports or imported instances.')),
        h('div', {}, h('label', { class: 'lbl' }, 'Environment variables (one per line: NAME=value)'), envF),
        h('div', {}, h('label', { class: 'lbl' }, 'Command before the game starts (max 60 s, a failure aborts the launch)'), preF),
        h('div', {}, h('label', { class: 'lbl' }, 'Command after the game closes (max 120 s)'), postF)),
      h('div', { class: 'line savebar' }, h('button', { class: 'btn primary', onclick: async () => {
        try { await call('instance:update', { id: inst.id, patch: { name: nameF.value, ram, javaArgs: argsF.value, width: wF.value.trim() ? Number(wF.value) : 0, height: hF.value.trim() ? Number(hF.value) : 0, fullscreen: fsT.checked, javaPath: javaF.value, env: envF.value, preLaunch: preF.value, postExit: postF.value } }); toast('Saved.', 'ok'); if (S.view === 'instance') renderView(); } catch {}
      } }, 'Save changes'))),
    h('section', { class: 'panel glass' },
      h('h2', {}, 'Tools'),
      h('p', { class: 'desc' }, 'The check compares all Minecraft, Java, loader and mod files with the originals and downloads whatever is missing. It also runs automatically before every launch.'),
      h('div', { class: 'line wrap' },
        h('button', { class: 'btn', 'data-idle': '1', onclick: () => repair(inst) }, svg('wrench'), 'Verify and repair files'),
        h('button', { class: 'btn', onclick: () => call('instance:folder', { id: inst.id }).catch(() => {}) }, svg('folder'), 'Open game folder'),
        h('button', { class: 'btn', onclick: () => openExport(inst) }, svg('arrow-up'), 'Export'),
        h('button', { class: 'btn', onclick: () => openAppearance(inst) }, svg('gem'), 'Appearance and group'),
        h('button', { class: 'btn', onclick: () => openDuplicate(inst) }, svg('copy'), 'Duplicate'),
        h('button', { class: 'btn danger', onclick: () => confirmDelete(inst) }, svg('trash'), 'Delete instance'))));
  // the Save button is only active when something changed
  const saveBtn = rootS.querySelector('.savebar .btn.primary');
  if (saveBtn) {
    const note = h('span', { class: 'dirty-note', hidden: true }, 'Unsaved changes');
    saveBtn.disabled = true; saveBtn.after(note);
    const dirty = () => { saveBtn.disabled = false; note.hidden = false; };
    rootS.addEventListener('input', dirty); rootS.addEventListener('change', dirty);
  }
  return rootS;
}

// ---------------------------------------------------------------- view: discover
const DISC_KINDS = ['modpack', 'mod', 'shader', 'resourcepack'];
const SORTS = [{ value: 'popular', label: 'Popular' }, { value: 'downloads', label: 'Most downloaded' }, { value: 'updated', label: 'Recently updated' }];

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
  root.append(pageHead(inst ? `Add to: ${inst.name}` : 'Discover',
    inst ? 'We only show content compatible with this instance; required dependencies are added for you.' : 'Ready-made modpacks, mods, shaders and resource packs from CurseForge and Modrinth.'));
  // source + kind
  const sourceSeg = segmented([{ value: 'curseforge', label: 'CurseForge' }, { value: 'modrinth', label: 'Modrinth' }], D.source, (v) => { D.source = v; try { localStorage.setItem('glass.source', v); } catch {} D.key = ''; renderView(); });
  const kinds = (inst ? DISC_KINDS.filter((k) => k !== 'modpack') : DISC_KINDS).map((k) => ({ value: k, label: KIND_LABELS[k] }));
  const kindSeg = segmented(kinds, D.kind, (v) => { D.kind = v; D.key = ''; renderView(); }, 'kinds');
  root.append(h('div', { class: 'disc-bar' }, kindSeg, sourceSeg));
  if (inst) {
    root.append(h('div', { class: 'ctx-chip glass' },
      h('div', { class: 'grow' }, h('b', {}, inst.name), h('span', {}, ` ${inst.mcVersion} · ${loaderLabel(inst)}`)),
      h('label', { class: 'ctx-switch' }, toggle(D.onlyCompatible, (v) => { D.onlyCompatible = v; D.key = ''; discoverLoad(true); }, 'Only compatible with the instance'), 'Only compatible'),
      h('button', { class: 'btn small', onclick: () => { D.ctxInst = null; D.key = ''; renderView(); } }, svg('x'), 'Leave instance'),
      h('button', { class: 'btn small primary', onclick: () => setView('instance', { id: inst.id, tab: D.kind === 'mod' ? 'mod' : D.kind }) }, 'Done')));
  }
  // search
  const input = h('input', { class: 'field', placeholder: D.kind === 'modpack' ? 'Search modpacks or paste a CurseForge / Modrinth link…' : `Search ${KIND_LABELS[D.kind].toLowerCase()}… (or paste a link)`, value: D.query, spellcheck: 'false', 'aria-label': 'Search' });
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
  } catch (e) { if (tok !== D.token) return; D.error = e.message || 'Could not load the list.'; }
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
      h('p', {}, 'CurseForge needs a free API key. Add it in Settings or switch to Modrinth, which works without a key.'),
      h('button', { class: 'btn', onclick: () => { D.source = 'modrinth'; D.key = ''; renderView(); } }, 'Use Modrinth'),
      h('button', { class: 'btn primary', onclick: () => setView('settings') }, 'Settings')));
    return;
  }
  if (D.error) {
    box.append(h('div', { class: 'notice glass err' }, svg('alert'), h('p', {}, D.error),
      h('button', { class: 'btn', onclick: () => discoverLoad(true) }, 'Try again'),
      h('button', { class: 'btn', onclick: () => setView('console') }, 'Console')));
    return;
  }
  if (D.loading && !D.results.length) {
    box.append(h('div', { class: 'pgrid' }, Array.from({ length: 9 }, () => h('div', { class: 'pcard glass skeleton' }, h('i'), h('div', {}, h('b'), h('span'), h('span'))))));
    return;
  }
  if (!D.results.length) {
    box.append(h('div', { class: 'empty small glass' }, h('div', { class: 'gem' }, svg('search')), h('h3', {}, 'Nothing found'),
      h('p', {}, inst && D.onlyCompatible ? `No results match ${inst.mcVersion}${D.kind === 'mod' && inst.loader ? ' and ' + loaderName(inst.loader.type) : ''}. Try a different phrase or turn off “Only compatible”.` : 'Try a different phrase or switch the source.')));
    return;
  }
  const have = new Set((inst ? S.mods[inst.id] || [] : []).filter((r) => r.projectId).map((r) => (r.source || 'curseforge') + ':' + r.projectId));
  box.append(h('div', { class: 'pgrid' }, D.results.map((c) => projectCard(c, have.has(c.source + ':' + c.id)))));
  if (D.results.length < D.total) {
    const more = h('button', { class: 'btn more', onclick: () => discoverLoad(false) }, D.loading ? h('span', { class: 'spinner', style: 'margin:0' }) : null, D.loading ? 'Loading…' : `Load more (${D.results.length} of ${D.total})`);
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
      h('div', { class: 'pc-title' }, h('b', { title: c.name }, c.name), installed ? chip('Installed', 'diamond') : null),
      h('span', { class: 'pc-author' }, c.author ? `by ${c.author}` : '\u00a0'),
      h('p', {}, c.summary || '—'),
      h('div', { class: 'chips' }, chip(`${fmtCompact(c.downloads)} downloads`), c.source === 'modrinth' ? chip('Modrinth') : chip('CurseForge'))));
}

// ---- project details + version choice + adding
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
      if (st.loading) parts.push(h('p', { class: 'hint' }, h('span', { class: 'spinner' }), 'Loading the version list…'));
      else if (st.error) parts.push(h('div', { class: 'notice glass err' }, svg('alert'), h('p', {}, st.error), h('button', { class: 'btn', onclick: load }, 'Try again')));
      else if (isPack) parts.push(...packControls());
      else parts.push(...contentControls());
      body.replaceChildren(...parts);
      syncBusy();
    }

    function verItems(list) {
      return list.map((v) => ({ value: v.id, label: v.name, sub: `${v.loaders.map(loaderName).join(', ') || 'no loader'} · ${v.release} · ${fmtDate(v.date)}` }));
    }

    function packControls() {
      const list = st.versions || [];
      const mcs = packMcs(list);
      const forMc = list.filter((v) => (st.mc === 'other' ? !v.mcVersions.length : v.mcVersions.includes(st.mc)));
      const ver = forMc.find((v) => v.id === st.verId) || forMc[0];
      if (ver) st.verId = ver.id;
      if (!list.length) return [h('p', { class: 'empty-files' }, 'This modpack has no files to download.')];
      const nFor = (v) => list.filter((x) => (v === 'other' ? !x.mcVersions.length : x.mcVersions.includes(v))).length;
      const mcDd = dropdown({ items: mcs.map((v) => ({ value: v, label: v === 'other' ? 'Other version' : `Minecraft ${v}`, sub: `${nFor(v)} ${plural(nFor(v), 'modpack version', 'modpack versions')}` })), value: st.mc, onChange: (v) => { st.mc = v; st.verId = null; draw(); } });
      const verDd = dropdown({ items: verItems(forMc), value: ver?.id, placeholder: 'No files', onChange: (v) => { st.verId = v; draw(); } });
      const nameF = h('input', { class: 'field', value: st.name, maxlength: 60, 'aria-label': 'Instance name' });
      nameF.addEventListener('input', () => { st.name = nameF.value; });
      return [
        h('div', { class: 'pickers' }, h('div', {}, h('label', { class: 'lbl' }, 'Minecraft version'), mcDd), h('div', {}, h('label', { class: 'lbl' }, 'Modpack version'), verDd)),
        ver ? h('div', { class: 'picker-meta' }, ...ver.loaders.map((l) => chip(loaderName(l), 'diamond')), chip(ver.release, ver.release === 'Release' ? 'accent' : 'warn'), chip(fmtDate(ver.date)), ver.size ? chip(fmtBytes(ver.size)) : null) : null,
        h('div', { class: 'install-row' },
          h('div', { class: 'field-col' }, h('label', { class: 'lbl' }, 'Instance name'), nameF),
          h('button', { class: 'btn primary big', 'data-idle': '1', disabled: !ver, onclick: () => { close(); installPack(card, ver, st.name); } }, svg('add'), 'Install')),
        h('p', { class: 'hint' }, 'A new instance is created with Minecraft, Java, the loader and all of this modpack’s mods.'),
      ];
    }

    function contentControls() {
      const out = [];
      const insts = S.instances.filter(compatible);
      if (st.inst && !compatible(st.inst)) {
        return [h('div', { class: 'notice glass' }, svg('alert'), h('p', {}, `“${st.inst.name}” has no loader, so mods will not work in it. Choose an instance with Fabric, Quilt, Forge or NeoForge.`), h('button', { class: 'btn primary', onclick: () => { close(); openCreate(); } }, 'Create an instance with a loader'))];
      }
      if (!S.instances.length) {
        return [h('div', { class: 'notice glass' }, svg('alert'), h('p', {}, 'You first need an instance to add this to.'), h('button', { class: 'btn primary', onclick: () => { close(); openCreate(); } }, 'Create an instance'))];
      }
      if (!insts.length) {
        return [h('div', { class: 'notice glass' }, svg('alert'), h('p', {}, 'Mods need an instance with a loader (Fabric, Quilt, Forge or NeoForge). All your instances are vanilla.'), h('button', { class: 'btn primary', onclick: () => { close(); openCreate(); } }, 'Create an instance with a loader'))];
      }
      const instDd = dropdown({ items: insts.map((i) => ({ value: i.id, label: i.name, sub: `${i.mcVersion} · ${loaderLabel(i)}` })), value: st.inst?.id, onChange: (v) => { st.inst = instById(v); load(); } });
      out.push(h('div', {}, h('label', { class: 'lbl' }, 'Add to instance'), initial && D.ctxInst ? h('div', { class: 'ctx-static' }, h('b', {}, st.inst.name), h('span', {}, ` ${st.inst.mcVersion} · ${loaderLabel(st.inst)}`)) : instDd));
      const list = st.versions || [];
      if (!list.length) {
        out.push(h('div', { class: 'notice glass' }, svg('alert'), h('p', {}, `This project has no version for Minecraft ${st.inst.mcVersion}${card.kind === 'mod' && st.inst.loader ? ' and ' + loaderName(st.inst.loader.type) : ''}. Choose another instance or look for an alternative.`)));
        return out;
      }
      const ver = list.find((v) => v.id === st.verId) || list[0];
      const verDd = dropdown({ items: verItems(list), value: ver.id, onChange: (v) => { st.verId = v; draw(); } });
      out.push(h('div', {}, h('label', { class: 'lbl' }, 'Version'), verDd));
      out.push(h('div', { class: 'picker-meta' }, ...ver.loaders.map((l) => chip(loaderName(l), 'diamond')), chip(ver.release, ver.release === 'Release' ? 'accent' : 'warn'), chip(fmtDate(ver.date)), ver.size ? chip(fmtBytes(ver.size)) : null,
        ver.deps?.length && card.kind === 'mod' ? chip(`+ ${ver.deps.length} ${plural(ver.deps.length, 'required dependency', 'required dependencies')}`, 'warn') : null));
      out.push(h('div', { class: 'install-row' }, h('div', { class: 'grow' }),
        h('button', { class: 'btn primary big', 'data-idle': '1', onclick: () => { close(); addToInstance(card, ver, st.inst); } }, svg('add'), `Add to “${st.inst.name.length > 22 ? st.inst.name.slice(0, 21) + '…' : st.inst.name}”`)));
      return out;
    }

    m.append(
      h('div', { class: 'detail-head' }, logoEl(card.logo, card.name),
        h('div', { class: 'grow' }, h('h2', {}, card.name),
          h('div', { class: 'by' }, card.author && h('span', {}, `by ${card.author}`), chip(`${fmtCompact(card.downloads)} downloads`), chip(card.source === 'modrinth' ? 'Modrinth' : 'CurseForge', 'accent'),
            card.url && h('button', { class: 'link', onclick: () => api.invoke('shell:external', { url: card.url }) }, 'Open page'))),
        h('button', { class: 'btn icon-btn ghost', 'aria-label': 'Close', onclick: close }, svg('x'))),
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
    toast(res.failures.length ? `Installed “${inst.name}”, but ${res.failures.length} ${plural(res.failures.length, 'file needs', 'files need')} to be downloaded manually (see the Console).` : `Done! “${inst.name}” is waiting in your library.`, res.failures.length ? 'warn' : 'ok',
      { label: res.failures.length ? 'Console' : 'Play', run: () => (res.failures.length ? setView('console') : (setView('instance', { id: inst.id }), play_(inst))) });
    setView('instance', { id: inst.id });
  } catch { /* cancelled or failed – toast already shown */ }
}

async function addToInstance(card, ver, inst) {
  try {
    const res = await call('mods:add', { id: inst.id, source: card.source, kind: card.kind, projectId: card.id, versionId: ver.id, title: card.name });
    await loadMods(inst.id);
    const deps = res.deps.length ? ` (+ ${res.deps.length} ${plural(res.deps.length, 'dependency', 'dependencies')}: ${res.deps.slice(0, 3).join(', ')}${res.deps.length > 3 ? '…' : ''})` : '';
    if (res.failures.length) toast(`Could not download: ${res.failures.map((f) => f.name).join(', ')}. Details in the Console.`, 'warn', { label: 'Console', run: () => setView('console') });
    else toast(`Added “${card.name}” to “${inst.name}”${deps}.`, 'ok', { label: 'Show', run: () => setView('instance', { id: inst.id, tab: card.kind }) });
    if (S.view === 'discover') { S.discover.key = ''; renderDiscoverResults(); }
    else if (S.view === 'instance') renderInstPane();
  } catch { /* toast already shown */ }
}

// ---------------------------------------------------------------- new instance wizard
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
  { id: '', label: 'Vanilla', hint: 'Plain Minecraft, no mods.' },
  { id: 'fabric', label: 'Fabric', hint: 'Lightweight and quickly updated – best for new versions.' },
  { id: 'quilt', label: 'Quilt', hint: 'A Fabric fork; also runs most Fabric mods.' },
  { id: 'forge', label: 'Forge', hint: 'The classic loader with the largest library of older mods.' },
  { id: 'neoforge', label: 'NeoForge', hint: 'Forge’s successor for newer versions (1.20.1+).' },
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
      if (st.loading) { body.replaceChildren(h('p', { class: 'hint' }, h('span', { class: 'spinner' }), 'Loading the Minecraft version list…')); return; }
      if (!st.list.length) { body.replaceChildren(h('div', { class: 'notice glass err' }, svg('alert'), h('p', {}, 'Could not load the Minecraft version list. Check your connection (Settings → Connection test).'), h('button', { class: 'btn', onclick: init }, 'Try again'))); return; }
      if (!st.nameTouched) st.name = autoName();
      const vers = st.list.filter((v) => v.type === 'release' || (st.snap && v.type === 'snapshot'));
      const nameF = h('input', { class: 'field', value: st.name, maxlength: 60, 'aria-label': 'Instance name' });
      nameF.addEventListener('input', () => { st.name = nameF.value; st.nameTouched = true; createBtn.disabled = !st.name.trim(); });
      const mcDd = dropdown({ items: vers.map((v, i) => ({ value: v.id, label: v.id, sub: i === 0 && v.type === 'release' ? 'latest version' : v.type === 'snapshot' ? 'snapshot' : '' })), value: st.mc, onChange: (v) => { st.mc = v; st.loading = false; loadLoaders(); } });
      const lvDd = st.loader ? dropdown({ items: st.lvers.map((l) => ({ value: l.version, label: l.version, sub: l.recommended ? 'recommended' : l.stable ? '' : 'beta version' })), value: st.lver, onChange: (v) => { st.lver = v; draw(); } }) : null;
      const createBtn = h('button', { class: 'btn primary big', 'data-idle': '1', disabled: !st.name.trim(), onclick: async () => {
        close();
        try {
          const res = await call('instance:create', { name: st.name.trim(), mc: st.mc, loader: st.loader ? { type: st.loader, version: st.lver } : null });
          const inst = res.instance;
          toast(`Done! “${inst.name}” is ready – add mods or start playing right away.`, 'ok', { label: 'Play', run: () => play_(inst) });
          setView('instance', { id: inst.id });
        } catch { /* toast already shown */ }
      } }, svg('plus'), 'Create instance');
      const loaderBtns = LOADERS.map((l) => {
        const off = Boolean(l.id) && st.avail[l.id] === false;
        return h('button', { class: 'lbtn' + (st.loader === l.id ? ' active' : '') + (off ? ' off' : ''), type: 'button', disabled: off, title: off ? `${l.label} does not support Minecraft ${st.mc}` : l.hint,
          onclick: async () => { st.loader = l.id; st.lvers = l.id ? await loaderVersions(l.id, st.mc) : []; st.lver = (st.lvers.find((x) => x.recommended) || st.lvers[0] || {}).version || ''; draw(); } },
        h('b', {}, l.label), h('span', {}, off ? 'unavailable for this version' : l.id === '' ? 'no mods' : ''));
      });
      const cur = LOADERS.find((l) => l.id === st.loader);
      body.replaceChildren(
        h('div', {}, h('label', { class: 'lbl' }, '1. Minecraft version'),
          h('div', { class: 'pickers one' }, mcDd, h('label', { class: 'check' }, toggle(st.snap, (v) => { st.snap = v; draw(); }, 'Show snapshots'), 'Show snapshots'))),
        h('div', {}, h('label', { class: 'lbl' }, '2. Mod loader'), h('div', { class: 'lgrid' }, loaderBtns), h('p', { class: 'hint', style: 'margin:10px 4px 0' }, cur?.hint || '')),
        st.loader ? h('div', {}, h('label', { class: 'lbl' }, `${loaderName(st.loader)} version`), lvDd) : null,
        h('div', {}, h('label', { class: 'lbl' }, '3. Instance name'), nameF),
        h('div', { class: 'foot' }, h('button', { class: 'btn', onclick: close }, 'Cancel'), createBtn));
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
    m.append(h('div', { class: 'detail-head' }, h('div', { class: 'grow' }, h('h2', {}, 'New instance'), h('p', { class: 'hint', style: 'margin:4px 0 0' }, 'An empty instance with the Minecraft version you choose and an optional loader. You can add mods later with one click.')),
      h('button', { class: 'btn icon-btn ghost', 'aria-label': 'Close', onclick: close }, svg('x'))), body);
    init();
  });
}

// ---------------------------------------------------------------- view: console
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
const LOGF = { level: 'all', q: '', wrap: true };
const lineRank = (l) => { const c = lineClass(l); return c === 'ln-err' ? 2 : c === 'ln-warn' ? 1 : 0; };
function logMatches(l) {
  if (LOGF.level === 'warn' && lineRank(l) < 1) return false;
  if (LOGF.level === 'err' && lineRank(l) < 2) return false;
  return !LOGF.q || l.toLowerCase().includes(LOGF.q.toLowerCase());
}

function viewConsole() {
  const pre = h('pre', { id: 'log', tabindex: '0', 'aria-label': 'Launcher log' });
  const count = h('span', { class: 'log-count' });
  const jump = h('button', { class: 'btn small jump', hidden: true, onclick: () => { S.logStick = true; pre.scrollTop = pre.scrollHeight; jump.hidden = true; } }, svg('arrow-down'), 'Jump to latest');
  const paint = () => {
    const rows = S.logs.filter(logMatches);
    pre.classList.toggle('nowrap', !LOGF.wrap);
    pre.replaceChildren(...rows.map(logNode));
    count.textContent = LOGF.level !== 'all' || LOGF.q ? `${rows.length} of ${S.logs.length} lines` : `${S.logs.length} ${S.logs.length === 1 ? 'line' : 'lines'}`;
    if (S.logStick !== false) pre.scrollTop = pre.scrollHeight;
  };
  S.logStick = true; // follow the newest line until the player scrolls up
  pre.addEventListener('scroll', () => { S.logStick = pre.scrollHeight - pre.scrollTop - pre.clientHeight < 60; jump.hidden = S.logStick; });
  const qF = h('input', { class: 'field', type: 'search', placeholder: 'Filter lines…', 'aria-label': 'Filter log lines', value: LOGF.q });
  qF.addEventListener('input', () => { LOGF.q = qF.value.trim(); paint(); });
  const levels = segmented([{ value: 'all', label: 'All' }, { value: 'warn', label: 'Warnings and errors' }, { value: 'err', label: 'Errors' }], LOGF.level, (v) => { LOGF.level = v; paint(); });
  const wrapT = h('label', { class: 'inline' }, h('input', { type: 'checkbox', checked: LOGF.wrap, onchange: (e) => { LOGF.wrap = e.target.checked; paint(); } }), 'Wrap lines');
  const root = h('div', {},
    pageHead('Console', 'Installation log and game output. Useful when something goes wrong.',
      h('div', { class: 'actions' },
        h('button', { class: 'btn', onclick: () => call('shell:openLogs').catch(() => {}) }, svg('folder'), 'Logs folder'),
        h('button', { class: 'btn', title: 'Copies the lines currently shown', onclick: () => { navigator.clipboard.writeText(S.logs.filter(logMatches).join('\n')); toast('Log copied.', 'ok'); } }, svg('copy'), 'Copy'),
        h('button', { class: 'btn', onclick: () => { S.logs = []; paint(); } }, svg('eraser'), 'Clear'))),
    h('div', { class: 'log-tools' }, levels, qF, wrapT, count),
    h('div', { class: 'console glass' }, pre, jump));
  queueMicrotask(paint);
  return root;
}
function appendLog(line) {
  if (line.includes('[game]')) {
    S.gameLines.push(line.replace(/^.*?\[game\]\s*/, ''));
    if (S.gameLines.length > 300) S.gameLines.splice(0, 100);
    if (!S.gameReady && /Sound engine started|OpenAL initialized|Created: \d+x\d+|Narrator library|Backend library/.test(line)) S.gameReady = true;
    if (S.view === 'game' && G.paint) G.paint();
  }
  S.logs.push(line);
  if (S.logs.length > 3000) S.logs.splice(0, S.logs.length - 3000);
  const pre = $('#log');
  if (pre && S.view === 'console') {
    if (logMatches(line)) { pre.append(logNode(line)); const c = $('.log-count'); if (c) c.textContent = LOGF.level !== 'all' || LOGF.q ? '' : `${S.logs.length} ${S.logs.length === 1 ? 'line' : 'lines'}`; }
    if (S.logStick !== false) pre.scrollTop = pre.scrollHeight;
  }
}

// ---------------------------------------------------------------- view: saves (GitHub sync)
const SV = { local: null, status: null, error: '', started: false };
const SV_STATES = {
  synced: { label: 'In sync', kind: 'diamond' },
  push: { label: 'Changes to upload', kind: 'accent' },
  pull: { label: 'Newer in the cloud', kind: 'accent' },
  conflict: { label: 'Conflict', kind: 'warn' },
  local_only: { label: 'Only on this computer', kind: '' },
  remote_only: { label: 'Only in the cloud', kind: '' },
  unknown: { label: 'Not checked', kind: '' },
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
    catch (e) { if (e.cancelled) toast('Cancelled.', 'warn'); else SV.error = e.message; }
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
      h('div', { class: 'foot' }, h('button', { class: 'btn ghost', onclick: close }, 'Cancel'), go));
  });
}

function reportPush(r) {
  const n = r.pushed.length;
  if (n) toast(`Uploaded to GitHub: ${n} ${plural(n, 'world', 'worlds')}${r.files ? ` (${r.files} ${plural(r.files, 'file', 'files')}, ${fmtBytes(r.bytes)})` : ''}.`, 'ok');
  for (const [k, why] of r.skipped) toast(`Skipped “${k.split('/')[1] || k}”: ${why}.`, 'warn');
  if (!n && !r.skipped.length) toast('Nothing to upload.', 'info');
}

async function svPush(keys, force = []) {
  try { reportPush(await call('sync:push', { keys, force }, { quiet: true })); }
  catch (e) { if (e.cancelled) toast('Cancelled.', 'warn'); else toast(e.message, 'error'); }
  await svRefresh(false);
}

async function svPull(row, opts = {}) {
  const arg = { key: row.key, instId: opts.instId || row.instId || '', mode: opts.copy ? 'copy' : 'replace', confirmOverwrite: Boolean(opts.confirmOverwrite), allowVersionMismatch: Boolean(opts.allowVersionMismatch) };
  try {
    const r = await call('sync:pull', arg, { quiet: true });
    toast(`Downloaded world “${r.name}” (${r.files} ${plural(r.files, 'file', 'files')}, ${fmtBytes(r.bytes)}).` + (r.backup ? ' The previous version is in the backup.' : ''), 'ok');
  } catch (e) {
    if (e.cancelled) toast('Cancelled.', 'warn');
    else if (/^LOCAL_CHANGES/.test(e.message)) { await svRefresh(false); const fresh = svRows().find((x) => x.key === row.key); return svConflict(fresh || row); }
    else toast(e.message, 'error');
  }
  await svRefresh(false);
}

function svInstancePicker(row, then) {
  if (S.instances.length === 0) { toast('First create an instance to put this world in.', 'warn'); return; }
  let chosen = row.instId || S.instances.find((i) => i.name && row.key.startsWith(i.name.toLowerCase().slice(0, 4)))?.id || S.instances[0].id;
  openModal((modal, close) => {
    const dd = dropdown({ items: S.instances.map((i) => ({ value: i.id, label: i.name, sub: `Minecraft ${i.mcVersion || ''}` })), value: chosen, onChange: (v) => { chosen = v; } });
    modal.append(h('h2', {}, 'Which instance?'),
      h('p', {}, `The world “${row.name}” has no place on this computer yet. Choose the instance you want to play it in.`),
      row.meta?.mc ? h('p', {}, `Saved in Minecraft ${row.meta.mc}${row.meta.loader ? ' · ' + row.meta.loader : ''}.`) : null,
      dd, h('div', { class: 'foot' }, h('button', { class: 'btn ghost', onclick: close }, 'Cancel'), h('button', { class: 'btn primary', onclick: () => { close(); then(chosen); } }, 'Continue')));
  });
}

function svConfirmPull(row, instId) {
  const inst = instById(instId) || { name: row.instName, mcVersion: row.instMc };
  const mismatch = row.meta?.mc && inst.mcVersion && row.meta.mc !== inst.mcVersion;
  const replacing = row.local;
  const body = [
    `I will download ${row.pull?.files ?? row.rfiles} ${plural(row.pull?.files ?? row.rfiles, 'file', 'files')} (${fmtBytes(row.pull?.bytes ?? row.rsize)}) into the instance “${inst.name}”.`,
    replacing ? 'The current version of this world will be replaced with the cloud version. Anything that would disappear or change is first copied to a backup in the launcher’s data folder (Settings → Cloud saves → backups folder).' : 'The world will be added to the instance. Nothing on this computer will be overwritten.',
  ];
  if (row.meta) body.push(`Last uploaded from the computer “${row.meta.device?.name || '?'}”, ${fmtWhen(Date.parse(row.meta.time))}.`);
  if (mismatch) body.push(h('div', { class: 'notice glass err' }, svg('alert'), h('p', {}, `This world was saved in Minecraft ${row.meta.mc}, but the instance “${inst.name}” is ${inst.mcVersion}. Opening a world in an older version can corrupt it.`)));
  askModal({ title: replacing ? 'Download and replace?' : 'Download the world?', body, confirm: 'Download', extra: mismatch ? 'I understand the risk and want to download anyway' : null,
    onConfirm: () => svPull(row, { instId, allowVersionMismatch: mismatch, confirmOverwrite: false }) });
}

function svConflict(row) {
  openModal((modal, close) => {
    const side = (title, lines) => h('div', { class: 'side' }, h('b', {}, title), ...lines.map((l) => h('span', {}, l)));
    const opt = (title, desc, run, cls = '') => h('button', { class: 'opt ' + cls, onclick: () => { close(); run(); } }, h('b', {}, title), h('span', {}, desc));
    modal.append(h('h2', {}, `Conflict: ${row.name}`),
      h('p', {}, 'This world was changed both on this computer and in the cloud (or it is unclear which version is newer). The launcher never merges two versions of a world automatically – choose what to keep. No option deletes data permanently.'),
      h('div', { class: 'sides' },
        side('This computer', [`${row.lfiles} ${plural(row.lfiles, 'file', 'files')} · ${fmtBytes(row.lsize)}`, `Changed: ${fmtWhen(row.lmtime)}`]),
        side('GitHub', [`${row.rfiles} ${plural(row.rfiles, 'file', 'files')} · ${fmtBytes(row.rsize)}`, row.meta ? `From the computer “${row.meta.device?.name || '?'}”` : '', row.meta ? fmtWhen(Date.parse(row.meta.time)) : ''].filter(Boolean))),
      opt('Keep both versions', `I will download the cloud version as a separate world “${row.name} (GitHub …)”. Your local one stays untouched. You then decide which one to upload.`, () => svPull(row, { copy: true }), 'rec'),
      opt('Use the cloud version', 'The local version is backed up and replaced with the GitHub version.', () => svConfirmReplace(row)),
      opt('Use the version from this computer', 'I will upload it to GitHub as a new commit. The cloud version stays in the repository history (it can be recovered).', () => askModal({ title: 'Overwrite the cloud version?', body: ['The GitHub version will be replaced with the version from this computer. The old version stays in the repository’s commit history.'], confirm: 'Upload and overwrite', onConfirm: () => svPush([row.key], [row.key]) })),
      h('div', { class: 'foot' }, h('button', { class: 'btn ghost', onclick: close }, 'Close')));
  });
}
function svConfirmReplace(row) {
  const inst = instById(row.instId) || { name: row.instName, mcVersion: row.instMc };
  const mismatch = row.meta?.mc && inst.mcVersion && row.meta.mc !== inst.mcVersion;
  askModal({ title: 'Replace the local world?', body: [`The local version of “${row.name}” will be backed up (${fmtBytes(row.lsize)}) and the GitHub version downloaded in its place.`,
    mismatch ? h('div', { class: 'notice glass err' }, svg('alert'), h('p', {}, `The world was saved in Minecraft ${row.meta.mc}, but the instance is ${inst.mcVersion}.`)) : null].filter(Boolean),
  confirm: 'Replace', danger: true, extra: mismatch ? 'I understand the risk of a version mismatch' : null,
  onConfirm: () => svPull(row, { confirmOverwrite: true, allowVersionMismatch: mismatch }) });
}

function svPushAction(row) {
  const go = () => svPush([row.key]);
  if ((row.push?.bytes || row.lsize) > BIG_BYTES) {
    askModal({ title: 'Large upload', body: [`To upload: ${fmtBytes(row.push?.bytes || row.lsize)}. GitHub limits repository sizes (a few GB is recommended) and the upload may take a while. Continue?`], confirm: 'Upload', onConfirm: go });
  } else go();
}

function svMismatch(row) {
  const inst = instById(row.instId);
  return Boolean(row.meta?.mc && (inst?.mcVersion || row.instMc) && row.meta.mc !== (inst?.mcVersion || row.instMc));
}

/** One click: what to do with this world. */
function svPlan(row) {
  const who = row.meta?.device?.name ? `“${row.meta.device.name}”` : 'the cloud';
  const when = row.meta?.time ? fmtWhen(Date.parse(row.meta.time)) : '';
  switch (row.state) {
    case 'local_only': return { dir: 'up', text: `New world – not in the cloud yet · ${fmtBytes(row.lsize)}`, label: 'Upload', run: () => svPushAction(row) };
    case 'push': return { dir: 'up', text: `${row.push.files} changed ${plural(row.push.files, 'file', 'files')} (${fmtBytes(row.push.bytes)}) to upload`, label: 'Upload', run: () => svPushAction(row) };
    case 'pull': return { dir: 'down', text: `Newer version from ${who}${when ? ', ' + when : ''} · ${row.pull.files} ${plural(row.pull.files, 'file', 'files')} (${fmtBytes(row.pull.bytes)})`, label: 'Download', run: () => svPullQuick(row) };
    case 'remote_only': return { dir: 'down', text: `Only in the cloud · ${fmtBytes(row.rsize)}${row.meta?.device?.name ? ' · from ' + who : ''}`, label: 'Download', run: () => (row.instId ? svPullQuick(row) : svInstancePicker(row, (id) => svConfirmPull(row, id))) };
    case 'conflict': return { dir: 'conflict', text: 'Changed on both computers – choose which version to keep', label: 'Resolve', run: () => svConflict(row) };
    case 'synced': return { dir: 'ok', text: `Up to date${row.lastSynced ? ' · synced ' + fmtWhen(row.lastSynced) : ''}`, label: '', run: null };
    default: return { dir: 'none', text: row.local ? `${fmtBytes(row.lsize)} · ${row.lfiles} ${plural(row.lfiles, 'file', 'files')}` : '', label: '', run: null };
  }
}
/** Download without extra questions when nothing local is lost (a backup is made anyway). Mismatched MC version → we ask. */
function svPullQuick(row) {
  if (svMismatch(row)) return svConfirmPull(row, row.instId);
  return svPull(row, { instId: row.instId });
}

function svRow(row) {
  const pl = svPlan(row);
  const icon = { up: 'arrow-up', down: 'arrow-down', conflict: 'alert', ok: 'check', none: 'cloud-sync' }[pl.dir];
  const items = [];
  if (row.instId) items.push({ icon: 'folder', label: 'Open saves folder', run: () => call('instance:folder', { id: row.instId, sub: 'saves' }).catch(() => {}) });
  if (row.local && row.remote && row.state !== 'conflict') items.push({ icon: 'cloud-up', label: 'Force upload of my version', run: () => askModal({ title: 'Overwrite the cloud version?', body: ['The GitHub version will be replaced with the version from this computer. The old one stays in the commit history.'], confirm: 'Upload and overwrite', onConfirm: () => svPush([row.key], [row.key]) }) });
  if (row.remote) items.push({ icon: 'trash', label: 'Delete from cloud…', danger: true, run: () => askModal({ title: 'Delete the world from GitHub?', body: [`“${row.name}” will disappear from the current version of the repository. Your local copy stays, and the data remains in the commit history on GitHub.`], confirm: 'Delete from cloud', danger: true, onConfirm: async () => { try { await call('sync:deleteRemote', { key: row.key }, { quiet: true }); toast('Deleted from the cloud.', 'ok'); } catch (e) { toast(e.message, 'error'); } await svRefresh(false); } }) });
  const more = items.length ? h('button', { class: 'btn icon-btn ghost', 'aria-label': 'More', title: 'More', onclick: (e) => openMenu(e.currentTarget, items) }, svg('more')) : null;
  const sub = [row.instName, row.instMc].filter(Boolean).join(' · ');
  const warn = row.bad ? 'The cloud contains files with unsafe names – download blocked.' : row.local && row.valid === false ? 'No level.dat file – this may not be a world.' : '';
  return h('div', { class: `wrow glass s-${row.state}` },
    h('div', { class: 'wdir' }, svg(icon)),
    h('div', { class: 'winfo' }, h('b', { title: row.name }, row.name), h('span', { title: sub }, sub), h('span', { class: 'what', title: pl.text }, warn || pl.text)),
    h('div', { class: 'wact' }, pl.run ? h('button', { class: 'btn small ' + (pl.dir === 'conflict' ? 'warn-btn' : 'primary'), 'data-idle': 'game', onclick: pl.run }, svg(pl.dir === 'conflict' ? 'alert' : pl.dir === 'up' ? 'arrow-up' : 'arrow-down'), pl.label) : null, more));
}

async function svPushAll(rows) {
  const keys = rows.filter((r) => r.state === 'push' || r.state === 'local_only').map((r) => r.key);
  const bytes = rows.filter((r) => keys.includes(r.key)).reduce((a, r) => a + (r.push?.bytes || r.lsize || 0), 0);
  if (bytes > BIG_BYTES) return askModal({ title: 'Large upload', body: [`To upload: ${fmtBytes(bytes)}. This may take a while. Continue?`], confirm: 'Upload', onConfirm: () => svPush(keys) });
  return svPush(keys);
}
async function svPullAll(rows) {
  const list = rows.filter((r) => (r.state === 'pull' || r.state === 'remote_only') && r.instId && !r.bad && !svMismatch(r));
  let ok = 0;
  for (const r of list) {
    try { await call('sync:pull', { key: r.key, instId: r.instId, mode: 'replace', confirmOverwrite: false, allowVersionMismatch: false }, { quiet: true }); ok++; }
    catch (e) { if (e.cancelled) { toast('Cancelled.', 'warn'); break; } toast(`“${r.name}”: ${e.message.replace(/^LOCAL_CHANGES: /, '')}`, 'error'); }
  }
  if (ok) toast(`Downloaded ${ok} ${plural(ok, 'world', 'worlds')}.`, 'ok');
  const skipped = rows.filter((r) => (r.state === 'pull' || r.state === 'remote_only') && !list.includes(r)).length;
  if (skipped) toast(`${skipped} ${plural(skipped, 'world needs', 'worlds need')} your decision (choosing an instance or a different Minecraft version).`, 'warn');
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
  const refresh = h('button', { class: 'btn', 'data-idle': 'game', onclick: () => { SV.at = Date.now(); svRefresh(true); } }, svg('refresh'), 'Refresh');
  root.append(pageHead('Saves', 'Your worlds from all instances. Upload them to a private GitHub repository and keep playing on another computer.', svConnected() ? refresh : null));

  if (!svConnected()) {
    root.append(h('div', { class: 'sync-hero glass' }, h('div', { class: 'big-ic' }, svg('cloud-up')),
      h('div', { class: 'grow' }, h('h2', {}, 'Sync is turned off'), h('p', {}, 'Add your GitHub username and token – the launcher creates a private repository for your worlds.')),
      h('button', { class: 'btn primary', onclick: () => { S.settingsTab = 'sync'; setView('settings'); } }, 'Set up')));
  } else {
    const c = S.config;
    let heroCls = '', title, text;
    if (SV.error) { heroCls = 'bad'; title = 'Could not check the cloud'; text = SV.error; }
    else if (SV.loading && !SV.status) { title = 'Checking the cloud…'; text = 'Comparing worlds with the repository.'; }
    else if (!SV.status) { title = 'Saves'; text = 'Click Refresh to compare with the cloud.'; }
    else if (!up.length && !down.length && !bad.length) { title = 'Everything is in sync'; text = 'You can safely switch to your other computer.'; }
    else { heroCls = 'attn'; title = bad.length ? 'Some worlds need a decision' : 'Sync pending'; text = 'Below you can see what will be uploaded or downloaded. Each world is synced with one click.'; }
    root.append(h('div', { class: `sync-hero glass ${heroCls}` },
      h('div', { class: 'big-ic' }, SV.loading ? h('span', { class: 'spinner', style: 'margin:0;width:26px;height:26px' }) : svg(SV.error ? 'alert' : heroCls ? 'cloud-sync' : 'check')),
      h('div', { class: 'grow' }, h('h2', {}, title), h('p', {}, text),
        h('div', { class: 'chips' }, chip(`${c.githubUser}/${c.githubRepo}`, 'accent'), chip('private ✓', 'diamond'), chip(`Computer: ${c.deviceName || 'this one'}`),
          up.length ? chip(`↑ ${up.length} to upload`, 'accent') : null, down.length ? chip(`↓ ${down.length} to download`, 'diamond') : null, bad.length ? chip(`${bad.length} ${plural(bad.length, 'conflict', 'conflicts')}`, 'warn') : null)),
      h('div', { class: 'line wrap' },
        down.length ? h('button', { class: 'btn', 'data-idle': 'game', onclick: () => svPullAll(svRows()) }, svg('arrow-down'), `Download all (${down.length})`) : null,
        up.length ? h('button', { class: 'btn primary', 'data-idle': 'game', onclick: () => svPushAll(svRows()) }, svg('arrow-up'), `Upload all (${up.length})`) : null)));
    if (S.running) root.append(h('div', { class: 'notice glass' }, svg('alert'), h('p', {}, 'The game is running – sync is blocked until you close it.')));
  }

  if (!rows.length) {
    if (!SV.loading) root.append(h('div', { class: 'empty glass' }, h('div', { class: 'gem' }, svg('cloud-up')), h('h2', {}, 'No worlds yet'), h('p', {}, 'Play in any instance – the world will show up here and can then be synced.')));
    return root;
  }
  const order = { conflict: 0, pull: 1, remote_only: 1, push: 2, local_only: 2, unknown: 3, synced: 4 };
  const groups = new Map();
  for (const r of rows) { const k = r.instName || '—'; if (!groups.has(k)) groups.set(k, []); groups.get(k).push(r); }
  for (const [name, list] of groups) {
    root.append(h('h2', { class: 'sv-group' }, name, h('small', {}, ` · ${list.length} ${plural(list.length, 'world', 'worlds')}`)),
      h('div', { class: 'wlist' }, ...list.sort((a, b) => (order[a.state] - order[b.state]) || ((b.lmtime || 0) - (a.lmtime || 0))).map(svRow)));
  }
  return root;
}

// ---- "Sign in with GitHub" (OAuth device flow)
function openGithubSignIn({ repo, device, onDone }) {
  call('sync:authStart', {}, { quiet: true }).then((st) => {
    openModal((m, close) => {
      let stopped = false, timer = 0, interval = st.interval;
      const deadline = Date.now() + st.expiresIn * 1000;
      const code = h('div', { class: 'gh-code', 'aria-label': 'Sign-in code' }, st.userCode);
      const status = h('p', { class: 'gh-status' }, h('i', { class: 'spin' }), h('span', {}, 'Waiting for you to approve the launcher on GitHub…'));
      const msg = h('div', { class: 'sv-msg' });
      const left = h('span', { class: 'hint' });
      const setStatus = (t, ok) => status.replaceChildren(ok ? svg('check') : h('i', { class: 'spin' }), h('span', {}, t));
      const copy = async () => { try { await navigator.clipboard.writeText(st.userCode); toast('Code copied.', 'ok'); } catch { /* clipboard not available */ } };
      const openGh = () => { copy(); api.invoke('shell:external', { url: st.verificationUri }); };
      const end = () => { stopped = true; clearTimeout(timer); };
      const cancel = h('button', { class: 'btn ghost', onclick: () => { end(); close(); } }, 'Cancel');
      const fail = (t) => {
        end(); status.replaceChildren(svg('alert'), h('span', {}, t));
        cancel.textContent = 'Close';
        msg.replaceChildren(h('button', { class: 'btn', onclick: () => { close(); openGithubSignIn({ repo, device, onDone }); } }, svg('refresh'), 'Try again'));
      };
      const connect = async (makePrivate) => {
        msg.replaceChildren();
        setStatus('Signed in. Checking the repository…');
        try {
          const r = await call('sync:connect', { user: S.config.githubUser, repo, token: '', deviceName: device, makePrivate }, { quiet: true });
          S.config = r.config; SV.status = null; SV.started = false;
          toast(r.result.created ? 'Connected – I created a private repository.' : 'Connected to the repository (private ✓).', 'ok');
          close(); onDone && onDone();
        } catch (e) {
          setStatus('Signed in, but the repository could not be set up.', false);
          status.replaceChildren(svg('alert'), h('span', {}, 'Signed in, but the repository could not be set up.'));
          const pub = /^PUBLIC_REPO:/.test(e.message);
          msg.replaceChildren(h('div', { class: 'notice glass err' }, svg('alert'), h('p', {}, e.message.replace(/^PUBLIC_REPO: /, ''))),
            pub ? h('button', { class: 'btn', onclick: () => connect(true) }, 'Make private') : null);
          cancel.textContent = 'Close';
        }
      };
      const tick = async () => {
        if (stopped) return;
        if (!m.isConnected) { end(); return; } // the dialog was closed (Esc, click outside)
        const sec = Math.max(0, Math.round((deadline - Date.now()) / 1000));
        left.textContent = `The code is valid for ${Math.floor(sec / 60)}:${String(sec % 60).padStart(2, '0')}`;
        if (sec <= 0) { fail('The code expired. Start again.'); return; }
        try {
          const r = await call('sync:authPoll', { deviceCode: st.deviceCode }, { quiet: true });
          if (stopped || !m.isConnected) return;
          if (r.status === 'ok') { end(); S.config = r.config; renderRail(); await connect(false); return; }
          if (r.status === 'slow_down') interval = r.interval || interval + 5;
          else if (r.status === 'expired') { fail('The code expired. Start again.'); return; }
          else if (r.status === 'denied') { fail('Sign-in was cancelled on GitHub.'); return; }
        } catch (e) { fail(e.message); return; }
        timer = setTimeout(tick, interval * 1000);
      };
      m.append(h('h2', {}, 'Sign in with GitHub'),
        h('ol', { class: 'steps' },
          h('li', {}, 'Click “Open GitHub” – the code below is copied for you.'),
          h('li', {}, 'Paste the code on the GitHub page and approve “Glass Launcher”.'),
          h('li', {}, 'Come back here – the launcher continues by itself.')),
        code, status, msg,
        h('div', { class: 'foot' }, left, h('span', { class: 'grow' }),
          h('button', { class: 'btn', onclick: copy }, svg('copy'), 'Copy code'),
          h('button', { class: 'btn primary', onclick: openGh }, svg('external'), 'Open GitHub'), cancel));
      timer = setTimeout(tick, interval * 1000);
    });
  }).catch((e) => toast(e.message, 'error'));
}

function githubPanel() {
  const cfg = S.config;
  // without a configured sign-in app (or when a manually pasted token is in use) the token form is shown
  if (!cfg.githubSignInAvailable || (cfg.githubConnected && !cfg.githubOauth)) return githubPanelPat();
  const connected = cfg.githubConnected && cfg.githubRepo;
  const repo = h('input', { class: 'field', value: cfg.githubRepo || 'glass-launcher-saves', placeholder: 'Repository name', spellcheck: 'false', 'aria-label': 'Repository' });
  const device = h('input', { class: 'field', value: cfg.deviceName || '', placeholder: 'Name of this computer, e.g. Home-PC', maxlength: 40, 'aria-label': 'Computer name' });
  const msg = h('div', { class: 'sv-msg' });
  const save = h('button', { class: 'btn primary', onclick: async (makePrivate) => {
    msg.replaceChildren(); save.disabled = true;
    try {
      const r = await call('sync:connect', { user: cfg.githubUser, repo: repo.value, token: '', deviceName: device.value, makePrivate: makePrivate === true }, { quiet: true });
      S.config = r.config; SV.status = null; SV.started = false; toast('Saved. The repository is private ✓.', 'ok'); renderRail(); renderView();
    } catch (e) {
      save.disabled = false;
      const pub = /^PUBLIC_REPO:/.test(e.message);
      msg.replaceChildren(h('div', { class: 'notice glass err' }, svg('alert'), h('p', {}, e.message.replace(/^PUBLIC_REPO: /, '')), pub ? h('button', { class: 'btn', onclick: () => save.onclick(true) }, 'Make private') : null));
    }
  } }, 'Save and check');
  const signIn = h('button', { class: 'btn primary big', onclick: () => openGithubSignIn({ repo: repo.value.trim() || 'glass-launcher-saves', device: device.value, onDone: () => { renderRail(); renderView(); } }) }, svg('cloud-up'), 'Sign in with GitHub');
  return h('section', { class: 'panel glass' },
    h('h2', {}, 'Save sync (GitHub)'),
    h('p', { class: 'desc' }, 'Worlds go to a PRIVATE repository on your account – the launcher creates it for you. Nothing to copy or paste: you just approve the launcher on GitHub. The launcher refuses to work with a public repository.'),
    connected ? h('div', { class: 'chips' }, chip('Signed in with GitHub', 'diamond'), chip(`${cfg.githubUser}/${cfg.githubRepo}`, 'accent')) : null,
    h('div', {}, h('label', { class: 'lbl' }, connected ? 'Repository' : 'Repository (created as private if it does not exist)'), repo),
    h('div', {}, h('label', { class: 'lbl' }, 'Name of this computer (shown next to cloud versions)'), device),
    msg,
    connected
      ? h('div', { class: 'line wrap' }, save,
        h('button', { class: 'btn', onclick: async () => { try { S.config = await call('sync:disconnect'); SV.status = null; toast('Signed out. The launcher no longer has access; worlds and the repository are unchanged.', 'ok'); renderRail(); renderView(); } catch { /* error already shown */ } } }, 'Sign out'),
        h('button', { class: 'btn', onclick: () => call('sync:openBackups').catch(() => {}) }, svg('folder'), 'Backups folder'),
        h('button', { class: 'btn ghost', title: 'To revoke the launcher completely, remove it from “Authorized OAuth Apps” on GitHub', onclick: () => api.invoke('shell:external', { url: 'https://github.com/settings/applications' }) }, svg('external'), 'Manage access on GitHub'))
      : h('div', { class: 'line wrap' }, signIn, h('button', { class: 'btn', onclick: () => call('sync:openBackups').catch(() => {}) }, svg('folder'), 'Backups folder')),
    connected ? null : h('details', { class: 'help' }, h('summary', {}, 'Use a personal access token instead'),
      h('p', { class: 'hint' }, 'For advanced users who prefer a token limited to a single repository.'),
      h('div', { style: 'margin-top:10px' }, h('button', { class: 'btn small', onclick: () => { S.config = { ...S.config, githubSignInAvailable: false }; renderView(); } }, 'Show the token form'))));
}

function githubPanelPat() {
  const cfg = S.config;
  const user = h('input', { class: 'field', value: cfg.githubUser || '', placeholder: 'GitHub username', spellcheck: 'false', autocomplete: 'off', 'aria-label': 'GitHub user' });
  const repo = h('input', { class: 'field', value: cfg.githubRepo || 'glass-launcher-saves', placeholder: 'Repository name', spellcheck: 'false', 'aria-label': 'Repository' });
  const token = h('input', { class: 'field', type: 'password', placeholder: cfg.githubConnected ? '•••••••• saved (empty = unchanged)' : 'Paste token (PAT)', spellcheck: 'false', autocomplete: 'off', 'aria-label': 'GitHub token' });
  const device = h('input', { class: 'field', value: cfg.deviceName || '', placeholder: 'Name of this computer, e.g. Home-PC', maxlength: 40, 'aria-label': 'Computer name' });
  const msg = h('div', { class: 'sv-msg' });
  const doConnect = async (makePrivate) => {
    msg.replaceChildren();
    btn.disabled = true; btn.textContent = 'Connecting…';
    try {
      const r = await call('sync:connect', { user: user.value, repo: repo.value, token: token.value, deviceName: device.value, makePrivate }, { quiet: true });
      S.config = r.config; SV.status = null; SV.started = false;
      toast(r.result.created ? 'Connected – I created a private repository.' : 'Connected to the repository (private ✓).', 'ok');
      renderRail(); renderView();
    } catch (e) {
      btn.disabled = false; btn.textContent = cfg.githubConnected ? 'Save and check' : 'Connect';
      const pub = /^PUBLIC_REPO:/.test(e.message);
      msg.replaceChildren(h('div', { class: 'notice glass err' }, svg('alert'), h('p', {}, e.message.replace(/^PUBLIC_REPO: /, '')),
        pub ? h('button', { class: 'btn', onclick: () => doConnect(true) }, 'Make private') : null));
    }
  };
  const btn = h('button', { class: 'btn primary', onclick: () => doConnect(false) }, cfg.githubConnected ? 'Save and check' : 'Connect');
  return h('section', { class: 'panel glass' },
    h('h2', {}, 'Save sync (GitHub)'),
    h('p', { class: 'desc' }, 'Worlds go to a PRIVATE repository on your account. The launcher refuses to work with a public repository. All traffic goes through Chromium (WebView2), and the token is stored only in the launcher folder' + ' (encrypted with your Windows account).'),
    cfg.githubConnected ? h('div', { class: 'chips' }, chip('Connected', 'diamond'), chip(`${cfg.githubUser}/${cfg.githubRepo}`, 'accent')) : null,
    h('div', {}, h('label', { class: 'lbl' }, 'User'), user),
    h('div', {}, h('label', { class: 'lbl' }, 'Repository (created as private if it does not exist)'), repo),
    h('div', {}, h('label', { class: 'lbl' }, 'Access token (PAT)'), token),
    h('div', {}, h('label', { class: 'lbl' }, 'Name of this computer (shown next to cloud versions)'), device),
    msg,
    h('div', { class: 'line wrap' }, btn,
      cfg.githubConnected ? h('button', { class: 'btn', onclick: async () => { try { S.config = await call('sync:disconnect'); SV.status = null; toast('Disconnected. The token was removed from the launcher; worlds and the repository are unchanged.', 'ok'); renderRail(); renderView(); } catch {} } }, 'Disconnect and remove token') : null,
      h('button', { class: 'btn', onclick: () => call('sync:openBackups').catch(() => {}) }, svg('folder'), 'Backups folder')),
    h('details', { class: 'help' }, h('summary', {}, 'How do I get a token?'),
      h('ol', { class: 'steps' },
        h('li', {}, 'GitHub → Settings → Developer settings → Personal access tokens → Fine-grained tokens → Generate new token.'),
        h('li', {}, 'Repository access: “All repositories” (the launcher creates the repo itself) or “Only select repositories” – then first create an empty PRIVATE repository and select it.'),
        h('li', {}, 'Permissions → Repository: Administration = Read and write, Contents = Read and write. (Classic token: the “repo” scope.)'),
        h('li', {}, 'Paste the token above and click “Connect”. On your other computer do the same with the same user and repository.')),
      h('div', { style: 'margin-top:12px' }, h('button', { class: 'btn small', onclick: () => api.invoke('shell:external', { url: 'https://github.com/settings/personal-access-tokens/new' }) }, svg('external'), 'Create a token on GitHub'))));
}

// ---------------------------------------------------------------- view: settings
function viewSettings() {
  const cfg = S.config;
  const acc = cfg.account || { type: 'offline', name: 'Player' };
  const isMs = acc.type === 'microsoft';
  const tabs = [
    { id: 'account', label: 'Account', icon: 'user' }, { id: 'game', label: 'Game', icon: 'cube' }, { id: 'sync', label: 'Cloud saves', icon: 'cloud-up' },
    { id: 'sources', label: 'Pack sources', icon: 'download' }, { id: 'data', label: 'Data and diagnostics', icon: 'folder' },
  ];
  const cur = tabs.some((t) => t.id === S.settingsTab) ? S.settingsTab : 'account';
  const row = (title, desc, control) => h('div', { class: 'srow' }, h('div', {}, h('b', {}, title), desc ? h('p', {}, desc) : null), control);

  const panes = {
    account: () => [
      h('section', { class: 'panel glass' }, h('h2', {}, 'Microsoft account'),
        h('p', { class: 'desc' }, 'Needed to play on online servers. For single-player an offline nick is enough.'),
        h('div', { class: 'srow' }, h('div', { class: 'line' }, avatarEl(cfg.msProfile?.name || acc.name, 44), h('div', { class: 'grow' }, h('b', {}, cfg.msProfile ? cfg.msProfile.name : 'Not signed in'), h('p', {}, cfg.msProfile ? (isMs ? 'Active account' : 'Signed in, an offline nick is active') : 'Offline mode'))),
          cfg.msProfile
            ? h('button', { class: 'btn', onclick: async () => { try { S.config = await call('auth:logout'); renderRail(); renderView(); } catch {} } }, 'Sign out')
            : h('button', { class: 'btn primary', onclick: async () => { try { const r = await call('auth:microsoft'); S.config = r.config; toast(`Signed in as ${r.name}.`, 'ok'); renderRail(); renderView(); } catch {} } }, 'Sign in with Microsoft'))),
      h('section', { class: 'panel glass' }, h('h2', {}, 'Offline nicks'),
        h('p', { class: 'desc' }, 'Save several nicks and switch between them with one click. The menu under the avatar in the left rail works the same way.'),
        accountBody(() => renderView(), false)),
    ],
    game: () => {
      const max = Math.max(2048, Math.min(S.totalRam, 32768));
      const rc = rangeControl({ min: 1024, max, step: 512, value: Math.min(cfg.ram || 4096, max), format: fmtGb, onInput: (v) => saveConfig({ ram: v }) });
      const args = h('input', { class: 'field', value: cfg.javaArgs || '', placeholder: 'Default: -XX:+UseG1GC …', spellcheck: 'false', 'aria-label': 'Java arguments' });
      args.addEventListener('input', () => saveConfig({ javaArgs: args.value }));
      return [h('section', { class: 'panel glass' }, h('h2', {}, 'Performance'),
        h('div', { class: 'rangebox' }, h('div', { class: 'val' }, h('span', {}, 'Default RAM'), rc.out), rc.input,
          h('p', { class: 'desc', style: 'margin:0' }, `You have ${fmtGb(S.totalRam)} of memory. Larger modpacks usually need 6–8 GB. Each instance can be set separately.`)),
        h('div', {}, h('label', { class: 'lbl' }, 'Additional Java arguments'), args)),
      h('section', { class: 'panel glass' }, h('h2', {}, 'JVM flags'),
        h('p', { class: 'desc' }, 'The optimized set (G1GC) reduces stutter in heavily modded games. If a particular Java does not like it, switch to basic. Your own arguments above take precedence.'),
        segmented([{ value: 'tuned', label: 'Optimized (recommended)' }, { value: 'basic', label: 'Basic' }], cfg.jvmProfile || 'tuned', async (v) => { try { S.config = await call('config:set', { jvmProfile: v }); renderView(); } catch { /* error already shown */ } })),
      h('section', { class: 'panel glass' }, h('h2', {}, 'Behavior'),
        row('Minimize the launcher when the game starts', 'The window comes back by itself when you close Minecraft.', toggle(cfg.minimizeOnPlay !== false, (v) => saveConfig({ minimizeOnPlay: v }), 'Minimize the launcher when the game starts')),
        row('Interface language', 'Technical messages from the backend and project descriptions may stay in their original language.', segmented([{ value: 'pl', label: 'Polski' }, { value: 'en', label: 'English' }], cfg.lang || defaultLang(), async (v) => { try { S.config = await call('config:set', { lang: v }); window.I18N && window.I18N.set(v); renderRail(); renderView(); } catch { /* error already shown */ } })))];
    },
    sync: () => [githubPanel()],
    sources: () => {
      const key = h('input', { class: 'field', type: 'password', value: cfg.curseforgeApiKey || '', placeholder: 'Paste API key', spellcheck: 'false', autocomplete: 'off', 'aria-label': 'CurseForge API key' });
      const eye = h('button', { class: 'btn icon-btn', type: 'button', 'aria-label': 'Show or hide key', onclick: () => { key.type = key.type === 'password' ? 'text' : 'password'; } }, svg('eye'));
      return [
        h('section', { class: 'panel glass' }, h('h2', {}, 'Modrinth'), h('p', { class: 'desc' }, 'Works right away, with no key and no setup.'), h('div', {}, chip('Ready', 'diamond'))),
        h('section', { class: 'panel glass' }, h('h2', {}, 'CurseForge'),
          h('p', { class: 'desc' }, 'Only needed for browsing CurseForge. The key is free and is stored only in the launcher folder.'),
          h('div', { class: 'line' }, h('div', { class: 'grow' }, key), eye),
          h('div', { class: 'line wrap' },
            h('button', { class: 'btn primary', onclick: async () => { try { S.config = await call('config:set', { curseforgeApiKey: key.value }); toast('Key saved.', 'ok'); renderRail(); } catch {} } }, 'Save key'),
            h('button', { class: 'btn', onclick: () => api.invoke('shell:external', { url: 'https://console.curseforge.com/' }) }, svg('external'), 'Open the CurseForge console')),
          h('details', { class: 'help' }, h('summary', {}, 'How do I get a key?'),
            h('ol', { class: 'steps' }, h('li', {}, 'Sign in at console.curseforge.com.'), h('li', {}, 'In the menu choose “API keys”.'), h('li', {}, 'Copy the key and paste it above.'))))];
    },
    data: () => {
      const sizes = h('div', { class: 'sizes' }, h('span', { class: 'chip' }, h('span', { class: 'spinner', style: 'width:12px;height:12px;margin:0' }), 'Calculating size…'));
      api.invoke('storage:size').then((r) => {
        if (!r.ok || S.view !== 'settings') return;
        const d = r.data;
        sizes.replaceChildren(chip(`Total ${fmtBytes(d.total)}`, 'accent'), chip(`Instances ${fmtBytes(d.instances)}`), chip(`Minecraft ${fmtBytes(d.minecraft)}`), chip(`Java ${fmtBytes(d.runtime)}`));
      });
      const diagBtn = h('button', { class: 'btn primary', onclick: async () => {
        diagBtn.disabled = true; diagBtn.textContent = 'Testing…';
        setView('console');
        try { const r = await call('net:diagnose'); toast(r.failed ? `Test finished: failed attempts: ${r.failed}. Details in the Console.` : 'All connections work.', r.failed ? 'warn' : 'ok'); } catch { /* toast already shown */ }
      } }, 'Connection test');
      return [
        h('section', { class: 'panel glass' }, h('h2', {}, 'Launcher data'),
          h('p', { class: 'desc' }, 'Everything – Java, Minecraft, mods and worlds – lives in a single folder next to the launcher. To move it to another computer or a USB stick, copy the whole folder.'),
          h('div', { class: 'path' }, S.paths.data || ''), sizes,
          h('div', {}, h('button', { class: 'btn', onclick: () => call('shell:openData').catch(() => {}) }, svg('folder'), 'Open data folder'))),
        h('section', { class: 'panel glass' }, h('h2', {}, 'Launcher location'),
          h('p', { class: 'desc' }, 'The folder with the launcher and all your data (Java, Minecraft, instances, worlds). You can move it to another disk or folder – everything is copied and verified first.'),
          (() => { const path = h('div', { class: 'path' }, S.paths.root || S.paths.data || ''); const b = h('button', { class: 'btn', onclick: () => moveLauncher(b) }, svg('folder'), 'Change location…');
            call('location:get', {}, { quiet: true }).then((l) => { path.textContent = l.dir; }).catch(() => {});
            return h('div', { class: 'line wrap' }, path, b); })()),
        h('section', { class: 'panel glass' }, h('h2', {}, 'About'),
          h('p', { class: 'desc' }, `Glass Launcher ${S.version || ''}. Updating replaces only the program files – the data/ folder is left untouched.`),
          (() => { const out = h('span', { class: 'desc', style: 'margin:0' }); const b = h('button', { class: 'btn', onclick: () => checkUpdateNow(b, out) }, 'Check for updates'); return h('div', { class: 'line wrap' }, b, out); })(),
          row('Check for updates on startup', 'One request to GitHub after startup. Nothing is installed without your consent.', toggle(cfg.checkUpdates !== false, (v) => saveConfig({ checkUpdates: v }), 'Check for updates')),
          h('div', {}, h('button', { class: 'btn ghost', onclick: () => api.invoke('shell:external', { url: REPO_URL }) }, svg('external'), 'Source code on GitHub'))),
        h('section', { class: 'panel glass' }, h('h2', {}, 'Diagnostics'),
          h('p', { class: 'desc' }, 'When searching or downloading does not work, run the network test – it describes in the Console what exactly fails.'),
          h('div', { class: 'line wrap' }, diagBtn, h('button', { class: 'btn', onclick: () => call('shell:openLogs').catch(() => {}) }, svg('folder'), 'Logs folder')),
          row('Verbose logging in the Console', 'Shows every network request. It always goes to the log file.', toggle(Boolean(cfg.verboseLog), (v) => saveConfig({ verboseLog: v }), 'Verbose logging')))];
    },
  };
  const nav = h('nav', { class: 'set-nav', 'aria-label': 'Settings sections' }, tabs.map((t) => h('button', { class: cur === t.id ? 'active' : '', onclick: () => { S.settingsTab = t.id; renderView(); } }, svg(t.icon), t.label)));
  return h('div', {}, pageHead('Settings'), h('div', { class: 'set-layout' }, nav, h('div', { class: 'set-pane fade-swap' }, ...panes[cur]())));
}

// ---------------------------------------------------------------- task bar
let tb = null; // {mode, els}
const PHASES = [
  { test: /^Preparing:/, steps: [['Java', 0, .075], ['Loader', .075, .28], ['Minecraft files', .28, .75], ['Mods', .75, .94], ['Signing in', .94, 1]] },
  { test: /^Verifying files/, steps: [['Java', 0, .08], ['Loader', .08, .3], ['Minecraft files', .3, .8], ['Mods', .8, 1]] },
  { test: /^Installing:/, steps: [['Downloading the pack', 0, .075], ['Java and Minecraft', .075, .6], ['Mods', .6, .95], ['Configuration', .95, 1]] },
  { test: /^Uploading saves/, steps: [['Scanning', 0, .1], ['Uploading files', .1, .8], ['Commit', .8, 1]] },
  { test: /^Downloading save/, steps: [['Connecting', 0, .05], ['Downloading files', .05, .9], ['Saving', .9, 1]] },
  { test: /^Checking saves/, steps: [['Connecting to GitHub', 0, .1], ['Comparing worlds', .1, 1]] },
];
const fmtSpeed = (bps) => (bps >= 1048576 ? (bps / 1048576).toLocaleString(LOC(), { maximumFractionDigits: 1, minimumFractionDigits: 1 }) + ' MB/s' : Math.max(1, Math.round(bps / 1024)).toLocaleString(LOC()) + ' KB/s');
const fmtElapsed = (ms) => { const s = Math.floor(ms / 1000); return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`; };

/** Progress card: title, current step name, detail from the backend, step segments, bar and elapsed time. */
function taskCard(withTitle = true) {
  const title = h('span', { class: 't-title' });
  const cancel = h('button', { class: 'btn small', onclick: () => api.invoke('task:cancel') }, 'Cancel');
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
    metaR.textContent = 'Time: ' + fmtElapsed(Date.now() - t0) + dl + (last.downloaded > 1048576 ? ` · downloaded ${fmtBytes(last.downloaded)}` : '');
    metaR.classList.toggle('dl', last.speed > 0);
  };
  const api_ = {
    el,
    stop() { clearInterval(ticker); },
    setQueue(q) {
      queueBox.hidden = !q.length || !withTitle;
      if (queueBox.hidden) return;
      queueBox.replaceChildren(h('b', {}, `Queued (${q.length})`), ...q.map((x) => h('div', { class: 'q-item' }, h('span', { title: x.title }, x.title), h('button', { class: 'btn icon-btn ghost', 'aria-label': 'Remove from queue: ' + x.title, title: 'Remove from queue', onclick: () => api.invoke('queue:cancel', { id: x.id }) }, svg('x')))));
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
        metaL.textContent = `Step ${idx + 1} of ${ph.length}`;
      } else {
        steps.replaceChildren(); names.replaceChildren();
        phaseB.textContent = t.label || 'Working…'; phaseS.textContent = '';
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
    if (mode === 'task') {
      tcard = taskCard(); el.append(tcard.el);
      const tg = h('button', { class: 't-toggle', 'aria-label': 'Show details', title: 'Details', 'aria-expanded': String(!taskCompact()), onclick: () => { const c = !taskCompact(); try { localStorage.setItem('taskCompact', c ? '1' : '0'); } catch { /* none */ } applyTaskCompact(); } }, svg('chevron'));
      el.append(tg);
    }
    else {
      const inst = instById(S.running);
      el.append(h('div', { class: 't-row' },
        h('span', { class: 't-title grow', style: 'flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap' }, h('span', { class: 'dot' }), `Game running: ${inst ? inst.name : S.running}`),
        h('button', { class: 'btn small', onclick: () => setView('game') }, svg('gamepad'), 'Show'),
        h('button', { class: 'btn danger small', onclick: () => call('instance:stop').catch(() => {}) }, svg('stop'), 'Stop game')));
    }
  }
  if (mode === 'task' && tcard) { tcard.update(S.task); tcard.setQueue(S.queue || []); }
  applyTaskCompact();
}
const taskCompact = () => { try { return localStorage.getItem('taskCompact') !== '0'; } catch { return true; } };
function applyTaskCompact() {
  const el = $('#taskbar'); if (!el) return;
  const c = taskCompact();
  el.classList.toggle('compact', c);
  const tg = el.querySelector('.t-toggle'); if (tg) { tg.setAttribute('aria-expanded', String(!c)); tg.title = c ? 'Show details' : 'Hide details'; tg.setAttribute('aria-label', tg.title); }
  requestAnimationFrame(() => document.documentElement.style.setProperty('--dock-h', el.classList.contains('hidden') ? '0px' : (el.offsetHeight + 12) + 'px'));
}

// ---------------------------------------------------------------- view: game
function viewGame() {
  const id = S.running || S.launching;
  const inst = instById(id);
  if (!inst) { queueMicrotask(() => setView('library')); return h('div'); }
  const acc = S.config.account || { name: 'Player' };
  const pill = h('div', { class: 'status-pill' }), timeEl = h('div', { class: 'timer' }), timeSub = h('small');
  const stepper = h('div', { class: 'stepper' }), logBox = h('div', { class: 'mini-log' }), taskHolder = h('div');
  let logStuck = true; // follow the newest line until the player scrolls up
  logBox.addEventListener('scroll', () => { logStuck = logBox.scrollHeight - logBox.scrollTop - logBox.clientHeight < 40; });
  const card = taskCard(false);
  taskHolder.append(card.el);
  const stop = h('button', { class: 'btn danger big' }, svg('stop'), 'Stop game');
  stop.addEventListener('click', () => (S.running ? call('instance:stop').catch(() => {}) : api.invoke('task:cancel')));
  const hero = h('section', { class: 'game-hero glass', style: `--h:${hueOf(inst.id)}` },
    logoEl(inst.logo, inst.name),
    h('div', { class: 'grow' }, pill, h('h1', { title: inst.name }, inst.name),
      h('div', { class: 'game-meta' }, chip(inst.mcVersion, 'accent'), chip(loaderLabel(inst), inst.loader ? 'diamond' : ''), h('span', { class: 'player-chip' }, avatarEl(acc.name, 24), h('span', {}, acc.name || 'Player')))),
    h('div', { class: 'game-side' }, h('div', { class: 'game-time' }, timeEl, timeSub), h('div', { class: 'game-actions' }, stop,
      h('button', { class: 'btn', onclick: () => setView('console') }, svg('console'), 'Full console'),
      h('button', { class: 'btn', onclick: () => call('instance:folder', { id: inst.id }).catch(() => {}) }, svg('folder'), 'Game folder'))));
  let shown = -1;
  const paint = () => {
    const running = Boolean(S.running);
    const stage = S.task ? 0 : !running ? 1 : S.gameReady ? 3 : 2;
    pill.className = 'status-pill' + (stage === 3 ? ' ok' : '');
    pill.replaceChildren(h('i'), stage === 3 ? 'You are in the game' : stage === 2 ? 'Minecraft is loading…' : stage === 1 ? 'Starting Java…' : 'Checking and preparing files…');
    timeEl.textContent = running ? fmtElapsed(Date.now() - (S.gameSince || Date.now())) : 'Start';
    timeSub.textContent = running ? 'time since launch' : 'preparing the game';
    const defs = [
      ['File check', stage > 0 ? 'Java, Minecraft, loader and mods are fine' : (S.task?.label || 'Verifying…')],
      ['Starting Java', stage > 1 ? 'Game process started' : stage === 1 ? 'The game window will appear shortly' : ''],
      ['Loading Minecraft', stage === 2 ? 'Loading mods and resources – with large modpacks this can take several minutes' : stage > 2 ? 'Resources and mods loaded' : ''],
      ['Game running', stage === 3 ? 'Have fun! The Minecraft window is open' : 'Waiting for the Minecraft window'],
    ];
    stepper.replaceChildren(...defs.map((d, n) => h('div', { class: 'step' + (n < stage || stage === 3 && n === 3 ? ' done' : n === stage ? ' active' : '') },
      h('span', { class: 'dot-s' }, n < stage || (stage === 3 && n === 3) ? svg('check') : null), h('div', { class: 'grow' }, h('span', {}, d[0]), d[1] ? h('small', {}, d[1]) : null))));
    taskHolder.hidden = !S.task;
    if (S.task) card.update(S.task);
    if (S.gameLines.length !== shown) {
      shown = S.gameLines.length;
      logBox.replaceChildren(...(S.gameLines.length ? S.gameLines.slice(-60).map((l) => h('div', { class: /ERROR|Exception/.test(l) ? 'ln-err' : /WARN/.test(l) ? 'ln-warn' : '' }, l)) : [h('div', { class: 'dim' }, 'Game output will appear here as soon as it starts.')]));
      if (logStuck) { logBox.scrollTop = logBox.scrollHeight; requestAnimationFrame(() => { if (logStuck) logBox.scrollTop = logBox.scrollHeight; }); }
    }
    stop.hidden = !(S.running || S.task);
    stop.lastChild.textContent = S.running ? 'Stop game' : 'Cancel launch';
  };
  G.paint = paint; G.timer = setInterval(paint, 1000);
  const root = h('div', {}, pageHead('Game', null), hero,
    h('div', { class: 'game-grid' },
      h('section', { class: 'game-card glass' }, h('h2', {}, 'What is happening'), taskHolder, stepper),
      h('section', { class: 'game-card glass' }, h('h2', {}, 'Game output'), logBox)),
    svConnected() ? h('div', { class: 'tip glass' }, svg('cloud-sync'), h('p', {}, 'When you finish playing, open “Saves” and upload your worlds to the cloud so you can continue on another computer.')) : null);
  paint();
  return root;
}

// ---------------------------------------------------------------- start
// ================================================================ features added in 2.4
const fmtPlay = (sec) => {
  sec = Math.round(sec || 0);
  if (sec < 60) return sec ? 'less than a minute' : '0 min';
  const m = Math.floor(sec / 60), hh = Math.floor(m / 60);
  return hh ? `${hh} h ${m % 60} min` : `${m} min`;
};
const spinner = (text) => h('div', { class: 'wait' }, h('i', { class: 'spin' }), h('span', {}, text));

// ---- modpack update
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
    h('div', { class: 'grow' }, h('b', {}, 'A new modpack version is available'),
      h('p', {}, `${info.current || 'Current version'} → ${info.latest.name}. You will see what changes before we touch anything – and a snapshot is taken before updating so you can roll back.`)),
    h('button', { class: 'btn primary', 'data-idle': 'game', onclick: () => openPackUpdate(inst) }, 'See changes'));
}

function diffList(title, items, kind) {
  if (!items.length) return null;
  const MAX = 8;
  const box = h('details', { class: 'diff ' + kind, open: kind !== 'unchanged' && items.length <= 12 }, h('summary', {}, h('b', {}, title), h('i', {}, String(items.length))),
    h('div', { class: 'diff-list' }, items.slice(0, 60).map((x, i) => h('div', { class: 'diff-row', style: i >= MAX ? '' : '' },
      h('span', { class: 'dn', title: x.name }, x.name),
      x.from && x.to ? h('span', { class: 'dv' }, `${x.from} → ${x.to}`) : h('span', { class: 'dv' }, x.to || x.from || '')))),
    items.length > 60 ? h('p', { class: 'hint' }, `…and ${items.length - 60} more`) : null);
  return box;
}

async function openPackUpdate(inst) {
  const info = (await checkPackUpdate(inst, true)) || (S.packUpd[inst.id] && S.packUpd[inst.id].info);
  if (!info || !info.supported) { toast('This instance does not come from a modpack that can be updated.', 'warn'); return; }
  let versionId = (info.latest && info.latest.id) || '';
  let overwrite = false;
  openModal((m, close) => {
    m.classList.add('wide');
    const body = h('div', { class: 'upd-body' });
    const foot = h('div', { class: 'foot' });
    const paintChoose = () => {
      const items = info.versions.map((v) => ({ value: v.id, label: v.name + (v.id === info.currentId ? ' (current)' : ''), sub: [v.release !== 'Release' ? v.release : '', fmtDate(v.date)].filter(Boolean).join(' · ') }));
      body.replaceChildren(
        h('p', {}, `Current version: `, h('b', {}, info.current || '—')),
        h('div', {}, h('label', { class: 'lbl' }, 'Update to'), dropdown({ items, value: versionId, onChange: (v) => { versionId = v; paintChoose(); } })),
        h('p', { class: 'hint' }, 'We first show the list of changes – nothing is changed until you confirm.'));
      foot.replaceChildren(h('button', { class: 'btn ghost', onclick: close }, 'Cancel'),
        h('button', { class: 'btn primary', disabled: !versionId || versionId === info.currentId, onclick: preview }, 'Check changes'));
    };
    const preview = async () => {
      body.replaceChildren(spinner('Downloading the new modpack version and comparing mods…'));
      foot.replaceChildren(h('button', { class: 'btn ghost', onclick: () => { call('task:cancel').catch(() => {}); close(); } }, 'Cancel'));
      let d;
      try { d = await call('update:pack', { id: inst.id, versionId, apply: false }); } catch { close(); return; }
      const mcChange = d.mcFrom !== d.mcTo;
      const ldChange = d.loaderFrom !== d.loaderTo;
      body.replaceChildren(
        h('div', { class: 'diff-sum' },
          h('div', { class: 'ds add' }, h('b', {}, String(d.added.length)), h('span', {}, 'new')),
          h('div', { class: 'ds upd' }, h('b', {}, String(d.updated.length)), h('span', {}, 'updated')),
          h('div', { class: 'ds rem' }, h('b', {}, String(d.removed.length)), h('span', {}, 'removed')),
          h('div', { class: 'ds keep' }, h('b', {}, String(d.keptUser)), h('span', {}, 'yours kept'))),
        (mcChange || ldChange) ? h('div', { class: 'notice glass' }, svg('alert'), h('p', {}, `This version changes ${mcChange ? `Minecraft (${d.mcFrom} → ${d.mcTo})` : ''}${mcChange && ldChange ? ' and ' : ''}${ldChange ? `the loader (${d.loaderFrom || 'none'} → ${d.loaderTo || 'none'})` : ''}. Worlds saved in an older version may not load or may get modified – make a backup in Saves.`)) : null,
        diffList('New', d.added, 'add'), diffList('Updated', d.updated, 'upd'), diffList('Removed from the pack', d.removed, 'rem'),
        d.failures.length ? h('p', { class: 'hint warn' }, `${d.failures.length} ${plural(d.failures.length, 'file', 'files')} from the new version will have to be downloaded manually.`) : null,
        h('label', { class: 'chk' }, h('input', { type: 'checkbox', onchange: (e) => { overwrite = e.target.checked; } }), 'Also overwrite my config changes with the settings from the new version'),
        h('p', { class: 'hint' }, 'Your own mods, worlds and game options stay. Before the change the launcher takes a snapshot you can restore with one click.'));
      foot.replaceChildren(h('button', { class: 'btn ghost', onclick: close }, 'Cancel'),
        h('button', { class: 'btn primary', 'data-idle': 'game', onclick: async () => {
          close();
          try {
            const r = await call('update:pack', { id: inst.id, versionId, apply: true, overwriteConfig: overwrite });
            delete S.packUpd[inst.id];
            await loadMods(inst.id);
            toast(`Modpack updated to ${r.versionName}.`, 'ok', r.snapshot ? { label: 'Undo', run: () => restoreSnapshot(inst, r.snapshot) } : null);
            if (S.view === 'instance') { renderView(); }
          } catch { /* error already shown */ }
        } }, svg('arrow-up'), 'Update modpack'));
    };
    m.append(h('h2', {}, 'Modpack update'), body, foot);
    paintChoose();
  });
}

// ---- mod updates
function openModUpdates(inst) {
  openModal((m, close) => {
    m.classList.add('wide');
    const body = h('div', { class: 'upd-body' }, spinner('Checking for newer mod versions…'));
    const foot = h('div', { class: 'foot' }, h('button', { class: 'btn ghost', onclick: close }, 'Close'));
    m.append(h('h2', {}, 'Mod updates'), body, foot);
    call('update:checkMods', { id: inst.id }, { quiet: true }).then((list) => {
      if (!list.length) { body.replaceChildren(h('div', { class: 'empty small' }, h('div', { class: 'gem' }, svg('check')), h('h3', {}, 'Everything is up to date'), h('p', {}, `The mods in “${inst.name}” are at the latest versions matching Minecraft ${inst.mcVersion}.`))); return; }
      const sel = new Set(list.map((u) => u.fileName));
      const run = async (only) => {
        close();
        try {
          const r = await call('update:mods', { id: inst.id, only });
          await loadMods(inst.id);
          toast(r.updated.length ? `Updated ${r.updated.length} ${modsWord(r.updated.length)}.` : 'Nothing was updated.', r.failures.length ? 'warn' : 'ok', r.snapshot ? { label: 'Undo', run: () => restoreSnapshot(inst, r.snapshot) } : null);
          if (S.view === 'instance') renderInstPane();
        } catch { /* error already shown */ }
      };
      const btn = h('button', { class: 'btn primary', 'data-idle': 'game', onclick: () => run([...sel]) }, svg('arrow-up'), `Update (${sel.size})`);
      const upd = () => { btn.lastChild.textContent = `Update (${sel.size})`; btn.disabled = !sel.size; };
      body.replaceChildren(h('p', {}, `Updates available: ${list.length}. Versions are matched to Minecraft ${inst.mcVersion}${inst.loader ? ' and the ' + loaderName(inst.loader.type) + ' loader' : ''}. A snapshot is taken before the change.`),
        h('div', { class: 'mlist' }, list.map((u) => h('label', { class: 'mrow upd' },
          h('input', { type: 'checkbox', checked: true, onchange: (e) => { e.target.checked ? sel.add(u.fileName) : sel.delete(u.fileName); upd(); } }),
          logoEl(u.icon, u.name), h('div', { class: 'mi' }, h('b', { title: u.name }, u.name), h('span', {}, `${u.current} → ${u.latest}`), u.changelog ? h('details', { class: 'chlog', onclick: (e) => e.stopPropagation() }, h('summary', {}, 'What’s new'), h('pre', {}, u.changelog)) : null),
          u.release !== 'Release' ? chip(u.release, 'warn') : null))));
      foot.replaceChildren(h('button', { class: 'btn ghost', onclick: close }, 'Close'), btn);
    }).catch((e) => { body.replaceChildren(h('div', { class: 'notice err glass' }, svg('alert'), h('p', {}, e.message || 'Could not check for updates.'))); });
  });
}

// ---- snapshots
async function restoreSnapshot(inst, id) {
  try { await call('snapshot:restore', { id: inst.id, snapshot: id }); await loadMods(inst.id); delete S.snaps[inst.id]; toast('Snapshot restored.', 'ok'); if (S.view === 'instance') renderView(); } catch { /* error already shown */ }
}
async function loadSnaps(inst) {
  try { S.snaps[inst.id] = await call('snapshot:list', { id: inst.id }, { quiet: true }); } catch { S.snaps[inst.id] = []; }
}
function snapshotsPane(inst) {
  const pane = h('div', { class: 'snap-pane' });
  const list = S.snaps[inst.id];
  if (!list) { loadSnaps(inst).then(() => { if (S.view === 'instance' && S.openInstance === inst.id && S.instTab === 'snapshots') renderInstPane(); }); pane.append(spinner('Loading snapshots…')); return pane; }
  pane.append(h('section', { class: 'panel glass' },
    h('h2', {}, 'Instance snapshots'),
    h('p', { class: 'desc' }, 'A snapshot is a copy of the mods, configuration, shaders and game options (without worlds – those are in Saves). The launcher takes one by itself before a modpack update, a mod update and every restore, so you can always go back to a state where everything worked.'),
    h('div', { class: 'line wrap' },
      h('button', { class: 'btn primary', 'data-idle': 'game', onclick: () => {
        const f = h('input', { class: 'field', placeholder: 'E.g. “Works with shaders”', maxlength: 60 });
        openModal((m, close) => m.append(h('h2', {}, 'New snapshot'), h('p', {}, 'Add a short description so you know what you are returning to (optional).'), f,
          h('div', { class: 'foot' }, h('button', { class: 'btn ghost', onclick: close }, 'Cancel'),
            h('button', { class: 'btn primary', onclick: async () => { close(); try { await call('snapshot:create', { id: inst.id, reason: f.value }); delete S.snaps[inst.id]; toast('Snapshot saved.', 'ok'); renderInstPane(); } catch { /* error already shown */ } } }, 'Save snapshot'))));
        setTimeout(() => f.focus(), 50);
      } }, svg('plus'), 'Take a snapshot now'))));
  if (!list.length) { pane.append(h('div', { class: 'empty small glass' }, h('div', { class: 'gem' }, svg('history')), h('h3', {}, 'No snapshots'), h('p', {}, 'They will appear here automatically at the first update.'))); return pane; }
  pane.append(h('div', { class: 'mlist' }, list.map((s) => {
    const del = h('button', { class: 'btn icon-btn ghost', title: 'Delete snapshot', 'aria-label': 'Delete snapshot', onclick: async () => { try { await call('snapshot:delete', { id: inst.id, snapshot: s.id }); delete S.snaps[inst.id]; renderInstPane(); } catch { /* error already shown */ } } }, svg('trash'));
    return h('div', { class: 'mrow snap' },
      h('div', { class: 'logo snap-ico' }, svg('history')),
      h('div', { class: 'mi' }, h('b', { title: s.reason }, s.reason || 'Snapshot'), h('span', {}, `${fmtWhen(s.created)} · ${s.mods} ${modsWord(s.mods)} · ${fmtBytes(s.size)}${s.packVersion ? ' · ' + s.packVersion : ''}`)),
      s.manual ? chip('manual') : null,
      h('button', { class: 'btn', 'data-idle': 'game', onclick: () => askModal({ title: 'Restore this snapshot?', body: [`Mods, configuration and options will go back to the state from ${fmtWhen(s.created)}. The current state is first saved as a separate snapshot, so you can undo this. Worlds are not touched.`], confirm: 'Restore', onConfirm: () => restoreSnapshot(inst, s.id) }) }, svg('refresh'), 'Restore'),
      del);
  })));
  return pane;
}

// ---- export / import
function openExport(inst) {
  let fmt = 'glass', light = true, saves = false;
  openModal((m, close) => {
    const opts = h('div', { class: 'exp-opts' });
    const paint = () => opts.replaceChildren(
      segmented([{ value: 'glass', label: 'Glass (.zip)' }, { value: 'mrpack', label: 'Modrinth (.mrpack)' }], fmt, (v) => { fmt = v; paint(); }),
      h('p', { class: 'hint' }, fmt === 'glass' ? 'The launcher’s full format – keeps the mod list, settings and (optionally) worlds. Best for moving between your own computers.' : 'A standard read by the Modrinth App, Prism, ATLauncher and others. CurseForge mods are included in the pack as files.'),
      h('label', { class: 'chk' }, h('input', { type: 'checkbox', checked: light, onchange: (e) => { light = e.target.checked; } }), 'Light file – without mods that can be downloaded from the internet'),
      fmt === 'glass' ? h('label', { class: 'chk' }, h('input', { type: 'checkbox', checked: saves, onchange: (e) => { saves = e.target.checked; } }), 'Include worlds (saves)') : null);
    paint();
    m.append(h('h2', {}, `Export: ${inst.name}`), opts,
      h('div', { class: 'foot' }, h('button', { class: 'btn ghost', onclick: close }, 'Cancel'),
        h('button', { class: 'btn primary', 'data-idle': 'game', onclick: async () => {
          close();
          try {
            const r = await call('transfer:export', { id: inst.id, format: fmt, light, saves });
            toast(`Done: ${r.path.split(/[\\/]/).pop()} (${fmtBytes(r.size)}).`, 'ok', { label: 'Show', run: () => call('transfer:openFolder', { which: 'export' }).catch(() => {}) });
          } catch { /* error already shown */ }
        } }, svg('arrow-up'), 'Export')));
  });
}

function openImport() {
  openModal((m, close) => {
    m.classList.add('wide');
    const body = h('div', { class: 'imp-body' }, spinner('Looking for files to import…'));
    const scan = async () => {
      body.replaceChildren(spinner('Looking for files to import…'));
      let list = [];
      try { list = await call('transfer:scan', {}, { quiet: true }); } catch { /* empty list */ }
      body.replaceChildren(
        h('p', {}, 'Choose a file (a Glass export .zip, .mrpack, a CurseForge pack .zip) or a Prism/MultiMC instance folder – or simply drag it onto the launcher window. Prism/MultiMC instances found automatically appear below.'),
        list.length ? h('div', { class: 'mlist' }, list.map((c) => h('div', { class: 'mrow' },
          h('div', { class: 'logo snap-ico' }, svg('cube')),
          h('div', { class: 'mi' }, h('b', { title: c.name }, c.name), h('span', { title: c.path }, c.label)),
          h('button', { class: 'btn primary', 'data-idle': '1', onclick: async () => {
            close();
            try { const r = await call('transfer:import', { path: c.path }); toast(`Imported “${r.instance.name}”.`, 'ok'); setView('instance', { id: r.instance.id }); } catch { /* error already shown */ }
          } }, 'Import')))) : h('div', { class: 'empty small' }, h('div', { class: 'gem' }, svg('download')), h('h3', {}, 'Nothing here yet'), h('p', {}, 'Use “Choose file…” or drag a pack onto the launcher window.')));
    };
    m.append(h('h2', {}, 'Import instance'), body,
      h('div', { class: 'foot imp-foot' },
        h('div', { class: 'line wrap' },
          h('button', { class: 'btn primary', onclick: () => pickAndImport('file', close) }, svg('download'), 'Choose file…'),
          h('button', { class: 'btn', title: 'A Prism/MultiMC instance folder', onclick: () => pickAndImport('folder', close) }, svg('folder'), 'Choose folder…'),
          h('button', { class: 'btn', title: 'Files placed here show up in the list above', onclick: () => call('transfer:openFolder', { which: 'import' }).catch(() => {}) }, svg('folder'), 'Open drop folder'),
          h('button', { class: 'btn icon-btn ghost', title: 'Refresh', 'aria-label': 'Refresh the list', onclick: scan }, svg('refresh'))),
        h('button', { class: 'btn', onclick: close }, 'Close')));
    scan();
  });
}

// ---- crash diagnosis
function openCrash(data) {
  const inst = instById(data.id);
  const rep = data.report;
  openModal((m, close) => {
    m.classList.add('wide');
    const act = async (a) => {
      try {
        if (a.kind === 'ram') { await call('instance:update', { id: data.id, patch: { ram: a.arg.mb } }); toast(`Set ${fmtGb(a.arg.mb)} of RAM. Try launching the game again.`, 'ok'); close(); }
        else if (a.kind === 'repair') { close(); if (inst) repair(inst); }
        else if (a.kind === 'search') { close(); if (inst) openDiscover({ kind: 'mod', inst, query: a.arg.query }); }
        else if (a.kind === 'disable') { await call('mods:toggle', { id: data.id, folder: 'mods', fileName: a.arg.fileName, enabled: false }); await loadMods(data.id); toast('Mod disabled. Try launching the game again.', 'ok'); close(); }
        else if (a.kind === 'clearJavaArgs') { await call('instance:update', { id: data.id, patch: { javaArgs: '' } }); toast('Custom Java arguments removed.', 'ok'); close(); }
        else if (a.kind === 'openCrash') await call('crash:openReport', { id: data.id, what: 'crash' });
        else if (a.kind === 'openLogs') await call('crash:openReport', { id: data.id, what: 'logs' });
        else if (a.kind === 'openMods') { close(); setView('instance', { id: data.id, tab: 'mod' }); }
      } catch { /* error already shown */ }
    };
    const main = rep.findings.filter((f) => f.id !== 'report');
    m.append(
      h('div', { class: 'crash-head' }, h('div', { class: 'crash-ico' }, svg('alert')), h('div', {}, h('h2', {}, 'The game crashed'), h('p', {}, `${data.name}${rep.code != null ? ` · exit code ${rep.code}` : ''}`))),
      main.length ? h('div', { class: 'findings' }, main.map((f) => h('div', { class: 'finding ' + f.severity },
        h('div', {}, h('b', {}, f.title), h('p', {}, f.detail)),
        f.actions.length ? h('div', { class: 'line wrap' }, f.actions.map((a, i) => h('button', { class: 'btn' + (i === 0 ? ' primary' : ''), onclick: () => act(a) }, a.label))) : null)))
        : h('p', {}, 'I could not find a specific cause. The end of the game log is below.'),
      rep.tail && rep.tail.length ? h('details', { class: 'diff' }, h('summary', {}, h('b', {}, 'End of the game log')), h('pre', { class: 'mini-log' }, rep.tail.join('\n'))) : null,
      h('div', { class: 'foot' },
        rep.findings.some((f) => f.id === 'report') ? h('button', { class: 'btn', onclick: () => act({ kind: 'openCrash' }) }, svg('folder'), 'Crash report') : null,
        h('button', { class: 'btn', onclick: () => { close(); setView('instance', { id: data.id, tab: 'snapshots' }); } }, svg('history'), 'Roll back changes (snapshots)'),
        h('button', { class: 'btn ghost', onclick: close }, 'Close')));
  });
}

// ---- RAM recommendation
async function ramHint(inst, box, onApply) {
  let r;
  try { r = await call('ram:recommend', { id: inst.id }, { quiet: true }); } catch { return; }
  const cur = inst.ram || S.config.ram || 4096;
  const text = r.mods ? `For ${r.mods} ${modsWord(r.mods)} and ${fmtGb(r.totalMb)} of system memory we recommend ${fmtGb(r.mb)}.` : `For vanilla we recommend ${fmtGb(r.mb)}.`;
  box.replaceChildren(svg('info'), h('span', {}, text), cur !== r.mb ? h('button', { class: 'btn', onclick: () => onApply(r.mb) }, 'Apply') : h('b', { class: 'ok' }, 'This is the recommended amount'));
}

// ---- view: servers
async function loadServers() { try { S.servers = await call('servers:list', {}, { quiet: true }); } catch { S.servers = S.servers || []; } }
function pingAll() {
  (S.servers || []).forEach((s) => {
    S.srvStatus[s.id] = { loading: true };
    api.invoke('servers:ping', { address: s.address }).then((r) => { S.srvStatus[s.id] = r.ok ? r.data : { online: false, error: r.error }; if (S.view === 'servers') paintServers(); });
  });
}
function joinServer(s) {
  const inst = instById(s.instance) || [...S.instances].sort((a, b) => (b.lastPlayed || 0) - (a.lastPlayed || 0))[0];
  if (!inst) { toast('First create an instance for me to launch.', 'warn'); return; }
  play_(inst, s.address);
}
function paintServers() {
  const box = $('#srv-list');
  if (!box) return;
  const list = S.servers || [];
  if (!list.length) { box.replaceChildren(h('div', { class: 'empty small glass' }, h('div', { class: 'gem' }, svg('server')), h('h3', {}, 'No favourite servers'), h('p', {}, 'Add a server address above – you will see whether it is online and how many players there are, and “Join” launches the game and connects straight to the server.'))); return; }
  box.replaceChildren(...list.map((s) => {
    const st = S.srvStatus[s.id] || {};
    const inst = instById(s.instance);
    const status = st.loading ? h('span', { class: 'chip' }, 'checking…') : st.online ? h('span', { class: 'chip ok' }, `${st.players.toLocaleString(LOC())}/${st.max.toLocaleString(LOC())} players · ${st.pingMs} ms`) : h('span', { class: 'chip warn', title: st.error || '' }, 'offline');
    return h('div', { class: 'srv glass' },
      h('div', { class: 'srv-ico ' + (st.online ? 'on' : '') }, svg('server')),
      h('div', { class: 'grow' }, h('h3', { title: s.name }, s.name),
        h('p', { class: 'srv-addr' }, s.address + (inst ? ` · ${inst.name}` : '')),
        st.online && st.motd ? h('p', { class: 'srv-motd', title: st.motd }, st.motd) : null),
      h('div', { class: 'chips' }, status, st.online && st.version ? chip(st.version) : null),
      h('div', { class: 'line' },
        h('button', { class: 'btn ' + (st.online === false && !st.loading ? '' : 'primary'), title: st.online === false && !st.loading ? 'The server looks offline – you can still try to join' : '', 'data-idle': 'game', onclick: () => joinServer(s) }, svg('play'), 'Join'),
        h('button', { class: 'btn icon-btn ghost', title: 'Refresh status', 'aria-label': 'Refresh status', onclick: () => { S.srvStatus[s.id] = { loading: true }; paintServers(); api.invoke('servers:ping', { address: s.address }).then((r) => { S.srvStatus[s.id] = r.ok ? r.data : { online: false, error: r.error }; paintServers(); }); } }, svg('refresh')),
        h('button', { class: 'btn icon-btn ghost', title: 'Remove from list', 'aria-label': 'Remove from list', onclick: () => askModal({ title: `Remove “${s.name}”?`, body: ['The server is only removed from this list. Nothing changes on the server itself.'], confirm: 'Remove', danger: true, onConfirm: async () => { try { S.servers = await call('servers:remove', { id: s.id }); paintServers(); } catch { /* error already shown */ } } }) }, svg('trash'))));
  }));
  syncBusy();
}
function viewServers() {
  const nameF = h('input', { class: 'field', placeholder: 'Name (optional)', maxlength: 40, 'aria-label': 'Server name' });
  const addrF = h('input', { class: 'field', placeholder: 'Address, e.g. mc.example.com', 'aria-label': 'Server address (optional port, e.g. mc.example.com:25566)', title: 'e.g. mc.example.com or mc.example.com:25566' });
  let instSel = '';
  const ddHost = h('div', { class: 'dd-host' });
  const paintDd = () => ddHost.replaceChildren(dropdown({ items: [{ value: '', label: 'Last played instance' }, ...S.instances.map((i) => ({ value: i.id, label: i.name, sub: `${loaderLabel(i)} · ${i.mcVersion}` }))], value: instSel, onChange: (v) => { instSel = v; paintDd(); } }));
  paintDd();
  const add = async () => {
    try { S.servers = await call('servers:save', { name: nameF.value, address: addrF.value, instance: instSel }); nameF.value = ''; addrF.value = ''; pingAll(); paintServers(); } catch { /* error already shown */ }
  };
  addrF.addEventListener('keydown', (e) => { if (e.key === 'Enter') add(); });
  const root = h('div', {}, pageHead('Servers', 'Favourite servers with a status preview and one-click join.', h('div', { class: 'actions' }, h('button', { class: 'btn', id: 'srv-import', onclick: (e) => importServersMenu(e.currentTarget) }, svg('download'), 'Import from game'))),
    h('section', { class: 'panel glass srv-add' }, h('div', { class: 'srv-form' }, nameF, addrF, ddHost, h('button', { class: 'btn primary', onclick: add }, svg('plus'), 'Add'))),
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
    const emojiF = h('input', { class: 'field emoji-in', value: emoji, maxlength: 2, 'aria-label': 'Instance emoji', placeholder: '—' });
    const groupF = h('input', { class: 'field', value: inst.group || '', maxlength: 40, list: 'groups-dl', placeholder: 'e.g. Survival, With friends', 'aria-label': 'Group' });
    const dl = h('datalist', { id: 'groups-dl' }, [...new Set(S.instances.map((i) => i.group).filter(Boolean))].map((g) => h('option', { value: g })));
    const paint = () => prev.replaceChildren(h('div', { class: 'tile glass ap-tile', style: `--h:${hue}` }, h('div', { class: 't-top' }, logoEl(inst.logo, inst.name, emoji, custom ? hue : null), h('div', { class: 't-name' }, h('h3', {}, inst.name), h('span', {}, `${loaderLabel(inst)} · ${inst.mcVersion}`)))));
    const rc = rangeControl({ min: 0, max: 359, step: 1, value: hue, format: (v) => v + '°', onInput: (v) => { hue = v; custom = true; paint(); } });
    rc.input.classList.add('hue');
    emojiF.addEventListener('input', () => { emoji = emojiF.value; paint(); });
    paint();
    m.append(h('h2', {}, 'Appearance and group'), prev,
      h('div', {}, h('label', { class: 'lbl' }, 'Color'), h('div', { class: 'rangebox' }, rc.input, h('div', { class: 'val' }, h('span', {}, 'Hue'), rc.out))),
      h('div', {}, h('label', { class: 'lbl' }, 'Icon (emoji) when the pack has none of its own'), h('div', { class: 'line wrap emoji-row' }, emojiF, EMOJIS.map((e) => h('button', { class: 'btn icon-btn ghost', type: 'button', 'aria-label': 'Emoji ' + e, onclick: () => { emoji = e; emojiF.value = e; paint(); } }, e)))),
      h('div', {}, h('label', { class: 'lbl' }, 'Group (organizes the library)'), groupF, dl),
      h('div', { class: 'foot' },
        h('button', { class: 'btn ghost', onclick: () => { hue = hueOf(inst.id); custom = false; emoji = ''; emojiF.value = ''; rc.input.value = hue; rc.input.dispatchEvent(new Event('input')); custom = false; paint(); } }, 'Default look'),
        h('button', { class: 'btn', onclick: close }, 'Cancel'),
        h('button', { class: 'btn primary', onclick: async () => {
          try { await call('instance:update', { id: inst.id, patch: { accent: custom ? hue : null, emoji, group: groupF.value } }); close(); toast('Appearance saved.', 'ok'); } catch { /* error already shown */ }
        } }, 'Save')));
  });
}

function openDuplicate(inst) {
  openModal((m, close) => {
    const nameF = h('input', { class: 'field', value: `${inst.name} (copy)`, maxlength: 60, 'aria-label': 'Copy name' });
    const sv = h('input', { type: 'checkbox' });
    m.append(h('h2', {}, 'Duplicate instance'),
      h('p', {}, 'The copy gets the same mods, configuration and game options – good for testing new mods without risk to the original. Logs and screenshots are not copied.'),
      h('div', {}, h('label', { class: 'lbl' }, 'Copy name'), nameF),
      h('label', { class: 'chk' }, sv, 'Also copy worlds (takes more space)'),
      h('div', { class: 'foot' }, h('button', { class: 'btn ghost', onclick: close }, 'Cancel'),
        h('button', { class: 'btn primary', onclick: async () => {
          close();
          try { const r = await call('instance:duplicate', { id: inst.id, name: nameF.value, saves: sv.checked }); toast(`Created “${r.instance.name}”.`, 'ok'); setView('instance', { id: r.instance.id }); } catch { /* error already shown */ }
        } }, svg('copy'), 'Duplicate')));
    setTimeout(() => { nameF.focus(); nameF.select(); }, 30);
  });
}

// ---- screenshot gallery
function screensPane(inst) {
  const pane = h('div', { class: 'content-pane' });
  const grid = h('div', { class: 'shots' });
  const more = h('button', { class: 'btn', hidden: true }, 'Show more');
  const count = h('span', { class: 'summary-line grow' }, '');
  pane.append(h('div', { class: 'toolbar' }, count, h('button', { class: 'btn', onclick: () => call('screens:folder', { id: inst.id }).catch(() => {}) }, svg('folder'), 'Screenshots folder')), grid, h('div', { class: 'line center' }, more));
  let list = [], shown = 0;
  const io = 'IntersectionObserver' in window ? new IntersectionObserver((ents) => ents.forEach((en) => {
    if (!en.isIntersecting) return;
    io.unobserve(en.target);
    const img = en.target.querySelector('img');
    api.invoke('screens:thumb', { id: inst.id, name: en.target.dataset.name }).then((r) => { if (r.ok) { img.src = r.data; en.target.classList.add('ready'); } else en.target.classList.add('bad'); });
  }), { rootMargin: '200px' }) : null;
  const addPage = () => {
    list.slice(shown, shown + 24).forEach((sh) => {
      const fig = h('button', { class: 'shot', 'data-name': sh.name, title: 'Open in the image viewer', 'aria-label': `Open screenshot from ${fmtWhen(sh.mtime)}`, onclick: () => call('screens:open', { id: inst.id, name: sh.name }).catch(() => {}) }, h('img', { alt: '' }), h('span', {}, fmtWhen(sh.mtime)));
      grid.append(fig);
      if (io) io.observe(fig);
    });
    shown = Math.min(list.length, shown + 24);
    more.hidden = shown >= list.length;
    more.textContent = `Show more (${list.length - shown})`;
  };
  more.addEventListener('click', addPage);
  grid.append(spinner('Loading screenshots…'));
  call('screens:list', { id: inst.id }, { quiet: true }).then((l) => {
    list = l; grid.replaceChildren();
    count.textContent = l.length ? `${l.length} ${plural(l.length, 'screenshot', 'screenshots')}` : '';
    if (!l.length) { grid.replaceChildren(h('div', { class: 'empty small glass' }, h('div', { class: 'gem' }, svg('image')), h('h3', {}, 'No screenshots'), h('p', {}, 'Take them in the game with the F2 key – they appear here, and clicking opens the full image.'))); return; }
    addPage();
  }).catch(() => grid.replaceChildren(h('p', { class: 'hint' }, 'Could not load screenshots.')));
  return pane;
}

// ---- import: pick a file / folder / drag and drop
async function importPath(path) {
  try { const r = await call('transfer:import', { path }); toast(`Imported “${r.instance.name}”.`, 'ok'); setView('instance', { id: r.instance.id }); } catch { /* error already shown */ }
}
async function pickAndImport(kind, close) {
  let p = null;
  try { p = await call('dialog:pick', { kind }, { quiet: true }); } catch { /* cancelled */ }
  if (!p) return;
  close();
  importPath(p);
}
function onFilesDropped(paths) {
  if (!Array.isArray(paths) || !paths.length) return;
  const p = paths[0];
  const name = p.split(/[\\/]/).pop();
  askModal({ title: 'Import the dropped item?', body: [`“${name}” – the launcher will detect the format (Glass export, .mrpack, CurseForge pack .zip or a Prism/MultiMC folder) and create a new instance from it. The files stay where they are.`], confirm: 'Import', onConfirm: () => importPath(p) });
}

// ---- servers: import from the game
function importServersMenu(anchor) {
  const list = S.instances;
  if (!list.length) { toast('First create an instance.', 'warn'); return; }
  openMenu(anchor, list.map((i) => ({ icon: 'cube', label: i.name, run: async () => {
    try { const r = await call('servers:importDat', { id: i.id }); S.servers = r.list; toast(r.added ? `Added ${r.added} ${plural(r.added, 'server', 'servers')} from “${i.name}”.` : 'All servers from this instance are already on the list.', r.added ? 'ok' : 'info'); pingAll(); paintServers(); } catch { /* error already shown */ }
  } })));
}

// ---------------------------------------------------------------- launcher updates
const REPO_URL = 'https://github.com/MDevSolutions/glass-launcher';

function updBanner() {
  const u = S.appUpd;
  if (!u || !u.available) return null;
  return h('div', { class: 'banner glass', role: 'status' },
    h('div', { class: 'b-ico' }, svg('download')),
    h('div', { class: 'grow' }, h('b', {}, u.pendingRestart ? `Version ${u.latest} is installed – restart to start using it` : `A new launcher version is available: ${u.latest}`), h('p', {}, u.pendingRestart ? 'The old version is still running until you restart.' : `You have ${u.current}. Updating does not touch your worlds, instances or settings.`)),
    u.pendingRestart ? restartBtn() : h('button', { class: 'btn primary', onclick: () => openUpdate(u) }, 'View and update'));
}

function restartOverlay(version) {
  const ov = h('div', { class: 'restart-ov', role: 'alert', 'aria-live': 'assertive' },
    h('div', { class: 'restart-card glass' }, h('div', { class: 'spinner' }), h('h2', {}, 'Restarting Glass Launcher…'),
      h('p', {}, version ? `Starting version ${version}. This takes a few seconds.` : 'This takes a few seconds.')));
  document.body.append(ov);
  requestAnimationFrame(() => ov.classList.add('show'));
  return ov;
}

async function doRestart() {
  const ov = restartOverlay(S.appUpd && S.appUpd.latest);
  await new Promise((r) => setTimeout(r, 120)); // let the overlay paint before the (possibly slow) process start
  try { await call('selfupdate:restart', {}, { quiet: true }); }
  catch (e) { ov.remove(); toast(e.message, 'error'); }
}

const restartBtn = () => h('button', { class: 'btn primary', onclick: doRestart }, svg('refresh'), 'Restart now');

function openUpdate(u) {
  openModal((modal, close) => {
    const notes = (u.notes || '').trim();
    const status = h('p', { class: 'desc', style: 'margin:0' });
    const go = h('button', { class: 'btn primary' }, svg('download'), 'Update now');
    const later = h('button', { class: 'btn ghost', onclick: close }, 'Later');
    go.onclick = async () => {
      go.disabled = true; later.disabled = true;
      status.textContent = 'Downloading and verifying the package…';
      const tc = taskCard(false);
      tc.el.classList.add('upd-progress');
      status.before(tc.el);
      S.onTask = (t) => { if (t) tc.update(t); };
      const done = () => { S.onTask = null; tc.stop(); };
      try {
        const r = await call('selfupdate:install', {}, { quiet: true });
        done(); tc.el.remove();
        S.appUpd = { ...u, pendingRestart: true }; renderView();
        status.textContent = `Version ${r.version} installed. Restart the launcher to use it.`;
        go.replaceWith(restartBtn());
        later.textContent = 'Close'; later.disabled = false;
      } catch (e) {
        done(); tc.el.remove();
        status.textContent = e.cancelled ? 'Cancelled. Nothing was changed.' : e.message;
        go.disabled = false; later.disabled = false;
      }
    };
    modal.append(h('h2', {}, `New version ${u.latest}`),
      h('p', { class: 'desc' }, `Current version: ${u.current}${u.size ? ` · download ${fmtBytes(u.size)}` : ''}`),
      h('pre', { class: 'relnotes' }, notes || 'No release notes.'),
      ...(u.installable ? [] : [h('p', { class: 'desc' }, 'This release has no verifiable package, so the launcher will not install it by itself. Download it manually from the release page.')]),
      status,
      h('div', { class: 'foot' },
        h('button', { class: 'btn ghost', onclick: () => api.invoke('shell:external', { url: u.page || REPO_URL + '/releases' }) }, svg('external'), 'Release page'),
        later, ...(u.pendingRestart ? [restartBtn()] : u.installable ? [go] : [])));
  });
}

async function moveLauncher(btn) {
  let dir;
  try { dir = await call('dialog:pick', { kind: 'folder', title: 'Choose the new launcher folder' }, { quiet: true }); } catch (e) { toast(e.message, 'error'); return; }
  if (!dir) return;
  let del = true;
  openModal((m, close) => {
    const chk = h('input', { type: 'checkbox', checked: true, onchange: (e) => { del = e.target.checked; } });
    m.append(h('h2', {}, 'Move the launcher?'),
      h('p', {}, 'All launcher files and your data will be copied to:'), h('div', { class: 'path' }, dir),
      h('p', { class: 'hint' }, 'The copy is verified file by file before anything is switched. The launcher then restarts from the new location and the desktop shortcut is updated. This can take a while for large instances.'),
      h('label', { class: 'chk' }, chk, 'Delete the old folder afterwards (only the launcher’s own files)'),
      h('div', { class: 'foot' }, h('button', { class: 'btn ghost', onclick: close }, 'Cancel'),
        h('button', { class: 'btn primary', onclick: async () => {
          close();
          try { const r = await call('location:move', { dir, deleteOld: del }, { quiet: true }); if (r.shortcutError) toast(r.shortcutError, 'warn'); }
          catch (e) { toast(e.cancelled ? 'Cancelled. Nothing was changed.' : e.message, e.cancelled ? 'warn' : 'error'); }
        } }, 'Move')));
  });
}

async function checkUpdateNow(btn, out) {
  btn.disabled = true; out.textContent = 'Checking…';
  try {
    const u = await call('selfupdate:check', {}, { quiet: true });
    S.appUpd = u.available ? u : null;
    if (u.available) { out.textContent = `Version ${u.latest} is available.`; openUpdate(u); renderBanner(); }
    else out.textContent = `You have the latest version (${u.current}).`;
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
    if (S.onTask) S.onTask(t);
    const wasBusy = Boolean(S.task);
    S.task = t;
    renderTask();
    if (S.view === 'game' && G.paint) G.paint();
    if (wasBusy !== Boolean(t)) syncBusy();
  });
  api.on('log', appendLog);
  api.on('game', (g) => {
    if (g.ready) { S.gameReady = true; if (S.view === 'game' && G.paint) G.paint(); return; }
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
  api.on('app:update', (u) => { S.appUpd = u; renderBanner(); toast(`A new launcher version is available: ${u.latest}.`, 'info', { label: 'View', run: () => openUpdate(u) }); });
  api.on('queue', (q) => { S.queue = q || []; renderTask(); });
  api.on('files:dropped', onFilesDropped);
  api.on('sync:hint', (t) => toast(t.text, 'info', { label: 'Saves', run: () => setView('saves') }));
  api.on('toast', (t) => toast(t.text, t.kind, t.view ? { label: 'Console', run: () => setView(t.view) } : null));

  try {
    const r = await api.invoke('state:get');
    if (!r.ok) throw new Error(r.error);
    const d = r.data;
    S.config = d.config; S.instances = d.instances; S.paths = d.paths; S.totalRam = d.totalRam;
    S.version = d.version; S.task = d.task; S.running = d.running; S.logs = d.logs; if (S.running) S.gameSince = Date.now();
    try { S.discover.source = localStorage.getItem('glass.source') || ''; } catch { /* no storage */ }
    if (!S.discover.source) S.discover.source = d.config.curseforgeApiKey ? 'curseforge' : 'modrinth';
  } catch (e) {
    toast('Could not load the launcher state: ' + e.message, 'error');
  }
  if (!S.discover.source) S.discover.source = 'modrinth';
  try { window.I18N && window.I18N.set((S.config && S.config.lang) || defaultLang()); } catch { /* no translations */ }
  renderRail();
  renderView();
  renderTask();
  // after startup quietly check whether modpacks have new versions (one at a time to spare the network)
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
