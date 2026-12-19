// Hand-drawn icon set for Daftar: 20 x 20 grid, 1.6 stroke, round caps and joins (same family as Qalam's icons).
const P = (d, extra = '') => `<path d="${d}" ${extra}/>`;
const ICONS = {
  undo: P('M8 4.5 L3.5 9 L8 13.5 M4 9 H12.5 A4 4 0 0 1 12.5 17 H9'),
  redo: P('M12 4.5 L16.5 9 L12 13.5 M16 9 H7.5 A4 4 0 0 0 7.5 17 H11'),
  print: P('M6 7 V3.5 H14 V7 M6 14 H3.5 V7 H16.5 V14 H14 M6 11 H14 V16.5 H6 Z'),
  paint: P('M4 4.5 H13.5 V8.5 H4 Z M13.5 6.5 H16 V10.5 H9.5 V12.5 M8 12.5 H11 V17 H8 Z'),
  bold: P('M6 4 H10.3 A2.9 2.9 0 0 1 10.3 9.8 H6 Z M6 9.8 H11.2 A3.1 3.1 0 0 1 11.2 16 H6 Z'),
  italic: P('M8.5 4 H14.5 M5.5 16 H11.5 M11.8 4 L8.2 16'),
  underline: P('M6 3.5 V9.3 A4 4 0 0 0 14 9.3 V3.5 M4.5 17 H15.5'),
  strike: P('M3.5 10 H16.5 M13.6 6.4 C13.2 4.9 11.8 4 10 4 C8 4 6.5 5.1 6.5 6.8 C6.5 8.2 7.6 9 10 10 M6.4 13.6 C6.9 15.2 8.3 16 10 16 C12.1 16 13.6 14.9 13.6 13.2 C13.6 12 12.7 11 10 10'),
  textColor: P('M6.2 12.5 L10 3.5 L13.8 12.5 M7.5 9.6 H12.5'),
  fill: P('M4.2 10.6 L9.6 5.2 L15 10.6 L10.2 15.4 Z M9.6 5.2 L8.4 4 M16.4 12.8 C16.4 14 15.6 14.6 15.6 15.4 A0.8 0.8 0 0 0 17.2 15.4 C17.2 14.6 16.4 14 16.4 12.8'),
  borders: P('M3.5 3.5 H16.5 V16.5 H3.5 Z M10 3.5 V16.5 M3.5 10 H16.5'),
  merge: P('M3.5 5.5 H16.5 V14.5 H3.5 Z M7 10 H13 M7 10 L8.6 8.4 M7 10 L8.6 11.6 M13 10 L11.4 8.4 M13 10 L11.4 11.6'),
  alignLeft: P('M3.5 4.5 H16.5 M3.5 8.2 H12 M3.5 11.9 H16.5 M3.5 15.6 H12'),
  alignCenter: P('M3.5 4.5 H16.5 M6 8.2 H14 M3.5 11.9 H16.5 M6 15.6 H14'),
  alignRight: P('M3.5 4.5 H16.5 M8 8.2 H16.5 M3.5 11.9 H16.5 M8 15.6 H16.5'),
  alignJustify: P('M3.5 4.5 H16.5 M3.5 8.2 H16.5 M3.5 11.9 H16.5 M3.5 15.6 H16.5'),
  vTop: P('M4 4 H16 M10 17 V7 M7 10 L10 7 L13 10'),
  vMid: P('M4 10 H16 M10 3.5 V7 M10 16.5 V13 M7.8 5.3 L10 7.5 L12.2 5.3 M7.8 14.7 L10 12.5 L12.2 14.7'),
  vBottom: P('M4 16 H16 M10 3 V13 M7 10 L10 13 L13 10'),
  wrap: P('M3.5 5 H16.5 M3.5 10 H13 A2.5 2.5 0 0 1 13 15 H9.5 M11 13.2 L9.2 15 L11 16.8 M3.5 15 H6'),
  rotate: P('M5 15 L13 7 M10.5 7 H13.5 V10 M3.5 17 H8'),
  percent: P('M5 15 L15 5 M6.8 6.6 A1.6 1.6 0 1 1 6.79 6.6 M13.2 13.4 A1.6 1.6 0 1 1 13.19 13.4'),
  currency: P('M10 3 V17 M13.6 6.6 C13.1 5.3 11.8 4.7 10 4.7 C8 4.7 6.5 5.6 6.5 7.2 C6.5 10.6 13.5 9.2 13.5 12.8 C13.5 14.4 12 15.3 10 15.3 C8.1 15.3 6.8 14.6 6.3 13.2'),
  hash: P('M7.8 3.5 L6.6 16.5 M13.4 3.5 L12.2 16.5 M4 7.5 H16.5 M3.5 12.5 H16'),
  link: P('M8.2 11.8 L11.8 8.2 M8 6.2 L9.2 5 A3.2 3.2 0 0 1 14.8 10.8 L13.6 12 M12 13.8 L10.8 15 A3.2 3.2 0 0 1 5.2 9.2 L6.4 8'),
  comment: P('M3.5 4.5 H16.5 V13.5 H10 L6.2 17 V13.5 H3.5 Z'),
  chart: P('M3.5 16.5 H16.5 M5.5 16.5 V10.5 M9 16.5 V5.5 M12.5 16.5 V12 M16 16.5 V8'),
  chartLine: P('M3.5 16.5 H16.5 M4 13 L8 8.5 L11 11.5 L16 5.5'),
  chartPie: P('M10 3.5 A6.5 6.5 0 1 0 16.5 10 H10 Z M12 2.5 A6 6 0 0 1 17.5 8 H12 Z'),
  filter: P('M3.5 4.5 H16.5 L11.5 10.5 V16 L8.5 14.5 V10.5 Z'),
  sort: P('M6 4 V15.5 M3.5 13 L6 15.5 L8.5 13 M13 16 V4.5 M10.5 7 L13 4.5 L15.5 7'),
  sortAsc: P('M5 14.5 V4 M2.8 6.2 L5 4 L7.2 6.2 M10 5 H12.5 M10 9 H14.5 M10 13 H16.5'),
  sortDesc: P('M5 5.5 V16 M2.8 13.8 L5 16 L7.2 13.8 M10 5 H16.5 M10 9 H14.5 M10 13 H12.5'),
  sigma: P('M14.5 4.5 H5.5 L10.5 10 L5.5 15.5 H14.5'),
  fx: P('M7.5 16.5 C7.5 12.5 8.4 7 11.4 5.6 C12.3 5.2 13.2 5.2 13.7 5.6 M5.5 10.2 H11.2 M11.8 10.8 L15.8 16 M15.8 10.8 L11.8 16'),
  freeze: P('M3.5 3.5 H16.5 V16.5 H3.5 Z M3.5 8 H16.5 M8 3.5 V16.5', 'stroke-width="1.6"'),
  plus: P('M10 4 V16 M4 10 H16'),
  minus: P('M4 10 H16'),
  trash: P('M3.5 6 H16.5 M7.5 6 V3.5 H12.5 V6 M5 6 L6 17 H14 L15 6 M8.5 9 V14 M11.5 9 V14'),
  copy: P('M7 7 H16.5 V16.5 H7 Z M3.5 13 V3.5 H13'),
  cut: P('M5 4.5 A2 2 0 1 1 5.01 4.5 Z M5 15.5 A2 2 0 1 1 5.01 15.5 Z M6.6 5.8 L16.5 14 M6.6 14.2 L16.5 6'),
  paste: P('M6.5 4.5 H4 V17.5 H16 V4.5 H13.5 M7 3 H13 V6 H7 Z'),
  search: P('M8.5 3 A5.5 5.5 0 1 1 8.49 3 Z M12.5 12.5 L17 17'),
  replace: P('M3.5 6.5 H13 L10.5 4 M16.5 13.5 H7 L9.5 16 M3.5 6.5 L6 9 M16.5 13.5 L14 11'),
  menu: P('M3.5 5.5 H16.5 M3.5 10 H16.5 M3.5 14.5 H16.5'),
  more: P('M10 3.8 V4.8 M10 9.5 V10.5 M10 15.2 V16.2', 'stroke-width="2.6"'),
  down: P('M5 7.5 L10 12.5 L15 7.5'),
  up: P('M5 12.5 L10 7.5 L15 12.5'),
  chevL: P('M12.5 4.5 L7 10 L12.5 15.5'),
  chevR: P('M7.5 4.5 L13 10 L7.5 15.5'),
  check: P('M4 10.5 L8 14.5 L16 5.5'),
  close: P('M4.5 4.5 L15.5 15.5 M15.5 4.5 L4.5 15.5'),
  apps: P('M4 4 H7 V7 H4 Z M8.5 4 H11.5 V7 H8.5 Z M13 4 H16 V7 H13 Z M4 8.5 H7 V11.5 H4 Z M8.5 8.5 H11.5 V11.5 H8.5 Z M13 8.5 H16 V11.5 H13 Z M4 13 H7 V16 H4 Z M8.5 13 H11.5 V16 H8.5 Z M13 13 H16 V16 H13 Z'),
  sun: P('M10 6.2 A3.8 3.8 0 1 1 9.99 6.2 Z M10 1.8 V3.6 M10 16.4 V18.2 M1.8 10 H3.6 M16.4 10 H18.2 M4.2 4.2 L5.5 5.5 M14.5 14.5 L15.8 15.8 M4.2 15.8 L5.5 14.5 M14.5 5.5 L15.8 4.2'),
  moon: P('M16.5 11.5 A7 7 0 1 1 8.5 3.5 A5.5 5.5 0 0 0 16.5 11.5 Z'),
  lang: P('M10 2.5 A7.5 7.5 0 1 1 9.99 2.5 Z M2.5 10 H17.5 M10 2.5 C6.6 6.2 6.6 13.8 10 17.5 M10 2.5 C13.4 6.2 13.4 13.8 10 17.5'),
  download: P('M10 3 V12.5 M6 9 L10 13 L14 9 M3.5 16.5 H16.5'),
  upload: P('M10 14 V5 M6.5 8.5 L10 5 L13.5 8.5 M3.5 16.5 H16.5'),
  open: P('M3.5 6.5 V15.5 H16 L17.5 9 H6.5 L5 15.5 M3.5 6.5 H8 L9.5 8.5 H15 V9'),
  file: P('M5 2.5 H11.5 L15 6 V17.5 H5 Z M11.5 2.5 V6 H15'),
  image: P('M3 4.5 H17 V15.5 H3 Z M3 13 L7.5 8.5 L11.5 12.5 L13.5 10.5 L17 14 M13 7.2 H14.6 V8.8 H13 Z'),
  eye: P('M2.5 10 C4.5 6 7 4.5 10 4.5 C13 4.5 15.5 6 17.5 10 C15.5 14 13 15.5 10 15.5 C7 15.5 4.5 14 2.5 10 Z M10 7.5 A2.5 2.5 0 1 1 9.99 7.5 Z'),
  eyeOff: P('M3 3.5 L17 16.5 M8 5 C8.6 4.6 9.3 4.5 10 4.5 C13 4.5 15.5 6 17.5 10 C16.8 11.4 16 12.5 15 13.3 M12 14.8 C11.4 15.3 10.7 15.5 10 15.5 C7 15.5 4.5 14 2.5 10 C3.3 8.4 4.3 7.2 5.5 6.4'),
  lock: P('M4 9 H16 V17 H4 Z M6.5 9 V6.5 a3.5 3.5 0 0 1 7 0 V9'),
  table: P('M3.5 4.5 H16.5 V15.5 H3.5 Z M3.5 8.5 H16.5 M3.5 12 H16.5 M8 4.5 V15.5'),
  insertRow: P('M3.5 5 H16.5 V9 H3.5 Z M3.5 13 H16.5 M10 11 V17 M7 14 H13'),
  insertCol: P('M5 3.5 V16.5 H9 V3.5 Z M13 3.5 V16.5 M11 10 H17 M14 7 V13'),
  eraser: P('M3.5 12.5 L10.5 5.5 L16 11 L11 16 H6.5 Z M8 8 L13.5 13.5'),
  clearFmt: P('M5 4.5 H15 M10 4.5 L8.2 13 M4 17 L16 7 M7 17 H11'),
  star: P('M10 2.8 L12.2 7.6 L17.4 8.2 L13.5 11.7 L14.6 16.8 L10 14.2 L5.4 16.8 L6.5 11.7 L2.6 8.2 L7.8 7.6 Z'),
  clock: P('M10 3 A7 7 0 1 1 9.99 3 Z M10 6.5 V10 L12.5 11.5'),
  info: P('M10 3.5 A6.5 6.5 0 1 1 9.99 3.5 Z M10 9 V14 M10 6.2 V7'),
  warn: P('M10 3.5 L17.5 16.5 H2.5 Z M10 8.5 V12 M10 14 V14.1'),
  keys: P('M2.5 5.5 H17.5 V14.5 H2.5 Z M5.2 8.2 H6.4 M8.2 8.2 H9.4 M11.2 8.2 H12.4 M14.2 8.2 H15.4 M6 11.8 H14'),
  zoom: P('M8.5 3 A5.5 5.5 0 1 1 8.49 3 Z M12.5 12.5 L17 17 M6.2 8.5 H10.8 M8.5 6.2 V10.8'),
  rtl: P('M8.5 3.5 H16 M12.5 3.5 V9 M8.5 3.5 A3 3 0 0 0 8.5 9.5 H12.5 M16.5 15 H4.5 M7.5 12 L4.5 15 L7.5 18'),
  ltr: P('M8.5 3.5 H16 M12.5 3.5 V9 M8.5 3.5 A3 3 0 0 0 8.5 9.5 H12.5 M3.5 15 H15.5 M12.5 12 L15.5 15 L12.5 18'),
  grid: P('M3.5 3.5 H16.5 V16.5 H3.5 Z M3.5 8 H16.5 M3.5 12 H16.5 M8 3.5 V16.5 M12 3.5 V16.5'),
  note: P('M4 3.5 H16 V12.5 L12 16.5 H4 Z M12 16.5 V12.5 H16'),
  pivot: P('M3.5 3.5 H16.5 V16.5 H3.5 Z M3.5 8 H16.5 M8 3.5 V16.5 M10.5 11 H14 M12.2 11 V14.5'),
  spark: P('M10 2.5 L11.6 8.4 L17.5 10 L11.6 11.6 L10 17.5 L8.4 11.6 L2.5 10 L8.4 8.4 Z'),
  shield: P('M10 2.8 L16 5 V10 C16 13.5 13.5 15.8 10 17.2 C6.5 15.8 4 13.5 4 10 V5 Z M7.2 10 L9.2 12 L13 8'),
  cloud: P('M5.5 15.5 A3.2 3.2 0 0 1 5.2 9.1 A4.5 4.5 0 0 1 13.8 8 A3.8 3.8 0 0 1 14.5 15.5 Z'),
  cloudOff: P('M5.5 15.5 A3.2 3.2 0 0 1 5.2 9.1 A4.5 4.5 0 0 1 13.8 8 A3.8 3.8 0 0 1 14.5 15.5 Z M3 3 L17 17'),
  home: P('M3.5 9.5 L10 4 L16.5 9.5 M5.5 8.5 V16 H9 V12 H11 V16 H14.5 V8.5'),
  command: P('M7 7 V5.2 a1.7 1.7 0 1 0-1.7 1.8 H14.7 a1.7 1.7 0 1 0-1.8-1.8 V14.8 a1.7 1.7 0 1 0 1.8-1.8 H5.3 A1.7 1.7 0 1 0 7 14.8 Z'),
  ruler: P('M3 13 L13 3 L17 7 L7 17 Z M6.5 10.5 L8.5 12.5 M9 8 L11 10 M11.5 5.5 L13.5 7.5'),
  swap: P('M4 7 H15 M12 4 L15 7 L12 10 M16 13 H5 M8 10 L5 13 L8 16'),
  dup: P('M7 7 H16.5 V16.5 H7 Z M3.5 13 V3.5 H13 M11.7 9.5 V14 M9.5 11.7 H14'),
  tag: P('M3.5 3.5 H10.5 L16.5 9.5 L10 16 L3.5 9.5 Z M7 7 A0.8 0.8 0 1 1 7.01 7'),
  barH: P('M3.5 3.5 V16.5 M3.5 5.5 H12 M3.5 9.5 H16 M3.5 13.5 H9'),
  area: P('M3.5 16.5 H16.5 M3.5 14 L7.5 8.5 L11 11.5 L16.5 5 V16.5 H3.5 Z'),
  scatter: P('M3.5 3.5 V16.5 H16.5 M7 12.5 A0.8 0.8 0 1 1 7.01 12.5 M10 8 A0.8 0.8 0 1 1 10.01 8 M13 11.5 A0.8 0.8 0 1 1 13.01 11.5 M14.5 6 A0.8 0.8 0 1 1 14.51 6'),
  donut: P('M10 3.5 A6.5 6.5 0 1 0 10.01 3.5 Z M10 7.2 A2.8 2.8 0 1 0 10.01 7.2 Z'),
};

