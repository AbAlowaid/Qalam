// Charts and pictures that float over the grid: drawn, selected, moved and resized.
import { icon } from './icons.js';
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
  clip(node, { x, y, w, h, pane }) {
    const inset = [pane.top - y, x + w - pane.right, y + h - pane.bottom, pane.left - x];
    node.style.clipPath = 'inset(' + inset.map(n => Math.max(-24, n) + 'px').join(' ') + ')';
    return x + w > pane.left && x < pane.right && y + h > pane.top && y < pane.bottom;
  }
  layout() {
    const g = this.app.grid; if (!g.sheet) return;
    if (this.selected && !this.sheet.charts.includes(this.selected.o) && !this.sheet.images.includes(this.selected.o)) this.select(null);
    const live = new Set();
    for (const it of this.all()) {
      live.add(it.o); let n = this.nodes.get(it.o);
      if (!n) { n = this.make(it); this.nodes.set(it.o, n); }
      const rect = g.anchorRect(it.o.anchor || { r: 0, c: 0 }, it.o.w, it.o.h);
      Object.assign(n.style, { left: rect.x + 'px', top: rect.y + 'px', width: rect.w + 'px', height: rect.h + 'px' });
      n.classList.toggle('sel', !!this.selected && this.selected.o === it.o);
      const inView = this.clip(n, rect); n.style.display = inView ? '' : 'none';
      if (it.kind === 'chart' && inView && n._w !== it.o.w + 'x' + it.o.h) {
        n._w = it.o.w + 'x' + it.o.h;
        this.paintChart(n, it.o, it.o.w, it.o.h);
      }
    }
    for (const [o, n] of this.nodes) if (!live.has(o)) { n.remove(); this.nodes.delete(o); }
  }
  refreshData() { for (const [o, n] of this.nodes) { if (o.series !== undefined) { n._w = null; } } this.layout(); }
  paintChart(n, ch, w, h) {
    const scale = Math.max(1, 320 / Math.max(1, w), 210 / Math.max(1, h));
    w *= scale; h *= scale;
    n.setAttribute('aria-label', ch.title || t('Chart', 'رسم بياني'));
    const first = !this.seen.has(ch); this.seen.add(ch); const holder = n.querySelector('.obj-body'); holder.innerHTML = renderChart(this.app, ch, Math.max(60, Math.round(w)), Math.max(60, Math.round(h)), this.sheet, { animate: first });
  }
  make(it) {
    const n = el('div', { class: 'obj ' + it.kind, tabindex: 0, role: 'group', 'aria-label': it.kind === 'chart' ? (it.o.title || t('Chart', 'رسم بياني')) : t('Picture', 'صورة') });
    const body = el('div', { class: 'obj-body' }); n.append(body);
    if (it.kind === 'chart') {
      const label = t('Edit chart', 'تعديل الرسم');
      const edit = () => this.app.run('chartEdit', it.o);
      n.append(el('button', { type: 'button', class: 'chart-edit', title: label, 'aria-label': label, html: icon('more'), onclick: edit }));
      n.addEventListener('keydown', e => { if (e.target === n && e.key === 'Enter') { e.preventDefault(); edit(); } });
    }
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
  // Preview just the box during a drag. Commit a single, undoable operation on release.
  down(e, it, n) {
    if (e.target.closest('button')) return;
    if (e.pointerType === 'touch' && this.selected?.o !== it.o) {
      this.app.panOrTap(e, () => this.select(it));
      return;
    }
    if (e.button !== 0 || !e.isPrimary) return;
    e.stopPropagation();
    if (!this.app.commitActive()) return;
    this.select(it);
    const g = this.app.grid, o = it.o, handle = e.target.dataset.h;
    const rect = g.anchorRect(o.anchor, o.w, o.h), z = g.z;
    const minW = it.kind === 'chart' ? 200 : 32, minH = it.kind === 'chart' ? 140 : 24;
    const grip = handle && handle.length === 2;
    const lock = it.kind === 'image' || o.lockRatio;
    const initial = { w: o.w, h: o.h, anchor: { ...o.anchor } };
    const doc = this.app.doc, sheet = this.sheet;
    let next, frame;
    const preview = () => {
      frame = 0;
      const r = g.anchorRect(next.anchor, next.w, next.h);
      Object.assign(n.style, { left: r.x + 'px', top: r.y + 'px', width: r.w + 'px', height: r.h + 'px' });
      this.clip(n, r);
      n.dataset.size = next.w + ' × ' + next.h;
    };
    const move = ev => {
      if (ev.pointerId !== e.pointerId) return;
      const dx = ev.clientX - e.clientX, dy = ev.clientY - e.clientY;
      if (!next && Math.hypot(dx, dy) < 3) return;
      let { w, h, anchor } = initial;
      const startX = rect.x + (g.rtl ? rect.w : 0);
      if (!handle) {
        anchor = this.pointToAnchor(startX + dx, rect.y + dy);
      } else {
        // Handles are physical directions. The anchor is the leading edge of the sheet.
        const dw = handle.includes('e') ? dx : handle.includes('w') ? -dx : 0;
        const dh = handle.includes('s') ? dy : handle.includes('n') ? -dy : 0;
        const horizontal = handle.includes(g.rtl ? 'e' : 'w');
        const vertical = handle.includes('n');
        const maxW = horizontal ? Math.max(w, (g.rtl ? g.W - rect.x : rect.x + rect.w) / z - g.headW / z) : 8192;
        const maxH = vertical ? Math.max(h, (rect.y + rect.h - g.headH) / z) : 8192;
        if (grip && (lock || ev.shiftKey)) {
          const delta = Math.abs(dw / w) > Math.abs(dh / h) ? dw / w : dh / h;
          const scale = clamp(1 + delta / z, Math.max(minW / w, minH / h), Math.min(maxW / w, maxH / h));
          w = Math.round(w * scale); h = Math.round(h * scale);
        } else {
          if (dw) w = clamp(Math.round(w + dw / z), minW, Math.floor(maxW));
          if (dh) h = clamp(Math.round(h + dh / z), minH, Math.floor(maxH));
        }
        if (horizontal || vertical) {
          const a = this.pointToAnchor(startX + (g.rtl ? -1 : 1) * (initial.w - w) * z, rect.y + (initial.h - h) * z);
          anchor = { ...anchor, ...(horizontal && { c: a.c, dx: a.dx }), ...(vertical && { r: a.r, dy: a.dy }) };
        }
      }
      next = { w, h, anchor };
      n.classList.add('dragging');
      if (!frame) frame = requestAnimationFrame(preview);
    };
    const end = ev => {
      if (ev.pointerId !== e.pointerId) return;
      n.removeEventListener('pointermove', move);
      for (const event of ['pointerup', 'pointercancel', 'lostpointercapture']) n.removeEventListener(event, end);
      cancelAnimationFrame(frame);
      n.classList.remove('dragging');
      if (ev.type === 'pointerup' && next && doc === this.app.doc && sheet === this.sheet) {
        doc.editObject(sheet, o, handle ? 'Resize object' : 'Move object', () => Object.assign(o, next));
      }
      this.layout();
    };
    n.setPointerCapture(e.pointerId);
    n.addEventListener('pointermove', move);
    for (const event of ['pointerup', 'pointercancel', 'lostpointercapture']) n.addEventListener(event, end);
  }
  pointToAnchor(px, py) {
    const g = this.app.grid;
    const vx = Math.max(g.headW, g.rtl ? g.W - px : px), y = Math.max(g.headH, py);
    const c = g.colAtV(vx), r = g.rowAtV(y);
    return { r, c, dx: Math.max(0, Math.round((vx - g.vx(c)) / g.z)), dy: Math.max(0, Math.round((y - g.vy(r)) / g.z)) };
  }
  nudge(it, dx, dy) { const g = this.app.grid; const o = it.o; const rect = g.anchorRect(o.anchor, o.w, o.h); const to = this.pointToAnchor(rect.x + dx * g.z + (g.rtl ? rect.w : 0), rect.y + dy * g.z); if (to) { this.app.doc.editObject(this.sheet, o, 'Move object', () => { o.anchor = to; }); this.layout(); } }
  add(kind, o) { this.app.doc.structural(kind === 'chart' ? 'Insert chart' : 'Insert picture', () => { (kind === 'chart' ? this.sheet.charts : this.sheet.images).push(o); }); this.layout(); this.select({ kind, o }); }
  remove(it) { this.app.doc.structural('Delete object', () => { const arr = it.kind === 'chart' ? this.sheet.charts : this.sheet.images; const i = arr.indexOf(it.o); if (i >= 0) arr.splice(i, 1); }); this.selected = null; this.layout(); this.app.emit('object', null); }
  // where a new object should appear: in view, near the selection
  defaultAnchor(w, h) { const g = this.app.grid; const sel = this.app.sel.last; const f = g.frozen; const r = Math.max(g.rowAtV(g.headH + g.frozenSize().h + 4), f.r); const c = Math.max(g.colAtV(g.headW + g.frozenSize().w + 4), f.c); return { r: Math.min(r + 2, sel ? Math.max(sel.r2 + 2, r) : r), c: Math.min(c + 1, MAXC - 1), dx: 0, dy: 0 }; }
}
