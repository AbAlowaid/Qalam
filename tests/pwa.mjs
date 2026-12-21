// Installed-app checks: manifest and icons, a fresh install, offline reloads of every page, and a slow network.
import { createRequire } from 'node:module';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import http from 'node:http';
import { serve } from './server.mjs';
const { chromium } = createRequire(import.meta.url)('playwright');
const { server, port } = await serve();
const base = process.env.WARRAQ_URL || 'http://localhost:' + port;
const local = base.startsWith('http://localhost');
const q = '?sw'; // local development keeps the worker off unless asked
// A proxy in front of the site so a slow network can be simulated for the service worker's own requests.
let delay = 0;
const target = base;
const proxy = http.createServer(async (req, res) => {
  if (delay) await new Promise(r => setTimeout(r, delay));
  try {
    const r = await fetch(target + req.url, { headers: { accept: req.headers.accept || '*/*' }, redirect: 'manual' });
    const headers = Object.fromEntries([...r.headers].filter(([k]) => !/^(content-encoding|content-length|transfer-encoding|connection)$/i.test(k)));
    res.writeHead(r.status, headers); res.end(Buffer.from(await r.arrayBuffer()));
  } catch { res.writeHead(502); res.end(); }
});
await new Promise(r => proxy.listen(0, '127.0.0.1', r));
const pbase = 'http://localhost:' + proxy.address().port;
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
const errors = [];
const pngSize = b => ({ w: b.readUInt32BE(16), h: b.readUInt32BE(20) });

