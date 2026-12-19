// Minbar saving: reload, Back, handoff from the platform, failed storage, rapid switching, and a slow save never marking a later edit saved.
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
const texts = () => page.evaluate(async () => { const M = await import('/minbar/js/model.js'); return minbar.ed.deck.slides.map(s => s.objs.map(o => (o.tx ? M.textOf(o.tx) : '')).join('|')).join('||'); });
const saved = () => page.waitForFunction(() => minbar.state === 'saved');
// A new presentation with a word typed into the title of its first slide.
const makeDeck = async word => {
  await page.evaluate(() => minbar.create('blank'));
  await page.waitForSelector('#app[data-view=editor]');
  await page.evaluate(w => { const ed = minbar.ed; ed.patch([ed.slide.objs[0].id], o => { o.tx.p = [{ r: [{ t: w }] }]; }); }, word);
  await saved();
  return page.evaluate(() => minbar.meta.id);
};

try {
  await page.goto(base + '/minbar/'); await ready();

  // save, reload and Back
  const a = await makeDeck('First deck');
  await page.reload(); await ready(); await page.waitForSelector('#app[data-view=editor]');
  assert.match(await texts(), /First deck/, 'reloading reopens the presentation where it was');
  assert.equal(await page.evaluate(() => minbar.meta.id), a);
  await page.evaluate(() => minbar.goHome());
  await page.waitForSelector('#app[data-view=home]');
  assert.equal(await page.$$eval('.w-row', r => r.length), 1);
  await page.goBack(); await page.waitForSelector('#app[data-view=editor]');
  assert.match(await texts(), /First deck/, 'browser Back returns to the presentation');
  console.log('PASS save, reload and Back');

  // rapid switching: the last open wins, and no deck is changed by another
  await page.evaluate(() => minbar.goHome()); await page.waitForSelector('#app[data-view=home]');
  const b = await makeDeck('Second deck'); await page.evaluate(() => minbar.goHome()); await page.waitForSelector('#app[data-view=home]');
  const c = await makeDeck('Third deck');
  await page.evaluate(([a, b, c]) => { minbar.openStored(a); minbar.openStored(b); minbar.openStored(c); }, [a, b, c]);
  await page.waitForFunction(c => minbar.meta && minbar.meta.id === c, c);
  await page.waitForTimeout(400);
  const now = await texts();
  assert.match(now, /Third deck/); assert(!/First|Second/.test(now), 'only the last presentation is on screen');
  await page.evaluate(() => minbar.goHome()); await page.waitForSelector('#app[data-view=home]');
  for (const [id, word] of [[a, 'First'], [b, 'Second'], [c, 'Third']]) {
    await page.evaluate(id => minbar.openAndShow(id), id);
    await page.waitForFunction(id => minbar.meta && minbar.meta.id === id, id);
    const t = await texts();
    assert(new RegExp(word).test(t) && t.split('deck').length === 2, word + ' kept its own text');
  }
  console.log('PASS rapid switching');

  // an earlier save never marks a later edit saved
  await page.evaluate(() => {
    const original = minbar.persist.bind(minbar);
    minbar.persist = async function () { const p = original(); await new Promise(r => setTimeout(r, 120)); return p; };
  });
  const edit = text => page.evaluate(t => { const ed = minbar.ed; ed.patch([ed.slide.objs[0].id], o => { o.tx.p = [{ r: [{ t }] }]; }); }, text);
  await edit('Third deck one');
  const first = page.evaluate(() => minbar.persist());
  await edit('Third deck one two');            // changed while the first save is still in flight
  await first;
  assert.notEqual(await page.evaluate(() => minbar.state), 'saved', 'the first save finished but there is a later edit: not saved yet');
  await page.waitForFunction(() => minbar.state === 'saved', null, { timeout: 5000 });
  await page.reload(); await ready(); await page.waitForSelector('#app[data-view=editor]');
  assert.match(await texts(), /one two/, 'the later edit reached storage');
  console.log('PASS an earlier save never marks a later edit saved');

  // failed storage is reported, the work stays, and a later save recovers
  await page.evaluate(() => { window.__put = IDBObjectStore.prototype.put; IDBObjectStore.prototype.put = function () { throw new DOMException('full', 'QuotaExceededError'); }; });
  await edit('Third deck one two lost?');
  await page.waitForFunction(() => minbar.state === 'error', null, { timeout: 5000 });
  assert.match(await texts(), /lost\?/, 'the text is still on the slide');
  assert.equal(await page.evaluate(() => document.querySelector('.save-state').classList.contains('error')), true, 'the page shows that saving failed');
  await page.evaluate(() => { IDBObjectStore.prototype.put = window.__put; });
  await edit('Third deck one two lost?!');
  await page.waitForFunction(() => minbar.state === 'saved', null, { timeout: 5000 });
  await page.reload(); await ready(); await page.waitForSelector('#app[data-view=editor]');
  assert.match(await texts(), /lost\?!/);
  console.log('PASS failed storage is reported and a later save recovers');

  // a new presentation that was never touched leaves nothing behind
  await page.evaluate(() => minbar.goHome()); await page.waitForSelector('#app[data-view=home]');
  const before = await page.$$eval('.w-row', r => r.length);
  await page.evaluate(() => minbar.create('blank')); await page.waitForSelector('#app[data-view=editor]');
  await page.evaluate(() => minbar.goHome()); await page.waitForSelector('#app[data-view=home]');
  assert.equal(await page.$$eval('.w-row', r => r.length), before, 'an untouched new presentation is not kept');

  // a file handed over by the platform opens once
  const key = await page.evaluate(async () => {
    const { writePptx } = await import('/minbar/js/pptx-write.js'); const { handoff } = await import('/sheets/js/store.js'); const M = await import('/minbar/js/model.js');
    const { templateById } = await import('/minbar/js/templates.js'); const deck = templateById('blank').build(false); deck.slides[0].objs[0].tx.p = [{ r: [{ t: 'Handed over' }] }];
    const bytes = await writePptx(deck, M.Images, window.JSZip, { title: 'h' });
    return handoff(new File([bytes], 'pitch.pptx', { type: 'application/vnd.openxmlformats-officedocument.presentationml.presentation' }));
  });
  await page.goto(base + '/minbar/?handoff=' + key); await ready(); await page.waitForSelector('#app[data-view=editor]');
  assert.match(await texts(), /Handed over/);
  assert.equal(await page.evaluate(() => minbar.meta.name), 'pitch');
  assert.equal(await page.evaluate(() => location.search), '', 'the handoff address is cleaned');
  await saved();
  const count = await page.evaluate(async () => (await import('/minbar/js/store.js')).listDecks().then(l => l.length));
  await page.goto(base + '/minbar/?handoff=' + key); await ready();
  const count2 = await page.evaluate(async () => (await import('/minbar/js/store.js')).listDecks().then(l => l.length));
  assert.equal(count2, count, 'the same handoff is not opened a second time');
  console.log('PASS a handed-over file opens once');
} catch (e) { console.error(e); process.exitCode = 1; }
console.log(errors.length ? 'ERRORS:\n' + errors.join('\n') : 'no console errors');
if (errors.length) process.exitCode = 1;
await browser.close(); server.close();
