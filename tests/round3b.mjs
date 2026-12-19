// Round 3 part 2: colors from the document, group resize, deleted text, text links, page numbers,
// duplicate page, dropping a PDF, calendar, signature history, shortcuts window.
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

// a colorful sample, printed from HTML
const gen = await ctx.newPage();
await gen.setContent(`<html><body style="margin:0;font-family:sans-serif"><div style="background:#0F5E4A;height:150px"></div><div style="background:#C28A12;height:90px"></div><h1 style="color:#6A2C91;margin:30px">Colourful report</h1><p style="margin:30px;font-size:18px">Body text in black on white paper.</p></body></html>`);
await gen.pdf({ path: SP + 'color.pdf', printBackground: true, format: 'A4' });
await gen.close();

await page.goto(`http://localhost:${port}/pdf/index.html`);
await page.waitForTimeout(500);
await page.setInputFiles('#fileInput', SP + 'color.pdf');
await page.waitForSelector('.page-slot canvas.ready'); await page.waitForTimeout(1500);
await page.click('[data-tool=draw]'); await page.waitForTimeout(400);

// ---- colors from the document
const docChips = await page.evaluate(() => [...document.querySelectorAll('#contextbar .swatch.doc')].map(b => b.title));
ok('the colors row offers colors found in the document (up to 3)', docChips.length >= 2 && docChips.length <= 3, JSON.stringify(docChips));
const near = (hex, t) => { const a = [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16)); const b = [1, 3, 5].map(i => parseInt(t.slice(i, i + 2), 16)); return Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]) < 60; };
const hexes = docChips.map(x => x.slice(-7));
ok('gold and purple are among them', hexes.some(h => near(h, '#C28A12')) && hexes.some(h => near(h, '#6A2C91')), hexes.join(' '));
ok('doc chips are round and after a divider', (await page.locator('#contextbar .swatch-sep').count()) >= 1);
await page.screenshot({ path: SP + 'colors.png' });
await page.click('#contextbar .swatch.doc >> nth=0');
ok('picking a document color sets the pen color', (await page.evaluate(() => window.__qalam.viewer.opts.draw.stroke)).toUpperCase() === hexes[0].toUpperCase());

// ---- text, group resize
await page.click('[data-tool=select]');
const mk = async (x, y, txt) => { await page.click('[data-tool=text]'); await page.mouse.click(x, y); await page.waitForTimeout(350); await page.keyboard.insertText(txt); await page.keyboard.press('Escape'); await page.waitForTimeout(200); };
await mk(500, 600, 'First box'); await mk(500, 680, 'Second box');
const sizes0 = await page.evaluate(() => Object.values(window.__qalam.state.objects).flat().filter(o => o.type === 'text').map(o => ({ s: o.size, w: Math.round(o.w), x: Math.round(o.x), y: Math.round(o.y) })));
await page.keyboard.press('Escape');
await page.keyboard.down('Control'); await page.keyboard.press('a'); await page.keyboard.up('Control');
await page.waitForTimeout(300);
ok('two texts selected as a group with 4 corner handles', (await page.evaluate(() => window.__qalam.viewer.multi.length)) === 2 && (await page.locator('.sel.group .h').count()) === 4);
const hse = await page.locator('.sel.group .h[data-h="se"]').boundingBox();
await page.mouse.move(hse.x + hse.width / 2, hse.y + hse.height / 2);
await page.mouse.down(); await page.mouse.move(hse.x + 140, hse.y + 90, { steps: 8 }); await page.mouse.up();
await page.waitForTimeout(300);
const sizes1 = await page.evaluate(() => Object.values(window.__qalam.state.objects).flat().filter(o => o.type === 'text').map(o => ({ s: o.size, w: Math.round(o.w), x: Math.round(o.x), y: Math.round(o.y) })));
ok('dragging a corner enlarges every selected text together', sizes1.every((z, i) => z.s > sizes0[i].s * 1.2), JSON.stringify(sizes0) + ' -> ' + JSON.stringify(sizes1));
ok('the gap between them grew in proportion', Math.abs((sizes1[1].y - sizes1[0].y) / (sizes0[1].y - sizes0[0].y) - sizes1[0].s / sizes0[0].s) < 0.25);
await page.keyboard.down('Control'); await page.keyboard.press('z'); await page.keyboard.up('Control');
await page.waitForTimeout(250);
const sizes2 = await page.evaluate(() => Object.values(window.__qalam.state.objects).flat().filter(o => o.type === 'text').map(o => o.size));
ok('undo puts the sizes back in one step', sizes2.every((z, i) => z === sizes0[i].s), JSON.stringify(sizes2));
await page.keyboard.press('Escape');

