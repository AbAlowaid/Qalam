// Text functions, including number-to-words in Arabic and English (SPELLNUMBER / تفقيط).
import { def, N, S, B, optNum, collectValues, arr, isArr, wildcardRegex, E, XlArray, RangeRef, isErr, toNum, toStr } from './fnutil.js';
import { formatValue } from './numfmt.js';
import { parseNumber, parseDateText, parseTimeText, normalizeDigits } from './values.js';

const L = { lift: true };
def('LEN', 1, 1, ([t]) => [...S(t)].length, L);
def('LOWER', 1, 1, ([t]) => S(t).toLowerCase(), L);
def('UPPER', 1, 1, ([t]) => S(t).toUpperCase(), L);
def('PROPER', 1, 1, ([t]) => S(t).toLowerCase().replace(/(^|[^\p{L}\p{N}'])(\p{L})/gu, (m, a, b) => a + b.toUpperCase()), L);
def('TRIM', 1, 1, ([t]) => S(t).replace(/^ +| +$/g, '').replace(/ {2,}/g, ' '), L);
def('CLEAN', 1, 1, ([t]) => S(t).replace(/[\u0000-\u001F]/g, ''), L);
def('LEFT', 1, 2, ([t, n]) => { n = optNum(n, 1); if (isErr(n)) return n; if (n < 0) return E.VALUE; return [...S(t)].slice(0, Math.trunc(n)).join(''); }, L);
def('RIGHT', 1, 2, ([t, n]) => { n = optNum(n, 1); if (isErr(n)) return n; if (n < 0) return E.VALUE; const c = [...S(t)]; return n === 0 ? '' : c.slice(-Math.trunc(n)).join(''); }, L);
def('MID', 3, 3, ([t, s, n]) => { s = N(s); n = N(n); if (isErr(s)) return s; if (isErr(n)) return n; if (s < 1 || n < 0) return E.VALUE; return [...S(t)].slice(Math.trunc(s) - 1, Math.trunc(s) - 1 + Math.trunc(n)).join(''); }, L);
def('REPT', 2, 2, ([t, n]) => { n = N(n); if (isErr(n)) return n; if (n < 0) return E.VALUE; const s = S(t); if (s.length * n > 32767) return E.VALUE; return s.repeat(Math.trunc(n)); }, L);
def('EXACT', 2, 2, ([a, b]) => S(a) === S(b), L);
def('CHAR', 1, 1, ([n]) => { n = N(n); if (isErr(n)) return n; return n < 1 || n > 255 ? E.VALUE : String.fromCharCode(Math.trunc(n)); }, L);
def('UNICHAR', 1, 1, ([n]) => { n = N(n); if (isErr(n)) return n; try { return String.fromCodePoint(Math.trunc(n)); } catch { return E.VALUE; } }, L);
def(['CODE', 'UNICODE'], 1, 1, ([t]) => { const s = S(t); return s ? s.codePointAt(0) : E.VALUE; }, L);
def('T', 1, 1, ([v]) => (typeof v === 'string' ? v : ''), { lift: true, errOK: true });
def('FIND', 2, 3, ([f, t, s]) => { s = optNum(s, 1); if (isErr(s)) return s; const T = S(t); if (s < 1 || s > T.length + 1) return E.VALUE; const i = T.indexOf(S(f), s - 1); return i < 0 ? E.VALUE : i + 1; }, L);
def('SEARCH', 2, 3, ([f, t, s]) => { s = optNum(s, 1); if (isErr(s)) return s; const T = S(t); if (s < 1 || s > T.length + 1) return E.VALUE; const re = wildcardRegex(S(f)); const src = re.source.slice(1, -1); const m = new RegExp(src, 'i').exec(T.slice(s - 1)); return m ? m.index + s : E.VALUE; }, L);
def('SUBSTITUTE', 3, 4, ([t, o, n, k]) => { const T = S(t), O = S(o), Nn = S(n); if (!O) return T; if (k === undefined) return T.split(O).join(Nn); k = N(k); if (isErr(k)) return k; let i = -1, c = 0; for (;;) { i = T.indexOf(O, i + 1); if (i < 0) return T; if (++c === k) return T.slice(0, i) + Nn + T.slice(i + O.length); } }, L);
def('REPLACE', 4, 4, ([t, s, n, r]) => { s = N(s); n = N(n); if (isErr(s)) return s; if (isErr(n)) return n; if (s < 1 || n < 0) return E.VALUE; const c = [...S(t)]; return c.slice(0, s - 1).join('') + S(r) + c.slice(s - 1 + n).join(''); }, L);
def('CONCATENATE', 1, 255, a => { let s = ''; for (const x of a) { if (isErr(x)) return x; s += S(x); } return s; }, L);
def('CONCAT', 1, 255, (a, ctx) => { let s = ''; for (const v of collectValues(ctx, a)) { if (isErr(v)) return v; s += S(v); } return s; });
def('TEXTJOIN', 3, 255, (a, ctx) => { const d = S(a[0]); const ig = B(a[1]); const vals = collectValues(ctx, a.slice(2)); const out = []; for (const v of vals) { if (isErr(v)) return v; if (ig && (v === null || v === '')) continue; out.push(S(v)); } return out.join(d); });
def('JOIN', 2, 255, (a, ctx) => { const d = S(a[0]); return collectValues(ctx, a.slice(1)).filter(v => v !== null && v !== '').map(S).join(d); });
def('VALUE', 1, 1, ([v]) => { if (typeof v === 'number') return v; const s = S(v).trim(); const n = parseNumber(s); if (!Number.isNaN(n)) return n; const d = parseDateText(s); if (d !== null) return d; const t = parseTimeText(s); return t !== null ? t : E.VALUE; }, L);
def('NUMBERVALUE', 1, 3, ([t, dec, grp]) => { let s = S(t).replace(/\s/g, ''); const d = dec === undefined ? '.' : S(dec), g = grp === undefined ? ',' : S(grp); if (g) s = s.split(g).join(''); if (d && d !== '.') s = s.split(d).join('.'); const pct = (s.match(/%+$/) || [''])[0].length; s = s.replace(/%+$/, ''); const n = parseNumber(s); return Number.isNaN(n) ? E.VALUE : n / Math.pow(100, pct); }, L);
def('TEXT', 2, 2, ([v, f]) => { if (typeof v === 'string') { const n = parseNumber(v); if (!Number.isNaN(n) && v.trim() !== '') v = n; } return formatValue(v, S(f), {}).text; }, L);
def('FIXED', 1, 3, ([v, d, nc]) => { v = N(v); d = optNum(d, 2); if (isErr(v)) return v; if (isErr(d)) return d; return formatValue(v, (nc ? '0' : '#,##0') + (d > 0 ? '.' + '0'.repeat(d) : ''), {}).text; }, L);
def('DOLLAR', 1, 2, ([v, d]) => { v = N(v); d = optNum(d, 2); if (isErr(v)) return v; return formatValue(v, '"$"#,##0' + (d > 0 ? '.' + '0'.repeat(d) : '') + ';("$"#,##0' + (d > 0 ? '.' + '0'.repeat(d) : '') + ')', {}).text; }, L);
def('TEXTBEFORE', 2, 6, ([t, d, k, mode, , ifn]) => { const T = S(t), D = S(d); k = optNum(k, 1); if (isErr(k)) return k; const ci = mode ? N(mode) === 1 : false; const hay = ci ? T.toLowerCase() : T, nd = ci ? D.toLowerCase() : D; if (!nd) return k > 0 ? '' : T; let i = -1; if (k > 0) { for (let c = 0; c < k; c++) { i = hay.indexOf(nd, i + 1); if (i < 0) break; } } else { i = hay.length; for (let c = 0; c < -k; c++) { i = hay.lastIndexOf(nd, i - 1); if (i < 0) break; } } return i < 0 ? (ifn !== undefined ? ifn : E.NA) : T.slice(0, i); }, L);
def('TEXTAFTER', 2, 6, ([t, d, k, mode, , ifn]) => { const T = S(t), D = S(d); k = optNum(k, 1); if (isErr(k)) return k; const ci = mode ? N(mode) === 1 : false; const hay = ci ? T.toLowerCase() : T, nd = ci ? D.toLowerCase() : D; if (!nd) return k > 0 ? T : ''; let i = -1; if (k > 0) { for (let c = 0; c < k; c++) { i = hay.indexOf(nd, i + 1); if (i < 0) break; } } else { i = hay.length; for (let c = 0; c < -k; c++) { i = hay.lastIndexOf(nd, i - 1); if (i < 0) break; } } return i < 0 ? (ifn !== undefined ? ifn : E.NA) : T.slice(i + D.length); }, L);
def('TEXTSPLIT', 2, 6, ([t, cd, rd, ignoreEmpty], ctx) => {
  const T = S(t); const cols = cd === undefined ? [] : arr(ctx, cd).data.map(S).filter(Boolean), rows = rd === undefined ? [] : arr(ctx, rd).data.map(S).filter(Boolean);
  const split = (s, ds) => { if (!ds.length) return [s]; const re = new RegExp(ds.map(x => x.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')).join('|')); let parts = s.split(re); return parts; };
  let rs = split(T, rows).map(r => split(r, cols)); if (ignoreEmpty) rs = rs.map(r => r.filter(x => x !== '')).filter(r => r.length);
  const w = Math.max(...rs.map(r => r.length)); const a = new XlArray(rs.length, w); rs.forEach((r, i) => { for (let j = 0; j < w; j++) a.set(i, j, j < r.length ? r[j] : E.NA); }); return a;
});
def('SPLIT', 2, 4, ([t, d, byEach, rmEmpty]) => { const T = S(t), D = S(d); const each = byEach === undefined ? true : B(byEach); const rm = rmEmpty === undefined ? true : B(rmEmpty); let parts = each ? T.split(new RegExp('[' + D.replace(/[\]\\^-]/g, '\\$&') + ']')) : T.split(D); if (rm) parts = parts.filter(x => x !== ''); const a = new XlArray(1, parts.length || 1); parts.forEach((p, i) => { const n = parseNumber(p); a.set(0, i, !Number.isNaN(n) && p.trim() !== '' ? n : p); }); return a; });
const rx = (s, flags = '') => { try { return new RegExp(s, flags); } catch { return null; } };
def('REGEXMATCH', 2, 2, ([t, p]) => { const r = rx(S(p)); return r ? r.test(S(t)) : E.VALUE; }, L);
def('REGEXEXTRACT', 2, 2, ([t, p]) => { const r = rx(S(p)); if (!r) return E.VALUE; const m = r.exec(S(t)); return m ? (m[1] !== undefined ? m[1] : m[0]) : E.NA; }, L);
def('REGEXREPLACE', 3, 3, ([t, p, rep]) => { const r = rx(S(p), 'g'); return r ? S(t).replace(r, S(rep).replace(/\\(\d)/g, '$$$1')) : E.VALUE; }, L);
def('ARRAYFORMULA', 1, 1, ([x]) => x);
def('TEXTLEN', 1, 1, ([t]) => [...S(t)].length, L);

// ---- Number to words ------------------------------------------------------------------------------------
const AR_UNITS_M = ['', 'واحد', 'اثنان', 'ثلاثة', 'أربعة', 'خمسة', 'ستة', 'سبعة', 'ثمانية', 'تسعة', 'عشرة', 'أحد عشر', 'اثنا عشر', 'ثلاثة عشر', 'أربعة عشر', 'خمسة عشر', 'ستة عشر', 'سبعة عشر', 'ثمانية عشر', 'تسعة عشر'];
const AR_UNITS_F = ['', 'واحدة', 'اثنتان', 'ثلاث', 'أربع', 'خمس', 'ست', 'سبع', 'ثماني', 'تسع', 'عشر', 'إحدى عشرة', 'اثنتا عشرة', 'ثلاث عشرة', 'أربع عشرة', 'خمس عشرة', 'ست عشرة', 'سبع عشرة', 'ثماني عشرة', 'تسع عشرة'];
const AR_TENS = ['', '', 'عشرون', 'ثلاثون', 'أربعون', 'خمسون', 'ستون', 'سبعون', 'ثمانون', 'تسعون'];
const AR_HUND = ['', 'مئة', 'مئتان', 'ثلاثمئة', 'أربعمئة', 'خمسمئة', 'ستمئة', 'سبعمئة', 'ثمانمئة', 'تسعمئة'];
const AR_SCALES = [null, ['ألف', 'ألفان', 'آلاف', 'ألفاً'], ['مليون', 'مليونان', 'ملايين', 'مليوناً'], ['مليار', 'ملياران', 'مليارات', 'ملياراً']];
function arGroup(n, fem) { // 1..999
  const h = Math.floor(n / 100), r = n % 100, parts = [];
  if (h) parts.push(AR_HUND[h]);
  if (r) {
    const U = fem ? AR_UNITS_F : AR_UNITS_M;
    if (r < 20) parts.push(U[r]);
    else { const t = Math.floor(r / 10), u = r % 10; parts.push(u ? U[u] + ' و' + AR_TENS[t] : AR_TENS[t]); }
  }
  return parts.join(' و');
}
export function arabicWords(n, fem = false) {
  n = Math.floor(n); if (n === 0) return 'صفر';
  const groups = []; let k = 0; while (n > 0 && k < 4) { groups.push(n % 1000); n = Math.floor(n / 1000); k++; }
  const out = [];
  for (let i = groups.length - 1; i >= 0; i--) {
    const g = groups[i]; if (!g) continue;
    if (i === 0) { out.push(arGroup(g, fem)); continue; }
    const sc = AR_SCALES[i];
    if (g === 1) out.push(sc[0]); else if (g === 2) out.push(sc[1]);
    else if (g >= 3 && g <= 10) out.push(arGroup(g, false) + ' ' + sc[2]);
    else out.push(arGroup(g, false) + ' ' + (g % 100 >= 11 || g % 100 === 0 && false ? sc[3] : g % 100 >= 3 && g % 100 <= 10 ? sc[2] : sc[0]));
  }
  return out.join(' و');
}
const EN_U = ['', 'one', 'two', 'three', 'four', 'five', 'six', 'seven', 'eight', 'nine', 'ten', 'eleven', 'twelve', 'thirteen', 'fourteen', 'fifteen', 'sixteen', 'seventeen', 'eighteen', 'nineteen'];
const EN_T = ['', '', 'twenty', 'thirty', 'forty', 'fifty', 'sixty', 'seventy', 'eighty', 'ninety'];
export function englishWords(n) {
  n = Math.floor(n); if (n === 0) return 'zero';
  const g3 = x => { const h = Math.floor(x / 100), r = x % 100; let s = h ? EN_U[h] + ' hundred' : ''; if (r) { if (s) s += ' '; s += r < 20 ? EN_U[r] : EN_T[Math.floor(r / 10)] + (r % 10 ? '-' + EN_U[r % 10] : ''); } return s; };
  const sc = ['', ' thousand', ' million', ' billion', ' trillion']; const out = []; let k = 0;
  while (n > 0) { const g = n % 1000; if (g) out.unshift(g3(g) + sc[k]); n = Math.floor(n / 1000); k++; }
  return out.join(' ');
}
// Currency nouns: [singular, dual, plural] for the main and the fractional unit, plus gender of each (true = feminine) and decimals.
const CUR = {
  SAR: { main: ['ريال', 'ريالان', 'ريالات'], sub: ['هللة', 'هللتان', 'هللات'], subFem: true, dec: 2, en: ['riyal', 'riyals', 'halala', 'halalas'] },
  AED: { main: ['درهم', 'درهمان', 'دراهم'], sub: ['فلس', 'فلسان', 'فلوس'], dec: 2, en: ['dirham', 'dirhams', 'fils', 'fils'] },
  EGP: { main: ['جنيه', 'جنيهان', 'جنيهات'], sub: ['قرش', 'قرشان', 'قروش'], dec: 2, en: ['pound', 'pounds', 'piastre', 'piastres'] },
  KWD: { main: ['دينار', 'ديناران', 'دنانير'], sub: ['فلس', 'فلسان', 'فلوس'], dec: 3, en: ['dinar', 'dinars', 'fils', 'fils'] },
  QAR: { main: ['ريال', 'ريالان', 'ريالات'], sub: ['درهم', 'درهمان', 'دراهم'], dec: 2, en: ['riyal', 'riyals', 'dirham', 'dirhams'] },
  USD: { main: ['دولار', 'دولاران', 'دولارات'], sub: ['سنت', 'سنتان', 'سنتات'], dec: 2, en: ['dollar', 'dollars', 'cent', 'cents'] },
  EUR: { main: ['يورو', 'يورو', 'يورو'], sub: ['سنت', 'سنتان', 'سنتات'], dec: 2, en: ['euro', 'euros', 'cent', 'cents'] },
};
function arNoun(n, forms, words) { // words(n) = number words; returns "<count> <noun>"
  if (n === 1) return forms[0] + ' واحد';
  if (n === 2) return forms[1];
  const w = words(n);
  const last = n % 100;
  if (n < 11 || (last >= 3 && last <= 10)) return w + ' ' + forms[2];
  const tan = n >= 11 && last !== 0 && last !== 1 && last !== 2 ? (forms[0].endsWith('ة') ? 'ً' : 'اً') : '';
  return w + ' ' + forms[0] + tan;
}
export function spellNumber(v, lang = 'ar', cur = '') {
  if (!isFinite(v)) return E.VALUE;
  const neg = v < 0; v = Math.abs(v);
  const c = CUR[String(cur).toUpperCase()];
  if (!c) { const w = Math.floor(v) === v ? null : null; void w; }
  const dec = c ? c.dec : 0;
  let whole = Math.floor(v + 1e-9), frac = c ? Math.round((v - whole) * Math.pow(10, dec)) : 0;
  if (frac >= Math.pow(10, dec) && c) { whole += 1; frac = 0; }
  if (whole >= 1e15) return E.NUM;
  if (lang === 'en') {
    let s = englishWords(whole);
    if (c) { s += ' ' + (whole === 1 ? c.en[0] : c.en[1]); if (frac) s += ' and ' + englishWords(frac) + ' ' + (frac === 1 ? c.en[2] : c.en[3]); s += ' only'; }
    else if (v !== whole) { const ds = String(v).split('.')[1] || ''; s += ' point ' + ds.split('').map(d => EN_U[+d] || 'zero').join(' '); }
    s = (neg ? 'minus ' : '') + s; return s.charAt(0).toUpperCase() + s.slice(1);
  }
  let s;
  if (c) {
    s = whole === 0 && frac ? '' : arNoun(whole, c.main, n => arabicWords(n, false));
    if (frac) s += (s ? ' و' : '') + arNoun(frac, c.sub, n => arabicWords(n, !!c.subFem));
    if (!s) s = 'صفر ' + c.main[0];
    s = 'فقط ' + s + ' لا غير';
  } else {
    s = arabicWords(whole, false);
    if (v !== whole) { const ds = String(v).split('.')[1] || ''; s += ' فاصلة ' + ds.split('').map(d => AR_UNITS_M[+d] || 'صفر').join(' '); }
  }
  return (neg ? 'سالب ' : '') + s;
}
def(['SPELLNUMBER', 'تفقيط', 'NUMBERTOWORDS'], 1, 3, ([v, lang, cur]) => { v = N(v); if (isErr(v)) return v; let l = lang === undefined ? 'ar' : S(lang).toLowerCase(); let c = cur === undefined ? '' : S(cur); if (/^[A-Za-z]{3}$/.test(l) && cur === undefined) { c = l; l = 'ar'; } return spellNumber(v, l.startsWith('en') ? 'en' : 'ar', c); }, L);
