// Checks for: Backspace on every object type, copy/paste/Ctrl+P, multi-select, Ctrl+A twice, global undo, background removal.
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
const ok = (n, c, x = "") => { log.push(`${c ? "PASS" : "FAIL"}  ${n} ${x}`); };
process.on("uncaughtException", e => { console.log(log.join("\n")); console.log("CRASH", e.message); process.exit(1); });
await page.goto(`http://localhost:${port}/pdf/index.html`);
await page.setInputFiles('#fileInput', 'tests/samples/sample1.pdf');
await page.waitForSelector('.page-slot canvas'); await page.waitForTimeout(1200);
await page.selectOption('#zoomSelect', 'fitp'); await page.waitForTimeout(800);

const count = (type) => page.evaluate(t => { const q = window.__qalam; return Object.values(q.state.objects).flat().filter(o => !t || o.type === t).length; }, type);
const pageBox = () => page.evaluate(() => { const q = window.__qalam; const pv = q.viewer.pageViews.get(q.state.pages[0].id); const r = pv.frame.getBoundingClientRect(); return { x: r.x, y: r.y, w: r.width, h: r.height }; });
const pt = async (fx, fy) => { const b = await pageBox(); return [b.x + b.w * fx, b.y + b.h * fy]; };

// ---- Backspace removes every kind of object, right after it is placed with the toolbar
await page.click('[data-tool=shape]');
let [x, y] = await pt(0.2, 0.55); await page.mouse.move(x, y); await page.mouse.down(); await page.mouse.move(x + 90, y + 60, { steps: 6 }); await page.mouse.up();
await page.waitForTimeout(150);
ok('shape drawn', (await count('shape')) === 1);
await page.keyboard.press('Backspace'); await page.waitForTimeout(100);
ok('Backspace deletes a just-drawn shape (focus on toolbar)', (await count('shape')) === 0);

await page.click('[data-tool=shape]'); await page.click('.seg button[aria-label="Check"]');
[x, y] = await pt(0.7, 0.6); await page.mouse.click(x, y); await page.waitForTimeout(150);
ok('mark placed', (await count('mark')) === 1);
await page.keyboard.press('Backspace'); await page.waitForTimeout(100);
ok('Backspace deletes a mark', (await count('mark')) === 0);
// click it again later: select by click then Delete
await page.click('[data-tool=shape]'); await page.click('.seg button[aria-label="Check"]'); await page.mouse.click(x, y); await page.waitForTimeout(100);
await page.click('[data-tool=select]'); await page.mouse.click(x + 8, y + 8); await page.keyboard.press('Delete'); await page.waitForTimeout(100);
ok('Delete deletes a selected mark (clicked)', (await count('mark')) === 0);

// picture
const png = await page.evaluate(async () => {
  const c = document.createElement('canvas'); c.width = 240; c.height = 160;
  const g = c.getContext('2d'); g.fillStyle = '#f4f1ea'; g.fillRect(0, 0, 240, 160);
  g.fillStyle = '#1f4e9c'; g.beginPath(); g.arc(120, 80, 50, 0, 7); g.fill();
  g.fillStyle = '#bf3b24'; g.fillRect(105, 65, 30, 30);
  const b = await new Promise(r => c.toBlob(r, 'image/png')); return Array.from(new Uint8Array(await b.arrayBuffer()));
});
fs.writeFileSync(SP + 'bgtest.png', Buffer.from(png));
await page.setInputFiles('#imageInput', SP + 'bgtest.png'); await page.waitForTimeout(500);
ok('image placed', (await count('image')) === 1);
ok('image options show "Remove background"', await page.locator('#contextbar button', { hasText: 'Remove background' }).isVisible());
const before = await page.evaluate(() => { const o = Object.values(window.__qalam.state.objects).flat().find(o => o.type === 'image'); return o.asset; });
await page.click('#contextbar button:has-text("Remove background")'); await page.waitForTimeout(900);
const after = await page.evaluate(async () => {
  const q = window.__qalam; const o = Object.values(q.state.objects).flat().find(o => o.type === 'image');
  const a = q.state.assets.get(o.asset); const bmp = await createImageBitmap(new Blob([a.bytes], { type: a.mime }));
  const c = document.createElement('canvas'); c.width = bmp.width; c.height = bmp.height; const g = c.getContext('2d', { willReadFrequently: true }); g.drawImage(bmp, 0, 0);
  const px = (x, y) => Array.from(g.getImageData(x, y, 1, 1).data);
  return { asset: o.asset, orig: o.origAsset, corner: px(3, 3), center: px(120, 80), mime: a.mime };
});
ok('background removal creates a new picture, keeps the original', after.asset !== before && after.orig === before);
ok('corner is transparent, circle stays opaque', after.corner[3] === 0 && after.center[3] === 255, JSON.stringify(after));
ok('Restore original button appears', await page.locator('#contextbar button', { hasText: 'Restore original' }).isVisible());
await page.keyboard.press('Control+z'); await page.waitForTimeout(150);
ok('Ctrl+Z undoes the background removal', (await page.evaluate(() => Object.values(window.__qalam.state.objects).flat().find(o => o.type === 'image').asset)) === before);
await page.keyboard.press('Control+y'); await page.waitForTimeout(150);
await page.click('#contextbar button:has-text("Restore original")'); await page.waitForTimeout(150);
ok('Restore original brings the picture back', (await page.evaluate(() => Object.values(window.__qalam.state.objects).flat().find(o => o.type === 'image').asset)) === before);
await page.keyboard.press('Backspace'); await page.waitForTimeout(100);
ok('Backspace deletes a picture', (await count('image')) === 0);

