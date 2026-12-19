// The grid: a canvas renderer for very large sheets. Only visible cells are drawn.
// Handles freeze panes, right-to-left sheets (mirrored), zoom, merged cells, text overflow, wrapping,
// borders, conditional formats, selection, and custom scrollbars.
import { sheetIsDark } from './i18n.js';
import { tablePart, tableLook } from './table-style.js';
import { drawSparkline, sparkValues } from './sparkline.js';
import { MAXR, MAXC, colName, E, isErr } from './engine/values.js';
import { rangeContains } from './engine/model.js';
import { makeCF } from './cf.js';
import { fontStack, textDir, contrastText, clamp, raf } from './util.js';

const HEADER_BASE_W = 46, HEADER_H = 26;
const BSTYLE = { thin: [1, null], medium: [2, null], thick: [3, null], dashed: [1, [4, 3]], dotted: [1, [1, 2]], double: [3, 'double'], hair: [1, [1, 1]], mediumDashed: [2, [5, 3]] };

export class Grid {
  constructor(host, app) {
    this.app = app; this.host = host;
    this.canvas = document.createElement('canvas'); this.canvas.className = 'grid-canvas';
    host.append(this.canvas);
    // Keyboard focus lives in an invisible text box so that any keyboard layout, IME or phone keyboard can start typing into a cell.
    this.catcher = document.createElement('textarea'); this.catcher.className = 'catcher'; this.catcher.setAttribute('inputmode', 'none'); this.catcher.setAttribute('autocomplete', 'off'); this.catcher.setAttribute('autocapitalize', 'off'); this.catcher.spellcheck = false; this.catcher.setAttribute('role', 'grid'); this.catcher.setAttribute('aria-label', 'Spreadsheet');
    host.append(this.catcher);
    this.catcher.addEventListener('input', e => { if (e.isComposing) return; this.takeTyping(); }); this.catcher.addEventListener('compositionend', () => this.takeTyping());
    this.ctx = this.canvas.getContext('2d', { alpha: false });
    this.layer = document.createElement('div'); this.layer.className = 'grid-layer'; host.append(this.layer);   // DOM overlays: charts, pictures, filter buttons, editor
    this.vbar = this._bar('v'); this.hbar = this._bar('h');
    this.W = 0; this.H = 0; this.dpr = 1; this.sheet = null;
    this.sel = { ranges: [{ r1: 0, c1: 0, r2: 0, c2: 0 }], active: { r: 0, c: 0 }, anchor: { r: 0, c: 0 } };
    this.copyRange = null; this.refHighlights = []; this.dragPreview = null; this.hover = null;
    this.tables = []; this._tblCache = new WeakMap(); this.measureCache = new Map(); this.colors = {}; this.objects = new Map(); this.cfx = null; this.editing = null;
    this.invalidate = raf(() => this.render());
    this.readTheme();
    new ResizeObserver(() => this.resize()).observe(host);
    document.fonts && document.fonts.addEventListener && document.fonts.addEventListener('loadingdone', () => { this.measureCache.clear(); this.invalidate(); });
    this.resize();
  }

  get doc() { return this.app.doc; }
  focus() { this.catcher.focus({ preventScroll: true }); }
  takeTyping() { const v = this.catcher.value; this.catcher.value = ''; if (v && !this.app.editor.active) { const a = this.sel.active; this.app.startEdit(a.r, a.c, { text: v, mode: 'enter' }); } }

  readTheme() {
    const cs = getComputedStyle(this.host); const g = n => cs.getPropertyValue(n).trim();
    const dark = sheetIsDark();
    this.colors = {
      bg: dark ? '#111B1F' : '#FFFFFF', grid: dark ? '#2A3A40' : '#E3DFD4', text: dark ? '#ECE7DA' : '#17262E', textMuted: dark ? '#8EA0A5' : '#7A8589',
      headBg: dark ? '#1A282D' : '#F4F0E6', headText: dark ? '#A5B1B3' : '#5B6970', headLine: dark ? '#2F4249' : '#D8D3C6', headSelBg: dark ? '#26413A' : '#DCEBE1', headSelText: dark ? '#CFEFDF' : '#12513A',
      accent: g('--accent') || '#1B7A53', accentSoft: dark ? 'rgba(76,195,138,0.16)' : 'rgba(27,122,83,0.10)', border: dark ? '#ECE7DA' : '#17262E', dark,
      link: dark ? '#7FB8FF' : '#1A55C9', error: dark ? '#FF8A80' : '#B3261E',
    };
    this.measureCache.clear(); this.invalidate();
  }

  setSheet(sheet) { this.sheet = sheet; this.sel = this._selFor(sheet); this.cfx = null; this.invalidate(); this.layoutObjects(); }
  _selFor(sheet) { const s = sheet.sel; return { ranges: s.ranges.map(g => ({ ...g })), active: { r: s.r, c: s.c }, anchor: { r: s.r, c: s.c } }; }
  saveSel() { if (!this.sheet) return; const s = this.sheet.sel; s.r = this.sel.active.r; s.c = this.sel.active.c; s.ranges = this.sel.ranges.map(g => ({ ...g })); }

  resize() {
    const r = this.host.getBoundingClientRect(); this.W = Math.max(1, Math.floor(r.width)); this.H = Math.max(1, Math.floor(r.height));
    this.dpr = window.devicePixelRatio || 1;
    this.canvas.width = Math.round(this.W * this.dpr); this.canvas.height = Math.round(this.H * this.dpr);
    this.canvas.style.width = this.W + 'px'; this.canvas.style.height = this.H + 'px';
    this.measureCache.clear(); this.clampScroll(); this.invalidate(); this.layoutObjects();
  }

