import { createRequire } from 'module';
const require = createRequire('/tmp/claude-1000/s/816967906895/scratchpad/deps/');
const { chromium } = require('playwright');
import { serve } from './server.mjs';
import fs from 'fs';
const SP = '/tmp/claude-1000/s/816967906895/scratchpad/';
const { server, port } = await serve();
const browser = await chromium.launch({ executablePath: '/home/dxgam/.cache/ms-playwright/chromium-1248/chrome-linux64/chrome', args: ['--no-sandbox'] });
const page = await browser.newPage({ viewport: { width: 1280, height: 860 } });
const errs = [];
page.on('console', m => { if (['error', 'warning'].includes(m.type())) errs.push(m.text()); });
page.on('pageerror', e => errs.push('pageerror ' + e.message));
await page.goto(`http://localhost:${port}/pdf/index.html`);
const bytes = await page.evaluate(async () => {
  const doc = await PDFLib.PDFDocument.create(); const f = await doc.embedFont(PDFLib.StandardFonts.Helvetica);
  for (let i = 0; i < 300; i++) { const p = doc.addPage([595, 842]); p.drawText('Page number ' + (i + 1), { x: 60, y: 760, size: 24, font: f }); for (let j = 0; j < 40; j++) p.drawText('Line ' + j + ' lorem ipsum dolor sit amet consectetur', { x: 60, y: 720 - j * 16, size: 10, font: f }); }
  return Array.from(await doc.save());
});
fs.writeFileSync(SP + 'big.pdf', Buffer.from(bytes));
const t0 = Date.now();
await page.setInputFiles('#fileInput', SP + 'big.pdf');
await page.waitForSelector('.page-slot canvas');
await page.waitForFunction(() => { const q = window.__qalam; const pv = q.viewer.pageViews.get(q.state.pages[0].id); return pv && pv.rendered; });
console.log('300 pages: first page rendered in', Date.now() - t0, 'ms');
const rendered = await page.evaluate(() => [...window.__qalam.viewer.pageViews.values()].filter(p => p.rendered).length);
console.log('pages with a live canvas (virtualized):', rendered, 'of 300');
// jump to the end
await page.evaluate(() => document.getElementById('workspace').scrollTo(0, 1e7)); await page.waitForTimeout(1500);
console.log('page indicator at end:', await page.locator('#statusPage').textContent());
const t1 = Date.now();
const r = await page.evaluate(async () => { const r = await window.__qalam.exportPdf(); return r.bytes.length; });
console.log('export of 300 untouched pages:', Date.now() - t1, 'ms,', r, 'bytes');
console.log('errors', errs.slice(0, 5));
await browser.close(); server.close();
