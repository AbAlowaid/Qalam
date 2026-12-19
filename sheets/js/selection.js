// Selection model: ranges, the active cell, keyboard movement and mouse extension. Merged cells always stay whole.
import { MAXR, MAXC } from './engine/values.js';
import { clamp } from './util.js';
import { rangesIntersect } from './engine/model.js';

export class Selection {
  constructor(app) { this.app = app; this.focus = { r: 0, c: 0 }; }
  get g() { return this.app.grid; }
  get sheet() { return this.app.sheet; }
  get ranges() { return this.g.sel.ranges; }
  get active() { return this.g.sel.active; }
  get last() { const r = this.ranges; return r[r.length - 1]; }

  expand(g) { // grow a range to take in any merged block it touches
    let out = { ...g }, changed = true;
    while (changed) { changed = false; for (const m of this.sheet.merges) if (rangesIntersect(out, m) && (m.r1 < out.r1 || m.r2 > out.r2 || m.c1 < out.c1 || m.c2 > out.c2)) { out = { r1: Math.min(out.r1, m.r1), c1: Math.min(out.c1, m.c1), r2: Math.max(out.r2, m.r2), c2: Math.max(out.c2, m.c2) }; changed = true; } }
    return out;
  }
  norm(r1, c1, r2, c2) { return { r1: clamp(Math.min(r1, r2), 0, MAXR - 1), c1: clamp(Math.min(c1, c2), 0, MAXC - 1), r2: clamp(Math.max(r1, r2), 0, MAXR - 1), c2: clamp(Math.max(c1, c2), 0, MAXC - 1) }; }
  commit(quiet) { this.g.saveSel(); this.g.invalidate(); if (!quiet) this.app.emit('selection'); }

  set(ranges, active, anchor, focus) {
    const g = this.g; g.sel.ranges = ranges.map(r => this.expand(r)); g.sel.active = active; g.sel.anchor = anchor || active; this.focus = focus || active; this.commit();
  }
  cell(r, c, { ensure = true } = {}) {
    const m = this.sheet.mergeAt(r, c); const rr = m ? m.r1 : r, cc = m ? m.c1 : c;
    this.set([m ? { ...m } : { r1: rr, c1: cc, r2: rr, c2: cc }], { r: rr, c: cc }, { r: rr, c: cc }, { r: rr, c: cc }); if (ensure) this.g.ensureVisible(rr, cc);
  }
  // click: plain, shift (extend from the anchor), ctrl (add a range)
  click(r, c, { shift, ctrl } = {}) {
    if (shift) return this.extendTo(r, c);
    const m = this.sheet.mergeAt(r, c); const rr = m ? m.r1 : r, cc = m ? m.c1 : c; const rg = m ? { ...m } : { r1: rr, c1: cc, r2: rr, c2: cc };
    if (ctrl) { this.g.sel.ranges.push(rg); this.g.sel.active = { r: rr, c: cc }; this.g.sel.anchor = { r: rr, c: cc }; this.focus = { r: rr, c: cc }; this.commit(); }
    else this.set([rg], { r: rr, c: cc }, { r: rr, c: cc }, { r: rr, c: cc });
  }
  extendTo(r, c) {
    const a = this.g.sel.anchor; const rg = this.expand(this.norm(a.r, a.c, r, c)); const rs = this.g.sel.ranges; rs[rs.length - 1] = rg; this.focus = { r, c }; this.commit();
  }
  cols(c1, c2, { shift, ctrl } = {}) {
    const a = this.g.sel.anchor; const from = shift ? a.c : c1; const rg = { r1: 0, c1: Math.min(from, c2), r2: MAXR - 1, c2: Math.max(from, c2) };
    if (ctrl) { this.g.sel.ranges.push(rg); } else this.g.sel.ranges = [rg];
    if (!shift) { this.g.sel.active = { r: this.sheet.scroll ? this.firstVisibleRow() : 0, c: Math.min(c1, c2) }; this.g.sel.anchor = { r: this.g.sel.active.r, c: c1 }; }
    this.focus = { r: this.g.sel.active.r, c: c2 }; this.commit();
  }
  rows(r1, r2, { shift, ctrl } = {}) {
    const a = this.g.sel.anchor; const from = shift ? a.r : r1; const rg = { r1: Math.min(from, r2), c1: 0, r2: Math.max(from, r2), c2: MAXC - 1 };
    if (ctrl) { this.g.sel.ranges.push(rg); } else this.g.sel.ranges = [rg];
    if (!shift) { this.g.sel.active = { r: Math.min(r1, r2), c: this.firstVisibleCol() }; this.g.sel.anchor = { r: r1, c: this.g.sel.active.c }; }
    this.focus = { r: r2, c: this.g.sel.active.c }; this.commit();
  }
  firstVisibleRow() { return this.g.rowAtV(this.g.headH + this.g.frozenSize().h + 1); }
  firstVisibleCol() { return this.g.colAtV(this.g.headW + this.g.frozenSize().w + 1); }
  all() { this.g.sel.ranges = [{ r1: 0, c1: 0, r2: MAXR - 1, c2: MAXC - 1 }]; this.commit(); }
  // select the block of data around the active cell (Ctrl+A first press), or everything
  region() {
    const s = this.sheet, a = this.active; const has = (r, c) => { const x = s.getCell(r, c); return x && x.v !== null && x.v !== undefined && x.v !== ''; };
    if (!has(a.r, a.c) && !has(a.r - 1, a.c) && !has(a.r + 1, a.c) && !has(a.r, a.c - 1) && !has(a.r, a.c + 1)) return null;
    let g = { r1: a.r, c1: a.c, r2: a.r, c2: a.c }, grew = true; const ex = s.extent();
    while (grew) { grew = false; for (let c = Math.max(0, g.c1 - 1); c <= Math.min(ex.c, g.c2 + 1); c++) for (let r = Math.max(0, g.r1 - 1); r <= Math.min(ex.r, g.r2 + 1); r++) { if (has(r, c) && (r < g.r1 || r > g.r2 || c < g.c1 || c > g.c2)) { g = { r1: Math.min(g.r1, r), c1: Math.min(g.c1, c), r2: Math.max(g.r2, r), c2: Math.max(g.c2, c) }; grew = true; } } }
    return g;
  }

