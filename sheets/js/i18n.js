// Language and theme, shared with the other Warraq tools through the same storage keys.
// Strings are written next to their use as t('English', 'العربية'); Arabic is written as Arabic, not translated word for word.
const set = (k, v) => { try { localStorage.setItem(k, v); } catch { /* private mode */ } };

let lang = document.documentElement.lang === 'ar' ? 'ar' : 'en';
let theme = document.documentElement.dataset.theme;
const listeners = new Set();
// The sheet can follow the interface or stay light or dark on its own.
const getSet = k => { try { return localStorage.getItem(k); } catch { return null; } };
let sheetMode = ['light', 'dark'].includes(getSet('daftar.sheetTheme')) ? getSet('daftar.sheetTheme') : 'match';
export const getSheetMode = () => sheetMode;
export const sheetIsDark = () => (sheetMode === 'match' ? theme : sheetMode) === 'dark';

export const getLang = () => lang;
export const getTheme = () => theme;
export const isAr = () => lang === 'ar';
export const t = (en, ar) => (lang === 'ar' && ar ? ar : en);
export const tf = (en, ar, vars) => { let s = t(en, ar); for (const k in vars) s = s.replace('{' + k + '}', vars[k]); return s; };
export const onChange = fn => { listeners.add(fn); return () => listeners.delete(fn); };

export function apply() {
  const h = document.documentElement;
  h.lang = lang; h.dir = lang === 'ar' ? 'rtl' : 'ltr'; h.setAttribute('data-theme', theme);
  const st = document.getElementById('stage');
  if (st) { if (sheetMode === 'match') { st.removeAttribute('data-theme'); st.removeAttribute('data-tool'); } else { st.setAttribute('data-theme', sheetMode); st.setAttribute('data-tool', 'daftar'); } }
  const m = document.querySelector('meta[name=theme-color]'); if (m) m.setAttribute('content', theme === 'dark' ? '#172226' : '#FBF8F1');
}
export function setLang(l) { lang = l; set('qalam.lang', l); apply(); listeners.forEach(f => f('lang')); }
export function setTheme(x) { theme = x; set('qalam.theme', x); apply(); listeners.forEach(f => f('theme')); }
export function setSheetMode(x) { sheetMode = ['light', 'dark'].includes(x) ? x : 'match'; if (sheetMode === 'match') { try { localStorage.removeItem('daftar.sheetTheme'); } catch { /* private mode */ } } else set('daftar.sheetTheme', sheetMode); apply(); listeners.forEach(f => f('theme')); }
export const toggleLang = () => setLang(lang === 'ar' ? 'en' : 'ar');
export const toggleTheme = () => setTheme(theme === 'dark' ? 'light' : 'dark');

// Numbers shown in the interface follow the language (Arabic-Indic digits in Arabic).
export const num = (n, opts) => new Intl.NumberFormat(lang === 'ar' ? 'ar-EG' : 'en-US', opts).format(n);
export const dateStr = ts => new Intl.DateTimeFormat(lang === 'ar' ? 'ar-SA-u-ca-gregory-nu-arab' : 'en-GB', { dateStyle: 'medium', timeStyle: 'long' }).format(ts);
export function ago(ts) {
  const s = Math.max(1, Math.round((Date.now() - ts) / 1000));
  const rtf = new Intl.RelativeTimeFormat(lang === 'ar' ? 'ar' : 'en', { numeric: 'auto' });
  if (s < 60) return rtf.format(-s, 'second'); if (s < 3600) return rtf.format(-Math.round(s / 60), 'minute');
  if (s < 86400) return rtf.format(-Math.round(s / 3600), 'hour'); return rtf.format(-Math.round(s / 86400), 'day');
}
apply();
