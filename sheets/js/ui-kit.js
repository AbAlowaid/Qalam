// Interface building blocks: menus and popovers, dialogs, toasts, tooltips, colour picker.
import { el, clamp } from './util.js';
import { icon } from './icons.js';
import { t, isAr } from './i18n.js';

// ---- popovers & menus ---------------------------------------------------------------------------------------------------------
let openPops = [];
export function closePops(from = 0) { while (openPops.length > from) { const p = openPops.pop(); p.el.remove(); p.onClose && p.onClose(); } }
document.addEventListener('pointerdown', e => { if (!openPops.length) return; if (e.target.closest && (e.target.closest('.pop') || e.target.closest('[data-pop-owner]'))) return; closePops(); }, true);
document.addEventListener('keydown', e => { if (e.key === 'Escape' && openPops.length) { e.stopPropagation(); closePops(openPops.length - 1); } }, true);
window.addEventListener('blur', () => closePops()); window.addEventListener('resize', () => {
  const p = openPops.at(-1);
  if (p?.el.classList.contains('fmenu-pop')) place(p.el, p.anchor, p.opts);
  else closePops();
});

export function place(pop, anchor, { align = 'start', gap = 4, side = 'bottom' } = {}) {
  const r = anchor.getBoundingClientRect ? anchor.getBoundingClientRect() : { left: anchor.x, right: anchor.x, top: anchor.y, bottom: anchor.y, width: 0, height: 0 };
  pop.style.visibility = 'hidden'; pop.style.left = '0px'; pop.style.top = '0px';
  const pw = pop.offsetWidth, ph = pop.offsetHeight, vw = innerWidth, vh = innerHeight; const rtl = isAr();
  let x, y;
  if (side === 'bottom') {
    x = (align === 'start') === !rtl ? r.left : r.right - pw; y = r.bottom + gap; if (y + ph > vh - 8) { const up = r.top - gap - ph; y = up >= 8 ? up : Math.max(8, vh - ph - 8); }
  } else { // beside
    x = rtl ? r.left - pw - gap : r.right + gap; if (x < 8 || x + pw > vw - 8) x = rtl ? r.right + gap : r.left - pw - gap; y = r.top - 5; if (y + ph > vh - 8) y = Math.max(8, vh - ph - 8);
  }
  pop.style.left = clamp(x, 8, Math.max(8, vw - pw - 8)) + 'px'; pop.style.top = clamp(y, 8, Math.max(8, vh - ph - 8)) + 'px'; pop.style.visibility = '';
}
export function popover(anchor, node, opts = {}) {
  if (!opts.keep) closePops(opts.level || 0);
  const pop = el('div', { class: 'pop ' + (opts.class || ''), role: opts.role || 'dialog' }, node); document.body.append(pop);
  place(pop, anchor, opts); const rec = { el: pop, anchor, opts, onClose: opts.onClose }; openPops.push(rec);
  if (opts.owner) opts.owner.setAttribute('data-pop-owner', '');
  return { el: pop, close: () => { const i = openPops.indexOf(rec); if (i >= 0) closePops(i); } };
}

// items: [{ label, icon, keys, run, disabled, checked, submenu, sep, header, node, danger, small }]
export function showMenu(anchor, items, opts = {}) {
  const level = opts.level || 0;
  const list = el('div', { class: 'menu-list', role: 'menu' });
  const rows = [];
  for (const it of items) {
    if (it.sep) { list.append(el('div', { class: 'msep', role: 'separator' })); continue; }
    if (it.header) { list.append(el('div', { class: 'mhead', text: it.header })); continue; }
    if (it.node) { list.append(it.node); continue; }
    const b = el('button', { class: 'mi' + (it.danger ? ' danger' : '') + (it.checked ? ' checked' : ''), type: 'button', role: it.checked !== undefined ? 'menuitemcheckbox' : 'menuitem', disabled: it.disabled ? true : null, 'aria-checked': it.checked !== undefined ? String(!!it.checked) : null },
      it.checked !== undefined ? el('span', { class: 'check', html: it.checked ? icon('check', '', 16) : '' }) : (it.icon ? el('span', { class: 'mi-ic', html: icon(it.icon, '', 18) }) : (opts.iconSpace ? el('span', { class: 'mi-ic' }) : null)),
      el('span', { class: 'grow' }, it.label, it.sub ? el('small', { text: ' ' + it.sub }) : null),
      it.keys ? el('span', { class: 'kbd', text: it.keys }) : null, it.submenu ? el('span', { class: 'sub-arrow', html: icon(isAr() ? 'chevL' : 'chevR', '', 14) }) : null);
    if (it.submenu) {
      const open = () => { closePops(level + 1); showMenu(b, typeof it.submenu === 'function' ? it.submenu() : it.submenu, { level: level + 1, side: 'beside', keep: true, iconSpace: opts.iconSpace }); };
      b.addEventListener('click', open); b.addEventListener('mouseenter', () => { if (!it.disabled) { clearTimeout(b._t); b._t = setTimeout(open, 120); } }); b.addEventListener('mouseleave', () => clearTimeout(b._t));
    } else {
      b.addEventListener('mouseenter', () => { if (openPops.length > level + 1) closePops(level + 1); });
      b.addEventListener('click', () => { closePops(); it.run && it.run(); });
    }
    list.append(b); rows.push(b);
  }
  list.addEventListener('keydown', e => {
    const i = rows.indexOf(document.activeElement);
    if (e.key === 'ArrowDown') { e.preventDefault(); rows[(i + 1) % rows.length].focus(); } else if (e.key === 'ArrowUp') { e.preventDefault(); rows[(i - 1 + rows.length) % rows.length].focus(); }
    else if (e.key === (isAr() ? 'ArrowLeft' : 'ArrowRight') && document.activeElement.querySelector('.sub-arrow')) { e.preventDefault(); document.activeElement.click(); setTimeout(() => { const p = openPops[openPops.length - 1]; p && p.el.querySelector('.mi') && p.el.querySelector('.mi').focus(); }, 30); }
    else if (e.key === (isAr() ? 'ArrowRight' : 'ArrowLeft') && level > 0) { e.preventDefault(); closePops(level); }
  });
  const p = popover(anchor, list, { ...opts, class: 'menu ' + (opts.class || ''), role: 'menu', level: opts.keep ? level : level });
  if (opts.focus !== false) { const first = rows.find(r => !r.disabled); if (first && opts.focusFirst !== false && opts.focus) first.focus(); }
  return p;
}

