// Formula evaluation and incremental recalculation.
//   - A formula is parsed once (parser.js) and evaluated against live cells.
//   - Every formula registers what it reads; editing a cell recalculates only what depends on it, in dependency order.
//   - Array results spill into the cells below/right of the formula (like dynamic arrays).

import { E, XlError, XlArray, RangeRef, isErr, toNum, toStr, toBool, compareValues, errFromCode, MAXR, MAXC, parseRange, rangeName } from './values.js';
import { compile, walk } from './parser.js';
import { REG } from './fnutil.js';
import { keyOf } from './model.js';

export const MISSING = Symbol('missing');
export class Lambda { constructor(params, body, scope) { this.params = params; this.body = body; this.scope = scope; } }

class Ctx {
  constructor(calc, sheet, r, c, scope) { this.calc = calc; this.wb = calc.wb; this.sheet = sheet; this.r = r; this.c = c; this.scope = scope || null; }
  child(scope) { const x = new Ctx(this.calc, this.sheet, this.r, this.c, scope); return x; }
}

const lname = s => s.toLowerCase();

export class Calc {
  constructor(wb) {
    this.wb = wb; wb.calc = this;
    this.formulas = new Map();     // address "sheetId:key" -> entry
    this.pointDeps = new Map();    // "lname!key" -> Set(entry)
    this.rangeDeps = new Map();    // lname -> { groups: key -> {r1,c1,r2,c2,entries:Set}, cols: col -> group[], wide: group[] }; formulas sharing a range share one group
    this.volatile = new Set();
    this.spillers = new Set();
    this.nameUsers = new Set();    // entries that use a defined name / table reference
    this.dirty = new Set();        // cells awaiting evaluation in the current pass
    this.evaluating = new Set();
    this.changed = [];             // addresses touched by spills during the pass
    this.pass = 0;
  }

  // ---- registration -------------------------------------------------------------------------------
  addr(sheet, r, c) { return sheet.id + ':' + keyOf(r, c); }

  unregister(a) {
    const e = this.formulas.get(a); if (!e) return;
    for (const k of e.points) { const s = this.pointDeps.get(k); if (s) { s.delete(e); if (!s.size) this.pointDeps.delete(k); } }
    for (const [ln, g] of e.ranges) this.dropFromGroup(ln, g, e);
    this.volatile.delete(e); this.nameUsers.delete(e); this.spillers.delete(e);
    this.formulas.delete(a);
  }

  register(sheet, r, c, cell) {
    const a = this.addr(sheet, r, c);
    this.unregister(a);
    if (!cell || cell.f === undefined) return null;
    const e = { sheet, r, c, cell, points: [], ranges: [], key: keyOf(r, c) };
    this.formulas.set(a, e);
    const comp = compile(cell.f); e.comp = comp; e.src = cell.f; // kept on the entry: the shared cache is bounded and would re-parse on every pass
    if (comp.ast) this.collectDeps(e, comp.ast, sheet, 0);
    if (comp.volatile) this.volatile.add(e);
    return e;
  }

  collectDeps(e, ast, ownerSheet, depth) {
    const wb = this.wb;
    walk(ast, n => {
      if (n.t === 'ref') this.addDep(e, n.sheet == null ? ownerSheet.name : n.sheet, n.r1, n.c1, n.r2, n.c2, n.kind);
      else if (n.t === 'name' && depth < 4) {
        const def = this.lookupName(n.v, ownerSheet, n.sheet);
        if (def) { this.nameUsers.add(e); const cp = compile(def.ref); if (cp.ast) this.collectDeps(e, cp.ast, def.sheet ? wb.sheetById(def.sheet) || ownerSheet : ownerSheet, depth + 1); }
        else this.nameUsers.add(e);
      } else if (n.t === 'sref') {
        this.nameUsers.add(e); this.cur = { r: e.r, c: e.c };
        const t = this.resolveTable(n, ownerSheet);
        if (t && t.rg) { const sh = t.sheet; this.addDep(e, sh.name, t.rg.r1, t.rg.c1, t.rg.r2, t.rg.c2, 'range'); }
      }
    });
  }

