// Hand-drawn icon set. 20 x 20 grid, 1.6 stroke, rounded caps and joins.
// Every icon is decorative: the control that holds it carries the accessible name.

const P = (d, extra = '') => `<path d="${d}" ${extra}/>`;

const ICONS = {
  scan: P('M3 7V3H7 M13 3H17V7 M17 13V17H13 M7 17H3V13 M7 7H13 M10 7V13 M8 13H12'),
  lock: P('M4 9H16V17H4Z M6.5 9V6.5a3.5 3.5 0 0 1 7 0V9 M10 12V14'),
  next: P('M3 10H16 M11 5L16 10L11 15'),
  select: P('M5 3 V16.5 L8.7 13 L11.3 18 L13.5 17 L10.9 12 H15.8 Z'),
  hand: P('M6.5 11V5.5a1.3 1.3 0 0 1 2.6 0V9 M9.1 5V3.6a1.3 1.3 0 0 1 2.6 0V9 M11.7 5.2a1.3 1.3 0 0 1 2.6 0V10 M14.3 7.5a1.3 1.3 0 0 1 2.6 0V12Q16.9 18 11 18Q8 18 6.5 16L3 11a1.5 1.5 0 0 1 2-2Z'),
  text: P('M4 6 V3.5 H16 V6 M10 3.5 V16.5 M7 16.5 H13'),
  draw: P('M3 17 L3.8 13 L13.3 3.5 L16.5 6.7 L7 16.2 Z M11.3 5.5 L14.5 8.7'),
  highlight: P('M3.5 17 H16.5 M6 13 L12.5 6.5 L15 9 L9 15 H6.5 Z M12.5 6.5 L14 5 L16.5 7.5 L15 9'),
  shape: P('M3 8 H11 V16.5 H3 Z M14.5 5 A3.2 3.2 0 1 1 14.49 5 Z'),
  image: P('M3 4.5 H17 V15.5 H3 Z M3 13 L7.5 8.5 L11.5 12.5 L13.5 10.5 L17 14 M13 7.2 H14.6 V8.8 H13 Z'),
  sign: P('M3 13.5 C5 6 7.5 6 7 11 C6.7 14 9 11.5 10 9.5 C11 7.5 11.5 13 14 10.5 L17 10.5 M3 17 H17'),
  link: P('M8.2 11.8 L11.8 8.2 M8 6.2 L9.2 5 A3.2 3.2 0 0 1 14.8 10.8 L13.6 12 M12 13.8 L10.8 15 A3.2 3.2 0 0 1 5.2 9.2 L6.4 8'),
  qr: P('M3.5 3.5 H8.5 V8.5 H3.5 Z M11.5 3.5 H16.5 V8.5 H11.5 Z M3.5 11.5 H8.5 V16.5 H3.5 Z M11.5 11.5 H13.5 V13.5 H11.5 Z M15 11.5 V13 M11.5 15.5 H13 M15 15 H16.5 V16.5 H15 Z'),
  print: P('M6 7 V3.5 H14 V7 M6 14 H3.5 V7 H16.5 V14 H14 M6 11 H14 V16.5 H6 Z'),
  search: P('M8.5 3 A5.5 5.5 0 1 1 8.49 3 Z M12.5 12.5 L17 17'),
  hash: P('M7.8 3.5 L6.6 16.5 M13.4 3.5 L12.2 16.5 M4 7.5 H16.5 M3.5 12.5 H16'),
  undo: P('M8 4.5 L3.5 9 L8 13.5 M4 9 H12.5 A4 4 0 0 1 12.5 17 H9'),
  redo: P('M12 4.5 L16.5 9 L12 13.5 M16 9 H7.5 A4 4 0 0 0 7.5 17 H11'),
  zoomIn: P('M8.5 3 A5.5 5.5 0 1 1 8.49 3 Z M12.5 12.5 L17 17 M6.2 8.5 H10.8 M8.5 6.2 V10.8'),
  zoomOut: P('M8.5 3 A5.5 5.5 0 1 1 8.49 3 Z M12.5 12.5 L17 17 M6.2 8.5 H10.8'),
  lang: P('M10 2.5 A7.5 7.5 0 1 1 9.99 2.5 Z M2.5 10 H17.5 M10 2.5 C6.6 6.2 6.6 13.8 10 17.5 M10 2.5 C13.4 6.2 13.4 13.8 10 17.5'),
  fitWidth: P('M3 4.5 V15.5 M17 4.5 V15.5 M6.5 10 H13.5 M6.5 10 L9 7.5 M6.5 10 L9 12.5 M13.5 10 L11 7.5 M13.5 10 L11 12.5'),
  more: P('M10 3.8 V4.8 M10 9.5 V10.5 M10 15.2 V16.2', 'stroke-width="2.6"'),
  download: P('M10 3 V12.5 M6 9 L10 13 L14 9 M3.5 16.5 H16.5'),
  pen: P('M4 16 L4.8 12.2 L13.2 3.8 L16.2 6.8 L7.8 15.2 Z M11.6 5.4 L14.6 8.4'),
  open: P('M10 13 V3.5 M6 7 L10 3 L14 7 M3.5 16.5 H16.5'),
  trash: P('M3.5 6 H16.5 M7.5 6 V3.5 H12.5 V6 M5 6 L6 17 H14 L15 6 M8.5 9 V14 M11.5 9 V14'),
  copy: P('M7 7 H16.5 V16.5 H7 Z M3.5 13 V3.5 H13'),
  rotate: P('M15.5 10 A5.5 5.5 0 1 1 11.8 4.8 M11 2 L12.4 5.2 L9 6'),
  rotateLeft: P('M4.5 10 A5.5 5.5 0 1 0 8.2 4.8 M9 2 L7.6 5.2 L11 6'),
  front: P('M7 3.5 H16.5 V13 H7 Z M3.5 7 V16.5 H13'),
  back: P('M3.5 7 H13 V16.5 H3.5 Z M7 3.5 H16.5 V13'),
  sun: P('M10 6.2 A3.8 3.8 0 1 1 9.99 6.2 Z M10 1.8 V3.6 M10 16.4 V18.2 M1.8 10 H3.6 M16.4 10 H18.2 M4.2 4.2 L5.5 5.5 M14.5 14.5 L15.8 15.8 M4.2 15.8 L5.5 14.5 M14.5 5.5 L15.8 4.2'),
  moon: P('M16.5 11.5 A7 7 0 1 1 8.5 3.5 A5.5 5.5 0 0 0 16.5 11.5 Z'),
  pages: P('M5.5 3.5 H12.5 L15.5 6.5 V16.5 H5.5 Z M12.5 3.5 V6.5 H15.5'),
  close: P('M4.5 4.5 L15.5 15.5 M15.5 4.5 L4.5 15.5'),
  plus: P('M10 4 V16 M4 10 H16'),
  up: P('M5 12.5 L10 7.5 L15 12.5'),
  down: P('M5 7.5 L10 12.5 L15 7.5'),
  alignLeft: P('M3.5 4.5 H16.5 M3.5 8.2 H12 M3.5 11.9 H16.5 M3.5 15.6 H12'),
  alignCenter: P('M3.5 4.5 H16.5 M6 8.2 H14 M3.5 11.9 H16.5 M6 15.6 H14'),
  alignRight: P('M3.5 4.5 H16.5 M8 8.2 H16.5 M3.5 11.9 H16.5 M8 15.6 H16.5'),
  ltr: P('M8.5 3.5 H16 M12.5 3.5 V9 M8.5 3.5 A3 3 0 0 0 8.5 9.5 H12.5 M3.5 15 H15.5 M12.5 12 L15.5 15 L12.5 18'),
  rtl: P('M8.5 3.5 H16 M12.5 3.5 V9 M8.5 3.5 A3 3 0 0 0 8.5 9.5 H12.5 M16.5 15 H4.5 M7.5 12 L4.5 15 L7.5 18'),
  line: P('M4 16 L16 4'),
  arrow: P('M4 16 L15 5 M9 5 H15 V11'),
  rect: P('M3.5 5.5 H16.5 V14.5 H3.5 Z'),
  triangle: P('M10 3.8 L17 16 H3 Z'),
  chevL: P('M12.5 4.5 L7 10 L12.5 15.5'),
  chevR: P('M7.5 4.5 L13 10 L7.5 15.5'),
  crop: P('M6 2.5 V14 H17.5 M2.5 6 H14 V17.5'),
  cut: P('M5 4.5 A2 2 0 1 1 5.01 4.5 Z M5 15.5 A2 2 0 1 1 5.01 15.5 Z M6.6 5.8 L16.5 14 M6.6 14.2 L16.5 6'),
  paste: P('M6.5 4.5 H4 V17.5 H16 V4.5 H13.5 M7 3 H13 V6 H7 Z'),
  compress: P('M10 2.5 V8 M7 5.5 L10 8.5 L13 5.5 M10 17.5 V12 M7 14.5 L10 11.5 L13 14.5 M3 10 H17'),
  file: P('M5 2.5 H11.5 L15 6 V17.5 H5 Z M11.5 2.5 V6 H15'),
  sliders: P('M3 6 H17 M3 14 H17 M7 3.5 V8.5 M13 11.5 V16.5'),
  keys: P('M2.5 5.5 H17.5 V14.5 H2.5 Z M5.2 8.2 H6.4 M8.2 8.2 H9.4 M11.2 8.2 H12.4 M14.2 8.2 H15.4 M6 11.8 H14'),
  spark: P('M10 2.5 L11.6 8.4 L17.5 10 L11.6 11.6 L10 17.5 L8.4 11.6 L2.5 10 L8.4 8.4 Z'),
  ellipse: P('M10 4.5 C14 4.5 17 7 17 10 C17 13 14 15.5 10 15.5 C6 15.5 3 13 3 10 C3 7 6 4.5 10 4.5 Z'),
  check: P('M4 10.5 L8 14.5 L16 5.5'),
  cross: P('M5 5 L15 15 M15 5 L5 15'),
  dot: '<circle cx="10" cy="10" r="4.5" fill="currentColor" stroke="none"/>',
  circle: P('M10 3.8 A6.2 6.2 0 1 1 9.99 3.8 Z'),
  dash: P('M4 10 H16'),
  calendar: P('M3.5 5.5 H16.5 V16.5 H3.5 Z M3.5 9 H16.5 M7 3.5 V7 M13 3.5 V7'),
  upload: P('M10 14 V5 M6.5 8.5 L10 5 L13.5 8.5 M3.5 16.5 H16.5'),
  eraser: P('M3.5 12.5 L10.5 5.5 L16 11 L11 16 H6.5 Z'),
  merge: P('M5 3.5 H11 L14.5 7 V12.5 H5 Z M11 3.5 V7 H14.5 M8 15.5 H16 V8.5'),
  blank: P('M5.5 3.5 H14.5 V16.5 H5.5 Z M10 7.5 V12.5 M7.5 10 H12.5'),
  caret: P('M3 14 L10 5 L17 14'),
  info: P('M10 3.5 A6.5 6.5 0 1 1 9.99 3.5 Z M10 9 V14 M10 6.2 V7'),
};

export function icon(name, cls = '') {
  const body = ICONS[name];
  if (!body) return '';
  return `<svg class="ic ${cls}" viewBox="0 0 20 20" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false">${body}</svg>`;
}

export function hydrateIcons(root = document) {
  root.querySelectorAll('[data-icon]').forEach(el => {
    if (el.dataset.iconDone) return;
    el.insertAdjacentHTML('afterbegin', icon(el.dataset.icon));
    el.dataset.iconDone = '1';
  });
}
