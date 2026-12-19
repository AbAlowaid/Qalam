// Values, errors, coercion, dates and A1 addresses. No DOM: runs in the browser and in Node tests.

export const MAXR = 1048576;
export const MAXC = 16384;

export class XlError {
  constructor(code, msg = '') { this.code = code; this.msg = msg; }
  toString() { return this.code; }
}
export const E = {
  DIV0: new XlError('#DIV/0!', 'Division by zero'),
  VALUE: new XlError('#VALUE!', 'Wrong type of value'),
  REF: new XlError('#REF!', 'Invalid reference'),
  NAME: new XlError('#NAME?', 'Unknown name or function'),
  NUM: new XlError('#NUM!', 'Invalid number'),
  NA: new XlError('#N/A', 'Value not available'),
  NULL: new XlError('#NULL!', 'Empty intersection'),
  SPILL: new XlError('#SPILL!', 'Result cannot spill: the cells below are not empty'),
  CALC: new XlError('#CALC!', 'Calculation error'),
  CIRC: new XlError('#CIRC!', 'Circular reference'),
};
const BY_CODE = new Map(Object.values(E).map(e => [e.code, e]));
export const errFromCode = c => BY_CODE.get(String(c).toUpperCase()) || null;
export const isErr = v => v instanceof XlError;

// A 2D array value (array constants, results of array formulas). data is row-major.
export class XlArray {
  constructor(rows, cols, data) { this.rows = rows; this.cols = cols; this.data = data || new Array(rows * cols).fill(null); }
  get(r, c) { return this.data[r * this.cols + c]; }
  set(r, c, v) { this.data[r * this.cols + c] = v; }
  static from2D(m) { const rows = m.length, cols = rows ? m[0].length : 0; const a = new XlArray(rows, cols); for (let r = 0; r < rows; r++) for (let c = 0; c < cols; c++) a.data[r * cols + c] = m[r][c]; return a; }
  to2D() { const out = []; for (let r = 0; r < this.rows; r++) out.push(this.data.slice(r * this.cols, (r + 1) * this.cols)); return out; }
}

// A reference to a rectangle of cells on a sheet (resolved at evaluation time).
export class RangeRef {
  constructor(sheet, r1, c1, r2, c2) {
    this.sheet = sheet;
    this.r1 = Math.min(r1, r2); this.c1 = Math.min(c1, c2); this.r2 = Math.max(r1, r2); this.c2 = Math.max(c1, c2);
  }
  get rows() { return this.r2 - this.r1 + 1; }
  get cols() { return this.c2 - this.c1 + 1; }
  get isCell() { return this.r1 === this.r2 && this.c1 === this.c2; }
}

// ---- A1 addresses ------------------------------------------------------------------------------

