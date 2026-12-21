// Interface building blocks: menus and popovers, dialogs, toasts, tooltips, colour picker.
import { el, clamp } from './util.js';
import { icon } from './icons.js';
import { t, isAr } from './i18n.js';

// ---- popovers & menus ---------------------------------------------------------------------------------------------------------
let openPops = [];
export function closePops(from = 0) { while (openPops.length > from) { const p = openPops.pop(); p.el.remove(); p.onClose && p.onClose(); } }
document.addEventListener('pointerdown', e => { if (!openPops.length) return; if (e.target.closest && (e.target.closest('.pop') || e.target.closest('[data-pop-owner]'))) return; closePops(); }, true);
document.addEventListener('keydown', e => {
  if (e.key !== 'Escape' || !openPops.length || e.isComposing) return;
  e.preventDefault();
  e.stopImmediatePropagation();
  const { anchor, el } = openPops.at(-1);
  const restore = el.contains(document.activeElement);
  closePops(openPops.length - 1);
  if (restore && anchor.isConnected) anchor.focus?.({ preventScroll: true });
}, true);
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

// Rebuild only the labels on language changes. Resolve actions and their state at open time.
export function renderMenubar(bar, definitions) {
  bar.setAttribute('role', 'menubar');
  let active = null;
  function open(button, index, last = false) {
    closePops();
    active = button;
    button.setAttribute('aria-expanded', 'true');
    const menu = showMenu(button, definitions()[index][1](), {
      focus: true, iconSpace: true,
      onClose() {
        button.setAttribute('aria-expanded', 'false');
        active = null;
      },
    });
    if (last) [...menu.el.querySelectorAll('.mi:enabled')].at(-1)?.focus();
  }
  const buttons = definitions().map(([label], index) => {
    const button = el('button', { class: 'mb', type: 'button', role: 'menuitem',
      'aria-haspopup': 'menu', 'aria-expanded': 'false', text: label });
    button.onclick = () => open(button, index);
    button.onmouseenter = () => { if (active && active !== button) open(button, index); };
    button.onkeydown = e => {
      const step = (e.key === 'ArrowRight') === !isAr() ? 1 : -1;
      if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') buttons[(index + step + buttons.length) % buttons.length].focus();
      else if (e.key === 'Home') buttons[0].focus();
      else if (e.key === 'End') buttons.at(-1).focus();
      else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') open(button, index, e.key === 'ArrowUp');
      else return;
      e.preventDefault();
      e.stopPropagation();
    };
    return button;
  });
  bar.replaceChildren(...buttons);
}

// items: [{ label, icon, keys, run, disabled, checked, submenu, sep, header, node, danger, small }]
export function showMenu(anchor, items, opts = {}) {
  const level = opts.level || 0;
  const list = el('div', { class: 'menu-list' });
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
      b.setAttribute('aria-haspopup', 'menu');
      b.setAttribute('aria-expanded', 'false');
      let timer;
      const open = (focus = false) => {
        clearTimeout(timer);
        if (!b.isConnected || b.disabled) return;
        closePops(level + 1);
        b.setAttribute('aria-expanded', 'true');
        showMenu(b, typeof it.submenu === 'function' ? it.submenu() : it.submenu, {
          level: level + 1, side: 'beside', keep: true, iconSpace: opts.iconSpace, focus,
          onClose: () => b.setAttribute('aria-expanded', 'false'),
        });
      };
      b.addEventListener('click', e => open(e.detail === 0));
      b.addEventListener('mouseenter', () => { timer = setTimeout(open, 120); });
      b.addEventListener('mouseleave', () => clearTimeout(timer));
    } else {
      b.addEventListener('mouseenter', () => { if (openPops.length > level + 1) closePops(level + 1); });
      b.addEventListener('click', () => {
        const trigger = openPops[0]?.anchor;
        closePops();
        if (trigger?.matches?.('.mb, .compact-menu')) trigger.focus({ preventScroll: true });
        it.run?.();
      });
    }
    list.append(b);
    if (!b.disabled) rows.push(b);
  }
  list.addEventListener('keydown', e => {
    const i = rows.indexOf(e.target);
    if (i < 0 || e.isComposing) return;
    const next = { ArrowDown: (i + 1) % rows.length, ArrowUp: (i + rows.length - 1) % rows.length,
      Home: 0, End: rows.length - 1 }[e.key];
    if (Number.isInteger(next)) { closePops(level + 1); rows[next].focus(); }
    else if (e.key === (isAr() ? 'ArrowLeft' : 'ArrowRight') && e.target.hasAttribute('aria-haspopup')) e.target.click();
    else if (e.key === (isAr() ? 'ArrowRight' : 'ArrowLeft') && level > 0) { closePops(level); anchor.focus(); }
    else if (anchor.matches?.('.mb') && (e.key === 'ArrowLeft' || e.key === 'ArrowRight')) {
      const buttons = [...anchor.parentElement.children];
      const step = (e.key === 'ArrowRight') === !isAr() ? 1 : -1;
      const button = buttons[(buttons.indexOf(anchor) + step + buttons.length) % buttons.length];
      button.focus();
      button.click();
    } else if (e.key === 'Tab') {
      const trigger = openPops[0]?.anchor;
      closePops();
      trigger?.focus?.({ preventScroll: true });
      return;
    }
    else return;
    e.preventDefault();
    e.stopPropagation();
  });
  const p = popover(anchor, list, { ...opts, class: 'menu ' + (opts.class || ''), role: 'menu', level });
  if (opts.focusFirst !== false && (opts.focus ?? anchor.matches?.('button:focus-visible'))) rows[0]?.focus();
  return p;
}

