// Every bundled family, Arabic and English, regular / bold / italic: on screen and exported (render via PDFium afterwards).
import { createRequire } from 'module';
const require = createRequire('/tmp/claude-1000/s/816967906895/scratchpad/deps/');
const { chromium } = require('playwright');
import { serve } from './server.mjs';
import fs from 'fs';
const SP = '/tmp/claude-1000/s/816967906895/scratchpad/';
const { server, port } = await serve();
const browser = await chromium.launch({ executablePath: '/home/dxgam/.cache/ms-playwright/chromium-1248/chrome-linux64/chrome', args: ['--no-sandbox'] });
const page = await browser.newPage({ viewport: { width: 1280, height: 900 } });
const errs = [];
page.on('console', m => { if (['error', 'warning'].includes(m.type())) errs.push(m.text()); });
page.on('pageerror', e => errs.push('pageerror ' + e.message));
await page.goto(`http://localhost:${port}/pdf/index.html`);
await page.evaluate(() => window.__qalam.newBlank());
await page.waitForSelector('.page-slot canvas'); await page.waitForTimeout(600);
const res = await page.evaluate(async () => {
  const q = window.__qalam; const pid = q.state.pages[0].id;
  const fams = ['arimo','lato','tinos','ptserif','cousine','plexar','notosansar','cairo','tajawal','almarai','harmattan','kufi','naskh','amiri','lateef','scheherazade'];
  const list = q.state.objects[pid] || (q.state.objects[pid] = []);
  let y = 20; const rows = [];
  for (const f of fams) {
    for (const [b, i] of [[false, false], [true, false], [false, true], [true, true]]) {
      const ar = ['plexar','notosansar','cairo','tajawal','almarai','harmattan','kufi','naskh','amiri','lateef','scheherazade'].includes(f);
      const text = ar ? 'بِسْمِ اللَّهِ الرَّحْمَنِ ٢٠٢٦ Warraq' : 'Hamburgefonstiv 0123 fi ffl';
      list.push(q.makeText({ x: 20 + (b ? 280 : 0) + (i ? 0 : 0), y, family: f, bold: b, italic: i, size: 12, text, dir: ar ? 'rtl' : 'ltr', autoWidth: true }));
      rows.push([f, b, i]);
      if (i) y += 16;
    }
  }
  q.commit({ all: true });
  return rows.length;
});
await page.waitForTimeout(1500);
const r = await page.evaluate(async () => { const x = await window.__qalam.exportPdf(); return { bytes: Array.from(x.bytes), warn: x.warnings && [...(x.warnings.badChars || [])] }; });
fs.writeFileSync(SP + 'fonts1.pdf', Buffer.from(r.bytes));
console.log('objects', res, 'bytes', r.bytes.length, 'unsupported chars', JSON.stringify(r.warn), 'errors', errs.slice(0, 3));
await page.screenshot({ path: SP + 'fonts1_screen.png' });
await browser.close(); server.close();
