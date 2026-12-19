// Logical, lookup, reference, array and information functions.
import { def, N, S, B, optNum, collectValues, arr, isArr, makeCriteria, wildcardRegex, REG, E, XlArray, RangeRef, XlError, isErr, toNum, toStr, toBool, compareValues } from './fnutil.js';
import { Lambda, MISSING } from './calc.js';
import { parseRange, rangeName, colName, quoteSheet, MAXR, MAXC, errFromCode } from './values.js';
import { compile } from './parser.js';

const L = { lift: true };
const L_ERR = { lift: true, errOK: true };

// ---- logic ---------------------------------------------------------------------------------------------
function elementwise(ctx, vals, f) { // vals: array of scalar|XlArray|RangeRef; broadcast f over them
  const arrs = vals.map(v => (v instanceof XlArray || (v instanceof RangeRef && !v.isCell) ? arr(ctx, v) : null));
  if (!arrs.some(Boolean)) return null;
  const rows = Math.max(...arrs.map(a => (a ? a.rows : 1))), cols = Math.max(...arrs.map(a => (a ? a.cols : 1)));
  const out = new XlArray(rows, cols);
  for (let r = 0; r < rows; r++) for (let c = 0; c < cols; c++) {
    out.data[r * cols + c] = f(vals.map((v, i) => { const A = arrs[i]; if (!A) return v instanceof RangeRef ? ctx.calc.cellValue(v.sheet, v.r1, v.c1) : v; const rr = A.rows === 1 ? 0 : r, cc = A.cols === 1 ? 0 : c; return rr >= A.rows || cc >= A.cols ? E.NA : A.data[rr * A.cols + cc]; }));
  }
  return out;
}
def('IF', 2, 3, (nodes, ctx, ev) => {
  let cond = ev(nodes[0]);
  if (cond instanceof RangeRef && cond.isCell) cond = ctx.calc.cellValue(cond.sheet, cond.r1, cond.c1);
  if (cond instanceof XlArray || cond instanceof RangeRef) {
    const t = nodes[1] ? ev(nodes[1]) : true, f = nodes.length > 2 ? ev(nodes[2]) : false;
    return elementwise(ctx, [cond, t === MISSING ? 0 : t, f === MISSING ? 0 : f], ([c, a, b]) => { const x = toBool(c); if (isErr(x)) return x; const pick = x ? a : b; return pick === undefined ? 0 : pick; });
  }
  const c = toBool(cond === MISSING ? false : cond); if (isErr(c)) return c;
  if (c) { if (nodes[1].t === 'empty') return 0; const v = ev(nodes[1]); return v; }
  if (nodes.length < 3) return false;
  if (nodes[2].t === 'empty') return 0;
  return ev(nodes[2]);
}, { lazy: true });
def('IFS', 2, 254, (nodes, ctx, ev) => {
  for (let i = 0; i + 1 < nodes.length; i += 2) {
    let c = ev(nodes[i]); if (c instanceof RangeRef) c = ctx.calc.scalar(c, ctx);
    const b = toBool(c); if (isErr(b)) return b;
    if (b) return ev(nodes[i + 1]);
  }
  return E.NA;
}, { lazy: true });
def('IFERROR', 2, 2, (nodes, ctx, ev) => { let v = ev(nodes[0]); if (v instanceof RangeRef && v.isCell) v = ctx.calc.cellValue(v.sheet, v.r1, v.c1); if (v instanceof XlArray || v instanceof RangeRef) { const a = arr(ctx, v); if (!a.data.some(isErr)) return a; const alt = ev(nodes[1]); return elementwise(ctx, [a, alt], ([x, y]) => (isErr(x) ? y : x)); } return isErr(v) ? ev(nodes[1]) : v; }, { lazy: true });
def('IFNA', 2, 2, (nodes, ctx, ev) => { let v = ev(nodes[0]); if (v instanceof RangeRef && v.isCell) v = ctx.calc.cellValue(v.sheet, v.r1, v.c1); return isErr(v) && v.code === '#N/A' ? ev(nodes[1]) : v; }, { lazy: true });
def('SWITCH', 3, 254, (nodes, ctx, ev) => {
  let v = ctx.calc.scalar(ev(nodes[0]), ctx); if (isErr(v)) return v;
  const n = nodes.length; const hasDef = (n - 1) % 2 === 1;
  for (let i = 1; i + 1 < n; i += 2) { const c = ctx.calc.scalar(ev(nodes[i]), ctx); if (compareValues(v, c) === 0 && typeof v === typeof c) return ev(nodes[i + 1]); }
  return hasDef ? ev(nodes[n - 1]) : E.NA;
}, { lazy: true });
def('CHOOSE', 2, 255, (nodes, ctx, ev) => { const i = toNum(ctx.calc.scalar(ev(nodes[0]), ctx)); if (isErr(i)) return i; const k = Math.trunc(i); if (k < 1 || k >= nodes.length) return E.VALUE; return ev(nodes[k]); }, { lazy: true });
const bools = (a, ctx) => { const out = []; for (const x of a) { if (x === undefined) continue; if (x instanceof RangeRef || x instanceof XlArray) { for (const v of collectValues(ctx, [x], { skipBlank: true })) { if (isErr(v)) return v; if (typeof v === 'boolean') out.push(v); else if (typeof v === 'number') out.push(v !== 0); } } else { if (isErr(x)) return x; const b = toBool(x); if (isErr(b)) return b; out.push(b); } } return out.length ? out : E.VALUE; };
def('AND', 1, 255, (a, ctx) => { const b = bools(a, ctx); return isErr(b) ? b : b.every(Boolean); });
def('OR', 1, 255, (a, ctx) => { const b = bools(a, ctx); return isErr(b) ? b : b.some(Boolean); });
def('XOR', 1, 255, (a, ctx) => { const b = bools(a, ctx); return isErr(b) ? b : b.filter(Boolean).length % 2 === 1; });
def('NOT', 1, 1, ([v]) => { const b = toBool(v === undefined ? false : v); return isErr(b) ? b : !b; }, L);
def('TRUE', 0, 0, () => true); def('FALSE', 0, 0, () => false);