// ---- dialogs ------------------------------------------------------------------------------------------------------------------
// dialog({ title, body (node), buttons: [{label, primary, run(close) -> false to keep open}], wide, onClose })
export function dialog({ title, body, buttons = [], wide = false, onClose, cls = '', icon: glyph }) {
  closePops();
  const prevFocus = document.activeElement;
  const veil = el('div', { class: 'veil' });
  const close = (v) => {
    if (!veil.isConnected) return;
    veil.remove();
    document.removeEventListener('keydown', key, true);
    if (prevFocus?.isConnected) prevFocus.focus({ preventScroll: true });
    onClose?.(v);
  };
  const foot = el('footer', {}, ...buttons.map(b => el('button', { class: 'btn' + (b.primary ? ' primary' : ''), type: 'button', onclick: () => { const r = b.run ? b.run(close) : undefined; if (r !== false) close(b.value); } }, b.label)));
  const dlg = el('div', { class: 'dialog ' + (wide ? 'wide ' : '') + cls, role: 'dialog', 'aria-modal': 'true', 'aria-label': title },
    el('header', {}, glyph ? el('span', { class: 'dlg-ic', html: icon(glyph, '', 20) }) : null, el('h2', { text: title }), el('button', { class: 'btn icon quiet', type: 'button', 'aria-label': t('Close', 'إغلاق'), onclick: () => close(null), html: icon('close') })),
    el('div', { class: 'body' }, body), buttons.length ? foot : null);
  veil.append(dlg); document.body.append(veil);
  veil.addEventListener('pointerdown', e => { if (e.target === veil) close(null); });
  const key = e => {
    if (e.isComposing || [...document.querySelectorAll('.veil')].at(-1) !== veil) return;
    if (e.key === 'Escape') {
      e.stopPropagation();
      e.preventDefault();
      close(null);
    } else if (e.key === 'Enter' && !e.shiftKey && !e.target.isContentEditable &&
        !e.target.closest('textarea, button, select, .no-enter') && buttons.some(b => b.primary)) {
      e.preventDefault();
      foot.querySelector('.primary').click();
    } else if (e.key === 'Tab') {
      const fields = [...dlg.querySelectorAll('button:enabled, input:enabled, select:enabled, textarea:enabled, a[href], [tabindex="0"]')]
        .filter(x => x.tabIndex >= 0 && x.offsetParent);
      if (!fields.length) return;
      const i = fields.indexOf(document.activeElement);
      if (i < 0 || (e.shiftKey ? i === 0 : i === fields.length - 1)) {
        e.preventDefault();
        fields.at(e.shiftKey ? -1 : 0).focus();
      }
    }
  };
  document.addEventListener('keydown', key, true);
  requestAnimationFrame(() => {
    if (!veil.isConnected || [...document.querySelectorAll('.veil')].at(-1) !== veil || dlg.contains(document.activeElement)) return;
    const f = dlg.querySelector('[autofocus]') || dlg.querySelector('input:not([type=checkbox]):not([type=radio]):not(:disabled):not([type=hidden]),select:enabled,textarea:enabled') || foot.querySelector('.primary');
    f?.focus();
    if (!dlg.contains(document.activeElement)) dlg.querySelector('header button').focus();
    if (f?.tagName === 'INPUT' && f.type === 'text') f.select();
  });
  return { close, dlg, veil };
}
export const confirmDialog = (title, message, okLabel, danger = false) => new Promise(res => dialog({ title, body: el('p', { text: message, style: { lineHeight: 1.6 } }), buttons: [{ label: t('Cancel', 'إلغاء'), value: false }, { label: okLabel || t('OK', 'موافق'), primary: true, value: true }], onClose: v => res(v === true) }));

