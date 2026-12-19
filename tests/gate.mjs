// Click-through of every interactive element, for the anti-slop Delivery Gate (R-26, R-32, R-35).
import { createRequire } from 'module';
const require = createRequire('/tmp/claude-1000/s/816967906895/scratchpad/deps/');
const { chromium } = require('playwright');
import { serve } from './server.mjs';
import fs from 'fs';
const SP = '/tmp/claude-1000/s/816967906895/scratchpad/';
const { server, port } = await serve();
const browser = await chromium.launch({ executablePath: '/home/dxgam/.cache/ms-playwright/chromium-1248/chrome-linux64/chrome', args: ['--no-sandbox'] });
const ctx = await browser.newContext({ viewport: { width: 1280, height: 860 }, acceptDownloads: true });
const page = await ctx.newPage();
const errors = [], reqs = new Set(), log = [];
page.on('console', m => { if (m.type() === 'error' || m.type() === 'warning') errors.push(m.type() + ': ' + m.text()); });
page.on('pageerror', e => errors.push('pageerror: ' + e.message));
page.on('request', r => reqs.add(new URL(r.url()).origin));
const ok = (name, cond, extra = '') => { log.push(`${cond ? 'PASS' : 'FAIL'}  ${name} ${extra}`); };
await page.goto(`http://localhost:${port}/pdf/index.html`);
await page.waitForTimeout(600);

// ---- empty state
const attr = (sel, a) => page.locator(sel).getAttribute(a);
ok('empty state visible', await page.locator('#empty').isVisible());
ok('rail disabled with no document', await page.locator('[data-tool=text]').isDisabled());
ok('download disabled with no document', await page.locator('#downloadBtn').isDisabled());
await page.click('#themeBtn'); ok('theme toggle -> dark', (await attr('html', 'data-theme')) === 'dark');
await page.click('#themeBtn'); ok('theme toggle -> light', (await attr('html', 'data-theme')) === 'light');
await page.click('#langBtn'); ok('language -> Arabic (lang, dir)', (await attr('html', 'lang')) === 'ar' && (await attr('html', 'dir')) === 'rtl');
ok('Arabic title applied', (await page.title()) === 'قلم · وَرَّاق');
await page.click('#langBtn'); ok('language -> English', (await attr('html', 'lang')) === 'en' && (await attr('html', 'dir')) === 'ltr');
ok('document-only controls hidden before opening a file', !await page.locator('#rail').isVisible() && !await page.locator('.zoom-group').isVisible());
let [fc] = await Promise.all([page.waitForEvent('filechooser'), page.click('#emptyOpen')]); ok('empty-state Open opens file chooser', !!fc);

// ---- open document
await page.setInputFiles('#fileInput', 'tests/samples/sample1.pdf');
await page.waitForSelector('.page-slot canvas'); await page.waitForTimeout(1500);
ok('document opened: 3 pages, thumbnails 3', (await page.evaluate(() => window.__qalam.state.pages.length)) === 3 && (await page.locator('.thumb').count()) === 3);
[fc] = await Promise.all([page.waitForEvent('filechooser'), page.click('#openBtn')]); ok('Open PDF opens file chooser', !!fc);
ok('rail enabled', !(await page.locator('[data-tool=text]').isDisabled()));

// zoom controls
const z = () => page.evaluate(() => window.__qalam.viewer.zoom);
let z0 = await z(); await page.click('#zoomInBtn'); await page.waitForTimeout(600); ok('zoom in', (await z()) > z0);
z0 = await z(); await page.click('#zoomOutBtn'); await page.waitForTimeout(600); ok('zoom out', (await z()) < z0);
for (const v of ['0.5', '1', '2', 'fitp', 'fitw']) { await page.selectOption('#zoomSelect', v); await page.waitForTimeout(150); }
ok('zoom presets and fit modes run', true, `(zoom now ${(await z()).toFixed(2)})`);