  // ---- movement -------------------------------------------------------------------------------------------------------------------------
  visible(axis, i) { return (axis === 'r' ? this.sheet.rowSize : this.sheet.colSize).get(i) > 0; }
  step(r, c, dr, dc) {
    const s = this.sheet; const m = s.mergeAt(r, c);
    if (m) { if (dr > 0) r = m.r2; if (dr < 0) r = m.r1; if (dc > 0) c = m.c2; if (dc < 0) c = m.c1; }
    let nr = r + dr, nc = c + dc;
    while (dr && nr >= 0 && nr < MAXR && !this.visible('r', nr)) nr += dr; while (dc && nc >= 0 && nc < MAXC && !this.visible('c', nc)) nc += dc;
    if (nr < 0 || nr >= MAXR) nr = r; if (nc < 0 || nc >= MAXC) nc = c; return { r: nr, c: nc };
  }
  jump(r, c, dr, dc) { // Ctrl+Arrow: to the edge of the data block
    const s = this.sheet; const ex = s.extent(); const has = (rr, cc) => { const x = s.getCell(rr, cc); return x && x.v !== null && x.v !== undefined && x.v !== ''; };
    const inb = (rr, cc) => rr >= 0 && cc >= 0 && rr < MAXR && cc < MAXC; let { r: cr, c: cc } = { r, c };
    const next = (a, b) => ({ r: a + dr, c: b + dc });
    let n = next(cr, cc); if (!inb(n.r, n.c)) return { r, c };
    if (has(cr, cc) && has(n.r, n.c)) { while (inb(n.r, n.c) && has(n.r, n.c)) { cr = n.r; cc = n.c; n = next(cr, cc); } return { r: cr, c: cc }; }
    // jump to the next non-empty cell, or the sheet edge
    cr = n.r; cc = n.c; const lim = 2000;
    for (let i = 0; i < lim; i++) { if (!inb(cr, cc)) break; if (has(cr, cc)) return { r: cr, c: cc }; if ((dr > 0 && cr > ex.r + 1) || (dc > 0 && cc > ex.c + 1)) { return { r: dr > 0 ? MAXR - 1 : cr, c: dc > 0 ? MAXC - 1 : cc }; } cr += dr; cc += dc; }
    return { r: clamp(dr > 0 ? MAXR - 1 : dr < 0 ? 0 : r, 0, MAXR - 1), c: clamp(dc > 0 ? MAXC - 1 : dc < 0 ? 0 : c, 0, MAXC - 1) };
  }
  move(dr, dc, { shift, ctrl } = {}) {
    const from = shift ? this.focus : this.active; let t = ctrl ? this.jump(from.r, from.c, dr, dc) : this.step(from.r, from.c, dr, dc);
    if (ctrl) { while (!this.visible('r', t.r) && t.r > 0 && t.r < MAXR - 1) t.r -= dr || 0; }
    if (shift) { this.extendTo(t.r, t.c); this.g.ensureVisible(t.r, t.c); } else { this.cell(t.r, t.c); }
  }
  home(ctrl, shift) { const r = ctrl ? 0 : this.active.r; if (shift) { this.extendTo(r, 0); } else this.cell(r, 0); }
  end(ctrl) { const ex = this.sheet.extent(); this.cell(ctrl ? Math.max(0, ex.r) : this.active.r, ctrl ? Math.max(0, ex.c) : Math.max(0, ex.c)); }
  page(dir, shift) {
    const g = this.g, rows = Math.max(1, Math.floor((g.H - g.headH) / (g.sheet.rowSize.def * g.z)) - 2); const from = shift ? this.focus : this.active; const nr = clamp(from.r + dir * rows, 0, MAXR - 1);
    g.sheet.scroll.y = clamp(g.sheet.scroll.y + dir * rows * g.sheet.rowSize.def, 0, 1e9); g.clampScroll(); if (shift) this.extendTo(nr, from.c); else this.cell(nr, from.c);
  }
  // Enter / Tab inside a multi-cell selection cycles through it
  advance(dir) { // dir: 'down' | 'up' | 'right' | 'left'
    const rg = this.last, a = this.active; const multi = rg && (rg.r1 !== rg.r2 || rg.c1 !== rg.c2) && !this.sheet.mergeAt(a.r, a.c);
    const rtl = this.g.rtl; const hdir = d => (rtl ? (d === 'right' ? 'left' : 'right') : d);
    const d = dir === 'left' || dir === 'right' ? hdir(dir) : dir;
    if (!multi) { const m = { down: [1, 0], up: [-1, 0], right: [0, 1], left: [0, -1] }[d]; const t = this.step(a.r, a.c, m[0], m[1]); this.cell(t.r, t.c); return; }
    let { r, c } = a; const vert = d === 'down' || d === 'up'; const fwd = d === 'down' || d === 'right';
    const nextOf = (rr, cc) => { if (vert) { rr += fwd ? 1 : -1; if (rr > rg.r2) { rr = rg.r1; cc = cc + 1 > rg.c2 ? rg.c1 : cc + 1; } else if (rr < rg.r1) { rr = rg.r2; cc = cc - 1 < rg.c1 ? rg.c2 : cc - 1; } } else { cc += fwd ? 1 : -1; if (cc > rg.c2) { cc = rg.c1; rr = rr + 1 > rg.r2 ? rg.r1 : rr + 1; } else if (cc < rg.c1) { cc = rg.c2; rr = rr - 1 < rg.r1 ? rg.r2 : rr - 1; } } return { r: rr, c: cc }; };
    let n = nextOf(r, c); for (let i = 0; i < 1000 && (!this.visible('r', n.r) || !this.visible('c', n.c)); i++) n = nextOf(n.r, n.c);
    this.g.sel.active = n; this.g.sel.anchor = n; this.focus = n; this.g.ensureVisible(n.r, n.c); this.commit();
  }
}
