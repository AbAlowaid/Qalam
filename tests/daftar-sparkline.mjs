// Sparklines: drawn in the cell, one undo step, follow row insertion, survive save, and round-trip through Excel.
import { createRequire } from 'node:module';
import assert from 'node:assert/strict';
import { serve } from './server.mjs';
const { chromium } = createRequire(import.meta.url)('playwright');
const { server, port } = await serve();
const base = process.env.WARRAQ_URL || 'http://localhost:' + port;
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
const errors = [];
const ctx = await browser.newContext({ viewport: { width: 1200, height: 760 }, serviceWorkers: 'block', deviceScaleFactor: 1 });
const page = await ctx.newPage(); page.setDefaultTimeout(10000);
page.on('pageerror', e => errors.push(e.message)); page.on('console', m => { if (m.type() === 'error' && !/Failed to load resource/.test(m.text())) errors.push(m.text()); });
try {
  await page.goto(base + '/sheets/'); await page.waitForSelector('html:not(.boot)');
  await page.evaluate(() => daftar.newDocument('blank')); await page.waitForTimeout(300);
  await page.evaluate(() => { const d = daftar.doc, s = daftar.sheet; [['Jan', 3, 5, 2, 8, 6], ['Feb', -2, 4, -1, 3, 5], ['Mar', 1, 1, 1, 1, 1]].forEach((r, i) => r.forEach((v, c) => d.setInput(s, i, c, String(v)))); daftar.grid.render(); });
  // pixels inside a cell that differ from the cell's background: 0 means nothing is drawn there
  const ink = (r, c) => page.evaluate(([r, c]) => { const g = daftar.grid; g.render(); const q = g.cellRect(r, c), cv = g.canvas, k = cv.width / cv.clientWidth; const x = Math.round((q.x + 3) * k), y = Math.round((q.y + 3) * k), w = Math.round((q.w - 6) * k), h = Math.round((q.h - 6) * k); const d = cv.getContext('2d').getImageData(x, y, w, h).data; let n = 0; for (let i = 0; i < d.length; i += 4) if (d[i] < 200 || d[i + 1] < 200 || d[i + 2] < 200) n++; return n; }, [r, c]);
  assert.equal(await ink(0, 6), 0);
  const add = (type, loc, data = 'B1:F3') => page.evaluate(async ([type, loc, data]) => { const m = await import('/sheets/js/sparkline.js'); const { parseRange } = await import('/sheets/js/engine/values.js'); const plan = m.planSparklines(parseRange(data), parseRange(loc)); if (!plan) throw new Error('no plan'); m.addSparklines(daftar.doc, daftar.sheet, plan, { type }); daftar.grid.invalidate(); return plan.length; }, [type, loc, data]);
  assert.equal(await add('line', 'G1:G3'), 3);
  for (const r of [0, 1, 2]) assert.ok(await ink(r, 6) > 20, 'line drawn in row ' + (r + 1));
  console.log('PASS a sparkline is drawn in each cell, one per row of data');

  // one undo step takes all three away; redo puts them back
  await page.evaluate(() => daftar.doc.undo()); assert.equal(await page.evaluate(() => daftar.sheet.sparks.length), 0); assert.equal(await ink(0, 6), 0);
  await page.evaluate(() => daftar.doc.redo()); assert.equal(await page.evaluate(() => daftar.sheet.sparks.length), 3);
  console.log('PASS sparklines are one undo step');

  // column and win/loss drawings differ from the line, and a plan that does not fit is refused
  assert.equal(await add('column', 'H1:H3'), 3); assert.equal(await add('winloss', 'I1:I3'), 3);
  assert.ok(await ink(1, 7) > 20 && await ink(1, 8) > 20);
  assert.equal(await page.evaluate(async () => { const m = await import('/sheets/js/sparkline.js'); return m.planSparklines({ r1: 0, c1: 1, r2: 2, c2: 5 }, { r1: 0, c1: 9, r2: 1, c2: 9 }); }), null);
  console.log('PASS column and win/loss draw; a mismatched place is refused');

  // data changes redraw; inserting a row above keeps each sparkline on its data
  const before = await ink(0, 6); await page.evaluate(() => daftar.doc.setInput(daftar.sheet, 0, 1, '1000')); assert.notEqual(await ink(0, 6), before);
  await page.evaluate(() => daftar.doc.insertLines(daftar.sheet, 'row', 0, 1));
  const moved = await page.evaluate(() => daftar.sheet.sparks.filter(s => s.type === 'line').map(s => [s.r, s.src.r1, s.src.r2]).sort());
  assert.deepEqual(moved, [[1, 1, 1], [2, 2, 2], [3, 3, 3]]); assert.ok(await ink(1, 6) > 20 && await ink(0, 6) === 0);
  console.log('PASS sparklines follow their data when rows are inserted');

  // save and reload as JSON, then export to Excel and open again
  const back = await page.evaluate(async () => { const { toJSON, fromJSON } = await import('/sheets/js/engine/serialize.js'); const d = fromJSON(JSON.parse(JSON.stringify(toJSON(daftar.doc)))); return d.wb.sheets[0].sparks.length; });
  assert.equal(back, 9);
  const xl = await page.evaluate(async () => {
    const w = await import('/sheets/js/engine/xlsx-write.js'), r = await import('/sheets/js/engine/xlsx-read.js');
    const buf = await w.writeXlsx(daftar.doc, window.JSZip); const zip = await window.JSZip.loadAsync(buf);
    const x = await zip.file('xl/worksheets/sheet1.xml').async('string');
    const d2 = await r.readXlsx(buf, window.JSZip);
    const key = s => `${s.type}:${s.r},${s.c}:${s.src.r1}-${s.src.r2}:${s.src.c1}-${s.src.c2}`;
    return { has: /x14:sparklineGroup /.test(x) && /type="column"/.test(x) && /type="stacked"/.test(x), a: daftar.sheet.sparks.map(key).sort(), b: d2.wb.sheets[0].sparks.map(key).sort() };
  });
  assert.ok(xl.has, 'x14 group written'); assert.deepEqual(xl.b, xl.a);
  console.log('PASS sparklines export to Excel and come back the same');
  assert.deepEqual(errors, [], 'console errors');
} finally { await browser.close(); server.close(); }
