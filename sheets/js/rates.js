// Exchange rates: a table of daily rates for one currency, inserted as plain values. The latest rates are kept on
// the device so they can be inserted again offline. Contacting the service needs the user's agreement (consent.js).
import { el } from './util.js';
import { dialog, toast, confirmDialog } from './ui-kit.js';
import { t, isAr, num } from './i18n.js';
import { requestConsent } from './consent.js';

const ENDPOINT = 'https://open.er-api.com/v6/latest/';
const CACHE_KEY = 'daftar.rates.v1';
export const BASES = ['SAR', 'AED', 'KWD', 'QAR', 'BHD', 'OMR', 'JOD', 'EGP', 'IQD', 'LBP', 'MAD', 'TND', 'DZD', 'SDG', 'USD', 'EUR', 'GBP', 'JPY', 'CNY', 'INR', 'PKR', 'TRY', 'CAD', 'AUD', 'CHF', 'RUB'];
const DEFAULT_TARGETS = ['USD', 'EUR', 'GBP', 'SAR', 'AED', 'KWD', 'EGP'];

// What the service sent, checked before any of it is used. Returns null when it does not look right.
export function validateRates(body, base) {
  if (!body || body.result !== 'success' || body.base_code !== base || !body.rates || typeof body.rates !== 'object') return null;
  const rates = {}; let n = 0;
  for (const [k, v] of Object.entries(body.rates)) if (/^[A-Z]{3}$/.test(k) && typeof v === 'number' && Number.isFinite(v) && v > 0) { rates[k] = v; n++; }
  const updated = Number(body.time_last_update_unix);
  return n >= 5 && rates[base] === 1 && Number.isFinite(updated) ? { base, updated, rates } : null;
}
const loadCache = () => { try { return JSON.parse(localStorage.getItem(CACHE_KEY) || '{}') || {}; } catch { return {}; } };
export const cachedRates = base => { const e = loadCache()[base]; return e && validateRates({ result: 'success', base_code: base, rates: e.rates, time_last_update_unix: e.updated }, base); };
function saveCache(r) {
  try { const all = loadCache(); all[r.base] = { updated: r.updated, rates: r.rates, saved: Date.now() }; const keep = Object.entries(all).sort((a, b) => (b[1].saved || 0) - (a[1].saved || 0)).slice(0, 6); localStorage.setItem(CACHE_KEY, JSON.stringify(Object.fromEntries(keep))); } catch { /* storage full or blocked: rates still work this time */ }
}

export async function fetchRates(base, { fetchFn = fetch, timeout = 10000 } = {}) {
  const ctl = new AbortController(); const timer = setTimeout(() => ctl.abort(), timeout);
  try {
    const res = await fetchFn(ENDPOINT + encodeURIComponent(base), { signal: ctl.signal, credentials: 'omit', referrerPolicy: 'origin', headers: { Accept: 'application/json' } });
    if (!res.ok) throw new Error('http ' + res.status);
    const r = validateRates(await res.json(), base); if (!r) throw new Error('unexpected reply');
    saveCache(r); return r;
  } finally { clearTimeout(timer); }
}

const nameOf = code => { try { return new Intl.DisplayNames([isAr() ? 'ar' : 'en'], { type: 'currency' }).of(code) || code; } catch { return code; } };
const dateText = unix => new Date(unix * 1000).toLocaleDateString(isAr() ? 'ar' : 'en', { dateStyle: 'medium' });

// Write the table at the active cell: one undo step, plain numbers, source and date underneath.
export function insertRates(app, r, targets) {
  const sh = app.sheet, doc = app.doc, a = app.sel.active; const codes = targets.filter(c => c !== r.base && r.rates[c]);
  if (!codes.length) return 0;
  doc.run('Insert exchange rates', () => {
    doc.setInput(sh, a.r, a.c, t('Currency', 'العملة')); doc.setInput(sh, a.r, a.c + 1, t(`1 ${r.base} =`, `1 ${r.base} =`));
    codes.forEach((c, i) => { doc.setInput(sh, a.r + 1 + i, a.c, c); doc.setInput(sh, a.r + 1 + i, a.c + 1, String(Math.round(r.rates[c] * 1e6) / 1e6)); });
    doc.setInput(sh, a.r + codes.length + 1, a.c, t(`Rates for ${dateText(r.updated)}. Source: ExchangeRate-API (exchangerate-api.com). A snapshot: insert again for newer rates.`, `أسعار ${dateText(r.updated)}. المصدر: ExchangeRate-API ‏(exchangerate-api.com). لقطة ثابتة: أدرجها مجدداً لأسعار أحدث.`));
    doc.styleRange(sh, [{ r1: a.r, c1: a.c, r2: a.r, c2: a.c + 1 }], { b: true }, 'Insert exchange rates');
    doc.styleRange(sh, [{ r1: a.r + 1, c1: a.c + 1, r2: a.r + codes.length, c2: a.c + 1 }], { nf: '#,##0.0000' }, 'Insert exchange rates');
    doc.styleRange(sh, [{ r1: a.r + codes.length + 1, c1: a.c, r2: a.r + codes.length + 1, c2: a.c }], { i: true, c: '#6E7B81' }, 'Insert exchange rates');
  });
  app.grid.invalidate(); return codes.length;
}

