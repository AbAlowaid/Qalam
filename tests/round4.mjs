// Round 4: shift pan, signature dialog, right-click menu, page numbers drag, crop, download options, tabs.
import { createRequire } from 'module';
const require = createRequire('/tmp/claude-1000/s/816967906895/scratchpad/deps/');
const { chromium } = require('playwright');
import { serve } from './server.mjs';
import fs from 'fs';
const SP = '/tmp/claude-1000/s/816967906895/scratchpad/';
const { port } = await serve();
const browser = await chromium.launch({ executablePath: '/home/dxgam/.cache/ms-playwright/chromium-1248/chrome-linux64/chrome', args: ['--no-sandbox'] });
const ctx = await browser.newContext({ viewport: { width: 1360, height: 880 }, acceptDownloads: true });
const page = await ctx.newPage();
const errors = [], log = [];
page.on('console', m => { if (m.type() === 'error' || m.type() === 'warning') errors.push(m.type() + ': ' + m.text()); });
page.on('pageerror', e => errors.push('pageerror: ' + e.message));
const ok = (name, cond, extra = '') => log.push(`${cond ? 'PASS' : 'FAIL'}  ${name} ${extra}`);
const Q = fn => page.evaluate(fn);
process.on('uncaughtException', e => { console.log(log.join('\n')); console.log('CRASH', e.message); console.log(errors); process.exit(1); });
await page.goto(`http://localhost:${port}/pdf/index.html`);
await page.waitForTimeout(500);
await page.setInputFiles('#fileInput', 'tests/samples/sample1.pdf');
await page.waitForSelector('.page-slot canvas.ready'); await page.waitForTimeout(1200);
await page.evaluate(() => window.__qalam.fitWidth()); await page.waitForTimeout(400);

// ---- Shift pans even over text; Space does not
const ws = () => page.evaluate(() => { const w = document.getElementById('workspace'); return { x: w.scrollLeft, y: w.scrollTop }; });
const textPt = await page.evaluate(() => { const pv = [...window.__qalam.viewer.pageViews.values()][0]; const r = pv.frame.getBoundingClientRect(); const z = window.__qalam.viewer.zoom; const b = pv.blocks && pv.blocks.find(b => /quick brown/.test(b.text || '')); return b ? { x: r.left + (b.x + b.w / 2) * z, y: r.top + (b.y + b.h / 2) * z } : null; });
ok('found a text block under the pointer', !!textPt);
let s0 = await ws();
await page.keyboard.down('Shift');
await page.mouse.move(textPt.x, textPt.y); await page.mouse.down(); await page.mouse.move(textPt.x, textPt.y - 120, { steps: 6 }); await page.mouse.up();
await page.keyboard.up('Shift');
let s1 = await ws();
ok('Shift + drag over text pans the page', s1.y > s0.y + 60, `(${s0.y} -> ${s1.y})`);
ok('and nothing got selected or moved', (await Q(() => window.__qalam.viewer.sel === null && Object.values(window.__qalam.state.objects).flat().length === 0)));
await page.waitForTimeout(700);
await page.evaluate(() => document.getElementById('workspace').scrollTo(0, 0)); await page.waitForTimeout(200);
s0 = await ws();
await page.keyboard.down('Space'); await page.waitForTimeout(150);
s0 = await ws();
await page.mouse.move(textPt.x, textPt.y + 300); await page.mouse.down(); await page.mouse.move(textPt.x, textPt.y + 200, { steps: 6 }); await page.mouse.up();
await page.keyboard.up('Space');
s1 = await ws();
ok('Space no longer pans', Math.abs(s1.y - s0.y) < 30 && !(await Q(() => document.getElementById('workspace').classList.contains('pan-ready'))), `(${s0.y} -> ${s1.y})`);

// ---- hint text
const hint = await page.textContent('.contextbar');
ok('select hint mentions Shift and not the shortcuts key', /Shift/.test(hint) && !/\?/.test(hint) && !/Space/.test(hint), hint.trim().slice(0, 140));

