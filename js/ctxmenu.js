// The right-click menu. What it offers depends on what was clicked: an object or text, empty page space,
// the grey desk, or a page thumbnail. It is built from the same pieces as every other pop-up, so it follows
// the theme, the language and the writing direction.

import { state } from './store.js';
import { t } from './i18n.js';
import { icon } from './icons.js';
import {
  viewer, contextAt, selectionItems, copySelection, deleteSelection, duplicateSelection, reorderSelection, rotateSelection,
  pasteClipboard, hasClipboard, selectAll, editSelected, addTextAt, moveAllPageNumbers, normalizeUrl, setTool, fitWidth, fitPage, zoomBy, scrollToPage,
} from './viewer.js';
import { rotatePage, deletePage, duplicatePage, movePage, addBlankAfter } from './thumbs.js';

const isMac = /Mac|iPhone|iPad/.test(navigator.platform || '');
const M = isMac ? '⌘' : 'Ctrl+';
let menu = null, returnFocus = null;

export function closeContextMenu() {
  if (!menu) return;
  menu.remove(); menu = null;
  window.removeEventListener('pointerdown', outside, true);
  window.removeEventListener('wheel', wheelOutside, true);
  window.removeEventListener('resize', closeContextMenu);
  window.removeEventListener('blur', closeContextMenu);
  window.removeEventListener('keydown', onKey, true);
  if (returnFocus && document.contains(returnFocus) && document.activeElement === document.body) { try { returnFocus.focus({ preventScroll: true }); } catch { /* gone */ } }
  returnFocus = null;
}
const wheelOutside = e => { if (!menu?.contains(e.target)) closeContextMenu(); };
const outside = e => { if (menu && !menu.contains(e.target)) closeContextMenu(); };
function onKey(e) {
  if (!menu) return;
  const items = [...menu.querySelectorAll('.cm-item:not(:disabled)')];
  const i = items.indexOf(document.activeElement);
  if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); closeContextMenu(); }
  else if (e.key === 'ArrowDown') { e.preventDefault(); items[(i + 1) % items.length]?.focus(); }
  else if (e.key === 'ArrowUp') { e.preventDefault(); items[(i - 1 + items.length) % items.length]?.focus(); }
  else if (e.key === 'Home') { e.preventDefault(); items[0]?.focus(); }
  else if (e.key === 'End') { e.preventDefault(); items[items.length - 1]?.focus(); }
  else if (e.key === 'Tab') closeContextMenu();
}

// entries: { label, icon, hint, run, disabled, danger } or '-' for a divider.
// With an anchor element the menu hangs under it, lined up with its far edge.
export function openMenu(x, y, entries, anchor = null) {
  closeContextMenu();
  returnFocus = document.activeElement;
  const el = document.createElement('div');
  el.className = 'menu cm';
  el.setAttribute('role', 'menu');
  let last = '-';
  for (const en of entries) {
    if (en === '-') { if (last !== '-') { const hr = document.createElement('div'); hr.className = 'cm-sep'; hr.setAttribute('role', 'separator'); el.appendChild(hr); last = '-'; } continue; }
    const b = document.createElement('button');
    b.type = 'button'; b.className = 'cm-item' + (en.danger ? ' danger' : ''); b.setAttribute('role', 'menuitem');
    b.disabled = !!en.disabled;
    b.innerHTML = (en.icon ? icon(en.icon) : '<span class="ic"></span>') + `<span class="cm-label"></span>` + (en.hint ? '<kbd class="cm-hint"></kbd>' : '');
    b.querySelector('.cm-label').textContent = en.label;
    if (en.hint) b.querySelector('.cm-hint').textContent = en.hint;
    b.addEventListener('click', () => { closeContextMenu(); en.run(); });
    el.appendChild(b);
    last = 'item';
  }
  const trail = el.lastElementChild; if (trail && trail.classList.contains('cm-sep')) trail.remove();
  document.body.appendChild(el);
  menu = el;
  const rtl = document.documentElement.dir === 'rtl';
  const r = { width: el.offsetWidth, height: el.offsetHeight }, vw = window.innerWidth, vh = window.innerHeight, pad = 8;
  if (anchor) { const a = anchor.getBoundingClientRect(); y = a.bottom + 6; x = rtl ? a.left : a.right - r.width; }
  let left = !anchor && rtl && x - r.width >= pad ? x - r.width : x;      // in right-to-left layouts the menu grows leftwards from the pointer
  if (left + r.width > vw - pad) left = Math.max(pad, x - r.width);
  if (left < pad) left = pad;
  let top = y;
  if (top + r.height > vh - pad) top = Math.max(pad, y - r.height);
  left = Math.max(pad, Math.min(left, vw - r.width - pad));
  el.style.left = left + 'px'; el.style.top = top + 'px';
  el.style.transformOrigin = `${left < x ? '100%' : '0'} ${top < y ? '100%' : '0'}`;
  window.addEventListener('pointerdown', outside, true);
  window.addEventListener('wheel', wheelOutside, { capture: true, passive: true });
  window.addEventListener('resize', closeContextMenu);
  window.addEventListener('blur', closeContextMenu);
  window.addEventListener('keydown', onKey, true);
  requestAnimationFrame(() => el.querySelector('.cm-item:not(:disabled)')?.focus({ preventScroll: true }));
}

