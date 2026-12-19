// How an Excel Table looks: a header row and banded rows in the table style's colour.
// Excel names its styles TableStyleLight1-21, TableStyleMedium1-28 and TableStyleDark1-11; within each group of
// seven, the first is neutral and the next six use the theme's six accent colours.
const OFFICE = { accent1: '4472C4', accent2: 'ED7D31', accent3: 'A5A5A5', accent4: 'FFC000', accent5: '5B9BD5', accent6: '70AD47' };

export function tableKind(name) {
  const m = /^TableStyle(Light|Medium|Dark)(\d+)$/.exec(name || '');
  if (!m) return { solid: true, accent: 1 }; // Excel's default table style is Medium 2: blue header, banded rows
  const n = +m[2], k = (n - 1) % 7; // 0 = neutral, 1..6 = accent1..6
  const lightPlain = m[1] === 'Light' && (n <= 7 || n >= 15);
  return { solid: !lightPlain, accent: k, dark: m[1] === 'Dark' };
}

const hexToRgb = h => [0, 2, 4].map(i => parseInt(h.slice(i, i + 2), 16));
const mix = (hex, k) => '#' + hexToRgb(hex).map(v => Math.round(v * k).toString(16).padStart(2, '0')).join('');

// Which part of the table a cell is in: 'head', 'total', 'band' (a striped row) or null.
export function tablePart(t, r) {
  if (t.headers && r === t.r1) return 'head';
  if (t.totals && r === t.r2) return 'total';
  if (t.opts && t.opts.rows === false) return null;
  return (r - t.r1 - (t.headers ? 1 : 0)) % 2 === 0 ? 'band' : null;
}

// The look to lay under a cell's own style. Colours are strings a canvas understands.
export function tableLook(t, part, theme, textColor) {
  const kind = tableKind(t.style), pal = theme || OFFICE;
  const base = kind.accent === 0 ? '595959' : (pal['accent' + kind.accent] || OFFICE['accent' + kind.accent] || '4472C4');
  if (part === 'head') return kind.solid ? { bg: '#' + base, c: '#FFFFFF', b: true } : { b: true };
  if (part === 'total') return { b: true };
  if (part === 'band') { const [r, g, b] = hexToRgb(base); return { bg: `rgba(${r},${g},${b},0.17)`, c: textColor }; }
  return null;
}
void mix;
