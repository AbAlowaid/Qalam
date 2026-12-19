// Online features ask first: the street map, its consent prompt, Settings and untrusted cell text.
import { createRequire } from 'node:module';
import assert from 'node:assert/strict';
import { serve } from './server.mjs';

const { chromium } = createRequire(import.meta.url)('playwright');
const { server, port } = await serve();
const base = process.env.WARRAQ_URL || 'http://localhost:' + port;
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
const errors = [];
const PNG = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==', 'base64');

async function start(lang = 'en', viewport = { width: 1280, height: 800 }, extra = {}) {
  const ctx = await browser.newContext({ viewport, serviceWorkers: 'block', ...extra });
  await ctx.addInitScript(l => { if (!sessionStorage.getItem('seeded')) { sessionStorage.setItem('seeded', '1'); try { localStorage.setItem('qalam.lang', l); } catch { /* ignore */ } } }, lang);
  const seen = { tiles: [], leaflet: 0, other: [] };
  await ctx.route('https://tile.openstreetmap.org/**', route => { seen.tiles.push({ url: route.request().url(), referer: route.request().headers().referer }); route.fulfill({ status: 200, contentType: 'image/png', body: PNG }); });
  const page = await ctx.newPage();
  page.setDefaultTimeout(8000);
  page.on('pageerror', e => errors.push(e.message));
  page.on('console', m => { if (m.type() === 'error' && !/Failed to load resource/.test(m.text())) errors.push(m.text()); });
  page.on('request', r => { const u = r.url(); if (u.includes('/vendor/leaflet/')) seen.leaflet++; else if (!u.startsWith(base) && !u.startsWith('https://tile.openstreetmap.org/') && !u.startsWith('data:') && !u.startsWith('blob:')) seen.other.push(u); });
  await page.goto(base + '/sheets/');
  await page.waitForSelector('html:not(.boot)');
  await page.evaluate(() => daftar.newDocument('blank'));
  await page.waitForFunction(() => document.querySelector('#app').dataset.view === 'editor');
  await page.evaluate(() => {
    const d = daftar.doc, s = daftar.sheet;
    [['Name', 'Latitude', 'Longitude'], ['Riyadh', 24.7136, 46.6753], ['<img src=x onerror="window.__xss=1">', 30.0444, 31.2357], ['مكة', 21.3891, 39.8579], ['Bad row', 123, 10]].forEach((row, r) => row.forEach((v, c) => d.setInput(s, r, c, String(v))));
    daftar.sel.set([{ r1: 0, c1: 0, r2: 4, c2: 2 }], { r: 0, c: 0 });
  });
  return { ctx, page, seen };
}

