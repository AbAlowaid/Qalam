// Custom fonts, unreadable text protection, group restyle of native Arabic text, mobile multi-select.
import { createRequire } from 'module';
const require = createRequire('/tmp/claude-1000/s/816967906895/scratchpad/deps/');
const { chromium } = require('playwright');
import { serve } from './server.mjs';
import fs from 'fs';
const SP = '/tmp/claude-1000/s/816967906895/scratchpad/';
const { server, port } = await serve();
const browser = await chromium.launch({ executablePath: '/home/dxgam/.cache/ms-playwright/chromium-1248/chrome-linux64/chrome', args: ['--no-sandbox'] });
const page = await browser.newPage({ viewport: { width: 1280, height: 900 } });
const errs = [], log = [];
page.on('console', m => { if (['error', 'warning'].includes(m.type())) errs.push(m.text()); });
page.on('pageerror', e => errs.push('pageerror ' + e.message));
const ok = (n, c, x = '') => log.push(`${c ? 'PASS' : 'FAIL'}  ${n} ${x}`);
process.on('uncaughtException', e => { console.log(log.join('\n')); console.log('CRASH', e.message); process.exit(1); });
await page.goto(`http://localhost:${port}/pdf/index.html`);
await page.setInputFiles('#fileInput', 'tests/samples/sample1.pdf');
await page.waitForSelector('.page-slot canvas'); await page.waitForTimeout(1200);
await page.selectOption('#zoomSelect', 'fitp'); await page.waitForTimeout(800);
await page.evaluate(() => document.getElementById('workspace').scrollTo(0, 1e5)); await page.waitForTimeout(300);
await page.evaluate(() => window.__qalam.viewer.currentPage); 
// go to page 2 (Arabic)
await page.click('.thumb:nth-child(2) .thumb-btn'); await page.waitForTimeout(900);
const pv2 = () => page.evaluate(() => { const q = window.__qalam; const pv = q.viewer.pageViews.get(q.state.pages[1].id); const r = pv.frame.getBoundingClientRect(); return { x: r.x, y: r.y, w: r.width, h: r.height, s: r.width / q.state.pages[1].w }; });
const blocks = await page.evaluate(async () => { const q = window.__qalam; const pv = q.viewer.pageViews.get(q.state.pages[1].id); await new Promise(r => setTimeout(r, 400)); return (pv.blocks || []).map(b => ({ t: b.text, c: !!b.corrupt, x: b.x, y: b.y, w: b.w, h: b.h, dir: b.dir, fam: b.fontMatch.family })); });
console.log(JSON.stringify(blocks.map(b => [b.t.slice(0, 40), b.c, b.dir, b.fam])));
ok('the line whose letters are not stored is flagged unreadable', blocks.some(b => b.c));
ok('readable Arabic blocks are found', blocks.filter(b => !b.c && b.dir === 'rtl').length >= 3);
// click the unreadable block: notice instead of controls
const bad = blocks.find(b => b.c); const g = await pv2();
await page.mouse.click(g.x + (bad.x + bad.w / 2) * g.s, g.y + (bad.y + bad.h / 2) * g.s); await page.waitForTimeout(250);
ok('unreadable text shows a notice, no font controls', await page.locator('#contextbar .ctx-hint').isVisible() && (await page.locator('#contextbar .font-select').count()) === 0);
// Ctrl+A twice then restyle: unreadable block is left alone
await page.mouse.click(g.x + g.w * 0.5, g.y + g.h * 0.9);
await page.keyboard.press('Control+a'); await page.waitForTimeout(300); await page.keyboard.press('Control+a'); await page.waitForTimeout(1500);
const sel = await page.evaluate(() => window.__qalam.viewer.multi.filter(m => m.block).map(m => m.block.corrupt));
ok('Ctrl+A twice skips unreadable text', sel.length > 5 && sel.every(c => !c), String(sel.length));
await page.selectOption('#contextbar .font-select', 'notosansar'); await page.waitForTimeout(2500);
const fam = await page.evaluate(() => Object.values(window.__qalam.state.objects).flat().filter(o => o.replaces).map(o => [o.family, o.dir, o.text.slice(0, 20)]));
ok('font changed for the whole document text', fam.length > 10 && fam.every(f => f[0] === 'notosansar'), String(fam.length));
const exp = await page.evaluate(async () => Array.from((await window.__qalam.exportPdf()).bytes));
fs.writeFileSync(SP + 'feat2.pdf', Buffer.from(exp));

// ---- add a font from a file
await page.keyboard.press('Control+z'); await page.waitForTimeout(300);
await page.click('[data-tool=text]');
await page.mouse.click(g.x + g.w * 0.3, g.y + g.h * 0.5); await page.waitForTimeout(500);
await page.keyboard.type('مرحبا Hello'); await page.keyboard.press('Escape'); await page.waitForTimeout(300);
const [fc] = await Promise.all([page.waitForEvent('filechooser'), page.selectOption('#contextbar .font-select', '__add')]);
await fc.setFiles(['fonts/harmattan-400.ttf', 'fonts/harmattan-700.ttf']);
await page.waitForTimeout(1200);
const cf = await page.evaluate(() => { const o = Object.values(window.__qalam.state.objects).flat().filter(o => o.type === 'text' && !o.replaces).pop(); return o.family; });
ok('added font is applied to the selected text', /^u\d+$/.test(cf), cf);
ok('added font appears under "Your fonts"', (await page.locator('#contextbar .font-select optgroup[label="Your fonts"] option').count()) >= 2);
const exp2 = await page.evaluate(async () => Array.from((await window.__qalam.exportPdf()).bytes));
fs.writeFileSync(SP + 'feat2b.pdf', Buffer.from(exp2));
ok('export with an added font works', exp2.length > 5000);
ok('no console errors', errs.length === 0, JSON.stringify(errs.slice(0, 3)));
console.log(log.join('\n'));
await browser.close(); server.close();