export function colName(c) { let s = ''; c++; while (c > 0) { const m = (c - 1) % 26; s = String.fromCharCode(65 + m) + s; c = ((c - m) / 26) | 0; } return s; }
export function colIndex(s) { let n = 0; for (let i = 0; i < s.length; i++) n = n * 26 + (s.charCodeAt(i) & 31); return n - 1; }
export const cellName = (r, c) => colName(c) + (r + 1);
export function rangeName(r1, c1, r2, c2) {
  if (r1 === r2 && c1 === c2) return cellName(r1, c1);
  if (r1 === 0 && r2 === MAXR - 1) return colName(c1) + ':' + colName(c2);
  if (c1 === 0 && c2 === MAXC - 1) return (r1 + 1) + ':' + (r2 + 1);
  return cellName(r1, c1) + ':' + cellName(r2, c2);
}
const CELL_RE = /^\$?([A-Za-z]{1,3})\$?(\d{1,7})$/;
export function parseCell(s) {
  const m = CELL_RE.exec(s.trim()); if (!m) return null;
  const c = colIndex(m[1].toUpperCase()), r = parseInt(m[2], 10) - 1;
  if (c < 0 || c >= MAXC || r < 0 || r >= MAXR) return null;
  return { r, c };
}
// "A1", "A1:B7", "A:C", "3:9" -> {r1,c1,r2,c2} or null
export function parseRange(s) {
  s = s.trim();
  let m = /^\$?([A-Za-z]{1,3})\$?(\d+)(?::\$?([A-Za-z]{1,3})\$?(\d+))?$/.exec(s);
  if (m) {
    const c1 = colIndex(m[1].toUpperCase()), r1 = +m[2] - 1;
    const c2 = m[3] ? colIndex(m[3].toUpperCase()) : c1, r2 = m[4] ? +m[4] - 1 : r1;
    if (c1 >= MAXC || c2 >= MAXC || r1 >= MAXR || r2 >= MAXR || r1 < 0 || r2 < 0) return null;
    return { r1: Math.min(r1, r2), c1: Math.min(c1, c2), r2: Math.max(r1, r2), c2: Math.max(c1, c2) };
  }
  m = /^\$?([A-Za-z]{1,3}):\$?([A-Za-z]{1,3})$/.exec(s);
  if (m) { const a = colIndex(m[1].toUpperCase()), b = colIndex(m[2].toUpperCase()); if (a >= MAXC || b >= MAXC) return null; return { r1: 0, c1: Math.min(a, b), r2: MAXR - 1, c2: Math.max(a, b) }; }
  m = /^\$?(\d+):\$?(\d+)$/.exec(s);
  if (m) { const a = +m[1] - 1, b = +m[2] - 1; if (a < 0 || b < 0 || a >= MAXR || b >= MAXR) return null; return { r1: Math.min(a, b), c1: 0, r2: Math.max(a, b), c2: MAXC - 1 }; }
  return null;
}
export const quoteSheet = n => (/^[A-Za-z_؀-ۿ][\w.؀-ۿ]*$/.test(n) && !/^[A-Za-z]{1,3}\d+$/.test(n) && !/^R\d*C\d*$/i.test(n) ? n : "'" + n.replace(/'/g, "''") + "'");

// ---- Dates (serial numbers, 1900 system with the Lotus leap-year bug) --------------------------------

const MS_DAY = 86400000;
const EPOCH = Date.UTC(1899, 11, 30);
// Convert a serial to calendar parts. Serial 60 is the fictional 1900-02-29.
export function ymdFromSerial(n) {
  let s = Math.floor(n);
  if (s === 60) return { y: 1900, m: 2, d: 29, dow: 3 };
  const off = s < 60 ? s + 1 : s; // serials 1..59 sit one day earlier than the 1899-12-30 epoch would give
  const dt = new Date(EPOCH + off * MS_DAY);
  return { y: dt.getUTCFullYear(), m: dt.getUTCMonth() + 1, d: dt.getUTCDate(), dow: dt.getUTCDay() };
}
export function dateSerial(y, m, d) {
  y += Math.floor((m - 1) / 12); m = ((m - 1) % 12 + 12) % 12 + 1;
  const dt = new Date(0); dt.setUTCFullYear(y, m - 1, 1); dt.setUTCHours(0, 0, 0, 0);
  const base = Math.round((dt.getTime() - EPOCH) / MS_DAY) + (d - 1);
  return base < 61 ? base - 1 : base; // before 1900-03-01 the fictional Feb 29 shifts serials by one
}
export function timeParts(n) {
  let f = n - Math.floor(n); let ms = Math.round(f * MS_DAY);
  if (ms >= MS_DAY) ms = MS_DAY - 1;
  const h = Math.floor(ms / 3600000), mi = Math.floor(ms / 60000) % 60, s = Math.floor(ms / 1000) % 60, milli = ms % 1000;
  return { h, mi, s, ms: milli };
}
export const nowSerial = () => { const d = new Date(); return Math.floor((d.getTime() - d.getTimezoneOffset() * 60000 - EPOCH) / MS_DAY) + ((d.getHours() * 3600 + d.getMinutes() * 60 + d.getSeconds()) * 1000 + d.getMilliseconds()) / MS_DAY; };
export const todaySerial = () => Math.floor(nowSerial());

// ---- Number <-> text ------------------------------------------------------------------------------

export function numToStr(n) {
  if (!isFinite(n)) return n !== n ? '#NUM!' : '#NUM!';
  if (n === 0) return '0';
  const a = Math.abs(n);
  if (a >= 1e15 || a < 1e-9) { let s = Number(n.toPrecision(15)).toExponential().replace('e', 'E'); s = s.replace(/E([+-])(\d)$/, 'E$10$2'); return s; }
  let s = String(Number(n.toPrecision(15)));
  if (/e/.test(s)) s = Number(s).toFixed(Math.min(20, Math.max(0, 15 - Math.floor(Math.log10(Math.abs(n))) - 1)));
  return s;
}

const AR_DIGITS = '٠١٢٣٤٥٦٧٨٩', FA_DIGITS = '۰۱۲۳۴۵۶۷۸۹';
export function normalizeDigits(s) {
  return s.replace(/[٠-٩]/g, ch => String(AR_DIGITS.indexOf(ch))).replace(/[۰-۹]/g, ch => String(FA_DIGITS.indexOf(ch))).replace(/٫/g, '.').replace(/٬/g, ',').replace(/٪/g, '%');
}
export function toArabicDigits(s) { return String(s).replace(/\d/g, d => AR_DIGITS[+d]); }

// Parse text as a number the way a cell would: "1,234.5", "(12)", "12%", "$5", "1e3". Returns NaN when it is not one.
export function parseNumber(str) {
  if (typeof str === 'number') return str;
  let s = normalizeDigits(String(str)).trim();
  if (!s) return NaN;
  let neg = false, pct = false;
  if (/^\(.*\)$/.test(s)) { neg = true; s = s.slice(1, -1).trim(); }
  if (s.endsWith('%')) { pct = true; s = s.slice(0, -1).trim(); }
  s = s.replace(/^[+]/, '');
  if (s.startsWith('-')) { neg = !neg; s = s.slice(1).trim(); }
  s = s.replace(/^(?:[$€£¥﷼]|SAR|USD|EUR|AED|ر\.س\.?\s?)\s*/i, '').replace(/\s*(?:SAR|ر\.س\.?|﷼)$/i, '');
  if (/^\d{1,3}(,\d{3})+(\.\d+)?$/.test(s)) s = s.replace(/,/g, '');
  if (!/^(\d+\.?\d*|\.\d+)(e[+-]?\d+)?$/i.test(s)) return NaN;
  let n = parseFloat(s);
  if (pct) n /= 100;
  return neg ? -n : n;
}

// ---- Coercion --------------------------------------------------------------------------------------

export function toNum(v) {
  if (typeof v === 'number') return v;
  if (v === null || v === undefined || v === '') return 0;
  if (typeof v === 'boolean') return v ? 1 : 0;
  if (v instanceof XlError) return v;
  if (typeof v === 'string') {
    const n = parseNumber(v);
    if (!Number.isNaN(n)) return n;
    const d = parseDateText(v); if (d !== null) return d;
    return E.VALUE;
  }
  return E.VALUE;
}
export function toStr(v) {
  if (typeof v === 'string') return v;
  if (v === null || v === undefined) return '';
  if (typeof v === 'number') return numToStr(v);
  if (typeof v === 'boolean') return v ? 'TRUE' : 'FALSE';
  if (v instanceof XlError) return v.code;
  return '';
}
export function toBool(v) {
  if (typeof v === 'boolean') return v;
  if (typeof v === 'number') return v !== 0;
  if (v === null || v === undefined || v === '') return false;
  if (typeof v === 'string') { const u = v.toUpperCase(); if (u === 'TRUE') return true; if (u === 'FALSE') return false; return E.VALUE; }
  if (v instanceof XlError) return v;
  return E.VALUE;
}

// ---- Parsing dates and times from typed text ---------------------------------------------------------

const MONTHS = ['jan', 'feb', 'mar', 'apr', 'may', 'jun', 'jul', 'aug', 'sep', 'oct', 'nov', 'dec'];
export function parseTimeText(s) {
  const m = /^(\d{1,2}):(\d{2})(?::(\d{2})(?:\.(\d+))?)?\s*([AaPp][Mm]|ص|م)?$/.exec(normalizeDigits(s.trim()));
  if (!m) return null;
  let h = +m[1]; const mi = +m[2], se = m[3] ? +m[3] : 0;
  const ap = m[5];
  if (ap) { const pm = /^[Pp]|م/.test(ap); if (h < 1 || h > 12) return null; h = (h % 12) + (pm ? 12 : 0); }
  if (h > 23 && !(h < 10000)) return null;
  if (mi > 59 || se > 59) return null;
  return (h * 3600 + mi * 60 + se + (m[4] ? parseFloat('0.' + m[4]) : 0)) / 86400;
}
// opts.order: 'mdy' | 'dmy' | 'ymd' for ambiguous numeric dates. Returns a serial number (with fraction for date+time) or null.
export function parseDateText(str, opts = {}) {
  let s = normalizeDigits(String(str)).trim();
  if (!s || s.length > 40) return null;
  const order = opts.order || 'mdy';
  let timePart = null;
  const tm = /^(.*?)[\sT]+(\d{1,2}:\d{2}(?::\d{2}(?:\.\d+)?)?\s*(?:[AaPp][Mm]|ص|م)?)$/.exec(s);
  if (tm) { timePart = parseTimeText(tm[2]); if (timePart === null) return null; s = tm[1].trim(); }
  let m, y, mo, d;
  if (!s) { return timePart; }
  if ((m = /^(\d{4})[-/.](\d{1,2})[-/.](\d{1,2})$/.exec(s))) { y = +m[1]; mo = +m[2]; d = +m[3]; }
  else if ((m = /^(\d{1,2})[-/.](\d{1,2})[-/.](\d{2,4})$/.exec(s))) {
    let a = +m[1], b = +m[2]; y = +m[3];
    if (y < 100) y += y < 30 ? 2000 : 1900;
    if (order === 'dmy') { d = a; mo = b; if (mo > 12 && d <= 12) { [d, mo] = [mo, d]; } }
    else { mo = a; d = b; if (mo > 12 && d <= 12) { [d, mo] = [mo, d]; } }
  }
  else if ((m = /^(\d{1,2})[\s-]+([A-Za-z]{3,9})[\s,-]+(\d{2,4})$/.exec(s))) { d = +m[1]; mo = MONTHS.indexOf(m[2].slice(0, 3).toLowerCase()) + 1; y = +m[3]; if (y < 100) y += y < 30 ? 2000 : 1900; if (mo < 1) return null; }
  else if ((m = /^([A-Za-z]{3,9})\.?\s+(\d{1,2})(?:st|nd|rd|th)?,?\s+(\d{2,4})$/.exec(s))) { mo = MONTHS.indexOf(m[1].slice(0, 3).toLowerCase()) + 1; d = +m[2]; y = +m[3]; if (y < 100) y += y < 30 ? 2000 : 1900; if (mo < 1) return null; }
  else return null;
  if (mo < 1 || mo > 12 || d < 1 || d > 31 || y < 1900 || y > 9999) return null;
  const dim = new Date(Date.UTC(y, mo, 0)).getUTCDate();
  if (d > dim) return null;
  return dateSerial(y, mo, d) + (timePart || 0);
}

// Compare two scalar values the way Excel sorts and compares them: numbers < text < booleans; blanks as zero/empty.
export function typeRank(v) { if (v === null || v === undefined) return 4; if (typeof v === 'number') return 1; if (typeof v === 'string') return 2; if (typeof v === 'boolean') return 3; return 5; }
export function compareValues(a, b) {
  if (a === undefined) a = null; if (b === undefined) b = null;
  if (a === null && b !== null) { a = typeof b === 'string' ? '' : typeof b === 'boolean' ? false : 0; }
  else if (b === null && a !== null) { b = typeof a === 'string' ? '' : typeof a === 'boolean' ? false : 0; }
  if (a === null && b === null) return 0;
  const ra = typeRank(a), rb = typeRank(b);
  if (ra !== rb) return ra - rb;
  if (ra === 1) return a < b ? -1 : a > b ? 1 : 0;
  if (ra === 2) { const x = a.toLowerCase(), y = b.toLowerCase(); return x < y ? -1 : x > y ? 1 : 0; }
  if (ra === 3) return (a ? 1 : 0) - (b ? 1 : 0);
  return 0;
}
