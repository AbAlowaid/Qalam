// Math, trigonometry and statistics.
import { def, N, B, S, optNum, collectNumbers, collectValues, arr, isArr, numbersOf, makeCriteria, E, XlArray, RangeRef, isErr, toNum, toStr, XlError } from './fnutil.js';
import { REG } from './fnutil.js';

const num = v => (typeof v === 'number' ? v : null);
function fin(x) { return typeof x === 'number' && !isFinite(x) ? E.NUM : x; }

// ---- simple scalar functions ---------------------------------------------------------------------
const un = (name, f, dom) => def(name, 1, 1, ([x]) => { const n = N(x); if (isErr(n)) return n; if (dom && !dom(n)) return E.NUM; return fin(f(n)); }, { lift: true });
un('ABS', Math.abs); un('ACOS', Math.acos, x => Math.abs(x) <= 1); un('ASIN', Math.asin, x => Math.abs(x) <= 1); un('ATAN', Math.atan);
un('ACOSH', Math.acosh, x => x >= 1); un('ASINH', Math.asinh); un('ATANH', Math.atanh, x => Math.abs(x) < 1);
un('COS', Math.cos); un('SIN', Math.sin); un('TAN', Math.tan); un('COSH', Math.cosh); un('SINH', Math.sinh); un('TANH', Math.tanh);
un('COT', x => 1 / Math.tan(x)); un('SEC', x => 1 / Math.cos(x)); un('CSC', x => 1 / Math.sin(x));
un('EXP', Math.exp); un('LN', Math.log, x => x > 0); un('LOG10', Math.log10, x => x > 0);
un('SQRT', Math.sqrt, x => x >= 0); un('SQRTPI', x => Math.sqrt(x * Math.PI), x => x >= 0);
un('DEGREES', x => x * 180 / Math.PI); un('RADIANS', x => x * Math.PI / 180);
un('INT', Math.floor); un('SIGN', Math.sign);
un('EVEN', x => { const s = x < 0 ? -1 : 1, a = Math.ceil(Math.abs(x)); return s * (a % 2 ? a + 1 : a); });
un('ODD', x => { const s = x < 0 ? -1 : 1, a = Math.ceil(Math.abs(x)); return s * (a % 2 ? a : a + 1); });
def('PI', 0, 0, () => Math.PI);
def('ATAN2', 2, 2, ([x, y]) => { x = N(x); y = N(y); if (isErr(x)) return x; if (isErr(y)) return y; if (x === 0 && y === 0) return E.DIV0; return Math.atan2(y, x); }, { lift: true });
def('LOG', 1, 2, ([x, b]) => { x = N(x); b = optNum(b, 10); if (isErr(x)) return x; if (isErr(b)) return b; if (x <= 0 || b <= 0 || b === 1) return E.NUM; return Math.log(x) / Math.log(b); }, { lift: true });
def('POWER', 2, 2, ([x, y]) => { x = N(x); y = N(y); if (isErr(x)) return x; if (isErr(y)) return y; if (x === 0 && y <= 0) return y === 0 ? E.NUM : E.DIV0; const r = Math.pow(x, y); return isNaN(r) ? E.NUM : fin(r); }, { lift: true });
def('MOD', 2, 2, ([x, d]) => { x = N(x); d = N(d); if (isErr(x)) return x; if (isErr(d)) return d; if (d === 0) return E.DIV0; return x - d * Math.floor(x / d); }, { lift: true });
def('QUOTIENT', 2, 2, ([x, d]) => { x = N(x); d = N(d); if (isErr(x)) return x; if (isErr(d)) return d; if (d === 0) return E.DIV0; return Math.trunc(x / d); }, { lift: true });