// ---- page numbers: single drag, double-click moves all
await page.click('#pageNumsBtn'); await page.waitForTimeout(300);
await page.click('#pnApply'); await page.waitForTimeout(500);
const num = idx => page.evaluate(i => { const os = Object.values(window.__qalam.state.objects).flat().filter(o => o.pageNum); return os.map(o => ({ x: Math.round(o.x), y: Math.round(o.y) }))[i]; }, idx);
const n0 = await num(0), n1 = await num(1);
const numEl = await page.evaluate(() => { const pv = [...window.__qalam.viewer.pageViews.values()][0]; const o = window.__qalam.state.objects[pv.id].find(o => o.pageNum); const el = pv.objEls.get(o.id); const r = el.getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; });
await page.evaluate(() => document.getElementById('workspace').scrollTo(0, 99999)); // make sure the first page's footer is visible
await page.evaluate(() => { const pv = [...window.__qalam.viewer.pageViews.values()][0]; const w = document.getElementById('workspace'); const o = window.__qalam.state.objects[pv.id].find(o => o.pageNum); const el = pv.objEls.get(o.id); w.scrollTop += el.getBoundingClientRect().top - w.clientHeight / 2; });
await page.waitForTimeout(400);
const pt = await page.evaluate(() => { const pv = [...window.__qalam.viewer.pageViews.values()][0]; const o = window.__qalam.state.objects[pv.id].find(o => o.pageNum); const r = pv.objEls.get(o.id).getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; });
await page.mouse.move(pt.x, pt.y); await page.mouse.down(); await page.mouse.move(pt.x - 80, pt.y - 40, { steps: 6 }); await page.mouse.up();
await page.waitForTimeout(300);
let a0 = await num(0), a1 = await num(1);
ok('one click and drag moves only that page number', a0.x < n0.x - 40 && a1.x === n1.x && a1.y === n1.y, JSON.stringify({ n0, a0, n1, a1 }));
await page.keyboard.press('Control+z'); await page.waitForTimeout(250);
const pt2 = await page.evaluate(() => { const pv = [...window.__qalam.viewer.pageViews.values()][0]; const o = window.__qalam.state.objects[pv.id].find(o => o.pageNum); const r = pv.objEls.get(o.id).getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; });
await page.mouse.dblclick(pt2.x, pt2.y); await page.waitForTimeout(300);
ok('double-click does not start text editing and announces the all-numbers mode', (await Q(() => window.__qalam.viewer.pnAll === true && !window.__qalam.viewer.editing)));
const b0 = await num(0), b1 = await num(1);
await page.mouse.move(pt2.x, pt2.y); await page.mouse.down(); await page.mouse.move(pt2.x - 70, pt2.y - 30, { steps: 6 }); await page.mouse.up();
await page.waitForTimeout(300);
const c0 = await num(0), c1 = await num(1);
ok('after a double-click one drag moves every page number', c0.x < b0.x - 30 && c1.x < b1.x - 30 && Math.abs((c0.x - b0.x) - (c1.x - b1.x)) <= 1 && Math.abs((c0.y - b0.y) - (c1.y - b1.y)) <= 1, JSON.stringify({ b0, c0, b1, c1 }));
await page.keyboard.press('Control+z'); await page.waitForTimeout(250);
const d0 = await num(0), d1 = await num(1);
ok('undo puts them all back in one step', d0.x === b0.x && d1.x === b1.x);
await page.keyboard.press('Escape'); await page.mouse.click(5, 300);

