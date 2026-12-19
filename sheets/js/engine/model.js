// The workbook model: sheets with sparse cells, interned styles, sized rows and columns.
// Pure data and small helpers. All edits that need undo go through the document layer (doc.js).

import { MAXR, MAXC } from './values.js';

export const keyOf = (r, c) => r * MAXC + c;
export const rowOfKey = k => Math.floor(k / MAXC);
export const colOfKey = k => k % MAXC;

// Sizes of rows or columns: a default plus sparse overrides, with fast offset <-> index mapping.
export class SizeIndex {
  constructor(def, count) { this.def = def; this.count = count; this.over = new Map(); this._keys = null; this._pre = null; }
  get(i) { const v = this.over.get(i); return v === undefined ? this.def : v; }
  set(i, size) { if (size === this.def) this.over.delete(i); else this.over.set(i, size); this._keys = null; }
  setDefault(d) { this.def = d; this._keys = null; }
  isHidden(i) { return this.over.get(i) === 0; }
  _build() {
    const keys = [...this.over.keys()].sort((a, b) => a - b);
    const pre = new Float64Array(keys.length + 1);
    for (let i = 0; i < keys.length; i++) pre[i + 1] = pre[i] + (this.over.get(keys[i]) - this.def);
    this._keys = keys; this._pre = pre;
  }
  // number of overridden indices strictly below i
  _below(i) { const k = this._keys; let lo = 0, hi = k.length; while (lo < hi) { const m = (lo + hi) >> 1; if (k[m] < i) lo = m + 1; else hi = m; } return lo; }
  offset(i) { if (!this._keys) this._build(); if (i <= 0) return 0; return i * this.def + this._pre[this._below(i)]; }
  total() { return this.offset(this.count); }
  // the index whose span contains position y (clamped)
  indexAt(y) {
    if (!this._keys) this._build();
    if (y <= 0) return 0;
    let lo = 0, hi = this.count - 1;
    while (lo < hi) { const m = (lo + hi + 1) >> 1; if (this.offset(m) <= y) lo = m; else hi = m - 1; }
    // skip zero-size (hidden) indices that start at exactly y: pick the first visible one
    while (lo < this.count - 1 && this.get(lo) === 0) lo++;
    return lo;
  }
  clone() { const s = new SizeIndex(this.def, this.count); for (const [k, v] of this.over) s.over.set(k, v); return s; }
}

// Style table: every distinct style is stored once and cells hold its index.
export const DEFAULT_FONT = { fn: 'Plex', sz: 12 };
// Styles can come from files other people made, so values that end up in CSS or HTML are checked when a style is stored.
const HEX = /^#[0-9A-Fa-f]{6}$/;
const cleanStyle = o => {
  const out = { ...o };
  for (const k of ['c', 'bg']) if (out[k] !== undefined && !HEX.test(out[k])) delete out[k];
  if (out.fn !== undefined && !/^[\p{L}\p{N} ._-]{1,64}$/u.test(out.fn)) delete out.fn;
  if (out.sz !== undefined && !(typeof out.sz === 'number' && out.sz >= 1 && out.sz <= 409)) delete out.sz;
  for (const k of ['bl', 'br', 'bt', 'bb']) if (out[k] !== undefined) { try { const b = JSON.parse(out[k]); if (!/^[a-zA-Z]{1,16}$/.test(b.s) || (b.c && !HEX.test(b.c))) delete out[k]; } catch { delete out[k]; } }
  if (out.nf !== undefined && (typeof out.nf !== 'string' || out.nf.length > 250)) delete out.nf;
  return out;
};
export class StyleTable {
  constructor() { this.list = [{}]; this.map = new Map([['{}', 0]]); this.patchCache = new Map(); }
  get(id) { return this.list[id] || this.list[0]; }
  intern(obj) {
    obj = cleanStyle(obj); const clean = {}; for (const k of Object.keys(obj).sort()) { const v = obj[k]; if (v !== undefined && v !== null && v !== false && v !== '' && !(k === 'nf' && v === 'General')) clean[k] = v; }
    const key = JSON.stringify(clean);
    let id = this.map.get(key);
    if (id === undefined) { id = this.list.length; this.list.push(clean); this.map.set(key, id); }
    return id;
  }
  // apply a patch (keys with value null/undefined/false remove that property)
  patch(id, patch) {
    const pk = id + '|' + JSON.stringify(patch);
    const hit = this.patchCache.get(pk); if (hit !== undefined) return hit;
    const base = { ...this.get(id) };
    for (const k of Object.keys(patch)) { const v = patch[k]; if (v === null || v === undefined || v === false || v === '') delete base[k]; else base[k] = v; }
    const out = this.intern(base);
    if (this.patchCache.size > 5000) this.patchCache.clear();
    this.patchCache.set(pk, out);
    return out;
  }
}

