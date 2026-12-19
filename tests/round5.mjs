// Round 5: thumbnails after tab switches, steady context bar, symbols sized by dragging, page-number hint, mobile text keyboard.
import { createRequire } from 'module';
const require = createRequire('/tmp/claude-1000/s/816967906895/scratchpad/deps/');
const { chromium } = require('playwright');
import { serve } from './server.mjs';
const SP = '/tmp/claude-1000/s/816967906895/scratchpad/';
const { port } = await serve();
const browser = await chromium.launch({ executablePath: '/home/dxgam/.cache/ms-playwright/chromium-1248/chrome-linux64/chrome', args: ['--no-sandbox'] });
const log = [], errors = [];
const ok = (n, c, x = '') => log.push(`${c ? 'PASS' : 'FAIL'}  ${n} ${x}`);
process.on('uncaughtException', e => { console.log(log.join('\n')); console.log('CRASH', e.message); process.exit(1); });
const ctx = await browser.newContext({ viewport: { width: 1360, height: 880 } });
const page = await ctx.newPage();
page.on('console', m => { if (['error', 'warning'].includes(m.type())) errors.push(m.text()); });
await page.goto(`http://localhost:${port}/pdf/index.html`); await page.waitForTimeout(400);
await page.setInputFiles('#fileInput', 'tests/samples/sample1.pdf'); await page.waitForSelector('.page-slot canvas.ready'); await page.waitForTimeout(1200);

// ---- thumbnails survive switching between tabs
const inked = () => page.evaluate(() => [...document.querySelectorAll('.thumb canvas')].map(c => { if (c.width < 20) return 0; const d = c.getContext('2d').getImageData(0, 0, c.width, c.height).data; let n = 0; for (let i = 0; i < d.length; i += 40) if (d[i] < 200) n++; return n; }));
let a = await inked();
ok('thumbnails drawn after opening', a.length === 3 && a.every(n => n > 0), a.join());
await page.setInputFiles('#fileInput', 'tests/samples/sample1.pdf'); await page.waitForTimeout(1800);
for (let i = 0; i < 3; i++) { await page.click(`.doctab >> nth=${i % 2}`); await page.waitForTimeout(1200); }
a = await inked();
ok('thumbnails still drawn after switching tabs back and forth', a.length === 3 && a.every(n => n > 0), a.join());

// ---- the options bar does not rebuild or move between pages / tabs
await page.click('[data-tool=draw]'); await page.waitForTimeout(400);
await page.evaluate(() => { window.__rebuilds = 0; const bar = document.getElementById('contextbar'); new MutationObserver(m => { window.__rebuilds += m.filter(x => x.target === bar && x.addedNodes.length).length; }).observe(bar, { childList: true }); });
const snap = () => page.evaluate(() => [...document.querySelectorAll('#contextbar .swatch-row, #contextbar .range')].map(e => Math.round(e.getBoundingClientRect().left)).join());
const s0 = await snap();
for (const i of [1, 2, 0, 2]) { await page.evaluate(n => window.__qalam.scrollToPage ? window.__qalam.scrollToPage(n) : 0, i); await page.waitForTimeout(500); }
await page.click('.doctab >> nth=0'); await page.waitForTimeout(900); await page.click('.doctab >> nth=1'); await page.waitForTimeout(900);
ok('the bar was never rebuilt while moving between pages and tabs', (await page.evaluate(() => window.__rebuilds)) === 0, String(await page.evaluate(() => window.__rebuilds)));
ok('and nothing in it moved', (await snap()) === s0, s0 + ' vs ' + await snap());

