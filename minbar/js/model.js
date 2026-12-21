// The presentation model. A deck is plain JSON: slides hold objects (text, shapes, pictures, lines, tables) placed in
// points on a slide of fixed size (960 x 540 is 13.33 x 7.5 inches, the size PowerPoint uses for 16:9). One unit is one point,
// so font sizes in the model are the sizes in the .pptx file. Everything that arrives from a file or from storage goes through
// cleanDeck, which keeps only what the model knows and bounds every number.
export const EMU = 12700;
export const SIZES = { '16:9': [960, 540], '4:3': [720, 540], '16:10': [864, 540] };
export const MAX_SLIDES = 400, MAX_OBJS = 400, MAX_TEXT = 40000;

let counter = 0;
export const uid = () => 'o' + Date.now().toString(36).slice(-5) + (counter++).toString(36) + Math.random().toString(36).slice(2, 5);
export const clamp = (v, a, b) => Math.max(a, Math.min(b, v));
export const num = (v, lo, hi, d) => { v = +v; return Number.isFinite(v) ? clamp(v, lo, hi) : d; };
export const round1 = v => Math.round(v * 10) / 10;
const str = (v, n) => (typeof v === 'string' ? v.replace(/[\u0000-\u0008\u000B\u000C\u000E-\u001F]/g, '').slice(0, n) : '');

