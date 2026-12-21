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
    const importedChart = await page.evaluate(() => minbar.ed.deck.slides[2].objs.find(o => o.k === 'chart')?.chart);
    assert(importedChart, 'a supported PowerPoint chart is imported as a chart');
    assert.equal(importedChart.type, 'column');
    assert.deepEqual(importedChart.categories, ['A', 'B']);
    assert.deepEqual(importedChart.series.map(s => [s.name, s.values]), [['S', [1, 2]]]);
    await page.evaluate(() => minbar.ed.goSlide(2));
    await page.waitForSelector('.ob-chart svg');
    assert.match(await page.locator('.ob-chart svg').first().textContent(), /A/);
    const chartBytes = await page.evaluate(async () => {
      const { writePptx } = await import('/minbar/js/pptx-write.js');
      return [...await writePptx(minbar.ed.deck, minbar.ed.images, window.JSZip)];
    });
    const chartFile = path.join(tmp, 'chart-roundtrip.pptx');
    fs.writeFileSync(chartFile, Buffer.from(chartBytes));
    execFileSync(python, ['-I', '-c', 'from pptx import Presentation; import sys, zipfile, io; p=Presentation(sys.argv[1]); c=next(s.chart for s in p.slides[2].shapes if s.has_chart); assert list(c.series[0].values)==[1,2]; assert [v.label for v in c.plots[0].categories]==["A","B"]; assert c.series[0].name=="S"; w=zipfile.ZipFile(io.BytesIO(c.part.chart_workbook.xlsx_part.blob)); assert "xl/worksheets/sheet1.xml" in w.namelist()', chartFile]);
    await page.evaluate(() => minbar.goHome()); await page.waitForSelector('#app[data-view=home]');
    assert((await importBytes(chartBytes, 'chart-roundtrip.pptx')).ok);
    await page.waitForSelector('#app[data-view=editor]');
    const reimportedChart = await page.evaluate(() => minbar.ed.deck.slides[2].objs.find(o => o.k === 'chart')?.chart);
    assert.deepEqual(reimportedChart, importedChart, 'chart data survives export and reopening');
    const extra = await page.evaluate(async () => {
      const M = await import('/minbar/js/model.js');
      const { writePptx } = await import('/minbar/js/pptx-write.js');
      const ed = minbar.ed;
      ed.goSlide(ed.count - 1);
      ed.addSlide('blank');
      ['bar', 'line', 'pie', 'donut'].forEach((type, i) => {
        const circular = type === 'pie' || type === 'donut';
        const cats = ['=1+1', 'الربع الثاني', 'C'];
        const series = [{ name: 'Group A', values: circular ? [1, 2, 3] : [-5, null, 8], color: '#123456' }];
        if (!circular) series.push({ name: 'Group B', values: [-2, -3, 4], color: '#AA2233' });
        ed.add(M.chartObj({ type, title: 'Test ' + type, categories: cats, series, legend: 'bottom', grid: !circular, stacked: type === 'bar', xTitle: circular ? '' : 'X', yTitle: circular ? '' : 'Y' }, 25 + i % 2 * 460, 15 + Math.floor(i / 2) * 258, 440, 245));
      });
      return {
        data: ed.slide.objs.map(o => o.chart),
        bytes: [...await writePptx(ed.deck, ed.images, window.JSZip)],
      };
    });
    const chartsFile = path.join(tmp, 'chart-types.pptx');
    fs.writeFileSync(chartsFile, Buffer.from(extra.bytes));
    execFileSync(python, ['-I', '-c', 'from pptx import Presentation; import sys, zipfile, io; p=Presentation(sys.argv[1]); cs=[s.chart for s in p.slides[-1].shapes if s.has_chart]; assert len(cs)==4; assert list(cs[0].series[0].values)==[-5,None,8]; assert list(cs[1].series[1].values)==[-2,-3,4]; assert [v.label for v in cs[2].plots[0].categories]==["=1+1","الربع الثاني","C"]; assert list(cs[3].series[0].values)==[1,2,3]; w=zipfile.ZipFile(io.BytesIO(cs[0].part.chart_workbook.xlsx_part.blob)); assert b"<f>" not in w.read("xl/worksheets/sheet1.xml")', chartsFile]);
    await page.evaluate(() => minbar.goHome()); await page.waitForSelector('#app[data-view=home]');
    assert((await importBytes(extra.bytes, 'chart-types.pptx')).ok);
    await page.waitForSelector('#app[data-view=editor]');
    assert.deepEqual(await page.evaluate(() => minbar.ed.deck.slides.at(-1).objs.map(o => o.chart)), extra.data);
    console.log('PASS editable chart and embedded workbook round-trip');
    await page.evaluate(() => minbar.goHome()); await page.waitForSelector('#app[data-view=home]');
    const rtl = await importBytes(fs.readFileSync(path.join(dir, 'rtl.pptx')), 'rtl.pptx');
    assert(rtl.ok); await page.waitForSelector('#app[data-view=editor]');
    assert.equal((await deckInfo()).dir, 'rtl', 'an Arabic file opens right to left');
    console.log('PASS files written by python-pptx open with their text, tables, pictures and notes');

    const fidelity = fs.readFileSync(path.join(dir, 'fidelity.pptx'));
    await page.evaluate(() => minbar.goHome()); await page.waitForSelector('#app[data-view=home]');
    assert((await importBytes(fidelity, 'fidelity.pptx')).ok);
    await page.waitForSelector('#app[data-view=editor]');
    const checkFidelity = async () => {
      const data = await page.evaluate(async () => {
        const M = await import('/minbar/js/model.js');
        const { renderSlide, bgCss } = await import('/minbar/js/render.js');
        const { deck, images } = minbar.ed;
        const slide = deck.slides[0];
        const rendered = renderSlide(slide, deck, { mode: 'present', images });
        document.body.append(rendered);
        const cell = [...rendered.querySelectorAll('td')].map(td => {
          const st = getComputedStyle(td.querySelector('.txi span'));
          return [st.fontSize, st.color, st.fontWeight, st.fontStyle, st.fontFamily.split(',')[0].replace(/"/g, ''), getComputedStyle(td).backgroundColor, getComputedStyle(td.querySelector('.txi')).paddingLeft];
        });
        const box = slide.objs.find(o => o.tx && M.textOf(o.tx) === 'Filled text box');
        const arrow = slide.objs.find(o => o.name === 'Gradient arrow');
        const stops = [...rendered.querySelectorAll('[data-id="' + arrow.id + '"] linearGradient stop')].map(stop => stop.getAttribute('stop-color'));
        const connector = slide.objs.find(o => o.name === 'Rotated connector');
        const group = slide.objs.find(o => o.name === 'Grouped rectangle');
        rendered.remove();
        const second = deck.slides[1];
        const masterAccent = second.objs.find(o => o.name === 'Second master accent');
        const title = deck.slides[2].objs.find(o => o.ph === 'title');
        const titleRun = title.tx.p[0].r[0];
        return { cell, box: box.k, arrow: { flip: arrow.fx, stops }, connector: connector.rot, group: [group.x, group.y, group.w, group.h, group.rot], second: [M.resolveColor(masterAccent.fill, deck.colors), bgCss(second, deck)], third: [title.tx.ins[0], title.tx.va, titleRun.z || title.tx.z, titleRun.b ?? title.tx.b] };
      });
      assert.deepEqual(data.cell, [
        ['13px', 'rgb(17, 34, 51)', '400', 'italic', 'Arial', 'rgba(0, 0, 0, 0)', '3px'],
        ['28px', 'rgb(170, 34, 51)', '700', 'normal', 'Arial', 'rgba(0, 0, 0, 0)', '22px'],
        ['21px', 'rgb(34, 119, 68)', '400', 'normal', 'Georgia', 'rgba(0, 0, 0, 0)', '3px'],
        ['18px', 'rgb(51, 68, 170)', '700', 'italic', 'Georgia', 'rgba(0, 0, 0, 0)', '22px'],
      ], 'each cell retains its own defaults, transparency and margins');
      assert.equal(data.box, 'text', 'a filled text box remains a text box');
      assert.deepEqual(data.arrow, { flip: true, stops: ['#112233', '#EEFFAA'] }, 'gradient colors and shape flip survive');
      assert.equal(data.connector, 45, 'rotated connectors keep their angle');
      assert.deepEqual(data.group.map(Math.round), [540, 36, 144, 72, 90], 'rotated grouped shapes keep their visual positions');
      assert.deepEqual(data.second, ['#9C2466', '#6C7E90'], 'each slide resolves its own master and theme');
      assert.deepEqual(data.third, [25, 'b', 35, true], 'title formatting and insets inherit from the layout');
    };
    await checkFidelity();
    const savedFidelity = await page.evaluate(async () => {
      const { writePptx } = await import('/minbar/js/pptx-write.js');
      return [...await writePptx(minbar.ed.deck, minbar.ed.images, window.JSZip)];
    });
    await page.evaluate(() => minbar.goHome()); await page.waitForSelector('#app[data-view=home]');
    assert((await importBytes(savedFidelity, 'fidelity-roundtrip.pptx')).ok);
    await page.waitForSelector('#app[data-view=editor]');
    await checkFidelity();
    console.log('PASS table cell formatting, text boxes, gradient fills, flips and rotated groups round-trip');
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
