// Date, time (including Hijri / Umm al-Qura) and financial functions.
import { def, N, S, B, optNum, collectNumbers, numbersOf, arr, E, XlArray, RangeRef, isErr, toNum } from './fnutil.js';
import { dateSerial, ymdFromSerial, nowSerial, todaySerial, parseDateText, parseTimeText, timeParts } from './values.js';
import { formatValue, hijriParts } from './numfmt.js';

const L = { lift: true };
const D = v => { const n = N(v); return isErr(n) ? n : Math.floor(n); };

def('NOW', 0, 0, () => nowSerial()); def('TODAY', 0, 0, () => todaySerial());
def('DATE', 3, 3, ([y, m, d]) => { y = D(y); m = D(m); d = D(d); if (isErr(y)) return y; if (isErr(m)) return m; if (isErr(d)) return d; if (y >= 0 && y < 1900) y += 1900; if (y < 0 || y > 9999) return E.NUM; return dateSerial(y, m, d); }, L);
def('TIME', 3, 3, ([h, m, s]) => { h = D(h); m = D(m); s = D(s); if ([h, m, s].some(isErr)) return E.VALUE; const t = (h * 3600 + m * 60 + s) / 86400; return t < 0 ? E.NUM : t - Math.floor(t); }, L);
def('YEAR', 1, 1, ([v]) => { v = N(v); return isErr(v) ? v : v < 0 ? E.NUM : ymdFromSerial(v).y; }, L);
def('MONTH', 1, 1, ([v]) => { v = N(v); return isErr(v) ? v : v < 0 ? E.NUM : ymdFromSerial(v).m; }, L);
def('DAY', 1, 1, ([v]) => { v = N(v); return isErr(v) ? v : v < 0 ? E.NUM : ymdFromSerial(v).d; }, L);
def('HOUR', 1, 1, ([v]) => { v = N(v); return isErr(v) ? v : timeParts(v).h; }, L);
def('MINUTE', 1, 1, ([v]) => { v = N(v); return isErr(v) ? v : timeParts(v).mi; }, L);
def('SECOND', 1, 1, ([v]) => { v = N(v); return isErr(v) ? v : timeParts(v).s; }, L);
def('DATEVALUE', 1, 1, ([v]) => { const d = parseDateText(S(v)); return d === null ? E.VALUE : Math.floor(d); }, L);
def('TIMEVALUE', 1, 1, ([v]) => { const s = S(v).trim(); const t = parseTimeText(s); if (t !== null) return t; const d = parseDateText(s); return d === null ? E.VALUE : d - Math.floor(d); }, L);
def('WEEKDAY', 1, 2, ([v, t]) => { v = N(v); t = optNum(t, 1); if (isErr(v)) return v; if (isErr(t)) return t; const dow = (ymdFromSerial(v).dow + (v < 61 && v >= 1 ? 0 : 0)); if (t === 1) return dow + 1; if (t === 2) return ((dow + 6) % 7) + 1; if (t === 3) return (dow + 6) % 7; if (t >= 11 && t <= 17) { const start = t - 11; return ((dow - start + 7) % 7) + 1; } return E.NUM; }, L);
const isoWeek = serial => { const { y, m, d } = ymdFromSerial(serial); const dt = new Date(Date.UTC(y, m - 1, d)); const dn = (dt.getUTCDay() + 6) % 7; dt.setUTCDate(dt.getUTCDate() - dn + 3); const fy = new Date(Date.UTC(dt.getUTCFullYear(), 0, 4)); return 1 + Math.round(((dt - fy) / 86400000 - 3 + ((fy.getUTCDay() + 6) % 7)) / 7); };
def('ISOWEEKNUM', 1, 1, ([v]) => { v = N(v); return isErr(v) ? v : isoWeek(Math.floor(v)); }, L);
def('WEEKNUM', 1, 2, ([v, t]) => { v = N(v); t = optNum(t, 1); if (isErr(v)) return v; if (t === 21) return isoWeek(Math.floor(v)); const { y } = ymdFromSerial(v); const jan1 = dateSerial(y, 1, 1); const start = t === 2 || t === 11 ? 1 : t >= 12 && t <= 17 ? t - 11 : 0; const jd = ymdFromSerial(jan1).dow; const off = (jd - start + 7) % 7; return Math.floor((Math.floor(v) - jan1 + off) / 7) + 1; }, L);
const addMonths = (serial, k) => { const { y, m, d } = ymdFromSerial(serial); const tot = y * 12 + (m - 1) + k; const ny = Math.floor(tot / 12), nm = tot % 12 + 1; const dim = new Date(Date.UTC(ny, nm, 0)).getUTCDate(); return dateSerial(ny, nm, Math.min(d, dim)); };
def('EDATE', 2, 2, ([s, k]) => { s = D(s); k = D(k); if (isErr(s)) return s; if (isErr(k)) return k; return addMonths(s, k); }, L);
def('EOMONTH', 2, 2, ([s, k]) => { s = D(s); k = D(k); if (isErr(s)) return s; if (isErr(k)) return k; const { y, m } = ymdFromSerial(addMonths(s, k)); return dateSerial(y, m + 1, 0); }, L);
def('DAYS', 2, 2, ([e, s]) => { e = D(e); s = D(s); if (isErr(e)) return e; if (isErr(s)) return s; return e - s; }, L);
def('DAYS360', 2, 3, ([a, b, eu]) => { a = D(a); b = D(b); if (isErr(a)) return a; if (isErr(b)) return b; const x = ymdFromSerial(a), y = ymdFromSerial(b); let d1 = x.d, d2 = y.d; if (eu) { if (d1 === 31) d1 = 30; if (d2 === 31) d2 = 30; } else { const last = (yy, mm, dd) => dd === new Date(Date.UTC(yy, mm, 0)).getUTCDate(); if (x.m === 2 && last(x.y, 2, x.d)) d1 = 30; if (d2 === 31 && d1 >= 30) d2 = 30; if (d1 === 31) d1 = 30; } return (y.y - x.y) * 360 + (y.m - x.m) * 30 + (d2 - d1); }, L);
def('DATEDIF', 3, 3, ([a, b, u]) => {
  a = D(a); b = D(b); if (isErr(a)) return a; if (isErr(b)) return b; if (a > b) return E.NUM;
  const x = ymdFromSerial(a), y = ymdFromSerial(b); const U = S(u).toUpperCase();
  let months = (y.y - x.y) * 12 + (y.m - x.m) - (y.d < x.d ? 1 : 0);
  switch (U) {
    case 'D': return b - a; case 'M': return months; case 'Y': return Math.floor(months / 12);
    case 'MD': { let d = y.d - x.d; if (d < 0) { const pm = new Date(Date.UTC(y.y, y.m - 1, 0)).getUTCDate(); d += pm; } return d; }
    case 'YM': return months % 12;
    case 'YD': { let ay = dateSerial(y.y, x.m, x.d); if (ay > b) ay = dateSerial(y.y - 1, x.m, x.d); return b - ay; }
    default: return E.NUM;
  }
}, L);
const holidaySet = (ctx, h) => { const s = new Set(); if (h !== undefined) for (const v of arr(ctx, h).data) if (typeof v === 'number') s.add(Math.floor(v)); return s; };
const weekendMask = w => { if (w === undefined) return [0, 6]; if (typeof w === 'string' && /^[01]{7}$/.test(w)) { const out = []; for (let i = 0; i < 7; i++) if (w[i] === '1') out.push((i + 1) % 7); return out; } const n = Math.trunc(Number(w)); const t = { 1: [6, 0], 2: [0, 1], 3: [1, 2], 4: [2, 3], 5: [3, 4], 6: [4, 5], 7: [5, 6], 11: [0], 12: [1], 13: [2], 14: [3], 15: [4], 16: [5], 17: [6] }; return t[n] || [0, 6]; };
// Saudi / Gulf weekend is Friday-Saturday: use NETWORKDAYS.INTL(a, b, 7) or WORKDAY.INTL(a, n, 7).
function netdays(ctx, a, b, wk, hol) { a = D(a); b = D(b); if (isErr(a)) return a; if (isErr(b)) return b; const we = new Set(weekendMask(wk)); const h = holidaySet(ctx, hol); const sg = a <= b ? 1 : -1; let n = 0; for (let d = a; sg > 0 ? d <= b : d >= b; d += sg) { if (!we.has(ymdFromSerial(d).dow) && !h.has(d)) n++; } return n * sg; }
def('NETWORKDAYS', 2, 3, ([a, b, h], ctx) => netdays(ctx, a, b, undefined, h));
def('NETWORKDAYS.INTL', 2, 4, ([a, b, w, h], ctx) => netdays(ctx, a, b, w, h));
function workday(ctx, s, n, wk, hol) { s = D(s); n = D(n); if (isErr(s)) return s; if (isErr(n)) return n; const we = new Set(weekendMask(wk)); const h = holidaySet(ctx, hol); const sg = n >= 0 ? 1 : -1; let left = Math.abs(n), d = s; while (left > 0) { d += sg; if (!we.has(ymdFromSerial(d).dow) && !h.has(d)) left--; } return d; }
def('WORKDAY', 2, 3, ([s, n, h], ctx) => workday(ctx, s, n, undefined, h));
def('WORKDAY.INTL', 2, 4, ([s, n, w, h], ctx) => workday(ctx, s, n, w, h));
def('YEARFRAC', 2, 3, ([a, b, basis]) => { a = N(a); b = N(b); basis = optNum(basis, 0); if (isErr(a)) return a; if (isErr(b)) return b; if (a > b) [a, b] = [b, a]; a = Math.floor(a); b = Math.floor(b); const x = ymdFromSerial(a), y = ymdFromSerial(b); if (basis === 0 || basis === 4) { let d1 = Math.min(x.d, 30), d2 = y.d; if (d2 === 31 && d1 >= 30) d2 = 30; return ((y.y - x.y) * 360 + (y.m - x.m) * 30 + (d2 - d1)) / 360; } if (basis === 2) return (b - a) / 360; if (basis === 3) return (b - a) / 365; const leap = yy => (yy % 4 === 0 && yy % 100 !== 0) || yy % 400 === 0; const yrs = y.y - x.y + 1; let tot = 0; for (let yy = x.y; yy <= y.y; yy++) tot += leap(yy) ? 366 : 365; return (b - a) / (tot / yrs); }, L);