const roundTo = (x, d, mode) => {
  const f = Math.pow(10, d); let y = x * f;
  if (Math.abs(y) < 1e15) { const e = Number(Math.abs(y).toPrecision(15)); y = (y < 0 ? -1 : 1) * e; }
  const r = mode === 'up' ? (y < 0 ? Math.floor(y) : Math.ceil(y)) : mode === 'down' ? Math.trunc(y) : (y < 0 ? -Math.round(-y) : Math.round(y));
  return r / f;
};
export { roundTo };
def('ROUND', 2, 2, ([x, d]) => { x = N(x); d = N(d); if (isErr(x)) return x; if (isErr(d)) return d; return roundTo(x, Math.trunc(d), 'half'); }, { lift: true });
def('ROUNDUP', 2, 2, ([x, d]) => { x = N(x); d = N(d); if (isErr(x)) return x; if (isErr(d)) return d; return roundTo(x, Math.trunc(d), 'up'); }, { lift: true });
def('ROUNDDOWN', 2, 2, ([x, d]) => { x = N(x); d = N(d); if (isErr(x)) return x; if (isErr(d)) return d; return roundTo(x, Math.trunc(d), 'down'); }, { lift: true });
def('TRUNC', 1, 2, ([x, d]) => { x = N(x); d = optNum(d, 0); if (isErr(x)) return x; if (isErr(d)) return d; return roundTo(x, Math.trunc(d), 'down'); }, { lift: true });
def('MROUND', 2, 2, ([x, m]) => { x = N(x); m = N(m); if (isErr(x)) return x; if (isErr(m)) return m; if (m === 0) return 0; if (x * m < 0) return E.NUM; return Math.round(x / m) * m; }, { lift: true });
def(['CEILING', 'CEILING.MATH', 'CEILING.PRECISE', 'ISO.CEILING'], 1, 3, ([x, s, mode]) => { x = N(x); s = optNum(s, 1); if (isErr(x)) return x; if (isErr(s)) return s; if (s === 0) return 0; s = Math.abs(s); return x < 0 && !mode ? -Math.floor(-x / s) * s : Math.ceil(x / s) * s; }, { lift: true });
def(['FLOOR', 'FLOOR.MATH', 'FLOOR.PRECISE'], 1, 3, ([x, s, mode]) => { x = N(x); s = optNum(s, 1); if (isErr(x)) return x; if (isErr(s)) return s; if (s === 0) return 0; s = Math.abs(s); return x < 0 && !mode ? -Math.ceil(-x / s) * s : Math.floor(x / s) * s; }, { lift: true });
def('FACT', 1, 1, ([x]) => { x = N(x); if (isErr(x)) return x; x = Math.trunc(x); if (x < 0) return E.NUM; if (x > 170) return E.NUM; let r = 1; for (let i = 2; i <= x; i++) r *= i; return r; }, { lift: true });
def('FACTDOUBLE', 1, 1, ([x]) => { x = N(x); if (isErr(x)) return x; x = Math.trunc(x); if (x < -1) return E.NUM; let r = 1; for (let i = x; i > 1; i -= 2) r *= i; return r; }, { lift: true });
const gcd = (a, b) => { a = Math.abs(a); b = Math.abs(b); while (b) { [a, b] = [b, a % b]; } return a; };
def('GCD', 1, 255, (a, ctx) => { const n = collectNumbers(ctx, a); if (isErr(n)) return n; if (n.some(x => x < 0)) return E.NUM; return n.map(Math.trunc).reduce(gcd, 0); });
def('LCM', 1, 255, (a, ctx) => { const n = collectNumbers(ctx, a); if (isErr(n)) return n; if (n.some(x => x < 0)) return E.NUM; return n.map(Math.trunc).reduce((x, y) => (x === 0 || y === 0 ? 0 : Math.abs(x * y) / gcd(x, y)), 1); });
def('COMBIN', 2, 2, ([n, k]) => { n = N(n); k = N(k); if (isErr(n)) return n; if (isErr(k)) return k; n = Math.trunc(n); k = Math.trunc(k); if (n < 0 || k < 0 || k > n) return E.NUM; let r = 1; k = Math.min(k, n - k); for (let i = 1; i <= k; i++) r = r * (n - k + i) / i; return Math.round(r); }, { lift: true });
def('PERMUT', 2, 2, ([n, k]) => { n = N(n); k = N(k); if (isErr(n)) return n; if (isErr(k)) return k; n = Math.trunc(n); k = Math.trunc(k); if (n < 0 || k < 0 || k > n) return E.NUM; let r = 1; for (let i = 0; i < k; i++) r *= n - i; return r; }, { lift: true });
def('RAND', 0, 0, () => Math.random());
def('RANDBETWEEN', 2, 2, ([a, b]) => { a = N(a); b = N(b); if (isErr(a)) return a; if (isErr(b)) return b; a = Math.ceil(a); b = Math.floor(b); if (a > b) return E.NUM; return a + Math.floor(Math.random() * (b - a + 1)); }, { lift: true });
def('RANDARRAY', 0, 5, ([r, c, mn, mx, whole]) => { r = optNum(r, 1); c = optNum(c, 1); mn = optNum(mn, 0); mx = optNum(mx, 1); if ([r, c, mn, mx].some(isErr)) return E.VALUE; const a = new XlArray(r, c); for (let i = 0; i < r * c; i++) a.data[i] = whole ? Math.ceil(mn) + Math.floor(Math.random() * (Math.floor(mx) - Math.ceil(mn) + 1)) : mn + Math.random() * (mx - mn); return a; });
def('SEQUENCE', 1, 4, ([r, c, s, st]) => { r = N(r); c = optNum(c, 1); s = optNum(s, 1); st = optNum(st, 1); if ([r, c, s, st].some(isErr)) return E.VALUE; r = Math.trunc(r); c = Math.trunc(c); if (r < 1 || c < 1 || r * c > 5e6) return E.CALC; const a = new XlArray(r, c); for (let i = 0; i < r * c; i++) a.data[i] = s + i * st; return a; });
def('BASE', 2, 3, ([n, b, m]) => { n = N(n); b = N(b); if (isErr(n)) return n; if (isErr(b)) return b; if (n < 0 || b < 2 || b > 36) return E.NUM; let s = Math.trunc(n).toString(b).toUpperCase(); if (m) s = s.padStart(Math.trunc(N(m)), '0'); return s; }, { lift: true });
def('DECIMAL', 2, 2, ([t, b]) => { b = N(b); if (isErr(b)) return b; const r = parseInt(S(t), b); return isNaN(r) ? E.NUM : r; }, { lift: true });
def('DEC2BIN', 1, 2, ([n, p]) => baseConv(n, 2, p), { lift: true }); def('DEC2HEX', 1, 2, ([n, p]) => baseConv(n, 16, p), { lift: true }); def('DEC2OCT', 1, 2, ([n, p]) => baseConv(n, 8, p), { lift: true });
function baseConv(n, b, p) { n = N(n); if (isErr(n)) return n; n = Math.trunc(n); let s = (n < 0 ? (Math.pow(b, 10) + n) : n).toString(b).toUpperCase(); if (p !== undefined) { const w = N(p); if (isErr(w)) return w; if (s.length > w) return E.NUM; s = s.padStart(w, '0'); } return s; }
const fromBase = b => ([t]) => { const s = S(t); if (!s || !/^[0-9A-Za-z]+$/.test(s)) return E.NUM; const v = parseInt(s, b); return isNaN(v) ? E.NUM : (v >= Math.pow(b, 10) / 2 ? v - Math.pow(b, 10) : v); };
def('BIN2DEC', 1, 1, fromBase(2), { lift: true }); def('HEX2DEC', 1, 1, fromBase(16), { lift: true }); def('OCT2DEC', 1, 1, fromBase(8), { lift: true });
def('ROMAN', 1, 2, ([n]) => { n = N(n); if (isErr(n)) return n; n = Math.trunc(n); if (n < 0 || n > 3999) return E.VALUE; const t = [[1000, 'M'], [900, 'CM'], [500, 'D'], [400, 'CD'], [100, 'C'], [90, 'XC'], [50, 'L'], [40, 'XL'], [10, 'X'], [9, 'IX'], [5, 'V'], [4, 'IV'], [1, 'I']]; let s = ''; for (const [v, r] of t) while (n >= v) { s += r; n -= v; } return s; }, { lift: true });
def('ARABIC', 1, 1, ([t]) => { const s = S(t).toUpperCase(); if (!/^[IVXLCDM]*$/.test(s)) return E.VALUE; const m = { I: 1, V: 5, X: 10, L: 50, C: 100, D: 500, M: 1000 }; let r = 0; for (let i = 0; i < s.length; i++) { const v = m[s[i]], nx = m[s[i + 1]] || 0; r += v < nx ? -v : v; } return r; }, { lift: true });