// LET / LAMBDA and friends
def('LET', 3, 253, (nodes, ctx, ev) => {
  if (nodes.length % 2 === 0) return E.VALUE;
  const vars = new Map(); const scope = { vars, parent: ctx.scope };
  const cx = ctx.child(scope);
  for (let i = 0; i + 1 < nodes.length; i += 2) {
    if (nodes[i].t !== 'name') return E.NAME;
    vars.set(nodes[i].v.toUpperCase(), ctx.calc.evalNode(nodes[i + 1], cx));
  }
  return ctx.calc.evalNode(nodes[nodes.length - 1], cx);
}, { lazy: true });
def('LAMBDA', 1, 254, (nodes, ctx) => { const params = nodes.slice(0, -1).map(n => (n.t === 'name' ? n.v.toUpperCase() : null)); if (params.includes(null)) return E.NAME; return new Lambda(params, nodes[nodes.length - 1], ctx.scope); }, { lazy: true });
const fnArg = (v, ctx) => (v instanceof Lambda ? v : null);
def('MAP', 2, 9, (a, ctx) => { const f = a[a.length - 1]; if (!(f instanceof Lambda)) return E.VALUE; const arrs = a.slice(0, -1).map(x => arr(ctx, x)); const rows = arrs[0].rows, cols = arrs[0].cols; const out = new XlArray(rows, cols); for (let i = 0; i < rows * cols; i++) { const v = ctx.calc.callLambda(f, arrs.map(A => A.data[i]), ctx); out.data[i] = v instanceof RangeRef ? ctx.calc.scalar(v, ctx) : v instanceof XlArray ? v.data[0] : v; } return out; });
def('REDUCE', 3, 3, ([init, x, f], ctx) => { if (!(f instanceof Lambda)) return E.VALUE; let acc = init; for (const v of arr(ctx, x).data) acc = ctx.calc.callLambda(f, [acc, v], ctx); return acc; });
def('SCAN', 3, 3, ([init, x, f], ctx) => { if (!(f instanceof Lambda)) return E.VALUE; const A = arr(ctx, x); const out = new XlArray(A.rows, A.cols); let acc = init; for (let i = 0; i < A.data.length; i++) { acc = ctx.calc.callLambda(f, [acc, A.data[i]], ctx); out.data[i] = acc; } return out; });
def('BYROW', 2, 2, ([x, f], ctx) => { if (!(f instanceof Lambda)) return E.VALUE; const A = arr(ctx, x); const out = new XlArray(A.rows, 1); for (let r = 0; r < A.rows; r++) { const row = new XlArray(1, A.cols, A.data.slice(r * A.cols, (r + 1) * A.cols)); const v = ctx.calc.callLambda(f, [row], ctx); out.data[r] = v instanceof XlArray ? v.data[0] : v; } return out; });
def('BYCOL', 2, 2, ([x, f], ctx) => { if (!(f instanceof Lambda)) return E.VALUE; const A = arr(ctx, x); const out = new XlArray(1, A.cols); for (let c = 0; c < A.cols; c++) { const col = new XlArray(A.rows, 1); for (let r = 0; r < A.rows; r++) col.data[r] = A.get(r, c); const v = ctx.calc.callLambda(f, [col], ctx); out.data[c] = v instanceof XlArray ? v.data[0] : v; } return out; });
def('MAKEARRAY', 3, 3, ([r, c, f], ctx) => { r = N(r); c = N(c); if (isErr(r) || isErr(c) || !(f instanceof Lambda)) return E.VALUE; const out = new XlArray(r, c); for (let i = 0; i < r; i++) for (let j = 0; j < c; j++) { const v = ctx.calc.callLambda(f, [i + 1, j + 1], ctx); out.set(i, j, v instanceof XlArray ? v.data[0] : v); } return out; });

