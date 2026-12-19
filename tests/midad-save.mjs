// Midad saving: reload, Back, handoff from the platform, failed storage, rapid switching, and a slow save never marking a later edit saved.
import { createRequire } from 'node:module';
import assert from 'node:assert/strict';
import { serve } from './server.mjs';
const { chromium } = createRequire(import.meta.url)('playwright');
const { server, port } = await serve();
const base = process.env.WARRAQ_URL || 'http://localhost:' + port;
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
const errors = [];
const ctx = await browser.newContext({ viewport: { width: 1280, height: 800 }, serviceWorkers: 'block' });
await ctx.addInitScript(() => { try { if (!localStorage.getItem('qalam.lang')) { localStorage.setItem('qalam.lang', 'en'); localStorage.setItem('qalam.theme', 'light'); } } catch { /* ignore */ } });
const page = await ctx.newPage();
page.setDefaultTimeout(8000);
page.on('pageerror', e => errors.push(e.message));
page.on('console', m => { if (m.type() === 'error' && !/Failed to load resource/.test(m.text())) errors.push(m.text()); });
const ready = async () => { await page.waitForSelector('html:not(.boot)'); };
const html = () => page.evaluate(() => midad.ed.serialize());
const text = () => page.evaluate(() => midad.ed.page.textContent);
const saved = () => page.waitForFunction(() => midad.state === 'saved' && midad.ed.dirty === false);
const makeDoc = async (word, tpl = 'blank') => { await page.evaluate(t => midad.create(t), tpl); await page.waitForSelector('#app[data-view=editor]'); await page.click('#sheet'); await page.keyboard.type(word); await saved().catch(() => {}); await page.waitForFunction(() => midad.state === 'saved', null, { timeout: 4000 }); return page.evaluate(() => midad.meta.id); };