try {
  // ---- manifest ----
  const mres = await fetch(base + '/manifest.webmanifest'); assert.equal(mres.status, 200);
  assert.match(mres.headers.get('content-type'), /manifest\+json|json/);
  const m = await mres.json();
  assert(m.name.includes('وَرَّاق') && m.name.includes('Warraq')); assert.equal(m.display, 'standalone');
  assert(!(m.display_override || []).includes('window-controls-overlay'), 'no overlay mode without layout for it');
  assert.equal(new URL(m.start_url, base + '/').pathname, '/'); assert.equal(new URL(m.scope, base + '/').pathname, '/');
  const purposes = new Set(); 
  for (const ic of m.icons) {
    const r = await fetch(new URL(ic.src, base + '/')); assert.equal(r.status, 200, ic.src);
    const buf = Buffer.from(await r.arrayBuffer()); const { w, h } = pngSize(buf);
    assert.equal(`${w}x${h}`, ic.sizes, ic.src + ' declares its real size'); purposes.add(ic.purpose);
  }
  for (const p of ['any', 'maskable', 'monochrome']) assert(purposes.has(p), 'icon purpose ' + p);
  assert(m.icons.some(i => i.purpose === 'any' && i.sizes === '192x192') && m.icons.some(i => i.purpose === 'any' && i.sizes === '512x512'));
  for (const s of m.shortcuts) { assert(s.icons.some(i => i.type === 'image/png'), s.name + ' has a PNG icon'); for (const i of s.icons) assert.equal((await fetch(new URL(i.src, base + '/'))).status, 200, i.src); assert.equal(new URL(s.url, base + '/').pathname.startsWith('/'), true); }
  for (const s of m.screenshots) assert.equal((await fetch(new URL(s.src, base + '/'))).status, 200, s.src);
  assert(m.screenshots.some(s => s.form_factor === 'wide') && m.screenshots.some(s => s.form_factor === 'narrow'));
  const exts = Object.values(m.file_handlers[0].accept).flat(); for (const e of ['.pdf', '.xlsx', '.csv', '.tsv']) assert(exts.includes(e), e + ' opens with the app');
  console.log('PASS manifest, icons, shortcuts and screenshots are complete and real');

  // the shell lists exactly what the worker precaches
  const sw = fs.readFileSync('sw.js', 'utf8'); const list = [...sw.match(/const PRECACHE = \[([\s\S]*?)\n\];/)[1].matchAll(/"([^"]+)"/g)].map(x => x[1]).filter(x => x !== './');
  for (const f of list) assert(fs.existsSync(f), 'precached file exists: ' + f);
  for (const must of ['icons/icon-mono-512.png', 'icons/qalam-192.png', 'icons/daftar-192.png', 'icons/midad-192.png', 'icons/minbar-192.png', 'icons/minbar.svg', 'midad/index.html', 'midad/js/main.js', 'minbar/index.html', 'minbar/js/main.js', 'minbar/js/chart.js', 'minbar/js/chart-dialog.js', 'minbar/css/minbar.css', 'sheets/js/consent.js', 'js/pwa.js']) assert(list.includes(must), must + ' is precached');
  console.log('PASS the precache list matches the files on disk');

  // ---- pages: head tags that make installed windows and home-screen icons right ----
  const ctx = await browser.newContext({ viewport: { width: 1200, height: 760 } });
  const page = await ctx.newPage(); page.setDefaultTimeout(10000);
  page.on('pageerror', e => errors.push(e.message)); page.on('console', m2 => { if (m2.type() === 'error' && !/Failed to load resource|offline/i.test(m2.text())) errors.push(m2.text()); });
  const pages = [['/', 'Warraq'], ['/pdf/', 'Qalam'], ['/sheets/', 'Daftar'], ['/midad/', 'Midad'], ['/minbar/', 'Minbar']];
  for (const [path, name] of pages) {
    await page.goto(pbase + path + q); await page.waitForSelector('html:not(.boot)');
    const head = await page.evaluate(() => ({ manifest: document.querySelector('link[rel=manifest]')?.href, touch: document.querySelector('link[rel=apple-touch-icon]')?.href, cap: document.querySelector('meta[name=apple-mobile-web-app-capable]')?.content, title: document.querySelector('meta[name=apple-mobile-web-app-title]')?.content, theme: document.querySelector('meta[name=theme-color]')?.content, vp: document.querySelector('meta[name=viewport]')?.content }));
    assert.equal(new URL(head.manifest).pathname, '/manifest.webmanifest', path); assert(head.touch.endsWith('/icons/apple-touch-icon.png')); assert.equal(head.cap, 'yes'); assert.equal(head.title, name, path); assert(head.theme && /viewport-fit=cover/.test(head.vp));
  }
  const touch = Buffer.from(await (await fetch(pbase + '/icons/apple-touch-icon.png')).arrayBuffer()); assert.deepEqual(pngSize(touch), { w: 180, h: 180 });
  console.log('PASS every page carries the install tags with its own name');

  // ---- fresh install, then offline ----
  await page.goto(pbase + '/' + q); await page.waitForSelector('html:not(.boot)');
  await page.evaluate(() => navigator.serviceWorker.ready);
  await page.waitForFunction(async () => (await caches.keys()).length > 0 && (await (await caches.open((await caches.keys())[0])).keys()).length > 100, null, { timeout: 30000 });
  assert.match(await page.evaluate(async () => (await caches.keys()).join(',')), /warraq-v\d+/);
  await page.reload(); await page.waitForFunction(() => navigator.serviceWorker.controller);
  await ctx.setOffline(true);
  for (const [path, name] of pages) {
    await page.goto(pbase + path + q); await page.waitForSelector('html:not(.boot)');
    const title = await page.title(); assert(title.includes(name) || /وَرَّاق|قلم|دفتر|مداد|منبر/.test(title), `${path} offline title: ${title}`);
    assert.equal(await page.evaluate(() => document.fonts.status), 'loaded', path + ' fonts load offline');
  }
  await page.evaluate(() => minbar.create('blank'));
  await page.waitForSelector('#app[data-view=editor]');
  const offlineChart = await page.evaluate(async () => {
    minbar.ed.insertChart({ type: 'column', categories: ['A', 'B'], series: [{ name: 'Series', values: [1, 2], color: '@accent' }] });
    const { writePptx } = await import('/minbar/js/pptx-write.js');
    const { readPptx } = await import('/minbar/js/pptx-read.js');
    const M = await import('/minbar/js/model.js');
    const file = await writePptx(minbar.ed.deck, minbar.ed.images, window.JSZip);
    const { deck } = await readPptx(file, window.JSZip, new M.Images());
    return deck.slides[0].objs.find(o => o.k === 'chart')?.chart.series[0].values;
  });
  assert.deepEqual(offlineChart, [1, 2], 'Minbar charts can be exported and reopened with the network off');
  // a Daftar document works offline, and the Street map explains that it needs a connection
  await page.goto(pbase + '/sheets/' + q); await page.waitForSelector('html:not(.boot)');
  await page.evaluate(() => daftar.newDocument('blank')); await page.waitForFunction(() => document.querySelector('#app').dataset.view === 'editor');
  await page.evaluate(() => { daftar.doc.setInput(daftar.sheet, 0, 0, '=1+2'); daftar.sel.set([{ r1: 0, c1: 0, r2: 0, c2: 0 }], { r: 0, c: 0 }); });
  assert(await page.evaluate(() => daftar.persist()));
  await page.goto(pbase + '/' + q);
  await page.click('#recentBtn');
  await page.locator('#recentFiles a[href^="sheets/"]').first().click();
  await page.waitForSelector('#app[data-view=editor]');
  assert.equal(await page.evaluate(() => daftar.sheet.getCell(0, 0).v), 3, 'offline recent files reopen saved work');
  await page.goto(pbase + '/pdf' + q); await page.waitForSelector('html:not(.boot)'); // no trailing slash still opens the page
  console.log('PASS all five pages reload offline with their fonts, and a route without a slash opens');
  await ctx.setOffline(false);

  // ---- a slow network does not hold an installed app hostage ----
  delay = 6000;
  const t0 = Date.now();
  await page.goto(pbase + '/sheets/' + q, { waitUntil: 'commit', timeout: 15000 }); await page.waitForSelector('html:not(.boot)', { timeout: 15000 });
  const took = Date.now() - t0;
  assert(took < 3500, `opened from the saved copy in ${took} ms while the network took 6 s`);
  delay = 0;
  console.log(`PASS a slow network opens the saved copy in ${took} ms`);

  // ---- install affordances: hidden until the browser offers install, then visible without crowding the header ----
  for (const [w, lang] of [[1280, 'en'], [320, 'ar'], [360, 'en']]) {
    const c2 = await browser.newContext({ viewport: { width: w, height: 700 }, serviceWorkers: 'block' });
    await c2.addInitScript(l => { localStorage.setItem('qalam.lang', l); }, lang);
    const p2 = await c2.newPage(); p2.setDefaultTimeout(8000); p2.on('pageerror', e => errors.push(e.message));
    await p2.goto(pbase + '/'); await p2.waitForSelector('html:not(.boot)');
    assert.equal(await p2.locator('#installBtn').isHidden(), true, 'no install button before the browser offers install');
    await p2.evaluate(() => { const e = new Event('beforeinstallprompt', { cancelable: true }); e.prompt = () => { window.__prompted = true; return Promise.resolve(); }; e.userChoice = Promise.resolve({ outcome: 'accepted' }); window.dispatchEvent(e); });
    await p2.waitForSelector('#installBtn:not([hidden])');
    const g = await p2.evaluate(() => { const b = document.querySelector('#installBtn').getBoundingClientRect(), top = document.querySelector('.top').getBoundingClientRect(), kids = [...document.querySelectorAll('.top > *')].map(k => k.getBoundingClientRect()).filter(r => r.width); return { bw: b.width, bh: b.height, label: getComputedStyle(document.querySelector('#installBtn .label')).display, overflow: document.documentElement.scrollWidth > innerWidth, inside: kids.every(r => r.left >= -0.5 && r.right <= innerWidth + 0.5), name: document.querySelector('#installBtn').getAttribute('aria-label') }; });
    assert.equal(g.overflow, false, `no page overflow at ${w}px`); assert(g.inside, `header items stay on screen at ${w}px`); assert(g.bh >= 40 && g.bw >= 40, 'touch target');
    assert.equal(g.label === 'none', w <= 560, 'label hidden only on phones'); assert.equal(g.name, lang === 'ar' ? 'تثبيت التطبيق' : 'Install app');
    await p2.locator('#installBtn').click(); await p2.waitForFunction(() => window.__prompted === true);
    await c2.close();
  }
  { // iPhone: no install event exists, so the button explains Add to Home Screen
    const c3 = await browser.newContext({ viewport: { width: 390, height: 800 }, userAgent: 'Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Mobile/15E148 Safari/604.1', serviceWorkers: 'block' });
    const p3 = await c3.newPage(); p3.setDefaultTimeout(8000);
    await p3.goto(pbase + '/'); await p3.waitForSelector('html:not(.boot)');
    await p3.locator('#installBtn').click(); await p3.waitForSelector('dialog.note-dialog[open]');
    assert.match(await p3.locator('dialog.note-dialog').innerText(), /Add to Home Screen/);
    await p3.keyboard.press('Escape'); await p3.waitForFunction(() => !document.querySelector('dialog.note-dialog'));
    await p3.goto(pbase + '/sheets/'); await p3.waitForSelector('html:not(.boot)');
    await p3.evaluate(() => daftar.newDocument('blank')); await p3.waitForFunction(() => document.querySelector('#app').dataset.view === 'editor');
    await p3.evaluate(() => daftar.run('install')); await p3.waitForSelector('.dialog');
    assert.match(await p3.locator('.dialog').innerText(), /Add to Home Screen/);
    await c3.close();
  }
  console.log('PASS install button and instructions on Warraq and Daftar, desktop and phone, English and Arabic');
  await ctx.close();
  assert.deepEqual(errors, [], 'console errors');
} finally { await browser.close(); proxy.close(); server.close(); }
