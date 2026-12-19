// The document: every edit goes through here so it is recorded for undo/redo, recalculated and announced.
import { Workbook, keyOf, SizeIndex, rangeContains, rangesIntersect, normRange } from './model.js';
import { Calc } from './calc.js';
import './functions.js';
import { MAXR, MAXC, parseNumber, parseDateText, parseTimeText, normalizeDigits, E, XlError, isErr, compareValues, colName, cellName, parseCell, rangeName } from './values.js';
import { compile, offsetFormula, shiftFormula, renameSheetInFormula, rewrite, parse } from './parser.js';
import { formatValue, isDateFormat, compileFormat } from './numfmt.js';

const clone = c => (c ? (c.spill ? { ...c, spill: { ...c.spill } } : { ...c }) : null);
const cleanCell = c => { if (!c) return c; if (c.spill === undefined) delete c.spill; return c; };

export class Doc {
  constructor() {
    this.wb = new Workbook(); this.calc = new Calc(this.wb);
    this.undoStack = []; this.redoStack = []; this.tx = null; this.txDepth = 0;
    this.listeners = new Set(); this.dirty = false; this.maxHistory = 200;
    this.wb.addSheet('Sheet1');
    this.version = 0;
  }
  on(fn) { this.listeners.add(fn); return () => this.listeners.delete(fn); }
  emit(info) { this.version++; for (const fn of this.listeners) fn(info); }

  // ---- transactions --------------------------------------------------------------------------------------------------
  // run(label, fn): everything fn does is one undo step. Nested calls join the outer step.
  run(label, fn, opts = {}) {
    if (this.tx) return fn();
    this.tx = { label, entries: [], structural: false, sel: opts.sel || null };
    let res;
    try { res = fn(); } catch (e) { const t = this.tx; this.tx = null; this._undoEntries(t); throw e; }
    const t = this.tx; this.tx = null;
    if (t.entries.length) this._commit(t, opts);
    return res;
  }
  _commit(t, opts = {}) {
    if (t.structural) { this.calc.rebuild(); this.calc.recalc([], true); }
    else this.calc.update(this._touchedList(t));
    this.undoStack.push(t); if (this.undoStack.length > this.maxHistory) this.undoStack.shift();
    this.redoStack.length = 0; this.dirty = true;
    this.emit({ type: opts.type || (t.structural ? 'structure' : 'cells'), tx: t });
  }
  // The distinct cells a step wrote, derived from its entries instead of kept as a second record per cell.
  _touchedList(t) {
    const seen = new Set(), out = [];
    for (const e of t.entries) { if (e.t !== 'c') continue; const k = e.sheet.id * 17179869184 + e.r * MAXC + e.c; if (!seen.has(k)) { seen.add(k); out.push([e.sheet, e.r, e.c]); } }
    return out;
  }
  _undoEntries(t) {
    for (let i = t.entries.length - 1; i >= 0; i--) {
      const e = t.entries[i];
      if (e.t === 'c') { e.sheet.putCell(e.r, e.c, e.before ? { ...e.before } : null); }
      else e.undo();
    }
  }
  undo() {
    const t = this.undoStack.pop(); if (!t) return false;
    this._undoEntries(t);
    this.redoStack.push(t);
    this._afterReplay(t); return true;
  }
  redo() {
    const t = this.redoStack.pop(); if (!t) return false;
    for (const e of t.entries) { if (e.t === 'c') e.sheet.putCell(e.r, e.c, e.after ? { ...e.after } : null); else e.redo(); }
    this.undoStack.push(t);
    this._afterReplay(t); return true;
  }
  _afterReplay(t) {
    if (t.structural) { this.calc.rebuild(); this.calc.recalc([], true); } else this.calc.update(this._touchedList(t));
    this.dirty = true; this.emit({ type: t.structural ? 'structure' : 'cells', replay: true, tx: t });
  }
  get canUndo() { return this.undoStack.length > 0; }
  get canRedo() { return this.redoStack.length > 0; }
  get undoLabel() { const t = this.undoStack[this.undoStack.length - 1]; return t ? t.label : ''; }