// typed signature
await page.click('[data-tool=sign]'); await page.click('#signDialog [role=tab]:nth-of-type(2)'); await page.waitForTimeout(200);
await page.fill('#signDialog input[type=text]', 'Ali'); await page.waitForTimeout(300);
await page.click('#signDialog button.primary'); await page.waitForTimeout(500);
ok('signature placed', (await count('signature')) === 1);
await page.keyboard.press('Backspace'); await page.waitForTimeout(100);
ok('Backspace deletes a signature', (await count('signature')) === 0);

// ---- text objects: copy, paste, Ctrl+P
const addText = async (fx, fy, text) => {
  await page.click('[data-tool=text]');
  const [tx, ty] = await pt(fx, fy); await page.mouse.click(tx, ty); await page.waitForTimeout(400);
  await page.keyboard.type(text); await page.keyboard.press('Escape'); await page.waitForTimeout(150);
};
await addText(0.15, 0.7, 'Alpha one');
await addText(0.15, 0.78, 'Beta two');
await addText(0.15, 0.86, 'Gamma three');
const nText = await count('text');
ok('three typed boxes exist', nText === 3, String(nText));
await page.click('[data-tool=select]');
let [ax, ay] = await pt(0.2, 0.7);
const objBox = async (i) => page.evaluate(i => { const q = window.__qalam; const o = Object.values(q.state.objects).flat().filter(o => o.type === 'text')[i]; const pv = q.viewer.pageViews.get(q.state.pages[0].id); const r = pv.objEls.get(o.id).getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; }, i);
let [ox, oy] = await objBox(0);
await page.mouse.click(ox, oy); await page.waitForTimeout(100);
await page.keyboard.press('Control+c'); await page.keyboard.press('Control+v'); await page.waitForTimeout(400);
ok('Ctrl+C then Ctrl+V duplicates the text', (await count('text')) === nText + 1, String(await count('text')));
await page.keyboard.press('Control+p'); await page.waitForTimeout(250);
ok('Ctrl+P duplicates the copied text again', (await count('text')) === nText + 2, String(await count('text')));
await page.keyboard.press('Control+z'); await page.keyboard.press('Control+z'); await page.waitForTimeout(150);
ok('two Ctrl+Z remove both duplicates', (await count('text')) === nText);