// ---- right-click menu
await page.evaluate(() => document.getElementById('workspace').scrollTo(0, 0)); await page.waitForTimeout(300);
const tp = await page.evaluate(() => { const pv = [...window.__qalam.viewer.pageViews.values()][0]; const r = pv.frame.getBoundingClientRect(); const z = window.__qalam.viewer.zoom; const b = pv.blocks.find(b => /quick brown/.test(b.text || '')); return { x: r.left + (b.x + b.w / 2) * z, y: r.top + (b.y + b.h / 2) * z, ex: r.left + r.width * 0.5, ey: r.top + 50 }; });
await page.mouse.click(tp.x, tp.y, { button: 'right' }); await page.waitForTimeout(300);
const items = await page.$$eval('.menu.cm .cm-item', e => e.map(x => x.textContent.trim()));
ok('right-click on text offers edit, copy, delete and so on', items.some(x => /Edit text/.test(x)) && items.some(x => /^Copy/.test(x)) && items.some(x => /^Delete/.test(x)) && items.some(x => /Bring to front/.test(x)), items.join(' | '));
ok('the clicked text became the selection', !!(await Q(() => window.__qalam.viewer.sel && window.__qalam.viewer.sel.block)));
await page.screenshot({ path: SP + 'cm-item.png' });
await page.keyboard.press('Escape'); await page.waitForTimeout(200);
ok('Escape closes the menu', (await page.locator('.menu.cm').count()) === 0);
await page.mouse.click(tp.ex, tp.ey, { button: 'right' }); await page.waitForTimeout(300);
const items2 = await page.$$eval('.menu.cm .cm-item', e => e.map(x => x.textContent.trim()));
ok('right-click on empty page offers page actions', items2.some(x => /Add text here/.test(x)) && items2.some(x => /Duplicate page/.test(x)) && items2.some(x => /Crop page/.test(x)) && items2.some(x => /Fit width/.test(x)), items2.join(' | '));
await page.screenshot({ path: SP + 'cm-page.png' });
await page.click('.menu.cm .cm-item:has-text("Add text here")'); await page.waitForTimeout(500);
ok('Add text here puts a text box in edit mode', (await Q(() => !!window.__qalam.viewer.editing)));
await page.keyboard.insertText('Via menu'); await page.keyboard.press('Escape'); await page.waitForTimeout(250);
ok('the text was added', (await Q(() => Object.values(window.__qalam.state.objects).flat().some(o => o.text === 'Via menu'))));
await page.mouse.click(260, 500, { button: 'right' }); await page.waitForTimeout(300);
ok('right-click on the desk shows view options', (await page.$$eval('.menu.cm .cm-item', e => e.map(x => x.textContent)).then(l => l.some(x => /Fit page/.test(x)))));
await page.keyboard.press('Escape');
await page.mouse.click(100, 300, { button: 'right', modifiers: [] }).catch(() => {}); await page.waitForTimeout(200);
await page.keyboard.press('Escape');
// thumbnail menu
await page.click('.thumb >> nth=0', { button: 'right' }); await page.waitForTimeout(300);
const items3 = await page.$$eval('.menu.cm .cm-item', e => e.map(x => x.textContent.trim()));
ok('right-click on a thumbnail offers page actions', items3.some(x => /Crop page/.test(x)) && items3.some(x => /Move page down/.test(x)), items3.join(' | '));
await page.keyboard.press('Escape');