  // ---- geometry ----------------------------------------------------------------------------------------------------
  get z() { return this.sheet ? this.sheet.zoom : 1; }
  get rtl() { return !!(this.sheet && this.sheet.rtl); }
  get hz() { return clamp(this.z, 0.85, 1.35); }
  get headW() { if (!this.sheet || this.sheet.showHeaders === false) return 0; const rows = Math.max(99, this.sheet.extent().r + 1, this._lastRow()); return Math.round((HEADER_BASE_W + Math.max(0, String(rows).length - 3) * 9) * this.hz); }
  get headH() { return !this.sheet || this.sheet.showHeaders === false ? 0 : Math.round(HEADER_H * this.hz); }
  _lastRow() { return this._lr || 0; }
  // Keep part of the grid pannable on narrow screens without changing the saved panes.
  get frozen() {
    const s = this.sheet, f = s.freeze;
    const fit = (size, n, available) => {
      if (!n) return 0;
      const limit = Math.max(0, available - Math.min(140, available * .45)) / this.z;
      return size.offset(n) <= limit ? n : size.indexAt(limit);
    };
    return { r: f.r ? fit(s.rowSize, Math.min(f.r, MAXR - 1), this.H - this.headH) : 0,
      c: f.c ? fit(s.colSize, Math.min(f.c, MAXC - 1), this.W - this.headW) : 0 };
  }
  paneBounds(r, c) {
    const f = this.frozen, size = this.frozenSize();
    const x = this.headW + size.w, y = this.headH + size.h;
    const start = c < f.c ? this.headW : x, end = c < f.c ? x : this.W;
    return { left: this.rtl ? this.W - end : start, right: this.rtl ? this.W - start : end,
      top: r < f.r ? this.headH : y, bottom: r < f.r ? y : this.H };
  }
  frozenSize() { const f = this.frozen, s = this.sheet; return { w: s.colSize.offset(f.c) * this.z, h: s.rowSize.offset(f.r) * this.z, cw: s.colSize.offset(f.c), ch: s.rowSize.offset(f.r) }; }
  scrollLimits() {
    const s = this.sheet, ex = s.extent(), z = this.z, fz = this.frozenSize();
    const vw = (this.W - this.headW - fz.w) / z, vh = (this.H - this.headH - fz.h) / z;
    const rowsLimit = Math.min(MAXR, Math.max(ex.r + 1 + 60, (this._lr || 0) + 40, 200)), colsLimit = Math.min(MAXC, Math.max(ex.c + 1 + 12, (this._lc || 0) + 8, 30));
    const totalW = s.colSize.offset(colsLimit) - fz.cw, totalH = s.rowSize.offset(rowsLimit) - fz.ch;
    return { maxX: Math.max(0, totalW - vw), maxY: Math.max(0, totalH - vh), totalW, totalH, vw, vh };
  }
  clampScroll() { if (!this.sheet) return; const l = this.scrollLimits(); const sc = this.sheet.scroll; sc.x = clamp(sc.x, 0, l.maxX); sc.y = clamp(sc.y, 0, l.maxY); }
  scrollBy(dx, dy) { const sc = this.sheet.scroll; sc.x += dx / this.z; sc.y += dy / this.z; this.clampScroll(); this.invalidate(); this.layoutObjects(); this.app.emit('scroll'); }
  scrollTo(x, y) { const sc = this.sheet.scroll; if (x !== undefined) sc.x = x; if (y !== undefined) sc.y = y; this.clampScroll(); this.invalidate(); this.layoutObjects(); this.app.emit('scroll'); }

  // virtual (left-to-right) x of a column's left edge; the physical x is mirrored for right-to-left sheets
  vx(c) { const s = this.sheet, f = this.frozen, z = this.z; if (c < f.c) return this.headW + s.colSize.offset(c) * z; const fz = s.colSize.offset(f.c); return this.headW + fz * z + (s.colSize.offset(c) - fz - s.scroll.x) * z; }
  vy(r) { const s = this.sheet, f = this.frozen, z = this.z; if (r < f.r) return this.headH + s.rowSize.offset(r) * z; const fz = s.rowSize.offset(f.r); return this.headH + fz * z + (s.rowSize.offset(r) - fz - s.scroll.y) * z; }
  cw(c) { return this.sheet.colSize.get(c) * this.z; }
  // Jump over runs of hidden records in each drawing pass.
  nextVisibleRow(r) {
    const rows = this.sheet.rowSize;
    return Math.max(r + 1, rows.indexAt(rows.offset(r) + .01));
  }
  rh(r) { return this.sheet.rowSize.get(r) * this.z; }
  px(vx, w) { return this.rtl ? this.W - vx - w : vx; }
  // physical rectangle of a cell (ignores merges)
  cellRect(r, c) { const w = this.cw(c), h = this.rh(r); return { x: this.px(this.vx(c), w), y: this.vy(r), w, h }; }
  // rectangle of a cell or the merged block containing it
  blockRect(r, c) {
    const m = this.sheet.mergeAt(r, c); if (!m) return this.cellRect(r, c);
    const a = this.cellRect(m.r1, m.c1), b = this.cellRect(m.r2, m.c2);
    const x1 = Math.min(a.x, b.x), x2 = Math.max(a.x + a.w, b.x + b.w);
    return { x: x1, y: a.y, w: x2 - x1, h: b.y + b.h - a.y };
  }
  rangeRect(g) {
    const a = this.cellRect(g.r1, g.c1), b = this.cellRect(g.r2, g.c2);
    const x1 = Math.min(a.x, b.x), x2 = Math.max(a.x + a.w, b.x + b.w);
    return { x: x1, y: a.y, w: x2 - x1, h: b.y + b.h - a.y };
  }
  colAtV(vx) { const s = this.sheet, f = this.frozen, z = this.z; const x = vx - this.headW; const fz = s.colSize.offset(f.c); if (x < fz * z) return Math.min(MAXC - 1, s.colSize.indexAt(x / z)); return Math.min(MAXC - 1, s.colSize.indexAt(fz + s.scroll.x + (x - fz * z) / z)); }
  rowAtV(vy) { const s = this.sheet, f = this.frozen, z = this.z; const y = vy - this.headH; const fz = s.rowSize.offset(f.r); if (y < fz * z) return Math.min(MAXR - 1, s.rowSize.indexAt(y / z)); return Math.min(MAXR - 1, s.rowSize.indexAt(fz + s.scroll.y + (y - fz * z) / z)); }
  // hit test in canvas pixels
  hit(px, py) {
    const s = this.sheet; const vx = this.rtl ? this.W - px : px;
    const hw = this.headW, hh = this.headH;
    if (vx < hw && py < hh) return { type: 'corner' };
    if (py < hh) {
      const c = this.colAtV(vx); const left = this.vx(c), right = left + this.cw(c);
      if (this.cw(c) > 0 && Math.abs(vx - right) <= 4) return { type: 'colResize', c };
      if (c > 0 && Math.abs(vx - left) <= 4) { const p = c - 1; return this.cw(p) > 0 ? { type: 'colResize', c: p } : { type: 'colUnhide', c: p }; }
      return { type: 'colHeader', c };
    }
    if (vx < hw) {
      const r = this.rowAtV(py); const top = this.vy(r), bot = top + this.rh(r);
      if (this.rh(r) > 0 && Math.abs(py - bot) <= 3) return { type: 'rowResize', r };
      if (r > 0 && Math.abs(py - top) <= 3 && this.rh(r - 1) > 0) return { type: 'rowResize', r: r - 1 };
      return { type: 'rowHeader', r };
    }
    return { type: 'cell', r: this.rowAtV(py), c: this.colAtV(vx) };
  }
  // is the point on the fill handle of the primary selection range?
  onFillHandle(px, py) {
    if (this.editing) return false; const g = this.sel.ranges[this.sel.ranges.length - 1]; if (!g || g.r1 === 0 && g.r2 === MAXR - 1 || g.c1 === 0 && g.c2 === MAXC - 1) return false;
    const rr = this.rangeRect({ r1: g.r2, c1: g.c2, r2: g.r2, c2: g.c2 }); const hx = this.rtl ? rr.x : rr.x + rr.w, hy = rr.y + rr.h;
    return Math.abs(px - hx) <= 6 && Math.abs(py - hy) <= 6;
  }
  onSelEdge(px, py) {
    const g = this.sel.ranges[this.sel.ranges.length - 1]; if (!g || this.editing) return false; if (g.r1 === 0 && g.r2 === MAXR - 1 || g.c1 === 0 && g.c2 === MAXC - 1) return false;
    const rr = this.rangeRect(g); const t = 3;
    const inside = px >= rr.x - t && px <= rr.x + rr.w + t && py >= rr.y - t && py <= rr.y + rr.h + t; if (!inside) return false;
    const strictIn = px > rr.x + t && px < rr.x + rr.w - t && py > rr.y + t && py < rr.y + rr.h - t; return !strictIn;
  }