// ---- What to offer --------------------------------------------------------------------------------

function itemEntries(actions) {
  const items = selectionItems();
  const one = items.length === 1 ? items[0] : null;
  const obj = one && one.obj;
  const editable = one && ((obj && (obj.type === 'text' || (obj.type === 'shape' && obj.kind !== 'line'))) || one.block);
  const url = obj && (obj.type === 'link' ? obj.url : obj.link);
  const num = obj && obj.pageNum;
  const out = [];
  if (editable) out.push({ label: t('cm.edit'), icon: 'text', hint: 'Enter', run: editSelected });
  if (url) out.push({ label: t('cm.openLink'), icon: 'link', run: () => window.open(normalizeUrl(url), '_blank', 'noopener') });
  if (num) out.push({ label: t('cm.moveAllNumbers'), icon: 'hash', run: moveAllPageNumbers }, { label: t('cm.removeNumbers'), icon: 'trash', run: actions.removePageNumbers });
  if (out.length) out.push('-');
  out.push(
    { label: t('cm.cut'), icon: 'cut', hint: M + 'X', run: () => copySelection().then(() => deleteSelection()) },
    { label: t('cm.copy'), icon: 'copy', hint: M + 'C', run: () => copySelection() },
    { label: t('cm.paste'), icon: 'paste', hint: M + 'V', disabled: !hasClipboard(), run: pasteClipboard },
    { label: t('cm.duplicate'), icon: 'copy', hint: M + 'D', run: duplicateSelection },
    '-',
    { label: t('cm.front'), icon: 'front', hint: M + ']', run: () => reorderSelection(true) },
    { label: t('cm.back'), icon: 'back', hint: M + '[', run: () => reorderSelection(false) },
    { label: t('cm.rotate'), icon: 'rotate', run: rotateSelection, disabled: !items.some(i => i.obj) },
    '-',
    { label: t('cm.delete'), icon: 'trash', hint: 'Del', danger: true, run: deleteSelection },
  );
  return out;
}

function pageEntries(pv, pt, actions) {
  const i = state.pages.findIndex(p => p.id === pv.id);
  return [
    { label: t('cm.addText'), icon: 'text', run: () => { setTool('select'); addTextAt(pv, pt); } },
    { label: t('cm.addImage'), icon: 'image', run: actions.pickImage },
    { label: t('cm.paste'), icon: 'paste', hint: M + 'V', disabled: !hasClipboard(), run: pasteClipboard },
    { label: t('cm.selectAll'), icon: 'select', hint: M + 'A', run: selectAll },
    '-',
    ...pageOps(pv.id, i, actions),
    '-',
    ...viewEntries(),
  ];
}