// ---- colours -------------------------------------------------------------------------------------------------------------------
// A colour is #RRGGBB or a theme token (@accent ...). Tokens follow the theme, so changing the theme recolours the deck.
export const TOKENS = ['bg', 'ink', 'muted', 'card', 'accent', 'accent2', 'accent3', 'line'];
export const TOKEN_LABEL = { bg: ['Background', 'الخلفية'], ink: ['Text', 'النص'], muted: ['Muted text', 'نص خافت'], card: ['Surface', 'سطح'], accent: ['Accent', 'لون التمييز'], accent2: ['Accent 2', 'تمييز ٢'], accent3: ['Accent 3', 'تمييز ٣'], line: ['Lines', 'الخطوط'] };
export const cleanColor = c => {
  if (typeof c !== 'string') return null;
  if (/^#[0-9a-f]{6}$/i.test(c)) return c.toUpperCase();
  if (/^#[0-9a-f]{3}$/i.test(c)) return ('#' + [...c.slice(1)].map(x => x + x).join('')).toUpperCase();
  if (/^@(bg|ink|muted|card|accent|accent2|accent3|line|white|black)$/.test(c)) return c;
  return null;
};
export function resolveColor(c, colors) {
  if (!c) return null;
  if (c[0] === '#') return c;
  if (c === '@white') return '#FFFFFF';
  if (c === '@black') return '#000000';
  return (colors && colors[c.slice(1)]) || '#000000';
}
export const hexToRgb = h => [1, 3, 5].map(i => parseInt(h.slice(i, i + 2), 16));
export const rgbToHex = (r, g, b) => '#' + [r, g, b].map(v => Math.round(clamp(v, 0, 255)).toString(16).padStart(2, '0')).join('').toUpperCase();
export const luminance = h => { const [r, g, b] = hexToRgb(h).map(v => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; }); return 0.2126 * r + 0.7152 * g + 0.0722 * b; };
export const contrastRatio = (a, b) => { const l1 = luminance(a), l2 = luminance(b); return (Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05); };
export const mix = (a, b, k) => { const x = hexToRgb(a), y = hexToRgb(b); return rgbToHex(x[0] + (y[0] - x[0]) * k, x[1] + (y[1] - x[1]) * k, x[2] + (y[2] - x[2]) * k); };

// ---- themes --------------------------------------------------------------------------------------------------------------------
// deco: a quiet band drawn behind every slide. head and body are font names that carry both Arabic and Latin.
export const THEMES = [
  { id: 'amber', en: 'Amber', ar: 'عنبر', dark: false, head: 'Cairo', body: 'Cairo', deco: 'side', c: { bg: '#FFFBF5', ink: '#2A1D0E', muted: '#7A6A58', card: '#F6EBDD', accent: '#B8620A', accent2: '#2D5FA8', accent3: '#1B7A53', line: '#E3D5C1' } },
  { id: 'night', en: 'Night', ar: 'ليل', dark: true, head: 'Tajawal', body: 'Tajawal', deco: 'top', c: { bg: '#101A2B', ink: '#F4EFE6', muted: '#A9B4C6', card: '#1A2840', accent: '#F0A24A', accent2: '#7FAEF0', accent3: '#4CC38A', line: '#2A3A57' } },
  { id: 'sand', en: 'Sand', ar: 'رمل', dark: false, head: 'Amiri', body: 'Almarai', deco: 'band', c: { bg: '#F7F1E5', ink: '#33261A', muted: '#80705E', card: '#EBDFC9', accent: '#8C5A2B', accent2: '#3F6B63', accent3: '#B04A33', line: '#D9C9AA' } },
  { id: 'ocean', en: 'Ocean', ar: 'محيط', dark: false, head: 'IBM Plex Sans Arabic', body: 'IBM Plex Sans Arabic', deco: 'top', c: { bg: '#FFFFFF', ink: '#10233F', muted: '#5C6B82', card: '#EAF1FB', accent: '#1F6FEB', accent2: '#0F9D8A', accent3: '#E5603D', line: '#D4DEEE' } },
  { id: 'forest', en: 'Forest', ar: 'غابة', dark: false, head: 'Cairo', body: 'Tajawal', deco: 'side', c: { bg: '#F6FAF6', ink: '#14281D', muted: '#5C7365', card: '#E2EFE5', accent: '#1B7A53', accent2: '#C2831B', accent3: '#2D5FA8', line: '#C9DDCE' } },
  { id: 'rose', en: 'Rose', ar: 'ورد', dark: false, head: 'Tajawal', body: 'Tajawal', deco: 'band', c: { bg: '#FFF7F5', ink: '#2B1612', muted: '#85625B', card: '#FBE5DF', accent: '#BF3B24', accent2: '#7A3E8C', accent3: '#2F6B7A', line: '#EFCFC7' } },
  { id: 'ink', en: 'Ink', ar: 'حبر', dark: false, head: 'Arial', body: 'Arial', deco: 'none', c: { bg: '#FFFFFF', ink: '#111111', muted: '#666666', card: '#F0F0F0', accent: '#111111', accent2: '#B8620A', accent3: '#2D5FA8', line: '#DDDDDD' } },
  { id: 'dusk', en: 'Dusk', ar: 'غسق', dark: true, head: 'Cairo', body: 'Cairo', deco: 'side', c: { bg: '#1D1830', ink: '#F2ECF8', muted: '#B3A9C9', card: '#2A2342', accent: '#E58BC0', accent2: '#8FB8FF', accent3: '#F0C46A', line: '#3A3159' } },
];
export const themeById = id => THEMES.find(t => t.id === id) || THEMES[0];
export const DECOS = ['none', 'side', 'top', 'band'];

// ---- fonts ---------------------------------------------------------------------------------------------------------------------
const SANS = ['Arimo', '"Warraq UI"', 'sans-serif'], SERIF = ['Tinos', 'Amiri', 'serif'], NASKH = ['Amiri', '"Noto Naskh Arabic"', 'serif'];
const FALLBACK = {
  Arial: SANS, Helvetica: SANS, Calibri: SANS, Verdana: SANS, Tahoma: SANS, 'Segoe UI': SANS, 'Trebuchet MS': SANS, 'Calibri Light': SANS, 'Aptos': SANS,
  'Times New Roman': SERIF, Cambria: ['"PT Serif"', 'Amiri', 'serif'], Georgia: ['"PT Serif"', 'Amiri', 'serif'], Garamond: SERIF, 'Palatino Linotype': SERIF,
  'Courier New': ['Cousine', 'monospace'], Consolas: ['Cousine', 'monospace'],
  'Traditional Arabic': NASKH, 'Simplified Arabic': NASKH, 'Sakkal Majalla': NASKH, 'Arabic Typesetting': NASKH, Andalus: NASKH,
  Amiri: ['"Noto Naskh Arabic"', 'serif'], 'Noto Naskh Arabic': ['Amiri', 'serif'], Lateef: ['Amiri', 'serif'], 'Scheherazade New': ['Amiri', 'serif'],
  Cairo: ['"Warraq UI"', 'sans-serif'], Tajawal: ['"Warraq UI"', 'sans-serif'], Almarai: ['"Warraq UI"', 'sans-serif'], 'Reem Kufi': ['Cairo', 'sans-serif'], 'Aref Ruqaa': ['Amiri', 'serif'],
  Lato: ['"Warraq UI"', 'sans-serif'], 'PT Serif': ['Amiri', 'serif'], Caveat: ['cursive'], 'Dancing Script': ['cursive'], 'IBM Plex Sans Arabic': ['"Warraq UI"', 'sans-serif'],
};
export const FONT_MENU = [
  ['Arial', 'Times New Roman', 'Calibri', 'Cambria', 'Georgia', 'Courier New', 'Lato', 'PT Serif'],
  ['Cairo', 'Tajawal', 'Almarai', 'IBM Plex Sans Arabic', 'Amiri', 'Noto Naskh Arabic', 'Scheherazade New', 'Lateef', 'Reem Kufi', 'Aref Ruqaa'],
  ['Caveat', 'Dancing Script'],
];
export const SIZE_STEPS = [8, 10, 12, 14, 16, 18, 20, 24, 28, 32, 36, 40, 44, 48, 54, 60, 72, 88, 96];
// A font name from a file is data, never markup: keep letters, digits and a few separators.
export function cleanFont(name) {
  const v = String(name || '').split(',')[0].replace(/^["'\s]+|["'\s]+$/g, '').replace(/[^\p{L}\p{N} _.\-]/gu, '').trim().slice(0, 60);
  return v || '';
}
export function fontStack(name) {
  const n = cleanFont(name);
  if (!n) return '';
  const rest = FALLBACK[n] || (/[\u0600-\u06FF]/.test(n) ? NASKH : SANS);
  return [`"${n}"`, ...rest].join(', ');
}

// ---- shapes --------------------------------------------------------------------------------------------------------------------
const f = v => Math.round(v * 100) / 100;
const poly = pts => 'M' + pts.map(p => f(p[0]) + ' ' + f(p[1])).join('L') + 'Z';
const star = (w, h, n, inner) => { const pts = []; for (let i = 0; i < n * 2; i++) { const a = -Math.PI / 2 + i * Math.PI / n, r = i % 2 ? inner : 1; pts.push([w / 2 + Math.cos(a) * r * w / 2, h / 2 + Math.sin(a) * r * h / 2]); } return poly(pts); };
const ngon = (w, h, n, rot = -Math.PI / 2) => poly(Array.from({ length: n }, (_, i) => { const a = rot + i * 2 * Math.PI / n; return [w / 2 + Math.cos(a) * w / 2, h / 2 + Math.sin(a) * h / 2]; }));
export const SHAPES = {
  rect: { en: 'Rectangle', ar: 'مستطيل', prst: 'rect', d: (w, h) => `M0 0H${f(w)}V${f(h)}H0Z` },
  round: { en: 'Rounded rectangle', ar: 'مستطيل مدوّر', prst: 'roundRect', adj: 0.1667, d: (w, h, a = 0.1667) => { const r = f(Math.min(w, h) * clamp(a, 0, 0.5)); return `M${r} 0H${f(w - r)}A${r} ${r} 0 0 1 ${f(w)} ${r}V${f(h - r)}A${r} ${r} 0 0 1 ${f(w - r)} ${f(h)}H${r}A${r} ${r} 0 0 1 0 ${f(h - r)}V${r}A${r} ${r} 0 0 1 ${r} 0Z`; } },
  ellipse: { en: 'Oval', ar: 'شكل بيضاوي', prst: 'ellipse', d: (w, h) => `M0 ${f(h / 2)}A${f(w / 2)} ${f(h / 2)} 0 1 0 ${f(w)} ${f(h / 2)}A${f(w / 2)} ${f(h / 2)} 0 1 0 0 ${f(h / 2)}Z` },
  triangle: { en: 'Triangle', ar: 'مثلث', prst: 'triangle', d: (w, h) => poly([[w / 2, 0], [w, h], [0, h]]) },
  rtri: { en: 'Right triangle', ar: 'مثلث قائم', prst: 'rtTriangle', d: (w, h) => poly([[0, 0], [w, h], [0, h]]) },
  diamond: { en: 'Diamond', ar: 'معين', prst: 'diamond', d: (w, h) => poly([[w / 2, 0], [w, h / 2], [w / 2, h], [0, h / 2]]) },
  pentagon: { en: 'Pentagon', ar: 'خماسي', prst: 'pentagon', d: (w, h) => ngon(w, h, 5) },
  hexagon: { en: 'Hexagon', ar: 'سداسي', prst: 'hexagon', d: (w, h) => poly([[w * 0.25, 0], [w * 0.75, 0], [w, h / 2], [w * 0.75, h], [w * 0.25, h], [0, h / 2]]) },
  star5: { en: 'Star', ar: 'نجمة', prst: 'star5', d: (w, h) => star(w, h, 5, 0.382) },
  star4: { en: '4-point star', ar: 'نجمة رباعية', prst: 'star4', d: (w, h) => star(w, h, 4, 0.3) },
  star8: { en: '8-point star', ar: 'نجمة ثمانية', prst: 'star8', d: (w, h) => star(w, h, 8, 0.72) },
  arrowR: { en: 'Right arrow', ar: 'سهم لليمين', prst: 'rightArrow', d: (w, h) => poly([[0, h * 0.3], [w * 0.6, h * 0.3], [w * 0.6, 0], [w, h / 2], [w * 0.6, h], [w * 0.6, h * 0.7], [0, h * 0.7]]) },
  arrowL: { en: 'Left arrow', ar: 'سهم لليسار', prst: 'leftArrow', d: (w, h) => poly([[w, h * 0.3], [w * 0.4, h * 0.3], [w * 0.4, 0], [0, h / 2], [w * 0.4, h], [w * 0.4, h * 0.7], [w, h * 0.7]]) },
  arrowU: { en: 'Up arrow', ar: 'سهم لأعلى', prst: 'upArrow', d: (w, h) => poly([[w * 0.3, h], [w * 0.3, h * 0.4], [0, h * 0.4], [w / 2, 0], [w, h * 0.4], [w * 0.7, h * 0.4], [w * 0.7, h]]) },
  arrowD: { en: 'Down arrow', ar: 'سهم لأسفل', prst: 'downArrow', d: (w, h) => poly([[w * 0.3, 0], [w * 0.7, 0], [w * 0.7, h * 0.6], [w, h * 0.6], [w / 2, h], [0, h * 0.6], [w * 0.3, h * 0.6]]) },
  chevron: { en: 'Chevron', ar: 'شيفرون', prst: 'chevron', d: (w, h) => { const k = Math.min(w * 0.5, h * 0.5); return poly([[0, 0], [w - k, 0], [w, h / 2], [w - k, h], [0, h], [k, h / 2]]); } },
  pentArrow: { en: 'Pentagon arrow', ar: 'سهم خماسي', prst: 'homePlate', d: (w, h) => { const k = Math.min(w * 0.5, h * 0.5); return poly([[0, 0], [w - k, 0], [w, h / 2], [w - k, h], [0, h]]); } },
  parallelogram: { en: 'Parallelogram', ar: 'متوازي أضلاع', prst: 'parallelogram', d: (w, h) => { const k = Math.min(w * 0.25, h * 0.5); return poly([[k, 0], [w, 0], [w - k, h], [0, h]]); } },
  trapezoid: { en: 'Trapezoid', ar: 'شبه منحرف', prst: 'trapezoid', d: (w, h) => { const k = Math.min(w * 0.25, h * 0.5); return poly([[k, 0], [w - k, 0], [w, h], [0, h]]); } },
  plus: { en: 'Cross', ar: 'علامة زائد', prst: 'plus', d: (w, h) => { const a = w / 3, b = h / 3; return poly([[a, 0], [a * 2, 0], [a * 2, b], [w, b], [w, b * 2], [a * 2, b * 2], [a * 2, h], [a, h], [a, b * 2], [0, b * 2], [0, b], [a, b]]); } },
  heart: { en: 'Heart', ar: 'قلب', prst: 'heart', d: (w, h) => `M${f(w / 2)} ${f(h)}C${f(-w * 0.1)} ${f(h * 0.55)} ${f(w * 0.05)} ${f(-h * 0.08)} ${f(w / 2)} ${f(h * 0.28)}C${f(w * 0.95)} ${f(-h * 0.08)} ${f(w * 1.1)} ${f(h * 0.55)} ${f(w / 2)} ${f(h)}Z` },
  bubble: { en: 'Speech bubble', ar: 'فقاعة كلام', prst: 'wedgeRoundRectCallout', adj: 0.1667, d: (w, h) => { const r = f(Math.min(w, h) * 0.12), by = f(h * 0.8); return `M${r} 0H${f(w - r)}A${r} ${r} 0 0 1 ${f(w)} ${r}V${f(by - r)}A${r} ${r} 0 0 1 ${f(w - r)} ${by}H${f(w * 0.42)}L${f(w * 0.2)} ${f(h)}L${f(w * 0.28)} ${by}H${r}A${r} ${r} 0 0 1 0 ${f(by - r)}V${r}A${r} ${r} 0 0 1 ${r} 0Z`; } },
  donut: { en: 'Ring', ar: 'حلقة', prst: 'donut', d: (w, h) => { const a = Math.min(w, h) * 0.2; const o = `M0 ${f(h / 2)}A${f(w / 2)} ${f(h / 2)} 0 1 0 ${f(w)} ${f(h / 2)}A${f(w / 2)} ${f(h / 2)} 0 1 0 0 ${f(h / 2)}Z`; const rx = f(w / 2 - a), ry = f(h / 2 - a); return `${o}M${f(a)} ${f(h / 2)}A${rx} ${ry} 0 1 1 ${f(w - a)} ${f(h / 2)}A${rx} ${ry} 0 1 1 ${f(a)} ${f(h / 2)}Z`; }, evenodd: true },
  cloud: { en: 'Cloud', ar: 'سحابة', prst: 'cloud', d: (w, h) => `M${f(w * 0.2)} ${f(h * 0.85)}A${f(w * 0.17)} ${f(h * 0.25)} 0 0 1 ${f(w * 0.17)} ${f(h * 0.45)}A${f(w * 0.2)} ${f(h * 0.28)} 0 0 1 ${f(w * 0.42)} ${f(h * 0.2)}A${f(w * 0.2)} ${f(h * 0.22)} 0 0 1 ${f(w * 0.72)} ${f(h * 0.25)}A${f(w * 0.2)} ${f(h * 0.28)} 0 0 1 ${f(w * 0.85)} ${f(h * 0.55)}A${f(w * 0.17)} ${f(h * 0.27)} 0 0 1 ${f(w * 0.8)} ${f(h * 0.85)}Z` },
};
export const SHAPE_ORDER = ['rect', 'round', 'ellipse', 'triangle', 'rtri', 'diamond', 'pentagon', 'hexagon', 'star5', 'star4', 'star8', 'arrowR', 'arrowL', 'arrowU', 'arrowD', 'chevron', 'pentArrow', 'parallelogram', 'trapezoid', 'plus', 'heart', 'bubble', 'donut', 'cloud'];
export const PRST_TO_SHAPE = Object.fromEntries(Object.entries(SHAPES).map(([k, v]) => [v.prst, k]));
Object.assign(PRST_TO_SHAPE, { flowChartProcess: 'rect', snip1Rect: 'rect', snip2SameRect: 'rect', round2SameRect: 'round', round1Rect: 'round', flowChartTerminator: 'round', flowChartDecision: 'diamond', octagon: 'hexagon', rightTriangle: 'rtri', mathPlus: 'plus', wedgeEllipseCallout: 'bubble', wedgeRectCallout: 'bubble', cube: 'rect', can: 'round', frame: 'rect', teardrop: 'ellipse', pie: 'ellipse', chord: 'ellipse', blockArc: 'donut', noSmoking: 'donut', smileyFace: 'ellipse', sun: 'star8', moon: 'ellipse', lightningBolt: 'star4', star6: 'star8', star7: 'star8', star10: 'star8', star12: 'star8', star16: 'star8', star24: 'star8', star32: 'star8' });
export const shapePath = (id, w, h, adj) => (SHAPES[id] || SHAPES.rect).d(Math.max(0.1, w), Math.max(0.1, h), adj);

// ---- text ----------------------------------------------------------------------------------------------------------------------
export const ALIGNS = ['start', 'center', 'end', 'just'];
export const BULLETS = ['dot', 'dash', 'num', 'anum', 'alpha', 'roman'];
export const run = (t, o = {}) => ({ t, ...o });
export const para = (text = '', o = {}) => ({ r: text === '' ? [] : [{ t: text }], ...o });
export const paraText = p => p.r.map(x => x.t).join('');
export const textOf = tx => (tx && tx.p ? tx.p.map(paraText).join('\n') : '');
export const hasText = tx => !!(tx && tx.p && tx.p.some(p => p.r.some(x => x.t)));
export const makeText = (lines, o = {}) => ({ p: (Array.isArray(lines) ? lines : [lines]).map(l => (typeof l === 'string' ? para(l) : l)), va: 't', ins: [7.2, 3.6, 7.2, 3.6], fit: false, z: 24, c: '@ink', f: '', ...o });
export const isRtlText = s => /[\u0590-\u08FF\uFB1D-\uFDFF\uFE70-\uFEFF]/.test(s) && !/^[^\u0590-\u08FF\uFB1D-\uFDFF\uFE70-\uFEFFA-Za-z]*[A-Za-z]/.test(s);
export function firstStrong(s) {
  for (const ch of s) { if (/[\u0590-\u08FF\uFB1D-\uFDFF\uFE70-\uFEFF]/.test(ch)) return 'rtl'; if (/[A-Za-z\u00C0-\u02B8\u0370-\u03FF\u0400-\u052F]/.test(ch)) return 'ltr'; }
  return null;
}
// The direction a paragraph runs in: its own, or the first strong letter, or the deck's.
export const paraDir = (p, deckDir) => (p.dir === 'rtl' || p.dir === 'ltr' ? p.dir : (firstStrong(paraText(p)) || deckDir));
export function words(deck) {
  let n = 0;
  for (const s of deck.slides) for (const o of s.objs) { const c = (o.tx ? textOf(o.tx) : '') + ' ' + (o.rows ? o.rows.flat().map(c => textOf(c.tx || c)).join(' ') : ''); n += (c.match(/[\p{L}\p{N}]+/gu) || []).length; }
  return n;
}

// ---- objects -------------------------------------------------------------------------------------------------------------------
const base = (k, x, y, w, h, o) => ({ id: uid(), k, x, y, w, h, rot: 0, ...o });
export const textBox = (x, y, w, h, lines = '', o = {}) => base('text', x, y, w, h, { fill: null, ln: null, tx: makeText(lines, o.tx), ...strip(o, 'tx') });
export const shapeObj = (shape, x, y, w, h, o = {}) => base('shape', x, y, w, h, { shape, fill: '@accent', ln: null, tx: makeText('', { z: 20, va: 'm', c: '@white', ...(o.tx || {}) }), ...strip(o, 'tx') });
export const lineObj = (x, y, w, h, o = {}) => base('line', x, y, w, h, { ln: { c: '@ink', w: 3, d: 'solid' }, hd: 'none', tl: 'none', fx: false, fy: false, ...o });
export const imageObj = (img, x, y, w, h, o = {}) => base('image', x, y, w, h, { img, crop: null, ln: null, mask: 'rect', alt: '', ...o });
export const tableObj = (rows, cols, x, y, w, h, o = {}) => {
  const cw = Array(cols).fill(w / cols), rh = Array(rows).fill(h / rows);
  const cell = () => ({ p: [para('')], fill: null, cs: 1, rs: 1 });
  return base('table', x, y, w, h, { rows: Array.from({ length: rows }, () => Array.from({ length: cols }, cell)), cw, rh, hdr: true, band: true, tx: { z: 18, c: '@ink', f: '', b: false }, ...o });
};
export const CHART_TYPES = {
  column: ['Columns', 'أعمدة'], bar: ['Bars', 'أشرطة'], line: ['Line', 'خطي'],
  pie: ['Pie', 'دائري'], donut: ['Doughnut', 'حلقي'],
};
export const CHART_LIMITS = { categories: 200, series: 12 };
const CHART_COLORS = ['@accent', '@accent2', '@accent3', '#7A5CA8', '#2E9CA6', '#C2A02E'];
export function cleanChart(chart) {
  if (!chart || !Object.hasOwn(CHART_TYPES, chart.type) || !Array.isArray(chart.categories) || !Array.isArray(chart.series)) return null;
  const categories = chart.categories.slice(0, CHART_LIMITS.categories).map(c => str(c, 200));
  if (!categories.length) return null;
  const series = chart.series.slice(0, CHART_LIMITS.series).filter(s => s && Array.isArray(s.values)).map(s => ({
    name: str(s.name, 200),
    values: categories.map((_, i) => {
      const v = s.values[i];
      return typeof v === 'number' && Number.isFinite(v) && Math.abs(v) <= 1e100 ? v : null;
    }),
    color: cleanColor(s.color) || '@accent',
  }));
  if (!series.length) return null;
  const circular = chart.type === 'pie' || chart.type === 'donut';
  if (circular && series.length !== 1) return null;
  const result = {
    type: chart.type, title: str(chart.title, 300), categories, series,
    legend: ['none', 'top', 'bottom', 'right', 'left'].includes(chart.legend) ? chart.legend : 'bottom',
    grid: !circular && chart.grid !== false, stacked: !circular && chart.type !== 'line' && !!chart.stacked,
    xTitle: circular ? '' : str(chart.xTitle, 200), yTitle: circular ? '' : str(chart.yTitle, 200),
  };
  if (circular) result.pointColors = categories.map((_, i) => cleanColor(chart.pointColors?.[i]) || CHART_COLORS[i % CHART_COLORS.length]);
  return result;
}
export const chartObj = (chart, x, y, w, h, o = {}) => base('chart', x, y, w, h, { chart: cleanChart(chart), ...o });
export const TABLE_INSETS = [7.2, 3.6, 7.2, 3.6];
export function tableCellFill(table, cell, row) {
  if (cell.noFill) return null;
  return cell.fill || (table.hdr && row === 0 ? '@accent' : table.band && row % 2 === (table.hdr ? 0 : 1) ? '@card' : null);
}
export function tableCellStyle(table, cell, row) {
  const head = table.hdr && row === 0;
  return {
    ...table.tx, b: head || table.tx.b, i: false,
    c: head && !cell.fill && !cell.noFill ? '@white' : table.tx.c,
    ...cell.style,
  };
}
export function linePoints(o) {
  const cx = o.x + o.w / 2, cy = o.y + o.h / 2;
  const a = o.rot * Math.PI / 180, cos = Math.cos(a), sin = Math.sin(a);
  const x = o.w / 2 * (o.fx ? 1 : -1), y = o.h / 2 * (o.fy ? 1 : -1);
  const dx = x * cos - y * sin, dy = x * sin + y * cos;
  return [[cx + dx, cy + dy], [cx - dx, cy - dy]];
}
function strip(o, ...keys) { const r = { ...o }; for (const k of keys) delete r[k]; return r; }
export const cellCount = t => t.rows.reduce((n, r) => n + r.length, 0);
export const isText = o => o.k === 'text' || o.k === 'shape';
export const kindLabel = o => ({ text: ['Text box', 'مربع نص'], shape: ['Shape', 'شكل'], image: ['Picture', 'صورة'], line: ['Line', 'خط'], table: ['Table', 'جدول'], chart: ['Chart', 'مخطط'] }[o.k] || ['Object', 'عنصر']);

// ---- layouts -------------------------------------------------------------------------------------------------------------------
// Placeholders keep their role (title, subtitle, body) when the layout changes. Columns swap sides in a right-to-left deck.
export const LAYOUTS = {
  title: { en: 'Title', ar: 'عنوان' }, titleContent: { en: 'Title and content', ar: 'عنوان ومحتوى' }, section: { en: 'Section header', ar: 'عنوان قسم' },
  twoContent: { en: 'Two columns', ar: 'عمودان' }, compare: { en: 'Comparison', ar: 'مقارنة' }, picture: { en: 'Picture and text', ar: 'صورة ونص' },
  titleOnly: { en: 'Title only', ar: 'عنوان فقط' }, quote: { en: 'Quote', ar: 'اقتباس' }, blank: { en: 'Blank', ar: 'فارغة' },
};
export const LAYOUT_ORDER = Object.keys(LAYOUTS);
export const PH_HINT = { title: ['Click to add a title', 'انقر لإضافة عنوان'], sub: ['Click to add a subtitle', 'انقر لإضافة عنوان فرعي'], body: ['Click to add text', 'انقر لإضافة نص'], pic: ['Click to add a picture', 'انقر لإضافة صورة'] };
export const phHintKind = ph => (ph === 'title' ? 'title' : ph === 'sub' ? 'sub' : ph === 'pic' ? 'pic' : 'body');
export function layoutFrames(layout, deck) {
  const [W, H] = deck.size, rtl = deck.dir === 'rtl', m = Math.round(W * 0.0667), gap = 32;
  const full = W - 2 * m;
  const tTop = 36, tH = Math.round(H * 0.19), bTop = tTop + tH + 14, bH = H - bTop - 48;
  const col = n => { const w = (full - gap * (n - 1)) / n; return Array.from({ length: n }, (_, i) => { const idx = rtl ? n - 1 - i : i; return { x: m + idx * (w + gap), w }; }); };
  const T = (o = {}) => ({ ph: 'title', x: m, y: tTop, w: full, h: tH, z: 38, va: 'm', b: true, f: '@head', ...o });
  const B = (o = {}) => ({ ph: 'body', x: m, y: bTop, w: full, h: bH, z: 26, va: 't', bu: 'dot', fit: true, ...o });
  switch (layout) {
    case 'title': return [{ ph: 'title', x: m, y: Math.round(H * 0.27), w: full, h: Math.round(H * 0.24), z: 50, va: 'b', b: true, f: '@head', al: 'start' }, { ph: 'sub', x: m, y: Math.round(H * 0.54), w: full, h: Math.round(H * 0.16), z: 26, va: 't', c: '@muted', al: 'start' }];
    case 'section': return [{ ph: 'title', x: m, y: Math.round(H * 0.34), w: full, h: Math.round(H * 0.2), z: 46, va: 'b', b: true, f: '@head', al: 'start' }, { ph: 'sub', x: m, y: Math.round(H * 0.57), w: full, h: Math.round(H * 0.14), z: 24, va: 't', c: '@muted', al: 'start' }];
    case 'titleContent': return [T(), B()];
    case 'titleOnly': return [T()];
    case 'twoContent': { const [a, b] = col(2); return [T(), B({ ...a, z: 24 }), B({ ph: 'body2', ...b, z: 24 })]; }
    case 'compare': { const [a, b] = col(2), hh = 44; return [T(), { ph: 'body', x: a.x, y: bTop, w: a.w, h: hh, z: 24, va: 'm', b: true, c: '@accent' }, B({ ph: 'body2', x: a.x, y: bTop + hh + 6, w: a.w, h: bH - hh - 6, z: 22 }), { ph: 'body3', x: b.x, y: bTop, w: b.w, h: hh, z: 24, va: 'm', b: true, c: '@accent' }, B({ ph: 'body4', x: b.x, y: bTop + hh + 6, w: b.w, h: bH - hh - 6, z: 22 })]; }
    case 'picture': { const [a, b] = col(2); const pw = Math.round(full * 0.46), tw = full - pw - gap; const px = rtl ? m + tw + gap : m, tx = rtl ? m : m + pw + gap; void a; void b; return [T({ x: tx, w: tw, y: 48, h: 110, z: 34 }), B({ x: tx, w: tw, y: 176, h: H - 176 - 48, z: 22 }), { ph: 'pic', x: px, y: 48, w: pw, h: H - 96 }]; }
    case 'quote': return [{ ph: 'body', x: m + 40, y: Math.round(H * 0.24), w: full - 80, h: Math.round(H * 0.34), z: 36, va: 'm', i: true, f: '@head', al: 'center' }, { ph: 'sub', x: m + 40, y: Math.round(H * 0.62), w: full - 80, h: 44, z: 20, va: 't', c: '@muted', al: 'center' }];
    default: return [];
  }
}
export function placeholderObj(fr, deck) {
  const { ph, x, y, w, h } = fr;
  if (ph === 'pic') return base('shape', x, y, w, h, { ph, shape: 'rect', fill: '@card', ln: { c: '@line', w: 1.5, d: 'dash' }, tx: makeText('', { z: 18, va: 'm', c: '@muted' }), alt: '' });
  const rtl = deck.dir === 'rtl';
  const p = fr.bu ? { bu: fr.bu } : {};
  const first = { ...p, ...(fr.al ? { al: fr.al } : {}) };
  void rtl;
  return base('text', x, y, w, h, { ph, fill: null, ln: null, tx: makeText([para('', first)], { z: fr.z || 24, va: fr.va || 't', c: fr.c || '@ink', f: fr.f || '', b: !!fr.b, i: !!fr.i, fit: !!fr.fit }) });
}
// Apply a layout to a slide: placeholders move to the layout's frames (matched by role), new ones are added, empty extras go.
export function applyLayout(slide, layout, deck) {
  const frames = layoutFrames(layout, deck);
  const have = new Map(slide.objs.filter(o => o.ph).map(o => [o.ph, o]));
  const loose = slide.objs.filter(o => o.ph && !frames.some(f => f.ph === o.ph));
  const out = slide.objs.filter(o => !o.ph || frames.some(f => f.ph === o.ph));
  // a placeholder with text that has no place in the new layout becomes a plain text box
  for (const o of loose) if (hasText(o.tx)) { delete o.ph; out.push(o); }
  const dropped = new Set(loose.filter(o => !hasText(o.tx)).map(o => o.id));
  const result = out.filter(o => !dropped.has(o.id));
  for (const fr of frames) {
    let o = have.get(fr.ph);
    const fresh = placeholderObj(fr, deck);
    if (!o) { result.unshift(fresh); continue; }
    Object.assign(o, { x: fr.x, y: fr.y, w: fr.w, h: fr.h, rot: 0 });
    if (o.k === 'text') { o.tx.va = fresh.tx.va; o.tx.fit = fresh.tx.fit; if (!hasText(o.tx)) o.tx = fresh.tx; else { o.tx.z = fresh.tx.z; o.tx.c = fresh.tx.c; o.tx.f = fresh.tx.f; o.tx.b = fresh.tx.b; o.tx.i = fresh.tx.i; } }
    else if (o.k === 'shape' && fr.ph !== 'pic') { /* keep its own look */ }
  }
  // placeholders first, in the layout's order, so reading order is title, then content
  const order = new Map(frames.map((f, i) => [f.ph, i]));
  const phs = result.filter(o => o.ph).sort((a, b) => order.get(a.ph) - order.get(b.ph));
  const others = result.filter(o => !o.ph);
  slide.objs = [...phs, ...others];
  slide.layout = layout;
}
export const newSlide = (layout, deck, o = {}) => { const s = { id: uid(), layout: 'blank', bg: null, notes: '', trans: null, hide: false, objs: [], ...o }; applyLayout(s, layout, deck); return s; };

// ---- the deck ------------------------------------------------------------------------------------------------------------------
export function newDeck({ theme = 'amber', lang = 'en', size = '16:9', dir } = {}) {
  const th = themeById(theme), sz = SIZES[size] || SIZES['16:9'];
  return { v: 1, size: [...sz], dir: dir || (lang === 'ar' ? 'rtl' : 'ltr'), lang, theme: th.id, colors: { ...th.c }, head: th.head, body: th.body, deco: th.deco, trans: 'none', footer: { num: false, text: '', first: false }, slides: [] };
}
export function setTheme(deck, id) {
  const th = themeById(id);
  deck.theme = th.id; deck.colors = { ...th.c }; deck.head = th.head; deck.body = th.body; deck.deco = th.deco;
}
export const TRANSITIONS = { none: ['None', 'بلا'], fade: ['Fade', 'تلاشي'], push: ['Push', 'دفع'], wipe: ['Wipe', 'مسح'], zoom: ['Zoom', 'تقريب'], cover: ['Cover', 'تغطية'] };

// ---- cleaning ------------------------------------------------------------------------------------------------------------------
const NUM = (v, d = 0, lo = -20000, hi = 20000) => num(v, lo, hi, d);
function cleanGradient(value) {
  if (!value || !Array.isArray(value.stops)) return null;
  const stops = value.stops.slice(0, 64).flatMap(s => {
    const c = s && cleanColor(s.c);
    return c ? [{ c, p: num(s.p, 0, 1, 0), a: num(s.a ?? 1, 0, 1, 1) }] : [];
  }).sort((a, b) => a.p - b.p);
  return stops.length >= 2 ? { angle: num(value.angle, 0, 360, 0), stops } : null;
}
const LN = l => {
  if (!l || typeof l !== 'object') return null;
  const c = cleanColor(l.c);
  if (!c) return null;
  return { c, w: num(l.w, 0.25, 40, 1), d: ['solid', 'dash', 'dot'].includes(l.d) ? l.d : 'solid' };
};
export const FONTREF = f => (typeof f === 'string' && /^@(head|body)$/.test(f) ? f : cleanFont(f));
const URL_OK = u => (typeof u === 'string' && /^(https?:\/\/|mailto:|tel:)/i.test(u.trim()) ? u.trim().slice(0, 500) : '');
export function cleanRun(r) {
  if (!r || typeof r !== 'object') return null;
  const t = str(r.t, MAX_TEXT);
  if (!t) return null;
  const o = { t };
  if (r.b === true) o.b = true; else if (r.b === false) o.b = false;
  if (r.i === true) o.i = true; else if (r.i === false) o.i = false;
  if (r.u) o.u = true; if (r.s) o.s = true;
  const c = cleanColor(r.c); if (c) o.c = c;
  const h = cleanColor(r.h); if (h) o.h = h;
  if (r.z != null) { const z = num(r.z, 1, 400, 0); if (z) o.z = z; }
  const fn = FONTREF(r.f); if (fn) o.f = fn;
  const a = URL_OK(r.a); if (a) o.a = a;
  return o;
}
export function cleanPara(p) {
  const o = { r: [] };
  if (p && Array.isArray(p.r)) for (const r of p.r.slice(0, 600)) { const x = cleanRun(r); if (x) o.r.push(x); }
  if (!p || typeof p !== 'object') return o;
  if (ALIGNS.includes(p.al)) o.al = p.al;
  if (p.dir === 'rtl' || p.dir === 'ltr') o.dir = p.dir;
  if (BULLETS.includes(p.bu)) o.bu = p.bu;
  const lv = num(p.lv, 0, 8, 0); if (lv) o.lv = Math.round(lv);
  const ls = num(p.ls, 0.5, 4, 0); if (ls) o.ls = ls;
  const sb = num(p.sb, 0, 200, 0); if (sb) o.sb = sb;
  const sa = num(p.sa, 0, 200, 0); if (sa) o.sa = sa;
  return o;
}
export function cleanText(tx, d = {}) {
  const o = tx && typeof tx === 'object' ? tx : {};
  const p = (Array.isArray(o.p) ? o.p : []).slice(0, 400).map(cleanPara);
  return {
    p: p.length ? p : [{ r: [] }],
    va: ['t', 'm', 'b'].includes(o.va) ? o.va : (d.va || 't'),
    ins: Array.isArray(o.ins) && o.ins.length === 4 ? o.ins.map(v => num(v, 0, 200, 4)) : [7.2, 3.6, 7.2, 3.6],
    fit: !!o.fit,
    z: num(o.z, 1, 400, d.z || 24), c: cleanColor(o.c) || d.c || '@ink', f: FONTREF(o.f) || '', b: !!o.b, i: !!o.i,
  };
}
export function cleanObj(o, imageIds) {
  if (!o || typeof o !== 'object') return null;
  const k = ['text', 'shape', 'image', 'line', 'table', 'chart'].includes(o.k) ? o.k : null;
  if (!k) return null;
  const out = { id: typeof o.id === 'string' && /^[\w-]{1,40}$/.test(o.id) ? o.id : uid(), k, x: NUM(o.x), y: NUM(o.y), w: NUM(o.w, 10, -20000, 20000), h: NUM(o.h, 10, -20000, 20000), rot: ((NUM(o.rot, 0, -3600, 3600) % 360) + 360) % 360 };
  if (k !== 'line') { out.w = Math.max(1, out.w); out.h = Math.max(1, out.h); } else { out.w = Math.abs(out.w); out.h = Math.abs(out.h); }
  if (['title', 'sub', 'body', 'body2', 'body3', 'body4', 'pic'].includes(o.ph)) out.ph = o.ph;
  if (typeof o.alt === 'string' && o.alt) out.alt = str(o.alt, 500);
  if (typeof o.name === 'string' && o.name) out.name = str(o.name, 80);
  if (o.lock) out.lock = true;
  if (o.op != null) { const op = num(o.op, 0, 1, 1); if (op < 1) out.op = op; }
  if (o.shd) out.shd = true;
  if (k === 'text' || k === 'shape') {
    out.fill = cleanColor(o.fill); out.ln = LN(o.ln); out.tx = cleanText(o.tx);
    const gradient = cleanGradient(o.gradient);
    if (gradient) { out.gradient = gradient; out.fill = gradient.stops[0].c; }
    if (o.fa != null && o.fa < 1) out.fa = num(o.fa, 0, 1, 1);
    if (o.fx) out.fx = true;
    if (o.fy) out.fy = true;
    if (k === 'shape') { out.shape = SHAPES[o.shape] ? o.shape : 'rect'; if (o.adj != null) out.adj = num(o.adj, 0, 0.5, 0.1667); }
  } else if (k === 'image') {
    if (typeof o.img !== 'string' || !/^[\w-]{1,60}$/.test(o.img)) return null;
    out.img = o.img; out.ln = LN(o.ln); out.mask = ['rect', 'ellipse', 'round'].includes(o.mask) ? o.mask : 'rect';
    const c = o.crop && typeof o.crop === 'object' ? o.crop : null;
    if (c) { const cr = { l: num(c.l, 0, 0.95, 0), t: num(c.t, 0, 0.95, 0), r: num(c.r, 0, 0.95, 0), b: num(c.b, 0, 0.95, 0) }; if (cr.l + cr.r < 0.98 && cr.t + cr.b < 0.98 && (cr.l || cr.t || cr.r || cr.b)) out.crop = cr; }
    if (o.fx) out.fx = true; if (o.fy) out.fy = true;
    void imageIds;
  } else if (k === 'line') {
    out.ln = LN(o.ln) || { c: '@ink', w: 3, d: 'solid' };
    const ends = ['none', 'arrow', 'dot'];
    out.hd = ends.includes(o.hd) ? o.hd : 'none'; out.tl = ends.includes(o.tl) ? o.tl : 'none'; out.fx = !!o.fx; out.fy = !!o.fy;
  } else if (k === 'chart') {
    out.chart = cleanChart(o.chart);
    if (!out.chart) return null;
  } else if (k === 'table') {
    const rows = (Array.isArray(o.rows) ? o.rows : []).slice(0, 60).map(r => (Array.isArray(r) ? r : []).slice(0, 30));
    const cols = Math.max(1, ...rows.map(r => r.length));
    if (!rows.length) return null;
    out.rows = rows.map(r => Array.from({ length: cols }, (_, i) => {
      const c = r[i] && typeof r[i] === 'object' ? r[i] : {};
      const cell = { p: (Array.isArray(c.p) ? c.p : [{ r: [] }]).slice(0, 80).map(cleanPara), fill: cleanColor(c.fill), cs: Math.round(num(c.cs, 1, cols, 1)), rs: Math.round(num(c.rs, 1, rows.length, 1)) };
      if (c.noFill) cell.noFill = true;
      if (Array.isArray(c.ins) && c.ins.length === 4) cell.ins = c.ins.map((v, i) => num(v, 0, 200, TABLE_INSETS[i]));
      if (c.style && typeof c.style === 'object') {
        const style = {};
        if (c.style.z != null) style.z = num(c.style.z, 1, 400, 18);
        if (cleanColor(c.style.c)) style.c = cleanColor(c.style.c);
        if (typeof c.style.f === 'string') style.f = FONTREF(c.style.f) || '';
        for (const k of ['b', 'i']) if (typeof c.style[k] === 'boolean') style[k] = c.style[k];
        if (Object.keys(style).length) cell.style = style;
      }
      if (c.merged) cell.merged = true;
      if (ALIGNS.includes(c.al)) cell.al = c.al;
      if (['t', 'm', 'b'].includes(c.va)) cell.va = c.va;
      if (!cell.p.length) cell.p = [{ r: [] }];
      return cell;
    }));
    const fit = (arr, n, total) => { const a = Array.isArray(arr) && arr.length === n ? arr.map(v => num(v, 8, 5000, total / n)) : Array(n).fill(total / n); return a; };
    out.cw = fit(o.cw, cols, out.w); out.rh = fit(o.rh, rows.length, out.h);
    out.w = out.cw.reduce((a, b) => a + b, 0); out.h = out.rh.reduce((a, b) => a + b, 0);
    out.hdr = o.hdr !== false; out.band = !!o.band;
    const d = o.tx && typeof o.tx === 'object' ? o.tx : {};
    out.tx = { z: num(d.z, 1, 400, 18), c: cleanColor(d.c) || '@ink', f: FONTREF(d.f) || '', b: !!d.b };
    repairTable(out);
  }
  return out;
}

// Merged cells must each sit under a cell that spans over them; anything else is an ordinary cell again.
export function repairTable(t) {
  const R = t.rows.length, C = t.rows[0].length, covered = t.rows.map(r => r.map(() => false));
  t.rows.forEach((r, ri) => r.forEach((c, ci) => {
    if (c.merged) return;
    c.cs = Math.max(1, Math.min(c.cs || 1, C - ci)); c.rs = Math.max(1, Math.min(c.rs || 1, R - ri));
    for (let y = 0; y < c.rs; y++) for (let x = 0; x < c.cs; x++) if (x || y) covered[ri + y][ci + x] = true;
  }));
  t.rows.forEach((r, ri) => r.forEach((c, ci) => { if (c.merged && !covered[ri][ci]) delete c.merged; if (covered[ri][ci]) c.merged = true; }));
  t.w = t.cw.reduce((a, b) => a + b, 0); t.h = t.rh.reduce((a, b) => a + b, 0);
  return t;
}
export function cleanSlide(s, imageIds) {
  if (!s || typeof s !== 'object') return null;
  const bg = s.bg && typeof s.bg === 'object' ? s.bg : null;
  let b = null;
  if (bg && cleanColor(bg.c)) b = { c: cleanColor(bg.c) };
  else if (bg && Array.isArray(bg.g) && cleanColor(bg.g[0]) && cleanColor(bg.g[1])) b = { g: [cleanColor(bg.g[0]), cleanColor(bg.g[1]), num(bg.g[2], 0, 360, 90)] };
  const seen = new Set();
  const objs = [];
  for (const o of (Array.isArray(s.objs) ? s.objs : []).slice(0, MAX_OBJS)) {
    const c = cleanObj(o, imageIds);
    if (!c) continue;
    while (seen.has(c.id)) c.id = uid();
    seen.add(c.id); objs.push(c);
  }
  return {
    id: typeof s.id === 'string' && /^[\w-]{1,40}$/.test(s.id) ? s.id : uid(),
    layout: LAYOUTS[s.layout] ? s.layout : 'blank', bg: b, notes: str(s.notes, 20000), trans: TRANSITIONS[s.trans] ? s.trans : null, hide: !!s.hide, objs,
  };
}
export function cleanDeck(raw, lang = 'en') {
  const r = raw && typeof raw === 'object' ? raw : {};
  const d = newDeck({ lang });
  const th = themeById(r.theme);
  const sz = Array.isArray(r.size) ? [num(r.size[0], 144, 3000, 960), num(r.size[1], 144, 3000, 540)] : d.size;
  const colors = { ...th.c };
  if (r.colors && typeof r.colors === 'object') for (const k of TOKENS) { const c = cleanColor(r.colors[k]); if (c && c[0] === '#') colors[k] = c; }
  const deck = {
    v: 1, size: sz, dir: r.dir === 'rtl' || r.dir === 'ltr' ? r.dir : d.dir, lang: r.lang === 'ar' ? 'ar' : 'en', theme: th.id, colors,
    head: cleanFont(r.head) || th.head, body: cleanFont(r.body) || th.body, deco: DECOS.includes(r.deco) ? r.deco : th.deco, trans: TRANSITIONS[r.trans] ? r.trans : 'none',
    footer: { num: !!(r.footer && r.footer.num), text: str(r.footer && r.footer.text, 200), first: !!(r.footer && r.footer.first) }, slides: [],
  };
  for (const s of (Array.isArray(r.slides) ? r.slides : []).slice(0, MAX_SLIDES)) { const c = cleanSlide(s); if (c) deck.slides.push(c); }
  const ids = new Set();
  for (const s of deck.slides) { while (ids.has(s.id)) s.id = uid(); ids.add(s.id); }
  return deck;
}
// Picture ids a deck uses, for saving only what is needed.
export function usedImages(deck) { const out = new Set(); for (const s of deck.slides) for (const o of s.objs) if (o.k === 'image') out.add(o.img); return out; }
export function deckTitle(deck) {
  for (const s of deck.slides) for (const o of s.objs) if ((o.ph === 'title' || o.ph === 'body') && hasText(o.tx)) return textOf(o.tx).split('\n')[0].slice(0, 120);
  return '';
}

// ---- pictures ------------------------------------------------------------------------------------------------------------------
// Pictures are stored as blobs beside the deck. The model refers to them by id.
export class Images {
  constructor() { this.map = new Map(); }
  put(id, blob, w, h) { this.drop(id); this.map.set(id, { blob, w, h, url: URL.createObjectURL(blob) }); return id; }
  get(id) { return this.map.get(id) || null; }
  url(id) { const e = this.map.get(id); return e ? e.url : ''; }
  drop(id) { const e = this.map.get(id); if (e) { URL.revokeObjectURL(e.url); this.map.delete(id); } }
  ids() { return [...this.map.keys()]; }
  clear() { for (const id of [...this.map.keys()]) this.drop(id); }
}

export const clone = v => JSON.parse(JSON.stringify(v));
