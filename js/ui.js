import { followPreferences } from "./preferences.js";
// Interface chrome: tool rail, context bar, zoom, theme, language, toasts, dialogs.
// Everything here talks to the viewer through its exported functions and hooks.

import { state, on, isDirty } from './store.js';
import { t, getLang, setLang, onLang } from './i18n.js';
import { icon } from './icons.js';
import { PICKER_ORDER, FAMILIES, describeFamily, customFamilies, addFontFiles, matchDeviceFont } from './fonts.js';
import {
  viewer, setTool, setToolOpts, select, getSelection, patchSelection, deleteSelection,
  duplicateSelection, reorderSelection, rotateSelection, setZoom, fitWidth, fitPage, endEdit, hasPendingEdit, canUndoEdit, canRedoEdit, changeHistory,
  selectionItems, reviewSelected, restoreOriginal, blockStyle, setMultiMode, selectAll, removeImageBackground, restoreImageBackground, normalizeUrl, editShapeText,
  zoomBy, documentColors,
} from './viewer.js';
import { SYMBOL_KINDS, isSymbolKind, BASIC_COLORS } from './objects.js';
import { effectiveDir, physicalAlign } from './textlayout.js';
import { openCalendar, closeCalendar } from './calendar.js';
import { canInstall, install, isIOS, onInstallChange } from './pwa.js';
import { todayISO, formatStamp, formatsFor, stampDir } from './datefmt.js';
import { markCurrent, scrollThumbIntoView } from './thumbs.js';

const $ = id => document.getElementById(id);

// ---------------------------------------------------------------------------
// Toasts and dialogs
// ---------------------------------------------------------------------------

export function toast(text, { error = false, ms } = {}) {
  const box = $('toasts');
  const el = document.createElement('div');
  el.className = 'toast' + (error ? ' error' : '');
  el.textContent = text;
  box.appendChild(el);
  while (box.children.length > 3) box.firstChild.remove();
  let gone = false;
  const dismiss = () => { if (gone) return; gone = true; el.classList.add('leaving'); setTimeout(() => el.remove(), 220); };
  setTimeout(dismiss, ms || (error ? 8000 : 4500));
  el.addEventListener('click', dismiss); // a tap puts it away
  return dismiss;
}
window.addEventListener('qalam:toast', e => toast(e.detail.text, e.detail));

export function showMessage(title, body) {
  return new Promise(resolve => {
    const d = $('msgDialog');
    $('msgTitle').textContent = title;
    $('msgBody').textContent = body;
    $('msgCancel').hidden = true;
    $('msgOk').textContent = t('ok');
    d.addEventListener('close', () => resolve(d.returnValue === 'ok'), { once: true });
    d.showModal();
  });
}

export function confirmDialog(title, body, okLabel) {
  return new Promise(resolve => {
    const d = $('msgDialog');
    $('msgTitle').textContent = title;
    $('msgBody').textContent = body;
    $('msgCancel').hidden = false;
    $('msgOk').textContent = okLabel;
    d.returnValue = 'cancel';
    d.addEventListener('close', () => { $('msgCancel').hidden = true; $('msgOk').textContent = t('ok'); resolve(d.returnValue === 'ok'); }, { once: true });
    d.showModal();
  });
}

// ---------------------------------------------------------------------------
// Theme
// ---------------------------------------------------------------------------

function applyTheme(theme) {
  document.documentElement.dataset.theme = theme;
  const tc = document.querySelector('meta[name=theme-color]');
  if (tc) tc.setAttribute('content', theme === 'dark' ? '#172226' : '#FBF8F1');
  try { localStorage.setItem('qalam.theme', theme); } catch { /* ignore */ }
  const btn = $('themeBtn');
  btn.innerHTML = icon(theme === 'dark' ? 'sun' : 'moon');
  const label = t(theme === 'dark' ? 'themeDark' : 'themeLight');
  btn.setAttribute('aria-label', label); btn.title = label;
}

