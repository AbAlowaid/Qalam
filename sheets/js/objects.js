// Charts and pictures that float over the grid: drawn, selected, moved and resized.
import { renderChart } from './chart-render.js';
import { el, clamp } from './util.js';
import { t } from './i18n.js';
import { MAXC } from './engine/values.js';

const urlCache = new WeakMap();
const imgUrl = im => { let u = urlCache.get(im); if (!u) { u = URL.createObjectURL(new Blob([im.data], { type: im.mime })); urlCache.set(im, u); } return u; };

export class ObjectsLayer {
  constructor(app) {
    this.app = app; this.root = el('div', { class: 'objects' }); app.grid.layer.append(this.root); this.nodes = new Map(); this.selected = null; this.seen = new WeakSet();
    app.on('change', () => this.refreshData()); app.on('lang', () => this.refreshData()); app.on('theme', () => this.refreshData());
    document.addEventListener('keydown', e => { if (!this.selected || /INPUT|TEXTAREA|SELECT/.test(document.activeElement.tagName) || document.querySelector('.veil')) return; if (e.key === 'Delete' || e.key === 'Backspace') { e.preventDefault(); this.remove(this.selected); } else if (e.key === 'Escape') this.select(null); else if (e.key.startsWith('Arrow')) { e.preventDefault(); const d = e.shiftKey ? 10 : 1; this.nudge(this.selected, e.key === 'ArrowLeft' ? -d : e.key === 'ArrowRight' ? d : 0, e.key === 'ArrowUp' ? -d : e.key === 'ArrowDown' ? d : 0); } });
    app.grid.canvas.addEventListener('pointerdown', () => { if (this.selected) this.select(null); }, true);
  }
  get sheet() { return this.app.sheet; }
  all() { const s = this.sheet; return [...s.charts.map(o => ({ kind: 'chart', o })), ...s.images.map(o => ({ kind: 'image', o }))]; }
  layout() {
    const g = this.app.grid; if (!g.sheet) return; const live = new Set();
    for (const it of this.all()) {
      live.add(it.o); let n = this.nodes.get(it.o);
      if (!n) { n = this.make(it); this.nodes.set(it.o, n); }
      const rect = g.anchorRect(it.o.anchor || { r: 0, c: 0 }, it.o.w, it.o.h);
      Object.assign(n.style, { left: rect.x + 'px', top: rect.y + 'px', width: rect.w + 'px', height: rect.h + 'px' });
      n.classList.toggle('sel', !!this.selected && this.selected.o === it.o);
      const inView = rect.x + rect.w > 0 && rect.x < g.W && rect.y + rect.h > 0 && rect.y < g.H; n.style.display = inView ? '' : 'none';
      if (it.kind === 'chart' && inView && n._w !== Math.round(rect.w) + 'x' + Math.round(rect.h)) { n._w = Math.round(rect.w) + 'x' + Math.round(rect.h); this.paintChart(n, it.o, rect.w, rect.h); }
    }
    for (const [o, n] of this.nodes) if (!live.has(o)) { n.remove(); this.nodes.delete(o); }
  }
  refreshData() { for (const [o, n] of this.nodes) { if (o.series !== undefined) { n._w = null; } } this.layout(); }
  paintChart(n, ch, w, h) {
    const first = !this.seen.has(ch); this.seen.add(ch); const holder = n.querySelector('.obj-body'); holder.innerHTML = renderChart(this.app, ch, Math.max(60, Math.round(w)), Math.max(60, Math.round(h)), this.sheet, { animate: first });
  }
  make(it) {
    const n = el('div', { class: 'obj ' + it.kind, tabindex: 0, role: 'img', 'aria-label': it.kind === 'chart' ? (it.o.title || t('Chart', 'رسم بياني')) : t('Picture', 'صورة') });
    const body = el('div', { class: 'obj-body' }); n.append(body);
    if (it.kind === 'image') body.append(el('img', { src: imgUrl(it.o), alt: '', draggable: 'false' }));
    for (const h of ['nw', 'n', 'ne', 'e', 'se', 's', 'sw', 'w']) n.append(el('i', { class: 'h h-' + h, dataset: { h } }));
    n.addEventListener('pointerdown', e => this.down(e, it, n));
    n.addEventListener('dblclick', () => { if (it.kind === 'chart') this.app.run('chartEdit', it.o); });
    n.addEventListener('contextmenu', e => { e.preventDefault(); e.stopPropagation(); this.select(it); this.app.openObjectMenu(e.clientX, e.clientY, it); });
    n.addEventListener('focus', () => { if (!this.selected || this.selected.o !== it.o) this.select(it); });
    this.root.append(n); return n;
  }
  select(it) {
    this.selected = it; this.app.emit('object', it);
    for (const [o, n] of this.nodes) n.classList.toggle('sel', !!it && it.o === o);
    if (it) { const n = this.nodes.get(it.o); if (n && document.activeElement !== n) n.focus({ preventScroll: true }); }
  }
  down(e, it, n) {
    if (e.button !== 0) { if (e.button === 2) this.select(it); return; }
    e.stopPropagation(); this.select(it); if (this.app.editor.active) this.app.editor.commit({ move: null });
    const g = this.app.grid; const handle = e.target.dataset && e.target.dataset.h; const o = it.o;
    const start = { x: e.clientX, y: e.clientY, w: o.w, h: o.h, a: { ...o.anchor } }; const z = g.z; const before = this.app.doc.snapshot();
    const startRect = g.anchorRect(o.anchor, o.w, o.h); const hostRect = g.host.getBoundingClientRect(); let moved = false;
    const move = ev => {
      moved = true; const dx = (ev.clientX - start.x) / z * (g.rtl ? -1 : 1), dy = (ev.clientY - start.y) / z;
      if (!handle) { const to = this.pointToAnchor(startRect.x + (ev.clientX - start.x) + (g.rtl ? startRect.w : 0), startRect.y + (ev.clientY - start.y)); if (to) o.anchor = to; }
      else {
        let w = start.w, h = start.h; const hx = g.rtl ? -1 : 1;
        if (handle.includes('e')) w = start.w + dx; if (handle.includes('w')) w = start.w - dx; if (handle.includes('s')) h = start.h + dy; if (handle.includes('n')) h = start.h - dy;
        if (it.kind === 'image' && (handle.length === 2)) { const ratio = start.w / start.h; h = w / ratio; }
        o.w = Math.max(60, Math.round(w)); o.h = Math.max(40, Math.round(h)); void hx;
        if (handle.includes('w') || handle.includes('n')) { const dw = start.w - o.w, dh = start.h - o.h; const base = g.anchorRect(start.a, start.w, start.h); const to = this.pointToAnchor(base.x + (g.rtl ? 0 : (handle.includes('w') ? dw * z : 0)) + (g.rtl ? (handle.includes('w') ? -dw * z : 0) + base.w : 0), base.y + (handle.includes('n') ? dh * z : 0)); if (to) o.anchor = to; }
      }
      n._w = null; this.layout();
    };
    const up = () => {
      removeEventListener('pointermove', move); removeEventListener('pointerup', up);
      if (moved) { const after = this.app.doc.snapshot(); const d = this.app.doc; d.undoStack.push({ label: 'Move object', entries: [{ t: 'op', undo: () => d.restore(before), redo: () => d.restore(after) }], touched: new Map(), structural: true }); d.redoStack.length = 0; d.dirty = true; this.app.onDocChange({ type: 'objects' }); }
    };
    addEventListener('pointermove', move); addEventListener('pointerup', up); void hostRect;
  }
  pointToAnchor(px, py) { // canvas-relative point -> cell anchor with offsets
    const g = this.app.grid; const hostRect = g.host.getBoundingClientRect(); const x = clamp(px - (px > 1e5 ? 0 : 0), 0, g.W - 1), y = clamp(py, g.headH, g.H - 1);
    const vx = g.rtl ? g.W - x : x; const c = g.colAtV(Math.max(g.headW, vx)), r = g.rowAtV(y); void hostRect;
    return { r, c, dx: Math.max(0, Math.round((Math.max(g.headW, vx) - g.vx(c)) / g.z)), dy: Math.max(0, Math.round((y - g.vy(r)) / g.z)) };
  }
  nudge(it, dx, dy) { const g = this.app.grid; const o = it.o; const rect = g.anchorRect(o.anchor, o.w, o.h); const to = this.pointToAnchor(rect.x + dx * g.z * (g.rtl ? -1 : 1) + (g.rtl ? rect.w : 0), rect.y + dy * g.z); if (to) { this.app.doc.structural('Move object', () => { o.anchor = to; }); this.layout(); } }
  add(kind, o) { this.app.doc.structural(kind === 'chart' ? 'Insert chart' : 'Insert picture', () => { (kind === 'chart' ? this.sheet.charts : this.sheet.images).push(o); }); this.layout(); this.select({ kind, o }); }
  remove(it) { this.app.doc.structural('Delete object', () => { const arr = it.kind === 'chart' ? this.sheet.charts : this.sheet.images; const i = arr.indexOf(it.o); if (i >= 0) arr.splice(i, 1); }); this.selected = null; this.layout(); this.app.emit('object', null); }
  // where a new object should appear: in view, near the selection
  defaultAnchor(w, h) { const g = this.app.grid; const sel = this.app.sel.last; const f = g.frozen; const r = Math.max(g.rowAtV(g.headH + g.frozenSize().h + 4), f.r); const c = Math.max(g.colAtV(g.headW + g.frozenSize().w + 4), f.c); return { r: Math.min(r + 2, sel ? Math.max(sel.r2 + 2, r) : r), c: Math.min(c + 1, MAXC - 1), dx: 0, dy: 0 }; }
}