  ensureVisible(r, c, pad = 0) {
    const s = this.sheet, f = this.frozen, z = this.z, sc = s.scroll; const fz = this.frozenSize();
    const rect = this.blockRect(r, c);
    const m = s.mergeAt(r, c); const rr = m ? m.r1 : r, cc = m ? m.c1 : c;
    // vertical
    if (rr >= f.r) {
      const top = s.rowSize.offset(rr) - fz.ch, h = s.rowSize.get(rr), vh = (this.H - this.headH - fz.h) / z;
      if (top < sc.y) sc.y = top - pad; else if (top + h > sc.y + vh) sc.y = top + h - vh + pad;
    }
    if (cc >= f.c) {
      const left = s.colSize.offset(cc) - fz.cw, w = s.colSize.get(cc), vw = (this.W - this.headW - fz.w) / z;
      if (left < sc.x) sc.x = left - pad; else if (left + w > sc.x + vw) sc.x = left + w - vw + pad;
    }
    void rect; this.clampScroll(); this.invalidate(); this.layoutObjects();
  }

  // ---- text measuring -------------------------------------------------------------------------------------------------------
  fontFor(st, z) {
    const px = Math.max(4, (st.sz || 11) * (96 / 72) * z);
    return `${st.i ? 'italic ' : ''}${st.b ? '700 ' : '400 '}${px.toFixed(2)}px ${fontStack(st.fn)}`;
  }
  measure(font, text) {
    const key = font + '|' + text; let w = this.measureCache.get(key);
    if (w === undefined) { this.ctx.font = font; w = this.ctx.measureText(text).width; if (this.measureCache.size > 6000) this.measureCache.clear(); this.measureCache.set(key, w); }
    return w;
  }

  // ---- rendering ---------------------------------------------------------------------------------------------------------------------
  render() {
    const sheet = this.sheet; if (!sheet) return;
    const ctx = this.ctx, W = this.W, H = this.H, dpr = this.dpr, C = this.colors;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.fillStyle = C.bg; ctx.fillRect(0, 0, W, H);
    this.cfx = makeCF(this.doc, sheet);
    this.sparkAt = sheet.sparks.length ? new Map(sheet.sparks.map(s => [s.r * MAXC + s.c, s])) : null;
    this.tables = [...this.doc.wb.tables.values()].filter(t => t.sheet === sheet.id); if (!this._tblCache || this._tblSheet !== sheet || this._tblVer !== this.doc.wb.tables.size + ':' + this.colors.dark) { this._tblCache = new WeakMap(); this._tblSheet = sheet; this._tblVer = this.doc.wb.tables.size + ':' + this.colors.dark; }
    this._frame = { merges: sheet.merges.filter(m => true), covered: new Map() };
    const z = this.z, f = this.frozen, fz = this.frozenSize();
    const hw = this.headW, hh = this.headH;
    // visible index ranges
    const colScrollFrom = this.colAtV(hw + fz.w + 1), colScrollTo = Math.min(MAXC - 1, this.colAtV(W - 1));
    const rowScrollFrom = this.rowAtV(hh + fz.h + 1), rowScrollTo = Math.min(MAXR - 1, this.rowAtV(H - 1));
    this._lr = rowScrollTo; this._lc = colScrollTo;
    // when the sheet is mirrored, the virtual width is the same; regions are in virtual space
    const regions = [];
    const vw0 = hw, vw1 = hw + fz.w, vh0 = hh, vh1 = hh + fz.h;
    const colsS = [colScrollFrom, colScrollTo], rowsS = [rowScrollFrom, rowScrollTo];
    if (f.r && f.c) regions.push({ fr: true, fc: true, cols: [0, f.c - 1], rows: [0, f.r - 1], vx0: vw0, vx1: vw1, vy0: vh0, vy1: vh1 });
    if (f.r) regions.push({ fr: true, fc: false, cols: colsS, rows: [0, f.r - 1], vx0: vw1, vx1: W, vy0: vh0, vy1: vh1 });
    if (f.c) regions.push({ fr: false, fc: true, cols: [0, f.c - 1], rows: rowsS, vx0: vw0, vx1: vw1, vy0: vh1, vy1: H });
    regions.push({ fr: false, fc: false, cols: colsS, rows: rowsS, vx0: vw1, vx1: W, vy0: vh1, vy1: H });
    for (const rg of regions) this.drawRegion(rg);
    this.drawSelection(regions);
    this.drawHeaders(regions);
    // frozen separators
    ctx.save();
    ctx.strokeStyle = C.dark ? '#5E767D' : '#9AA5A8'; ctx.lineWidth = 1.5;
    if (f.c) { const x = this.rtl ? W - (hw + fz.w) : hw + fz.w; ctx.beginPath(); ctx.moveTo(Math.round(x) + 0.5, hh); ctx.lineTo(Math.round(x) + 0.5, H); ctx.stroke(); }
    if (f.r) { const y = hh + fz.h; ctx.beginPath(); ctx.moveTo(this.rtl ? 0 : hw, Math.round(y) + 0.5); ctx.lineTo(this.rtl ? W - hw : W, Math.round(y) + 0.5); ctx.stroke(); }
    ctx.restore();
    this.updateBars();
    this.layoutMarks();
  }

  styleOf(r, c) {
    const st = this.doc.wb.styles.get(this.sheet.styleAt(r, c));
    if (!this.tables || !this.tables.length) return st;
    for (const t of this.tables) {
      if (r < t.r1 || r > t.r2 || c < t.c1 || c > t.c2) continue;
      const part = tablePart(t, r); if (!part) return st;
      const look = tableLook(t, part, this.doc.wb.theme, this.colors.text); if (!look) return st;
      let m = this._tblCache.get(st); if (!m) this._tblCache.set(st, m = new Map());
      const key = t.name + '|' + part + '|' + this.colors.dark; let d = m.get(key);
      if (!d) m.set(key, d = { ...st, bg: st.bg || look.bg, c: st.c || look.c, b: st.b || look.b });
      return d;
    }
    return st;
  }
  borderOf(st) {
    if (!st.bl && !st.br && !st.bt && !st.bb) return null;
    if (st._b) return st._b; const p = k => (st[k] ? JSON.parse(st[k]) : null);
    Object.defineProperty(st, '_b', { value: { l: p('bl'), r: p('br'), t: p('bt'), b: p('bb') }, enumerable: false });
    return st._b;
  }