// ---- aggregation --------------------------------------------------------------------------------------
def('SUM', 1, 255, (a, ctx) => { const n = collectNumbers(ctx, a); if (isErr(n)) return n; let s = 0; for (const x of n) s += x; return fin(s); });
def('PRODUCT', 1, 255, (a, ctx) => { const n = collectNumbers(ctx, a); if (isErr(n)) return n; if (!n.length) return 0; let s = 1; for (const x of n) s *= x; return fin(s); });
def('SUMSQ', 1, 255, (a, ctx) => { const n = collectNumbers(ctx, a); if (isErr(n)) return n; let s = 0; for (const x of n) s += x * x; return fin(s); });
def('AVERAGE', 1, 255, (a, ctx) => { const n = collectNumbers(ctx, a); if (isErr(n)) return n; if (!n.length) return E.DIV0; let s = 0; for (const x of n) s += x; return s / n.length; });
def('AVERAGEA', 1, 255, (a, ctx) => { const n = collectNumbers(ctx, a, { all: true }); if (isErr(n)) return n; if (!n.length) return E.DIV0; let s = 0; for (const x of n) s += x; return s / n.length; });
def('MAX', 1, 255, (a, ctx) => { const n = collectNumbers(ctx, a, { skipBlankDirect: true }); if (isErr(n)) return n; if (!n.length) return 0; let m = -Infinity; for (const x of n) if (x > m) m = x; return m; });
def('MIN', 1, 255, (a, ctx) => { const n = collectNumbers(ctx, a, { skipBlankDirect: true }); if (isErr(n)) return n; if (!n.length) return 0; let m = Infinity; for (const x of n) if (x < m) m = x; return m; });
def('MAXA', 1, 255, (a, ctx) => { const n = collectNumbers(ctx, a, { all: true }); if (isErr(n)) return n; return n.length ? Math.max(...n) : 0; });
def('MINA', 1, 255, (a, ctx) => { const n = collectNumbers(ctx, a, { all: true }); if (isErr(n)) return n; return n.length ? Math.min(...n) : 0; });
def('COUNT', 1, 255, (a, ctx) => {
  let c = 0;
  for (const x of a) {
    if (x === undefined) continue;
    if (x instanceof RangeRef) ctx.calc.eachCell(x, v => { if (typeof v === 'number') c++; });
    else if (x instanceof XlArray) { for (const v of x.data) if (typeof v === 'number') c++; }
    else if (typeof x === 'number' || typeof x === 'boolean' || (typeof x === 'string' && !isErr(toNum(x)))) c++;
  }
  return c;
});
def('COUNTA', 1, 255, (a, ctx) => { let c = 0; for (const x of a) { if (x === undefined) continue; if (x instanceof RangeRef) ctx.calc.eachCell(x, () => { c++; }); else if (x instanceof XlArray) { for (const v of x.data) if (v !== null) c++; } else c++; } return c; });
def('COUNTBLANK', 1, 1, ([x], ctx) => {
  if (x instanceof RangeRef) { let nb = 0; ctx.calc.eachCell(x, v => { if (v !== '') nb++; }); return x.rows * x.cols - nb; }
  if (x instanceof XlArray) return x.data.filter(v => v === null || v === '').length;
  return x === null || x === '' ? 1 : 0;
});