// ---- information ---------------------------------------------------------------------------------------------
def('ISBLANK', 1, 1, ([v]) => v === null || v === undefined, L_ERR);
def('ISNUMBER', 1, 1, ([v]) => typeof v === 'number', L_ERR);
def('ISTEXT', 1, 1, ([v]) => typeof v === 'string', L_ERR);
def('ISNONTEXT', 1, 1, ([v]) => typeof v !== 'string', L_ERR);
def('ISLOGICAL', 1, 1, ([v]) => typeof v === 'boolean', L_ERR);
def('ISERROR', 1, 1, ([v]) => isErr(v), L_ERR);
def('ISERR', 1, 1, ([v]) => isErr(v) && v.code !== '#N/A', L_ERR);
def('ISNA', 1, 1, ([v]) => isErr(v) && v.code === '#N/A', L_ERR);
def('ISEVEN', 1, 1, ([v]) => { const n = N(v); return isErr(n) ? n : Math.floor(Math.abs(n)) % 2 === 0; }, L);
def('ISODD', 1, 1, ([v]) => { const n = N(v); return isErr(n) ? n : Math.floor(Math.abs(n)) % 2 === 1; }, L);
def('ISREF', 1, 1, ([v]) => v instanceof RangeRef);
def('ISFORMULA', 1, 1, ([v]) => { if (!(v instanceof RangeRef)) return E.VALUE; const c = v.sheet.getCell(v.r1, v.c1); return !!(c && c.f !== undefined); });
def('FORMULATEXT', 1, 1, ([v]) => { if (!(v instanceof RangeRef)) return E.NA; const c = v.sheet.getCell(v.r1, v.c1); return c && c.f !== undefined ? '=' + c.f : E.NA; });
def('N', 1, 1, ([v]) => (typeof v === 'number' ? v : typeof v === 'boolean' ? (v ? 1 : 0) : isErr(v) ? v : 0), L_ERR);
def('NA', 0, 0, () => E.NA);
def('TYPE', 1, 1, ([v]) => (typeof v === 'number' ? 1 : typeof v === 'string' ? 2 : typeof v === 'boolean' ? 4 : isErr(v) ? 16 : 1), L_ERR);
def('ERROR.TYPE', 1, 1, ([v]) => { if (!isErr(v)) return E.NA; const m = { '#NULL!': 1, '#DIV/0!': 2, '#VALUE!': 3, '#REF!': 4, '#NAME?': 5, '#NUM!': 6, '#N/A': 7, '#SPILL!': 9, '#CALC!': 14 }; return m[v.code] || E.NA; }, L_ERR);
def('SHEET', 0, 1, ([v], ctx) => { if (v instanceof RangeRef) return ctx.wb.indexOf(v.sheet) + 1; if (typeof v === 'string') { const s = ctx.wb.sheetByName(v); return s ? ctx.wb.indexOf(s) + 1 : E.NA; } return ctx.wb.indexOf(ctx.sheet) + 1; });
def('SHEETS', 0, 1, (a, ctx) => ctx.wb.sheets.length);
def('HYPERLINK', 1, 2, ([u, n]) => (n === undefined ? S(u) : n), L);
def('CELL', 1, 2, ([t, ref], ctx) => { const k = S(t).toLowerCase(); const r = ref instanceof RangeRef ? ref : new RangeRef(ctx.sheet, ctx.r, ctx.c, ctx.r, ctx.c); if (k === 'row') return r.r1 + 1; if (k === 'col') return r.c1 + 1; if (k === 'address') return '$' + colName(r.c1) + '$' + (r.r1 + 1); if (k === 'contents') return ctx.calc.cellValue(r.sheet, r.r1, r.c1); if (k === 'type') { const v = ctx.calc.cellValue(r.sheet, r.r1, r.c1); return v === null ? 'b' : typeof v === 'string' ? 'l' : 'v'; } if (k === 'filename') return ctx.sheet.name; return E.VALUE; });
def('INFO', 1, 1, ([t]) => { const k = S(t).toLowerCase(); return k === 'system' ? 'pcdos' : k === 'osversion' ? 'Warraq' : k === 'recalc' ? 'Automatic' : E.VALUE; });