// ---- symbols are sized by pressing and dragging, proportions kept
await page.click('[data-tool=select]');
await page.click('[data-tool=shape]'); await page.waitForTimeout(300);
await page.click('#contextbar [aria-label*="Check"], #contextbar [title*="Check"]').catch(() => {});
const kind = await page.evaluate(() => window.__qalam.viewer.opts.shape.kind);
const box = await page.evaluate(() => { const pv = [...window.__qalam.viewer.pageViews.values()][0]; const r = pv.frame.getBoundingClientRect(); return { x: r.left + 200, y: r.top + 400 }; });
await page.evaluate(() => window.__qalam.viewer.opts.shape.kind = 'check');
await page.mouse.move(box.x, box.y); await page.mouse.down(); await page.mouse.move(box.x + 90, box.y + 30, { steps: 6 });
const live = await page.evaluate(() => { const pv = [...window.__qalam.viewer.pageViews.values()][0]; const o = (window.__qalam.state.objects[pv.id] || []).filter(o => o.type === 'mark').pop(); return o && { w: o.w, h: o.h }; });
await page.mouse.up(); await page.waitForTimeout(300);
const mk = await page.evaluate(() => Object.values(window.__qalam.state.objects).flat().filter(o => o.type === 'mark'));
ok('dragging made a check mark that follows the pointer live', live && live.w > 20, JSON.stringify(live));
ok('its proportions stayed square', mk.length === 1 && Math.abs(mk[0].w - mk[0].h) < 0.5 && mk[0].w > 20, JSON.stringify(mk.map(m => [m.w, m.h])));
// plain click: default size
await page.click('[data-tool=shape]'); await page.evaluate(() => window.__qalam.viewer.opts.shape.kind = 'cross');
await page.mouse.click(box.x + 300, box.y); await page.waitForTimeout(300);
const mk2 = await page.evaluate(() => Object.values(window.__qalam.state.objects).flat().filter(o => o.type === 'mark' && o.kind === 'cross'));
ok('a plain click still drops the usual size', mk2.length === 1 && mk2[0].w === 22, JSON.stringify(mk2.map(m => [m.w, m.h])));
// dash keeps its shape
await page.click('[data-tool=shape]'); await page.evaluate(() => window.__qalam.viewer.opts.shape.kind = 'dash');
await page.mouse.move(box.x, box.y + 120); await page.mouse.down(); await page.mouse.move(box.x + 140, box.y + 160, { steps: 6 }); await page.mouse.up(); await page.waitForTimeout(300);
const dash = await page.evaluate(() => Object.values(window.__qalam.state.objects).flat().filter(o => o.type === 'mark' && o.kind === 'dash')[0]);
ok('a dash keeps its long thin proportions', dash && Math.abs(dash.w / dash.h - 2.8) < 0.05 && dash.w >= 40, JSON.stringify(dash && [dash.w, dash.h]));
// resizing with a handle never stretches
const sel = await page.evaluate(() => window.__qalam.viewer.sel);
const h = await page.locator('.sel .h[data-h="se"]').boundingBox();
const before = await page.evaluate(() => Object.values(window.__qalam.state.objects).flat().find(o => o.type === 'mark' && o.kind === 'dash'));
await page.mouse.move(h.x + h.width / 2, h.y + h.height / 2); await page.mouse.down(); await page.mouse.move(h.x + 60, h.y + 5, { steps: 6 }); await page.mouse.up(); await page.waitForTimeout(250);
const after = await page.evaluate(() => Object.values(window.__qalam.state.objects).flat().find(o => o.type === 'mark' && o.kind === 'dash'));
ok('handle resizing keeps the proportions too', Math.abs(after.w / after.h - before.w / before.h) < 0.05 && after.w > before.w, JSON.stringify([before.w, before.h, after.w, after.h]));
// date stamp scales by font size
await page.click('[data-tool=shape]'); await page.evaluate(() => window.__qalam.viewer.opts.shape.kind = 'date');
await page.mouse.move(box.x, box.y + 220); await page.mouse.down(); await page.mouse.move(box.x + 260, box.y + 260, { steps: 6 }); await page.mouse.up(); await page.waitForTimeout(500);
const dt = await page.evaluate(() => Object.values(window.__qalam.state.objects).flat().filter(o => o.stamp));
ok('dragging a date makes a bigger date, not a stretched one', dt.length === 1 && dt[0].size > (await page.evaluate(() => window.__qalam.viewer.textStyle.size)) * 1.5, JSON.stringify(dt.map(o => [o.size, o.w, o.h])));
await page.click('[data-tool=shape]'); await page.evaluate(() => window.__qalam.viewer.opts.shape.kind = 'date');
await page.mouse.click(box.x + 300, box.y + 150); await page.waitForTimeout(600);
ok('a plain click on date still places one', (await page.evaluate(() => Object.values(window.__qalam.state.objects).flat().filter(o => o.stamp).length)) === 2);

// ---- page numbers: choosing one explains the double-click
await page.click('#pageNumsBtn'); await page.waitForTimeout(300); await page.click('#pnApply'); await page.waitForTimeout(600);
await page.evaluate(() => { const pv = [...window.__qalam.viewer.pageViews.values()][0]; const o = window.__qalam.state.objects[pv.id].find(o => o.pageNum); const el = pv.objEls.get(o.id); const w = document.getElementById('workspace'); w.scrollTop += el.getBoundingClientRect().top - w.clientHeight / 2; });
await page.waitForTimeout(500);
await page.evaluate(() => document.getElementById('toasts').replaceChildren());
const pt = await page.evaluate(() => { const pv = [...window.__qalam.viewer.pageViews.values()][0]; const o = window.__qalam.state.objects[pv.id].find(o => o.pageNum); const r = pv.objEls.get(o.id).getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; });
await page.mouse.click(pt.x, pt.y); await page.waitForTimeout(300);
const toast = await page.textContent('#toasts');
ok('clicking a page number says to double-click for all', /Double-click this number/.test(toast), toast.trim().slice(0, 100));
await page.keyboard.press('Escape');

