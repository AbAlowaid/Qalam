import { createRequire } from 'module';
const require = createRequire('/tmp/claude-1000/s/816967906895/scratchpad/deps/');
const { chromium } = require('playwright');
import { serve } from './server.mjs';
const SP = '/tmp/claude-1000/s/816967906895/scratchpad/';
const { server, port } = await serve();
const browser = await chromium.launch({ executablePath: '/home/dxgam/.cache/ms-playwright/chromium-1248/chrome-linux64/chrome', args: ['--no-sandbox'] });
const page = await browser.newPage({ viewport: { width: 1280, height: 900 } });
const errs = [];
page.on('pageerror', e => errs.push(e.message)); page.on('console', m => { if (m.type() === 'error') errs.push(m.text()); });
await page.goto(`http://localhost:${port}/pdf/index.html`);
const shot = async (file, pageIdx, name) => {
  await page.setInputFiles('#fileInput', SP + 'conv/' + file); await page.waitForTimeout(2500);
  await page.selectOption('#zoomSelect', 'fitp'); await page.waitForTimeout(600);
  await page.evaluate(i => { const q = window.__qalam; q.viewer.pageViews.get(q.state.pages[i].id).frame.scrollIntoView(); }, pageIdx);
  await page.waitForTimeout(900);
  await page.screenshot({ path: SP + `conv/${name}.png` });
};
await shot('book.xlsx', 0, 'x1'); await shot('book.xlsx', 1, 'x2'); await shot('deck.pptx', 2, 'p3'); await shot('deck.pptx', 1, 'p2'); await shot('t.md', 0, 'md'); await shot('t.csv', 0, 'csv');
// export of a converted doc
await page.setInputFiles('#fileInput', SP + 'conv/en.docx'); await page.waitForTimeout(2500);
const dl = page.waitForEvent('download');
await page.click('#downloadBtn');
const d = await dl; await d.saveAs(SP + 'conv/en-out.pdf');
console.log('ERRS', errs.slice(0, 5));
await browser.close(); server.close();
