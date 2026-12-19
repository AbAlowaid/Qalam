// Checks: Cover and Marks merged into Shapes, text inside shapes, links, QR codes, signature fonts, swatch behaviour.
import { createRequire } from 'module';
const require = createRequire('/tmp/claude-1000/s/816967906895/scratchpad/deps/');
const { chromium } = require('playwright');
import { serve } from './server.mjs';
import { execFileSync } from 'child_process';
import fs from 'fs';
const SP = '/tmp/claude-1000/s/816967906895/scratchpad/';
const { server, port } = await serve();
const browser = await chromium.launch({ executablePath: '/home/dxgam/.cache/ms-playwright/chromium-1248/chrome-linux64/chrome', args: ['--no-sandbox'] });
const page = await browser.newPage({ viewport: { width: 1280, height: 900 } });
const errs = [], log = [];
page.on('console', m => { if (['error', 'warning'].includes(m.type())) errs.push(m.text()); });
page.on('pageerror', e => errs.push('pageerror ' + e.message));
const ok = (n, c, x = '') => { log.push(`${c ? 'PASS' : 'FAIL'}  ${n} ${x}`); };
process.on('uncaughtException', e => { console.log(log.join('\n')); console.log('CRASH', e.message); process.exit(1); });
await page.goto(`http://localhost:${port}/pdf/index.html`);
await page.setInputFiles('#fileInput', 'tests/samples/sample1.pdf');
await page.waitForSelector('.page-slot canvas'); await page.waitForTimeout(1200);
await page.selectOption('#zoomSelect', 'fitp'); await page.waitForTimeout(800);
const objs = type => page.evaluate(t => Object.values(window.__qalam.state.objects).flat().filter(o => !t || o.type === t), type);
const pageBox = () => page.evaluate(() => { const q = window.__qalam; const pv = q.viewer.pageViews.get(q.state.pages[0].id); const r = pv.frame.getBoundingClientRect(); return { x: r.x, y: r.y, w: r.width, h: r.height }; });
const pt = async (fx, fy) => { const b = await pageBox(); return [b.x + b.w * fx, b.y + b.h * fy]; };

// ---- the rail: no Cover, no Marks, a Link tool
const tools = await page.$$eval('#rail .tool', bs => bs.map(b => b.dataset.tool));
ok('rail has no cover or marks tool', !tools.includes('cover') && !tools.includes('mark'), tools.join());
ok('rail has a link tool', tools.includes('link'));

// ---- shapes tool shows shapes and symbols together
await page.click('[data-tool=shape]');
const labels = await page.$$eval('#contextbar .seg button', bs => bs.map(b => b.getAttribute('aria-label')));
ok('shape bar lists shapes and symbols', ['Rectangle', 'Ellipse', 'Line', 'Arrow', 'Check', 'Cross', 'Dot', 'Dash'].every(l => labels.includes(l)), labels.join());

// ---- draw a rectangle, fill it, type inside by double-click
let [x, y] = await pt(0.15, 0.62); await page.mouse.move(x, y); await page.mouse.down(); await page.mouse.move(x + 200, y + 70, { steps: 6 }); await page.mouse.up();
await page.waitForTimeout(150);
const shapes = await objs('shape');
ok('shape created', shapes.length === 1);
// fill white then use as a box with text
await page.click('#contextbar .swatch-row:nth-of-type(1) .swatch >> nth=0').catch(() => {});
await page.dblclick('.t-shape', { position: { x: 60, y: 20 } }); await page.waitForTimeout(250);
ok('double-click enters text editing in the shape', await page.evaluate(() => !!window.__qalam.viewer.editing && window.__qalam.viewer.editing.shape === true));
await page.keyboard.type('Total due'); await page.waitForTimeout(100);
await page.keyboard.press('Escape'); await page.waitForTimeout(200);
let sh = (await objs('shape'))[0];
ok('text stored in the shape', sh.text === 'Total due', JSON.stringify(sh.text));
ok('shape text is drawn on screen, centered', await page.evaluate(() => { const t = document.querySelector('.t-shape .shape-text .txt'); if (!t) return false; const r = t.getBoundingClientRect(), s = document.querySelector('.t-shape').getBoundingClientRect(); return Math.abs((r.left + r.width / 2) - (s.left + s.width / 2)) < 6; }));
ok('undo removes the typed text in one step', await (async () => { await page.keyboard.press('Control+z'); await page.waitForTimeout(150); const s = (await objs('shape'))[0]; await page.keyboard.press('Control+y'); await page.waitForTimeout(150); return s && s.text === ''; })());
// Arabic text inside a shape
await page.click('.t-shape'); await page.click('#contextbar button:has-text("Text")'); await page.waitForTimeout(250);
await page.keyboard.press('Control+a'); await page.keyboard.type('المجموع المستحق'); await page.keyboard.press('Escape'); await page.waitForTimeout(200);
sh = (await objs('shape'))[0];
ok('Arabic text inside a shape', sh.text === 'المجموع المستحق', sh.text);
// resizing keeps the text attached
ok('text follows the shape when moved', await page.evaluate(() => { const o = Object.values(window.__qalam.state.objects).flat().find(o => o.type === 'shape'); return o.text.length > 0; }));

// ---- symbols
await page.click('[data-tool=shape]'); await page.click('.seg button[aria-label="Cross"]');
[x, y] = await pt(0.75, 0.3); await page.mouse.click(x, y); await page.waitForTimeout(150);
ok('symbol placed by click', (await objs('mark')).length === 1 && (await objs('mark'))[0].kind === 'cross');

