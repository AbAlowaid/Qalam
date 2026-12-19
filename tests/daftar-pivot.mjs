// Pivot tables: right numbers, one undo step, refresh, survive save/reopen and an Excel round trip.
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
try {
  await page.goto(base + '/sheets/'); await page.waitForSelector('html:not(.boot)');
  await page.evaluate(() => daftar.newDocument('blank')); await page.waitForTimeout(300);
  const rows = [['Region', 'Product', 'Qty', 'Amount'], ['North', 'Tea', 4, 10], ['South', 'Tea', 6, 15], ['North', 'Coffee', 2, 8], ['شرق', 'Tea', 1, 3], ['south', 'Coffee', 5, 12.5], ['North', 'Tea', 3, 7.5], ['*odd', 'Tea', 1, 2], ['', 'Tea', 2, 4]];
  await page.evaluate(rows => { const d = daftar.doc, s = daftar.sheet; rows.forEach((r, i) => r.forEach((v, c) => { if (v !== '') d.setInput(s, i, c, String(v)); })); }, rows);
  const cells = () => page.evaluate(() => { const s = daftar.sheet, o = []; const ex = s.extent(); for (let r = 0; r <= ex.r; r++) { const row = []; for (let c = 0; c <= ex.c; c++) row.push(daftar.doc.display(s, r, c).text); o.push(row); } return { name: s.name, o }; });
  const make = (extra = {}) => page.evaluate(async extra => { const m = await import('/sheets/js/pivot.js'); const src = daftar.sheet; return m.createPivot(daftar, { src: { sheet: src.id, r1: 0, c1: 0, r2: 8, c2: 3 }, rowCol: 0, colCol: -1, valCol: 3, fn: 'sum', totals: true, ...extra }).name; }, extra);

  // 1. one row field, sum
  await make();
  let { o } = await cells();
  const sums = Object.fromEntries(o.slice(1).map(r => [r[0], r[1]]));
  assert.deepEqual(sums, { North: '25.5', South: '27.5', 'شرق': '3', '*odd': '2', '(blank)': '4', 'Grand total': '62' }, JSON.stringify(o));
  console.log('PASS pivot sums by group (case-insensitive, wildcard-looking and blank keys are exact)');

  // 2. one undo step removes the whole sheet; redo brings it back
  assert.equal(await page.evaluate(() => daftar.wb.sheets.length), 2);
  await page.evaluate(() => daftar.doc.undo()); assert.equal(await page.evaluate(() => daftar.wb.sheets.length), 1);
  await page.evaluate(() => daftar.doc.redo()); assert.equal(await page.evaluate(() => daftar.wb.sheets.length), 2);
  console.log('PASS a pivot is one undo step');

  // 3. two fields, count and average, via the dialog's own builder
  await page.evaluate(() => daftar.setActive(0));
  await make({ colCol: 1, fn: 'count' });
  ({ o } = await cells());
  assert.deepEqual(o[1].slice(0, 4), ['Region', 'Coffee', 'Tea', 'Grand total']);
  const north = o.find(r => r[0] === 'North'); assert.deepEqual(north, ['North', '1', '2', '3']);
  assert.deepEqual(o[o.length - 1], ['Grand total', '2', '6', '8']);
  await page.evaluate(() => daftar.setActive(0)); await make({ fn: 'average' });
  ({ o } = await cells()); assert.equal(o.find(r => r[0] === 'North')[1], String(25.5 / 3)); 
  console.log('PASS count by two fields and average');

  // 4. refresh picks up a new group, and the pivot definition survives a save and reload
  const avgIndex = () => page.evaluate(() => daftar.wb.sheets.findIndex(s => s.pivot && s.pivot.fn === 'average'));
  await page.evaluate(() => { daftar.setActive(0); const d = daftar.doc, s = daftar.sheet; d.setInput(s, 9, 0, 'West'); d.setInput(s, 9, 1, 'Tea'); d.setInput(s, 9, 3, '100'); });
  await page.evaluate(i => daftar.setActive(i), await avgIndex());
  ({ o } = await cells()); assert.ok(!o.some(r => r[0] === 'West'), 'row 10 is outside the recorded source, so the pivot does not change yet');
  await page.evaluate(async () => { daftar.sheet.pivot.src.r2 = 9; const m = await import('/sheets/js/pivot.js'); m.refreshPivot(daftar); });
  ({ o } = await cells()); assert.ok(o.some(r => r[0] === 'West' && r[1] === '100'), JSON.stringify(o));
  const back = await page.evaluate(async () => { const { toJSON, fromJSON } = await import('/sheets/js/engine/serialize.js'); const d2 = fromJSON(JSON.parse(JSON.stringify(toJSON(daftar.doc)))); const s = d2.wb.sheets.find(x => x.pivot && x.pivot.fn === 'average'); return s && { fn: s.pivot.fn, r2: s.pivot.src.r2 }; });
  assert.deepEqual(back, { fn: 'average', r2: 9 });
  console.log('PASS refresh adds new groups and the pivot definition survives save and reload');

  // 5. inserting a row into the source keeps the pivot pointed at its data
  await page.evaluate(() => { daftar.setActive(0); daftar.doc.insertLines(daftar.sheet, 'row', 2, 1); });
  assert.equal(await page.evaluate(() => daftar.wb.sheets.find(s => s.pivot && s.pivot.fn === 'average').pivot.src.r2), 10);
  console.log('PASS inserting source rows moves the pivot source');

  // 6. the workbook exports to Excel and reopens with the same sheets and the pivot's numbers
  const xl = await page.evaluate(async () => {
    const m = await import('/sheets/js/engine/xlsx-write.js'), r = await import('/sheets/js/engine/xlsx-read.js');
    const name = daftar.wb.sheets.find(s => s.pivot && s.pivot.fn === 'average').name;
    const d2 = await r.readXlsx(await m.writeXlsx(daftar.doc, window.JSZip), window.JSZip); const s = d2.wb.sheets.find(x => x.name === name);
    const north = [...Array(12).keys()].map(i => [d2.display(s, i, 0).text, d2.display(s, i, 1).text]).find(x => x[0] === 'North');
    return [daftar.wb.sheets.length, d2.wb.sheets.length, north];
  });
  assert.equal(xl[0], xl[1]); assert.equal(xl[2][1], String(25.5 / 3));
  console.log('PASS the workbook with a pivot exports and reopens');
  assert.deepEqual(errors, [], 'console errors');
} finally { await browser.close(); server.close(); }
