// Function registry and helpers shared by the function libraries.
import { E, XlError, XlArray, RangeRef, isErr, toNum, toStr, toBool, compareValues, parseNumber, parseDateText } from './values.js';

export const REG = new Map();

// def('NAME' | ['NAME','ALIAS'], min, max, fn(args, ctx), opts)
//   opts.lift: true | [argIndexes]  -> scalar parameters: arrays/ranges broadcast into array results
//   opts.errOK: lifted arguments may be errors (IFERROR, ISERROR ...)
//   opts.lazy:  fn(argNodes, ctx, ev) evaluates arguments itself (IF, IFS, CHOOSE ...)
export function def(names, min, max, fn, opts = {}) {
  for (const n of [].concat(names)) REG.set(n, { name: n, min, max, fn, ...opts });
}

export const MISSING_ARG = undefined;
export const isMissing = v => v === undefined;

// Scalar argument coercions that return an XlError instead of throwing.
export const N = v => (v === undefined ? 0 : toNum(v));
export const S = v => (v === undefined ? '' : isErr(v) ? v : toStr(v));
export const B = v => (v === undefined ? false : toBool(v));
export const optNum = (v, d) => (v === undefined || v === null ? d : toNum(v));
export const firstErr = (...vs) => { for (const v of vs) if (isErr(v)) return v; return null; };

// Gather numbers from a mixed argument list the way SUM/AVERAGE/MIN/MAX do.
//   Cell values inside ranges/arrays: only numbers count (text, booleans, blanks skipped).
//   Direct arguments: numbers, numeric text and booleans are converted; other text is #VALUE!.
// opts.all: "A" variants (text in ranges = 0, TRUE = 1).
export function collectNumbers(ctx, args, opts = {}) {
  const out = [];
  for (const a of args) {
    if (a === undefined) continue;
    if (a instanceof RangeRef) {
      let err = null;
      ctx.calc.eachCell(a, v => {
        if (err) return;
        if (typeof v === 'number') out.push(v);
        else if (isErr(v)) err = v;
        else if (opts.all) out.push(typeof v === 'boolean' ? (v ? 1 : 0) : typeof v === 'string' ? 0 : 0);
      });
      if (err) return err;
    } else if (a instanceof XlArray) {
      for (const v of a.data) { if (typeof v === 'number') out.push(v); else if (isErr(v)) return v; else if (opts.all && v !== null) out.push(typeof v === 'boolean' ? (v ? 1 : 0) : 0); }
    } else {
      if (isErr(a)) return a;
      if (a === null) { if (!opts.skipBlankDirect) out.push(0); continue; }
      const n = toNum(a); if (isErr(n)) return n; out.push(n);
    }
  }
  return out;
}

// Every value (including text/booleans) in order, for COUNTA-like or text functions. Ranges are clamped to used cells.
export function collectValues(ctx, args, { skipBlank = false } = {}) {
  const out = [];
  for (const a of args) {
    if (a === undefined) continue;
    if (a instanceof RangeRef) {
      const g = ctx.calc.clamp(a); if (!g) continue;
      for (let r = g.r1; r <= g.r2; r++) for (let c = g.c1; c <= g.c2; c++) { const v = ctx.calc.cellValue(g.sheet, r, c); if (!(skipBlank && v === null)) out.push(v); }
    } else if (a instanceof XlArray) { for (const v of a.data) if (!(skipBlank && v === null)) out.push(v); }
    else out.push(a);
  }
  return out;
}

export const arr = (ctx, v) => (v instanceof XlArray ? v : v instanceof RangeRef ? ctx.calc.toArray(v) : new XlArray(1, 1, [v === undefined ? null : v]));
export const isArr = v => v instanceof XlArray || v instanceof RangeRef;
export const dims = (ctx, v) => (v instanceof RangeRef ? [v.rows, v.cols] : v instanceof XlArray ? [v.rows, v.cols] : [1, 1]);

// ---- Criteria (COUNTIF, SUMIF, ...) ----------------------------------------------------------------------
export function wildcardRegex(p, flags = 'i') {
  let s = '', i = 0;
  while (i < p.length) {
    const ch = p[i];
    if (ch === '~' && i + 1 < p.length) { s += p[i + 1].replace(/[.*+?^${}()|[\]\\]/g, '\\$&'); i += 2; continue; }
    if (ch === '*') s += '[\\s\\S]*'; else if (ch === '?') s += '[\\s\\S]'; else s += ch.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
    i++;
  }
  return new RegExp('^' + s + '$', flags);
}
export function makeCriteria(crit) {
  if (crit instanceof XlArray) crit = crit.data[0];
  if (isErr(crit)) return v => isErr(v) && v.code === crit.code;
  let op = '=', rhs = crit;
  if (typeof crit === 'string') {
    const m = /^(<=|>=|<>|=|<|>)([\s\S]*)$/.exec(crit);
    if (m) { op = m[1]; rhs = m[2]; }
    // numeric / boolean / date text
    if (typeof rhs === 'string') {
      const n = parseNumber(rhs);
      if (!Number.isNaN(n) && rhs.trim() !== '') rhs = n;
      else { const d = parseDateText(rhs); if (d !== null && /[\/\-:]/.test(rhs)) rhs = d; else if (/^(true|false)$/i.test(rhs.trim())) rhs = rhs.trim().toLowerCase() === 'true'; }
    }
  }
  if (typeof rhs === 'string') {
    if (rhs === '') return op === '=' ? (v => v === null || v === '') : op === '<>' ? (v => !(v === null || v === '')) : (() => false);
    const hasWild = /[*?~]/.test(rhs);
    if (op === '=' || op === '<>') {
      const re = hasWild ? wildcardRegex(rhs) : null; const low = rhs.toLowerCase();
      return v => { const m = typeof v === 'string' && (re ? re.test(v) : v.toLowerCase() === low); return op === '=' ? m : !m; };
    }
    return v => { if (typeof v !== 'string') return false; const c = compareValues(v, rhs); return op === '<' ? c < 0 : op === '>' ? c > 0 : op === '<=' ? c <= 0 : c >= 0; };
  }
  if (rhs === null) return op === '=' ? (v => v === null) : (v => v !== null);
  const t = typeof rhs;
  return v => {
    if (typeof v !== t) return op === '<>';
    const c = v < rhs ? -1 : v > rhs ? 1 : 0;
    switch (op) { case '=': return c === 0; case '<>': return c !== 0; case '<': return c < 0; case '>': return c > 0; case '<=': return c <= 0; default: return c >= 0; }
  };
}

// Row-major 2D access for criteria-style functions: args are (range, criteria) pairs.
export function matchRows(ctx, pairs, rowsHint) {
  // pairs: [[rangeArg, criteria], ...]; returns indices (0-based, row-major) of positions satisfying all
  let n = -1; const arrays = [];
  for (const [rg, cr] of pairs) {
    const a = arr(ctx, rg);
    if (n >= 0 && a.data.length !== n) return E.VALUE;
    n = a.data.length; arrays.push([a, makeCriteria(cr)]);
  }
  const out = [];
  for (let i = 0; i < n; i++) { let ok = true; for (const [a, f] of arrays) if (!f(a.data[i])) { ok = false; break; } if (ok) out.push(i); }
  return out;
}

export function numbersOf(ctx, v) { // numbers only from a range/array/scalar
  const out = []; const a = arr(ctx, v);
  for (const x of a.data) if (typeof x === 'number') out.push(x);
  return out;
}

export { E, XlError, XlArray, RangeRef, isErr, toNum, toStr, toBool, compareValues };
