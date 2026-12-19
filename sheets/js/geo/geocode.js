// Look up coordinates: turns a column of place names into latitude and longitude, using OpenStreetMap's Nominatim
// search. Only the text of the selected place names is sent, one request at a time, and only after the user agrees
// (see consent.js). Results are written into the two columns to the right in one undo step.
import { el } from '../util.js';
import { dialog, toast, confirmDialog } from '../ui-kit.js';
import { t, isAr, num } from '../i18n.js';
import { requestConsent } from '../consent.js';
import { normRange } from '../engine/model.js';

export const GEOCODE_LIMIT = 50, GEOCODE_GAP_MS = 1100, ENDPOINT = 'https://nominatim.openstreetmap.org/search';
const HEADER = /^(name|place|city|town|address|location|country|الاسم|المدينة|المكان|العنوان|الموقع|الدولة)$/i;
const clean = s => String(s ?? '').trim().replace(/\s+/g, ' ').slice(0, 200);

// The places to look up: text cells in the first selected column (or the filled cells below a single selected cell).
export function readPlaces(app) {
  const sh = app.sheet, g = normRange(app.ranges[app.ranges.length - 1]); const c = g.c1;
  let r2 = g.r2; if (g.r1 === g.r2) { const ex = sh.extent(); r2 = g.r1; while (r2 + 1 <= ex.r && sh.value(r2 + 1, c) !== null && sh.value(r2 + 1, c) !== '') r2++; }
  const text = r => { const v = sh.value(r, c); return typeof v === 'string' ? clean(v) : ''; };
  const header = HEADER.test(text(g.r1)); const r0 = header ? g.r1 + 1 : g.r1;
  const places = []; for (let r = r0; r <= r2; r++) { const x = text(r); if (x) places.push({ r, text: x }); }
  return { places, c, header, headerRow: g.r1 };
}

// One lookup. Returns { lat, lon } or null when the service knows no such place. Anything else throws.
export async function lookup(place, { signal, fetchFn = fetch } = {}) {
  const url = ENDPOINT + '?format=jsonv2&limit=1&accept-language=' + (isAr() ? 'ar' : 'en') + '&q=' + encodeURIComponent(place);
  const res = await fetchFn(url, { signal, credentials: 'omit', referrerPolicy: 'origin', headers: { Accept: 'application/json' } });
  if (res.status === 429 || res.status === 403) { const e = new Error('slow'); e.slow = true; throw e; }
  if (!res.ok) throw new Error('http ' + res.status);
  const body = await res.json(); const hit = Array.isArray(body) ? body[0] : null; if (!hit) return null;
  const lat = Number(hit.lat), lon = Number(hit.lon);
  return Number.isFinite(lat) && Number.isFinite(lon) && Math.abs(lat) <= 90 && Math.abs(lon) <= 180 ? { lat: Math.round(lat * 1e6) / 1e6, lon: Math.round(lon * 1e6) / 1e6 } : null;
}

export async function geocodeSelection(app) {
  const { places, c, header, headerRow } = readPlaces(app);
  if (!places.length) { toast(t('Select a column of place names, such as cities or addresses.', 'حدّد عموداً من أسماء الأماكن، مثل المدن أو العناوين.'), { kind: 'bad' }); return; }
  if (!navigator.onLine) { toast(t('Looking up coordinates needs an internet connection.', 'يحتاج البحث عن الإحداثيات إلى اتصال بالإنترنت.'), { kind: 'bad' }); return; }
  const sh = app.sheet, doc = app.doc; const todo = places.slice(0, GEOCODE_LIMIT), over = places.length - todo.length;
  const filled = (r, cc) => { const v = sh.value(r, cc); return v !== null && v !== undefined && v !== ''; };
  const occupied = todo.some(p => [c + 1, c + 2].some(cc => filled(p.r, cc))) || (header && [c + 1, c + 2].some(cc => filled(headerRow, cc)));
  if (occupied && !await confirmDialog(t('Replace existing values?', 'استبدال القيم الموجودة؟'), t('The two columns to the right already hold values. Replace them with the coordinates found?', 'يحتوي العمودان على اليمين على قيم بالفعل. هل تستبدلها بالإحداثيات التي يتم العثور عليها؟'), t('Replace', 'استبدال'))) return;
  if (!await requestConsent('geocode')) return;

  const found = new Map(); let missed = 0, stopped = null, done = 0, cancelled = false; const ctl = new AbortController();
  const bar = el('progress', { max: todo.length, value: 0, 'aria-label': t('Progress', 'التقدم') }); const line = el('p', { class: 'map-status', 'aria-live': 'polite', text: '' });
  const dlg = dialog({ icon: 'pin', title: t('Look up coordinates', 'البحث عن الإحداثيات'), body: el('div', { class: 'consent' }, line, bar, el('p', { class: 'consent-note', text: t('Results are © OpenStreetMap contributors (ODbL).', 'النتائج © مساهمو OpenStreetMap ‏(ODbL).') })), buttons: [{ label: t('Stop', 'إيقاف'), run: () => { cancelled = true; ctl.abort(); return false; } }], onClose: () => { cancelled = true; ctl.abort(); } });
  const cache = new Map();
  for (const p of todo) {
    if (cancelled) break;
    line.textContent = t(`Looking up ${num(done + 1)} of ${num(todo.length)}…`, `البحث ${num(done + 1)} من ${num(todo.length)}…`);
    const key = p.text.toLowerCase();
    try {
      let hit;
      if (cache.has(key)) hit = cache.get(key);
      else { hit = await lookup(p.text, { signal: ctl.signal }); cache.set(key, hit); if (done < todo.length - 1) await new Promise(r => setTimeout(r, GEOCODE_GAP_MS)); }
      if (hit) found.set(p.r, hit); else missed++;
    } catch (e) { if (cancelled || e.name === 'AbortError') break; stopped = e.slow ? 'slow' : 'failed'; break; }
    bar.value = ++done;
  }
  const stoppedByUser = cancelled; dlg.close(null);
  if (found.size) {
    doc.run('Look up coordinates', () => {
      if (header) { doc.setInput(sh, headerRow, c + 1, t('Latitude', 'خط العرض')); doc.setInput(sh, headerRow, c + 2, t('Longitude', 'خط الطول')); }
      for (const [r, h] of found) { doc.setInput(sh, r, c + 1, String(h.lat)); doc.setInput(sh, r, c + 2, String(h.lon)); }
    });
    app.grid.invalidate();
  }
  const parts = [t(`${num(found.size)} of ${num(todo.length)} places found.`, `تم العثور على ${num(found.size)} من ${num(todo.length)} مكاناً.`)];
  if (missed) parts.push(t(`${num(missed)} not recognised.`, `${num(missed)} غير معروف.`));
  if (over) parts.push(t(`${num(over)} left out (limit ${GEOCODE_LIMIT} at a time).`, `${num(over)} لم تُعالج (الحد ${GEOCODE_LIMIT} في كل مرة).`));
  if (stopped === 'slow') parts.push(t('The service asked us to slow down. Try again in a few minutes.', 'طلبت الخدمة التمهل. حاول مجدداً بعد دقائق.'));
  else if (stopped) parts.push(t('The lookup stopped because the service could not be reached.', 'توقف البحث لتعذّر الوصول إلى الخدمة.'));
  else if (stoppedByUser) parts.push(t('Stopped.', 'تم الإيقاف.'));
  toast(parts.join(' '), { kind: stopped ? 'bad' : '', ms: 6000 });
}