function critMatches(ctx, pairs) {
  // pairs: [rangeArg, criteria]... all ranges must match in size. Returns { idx:[...positions], arrays } or error.
  const rs = pairs.map(p => p[0]);
  for (const r of rs) if (!isArr(r)) return E.VALUE;
  const dimsOf = r => (r instanceof RangeRef ? [r.rows, r.cols] : [r.rows, r.cols]);
  const [R, C] = dimsOf(rs[0]);
  for (const r of rs) { const d = dimsOf(r); if (d[0] !== R || d[1] !== C) return E.VALUE; }
  // work on the used part only
  let rows = R, cols = C;
  const first = rs[0];
  if (first instanceof RangeRef) { const g = ctx.calc.clamp(first); if (!g) return { idx: [], rows: 0, cols: 0, fit: x => x }; rows = g.rows; cols = g.cols; }
  const fit = r => (r instanceof RangeRef ? ctx.calc.toArray(new RangeRef(r.sheet, r.r1, r.c1, r.r1 + rows - 1, r.c1 + cols - 1)) : r);
  const arrays = pairs.map(([r, cr]) => [fit(r), makeCriteria(cr instanceof XlArray ? cr.data[0] : cr instanceof RangeRef ? ctx.calc.cellValue(cr.sheet, cr.r1, cr.c1) : cr)]);
  const idx = [];
  const n = arrays[0][0].data.length;
  for (let i = 0; i < n; i++) { let ok = true; for (const [a, f] of arrays) { if (!f(a.data[i])) { ok = false; break; } } if (ok) idx.push(i); }
  return { idx, rows, cols, fit };
}
def('COUNTIF', 2, 2, ([r, c], ctx) => { const m = critMatches(ctx, [[r, c]]); return isErr(m) ? m : m.idx.length; });
def('COUNTIFS', 2, 254, (a, ctx) => { const p = []; for (let i = 0; i < a.length; i += 2) { if (a[i + 1] === undefined) return E.VALUE; p.push([a[i], a[i + 1]]); } const m = critMatches(ctx, p); return isErr(m) ? m : m.idx.length; });
function sumWhere(ctx, valueRange, pairs, agg) {
  const m = critMatches(ctx, pairs); if (isErr(m)) return m;
  const v = valueRange === undefined ? pairs[0][0] : valueRange;
  if (!isArr(v)) return E.VALUE;
  const a = v instanceof RangeRef ? ctx.calc.toArray(new RangeRef(v.sheet, v.r1, v.c1, v.r1 + m.rows - 1, v.c1 + m.cols - 1)) : v;
  const nums = []; for (const i of m.idx) { const x = a.data[i]; if (typeof x === 'number') nums.push(x); else if (isErr(x)) return x; }
  return agg(nums);
}
def('SUMIF', 2, 3, ([r, c, s], ctx) => sumWhere(ctx, s, [[r, c]], n => n.reduce((x, y) => x + y, 0)));
def('SUMIFS', 3, 255, (a, ctx) => { const p = []; for (let i = 1; i < a.length; i += 2) { if (a[i + 1] === undefined) return E.VALUE; p.push([a[i], a[i + 1]]); } return sumWhere(ctx, a[0], p, n => n.reduce((x, y) => x + y, 0)); });
def('AVERAGEIF', 2, 3, ([r, c, s], ctx) => sumWhere(ctx, s, [[r, c]], n => (n.length ? n.reduce((x, y) => x + y, 0) / n.length : E.DIV0)));
def('AVERAGEIFS', 3, 255, (a, ctx) => { const p = []; for (let i = 1; i < a.length; i += 2) { if (a[i + 1] === undefined) return E.VALUE; p.push([a[i], a[i + 1]]); } return sumWhere(ctx, a[0], p, n => (n.length ? n.reduce((x, y) => x + y, 0) / n.length : E.DIV0)); });
def('MAXIFS', 3, 255, (a, ctx) => { const p = []; for (let i = 1; i < a.length; i += 2) p.push([a[i], a[i + 1]]); return sumWhere(ctx, a[0], p, n => (n.length ? Math.max(...n) : 0)); });
def('MINIFS', 3, 255, (a, ctx) => { const p = []; for (let i = 1; i < a.length; i += 2) p.push([a[i], a[i + 1]]); return sumWhere(ctx, a[0], p, n => (n.length ? Math.min(...n) : 0)); });
def('SUMPRODUCT', 1, 255, (a, ctx) => {
  const arrs = a.map(x => arr(ctx, x));
  const n = arrs[0].data.length;
  for (const x of arrs) if (x.data.length !== n) return E.VALUE;
  let s = 0;
  for (let i = 0; i < n; i++) { let p = 1; for (const x of arrs) { const v = x.data[i]; if (isErr(v)) return v; p *= typeof v === 'number' ? v : 0; } s += p; }
  return s;
});
def('SUBTOTAL', 2, 255, (a, ctx) => {
  let f = N(a[0]); if (isErr(f)) return f; f = Math.trunc(f); if (f > 100) f -= 100;
  const names = { 1: 'AVERAGE', 2: 'COUNT', 3: 'COUNTA', 4: 'MAX', 5: 'MIN', 6: 'PRODUCT', 7: 'STDEV', 8: 'STDEVP', 9: 'SUM', 10: 'VAR', 11: 'VARP' };
  const nm = names[f]; if (!nm) return E.VALUE;
  return callFn(nm, a.slice(1), ctx);
});
function callFn(name, args, ctx) { return ctx.calc.invoke(REG.get(name), args, ctx); }
def('AGGREGATE', 3, 255, (a, ctx) => {
  const f = Math.trunc(N(a[0])); const names = { 1: 'AVERAGE', 2: 'COUNT', 3: 'COUNTA', 4: 'MAX', 5: 'MIN', 6: 'PRODUCT', 7: 'STDEV.S', 8: 'STDEV.P', 9: 'SUM', 10: 'VAR.S', 11: 'VAR.P', 12: 'MEDIAN', 13: 'MODE.SNGL', 14: 'LARGE', 15: 'SMALL', 16: 'PERCENTILE.INC', 17: 'QUARTILE.INC' };
  const nm = names[f]; if (!nm) return E.VALUE;
  const rest = a.slice(2).map(x => { if (x instanceof RangeRef || x instanceof XlArray) { const A = arr(ctx, x); const o = new XlArray(A.rows, A.cols, A.data.map(v => (isErr(v) ? null : v))); return o; } return x; });
  return callFn(nm, rest, ctx);
});
def('MMULT', 2, 2, ([x, y], ctx) => {
  const A = arr(ctx, x), Bm = arr(ctx, y); if (A.cols !== Bm.rows) return E.VALUE;
  const o = new XlArray(A.rows, Bm.cols);
  for (let i = 0; i < A.rows; i++) for (let j = 0; j < Bm.cols; j++) { let s = 0; for (let k = 0; k < A.cols; k++) { const p = A.get(i, k), q = Bm.get(k, j); if (typeof p !== 'number' || typeof q !== 'number') return E.VALUE; s += p * q; } o.set(i, j, s); }
  return o;
});
def('MDETERM', 1, 1, ([x], ctx) => { const A = arr(ctx, x); if (A.rows !== A.cols) return E.VALUE; const m = A.to2D(); if (m.some(r => r.some(v => typeof v !== 'number'))) return E.VALUE; const n = A.rows; let det = 1; for (let i = 0; i < n; i++) { let p = i; for (let r = i + 1; r < n; r++) if (Math.abs(m[r][i]) > Math.abs(m[p][i])) p = r; if (Math.abs(m[p][i]) < 1e-14) return 0; if (p !== i) { [m[p], m[i]] = [m[i], m[p]]; det = -det; } det *= m[i][i]; for (let r = i + 1; r < n; r++) { const f = m[r][i] / m[i][i]; for (let c = i; c < n; c++) m[r][c] -= f * m[i][c]; } } return det; });
def('MINVERSE', 1, 1, ([x], ctx) => { const A = arr(ctx, x); if (A.rows !== A.cols) return E.VALUE; const n = A.rows; const m = A.to2D().map((r, i) => [...r, ...Array.from({ length: n }, (_, j) => (i === j ? 1 : 0))]); if (m.some(r => r.slice(0, n).some(v => typeof v !== 'number'))) return E.VALUE; for (let i = 0; i < n; i++) { let p = i; for (let r = i + 1; r < n; r++) if (Math.abs(m[r][i]) > Math.abs(m[p][i])) p = r; if (Math.abs(m[p][i]) < 1e-14) return E.NUM; [m[p], m[i]] = [m[i], m[p]]; const d = m[i][i]; for (let c = 0; c < 2 * n; c++) m[i][c] /= d; for (let r = 0; r < n; r++) if (r !== i) { const f = m[r][i]; for (let c = 0; c < 2 * n; c++) m[r][c] -= f * m[i][c]; } } return XlArray.from2D(m.map(r => r.slice(n))); });
def('MUNIT', 1, 1, ([n]) => { n = N(n); if (isErr(n)) return n; const a = new XlArray(n, n); for (let i = 0; i < n; i++) a.set(i, i, 1); for (let i = 0; i < n * n; i++) if (a.data[i] === null) a.data[i] = 0; return a; });