  drawRegion(rg) {
    const ctx = this.ctx, sheet = this.sheet, C = this.colors, z = this.z;
    const rx = this.px(rg.vx0, rg.vx1 - rg.vx0), rw = rg.vx1 - rg.vx0, ry = rg.vy0, rh = rg.vy1 - rg.vy0;
    if (rw <= 0 || rh <= 0) return;
    ctx.save(); ctx.beginPath(); ctx.rect(rx, ry, rw, rh); ctx.clip();
    const [c0, c1] = rg.cols, [r0, r1] = rg.rows;
    // merged blocks that touch this region
    const merges = sheet.merges.filter(m => m.r2 >= r0 && m.r1 <= r1 && m.c2 >= c0 && m.c1 <= c1);
    const covered = new Set(); for (const m of merges) for (let r = Math.max(m.r1, r0); r <= Math.min(m.r2, r1); r++) for (let c = Math.max(m.c1, c0); c <= Math.min(m.c2, c1); c++) if (r !== m.r1 || c !== m.c1) covered.add(r * MAXC + c);
    const mergeAnchors = new Map(); for (const m of merges) mergeAnchors.set(m.r1 * MAXC + m.c1, m);
    // also merges whose anchor is above/left of the region but extend into it
    // pass 1: backgrounds
    const items = [];
    for (let r = r0; r <= r1; r++) {
      const h = this.rh(r); if (h <= 0) { r = this.nextVisibleRow(r) - 1; continue; }
      for (let c = c0; c <= c1; c++) {
        const w = this.cw(c); if (w <= 0) continue;
        const k = r * MAXC + c; if (covered.has(k)) continue;
        const m = mergeAnchors.get(k);
        const rect = m ? this.blockRect(r, c) : { x: this.px(this.vx(c), w), y: this.vy(r), w, h };
        const cell = sheet.cells.get(k); const st = this.styleOf(r, c);
        let v = cell && cell.v !== undefined ? cell.v : null; const cf = this.cfx ? this.cfx.at(r, c, v) : null;
        const bg = (cf && cf.bg) || st.bg;
        if (bg) { ctx.fillStyle = bg; ctx.fillRect(rect.x, rect.y, rect.w, rect.h); }
        items.push({ r, c, k, rect, cell, st, cf, bg, merged: m });
      }
    }
    // pass 2: gridlines (skipped under filled cells)
    if (sheet.showGrid) {
      ctx.strokeStyle = C.grid; ctx.lineWidth = 1; ctx.beginPath();
      for (let r = r0; r <= r1; r++) { const h = this.rh(r); if (h <= 0) { r = this.nextVisibleRow(r) - 1; continue; } const y = Math.round(this.vy(r) + h) - 0.5; ctx.moveTo(rx, y); ctx.lineTo(rx + rw, y); }
      for (let c = c0; c <= c1; c++) { const w = this.cw(c); if (w <= 0) continue; const x = Math.round(this.px(this.vx(c), w) + (this.rtl ? 0 : w)) - 0.5; ctx.moveTo(x, ry); ctx.lineTo(x, ry + rh); }
      ctx.stroke();
      // draw filled cells over their gridlines so colour blocks look solid
      for (const it of items) if (it.bg) { ctx.fillStyle = it.bg; ctx.fillRect(it.rect.x, it.rect.y, it.rect.w - 0, it.rect.h - 0); }
      if (items.some(it => it.bg)) { /* keep a hairline between filled neighbours */ }
    }
    // pass 3: data bars, borders, content
    for (const it of items) {
      const { rect, cell, st, cf } = it;
      if (cf && cf.bar) this.drawBar(rect, cf.bar);
    }
    for (const it of items) this.drawBorders(it);
    for (const it of items) this.drawContent(it, rg);
    if (this.sparkAt && this.sparkAt.size) for (const it of items) { const sp = this.sparkAt.get(it.k); if (sp) drawSparkline(ctx, it.rect, sp, sparkValues(this.doc, sheet, sp), { accent: C.accent, ink: C.text, rtl: this.rtl, z, negative: C.error }); }
    ctx.restore();
  }

  drawBar(rect, bar) {
    const ctx = this.ctx, pad = 2; const x0 = rect.x + pad, w = rect.w - pad * 2;
    ctx.save(); ctx.globalAlpha = 0.55; ctx.fillStyle = bar.neg ? '#C0392B' : bar.color;
    const left = this.rtl ? rect.x + rect.w - pad - bar.to * w : x0 + bar.from * w, width = Math.max(1, (bar.to - bar.from) * w);
    ctx.fillRect(left, rect.y + 3, width, rect.h - 6); ctx.restore();
  }

  drawBorders(it) {
    const b = this.borderOf(it.st); if (!b) return;
    const ctx = this.ctx, { rect } = it; const x1 = Math.round(rect.x), x2 = Math.round(rect.x + rect.w), y1 = Math.round(rect.y), y2 = Math.round(rect.y + rect.h);
    const side = (e, ax, ay, bx, by) => {
      if (!e) return; const [wd, dash] = BSTYLE[e.s] || [1, null];
      ctx.strokeStyle = e.c || this.colors.border; ctx.lineWidth = wd * (this.z < 0.8 ? 1 : 1);
      const off = wd % 2 ? 0.5 : 0;
      ctx.setLineDash(dash && dash !== 'double' ? dash : []);
      const run = (dx, dy) => { ctx.beginPath(); ctx.moveTo(ax + (ax === bx ? off + dx : 0), ay + (ay === by ? off + dy : 0)); ctx.lineTo(bx + (ax === bx ? off + dx : 0), by + (ay === by ? off + dy : 0)); ctx.stroke(); };
      if (dash === 'double') { ctx.lineWidth = 1; run(-1, -1); run(1, 1); } else run(0, 0);
      ctx.setLineDash([]);
    };
    const leftE = this.rtl ? b.r : b.l, rightE = this.rtl ? b.l : b.r; // mirrored sheets draw the cell's own left/right physically swapped
    side(b.t, x1, y1, x2, y1); side(b.b, x1, y2 - 1, x2, y2 - 1);
    side(this.rtl ? b.r : b.l, x1, y1, x1, y2); side(this.rtl ? b.l : b.r, x2 - 1, y1, x2 - 1, y2);
    void leftE; void rightE;
  }

