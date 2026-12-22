// Contract tests for the isolated desktop PDF editor. No disk permissions or
// native dialog automation are needed here. The host holds binary snapshots.
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { serve } from './server.mjs';
const { chromium } = createRequire(import.meta.url)('playwright');
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
const { server, port } = await serve();
const errors = [];
try {
  for (const locale of ['en', 'ar']) {
    const page = await browser.newPage({
      locale, viewport: { width: 1400, height: 940 },
      colorScheme: locale === 'ar' ? 'dark' : 'light', serviceWorkers: 'block',
    });
    page.setDefaultTimeout(8000);
    page.on('pageerror', err => errors.push(err.message));
    await page.addInitScript(() => {
      if (location.pathname !== '/pdf/') return;
      window.events = [];
      window.warraqDesktop = {
        register(api) { window.api = api; },
        loaded(name) { events.push(['loaded', name]); },
        changed(name) { events.push(['changed', name]); },
        save() { events.push(['save']); },
        pick() { events.push(['pick']); },
        home() { events.push(['home']); },
        async export(blob, name) { events.push(['export', name, blob.size]); return true; },
      };
    });
    await page.goto('http://localhost:' + port + '/');
    const fresh = async () => {
      await page.evaluate(() => {
        const editor = document.createElement('iframe');
        editor.style.cssText = 'position:fixed;inset:0;width:100%;height:100%;border:none;z-index:100';
        editor.src = '/pdf/';
        document.body.replaceChildren(editor);
      });
      const frame = await (await page.waitForSelector('iframe')).contentFrame();
      await frame.waitForFunction(() => !!window.api);
      return frame;
    };
    let editor = await fresh();
    await editor.evaluate(() => api.create());
    assert.equal(await editor.locator('#docTabs').isVisible(), false);
    assert.equal(await editor.locator('#downloadBtn').innerText(), locale === 'ar' ? 'حفظ المشروع' : 'Save project');
    await editor.click('[data-tool=text]');
    await editor.locator('.page-overlay').first().click({ position: { x: 110, y: 80 } });
    await editor.waitForSelector('[contenteditable]');
    await page.keyboard.insertText('وَرَّاق Warraq');
    await editor.evaluate(async () => { parent.record = new parent.Blob([await api.snapshot()]); });
    assert.equal(await editor.evaluate(() => document.activeElement.isContentEditable), true);
    assert.equal(await editor.evaluate(() => events.at(-1)[0]), 'changed');
    editor = await fresh();
    await editor.evaluate(() => api.restore(parent.record));
    assert.equal(await editor.evaluate(() => Object.values(__qalam.state.objects)[0][0].text), 'وَرَّاق Warraq');
    await editor.click('#downloadBtn');
    await editor.click('#openBtn');
    await editor.click('.topbar .brand');
    assert.deepEqual(await editor.evaluate(() => events.slice(-3).map(e => e[0])), ['save', 'pick', 'home']);
    assert.deepEqual(await editor.evaluate(async () => {
      const saving = api.save();
      const thumbs = await import('/js/thumbs.js');
      thumbs.addBlankAfter(0);
      const file = await saving;
      api.saved(file.name);
      const pdf = await PDFLib.PDFDocument.load(await file.arrayBuffer());
      return [pdf.getPageCount(), __qalam.state.pages.length, (await import('/js/store.js')).isDirty()];
    }), [1, 2, true]);
    await page.keyboard.press('Control+z');
    await page.keyboard.press('Control+y');
    assert.equal(await editor.evaluate(() => __qalam.state.pages.length), 2);
    editor = await fresh();
    assert.equal(await editor.evaluate(async () => {
      try { await api.restore(parent.record.slice(0, -1)); } catch { return !__qalam.state.pages.length; }
      return false;
    }), true);
    await editor.evaluate(async () => {
      const file = new File([await (await fetch('/assets/field-notes.pdf')).blob()], 'النشرة.PDF');
      await api.open(file);
      const s = __qalam.state, p = s.pages[0];
      parent.count = s.pages.length;
      const { addAsset, commit } = await import('/js/store.js');
      const { makeImage } = await import('/js/objects.js');
      const bytes = new Uint8Array(await (await fetch('/icons/icon-192.png')).arrayBuffer());
      const asset = addAsset(bytes, 'image/png', 192, 192);
      s.objects[p.id].push(makeImage({ asset }));
      p.rot = 90;
      commit({ structure: true });
      parent.record = new parent.Blob([await api.snapshot()]);
    });
    editor = await fresh();
    assert.deepEqual(await editor.evaluate(async () => {
      await api.restore(parent.record);
      const s = __qalam.state;
      const file = await api.save();
      const doc = await PDFLib.PDFDocument.load(await file.arrayBuffer());
      api.saved('out.pdf');
      return [events[0], doc.getPageCount() === parent.count, s.assets.size, s.docs.size,
        doc.getPage(0).getRotation().angle, file.type, (await import('/js/store.js')).isDirty()];
    }), [['loaded', 'النشرة.PDF'], true, 1, 1, 90, 'application/pdf', false]);
    await page.close();
    console.log('PASS', locale, 'Qalam frame lifecycle, draft recovery, stale save, binary sources, PDF reopen');
  }
  assert.deepEqual(errors, []);
} finally {
  await browser.close();
  server.close();
}