// ---- dialogs ------------------------------------------------------------------------------------------------------------------
// dialog({ title, body (node), buttons: [{label, primary, run(close) -> false to keep open}], wide, onClose })
export function dialog({ title, body, buttons = [], wide = false, onClose, cls = '', icon: glyph }) {
  closePops();
  const prevFocus = document.activeElement;
  const veil = el('div', { class: 'veil' });
  const close = (v) => { veil.remove(); document.removeEventListener('keydown', key, true); onClose && onClose(v); if (prevFocus && prevFocus.focus && document.contains(prevFocus)) { try { prevFocus.focus({ preventScroll: true }); } catch { /* gone */ } } };
  const foot = el('footer', {}, ...buttons.map(b => el('button', { class: 'btn' + (b.primary ? ' primary' : ''), type: 'button', onclick: () => { const r = b.run ? b.run(close) : undefined; if (r !== false) close(b.value); } }, b.label)));
  const dlg = el('div', { class: 'dialog ' + (wide ? 'wide ' : '') + cls, role: 'dialog', 'aria-modal': 'true', 'aria-label': title },
    el('header', {}, glyph ? el('span', { class: 'dlg-ic', html: icon(glyph, '', 20) }) : null, el('h2', { text: title }), el('button', { class: 'btn icon quiet', type: 'button', 'aria-label': t('Close', 'إغلاق'), onclick: () => close(null), html: icon('close') })),
    el('div', { class: 'body' }, body), buttons.length ? foot : null);
  veil.append(dlg); document.body.append(veil);
  veil.addEventListener('pointerdown', e => { if (e.target === veil) close(null); });
  const key = e => { if (e.key === 'Escape') { e.stopPropagation(); e.preventDefault(); close(null); } else if (e.key === 'Enter' && !e.shiftKey && !/TEXTAREA|BUTTON|SELECT/.test(e.target.tagName) && buttons.some(b => b.primary) && !e.target.closest('.no-enter')) { e.preventDefault(); foot.querySelector('.primary').click(); } else if (e.key === 'Tab') { const f = [...dlg.querySelectorAll('button:not([disabled]),input:not([disabled]),select,textarea,[tabindex="0"]')].filter(x => x.offsetParent); if (!f.length) return; const i = f.indexOf(document.activeElement); if (e.shiftKey && i <= 0) { e.preventDefault(); f[f.length - 1].focus(); } else if (!e.shiftKey && i === f.length - 1) { e.preventDefault(); f[0].focus(); } } };
  document.addEventListener('keydown', key, true);
  setTimeout(() => { const f = dlg.querySelector('[autofocus]') || dlg.querySelector('input:not([type=checkbox]):not([type=radio]),select,textarea') || foot.querySelector('.primary'); f && f.focus(); if (f && f.select && f.tagName === 'INPUT' && f.type === 'text') f.select(); }, 30);
  return { close, dlg, veil };
}
export const confirmDialog = (title, message, okLabel, danger = false) => new Promise(res => dialog({ title, body: el('p', { text: message, style: { lineHeight: 1.6 } }), buttons: [{ label: t('Cancel', 'إلغاء'), value: false }, { label: okLabel || t('OK', 'موافق'), primary: true, value: true }], onClose: v => res(v === true) }));