  addDep(e, sheetName, r1, c1, r2, c2, kind) {
    const ln = lname(sheetName);
    if (r1 === r2 && c1 === c2) { const k = ln + '!' + keyOf(r1, c1); let s = this.pointDeps.get(k); if (!s) this.pointDeps.set(k, s = new Set()); s.add(e); e.points.push(k); }
    else {
      let idx = this.rangeDeps.get(ln); if (!idx) this.rangeDeps.set(ln, idx = { groups: new Map(), cols: new Map(), wide: [] });
      const key = r1 + ',' + c1 + ',' + r2 + ',' + c2; let g = idx.groups.get(key);
      if (!g) {
        g = { key, r1, c1, r2, c2, entries: new Set() }; idx.groups.set(key, g);
        if (c2 - c1 > 32) idx.wide.push(g); else for (let c = c1; c <= c2; c++) { let a = idx.cols.get(c); if (!a) idx.cols.set(c, a = []); a.push(g); }
      }
      if (!g.entries.has(e)) { g.entries.add(e); e.ranges.push([ln, g]); }
    }
  }

  dropFromGroup(ln, g, e) {
    g.entries.delete(e); if (g.entries.size) return;
    const idx = this.rangeDeps.get(ln); if (!idx) return;
    idx.groups.delete(g.key);
    const pull = a => { const i = a.indexOf(g); if (i >= 0) a.splice(i, 1); return a; };
    if (g.c2 - g.c1 > 32) pull(idx.wide); else for (let c = g.c1; c <= g.c2; c++) { const a = idx.cols.get(c); if (a && !pull(a).length) idx.cols.delete(c); }
  }

  // Range groups that contain a cell, and the same for a whole batch of edited cells (one pass over the groups).
  groupsAt(sheet, r, c, out = new Set()) {
    const idx = this.rangeDeps.get(lname(sheet.name)); if (!idx) return out;
    const a = idx.cols.get(c); if (a) for (const g of a) if (r >= g.r1 && r <= g.r2) out.add(g);
    for (const g of idx.wide) if (r >= g.r1 && r <= g.r2 && c >= g.c1 && c <= g.c2) out.add(g);
    return out;
  }
  groupsHit(sources) {
    const per = new Map(), out = new Set();
    for (const [sh, r, c] of sources) { const ln = lname(sh.name); let m = per.get(ln); if (!m) per.set(ln, m = new Map()); let rows = m.get(c); if (!rows) m.set(c, rows = []); rows.push(r); }
    for (const [ln, cols] of per) {
      const idx = this.rangeDeps.get(ln); if (!idx) continue;
      for (const rows of cols.values()) rows.sort((x, y) => x - y);
      for (const g of idx.groups.values()) {
        for (const [c, rows] of cols) {
          if (c < g.c1 || c > g.c2) continue;
          let lo = 0, hi = rows.length; while (lo < hi) { const m = (lo + hi) >> 1; if (rows[m] < g.r1) lo = m + 1; else hi = m; }
          if (lo < rows.length && rows[lo] <= g.r2) { out.add(g); break; }
        }
      }
    }
    return out;
  }

  dependentsOf(sheet, r, c) {
    const ln = lname(sheet.name); const out = new Set();
    const p = this.pointDeps.get(ln + '!' + keyOf(r, c)); if (p) for (const e of p) out.add(e);
    for (const g of this.groupsAt(sheet, r, c)) for (const e of g.entries) out.add(e);
    return out;
  }