  // ---- low-level cell writes -------------------------------------------------------------------------------------------
  setCellRaw(sheet, r, c, cell) {
    const t = this.tx; const old = sheet.cells.get(r * MAXC + c);
    if (cell && (cell.v === undefined || cell.v === null) && cell.f === undefined && cell.s === undefined) cell = null;
    if (t) { t.entries.push({ t: 'c', sheet, r, c, before: clone(old), after: clone(cell) }); }
    sheet.putCell(r, c, cell ? cleanCell(cell) : null);
  }
  // A chart edit has no formula dependencies. Save only that object's state.
  // Structural undo can recreate the chart, so resolve it by ID on replay.
  editObject(sheet, object, label, mutate) {
    const charts = sheet.charts.includes(object), id = object.id;
    const capture = () => charts ? structuredClone(object) : { w: object.w, h: object.h, anchor: { ...object.anchor } };
    const restore = state => {
      const target = (charts ? sheet.charts : sheet.images).find(item => item.id === id);
      if (!target) return;
      if (charts) for (const key of Object.keys(target)) delete target[key];
      Object.assign(target, structuredClone(state));
    };
    this.run(label, () => {
      const before = capture();
      mutate();
      const after = capture();
      if (JSON.stringify(before) === JSON.stringify(after)) return;
      this.tx.entries.push({ t: 'op', undo: () => restore(before), redo: () => restore(after) });
    }, { type: 'objects' });
  }
  // Add a structural undo step. snap() captures state; the entry restores it.
  structural(label, fn) {
    return this.run(label, () => {
      const before = this.snapshot();
      const res = fn();
      const after = this.snapshot();
      this.tx.structural = true;
      this.tx.entries.push({ t: 'op', undo: () => this.restore(before), redo: () => this.restore(after) });
      return res;
    });
  }
  snapshot() {
    return {
      active: this.wb.active,
      names: new Map([...this.wb.names].map(([k, v]) => [k, { ...v }])),
      tables: new Map([...this.wb.tables].map(([k, v]) => [k, { ...v }])),
      list: this.wb.sheets.slice(),
      sheets: this.wb.sheets.map(s => ({
        s, name: s.name, rtl: s.rtl, cells: new Map(s.cells), colSize: s.colSize.clone(), rowSize: s.rowSize.clone(), colStyle: new Map(s.colStyle), rowStyle: new Map(s.rowStyle),
        merges: s.merges.map(m => ({ ...m })), freeze: { ...s.freeze }, filter: s.filter ? JSON.parse(JSON.stringify({ ...s.filter, cols: Object.fromEntries(Object.entries(s.filter.cols || {}).map(([k, v]) => [k, { ...v, hide: v.hide ? [...v.hide] : undefined }])) })) : null,
        cf: JSON.parse(JSON.stringify(s.cf)), dv: JSON.parse(JSON.stringify(s.dv)), charts: JSON.parse(JSON.stringify(s.charts)), images: s.images.slice(), pivot: s.pivot ? JSON.parse(JSON.stringify(s.pivot)) : null, sparks: JSON.parse(JSON.stringify(s.sparks)),
        links: new Map(s.links), notes: new Map(s.notes), visible: s.visible, tabColor: s.tabColor, ext: { ...s.ext, dirty: true },
        groups: { rows: new Map(s.groups.rows), cols: new Map(s.groups.cols) },
      })),
    };
  }
  restore(snap) {
    const wb = this.wb;
    wb.sheets.length = 0; wb.sheets.push(...snap.list); wb.active = snap.active;
    wb.names = new Map([...snap.names].map(([k, v]) => [k, { ...v }])); wb.tables = new Map([...snap.tables].map(([k, v]) => [k, { ...v }]));
    for (const x of snap.sheets) {
      const s = x.s; s.name = x.name; s.rtl = x.rtl; s.cells = new Map(x.cells); s.colSize = x.colSize.clone(); s.rowSize = x.rowSize.clone();
      s.colStyle = new Map(x.colStyle); s.rowStyle = new Map(x.rowStyle); s.merges = x.merges.map(m => ({ ...m })); s.freeze = { ...x.freeze };
      s.filter = x.filter ? JSON.parse(JSON.stringify(x.filter)) : null;
      if (s.filter) for (const k of Object.keys(s.filter.cols || {})) if (s.filter.cols[k].hide) s.filter.cols[k].hide = new Set(s.filter.cols[k].hide);
      s.cf = JSON.parse(JSON.stringify(x.cf)); s.dv = JSON.parse(JSON.stringify(x.dv)); s.charts = JSON.parse(JSON.stringify(x.charts)); s.images = x.images.slice(); s.pivot = x.pivot ? JSON.parse(JSON.stringify(x.pivot)) : null; s.sparks = JSON.parse(JSON.stringify(x.sparks));
      s.links = new Map(x.links); s.notes = new Map(x.notes); s.visible = x.visible; s.tabColor = x.tabColor; s.ext = { ...x.ext }; s.groups = { rows: new Map(x.groups.rows), cols: new Map(x.groups.cols) };
      s.version++;
    }
  }