// ---- references --------------------------------------------------------------------------------------------------
def('ROW', 0, 1, ([v], ctx) => { if (v === undefined) return ctx.r + 1; if (!(v instanceof RangeRef)) return E.VALUE; if (v.rows === 1) return v.r1 + 1; const a = new XlArray(v.rows, 1); for (let i = 0; i < v.rows; i++) a.data[i] = v.r1 + i + 1; return a; });
def('COLUMN', 0, 1, ([v], ctx) => { if (v === undefined) return ctx.c + 1; if (!(v instanceof RangeRef)) return E.VALUE; if (v.cols === 1) return v.c1 + 1; const a = new XlArray(1, v.cols); for (let i = 0; i < v.cols; i++) a.data[i] = v.c1 + i + 1; return a; });
def('ROWS', 1, 1, ([v]) => (v instanceof RangeRef || v instanceof XlArray ? v.rows : 1));
def('COLUMNS', 1, 1, ([v]) => (v instanceof RangeRef || v instanceof XlArray ? v.cols : 1));
def('ADDRESS', 2, 5, ([r, c, abs, a1, sh]) => { r = N(r); c = N(c); if (isErr(r)) return r; if (isErr(c)) return c; const m = abs === undefined ? 1 : N(abs); if (r < 1 || c < 1) return E.VALUE; let s = (m === 1 || m === 3 ? '$' : '') + colName(c - 1) + (m === 1 || m === 2 ? '$' : '') + r; if (sh !== undefined) s = quoteSheet(S(sh)) + '!' + s; return s; }, L);
def('AREAS', 1, 1, () => 1);
def('INDIRECT', 1, 2, ([t], ctx) => {
  let s = S(t).trim(); if (!s) return E.REF;
  let sheet = ctx.sheet;
  const m = /^(?:('(?:[^']|'')+'|[^!]+)!)(.*)$/.exec(s);
  if (m) { const nm = m[1].startsWith("'") ? m[1].slice(1, -1).replace(/''/g, "'") : m[1]; sheet = ctx.wb.sheetByName(nm); if (!sheet) return E.REF; s = m[2]; }
  const g = parseRange(s);
  if (g) return new RangeRef(sheet, g.r1, g.c1, g.r2, g.c2);
  const def = ctx.calc.lookupName(s, sheet); if (def) return ctx.calc.evalName({ v: s }, ctx);
  return E.REF;
}, L);
def('OFFSET', 3, 5, ([ref, dr, dc, h, w], ctx) => {
  if (!(ref instanceof RangeRef)) return E.VALUE;
  dr = N(dr); dc = N(dc); if (isErr(dr)) return dr; if (isErr(dc)) return dc;
  const hh = h === undefined ? ref.rows : N(h), ww = w === undefined ? ref.cols : N(w);
  if (isErr(hh) || isErr(ww) || hh < 1 || ww < 1) return E.REF;
  const r1 = ref.r1 + Math.trunc(dr), c1 = ref.c1 + Math.trunc(dc);
  if (r1 < 0 || c1 < 0 || r1 + hh > MAXR || c1 + ww > MAXC) return E.REF;
  return new RangeRef(ref.sheet, r1, c1, r1 + hh - 1, c1 + ww - 1);
});
def('INDEX', 2, 4, ([a, r, c], ctx) => {
  r = r === undefined ? 0 : N(r); c = c === undefined ? 0 : N(c); if (isErr(r)) return r; if (isErr(c)) return c; r = Math.trunc(r); c = Math.trunc(c);
  if (a instanceof RangeRef) {
    if (a.rows === 1 && c === 0 && r > 0 && a.cols > 1) { c = r; r = 0; if (c > a.cols) return E.REF; return new RangeRef(a.sheet, a.r1, a.c1 + c - 1, a.r2, a.c1 + c - 1); }
    if (r < 0 || c < 0 || r > a.rows || c > a.cols) return E.REF;
    const r1 = r === 0 ? a.r1 : a.r1 + r - 1, r2 = r === 0 ? a.r2 : r1, c1 = c === 0 ? a.c1 : a.c1 + c - 1, c2 = c === 0 ? a.c2 : c1;
    return new RangeRef(a.sheet, r1, c1, r2, c2);
  }
  const A = arr(ctx, a);
  if (A.rows === 1 && c === 0 && r > 0) { c = r; r = 0; }
  if (r < 0 || c < 0 || r > A.rows || c > A.cols) return E.REF;
  if (r && c) return A.get(r - 1, c - 1);
  if (r) { const o = new XlArray(1, A.cols); for (let j = 0; j < A.cols; j++) o.data[j] = A.get(r - 1, j); return o; }
  if (c) { const o = new XlArray(A.rows, 1); for (let i = 0; i < A.rows; i++) o.data[i] = A.get(i, c - 1); return o; }
  return A;
});