  // ---- names and tables -----------------------------------------------------------------------------------
  lookupName(name, sheet, scopeSheetName) {
    const u = name.toUpperCase();
    const wb = this.wb;
    const def = wb.names.get(u);
    if (def) return def;
    // sheet-scoped names are stored as "SHEETID:NAME"
    const sc = scopeSheetName ? wb.sheetByName(scopeSheetName) : sheet;
    if (sc) { const d2 = wb.names.get(sc.id + ':' + u); if (d2) return d2; }
    return null;
  }
  resolveTable(n, ownerSheet) {
    const wb = this.wb;
    let t = null;
    if (n.table) t = wb.tables.get(n.table.toUpperCase());
    else for (const x of wb.tables.values()) { if (x.sheet === ownerSheet.id && x.r1 <= this.cur.r && x.r2 >= this.cur.r && x.c1 <= this.cur.c && x.c2 >= this.cur.c) { t = x; break; } }
    if (!t) return null;
    const sheet = wb.sheetById(t.sheet); if (!sheet) return null;
    const spec = n.spec.replace(/^\[|\]$/g, '').trim();
    const dataR1 = t.r1 + (t.headers ? 1 : 0), dataR2 = t.r2 - (t.totals ? 1 : 0);
    const colIdx = name => { const nm = name.trim().toLowerCase(); for (let c = t.c1; c <= t.c2; c++) { const h = sheet.value(t.r1, c); if (String(h ?? '').toLowerCase() === nm) return c; } return -1; };
    let m;
    if (spec === '' || /^#data$/i.test(spec)) return { sheet, rg: { r1: dataR1, c1: t.c1, r2: dataR2, c2: t.c2 } };
    if (/^#all$/i.test(spec)) return { sheet, rg: { r1: t.r1, c1: t.c1, r2: t.r2, c2: t.c2 } };
    if (/^#headers$/i.test(spec)) return { sheet, rg: { r1: t.r1, c1: t.c1, r2: t.r1, c2: t.c2 } };
    if (/^#totals$/i.test(spec)) return { sheet, rg: { r1: t.r2, c1: t.c1, r2: t.r2, c2: t.c2 } };
    if ((m = /^@\s*(.*)$/.exec(spec)) || (m = /^\[#this row\]\s*,\s*\[(.*)\]$/i.exec(spec))) {
      const row = this.cur ? this.cur.r : dataR1;
      if (!m[1]) return { sheet, rg: { r1: row, c1: t.c1, r2: row, c2: t.c2 } };
      const c = colIdx(m[1].replace(/^\[|\]$/g, '')); if (c < 0) return null;
      return { sheet, rg: { r1: row, c1: c, r2: row, c2: c } };
    }
    if ((m = /^\[(.*?)\]\s*,\s*\[(.*?)\]$/.exec(spec))) {
      const c = colIdx(m[2]); if (c < 0) return null;
      const part = m[1].toLowerCase();
      if (part === '#headers') return { sheet, rg: { r1: t.r1, c1: c, r2: t.r1, c2: c } };
      if (part === '#totals') return { sheet, rg: { r1: t.r2, c1: c, r2: t.r2, c2: c } };
      if (part === '#all') return { sheet, rg: { r1: t.r1, c1: c, r2: t.r2, c2: c } };
      return { sheet, rg: { r1: dataR1, c1: c, r2: dataR2, c2: c } };
    }
    const c = colIdx(spec); if (c < 0) return null;
    return { sheet, rg: { r1: dataR1, c1: c, r2: dataR2, c2: c } };
  }

  // ---- reading cells -------------------------------------------------------------------------------------------
  cellValue(sheet, r, c) {
    const cell = sheet.cells.get(r * MAXC + c);
    if (!cell) return null;
    if (cell.f !== undefined && this.dirty.has(cell)) {
      if (this.evaluating.has(cell)) { this.circular = true; return E.CIRC; }
      const e = this.formulas.get(this.addr(sheet, r, c));
      if (e) this.evalEntry(e);
    }
    const v = cell.v;
    return v === undefined ? null : v;
  }

  // Resolve a RangeRef to the part that can hold data (rows/columns beyond the last used one are empty).
  clamp(ref) {
    const ex = ref.sheet.extent();
    if (ex.r < 0) return null;
    const r2 = Math.min(ref.r2, ex.r), c2 = Math.min(ref.c2, ex.c);
    if (r2 < ref.r1 || c2 < ref.c1) return null;
    return new RangeRef(ref.sheet, ref.r1, ref.c1, r2, c2);
  }

  // Visit non-empty cells of a range: fn(value, r, c). Chooses the cheaper of scanning the area or the cell map.
  eachCell(ref, fn) {
    const sh = ref.sheet, area = ref.rows * ref.cols;
    if (area > 4 * sh.cells.size + 64) {
      for (const [k, cell] of sh.cells) {
        const r = Math.floor(k / MAXC), c = k - r * MAXC;
        if (r < ref.r1 || r > ref.r2 || c < ref.c1 || c > ref.c2) continue;
        const v = this.cellValue(sh, r, c);
        if (v !== null) fn(v, r, c);
      }
    } else {
      for (let r = ref.r1; r <= ref.r2; r++) for (let c = ref.c1; c <= ref.c2; c++) { const v = this.cellValue(sh, r, c); if (v !== null) fn(v, r, c); }
    }
  }

  // Materialize as an XlArray with the exact shape of the reference (clamped to used cells when huge).
  toArray(ref) {
    if (ref instanceof XlArray) return ref;
    if (!(ref instanceof RangeRef)) return new XlArray(1, 1, [ref]);
    let g = ref;
    if (ref.rows * ref.cols > 2000000) { g = this.clamp(ref); if (!g) return new XlArray(1, 1, [null]); }
    // Within one recalculation pass a large range reads the same values every time, so many formulas can share one array.
    const key = this.arrCache && g.rows * g.cols >= 512 ? g.sheet.id + ':' + g.r1 + ':' + g.c1 + ':' + g.r2 + ':' + g.c2 : null;
    if (key) { const hit = this.arrCache.get(key); if (hit) return hit; }
    const a = new XlArray(g.rows, g.cols);
    const sh = g.sheet;
    for (let r = 0; r < g.rows; r++) for (let c = 0; c < g.cols; c++) a.data[r * g.cols + c] = this.cellValue(sh, g.r1 + r, g.c1 + c);
    if (key) this.arrCache.set(key, a);
    return a;
  }

  scalar(v, ctx) {
    if (v instanceof RangeRef) {
      if (v.isCell) return this.cellValue(v.sheet, v.r1, v.c1);
      // implicit intersection with the formula's own row or column
      if (v.cols === 1 && ctx.r >= v.r1 && ctx.r <= v.r2) return this.cellValue(v.sheet, ctx.r, v.c1);
      if (v.rows === 1 && ctx.c >= v.c1 && ctx.c <= v.c2) return this.cellValue(v.sheet, v.r1, ctx.c);
      return E.VALUE;
    }
    if (v instanceof XlArray) return v.data.length ? v.data[0] : E.VALUE;
    if (v instanceof Lambda) return E.CALC;
    return v;
  }

  // ---- evaluation ------------------------------------------------------------------------------------------------
  evalNode(n, ctx) {
    switch (n.t) {
      case 'num': case 'str': case 'bool': return n.v;
      case 'err': return errFromCode(n.v) || E.VALUE;
      case 'empty': return MISSING;
      case 'paren': return this.evalNode(n.e, ctx);
      case 'ref': {
        const sh = n.sheet == null ? ctx.sheet : this.wb.sheetByName(n.sheet);
        if (!sh) return E.REF;
        return new RangeRef(sh, n.r1, n.c1, n.r2, n.c2);
      }
      case 'range': {
        const a = this.evalNode(n.l, ctx), b = this.evalNode(n.r, ctx);
        if (isErr(a)) return a; if (isErr(b)) return b;
        if (!(a instanceof RangeRef) || !(b instanceof RangeRef) || a.sheet !== b.sheet) return E.VALUE;
        return new RangeRef(a.sheet, Math.min(a.r1, b.r1), Math.min(a.c1, b.c1), Math.max(a.r2, b.r2), Math.max(a.c2, b.c2));
      }
      case 'name': return this.evalName(n, ctx);
      case 'sref': {
        const prev = this.cur; this.cur = { r: ctx.r, c: ctx.c };
        const t = this.resolveTable(n, ctx.sheet); this.cur = prev;
        if (!t) return E.REF;
        return new RangeRef(t.sheet, t.rg.r1, t.rg.c1, t.rg.r2, t.rg.c2);
      }
      case 'spill': {
        const r = this.evalNode(n.e, ctx);
        if (!(r instanceof RangeRef)) return E.REF;
        const cell = r.sheet.cells.get(r.r1 * MAXC + r.c1);
        if (!cell || !cell.spill) return E.REF;
        this.cellValue(r.sheet, r.r1, r.c1);
        return new RangeRef(r.sheet, r.r1, r.c1, cell.spill.r2, cell.spill.c2);
      }
      case 'implicit': return this.scalar(this.evalNode(n.e, ctx), ctx);
      case 'post': {
        const v = this.evalNode(n.e, ctx);
        return this.mapUnary(v, ctx, x => { const k = toNum(x); return isErr(k) ? k : k / 100; });
      }
      case 'un': {
        const v = this.evalNode(n.e, ctx);
        return this.mapUnary(v, ctx, x => { const k = toNum(x); if (isErr(k)) return k; return n.op === '-' ? -k : k; });
      }
      case 'bin': return this.evalBin(n, ctx);
      case 'arr': { const rows = n.rows.length, cols = Math.max(...n.rows.map(r => r.length)); const a = new XlArray(rows, cols); n.rows.forEach((row, i) => row.forEach((x, j) => { a.data[i * cols + j] = x.t === 'err' ? errFromCode(x.v) : x.v; })); return a; }
      case 'call': return this.evalCall(n, ctx);
      case 'invoke': { const f = this.evalNode(n.fn, ctx); if (!(f instanceof Lambda)) return isErr(f) ? f : E.VALUE; return this.callLambda(f, n.args.map(a => this.evalNode(a, ctx)), ctx); }
      default: return E.VALUE;
    }
  }

  evalName(n, ctx) {
    if (ctx.scope) { const key = n.v.toUpperCase(); let s = ctx.scope; while (s) { if (s.vars.has(key)) return s.vars.get(key); s = s.parent; } }
    const def = this.lookupName(n.v, ctx.sheet, n.sheet);
    if (!def) return E.NAME;
    if (this.nameDepth > 8) return E.REF;
    this.nameDepth = (this.nameDepth || 0) + 1;
    try {
      const cp = compile(def.ref);
      if (!cp.ast) return E.NAME;
      const sh = def.sheet ? this.wb.sheetById(def.sheet) || ctx.sheet : ctx.sheet;
      return this.evalNode(cp.ast, new Ctx(this, sh, ctx.r, ctx.c, ctx.scope));
    } finally { this.nameDepth--; }
  }

  mapUnary(v, ctx, f) {
    if (v instanceof RangeRef) { if (v.isCell) return f(this.cellValue(v.sheet, v.r1, v.c1)); v = this.toArray(v); }
    if (v instanceof XlArray) { const a = new XlArray(v.rows, v.cols); for (let i = 0; i < v.data.length; i++) a.data[i] = isErr(v.data[i]) ? v.data[i] : f(v.data[i]); return a; }
    if (v === MISSING) return f(null);
    if (isErr(v)) return v;
    return f(v);
  }

  evalBin(n, ctx) {
    let a = this.evalNode(n.l, ctx), b = this.evalNode(n.r, ctx);
    if (a instanceof RangeRef && a.isCell) a = this.cellValue(a.sheet, a.r1, a.c1);
    if (b instanceof RangeRef && b.isCell) b = this.cellValue(b.sheet, b.r1, b.c1);
    if (a === MISSING) a = null; if (b === MISSING) b = null;
    const op = n.op;
    const f = BINOPS[op];
    if (a instanceof RangeRef || a instanceof XlArray || b instanceof RangeRef || b instanceof XlArray) {
      const A = a instanceof RangeRef || a instanceof XlArray ? this.toArray(a) : null, B = b instanceof RangeRef || b instanceof XlArray ? this.toArray(b) : null;
      const rows = Math.max(A ? A.rows : 1, B ? B.rows : 1), cols = Math.max(A ? A.cols : 1, B ? B.cols : 1);
      const out = new XlArray(rows, cols);
      const at = (X, x, r, c) => { if (!X) return x; const rr = X.rows === 1 ? 0 : r, cc = X.cols === 1 ? 0 : c; if (rr >= X.rows || cc >= X.cols) return E.NA; return X.data[rr * X.cols + cc]; };
      for (let r = 0; r < rows; r++) for (let c = 0; c < cols; c++) out.data[r * cols + c] = f(at(A, a, r, c), at(B, b, r, c));
      return out;
    }
    return f(a, b);
  }

  evalCall(n, ctx) {
    const spec = REG.get(n.name);
    if (!spec) {
      // a lambda held in a LET variable or defined name
      let target = null;
      if (ctx.scope) { const key = n.name; let s = ctx.scope; while (s) { if (s.vars.has(key)) { target = s.vars.get(key); break; } s = s.parent; } }
      if (!target) { const def = this.lookupName(n.name, ctx.sheet); if (def) target = this.evalName({ v: n.name }, ctx); }
      if (target instanceof Lambda) return this.callLambda(target, n.args.map(a => this.evalNode(a, ctx)), ctx);
      return E.NAME;
    }
    const argc = n.args.length;
    if (argc < spec.min || argc > spec.max) return E.VALUE;
    if (spec.lazy) return spec.fn(n.args, ctx, node => this.evalNode(node, ctx));
    const args = new Array(argc);
    for (let i = 0; i < argc; i++) { const v = this.evalNode(n.args[i], ctx); args[i] = v === MISSING ? undefined : v; }
    return this.invoke(spec, args, ctx);
  }

  invoke(spec, args, ctx) {
    if (spec.lift) {
      const idx = spec.lift === true ? args.map((_, i) => i) : spec.lift;
      let multi = false;
      for (const i of idx) { const x = args[i]; if (x instanceof XlArray || (x instanceof RangeRef && !x.isCell)) { multi = true; break; } }
      if (!multi) {
        const a2 = args.slice();
        for (const i of idx) { let x = args[i]; if (x instanceof RangeRef) x = this.cellValue(x.sheet, x.r1, x.c1); if (x === MISSING) x = undefined; a2[i] = x; if (isErr(x) && !spec.errOK) return x; }
        return spec.fn(a2, ctx);
      }
      const arrs = idx.map(i => { const x = args[i]; return x instanceof RangeRef || x instanceof XlArray ? this.toArray(x) : null; });
      const rows = Math.max(...arrs.map(a => (a ? a.rows : 1))), cols = Math.max(...arrs.map(a => (a ? a.cols : 1)));
      const out = new XlArray(rows, cols);
      for (let r = 0; r < rows; r++) for (let c = 0; c < cols; c++) {
        const a2 = args.slice(); let bad = null;
        idx.forEach((i, k) => {
          const A = arrs[k]; let x;
          if (A) { const rr = A.rows === 1 ? 0 : r, cc = A.cols === 1 ? 0 : c; x = rr >= A.rows || cc >= A.cols ? E.NA : A.data[rr * A.cols + cc]; } else x = args[i];
          if (x === MISSING) x = undefined;
          if (isErr(x) && !spec.errOK && !bad) bad = x;
          a2[i] = x;
        });
        out.data[r * cols + c] = bad || spec.fn(a2, ctx);
      }
      return out;
    }
    return spec.fn(args, ctx);
  }

  callLambda(fn, args, ctx) {
    const vars = new Map();
    fn.params.forEach((p, i) => vars.set(p, i < args.length && args[i] !== MISSING ? args[i] : null));
    const scope = { vars, parent: fn.scope };
    if (this.lambdaDepth > 200) return E.CALC;
    this.lambdaDepth = (this.lambdaDepth || 0) + 1;
    try { return this.evalNode(fn.body, new Ctx(this, ctx.sheet, ctx.r, ctx.c, scope)); } finally { this.lambdaDepth--; }
  }

  // Evaluate formula text on a sheet (used by conditional formats, data validation and the formula bar preview).
  evaluate(src, sheet, r = 0, c = 0) {
    const cp = compile(src);
    if (!cp.ast) return E.NAME;
    const ctx = new Ctx(this, sheet, r, c, null);
    let v = this.evalNode(cp.ast, ctx);
    if (v instanceof RangeRef || v instanceof XlArray) v = this.scalar(v, ctx);
    return v === MISSING || v === undefined ? null : v;
  }

  // ---- evaluating a formula cell ----------------------------------------------------------------------------------------
  evalEntry(e) {
    const { sheet, r, c, cell } = e;
    if (this.evaluating.has(cell)) return;
    this.evaluating.add(cell);
    let res;
    try {
      const cp = e.src === cell.f && e.comp ? e.comp : compile(cell.f);
      if (!cp.ast) res = new XlError('#NAME?', cp.error ? cp.error.message : 'Bad formula');
      else {
        const ctx = new Ctx(this, sheet, r, c, null);
        res = this.evalNode(cp.ast, ctx);
        if (res instanceof RangeRef) res = res.isCell ? this.cellValue(res.sheet, res.r1, res.c1) : this.toArray(res.rows * res.cols > 2000000 ? this.clamp(res) || res : res);
        else if (res === MISSING) res = null;
      }
    } catch (err) {
      if (err instanceof RangeError) res = E.CALC; else res = new XlError('#VALUE!', String(err && err.message || err));
    }
    this.evaluating.delete(cell);
    this.dirty.delete(cell);
    if (res instanceof XlArray) {
      if (res.rows * res.cols === 1) { this.clearSpill(e); this.setV(cell, e, res.data[0] === null ? 0 : res.data[0]); }
      else this.applySpill(e, res);
    } else {
      this.clearSpill(e);
      this.setV(cell, e, res === null || res === undefined ? 0 : res);
    }
  }
  setV(cell, e, v) { cell.v = v instanceof Lambda ? E.CALC : v; }

  clearSpill(e) {
    const cell = e.cell; if (!cell.spill) return;
    const { r2, c2 } = cell.spill; const ak = e.key;
    for (let r = e.r; r <= r2; r++) for (let c = e.c; c <= c2; c++) {
      if (r === e.r && c === e.c) continue;
      const k = r * MAXC + c, x = e.sheet.cells.get(k);
      if (x && x.of === ak) { if (x.s !== undefined) e.sheet.cells.set(k, { v: null, s: x.s }); else e.sheet.cells.delete(k); this.changed.push([e.sheet, r, c]); }
    }
    delete cell.spill; this.spillers.delete(e);
  }

  applySpill(e, arr) {
    const { sheet, r: r0, c: c0, cell } = e; const ak = e.key;
    const rows = arr.rows, cols = arr.cols;
    const old = cell.spill;
    if (r0 + rows > MAXR || c0 + cols > MAXC) { this.clearSpill(e); cell.v = E.SPILL; return; }
    // blocked?
    for (let r = r0; r < r0 + rows; r++) for (let c = c0; c < c0 + cols; c++) {
      if (r === r0 && c === c0) continue;
      const x = sheet.cells.get(r * MAXC + c);
      if (x && (x.f !== undefined || (x.v !== null && x.v !== undefined && x.of !== ak))) { this.clearSpill(e); cell.v = E.SPILL; return; }
    }
    // remove cells of the old spill outside the new region
    if (old) for (let r = r0; r <= old.r2; r++) for (let c = c0; c <= old.c2; c++) {
      if (r < r0 + rows && c < c0 + cols) continue;
      const k = r * MAXC + c, x = sheet.cells.get(k);
      if (x && x.of === ak) { if (x.s !== undefined) sheet.cells.set(k, { v: null, s: x.s }); else sheet.cells.delete(k); this.changed.push([sheet, r, c]); }
    }
    cell.v = arr.data[0] === null ? 0 : arr.data[0];
    for (let r = 0; r < rows; r++) for (let c = 0; c < cols; c++) {
      if (r === 0 && c === 0) continue;
      const k = (r0 + r) * MAXC + c0 + c, x = sheet.cells.get(k);
      const v = arr.data[r * cols + c];
      const nv = v === null ? 0 : v;
      if (!x || x.v !== nv || x.of !== ak) { const nc = { v: nv, of: ak }; if (x && x.s !== undefined) nc.s = x.s; sheet.cells.set(k, nc); this.changed.push([sheet, r0 + r, c0 + c]); }
    }
    cell.spill = { r2: r0 + rows - 1, c2: c0 + cols - 1 }; this.spillers.add(e);
    if (r0 + rows - 1 > sheet.ext.r) sheet.ext.r = r0 + rows - 1; if (c0 + cols - 1 > sheet.ext.c) sheet.ext.c = c0 + cols - 1;
  }

  // ---- recalculation -------------------------------------------------------------------------------------------------------
  // changed: array of [sheet, r, c] whose content was edited. Formulas among them are (re)registered first.
  update(changed) {
    for (const [sh, r, c] of changed) { const cell = sh.cells.get(r * MAXC + c); this.register(sh, r, c, cell && cell.f !== undefined && !cell.of ? cell : null); }
    this.recalc(changed);
  }

  recalc(sources, all = false) {
    this.changed = [];
    let round = 0, src = sources;
    let nodes;
    while (round++ < 12) {
      nodes = this.closure(src, all && round === 1);
      this.arrCache = new Map();
      this.circular = false;
      for (const e of nodes.order) this.dirty.add(e.cell);
      for (const e of nodes.cyc) { e.cell.v = E.CIRC; this.dirty.delete(e.cell); }
      for (const e of nodes.order) { if (this.dirty.has(e.cell)) this.evalEntry(e); }
      this.dirty.clear(); this.arrCache = null;
      if (!this.changed.length) break;
      src = this.changed; this.changed = [];
    }
    this.arrCache = null;
  }

  closure(sources, all) {
    const visited = new Set(), edges = new Map(), indeg = new Map();
    const queue = [];
    const add = e => { if (!visited.has(e)) { visited.add(e); queue.push(e); indeg.set(e, 0); } };
    if (all) for (const e of this.formulas.values()) add(e);
    for (const e of this.volatile) add(e);
    const edge = (u, v) => { let s = edges.get(u); if (!s) edges.set(u, s = new Set()); if (!s.has(v)) { s.add(v); indeg.set(v, (indeg.get(v) || 0) + 1); } };
    // A range read by many formulas is one node in the graph: its cells point at it and it points at the formulas.
    const gnodes = new Map();
    const gnode = g => { let n = gnodes.get(g); if (!n) { n = { group: g }; gnodes.set(g, n); add(n); } return n; };
    for (const [sh, r, c] of sources) {
      const own = this.formulas.get(this.addr(sh, r, c)); if (own) add(own);
      for (const sp of this.spillers) if (sp.sheet === sh && r >= sp.r && c >= sp.c && r <= sp.cell.spill.r2 && c <= sp.cell.spill.c2 && !(r === sp.r && c === sp.c)) add(sp);
      const p = this.pointDeps.get(lname(sh.name) + '!' + keyOf(r, c)); if (p) for (const d of p) add(d);
      if (sources.length <= 16) for (const g of this.groupsAt(sh, r, c)) gnode(g);
    }
    if (sources.length > 16) for (const g of this.groupsHit(sources)) gnode(g);
    if (this.nameDirty) { for (const e of this.nameUsers) add(e); this.nameDirty = false; }
    // BFS over dependents of each node (and of its spilled cells)
    const visit = (u, r, c) => {
      const p = this.pointDeps.get(lname(u.sheet.name) + '!' + keyOf(r, c));
      if (p) for (const d of p) { if (d === u) { edge(u, u); continue; } add(d); edge(u, d); }
      for (const g of this.groupsAt(u.sheet, r, c)) {
        if (g.entries.has(u)) { // a formula inside its own range is circular; the other readers still depend on it
          edge(u, u); for (const d of g.entries) if (d !== u) { add(d); edge(u, d); }
        } else { const n = gnode(g); edge(u, n); }
      }
    };
    for (let qi = 0; qi < queue.length; qi++) {
      const u = queue[qi];
      if (u.group) { for (const d of u.group.entries) { add(d); edge(u, d); } continue; }
      visit(u, u.r, u.c);
      if (u.cell.spill) { const sp = u.cell.spill; for (let r = u.r; r <= sp.r2; r++) for (let c = u.c; c <= sp.c2; c++) if (r !== u.r || c !== u.c) visit(u, r, c); }
    }
    // Kahn
    const order = [], ready = []; let done = 0;
    for (const e of visited) if (!indeg.get(e)) ready.push(e);
    const deg = new Map(indeg);
    for (let i = 0; i < ready.length; i++) {
      const u = ready[i]; done++; if (!u.group) order.push(u);
      const s = edges.get(u); if (!s) continue;
      for (const v of s) { const d = deg.get(v) - 1; deg.set(v, d); if (d === 0) ready.push(v); }
    }
    const cyc = []; if (done < visited.size) for (const e of visited) if (deg.get(e) > 0 && !e.group) cyc.push(e);
    return { order, cyc };
  }

  fullRecalc() {
    for (const e of [...this.formulas.values()]) { /* keep registrations */ void e; }
    this.recalc([], true);
  }

  // Rebuild all registrations from scratch (after sheet rename, names change, or a bulk load).
  rebuild() {
    this.arrCache = null; this.formulas.clear(); this.pointDeps.clear(); this.rangeDeps.clear(); this.volatile.clear(); this.nameUsers.clear(); this.spillers.clear();
    for (const sh of this.wb.sheets) for (const [k, cell] of sh.cells) { if (cell.f !== undefined && !cell.of) { const r = Math.floor(k / MAXC); this.register(sh, r, k - r * MAXC, cell); } }
  }
}

// ---- Operators --------------------------------------------------------------------------------------------------------------
const num2 = (a, b, f) => { const x = toNum(a); if (isErr(x)) return x; const y = toNum(b); if (isErr(y)) return y; const r = f(x, y); return typeof r === 'number' && !isFinite(r) ? E.NUM : r; };
const cmpOp = (a, b, t) => {
  if (isErr(a)) return a; if (isErr(b)) return b;
  const c = compareValues(a, b);
  switch (t) { case '=': return c === 0; case '<>': return c !== 0; case '<': return c < 0; case '>': return c > 0; case '<=': return c <= 0; default: return c >= 0; }
};
const BINOPS = {
  '+': (a, b) => num2(a, b, (x, y) => x + y),
  '-': (a, b) => num2(a, b, (x, y) => x - y),
  '*': (a, b) => num2(a, b, (x, y) => x * y),
  '/': (a, b) => num2(a, b, (x, y) => (y === 0 ? E.DIV0 : x / y)),
  '^': (a, b) => num2(a, b, (x, y) => (x === 0 && y === 0 ? E.NUM : x < 0 && y % 1 !== 0 ? E.NUM : Math.pow(x, y))),
  '&': (a, b) => { if (isErr(a)) return a; if (isErr(b)) return b; return toStr(a) + toStr(b); },
  '=': (a, b) => cmpOp(a, b, '='), '<>': (a, b) => cmpOp(a, b, '<>'), '<': (a, b) => cmpOp(a, b, '<'), '>': (a, b) => cmpOp(a, b, '>'), '<=': (a, b) => cmpOp(a, b, '<='), '>=': (a, b) => cmpOp(a, b, '>='),
};

export { Ctx, parseRange, rangeName, toBool };