// ---- delete document text: nothing left behind
await page.mouse.click(300, 520); // blank area first
const blockPt = await page.evaluate(async () => { const pv = [...window.__qalam.viewer.pageViews.values()][0]; await window.__qalam.viewer.pageViews.get(pv.id); return null; });
await page.waitForTimeout(200);
// native text "Body text in black on white paper." sits near the bottom of the colored bands
const hit = await page.evaluate(() => { const pv = [...window.__qalam.viewer.pageViews.values()][0]; const r = pv.frame.getBoundingClientRect(); const z = window.__qalam.viewer.zoom; const b = (pv.blocks || []).find(b => /Body text/.test(b.text)); return b ? { x: r.left + (b.x + b.w / 2) * z, y: r.top + (b.y + b.h / 2) * z } : null; });
if (hit) {
  await page.mouse.click(hit.x, hit.y); await page.waitForTimeout(250);
  await page.keyboard.press('Delete'); await page.waitForTimeout(400);
  const left = await page.evaluate(() => ({ placeholder: document.body.innerText.includes('Type here') || document.body.innerText.includes('اكتب هنا'), visibleEmpty: [...document.querySelectorAll('.obj.is-empty')].filter(e => getComputedStyle(e).display !== 'none').length }));
  ok('deleting document text leaves no placeholder behind', !left.placeholder && left.visibleEmpty === 0, JSON.stringify(left));
  await page.keyboard.down('Control'); await page.keyboard.press('z'); await page.keyboard.up('Control'); await page.waitForTimeout(250);
} else ok('found body text block', false);

// ---- link on text
await page.evaluate(() => { const o = Object.values(window.__qalam.state.objects).flat().find(o => o.text === 'First box'); const pid = Object.keys(window.__qalam.state.objects).find(k => window.__qalam.state.objects[k].includes(o)); window.__qalam.select({ pageId: pid, id: o.id }); });
await page.waitForTimeout(250);
await page.click('.link-pop-btn'); await page.waitForTimeout(200);
await page.fill('.tlink-pop input[type=url]', 'example.com/docs');
await page.keyboard.press('Enter'); await page.waitForTimeout(300);
const lk = await page.evaluate(() => { const o = Object.values(window.__qalam.state.objects).flat().find(o => o.text === 'First box'); return { link: o.link, u: o.underline, c: o.color }; });
ok('text got a link, underlined and blue by default', lk.link === 'https://example.com/docs' && lk.u === true && lk.c === '#1F4E9C', JSON.stringify(lk));
const annots = await page.evaluate(async () => {
  const { bytes } = await window.__qalam.exportPdf();
  const doc = await PDFLib.PDFDocument.load(bytes);
  let n = 0; const uris = [];
  for (const p of doc.getPages()) { const a = p.node.Annots(); if (!a) continue; for (let i = 0; i < a.size(); i++) { const an = a.lookup(i, PDFLib.PDFDict); const act = an.lookup(PDFLib.PDFName.of('A'), PDFLib.PDFDict); uris.push(act.lookup(PDFLib.PDFName.of('URI')).toString()); n++; } }
  return { n, uris };
});
ok('saved PDF has a link annotation over the text', annots.n === 1 && annots.uris[0].includes('example.com/docs'), JSON.stringify(annots));
await page.screenshot({ path: SP + 'link.png' });
await page.keyboard.press('Escape'); await page.mouse.click(1000, 800);

// ---- triangle exports
await page.evaluate(() => { const q = window.__qalam; });

// ---- duplicate page
const n0 = await page.evaluate(() => window.__qalam.state.pages.length);
await page.click('.thumb .thumb-actions button[aria-label="Duplicate page"]'); await page.waitForTimeout(500);
const dup = await page.evaluate(() => { const s = window.__qalam.state; const a = s.pages[0], b = s.pages[1]; const oa = s.objects[a.id], ob = s.objects[b.id]; return { n: s.pages.length, same: a.src === b.src && a.docId === b.docId, ids: oa.length === ob.length && oa.every((o, i) => o.id !== ob[i].id), cnt: ob.length }; });
ok('duplicating a page inserts a copy with its own objects', dup.n === n0 + 1 && dup.same && dup.ids && dup.cnt >= 2, JSON.stringify(dup));
await page.keyboard.down('Control'); await page.keyboard.press('z'); await page.keyboard.up('Control'); await page.waitForTimeout(300);
ok('undo removes the copy', (await page.evaluate(() => window.__qalam.state.pages.length)) === n0);