  drawContent(it, rg) {
    let { rect } = it; const { r, c, cell, st, cf } = it; const ctx = this.ctx, z = this.z, C = this.colors, sheet = this.sheet;
    const isEditing = this.editing && this.editing.r === r && this.editing.c === c;
    { const f = sheet.filter; if (f && r === f.r1 && c >= f.c1 && c <= f.c2 && rect.w > 44) rect = { ...rect, w: rect.w - 22, x: this.rtl ? rect.x + 22 : rect.x }; } // leave room for the filter button
    // note marker
    if (sheet.notes.has(r * MAXC + c)) { ctx.fillStyle = '#D6452B'; const nx = this.rtl ? rect.x : rect.x + rect.w; ctx.beginPath(); ctx.moveTo(nx, rect.y); ctx.lineTo(nx + (this.rtl ? 7 : -7), rect.y); ctx.lineTo(nx, rect.y + 7); ctx.closePath(); ctx.fill(); }
    if (!cell || cell.v === null || cell.v === undefined) { if (cf && cf.icon) this.drawIcon(rect, cf.icon, 'left'); return; }
    if (isEditing) return;
    let v = cell.v; const stEff = cf ? { ...st, ...pickStyle(cf) } : st;
    const font = this.fontFor(stEff, z);
    const padX = 5 * Math.min(z, 1.2) + (stEff.ind || 0) * 9 * z;
    let availW = rect.w - padX * 2 - (cf && cf.icon ? 16 * z : 0);
    const nf = stEff.nf || 'General';
    const disp = this.doc.display(sheet, r, c, { maxLen: clamp(Math.floor(availW / (st.sz ? st.sz * 0.62 : 7)), 5, 24) });
    let text = disp.text; if (cf && cf.bar && cf.bar.showValue === false) text = ''; if (cf && cf.icon && cf.icon.showValue === false) text = '';
    if (st.nf === ';;;' ) text = '';
    // text colour: explicit > number-format colour > automatic (contrast against a fill)
    const bg = it.bg;
    let color = stEff.c || disp.color || (bg ? contrastText(bg) : (isErr(v) ? C.error : C.text));
    if (stEff.c && C.dark && !bg && stEff.c === '#000000') color = C.text;
    const link = sheet.links.get(r * MAXC + c);
    if (link) color = stEff.c || C.link;
    ctx.font = font; ctx.fillStyle = color;
    const num = typeof v === 'number';
    let dir = textDir(text) || (this.rtl ? 'rtl' : 'ltr');
    // alignment (physical)
    // physical alignment: explicit choice wins; otherwise numbers sit at the right, text follows its own direction
    let ha;
    if (stEff.ha) ha = { l: 'left', c: 'center', r: 'right', j: 'left' }[stEff.ha];
    else if (typeof v === 'boolean' || isErr(v)) ha = 'center';
    else if (num) ha = 'right';
    else ha = (textDir(text) || (this.rtl ? 'rtl' : 'ltr')) === 'rtl' ? 'right' : 'left';
    const fontPx = Math.max(4, (stEff.sz || 11) * (96 / 72) * z);
    // wrapped text
    if (stEff.wr && !num) {
      this.drawWrapped(text, rect, stEff, font, color, ha, padX, dir, fontPx); return;
    }
    let tw = this.measure(font, text);
    if (num && tw > availW + 0.5) { // numbers never spill: show hashes
      const hash = '#'.repeat(Math.max(1, Math.floor(availW / this.measure(font, '#')))); text = hash; tw = this.measure(font, hash);
    }
    // overflow into empty neighbours (text only, not merged, not wrapped)
    let clipX = rect.x, clipW = rect.w; const merged = it.merged;
    if (!num && !merged && tw > availW && typeof v === 'string') {
      const need = tw + padX * 2 - rect.w; let extraL = 0, extraR = 0;
      const stepR = this.rtl ? -1 : 1; // index step toward the physical right
      const grow = (dirR) => { let got = 0, cc = c + (dirR ? stepR : -stepR); const lim = 60; let n = 0; while (got < need && n++ < lim && cc >= 0 && cc < MAXC) { const k = r * MAXC + cc; const nx = sheet.cells.get(k); if ((nx && nx.v !== null && nx.v !== undefined && nx.v !== '') || sheet.mergeAt(r, cc)) break; const w = this.cw(cc); got += w; cc += dirR ? stepR : -stepR; if (clipX + clipW + got > this.W + 200 && dirR) break; } return got; };
      if (ha === 'left') extraR = grow(true); else if (ha === 'right') extraL = grow(false); else { extraR = grow(true); extraL = grow(false); }
      clipX = rect.x - extraL; clipW = rect.w + extraL + extraR;
    }
    const innerL = clipX + padX, innerR = clipX + clipW - padX;
    ctx.save();
    ctx.beginPath(); ctx.rect(Math.max(clipX, rect.x - (clipX < rect.x ? 1e5 : 0)), rect.y, clipW, rect.h); ctx.clip();
    ctx.direction = dir; ctx.textBaseline = 'alphabetic';
    const iconPad = cf && cf.icon ? 15 * z : 0;
    let x;
    if (ha === 'left') { x = innerL + (iconPad && !this.rtl ? iconPad : 0); ctx.textAlign = 'left'; }
    else if (ha === 'right') { x = innerR - (iconPad && this.rtl ? iconPad : 0); ctx.textAlign = 'right'; }
    else { x = clipX + clipW / 2; ctx.textAlign = 'center'; }
    // vertical
    const va = stEff.va || 'b'; const lineBox = fontPx * 1.25;
    let baseY;
    if (va === 't') baseY = rect.y + 3 * z + fontPx * 0.92; else if (va === 'm') baseY = rect.y + rect.h / 2 + fontPx * 0.34; else baseY = rect.y + rect.h - 4 * z - fontPx * 0.12;
    if (stEff.rot) { ctx.translate(rect.x + rect.w / 2, rect.y + rect.h / 2); ctx.rotate(-stEff.rot * Math.PI / 180); ctx.textAlign = 'center'; ctx.fillText(text, 0, fontPx * 0.34); }
    else ctx.fillText(text, x, baseY);
    // underline / strike / link underline
    if (stEff.u || stEff.st || link) {
      const tx0 = ctx.textAlign === 'left' ? x : ctx.textAlign === 'right' ? x - tw : x - tw / 2;
      ctx.strokeStyle = color; ctx.lineWidth = Math.max(1, fontPx / 14);
      if (stEff.u || link) { ctx.beginPath(); const yy = Math.round(baseY + fontPx * 0.12) + 0.5; ctx.moveTo(tx0, yy); ctx.lineTo(tx0 + tw, yy); ctx.stroke(); if (stEff.u === 2) { ctx.beginPath(); ctx.moveTo(tx0, yy + 2); ctx.lineTo(tx0 + tw, yy + 2); ctx.stroke(); } }
      if (stEff.st) { ctx.beginPath(); const yy = Math.round(baseY - fontPx * 0.3) + 0.5; ctx.moveTo(tx0, yy); ctx.lineTo(tx0 + tw, yy); ctx.stroke(); }
    }
    ctx.restore();
    if (cf && cf.icon) this.drawIcon(rect, cf.icon, ha === 'right' && !this.rtl ? 'left' : ha === 'left' && this.rtl ? 'right' : (this.rtl ? 'right' : 'left'));
  }

  drawWrapped(text, rect, st, font, color, ha, padX, dir, fontPx) {
    const ctx = this.ctx; const maxW = Math.max(10, rect.w - padX * 2);
    const lines = this.wrapLines(text, font, maxW);
    const lh = fontPx * 1.28; const total = lines.length * lh;
    ctx.save(); ctx.beginPath(); ctx.rect(rect.x, rect.y, rect.w, rect.h); ctx.clip();
    ctx.fillStyle = color; ctx.font = font; ctx.direction = dir;
    const va = st.va || 'b'; let y0 = va === 't' ? rect.y + 3 * this.z : va === 'm' ? rect.y + (rect.h - total) / 2 : rect.y + rect.h - total - 3 * this.z;
    for (const ln of lines) {
      let x; if (ha === 'left') { x = rect.x + padX; ctx.textAlign = 'left'; } else if (ha === 'right') { x = rect.x + rect.w - padX; ctx.textAlign = 'right'; } else { x = rect.x + rect.w / 2; ctx.textAlign = 'center'; }
      ctx.textBaseline = 'alphabetic'; ctx.fillText(ln, x, y0 + fontPx * 0.95); y0 += lh;
    }
    ctx.restore();
  }
  wrapLines(text, font, maxW) {
    const out = [];
    for (const para of String(text).split('\n')) {
      const words = para.split(/(\s+)/); let line = '';
      for (const w of words) {
        const t = line + w; if (!line || this.measure(font, t.trimEnd()) <= maxW) { line = t; continue; }
        out.push(line.trimEnd()); line = w.trimStart();
        // very long word: hard break
        while (this.measure(font, line) > maxW && line.length > 1) { let i = line.length - 1; while (i > 1 && this.measure(font, line.slice(0, i)) > maxW) i--; out.push(line.slice(0, i)); line = line.slice(i); }
      }
      out.push(line.trimEnd());
    }
    return out;
  }