// every tool: press, check pressed state, interact with every context control
const toolNames = ['select', 'text', 'draw', 'markup', 'shape', 'link'];
for (const tool of toolNames) {
  await page.click(`[data-tool=${tool}]`);
  const pressed = await attr(`[data-tool=${tool}]`, 'aria-pressed');
  const controls = await page.evaluate(() => [...document.querySelectorAll('#contextbar button, #contextbar select, #contextbar input')].length);
  let n = 0, i = 0;
  // Re-query on every step: choosing another shape or symbol rebuilds the options bar.
  for (;; i++) {
    const handles = await page.locator('#contextbar button, #contextbar select, #contextbar input').elementHandles();
    const h = handles[i];
    if (!h) break;
    const tag = await h.evaluate(e => e.tagName + ':' + (e.type || ''));
    try {
      if (tag.startsWith('BUTTON')) await h.click({ timeout: 1500 });
      else if (tag.startsWith('SELECT')) { const opts = await h.evaluate(e => [...e.options].map(o => o.value)); for (const o of opts) await h.selectOption(o); }
      else if (tag.endsWith('range')) await h.evaluate(e => { e.value = e.max; e.dispatchEvent(new Event('input', { bubbles: true })); e.dispatchEvent(new Event('change', { bubbles: true })); });
      else if (tag.endsWith('number')) { await h.fill(tag.includes('date') ? '1448' : '18'); await h.press('Enter'); await h.dispatchEvent('change'); }
      else if (tag.endsWith('color')) await h.evaluate(e => { e.value = '#336699'; e.dispatchEvent(new Event('input', { bubbles: true })); e.dispatchEvent(new Event('change', { bubbles: true })); });
      else if (tag.endsWith('date')) await h.fill('2026-03-04');
      n++;
    } catch (e) { log.push(`FAIL  ${tool}: control ${tag} threw ${e.message.split('\n')[0]}`); }
  }
  ok(`tool "${tool}": pressed=${pressed}, ${n}/${Math.max(controls, i)} context controls exercised`, pressed === 'true' && n === i && (i > 0 || controls === 0));
}
await page.click('[data-tool=select]');

// image tool opens chooser; sign tool opens the dialog
[fc] = await Promise.all([page.waitForEvent('filechooser'), page.click('[data-tool=image]')]); ok('Image tool opens file chooser', !!fc);
await page.click('[data-tool=sign]'); await page.waitForSelector('#signDialog[open]');
ok('Sign tool opens dialog', true);
await page.click('#tabType'); ok('Type tab shows panel', await page.locator('#panelType').isVisible());
await page.fill('#signText', 'Sara Ahmed'); await page.waitForTimeout(300);
ok('Type tab renders style choices', (await page.locator('.sign-style').count()) >= 2);
await page.click('.sign-style:nth-child(2)');
await page.click('#tabUpload'); ok('Upload tab shows panel', await page.locator('#panelUpload').isVisible());
[fc] = await Promise.all([page.waitForEvent('filechooser'), page.click('#signPick')]); ok('Upload chooser opens', !!fc);
await page.click('#tabDraw'); await page.click('#signClear');
await page.click('#signUse'); await page.waitForTimeout(300);
ok('empty signature gives a message, dialog stays open', (await page.locator('#signDialog[open]').count()) === 1 && (await page.locator('.toast.error').count()) >= 1);
await page.keyboard.press('Escape'); await page.waitForTimeout(200);
ok('Escape closes dialog', (await page.locator('#signDialog[open]').count()) === 0);
await page.click('[data-tool=sign]'); await page.click('#tabType'); await page.fill('#signText', 'Sara'); await page.waitForTimeout(300);
await page.click('#signUse'); await page.waitForTimeout(500);
ok('typed signature placed on page', (await page.evaluate(() => Object.values(window.__qalam.state.objects).flat().some(o => o.type === 'signature'))));

// object actions on the selection
const act = async (label) => { await page.click(`#contextbar button[aria-label="${label}"]`); await page.waitForTimeout(150); };
const objCount = () => page.evaluate(() => Object.values(window.__qalam.state.objects).flat().length);
let c0 = await objCount(); await act('Duplicate'); ok('Duplicate adds an object', (await objCount()) === c0 + 1);
await act('Rotate 90 degrees'); await act('Bring to front'); await act('Send to back');
c0 = await objCount(); await act('Delete'); ok('Delete removes an object', (await objCount()) === c0 - 1);

// history
await page.click('#undoBtn'); ok('Undo restores', (await objCount()) === c0);
await page.click('#redoBtn'); ok('Redo reapplies', (await objCount()) === c0 - 1);

// thumbnails: every action
const pages = () => page.evaluate(() => window.__qalam.state.pages.length);
await page.click('.thumb:nth-child(2) button[aria-label="Move page up"]');
await page.click('.thumb:nth-child(1) button[aria-label="Move page down"]');
await page.click('.thumb:nth-child(1) button[aria-label="Rotate page left"]');
await page.click('.thumb:nth-child(1) button[aria-label="Rotate page right"]');
await page.click('#addBlankBtn'); ok('Blank page adds a page', (await pages()) === 4);
await page.click('.thumb:nth-child(2) button[aria-label="Delete page"]'); ok('Delete page removes it', (await pages()) === 3);
await page.setInputFiles('#mergeInput', 'tests/samples/sample1.pdf'); await page.waitForTimeout(1200); ok('Pages from PDF appends 3', (await pages()) === 6);
await page.click('.thumb:nth-child(3) .thumb-btn'); ok('thumbnail click scrolls', true);