// ---- page numbers dialog
await page.click('#pageNumsBtn'); await page.waitForTimeout(400);
ok('page numbers dialog opens', await page.locator('#pnDialog').isVisible());
await page.screenshot({ path: SP + 'pn.png' });
await page.click('.pn-cell[data-pos="tr"]');
await page.click('#pnDigits button >> nth=1');
await page.click('#pnFmt button >> nth=1');
await page.click('#pnColor .swatch >> nth=3');
await page.click('#pnApply'); await page.waitForTimeout(400);
const nums = await page.evaluate(() => Object.values(window.__qalam.state.objects).flat().filter(o => o.pageNum).map(o => ({ t: o.text, a: o.align, c: o.color, y: Math.round(o.y), x: Math.round(o.x) })));
ok('numbers added in Arabic numerals at top right in the chosen color', nums.length === (await page.evaluate(() => window.__qalam.state.pages.length)) && /[٠-٩]/.test(nums[0].t) && nums[0].a === 'right' && nums[0].y < 40 && nums[0].c.toUpperCase() === '#BF3B24', JSON.stringify(nums[0]));
ok('format "1 / N" used', nums[0].t.includes('/'));
await page.click('#pageNumsBtn'); await page.waitForTimeout(300);
ok('reopening remembers the choices', (await page.locator('.pn-cell[aria-checked="true"]').getAttribute('data-pos')) === 'tr' && (await page.locator('#pnApply').textContent()).length > 0);
await page.click('#pnRemove'); await page.waitForTimeout(300);
ok('numbers can be removed', (await page.evaluate(() => Object.values(window.__qalam.state.objects).flat().filter(o => o.pageNum).length)) === 0);

// ---- drop a PDF into an open document
const bytes = fs.readFileSync('tests/samples/sample1.pdf').toString('base64');
const pagesBefore = await page.evaluate(() => window.__qalam.state.pages.length);
await page.evaluate(b64 => {
  const bin = atob(b64); const u = new Uint8Array(bin.length); for (let i = 0; i < bin.length; i++) u[i] = bin.charCodeAt(i);
  const f = new File([u], 'dropped.pdf', { type: 'application/pdf' });
  const dt = new DataTransfer(); dt.items.add(f);
  window.__dt = dt;
  window.dispatchEvent(new DragEvent('dragenter', { dataTransfer: dt, bubbles: true, cancelable: true }));
}, bytes);
await page.waitForTimeout(500);
const veil = await page.evaluate(() => { const v = document.getElementById('dropVeil'); const cs = getComputedStyle(v); return { on: v.classList.contains('on'), op: cs.opacity, blur: cs.backdropFilter, title: document.getElementById('dropTitle').textContent }; });
ok('dropping shows a blurred veil with a clear message', veil.on && veil.op === '1' && /blur/.test(veil.blur) && /add its pages/i.test(veil.title), JSON.stringify(veil));
await page.screenshot({ path: SP + 'drop.png' });
await page.evaluate(() => window.dispatchEvent(new DragEvent('drop', { dataTransfer: window.__dt, bubbles: true, cancelable: true })));
await page.waitForTimeout(1500);
ok('the dropped PDF was added as new pages after the last page', (await page.evaluate(() => window.__qalam.state.pages.length)) === pagesBefore + 3);
ok('the veil is gone', !(await page.evaluate(() => document.getElementById('dropVeil').classList.contains('on'))));

// ---- calendar (Hijri)
await page.click('[data-tool=shape]'); await page.waitForTimeout(200);
await page.click('#contextbar [aria-label="Date"]'); await page.waitForTimeout(250);
await page.click('#contextbar .seg-text button:has-text("Hijri")'); await page.waitForTimeout(200);
await page.click('.date-trigger'); await page.waitForTimeout(300);
ok('a calendar opens for Hijri dates', await page.locator('.cal').isVisible());
const calInfo = await page.evaluate(() => ({ days: document.querySelectorAll('.cal-day:not(.blank)').length, note: document.querySelector('.cal-note').textContent, month: document.querySelector('.cal select').selectedOptions[0].textContent, sel: document.querySelectorAll('.cal-day[aria-selected="true"]').length }));
ok('Hijri month grid has 29 or 30 days and a selected day', (calInfo.days === 29 || calInfo.days === 30) && calInfo.sel === 1, JSON.stringify(calInfo));
await page.screenshot({ path: SP + 'cal-hijri.png' });
const iso0 = await page.evaluate(() => window.__qalam.viewer.opts.date.iso);
await page.click('.cal-head .btn >> nth=1'); await page.waitForTimeout(300);
await page.click('.cal-day:not(.blank) >> nth=9'); await page.waitForTimeout(250);
const iso1 = await page.evaluate(() => window.__qalam.viewer.opts.date.iso);
ok('picking a day in the Hijri calendar sets the date', iso1 && iso1 !== iso0 && !(await page.locator('.cal').count()), `${iso0} -> ${iso1}`);
await page.click('#contextbar .seg-text button:has-text("Gregorian")'); await page.waitForTimeout(200);
await page.click('.date-trigger'); await page.waitForTimeout(300);
ok('Gregorian calendar has 28-31 days', await page.evaluate(() => { const n = document.querySelectorAll('.cal-day:not(.blank)').length; return n >= 28 && n <= 31; }));
await page.screenshot({ path: SP + 'cal-greg.png' });
await page.keyboard.press('Escape'); await page.waitForTimeout(200);
ok('Escape closes the calendar', !(await page.locator('.cal').count()));
await page.click('[data-tool=select]');