  drawIcon(rect, icon, side) {
    const ctx = this.ctx, z = Math.min(this.z, 1.3), s = 11 * z; const x = side === 'left' ? rect.x + 4 * z : rect.x + rect.w - s - 4 * z, y = rect.y + (rect.h - s) / 2;
    const { set, idx, n } = icon; const t = n === 1 ? 1 : idx / (n - 1);
    ctx.save(); ctx.lineJoin = 'round'; ctx.lineCap = 'round';
    const col = i => (n === 3 ? ['#D6452B', '#E8A317', '#2F9E5B'][i] : n === 4 ? ['#D6452B', '#E8A317', '#9CC24A', '#2F9E5B'][i] : ['#D6452B', '#E8742F', '#E8A317', '#9CC24A', '#2F9E5B'][i]);
    if (/Arrows/.test(set)) {
      const gray = /Gray/.test(set); const c = gray ? '#7C888C' : col(idx);
      ctx.fillStyle = c; ctx.beginPath();
      const cx = x + s / 2, cy = y + s / 2; const ang = (1 - t) * Math.PI - Math.PI / 2 + (Math.PI / 2) * 0; // up for best, down for worst
      const dirUp = t > 0.66, dirDown = t < 0.34; if (dirUp) { ctx.moveTo(cx, y); ctx.lineTo(x + s, y + s * 0.6); ctx.lineTo(x + s * 0.65, y + s * 0.6); ctx.lineTo(x + s * 0.65, y + s); ctx.lineTo(x + s * 0.35, y + s); ctx.lineTo(x + s * 0.35, y + s * 0.6); ctx.lineTo(x, y + s * 0.6); }
      else if (dirDown) { ctx.moveTo(cx, y + s); ctx.lineTo(x + s, y + s * 0.4); ctx.lineTo(x + s * 0.65, y + s * 0.4); ctx.lineTo(x + s * 0.65, y); ctx.lineTo(x + s * 0.35, y); ctx.lineTo(x + s * 0.35, y + s * 0.4); ctx.lineTo(x, y + s * 0.4); }
      else { ctx.moveTo(x + s, cy); ctx.lineTo(x + s * 0.4, y + s * 0.15); ctx.lineTo(x + s * 0.4, y + s * 0.4); ctx.lineTo(x, y + s * 0.4); ctx.lineTo(x, y + s * 0.6); ctx.lineTo(x + s * 0.4, y + s * 0.6); ctx.lineTo(x + s * 0.4, y + s * 0.85); }
      ctx.closePath(); ctx.fill(); void ang;
    } else if (/Rating/.test(set)) { ctx.fillStyle = '#7C888C'; for (let i = 0; i < 4; i++) { ctx.globalAlpha = i <= idx ? 1 : 0.25; ctx.fillRect(x + i * s / 4, y + s - (i + 1) * s / 4 - 1, s / 5, (i + 1) * s / 4); } }
    else if (/Quarters/.test(set)) { ctx.strokeStyle = '#7C888C'; ctx.fillStyle = '#7C888C'; ctx.lineWidth = 1.2; ctx.beginPath(); ctx.arc(x + s / 2, y + s / 2, s / 2 - 0.6, 0, Math.PI * 2); ctx.stroke(); if (idx > 0) { ctx.beginPath(); ctx.moveTo(x + s / 2, y + s / 2); ctx.arc(x + s / 2, y + s / 2, s / 2 - 0.6, -Math.PI / 2, -Math.PI / 2 + idx * Math.PI / 2); ctx.closePath(); ctx.fill(); } }
    else if (/Flags/.test(set)) { ctx.fillStyle = col(idx); ctx.fillRect(x + 1, y, 1.6, s); ctx.beginPath(); ctx.moveTo(x + 2.6, y); ctx.lineTo(x + s, y + s * 0.25); ctx.lineTo(x + 2.6, y + s * 0.55); ctx.fill(); }
    else if (/Symbols/.test(set)) { ctx.fillStyle = col(idx); ctx.beginPath(); ctx.arc(x + s / 2, y + s / 2, s / 2, 0, Math.PI * 2); ctx.fill(); ctx.strokeStyle = '#fff'; ctx.lineWidth = 1.6; ctx.beginPath(); if (idx === n - 1) { ctx.moveTo(x + s * 0.28, y + s * 0.52); ctx.lineTo(x + s * 0.44, y + s * 0.68); ctx.lineTo(x + s * 0.74, y + s * 0.32); } else if (idx === 0) { ctx.moveTo(x + s * 0.32, y + s * 0.32); ctx.lineTo(x + s * 0.68, y + s * 0.68); ctx.moveTo(x + s * 0.68, y + s * 0.32); ctx.lineTo(x + s * 0.32, y + s * 0.68); } else { ctx.moveTo(x + s / 2, y + s * 0.26); ctx.lineTo(x + s / 2, y + s * 0.58); ctx.moveTo(x + s / 2, y + s * 0.74); ctx.lineTo(x + s / 2, y + s * 0.75); } ctx.stroke(); }
    else if (/Signs/.test(set)) { ctx.fillStyle = col(idx); ctx.beginPath(); if (idx === 0) { ctx.moveTo(x + s / 2, y + s); ctx.lineTo(x, y + s * 0.1); ctx.lineTo(x + s, y + s * 0.1); } else if (idx === 1) { ctx.moveTo(x + s / 2, y); ctx.lineTo(x + s, y + s / 2); ctx.lineTo(x + s / 2, y + s); ctx.lineTo(x, y + s / 2); } else { ctx.arc(x + s / 2, y + s / 2, s / 2, 0, Math.PI * 2); } ctx.closePath(); ctx.fill(); }
    else { ctx.fillStyle = col(idx); ctx.beginPath(); ctx.arc(x + s / 2, y + s / 2, s / 2, 0, Math.PI * 2); ctx.fill(); }
    ctx.restore();
  }