// ---- matching -------------------------------------------------------------------------------------------------------------
const looseEq = (a, b) => { if (typeof a === 'string' && typeof b === 'string') return a.toLowerCase() === b.toLowerCase(); return a === b; };
// Exact lookups in a long list use a hash of the list (built once per array) instead of scanning it every time.
const hashCache = new WeakMap();
const hkey = x => (typeof x === 'string' ? 's' + x.toLowerCase() : typeof x === 'number' ? (x === x ? 'n' + x : undefined) : typeof x === 'boolean' ? 'b' + x : x === null ? 'z' : undefined);
function hashIndex(list, backward) {
  let h = hashCache.get(list); if (!h) hashCache.set(list, h = { n: 0 });
  const slot = backward ? 'b' : 'f'; if (h[slot]) return h[slot];
  if (++h.n < 2) return null; // a list asked about once is cheaper to scan than to index
  const m = new Map(), n = list.length;
  for (let k = 0; k < n; k++) { const i = backward ? n - 1 - k : k; const key = hkey(list[i]); if (key !== undefined && !m.has(key)) m.set(key, i); }
  return (h[slot] = m);
}
function findIn(list, v, mode, searchMode = 1) {
  if (mode === 0 && list.length > 64) { const key = hkey(v); if (key !== undefined) { const m = hashIndex(list, searchMode < 0); if (m) { const i = m.get(key); return i === undefined ? -1 : i; } } }
  // mode: 0 exact, -1 exact or next smaller, 1 exact or next larger, 2 wildcard
  const n = list.length; const idx = searchMode >= 0 ? i => i : i => n - 1 - i;
  if (mode === 0 || mode === 2) {
    const re = mode === 2 && typeof v === 'string' ? wildcardRegex(v) : null;
    for (let k = 0; k < n; k++) { const i = idx(k), x = list[i]; if (re ? typeof x === 'string' && re.test(x) : looseEq(x, v)) return i; }
    return -1;
  }
  let best = -1;
  for (let i = 0; i < n; i++) {
    const x = list[i]; if (x === null || typeof x !== typeof v) continue;
    const c = compareValues(x, v);
    if (c === 0) return i;
    if (mode === -1 && c < 0 && (best < 0 || compareValues(x, list[best]) > 0)) best = i;
    if (mode === 1 && c > 0 && (best < 0 || compareValues(x, list[best]) < 0)) best = i;
  }
  return best;
}
// approximate match on sorted data (binary search semantic: last value <= v)
function approxSorted(list, v) {
  let lo = 0, hi = list.length - 1, res = -1;
  while (lo <= hi) { const m = (lo + hi) >> 1; const x = list[m]; if (x === null || typeof x !== typeof v) { // skip mismatched types by scanning linearly
      let found = -1; for (let i = list.length - 1; i >= 0; i--) { const y = list[i]; if (y !== null && typeof y === typeof v && compareValues(y, v) <= 0) { found = i; break; } } return found; }
    if (compareValues(x, v) <= 0) { res = m; lo = m + 1; } else hi = m - 1; }
  return res;
}
const vecOf = (ctx, x) => { if (x instanceof RangeRef) { const g = ctx.calc.clamp(x) || new RangeRef(x.sheet, x.r1, x.c1, x.r1, x.c1); return arr(ctx, g); } return arr(ctx, x); };
def('MATCH', 2, 3, ([v, a, t], ctx) => {
  if (isErr(v)) return v; const A = vecOf(ctx, a); if (A.rows > 1 && A.cols > 1) return E.NA;
  t = t === undefined ? 1 : N(t); if (isErr(t)) return t;
  const list = A.data; let i;
  if (t === 0) i = findIn(list, v, typeof v === 'string' && /[*?~]/.test(v) ? 2 : 0);
  else if (t > 0) i = approxSorted(list, v);
  else i = findIn(list, v, 1);
  return i < 0 ? E.NA : i + 1;
}, { lift: [0], errOK: true });
def('XMATCH', 2, 4, ([v, a, mm, sm], ctx) => { const A = vecOf(ctx, a); mm = mm === undefined ? 0 : N(mm); sm = sm === undefined ? 1 : N(sm); const i = findIn(A.data, v, mm, sm); return i < 0 ? E.NA : i + 1; }, { lift: [0] });
def('VLOOKUP', 3, 4, ([v, t, ci, ap], ctx) => {
  if (!(t instanceof RangeRef) && !(t instanceof XlArray)) return E.VALUE;
  ci = N(ci); if (isErr(ci)) return ci; ci = Math.trunc(ci);
  const T = t instanceof RangeRef ? new RangeRef(t.sheet, t.r1, t.c1, Math.min(t.r2, Math.max(t.sheet.extent().r, t.r1)), t.c2) : t;
  const cols = T.cols; if (ci < 1 || ci > cols) return E.REF;
  const A = arr(ctx, T);
  const keys = []; for (let r = 0; r < A.rows; r++) keys.push(A.get(r, 0));
  const approx = ap === undefined ? true : toBool(ap);
  let i; if (approx === false || approx === 0) i = findIn(keys, v, typeof v === 'string' && /[*?~]/.test(v) ? 2 : 0); else i = approxSorted(keys, v);
  if (i < 0) return E.NA;
  return A.get(i, ci - 1);
}, { lift: [0, 2, 3] });
def('HLOOKUP', 3, 4, ([v, t, ri, ap], ctx) => {
  if (!(t instanceof RangeRef) && !(t instanceof XlArray)) return E.VALUE;
  ri = N(ri); if (isErr(ri)) return ri; ri = Math.trunc(ri);
  const A = arr(ctx, t.sheet ? new RangeRef(t.sheet, t.r1, t.c1, t.r2, Math.min(t.c2, Math.max(t.sheet.extent().c, t.c1))) : t);
  if (ri < 1 || ri > A.rows) return E.REF;
  const keys = []; for (let c = 0; c < A.cols; c++) keys.push(A.get(0, c));
  const approx = ap === undefined ? true : toBool(ap);
  let i; if (approx === false || approx === 0) i = findIn(keys, v, typeof v === 'string' && /[*?~]/.test(v) ? 2 : 0); else i = approxSorted(keys, v);
  return i < 0 ? E.NA : A.get(ri - 1, i);
}, { lift: [0, 2, 3] });
def('LOOKUP', 2, 3, ([v, lv, rv], ctx) => {
  const A = vecOf(ctx, lv); const R = rv === undefined ? A : vecOf(ctx, rv);
  const i = approxSorted(A.data, v); if (i < 0) return E.NA; return R.data[i] === undefined ? E.NA : R.data[i];
}, { lift: [0] });
def('XLOOKUP', 3, 6, ([v, lk, rt, nf, mm, sm], ctx) => {
  const A = vecOf(ctx, lk); mm = mm === undefined ? 0 : N(mm); sm = sm === undefined ? 1 : N(sm);
  if (A.rows > 1 && A.cols > 1) return E.VALUE;
  let i;
  if (sm === 2 || sm === -2) { // binary search modes: fall back to linear
    i = findIn(A.data, v, mm === 0 ? 0 : mm, sm > 0 ? 1 : -1);
  } else i = findIn(A.data, v, mm, sm);
  if (i < 0) return nf === undefined ? E.NA : nf;
  // Read only the matched row or column of a return range: a whole-column return range is a million cells.
  if (rt instanceof RangeRef) {
    const lh = lk instanceof RangeRef ? lk.rows : A.rows, lw = lk instanceof RangeRef ? lk.cols : A.cols;
    if (lw === 1 && rt.rows === lh) { const one = ctx.calc.toArray(new RangeRef(rt.sheet, rt.r1 + i, rt.c1, rt.r1 + i, rt.c2)); return one.cols === 1 ? one.data[0] : one; }
    if (lh === 1 && rt.cols === lw) { const one = ctx.calc.toArray(new RangeRef(rt.sheet, rt.r1, rt.c1 + i, rt.r2, rt.c1 + i)); return one.rows === 1 ? one.data[0] : one; }
    return E.VALUE;
  }
  const R = arr(ctx, rt);
  if (A.cols === 1 && A.rows >= 1 && R.rows === A.rows) { const o = new XlArray(1, R.cols); for (let j = 0; j < R.cols; j++) o.data[j] = R.get(i, j); return o.cols === 1 ? o.data[0] : o; }
  if (A.rows === 1 && R.cols === A.cols) { const o = new XlArray(R.rows, 1); for (let j = 0; j < R.rows; j++) o.data[j] = R.get(j, i); return o.rows === 1 ? o.data[0] : o; }
  return E.VALUE;
}, { lift: [0] });

