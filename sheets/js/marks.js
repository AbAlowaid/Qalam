// Small controls drawn over cells: filter buttons in header rows and drop-down arrows for list validation.
// Also the filter itself: which rows are hidden, and the filter menu.
import { MAXC, MAXR } from './engine/values.js';
import { compareValues, parseNumber } from './engine/values.js';
import { findRule, listItems } from './validation.js';
import { icon } from './icons.js';
import { el, esc } from './util.js';
import { t, isAr, num } from './i18n.js';
import { popover, closePops, showMenu } from './ui-kit.js';

export class Marks {
  constructor(app) { this.app = app; this.root = el('div', { class: 'marks' }); app.grid.layer.append(this.root); this.btns = []; this.dd = null; }
  layout() {
    const app = this.app, g = app.grid, sh = app.sheet; if (!sh) return;
    const want = [];
    const f = sh.filter;
    if (f) {
      const hdr = f.r1; const rowH = g.rh(hdr); if (rowH > 0) {
        const split = g.frozen.c, first = g.colAtV(g.headW + g.frozenSize().w + .01);
        for (let c = f.c1, end = Math.min(f.c2, g.colAtV(g.W)); c <= end; c++) {
          if (c >= split && c < first) { c = first - 1; continue; }
          const rect = g.cellRect(hdr, c); if (rect.w < 28 || rect.x + rect.w < 0 || rect.x > g.W || rect.y > g.H || rect.y + rect.h < g.headH) continue;
          want.push({ key: 'f' + c, kind: 'filter', c, rect, active: !!(f.cols && f.cols[c] && (f.cols[c].hide && f.cols[c].hide.size || f.cols[c].type === 'cond')) });
        }
      }
    }
    // list validation arrow on the active cell
    const a = app.sel.active; const rule = findRule(sh, a.r, a.c); this.dd = null;
    if (rule && rule.type === 'list' && rule.dropdown !== false && !app.editor.active) { const rect = g.blockRect(a.r, a.c); if (rect.w > 24) { this.dd = { rect, rule }; want.push({ key: 'dv', kind: 'dv', rect, r: a.r, c: a.c, rule }); } }
    // reuse nodes
    const have = new Map(this.btns.map(b => [b.key, b]));
    const next = [];
    for (const w of want) {
      let b = have.get(w.key); have.delete(w.key);
      if (!b) { b = { key: w.key, node: el('button', { class: 'cellmark ' + w.kind, type: 'button', tabindex: -1 }) }; b.node.addEventListener('pointerdown', e => {
        if (e.pointerType === 'touch') app.panOrTap(e, () => b.node.click());
        else { e.preventDefault(); e.stopPropagation(); }
      }); this.root.append(b.node); }
      b.node.onclick = e => { e.stopPropagation(); if (w.kind === 'filter') this.openFilter(w.c, b.node); else this.openList(w.r, w.c, b.node, w.rule); };
      if (!b.node.firstChild) b.node.innerHTML = icon(w.kind === 'filter' ? 'filter' : 'down', '', w.kind === 'filter' ? 13 : 14); b.node.classList.toggle('on', !!w.active); b.node.setAttribute('aria-label', w.kind === 'filter' ? t('Filter', 'تصفية') : t('Show choices', 'عرض الخيارات'));
      const s = 18; const x = g.rtl ? w.rect.x + 3 : w.rect.x + w.rect.w - s - 3; const y = w.rect.y + w.rect.h - s - 3;
      const bounds = g.paneBounds(w.r ?? f.r1, w.c), top = Math.max(w.rect.y + 2, y);
      b.node.hidden = x < bounds.left || x + s > bounds.right || top < bounds.top || top + s > bounds.bottom;
      Object.assign(b.node.style, { left: x + 'px', top: top + 'px', width: s + 'px', height: s + 'px' });
      next.push(b);
    }
    for (const b of have.values()) b.node.remove();
    this.btns = next;
    this.layoutHandles();
  }
  // Touch screens have no Shift key and no fine pointer, so a selection carries two round handles to stretch it
  // and a square one to fill. They only appear when the primary pointer is coarse and nothing is being typed.
  layoutHandles() {
    const app = this.app, g = app.grid; const rg = app.sel.last;
    const want = !!rg && !app.editor.active && matchMedia('(pointer: coarse)').matches && !(rg.r1 === 0 && rg.r2 === MAXR - 1) && !(rg.c1 === 0 && rg.c2 === MAXC - 1);
    if (!want) { if (this.handles) for (const h of Object.values(this.handles)) h.hidden = true; return; }
    if (!this.handles) {
      this.handles = {};
      const mk = (kind, label) => { const b = el('button', { class: 'selhandle ' + kind, type: 'button', tabindex: -1, 'aria-label': label }); b.addEventListener('pointerdown', e => { if (e.pointerType === 'mouse') return; app.beginHandleDrag(e, kind); }); this.root.append(b); return b; };
      this.handles = { start: mk('start', t('Extend selection from the start', 'تمديد التحديد من البداية')), end: mk('end', t('Extend selection', 'تمديد التحديد')), fill: mk('fill', t('Fill', 'تعبئة')) };
    }
    this.handles.start.setAttribute('aria-label', t('Extend selection from the start', 'تمديد التحديد من البداية')); this.handles.end.setAttribute('aria-label', t('Extend selection', 'تمديد التحديد')); this.handles.fill.setAttribute('aria-label', t('Fill', 'تعبئة'));
    const n = { r1: Math.min(rg.r1, rg.r2), c1: Math.min(rg.c1, rg.c2), r2: Math.max(rg.r1, rg.r2), c2: Math.max(rg.c1, rg.c2) };
    const rr = g.rangeRect(n), b = g.contentBox(); const s = 18, half = s / 2;
    const corner = { start: [g.rtl ? rr.x + rr.w : rr.x, rr.y], end: [g.rtl ? rr.x : rr.x + rr.w, rr.y + rr.h] };
    // Just outside the corners, so they never sit on a filter button or a list arrow at the cell's edge.
    const side = g.rtl ? -1 : 1;
    const spots = { start: [corner.start[0] - side * 10, corner.start[1] - 10], end: [corner.end[0] + side * 10, corner.end[1] + 10], fill: [corner.end[0] + side * 34, corner.end[1] + 34] };
    for (const [k, node] of Object.entries(this.handles)) {
      const [x, y] = spots[k]; const left = x - half, top = y - half; const [cx, cy] = k === 'start' ? corner.start : corner.end; // visible while its corner is
      node.hidden = cx < b.x - 2 || cx > b.x + b.w + 2 || cy < b.y - 2 || cy > b.y + b.h + 2;
      node.style.left = left + 'px'; node.style.top = top + 'px';
    }
  }
  openList(r, c, anchor, rule) {
    const app = this.app; const items = listItems(app, rule, app.sheet, r, c); if (!items.length) { app.toast(t('This list is empty.', 'القائمة فارغة.')); return; }
    const cur = app.doc.display(app.sheet, r, c).text;
    const menu = items.map(i => ({ label: i.label, checked: i.label === cur ? true : undefined, run: () => { const res = app.commitCell(app.sheet, r, c, i.value, ''); if (res.ok === false) app.toast(res.error, { kind: 'bad' }); app.grid.invalidate(); app.refreshBar(); } }));
    showMenu(anchor, [...menu, { sep: true }, { label: t('Clear', 'مسح'), run: () => { app.doc.setInput(app.sheet, r, c, ''); app.refreshBar(); } }], { class: 'list-menu' });
  }