// ---- statistics ---------------------------------------------------------------------------------------------
const sorted = n => n.slice().sort((a, b) => a - b);
const mean = n => n.reduce((a, b) => a + b, 0) / n.length;
const varS = (n, p) => { const m = mean(n); let s = 0; for (const x of n) s += (x - m) * (x - m); return s / (n.length - (p ? 0 : 1)); };
const nums = (ctx, a) => collectNumbers(ctx, a);
def('MEDIAN', 1, 255, (a, ctx) => { const n = nums(ctx, a); if (isErr(n)) return n; if (!n.length) return E.NUM; const s = sorted(n), m = s.length >> 1; return s.length % 2 ? s[m] : (s[m - 1] + s[m]) / 2; });
def(['MODE', 'MODE.SNGL'], 1, 255, (a, ctx) => { const n = nums(ctx, a); if (isErr(n)) return n; const cnt = new Map(); let best = null, bc = 1; for (const x of n) { const c = (cnt.get(x) || 0) + 1; cnt.set(x, c); if (c > bc) { bc = c; best = x; } } return best === null ? E.NA : best; });
def('MODE.MULT', 1, 255, (a, ctx) => { const n = nums(ctx, a); if (isErr(n)) return n; const cnt = new Map(); for (const x of n) cnt.set(x, (cnt.get(x) || 0) + 1); const mx = Math.max(...cnt.values()); if (mx < 2) return E.NA; const r = [...cnt].filter(([, c]) => c === mx).map(([x]) => [x]); return XlArray.from2D(r); });
def('LARGE', 2, 2, ([x, k], ctx) => { const n = numbersOf(ctx, x); k = N(k); if (isErr(k)) return k; k = Math.trunc(k); if (k < 1 || k > n.length) return E.NUM; return sorted(n)[n.length - k]; });
def('SMALL', 2, 2, ([x, k], ctx) => { const n = numbersOf(ctx, x); k = N(k); if (isErr(k)) return k; k = Math.trunc(k); if (k < 1 || k > n.length) return E.NUM; return sorted(n)[k - 1]; });
const rank = (avg) => ([x, rg, ord], ctx) => { x = N(x); if (isErr(x)) return x; const n = numbersOf(ctx, rg); const asc = ord !== undefined && N(ord) !== 0; const less = n.filter(v => (asc ? v < x : v > x)).length, eq = n.filter(v => v === x).length; if (!eq) return E.NA; return avg ? less + (eq + 1) / 2 : less + 1; };
def(['RANK', 'RANK.EQ'], 2, 3, rank(false)); def('RANK.AVG', 2, 3, rank(true));
const pct = (s, p, exc) => { const n = s.length; if (exc) { const h = (n + 1) * p; if (h < 1 || h > n) return null; const lo = Math.floor(h); return s[lo - 1] + (h - lo) * ((s[lo] ?? s[lo - 1]) - s[lo - 1]); } const h = (n - 1) * p, lo = Math.floor(h); return s[lo] + (h - lo) * ((s[lo + 1] ?? s[lo]) - s[lo]); };
def(['PERCENTILE', 'PERCENTILE.INC'], 2, 2, ([x, p], ctx) => { const n = numbersOf(ctx, x); p = N(p); if (isErr(p)) return p; if (!n.length || p < 0 || p > 1) return E.NUM; return pct(sorted(n), p, false); });
def('PERCENTILE.EXC', 2, 2, ([x, p], ctx) => { const n = numbersOf(ctx, x); p = N(p); if (isErr(p)) return p; const r = n.length ? pct(sorted(n), p, true) : null; return r === null ? E.NUM : r; });
def(['QUARTILE', 'QUARTILE.INC'], 2, 2, ([x, q], ctx) => { const n = numbersOf(ctx, x); q = N(q); if (isErr(q)) return q; q = Math.trunc(q); if (!n.length || q < 0 || q > 4) return E.NUM; return pct(sorted(n), q / 4, false); });
def('QUARTILE.EXC', 2, 2, ([x, q], ctx) => { const n = numbersOf(ctx, x); q = Math.trunc(N(q)); const r = n.length && q >= 1 && q <= 3 ? pct(sorted(n), q / 4, true) : null; return r === null ? E.NUM : r; });
def(['PERCENTRANK', 'PERCENTRANK.INC'], 2, 3, ([x, v, sig], ctx) => { const n = sorted(numbersOf(ctx, x)); v = N(v); if (isErr(v)) return v; if (!n.length || v < n[0] || v > n[n.length - 1]) return E.NA; let i = 0; while (i < n.length - 1 && n[i + 1] <= v) i++; let r = n.length === 1 ? 1 : (i + (n[i + 1] === n[i] ? 0 : (v - n[i]) / (n[i + 1] - n[i]))) / (n.length - 1); const d = sig === undefined ? 3 : N(sig); return Math.floor(r * Math.pow(10, d)) / Math.pow(10, d); });
const dev = (name, f, min) => def(name, 1, 255, (a, ctx) => { const n = nums(ctx, a); if (isErr(n)) return n; if (n.length < min) return E.DIV0; return f(n); });
dev(['STDEV', 'STDEV.S'], n => Math.sqrt(varS(n, false)), 2); dev(['STDEVP', 'STDEV.P'], n => Math.sqrt(varS(n, true)), 1);
dev(['VAR', 'VAR.S'], n => varS(n, false), 2); dev(['VARP', 'VAR.P'], n => varS(n, true), 1);
dev('DEVSQ', n => { const m = mean(n); return n.reduce((s, x) => s + (x - m) * (x - m), 0); }, 1);
dev('AVEDEV', n => { const m = mean(n); return n.reduce((s, x) => s + Math.abs(x - m), 0) / n.length; }, 1);
dev('GEOMEAN', n => (n.some(x => x <= 0) ? E.NUM : Math.exp(mean(n.map(Math.log)))), 1);
dev('HARMEAN', n => (n.some(x => x <= 0) ? E.NUM : n.length / n.reduce((s, x) => s + 1 / x, 0)), 1);
dev('SKEW', n => { const m = mean(n), s = Math.sqrt(varS(n, false)), k = n.length; return (k / ((k - 1) * (k - 2))) * n.reduce((t, x) => t + Math.pow((x - m) / s, 3), 0); }, 3);
dev('KURT', n => { const m = mean(n), s = Math.sqrt(varS(n, false)), k = n.length; return (k * (k + 1) / ((k - 1) * (k - 2) * (k - 3))) * n.reduce((t, x) => t + Math.pow((x - m) / s, 4), 0) - 3 * Math.pow(k - 1, 2) / ((k - 2) * (k - 3)); }, 4);
def('TRIMMEAN', 2, 2, ([x, p], ctx) => { const n = sorted(numbersOf(ctx, x)); p = N(p); if (isErr(p) || p < 0 || p >= 1) return E.NUM; const k = Math.floor(n.length * p / 2) ; const t = n.slice(k, n.length - k); return t.length ? mean(t) : E.NUM; });

