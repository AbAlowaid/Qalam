// Date stamps: one calendar day, written in the Gregorian or the Hijri (Umm al-Qura) calendar,
// in English or Arabic, with Latin or Arabic-Indic digits. A day is kept as "YYYY-MM-DD" (its
// Gregorian form) so switching calendars never moves it.

export const FORMATS = ['dmy', 'mdy', 'ymd', 'long', 'longUS', 'short', 'full'];

const pad = (n, w = 2) => String(n).padStart(w, '0');
const noon = iso => { const [y, m, d] = iso.split('-').map(Number); return new Date(y, m - 1, d, 12); };
export const isoOf = date => `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
export const todayISO = () => isoOf(new Date());
export const isValidISO = s => typeof s === 'string' && /^\d{4}-\d{2}-\d{2}$/.test(s) && !isNaN(noon(s));

const calId = cal => (cal === 'hijri' ? 'islamic-umalqura' : 'gregory');
const fmtCache = new Map();
function dtf(cal, lang, digits, opts) {
  const key = [cal, lang, digits, JSON.stringify(opts)].join('|');
  let f = fmtCache.get(key);
  if (!f) { f = new Intl.DateTimeFormat(`${lang}-u-ca-${calId(cal)}-nu-${digits}`, opts); fmtCache.set(key, f); }
  return f;
}
const partsOf = (date, cal, lang, digits, opts) => {
  const out = {};
  for (const p of dtf(cal, lang, digits, opts).formatToParts(date)) if (p.type !== 'literal') out[p.type] = p.value;
  return out;
};

// ---- Hijri conversion ---------------------------------------------------------------------

export function hijriOf(iso) {
  const p = partsOf(noon(iso), 'hijri', 'en', 'latn', { day: 'numeric', month: 'numeric', year: 'numeric' });
  return { y: parseInt(p.year, 10) || parseInt(p.relatedYear, 10), m: parseInt(p.month, 10), d: parseInt(p.day, 10) };
}

// The Gregorian day of a Hijri date. A day past the end of a short month lands on its last day.
export function hijriToISO(y, m, d) {
  const guess = Date.UTC(622, 6, 16) + Math.round(((y - 1) * 354.367 + (m - 1) * 29.5306 + (d - 1)) * 864e5);
  const base = new Date(guess);
  let best = null;
  for (let k = -8; k <= 8; k++) {
    const dt = new Date(base.getUTCFullYear(), base.getUTCMonth(), base.getUTCDate() + k, 12);
    const iso = isoOf(dt);
    const h = hijriOf(iso);
    if (h.y === y && h.m === m && h.d <= d && (!best || h.d > best.d)) best = { d: h.d, iso };
  }
  return best ? best.iso : todayISO();
}

export function hijriMonthDays(y, m) {
  return hijriOf(hijriToISO(y, m, 30)).d === 30 ? 30 : 29;
}

export function monthName(cal, m, lang, y) {
  const iso = cal === 'hijri' ? hijriToISO(y || hijriOf(todayISO()).y, m, 1) : `2026-${pad(m)}-15`;
  return partsOf(noon(iso), cal, lang, 'latn', { month: 'long' }).month;
}

// ---- Formatting ---------------------------------------------------------------------------

export function defaultStamp(uiLang) {
  return { iso: null, cal: 'gregory', fmt: 'dmy', lang: null, digits: 'latn', _ui: uiLang };
}

// st: { iso, cal, fmt, lang, digits }
export function formatStamp(st, uiLang = 'en') {
  const iso = isValidISO(st.iso) ? st.iso : todayISO();
  const cal = st.cal === 'hijri' ? 'hijri' : 'gregory';
  const lang = (st.lang || uiLang) === 'ar' ? 'ar' : 'en';
  const nu = st.digits === 'arab' ? 'arab' : 'latn';
  const date = noon(iso);
  const num = partsOf(date, cal, lang, nu, { day: '2-digit', month: '2-digit', year: 'numeric' });
  const txt = partsOf(date, cal, lang, nu, { day: 'numeric', month: 'long', year: 'numeric', weekday: 'long' });
  const short = partsOf(date, cal, lang, nu, { day: 'numeric', month: 'short', year: 'numeric' });
  const comma = lang === 'ar' ? '، ' : ', ';
  let s;
  switch (st.fmt) {
    case 'mdy': s = `${num.month}/${num.day}/${num.year}`; break;
    case 'ymd': s = `${num.year}-${num.month}-${num.day}`; break;
    case 'long': s = `${txt.day} ${txt.month} ${txt.year}`; break;
    case 'longUS': s = `${txt.month} ${txt.day}${lang === 'ar' ? ' ' : ', '}${txt.year}`; break;
    case 'short': s = `${short.day} ${short.month} ${short.year}`; break;
    case 'full': s = `${txt.weekday}${comma}${txt.day} ${txt.month} ${txt.year}`; break;
    default: s = `${num.day}/${num.month}/${num.year}`;
  }
  if (cal === 'hijri') s += lang === 'ar' ? ' هـ' : ' AH';
  return s;
}

export const formatsFor = lang => FORMATS.filter(f => !(lang === 'ar' && f === 'longUS'));

export const stampDir = (st, uiLang) => ((st.lang || uiLang) === 'ar' ? 'rtl' : 'ltr');
