// Number formats: Excel format codes ("#,##0.00", "0%", "yyyy-mm-dd", "[Red]-0;0", ...) plus Arabic names,
// Arabic-Indic digits and Hijri dates through private tags: [$-ar] [$-hijri] [$-arab].

import { ymdFromSerial, toArabicDigits, numToStr } from './values.js';

export const MONTHS_EN = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'];
export const MONTHS_AR = ['يناير', 'فبراير', 'مارس', 'أبريل', 'مايو', 'يونيو', 'يوليو', 'أغسطس', 'سبتمبر', 'أكتوبر', 'نوفمبر', 'ديسمبر'];
export const MONTHS_HIJRI = ['محرم', 'صفر', 'ربيع الأول', 'ربيع الآخر', 'جمادى الأولى', 'جمادى الآخرة', 'رجب', 'شعبان', 'رمضان', 'شوال', 'ذو القعدة', 'ذو الحجة'];
export const DAYS_EN = ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'];
export const DAYS_AR = ['الأحد', 'الاثنين', 'الثلاثاء', 'الأربعاء', 'الخميس', 'الجمعة', 'السبت'];

const COLORS = { black: '#000000', white: '#FFFFFF', red: '#D12B2B', green: '#0C8A3B', blue: '#1E50D0', magenta: '#B0229E', yellow: '#B8860B', cyan: '#0A8A99' };

// ---- Hijri (Umm al-Qura) via Intl -------------------------------------------------------------------
let hijriFmt = null; const hijriCache = new Map();
export function hijriParts(serial) {
  const day = Math.floor(serial);
  if (hijriCache.has(day)) return hijriCache.get(day);
  const { y, m, d } = ymdFromSerial(day);
  let out = null;
  try {
    hijriFmt = hijriFmt || new Intl.DateTimeFormat('en-u-ca-islamic-umalqura-nu-latn', { year: 'numeric', month: 'numeric', day: 'numeric', timeZone: 'UTC' });
    const dt = new Date(Date.UTC(2000, 0, 1)); dt.setUTCFullYear(y, m - 1, d);
    const p = {}; for (const x of hijriFmt.formatToParts(dt)) p[x.type] = x.value;
    out = { y: parseInt(p.year, 10), m: parseInt(p.month, 10), d: parseInt(p.day, 10) };
  } catch { out = { y, m, d }; }
  if (hijriCache.size > 5000) hijriCache.clear();
  hijriCache.set(day, out);
  return out;
}

// ---- Parsing a format code -----------------------------------------------------------------------------

const cache = new Map();

function splitSections(code) {
  const out = []; let cur = '', q = false, br = false;
  for (let i = 0; i < code.length; i++) {
    const ch = code[i];
    if (ch === '\\' && !q) { cur += ch + (code[++i] || ''); continue; }
    if (ch === '"') q = !q;
    else if (!q && ch === '[') br = true;
    else if (!q && ch === ']') br = false;
    if (ch === ';' && !q && !br) { out.push(cur); cur = ''; } else cur += ch;
  }
  out.push(cur);
  return out;
}

