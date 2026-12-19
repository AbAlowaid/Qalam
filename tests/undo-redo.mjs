// Regression coverage for Arabic keyboard shortcuts, active text history,
// style changes, native PDF text, arrow-key moves and document tabs.
import { createRequire } from 'node:module';
import assert from 'node:assert/strict';
import { serve } from './server.mjs';

const { chromium } = createRequire(import.meta.url)('playwright');
const { server, port } = await serve();
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
const page = await browser.newPage({ viewport: { width: 1320, height: 900 } });
const errors = [];
page.on('pageerror', e => errors.push(e.message));
const url = 'http://localhost:' + port;
const objects = () => page.evaluate(() => Object.values(__qalam.state.objects).flat());
const history = () => page.evaluate(() => [__qalam.state.cursor, __qalam.state.history.length]);
const activeText = () => page.locator('[contenteditable]').textContent();
const button = id => page.locator('#' + id);
const type = text => page.keyboard.insertText(text);
const shortcut = (key, code, shiftKey = false) => page.evaluate(({ key, code, shiftKey }) => {
  const event = new KeyboardEvent('keydown', { key, code, ctrlKey: true, shiftKey, bubbles: true, cancelable: true });
  document.activeElement.dispatchEvent(event);
  return event.defaultPrevented;
}, { key, code, shiftKey });
const arabicUndo = () => shortcut('ئ', 'KeyZ');
const arabicRedo = () => shortcut('ئ', 'KeyZ', true);

