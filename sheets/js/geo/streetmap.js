// Street map: plots rows that have a latitude and a longitude on an OpenStreetMap map.
// Leaflet is bundled in /vendor/leaflet and runs locally. Only map pictures come from the network, and only after
// the user has agreed (see consent.js). Cell values are never sent anywhere.
import { el } from '../util.js';
import { dialog, toast } from '../ui-kit.js';
import { icon } from '../icons.js';
import { t, isAr, num } from '../i18n.js';
import { requestConsent } from '../consent.js';
import { normRange } from '../engine/model.js';
import { cellName } from '../engine/values.js';

const MAX_POINTS = 5000;
const LAT = /^(lat|latitude|y|خط العرض|عرض)$/i;
const LON = /^(lon|lng|long|longitude|x|خط الطول|طول)$/i;

const clean = s => String(s ?? '').trim().replace(/\s+/g, ' ');
const isNum = v => typeof v === 'number' && Number.isFinite(v);

// Reads the selection (or the whole used area when one cell is selected) and finds the coordinate columns.
export function readPoints(app) {
  const sh = app.sheet, calc = app.doc.calc;
  let g = normRange(app.ranges[app.ranges.length - 1]);
  if (g.r1 === g.r2 && g.c1 === g.c2) { const ex = sh.extent(); g = { r1: 0, c1: 0, r2: Math.max(0, ex.r), c2: Math.max(0, ex.c) }; }
  const cols = []; for (let c = g.c1; c <= Math.min(g.c2, g.c1 + 60); c++) cols.push(c);
  const value = (r, c) => calc.cellValue(sh, r, c);
  const text = (r, c) => { const v = value(r, c); return v === null || v === undefined ? '' : clean(app.doc.display(sh, r, c, { maxLen: 80 }).text); };
  // a header row is a first row with no numbers but some text
  const first = cols.map(c => value(g.r1, c));
  const header = first.some(v => typeof v === 'string' && v.trim()) && !first.some(isNum);
  const r0 = header ? g.r1 + 1 : g.r1;
  const names = header ? cols.map(c => text(g.r1, c)) : [];
  let latCol = header ? cols.find((c, i) => LAT.test(names[i])) : undefined;
  let lonCol = header ? cols.find((c, i) => LON.test(names[i])) : undefined;
  const fits = (c, lim) => { let n = 0; for (let r = r0; r <= Math.min(g.r2, r0 + 400); r++) { const v = value(r, c); if (v === null || v === '' || v === undefined) continue; if (!isNum(v) || Math.abs(v) > lim) return false; n++; } return n > 0; };
  if (latCol === undefined || lonCol === undefined) {
    // no recognisable headers: the first two numeric columns that fit latitude then longitude
    const numeric = cols.filter(c => fits(c, 180));
    const la = numeric.find(c => fits(c, 90)); const lo = numeric.find(c => c !== la && c > (la ?? -1));
    if (la !== undefined && lo !== undefined) { latCol = la; lonCol = lo; }
  }
  if (latCol === undefined || lonCol === undefined) return { points: [], g, header, missing: true };
  const hasText = c => { for (let r = r0; r <= Math.min(g.r2, r0 + 400); r++) if (typeof value(r, c) === 'string' && value(r, c).trim()) return true; return false; };
  const labelCol = cols.find(c => c !== latCol && c !== lonCol && hasText(c));
  const extra = cols.filter(c => c !== latCol && c !== lonCol && c !== labelCol).slice(0, 3);
  const points = []; let skipped = 0;
  for (let r = r0; r <= g.r2; r++) {
    const la = value(r, latCol), lo = value(r, lonCol);
    if (!isNum(la) || !isNum(lo) || Math.abs(la) > 90 || Math.abs(lo) > 180) { if (la !== null || lo !== null) skipped++; continue; }
    if (points.length >= MAX_POINTS) { skipped++; continue; }
    points.push({ lat: la, lon: lo, row: r, label: labelCol === undefined ? '' : text(r, labelCol), extra: extra.map((c, i) => [header ? names[cols.indexOf(c)] : '', text(r, c)]).filter(x => x[1]) });
  }
  return { points, g, header, skipped, latCol, lonCol, labelCol };
}

let leafletLoading = null;
function loadLeaflet() {
  if (window.L && window.L.map) return Promise.resolve(window.L);
  leafletLoading ||= new Promise((resolve, reject) => {
    const base = new URL('../../../vendor/leaflet/', import.meta.url);
    const css = el('link', { rel: 'stylesheet', href: new URL('leaflet.css', base).href });
    const js = el('script', { src: new URL('leaflet.js', base).href });
    js.onload = () => resolve(window.L); js.onerror = () => { leafletLoading = null; reject(new Error('leaflet')); };
    document.head.append(css, js);
  });
  return leafletLoading;
}

