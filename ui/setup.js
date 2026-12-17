'use strict';
/* Glass Launcher – small installer / updater window, shown when GlassLauncher.exe is started outside an installed copy. */
(() => {
const $ = (s) => document.querySelector(s);
const h = (tag, props = {}, ...kids) => {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) {
    if (v == null || v === false) continue;
    if (k === 'class') el.className = v;
    else if (k.startsWith('on')) el.addEventListener(k.slice(2).toLowerCase(), v);
    else el.setAttribute(k, v === true ? '' : v);
  }
  for (const k of kids.flat()) if (k != null && k !== false) el.append(k.nodeType ? k : document.createTextNode(String(k)));
  return el;
};
const call = async (ch, arg) => { const r = await window.api.invoke(ch, arg); if (!r.ok) throw new Error(r.error || 'Unknown error'); return r.data; };

const T = {
  install: { title: 'Install Glass Launcher', lead: 'Glass Launcher is not installed on this computer yet. It will be installed in your user folder – no administrator rights needed.', btn: 'Install' },
  update: { title: 'Update Glass Launcher', lead: 'An older version is installed. The update replaces only the program file – your instances, worlds and settings stay untouched.', btn: 'Update' },
  repair: { title: 'Repair Glass Launcher', lead: 'This version is already installed. Repair restores the program file and the desktop shortcut. Your data stays untouched.', btn: 'Repair' },
  newer: { title: 'A newer version is installed', lead: 'The installed Glass Launcher is newer than this file. You can start it, or install this older version over it.', btn: 'Install this older version' },
};

let st = null, busy = false, dir = '', shortcut = true, launch = true, done = null;
const msg = h('p', { class: 'msg' });
const say = (t, kind = '') => { msg.className = 'msg ' + kind; msg.textContent = t || ''; };

async function run(btn) {
  if (busy) return; busy = true; btn.disabled = true;
  say(st.mode === 'install' ? 'Installing…' : st.mode === 'repair' ? 'Repairing…' : 'Updating…');
  try {
    const r = await call('setup:run', { dir, shortcut });
    done = r; busy = false;
    render();
    if (r.shortcutError) say('Installed, but the desktop shortcut could not be created: ' + r.shortcutError, 'err');
    if (launch) await start();
  } catch (e) { busy = false; btn.disabled = false; say(e.message, 'err'); }
}
async function start() {
  try { await call('setup:launch', { exe: done ? done.exe : dir }); } catch (e) { say(e.message, 'err'); }
}

function render() {
  const root = $('#root');
  if (!st) { root.replaceChildren(h('p', { class: 'lead' }, 'Loading…')); return; }
  if (done) {
    root.replaceChildren(
      h('h1', {}, st.mode === 'install' ? 'Installed' : st.mode === 'repair' ? 'Repaired' : 'Updated'),
      h('p', { class: 'lead' }, 'Glass Launcher is ready. Use the desktop shortcut or the button below to start it.'),
      h('div', { class: 'box glass' }, h('div', { class: 'path', title: done.dir }, done.dir)),
      msg,
      h('div', { class: 'foot' }, h('button', { class: 'btn ghost', onclick: () => window.api.win.close() }, 'Close'), h('button', { class: 'btn primary', onclick: start }, 'Start Glass Launcher')));
    return;
  }
  const t = T[st.mode];
  const pathEl = h('div', { class: 'path', title: dir }, dir);
  const change = h('button', { class: 'btn', disabled: st.mode !== 'install' && st.mode !== 'newer' ? false : false, onclick: async () => {
    try { const p = await call('setup:pick'); if (p) { dir = p; pathEl.textContent = p; pathEl.title = p; say(''); } } catch (e) { say(e.message, 'err'); }
  } }, 'Change…');
  const versions = st.installed ? `Installed: ${st.installed} · This file: ${st.current}` : `Version ${st.current}`;
  const go = h('button', { class: 'btn primary', onclick: () => run(go) }, t.btn);
  const chkShort = h('label', { class: 'chk' }, h('input', { type: 'checkbox', checked: shortcut, onchange: (e) => { shortcut = e.target.checked; } }), 'Create / update the desktop shortcut');
  const chkLaunch = h('label', { class: 'chk' }, h('input', { type: 'checkbox', checked: launch, onchange: (e) => { launch = e.target.checked; } }), 'Start Glass Launcher when finished');
  const kids = [
    h('h1', {}, t.title), h('p', { class: 'lead' }, t.lead),
    h('div', { class: 'box glass' },
      h('b', {}, st.mode === 'install' ? 'Install location' : 'Installed in'),
      h('div', { class: 'row' }, pathEl, change),
      h('span', { class: 'lead' }, versions)),
    h('div', { class: 'box glass' }, chkShort, chkLaunch),
    msg,
  ];
  const foot = [h('button', { class: 'btn ghost', onclick: () => window.api.win.close() }, 'Cancel')];
  if (st.mode === 'newer') foot.push(h('button', { class: 'btn', onclick: async () => { done = { exe: dir + '\\GlassLauncher.exe', dir }; await start(); } }, 'Start installed version'));
  foot.push(go);
  kids.push(h('div', { class: 'foot' }, ...foot));
  root.replaceChildren(...kids);
}

async function init() {
  $('#wc-close').onclick = () => window.api.win.close();
  try { window.I18N && window.I18N.set((navigator.language || '').toLowerCase().startsWith('pl') ? 'pl' : 'en'); } catch { /* no translations */ }
  render();
  try { st = await call('setup:state'); dir = st.dir; render(); }
  catch (e) { $('#root').replaceChildren(h('p', { class: 'msg err' }, e.message)); }
}
init();
})();