// ---- toast & tooltip -------------------------------------------------------------------------------------------------------------
let toastHost = null;
export function toast(msg, { kind = '', action, ms = 4200 } = {}) {
  if (!toastHost) { toastHost = el('div', { class: 'toast-host', 'aria-live': 'polite' }); document.body.append(toastHost); }
  const tt = el('div', { class: 'toast ' + kind, role: 'status' }, el('span', { text: msg }), action ? el('button', { type: 'button', text: action.label, onclick: () => { action.run(); tt.remove(); } }) : null);
  toastHost.append(tt); setTimeout(() => tt.remove(), action ? ms + 3000 : ms); return tt;
}
let tipEl = null, tipTimer = null;
export function bindTip(node, text, keys) {
  const show = () => { clearTimeout(tipTimer); tipTimer = setTimeout(() => { hideTip(); const label = typeof text === 'function' ? text() : text; tipEl = el('div', { class: 'tip' }, label, keys ? el('span', { class: 'tip-keys', text: '  ' + keys }) : null); document.body.append(tipEl); const r = node.getBoundingClientRect(); const w = tipEl.offsetWidth; tipEl.style.left = clamp(r.left + r.width / 2 - w / 2, 6, innerWidth - w - 6) + 'px'; tipEl.style.top = r.bottom + 8 + 'px'; }, 500); };
  const hide = () => { clearTimeout(tipTimer); hideTip(); };
  node.addEventListener('mouseenter', show); node.addEventListener('mouseleave', hide); node.addEventListener('pointerdown', hide); node.addEventListener('blur', hide);
}
export const hideTip = () => { if (tipEl) { tipEl.remove(); tipEl = null; } };

// ---- colour picker ------------------------------------------------------------------------------------------------------------------
const hsl = (h, s, l) => { s /= 100; l /= 100; const a = s * Math.min(l, 1 - l); const f = n => { const k = (n + h / 30) % 12; const c = l - a * Math.max(-1, Math.min(k - 3, 9 - k, 1)); return Math.round(255 * c).toString(16).padStart(2, '0'); }; return ('#' + f(0) + f(8) + f(4)).toUpperCase(); };
const GRAYS = ['#000000', '#434343', '#666666', '#999999', '#B7B7B7', '#CCCCCC', '#D9D9D9', '#EFEFEF', '#F3F3F3', '#FFFFFF'];
const HUES = [0, 28, 48, 128, 175, 215, 255, 285, 320, 345];
export function colorPalette() {
  const rows = [GRAYS];
  rows.push(HUES.map(h => hsl(h, 78, 48)));
  for (const l of [88, 76, 64, 38, 26]) rows.push(HUES.map(h => hsl(h, 65, l)));
  return rows;
}
export function pickColor(anchor, { current, none, noneLabel, onPick, recent = [] }) {
  const box = el('div', { class: 'cpick' });
  if (none) box.append(el('button', { class: 'mi cp-none', type: 'button', onclick: () => { closePops(); onPick(null); } }, el('span', { class: 'cp-x' }), noneLabel || t('None', 'بلا')));
  const grid = el('div', { class: 'cp-grid' });
  for (const row of colorPalette()) for (const c of row) grid.append(el('button', { class: 'cp-sw' + (current && current.toLowerCase() === c.toLowerCase() ? ' on' : ''), type: 'button', style: { background: c }, 'aria-label': c, title: c, onclick: () => { closePops(); onPick(c); } }));
  box.append(grid);
  if (recent.length) box.append(el('div', { class: 'cp-recent' }, ...recent.map(c => el('button', { class: 'cp-sw', type: 'button', style: { background: c }, title: c, 'aria-label': c, onclick: () => { closePops(); onPick(c); } }))));
  const hex = el('input', { class: 'input cp-hex', type: 'text', placeholder: '#RRGGBB', maxlength: 7, dir: 'ltr', 'aria-label': t('Hex colour', 'لون سداسي') });
  const apply = () => { let v = hex.value.trim(); if (/^[0-9a-f]{6}$/i.test(v)) v = '#' + v; if (/^#[0-9a-f]{6}$/i.test(v)) { closePops(); onPick(v.toUpperCase()); } };
  hex.addEventListener('keydown', e => { if (e.key === 'Enter') { e.preventDefault(); apply(); } });
  const native = el('input', { type: 'color', class: 'cp-native', value: current && /^#[0-9a-f]{6}$/i.test(current) ? current : '#1B7A53', 'aria-label': t('Custom colour', 'لون مخصص'), onchange: () => { closePops(); onPick(native.value.toUpperCase()); } });
  box.append(el('div', { class: 'cp-custom' }, native, hex, el('button', { class: 'btn small', type: 'button', onclick: apply, text: t('Apply', 'تطبيق') })));
  return popover(anchor, box, { class: 'cp-pop' });
}
