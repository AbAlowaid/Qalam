// Minbar and PowerPoint files: export is checked by two independent readers (lxml and python-pptx) and by reading it back;
// files written by python-pptx are imported; damaged, oversized and unsupported files are refused without touching the open deck.
import { createRequire } from 'node:module';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { serve } from './server.mjs';
const { chromium } = createRequire(import.meta.url)('playwright');
const { server, port } = await serve();
const base = process.env.WARRAQ_URL || 'http://localhost:' + port;
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
const errors = [];
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'minbar-pptx-'));
const python = process.env.MIDAD_PYTHON || 'python3';
const hasPy = (() => { try { execFileSync(python, ['-c', 'import lxml, pptx'], { stdio: 'ignore' }); return true; } catch { return false; } })();
const ctx = await browser.newContext({ viewport: { width: 1280, height: 800 }, serviceWorkers: 'block', acceptDownloads: true });
await ctx.addInitScript(() => { try { if (!localStorage.getItem('qalam.lang')) { localStorage.setItem('qalam.lang', 'en'); localStorage.setItem('qalam.theme', 'light'); } } catch { /* ignore */ } });
const page = await ctx.newPage();
page.setDefaultTimeout(10000);
page.on('pageerror', e => errors.push(e.message));
page.on('console', m => { if (m.type() === 'error' && !/Failed to load resource/.test(m.text())) errors.push(m.text()); });
const ready = () => page.waitForSelector('html:not(.boot)');
const importBytes = (bytes, name) => page.evaluate(async ([arr, name]) => {
  const { importFile } = await import('/minbar/js/files.js');
  const before = minbar.meta && minbar.meta.id;
  const ok = await importFile(minbar, new File([new Uint8Array(arr)], name));
  await new Promise(r => setTimeout(r, 300));
  return { ok, same: (minbar.meta && minbar.meta.id) === before, toast: [...document.querySelectorAll('.toast')].map(t => t.textContent).join('|') };
}, [[...bytes], name]);
const deckInfo = () => page.evaluate(async () => {
  const M = await import('/minbar/js/model.js'); const d = minbar.ed.deck;
  return { dir: d.dir, size: d.size, slides: d.slides.map(s => ({ notes: s.notes, hide: !!s.hide, trans: s.trans, objs: s.objs.map(o => ({ k: o.k, x: o.x, y: o.y, w: o.w, h: o.h, rot: o.rot || 0, text: o.tx && o.k !== 'table' ? M.textOf(o.tx) : '', rows: o.rows ? o.rows.map(r => r.map(c => ({ cs: c.cs, rs: c.rs, merged: !!c.merged, text: c.p.map(M.paraText).join('\n') }))) : undefined, bu: o.tx && o.tx.p && o.tx.p[0] && o.tx.p[0].bu })) })) };
});

