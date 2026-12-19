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
await page.waitForTimeout(500);

// bad inputs first
fs.writeFileSync(SP + 'bad.pdf', 'not a pdf at all');
await page.setInputFiles('#fileInput', SP + 'bad.pdf');
await page.waitForTimeout(600);
console.log('toast for non-pdf:', await page.locator('.toast').allTextContents());
fs.writeFileSync(SP + 'bad2.pdf', '%PDF-1.4\ngarbage garbage\n');
await page.setInputFiles('#fileInput', SP + 'bad2.pdf');
await page.waitForTimeout(800);
console.log('dialog open:', await page.evaluate(() => document.getElementById('msgDialog').open), await page.locator('#msgTitle').textContent());
await page.click('#msgOk');

// build a page with /Rotate 90 whose text reads horizontally once rotated
const rotBytes = await page.evaluate(async () => {
  const doc = await PDFLib.PDFDocument.create();
  const font = await doc.embedFont(PDFLib.StandardFonts.Helvetica);
  const pg = doc.addPage([595, 842]);
  pg.setRotation(PDFLib.degrees(90));
  // display: x' = y_pdf-ish; draw rotated so it reads left-to-right on the rotated page
  pg.drawText('Landscape heading here', { x: 100, y: 100, size: 28, font, rotate: PDFLib.degrees(90) });
  pg.drawText('Second line of landscape text', { x: 140, y: 100, size: 14, font, rotate: PDFLib.degrees(90) });
  return Array.from(await doc.save());
});
fs.writeFileSync(SP + 'rot90.pdf', Buffer.from(rotBytes));
await page.setInputFiles('#fileInput', SP + 'rot90.pdf');
await page.waitForSelector('.page-slot canvas');
await page.waitForTimeout(1500);
const pt = (x, y) => page.evaluate(([x, y]) => {
  const q = window.__qalam; const pv = q.viewer.pageViews.get(q.state.pages[0].id);
  const r = pv.frame.getBoundingClientRect(); const z = q.viewer.zoom;
  return { x: r.left + x * z, y: r.top + y * z };
}, [x, y]);
await page.selectOption('#zoomSelect', 'fitp'); await page.waitForTimeout(500);
const info = await page.evaluate(() => { const q = window.__qalam; const p = q.state.pages[0]; const pv = q.viewer.pageViews.get(p.id); return { w: p.w, h: p.h, blocks: pv.blocks.map(b => ({ t: b.text.slice(0, 20), x: b.x, y: b.y, w: b.w, h: b.h })) }; });
console.log('rot page', info.w, info.h, JSON.stringify(info.blocks.slice(0, 2)));
// edit the first block on the natively rotated page
const b0 = info.blocks[0];
let p = await pt(b0.x + b0.w / 2, b0.y + b0.h / 2);
await page.mouse.dblclick(p.x, p.y);
await page.waitForTimeout(400);
await page.keyboard.press('Control+A'); await page.keyboard.type('Rotated edit');
await page.keyboard.press('Escape');
// add text with the text tool and then rotate the page 90 more via thumbnail
await page.click('[data-tool=text]');
p = await pt(300, 300);
await page.mouse.click(p.x, p.y); await page.keyboard.type('Added on rotated'); await page.keyboard.press('Escape');
await page.screenshot({ path: SP + 'e2e8-a.png' });
await page.click('.thumb:nth-child(1) button[aria-label="Rotate page right"]');
await page.waitForTimeout(600);
await page.selectOption('#zoomSelect', 'fitp'); await page.waitForTimeout(500);
await page.screenshot({ path: SP + 'e2e8-b.png' });
// draw a line on the doubly-rotated page, click near its start to select it and drag
await page.click('[data-tool=draw]');
const f = await page.evaluate(() => { const q = window.__qalam; const pv = q.viewer.pageViews.get(q.state.pages[0].id); const r = pv.frame.getBoundingClientRect(); return { l: r.left, t: r.top, w: r.width, h: r.height }; });
await page.mouse.move(f.l + 60, f.t + 60); await page.mouse.down(); await page.mouse.move(f.l + 160, f.t + 90); await page.mouse.move(f.l + 260, f.t + 60); await page.mouse.up();
const r = await page.evaluate(async () => { const r = await window.__qalam.exportPdf(); return { b: Array.from(r.bytes), cov: r.warnings.covered, rem: r.warnings.removed }; });
fs.writeFileSync(SP + 'e2e8-out.pdf', Buffer.from(r.b));
console.log('export covered', r.cov, 'removed', r.rem);
await page.screenshot({ path: SP + 'e2e8-c.png' });
await browser.close(); server.close();