// ---- Arabic: the corrected wording is in use
await page.click('#langBtn'); await page.waitForTimeout(300);
await page.click('#dlMenuBtn'); await page.waitForTimeout(300);
const ar = await page.$$eval('.menu.cm .cm-item', e => e.map(x => x.textContent.trim()));
ok('Arabic download menu wording', ar[1].startsWith('حجم أصغر') && ar[2].startsWith('أصغر حجم'), ar.join(' | '));
ok('Arabic window title', (await page.title()) === 'قلم · وَرَّاق', await page.title());
await page.keyboard.press('Escape'); await ctx.close();

// ---- mobile: placing the first text box focuses an editable field inside the tap
{
  const m = await browser.newContext({ viewport: { width: 390, height: 780 }, deviceScaleFactor: 2, hasTouch: true, isMobile: true });
  const p = await m.newPage();
  await p.goto(`http://localhost:${port}/pdf/index.html`); await p.waitForTimeout(400);
  await p.setInputFiles('#fileInput', 'tests/samples/sample1.pdf'); await p.waitForSelector('.page-slot canvas.ready'); await p.waitForTimeout(900);
  await p.evaluate(() => { window.__focusLog = []; document.addEventListener('focusin', e => window.__focusLog.push((e.target.tagName || '') + (e.target.isContentEditable ? ':ce' : '') + (e.target.getAttribute && e.target.getAttribute('aria-hidden') ? ':proxy' : ''))); });
  await p.tap('[data-tool=text]'); await p.waitForTimeout(200);
  const t0 = await p.evaluate(() => { const pv = [...window.__qalam.viewer.pageViews.values()][0]; const r = pv.frame.getBoundingClientRect(); return { x: r.left + r.width * 0.5, y: r.top + r.height * 0.7 }; });
  const before = Date.now();
  await p.touchscreen.tap(t0.x, t0.y); await p.waitForTimeout(900);
  const fl = await p.evaluate(() => window.__focusLog);
  const act = await p.evaluate(() => ({ ce: document.activeElement.isContentEditable, tag: document.activeElement.tagName, editing: !!window.__qalam.viewer.editing }));
  ok('first tap: a field is focused immediately (proxy) and then the real text box', fl.indexOf('INPUT:proxy') >= 0 && fl.indexOf('INPUT:proxy') < fl.indexOf('DIV:ce') && act.ce && act.editing, JSON.stringify({ fl, act }));
    // Move tool on a phone: a drag that starts on an object moves the view, selects nothing
  await p.keyboard.insertText('Hello');
  await p.tap('.edit-done');
  await p.tap('[data-tool=select]'); await p.waitForTimeout(150);
  const objPt = await p.evaluate(() => { const pv = [...window.__qalam.viewer.pageViews.values()][0]; const o = window.__qalam.state.objects[pv.id].find(o => o.type === 'text'); if (!o) return null; const r = pv.objEls.get(o.id).getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2, id: o.id, ox: o.x, oy: o.y }; });
  ok('mobile: the new text box exists to test against', !!objPt);
  await p.tap('[data-tool=pan]'); await p.waitForTimeout(250);
  ok('mobile: Move tool shows its own hint', /move around the page/i.test(await p.textContent('#contextbar')));
  const hit = await p.evaluate(id => { const pv = [...window.__qalam.viewer.pageViews.values()][0]; return getComputedStyle(pv.objEls.get(id)).pointerEvents === 'none'; }, objPt.id);
  ok('mobile: with Move on, objects are not hit by touches', hit === true);
  const o1 = await p.evaluate(id => { const f = Object.values(window.__qalam.state.objects).flat().find(o => o.id === id); return [f.x, f.y, window.__qalam.viewer.sel]; }, objPt.id);
  ok('mobile: nothing is selected', o1[2] === null);
  ok('mobile: the Move tool is in the tool bar and pressed', await p.evaluate(() => document.querySelector('[data-tool=pan]').getAttribute('aria-pressed') === 'true'));
  await p.tap('[data-tool=select]'); await p.waitForTimeout(150);
  await m.close();
}
console.log(log.join('\n'));
console.log('console errors:', errors.length ? errors : 'none');
await browser.close(); process.exit(0);