function parseSection(src) {
  const sec = { src, cond: null, color: null, tokens: [], kind: 'num', hijri: false, arabic: false, arabDigits: false, hasAmPm: false, general: false };
  let i = 0; const n = src.length; const T = sec.tokens;
  const lit = t => { const last = T[T.length - 1]; if (last && last.t === 'lit') last.v += t; else T.push({ t: 'lit', v: t }); };
  while (i < n) {
    const ch = src[i];
    if (ch === '"') { const j = src.indexOf('"', i + 1); const e = j < 0 ? n : j; lit(src.slice(i + 1, e)); i = e + 1; continue; }
    if (ch === '\\') { lit(src[i + 1] || ''); i += 2; continue; }
    if (ch === '_') { lit(' '); i += 2; continue; }
    if (ch === '*') { i += 2; continue; }
    if (ch === '[') {
      const j = src.indexOf(']', i); if (j < 0) { i++; continue; }
      const body = src.slice(i + 1, j); i = j + 1;
      const low = body.toLowerCase();
      if (COLORS[low]) { sec.color = COLORS[low]; continue; }
      let m;
      if ((m = /^color\s*(\d+)$/i.exec(body))) { sec.color = ['#000000', '#FFFFFF', '#D12B2B', '#0C8A3B', '#1E50D0', '#B8860B', '#B0229E', '#0A8A99'][(+m[1] - 1) % 8]; continue; }
      if ((m = /^(<=|>=|<>|<|>|=)\s*(-?[\d.]+)$/.exec(body))) { sec.cond = { op: m[1], v: parseFloat(m[2]) }; continue; }
      if (/^h+$/i.test(body)) { T.push({ t: 'el', u: 'h', n: body.length }); sec.kind = 'date'; continue; }
      if (/^m+$/i.test(body)) { T.push({ t: 'el', u: 'm', n: body.length }); sec.kind = 'date'; continue; }
      if (/^s+$/i.test(body)) { T.push({ t: 'el', u: 's', n: body.length }); sec.kind = 'date'; continue; }
      if (body[0] === '$') {
        const rest = body.slice(1);
        const dash = rest.indexOf('-');
        const sym = dash < 0 ? rest : rest.slice(0, dash);
        const loc = dash < 0 ? '' : rest.slice(dash + 1).toLowerCase();
        if (/hijri/.test(loc)) sec.hijri = true;
        if (/(^|[,\s])ar($|[,\s])/.test(loc) || /^ar/.test(loc) && !/hijri|arab$/.test(loc)) sec.arabic = true;
        if (/arab(ic)?-?digits?|^arab$/.test(loc)) sec.arabDigits = true;
        if (/^(ar|en)?-?hijri/.test(loc)) sec.hijri = true;
        if (sym) lit(sym);
        continue;
      }
      continue;
    }
    if (/[0#?]/.test(ch)) { T.push({ t: 'd', v: ch }); i++; continue; }
    if (ch === '.') { T.push({ t: 'dot' }); i++; continue; }
    if (ch === ',') { T.push({ t: 'comma' }); i++; continue; }
    if (ch === '%') { T.push({ t: 'pct' }); i++; continue; }
    if (ch === '@') { T.push({ t: 'text' }); sec.kind = 'text'; i++; continue; }
    if ((ch === 'E' || ch === 'e') && /[+-]/.test(src[i + 1] || '') && /[0#?]/.test(src[i + 2] || '')) { T.push({ t: 'exp', plus: src[i + 1] === '+' }); i += 2; continue; }
    if (src.startsWith('General', i) || src.startsWith('general', i)) { T.push({ t: 'general' }); sec.general = true; i += 7; continue; }
    if (/^[AaPp]\/[AaPp]/.test(src.slice(i, i + 3)) || /^AM\/PM/i.test(src.slice(i, i + 5))) {
      const long = /^AM\/PM/i.test(src.slice(i, i + 5)); const s = src.slice(i, i + (long ? 5 : 3));
      T.push({ t: 'ampm', v: s, long }); sec.hasAmPm = true; sec.kind = 'date'; i += s.length; continue;
    }
    if (/[ymdhsYMDHS]/.test(ch)) {
      let j = i; const lc = ch.toLowerCase(); while (j < n && src[j].toLowerCase() === lc) j++;
      T.push({ t: 'dt', u: lc, n: j - i }); sec.kind = 'date'; i = j; continue;
    }
    if (ch === '/') { T.push({ t: 'slash' }); i++; continue; }
    lit(ch); i++;
  }
  // sub-second: ".0" / ".00" right after seconds
  for (let k = 0; k < T.length - 1; k++) {
    if (T[k].t === 'dt' && T[k].u === 's' || T[k].t === 'el' && T[k].u === 's') {
      if (T[k + 1] && T[k + 1].t === 'dot' && T[k + 2] && T[k + 2].t === 'd' && T[k + 2].v === '0') {
        let c = 0, j = k + 2; while (T[j] && T[j].t === 'd' && T[j].v === '0') { c++; j++; }
        T.splice(k + 1, j - k - 1, { t: 'subsec', n: c }); sec.kind = 'date';
      }
    }
  }
  if (sec.kind === 'date') {
    // m means minutes next to hours or seconds
    for (let k = 0; k < T.length; k++) {
      const x = T[k]; if (x.t !== 'dt' || x.u !== 'm') continue;
      let isMin = false;
      for (let b = k - 1; b >= 0; b--) { const y = T[b]; if (y.t === 'lit') continue; if ((y.t === 'dt' && y.u === 'h') || (y.t === 'el' && y.u === 'h')) isMin = true; break; }
      if (!isMin) for (let f = k + 1; f < T.length; f++) { const y = T[f]; if (y.t === 'lit') continue; if ((y.t === 'dt' && y.u === 's') || (y.t === 'el' && y.u === 's')) isMin = true; break; }
      if (isMin) x.u = 'min';
    }
    // drop numeric helper tokens that were meant as literals in dates
    sec.tokens = T.map(x => (x.t === 'dot' ? { t: 'lit', v: '.' } : x.t === 'comma' ? { t: 'lit', v: ',' } : x.t === 'slash' ? { t: 'lit', v: '/' } : x.t === 'd' ? { t: 'lit', v: x.v === '0' ? '0' : '' } : x));
  } else if (sec.kind === 'num') {
    const hasDigits = T.some(x => x.t === 'd');
    const hasSlash = T.some(x => x.t === 'slash');
    if (hasSlash && hasDigits) { sec.frac = true; } else sec.tokens = T.map(x => (x.t === 'slash' ? { t: 'lit', v: '/' } : x));
    if (!hasDigits && !sec.general && !sec.frac && !T.some(x => x.t === 'text')) sec.kind = 'lit';
  }
  return sec;
}

export function compileFormat(code) {
  let f = cache.get(code);
  if (f) return f;
  const raw = splitSections(code || 'General').slice(0, 4);
  const sections = raw.map(parseSection);
  f = { code, sections, isDate: sections.some(s => s.kind === 'date'), isText: sections.length && sections.every(s => s.kind === 'text') };
  if (cache.size > 2000) cache.clear();
  cache.set(code, f);
  return f;
}

export const isDateFormat = code => { try { return compileFormat(code).isDate; } catch { return false; } };

function pickSection(f, n) {
  const S = f.sections;
  if (S.length === 1) return { s: S[0], neg: n < 0 };
  const cmp = (c, x) => c.op === '>' ? x > c.v : c.op === '<' ? x < c.v : c.op === '>=' ? x >= c.v : c.op === '<=' ? x <= c.v : c.op === '=' ? x === c.v : x !== c.v;
  const hasCond = S[0].cond || S[1].cond;
  if (hasCond) {
    if (S[0].cond && cmp(S[0].cond, n)) return { s: S[0], neg: false };
    if (S.length > 2 && S[1].cond && cmp(S[1].cond, n)) return { s: S[1], neg: false };
    if (S.length === 2) return { s: S[1], neg: n < 0 && !S[1].cond };
    return { s: S[2] || S[1], neg: n < 0 };
  }
  if (n > 0 || (n === 0 && S.length < 3)) return { s: S[0], neg: false };
  if (n < 0) return { s: S[1], neg: false };
  return { s: S[2] || S[0], neg: false };
}

// ---- Rendering -----------------------------------------------------------------------------------------

function roundHalfUp(x, d) {
  if (d > 15) return x;
  const s = Math.round(Number(x + 'e' + d));
  return Number(s + 'e-' + d);
}

function generalNumber(n, maxLen = 11) {
  if (n === 0) return '0';
  const a = Math.abs(n);
  let s = numToStr(n);
  if (s.length <= maxLen && a >= 1e-4) return s;
  if (a >= 1e11 || a < 1e-4) { let e = n.toExponential(Math.max(0, Math.min(5, maxLen - 6))); e = e.replace(/\.?0+e/, 'e').replace('e', 'E').replace(/E([+-])(\d)$/, 'E$10$2'); return e; }
  const intDigits = Math.floor(Math.log10(a)) + 1;
  const dec = Math.max(0, maxLen - (n < 0 ? 1 : 0) - Math.max(1, intDigits) - 1);
  s = roundHalfUp(n, dec).toFixed(dec);
  if (s.includes('.')) s = s.replace(/0+$/, '').replace(/\.$/, '');
  return s;
}

function renderNumber(sec, x, neg, opts) {
  const T = sec.tokens;
  let pct = 0, trailComma = 0, grouping = false;
  let dotAt = -1, expAt = -1;
  for (let i = 0; i < T.length; i++) { if (T[i].t === 'pct') pct++; if (T[i].t === 'dot' && dotAt < 0) dotAt = i; if (T[i].t === 'exp') expAt = i; }
  // commas: between digit placeholders = grouping; after the last digit placeholder (before dot/end) = scale by 1000
  const lastDigit = (() => { let l = -1; for (let i = 0; i < T.length; i++) if (T[i].t === 'd') l = i; return l; })();
  const firstDigit = T.findIndex(t => t.t === 'd');
  const lastIntDigit = (() => { let l = -1; for (let i = 0; i < T.length; i++) { if (dotAt >= 0 && i > dotAt) break; if (T[i].t === 'd') l = i; } return l; })();
  for (let i = 0; i < T.length; i++) {
    if (T[i].t !== 'comma') continue;
    if (firstDigit < 0 || i < firstDigit) { T[i].use = 'lit'; continue; }
    if (i > lastDigit || (i > lastIntDigit && (dotAt < 0 || i < dotAt))) { T[i].use = 'scale'; trailComma++; }
    else if (i < lastIntDigit && (dotAt < 0 || i < dotAt)) { T[i].use = 'group'; grouping = true; }
    else T[i].use = 'lit';
  }
  // a comma directly before the dot counts as scale when no digit follows it before the dot
  x = x * Math.pow(100, pct) / Math.pow(1000, trailComma);
  const intTok = [], decTok = [], tail = [];
  let phase = 0; // 0 int, 1 decimals, 2 after exponent
  let expTok = null;
  for (let i = 0; i < T.length; i++) {
    const t = T[i];
    if (t.t === 'exp') { phase = 2; expTok = t; continue; }
    if (phase === 2) { tail.push(t); continue; }
    if (t.t === 'dot' && phase === 0) { phase = 1; continue; }
    (phase === 0 ? intTok : decTok).push(t);
  }
  const decCount = decTok.filter(t => t.t === 'd').length;
  let intStr, fracStr, expStr = '';
  if (expTok) {
    const expDigits = tail.filter(t => t.t === 'd').length;
    let e = x === 0 ? 0 : Math.floor(Math.log10(x));
    const intPlace = intTok.filter(t => t.t === 'd').length;
    if (intPlace > 1) e = Math.floor(e / intPlace) * intPlace; // engineering style
    let mant = x === 0 ? 0 : x / Math.pow(10, e);
    mant = roundHalfUp(mant, decCount);
    if (mant >= Math.pow(10, Math.max(1, intPlace))) { mant /= 10; e += 1; }
    const ms = mant.toFixed(decCount); const [ip, fp = ''] = ms.split('.');
    intStr = ip === '0' && x === 0 ? '0' : ip; fracStr = fp;
    expStr = (e < 0 ? '-' : expTok.plus ? '+' : '') + String(Math.abs(e)).padStart(expDigits, '0');
  } else {
    const r = roundHalfUp(x, decCount);
    const s = r.toFixed(decCount); const [ip, fp = ''] = s.split('.');
    intStr = ip === '0' ? '' : ip; fracStr = fp;
    if (r === 0) intStr = '';
  }
  // integer part
  const intPlaceholders = intTok.filter(t => t.t === 'd');
  const k = intPlaceholders.length;
  let j = 0; const out = [];
  for (const t of intTok) {
    if (t.t === 'd') {
      const idx = intStr.length - 1 - (k - 1 - j);
      let ch;
      if (j === 0 && intStr.length > k) ch = intStr.slice(0, intStr.length - (k - 1));
      else if (idx >= 0) ch = intStr[idx];
      else ch = t.v === '0' ? '0' : t.v === '?' ? ' ' : '';
      out.push({ d: true, s: ch }); j++;
    } else if (t.t === 'lit') out.push({ d: false, s: t.v });
    else if (t.t === 'pct') out.push({ d: false, s: '%' });
    else if (t.t === 'comma') { if (t.use === 'lit') out.push({ d: false, s: ',' }); }
    else if (t.t === 'dot') out.push({ d: false, s: '.' });
  }
  if (k === 0 && intStr && decTok.length === 0 && !expTok) { /* no integer placeholder: nothing to show for integer part */ }
  if (grouping) {
    for (let q = 0; q < out.length; q++) if (out[q].d && out[q].s.length > 1) { const parts = out[q].s.split('').map(ch => ({ d: true, s: ch })); out.splice(q, 1, ...parts); q += parts.length - 1; }
    let cnt = 0; const grouped = [];
    for (let q = out.length - 1; q >= 0; q--) {
      const it = out[q];
      grouped.push(it);
      if (it.d && /\d/.test(it.s.slice(-1))) {
        cnt += it.s.replace(/\D/g, '').length;
        // insert a comma after every three digits when more digits remain to the left
        let more = false; for (let z = q - 1; z >= 0; z--) if (out[z].d && /\d/.test(out[z].s)) { more = true; break; }
        if (cnt % 3 === 0 && more) grouped.push({ d: false, s: ',' });
      }
    }
    out.length = 0; for (let q = grouped.length - 1; q >= 0; q--) out.push(grouped[q]);
  }
  let res = out.map(o => o.s).join('');
  // fraction digits
  if (decTok.length || dotAt >= 0) {
    let fd = ''; let idx = 0; let any = false;
    const dts = decTok;
    for (let q = 0; q < dts.length; q++) {
      const t = dts[q];
      if (t.t === 'd') {
        const dig = fracStr[idx++] || '0';
        if (t.v === '0') { fd += dig; any = true; }
        else {
          // # and ? : hide trailing zeros
          let restZero = true; for (let z = idx - 1; z < fracStr.length; z++) if (fracStr[z] !== '0') { restZero = false; break; }
          if (restZero) { let laterZero = true; for (let w = q + 1; w < dts.length; w++) if (dts[w].t === 'd' && dts[w].v === '0') laterZero = false; if (laterZero) { if (t.v === '?') fd += ' '; continue; } }
          fd += dig; any = true;
        }
      } else if (t.t === 'lit') fd += t.v; else if (t.t === 'pct') fd += '%';
    }
    const showDot = /[0-9]/.test(fd) || decTok.some(t => t.t === 'd' && t.v === '0');
    res += (showDot ? '.' : '') + fd;
    if (!showDot) res = res.replace(/\.$/, '');
  }
  if (expTok) res += 'E' + expStr + tail.filter(t => t.t === 'lit' || t.t === 'pct').map(t => (t.t === 'pct' ? '%' : t.v)).join('');
  else if (tail.length) res += tail.map(t => (t.t === 'lit' ? t.v : '')).join('');
  if (neg) res = '-' + res;
  return res;
}

function renderFraction(sec, x, neg) {
  const T = sec.tokens;
  const si = T.findIndex(t => t.t === 'slash');
  const numTok = T.slice(0, si), denTok = T.slice(si + 1);
  const denPlace = denTok.filter(t => t.t === 'd'), fixedDen = (() => { let s = ''; for (const t of denTok) { if (t.t === 'lit' && /\d/.test(t.v)) s += t.v.replace(/\D/g, ''); } return s ? parseInt(s, 10) : 0; })();
  const wholeAndNum = numTok.filter(t => t.t === 'd');
  // numerator placeholders are the trailing run; whole-number placeholders precede a separator literal (space)
  let split = -1; for (let i = numTok.length - 1; i >= 0; i--) if (numTok[i].t === 'lit' && /^\s+$/.test(numTok[i].v)) { split = i; break; }
  const wholeTok = split >= 0 ? numTok.slice(0, split) : [], numPh = (split >= 0 ? numTok.slice(split + 1) : numTok).filter(t => t.t === 'd');
  const hasWhole = wholeTok.some(t => t.t === 'd');
  let whole = hasWhole ? Math.floor(x) : 0, frac = hasWhole ? x - whole : x;
  const maxDen = fixedDen || Math.pow(10, Math.max(1, denPlace.length)) - 1;
  let bn = 0, bd = 1;
  if (fixedDen) { bd = fixedDen; bn = Math.round(frac * bd); }
  else { let best = Infinity; for (let d = 1; d <= maxDen; d++) { const nn = Math.round(frac * d); const err = Math.abs(frac - nn / d); if (err < best - 1e-12) { best = err; bn = nn; bd = d; } if (err < 1e-12) break; } }
  if (bn === bd) { if (hasWhole) whole += 1; else { /* improper */ } bn = 0; }
  const numW = numPh.length, denW = denPlace.length || String(fixedDen).length;
  let numS = String(hasWhole ? bn : Math.round(x * bd)); if (!hasWhole && !fixedDen) { numS = String(bn + whole * bd); }
  let denS = String(bd);
  const pad = (s, w, ch) => (s.length >= w ? s : ch.repeat(w - s.length) + s);
  const padR = (s, w) => (s.length >= w ? s : s + ' '.repeat(w - s.length));
  let out = '';
  if (hasWhole) {
    const wholeStr = whole === 0 && wholeTok.every(t => t.t !== 'd' || t.v !== '0') ? '' : String(whole);
    if (bn === 0) out = (wholeStr || '0') + ' '.repeat(1 + numW + 1 + denW);
    else out = (wholeStr ? wholeStr + ' ' : '') + pad(numS, numW, numPh[0] && numPh[0].v === '0' ? '0' : ' ') + '/' + padR(denS, denW);
  } else out = pad(numS, numW, numPh[0] && numPh[0].v === '0' ? '0' : ' ') + '/' + padR(denS, denW);
  const pre = T.slice(0, 0).map(t => t.v || '').join('');
  return (neg ? '-' : '') + pre + out;
}

function renderDate(sec, serial, opts) {
  const ar = sec.arabic || opts.locale === 'ar';
  let S = serial;
  const hasSub = sec.tokens.some(t => t.t === 'subsec');
  const subN = hasSub ? sec.tokens.find(t => t.t === 'subsec').n : 0;
  const step = hasSub ? Math.pow(10, subN) : 1;
  const totalSec = Math.round((S - Math.floor(S)) * 86400 * step) / step;
  let dayInt = Math.floor(S); let secs = totalSec;
  if (secs >= 86400) { dayInt += 1; secs -= 86400; }
  const h = Math.floor(secs / 3600), mi = Math.floor(secs / 60) % 60, s = Math.floor(secs % 60);
  const sub = hasSub ? String(Math.round((secs - Math.floor(secs)) * step)).padStart(subN, '0') : '';
  const dd = sec.hijri ? hijriParts(dayInt) : ymdFromSerial(dayInt);
  const dow = ymdFromSerial(dayInt).dow;
  let out = '';
  const MN = sec.hijri ? MONTHS_HIJRI : ar ? MONTHS_AR : MONTHS_EN;
  const hijriEn = ['Muharram', 'Safar', "Rabi' I", "Rabi' II", 'Jumada I', 'Jumada II', 'Rajab', "Sha'ban", 'Ramadan', 'Shawwal', "Dhu al-Qi'dah", 'Dhu al-Hijjah'];
  const monthName = m => (sec.hijri && !ar ? hijriEn[m - 1] : MN[m - 1]);
  for (const t of sec.tokens) {
    switch (t.t) {
      case 'lit': out += t.v; break;
      case 'ampm': { const pm = h >= 12; out += t.long ? (ar ? (pm ? 'م' : 'ص') : (pm ? 'PM' : 'AM')) : (pm ? 'P' : 'A'); if (t.v === t.v.toLowerCase() && !ar) out = out.slice(0, -(t.long ? 2 : 1)) + (t.long ? (pm ? 'pm' : 'am') : (pm ? 'p' : 'a')); break; }
      case 'subsec': out += '.' + sub; break;
      case 'el': out += String(Math.floor(t.u === 'h' ? serial * 24 : t.u === 'm' ? serial * 1440 : serial * 86400)).padStart(t.n, '0'); break;
      case 'dt':
        switch (t.u) {
          case 'y': out += t.n <= 2 ? String(dd.y % 100).padStart(2, '0') : String(dd.y).padStart(4, '0'); break;
          case 'm': out += t.n === 1 ? dd.m : t.n === 2 ? String(dd.m).padStart(2, '0') : t.n === 3 ? (sec.hijri || ar ? monthName(dd.m).slice(0, ar || sec.hijri ? 99 : 3) : MN[dd.m - 1].slice(0, 3)) : t.n === 5 ? monthName(dd.m)[0] : monthName(dd.m); break;
          case 'd': out += t.n === 1 ? dd.d : t.n === 2 ? String(dd.d).padStart(2, '0') : t.n === 3 ? (ar ? DAYS_AR[dow] : DAYS_EN[dow].slice(0, 3)) : (ar ? DAYS_AR[dow] : DAYS_EN[dow]); break;
          case 'h': { let hh = h; if (sec.hasAmPm) hh = h % 12 === 0 ? 12 : h % 12; out += t.n === 1 ? hh : String(hh).padStart(2, '0'); break; }
          case 'min': out += t.n === 1 ? mi : String(mi).padStart(2, '0'); break;
          case 's': out += t.n === 1 ? s : String(s).padStart(2, '0'); break;
        }
        break;
      default: break;
    }
  }
  return out;
}

const NEG_ZERO_HASH = '########';

// Format a value. Returns { text, color } (color is null for the default text color).
export function formatValue(v, code, opts = {}) {
  let text = '', color = null;
  if (v === null || v === undefined || v === '') return { text: '', color: null };
  if (typeof v === 'boolean') return { text: v ? 'TRUE' : 'FALSE', color: null, center: true };
  if (typeof v === 'object' && v && 'code' in v) return { text: v.code, color: null, error: true };
  if (typeof v === 'string') {
    const f = compileFormat(code || 'General');
    const s = f.sections;
    const sec = s.length >= 4 ? s[3] : (s.length === 1 && s[0].kind === 'text' ? s[0] : null);
    if (sec) {
      text = sec.tokens.map(t => (t.t === 'text' ? v : t.t === 'lit' ? t.v : '')).join('');
      color = sec.color;
    } else text = v;
    return { text, color };
  }
  let n = v;
  if (!isFinite(n)) return { text: '#NUM!', color: null, error: true };
  if (!code || code === 'General') return finish({ text: generalNumber(n, opts.maxLen || 11), color: null }, opts, code);
  const f = compileFormat(code);
  const { s: sec, neg } = pickSection(f, n);
  color = sec.color;
  const abs = Math.abs(n);
  if (sec.kind === 'date') {
    if (n < 0) return { text: NEG_ZERO_HASH, color };
    return finish({ text: renderDate(sec, n, opts), color }, opts, code, sec);
  }
  if (sec.general) { text = generalNumber(n, opts.maxLen || 11); return finish({ text, color }, opts, code, sec); }
  if (sec.kind === 'lit' || sec.kind === 'text') { text = sec.tokens.map(t => (t.t === 'lit' ? t.v : '')).join(''); return finish({ text, color }, opts, code, sec); }
  if (sec.frac) text = renderFraction(sec, abs, neg);
  else text = renderNumber(sec, abs, neg, opts);
  return finish({ text, color }, opts, code, sec);
}

function finish(r, opts, code, sec) {
  if (opts.arabicDigits || (sec && sec.arabDigits)) r.text = toArabicDigits(r.text).replace(/\./g, '٫').replace(/,/g, '٬').replace(/%/g, '٪');
  return r;
}

// ---- Helpers for the UI ---------------------------------------------------------------------------------

export function categoryOf(code) {
  if (!code || code === 'General') return 'general';
  if (code === '@') return 'text';
  const f = compileFormat(code);
  if (f.isDate) { const s = f.sections[0]; const hasDate = s.tokens.some(t => t.t === 'dt' && 'ymd'.includes(t.u)); const hasTime = s.tokens.some(t => (t.t === 'dt' && (t.u === 'h' || t.u === 'min' || t.u === 's')) || t.t === 'el'); return hasDate ? 'date' : hasTime ? 'time' : 'date'; }
  const s0 = f.sections[0];
  if (s0.frac) return 'fraction';
  if (s0.tokens.some(t => t.t === 'exp')) return 'scientific';
  if (s0.tokens.some(t => t.t === 'pct')) return 'percent';
  if (/[$€£¥﷼]|SAR|ر\.س/.test(code)) return /_\)|\* /.test(code) ? 'accounting' : 'currency';
  if (s0.tokens.some(t => t.t === 'd')) return 'number';
  return 'custom';
}

export const FORMATS = {
  general: 'General',
  number: '#,##0.00',
  integer: '#,##0',
  percent: '0%',
  percent2: '0.00%',
  currencyUSD: '"$"#,##0.00',
  currencySAR: '#,##0.00" ر.س"',
  currencyEUR: '"€"#,##0.00',
  accounting: '_($* #,##0.00_);_($* (#,##0.00);_($* "-"??_);_(@_)',
  dateShort: 'm/d/yyyy',
  dateISO: 'yyyy-mm-dd',
  dateLong: 'dddd, mmmm d, yyyy',
  dateAr: '[$-ar]dd/mm/yyyy',
  dateHijri: '[$-hijri]dd/mm/yyyy',
  dateHijriLong: '[$-hijri][$-ar]d mmmm yyyy',
  time: 'h:mm AM/PM',
  time24: 'hh:mm:ss',
  dateTime: 'm/d/yyyy h:mm',
  fraction: '# ?/?',
  scientific: '0.00E+00',
  text: '@',
};

// Add or remove one decimal place on a format ("0.00" <-> "0.0"), as the +/- buttons in the toolbar do.
export function changeDecimals(code, delta) {
  if (!code || code === 'General') { if (delta > 0) return '0.0'; return 'General'; }
  const m = /^([^;]*?)(\.(0+|[0#]+))?([^0#.;]*)(;.*)?$/.exec(code);
  // work on first section only
  const secs = splitSections(code);
  const fix = sec => {
    const mm = /^(.*?[0#?])(?:\.([0#?]+))?([^0#?.]*)$/.exec(sec);
    if (!mm) return sec;
    const dec = mm[2] || '';
    const nd = Math.max(0, dec.length + delta);
    return mm[1] + (nd ? '.' + '0'.repeat(nd) : '') + mm[3];
  };
  void m;
  return secs.map((s, i) => (i < 3 ? fix(s) : s)).join(';');
}