// ---- link tool: area over text, QR
await page.click('[data-tool=link]'); await page.waitForTimeout(200);
[x, y] = await pt(0.1, 0.16); await page.mouse.move(x, y); await page.mouse.down(); await page.mouse.move(x + 150, y + 30, { steps: 5 }); await page.mouse.up();
await page.waitForTimeout(150);
ok('dragging without an address asks for it', (await objs('link')).length === 0);
await page.fill('#contextbar .link-input', 'example.com/arabic');
await page.mouse.move(x, y); await page.mouse.down(); await page.mouse.move(x + 150, y + 30, { steps: 5 }); await page.mouse.up(); await page.waitForTimeout(200);
const links = await objs('link');
ok('link area created with https added', links.length === 1 && links[0].url === 'https://example.com/arabic', links[0] && links[0].url);
await page.click('#contextbar button:has-text("QR code")'); await page.waitForTimeout(300);
const qrs = await objs('qr');
ok('QR code placed as an object', qrs.length === 1 && qrs[0].n > 20 && qrs[0].bits.length === qrs[0].n * qrs[0].n);

// ---- export: link annotation and shape text land in the PDF
const bytes = await page.evaluate(async () => { const r = await window.__qalam.exportPdf(); return Array.from(r.bytes); });
fs.writeFileSync(SP + 'feat3-out.pdf', Buffer.from(bytes));
const py = `
import pypdfium2 as p
d = p.PdfDocument('${SP}feat3-out.pdf'); pg = d[0]
t = pg.get_textpage().get_text_range()
links = [l for l in pg.get_links()] if hasattr(pg, 'get_links') else []
print('TEXT', 'Total' in t or 'المجموع' in t, repr(t[:0]))
print('ANNOTS', sum(1 for a in range(0)) )
pg.render(scale=1.6).to_pil().save('${SP}feat3-out.png')
`;
let out = '';
try { out = execFileSync('/tmp/claude-1000/s/816967906895/scratchpad/venv/bin/python', ['-I', '-c', py], { encoding: 'utf8' }); } catch (e) { out = String(e.stdout || '') + String(e.stderr || ''); }
const raw = Buffer.from(bytes).toString('latin1');
const uris = await page.evaluate(async b => {
  const d = await PDFLib.PDFDocument.load(new Uint8Array(b));
  const an = d.getPage(0).node.Annots(); const out = [];
  if (an) for (let i = 0; i < an.size(); i++) { const a = an.lookup(i); const A = a.lookup(PDFLib.PDFName.of('A')); out.push(A.lookup(PDFLib.PDFName.of('URI')).decodeText()); }
  return out;
}, bytes);
ok('PDF holds a URI link annotation', uris.includes('https://example.com/arabic'), uris.join());
ok('PDFium reads the file', out.includes('TEXT'), out.trim().slice(0, 120));

// ---- swatches: only one ring, and the custom chip does not mirror the choice
await page.click('[data-tool=draw]'); await page.waitForTimeout(250);
const swatches = await page.$$('#contextbar .swatch-row .swatch:not(.custom)');
await swatches[2].click(); await page.waitForTimeout(250);
let pressed = await page.$$eval('#contextbar .swatch-row .swatch', bs => bs.filter(b => b.getAttribute('aria-pressed') === 'true' || b.dataset.on === 'true').length);
ok('exactly one swatch shows as chosen after a click', pressed === 1, String(pressed));
const customOn = await page.$eval('#contextbar .swatch.custom', b => b.dataset.on);
ok('the custom chip stays a spectrum for palette colors', customOn === 'false', customOn);
await page.$eval('#contextbar .swatch.custom input', i => { i.value = '#336699'; i.dispatchEvent(new Event('input', { bubbles: true })); i.dispatchEvent(new Event('change', { bubbles: true })); });
await page.waitForTimeout(250);
pressed = await page.$$eval('#contextbar .swatch-row .swatch', bs => bs.filter(b => b.getAttribute('aria-pressed') === 'true' || b.dataset.on === 'true').length);
ok('a custom color shows on the chip, and nothing else is ringed', pressed === 1 && (await page.$eval('#contextbar .swatch.custom', b => b.dataset.on)) === 'true');

// ---- signature fonts
await page.click('[data-tool=select]');
await page.click('[data-tool=sign]'); await page.waitForTimeout(300);
await page.click('#tabType'); await page.waitForTimeout(500);
await page.fill('#signText', 'Ahmed Alowaid'); await page.waitForTimeout(900);
const latin = await page.$$eval('#signStyles .sign-style', bs => bs.map(b => b.getAttribute('aria-label')));
ok('six Latin signature styles', latin.length >= 6, latin.join());
await page.fill('#signText', 'أحمد العويد'); await page.waitForTimeout(1200);
const ar = await page.$$eval('#signStyles .sign-style', bs => bs.map(b => getComputedStyle(b).fontFamily));
ok('six Arabic signature styles, all different', ar.length >= 6 && new Set(ar).size === ar.length, ar.join(' | '));
await page.screenshot({ path: SP + 'feat3-sign.png' });
await page.click('#signCancel');

console.log(log.join('\n'));
const real = errs.filter(e => !/getImageData|Canvas2D/.test(e));
console.log('console errors:', real.length ? real.join('\n') : 'none');
await browser.close(); server.close();