  // ---- filter menu -------------------------------------------------------------------------------------------------------------------------
  openFilter(c, anchor) {
    const app = this.app, sh = app.sheet, f = sh.filter; if (!f) return;
    f.cols = f.cols || {}; const cur = f.cols[c] || null;
    // values in the column (rows below the header), ignoring this column's own filter
    const counts = new Map(), end = Math.min(f.r2, sh.extent().r);
    for (let r = f.r1 + 1; r <= end; r++) {
      let skip = false; for (const k of Object.keys(f.cols)) { if (+k === c) continue; if (rowHiddenBy(app, sh, f, +k, r)) { skip = true; break; } } if (skip) continue;
      const cell = sh.getCell(r, c); const txt = cell && cell.v !== null && cell.v !== undefined ? app.doc.display(sh, r, c, { maxLen: 30 }).text : ''; const key = txt === '' ? '\u0000blank' : txt; counts.set(key, (counts.get(key) || 0) + 1);
    }
    const values = [...counts.keys()].sort((a, b) => { if (a === '\u0000blank') return 1; if (b === '\u0000blank') return -1; const na = parseNumber(a), nb = parseNumber(b); if (!Number.isNaN(na) && !Number.isNaN(nb)) return na - nb; return a.localeCompare(b, isAr() ? 'ar' : 'en'); });
    const hide = new Set(cur && cur.hide ? cur.hide : []);
    const box = el('div', { class: 'fmenu' });
    const sortRow = (asc) => el('button', { class: 'mi', type: 'button', onclick: () => { closePops(); app.run(asc ? 'sortAsc' : 'sortDesc', { col: c, filterRange: true }); } }, el('span', { class: 'mi-ic', html: icon(asc ? 'sortAsc' : 'sortDesc', '', 18) }), el('span', { class: 'grow', text: asc ? t('Sort A → Z', 'ترتيب أ → ي') : t('Sort Z → A', 'ترتيب ي → أ') }));
    box.append(sortRow(true), sortRow(false), el('div', { class: 'msep' }));
    const condBtn = el('button', { class: 'mi', type: 'button', onclick: () => { closePops(); this.conditionDialog(c); } }, el('span', { class: 'mi-ic', html: icon('filter', '', 18) }), el('span', { class: 'grow', text: t('Filter by condition…', 'تصفية بشرط…') }));
    box.append(condBtn, el('div', { class: 'msep' }));
    const search = el('input', { class: 'input fm-search', type: 'search', placeholder: t('Search values', 'ابحث في القيم'), 'aria-label': t('Search values', 'ابحث في القيم') });
    const list = el('div', { class: 'fm-list' });
    const label = v => v === '\u0000blank' ? t('(Blanks)', '(فارغ)') : v;
    let matches = values;
    function append(start) {
      const end = Math.min(start + 120, matches.length);
      for (let i = start; i < end; i++) {
        const v = matches[i], cb = el('input', { type: 'checkbox' });
        cb.checked = !hide.has(v);
        cb.onchange = () => cb.checked ? hide.delete(v) : hide.add(v);
        list.append(el('label', { class: 'fm-row' }, cb, el('span', { class: 'fm-val', dir: 'auto', text: label(v) }), el('span', { class: 'fm-n', text: num(counts.get(v)) })));
      }
      if (!end) list.append(el('div', { class: 'fm-row', text: t('No matches', 'لا توجد نتائج') }));
      if (end < matches.length) {
        const more = el('button', { class: 'btn small quiet', type: 'button', text: t('Show more', 'عرض المزيد'),
          onclick: () => { more.remove(); append(end); list.children[end].querySelector('input').focus(); } });
        list.append(more);
      }
    }
    function refresh() { list.replaceChildren(); list.scrollTop = 0; append(0); }
    function bulk(select) { for (const v of matches) select ? hide.delete(v) : hide.add(v); refresh(); }
    const tools = el('div', { class: 'fm-tools' },
      el('button', { class: 'btn small quiet', type: 'button', text: t('Select all', 'تحديد الكل'), onclick: () => bulk(true) }),
      el('button', { class: 'btn small quiet', type: 'button', text: t('Clear', 'مسح'), onclick: () => bulk(false) }));
    search.addEventListener('input', () => {
      const q = search.value.trim().toLowerCase();
      matches = q ? values.filter(v => label(v).toLowerCase().includes(q)) : values;
      refresh();
    });
    refresh();
    const ok = el('button', { class: 'btn primary small', type: 'button', text: t('Apply', 'تطبيق'), onclick: () => { closePops(); setValueFilter(app, c, hide); } });
    const clr = el('button', { class: 'btn small', type: 'button', text: t('Clear filter', 'مسح التصفية'), disabled: !cur, onclick: () => { closePops(); setValueFilter(app, c, null); } });
    box.append(search, tools, list, el('div', { class: 'fm-foot' }, clr, ok));
    popover(anchor, box, { class: 'fmenu-pop', align: 'end' }); if (matchMedia('(pointer: fine)').matches) search.focus();
  }
  conditionDialog(c) {
    import('./dialogs.js').then(m => m.filterCondition(this.app, c));
  }
}