try {
  await page.goto(base + '/midad/'); await ready();

  // save, reload and Back
  const a = await makeDoc('First document');
  await page.reload(); await ready(); await page.waitForSelector('#app[data-view=editor]');
  assert.match(await text(), /First document/, 'reloading reopens the document where it was');
  assert.equal(await page.evaluate(() => midad.meta.id), a);
  await page.evaluate(() => midad.goHome());
  await page.waitForSelector('#app[data-view=home]');
  assert.equal(await page.$$eval('.w-row', r => r.length), 1);
  await page.goBack(); await page.waitForSelector('#app[data-view=editor]');
  assert.match(await text(), /First document/, 'browser Back returns to the document');
  await page.goForward().catch(() => {});

  // rapid switching: the last open wins, and neither document is changed by the other
  const b = await makeDoc('Second document'), c = await makeDoc('Third document');
  await page.evaluate(([a, b, c]) => { midad.openStored(a); midad.openStored(b); midad.openStored(c); }, [a, b, c]);
  await page.waitForFunction(c => midad.meta && midad.meta.id === c, c);
  await page.waitForTimeout(400);
  assert.match(await text(), /Third document/); assert(!/First|Second/.test(await text()));
  await page.evaluate(() => midad.goHome()); await page.waitForSelector('#app[data-view=home]');
  for (const [id, word] of [[a, 'First'], [b, 'Second'], [c, 'Third']]) {
    await page.evaluate(id => midad.openAndShow(id), id);
    await page.waitForFunction(id => midad.meta && midad.meta.id === id, id);
    assert(new RegExp(word).test(await text()) && (await text()).split('document').length === 2, word + ' kept its own text');
  }
  console.log('PASS save, reload, Back and rapid switching');

  // an earlier save never marks a later edit saved
  await page.evaluate(() => {
    const put = IDBObjectStore.prototype.put; window.__slow = true;
    IDBObjectStore.prototype.put = function (...a) { if (window.__slow && this.name === 'docs') { const r = put.apply(this, a); window.__puts = (window.__puts || 0) + 1; return r; } return put.apply(this, a); };
    const saveDocWrap = midad.persist.bind(midad);
    midad.persist = async function () { const p = saveDocWrap(); await new Promise(r => setTimeout(r, 0)); return p; };
  });
  await page.click('#sheet'); await page.keyboard.press('Control+End'); await page.keyboard.type(' one');
  const first = page.evaluate(() => midad.persist());
  await page.keyboard.type(' two');            // typed while the first save is still in flight
  await first;
  const mid = await page.evaluate(() => midad.state);
  assert.notEqual(mid, 'saved', 'the first save finished but there is a later edit: not "saved" yet (' + mid + ')');
  await page.waitForFunction(() => midad.state === 'saved', null, { timeout: 5000 });
  await page.reload(); await ready(); await page.waitForSelector('#app[data-view=editor]');
  assert.match(await text(), /one two/, 'the later edit reached storage');
  console.log('PASS an earlier save never marks a later edit saved');

  // failed storage is reported, the text stays, and a later save recovers
  await page.evaluate(() => { window.__put = IDBObjectStore.prototype.put; IDBObjectStore.prototype.put = function () { throw new DOMException('full', 'QuotaExceededError'); }; });
  await page.click('#sheet'); await page.keyboard.press('Control+End'); await page.keyboard.type(' lost?');
  await page.waitForFunction(() => midad.state === 'error', null, { timeout: 5000 });
  assert.match(await text(), /lost\?/, 'the text is still on the page');
  assert.equal(await page.evaluate(() => !!document.querySelector('.save-state[data-s=error], .save-state.error, .save-state[data-state=error]')), true, 'the page shows that saving failed');
  await page.evaluate(() => { IDBObjectStore.prototype.put = window.__put; });
  await page.keyboard.type('!');
  await page.waitForFunction(() => midad.state === 'saved', null, { timeout: 5000 });
  await page.reload(); await ready(); await page.waitForSelector('#app[data-view=editor]');
  assert.match(await text(), /lost\?!/);
  console.log('PASS failed storage is reported and a later save recovers');

  // a blank document that was never typed into leaves nothing behind
  await page.evaluate(() => midad.goHome()); await page.waitForSelector('#app[data-view=home]');
  const before = await page.$$eval('.w-row', r => r.length);
  await page.evaluate(() => midad.create('blank')); await page.waitForSelector('#app[data-view=editor]');
  await page.evaluate(() => midad.goHome()); await page.waitForSelector('#app[data-view=home]');
  assert.equal(await page.$$eval('.w-row', r => r.length), before, 'an untouched new document is not kept');

  // a file handed over by the platform opens once
  const key = await page.evaluate(async () => {
    const { writeDocx } = await import('/midad/js/docx-write.js'); const { handoff } = await import('/sheets/js/store.js');
    const root = document.createElement('div'); root.innerHTML = '<p dir="auto">Handed over</p>';
    const bytes = await writeDocx(root, midad.ed.settings, midad.ed.images, window.JSZip, { title: 'h' });
    return handoff(new File([bytes], 'letter.docx', { type: 'application/vnd.openxmlformats-officedocument.wordprocessingml.document' }));
  });
  await page.goto(base + '/midad/?handoff=' + key); await ready(); await page.waitForSelector('#app[data-view=editor]');
  assert.match(await text(), /Handed over/);
  assert.equal(await page.evaluate(() => midad.meta.name), 'letter');
  assert.equal(await page.evaluate(() => location.search), '', 'the handoff address is cleaned');
  await page.waitForFunction(() => midad.state === 'saved');
  const count = await page.evaluate(async () => (await import('/midad/js/store.js')).listDocs().then(l => l.length));
  await page.goto(base + '/midad/?handoff=' + key); await ready();
  const count2 = await page.evaluate(async () => (await import('/midad/js/store.js')).listDocs().then(l => l.length));
  assert.equal(count2, count, 'the same handoff is not opened a second time');
  console.log('PASS a handed-over file opens once');
} catch (e) { console.error(e); process.exitCode = 1; }
console.log(errors.length ? 'ERRORS:\n' + errors.join('\n') : 'no console errors');
if (errors.length) process.exitCode = 1;
await browser.close(); server.close();