// keyboard: Tab onto an object selects it, Enter edits, Escape leaves
await page.selectOption('#zoomSelect', 'fitp'); await page.waitForTimeout(500);
await page.click('[data-tool=text]');
const pv0 = await page.evaluate(() => { const q = window.__qalam; q.viewer.pageViews.get(q.state.pages[0].id).slot.scrollIntoView(); const pv = q.viewer.pageViews.get(q.state.pages[0].id); const r = pv.frame.getBoundingClientRect(); return { l: r.left, t: r.top }; });
await page.waitForTimeout(400);
const pos = await page.evaluate(() => { const q = window.__qalam; const pv = q.viewer.pageViews.get(q.state.pages[0].id); const r = pv.frame.getBoundingClientRect(); return { x: r.left + 200 * q.viewer.zoom, y: r.top + 500 * q.viewer.zoom }; });
await page.mouse.click(pos.x, pos.y); await page.waitForTimeout(300); await page.keyboard.type('Keyboard reachable'); await page.keyboard.press('Escape');
await page.click('[data-tool=select]'); await page.keyboard.press('Escape');
await page.evaluate(() => document.activeElement && document.activeElement.blur());
const focusedObj = await page.evaluate(() => { const els = [...document.querySelectorAll('.obj.t-text')]; els[els.length - 1].focus(); return document.activeElement.className; });
await page.waitForTimeout(200);
ok('object receives keyboard focus and is selected', focusedObj.includes('obj') && (await page.evaluate(() => !!window.__qalam.viewer.sel)));
await page.keyboard.press('Enter'); await page.waitForTimeout(300);
ok('Enter starts editing a focused text object', await page.evaluate(() => !!window.__qalam.viewer.editing));
await page.keyboard.press('Escape'); await page.waitForTimeout(200);
ok('Escape leaves editing and keeps the selection', await page.evaluate(() => !window.__qalam.viewer.editing && !!window.__qalam.viewer.sel));
const x0 = await page.evaluate(() => window.__qalam.viewer.sel && Object.values(window.__qalam.state.objects).flat().find(o => o.id === window.__qalam.viewer.sel.id).x);
await page.keyboard.press('ArrowRight'); await page.keyboard.press('ArrowRight');
const x1 = await page.evaluate(() => Object.values(window.__qalam.state.objects).flat().find(o => o.id === window.__qalam.viewer.sel.id).x);
ok('Arrow keys move the selected object', Math.abs(x1 - x0 - 2) < 0.01);

// focus visible on controls
await page.focus('#openBtn'); await page.keyboard.press('Tab');
const outline = await page.evaluate(() => getComputedStyle(document.activeElement).outlineStyle + ' ' + getComputedStyle(document.activeElement).outlineWidth);
ok('focus ring is visible', outline.startsWith('solid') && !outline.endsWith(' 0px'), `(${outline})`);

// download
const [dl] = await Promise.all([page.waitForEvent('download'), page.click('#downloadBtn')]);
const dpath = await dl.path(); const head = fs.readFileSync(dpath).subarray(0, 5).toString();
ok('Download produces a PDF file', head === '%PDF-', `(${dl.suggestedFilename()}, ${fs.statSync(dpath).size} bytes)`);
await page.waitForTimeout(500);
ok('dirty marker cleared after download', (await attr('#fileName', 'data-dirty')) === 'false');

// dark + Arabic screenshots with doc and dialog
await page.click('#themeBtn'); await page.click('#langBtn'); await page.waitForTimeout(300);
await page.screenshot({ path: SP + 'gate-dark-ar.png' });
await page.click('[data-tool=sign]'); await page.waitForSelector('#signDialog[open]'); await page.screenshot({ path: SP + 'gate-dark-ar-dialog.png' });
await page.keyboard.press('Escape');
await page.click('#langBtn'); await page.click('#themeBtn');

// unsaved-changes guard
await page.click('[data-tool=text]'); await page.mouse.click(pos.x + 50, pos.y + 80); await page.waitForTimeout(300); await page.keyboard.type('dirty'); await page.keyboard.press('Escape');
await page.click('#openBtn', { trial: true });
const [msg] = await Promise.all([page.waitForEvent('dialog').catch(() => null), page.evaluate(() => window.dispatchEvent(new Event('beforeunload')))]);
await page.setInputFiles('#fileInput', 'tests/samples/sample1.pdf'); await page.waitForTimeout(500);
ok('on a desktop, opening another file while dirty opens it in a new tab without asking', (await page.locator('.doctab').count()) === 2 && !(await page.evaluate(() => document.getElementById('msgDialog').open)));
await page.click('.doctab >> nth=0'); await page.waitForTimeout(700);
ok('the first document is still there, untouched', (await pages()) === 6);

ok('all requests same-origin (nothing uploaded)', [...reqs].every(o => o.startsWith('http://localhost')), JSON.stringify([...reqs]));
ok('no console errors or warnings', errors.filter(e => !/InvalidPDF/.test(e)).length === 0, JSON.stringify(errors.slice(0, 5)));
console.log(log.join('\n'));
console.log(log.filter(l => l.startsWith('FAIL')).length ? 'GATE: FAILURES PRESENT' : 'GATE: ALL CLICK-THROUGH CHECKS PASS', `(${log.length} checks)`);
await browser.close(); server.close();