// ---- array shaping ---------------------------------------------------------------------------------------------------------
def('TRANSPOSE', 1, 1, ([x], ctx) => { const A = arr(ctx, x); const o = new XlArray(A.cols, A.rows); for (let i = 0; i < A.rows; i++) for (let j = 0; j < A.cols; j++) o.set(j, i, A.get(i, j)); return o; });
const keyOfRow = (A, r, byCol) => { const n = byCol ? A.rows : A.cols; const p = []; for (let j = 0; j < n; j++) { const v = byCol ? A.get(j, r) : A.get(r, j); p.push(typeof v === 'string' ? v.toLowerCase() : String(v)); } return p.join('\u0001'); };
def('UNIQUE', 1, 3, ([x, byCol, once], ctx) => {
  const A = arr(ctx, x); const bc = byCol === undefined ? false : B(byCol), ex = once === undefined ? false : B(once);
  const n = bc ? A.cols : A.rows; const seen = new Map(); const order = [];
  for (let i = 0; i < n; i++) { const k = keyOfRow(A, i, bc); if (!seen.has(k)) { seen.set(k, { i, c: 1 }); order.push(k); } else seen.get(k).c++; }
  const keep = order.map(k => seen.get(k)).filter(e => !ex || e.c === 1).map(e => e.i);
  if (!keep.length) return E.CALC;
  const o = bc ? new XlArray(A.rows, keep.length) : new XlArray(keep.length, A.cols);
  keep.forEach((src, d) => { if (bc) for (let r = 0; r < A.rows; r++) o.set(r, d, A.get(r, src)); else for (let c = 0; c < A.cols; c++) o.set(d, c, A.get(src, c)); });
  return o;
});
def('SORT', 1, 4, ([x, idx, ord, byCol], ctx) => {
  const A = arr(ctx, x); const bc = byCol === undefined ? false : B(byCol);
  const specs = [];
  const idxs = idx === undefined ? [1] : arr(ctx, idx).data.map(N); const ords = ord === undefined ? [1] : arr(ctx, ord).data.map(N);
  idxs.forEach((k, i) => specs.push([k - 1, (ords[i] ?? ords[0]) === -1 ? -1 : 1]));
  const n = bc ? A.cols : A.rows; const order = Array.from({ length: n }, (_, i) => i);
  const get = (i, k) => (bc ? A.get(k, i) : A.get(i, k));
  for (const [k] of specs) if (isErr(k) || k < 0 || k >= (bc ? A.rows : A.cols)) return E.VALUE;
  order.sort((p, q) => { for (const [k, d] of specs) { const c = compareValues(get(p, k), get(q, k)); if (c) return c * d; } return p - q; });
  const o = new XlArray(A.rows, A.cols);
  order.forEach((src, d) => { if (bc) for (let r = 0; r < A.rows; r++) o.set(r, d, A.get(r, src)); else for (let c = 0; c < A.cols; c++) o.set(d, c, A.get(src, c)); });
  return o;
});
def('SORTBY', 2, 255, (a, ctx) => {
  const A = arr(ctx, a[0]); const keys = []; for (let i = 1; i < a.length; i += 2) { const K = arr(ctx, a[i]); const d = a[i + 1] === undefined ? 1 : N(a[i + 1]); if (K.data.length !== A.rows) return E.VALUE; keys.push([K.data, d === -1 ? -1 : 1]); }
  const order = Array.from({ length: A.rows }, (_, i) => i);
  order.sort((p, q) => { for (const [k, d] of keys) { const c = compareValues(k[p], k[q]); if (c) return c * d; } return p - q; });
  const o = new XlArray(A.rows, A.cols); order.forEach((src, d) => { for (let c = 0; c < A.cols; c++) o.set(d, c, A.get(src, c)); }); return o;
});
def('FILTER', 2, 3, ([x, inc, ifE], ctx) => {
  const A = arr(ctx, x), I = arr(ctx, inc);
  const byRow = I.cols === 1 && I.rows === A.rows || (I.rows === A.rows && I.cols !== A.cols); const byCol = !byRow && I.rows === 1 && I.cols === A.cols;
  if (!byRow && !byCol) return E.VALUE;
  const keep = []; for (let i = 0; i < I.data.length; i++) { const b = toBool(I.data[i]); if (isErr(b)) return b; if (b) keep.push(i); }
  if (!keep.length) return ifE === undefined ? E.CALC : ifE;
  const o = byRow ? new XlArray(keep.length, A.cols) : new XlArray(A.rows, keep.length);
  keep.forEach((src, d) => { if (byRow) for (let c = 0; c < A.cols; c++) o.set(d, c, A.get(src, c)); else for (let r = 0; r < A.rows; r++) o.set(r, d, A.get(r, src)); });
  return o;
});
def('TAKE', 2, 3, ([x, r, c], ctx) => { const A = arr(ctx, x); r = r === undefined ? A.rows : N(r); c = c === undefined ? A.cols : N(c); if (isErr(r) || isErr(c)) return E.VALUE; const rr = Math.min(Math.abs(r), A.rows), cc = Math.min(Math.abs(c), A.cols); if (!rr || !cc) return E.CALC; const r0 = r < 0 ? A.rows - rr : 0, c0 = c < 0 ? A.cols - cc : 0; const o = new XlArray(rr, cc); for (let i = 0; i < rr; i++) for (let j = 0; j < cc; j++) o.set(i, j, A.get(r0 + i, c0 + j)); return o; });
def('DROP', 2, 3, ([x, r, c], ctx) => { const A = arr(ctx, x); r = r === undefined ? 0 : N(r); c = c === undefined ? 0 : N(c); const rs = r < 0 ? 0 : r, re = r < 0 ? A.rows + r : A.rows, cs = c < 0 ? 0 : c, ce = c < 0 ? A.cols + c : A.cols; if (re - rs <= 0 || ce - cs <= 0) return E.CALC; const o = new XlArray(re - rs, ce - cs); for (let i = rs; i < re; i++) for (let j = cs; j < ce; j++) o.set(i - rs, j - cs, A.get(i, j)); return o; });
def('VSTACK', 1, 254, (a, ctx) => { const As = a.map(x => arr(ctx, x)); const cols = Math.max(...As.map(A => A.cols)); const rows = As.reduce((s, A) => s + A.rows, 0); const o = new XlArray(rows, cols); let r0 = 0; for (const A of As) { for (let i = 0; i < A.rows; i++) for (let j = 0; j < cols; j++) o.set(r0 + i, j, j < A.cols ? A.get(i, j) : E.NA); r0 += A.rows; } return o; });
def('HSTACK', 1, 254, (a, ctx) => { const As = a.map(x => arr(ctx, x)); const rows = Math.max(...As.map(A => A.rows)); const cols = As.reduce((s, A) => s + A.cols, 0); const o = new XlArray(rows, cols); let c0 = 0; for (const A of As) { for (let i = 0; i < rows; i++) for (let j = 0; j < A.cols; j++) o.set(i, c0 + j, i < A.rows ? A.get(i, j) : E.NA); c0 += A.cols; } return o; });
def('TOCOL', 1, 3, ([x, ign, scan], ctx) => { const A = arr(ctx, x); const ig = ign === undefined ? 0 : N(ign); let v = []; if (scan && B(scan)) { for (let c = 0; c < A.cols; c++) for (let r = 0; r < A.rows; r++) v.push(A.get(r, c)); } else v = A.data.slice(); if (ig === 1 || ig === 3) v = v.filter(x => x !== null); if (ig === 2 || ig === 3) v = v.filter(x => !isErr(x)); return new XlArray(v.length, 1, v); });
def('TOROW', 1, 3, ([x, ign, scan], ctx) => { const A = arr(ctx, x); const ig = ign === undefined ? 0 : N(ign); let v = []; if (scan && B(scan)) { for (let c = 0; c < A.cols; c++) for (let r = 0; r < A.rows; r++) v.push(A.get(r, c)); } else v = A.data.slice(); if (ig === 1 || ig === 3) v = v.filter(x => x !== null); if (ig === 2 || ig === 3) v = v.filter(x => !isErr(x)); return new XlArray(1, v.length, v); });
def('FLATTEN', 1, 255, (a, ctx) => { const v = []; for (const x of a) v.push(...arr(ctx, x).data.filter(y => y !== null)); return new XlArray(v.length, 1, v); });
def('CHOOSECOLS', 2, 255, ([x, ...cs], ctx) => { const A = arr(ctx, x); const idx = cs.flatMap(c => arr(ctx, c).data.map(N)); if (idx.some(i => isErr(i) || i === 0 || Math.abs(i) > A.cols)) return E.VALUE; const o = new XlArray(A.rows, idx.length); idx.forEach((k, d) => { const s = k > 0 ? k - 1 : A.cols + k; for (let r = 0; r < A.rows; r++) o.set(r, d, A.get(r, s)); }); return o; });
def('CHOOSEROWS', 2, 255, ([x, ...rs], ctx) => { const A = arr(ctx, x); const idx = rs.flatMap(c => arr(ctx, c).data.map(N)); if (idx.some(i => isErr(i) || i === 0 || Math.abs(i) > A.rows)) return E.VALUE; const o = new XlArray(idx.length, A.cols); idx.forEach((k, d) => { const s = k > 0 ? k - 1 : A.rows + k; for (let c = 0; c < A.cols; c++) o.set(d, c, A.get(s, c)); }); return o; });
def('EXPAND', 2, 4, ([x, r, c, pad], ctx) => { const A = arr(ctx, x); r = r === undefined ? A.rows : N(r); c = c === undefined ? A.cols : N(c); if (r < A.rows || c < A.cols) return E.VALUE; const o = new XlArray(r, c); for (let i = 0; i < r; i++) for (let j = 0; j < c; j++) o.set(i, j, i < A.rows && j < A.cols ? A.get(i, j) : (pad === undefined ? E.NA : pad)); return o; });
def('WRAPROWS', 2, 3, ([x, n, pad], ctx) => { const v = arr(ctx, x).data; n = N(n); if (isErr(n) || n < 1) return E.VALUE; const rows = Math.ceil(v.length / n); const o = new XlArray(rows, n); for (let i = 0; i < rows * n; i++) o.data[i] = i < v.length ? v[i] : (pad === undefined ? E.NA : pad); return o; });
def('WRAPCOLS', 2, 3, ([x, n, pad], ctx) => { const v = arr(ctx, x).data; n = N(n); if (isErr(n) || n < 1) return E.VALUE; const cols = Math.ceil(v.length / n); const o = new XlArray(n, cols); for (let i = 0; i < n * cols; i++) { const r = i % n, c = Math.floor(i / n); o.set(r, c, i < v.length ? v[i] : (pad === undefined ? E.NA : pad)); } return o; });
