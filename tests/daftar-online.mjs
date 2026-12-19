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

  assert.deepEqual(errors, [], 'console errors');
} finally {
  await browser.close();
  server.close();
}