  // ---- selection ---------------------------------------------------------------------------------------------------------------------
  drawSelection(regions) {
    const ctx = this.ctx, C = this.colors; const sel = this.sel; const a = sel.active; const f = this.frozen; const BIG = 1e5;
    const panes = regions.map(rg => ({ x: this.px(rg.vx0, rg.vx1 - rg.vx0), y: rg.vy0, w: rg.vx1 - rg.vx0, h: rg.vy1 - rg.vy0 }));
    // Draw a range once in every pane, using only the rows and columns that belong to that pane. A scrolled range can sit
    // under the frozen band in pixels, but its cells are not frozen cells, so the frozen pane must not paint it. Edges cut
    // at a pane boundary are pushed outside the clip so no false border shows. fn(rect, trueRect).
    const pieces = (g, fn) => {
      regions.forEach((rg, i) => {
        const cl = panes[i]; if (cl.w <= 0 || cl.h <= 0) return;
        const sg = { r1: Math.max(g.r1, rg.fr ? 0 : f.r), r2: Math.min(g.r2, rg.fr ? f.r - 1 : MAXR - 1), c1: Math.max(g.c1, rg.fc ? 0 : f.c), c2: Math.min(g.c2, rg.fc ? f.c - 1 : MAXC - 1) };
        if (sg.r1 > sg.r2 || sg.c1 > sg.c2) return;
        const tr = this.rangeRect(sg); let { x, y, w, h } = tr;
        if (sg.r1 > g.r1) { y -= BIG; h += BIG; } if (sg.r2 < g.r2) h += BIG;
        const left = this.rtl ? sg.c2 < g.c2 : sg.c1 > g.c1, right = this.rtl ? sg.c1 > g.c1 : sg.c2 < g.c2;
        if (left) { x -= BIG; w += BIG; } if (right) w += BIG;
        ctx.save(); ctx.beginPath(); ctx.rect(cl.x, cl.y, cl.w, cl.h); ctx.clip(); fn({ x, y, w, h }, tr); ctx.restore();
      });
    };
    const outline = (rc, color, dash) => { ctx.strokeStyle = color; ctx.lineWidth = 2; ctx.setLineDash(dash || []); ctx.strokeRect(rc.x + 1, rc.y + 1, rc.w - 2, rc.h - 2); ctx.setLineDash([]); };
    // formula reference highlights
    for (const h of this.refHighlights) { if (h.sheet && h.sheet !== this.sheet) continue; pieces(h, rc => { outline(rc, h.color, h.dashed ? [5, 3] : []); ctx.fillStyle = h.color + '1f'; ctx.fillRect(rc.x + 1, rc.y + 1, rc.w - 2, rc.h - 2); }); }
    if (this.copyRange && this.copyRange.sheet === this.sheet) pieces(this.copyRange, rc => { ctx.lineDashOffset = -((performance.now() / 60) % 10); outline(rc, C.accent, [6, 4]); this._ants = true; });
    if (this.dragPreview) pieces(this.dragPreview, rc => outline(rc, C.accent, [5, 3]));
    const am = this.sheet.mergeAt(a.r, a.c); const ablock = am ? { r1: am.r1, c1: am.c1, r2: am.r2, c2: am.c2 } : { r1: a.r, c1: a.c, r2: a.r, c2: a.c };
    const cell = this.sheet.getCell(a.r, a.c);
    for (let i = 0; i < sel.ranges.length; i++) {
      const g = sel.ranges[i]; const multi = g.r1 !== g.r2 || g.c1 !== g.c2;
      let cleared = false;
      if (multi || sel.ranges.length > 1) {
        pieces(g, rc => { ctx.fillStyle = C.accentSoft; ctx.fillRect(rc.x, rc.y, rc.w, rc.h); });
        // leave the active cell clear of the tint
        if (rangeContains(g, a.r, a.c)) { cleared = true; pieces(ablock, (rc, tr) => { ctx.fillStyle = C.bg; ctx.fillRect(tr.x + 1, tr.y + 1, tr.w - 2, tr.h - 2); }); }
      }
      pieces(g, rc => { ctx.strokeStyle = C.accent; ctx.lineWidth = 2; ctx.strokeRect(Math.round(rc.x) + 1, Math.round(rc.y) + 1, Math.max(0, Math.round(rc.w) - 2), Math.max(0, Math.round(rc.h) - 2)); });
      if (cleared) {
        // redraw the active cell's content over the cleared tint
        pieces(ablock, (rc, ar) => {
          const it = { r: a.r, c: a.c, k: a.r * MAXC + a.c, rect: ar, cell, st: this.styleOf(a.r, a.c), cf: null, bg: this.styleOf(a.r, a.c).bg, merged: this.sheet.mergeAt(a.r, a.c) };
          if (it.bg) { ctx.fillStyle = it.bg; ctx.fillRect(ar.x + 1, ar.y + 1, ar.w - 2, ar.h - 2); } this.drawContent(it, null);
        });
      }
    }
    // active cell with a heavier frame
    pieces(ablock, rc => { ctx.strokeStyle = C.accent; ctx.lineWidth = 2.5; ctx.strokeRect(Math.round(rc.x) + 1, Math.round(rc.y) + 1, Math.max(0, Math.round(rc.w) - 2), Math.max(0, Math.round(rc.h) - 2)); });
    // fill handle on the last cell of the last range
    const g = sel.ranges[sel.ranges.length - 1];
    if (g && !this.editing && !(g.r1 === 0 && g.r2 === MAXR - 1) && !(g.c1 === 0 && g.c2 === MAXC - 1)) {
      pieces({ r1: g.r2, c1: g.c2, r2: g.r2, c2: g.c2 }, (rc, rr) => { const hx = this.rtl ? rr.x : rr.x + rr.w, hy = rr.y + rr.h; ctx.fillStyle = C.accent; ctx.fillRect(hx - 4, hy - 4, 8, 8); ctx.strokeStyle = C.bg; ctx.lineWidth = 1.5; ctx.strokeRect(hx - 4, hy - 4, 8, 8); });
    }
    if (this.copyRange && !this._antTimer) { this._antTimer = setInterval(() => { if (this.copyRange) this.invalidate(); else { clearInterval(this._antTimer); this._antTimer = null; } }, 110); }
  }

  drawHeaders(regions) {
    const ctx = this.ctx, C = this.colors, sheet = this.sheet; const hw = this.headW, hh = this.headH; if (!hw && !hh) return;
    const f = this.frozen; const fz = this.frozenSize(); const z = this.hz;
    const selCols = new Set(), selRows = new Set(); const fullCols = [], fullRows = [];
    for (const g of this.sel.ranges) { if (g.r1 === 0 && g.r2 === MAXR - 1) fullCols.push(g); if (g.c1 === 0 && g.c2 === MAXC - 1) fullRows.push(g); }
    const inSel = (g, a, b, isCol) => (isCol ? a >= g.c1 && a <= g.c2 : a >= g.r1 && a <= g.r2);
    ctx.save();
    ctx.font = `500 ${Math.round(11.5 * z)}px ${fontStack()}`; ctx.textBaseline = 'middle'; ctx.textAlign = 'center'; ctx.direction = 'ltr';
    // column headers
    const colSpans = [];
    if (f.c) colSpans.push([0, f.c - 1, hw, hw + fz.w]); colSpans.push([this.colAtV(hw + fz.w + 1), Math.min(MAXC - 1, this.colAtV(this.W - 1)), hw + fz.w, this.W]);
    if (hh) for (const [a, b, vx0, vx1] of colSpans) {
      const x0 = this.px(vx0, vx1 - vx0), w0 = vx1 - vx0; ctx.save(); ctx.beginPath(); ctx.rect(x0, 0, w0, hh); ctx.clip();
      for (let c = a; c <= b; c++) {
        const w = this.cw(c); if (w <= 0) continue; const x = this.px(this.vx(c), w);
        const selected = this.sel.ranges.some(g => c >= g.c1 && c <= g.c2); const whole = fullCols.some(g => c >= g.c1 && c <= g.c2);
        ctx.fillStyle = whole ? C.accent : selected ? C.headSelBg : C.headBg; ctx.fillRect(x, 0, w, hh);
        ctx.strokeStyle = C.headLine; ctx.lineWidth = 1; ctx.beginPath(); ctx.moveTo(Math.round(x + (this.rtl ? 0 : w)) - 0.5, 0); ctx.lineTo(Math.round(x + (this.rtl ? 0 : w)) - 0.5, hh); ctx.stroke();
        ctx.fillStyle = whole ? '#fff' : selected ? C.headSelText : C.headText; if (w > 14) ctx.fillText(colName(c), x + w / 2, hh / 2 + 1);
      }
      ctx.restore();
    }
    // hidden column markers
    // row headers
    const rowSpans = []; if (f.r) rowSpans.push([0, f.r - 1, hh, hh + fz.h]); rowSpans.push([this.rowAtV(hh + fz.h + 1), Math.min(MAXR - 1, this.rowAtV(this.H - 1)), hh + fz.h, this.H]);
    if (hw) for (const [a, b, vy0, vy1] of rowSpans) {
      const rx = this.px(0, hw); ctx.save(); ctx.beginPath(); ctx.rect(rx, vy0, hw, vy1 - vy0); ctx.clip();
      for (let r = a; r <= b; r++) {
        const h = this.rh(r); if (h <= 0) { r = this.nextVisibleRow(r) - 1; continue; } const y = this.vy(r);
        const selected = this.sel.ranges.some(g => r >= g.r1 && r <= g.r2); const whole = fullRows.some(g => r >= g.r1 && r <= g.r2);
        ctx.fillStyle = whole ? C.accent : selected ? C.headSelBg : C.headBg; ctx.fillRect(rx, y, hw, h);
        ctx.strokeStyle = C.headLine; ctx.beginPath(); ctx.moveTo(rx, Math.round(y + h) - 0.5); ctx.lineTo(rx + hw, Math.round(y + h) - 0.5); ctx.stroke();
        ctx.fillStyle = whole ? '#fff' : selected ? C.headSelText : C.headText; if (h > 11) ctx.fillText(String(r + 1), rx + hw / 2, y + h / 2 + 1);
      }
      ctx.restore();
    }
    // corner and edge lines
    ctx.fillStyle = C.headBg; const cx = this.px(0, hw); ctx.fillRect(cx, 0, hw, hh);
    ctx.strokeStyle = C.headLine; ctx.lineWidth = 1; ctx.beginPath();
    ctx.moveTo(0, hh - 0.5); ctx.lineTo(this.W, hh - 0.5); const ex = this.rtl ? this.W - hw + 0.5 : hw - 0.5; ctx.moveTo(ex, 0); ctx.lineTo(ex, this.H); ctx.stroke();
    ctx.restore();
  }