try {
  await page.goto(base + '/minbar/'); await ready();
  await page.evaluate(() => minbar.create('blank')); await page.waitForSelector('#app[data-view=editor]');

  // ---- a rich deck, exported and checked ----------------------------------------------------------------------------
  const png = await (await fetch(base + '/icons/minbar-192.png')).arrayBuffer();
  await page.evaluate(async arr => {
    const ed = minbar.ed;
    ed.setDirection('rtl');
    ed.patch([ed.slide.objs[0].id], o => { o.tx.p = [{ r: [{ t: 'عرض الربع الأول ' }, { t: 'Q1 review', b: true, c: '#C0392B' }] }]; });
    ed.patch([ed.slide.objs[1].id], o => { o.tx.p = [{ r: [{ t: 'نقطة أولى' }], bu: 'dot' }, { r: [{ t: 'Second point' }], bu: 'num', lv: 1 }]; });
    ed.setNotes('Speaker note · ملاحظة المتحدث');
    ed.setSlides({ trans: 'fade' });
    ed.addSlide('titleOnly');
    ed.patch([ed.slide.objs[0].id], o => { o.tx.p = [{ r: [{ t: 'Numbers' }] }]; });
    const tb = ed.insertTable(3, 3);
    ed.patch([tb.id], t => { t.rows[1][0].cs = 2; t.rows[1][1].merged = true; t.rows[1][0].p = [{ r: [{ t: 'merged' }] }]; t.rows[0][0].p = [{ r: [{ t: 'Item' }] }]; });
    const sh = ed.insertShape('round'); ed.patch([sh.id], o => { o.rot = 15; o.tx.p = [{ r: [{ t: 'Rounded' }] }]; });
    ed.insertLine('arrow');
    const file = new File([new Uint8Array(arr)], 'logo.png', { type: 'image/png' });
    await ed.insertImage(file);
    ed.addSlide('blank'); ed.setSlides({ hide: true });
    ed.goSlide(0);
  }, [...new Uint8Array(png)]);
  const original = await deckInfo();
  const bytes = await page.evaluate(async () => { const { writePptx } = await import('/minbar/js/pptx-write.js'); return [...await writePptx(minbar.ed.deck, minbar.ed.images, window.JSZip, { title: 'Review' })]; });
  const file = path.join(tmp, 'rich.pptx'); fs.writeFileSync(file, Buffer.from(bytes));
  if (hasPy) {
    const exp = path.join(tmp, 'expect.json');
    fs.writeFileSync(exp, JSON.stringify({ slides: 3, size: [12192000, 6858000], rtl: true, table: true, picture: true, hidden: true, trans: true, notes: 'Speaker note', text: ['Q1 review', 'نقطة أولى', 'Second point', 'merged', 'Rounded', 'Numbers'] }));
    const out = (() => { try { return execFileSync(python, ['-I', path.join(import.meta.dirname, 'tools/check-pptx.py'), file, exp], { encoding: 'utf8' }); } catch (e) { return String(e.stdout || e.message); } })();
    assert.equal(out.trim(), 'OK', 'lxml and python-pptx accept the exported file:\n' + out);
    console.log('PASS the exported file passes the lxml and python-pptx checks');
  } else console.log('SKIP python checks (python with lxml and python-pptx not found)');

  // ---- reading it back ----------------------------------------------------------------------------------------------
  await page.evaluate(() => minbar.goHome()); await page.waitForSelector('#app[data-view=home]');
  const r = await importBytes(bytes, 'rich.pptx');
  assert(r.ok, 'the exported file opens again: ' + r.toast);
  await page.waitForSelector('#app[data-view=editor]');
  const back = await deckInfo();
  assert.equal(back.dir, 'rtl'); assert.deepEqual(back.size, original.size);
  assert.equal(back.slides.length, 3);
  assert.equal(back.slides[0].notes, original.slides[0].notes, 'notes survive');
  assert.equal(back.slides[0].trans, 'fade', 'transition survives');
  assert.equal(back.slides[2].hide, true, 'a hidden slide stays hidden');
  for (let i = 0; i < 3; i++) {
    const a = original.slides[i].objs.filter(o => o.k !== 'line'), b = back.slides[i].objs.filter(o => o.k !== 'line');
    assert.equal(b.length, a.length, 'slide ' + (i + 1) + ' keeps its objects');
    a.forEach((o, j) => {
      assert.equal(b[j].k, o.k); assert.equal(b[j].text, o.text, 'text of ' + o.k);
      for (const k of ['x', 'y', 'w', 'h']) assert(Math.abs(b[j][k] - o[k]) < 1, `${o.k}.${k}: ${b[j][k]} vs ${o[k]}`);
      assert(Math.abs(b[j].rot - o.rot) < 0.5, 'rotation');
      if (o.rows) assert.deepEqual(b[j].rows, o.rows, 'table cells and merges survive');
    });
  }
  assert.equal(back.slides[1].objs.filter(o => o.k === 'line').length, 1, 'the arrow survives');
  assert.equal(back.slides[1].objs.filter(o => o.k === 'image').length, 1, 'the picture survives');
  console.log('PASS the exported file reads back unchanged');

  // ---- files from another writer --------------------------------------------------------------------------------------
  if (hasPy) {
    const dir = path.join(tmp, 'foreign');
    execFileSync(python, ['-I', path.join(import.meta.dirname, 'tools/make-pptx.py'), dir]);
    await page.evaluate(() => minbar.goHome()); await page.waitForSelector('#app[data-view=home]');
    const plain = await importBytes(fs.readFileSync(path.join(dir, 'plain.pptx')), 'plain.pptx');
    assert(plain.ok, 'a python-pptx file opens'); assert.match(plain.toast, /handled differently|بشكل مختلف/, 'the chart is reported, not hidden');
    await page.waitForSelector('#app[data-view=editor]');
    const d = await deckInfo();
    assert.deepEqual(d.size, [960, 540], 'a 13.333 in slide is 960 × 540 pt'); assert.equal(d.slides.length, 3);
    assert.equal(d.slides[0].notes, 'Say hello. ثم رحب بالحضور.');
    assert(d.slides[0].objs.some(o => o.text === 'مراجعة سنوية'), 'Arabic text arrives');
    const table = d.slides[1].objs.find(o => o.k === 'table');
    assert(table.rows[1][0].cs === 2 && table.rows[1][1].merged, 'a merged table cell stays merged');
    assert(d.slides[1].objs.some(o => o.k === 'image'), 'the picture arrives'); assert(Math.abs(d.slides[1].objs.find(o => o.text === 'Rounded').rot - 10) < 0.5, 'rotation arrives');
    await page.evaluate(() => minbar.goHome()); await page.waitForSelector('#app[data-view=home]');
    const rtl = await importBytes(fs.readFileSync(path.join(dir, 'rtl.pptx')), 'rtl.pptx');
    assert(rtl.ok); await page.waitForSelector('#app[data-view=editor]');
    assert.equal((await deckInfo()).dir, 'rtl', 'an Arabic file opens right to left');
    console.log('PASS files written by python-pptx open with their text, tables, pictures and notes');
  }

  // ---- damaged, oversized and unsupported files leave the open deck alone ------------------------------------------------
  await page.evaluate(() => minbar.goHome()); await page.waitForSelector('#app[data-view=home]');
  await page.evaluate(() => minbar.create('pitch')); await page.waitForSelector('#app[data-view=editor]');
  const keep = await page.evaluate(() => minbar.meta.id);
  for (const [name, data, what] of [
    ['empty.pptx', Buffer.alloc(0), 'an empty file'],
    ['text.pptx', Buffer.from('this is not a zip'), 'a file that is not a zip'],
    ['cut.pptx', Buffer.from(bytes).subarray(0, 1500), 'a truncated file'],
    ['old.ppt', Buffer.from([0xD0, 0xCF, 0x11, 0xE0, 1, 2, 3]), 'the old binary format'],
    ['keynote.key', Buffer.from('PK'), 'a Keynote file'],
  ]) {
    await page.evaluate(() => document.querySelectorAll('.toast').forEach(t => t.remove()));
    const res = await importBytes(data, name);
    assert.equal(res.ok, false, what + ' is refused');
    assert(res.same, what + ' leaves the open presentation alone');
    assert(res.toast.length > 5, what + ' explains why: ' + res.toast);
  }
  const noSlides = await page.evaluate(async () => {
    const zip = new window.JSZip(); zip.file('[Content_Types].xml', '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"/>'); zip.file('hello.txt', 'x');
    return [...await zip.generateAsync({ type: 'uint8array' })];
  });
  const ns = await importBytes(noSlides, 'zip.pptx'); assert.equal(ns.ok, false, 'a zip without a presentation is refused'); assert(ns.same);
  // a package with far too many parts is refused instead of being unpacked
  const many = await page.evaluate(async () => { const zip = new window.JSZip(); zip.file('[Content_Types].xml', '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"/>'); for (let i = 0; i < 6100; i++) zip.file('ppt/slides/s' + i + '.xml', '<a/>'); return [...await zip.generateAsync({ type: 'uint8array' })]; });
  const mr = await importBytes(many, 'many.pptx'); assert.equal(mr.ok, false, 'a package with thousands of parts is refused'); assert(mr.same);
  assert.equal(await page.evaluate(() => minbar.meta.id), keep);
  console.log('PASS damaged and unsupported files are refused with a reason');

  // ---- outlines --------------------------------------------------------------------------------------------------------
  await page.evaluate(() => minbar.goHome()); await page.waitForSelector('#app[data-view=home]');
  const out = await importBytes(Buffer.from('# Plan\n- one\n- two\n\n# Next\n- text line\n'), 'plan.md');
  assert(out.ok); await page.waitForSelector('#app[data-view=editor]');
  const o = await deckInfo();
  assert.equal(o.slides.length, 2, 'each heading starts a slide'); assert.match(o.slides[0].objs.map(x => x.text).join('|'), /Plan/);
  const outline = await page.evaluate(async () => { const f = await import('/minbar/js/files.js'); return f.deckToOutline ? f.deckToOutline(minbar.ed.deck) : ''; });
  assert.match(outline, /Plan/); assert.match(outline, /one/);
  console.log('PASS text outlines');
} catch (e) { console.error(e); process.exitCode = 1; }
console.log(errors.length ? 'ERRORS:\n' + errors.join('\n') : 'no console errors');
if (errors.length) process.exitCode = 1;
fs.rmSync(tmp, { recursive: true, force: true });
await browser.close(); server.close();
