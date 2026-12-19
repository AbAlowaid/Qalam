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
await page.evaluate(() => window.__qalam.viewer.setZoomForTest);
const pt = (pi, x, y) => page.evaluate(([pi, x, y]) => {
  const q = window.__qalam; const pv = q.viewer.pageViews.get(q.state.pages[pi].id);
  const r = pv.frame.getBoundingClientRect(); const z = q.viewer.zoom;
  return { x: r.left + x * z, y: r.top + y * z };
}, [pi, x, y]);
const drag = async (a, b) => { const p = await pt(0, a[0], a[1]); const q = await pt(0, b[0], b[1]); await page.mouse.move(p.x, p.y); await page.mouse.down(); await page.mouse.move((p.x+q.x)/2, (p.y+q.y)/2); await page.mouse.move(q.x, q.y); await page.mouse.up(); await page.waitForTimeout(200); };
const count = () => page.evaluate(() => window.__qalam.state.objects[window.__qalam.state.pages[0].id].length);
const types = () => page.evaluate(() => window.__qalam.state.objects[window.__qalam.state.pages[0].id].map(o => o.type + ':' + (o.kind || o.mode || '')));

// fit whole page so everything is visible
await page.selectOption('#zoomSelect', 'fitp');
await page.waitForTimeout(500);

// highlight over the first paragraph
await page.click('[data-tool=markup]');
await drag([55, 135], [300, 160]);
// underline mode on the Important line
await page.click('button[aria-label="Underline"]');
await drag([55, 193], [250, 205]);
// shapes
await page.click('[data-tool=shape]');
await drag([60, 330], [200, 400]);               // rect
await page.click('[data-tool=shape]'); await page.click('button[aria-label="Ellipse"]');
await drag([230, 330], [330, 400]);              // ellipse
await page.click('[data-tool=shape]'); await page.click('button[aria-label="Arrow"]');
await drag([360, 400], [480, 340]);              // arrow
// a filled box over the word "Item" (the old Cover), and a check symbol (the old Marks)
await page.click('[data-tool=shape]'); await page.click('button[aria-label="Rectangle"]');
await drag([56, 222], [80, 234]);
await page.click('[data-tool=shape]'); await page.click('button[aria-label="Check"]');
let p = await pt(0, 100, 450); await page.mouse.click(p.x, p.y);
await page.waitForTimeout(200);
// image
await page.setInputFiles('#imageInput', 'tests/samples/test.png');
await page.waitForTimeout(500);
console.log('types', await types());
// move image by dragging
const img = await page.evaluate(() => { const o = window.__qalam.state.objects[window.__qalam.state.pages[0].id].find(o => o.type === 'image'); return { x: o.x, y: o.y, w: o.w, h: o.h }; });
console.log('img', img);
await page.screenshot({ path: SP + 'e2e4-a.png' });

// rotate page 2 via thumbnail button and delete page 3, then undo delete
await page.click('.thumb:nth-child(2) button[aria-label="Rotate page right"]');
await page.waitForTimeout(300);
await page.click('.thumb:nth-child(3) button[aria-label="Delete page"]');
await page.waitForTimeout(300);
console.log('pages after delete', await page.evaluate(() => window.__qalam.state.pages.length));
await page.click('#undoBtn');
await page.waitForTimeout(300);
console.log('pages after undo', await page.evaluate(() => window.__qalam.state.pages.length));
await page.click('#addBlankBtn');
await page.waitForTimeout(300);
console.log('pages after blank', await page.evaluate(() => window.__qalam.state.pages.length));

const r = await page.evaluate(async () => { const r = await window.__qalam.exportPdf(); return { b: Array.from(r.bytes), cov: r.warnings.covered, rem: r.warnings.removed, bad: [...r.warnings.badChars] }; });
console.log('export', r.b.length, 'covered', r.cov, 'removed', r.rem, r.bad);
fs.writeFileSync(SP + 'e2e4-out.pdf', Buffer.from(r.b));
await page.screenshot({ path: SP + 'e2e4-b.png' });
await browser.close(); server.close();
