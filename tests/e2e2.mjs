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
await page.waitForTimeout(1500);

const pt = (pi, x, y) => page.evaluate(([pi, x, y]) => {
  const q = window.__qalam; const pv = q.viewer.pageViews.get(q.state.pages[pi].id);
  const r = pv.frame.getBoundingClientRect(); const z = q.viewer.zoom;
  return { x: r.left + x * z, y: r.top + y * z };
}, [pi, x, y]);
const blocks = await page.evaluate(async () => {
  const q = window.__qalam; const pv = q.viewer.pageViews.get(q.state.pages[0].id);
  for (let i = 0; i < 50 && !pv.blocks; i++) await new Promise(r => setTimeout(r, 100));
  return pv.blocks.map(b => ({ text: b.text.slice(0, 40), x: b.x, y: b.y, w: b.w, h: b.h, size: b.size, font: b.originalFont, match: b.fontMatch.family + (b.fontMatch.bold ? ' b' : '') }));
});
console.log(blocks);

// 1. edit the title by double click
const title = blocks[0];
let p = await pt(0, title.x + title.w / 2, title.y + title.h / 2);
await page.mouse.dblclick(p.x, p.y);
await page.waitForTimeout(400);
console.log('editing', await page.evaluate(() => !!window.__qalam.viewer.editing));
await page.keyboard.press('Control+A');
await page.keyboard.type('Annual Report 2026');
await page.waitForTimeout(200);
await page.screenshot({ path: SP + 'e2e-edit1.png' });
await page.keyboard.press('Escape');
await page.waitForTimeout(300);
await page.screenshot({ path: SP + 'e2e-edit2.png' });

// 2. edit the red 'Important' line (single-line block): append text
const imp = blocks.find(b => b.text.startsWith('Important'));
p = await pt(0, imp.x + 20, imp.y + imp.h / 2);
await page.keyboard.press('t');
await page.mouse.click(p.x, p.y);
await page.waitForTimeout(400);
await page.keyboard.press('Control+End');
await page.keyboard.type(' Thank you شكرا');
await page.keyboard.press('Escape');
await page.waitForTimeout(300);

// 3. add new text below the table
const tbl = blocks.find(b => b.text.startsWith('Widgets')) || blocks[3];
p = await pt(0, tbl.x, tbl.y + tbl.h + 60);
await page.keyboard.press('t');
await page.mouse.click(p.x, p.y);
await page.waitForTimeout(300);
await page.keyboard.type('Added line aligned');
await page.keyboard.press('Escape');
await page.waitForTimeout(300);

// 4. draw
await page.click('[data-tool=draw]');
p = await pt(0, 350, 650);
await page.mouse.move(p.x, p.y); await page.mouse.down();
for (let i = 1; i <= 20; i++) await page.mouse.move(p.x + i * 8, p.y + Math.sin(i / 2) * 20);
await page.mouse.up();
await page.waitForTimeout(300);
await page.screenshot({ path: SP + 'e2e-edit3.png' });

const objs = await page.evaluate(() => JSON.stringify(window.__qalam.state.objects[window.__qalam.state.pages[0].id].map(o => ({ type: o.type, text: o.text, family: o.family, size: o.size, color: o.color, x: Math.round(o.x), y: Math.round(o.y), rep: !!o.replaces, bg: o.replaces?.bg }))));
console.log(objs);

// export
const bytes = await page.evaluate(async () => { const r = await window.__qalam.exportPdf(); return { b: Array.from(r.bytes), w: [...r.warnings.badChars], cov: r.warnings.covered, rem: r.warnings.removed }; });
console.log('export', bytes.b.length, 'bad', bytes.w, 'covered', bytes.cov, 'removed', bytes.rem);
fs.writeFileSync(SP + 'e2e-out.pdf', Buffer.from(bytes.b));
await browser.close(); server.close();
