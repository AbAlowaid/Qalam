// Fonts for documents. A document names a font (a Word file may name any font); the screen shows the
// closest bundled face, and the name itself is kept so it survives a round trip to .docx.
const SANS = ['Arimo', '"Warraq UI"', 'sans-serif'];
const SERIF = ['Tinos', 'Amiri', 'serif'];
const NASKH = ['Amiri', '"Noto Naskh Arabic"', 'serif'];

// Name -> fallbacks, in the order the browser should try them. The first family is always the real name.
const FALLBACK = {
  Arial: SANS, Helvetica: SANS, Calibri: SANS, Verdana: SANS, Tahoma: SANS, 'Segoe UI': SANS, 'Trebuchet MS': SANS,
  'Times New Roman': SERIF, Cambria: ['"PT Serif"', 'Amiri', 'serif'], Georgia: ['"PT Serif"', 'Amiri', 'serif'], Garamond: SERIF, 'Book Antiqua': SERIF, 'Palatino Linotype': SERIF,
  'Courier New': ['Cousine', 'monospace'], Consolas: ['Cousine', 'monospace'],
  'Traditional Arabic': NASKH, 'Simplified Arabic': NASKH, 'Sakkal Majalla': NASKH, 'Arabic Typesetting': NASKH, Andalus: NASKH, 'Times New Roman Arabic': NASKH,
  Amiri: ['"Noto Naskh Arabic"', 'serif'], 'Noto Naskh Arabic': ['Amiri', 'serif'], Lateef: ['Amiri', 'serif'], 'Scheherazade New': ['Amiri', 'serif'],
  Cairo: ['"Warraq UI"', 'sans-serif'], Tajawal: ['"Warraq UI"', 'sans-serif'], Almarai: ['"Warraq UI"', 'sans-serif'], 'Reem Kufi': ['Cairo', 'sans-serif'], 'Aref Ruqaa': ['Amiri', 'serif'],
  Lato: ['"Warraq UI"', 'sans-serif'], 'PT Serif': ['Amiri', 'serif'], Caveat: ['cursive'], 'Dancing Script': ['cursive'],
  'IBM Plex Sans Arabic': ['"Warraq UI"', 'sans-serif'],
};
// What the font menu offers: the first group are Word's own names (shown with a bundled stand-in), then Arabic faces.
export const FONT_MENU = [
  ['Arial', 'Times New Roman', 'Calibri', 'Cambria', 'Georgia', 'Courier New', 'Lato', 'PT Serif'],
  ['Amiri', 'Noto Naskh Arabic', 'Scheherazade New', 'Lateef', 'Cairo', 'Tajawal', 'Almarai', 'Reem Kufi', 'Aref Ruqaa', 'IBM Plex Sans Arabic'],
  ['Caveat', 'Dancing Script'],
];
export const KNOWN = new Set([...Object.keys(FALLBACK), ...FONT_MENU.flat()]);
const CLEAN = /[^\p{L}\p{N} _.\-]/gu;
// A font name from a file is data, never markup: keep letters, digits and a few separators.
export function cleanFont(name) {
  const v = String(name || '').split(',')[0].replace(/^["'\s]+|["'\s]+$/g, '').replace(CLEAN, '').trim().slice(0, 60);
  return v || '';
}
export function fontStack(name) {
  const n = cleanFont(name);
  if (!n) return '';
  const rest = FALLBACK[n] || (isArabicName(n) ? NASKH : SANS);
  return [`"${n}"`, ...rest].join(', ');
}
const isArabicName = n => /[\u0600-\u06FF]/.test(n);
export const DEFAULT_FONT = 'Arial';
export const SIZES = [8, 9, 10, 11, 12, 13, 14, 16, 18, 20, 24, 28, 32, 36, 48, 72];