// ---- crop
const full0 = await Q(() => { const p = window.__qalam.state.pages[0]; return { w: p.w, h: p.h }; });
await page.click('.thumb >> nth=0'); await page.waitForTimeout(200);
await page.click('.thumb .thumb-actions button[aria-label="Crop page"] >> nth=0'); await page.waitForTimeout(700);
ok('crop dialog opens with the page drawn', await page.locator('#cropDialog').isVisible() && (await Q(() => document.getElementById('cropCanvas').width > 100)));
await page.screenshot({ path: SP + 'crop.png' });
await page.fill('#cropT', '30'); await page.fill('#cropL', '20'); await page.fill('#cropB', '40'); await page.fill('#cropR', '20');
await page.dispatchEvent('#cropR', 'change');
const bx = await page.locator('#cropBox').boundingBox(), st = await page.locator('#cropStage').boundingBox();
ok('the frame follows the margin fields', bx.x - st.x > 20 && st.y + st.height - (bx.y + bx.height) > 20, JSON.stringify({ l: bx.x - st.x, b: st.y + st.height - (bx.y + bx.height) }));
// drag the south-east handle inwards
const hse = await page.locator('#cropBox i[data-h="se"]').boundingBox();
await page.mouse.move(hse.x + 6, hse.y + 6); await page.mouse.down(); await page.mouse.move(hse.x - 30, hse.y - 30, { steps: 5 }); await page.mouse.up();
const bx2 = await page.locator('#cropBox').boundingBox();
ok('dragging a handle resizes the frame', bx2.width < bx.width - 20 && bx2.height < bx.height - 20);
await page.click('#cropApply'); await page.waitForTimeout(600);
const cp = await Q(() => window.__qalam.state.pages[0].crop);
ok('the page now has a crop smaller than the page', cp && cp.w < full0.w - 30 && cp.h < full0.h - 60, JSON.stringify(cp));
const fr = await page.evaluate(() => { const f = document.querySelector('.page-frame'); const r = f.getBoundingClientRect(); return { w: r.width / window.__qalam.viewer.zoom, h: r.height / window.__qalam.viewer.zoom, cropped: f.classList.contains('cropped') }; });
ok('the page on screen shrank to the crop', fr.cropped && Math.abs(fr.w - cp.w) < 1 && Math.abs(fr.h - cp.h) < 1, JSON.stringify(fr));
const th = await page.evaluate(() => { const c = document.querySelector('.thumb canvas'); return c.height / c.width; });
ok('the thumbnail shows the cropped shape', Math.abs(th - cp.h / cp.w) < 0.05, th.toFixed(3) + ' vs ' + (cp.h / cp.w).toFixed(3));
const clientPt = await page.evaluate(() => { const pv = [...window.__qalam.viewer.pageViews.values()][0]; const r = pv.frame.getBoundingClientRect(); return { x: r.left + 40, y: r.top + 40 }; });
const bp = await page.evaluate(([x, y]) => { const pv = [...window.__qalam.viewer.pageViews.values()][0]; const m = window.__qalam.viewer; return null; }, [clientPt.x, clientPt.y]);
await page.screenshot({ path: SP + 'cropped.png' });
const exp = await page.evaluate(async () => { const { bytes } = await window.__qalam.exportPdf(); const d = await PDFLib.PDFDocument.load(bytes); const p = d.getPage(0); return { m: p.getMediaBox(), c: p.getCropBox(), n: d.getPageCount() }; });
ok('the saved PDF carries the crop box', exp.c.width < full0.w - 30 && Math.abs(exp.c.width - cp.w) < 1.5 && Math.abs(exp.m.width - cp.w) < 1.5, JSON.stringify(exp));
await page.keyboard.press('Control+z'); await page.waitForTimeout(300);
ok('undo removes the crop', !(await Q(() => window.__qalam.state.pages[0].crop)));
await page.keyboard.press('Control+y'); await page.waitForTimeout(300);

// ---- page numbers respect a crop and a rotation
await page.evaluate(() => window.__qalam.removePageNumbers());
await page.evaluate(() => window.__qalam.addPageNumbers({ pos: 'bc', digits: 'latn', fmt: 'plain', color: '#000000', size: 10 }));
const pnc = await Q(() => { const s = window.__qalam.state; const p = s.pages[0]; const o = s.objects[p.id].find(o => o.pageNum); return { by: o.y + o.h / 2, bottom: p.crop.y + p.crop.h }; });
ok('page numbers sit inside the crop, near its bottom', pnc.by < pnc.bottom && pnc.by > pnc.bottom - 40, JSON.stringify(pnc));
await page.evaluate(() => window.__qalam.removePageNumbers());