// ---- multi-select with Ctrl, then change them together
[ox, oy] = await objBox(0); const [bx, by] = await objBox(1);
await page.mouse.click(ox, oy);
await page.keyboard.down('Control'); await page.mouse.click(bx, by); await page.keyboard.up('Control'); await page.waitForTimeout(150);
ok('Ctrl+click adds to the selection', (await page.evaluate(() => window.__qalam.viewer.multi.length)) === 2);
ok('bar shows how many are selected', await page.locator('#contextbar .ctx-count').isVisible());
await page.click('#contextbar .swatch[aria-label="#1F4E9C"]'); await page.waitForTimeout(150);
const cols = await page.evaluate(() => Object.values(window.__qalam.state.objects).flat().filter(o => o.type === 'text').map(o => o.color));
ok('color applied to both selected boxes only', cols[0] === '#1F4E9C' && cols[1] === '#1F4E9C' && cols[2] !== '#1F4E9C', cols.join());
await page.fill('#contextbar .ctx-num', '31'); await page.keyboard.press('Enter'); await page.waitForTimeout(200);
const sizes = await page.evaluate(() => Object.values(window.__qalam.state.objects).flat().filter(o => o.type === 'text').map(o => o.size));
ok('size applied to both', sizes[0] === 31 && sizes[1] === 31 && sizes[2] !== 31, sizes.join());
await page.selectOption('#contextbar .font-select', 'cousine'); await page.waitForTimeout(250);
const fams = await page.evaluate(() => Object.values(window.__qalam.state.objects).flat().filter(o => o.type === 'text').map(o => o.family));
ok('font applied to both', fams[0] === 'cousine' && fams[1] === 'cousine' && fams[2] !== 'cousine', fams.join());
// Ctrl+Z straight after clicking a swatch (focus is on the toolbar)
await page.click('#contextbar .swatch[aria-label="#BF3B24"]'); await page.waitForTimeout(100);
await page.keyboard.press('Control+z'); await page.waitForTimeout(150);
const cols2 = await page.evaluate(() => Object.values(window.__qalam.state.objects).flat().filter(o => o.type === 'text').map(o => o.color));
ok('Ctrl+Z after a color click goes back one color', cols2[0] === '#1F4E9C' && cols2[1] === '#1F4E9C', cols2.join());
// group move
const before2 = await page.evaluate(() => Object.values(window.__qalam.state.objects).flat().filter(o => o.type === 'text').map(o => [o.x, o.y]));
[ox, oy] = await objBox(0);
await page.mouse.move(ox, oy); await page.mouse.down(); await page.mouse.move(ox + 60, oy + 20, { steps: 8 }); await page.mouse.up(); await page.waitForTimeout(200);
const after2 = await page.evaluate(() => Object.values(window.__qalam.state.objects).flat().filter(o => o.type === 'text').map(o => [o.x, o.y]));
const zz = await page.evaluate(() => window.__qalam.viewer.zoom);
ok('dragging one of the selection moves both', Math.abs(after2[0][0] - before2[0][0] - 60 / zz) < 8 && Math.abs(after2[1][0] - before2[1][0] - 60 / zz) < 8 && after2[2][0] === before2[2][0], JSON.stringify([before2, after2]));
// delete both
await page.keyboard.press('Delete'); await page.waitForTimeout(150);
ok('Delete removes the whole selection', (await count('text')) === 1);
await page.keyboard.press('Control+z'); await page.waitForTimeout(150);

// ---- paragraph popover
[ox, oy] = await objBox(2); await page.mouse.click(ox, oy); await page.waitForTimeout(150);
await page.click('#contextbar .para-btn'); await page.waitForTimeout(100);
ok('Paragraph popover opens', await page.locator('#paraPop').isVisible());
await page.click('#paraPop button[title="Align right"]'); await page.waitForTimeout(150);
ok('alignment set from the popover', (await page.evaluate(() => Object.values(window.__qalam.state.objects).flat().filter(o => o.type === 'text')[2].align)) === 'right');
await page.keyboard.press('Escape'); await page.waitForTimeout(100);
ok('Escape closes the popover', !(await page.locator('#paraPop').isVisible()));

// ---- Ctrl+A twice
await page.mouse.click(...(await pt(0.9, 0.97)));
await page.keyboard.press('Control+a'); await page.waitForTimeout(300);
const n1 = await page.evaluate(() => window.__qalam.viewer.multi.length);
ok('Ctrl+A selects all your text boxes', n1 === 3, String(n1));
await page.keyboard.press('Control+a'); await page.waitForTimeout(1500);
const n2 = await page.evaluate(() => ({ n: window.__qalam.viewer.multi.length, blocks: window.__qalam.viewer.multi.filter(m => m.block).length, pages: new Set(window.__qalam.viewer.multi.map(m => m.pageId)).size }));
ok('second Ctrl+A selects all text of the whole document', n2.n > n1 && n2.blocks > 10 && n2.pages === 3, JSON.stringify(n2));
// restyle the whole document's text at once
await page.click('#contextbar .swatch[aria-label="#1E7B4F"]'); await page.waitForTimeout(2500);
const rep = await page.evaluate(() => Object.values(window.__qalam.state.objects).flat().filter(o => o.type === 'text' && o.replaces).length);
ok('changing color of the whole document turned its text into editable pieces', rep > 10, String(rep));
const exp = await page.evaluate(async () => { const r = await window.__qalam.exportPdf(); return Array.from(r.bytes); });
fs.writeFileSync(SP + 'feat1.pdf', Buffer.from(exp));
ok('export still works', exp.length > 5000, String(exp.length));
ok('no console errors', errs.length === 0, JSON.stringify(errs.slice(0, 4)));
console.log(log.join('\n'));
await browser.close(); server.close();