function initTheme() {
  let saved = null;
  try { saved = localStorage.getItem('qalam.theme'); } catch { /* ignore */ }
  const theme = saved || (matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light');
  applyTheme(theme);
  followPreferences(setLang, applyTheme);
  $('themeBtn').addEventListener('click', () => applyTheme(document.documentElement.dataset.theme === 'dark' ? 'light' : 'dark'));
}

function updateLangBtn() {
  const b = $('langBtn');
  b.textContent = t('langName');
  b.lang = getLang() === 'ar' ? 'en' : 'ar';
}

// ---------------------------------------------------------------------------
// Zoom
// ---------------------------------------------------------------------------

const ZOOMS = [0.5, 0.75, 1, 1.25, 1.5, 2, 3];

function buildZoomSelect() {
  const sel = $('zoomSelect');
  sel.replaceChildren();
  const add = (v, label) => { const o = document.createElement('option'); o.value = v; o.textContent = label; sel.appendChild(o); };
  add('fitw', t('fitWidth'));
  add('fitp', t('fitPage'));
  for (const z of ZOOMS) add(String(z), Math.round(z * 100) + '%');
  add('custom', '');
  sel.querySelector('[value=custom]').hidden = true;
  syncZoom(viewer.zoom);
}

function syncZoom(z) {
  const sel = $('zoomSelect');
  const preset = ZOOMS.find(p => Math.abs(p - z) < 0.004);
  const custom = sel.querySelector('[value=custom]');
  if (preset) sel.value = String(preset);
  else { custom.textContent = t('zoomCustom', { pct: Math.round(z * 100) }); sel.value = 'custom'; }
}

function initZoom() {
  const sel = $('zoomSelect');
  buildZoomSelect();
  sel.addEventListener('change', () => {
    const v = sel.value;
    if (v === 'fitw') fitWidth({ smooth: true }); else if (v === 'fitp') fitPage({ smooth: true }); else if (v !== 'custom') setZoom(Number(v), null, { smooth: true });
  });
  $('zoomInBtn').addEventListener('click', () => zoomBy(1.2));
  $('zoomOutBtn').addEventListener('click', () => zoomBy(1 / 1.2));
  viewer.hooks.onZoom = syncZoom;
}

// ---------------------------------------------------------------------------
// Context bar
// ---------------------------------------------------------------------------

const PALETTE = BASIC_COLORS; // white, green, blue, red, black
const MARK_COLORS = ['#FFE45C', '#8FE388', '#FF9EC0', '#8FD3FF'];

let syncers = [];
let lastKey = '';
const bar = () => $('contextbar');

const el = (tag, cls, attrs = {}) => {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  for (const k of Object.keys(attrs)) { if (attrs[k] !== undefined && attrs[k] !== null) e.setAttribute(k, attrs[k]); }
  return e;
};
const group = (...kids) => { const g = el('div', 'ctx-group'); g.append(...kids.flat().filter(Boolean)); return g; };
const labelOf = (text, forId, cls = '') => { const l = el('label', `ctx-label ${cls}`.trim()); l.textContent = text; if (forId) l.htmlFor = forId; return l; };

let idSeq = 0;
const newId = () => `ctx${++idSeq}`;

// After a toolbar button changes the style of text being typed, give the keyboard back to the text.
function refocus() {
  if (viewer.editing) viewer.editing.txt.focus({ preventScroll: true });
}

function toggleBtn(iconName, label, get, set, extraCls = '') {
  const b = el('button', `btn icon-btn toggle ${extraCls}`.trim(), { type: 'button', 'aria-label': label, title: label });
  if (iconName.startsWith('<')) b.innerHTML = iconName; else b.innerHTML = icon(iconName);
  const sync = () => b.setAttribute('aria-pressed', String(!!get()));
  b.addEventListener('click', () => { set(!get()); sync(); refocus(); });
  syncers.push(sync); sync();
  return b;
}

function actionBtn(iconName, label, fn, cls = '') {
  const b = el('button', `btn icon-btn ${cls}`.trim(), { type: 'button', 'aria-label': label, title: label });
  b.innerHTML = icon(iconName);
  b.addEventListener('click', fn);
  return b;
}

function segment(items, get, set, label) {
  const wrap = el('div', 'seg', { role: 'group', 'aria-label': label });
  const btns = items.map(it => {
    const b = el('button', 'btn toggle', { type: 'button', title: it.label, 'aria-label': it.label });
    b.innerHTML = it.icon ? icon(it.icon) : '';
    if (it.text) { const s = el('span'); s.textContent = it.text; b.appendChild(s); }
    b.addEventListener('click', () => { set(it.id); sync(); refocus(); });
    wrap.appendChild(b);
    return { b, it };
  });
  const sync = () => btns.forEach(({ b, it }) => b.setAttribute('aria-pressed', String(get() === it.id)));
  syncers.push(sync); sync();
  return wrap;
}

// A color row: the five basic colors, then up to three colors that stand out in the document being
// edited (round chips), then "any color". allowNone adds a "no fill" chip first.
const docChipRoom = new WeakMap(); // document -> most document-color chips shown so far
function swatches(colors, get, set, label, { allowNone = false, docs = true } = {}) {
  const wrap = el('div', 'swatch-row', { role: 'group', 'aria-label': label });
  const items = [];
  if (allowNone) items.push(null);
  items.push(...colors);
  const mk = (c, cls, title) => {
    const b = el('button', cls, { type: 'button', title, 'aria-label': title });
    b.style.setProperty('--sw', c === null ? 'transparent' : c);
    b.addEventListener('click', () => { set(c); sync(); refocus(); });
    return { b, c };
  };
  const btns = items.map(c => mk(c, 'swatch' + (c === null ? ' none' : ''), c === null ? t('noFill') : c));
  btns.forEach(x => wrap.appendChild(x.b));
  // The document's own colors live in a slot that is refreshed in place (never by rebuilding the bar), and
  // that keeps the room of the widest set seen in this document, so moving between pages moves nothing.
  let dbtns = [];
  const slot = el('span', 'swatch-docs');
  const fillDocs = () => {
    const dc = docs ? documentColors(3).filter(c => !colors.some(x => x.toUpperCase() === c.toUpperCase())) : [];
    const k = dc.join();
    if (slot.dataset.k === k) return false;
    slot.dataset.k = k;
    dbtns = dc.map(c => mk(c, 'swatch doc', t('color.doc') + ' ' + c));
    slot.replaceChildren(...(dbtns.length ? [el('span', 'swatch-sep', { 'aria-hidden': 'true' }), ...dbtns.map(x => x.b)] : []));
    const room = Math.max(dbtns.length, docChipRoom.get(state.docs) || 0);
    docChipRoom.set(state.docs, room);
    const chip = matchMedia('(pointer: coarse)').matches ? 32 : 24;
    slot.style.minWidth = room ? room * (chip + 4) + 11 + 'px' : '';
    return true;
  };
  if (docs) { fillDocs(); wrap.appendChild(slot); }
  const allBtns = () => [...btns, ...dbtns];
  // "Any color": a rainbow chip that only shows a color once the chosen one is not in the row.
  const custom = el('label', 'swatch custom', { title: t('colorPicker') });
  const input = el('input', 'color-input', { type: 'color', 'aria-label': t('colorPicker') });
  custom.appendChild(input);
  input.addEventListener('input', () => { set(input.value.toUpperCase(), false); sync(); });
  input.addEventListener('change', () => { set(input.value.toUpperCase(), true); sync(); refocus(); });
  wrap.appendChild(custom);
  const sync = () => {
    const cur = get();
    const curU = cur ? String(cur).toUpperCase() : null;
    if (docs && fillDocs()) { /* chips changed in place */ }
    const all = allBtns();
    const inRow = all.some(({ c }) => (c ? c.toUpperCase() : null) === curU);
    all.forEach(({ b, c }) => b.setAttribute('aria-pressed', String((c ? c.toUpperCase() : null) === curU)));
    const own = !!curU && !inRow && /^#[0-9A-F]{6}$/.test(curU);
    custom.dataset.on = String(own);
    if (own) { custom.style.setProperty('--sw', curU); input.value = curU.toLowerCase(); }
    else custom.style.removeProperty('--sw');
  };
  syncers.push(sync); sync();
  return wrap;
}

function rangeCtl(label, min, max, step, get, set, fmt) {
  const id = newId();
  const input = el('input', 'range', { type: 'range', id, min, max, step });
  const out = el('span', 'ctx-label ctx-out');
  const sync = () => { input.value = get(); out.textContent = fmt ? fmt(get()) : String(get()); };
  input.addEventListener('input', () => { set(Number(input.value), false); out.textContent = fmt ? fmt(Number(input.value)) : input.value; });
  input.addEventListener('change', () => set(Number(input.value), true));
  syncers.push(sync); sync();
  return [labelOf(label, id), input, out];
}

function numberCtl(label, min, max, step, get, set) {
  const id = newId();
  const input = el('input', 'input num ctx-num', { type: 'number', id, min, max, step, inputmode: 'decimal' });
  const sync = () => { if (document.activeElement !== input) input.value = String(Math.round(get() * 10) / 10); };
  const clamp = v => Math.max(min, Math.min(max, v));
  input.addEventListener('input', () => { const v = parseFloat(input.value); if (isFinite(v) && v >= min && v <= max) set(v, false); });
  input.addEventListener('change', () => { const v = clamp(parseFloat(input.value) || get()); input.value = String(v); set(v, true); });
  syncers.push(sync); sync();
  return [labelOf(label, id, 'field'), input];
}

function selectCtl(label, options, get, set, cls = '') {
  const id = newId();
  const s = el('select', `select ${cls}`.trim(), { id });
  const groups = new Map();
  for (const o of options) {
    const op = el('option', '', { value: o.value });
    op.textContent = o.label;
    let parent = s;
    if (o.group) {
      if (!groups.has(o.group)) { const g = el('optgroup', '', { label: o.group }); groups.set(o.group, g); s.appendChild(g); }
      parent = groups.get(o.group);
    }
    parent.appendChild(op);
  }
  const sync = () => { s.value = get(); };
  s.addEventListener('change', () => { set(s.value); sync(); refocus(); });
  syncers.push(sync); sync();
  return [labelOf(label, id, 'field'), s];
}

// What the bar is currently editing: the selected items, or the defaults of the active tool.
function source() {
  const items = selectionItems();
  if (items.length) {
    const it = items[0];
    return { obj: it.obj || blockStyle(it), sel: it, count: items.length };
  }
  const tool = viewer.tool;
  if (tool === 'text') return { obj: viewer.textStyle, sel: null, tool };
  if (viewer.opts[tool]) return { obj: viewer.opts[tool], sel: null, tool };
  return null;
}

function applyPatch(patch, commit = true) {
  if (selectionItems().length) { patchSelection(patch, { commitNow: commit }); return; }
  const tool = viewer.tool;
  if (tool === 'text') Object.assign(viewer.textStyle, patch);
  else if (viewer.opts[tool]) { setToolOpts(tool, patch); if ('kind' in patch) renderContext(); } // another shape or symbol brings its own options
}

function objectActions() {
  if (!selectionItems().length) return null;
  return group(
    actionBtn('rotate', t('rotate'), () => { rotateSelection(); }),
    actionBtn('copy', t('duplicate'), () => duplicateSelection()),
    actionBtn('front', t('bringFront'), () => reorderSelection(true)),
    actionBtn('back', t('sendBack'), () => reorderSelection(false)),
    actionBtn('trash', t('delete'), () => { deleteSelection(); }, 'danger'),
  );
}

// Less used controls sit in small popovers so the bar stays on one row. Each button owns its popover.
const pops = [];
function closePara() {
  if (!pops.length) return;
  for (const p of pops) p.hidden = true;
  document.removeEventListener('pointerdown', paraOutside, true);
  bar().querySelectorAll('.pop-btn').forEach(b => b.setAttribute('aria-expanded', 'false'));
}
function clearPops() { closePara(); pops.splice(0).forEach(p => p.remove()); }
function paraOutside(e) { if (e.target.closest('.pop-btn') || pops.some(p => p.contains(e.target))) return; closePara(); }

function popoverMenu({ label, iconName, title, cls = '', popCls = '', on = false, id }, parts) {
  const pop = el('div', `menu pop ${popCls}`.trim(), { role: 'dialog', 'aria-label': title, id });
  pop.hidden = true;
  pop.append(...parts);
  document.body.appendChild(pop);
  pops.push(pop);
  const btn = el('button', `btn pop-btn ${cls}`.trim(), { type: 'button', 'aria-haspopup': 'dialog', 'aria-expanded': 'false', title });
  btn.dataset.on = String(on);
  btn.innerHTML = icon(iconName);
  const span = el('span'); span.textContent = label; btn.appendChild(span);
  btn.addEventListener('click', () => {
    const wasOpen = !pop.hidden;
    closePara();
    if (wasOpen) return;
    const r = btn.getBoundingClientRect();
    pop.hidden = false;
    const w = pop.offsetWidth;
    const rtl = document.documentElement.dir === 'rtl';
    pop.style.insetInlineEnd = 'auto';
    pop.style.left = `${Math.max(8, Math.min(rtl ? r.right - w : r.left, innerWidth - w - 8))}px`;
    pop.style.top = `${r.bottom + 4}px`;
    btn.setAttribute('aria-expanded', 'true');
    document.addEventListener('pointerdown', paraOutside, true);
    const first = pop.querySelector('input:not([type=range]), button');
    if (first && pop.classList.contains('tlink-pop')) first.focus();
  });
  pop.onkeydown = e => { if (e.key === 'Escape') { e.stopPropagation(); closePara(); btn.focus(); } };
  return group(btn);
}
const popRow = (label, ...ctl) => { const r = el('div', 'pop-row'); const l = el('span', 'pop-label'); l.textContent = label; r.append(l, ...ctl); return r; };
const paragraphMenu = (...parts) => popoverMenu({ label: t('paragraph'), iconName: 'alignLeft', title: t('paragraphTitle'), cls: 'para-btn', id: 'paraPop' }, parts);

// ---- Fonts: bundled, grouped by script, plus the ones the user adds ----------------
const ADD_FONT = '__add';
function fontOptions(lang) {
  const latin = PICKER_ORDER.filter(id => FAMILIES[id].script === 'latin');
  const arabic = PICKER_ORDER.filter(id => FAMILIES[id].script === 'arabic');
  const mine = customFamilies().map(f => f.id);
  const item = selectionItems()[0];
  const original = item?.block?.originalFont || item?.obj?.replaces?.original;
  const embedded = item?.block?.fontMatch.family || item?.obj?.replaces?.family || item?.obj?.family;
  const opt = (id, group) => ({ value: id, label: touchUI() ? FAMILIES[id].name || FAMILIES[id].css : describeFamily(id, lang), group });
  return [
    ...(FAMILIES[embedded]?.embedded ? [opt(embedded, t('font.pdf'))] : []),
    ...(original && window.queryLocalFonts ? [{ value: '__device', label: t('font.local'), group: t('font.pdf') }] : []),
    ...latin.map(id => opt(id, t('fontGroupLatin'))),
    ...arabic.map(id => opt(id, t('fontGroupArabic'))),
    ...mine.map(id => opt(id, t('fontGroupMine'))),
    { value: ADD_FONT, label: t('addFont'), group: t('fontGroupMine') },
  ];
}

let fontInput = null;
function pickFontFiles() {
  if (!fontInput) {
    fontInput = el('input', '', { type: 'file', accept: '.ttf,.otf,.woff', multiple: '', hidden: '', 'aria-hidden': 'true', tabindex: '-1' });
    fontInput.addEventListener('change', async () => {
      const files = [...fontInput.files];
      fontInput.value = '';
      if (!files.length) return;
      const { ids, errors } = await addFontFiles(files);
      for (const e of errors) toast(t(e.reason === 'outlines' ? 'fontOutlines' : 'fontBad', { name: e.name }), { error: true });
      if (ids.length) {
        toast(t('fontAdded', { name: describeFamily(ids[0], getLang()) }), { ms: 2800 });
        renderContext(true);
        applyPatch({ family: ids[0] });
        renderContext(true);
      }
    });
    document.body.appendChild(fontInput);
  }
  fontInput.click();
}

function textControls({ flat = false } = {}) {
  const src = () => (source() || {}).obj || viewer.textStyle;
  const lang = getLang();
  const fam = selectCtl(t('font'), fontOptions(lang), () => src().family, async v => {
    if (v === ADD_FONT) return pickFontFiles();
    if (v === '__device') {
      const it = selectionItems()[0];
      const id = await matchDeviceFont(it.block?.originalFont || it.obj?.replaces?.original).catch(() => null);
      if (!id) { toast(t('font.unavailable')); return; }
      const current = selectionItems()[0];
      if (!current || (it.block || it.obj) !== (current.block || current.obj)) return;
      renderContext(true);
      v = id;
    }
    applyPatch({ family: v });
  }, 'font-select');
  const size = numberCtl(t('size'), 4, 400, 0.5, () => src().size, (v, c) => applyPatch({ size: v }, c));
  const styles = el('div', 'seg', { role: 'group', 'aria-label': t('font') });
  const b = toggleBtn('<span class="letter-b" aria-hidden="true">B</span>', t('bold'), () => src().bold, v => applyPatch({ bold: v }));
  const i = toggleBtn('<span class="letter-i" aria-hidden="true">I</span>', t('italic'), () => src().italic, v => applyPatch({ italic: v }));
  const u = toggleBtn('<span class="letter-u" aria-hidden="true">U</span>', t('underline'), () => src().underline, v => applyPatch({ underline: v }));
  [b, i, u].forEach(x => { x.classList.remove('icon-btn'); x.classList.add('fmt-btn'); });
  styles.append(b, i, u);
  const colors = swatches(PALETTE, () => src().color, (c, commit) => applyPatch({ color: c }, commit), t('color'));
  // In an Arabic interface the row starts at the right, so the buttons are listed right-first:
  // right, center, left, and right-to-left before left-to-right.
  const ar = getLang() === 'ar';
  const inOrder = list => (ar ? list.slice().reverse() : list);
  const resolveDir = o => (o.dir === 'rtl' || o.dir === 'ltr' ? o.dir : (typeof o.text === 'string' ? effectiveDir(o) : null));
  const resolveAlign = o => (['left', 'right', 'center'].includes(o.align) ? o.align : (typeof o.text === 'string' ? physicalAlign(o) : null));
  const align = segment(inOrder([
    { id: 'left', icon: 'alignLeft', label: t('alignLeft') },
    { id: 'center', icon: 'alignCenter', label: t('alignCenter') },
    { id: 'right', icon: 'alignRight', label: t('alignRight') },
  ]), () => resolveAlign(src()), v => applyPatch({ align: src().align === v ? 'auto' : v }), t('alignment'));
  const dir = segment(inOrder([
    { id: 'ltr', icon: 'ltr', label: t('dirLtr') },
    { id: 'rtl', icon: 'rtl', label: t('dirRtl') },
  ]), () => resolveDir(src()), v => applyPatch({ dir: src().dir === v ? 'auto' : v }), t('direction'));
  const lhParts = rangeCtl(t('lineHeight'), 1, 2.4, 0.05, () => src().lineHeight, (v, c) => applyPatch({ lineHeight: v }, c), v => v.toFixed(2));
  const lhRow = popRow(t('lineHeight'), group(lhParts[1], lhParts[2]));
  const alignRow = popRow(t('alignment'), align);
  const dirRow = popRow(t('direction'), dir);
  const items = selectionItems();
  const link = items.length === 1 && (items[0].block || (items[0].obj && items[0].obj.type === 'text')) ? textLinkMenu(src) : null;
  if (flat) return [group(fam, size, styles), group(colors), group(alignRow, dirRow), group(lhRow), link];
  return [group(fam, size, styles), group(colors), paragraphMenu(alignRow, dirRow, lhRow), link];
}

// Make the selected text open a web address when it is pressed in the saved PDF.
function textLinkMenu(src) {
  const cur = () => (src().link || '');
  const id = newId();
  const input = el('input', 'input', { type: 'url', id, inputmode: 'url', autocomplete: 'off', autocapitalize: 'off', spellcheck: 'false', placeholder: t('link.placeholder'), dir: 'ltr', 'aria-label': t('tlink.address') });
  input.value = cur();
  const apply = () => {
    const url = normalizeUrl(input.value);
    if (!url) { if (cur()) removeIt(); return; }
    const patch = { link: url };
    if (!cur() && style.checked) { patch.underline = true; patch.color = '#1F4E9C'; }
    patchSelection(patch);
    input.value = url;
    toast(t('tlink.set'), { ms: 3500 });
    closePara();
  };
  const removeIt = () => { patchSelection({ link: '' }); input.value = ''; toast(t('tlink.removed'), { ms: 2200 }); closePara(); };
  input.addEventListener('keydown', e => { if (e.key === 'Enter') { e.preventDefault(); apply(); } });
  const go = el('button', 'btn small primary', { type: 'button' });
  go.textContent = t('tlink.apply');
  go.addEventListener('click', apply);
  const row = el('div', 'tlink-row'); row.append(input, go);
  const style = el('input', '', { type: 'checkbox' }); style.checked = true;
  const styleLabel = el('label', 'check'); const sp = el('span'); sp.textContent = t('tlink.style'); styleLabel.append(style, sp);
  const open = el('button', 'btn small', { type: 'button' });
  open.textContent = t('tlink.open');
  open.addEventListener('click', () => { const u = normalizeUrl(input.value) || cur(); if (u) window.open(u, '_blank', 'noopener'); });
  const rm = el('button', 'btn small danger', { type: 'button' });
  rm.textContent = t('tlink.remove');
  rm.addEventListener('click', removeIt);
  const foot = el('div', 'tlink-foot'); foot.append(open, rm);
  const hint2 = el('p', 'muted small'); hint2.textContent = t('tlink.hint');
  const lab = labelOf(t('tlink.address'), id, 'pop-label');
  return popoverMenu({ label: t('tlink.btn'), iconName: 'link', title: t('tlink.title'), cls: 'link-pop-btn', popCls: 'tlink-pop', on: !!cur() }, [lab, row, styleLabel, foot, hint2]);
}

// Which bundled font stands in for the document's own font. Shown in the status bar so the
// toolbar keeps room for the controls.
function fontInfoText() {
  const items = selectionItems();
  const first = items[0];
  if (items.length !== 1 || (!first.block && !first.obj.replaces)) return '';
  const original = (first.block ? first.block.originalFont : first.obj.replaces.original)?.replace(/^[A-Z]{6}\+/, '');
  const f = source();
  const fam = f && f.obj ? f.obj.family : '';
  if (!fam || first.block && first.block.corrupt) return '';
  const font = describeFamily(fam, getLang());
  const match = first.block?.fontMatch.reason || first.obj?.replaces.match;
  const id = first.block?.fontMatch.family || first.obj?.replaces.family;
  if (fam === id && ['embedded', 'bundled', 'custom'].includes(match)) {
    const covers = FAMILIES[fam]?.covers;
    const partial = covers && [...(first.block || first.obj).text].some(c => !/\s/.test(c) && !covers(c.codePointAt(0)));
    return t(partial ? 'font.partial' : 'font.exact', { font: original || font });
  }
  return original ? t('font.approx', { orig: original, font }) : t('fontUsingNone', { font });
}

// Removing a picture's background: one button, a strength slider, and a way back.
const bgOpts = { strength: 45, enclosed: false };
function imageControls(o) {
  const parts = [];
  const btn = el('button', 'btn small primary', { type: 'button' });
  const run = async () => {
    btn.disabled = true; btn.setAttribute('aria-busy', 'true');
    btn.textContent = t('bgWorking');
    try {
      const frac = await removeImageBackground(o, bgOpts);
      if (frac === undefined) { /* Operation was superseded by undo or another edit. */ }
      else if (frac === null) toast(t('bgFail'), { error: true });
      else if (frac < 0.003) toast(t('bgNone'));
      else toast(t('bgDone', { pct: Math.round(frac * 100) }), { ms: 2500 });
    } catch (e) { console.error(e); toast(t('bgFail'), { error: true }); }
    btn.disabled = false; btn.removeAttribute('aria-busy');
    syncBtn();
  };
  const syncBtn = () => { btn.textContent = o.origAsset ? t('bgAgain') : t('removeBg'); };
  btn.addEventListener('click', run);
  syncBtn();
  const strength = rangeCtl(t('bgStrength'), 5, 95, 5, () => (o.bg ? o.bg.strength : bgOpts.strength), (v, c) => { bgOpts.strength = v; if (c && o.origAsset) run(); }, v => v + '%');
  const holes = toggleBtn('<span aria-hidden="true">+</span>', t('bgEnclosed'), () => bgOpts.enclosed, v => { bgOpts.enclosed = v; if (o.origAsset) run(); });
  holes.classList.remove('icon-btn'); holes.classList.add('fmt-btn', 'wide');
  holes.append(' ' + t('bgEnclosedShort'));
  const restore = el('button', 'btn small', { type: 'button' });
  restore.textContent = t('bgRestore');
  restore.addEventListener('click', () => restoreImageBackground(o));
  const syncRestore = () => { restore.hidden = !o.origAsset; };
  syncers.push(syncRestore); syncRestore();
  parts.push(group(btn, restore));
  parts.push(group(...strength));
  parts.push(group(holes));
  return parts;
}


// ---- Date stamps: pick a day, calendar, format, language and digits ----------------------------
// Used by the Shapes tool (what the next stamp will say) and by a selected stamp (what it says now).
function dateControls(get, setRaw, { showHint = false } = {}) {
  const ui = getLang();
  const set = p => { setRaw(p); refresh(); };
  const refresh = () => { buildField(); fmtSync(); prevSync(); };
  const cur = () => ({ ...get(), iso: get().iso || todayISO(), lang: get().lang || ui });
  const field = el('div', 'ctx-group date-field');
  const lab = labelOf(t('date.label'), null, 'field'); lab.removeAttribute('for');
  // The date opens a calendar in the chosen system, Gregorian or Hijri.
  const trig = el('button', 'btn date-trigger', { type: 'button', 'aria-haspopup': 'dialog', title: t('cal.pick') });
  const trigText = el('span', 'dt-text');
  trig.append(trigText);
  trig.insertAdjacentHTML('beforeend', icon('calendar'));
  trig.addEventListener('click', () => {
    const s0 = cur();
    openCalendar({ anchor: trig, cal: s0.cal, iso: s0.iso, lang: ui, digits: s0.digits, onPick: iso => set({ iso }) });
  });
  const todayBtn = el('button', 'btn small', { type: 'button', title: t('date.today') });
  todayBtn.textContent = t('date.today');
  todayBtn.addEventListener('click', () => set({ iso: todayISO() }));
  field.append(lab, trig, todayBtn);
  const buildField = () => { const s0 = cur(); trigText.textContent = formatStamp(s0, ui); trigText.lang = s0.lang; trigText.dir = s0.lang === 'ar' ? 'rtl' : 'ltr'; };
  buildField();
  syncers.push(buildField);

  const cal = segment([
    { id: 'gregory', text: t('date.gregorian'), label: t('date.gregorian') },
    { id: 'hijri', text: t('date.hijri'), label: t('date.hijri') },
  ], () => cur().cal, v => set({ cal: v }), t('date.cal'));
  cal.classList.add('seg-text');

  const fmtId = newId();
  const fmt = el('select', 'select date-format', { id: fmtId });
  const fmtSync = () => {
    const s = cur();
    const list = formatsFor(s.lang);
    const sig = list.join() + s.cal + s.lang + s.digits + s.iso;
    if (fmt.dataset.sig !== sig) {
      fmt.dataset.sig = sig; fmt.replaceChildren();
      for (const f of list) { const o = el('option', '', { value: f }); o.textContent = formatStamp({ ...s, fmt: f }, ui); o.lang = s.lang; fmt.appendChild(o); }
    }
    fmt.value = list.includes(s.fmt) ? s.fmt : list[0];
    if (!list.includes(s.fmt)) setRaw({ fmt: list[0] });
  };
  fmt.addEventListener('change', () => set({ fmt: fmt.value }));
  syncers.push(fmtSync); fmtSync();

  const lang = segment([
    { id: 'en', text: 'English', label: 'English' },
    { id: 'ar', text: 'العربية', label: 'العربية' },
  ], () => cur().lang, v => { set({ lang: v }); }, t('date.lang'));
  lang.classList.add('seg-text');
  const digits = segment([
    { id: 'latn', text: '123', label: t('date.digitsLatin') },
    { id: 'arab', text: '١٢٣', label: t('date.digitsArabic') },
  ], () => cur().digits, v => set({ digits: v }), t('date.digits'));
  digits.classList.add('seg-text');

  const prev = el('span', 'date-preview');
  const prevSync = () => { const s = cur(); prev.textContent = formatStamp(s, ui); prev.lang = s.lang; prev.dir = s.lang === 'ar' ? 'rtl' : 'ltr'; };
  syncers.push(prevSync); prevSync();

  const out = [field, group(labelOf(t('date.cal'), null, 'field'), cal), group(labelOf(t('date.format'), fmtId, 'field'), fmt), group(labelOf(t('date.lang'), null, 'field'), lang, digits), group(prev)];
  if (showHint && !matchMedia('(max-width: 860px)').matches) out.push(hint('hint.date'));
  return out;
}

let linkInput = null;
let uiActions = {};
const hint = key => { const h = el('span', 'ctx-hint'); h.textContent = hintText(key); return group(h); };

function opacityCtl(get, set) {
  return group(rangeCtl(t('opacity'), 0.1, 1, 0.05, get, set, v => Math.round(v * 100) + '%'));
}

function build() {
  const root = bar();
  syncers = [];
  root.replaceChildren();
  clearPops();
  const items = selectionItems();
  const tool = viewer.tool;
  const parts = [];

  if (items.length) {
    const textual = isTextual(items);
    const single = items.length === 1 ? items[0] : null;
    const o = single && single.obj;
    if (items.length > 1) {
      const n = el('span', 'ctx-count');
      n.textContent = t('nSelected', { n: items.length });
      parts.push(group(n));
    }
    if (viewer.editing) {
      const done = actionBtn('check', t('edit.done'), endEdit, 'edit-done');
      parts.push(group(done));
    } else if (single?.block) {
      const review = actionBtn('scan', t('review.title'), reviewSelected, 'review-btn');
      if (single.block.corrupt) {
        review.classList.remove('icon-btn');
        review.append(t('review.title'));
      }
      parts.push(group(review));
    } else if (o?.replaces && !o.replaces.scan) {
      parts.push(group(actionBtn('undo', t('edit.restore'), restoreOriginal)));
    }
    if (items.length === 1 && items[0].block && items[0].block.corrupt) {
      const note = el('span', 'ctx-hint');
      note.textContent = t('textLost');
      parts.push(group(note));
    } else if (textual) {
      if (o && o.type === 'text' && o.stamp) parts.push(...dateControls(() => o.stamp, p => { const st = { ...o.stamp, ...p }; st.iso = st.iso || todayISO(); st.lang = st.lang || getLang(); patchSelection({ stamp: st, text: formatStamp(st, getLang()), dir: stampDir(st, getLang()) }); }));
      parts.push(...textControls());
    } else if (o && (o.type === 'path' || o.type === 'signature')) {
      const signature = o.type === 'signature';
      const colors = group(swatches(PALETTE, () => o.stroke, (c, commit) => applyPatch({ stroke: c }, commit), t('color')));
      const thickness = group(rangeCtl(signature ? t('sign.thickness') : t('width'), signature ? (o.filled ? 0 : 0.25) : 1, 24, signature ? 0.25 : 0.5, () => o.width, (v, c) => applyPatch({ width: v }, c), v => v + 'pt'));
      parts.push(...(signature && touchUI() ? [thickness, colors] : [colors, thickness]));
      parts.push(opacityCtl(() => o.opacity ?? 1, (v, c) => applyPatch({ opacity: v }, c)));
    } else if (o && o.type === 'shape') {
      parts.push(group(labelOf(t('stroke')), swatches(PALETTE, () => o.stroke, (c, commit) => applyPatch({ stroke: c }, commit), t('stroke'))));
      parts.push(group(labelOf(t('fill')), swatches(PALETTE, () => o.fill, (c, commit) => applyPatch({ fill: c }, commit), t('fill'), { allowNone: true })));
      parts.push(group(rangeCtl(t('width'), 0, 24, 0.5, () => o.width, (v, c) => applyPatch({ width: v }, c), v => v + 'pt')));
      parts.push(opacityCtl(() => o.opacity ?? 1, (v, c) => applyPatch({ opacity: v }, c)));
      if (o.kind !== 'line') {
        const tb = el('button', 'btn small', { type: 'button', title: t('textInShapeTitle') });
        tb.innerHTML = icon('text');
        const ts = el('span'); ts.textContent = t('textInShape'); tb.appendChild(ts);
        tb.addEventListener('click', () => editShapeText());
        parts.push(group(tb));
      }
    } else if (o && o.type === 'link') {
      parts.push(...linkControls(o));
    } else if (o && o.type === 'markup') {
      parts.push(group(segment(markupModes(), () => o.mode, v => applyPatch({ mode: v }), t('mode'))));
      parts.push(group(swatches(MARK_COLORS.concat(['#BF3B24', '#17262E']), () => o.color, (c, commit) => applyPatch({ color: c }, commit), t('color'), { docs: false })));
    } else if (o && o.type === 'qr') {
      parts.push(group(swatches(['#000000', '#17262E', '#1F4E9C', '#1E7B4F', '#BF3B24'], () => o.color, (c, commit) => applyPatch({ color: c }, commit), t('color'), { docs: false })));
      const u = el('span', 'ctx-hint qr-url'); u.textContent = o.url; u.dir = 'ltr';
      parts.push(group(u));
    } else if (o && o.type === 'mark') {
      parts.push(group(segment(markKinds(), () => o.kind, v => applyPatch({ kind: v }), t('shape.symbols'))));
      parts.push(group(swatches(PALETTE, () => o.color, (c, commit) => applyPatch({ color: c }, commit), t('color'))));
    } else if (o && o.type === 'image') {
      parts.push(...imageControls(o));
      parts.push(opacityCtl(() => o.opacity ?? 1, (v, c) => applyPatch({ opacity: v }, c)));
    } else if (!o) {
      parts.push(opacityCtl(() => (source().obj.opacity ?? 1), (v, c) => applyPatch({ opacity: v }, c)));
    }
    if (!viewer.editing && !single?.block?.corrupt) parts.push(objectActions());
    else if (single?.block?.corrupt) parts.push(group(actionBtn('trash', t('delete'), deleteSelection, 'danger')));
    if (tool === 'select' && !viewer.editing && touchUI()) parts.push(multiControls());
  } else if (tool === 'select' && state.pages.length) {
    parts.push(hint('hint.select'));
    if (touchUI()) parts.push(multiControls());
  } else if (tool === 'scan') {
    parts.push(hint('hint.scan'));
  } else if (tool === 'pan') {
    parts.push(hint('hint.pan'));
  } else if (tool === 'text') {
    parts.push(...textControls());
  } else if (tool === 'draw') {
    parts.push(group(swatches(PALETTE, () => viewer.opts.draw.stroke, (c, commit) => applyPatch({ stroke: c }, commit), t('color'))));
    parts.push(group(rangeCtl(t('width'), 1, 24, 0.5, () => viewer.opts.draw.width, (v) => applyPatch({ width: v }), v => v + 'pt')));
    parts.push(opacityCtl(() => viewer.opts.draw.opacity ?? 1, v => applyPatch({ opacity: v })));
  } else if (tool === 'markup') {
    parts.push(group(segment(markupModes(), () => viewer.opts.markup.mode, v => applyPatch({ mode: v }), t('mode'))));
    parts.push(group(swatches(MARK_COLORS.concat(['#BF3B24', '#17262E']), () => viewer.opts.markup.color, (c, commit) => applyPatch({ color: c }, commit), t('color'), { docs: false })));
  } else if (tool === 'shape') {
    parts.push(group(segment(shapeKinds(), () => viewer.opts.shape.kind, v => applyPatch({ kind: v }), t('shape.shapes')), segment(symbolKinds(), () => viewer.opts.shape.kind, v => applyPatch({ kind: v }), t('shape.symbols'))));
    if (isSymbolKind(viewer.opts.shape.kind)) {
      if (viewer.opts.shape.kind !== 'date') parts.push(group(swatches(PALETTE, () => viewer.opts.mark.color, c => setToolOpts('mark', { color: c }), t('color'))));
      else parts.push(...dateControls(() => viewer.opts.date, p => setToolOpts('date', p), { showHint: true }));
    } else {
      parts.push(group(labelOf(t('stroke')), swatches(PALETTE, () => viewer.opts.shape.stroke, (c, commit) => applyPatch({ stroke: c }, commit), t('stroke'))));
      parts.push(group(labelOf(t('fill')), swatches(PALETTE, () => viewer.opts.shape.fill, (c, commit) => applyPatch({ fill: c }, commit), t('fill'), { allowNone: true })));
      parts.push(group(rangeCtl(t('width'), 1, 24, 0.5, () => viewer.opts.shape.width, v => applyPatch({ width: v }), v => v + 'pt')));
    }
  } else if (tool === 'link') {
    parts.push(...linkControls(null));
  } else {
    parts.push(hint(state.pages.length ? 'hint.select' : 'privacyNote'));
  }
  root.append(...parts.filter(Boolean));
  [...root.children].forEach((c, i) => c.style.setProperty('--i', Math.min(i, 7)));
}

// Guidance wording follows the device: touch screens tap, others click.
const touchUI = () => matchMedia('(pointer: coarse)').matches;
function hintText(key) {
  if (touchUI() && (key === 'hint.select' || key === 'hint.text' || key === 'hint.shapeText' || key === 'hint.pan')) return t(key + '.touch');
  return t(key);
}

// Selecting several things: a switch for touch screens (where there is no Ctrl key) and select all.
function multiControls() {
  const multi = toggleBtn('<span aria-hidden="true">+</span>', t('multiSelect'), () => viewer.multiMode, v => setMultiMode(v));
  multi.classList.remove('icon-btn'); multi.classList.add('fmt-btn', 'multi-btn');
  multi.append(' ' + t('multiSelectShort'));
  const all = el('button', 'btn small', { type: 'button', title: t('selectAllTitle') });
  all.textContent = t('selectAll');
  all.addEventListener('click', () => selectAll());
  return group(multi, all);
}

function markupModes() {
  return [
    { id: 'highlight', icon: 'highlight', label: t('markup.highlight') },
    { id: 'underline', text: 'U', label: t('markup.underline') },
    { id: 'strike', text: 'S', label: t('markup.strike') },
  ];
}
function markKinds() {
  return ['check', 'cross', 'dot', 'circle', 'dash'].map(k => ({ id: k, icon: k, label: t('mark.' + k) }));
}
function shapeKinds() {
  return ['rect', 'ellipse', 'triangle', 'line', 'arrow'].map(k => ({ id: k, icon: k, label: t('shape.' + k) }));
}
function symbolKinds() {
  return SYMBOL_KINDS.map(k => ({ id: k, icon: k === 'date' ? 'calendar' : k, label: t('mark.' + k) }));
}

// A selected shape counts as text only while its text is being typed.
const isTextual = items => items.some(i => i.block || i.obj.type === 'text') || !!(viewer.editing && viewer.editing.shape);

// Web address controls: the Link tool's field, and the selected link area.
function linkControls(o) {
  const id = newId();
  const input = el('input', 'input link-input', { type: 'url', id, inputmode: 'url', autocomplete: 'off', autocapitalize: 'off', spellcheck: 'false', placeholder: t('link.placeholder'), dir: 'ltr', 'aria-label': t('link.address') });
  input.value = o ? o.url : viewer.opts.link.url;
  const set = v => { if (o) o.url = normalizeUrl(v); else viewer.opts.link.url = v; };
  input.addEventListener('input', () => { if (!o) set(input.value); });
  input.addEventListener('change', () => { set(input.value); if (o) { patchSelection({ url: o.url }); input.value = o.url; } });
  input.addEventListener('keydown', e => { if (e.key === 'Enter') { e.preventDefault(); input.dispatchEvent(new Event('change')); input.blur(); } });
  linkInput = input;
  const qr = el('button', 'btn small', { type: 'button', title: t('link.qrTitle') });
  qr.innerHTML = icon('qr');
  const qs = el('span'); qs.textContent = t('link.qr'); qr.appendChild(qs);
  qr.addEventListener('click', () => {
    const url = normalizeUrl(input.value);
    if (!url) { toast(t('link.needUrl')); input.focus(); return; }
    uiActions.addQr(url);
  });
  const parts = [group(labelOf(t('link.address'), id, 'field'), input), group(qr)];
  if (o) {
    const open = el('button', 'btn small', { type: 'button', title: t('link.openTitle') });
    open.textContent = t('link.open');
    open.addEventListener('click', () => window.open(o.url, '_blank', 'noopener'));
    parts.push(group(open));
    parts.push(objectActions());
  } else if (!matchMedia('(max-width: 860px)').matches) {
    parts.push(hint('hint.link'));
  }
  return parts;
}

// Undo and redo replace objects with fresh copies; controls built around the old copy must be rebuilt.
const identities = new WeakMap();
let identitySeq = 0;
const identity = o => { if (!identities.has(o)) identities.set(o, ++identitySeq); return identities.get(o); };

function contextKey() {
  const items = selectionItems();
  let part = '0';
  if (items.length) {
    const textual = isTextual(items);
    part = textual ? (items.length === 1 && items[0].block && items[0].block.corrupt ? 'X' : '') + (items.length === 1 && items[0].obj && items[0].obj.stamp ? 'D' + identity(items[0].obj) : '') + `T${items.length}${items.length === 1 && (items[0].block || items[0].obj.replaces) ? 'n' : ''}` : (items.length === 1 ? items[0].obj.id + items[0].obj.type + identity(items[0].obj) : 'M' + items.length);
  }
  const first = items[0];
  const original = first?.block?.fontMatch.family || first?.obj?.replaces?.family;
  return [viewer.tool, part, first?.block ? 'block' : '', first?.obj?.replaces?.scan ? 'scan' : '', original || '', viewer.tool === 'shape' ? (isSymbolKind(viewer.opts.shape.kind) ? (viewer.opts.shape.kind === 'date' ? 'D' : 'S') : 'F') : '', viewer.editing ? 'e' : '', getLang(), state.pages.length ? 1 : 0].join('|');
}

export function renderContext(force = false) {
  const key = contextKey();
  if (!force && key === lastKey) { syncers.forEach(fn => fn()); updateStatus(); return; }
  lastKey = key;
  bar().scrollLeft = 0;
  build();
  updateStatus();
}

// ---------------------------------------------------------------------------
// Tool rail
// ---------------------------------------------------------------------------

export function initRail(actions) {
  const rail = $('rail');
  const buttons = [...rail.querySelectorAll('.tool')];
  const ind = el('span', 'rail-ind', { 'aria-hidden': 'true' });
  rail.prepend(ind);
  const place = (glide = true) => {
    const on = buttons.find(b => b.getAttribute('aria-pressed') === 'true');
    if (!on || !on.offsetWidth) { ind.classList.remove('on'); return; }
    ind.classList.toggle('glide', glide);
    ind.style.setProperty('--x', on.offsetLeft + 'px'); ind.style.setProperty('--y', on.offsetTop + 'px');
    ind.style.setProperty('--w', on.offsetWidth + 'px'); ind.style.setProperty('--h', on.offsetHeight + 'px');
    ind.classList.add('on');
  };
  const setPressed = name => { buttons.forEach(b => b.setAttribute('aria-pressed', String(b.dataset.tool === name))); place(true); };
  new ResizeObserver(() => place(false)).observe(rail);
  document.fonts.ready.then(() => place(false));
  onLang(() => requestAnimationFrame(() => place(false)));
  const activate = name => {
    if (!state.pages.length) return;
    if (name === 'image') { actions.pickImage(); return; }
    if (name === 'sign') { actions.openSign(); return; }
    setTool(name);
  };
  buttons.forEach(b => b.addEventListener('click', () => activate(b.dataset.tool)));
  viewer.hooks.onTool = name => { setPressed(name); renderContext(); };
  viewer.hooks.onToolKey = activate;
  return {
    setEnabled(on) { buttons.forEach(b => { b.disabled = !on; }); },
  };
}

// ---------------------------------------------------------------------------
// Status, page indicator, history buttons, shell
// ---------------------------------------------------------------------------

// The status bar carries guidance the context bar does not already show.
function updateStatus() {
  const node = $('statusHint');
  if (!node) return;
  const contextShowsHint = !!bar().querySelector('.ctx-hint');
  let text = '';
  if (state.pages.length) {
    const info = fontInfoText();
    if (info) text = info;
    else if (viewer.editing) text = t('hint.editing');
    else {
      const sel = selectionItems();
      if (sel.length === 1 && sel[0].obj && sel[0].obj.type === 'shape' && sel[0].obj.kind !== 'line') text = hintText('hint.shapeText');
      else if (!contextShowsHint && !sel.length) text = hintText('hint.' + viewer.tool);
    }
  }
  node.textContent = text;
}

function initStatus() {
  const bar2 = $('statusbar');
  bar2.innerHTML = '<span id="statusHint"></span><span class="spacer"></span><span id="statusPage"></span>';
  viewer.hooks.onStatus = () => updateStatus();
  viewer.hooks.onPage = i => {
    $('statusPage').textContent = state.pages.length ? t('pageIndicator', { n: i + 1, total: state.pages.length }) : '';
    markCurrent(i); scrollThumbIntoView(i);
    renderContext(); // each page can offer its own colors
  };
}

function updateHistoryButtons() {
  $('undoBtn').disabled = !canUndoEdit();
  $('redoBtn').disabled = !canRedoEdit();
  renderFileName();
}

// ---- File name: shown as it will be saved, and renamed in place -------------------------------
// Until the user types a name, the saved file is "<name>-edited.pdf" (the muted tail says so);
// once they do, it is exactly what they typed and the name is marked as chosen.
function renderFileName() {
  const fn = $('fileName');
  if (fn.querySelector('input')) return;
  const has = !!state.name;
  const base = (state.name || '').replace(/\.pdf$/i, '');
  fn.disabled = !has;
  fn.dataset.dirty = String(isDirty() || hasPendingEdit());
  fn.dataset.renamed = String(!!state.nameCustom);
  fn.replaceChildren();
  if (!has) return;
  const b = el('span', 'fn-base', { dir: 'auto' }); b.textContent = base;
  const x = el('span', 'fn-ext'); x.textContent = state.nameCustom ? '.pdf' : '-edited.pdf';
  const pen = el('span', 'fn-pen'); pen.innerHTML = icon('pen');
  fn.append(b, x, pen);
  fn.title = state.nameCustom ? t('renameSet', { name: base + '.pdf' }) : t('renameHint', { name: base + '-edited.pdf' });
  fn.setAttribute('aria-label', t('renameFile') + ': ' + base + (state.nameCustom ? '.pdf' : '-edited.pdf'));
}

function initFileName(onRename) {
  const fn = $('fileName');
  fn.addEventListener('click', () => {
    if (fn.querySelector('input') || !state.name) return;
    const base = state.name.replace(/\.pdf$/i, '');
    const input = el('input', 'fn-input', { type: 'text', value: base, maxlength: '120', 'aria-label': t('renameFile'), enterkeyhint: 'done', autocomplete: 'off', spellcheck: 'false' });
    const suffix = el('span', 'fn-ext'); suffix.textContent = '.pdf';
    fn.replaceChildren(input, suffix);
    let closed = false;
    const finish = save => {
      if (closed) return;
      closed = true;
      const raw = input.value.trim().replace(/[\\/:*?"<>|\u0000-\u001f]+/g, '').replace(/\.pdf$/i, '').trim();
      let msg = null;
      if (save && raw && raw !== base) {
        state.name = raw + '.pdf';
        state.nameCustom = true;
        msg = t('renameDone', { name: state.name });
        onRename?.(state.name);
      }
      else if (save && !raw) msg = t('renameEmpty');
      input.replaceWith(); // leave the DOM tidy before the name is redrawn
      renderFileName();
      if (msg) toast(msg, { ms: 3500 });
      fn.focus({ preventScroll: true });
    };
    input.addEventListener('keydown', e => {
      e.stopPropagation();
      if (e.key === 'Enter') { e.preventDefault(); finish(true); }
      else if (e.key === 'Escape') { e.preventDefault(); finish(false); }
    });
    input.addEventListener('blur', () => finish(true));
    input.focus(); input.select();
  });
}

export function updateShell() {
  const has = state.pages.length > 0;
  $('app').dataset.state = has ? 'ready' : 'empty';
  $('downloadBtn').disabled = !has;
  $('dlMenuBtn').disabled = !has;
  $('findBtn').disabled = $('printBtn').disabled = $('pageNumsBtn').disabled = !has;
  updateHistoryButtons();
  renderContext(); // the bar is rebuilt only when what it offers changes, never just because the file or page did
  window.dispatchEvent(new Event('qalam:shell')); // the tab strip follows the file name
}

// ---------------------------------------------------------------------------
// Phone top bar: the less used actions live in one menu
// ---------------------------------------------------------------------------

function initMoreMenu(actions) {
  const btn = $('moreBtn'), box = $('moreMenuBox');
  const close = (refocus = true) => {
    if (box.hidden) return;
    box.hidden = true; btn.setAttribute('aria-expanded', 'false');
    document.removeEventListener('pointerdown', outside, true);
    if (refocus) btn.focus();
  };
  const outside = e => { if (!box.contains(e.target) && !btn.contains(e.target)) close(false); };
  const item = (iconName, label, fn, { disabled = false } = {}) => {
    const b = el('button', 'menu-item', { type: 'button', role: 'menuitem' });
    b.innerHTML = icon(iconName);
    const span = el('span'); span.textContent = label; b.appendChild(span);
    b.disabled = disabled;
    b.addEventListener('click', () => { close(false); fn(); });
    return b;
  };
  const open = () => {
    const has = state.pages.length > 0;
    box.replaceChildren(
      item('open', t('open'), () => actions.pickFile()),
      item('search', t('find'), () => actions.find(), { disabled: !has }),
      item('scan', t('tool.scan'), () => setTool('scan'), { disabled: !has }),
      item('print', t('print'), () => actions.print(), { disabled: !has }),
      item('zoomIn', t('zoomIn'), () => zoomBy(1.25), { disabled: !has }),
      item('zoomOut', t('zoomOut'), () => zoomBy(1 / 1.25), { disabled: !has }),
      item('fitWidth', t('fitWidth'), () => fitWidth({ smooth: true }), { disabled: !has }),
      item(document.documentElement.dataset.theme === 'dark' ? 'sun' : 'moon', $('themeBtn').getAttribute('aria-label') || t('theme'), () => $('themeBtn').click()),
      item('lang', t('langName'), () => $('langBtn').click()),
      item('keys', t('keys.title'), () => { btn.focus(); $('keysBtn').click(); }),
      ...(canInstall() ? [item('download', t('install'), async () => { const r = await install(); if (r === 'manual') showMessage(t(isIOS() ? 'installIosTitle' : 'installManualTitle'), t(isIOS() ? 'installIosBody' : 'installManualBody')); else if (r === 'accepted') toast(t('installed')); })] : []),
    );
    const r = btn.getBoundingClientRect();
    box.style.top = `${r.bottom + 4}px`;
    box.style.maxHeight = Math.max(0, innerHeight - r.bottom - 12) + 'px';
    box.hidden = false; btn.setAttribute('aria-expanded', 'true');
    document.addEventListener('pointerdown', outside, true);
    const first = box.querySelector('button:not(:disabled)');
    if (first) first.focus();
  };
  btn.addEventListener('click', () => (box.hidden ? open() : close()));
  box.addEventListener('keydown', e => {
    if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); close(); return; }
    if (e.key === 'Tab') { close(); return; }
    if (!['ArrowDown', 'ArrowUp', 'Home', 'End'].includes(e.key)) return;
    e.preventDefault();
    e.stopPropagation();
    const list = [...box.querySelectorAll('button:not(:disabled)')];
    if (e.key === 'Home') return list[0].focus();
    if (e.key === 'End') return list.at(-1).focus();
    const i = list.indexOf(document.activeElement);
    list[(i + (e.key === 'ArrowDown' ? 1 : -1) + list.length) % list.length].focus();
  });
  window.addEventListener('resize', () => close(false));
}

// Rows that scroll sideways fade at the edge where more controls are hidden.
function watchOverflow(node) {
  const update = () => {
    const max = node.scrollWidth - node.clientWidth;
    const pos = Math.abs(node.scrollLeft);
    node.dataset.more = max > 2 && pos < max - 2 ? 'end' : 'none';
  };
  node.addEventListener('scroll', update, { passive: true });
  new ResizeObserver(update).observe(node);
  new MutationObserver(update).observe(node, { childList: true, subtree: true });
  update();
}

// ---------------------------------------------------------------------------
// Keyboard shortcuts window
// ---------------------------------------------------------------------------

const isMac = /Mac|iPhone|iPad/.test(navigator.platform || '');
function keyGroups() {
  const M = isMac ? '⌘' : 'Ctrl';
  const arrows = '← ↑ → ↓'; // one key cap, so the row stays on a single line
  return [
    { h: 'keys.g.tools', rows: [['keys.v', [['V']]], ['keys.t', [['T']]], ['keys.p', [['P']]], ['keys.h', [['H']]], ['keys.r', [['R']]], ['keys.i', [['I']]], ['keys.s', [['S']]], ['keys.l', [['L']]]] },
    { h: 'keys.g.edit', rows: [
      ['keys.undo', [[M, 'Z']]], ['keys.redo', [[M, 'Y'], [M, '⇧ Z']]], ['keys.copy', [[M, 'C / X / V']]], ['keys.dup', [[M, 'D']]],
      ['keys.del', [['Del']]], ['keys.nudge', [[arrows]]], ['keys.enter', [['Enter']]], ['keys.bold', [[M, 'B / I / U']]], ['keys.order', [[M, '] / [']]],
    ] },
    { h: 'keys.g.select', rows: [['keys.all', [[M, 'A']]], ['keys.multi', [[M, '~keys.click']]], ['keys.marquee', [['~keys.drag']]], ['keys.esc', [['Esc']]]] },
    { h: 'keys.g.view', rows: [
      ['keys.pan', [['Shift', '~keys.drag']]], ['keys.zoomWheel', [[M, '~keys.wheel']]], ['keys.zoomKeys', [[M, '+ / −']]],
      ['keys.fit', [[M, '0 / 1']]], ['keys.snap', [['Alt', '~keys.drag']]],
    ] },
    { h: 'keys.g.file', rows: [['keys.save', [[M, 'S']]], ['keys.openFile', [[M, 'O']]], ['keys.find', [[M, 'F']]], ['keys.print', [[M, 'P']]], ['keys.title', [['?']]]] },
  ];
}

function initShortcuts() {
  const dlg = $('keysDialog'), grid = $('keysGrid');
  const search = $('keysSearch'), empty = $('keysEmpty');
  const fold = text => text.toLowerCase().normalize('NFD').replace(/[\p{M}ـ\s]/gu, '');
  search.addEventListener('input', () => {
    const q = fold(search.value);
    let count = 0;
    for (const group of grid.children) {
      const all = fold(group.querySelector('h3').textContent).includes(q);
      let matches = 0;
      for (const row of group.querySelectorAll('.keys-row')) {
        row.hidden = !all && !fold(row.textContent).includes(q);
        if (!row.hidden) matches++;
      }
      group.hidden = !matches;
      count += matches;
    }
    empty.hidden = count > 0;
  });
  const open = () => {
    grid.replaceChildren();
    search.value = '';
    search.placeholder = t('keys.search');
    search.setAttribute('aria-label', search.placeholder);
    empty.hidden = true;
    empty.textContent = t('keys.empty');
    for (const g of keyGroups()) {
      const box = el('section', 'keys-group');
      const h = el('h3'); h.textContent = t(g.h); box.appendChild(h);
      for (const [label, alts] of g.rows) {
        const row = el('div', 'keys-row');
        const name = el('span'); name.textContent = t(label);
        const combo = el('span', 'keys-combo');
        alts.forEach((alt, ai) => {
          if (ai) { const w = el('span', 'word'); w.textContent = t('keys.or'); combo.appendChild(w); }
          alt.forEach((k, ki) => {
            if (ki) { const sp = el('span', 'sep'); sp.textContent = '+'; combo.appendChild(sp); }
            if (k.startsWith('~')) { const w = el('span', 'word'); w.textContent = t(k.slice(1)); combo.appendChild(w); }
            else { const kb = el('kbd'); kb.textContent = k; combo.appendChild(kb); }
          });
        });
        row.append(name, combo);
        box.appendChild(row);
      }
      grid.appendChild(box);
    }
    if (!dlg.open) dlg.showModal();
  };
  $('keysBtn').addEventListener('click', open);
  $('keysClose').addEventListener('click', () => dlg.close());
  dlg.addEventListener('click', e => { if (e.target === dlg) dlg.close(); });
  viewer.hooks.onShortcuts = () => { if (!dlg.open && !document.querySelector('dialog[open]')) open(); };
}

// ---------------------------------------------------------------------------
// Page numbers window: position, numerals, format, color and size, with a live preview
// ---------------------------------------------------------------------------

const PN_POS = ['tl', 'tc', 'tr', 'bl', 'bc', 'br'];
const PN_AT = { tl: [16, 6], tc: [50, 6], tr: [84, 6], bl: [16, 94], bc: [50, 94], br: [84, 94] };
const pn = { digits: 'latn', pos: 'bc', fmt: 'plain', color: '#000000', size: 10 };

function initPageNumbers(actions) {
  const dlg = $('pnDialog');
  const toArabic = v => String(v).replace(/\d/g, d => '٠١٢٣٤٥٦٧٨٩'[d]);
  const label = (n, total) => {
    const txt = pn.fmt === 'of' ? `${n} / ${total}` : String(n);
    return pn.digits === 'arab' ? toArabic(txt) : txt;
  };
  let existing = null;
  const sync = () => {
    $('pnPos').querySelectorAll('.pn-cell').forEach(b => b.setAttribute('aria-checked', String(b.dataset.pos === pn.pos)));
    const sample = $('pnSample');
    sample.textContent = label(2, Math.max(5, state.pages.length));
    const [x, y] = PN_AT[pn.pos];
    sample.style.left = x + '%'; sample.style.top = y + '%';
    const sheet = $('pnPreview');
    sheet.style.setProperty('--pn-color', pn.color);
    sheet.style.setProperty('--pn-size', Math.max(5, pn.size * 0.78) + 'px');
    $('pnSizeOut').textContent = pn.size + 'pt';
    const fb = $('pnFmt').querySelectorAll('button'); // the format buttons are written in the chosen numerals
    if (fb.length === 2) { fb[0].textContent = pn.digits === 'arab' ? toArabic('1') : '1'; fb[1].textContent = pn.digits === 'arab' ? toArabic('1 / 5') : '1 / 5'; }
    $('pnSize').value = String(pn.size);
  };
  const build = () => {
    existing = actions.pageNumberState();
    if (existing) Object.assign(pn, existing);
    else pn.digits = getLang() === 'ar' ? 'arab' : 'latn';
    const grid = $('pnPos'); grid.replaceChildren();
    for (const k of PN_POS) {
      const b = el('button', 'pn-cell', { type: 'button', role: 'radio', title: t('pn.' + k), 'aria-label': t('pn.' + k) });
      b.dataset.pos = k;
      b.addEventListener('click', () => { pn.pos = k; sync(); });
      grid.appendChild(b);
    }
    const mkSeg = (box, items, get, set) => {
      box.replaceChildren();
      for (const it of items) {
        const b = el('button', 'btn toggle', { type: 'button', title: it.title, 'aria-label': it.title });
        b.textContent = it.text; b.lang = it.lang || '';
        b.addEventListener('click', () => { set(it.id); box.querySelectorAll('button').forEach((x, i) => x.setAttribute('aria-pressed', String(items[i].id === get()))); sync(); });
        b.setAttribute('aria-pressed', String(it.id === get()));
        box.appendChild(b);
      }
    };
    mkSeg($('pnDigits'), [{ id: 'latn', text: t('pn.latin'), title: t('pn.latinLabel') }, { id: 'arab', text: t('pn.arabic'), title: t('pn.arabicLabel'), lang: 'ar' }], () => pn.digits, v => { pn.digits = v; });
    mkSeg($('pnFmt'), [{ id: 'plain', text: t('pn.fmtPlain'), title: t('pn.fmtPlain') }, { id: 'of', text: t('pn.fmtOf'), title: t('pn.fmtOf') }], () => pn.fmt, v => { pn.fmt = v; });
    const colorBox = $('pnColor'); colorBox.replaceChildren();
    colorBox.appendChild(swatches(PALETTE, () => pn.color, c => { pn.color = c; sync(); }, t('pn.color')));
    $('pnApply').textContent = t(existing ? 'pn.update' : 'pn.apply');
    $('pnRemove').disabled = !existing;
    sync();
  };
  $('pnSize').addEventListener('input', () => { pn.size = Number($('pnSize').value); sync(); });
  $('pnForm').addEventListener('submit', e => { e.preventDefault(); dlg.close(); actions.pageNumbers({ ...pn }); });
  $('pnRemove').addEventListener('click', () => { dlg.close(); actions.removePageNumbers(); });
  $('pnCancel').addEventListener('click', () => dlg.close());
  dlg.addEventListener('click', e => { if (e.target === dlg) dlg.close(); });
  $('pageNumsBtn').addEventListener('click', () => { if (!state.pages.length) return; endEdit(); build(); dlg.showModal(); });
}

export function initUI(actions) {
  uiActions = actions;
  viewer.hooks.onLinkNeedUrl = () => { if (linkInput) linkInput.focus(); };
  initTheme();
  initFileName(actions.renamed);
  initZoom();
  initStatus();
  const rail = initRail(actions);

  for (const [id, direction] of [['undoBtn', -1], ['redoBtn', 1]]) {
    $(id).addEventListener('pointerdown', e => { if (viewer.editing) e.preventDefault(); });
    $(id).addEventListener('click', () => changeHistory(direction));
  }
  $('openBtn').addEventListener('click', actions.pickFile);
  $('emptyOpen').addEventListener('click', actions.pickFile);
  $('emptyBlank').addEventListener('click', actions.newBlank);
  $('downloadBtn').addEventListener('click', actions.download);
  $('findBtn').addEventListener('click', actions.find);
  $('printBtn').addEventListener('click', actions.print);
  $('addBlankBtn').addEventListener('click', actions.addBlank);
  $('mergeBtn').addEventListener('click', actions.pickMerge);
  initShortcuts();
  initPageNumbers(actions);
  $('langBtn').addEventListener('click', () => setLang(getLang() === 'ar' ? 'en' : 'ar'));

  const thumbs = $('thumbs'), toggle = $('pagesToggle');
  const scrim = $('scrim');
  const setOpen = open => { thumbs.classList.toggle('open', open); scrim.classList.toggle('on', open); toggle.setAttribute('aria-expanded', String(open)); };
  scrim.addEventListener('click', () => setOpen(false));
  toggle.addEventListener('click', () => setOpen(!thumbs.classList.contains('open')));
  $('thumbsClose').addEventListener('click', () => setOpen(false));
  thumbs.addEventListener('click', e => { if (e.target.closest('.thumb-btn') && matchMedia('(max-width: 860px)').matches) setOpen(false); });

  on('history', updateHistoryButtons);
  on('change', () => renderContext());
  viewer.hooks.onSelect = () => renderContext();
  viewer.hooks.onToast = text => toast(text, { ms: 2600 });
  viewer.hooks.onMode = () => renderContext();
  viewer.hooks.onEditing = editing => {
    $('app').classList.toggle('typing', editing);
    renderContext();
    updateHistoryButtons();
  };
  viewer.hooks.onEditText = () => {
    updateStatus();
    $('undoBtn').disabled = !canUndoEdit();
    $('redoBtn').disabled = !canRedoEdit();
    $('fileName').dataset.dirty = String(isDirty() || hasPendingEdit());
  };
  viewer.hooks.onHistoryRestored = () => { renderContext(); updateHistoryButtons(); };
  viewer.hooks.onPageRendered = pv => { if (pv.index === viewer.currentPage) renderContext(); }; // the document's colors are known once a page is drawn
  onLang(() => {
    updateLangBtn(); buildZoomSelect();
    applyTheme(document.documentElement.dataset.theme);
    renderContext(true); updateShell();
  });
  updateLangBtn();

  window.addEventListener('keydown', e => {
    const mod = e.ctrlKey || e.metaKey;
    if (e.key === 'Escape') closeCalendar();
    if (e.target.closest?.('dialog')) return;
    if (mod && e.key.toLowerCase() === 's') { e.preventDefault(); if (state.pages.length) actions.download(); }
    else if (mod && e.key.toLowerCase() === 'o') { e.preventDefault(); actions.pickFile(); }
  });

  initMoreMenu(actions);
  watchOverflow($('contextbar'));
  watchOverflow($('rail'));
  rail.setEnabled(false);
  renderContext(true);
  return { rail };
}
