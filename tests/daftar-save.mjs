// Saving stays honest: an earlier save never marks a later edit as saved, failures are shown, work survives a reload.
import { createRequire } from 'node:module';
import assert from 'node:assert/strict';
import { serve } from './server.mjs';
const { chromium } = createRequire(import.meta.url)('playwright');
const { server, port } = await serve();
const base = process.env.WARRAQ_URL || 'http://localhost:' + port;
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
const errors = [];
const ctx = await browser.newContext({ viewport: { width: 1200, height: 760 }, serviceWorkers: 'block' });
const page = await ctx.newPage(); page.setDefaultTimeout(10000);
page.on('pageerror', e => errors.push(e.message)); page.on('console', m => { if (m.type() === 'error' && !/Failed to load resource/.test(m.text())) errors.push(m.text()); });
const fresh = async () => { await page.goto(base + '/sheets/'); await page.waitForSelector('html:not(.boot)'); await page.evaluate(() => daftar.newDocument('blank')); await page.waitForFunction(() => document.querySelector('#app').dataset.view === 'editor'); await page.evaluate(() => daftar.persist()); };
// Keep the store busy so a save has to wait, the way a slow disk would.
const hold = () => page.evaluate(() => new Promise(res => { window.__hold = true; const rq = indexedDB.open('warraq-daftar'); rq.onsuccess = () => { const t = rq.result.transaction('docs', 'readwrite'); const s = t.objectStore('docs'); const spin = () => { if (window.__hold) s.get('x').onsuccess = spin; }; spin(); setTimeout(res, 50); }; }));
const release = () => page.evaluate(() => { window.__hold = false; });
const edit = (r, c, v) => page.evaluate(([r, c, v]) => daftar.doc.setInput(daftar.sheet, r, c, v), [r, c, v]);
const state = () => page.evaluate(() => ({ saved: daftar.meta.saved, state: daftar.saveState }));

try {
  await fresh();
  // 1. an edit made while an earlier save is still running is not reported as saved
  await edit(0, 0, 'first'); await hold();
  await page.evaluate(() => { window.__p = daftar.persist(); });
  await edit(0, 1, 'second');
  await release();
  assert.equal(await page.evaluate(() => window.__p), false, 'the earlier save does not claim the later edit');
  assert.deepEqual(await state(), { saved: false, state: 'dirty' });
  assert.equal(await page.evaluate(() => daftar.persist()), true); assert.deepEqual(await state(), { saved: true, state: 'saved' });
  console.log('PASS an earlier save never marks a later edit as saved');

  // 2. switching documents while a save is running does not mark the new document as saved
  await edit(1, 0, 'A edited'); await hold();
  await page.evaluate(async () => { window.__p = daftar.persist(); const { Doc } = await import('/sheets/js/engine/doc.js'); const d = new Doc(); d.setInput(d.wb.sheets[0], 0, 0, 'B'); daftar.loadDocument(d, { id: 'doc-b', name: 'B', created: Date.now() }); daftar.meta.saved = false; daftar.setSaveState('dirty'); });
  await release(); await page.evaluate(() => window.__p);
  assert.deepEqual(await state(), { saved: false, state: 'dirty' }, 'the new document is still unsaved');
  assert.equal(await page.evaluate(() => daftar.persist()), true);
  console.log('PASS switching documents during a save keeps the new document honest');

  // 3. a storage failure is shown, blocks leaving, and recovers when storage works again
  await page.evaluate(() => { const o = IDBDatabase.prototype.transaction; window.__origTx = o; IDBDatabase.prototype.transaction = function (...a) { if (window.__fail) throw new DOMException('Quota exceeded', 'QuotaExceededError'); return o.apply(this, a); }; window.__fail = true; });
  await edit(2, 0, 'unsaved work');
  assert.equal(await page.evaluate(() => daftar.persist()), false);
  assert.deepEqual(await state(), { saved: false, state: 'error' });
  const label = await page.evaluate(() => document.querySelector('[data-savestate], .save-state, #saveState')?.textContent || '');
  assert.equal(await page.evaluate(() => daftar.prepareSwitch()), false, 'leaving is refused while the work is not stored'); await page.waitForSelector('.toast.bad');
  const prevented = await page.evaluate(() => { const e = new Event('beforeunload', { cancelable: true }); window.dispatchEvent(e); return e.defaultPrevented; }); assert.equal(prevented, true, 'closing the tab warns');
  await page.evaluate(() => { window.__fail = false; });
  assert.equal(await page.evaluate(() => daftar.persist()), true); assert.deepEqual(await state(), { saved: true, state: 'saved' });
  void label;
  console.log('PASS storage failure is shown and does not lose work');

  // 4. autosave, then a reload brings the work back
  await fresh();
  const id = await page.evaluate(() => daftar.meta.id);
  await edit(0, 0, 'مرحبا'); await edit(3, 2, '=1+2'); await page.waitForFunction(() => daftar.saveState === 'saved' && daftar.meta.saved, null, { timeout: 5000 });
  await page.reload(); await page.waitForSelector('html:not(.boot)');
  const back = await page.evaluate(async id => { await daftar.openStored(id); const s = daftar.sheet; return [s.getCell(0, 0).v, s.getCell(3, 2).f, s.getCell(3, 2).v]; }, id);
  assert.deepEqual(back, ['مرحبا', '1+2', 3]);
  console.log('PASS autosaved work comes back after a reload');
  assert.deepEqual(errors, [], 'console errors');
} finally { await browser.close(); server.close(); }