export function ratesDialog(app) {
  let rates = null;
  const base = el('select', { class: 'select', 'aria-label': t('From currency', 'من العملة') }, ...BASES.map(c => el('option', { value: c, text: c + ' · ' + nameOf(c) })));
  base.value = isAr() ? 'SAR' : 'USD';
  const targets = el('input', { class: 'input', dir: 'ltr', value: DEFAULT_TARGETS.join(', '), 'aria-label': t('Currencies to list', 'العملات المراد عرضها') });
  const status = el('p', { class: 'map-status', 'aria-live': 'polite' }); const get = el('button', { class: 'btn', type: 'button' });
  const mk = (label, node) => el('div', { class: 'field' }, el('label', { text: label }), node);
  const show = () => {
    rates = cachedRates(base.value);
    status.classList.remove('bad');
    status.textContent = rates ? t(`Saved rates for ${dateText(rates.updated)}. They are on this device and work offline.`, `أسعار محفوظة بتاريخ ${dateText(rates.updated)}. هي على هذا الجهاز وتعمل دون اتصال.`) : t('No saved rates for this currency yet. Get the latest rates to continue.', 'لا توجد أسعار محفوظة لهذه العملة بعد. اجلب أحدث الأسعار للمتابعة.');
    get.textContent = rates ? t('Update rates', 'تحديث الأسعار') : t('Get latest rates', 'جلب أحدث الأسعار');
  };
  base.addEventListener('change', show); show();
  get.addEventListener('click', async () => {
    if (!navigator.onLine) { status.classList.add('bad'); status.textContent = t('No internet connection.' + (rates ? ' The saved rates are still available.' : ''), 'لا يوجد اتصال بالإنترنت.' + (rates ? ' الأسعار المحفوظة ما زالت متاحة.' : '')); return; }
    if (!await requestConsent('rates')) return;
    get.disabled = true; status.textContent = t('Getting rates…', 'جارٍ جلب الأسعار…');
    try { await fetchRates(base.value); show(); } catch { show(); status.classList.add('bad'); status.textContent = t('The rates could not be fetched.' + (rates ? ' The saved rates are still available.' : ''), 'تعذّر جلب الأسعار.' + (rates ? ' الأسعار المحفوظة ما زالت متاحة.' : '')); }
    get.disabled = false;
  });
  const codes = () => [...new Set(targets.value.toUpperCase().split(/[^A-Z]+/).filter(c => c.length === 3))].slice(0, 40);
  dialog({ icon: 'currency', title: t('Exchange rates', 'أسعار الصرف'), body: el('div', { class: 'pivot-form' },
    mk(t('From currency', 'من العملة'), base), mk(t('Currencies to list', 'العملات المراد عرضها'), targets), status, el('div', {}, get),
    el('p', { class: 'consent-note', text: t('Rates by ExchangeRate-API. They are daily rates for reference, not for trading. Inserted as plain numbers at the selected cell.', 'الأسعار من ExchangeRate-API. هي أسعار يومية للاطلاع وليست للتداول. تُدرج كأرقام عادية عند الخلية المحددة.') })),
  buttons: [{ label: t('Close', 'إغلاق') }, { label: t('Insert', 'إدراج'), primary: true, run: close => {
    if (!rates) { status.classList.add('bad'); status.textContent = t('Get the latest rates first.', 'اجلب أحدث الأسعار أولاً.'); return false; }
    const list = codes().filter(c => c !== rates.base && rates.rates[c]); if (!list.length) { status.classList.add('bad'); status.textContent = t('None of those currencies is available. Use three-letter codes such as USD.', 'لا تتوفر أي من هذه العملات. استخدم رموزاً من ثلاثة أحرف مثل USD.'); return false; }
    const a = app.sel.active, sh = app.sheet; let busy = false;
    for (let i = 0; i <= list.length + 1 && !busy; i++) for (let j = 0; j < 2; j++) if (sh.value(a.r + i, a.c + j) != null && sh.value(a.r + i, a.c + j) !== '') busy = true;
    const go = () => { const n = insertRates(app, rates, list); toast(t(`Inserted ${num(n)} rates.`, `تم إدراج ${num(n)} سعراً.`), { ms: 2200 }); close(true); };
    if (busy) { confirmDialog(t('Replace existing values?', 'استبدال القيم الموجودة؟'), t('The cells where the table goes already hold values. Replace them?', 'تحتوي الخلايا التي سيوضع فيها الجدول على قيم. هل تستبدلها؟'), t('Replace', 'استبدال')).then(ok => { if (ok) go(); }); return false; }
    go();
  } }] });
}