// Hijri (Umm al-Qura)
def('HIJRIYEAR', 1, 1, ([v]) => { v = N(v); return isErr(v) ? v : hijriParts(v).y; }, L);
def('HIJRIMONTH', 1, 1, ([v]) => { v = N(v); return isErr(v) ? v : hijriParts(v).m; }, L);
def('HIJRIDAY', 1, 1, ([v]) => { v = N(v); return isErr(v) ? v : hijriParts(v).d; }, L);
export function hijriToSerial(y, m, d) {
  y += Math.floor((m - 1) / 12); m = ((m - 1) % 12 + 12) % 12 + 1;
  let s = Math.round(dateSerial(622, 7, 16) + (y - 1) * 354.36707 + (m - 1) * 29.530588);
  for (let i = 0; i < 60; i++) {
    const p = hijriParts(s); const diff = (y - p.y) * 12 + (m - p.m);
    if (diff === 0) return s - p.d + d;
    s += Math.sign(diff) * Math.max(1, Math.round(Math.abs(diff) * 29.5));
  }
  return E.NUM;
}
def('HIJRIDATE', 3, 3, ([y, m, d]) => { y = D(y); m = D(m); d = D(d); if ([y, m, d].some(isErr)) return E.VALUE; return hijriToSerial(y, m, d); }, L);
def('HIJRI', 1, 2, ([v, f]) => { v = N(v); if (isErr(v)) return v; return formatValue(v, '[$-hijri]' + (f === undefined ? 'dd/mm/yyyy' : S(f)), {}).text; }, L);