// ---- download split button
ok('split button is there with an arrow', (await page.locator('#dlMenuBtn').isVisible()) && !(await page.locator('#dlMenuBtn').isDisabled()));
await page.click('#dlMenuBtn'); await page.waitForTimeout(300);
const dm = await page.$$eval('.menu.cm .cm-item', e => e.map(x => x.textContent.trim()));
ok('arrow menu offers quick choices and more options', dm.length === 5 && /Smaller/.test(dm[1]) && /Smallest/.test(dm[2]) && /More options/.test(dm[4]), dm.join(' | '));
await page.screenshot({ path: SP + 'dl-menu.png' });
const [dl1] = await Promise.all([page.waitForEvent('download'), page.click('.menu.cm .cm-item:has-text("Smaller")')]);
const f1 = SP + 'smaller.pdf'; await dl1.saveAs(f1);
ok('quick compressed download produced a PDF', fs.readFileSync(f1).subarray(0, 4).toString() === '%PDF', dl1.suggestedFilename());
const [dl2] = await Promise.all([page.waitForEvent('download'), page.click('#downloadBtn')]);
ok('the main part of the button still downloads at once', /\.pdf$/.test(dl2.suggestedFilename()), dl2.suggestedFilename());
await page.waitForTimeout(500);
await page.click('#dlMenuBtn'); await page.click('.menu.cm .cm-item:has-text("More options")'); await page.waitForTimeout(400);
ok('options window opens', await page.locator('#dlDialog').isVisible());
await page.screenshot({ path: SP + 'dl-dialog.png' });
await page.click('#dlFormat button[data-id="png"]'); await page.waitForTimeout(100);
ok('picture formats hide the size choice and show resolution', (await page.locator('#dlLevelRow').isHidden()) && (await page.locator('#dlDpiRow').isVisible()));
await page.click('#dlPages button[data-id="range"]'); await page.fill('#dlRange', '1-2');
const sumTxt = await page.textContent('#dlSummary');
ok('the summary counts the chosen pages', /2 of 3/.test(sumTxt), sumTxt);
await page.fill('#dlName', 'my scans');
const [dl3] = await Promise.all([page.waitForEvent('download'), page.click('#dlGo')]);
ok('two pages as pictures arrive as a zip with the chosen name', dl3.suggestedFilename() === 'my scans-images.zip', dl3.suggestedFilename());
const f3 = SP + 'imgs.zip'; await dl3.saveAs(f3);
const zipNames = await page.evaluate(async b64 => { const bin = atob(b64); const u = new Uint8Array(bin.length); for (let i = 0; i < bin.length; i++) u[i] = bin.charCodeAt(i); const z = await JSZip.loadAsync(u); return Object.keys(z.files); }, fs.readFileSync(f3).toString('base64'));
ok('the zip holds two PNG files', zipNames.length === 2 && zipNames.every(n => /\.png$/.test(n)), zipNames.join());
await page.waitForTimeout(600);
await page.click('#dlMenuBtn'); await page.click('.menu.cm .cm-item:has-text("More options")'); await page.waitForTimeout(300);
await page.click('#dlPages button[data-id="range"]'); await page.fill('#dlRange', '9');
await page.click('#dlGo'); await page.waitForTimeout(200);
ok('an impossible page range is flagged, not downloaded', (await page.locator('#dlRange.bad').count()) === 1 && (await page.locator('#dlDialog').isVisible()));
await page.click('#dlCancel'); await page.waitForTimeout(200);

// ---- compression really shrinks a photo-heavy PDF
const heavy = await page.evaluate(async () => {
  const c = document.createElement('canvas'); c.width = 2400; c.height = 1600; const g = c.getContext('2d');
  for (let i = 0; i < 2400; i += 4) { g.fillStyle = `hsl(${(i * 7) % 360},70%,${30 + (i % 40)}%)`; g.fillRect(i, 0, 4, 1600); }
  for (let i = 0; i < 4000; i++) { g.fillStyle = `rgba(${Math.random() * 255},${Math.random() * 255},${Math.random() * 255},0.8)`; g.fillRect(Math.random() * 2400, Math.random() * 1600, 6, 6); }
  const blob = await new Promise(r => c.toBlob(r, 'image/jpeg', 0.95));
  const bytes = new Uint8Array(await blob.arrayBuffer());
  const doc = await PDFLib.PDFDocument.create(); const img = await doc.embedJpg(bytes); const pg = doc.addPage([600, 400]); pg.drawImage(img, { x: 0, y: 0, width: 600, height: 400 });
  return Array.from(await doc.save());
});
fs.writeFileSync(SP + 'heavy.pdf', Buffer.from(heavy));
await page.setInputFiles('#fileInput', SP + 'heavy.pdf'); await page.waitForTimeout(1800);
const sizes = await page.evaluate(async () => { const a = await window.__qalam.exportPdf(); const b = await window.__qalam.exportPdf({ level: 'balanced' }); const c = await window.__qalam.exportPdf({ level: 'strong' }); return [a.bytes.length, b.bytes.length, c.bytes.length, c.warnings.compressed.count]; });
ok('photo PDF: balanced is smaller than original and strong is smaller still', sizes[1] < sizes[0] * 0.8 && sizes[2] < sizes[1] && sizes[3] === 1, sizes.join(' / '));