function pairsOf(ctx, a, b) { const A = arr(ctx, a), Bm = arr(ctx, b); if (A.data.length !== Bm.data.length) return E.NA; const x = [], y = []; for (let i = 0; i < A.data.length; i++) if (typeof A.data[i] === 'number' && typeof Bm.data[i] === 'number') { x.push(A.data[i]); y.push(Bm.data[i]); } return [x, y]; }
const reg2 = (name, f) => def(name, 2, 2, ([a, b], ctx) => { const p = pairsOf(ctx, a, b); if (isErr(p)) return p; const [x, y] = p; if (x.length < 2) return E.DIV0; const mx = mean(x), my = mean(y); let sxy = 0, sxx = 0, syy = 0; for (let i = 0; i < x.length; i++) { sxy += (x[i] - mx) * (y[i] - my); sxx += (x[i] - mx) ** 2; syy += (y[i] - my) ** 2; } return f({ sxy, sxx, syy, mx, my, n: x.length }); });
reg2('CORREL', s => (s.sxx === 0 || s.syy === 0 ? E.DIV0 : s.sxy / Math.sqrt(s.sxx * s.syy)));
reg2('PEARSON', s => (s.sxx === 0 || s.syy === 0 ? E.DIV0 : s.sxy / Math.sqrt(s.sxx * s.syy)));
reg2('RSQ', s => (s.sxx === 0 || s.syy === 0 ? E.DIV0 : (s.sxy * s.sxy) / (s.sxx * s.syy)));
reg2('COVARIANCE.P', s => s.sxy / s.n); reg2('COVAR', s => s.sxy / s.n); reg2('COVARIANCE.S', s => s.sxy / (s.n - 1));
def('SLOPE', 2, 2, ([y, x], ctx) => { const p = pairsOf(ctx, x, y); if (isErr(p)) return p; const [xs, ys] = p; if (xs.length < 2) return E.DIV0; const mx = mean(xs), my = mean(ys); let a = 0, b = 0; for (let i = 0; i < xs.length; i++) { a += (xs[i] - mx) * (ys[i] - my); b += (xs[i] - mx) ** 2; } return b === 0 ? E.DIV0 : a / b; });
def('INTERCEPT', 2, 2, ([y, x], ctx) => { const p = pairsOf(ctx, x, y); if (isErr(p)) return p; const [xs, ys] = p; if (xs.length < 2) return E.DIV0; const mx = mean(xs), my = mean(ys); let a = 0, b = 0; for (let i = 0; i < xs.length; i++) { a += (xs[i] - mx) * (ys[i] - my); b += (xs[i] - mx) ** 2; } return b === 0 ? E.DIV0 : my - (a / b) * mx; });
def(['FORECAST', 'FORECAST.LINEAR'], 3, 3, ([x0, y, x], ctx) => { x0 = N(x0); const p = pairsOf(ctx, x, y); if (isErr(p)) return p; const [xs, ys] = p; if (xs.length < 2) return E.DIV0; const mx = mean(xs), my = mean(ys); let a = 0, b = 0; for (let i = 0; i < xs.length; i++) { a += (xs[i] - mx) * (ys[i] - my); b += (xs[i] - mx) ** 2; } if (b === 0) return E.DIV0; const m = a / b; return my + m * (x0 - mx); });
def('STANDARDIZE', 3, 3, ([x, m, s]) => { x = N(x); m = N(m); s = N(s); if ([x, m, s].some(isErr)) return E.VALUE; return s <= 0 ? E.NUM : (x - m) / s; }, { lift: true });
def('FREQUENCY', 2, 2, ([d, b], ctx) => { const data = numbersOf(ctx, d), bins = numbersOf(ctx, b).sort((x, y) => x - y); const out = new Array(bins.length + 1).fill(0); for (const v of data) { let i = 0; while (i < bins.length && v > bins[i]) i++; out[i]++; } return XlArray.from2D(out.map(x => [x])); });

