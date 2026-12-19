// Dragging a column border changes the widths of the two columns beside it. One drag is one undo step; Escape cancels.
import * as T from './tables.js';

const NEAR = 5; // pixels either side of a border that count as on it

export class TableDrag {
  constructor(ed) {
    this.ed = ed;
    this.raf = 0;
    const page = ed.page;
    page.addEventListener('pointermove', e => { if (e.pointerType !== 'touch' && !this.drag && !e.buttons) this.hover(e); });
    page.addEventListener('pointerleave', () => { page.style.cursor = ''; });
    page.addEventListener('pointerdown', e => this.press(e), true);
  }
  // Which border of which table is under the pointer, if any.
  hit(e) {
    const td = e.target.closest && e.target.closest('td');
    if (!td || !this.ed.page.contains(td)) return null;
    const t = td.closest('table');
    if (!t || t.closest('td')) return null;
    const r = t.getBoundingClientRect();
    const edges = T.columnEdges(t);
    const z = this.ed.layout.zoom || 1;
    for (let i = 0; i < edges.length - 1; i++) {
      const x = r.left + edges[i] * r.width;
      if (Math.abs(e.clientX - x) <= NEAR * z) return { t, i, r };
    }
    return null;
  }
  hover(e) {
    if (this.raf) return;
    this.raf = requestAnimationFrame(() => { this.raf = 0; this.ed.page.style.cursor = this.hit(e) ? 'col-resize' : ''; });
  }
  press(e) {
    if (e.button > 0 || e.pointerType === 'touch') return;
    const h = this.hit(e);
    if (!h) return;
    e.preventDefault(); e.stopPropagation();
    const { t, i, r } = h, ed = this.ed;
    ed.commit();
    ed.layout.clear();
    const base = T.columnEdges(t).map((v, k, a) => v - (a[k - 1] || 0)); // fractions of the width
    const was = T.widthsOf(t);
    const min = Math.min(0.5, 28 / r.width);
    const x0 = e.clientX, a0 = base[i], b0 = base[i + 1];
    const id = e.pointerId;
    let next = base.slice(), raf = 0;
    const apply = () => { raf = 0; T.setWidths(t, next); };
    const move = ev => {
      const d = (ev.clientX - x0) / r.width;
      const a = Math.min(a0 + b0 - min, Math.max(min, a0 + d));
      next = base.slice(); next[i] = a; next[i + 1] = a0 + b0 - a;
      if (!raf) raf = requestAnimationFrame(apply);
    };
    const finish = ok => {
      removeEventListener('pointermove', move, true); removeEventListener('pointerup', up, true); removeEventListener('pointercancel', cancel, true); removeEventListener('keydown', key, true);
      if (raf) cancelAnimationFrame(raf);
      document.documentElement.style.cursor = '';
      if (ok) { T.setWidths(t, next); ed.afterInput(); ed.touch(true); }
      else if (was.length) T.setWidths(t, was);
      ed.layout.schedulePaginate();
    };
    const up = ev => { if (ev.pointerId === id) finish(true); }, cancel = ev => { if (ev.pointerId === id) finish(false); };
    const key = ev => { if (ev.key === 'Escape') { ev.preventDefault(); ev.stopPropagation(); finish(false); } };
    addEventListener('pointermove', move, true); addEventListener('pointerup', up, true); addEventListener('pointercancel', cancel, true); addEventListener('keydown', key, true);
    document.documentElement.style.cursor = 'col-resize';
  }
}