try {
  // ---- nothing leaves the device before the user agrees ----
  {
    const { ctx, page, seen } = await start('en');
    await page.evaluate(() => { daftar.run('streetMap'); });
    await page.waitForSelector('.dialog .consent');
    const text = await page.locator('.dialog').innerText();
    assert(/OpenStreetMap/.test(text) && /IP address/.test(text) && /stays on your device/i.test(text), text);
    assert.equal(seen.tiles.length, 0); assert.equal(seen.leaflet, 0, 'the map library is not even fetched before consent');
    assert.equal(await page.locator('.dialog a[href*="osmfoundation.org"]').getAttribute('rel'), 'noopener noreferrer');
    await page.keyboard.press('Escape');
    await page.waitForTimeout(200);
    assert.equal(await page.evaluate(() => localStorage.getItem('warraq.consent.streetmap')), null);
    assert.equal(seen.tiles.length + seen.leaflet, 0);
    // allow without remembering: opens once, asks again next time
    await page.evaluate(() => { daftar.run('streetMap'); });
    await page.waitForSelector('.dialog .consent');
    await page.locator('#consentRemember').uncheck();
    await page.getByRole('button', { name: 'Allow and open' }).click();
    await page.waitForSelector('.map-host .leaflet-marker-icon');
    assert.equal(await page.evaluate(() => localStorage.getItem('warraq.consent.streetmap')), null);
    await page.keyboard.press('Escape');
    await page.evaluate(() => { daftar.run('streetMap'); });
    await page.waitForSelector('.dialog .consent');
    // allow and remember
    await page.getByRole('button', { name: 'Allow and open' }).click();
    await page.waitForSelector('.map-host .leaflet-marker-icon');
    assert(await page.evaluate(() => !!localStorage.getItem('warraq.consent.streetmap')));
    // 3 valid places; the row with latitude 123 is skipped and reported
    assert.equal(await page.locator('.map-host .leaflet-marker-icon').count(), 3);
    assert.match(await page.locator('.map-status').first().innerText(), /3 places.*1 row skipped/);
    await page.waitForFunction(() => document.querySelectorAll('.leaflet-tile-loaded').length > 0);
    // only anonymous tile addresses go out: no cell text, no document id
    assert(seen.tiles.length > 0);
    for (const x of seen.tiles) { assert.match(x.url, /^https:\/\/tile\.openstreetmap\.org\/\d+\/\d+\/\d+\.png$/); assert.equal(x.referer, base + '/', 'origin-only referrer'); }
    assert.deepEqual(seen.other, [], 'no other third-party requests');
    // untrusted label stays text
    await page.locator('.leaflet-marker-icon[title^="<img"]').click();
    await page.waitForSelector('.leaflet-popup .map-pop');
    assert.equal(await page.locator('.leaflet-popup .map-pop img').count(), 0);
    assert((await page.locator('.leaflet-popup .map-pop strong').innerText()).startsWith('<img'));
    assert.equal(await page.evaluate(() => window.__xss), undefined);
    await page.keyboard.press('Escape'); await page.keyboard.press('Escape');
    // remembered: opens straight away
    await page.evaluate(() => { daftar.run('streetMap'); });
    await page.waitForSelector('.map-host .leaflet-marker-icon');
    assert.equal(await page.locator('.dialog .consent').count(), 0);
    await page.keyboard.press('Escape');
    // Settings lists it and can withdraw
    await page.evaluate(() => { daftar.run('settings'); });
    await page.waitForSelector('.online-features');
    await page.getByRole('button', { name: 'Withdraw' }).click();
    assert.equal(await page.evaluate(() => localStorage.getItem('warraq.consent.streetmap')), null);
    assert.match(await page.locator('.online-features').innerText(), /Asks first/);
    await page.keyboard.press('Escape');
    await page.evaluate(() => { daftar.run('streetMap'); });
    await page.waitForSelector('.dialog .consent');
    await ctx.close();
    console.log('PASS street map asks first, sends only tile requests, keeps cell text as text, can be withdrawn');
  }

  // ---- guidance without coordinates; offline; Arabic on a phone ----
  {
    const { ctx, page, seen } = await start('ar', { width: 360, height: 740 });
    await page.evaluate(() => {
      const d = daftar.doc, s = daftar.sheet;
      [['Qty', 'Price'], [5000, 9], [7000, 9]].forEach((row, r) => row.forEach((v, c) => d.setInput(s, r, 5 + c, String(v))));
      daftar.sel.set([{ r1: 0, c1: 5, r2: 2, c2: 6 }], { r: 0, c: 5 });
      daftar.run('streetMap');
    });
    await page.waitForSelector('.dialog .map-sample');
    assert.equal(await page.locator('.dialog .consent').count(), 1);
    assert.equal(seen.tiles.length + seen.leaflet, 0, 'nothing is fetched when there is nothing to map');
    await page.keyboard.press('Escape');
    await page.evaluate(() => { daftar.sel.set([{ r1: 0, c1: 0, r2: 4, c2: 2 }], { r: 0, c: 0 }); });
    await ctx.setOffline(true);
    await page.evaluate(() => { daftar.run('streetMap'); });
    await page.waitForSelector('.toast');
    assert.equal(await page.locator('.dialog .consent').count(), 0, 'offline: no consent prompt for a feature that cannot work');
    await ctx.setOffline(false);
    await page.evaluate(() => { daftar.run('streetMap'); });
    await page.waitForSelector('.dialog .consent');
    assert.match(await page.locator('.dialog header h2').innerText(), /ميزة تحتاج الإنترنت/);
    const box = await page.locator('.dialog').boundingBox();
    assert(box.x >= 0 && box.x + box.width <= 360, 'consent dialog fits a 360px screen');
    assert.equal(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), true);
    await page.getByRole('button', { name: 'السماح والفتح' }).click();
    await page.waitForSelector('.map-host .leaflet-marker-icon');
    const mapBox = await page.locator('.map-dialog').boundingBox();
    assert(mapBox.x >= 0 && mapBox.x + mapBox.width <= 360.5, 'map dialog fits a 360px screen');
    await ctx.close();
    console.log('PASS guidance, offline handling, Arabic consent and map on a phone');
  }

  // ---- look up coordinates: nothing is sent before consent, and only the selected place names are ----
  {
    const { ctx, page } = await start('en');
    const sent = [];
    await ctx.route('https://nominatim.openstreetmap.org/**', route => { const u = new URL(route.request().url()); sent.push({ q: u.searchParams.get('q'), referer: route.request().headers().referer }); const q = u.searchParams.get('q'); route.fulfill({ status: 200, contentType: 'application/json', headers: { 'access-control-allow-origin': '*' }, body: JSON.stringify(q === 'Nowhere' ? [] : [{ lat: q === 'Riyadh' ? '24.7136' : '30.0444', lon: q === 'Riyadh' ? '46.6753' : '31.2357' }]) }); });
    await page.evaluate(() => {
      const d = daftar.doc, s = daftar.sheet; d.setInput(s, 0, 5, 'City'); ['Riyadh', 'Cairo', 'Nowhere', 'Riyadh'].forEach((v, i) => d.setInput(s, i + 1, 5, v)); d.setInput(s, 1, 6, 'secret-note'); d.setInput(s, 1, 7, '');
      d.setInput(s, 0, 7, 'unrelated'); daftar.sel.set([{ r1: 0, c1: 5, r2: 4, c2: 5 }], { r: 0, c: 5 });
    });
    // G2 already holds a value, so the person is asked about replacing it before anything else
    await page.evaluate(() => { daftar.run('geocode'); });
    await page.waitForSelector('.dialog header h2'); assert.match(await page.locator('.dialog header h2').innerText(), /Replace existing values/);
    assert.equal(sent.length, 0, 'nothing is sent while the question is open');
    await page.getByRole('button', { name: 'Replace' }).click(); await page.waitForSelector('.dialog .consent h3');
    assert.match(await page.locator('.dialog').innerText(), /Nominatim/); assert.equal(sent.length, 0, 'nothing is sent before the person agrees');
    await page.keyboard.press('Escape'); await page.waitForTimeout(200); assert.equal(sent.length, 0);
    assert.equal(await page.evaluate(() => localStorage.getItem('warraq.consent.geocode')), null);
    await page.evaluate(() => { daftar.run('geocode'); });
    await page.waitForSelector('.dialog header h2'); await page.getByRole('button', { name: 'Replace' }).click();
    await page.waitForSelector('.dialog .consent h3'); await page.getByRole('button', { name: 'Allow and look up' }).click();
    await page.waitForFunction(() => daftar.sheet.getCell(1, 6) && daftar.sheet.getCell(1, 6).v === 24.7136, null, { timeout: 15000 });
    await page.waitForFunction(() => daftar.sheet.getCell(4, 6) && daftar.sheet.getCell(4, 6).v === 24.7136, null, { timeout: 15000 });
    assert.deepEqual(sent.map(x => x.q), ['Riyadh', 'Cairo', 'Nowhere'], 'only the place names, and a repeated place is asked once');
    for (const x of sent) assert.equal(x.referer, base + '/');
    const out = await page.evaluate(() => [1, 2, 3, 4].map(r => [daftar.sheet.getCell(r, 6)?.v ?? null, daftar.sheet.getCell(r, 7)?.v ?? null]));
    assert.deepEqual(out, [[24.7136, 46.6753], [30.0444, 31.2357], [null, null], [24.7136, 46.6753]]);
    assert.equal(await page.evaluate(() => daftar.sheet.getCell(0, 6)?.v), 'Latitude'); assert.equal(await page.evaluate(() => daftar.sheet.getCell(0, 7)?.v), 'Longitude');
    await page.evaluate(() => daftar.doc.undo()); assert.equal(await page.evaluate(() => daftar.sheet.getCell(1, 6)?.v ?? null), 'secret-note', 'one undo restores everything');
    await ctx.close();
    console.log('PASS coordinate lookup asks first, sends only place names, fills the columns in one undo step');
  }

  // ---- exchange rates: asks first, validates the reply, keeps the rates for offline use ----
  {
    const { ctx, page } = await start('en');
    const sent = [];
    const body = { result: 'success', base_code: 'USD', time_last_update_unix: 1797638551, rates: { USD: 1, SAR: 3.75, EUR: 0.85, GBP: 0.74, AED: 3.6725, KWD: 0.307, EGP: 52.1, JPY: 150 } };
    await ctx.route('https://open.er-api.com/**', route => { sent.push({ url: route.request().url(), referer: route.request().headers().referer }); route.fulfill({ status: 200, contentType: 'application/json', headers: { 'access-control-allow-origin': '*' }, body: JSON.stringify(sent.length > 2 ? { result: 'error' } : body) }); });
    await page.evaluate(() => { daftar.sel.set([{ r1: 10, c1: 0, r2: 10, c2: 0 }], { r: 10, c: 0 }); daftar.run('rates'); });
    await page.waitForSelector('.dialog .pivot-form');
    assert.equal(sent.length, 0, 'opening the dialog sends nothing');
    assert.match(await page.locator('.dialog').innerText(), /No saved rates/);
    await page.locator('.dialog select').selectOption('USD');
    await page.getByRole('button', { name: 'Get latest rates' }).click(); await page.waitForSelector('.dialog .consent h3', { state: 'attached' }).catch(() => {});
    assert.equal(sent.length, 0, 'asked first'); assert.match(await page.locator('.dialog').last().innerText(), /ExchangeRate-API/);
    await page.getByRole('button', { name: 'Allow and get rates' }).click();
    await page.waitForFunction(() => /Saved rates for/.test(document.querySelector('.dialog .map-status')?.textContent || ''), null, { timeout: 8000 });
    assert.equal(sent.length, 1); assert.equal(sent[0].url, 'https://open.er-api.com/v6/latest/USD', 'only the currency code is sent'); assert.equal(sent[0].referer, base + '/');
    await page.locator('.dialog footer .btn.primary').click(); await page.waitForTimeout(300);
    const cells = await page.evaluate(() => [[10, 0], [10, 1], [11, 0], [11, 1], [12, 0], [12, 1], [17, 0]].map(([r, c]) => daftar.sheet.getCell(r, c)?.v ?? null));
    assert.deepEqual(cells.slice(0, 6), ['Currency', '1 USD =', 'EUR', 0.85, 'GBP', 0.74]); assert.match(cells[6], /ExchangeRate-API/);
    // offline: the saved rates still insert, and nothing is requested
    await ctx.setOffline(true);
    await page.evaluate(() => { daftar.sel.set([{ r1: 20, c1: 0, r2: 20, c2: 0 }], { r: 20, c: 0 }); daftar.run('rates'); });
    await page.waitForSelector('.dialog .pivot-form'); await page.locator('.dialog select').selectOption('USD');
    assert.match(await page.locator('.dialog .map-status').innerText(), /Saved rates for/);
    await page.locator('.dialog footer .btn.primary').click(); await page.waitForTimeout(300);
    assert.equal(await page.evaluate(() => daftar.sheet.getCell(21, 1)?.v), 0.85); assert.equal(sent.length, 1, 'no request while offline');
    await ctx.setOffline(false);
    // a reply that does not look right is refused and the saved rates stay
    const bad = await page.evaluate(async () => { const m = await import('/sheets/js/rates.js'); return [m.validateRates({ result: 'success', base_code: 'USD', time_last_update_unix: 1, rates: { USD: 1, EUR: '<img>', GBP: -1 } }, 'USD'), m.validateRates({ result: 'success', base_code: 'EUR', time_last_update_unix: 1, rates: { EUR: 1, A: 1, B: 1, C: 1, D: 1, E: 1 } }, 'USD'), m.validateRates({ result: 'success', base_code: 'USD', time_last_update_unix: 1, rates: Object.fromEntries(['USD', 'AAA', 'BBB', 'CCC', 'DDD', 'EEE'].map(k => [k, 1])) }, 'USD') !== null]; });
    assert.deepEqual(bad, [null, null, true]);
    // Settings lists both new features and can withdraw them
    await page.keyboard.press('Escape'); await page.evaluate(() => { daftar.run('settings'); });
    await page.waitForSelector('.online-features'); const rows = await page.locator('.online-row').allInnerTexts();
    assert.equal(rows.length, 3); assert(rows.some(r => /Exchange rates/.test(r) && /Withdraw/.test(r)));
    await ctx.close();
    console.log('PASS exchange rates ask first, send only a currency code, validate the reply and work offline once saved');
  }

  assert.deepEqual(errors, [], 'console errors');
} finally {
  await browser.close();
  server.close();
}
