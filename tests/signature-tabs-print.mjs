// Regression coverage for editable signatures, independent new tabs and PDF print presets.
import { createRequire } from 'node:module';
import assert from 'node:assert/strict';
import { serve } from './server.mjs';

const { chromium } = createRequire(import.meta.url)('playwright');
const { server, port } = await serve();
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
const page = await browser.newPage({ viewport: { width: 1320, height: 900 } });
const errors = [];
page.on('pageerror', e => errors.push(e.message));
const url = process.env.EDITOR_URL || 'http://localhost:' + port + '/pdf/';
const objects = () => page.evaluate(() => Object.values(__qalam.state.objects).flat());
const signature = async () => (await objects()).find(o => o.type === 'signature');
const change = (selector, value) => page.locator(selector).evaluate((el, value) => {
  el.value = value;
  el.dispatchEvent(new Event('input', { bubbles: true }));
  el.dispatchEvent(new Event('change', { bubbles: true }));
}, value);

try {
  await page.goto(url);
  await page.click('#emptyBlank');
  await page.click('[data-tool=sign]');
  await page.waitForSelector('#signDialog[open]');
  const pad = await page.locator('#signPad').boundingBox();
  await page.mouse.move(pad.x + 70, pad.y + 70);
  await page.mouse.down();
  await page.mouse.move(pad.x + 160, pad.y + 25, { steps: 12 });
  await page.mouse.move(pad.x + 190, pad.y + 95, { steps: 12 });
  await page.mouse.move(pad.x + 280, pad.y + 50, { steps: 12 });
  await page.mouse.up();
  await page.mouse.move(pad.x + 70, pad.y + 110);
  await page.mouse.down();
  await page.mouse.move(pad.x + 280, pad.y + 105, { steps: 16 });
  await page.mouse.up();
  await change('#signColor', '#1f4e9c');
  await change('#signWidth', '8');
  await page.click('#signUse');
  await page.waitForSelector('.obj.t-signature');
  let s = await signature();
  assert.equal(s.stroke.toLowerCase(), '#1f4e9c');
  assert.equal(s.filled, false);
  assert.equal(s.paths.filter(p => p[0] === 'M').length, 2);
  const width = s.width;
  await page.click('#contextbar button[aria-label="#BF3B24"]');
  await change('#contextbar input[type=range][max="24"]', '4');
  s = await signature();
  assert.equal(s.stroke, '#BF3B24');
  assert.equal(s.width, 4);
  const vector = page.locator('.t-signature svg path').first();
  assert.equal(await vector.getAttribute('stroke-width'), '4');
  assert.equal(await vector.getAttribute('stroke'), '#BF3B24');
  await page.keyboard.press('Control+z');
  assert.equal((await signature()).width, width);
  await page.keyboard.press('Control+z');
  assert.equal((await signature()).stroke.toLowerCase(), '#1f4e9c');
  await page.keyboard.press('Control+Shift+z');
  await page.keyboard.press('Control+Shift+z');
  assert.equal((await signature()).width, 4);

  // Verify vector ink in the exported PDF stream, not just the editor preview.
  const exported = await page.evaluate(async () => {
    const { bytes } = await __qalam.exportPdf();
    const doc = await PDFLib.PDFDocument.load(bytes);
    const { pageContentBytes } = await import('/js/pdfops.js');
    return new TextDecoder().decode(pageContentBytes(doc.getPage(0)));
  });
  assert.match(exported, /4 w/);
  assert.match(exported, /0\.749 0\.231 0\.141 RG/);
  assert.match(exported, / c\n/);
  assert.match(exported, /\nS\n/);
  console.log('PASS drawn signature, editable vector styles, undo/redo and PDF');

  await page.click('[data-tool=sign]');
  await page.waitForSelector('#signDialog[open]');
  await page.click('#savedList .use');
  await page.waitForFunction(() => Object.values(__qalam.state.objects).flat().filter(o => o.type === 'signature').length === 2);
  const saved = (await objects()).filter(o => o.type === 'signature')[1];
  assert.equal(saved.stroke.toLowerCase(), '#1f4e9c');
  assert.equal(saved.width, width);
  assert.deepEqual(saved.paths, s.paths);
  console.log('PASS remembered signatures retain editable strokes');

  // Both Arabic and English typed handwriting remains editable after placement.
  for (const name of ['Sara Ahmed', 'أحمد العويد']) {
    const count = (await objects()).length;
    await page.click('[data-tool=sign]');
    await page.waitForSelector('#signDialog[open]');
    await page.click('#tabType');
    await page.fill('#signText', name);
    await page.waitForTimeout(300);
    await change('#signWidth', '4');
    await page.click('#signUse');
    await page.waitForFunction(n => Object.values(__qalam.state.objects).flat().length > n, count);
    const typed = (await objects()).at(-1);
    assert.equal(typed.type, 'signature');
    assert.equal(typed.filled, true);
    assert(typed.paths.some(p => p[0] === 'Z'));
    assert(typed.width > 0);
    await page.click('#contextbar button[aria-label="#1F4E9C"]');
    assert.equal((await objects()).at(-1).stroke, '#1F4E9C');
  }
  console.log('PASS typed Arabic and English signatures use editable outlines');

  // The plus menu supports canceling, creating a blank tab and opening a file.
  await page.click('#tabAdd');
  assert(await page.locator('#newTabMenu').isVisible());
  await page.keyboard.press('Escape');
  assert.equal(await page.locator('.doctab').count(), 1);
  await page.click('#tabAdd');
  await page.click('#newTabBlank');
  await page.waitForFunction(() => document.querySelectorAll('.doctab').length === 2);
  assert.deepEqual(await objects(), []);
  await page.locator('.doctab').first().click();
  assert.equal((await objects()).filter(o => o.type === 'signature').length, 4);
  await page.click('#tabAdd');
  const chooser = page.waitForEvent('filechooser');
  await page.click('#newTabFile');
  const file = await chooser;
  const mixed = await page.evaluate(async () => {
    const doc = await PDFLib.PDFDocument.create();
    doc.addPage([595.28, 841.89]);
    const rotated = doc.addPage([612, 792]);
    rotated.setRotation(PDFLib.degrees(90));
    const cropped = doc.addPage([800, 600]);
    cropped.setCropBox(50, 30, 620, 500);
    return Array.from(await doc.save());
  });
  await file.setFiles({ name: 'Paper sizes.pdf', mimeType: 'application/pdf', buffer: Buffer.from(mixed) });
  await page.waitForFunction(() => __qalam.state.pages.length === 3);
  assert.equal(await page.locator('.doctab').count(), 3);
  console.log('PASS plus menu, blank tab, file chooser and independent documents');

  // Inspect the actual PDF passed to the print iframe. Page sizes and rotation
  // must survive, with the original crop and actual-size viewer preferences.
  const print = await page.evaluate(async () => {
    const blob = new Promise(resolve => {
      // Capture the exact print blob without starting Chrome's native PDF
      // plugin in headless mode (it can detach the test's print frame).
      const append = document.body.appendChild;
      document.body.appendChild = function (node) {
        if (node.tagName === 'IFRAME' && node.src.startsWith('blob:')) {
          document.body.appendChild = append;
          resolve(node.src);
          return node;
        }
        return append.call(this, node);
      };
    });
    document.getElementById('printBtn').click();
    const doc = await PDFLib.PDFDocument.load(await (await fetch(await blob)).arrayBuffer());
    const prefs = doc.catalog.getOrCreateViewerPreferences();
    return {
      scaling: prefs.getPrintScaling(),
      pickBySize: prefs.getPickTrayByPDFSize(),
      sizes: doc.getPages().map(p => [p.getWidth(), p.getHeight(), p.getRotation().angle, p.getCropBox().width, p.getCropBox().height]),
    };
  });
  assert.equal(print.scaling, 'None');
  assert.equal(print.pickBySize, true);
  assert.deepEqual(print.sizes, [[595.28,841.89,0,595.28,841.89],[612,792,90,612,792],[800,600,0,620,500]]);
  console.log('PASS actual-size print presets and original mixed PDF page sizes');

  // Compact drawing pad and controls on an actual emulated touch device.
  const phone = await browser.newPage({ viewport: { width: 360, height: 740 }, isMobile: true, hasTouch: true, locale: 'ar-SA' });
  phone.on('pageerror', e => errors.push(e.message));
  await phone.goto(url);
  await phone.tap('#emptyBlank');
  await phone.tap('[data-tool=sign]');
  await phone.waitForSelector('#signDialog[open]');
  await phone.waitForTimeout(450); // Wait for the signature dialog and touch keyboard to settle.
  const area = await phone.locator('#signPad').boundingBox();
  assert(area.height > 120);
  const cdp = await phone.context().newCDPSession(phone);
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x: area.x + 22, y: area.y + 45 }] });
  await phone.waitForTimeout(100);
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [{ x: area.x + 80, y: area.y + 60 }] });
  await phone.waitForTimeout(100);
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [{ x: area.x + 160, y: area.y + 28 }] });
  await phone.waitForTimeout(100);
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
  await phone.waitForFunction(() => { const p = document.querySelector("#signPad"); return p.getContext("2d").getImageData(0,0,p.width,p.height).data.some(x => x); });
  await phone.tap('#signUse');
  await phone.waitForSelector('.t-signature');
  assert(await phone.evaluate(() => {
    const s = Object.values(__qalam.state.objects).flat()[0];
    return s.type === 'signature' && s.paths.length > 1 && document.documentElement.scrollWidth <= innerWidth;
  }));
  const sizeField = await phone.locator('#contextbar input[type=range][max="24"]').boundingBox();
  assert(sizeField.x >= 0 && sizeField.x + sizeField.width <= 360);
  await phone.close();
  console.log('PASS Arabic phone signature drawing and accessible thickness control');

  assert.deepEqual(errors, []);
} finally {
  await browser.close();
  server.close();
}