export class Sheet {
  constructor(wb, name, id) {
    this.wb = wb; this.id = id; this.name = name;
    this.cells = new Map();
    this.colSize = new SizeIndex(wb.defaultColW, MAXC);
    this.rowSize = new SizeIndex(wb.defaultRowH, MAXR);
    this.colStyle = new Map(); this.rowStyle = new Map();
    this.merges = [];
    this.freeze = { r: 0, c: 0 };
    this.rtl = false; this.showGrid = true; this.showHeaders = true; this.tabColor = null; this.zoom = 1; this.visible = true;
    this.filter = null;            // { r1,c1,r2,c2, cols: { [c]: { type:'values', hide:Set } | { type:'cond', op, v1, v2 } }, sort? }
    this.cf = [];                  // conditional formatting rules
    this.dv = [];                  // data validation rules
    this.charts = []; this.images = [];
    this.pivot = null;             // { src: {sheet,r1,c1,r2,c2}, rowCol, colCol, valCol, fn, totals }: how this sheet's pivot table was made
    this.sparks = [];              // in-cell mini charts: { r, c, src: {r1,c1,r2,c2,sheet?}, type, color, ... }
    this.links = new Map(); this.notes = new Map();
    this.groups = { rows: new Map(), cols: new Map() }; // outline levels
    this.sel = { r: 0, c: 0, ranges: [{ r1: 0, c1: 0, r2: 0, c2: 0 }] }; this.scroll = { x: 0, y: 0 };
    this.ext = { r: -1, c: -1, dirty: false };
    this.print = { area: null, orientation: 'portrait', fit: true, gridlines: false, headers: false, paper: 'A4', margins: 'normal', repeatRows: 0 };
    this.version = 0;
  }
  key(r, c) { return r * MAXC + c; }
  getCell(r, c) { return this.cells.get(r * MAXC + c); }
  value(r, c) { const x = this.cells.get(r * MAXC + c); return x ? x.v : null; }
  // Replace a cell wholesale. cell === null removes it.
  putCell(r, c, cell) {
    const k = r * MAXC + c;
    if (cell === null || cell === undefined) { if (this.cells.delete(k)) this.ext.dirty = true; }
    else { this.cells.set(k, cell); if (r > this.ext.r) this.ext.r = r; if (c > this.ext.c) this.ext.c = c; }
    this.version++;
  }
  // Last used row/column (0-based), -1 when empty. Includes cells that only carry a style.
  extent() {
    if (this.ext.dirty) {
      let mr = -1, mc = -1;
      for (const k of this.cells.keys()) { const r = Math.floor(k / MAXC), c = k - r * MAXC; if (r > mr) mr = r; if (c > mc) mc = c; }
      this.ext = { r: mr, c: mc, dirty: false };
    }
    return this.ext;
  }
  styleAt(r, c) {
    const x = this.cells.get(r * MAXC + c);
    if (x && x.s !== undefined) return x.s;
    const rs = this.rowStyle.get(r); if (rs !== undefined) return rs;
    const cs = this.colStyle.get(c); return cs !== undefined ? cs : 0;
  }
  mergeAt(r, c) { for (const m of this.merges) if (r >= m.r1 && r <= m.r2 && c >= m.c1 && c <= m.c2) return m; return null; }
}

export class Workbook {
  constructor() {
    this.defaultColW = 104; this.defaultRowH = 26;
    this.styles = new StyleTable();
    this.sheets = []; this.nextId = 1;
    this.names = new Map();    // UPPER name -> { name, ref (formula text), sheet: scope sheet id|null }
    this.tables = new Map();   // UPPER name -> { name, sheet, r1,c1,r2,c2, headers: bool, totals: bool, style }
    this.props = { title: '', author: '', date1904: false };
    this.active = 0;
    this.calc = null;
    this.locale = { dateOrder: 'mdy' };
  }
  addSheet(name, index) {
    const sh = new Sheet(this, name || this.freeName('Sheet'), this.nextId++);
    if (index === undefined || index >= this.sheets.length) this.sheets.push(sh); else this.sheets.splice(index, 0, sh);
    return sh;
  }
  freeName(base) { let i = this.sheets.length + 1; const taken = new Set(this.sheets.map(s => s.name.toLowerCase())); let n = base + i; while (taken.has(n.toLowerCase())) n = base + (++i); return n; }
  sheetByName(n) { if (n == null) return null; const l = String(n).toLowerCase(); return this.sheets.find(s => s.name.toLowerCase() === l) || null; }
  sheetById(id) { return this.sheets.find(s => s.id === id) || null; }
  indexOf(sheet) { return this.sheets.indexOf(sheet); }
}

// ---- Range utilities --------------------------------------------------------------------------------
export const rangeContains = (g, r, c) => r >= g.r1 && r <= g.r2 && c >= g.c1 && c <= g.c2;
export const rangesIntersect = (a, b) => a.r1 <= b.r2 && a.r2 >= b.r1 && a.c1 <= b.c2 && a.c2 >= b.c1;
export const normRange = g => ({ r1: Math.min(g.r1, g.r2), c1: Math.min(g.c1, g.c2), r2: Math.max(g.r1, g.r2), c2: Math.max(g.c1, g.c2) });
export const rangeArea = g => (g.r2 - g.r1 + 1) * (g.c2 - g.c1 + 1);
