import { createRequire } from 'module';
const require = createRequire('/tmp/claude-1000/s/816967906895/scratchpad/deps/');
const { chromium } = require('playwright');
import { serve } from './server.mjs';
import fs from 'fs';
const SP = '/tmp/claude-1000/s/816967906895/scratchpad/';
const { server, port } = await serve();
const browser = await chromium.launch({ executablePath: '/home/dxgam/.cache/ms-playwright/chromium-1248/chrome-linux64/chrome', args: ['--no-sandbox'] });
const page = await browser.newPage({ viewport: { width: 1280, height: 900 } });
page.on('console', m => { if (m.type() !== 'log') console.log('[console.' + m.type() + ']', m.text()); });
page.on('pageerror', e => console.log('[pageerror]', e.message, e.stack?.split('\n').slice(0,3).join(' | ')));
await page.goto(`http://localhost:${port}/pdf/index.html`);
await page.setInputFiles('#fileInput', 'tests/samples/sample1.pdf');
await page.waitForSelector('.page-slot canvas');
await page.waitForTimeout(1200);

const pt = (pi, x, y) => page.evaluate(([pi, x, y]) => {
  const q = window.__qalam; const pv = q.viewer.pageViews.get(q.state.pages[pi].id);
  const r = pv.frame.getBoundingClientRect(); const z = q.viewer.zoom;
  return { x: r.left + x * z, y: r.top + y * z };
}, [pi, x, y]);
const getBlocks = (pi) => page.evaluate(async (pi) => {
  const q = window.__qalam; const pv = q.viewer.pageViews.get(q.state.pages[pi].id);
  pv.slot.scrollIntoView();
  for (let i = 0; i < 80 && !pv.blocks; i++) await new Promise(r => setTimeout(r, 100));
  return (pv.blocks||[]).map(b => ({ text: b.text.slice(0, 30), x: b.x, y: b.y, w: b.w, h: b.h, dir: b.dir, align: b.align, font: b.originalFont, match: b.fontMatch.family }));
}, pi);

// go to page 2
await page.evaluate(() => { const q = window.__qalam; q.viewer.pageViews.get(q.state.pages[1].id).slot.scrollIntoView(); });
await page.waitForTimeout(800);
const b2 = await getBlocks(1);
console.log(JSON.stringify(b2, null, 0));
// edit the Arabic paragraph (second block): double click and append Arabic
const para = b2[1];
let p = await pt(1, para.x + para.w / 2, para.y + 8);
await page.mouse.dblclick(p.x, p.y);
await page.waitForTimeout(500);
await page.keyboard.press('Control+End');
await page.keyboard.insertText(' وهذه جملة جديدة مضافة إلى الفقرة الأصلية');
await page.waitForTimeout(300);
await page.screenshot({ path: SP + 'e2e3-ar-edit.png' });
await page.keyboard.press('Escape');
await page.waitForTimeout(300);

// page 3: edit the title on the gradient
await page.evaluate(() => { const q = window.__qalam; q.viewer.pageViews.get(q.state.pages[2].id).slot.scrollIntoView(); });
await page.waitForTimeout(900);
const b3 = await getBlocks(2);
console.log(JSON.stringify(b3));
p = await pt(2, b3[0].x + 10, b3[0].y + b3[0].h / 2);
await page.mouse.dblclick(p.x, p.y);
await page.waitForTimeout(400);
await page.keyboard.press('Control+A');
await page.keyboard.type('Edited over gradient');
await page.keyboard.press('Escape');
await page.waitForTimeout(300);
await page.screenshot({ path: SP + 'e2e3-grad.png' });

const r = await page.evaluate(async () => { const r = await window.__qalam.exportPdf(); return { b: Array.from(r.bytes), cov: r.warnings.covered, rem: r.warnings.removed, bad: [...r.warnings.badChars] }; });
console.log('covered', r.cov, 'removed', r.rem, 'bad', r.bad);
fs.writeFileSync(SP + 'e2e3-out.pdf', Buffer.from(r.b));
await browser.close(); server.close();