try {
  await page.goto(url + '/pdf/');
  await page.click('#emptyBlank');
  await page.waitForSelector('.page-frame');
  await page.click('[data-tool=text]');
  await page.locator('.page-overlay').first().click({ position: { x: 95, y: 90 } });
  await page.waitForSelector('[contenteditable]');
  assert.equal(await button('undoBtn').isDisabled(), true);
  await type('English');
  assert.equal(await button('undoBtn').isEnabled(), true);
  await page.waitForTimeout(800);
  await type(' العربية');
  const mixed = 'English العربية';
  assert.equal(await activeText(), mixed);
  assert.equal(await arabicUndo(), true);
  assert.equal(await activeText(), 'English');
  assert.equal(await arabicRedo(), true);
  assert.equal(await activeText(), mixed);
  await page.keyboard.press('Control+z');
  assert.equal(await activeText(), 'English');
  await button('redoBtn').click();
  assert.equal(await activeText(), mixed);
  await page.click('.contextbar .letter-b');
  assert.equal((await objects())[0].bold, true);
  await button('undoBtn').click();
  assert.equal((await objects())[0].bold, false);
  assert.equal(await activeText(), mixed);
  await page.keyboard.press('Control+y');
  assert.equal((await objects())[0].bold, true);
  await page.click('.edit-done');
  assert.deepEqual(await history(), [1, 2]);
  await arabicUndo();
  assert.equal((await objects()).length, 0);
  await shortcut('غ', 'KeyY');
  assert.equal((await objects())[0].text, mixed);
  assert.equal((await objects())[0].bold, true);
  console.log('PASS localized shortcuts, draft typing and formatting, toolbar undo and redo');

  // No redundant history after looking at existing text or undoing the draft.
  await page.evaluate(async () => {
    const q = __qalam;
    const id = q.state.pages[0].id;
    const obj = q.state.objects[id][0];
    q.select({pageId:id, id:obj.id});
    (await import('/js/viewer.js')).editSelected();
  });
  await page.waitForSelector('[contenteditable]');
  await type(' test');
  await page.keyboard.press('Control+z');
  assert.equal(await activeText(), mixed);
  await page.click('.edit-done');
  assert.deepEqual(await history(), [1, 2]);
  console.log('PASS entering and reverting text edits creates no extra history step');

  // Nudge grouping must be independent of a later style change, even when
  // the user performs the second action before the 350ms nudge timer ends.
  const before = (await objects())[0];
  await page.locator('.obj.t-text').focus();
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowRight');
  assert.equal((await objects())[0].x, before.x + 2);
  await page.click('.contextbar .letter-b');
  await page.waitForFunction(() => !Object.values(__qalam.state.objects).flat()[0].bold);
  await page.keyboard.press('Control+z');
  assert.equal((await objects())[0].bold, true);
  assert.equal((await objects())[0].x, before.x + 2);
  await page.keyboard.press('Control+z');
  assert.equal((await objects())[0].x, before.x);
  await page.keyboard.press('Control+y');
  assert.equal((await objects())[0].x, before.x + 2);
  console.log('PASS nudge grouping, style history and immediate undo');

  // Undo from a live numeric control and redo after focus moves.
  const size = page.locator('.contextbar input[type=number]').first();
  const oldSize = (await objects())[0].size;
  await size.fill(String(oldSize + 7));
  assert.equal((await objects())[0].size, oldSize + 7);
  await arabicUndo();
  assert.equal((await objects())[0].size, oldSize);
  await arabicRedo();
  assert.equal((await objects())[0].size, oldSize + 7);
  console.log('PASS undo after an unblurred number control');

  // Open a real PDF in a second tab and edit an Arabic native block.
  await page.setInputFiles('#fileInput', 'assets/field-notes.pdf');
  await page.waitForFunction(() => __qalam.state.pages.length === 3);
  const original = await page.evaluate(async () => {
    const q = __qalam;
    const pv = q.viewer.pageViews.get(q.state.pages[0].id);
    const v = await import('/js/viewer.js');
    await v.loadPageText(pv);
    const block = pv.blocks.find(b => !b.corrupt && b.dir === 'rtl');
    q.select({pageId:pv.id, block});
    v.editSelected();
    return block.text;
  });
  await page.waitForSelector('[contenteditable]');
  await page.keyboard.press('Control+a');
  await type('النص المعدل');
  await page.waitForTimeout(800);
  await type(' 123');
  // Mobile-style history event while the caret is inside the text.
  await page.locator('[contenteditable]').evaluate(el => el.dispatchEvent(new InputEvent('beforeinput', {
    inputType: 'historyUndo', bubbles: true, cancelable: true,
  })));
  assert.equal(await activeText(), 'النص المعدل');
  await arabicUndo();
  assert.equal(await activeText(), original);
  await page.click('.edit-done');
  assert.deepEqual(await history(), [0, 1]);
  assert.equal((await objects()).length, 0);
  await page.evaluate(async () => (await import('/js/viewer.js')).editSelected());
  await page.waitForSelector('[contenteditable]');
  await page.keyboard.press('Control+a');
  await type('أهلاً وسهلاً');
  await page.click('.edit-done');
  assert.equal((await objects())[0].text, 'أهلاً وسهلاً');
  await arabicUndo();
  assert.equal((await objects()).length, 0);
  await arabicRedo();
  assert.equal((await objects())[0].text, 'أهلاً وسهلاً');
  await page.locator('.doctab').first().click();
  assert.equal((await objects())[0].text, mixed);
  assert.equal((await objects())[0].size, oldSize + 7);
  await page.locator('.doctab').nth(1).click();
  assert.equal((await objects())[0].text, 'أهلاً وسهلاً');
  console.log('PASS PDF native Arabic text, mobile history events and independent tabs');

  // Text inside a shape uses the same history and retains its dimensions.
  await page.evaluate(async () => {
    const q = __qalam, id = q.state.pages[0].id;
    const { makeShape } = await import('/js/objects.js');
    const shape = makeShape({ x: 60, y: 360, w: 100, h: 60 });
    q.state.objects[id].push(shape);
    q.commit({ pageIds: [id] });
    q.select({ pageId: id, id: shape.id });
    (await import('/js/viewer.js')).editSelected();
  });
  await page.waitForSelector('[contenteditable]');
  await type('مرحبا بالعالم '.repeat(15));
  assert((await objects()).find(o => o.type === 'shape').h > 60);
  await arabicUndo();
  assert.equal((await objects()).find(o => o.type === 'shape').h, 60);
  await arabicRedo();
  await page.click('.edit-done');
  assert((await objects()).find(o => o.type === 'shape').text.startsWith('مرحبا'));
  await arabicUndo();
  assert.equal((await objects()).find(o => o.type === 'shape').text, '');
  assert.equal((await objects()).find(o => o.type === 'shape').h, 60);
  console.log('PASS shape text history and geometry');

  const phone = await browser.newPage({ viewport: { width: 360, height: 740 }, hasTouch: true, isMobile: true });
  phone.on('pageerror', e => errors.push(e.message));
  await phone.goto(url + '/pdf/');
  await phone.tap('#emptyBlank');
  await phone.tap('[data-tool=text]');
  await phone.locator('.page-overlay').first().tap({ position: { x: 50, y: 80 } });
  await phone.waitForSelector('[contenteditable]');
  await phone.keyboard.insertText('مرحبا');
  await phone.waitForTimeout(800);
  await phone.keyboard.insertText(' Hello');
  await phone.tap('#undoBtn');
  assert.equal(await phone.locator('[contenteditable]').textContent(), 'مرحبا');
  await phone.tap('#redoBtn');
  assert.equal(await phone.locator('[contenteditable]').textContent(), 'مرحبا Hello');
  await phone.tap('.edit-done');
  await phone.tap('#undoBtn');
  assert.equal(await phone.locator('.obj.t-text').count(), 0);
  await phone.tap('#redoBtn');
  assert.equal(await phone.locator('.obj.t-text').textContent(), 'مرحبا Hello');
  await phone.close();
  console.log('PASS phone touch undo and redo during and after editing');

  assert.deepEqual(errors, []);
} finally {
  await browser.close();
  server.close();
}