function pageOps(id, i, actions) {
  return [
    { label: t('cm.pageDup'), icon: 'copy', run: () => { const c = duplicatePage(id); if (c) requestAnimationFrame(() => scrollToPage(state.pages.findIndex(p => p.id === c.id), { smooth: true })); } },
    { label: t('cm.pageBlank'), icon: 'blank', run: () => { const p = addBlankAfter(i); requestAnimationFrame(() => scrollToPage(state.pages.indexOf(p), { smooth: true })); } },
    { label: t('cm.pageRotate'), icon: 'rotate', run: () => rotatePage(id, 90) },
    { label: t('cm.pageCrop'), icon: 'crop', run: () => actions.cropPage(id) },
    ...(state.pages[i] && state.pages[i].crop ? [{ label: t('cm.pageUncrop'), icon: 'crop', run: () => actions.uncropPage(id) }] : []),
    { label: t('cm.pageDelete'), icon: 'trash', danger: true, disabled: state.pages.length <= 1, run: () => deletePage(id) },
  ];
}

function viewEntries() {
  return [
    { label: t('cm.fitWidth'), icon: 'fitWidth', hint: M + '0', run: () => fitWidth({ smooth: true }) },
    { label: t('cm.fitPage'), icon: 'pages', hint: M + '1', run: () => fitPage({ smooth: true }) },
    { label: t('cm.zoomIn'), icon: 'zoomIn', hint: M + '+', run: () => zoomBy(1.25) },
    { label: t('cm.zoomOut'), icon: 'zoomOut', hint: M + '−', run: () => zoomBy(1 / 1.25) },
  ];
}

function thumbEntries(id, actions) {
  const i = state.pages.findIndex(p => p.id === id);
  return [
    ...pageOps(id, i, actions).slice(0, 2),
    { label: t('cm.pageRotateLeft'), icon: 'rotateLeft', run: () => rotatePage(id, -90) },
    { label: t('cm.pageRotate'), icon: 'rotate', run: () => rotatePage(id, 90) },
    { label: t('cm.pageCrop'), icon: 'crop', run: () => actions.cropPage(id) },
    ...(state.pages[i] && state.pages[i].crop ? [{ label: t('cm.pageUncrop'), icon: 'crop', run: () => actions.uncropPage(id) }] : []),
    '-',
    { label: t('cm.pageUp'), icon: 'up', disabled: i <= 0, run: () => movePage(id, -1) },
    { label: t('cm.pageDown'), icon: 'down', disabled: i >= state.pages.length - 1, run: () => movePage(id, 1) },
    '-',
    { label: t('cm.pageDelete'), icon: 'trash', danger: true, disabled: state.pages.length <= 1, run: () => deletePage(id) },
  ];
}

export function initContextMenu(actions) {
  const ws = document.getElementById('workspace'), thumbs = document.getElementById('thumbList');
  const native = e => {
    // Fields and the text being typed keep the browser's own menu (spelling, paste from the system clipboard).
    const el = e.target;
    if (el.closest && el.closest('input, textarea, select, [contenteditable]:not([contenteditable="false"])')) return true;
    return false;
  };
  ws.addEventListener('contextmenu', e => {
    if (!state.pages.length || native(e) || !matchMedia('(any-pointer: fine)').matches) return;
    if (e.pointerType === 'touch') return;
    e.preventDefault();
    const hit = contextAt(e.clientX, e.clientY, e.target);
    if (hit.kind === 'item') openMenu(e.clientX, e.clientY, itemEntries(actions));
    else if (hit.kind === 'page') openMenu(e.clientX, e.clientY, pageEntries(hit.pv, hit.pt, actions));
    else openMenu(e.clientX, e.clientY, [{ label: t('cm.paste'), icon: 'paste', hint: M + 'V', disabled: !hasClipboard(), run: pasteClipboard }, '-', ...viewEntries()]);
  });
  thumbs.addEventListener('contextmenu', e => {
    const li = e.target.closest('.thumb');
    if (!li || !matchMedia('(any-pointer: fine)').matches) return;
    e.preventDefault();
    openMenu(e.clientX, e.clientY, thumbEntries(li.dataset.id, actions));
  });
}