  // ---- scrollbars ----------------------------------------------------------------------------------------------------------------------------
  _bar(kind) {
    const bar = document.createElement('div'); bar.className = 'sbar sbar-' + kind; const thumb = document.createElement('div'); thumb.className = 'sbar-thumb'; bar.append(thumb); this.host.append(bar);
    bar.addEventListener('pointerdown', e => {
      const lim = this.scrollLimits(); const sc = this.sheet.scroll; const rect = bar.getBoundingClientRect();
      const isV = kind === 'v'; const track = isV ? rect.height : rect.width; const total = isV ? lim.totalH : lim.totalW; const view = isV ? lim.vh : lim.vw;
      const tr = thumb.getBoundingClientRect();
      if (e.target === thumb) {
        const start = isV ? e.clientY : e.clientX, from = isV ? sc.y : sc.x; const sign = !isV && this.rtl ? -1 : 1;
        const move = ev => { const d = ((isV ? ev.clientY : ev.clientX) - start) * sign; const v = from + d * (total / track); this.scrollTo(isV ? undefined : v, isV ? v : undefined); };
        const up = () => { removeEventListener('pointermove', move); removeEventListener('pointerup', up); thumb.classList.remove('drag'); }; thumb.classList.add('drag');
        addEventListener('pointermove', move); addEventListener('pointerup', up); e.preventDefault();
      } else { const pos = isV ? e.clientY - rect.top : e.clientX - rect.left; const cur = isV ? tr.top - rect.top : tr.left - rect.left; const dir = pos < cur ? -1 : 1; this.scrollBy(isV ? 0 : dir * view * this.z * 0.9 * (this.rtl ? -1 : 1), isV ? dir * view * this.z * 0.9 : 0); }
    });
    return { bar, thumb, kind };
  }
  updateBars() {
    const l = this.scrollLimits(), sc = this.sheet.scroll; const { vbar, hbar } = this;
    const vh = this.H - this.headH, hwid = this.W - this.headW;
    vbar.bar.style.top = this.headH + 'px'; vbar.bar.style.bottom = '12px'; hbar.bar.style.insetInlineStart = this.headW + 'px'; hbar.bar.style.insetInlineEnd = '12px';
    vbar.bar.style.insetInlineStart = ''; vbar.bar.style[this.rtl ? 'left' : 'right'] = '0'; vbar.bar.style[this.rtl ? 'right' : 'left'] = 'auto';
    hbar.bar.style.left = this.rtl ? '12px' : this.headW + 'px'; hbar.bar.style.right = this.rtl ? this.headW + 'px' : '12px'; hbar.bar.style.insetInlineStart = hbar.bar.style.insetInlineEnd = 'auto';
    const th = clamp(l.vh / l.totalH, 0.06, 1), tw = clamp(l.vw / l.totalW, 0.06, 1);
    vbar.bar.style.display = l.maxY > 0 ? '' : 'none'; hbar.bar.style.display = l.maxX > 0 ? '' : 'none';
    vbar.thumb.style.height = th * 100 + '%'; vbar.thumb.style.top = (l.maxY ? (sc.y / l.maxY) * (1 - th) * 100 : 0) + '%';
    hbar.thumb.style.width = tw * 100 + '%'; const pos = (l.maxX ? (sc.x / l.maxX) * (1 - tw) * 100 : 0); hbar.thumb.style[this.rtl ? 'right' : 'left'] = pos + '%'; hbar.thumb.style[this.rtl ? 'left' : 'right'] = 'auto';
    void vh; void hwid;
  }

  // ---- floating objects and marks (DOM layer) ------------------------------------------------------------------------------------------------
  layoutObjects() { this.app.layoutObjects && this.app.layoutObjects(); }
  layoutMarks() { this.app.layoutMarks && this.app.layoutMarks(); }
  // canvas-space position of a content-space point (for objects anchored to a cell + offset)
  anchorRect(anchor, w, h) {
    const s = this.sheet; const z = this.z; const f = this.frozen;
    // A large chart crossing a split belongs to the scrolling pane. Small objects
    // contained inside the frozen area stay pinned with their cells.
    const size = this.frozenSize();
    const c = anchor.c < f.c && s.colSize.offset(anchor.c) + (anchor.dx || 0) + w > size.cw ? f.c : anchor.c;
    const r = anchor.r < f.r && s.rowSize.offset(anchor.r) + (anchor.dy || 0) + h > size.ch ? f.r : anchor.r;
    const vx = this.vx(c) + (anchor.dx || 0) * z, vy = this.vy(r) + (anchor.dy || 0) * z;
    return { x: this.px(vx, w * z), y: vy, w: w * z, h: h * z, pane: this.paneBounds(r, c) };
  }
  // visible area for content (below headers) in canvas pixels
  contentBox() { return { x: this.rtl ? 0 : this.headW, y: this.headH, w: this.W - this.headW, h: this.H - this.headH }; }
}

function pickStyle(cf) { const o = {}; for (const k of ['b', 'i', 'u', 'st', 'c', 'nf']) if (cf[k] !== undefined) o[k] = cf[k]; return o; }