export function rowHiddenBy(app, sh, f, c, r) {
  const col = f.cols[c]; if (!col) return false; const cell = sh.getCell(r, c); const v = cell && cell.v !== undefined ? cell.v : null;
  if (col.type === 'values') { const txt = v === null || v === '' ? '\u0000blank' : app.doc.display(sh, r, c, { maxLen: 30 }).text; return col.hide && col.hide.has(txt); }
  if (col.type === 'cond') {
    const s = v === null ? '' : app.doc.display(sh, r, c).text.toLowerCase(); const a = (col.v1 ?? '').toString().toLowerCase(); const na = parseNumber(col.v1 ?? ''), nb = parseNumber(col.v2 ?? ''); const num = typeof v === 'number' ? v : parseNumber(s);
    let keep = true;
    switch (col.op) {
      case 'empty': keep = v === null || v === ''; break; case 'notEmpty': keep = !(v === null || v === ''); break;
      case 'contains': keep = s.includes(a); break; case 'notContains': keep = !s.includes(a); break; case 'begins': keep = s.startsWith(a); break; case 'ends': keep = s.endsWith(a); break; case 'equals': keep = s === a; break;
      case 'gt': keep = !Number.isNaN(num) && num > na; break; case 'gte': keep = !Number.isNaN(num) && num >= na; break; case 'lt': keep = !Number.isNaN(num) && num < na; break; case 'lte': keep = !Number.isNaN(num) && num <= na; break;
      case 'between': keep = !Number.isNaN(num) && num >= na && num <= nb; break; case 'neq': keep = s !== a; break;
      default: keep = true;
    }
    return !keep;
  }
  return false;
}
export function restoreRows(sh) {
  const f = sh.filter;
  for (const r of f.hiddenRows || []) sh.rowSize.set(r, f.heights?.[r] ?? sh.rowSize.def);
}
export function applyFilter(app, update) {
  const sh = app.sheet, f = sh.filter; if (!f) return;
  app.doc.structural('Filter', () => {
    restoreRows(sh);
    update?.(f);
    f.hiddenRows = []; f.heights = {};
    const cols = Object.keys(f.cols).map(Number), end = Math.min(sh.extent().r, f.r2);
    for (let r = f.r1 + 1; cols.length && r <= end; r++) {
      if (sh.rowSize.isHidden(r) || !cols.some(c => rowHiddenBy(app, sh, f, c, r))) continue;
      if (sh.rowSize.over.has(r)) f.heights[r] = sh.rowSize.get(r);
      f.hiddenRows.push(r); sh.rowSize.set(r, 0);
    }
  });
  app.grid.clampScroll();
  app.emit('filter');
}
export function setValueFilter(app, c, hide) {
  applyFilter(app, f => {
    if (hide?.size) f.cols[c] = { type: 'values', hide };
    else delete f.cols[c];
  });
}
export function setCondFilter(app, c, cond) {
  applyFilter(app, f => {
    if (cond) f.cols[c] = { type: 'cond', ...cond };
    else delete f.cols[c];
  });
}
