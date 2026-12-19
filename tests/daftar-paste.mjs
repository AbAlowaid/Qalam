// Pasting from web pages and Google Sheets: clean text, line breaks, real numbers, merged cells, nothing from scripts.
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
  const parse = html => page.evaluate(async html => { const m = await import('/sheets/js/clipboard.js'); const r = m.parseHtmlTable(html); return r && { rows: r.rows.map(row => row.map(c => c && c.text)), merges: r.merges }; }, html);

  // a hand-written page table: source indentation and hard wraps vanish, <br> stays, nbsp is a space, script text is ignored
  let r = await parse(`<table>
      <tr><th>  Name
         of item </th><td>Line one<br>Line two</td><td>A&nbsp;B<script>alert(1)</script><style>td{}</style></td></tr>
      <tr><td><p>Para 1</p><p>Para 2</p></td><td><table><tr><td>inner</td></tr></table></td><td>x</td></tr></table>`);
  assert.deepEqual(r.rows[0], ['Name of item', 'Line one\nLine two', 'A B']);
  assert.equal(r.rows[1][0], 'Para 1\nPara 2'); assert.equal(r.rows.length, 2, 'a nested table does not add rows');
  console.log('PASS web table text is cleaned the way a browser shows it');

  // Google Sheets: the real number beats the formatted text; booleans; merged header
  r = await parse(`<google-sheets-html-origin><table><tr><td colspan="2">Report</td></tr><tr><td data-sheets-value='{"1":3,"3":1234.5}'>$1,234.50</td><td data-sheets-value='{"1":2,"2":"x"}'>x</td></tr><tr><td data-sheets-value='{"1":4,"4":1}'>TRUE</td><td data-sheets-value='{"1":3,"3":0.256}'>25.6%</td></tr></table></google-sheets-html-origin>`);
  assert.deepEqual(r.rows[1], ['1234.5', 'x']); assert.deepEqual(r.rows[2], ['TRUE', '0.256']); assert.deepEqual(r.merges, [{ r1: 0, c1: 0, r2: 0, c2: 1 }]);
  console.log('PASS Google Sheets numbers arrive as numbers, not as their formatted text');

  // end to end: a paste event with HTML lands in the sheet as typed values
  await page.evaluate(() => { const dt = new DataTransfer(); dt.setData('text/html', '<table><tr><td>Tea<br>hot</td><td data-sheets-value=\'{"1":3,"3":42}\'>€42</td></tr></table>'); dt.setData('text/plain', 'Tea hot\t€42'); daftar.sel.set([{ r1: 0, c1: 0, r2: 0, c2: 0 }], { r: 0, c: 0 }); daftar.grid.catcher.dispatchEvent(new ClipboardEvent('paste', { clipboardData: dt, bubbles: true, cancelable: true })); });
  await page.waitForFunction(() => daftar.sheet.getCell(0, 1));
  const got = await page.evaluate(() => [daftar.sheet.getCell(0, 0).v, daftar.sheet.getCell(0, 1).v]);
  assert.deepEqual(got, ['Tea\nhot', 42]);
  console.log('PASS pasting a web table puts text and numbers in the right cells');
  assert.deepEqual(errors, [], 'console errors');
} finally { await browser.close(); server.close(); }