export async function openStreetMap(app) {
  const { points, missing, skipped, g } = readPoints(app);
  if (missing || !points.length) {
    dialog({ icon: 'pin', title: t('Street map', 'خريطة الشوارع'), body: el('div', { class: 'consent' },
      el('p', { text: missing ? t('Daftar could not find a latitude and a longitude column.', 'لم يجد دفتر عمودَي خط العرض وخط الطول.') : t('No row has a valid latitude and longitude.', 'لا يوجد صف يحوي خط عرض وخط طول صالحين.') }),
      el('p', { text: t('Select the cells you want to map. Put latitude and longitude in two columns, ideally with the headings “Latitude” and “Longitude”, and an optional name in another column.', 'حدّد الخلايا التي تريد عرضها. ضع خط العرض وخط الطول في عمودين، ويُفضّل أن يكون عنواناهما «Latitude» و«Longitude»، ويمكنك إضافة عمود للاسم.') }),
      el('table', { class: 'map-sample', dir: 'ltr' }, el('tr', {}, ...['Name', 'Latitude', 'Longitude'].map(x => el('th', { text: x }))), el('tr', {}, el('td', { text: 'Riyadh' }), el('td', { text: '24.7136' }), el('td', { text: '46.6753' })), el('tr', {}, el('td', { text: 'Cairo' }), el('td', { text: '30.0444' }), el('td', { text: '31.2357' })))), buttons: [{ label: t('Close', 'إغلاق'), primary: true }] });
    return;
  }
  if (!navigator.onLine) { toast(t('The street map needs an internet connection.', 'تحتاج خريطة الشوارع إلى اتصال بالإنترنت.'), { kind: 'bad' }); return; }
  if (!await requestConsent('streetmap')) return;
  let L;
  try { L = await loadLeaflet(); } catch { toast(t('The map library could not be loaded.', 'تعذّر تحميل مكتبة الخرائط.'), { kind: 'bad' }); return; }

  const host = el('div', { class: 'map-host', dir: 'ltr', role: 'application', 'aria-label': t('Map of the selected rows', 'خريطة الصفوف المحددة') });
  const info = [t(`${num(points.length)} place${points.length === 1 ? '' : 's'} from ${cellName(g.r1, g.c1)}:${cellName(g.r2, g.c2)}`, `${num(points.length)} ${points.length === 1 ? 'موقع' : 'مواقع'} من ${cellName(g.r1, g.c1)}:${cellName(g.r2, g.c2)}`)];
  if (skipped) info.push(t(`${num(skipped)} row${skipped === 1 ? '' : 's'} skipped (missing or invalid coordinates${skipped > 0 && points.length >= MAX_POINTS ? ', or over the limit of ' + num(MAX_POINTS) : ''})`, `تم تخطي ${num(skipped)} من الصفوف (إحداثيات ناقصة أو غير صالحة)`));
  const status = el('p', { class: 'map-status', text: info.join(' · ') });
  const failed = el('p', { class: 'map-status bad', hidden: true, text: t('Map pictures could not be loaded. Check your connection.', 'تعذّر تحميل صور الخريطة. تحقق من اتصالك.') });
  let closed = false, settle = 0;
  const dlg = dialog({ icon: 'pin', title: t('Street map', 'خريطة الشوارع'), wide: true, cls: 'map-dialog', body: el('div', {}, host, status, failed), buttons: [{ label: t('Close', 'إغلاق'), primary: true }], onClose: () => { closed = true; clearTimeout(settle); try { map.remove(); } catch { /* already gone */ } } });

  const map = L.map(host, { zoomControl: true, attributionControl: true, worldCopyJump: true, minZoom: 1 });
  map.attributionControl.setPrefix('<a href="https://leafletjs.com" target="_blank" rel="noopener noreferrer">Leaflet</a>');
  let errors = 0;
  const tiles = L.tileLayer('https://tile.openstreetmap.org/{z}/{x}/{y}.png', {
    maxZoom: 19, referrerPolicy: 'origin', crossOrigin: false,
    attribution: '© <a href="https://www.openstreetmap.org/copyright" target="_blank" rel="noopener noreferrer">OpenStreetMap</a> ' + (isAr() ? 'والمساهمون' : 'contributors'),
  }).addTo(map);
  tiles.on('tileerror', () => { if (++errors === 4) failed.hidden = false; });
  tiles.on('tileload', () => { failed.hidden = true; errors = 0; });

  const bounds = L.latLngBounds([]);
  for (const p of points) {
    const pin = L.marker([p.lat, p.lon], { icon: L.divIcon({ className: 'map-pin-wrap', html: '<span class="map-pin"></span>', iconSize: [22, 22], iconAnchor: [11, 11] }), title: p.label || undefined, alt: p.label || cellName(p.row, 0) });
    // popup content is built from text nodes: cell text is untrusted
    const box = el('div', { class: 'map-pop', dir: 'auto' });
    if (p.label) box.append(el('strong', { text: p.label }));
    for (const [k, v] of p.extra) box.append(el('div', {}, k ? el('span', { class: 'map-k', text: k + ': ' }) : null, v));
    box.append(el('div', { class: 'map-coords', dir: 'ltr', text: p.lat.toFixed(5) + ', ' + p.lon.toFixed(5) }));
    pin.bindPopup(box); pin.addTo(map); bounds.extend([p.lat, p.lon]);
  }
  map.fitBounds(bounds, { padding: [36, 36], maxZoom: points.length === 1 ? 12 : 14, animate: false });
  // The dialog finishes laying out after this call, so let Leaflet measure again.
  settle = setTimeout(() => { if (!closed) map.invalidateSize({ animate: false }); }, 60);
  void icon; void dlg;
}
