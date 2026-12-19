// Opens converted formats (docx, pptx, xlsx, csv, md), screenshots each, and checks export.
import { createRequire } from 'module';
const require = createRequire('/tmp/claude-1000/s/816967906895/scratchpad/deps/');
const { chromium } = require('playwright');
import { serve } from './server.mjs';
const SP = '/tmp/claude-1000/s/816967906895/scratchpad/';
const { server, port } = await serve();
const browser = await chromium.launch({ executablePath: '/home/dxgam/.cache/ms-playwright/chromium-1248/chrome-linux64/chrome', args: ['--no-sandbox'] });
const page = await browser.newPage({ viewport: { width: 1280, height: 900 } });
const errs = [], log = [];
page.on('console', m => { if (['error', 'warning'].includes(m.type())) errs.push(m.text()); });
page.on('pageerror', e => errs.push('pageerror ' + e.message));
const ok = (n, c, x = '') => log.push(`${c ? 'PASS' : 'FAIL'}  ${n} ${x}`);
await page.goto(`http://localhost:${port}/pdf/index.html`);
for (const f of ['en.docx', 'ar.docx', 'deck.pptx', 'book.xlsx', 't.md', 't.csv']) {
  await page.evaluate(() => { try { window.__qalam.releaseDocument && 0; } catch {} });
  await page.setInputFiles('#fileInput', SP + 'conv/' + f);
  await page.waitForTimeout(2500);
  const info = await page.evaluate(() => { const q = window.__qalam; return { pages: q.state.pages.length, objs: Object.values(q.state.objects).flat().length, name: q.state.name }; });
  ok(`${f} opens`, info.pages > 0 && info.objs > 0, JSON.stringify(info));
  await page.selectOption('#zoomSelect', 'fitp').catch(() => {}); await page.waitForTimeout(1200);
  await page.screenshot({ path: SP + `conv/shot-${f}.png` });
}
console.log(log.join('\n')); console.log('ERRS', errs.slice(0, 10));
await browser.close(); server.close();