// distributions
function erf(x) {
  const ax = Math.abs(x);
  if (ax < 3) { let sum = ax, term = ax; for (let n = 1; n < 100; n++) { term *= -ax * ax / n; const d = term / (2 * n + 1); sum += d; if (Math.abs(d) < 1e-17) break; } const r = 2 / Math.sqrt(Math.PI) * sum; return x < 0 ? -r : r; }
  // continued fraction for erfc
  let f = 0; for (let k = 60; k >= 1; k--) f = k / 2 / (ax + f);
  const erfc = Math.exp(-ax * ax) / Math.sqrt(Math.PI) / (ax + f);
  return x < 0 ? -(1 - erfc) : 1 - erfc;
}
const ncdf = z => 0.5 * (1 + erf(z / Math.SQRT2));
const npdf = z => Math.exp(-z * z / 2) / Math.sqrt(2 * Math.PI);
function ninv(p) {
  if (p <= 0 || p >= 1) return NaN;
  const a = [-3.969683028665376e1, 2.209460984245205e2, -2.759285104469687e2, 1.383577518672690e2, -3.066479806614716e1, 2.506628277459239], b = [-5.447609879822406e1, 1.615858368580409e2, -1.556989798598866e2, 6.680131188771972e1, -1.328068155288572e1], c = [-7.784894002430293e-3, -3.223964580411365e-1, -2.400758277161838, -2.549732539343734, 4.374664141464968, 2.938163982698783], d = [7.784695709041462e-3, 3.224671290700398e-1, 2.445134137142996, 3.754408661907416];
  let x; const pl = 0.02425;
  if (p < pl) { const q = Math.sqrt(-2 * Math.log(p)); x = (((((c[0] * q + c[1]) * q + c[2]) * q + c[3]) * q + c[4]) * q + c[5]) / ((((d[0] * q + d[1]) * q + d[2]) * q + d[3]) * q + 1); }
  else if (p <= 1 - pl) { const q = p - 0.5, r = q * q; x = (((((a[0] * r + a[1]) * r + a[2]) * r + a[3]) * r + a[4]) * r + a[5]) * q / (((((b[0] * r + b[1]) * r + b[2]) * r + b[3]) * r + b[4]) * r + 1); }
  else { const q = Math.sqrt(-2 * Math.log(1 - p)); x = -(((((c[0] * q + c[1]) * q + c[2]) * q + c[3]) * q + c[4]) * q + c[5]) / ((((d[0] * q + d[1]) * q + d[2]) * q + d[3]) * q + 1); }
  for (let i = 0; i < 2; i++) { const e = ncdf(x) - p, u = e * Math.sqrt(2 * Math.PI) * Math.exp(x * x / 2); x = x - u / (1 + x * u / 2); }
  return x;
}
def('NORM.S.DIST', 2, 2, ([z, cum]) => { z = N(z); if (isErr(z)) return z; return cum ? ncdf(z) : npdf(z); }, { lift: true });
def('NORMSDIST', 1, 1, ([z]) => { z = N(z); return isErr(z) ? z : ncdf(z); }, { lift: true });
def(['NORM.DIST', 'NORMDIST'], 4, 4, ([x, m, s, cum]) => { x = N(x); m = N(m); s = N(s); if ([x, m, s].some(isErr)) return E.VALUE; if (s <= 0) return E.NUM; const z = (x - m) / s; return cum ? ncdf(z) : npdf(z) / s; }, { lift: true });
def(['NORM.S.INV', 'NORMSINV'], 1, 1, ([p]) => { p = N(p); if (isErr(p)) return p; const r = ninv(p); return isNaN(r) ? E.NUM : r; }, { lift: true });
def(['NORM.INV', 'NORMINV'], 3, 3, ([p, m, s]) => { p = N(p); m = N(m); s = N(s); if ([p, m, s].some(isErr)) return E.VALUE; if (s <= 0) return E.NUM; const r = ninv(p); return isNaN(r) ? E.NUM : m + s * r; }, { lift: true });
const lgam = x => { const c = [76.18009172947146, -86.50532032941677, 24.01409824083091, -1.231739572450155, 0.1208650973866179e-2, -0.5395239384953e-5]; let y = x, t = x + 5.5; t -= (x + 0.5) * Math.log(t); let s = 1.000000000190015; for (const k of c) s += k / ++y; return -t + Math.log(2.5066282746310005 * s / x); };
def(['BINOM.DIST', 'BINOMDIST'], 4, 4, ([k, n, p, cum]) => { k = Math.floor(N(k)); n = Math.floor(N(n)); p = N(p); if ([k, n, p].some(isErr)) return E.VALUE; if (k < 0 || k > n || p < 0 || p > 1) return E.NUM; const pm = i => Math.exp(lgam(n + 1) - lgam(i + 1) - lgam(n - i + 1) + (i ? i * Math.log(p) : 0) + (n - i ? (n - i) * Math.log(1 - p) : 0)); if (!cum) return p === 0 ? (k === 0 ? 1 : 0) : p === 1 ? (k === n ? 1 : 0) : pm(k); let s = 0; for (let i = 0; i <= k; i++) s += p === 0 ? (i === 0 ? 1 : 0) : p === 1 ? (i === n ? 1 : 0) : pm(i); return Math.min(1, s); }, { lift: true });
def(['POISSON.DIST', 'POISSON'], 3, 3, ([k, m, cum]) => { k = Math.floor(N(k)); m = N(m); if ([k, m].some(isErr)) return E.VALUE; if (k < 0 || m < 0) return E.NUM; const pm = i => Math.exp(-m + i * Math.log(m || 1e-300) - lgam(i + 1)); if (!cum) return pm(k); let s = 0; for (let i = 0; i <= k; i++) s += pm(i); return Math.min(1, s); }, { lift: true });
def(['EXPON.DIST', 'EXPONDIST'], 3, 3, ([x, l, cum]) => { x = N(x); l = N(l); if ([x, l].some(isErr)) return E.VALUE; if (x < 0 || l <= 0) return E.NUM; return cum ? 1 - Math.exp(-l * x) : l * Math.exp(-l * x); }, { lift: true });
def('CONFIDENCE.NORM', 3, 3, ([a, s, n]) => { a = N(a); s = N(s); n = N(n); if ([a, s, n].some(isErr)) return E.VALUE; if (a <= 0 || a >= 1 || s <= 0 || n < 1) return E.NUM; return -ninv(a / 2) * s / Math.sqrt(n); }, { lift: true });
export { ncdf, ninv, erf };