  // ---- cells: reading ----------------------------------------------------------------------------------------------------
  cellInfo(sheet, r, c) {
    const cell = sheet.getCell(r, c);
    return { cell, value: cell ? (cell.v === undefined ? null : cell.v) : null, formula: cell && cell.f !== undefined ? '=' + cell.f : null, style: this.wb.styles.get(sheet.styleAt(r, c)) };
  }
  // What shows up in the formula bar / cell editor
  editText(sheet, r, c) {
    const cell = sheet.getCell(r, c); if (!cell) return '';
    if (cell.f !== undefined) return '=' + cell.f;
    const v = cell.v; if (v === null || v === undefined) return '';
    const st = this.wb.styles.get(sheet.styleAt(r, c));
    if (typeof v === 'number') {
      if (st.nf && isDateFormat(st.nf)) return formatValue(v, Number.isInteger(v) ? 'yyyy-mm-dd' : 'yyyy-mm-dd hh:mm:ss', {}).text;
      if (st.nf && /%/.test(st.nf) && !/[;]/.test(st.nf)) return String(Math.round(v * 1e12) / 1e12 * 100 === 0 ? 0 : +(v * 100).toPrecision(12)) + '%';
      return String(+v.toPrecision(15) === v ? v : +v.toPrecision(15));
    }
    if (typeof v === 'boolean') return v ? 'TRUE' : 'FALSE';
    if (isErr(v)) return v.code;
    if (typeof v === 'string' && (/^[=']/.test(v) || (st.nf === '@' ? false : !Number.isNaN(parseNumber(v)) && v.trim() !== ''))) return (st.nf === '@' ? '' : "'") + v;
    return String(v);
  }
  display(sheet, r, c, opts = {}) {
    const cell = sheet.getCell(r, c); if (!cell || cell.v === null || cell.v === undefined) return { text: '', color: null };
    const st = this.wb.styles.get(sheet.styleAt(r, c));
    return formatValue(cell.v, st.nf || 'General', opts);
  }

  // ---- parsing what a person typed ------------------------------------------------------------------------------------------
  parseInput(text, existingNf) {
    if (text === null || text === undefined || text === '') return { v: null };
    let s = String(text);
    if (existingNf === '@') return { v: s };
    if (s[0] === "'") return { v: s.slice(1) };
    if (s[0] === '=' && s.length > 1) { const src = s.slice(1); const c = compile(src); if (c.error) return { error: c.error.message, formula: src }; return { f: src }; }
    const t = s.trim();
    if (!t) return { v: s };
    const up = t.toUpperCase();
    if (up === 'TRUE' || up === 'FALSE' || t === 'صح' && false) return { v: up === 'TRUE' };
    if (/^#(N\/A|REF!|VALUE!|DIV\/0!|NAME\?|NUM!|NULL!)$/i.test(t)) { const e = Object.values(E).find(x => x.code === up); if (e) return { v: e }; }
    const norm = normalizeDigits(t);
    // number
    let n = parseNumber(norm);
    if (!Number.isNaN(n)) {
      let nf = null;
      if (/%\s*$/.test(norm)) nf = /\.\d/.test(norm) ? '0.00%' : '0%';
      else if (/^[$€£]/.test(norm) || /(SAR|ر\.س|﷼)\s*$/i.test(norm)) nf = /^\$/.test(norm) ? '"$"#,##0.00' : /^€/.test(norm) ? '"€"#,##0.00' : /^£/.test(norm) ? '"£"#,##0.00' : '#,##0.00" ر.س"';
      else if (/^-?\d{1,3}(,\d{3})+(\.\d+)?$/.test(norm)) nf = /\./.test(norm) ? '#,##0.00' : '#,##0';
      return { v: n, nf };
    }
    // date / time
    const tm = parseTimeText(norm);
    if (tm !== null) return { v: tm, nf: /[AaPp][Mm]|ص|م/.test(norm) ? 'h:mm AM/PM' : /:\d\d:\d\d/.test(norm) ? 'hh:mm:ss' : 'hh:mm' };
    const dt = parseDateText(norm, { order: this.wb.locale.dateOrder });
    if (dt !== null) return { v: dt, nf: dt % 1 ? (this.wb.locale.dateOrder === 'dmy' ? 'dd/mm/yyyy hh:mm' : 'm/d/yyyy h:mm') : (/^\d{4}-/.test(norm) ? 'yyyy-mm-dd' : this.wb.locale.dateOrder === 'dmy' ? 'dd/mm/yyyy' : 'm/d/yyyy') };
    return { v: s };
  }

  // Enter text into one cell the way typing does. Returns { ok, error }.
  setInput(sheet, r, c, text) {
    const old = sheet.getCell(r, c);
    const st = this.wb.styles.get(sheet.styleAt(r, c));
    const p = this.parseInput(text, st.nf);
    if (p.error) return { ok: false, error: p.error };
    return this.run('Edit cell', () => {
      const cell = old ? { ...old } : {};
      delete cell.of; delete cell.spill;
      if (p.f !== undefined) { cell.f = p.f; cell.v = null; }
      else { delete cell.f; cell.v = p.v; }
      if (p.nf && (!st.nf || st.nf === 'General') && !(p.v === null)) cell.s = this.wb.styles.patch(sheet.styleAt(r, c), { nf: p.nf });
      this.setCellRaw(sheet, r, c, cell.v === null && cell.f === undefined && cell.s === undefined ? null : cell);
      return { ok: true };
    });
  }
  // Bulk: matrix of strings or values starting at (r0,c0). Inference applies as when typing. null skips the cell.
  setMatrix(sheet, r0, c0, rows, { raw = false } = {}) {
    return this.run('Paste', () => {
      rows.forEach((row, i) => row.forEach((t, j) => {
        if (t === undefined) return;
        const r = r0 + i, c = c0 + j; if (r >= MAXR || c >= MAXC) return;
        if (raw) { const old = sheet.getCell(r, c); const cell = old ? { ...old } : {}; delete cell.f; delete cell.of; cell.v = t; this.setCellRaw(sheet, r, c, cell); }
        else this.setInput(sheet, r, c, t);
      }));
    });
  }

  clear(sheet, ranges, what = 'all') {
    return this.run('Clear', () => {
      for (const g of ranges) this._eachExisting(sheet, g, (r, c, cell) => {
        const n = { ...cell };
        if (what === 'all' || what === 'values') { delete n.f; delete n.of; delete n.spill; n.v = null; }
        if (what === 'all' || what === 'formats') delete n.s;
        if (n.v === null && n.f === undefined && n.s === undefined) this.setCellRaw(sheet, r, c, null); else this.setCellRaw(sheet, r, c, n);
      });
      if (what === 'all' || what === 'formats') for (const g of ranges) this._clearLineStyles(sheet, g);
      if (what === 'all') for (const g of ranges) { for (const k of [...sheet.links.keys()]) { const r = Math.floor(k / MAXC), c = k % MAXC; if (rangeContains(g, r, c)) sheet.links.delete(k); } for (const k of [...sheet.notes.keys()]) { const r = Math.floor(k / MAXC), c = k % MAXC; if (rangeContains(g, r, c)) sheet.notes.delete(k); } }
    });
  }
  _clearLineStyles(sheet, g) {
    if (g.r1 === 0 && g.r2 === MAXR - 1) for (let c = g.c1; c <= g.c2; c++) sheet.colStyle.delete(c);
    if (g.c1 === 0 && g.c2 === MAXC - 1) for (let r = g.r1; r <= g.r2; r++) sheet.rowStyle.delete(r);
  }
  // visit existing cells in g (cheaply for huge ranges)
  _eachExisting(sheet, g, fn) {
    const area = (g.r2 - g.r1 + 1) * (g.c2 - g.c1 + 1);
    if (area > sheet.cells.size * 2 + 64) {
      const list = [];
      for (const [k, cell] of sheet.cells) { const r = Math.floor(k / MAXC), c = k - r * MAXC; if (r >= g.r1 && r <= g.r2 && c >= g.c1 && c <= g.c2) list.push([r, c, cell]); }
      for (const [r, c, cell] of list) fn(r, c, cell);
    } else {
      for (let r = g.r1; r <= g.r2; r++) for (let c = g.c1; c <= g.c2; c++) { const cell = sheet.getCell(r, c); if (cell) fn(r, c, cell); }
    }
  }

  // ---- styles -----------------------------------------------------------------------------------------------------------------------
  // patch: object of style properties (null/false removes), or a function(style) -> patch applied per distinct style
  styleRange(sheet, ranges, patch, label = 'Format') {
    return this.run(label, () => {
      const st = this.wb.styles;
      const pfor = id => (typeof patch === 'function' ? patch(st.get(id)) : patch);
      for (const g of ranges) {
        const wholeCols = g.r1 === 0 && g.r2 === MAXR - 1, wholeRows = g.c1 === 0 && g.c2 === MAXC - 1;
        if (wholeCols) {
          for (let c = g.c1; c <= g.c2; c++) { const id = sheet.colStyle.get(c) || 0; const nid = st.patch(id, pfor(id)); this.structural0(sheet, 'colStyle', c, nid); }
          this._eachExisting(sheet, g, (r, c, cell) => { const id = sheet.styleAt(r, c); const nid = st.patch(id, pfor(id)); if (nid !== cell.s) this.setCellRaw(sheet, r, c, { ...cell, s: nid }); });
        } else if (wholeRows) {
          for (let r = g.r1; r <= g.r2; r++) { const id = sheet.rowStyle.get(r) || 0; const nid = st.patch(id, pfor(id)); this.structural0(sheet, 'rowStyle', r, nid); }
          this._eachExisting(sheet, g, (r, c, cell) => { const id = sheet.styleAt(r, c); const nid = st.patch(id, pfor(id)); if (nid !== cell.s) this.setCellRaw(sheet, r, c, { ...cell, s: nid }); });
        } else {
          for (let r = g.r1; r <= g.r2; r++) for (let c = g.c1; c <= g.c2; c++) {
            const cell = sheet.getCell(r, c); const id = sheet.styleAt(r, c);
            const nid = st.patch(id, pfor(id));
            if (nid === id && (!cell || cell.s === id)) continue;
            if (cell) this.setCellRaw(sheet, r, c, { ...cell, s: nid }); else if (nid !== 0) this.setCellRaw(sheet, r, c, { v: null, s: nid });
          }
        }
      }
    });
  }
  structural0(sheet, map, k, id) { // line style map change that is recorded for undo
    const old = sheet[map].get(k);
    const apply = v => { if (v === undefined || v === 0) sheet[map].delete(k); else sheet[map].set(k, v); sheet.version++; };
    apply(id === 0 ? undefined : id);
    if (this.tx) { this.tx.entries.push({ t: 'op', undo: () => apply(old), redo: () => apply(id === 0 ? undefined : id) }); this.tx.viewOnly = true; }
  }
  // Borders: mode in all|outer|inner|top|bottom|left|right|none|hinner|vinner
  setBorders(sheet, range, mode, style = 'thin', color = null) {
    const g = normRange(range); const col = color || null;
    const B = s => (s === null ? null : { s, c: col });
    return this.run('Borders', () => {
      const st = this.wb.styles;
      const put = (r, c, side, val) => {
        if (r < 0 || c < 0 || r >= MAXR || c >= MAXC) return;
        const id = sheet.styleAt(r, c); const nid = st.patch(id, { [side]: val ? JSON.stringify(val) : null });
        const cell = sheet.getCell(r, c); if (nid === id && cell) return;
        if (cell) this.setCellRaw(sheet, r, c, { ...cell, s: nid }); else if (nid) this.setCellRaw(sheet, r, c, { v: null, s: nid });
      };
      const v = mode === 'none' ? null : B(style);
      for (let r = g.r1; r <= g.r2; r++) for (let c = g.c1; c <= g.c2; c++) {
        const top = r === g.r1, bot = r === g.r2, lef = c === g.c1, rig = c === g.c2;
        if (mode === 'none') { put(r, c, 'bt', null); put(r, c, 'bb', null); put(r, c, 'bl', null); put(r, c, 'br', null); if (top) put(r - 1, c, 'bb', null); if (bot) put(r + 1, c, 'bt', null); if (lef) put(r, c - 1, 'br', null); if (rig) put(r, c + 1, 'bl', null); continue; }
        if (mode === 'all') { put(r, c, 'bt', v); put(r, c, 'bb', v); put(r, c, 'bl', v); put(r, c, 'br', v); if (top) put(r - 1, c, 'bb', v); if (bot) put(r + 1, c, 'bt', v); if (lef) put(r, c - 1, 'br', v); if (rig) put(r, c + 1, 'bl', v); continue; }
        if ((mode === 'outer' || mode === 'top') && top) { put(r, c, 'bt', v); put(r - 1, c, 'bb', v); }
        if ((mode === 'outer' || mode === 'bottom') && bot) { put(r, c, 'bb', v); put(r + 1, c, 'bt', v); }
        if ((mode === 'outer' || mode === 'left') && lef) { put(r, c, 'bl', v); put(r, c - 1, 'br', v); }
        if ((mode === 'outer' || mode === 'right') && rig) { put(r, c, 'br', v); put(r, c + 1, 'bl', v); }
        if (mode === 'inner' || mode === 'hinner') { if (!bot) { put(r, c, 'bb', v); put(r + 1, c, 'bt', v); } }
        if (mode === 'inner' || mode === 'vinner') { if (!rig) { put(r, c, 'br', v); put(r, c + 1, 'bl', v); } }
      }
    });
  }

  // ---- merges -------------------------------------------------------------------------------------------------------------------------
  merge(sheet, range, mode = 'all') {
    const g = normRange(range); if (g.r1 === g.r2 && g.c1 === g.c2) return;
    this.structural('Merge cells', () => {
      const parts = [];
      if (mode === 'rows') for (let r = g.r1; r <= g.r2; r++) parts.push({ r1: r, r2: r, c1: g.c1, c2: g.c2 });
      else if (mode === 'cols') for (let c = g.c1; c <= g.c2; c++) parts.push({ r1: g.r1, r2: g.r2, c1: c, c2: c });
      else parts.push(g);
      for (const p of parts) {
        if (p.r1 === p.r2 && p.c1 === p.c2) continue;
        sheet.merges = sheet.merges.filter(m => !rangesIntersect(m, p));
        // keep the first non-empty value in the top-left cell
        let keep = sheet.getCell(p.r1, p.c1);
        if (!keep || (keep.v === null && keep.f === undefined)) { outer: for (let r = p.r1; r <= p.r2; r++) for (let c = p.c1; c <= p.c2; c++) { const x = sheet.getCell(r, c); if (x && (x.f !== undefined || (x.v !== null && x.v !== undefined))) { keep = x; break outer; } } }
        const s0 = sheet.getCell(p.r1, p.c1);
        for (let r = p.r1; r <= p.r2; r++) for (let c = p.c1; c <= p.c2; c++) { if (r === p.r1 && c === p.c1) continue; const x = sheet.getCell(r, c); if (x) { if (x.s !== undefined) sheet.cells.set(r * MAXC + c, { v: null, s: x.s }); else sheet.cells.delete(r * MAXC + c); } }
        if (keep && keep !== s0) sheet.cells.set(p.r1 * MAXC + p.c1, { ...keep, s: s0 ? s0.s : keep.s });
        sheet.merges.push({ ...p });
      }
    });
  }
  unmerge(sheet, range) { const g = normRange(range); if (!sheet.merges.some(m => rangesIntersect(m, g))) return; this.structural('Unmerge cells', () => { sheet.merges = sheet.merges.filter(m => !rangesIntersect(m, g)); }); }

  // ---- row/column sizes -------------------------------------------------------------------------------------------------------------------
  setSizes(sheet, axis, indices, size) {
    const idx = axis === 'col' ? sheet.colSize : sheet.rowSize;
    const old = indices.map(i => idx.over.get(i));
    const apply = vals => { indices.forEach((i, k) => { if (vals[k] === undefined) idx.over.delete(i); else idx.over.set(i, vals[k]); }); idx._keys = null; sheet.version++; };
    const nv = indices.map(() => size);
    this.run(size === 0 ? 'Hide' : 'Resize', () => { apply(nv); this.tx.entries.push({ t: 'op', undo: () => apply(old), redo: () => apply(nv) }); this.tx.viewOnly = true; }, { type: 'sizes' });
  }

  // ---- insert / delete rows and columns ------------------------------------------------------------------------------------------------------------
  insertLines(sheet, axis, at, count = 1) { return this._shiftLines(sheet, axis, at, count); }
  deleteLines(sheet, axis, at, count = 1) { return this._shiftLines(sheet, axis, at, -count); }
  _shiftLines(sheet, axis, at, count) {
    const isRow = axis === 'row';
    this.structural(count > 0 ? 'Insert ' + axis + 's' : 'Delete ' + axis + 's', () => {
      const wb = this.wb;
      // 1. rewrite formulas everywhere
      for (const sh of wb.sheets) for (const [k, cell] of [...sh.cells]) {
        if (cell.f === undefined || cell.of) continue;
        const cp = compile(cell.f); if (!cp.ast) continue;
        const nf = shiftFormula(cell.f, cp.ast, sh.name, sheet.name, axis, at, count);
        if (nf !== cell.f) sh.cells.set(k, { ...cell, f: nf });
      }
      for (const nm of wb.names.values()) { const cp = compile(nm.ref); if (cp.ast) nm.ref = shiftFormula(nm.ref, cp.ast, sheet.name, sheet.name, axis, at, count); }
      // 2. move cells
      const n = new Map();
      const del = count < 0 ? -count : 0;
      for (const [k, cell] of sheet.cells) {
        const r = Math.floor(k / MAXC), c = k - r * MAXC; const p = isRow ? r : c;
        let np = p;
        if (count > 0) { if (p >= at) np = p + count; }
        else { if (p >= at && p < at + del) continue; if (p >= at + del) np = p - del; }
        if (np >= (isRow ? MAXR : MAXC)) continue;
        const nk = isRow ? np * MAXC + c : r * MAXC + np;
        const cc = cell.of !== undefined ? null : cell; if (cc) n.set(nk, cc);
      }
      sheet.cells = n; sheet.ext.dirty = true;
      // 3. sizes and line styles
      const sz = isRow ? sheet.rowSize : sheet.colSize; const ls = isRow ? sheet.rowStyle : sheet.colStyle;
      const mapIdx = p => (count > 0 ? (p >= at ? p + count : p) : (p >= at && p < at + del ? -1 : p >= at + del ? p - del : p));
      const nsz = new Map(); for (const [p, v] of sz.over) { const q = mapIdx(p); if (q >= 0) nsz.set(q, v); } sz.over = nsz; sz._keys = null;
      const nls = new Map(); for (const [p, v] of ls) { const q = mapIdx(p); if (q >= 0) nls.set(q, v); } ls.clear(); for (const [p, v] of nls) ls.set(p, v);
      // 4. merges, links, notes, freeze, filter, cf, dv, charts
      const range = (g, a1, a2) => { // shift a range on this axis; returns null if fully deleted
        let lo = g[a1], hi = g[a2];
        if (count > 0) { if (lo >= at) lo += count; if (hi >= at) hi += count; }
        else { const e = at + del - 1; if (lo >= at && hi <= e) return null; if (lo > e) lo -= del; else if (lo >= at) lo = at; if (hi > e) hi -= del; else if (hi >= at) hi = at - 1; if (hi < lo) return null; }
        return { ...g, [a1]: lo, [a2]: hi };
      };
      const [a1, a2] = isRow ? ['r1', 'r2'] : ['c1', 'c2'];
      sheet.merges = sheet.merges.map(m => range(m, a1, a2)).filter(Boolean);
      const mv = map => { const nm = new Map(); for (const [k, v] of map) { const r = Math.floor(k / MAXC), c = k % MAXC; const p = isRow ? r : c; const q = mapIdx(p); if (q < 0) continue; nm.set(isRow ? q * MAXC + c : r * MAXC + q, v); } return nm; };
      sheet.links = mv(sheet.links); sheet.notes = mv(sheet.notes);
      const fr = isRow ? 'r' : 'c'; if (count > 0 && at < sheet.freeze[fr]) sheet.freeze[fr] += count; else if (count < 0 && at < sheet.freeze[fr]) sheet.freeze[fr] = Math.max(0, sheet.freeze[fr] - Math.min(del, sheet.freeze[fr] - at));
      if (sheet.filter) { const f = range(sheet.filter, a1, a2); sheet.filter = f ? { ...f, cols: sheet.filter.cols } : null; }
      sheet.cf = sheet.cf.map(rule => { const rg = (rule.ranges || []).map(g => range(g, a1, a2)).filter(Boolean); return rg.length ? { ...rule, ranges: rg } : null; }).filter(Boolean);
      sheet.dv = sheet.dv.map(rule => { const rg = (rule.ranges || []).map(g => range(g, a1, a2)).filter(Boolean); return rg.length ? { ...rule, ranges: rg } : null; }).filter(Boolean);
      for (const ch of sheet.charts) { if (ch.anchor) { const g = range({ r1: ch.anchor.r, c1: ch.anchor.c, r2: ch.anchor.r, c2: ch.anchor.c }, a1, a2); if (g) { ch.anchor.r = g.r1; ch.anchor.c = g.c1; } } }
      for (const ch of sheet.charts) if (ch.series) for (const s of ch.series) for (const key of ['name', 'cats', 'vals']) if (s[key] && typeof s[key] === 'string') { const cp = compile(s[key]); if (cp.ast) s[key] = shiftFormula(s[key], cp.ast, sheet.name, sheet.name, axis, at, count); }
      for (const t of wb.tables.values()) if (t.sheet === sheet.id) { const g = range(t, a1, a2); if (g) Object.assign(t, g); }
      // sparklines: the cell they sit in and the data they draw
      sheet.sparks = sheet.sparks.map(sp => {
        const at1 = range({ r1: sp.r, c1: sp.c, r2: sp.r, c2: sp.c }, a1, a2); const src = sp.src.sheet ? sp.src : range(sp.src, a1, a2);
        return at1 && src ? { ...sp, r: at1.r1, c: at1.c1, src: sp.src.sheet ? sp.src : { r1: src.r1, c1: src.c1, r2: src.r2, c2: src.c2 } } : null;
      }).filter(Boolean);
      // a pivot table elsewhere remembers where its source data is
      for (const s of wb.sheets) if (s.pivot && s.pivot.src.sheet === sheet.id) { const g = range(s.pivot.src, a1, a2); if (g) s.pivot.src = { ...s.pivot.src, r1: g.r1, c1: g.c1, r2: g.r2, c2: g.c2 }; }
    });
  }

  // ---- sheets ------------------------------------------------------------------------------------------------------------------------
  addSheet(name, index, rtl = false) { return this.structural('Add sheet', () => { const s = this.wb.addSheet(name || this.wb.freeName('Sheet'), index); s.rtl = rtl; this.wb.active = this.wb.sheets.indexOf(s); return s; }); }
  deleteSheet(sheet) {
    if (this.wb.sheets.length <= 1) return false;
    this.structural('Delete sheet', () => {
      const i = this.wb.sheets.indexOf(sheet); this.wb.sheets.splice(i, 1);
      this.wb.active = Math.min(this.wb.active, this.wb.sheets.length - 1);
      for (const [k, v] of this.wb.names) if (v.sheet === sheet.id) this.wb.names.delete(k);
      // formulas that referenced it become #REF!
      for (const sh of this.wb.sheets) for (const [k, cell] of [...sh.cells]) { if (cell.f === undefined || cell.of) continue; const cp = compile(cell.f); if (!cp.ast) continue; const nf = rewrite(cell.f, cp.ast, n => (n.sheet && n.sheet.toLowerCase() === sheet.name.toLowerCase() ? false : null)); if (nf !== cell.f) sh.cells.set(k, { ...cell, f: nf }); }
    });
    return true;
  }
  renameSheet(sheet, name) {
    name = String(name).trim(); if (!name || name.length > 31 || /[\[\]:*?\/\\]/.test(name)) return { ok: false, error: 'invalid' };
    const dup = this.wb.sheetByName(name); if (dup && dup !== sheet) return { ok: false, error: 'duplicate' };
    if (name === sheet.name) return { ok: true };
    this.structural('Rename sheet', () => {
      const from = sheet.name; sheet.name = name;
      for (const sh of this.wb.sheets) for (const [k, cell] of [...sh.cells]) { if (cell.f === undefined || cell.of) continue; const cp = compile(cell.f); if (!cp.ast) continue; const nf = renameSheetInFormula(cell.f, cp.ast, from, name); if (nf !== cell.f) sh.cells.set(k, { ...cell, f: nf }); }
      for (const nm of this.wb.names.values()) { const cp = compile(nm.ref); if (cp.ast) nm.ref = renameSheetInFormula(nm.ref, cp.ast, from, name); }
    });
    return { ok: true };
  }
  duplicateSheet(sheet) {
    return this.structural('Duplicate sheet', () => {
      let n = sheet.name + ' (2)', i = 2; while (this.wb.sheetByName(n)) n = sheet.name + ' (' + ++i + ')';
      const s = this.wb.addSheet(n, this.wb.sheets.indexOf(sheet) + 1);
      for (const [k, c] of sheet.cells) if (c.of === undefined) s.cells.set(k, { ...c, spill: undefined, v: c.f !== undefined ? null : c.v });
      for (const [k, c] of s.cells) if (c.spill === undefined) delete c.spill;
      s.colSize = sheet.colSize.clone(); s.rowSize = sheet.rowSize.clone(); s.colStyle = new Map(sheet.colStyle); s.rowStyle = new Map(sheet.rowStyle);
      s.merges = sheet.merges.map(m => ({ ...m })); s.freeze = { ...sheet.freeze }; s.rtl = sheet.rtl; s.showGrid = sheet.showGrid; s.tabColor = sheet.tabColor; s.zoom = sheet.zoom;
      s.cf = JSON.parse(JSON.stringify(sheet.cf)); s.dv = JSON.parse(JSON.stringify(sheet.dv)); s.links = new Map(sheet.links); s.notes = new Map(sheet.notes);
      s.charts = JSON.parse(JSON.stringify(sheet.charts)); s.ext.dirty = true;
      this.wb.active = this.wb.sheets.indexOf(s);
      return s;
    });
  }
  moveSheet(sheet, to) { this.structural('Move sheet', () => { const a = this.wb.sheets; const i = a.indexOf(sheet); a.splice(i, 1); a.splice(Math.max(0, Math.min(a.length, to)), 0, sheet); this.wb.active = a.indexOf(sheet); }); }
  setSheetProp(sheet, key, val) { this.structural('Sheet settings', () => { sheet[key] = val; }); }

  // ---- names ---------------------------------------------------------------------------------------------------------------------------
  setName(name, ref, sheetScope = null) {
    if (!/^[A-Za-z_\u0600-\u06FF][\w.\u0600-\u06FF]*$/.test(name) || parseCell(name)) return { ok: false, error: 'invalid' };
    this.structural('Define name', () => { this.wb.names.set((sheetScope ? sheetScope + ':' : '') + name.toUpperCase(), { name, ref, sheet: sheetScope }); this.calc.nameDirty = true; });
    return { ok: true };
  }
  deleteName(key) { this.structural('Delete name', () => { this.wb.names.delete(key); this.calc.nameDirty = true; }); }

  // ---- sort ------------------------------------------------------------------------------------------------------------------------------
  // keys: [{ col (absolute column index), asc }]. Range rows are reordered; formulas move with their rows (relative refs adjusted).
  sortRange(sheet, range, keys, hasHeader = false) {
    const g = normRange(range); const r0 = g.r1 + (hasHeader ? 1 : 0);
    if (r0 >= g.r2) return;
    this.run('Sort', () => {
      // Filtered records keep their position. Sort only the rows the user can see.
      const f = sheet.filter;
      const filtered = f && f.r1 <= r0 && f.r2 >= g.r2 && f.c1 <= g.c1 && f.c2 >= g.c2;
      const rows = [], end = Math.min(sheet.extent().r, g.r2);
      for (let r = r0; r <= end; r++) if (!filtered || !sheet.rowSize.isHidden(r)) rows.push(r);
      const val = (r, c) => { const x = sheet.getCell(r, c); return x ? (x.v === undefined ? null : x.v) : null; };
      const order = rows.slice().sort((a, b) => {
        for (const k of keys) {
          const va = val(a, k.col), vb = val(b, k.col);
          const ea = va === null || va === '', eb = vb === null || vb === '';
          if (ea || eb) { if (ea && eb) continue; return ea ? 1 : -1; } // blanks always last
          const c = compareValues(va, vb); if (c) return k.asc ? c : -c;
        }
        return a - b;
      });
      const lastCol = Math.min(sheet.extent().c, g.c2);
      const snap = new Map(rows.map(r => {
        const cells = [];
        for (let c = g.c1; c <= lastCol; c++) cells.push(sheet.getCell(r, c));
        return [r, cells];
      }));
      order.forEach((src, i) => {
        const dstR = rows[i], dr = dstR - src;
        for (let c = g.c1; c <= lastCol; c++) {
          const cell = snap.get(src)[c - g.c1];
          let nc = cell ? { ...cell } : null;
          if (nc && nc.f !== undefined && dr !== 0 && !nc.of) { const cp = compile(nc.f); if (cp.ast) nc.f = offsetFormula(nc.f, cp.ast, dr, 0); }
          if (nc && nc.of !== undefined) nc = null;
          this.setCellRaw(sheet, dstR, c, nc);
        }
      });
    });
  }

  // ---- find & replace ------------------------------------------------------------------------------------------------------------------------
  find(sheetOrNull, query, opts = {}) {
    const { matchCase = false, whole = false, regex = false, inFormulas = false, scope = null } = opts;
    let re = null;
    if (regex) { try { re = new RegExp(query, matchCase ? 'g' : 'gi'); } catch { return []; } }
    const q = matchCase ? query : query.toLowerCase();
    const sheets = sheetOrNull ? [sheetOrNull] : this.wb.sheets; const out = [];
    for (const sh of sheets) {
      const cells = [...sh.cells].map(([k, cell]) => { const r = Math.floor(k / MAXC); return [r, k - r * MAXC, cell]; }).sort((a, b) => a[0] - b[0] || a[1] - b[1]);
      for (const [r, c, cell] of cells) {
        if (scope && !rangeContains(scope, r, c)) continue;
        if (cell.v === null && cell.f === undefined) continue;
        const text = inFormulas && cell.f !== undefined ? '=' + cell.f : this.display(sh, r, c).text;
        let hit = false;
        if (re) { re.lastIndex = 0; hit = re.test(text); }
        else { const t = matchCase ? text : text.toLowerCase(); hit = whole ? t === q : t.includes(q); }
        if (hit) out.push({ sheet: sh, r, c });
      }
    }
    return out;
  }
  replaceIn(hits, query, repl, opts = {}) {
    const { matchCase = false, whole = false, regex = false } = opts;
    let re;
    try { re = regex ? new RegExp(query, matchCase ? 'g' : 'gi') : new RegExp(whole ? '^' + query.replace(/[.*+?^${}()|[\]\\]/g, '\\$&') + '$' : query.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'), matchCase ? 'g' : 'gi'); } catch { return 0; }
    let n = 0;
    this.run('Replace', () => {
      for (const h of hits) {
        const cell = h.sheet.getCell(h.r, h.c); if (!cell || cell.of !== undefined) continue; // a spilled result is owned by its formula
        const cur = cell.f !== undefined ? '=' + cell.f : this.display(h.sheet, h.r, h.c).text;
        const next = regex ? cur.replace(re, repl) : cur.replace(re, () => repl); // plain text: "$&" and "$1" stay as typed
        if (next !== cur) { this.setInput(h.sheet, h.r, h.c, next); n++; }
      }
    });
    return n;
  }
}

export { E, XlError, isErr, colName, cellName, rangeName, parseCell };