// Use the same commands and availability checks as the current editor.
const normalized = text => text.toLowerCase().normalize('NFD').replace(/[\p{M}ـ]/gu, '').trim();
export function commandSearch(commands, run, extraResults) {
  const title = t('Search commands', 'ابحث عن أمر');
  const input = el('input', { class: 'input pal-input', type: 'search', dir: 'auto', autofocus: true,
    role: 'combobox', 'aria-expanded': 'true', 'aria-controls': 'commandResults', 'aria-autocomplete': 'list',
    'aria-label': title, placeholder: extraResults ? t('Type a command or a function…', 'اكتب أمراً أو اسم دالة…') : title });
  const list = el('div', { id: 'commandResults', class: 'pal-list', role: 'listbox', 'aria-label': title });
  const empty = el('p', { class: 'muted', role: 'status' });
  const entries = commands.map(c => ({ label: t(c.en, c.ar), keys: c.keys, icon: c.icon,
    terms: [c.en, c.ar, c.keys].filter(Boolean).map(normalized), run: () => run(c.id) }));
  let current;
  function select(row) {
    if (current === row) return;
    current?.setAttribute('aria-selected', 'false');
    current = row;
    if (!row) return input.removeAttribute('aria-activedescendant');
    row.setAttribute('aria-selected', 'true');
    input.setAttribute('aria-activedescendant', row.id);
    row.scrollIntoView({ block: 'nearest' });
  }
  function draw() {
    const q = normalized(input.value);
    const results = entries.filter(c => c.terms.some(term => term.includes(q)));
    if (q) {
      const rank = c => Math.min(...c.terms.map(term => term === q ? 0 : term.startsWith(q) ? 1 : 2));
      results.sort((a, b) => rank(a) - rank(b));
    }
    if (extraResults && q.length > 1) results.push(...extraResults(q));
    list.replaceChildren(...results.map((result, i) => el('button', {
      class: 'pal-item', id: 'command-' + i, type: 'button', tabindex: '-1', role: 'option', 'aria-selected': 'false',
      onclick: () => { d.close(); result.run(); },
    }, el('span', { class: 'pal-icon', html: icon(result.icon || 'search', '', 18) }),
    el('span', { class: 'grow', text: result.label }), result.keys ? el('span', { class: 'kbd', dir: 'ltr', text: result.keys }) : null)));
    empty.textContent = results.length ? '' : t('Nothing matches.', 'لا شيء يطابق.');
    list.scrollTop = 0;
    select(list.firstElementChild);
  }
  input.addEventListener('input', draw);
  input.addEventListener('keydown', e => {
    if (e.isComposing || !current) return;
    if (e.key === 'ArrowDown') select(current.nextElementSibling || list.firstElementChild);
    else if (e.key === 'ArrowUp') select(current.previousElementSibling || list.lastElementChild);
    else if (e.key === 'Enter') current.click();
    else return;
    e.preventDefault();
    e.stopPropagation();
  });
  const d = dialog({ title, icon: 'search', cls: 'palette no-enter', body: el('div', { class: 'pal-body' }, input, list, empty) });
  input.focus();
  draw();
}

// ---- toast & tooltip -------------------------------------------------------------------------------------------------------------
let toastHost = null;
export function toast(msg, { kind = '', action, ms = 4200 } = {}) {
  if (!toastHost) { toastHost = el('div', { class: 'toast-host', 'aria-live': 'polite' }); document.body.append(toastHost); }
  const tt = el('div', { class: 'toast ' + kind, role: 'status' }, el('span', { text: msg }), action ? el('button', { type: 'button', text: action.label, onclick: () => { action.run(); tt.remove(); } }) : null);
  toastHost.append(tt);
  let timer;
  const pause = () => clearTimeout(timer);
  const resume = () => {
    pause();
    if (!tt.matches(':hover, :focus-within')) timer = setTimeout(() => tt.remove(), action ? ms + 3000 : ms);
  };
  tt.addEventListener('pointerenter', pause);
  tt.addEventListener('pointerleave', resume);
  tt.addEventListener('focusin', pause);
  tt.addEventListener('focusout', () => queueMicrotask(resume));
  resume();
  return tt;
}
let tipEl = null, tipTimer = null;
export function bindTip(node, text, keys) {
  const show = e => {
    if (e.pointerType === 'touch' || (e.type === 'focus' && !node.matches(':focus-visible'))) return;
    hideTip();
    tipTimer = setTimeout(() => {
      if (!node.isConnected || !node.getClientRects().length || !node.matches(':hover, :focus-visible')) return;
      const label = typeof text === 'function' ? text() : text;
      tipEl = el('div', { class: 'tip', role: 'tooltip' }, label, keys ? el('span', { class: 'tip-keys', dir: 'ltr', text: keys }) : null);
      document.body.append(tipEl);
      const r = node.getBoundingClientRect(), w = tipEl.offsetWidth, h = tipEl.offsetHeight;
      tipEl.style.left = clamp(r.left + (r.width - w) / 2, 6, innerWidth - w - 6) + 'px';
      tipEl.style.top = (r.bottom + h + 14 <= innerHeight ? r.bottom + 8 : Math.max(6, r.top - h - 8)) + 'px';
    }, 450);
  };
  node.addEventListener('pointerenter', show);
  node.addEventListener('focus', show);
  node.addEventListener('pointerleave', hideTip);
  node.addEventListener('blur', hideTip);
}
export function hideTip() {
  clearTimeout(tipTimer);
  tipEl?.remove();
  tipEl = null;
}
document.addEventListener('pointerdown', hideTip, true);
document.addEventListener('keydown', hideTip, true);
document.addEventListener('scroll', hideTip, true);
window.addEventListener('blur', hideTip);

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