// ---- tabs
ok('opening a second file made a tab bar with two tabs', (await page.locator('.doctab').count()) === 2, (await page.locator('.doctab').count()) + ' tabs');
await page.screenshot({ path: SP + 'tabs.png' });
const names = await page.$$eval('.doctab-name', e => e.map(x => x.textContent));
ok('tabs carry the file names', names.length === 2 && /sample1/.test(names[0]) && /heavy/.test(names[1]), names.join());
await page.click('.doctab >> nth=0'); await page.waitForTimeout(900);
ok('switching back brings the first document, with its crop and edits', (await Q(() => window.__qalam.state.pages.length === 3 && !!window.__qalam.state.pages[0].crop && Object.values(window.__qalam.state.objects).flat().some(o => o.text === 'Via menu'))));
await page.evaluate(() => { const w = window.__qalam; w.state.pages[0].rot = 90; w.commit({ structure: true }); }); await page.waitForTimeout(300);
ok('the first tab is marked as changed', (await page.locator('.doctab.on .doctab-dot').isVisible()));
await page.click('.doctab >> nth=1'); await page.waitForTimeout(800);
ok('the second document is intact', (await Q(() => window.__qalam.state.pages.length === 1 && window.__qalam.state.name === 'heavy.pdf')));
await page.evaluate(() => window.__qalam.commit({ all: true })); // pretend an edit
await page.keyboard.press('Control+z'); await page.waitForTimeout(200);
ok('each tab keeps its own undo history', (await Q(() => window.__qalam.state.history.length)) <= 3);
await page.click('#tabAdd'); await page.waitForTimeout(200);
// close the first tab (dirty): asks first
await page.click('.doctab >> nth=0 >> .doctab-x'); await page.waitForTimeout(300);
ok('closing a tab with unsaved changes asks first', await page.locator('#msgDialog[open], dialog[open]').count() > 0);
await page.keyboard.press('Escape'); await page.waitForTimeout(300);
ok('cancelling keeps both tabs', (await page.locator('.doctab').count()) === 2);
// close the active (heavy) tab, no changes (undo cleaned) -> goes to first
await page.click('.doctab.on .doctab-x'); await page.waitForTimeout(600);
const left = await page.locator('.doctab').count();
ok('closing a tab leaves the other one active', left === 1 && (await Q(() => window.__qalam.state.name)) === 'sample1.pdf', left + ' tab(s)');

// ---- dark and RTL screenshots of the new pieces
await page.click('#langBtn'); await page.click('#themeBtn'); await page.waitForTimeout(400);
await page.screenshot({ path: SP + 'r4-ar-dark.png' });
await page.mouse.click(700, 400, { button: 'right' }); await page.waitForTimeout(300);
await page.screenshot({ path: SP + 'r4-cm-ar-dark.png' });
await page.keyboard.press('Escape');
await page.click('#dlMenuBtn'); await page.waitForTimeout(300);
await page.screenshot({ path: SP + 'r4-dl-ar-dark.png' });
await page.keyboard.press('Escape');

console.log(log.join('\n'));
console.log('console errors:', errors.length ? errors : 'none');
await browser.close(); process.exit(0);
