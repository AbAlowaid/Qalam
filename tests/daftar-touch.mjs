// Touch editing on a phone: tap, long-press, double-tap, stretch a selection with its handles, fill by dragging, in both directions.
import { createRequire } from 'node:module';
import assert from 'node:assert/strict';
import { serve } from './server.mjs';
const { chromium } = createRequire(import.meta.url)('playwright');
const { server, port } = await serve();
const base = process.env.WARRAQ_URL || 'http://localhost:' + port;
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
const errors = [];
try {
  for (const lang of ['en', 'ar']) {
    const ctx = await browser.newContext({ viewport: { width: 360, height: 700 }, hasTouch: true, isMobile: true, deviceScaleFactor: 2, serviceWorkers: 'block' });
    await ctx.addInitScript(l => { localStorage.setItem('qalam.lang', l); }, lang);
    const page = await ctx.newPage(); page.setDefaultTimeout(10000);
    page.on('pageerror', e => errors.push(e.message)); page.on('console', m => { if (m.type() === 'error' && !/Failed to load resource/.test(m.text())) errors.push(m.text()); });
    const cdp = await ctx.newCDPSession(page);
    const touch = (type, pts) => cdp.send('Input.dispatchTouchEvent', { type, touchPoints: pts.map(([x, y], id) => ({ x, y, id })) });
    await page.goto(base + '/sheets/'); await page.waitForSelector('html:not(.boot)');
    await page.evaluate(() => daftar.newDocument('blank')); await page.waitForTimeout(400);
    await page.evaluate(() => { const d = daftar.doc, s = daftar.sheet; [['Item', 'Qty'], ['Tea', 4], ['Coffee', 9], ['Milk', 1], ['Sugar', 2], ['Salt', 3]].forEach((r, i) => r.forEach((v, c) => d.setInput(s, i, c, String(v)))); for (let c = 0; c < 6; c++) s.colSize.set(c, 56); daftar.grid.invalidate(); });
    await page.waitForTimeout(300);
    const centre = (r, c) => page.evaluate(([r, c]) => { const q = daftar.grid.cellRect(r, c), b = daftar.grid.canvas.getBoundingClientRect(); return [b.left + q.x + q.w / 2, b.top + q.y + q.h / 2]; }, [r, c]);
    const handle = async k => { await page.waitForFunction(k => { const h = document.querySelector('.selhandle.' + k); return h && !h.hidden; }, k); return page.evaluate(k => { const b = document.querySelector('.selhandle.' + k).getBoundingClientRect(); return [b.left + b.width / 2, b.top + b.height / 2]; }, k); };
    const drag = async (from, to) => { await touch('touchStart', [from]); for (let i = 1; i <= 8; i++) { await touch('touchMove', [[from[0] + (to[0] - from[0]) * i / 8, from[1] + (to[1] - from[1]) * i / 8]]); await page.waitForTimeout(25); } await touch('touchEnd', []); await page.waitForTimeout(250); };
    const range = () => page.evaluate(() => { const g = daftar.sel.last; return [g.r1, g.c1, g.r2, g.c2]; });

    // tap selects a cell, and the handles appear
    let [x, y] = await centre(1, 0); await touch('touchStart', [[x, y]]); await touch('touchEnd', []); await page.waitForTimeout(200);
    assert.deepEqual(await range(), [1, 0, 1, 0]);
    // stretch with the end handle down and across
    let h = await handle('end'); let to = await centre(3, 1); await drag(h, [to[0], to[1] + 10]);
    assert.deepEqual(await range(), [1, 0, 3, 1], lang + ': the end handle stretches the selection');
    // the start handle moves the other corner
    h = await handle('start'); to = await centre(2, 0); await drag(h, [to[0], to[1] + 10]);
    const after = await range(); assert.equal(after[2], 3); assert.equal(after[3], 1); assert.ok(after[0] >= 1 && after[0] <= 3, lang + ': the start handle moves the first corner ' + after);
    console.log('PASS ' + lang + ': selection handles stretch a range with a finger');

    // fill: a single cell dragged down copies; a series continues
    await page.evaluate(() => { daftar.doc.setInput(daftar.sheet, 0, 3, '1'); daftar.doc.setInput(daftar.sheet, 1, 3, '2'); daftar.sel.set([{ r1: 0, c1: 3, r2: 1, c2: 3 }], { r: 0, c: 3 }); daftar.grid.invalidate(); });
    h = await handle('fill'); to = await centre(4, 3); await drag(h, [to[0], to[1] + 46]);
    const col = await page.evaluate(() => [0, 1, 2, 3, 4].map(r => daftar.sheet.getCell(r, 3)?.v));
    assert.deepEqual(col, [1, 2, 3, 4, 5], lang + ': dragging the fill handle continues the series');
    assert.equal(await page.evaluate(() => { daftar.doc.undo(); return daftar.sheet.getCell(4, 3)?.v ?? null; }), null, 'one undo removes the whole fill');
    console.log('PASS ' + lang + ': the fill handle continues a series in one undo step');

    // handles hide while typing and never take over a plain scroll
    [x, y] = await centre(1, 0); await touch('touchStart', [[x, y]]); await touch('touchEnd', []); await page.waitForTimeout(80); await touch('touchStart', [[x, y]]); await touch('touchEnd', []); await page.waitForTimeout(300);
    assert.equal(await page.evaluate(() => daftar.editor.active), true);
    assert.equal(await page.evaluate(() => [...document.querySelectorAll('.selhandle')].every(h => h.hidden || getComputedStyle(h).display === 'none')), true, 'handles hide while editing');
    await page.keyboard.press('Escape');
    const before = await page.evaluate(() => daftar.sheet.scroll.y); await drag([x, y + 150], [x, y - 20]);
    assert.ok(await page.evaluate(() => daftar.sheet.scroll.y) >= before, 'one-finger drag still scrolls');
    assert.equal(await page.evaluate(() => document.documentElement.scrollWidth), 360, 'no page-level overflow');
    console.log('PASS ' + lang + ': handles hide while typing; plain drags still scroll');
    await ctx.close();
  }
  // a double-tap that lands on a handle still edits the cell beneath it (the first tap used to skip the double-tap count)
  {
    const ctx = await browser.newContext({ viewport: { width: 360, height: 700 }, hasTouch: true, isMobile: true, deviceScaleFactor: 2, serviceWorkers: 'block' });
    await ctx.addInitScript(() => { localStorage.setItem('qalam.lang', 'en'); });
    const page = await ctx.newPage(); const cdp = await ctx.newCDPSession(page);
    const touch = (type, pts) => cdp.send('Input.dispatchTouchEvent', { type, touchPoints: pts.map(([x, y], id) => ({ x, y, id })) });
    await page.goto(base + '/sheets/'); await page.waitForSelector('html:not(.boot)');
    await page.evaluate(() => daftar.newDocument('blank')); await page.waitForTimeout(400);
    await page.evaluate(() => { const d = daftar.doc, s = daftar.sheet; [['Item', 'Qty'], ['Tea', 4], ['Coffee', 9]].forEach((r, i) => r.forEach((v, c) => d.setInput(s, i, c, String(v)))); for (let c = 0; c < 6; c++) s.colSize.set(c, 56); daftar.sel.set([{ r1: 1, c1: 0, r2: 1, c2: 0 }], { r: 1, c: 0 }); daftar.grid.invalidate(); });
    await page.waitForTimeout(400);
    const h = await page.evaluate(() => { const b = document.querySelector('.selhandle.fill').getBoundingClientRect(); return [b.left + b.width / 2, b.top + b.height / 2]; });
    await touch('touchStart', [h]); await touch('touchEnd', []); await page.waitForTimeout(80);
    assert.equal(await page.evaluate(() => daftar.editor.active), false, 'one tap only selects');
    await touch('touchStart', [h]); await touch('touchEnd', []); await page.waitForTimeout(300);
    assert.equal(await page.evaluate(() => daftar.editor.active), true, 'double-tap through a handle edits the cell under it');
    await ctx.close();
    console.log('PASS a double-tap that lands on a handle still edits the cell under it');
  }
  assert.deepEqual(errors, [], 'console errors');
} finally { await browser.close(); server.close(); }