// ---- Financial ---------------------------------------------------------------------------------------------------------------------
const pmtF = (r, n, pv, fv, t) => (r === 0 ? -(pv + fv) / n : -(pv * Math.pow(1 + r, n) + fv) * r / ((1 + r * t) * (Math.pow(1 + r, n) - 1)));
const fvF = (r, n, pmt, pv, t) => (r === 0 ? -(pv + pmt * n) : -(pv * Math.pow(1 + r, n) + pmt * (1 + r * t) * (Math.pow(1 + r, n) - 1) / r));
const nums = (a, d = []) => { const out = []; for (let i = 0; i < d.length; i++) { const v = a[i] === undefined ? d[i] : N(a[i]); if (isErr(v)) return v; out.push(v); } return out; };
def('PMT', 3, 5, a => { const p = nums(a, [0, 0, 0, 0, 0]); if (isErr(p)) return p; return pmtF(p[0], p[1], p[2], p[3], p[4] ? 1 : 0); }, L);
def('FV', 3, 5, a => { const p = nums(a, [0, 0, 0, 0, 0]); if (isErr(p)) return p; return fvF(p[0], p[1], p[2], p[3], p[4] ? 1 : 0); }, L);
def('PV', 3, 5, a => { const p = nums(a, [0, 0, 0, 0, 0]); if (isErr(p)) return p; const [r, n, pmt, fv, t] = p; return r === 0 ? -(fv + pmt * n) : -(fv + pmt * (1 + r * (t ? 1 : 0)) * (Math.pow(1 + r, n) - 1) / r) / Math.pow(1 + r, n); }, L);
def('NPER', 3, 5, a => { const p = nums(a, [0, 0, 0, 0, 0]); if (isErr(p)) return p; const [r, pmt, pv, fv, t0] = p; const t = t0 ? 1 : 0; if (r === 0) return pmt === 0 ? E.NUM : -(pv + fv) / pmt; const k = pmt * (1 + r * t); const x = (k - fv * r) / (k + pv * r); return x <= 0 ? E.NUM : Math.log(x) / Math.log(1 + r); }, L);
def('IPMT', 4, 6, a => { const p = nums(a, [0, 0, 0, 0, 0, 0]); if (isErr(p)) return p; const [r, per, n, pv, fv, t0] = p; const t = t0 ? 1 : 0; if (per < 1 || per > n) return E.NUM; const pmt = pmtF(r, n, pv, fv, t); const bal = fvF(r, per - 1, pmt, pv, t); let ip = -bal * r; if (t) ip = per === 1 ? 0 : ip / (1 + r); return ip; }, L);
def('PPMT', 4, 6, a => { const p = nums(a, [0, 0, 0, 0, 0, 0]); if (isErr(p)) return p; const [r, per, n, pv, fv, t0] = p; const t = t0 ? 1 : 0; if (per < 1 || per > n) return E.NUM; const pmt = pmtF(r, n, pv, fv, t); const bal = fvF(r, per - 1, pmt, pv, t); let ip = -bal * r; if (t) ip = per === 1 ? 0 : ip / (1 + r); return pmt - ip; }, L);
def('RATE', 3, 6, a => { const p = nums(a, [0, 0, 0, 0, 0, 0.1]); if (isErr(p)) return p; const [n, pmt, pv, fv, t0, g] = p; const t = t0 ? 1 : 0; const f = r => (r === 0 ? pv + pmt * n + fv : pv * Math.pow(1 + r, n) + pmt * (1 + r * t) * (Math.pow(1 + r, n) - 1) / r + fv); let r = g; for (let i = 0; i < 100; i++) { const y = f(r), h = 1e-7, d = (f(r + h) - y) / h; if (!isFinite(d) || d === 0) break; const nr = r - y / d; if (Math.abs(nr - r) < 1e-12) return nr; r = nr; } return E.NUM; }, L);
def('NPV', 2, 255, (a, ctx) => { const r = N(a[0]); if (isErr(r)) return r; const v = collectNumbers(ctx, a.slice(1)); if (isErr(v)) return v; return v.reduce((s, x, i) => s + x / Math.pow(1 + r, i + 1), 0); });
const irrOf = (v, g) => { const f = r => v.reduce((s, x, i) => s + x / Math.pow(1 + r, i), 0); let r = g; for (let i = 0; i < 200; i++) { const y = f(r), h = 1e-7, d = (f(r + h) - y) / h; if (!isFinite(d) || d === 0) break; const nr = r - y / d; if (nr <= -1) { r = (r - 0.99) / 2; continue; } if (Math.abs(nr - r) < 1e-12) return nr; r = nr; } let lo = -0.99, hi = 10; if (f(lo) * f(hi) > 0) return null; for (let i = 0; i < 200; i++) { const m = (lo + hi) / 2; if (f(lo) * f(m) <= 0) hi = m; else lo = m; } return (lo + hi) / 2; };
def('IRR', 1, 2, ([v, g], ctx) => { const n = numbersOf(ctx, v); if (!n.some(x => x > 0) || !n.some(x => x < 0)) return E.NUM; const r = irrOf(n, g === undefined ? 0.1 : N(g)); return r === null ? E.NUM : r; });
const xarr = (ctx, v, d) => { const a = numbersOf(ctx, v), b = numbersOf(ctx, d); return a.length === b.length ? [a, b] : null; };
def('XNPV', 3, 3, ([r, v, d], ctx) => { r = N(r); if (isErr(r)) return r; const p = xarr(ctx, v, d); if (!p) return E.NUM; const [vs, ds] = p; return vs.reduce((s, x, i) => s + x / Math.pow(1 + r, (ds[i] - ds[0]) / 365), 0); });
def('XIRR', 2, 3, ([v, d, g], ctx) => { const p = xarr(ctx, v, d); if (!p) return E.NUM; const [vs, ds] = p; if (!vs.some(x => x > 0) || !vs.some(x => x < 0)) return E.NUM; const f = r => vs.reduce((s, x, i) => s + x / Math.pow(1 + r, (ds[i] - ds[0]) / 365), 0); let r = g === undefined ? 0.1 : N(g); for (let i = 0; i < 200; i++) { const y = f(r), h = 1e-7, dd = (f(r + h) - y) / h; if (!isFinite(dd) || dd === 0) break; const nr = r - y / dd; if (nr <= -1) { r = (r - 0.99) / 2; continue; } if (Math.abs(nr - r) < 1e-10) return nr; r = nr; } return E.NUM; });
def('MIRR', 3, 3, ([v, fr, rr], ctx) => { const n = numbersOf(ctx, v); fr = N(fr); rr = N(rr); const k = n.length; let pos = 0, neg = 0; n.forEach((x, i) => { if (x > 0) pos += x * Math.pow(1 + rr, k - 1 - i); else neg += x / Math.pow(1 + fr, i); }); if (!pos || !neg) return E.DIV0; return Math.pow(-pos / neg, 1 / (k - 1)) - 1; });
def('SLN', 3, 3, ([c, s, l]) => { c = N(c); s = N(s); l = N(l); if ([c, s, l].some(isErr)) return E.VALUE; return l === 0 ? E.DIV0 : (c - s) / l; }, L);
def('SYD', 4, 4, ([c, s, l, p]) => { c = N(c); s = N(s); l = N(l); p = N(p); if ([c, s, l, p].some(isErr)) return E.VALUE; return (c - s) * (l - p + 1) * 2 / (l * (l + 1)); }, L);
def('DB', 4, 5, ([c, s, l, p, m]) => { c = N(c); s = N(s); l = N(l); p = N(p); m = m === undefined ? 12 : N(m); const r = Math.round((1 - Math.pow(s / c, 1 / l)) * 1000) / 1000; let tot = 0, dep = 0; for (let i = 1; i <= p; i++) { if (i === 1) dep = c * r * m / 12; else if (i === l + 1) dep = (c - tot) * r * (12 - m) / 12; else dep = (c - tot) * r; tot += dep; } return dep; }, L);
def('DDB', 4, 5, ([c, s, l, p, f]) => { c = N(c); s = N(s); l = N(l); p = N(p); f = f === undefined ? 2 : N(f); let tot = 0, dep = 0; for (let i = 1; i <= p; i++) { dep = Math.min((c - tot) * (f / l), Math.max(0, c - s - tot)); tot += dep; } return dep; }, L);
def('EFFECT', 2, 2, ([r, n]) => { r = N(r); n = Math.trunc(N(n)); if (isErr(r) || isErr(n)) return E.VALUE; if (r <= 0 || n < 1) return E.NUM; return Math.pow(1 + r / n, n) - 1; }, L);
def('NOMINAL', 2, 2, ([r, n]) => { r = N(r); n = Math.trunc(N(n)); if (isErr(r) || isErr(n)) return E.VALUE; if (r <= 0 || n < 1) return E.NUM; return n * (Math.pow(1 + r, 1 / n) - 1); }, L);
def('RRI', 3, 3, ([n, pv, fv]) => { n = N(n); pv = N(pv); fv = N(fv); if (n <= 0) return E.NUM; return Math.pow(fv / pv, 1 / n) - 1; }, L);
def('PDURATION', 3, 3, ([r, pv, fv]) => { r = N(r); pv = N(pv); fv = N(fv); if (r <= 0 || pv <= 0 || fv <= 0) return E.NUM; return Math.log(fv / pv) / Math.log(1 + r); }, L);
def('CUMIPMT', 6, 6, ([r, n, pv, s, e, t]) => { r = N(r); n = N(n); pv = N(pv); s = N(s); e = N(e); t = N(t) ? 1 : 0; if (r <= 0 || n <= 0 || pv <= 0 || s < 1 || e < s) return E.NUM; const pmt = pmtF(r, n, pv, 0, t); let sum = 0; for (let k = s; k <= e; k++) { const bal = fvF(r, k - 1, pmt, pv, t); let ip = -bal * r; if (t) ip = k === 1 ? 0 : ip / (1 + r); sum += ip; } return sum; }, L);
def('CUMPRINC', 6, 6, ([r, n, pv, s, e, t]) => { r = N(r); n = N(n); pv = N(pv); s = N(s); e = N(e); t = N(t) ? 1 : 0; if (r <= 0 || n <= 0 || pv <= 0 || s < 1 || e < s) return E.NUM; const pmt = pmtF(r, n, pv, 0, t); let sum = 0; for (let k = s; k <= e; k++) { const bal = fvF(r, k - 1, pmt, pv, t); let ip = -bal * r; if (t) ip = k === 1 ? 0 : ip / (1 + r); sum += pmt - ip; } return sum; }, L);
