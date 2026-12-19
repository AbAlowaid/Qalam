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
const pt = (x, y) => page.evaluate(([x, y]) => {
  const q = window.__qalam; const pv = q.viewer.pageViews.get(q.state.pages[0].id);
  const r = pv.frame.getBoundingClientRect(); const z = q.viewer.zoom;
  return { x: r.left + x * z, y: r.top + y * z };
}, [x, y]);
const objs = () => page.evaluate(() => window.__qalam.state.objects[window.__qalam.state.pages[0].id].map(o => o.type + ':' + (o.text || '').slice(0, 25)));
const blocks = await page.evaluate(() => { const q = window.__qalam; return q.viewer.pageViews.get(q.state.pages[0].id).blocks.map(b => ({ t: b.text.slice(0, 20), x: b.x, y: b.y, w: b.w, h: b.h })); });

// 1. edit the first paragraph: type at end
const para = blocks[1];
let p = await pt(para.x + 30, para.y + 6);
await page.mouse.dblclick(p.x, p.y);
await page.waitForTimeout(400);
await page.keyboard.press('Control+End');
await page.keyboard.type(' EXTRA WORDS appended here to wrap further.');
await page.keyboard.press('Escape');
await page.waitForTimeout(300);
console.log('after edit', await objs());
// selection survives Escape
console.log('selected after esc', await page.evaluate(() => !!window.__qalam.viewer.sel));
await page.screenshot({ path: SP + 'e2e7-a.png' });
// 2. undo / redo
await page.keyboard.press('Control+z'); await page.waitForTimeout(300);
console.log('after undo', await objs());
await page.keyboard.press('Control+y'); await page.waitForTimeout(300);
console.log('after redo', await objs());

// 3. delete native text (Item cell) by select + Delete
const item = blocks.find(b => b.t.startsWith('Item'));
p = await pt(item.x + 5, item.y + 5);
await page.mouse.click(p.x, p.y);
await page.keyboard.press('Delete');
await page.waitForTimeout(400);
console.log('after delete', await objs());

// 4. ctrl wheel zoom
const z0 = await page.evaluate(() => window.__qalam.viewer.zoom);
await page.mouse.move(640, 400);
await page.keyboard.down('Control'); await page.mouse.wheel(0, -300); await page.keyboard.up('Control');
await page.waitForTimeout(400);
console.log('zoom', z0.toFixed(2), '->', (await page.evaluate(() => window.__qalam.viewer.zoom)).toFixed(2));

const r = await page.evaluate(async () => { const r = await window.__qalam.exportPdf(); return { b: Array.from(r.bytes), cov: r.warnings.covered, rem: r.warnings.removed }; });
fs.writeFileSync(SP + 'e2e7-out.pdf', Buffer.from(r.b));
console.log('export covered', r.cov, 'removed', r.rem);
await browser.close(); server.close();