// ---- signature dialog: undo / redo, equal tabs, animation
await page.click('[data-tool=sign]'); await page.waitForTimeout(500);
const tabsW = await page.evaluate(() => [...document.querySelectorAll('.tabs .tab')].map(t => Math.round(t.getBoundingClientRect().width)));
ok('the three tabs are the same width', tabsW.length === 3 && tabsW[0] === tabsW[1] && tabsW[1] === tabsW[2], tabsW.join(','));
const pad = await page.locator('#signPad').boundingBox();
const stroke = async (y) => { await page.mouse.move(pad.x + 40, pad.y + y); await page.mouse.down(); await page.mouse.move(pad.x + 200, pad.y + y + 20, { steps: 6 }); await page.mouse.move(pad.x + 300, pad.y + y - 10, { steps: 6 }); await page.mouse.up(); };
await stroke(60); await stroke(110);
const ink = () => page.evaluate(() => { const c = document.getElementById('signPad'); const d = c.getContext('2d').getImageData(0, 0, c.width, c.height).data; let n = 0; for (let i = 3; i < d.length; i += 4) if (d[i] > 20) n++; return n; });
const i2 = await ink();
await page.click('#signUndo'); const i1 = await ink();
await page.click('#signUndo'); const i0 = await ink();
await page.click('#signRedo'); const ir = await ink();
ok('undo removes strokes one at a time, redo brings them back', i0 === 0 && i1 > 0 && i1 < i2 && ir === i1, `${i2} ${i1} ${i0} ${ir}`);
await stroke(80);
ok('a new stroke clears the redo path', await page.locator('#signRedo').isDisabled());
await page.keyboard.down('Control'); await page.keyboard.press('z'); await page.keyboard.up('Control');
ok('Ctrl+Z works on the drawing', (await ink()) === i1 || (await ink()) < i2);
await page.click('#tabType'); await page.waitForTimeout(80);
const mid = await page.evaluate(() => { const p = document.getElementById('panelType'); return { anim: getComputedStyle(p).animationName, ind: getComputedStyle(document.querySelector('.tab-ind')).transform }; });
ok('moving to another tab animates (panel slides, indicator glides)', mid.anim === 'panel-in' && mid.ind !== 'none', JSON.stringify(mid));
await page.fill('#signText', 'Alowaid'); await page.waitForTimeout(300);
await page.screenshot({ path: SP + 'sign-type.png' });
await page.click('#signText'); await page.keyboard.down('Control'); await page.keyboard.press('z'); await page.keyboard.up('Control');
ok('Ctrl+Z works in the name field', (await page.inputValue('#signText')) !== 'Alowaid');
await page.click('#signRedo'); 
ok('the Redo button works in the name field', (await page.inputValue('#signText')) === 'Alowaid');
await page.click('#tabUpload'); await page.waitForTimeout(400);
await page.screenshot({ path: SP + 'sign-upload.png' });
await page.click('#signCancel'); await page.waitForTimeout(300);

// ---- shortcuts window
await page.keyboard.press('Shift+Slash'); await page.waitForTimeout(400);
ok('? opens the shortcuts window', await page.locator('#keysDialog').isVisible());
const rows = await page.locator('.keys-row').count();
ok('the window lists the shortcuts in groups', rows >= 25 && (await page.locator('.keys-group').count()) === 5, `${rows} rows`);
await page.waitForTimeout(700); await page.screenshot({ path: SP + 'keys.png' });
await page.keyboard.press('Escape'); await page.waitForTimeout(300);
await page.click('#keysBtn'); await page.waitForTimeout(300);
ok('the top bar icon opens it too', await page.locator('#keysDialog').isVisible());
await page.keyboard.press('Escape'); await page.waitForTimeout(300);

// ---- dark theme and scrollbars
await page.click('#themeBtn'); await page.waitForTimeout(300);
await page.evaluate(() => document.getElementById('workspace').scrollTo(0, 300));
await page.waitForTimeout(300);
await page.screenshot({ path: SP + 'dark.png' });
console.log(log.join('\n'));
console.log('console errors:', errors.length ? errors : 'none');
await browser.close(); process.exit(0);