export function icon(name, cls = '', size = 20) {
  const body = ICONS[name]; if (!body) return '';
  return `<svg class="ic ${cls}" viewBox="0 0 20 20" width="${size}" height="${size}" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false">${body}</svg>`;
}
export const hasIcon = n => !!ICONS[n];

// Product marks. Each tool has one simple picture of what it does, drawn on a rounded tile in its own colour.
export function toolMark(tool, size = 40) {
  const s = size;
  const tiles = {
    // Qalam: a reed pen with a split nib writing a line
    qalam: `<rect width="40" height="40" rx="10" fill="var(--c, #BF3B24)"/><path d="M27.5 8.5 L31.5 12.5 L17.5 26.5 L12 28 L13.5 22.5 Z" fill="#fff"/><path d="M13.5 22.5 L17.5 26.5" stroke="var(--c, #BF3B24)" stroke-width="1.4"/><path d="M9 32 H28" stroke="#fff" stroke-width="2.2" stroke-linecap="round" opacity=".85"/>`,
    // Daftar: a ledger book. Binding rings on the spine, a grid of cells, one cell filled
    daftar: `<rect width="40" height="40" rx="10" fill="var(--c, #1B7A53)"/><rect x="9" y="8" width="22" height="24" rx="2.5" fill="#fff"/><path d="M9 14.2 H31 M9 20.2 H31 M9 26.2 H31 M17 8 V32 M24 8 V32" stroke="var(--c, #1B7A53)" stroke-width="1.3" opacity=".55"/><rect x="17.7" y="14.9" width="6.6" height="4.6" fill="var(--c, #1B7A53)"/><circle cx="9" cy="12" r="1.9" fill="var(--c, #1B7A53)" stroke="#fff" stroke-width="1.2"/><circle cx="9" cy="20" r="1.9" fill="var(--c, #1B7A53)" stroke="#fff" stroke-width="1.2"/><circle cx="9" cy="28" r="1.9" fill="var(--c, #1B7A53)" stroke="#fff" stroke-width="1.2"/>`,
    // Midad: an ink drop over lines of text
    midad: `<rect width="40" height="40" rx="10" fill="var(--c, #2D5FA8)"/><path d="M20 7.5 C20 7.5 12.8 15.2 12.8 20.2 A7.2 7.2 0 0 0 27.2 20.2 C27.2 15.2 20 7.5 20 7.5 Z" fill="#fff"/><path d="M10.5 31.5 H29.5" stroke="#fff" stroke-width="2.2" stroke-linecap="round" opacity=".85"/><path d="M17 20 A3 3 0 0 0 20 23.2" stroke="var(--c, #2D5FA8)" stroke-width="1.6" stroke-linecap="round" fill="none"/>`,
    // Minbar: a lectern with a slide above it
    minbar: `<rect width="40" height="40" rx="10" fill="var(--c, #B8620A)"/><rect x="8" y="8.5" width="24" height="15" rx="2" fill="#fff"/><path d="M12.5 19 L16.5 14.5 L20 17.5 L23 13.5 L27.5 19" stroke="var(--c, #B8620A)" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M20 23.5 V30 M14 31.5 H26" stroke="#fff" stroke-width="2.2" stroke-linecap="round"/>`,
  };
  return `<svg class="tool-mark" viewBox="0 0 40 40" width="${s}" height="${s}" aria-hidden="true" focusable="false">${tiles[tool] || ''}</svg>`;
}
// Warraq's own mark: the roof-line caret, the same one Qalam shows in its top bar.
export const warraqMark = (size = 30) => `<svg viewBox="3 6 26 20" width="${size}" height="${Math.round(size * 0.77)}" aria-hidden="true" focusable="false"><path d="M6 22 L16 9 L26 22" fill="none" stroke="var(--brand, var(--accent))" stroke-width="4" stroke-linejoin="miter" stroke-linecap="butt"/></svg>`;

export function hydrate(root = document) {
  root.querySelectorAll('[data-icon]').forEach(el => { if (el.dataset.iconDone) return; el.insertAdjacentHTML('afterbegin', icon(el.dataset.icon)); el.dataset.iconDone = '1'; });
}
