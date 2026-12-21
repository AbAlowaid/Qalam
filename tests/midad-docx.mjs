// Midad .docx files: a rich document survives export and reopening; files made elsewhere open; damaged and hostile files are refused politely.
// The exported package is also checked by an independent reader (tests/tools/check-docx.py with lxml and python-docx) when Python has them.
import { createRequire } from 'node:module';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { serve } from './server.mjs';
const { chromium } = createRequire(import.meta.url)('playwright');
const here = path.dirname(fileURLToPath(import.meta.url));
const { server, port } = await serve();
const base = process.env.WARRAQ_URL || 'http://localhost:' + port;
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
const errors = [];
const ctx = await browser.newContext({ viewport: { width: 1280, height: 800 }, serviceWorkers: 'block' });
await ctx.addInitScript(() => { try { if (!localStorage.getItem('qalam.lang')) { localStorage.setItem('qalam.lang', 'en'); localStorage.setItem('qalam.theme', 'light'); } } catch { /* ignore */ } });
const page = await ctx.newPage();
page.setDefaultTimeout(10000);
page.on('pageerror', e => errors.push(e.message));
page.on('console', m => { if (m.type() === 'error' && !/Failed to load resource/.test(m.text())) errors.push(m.text()); });
await page.goto(base + '/midad/'); await page.waitForSelector('html:not(.boot)');
await page.evaluate(() => midad.create('blank')); await page.waitForSelector('#app[data-view=editor]');
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'midad-docx-'));
const python = process.env.MIDAD_PYTHON || 'python3';
const hasPy = (() => { try { execFileSync(python, ['-I', '-c', 'import lxml'], { stdio: 'pipe' }); return true; } catch { return false; } })();

const RICH = `<p data-st="title" dir="rtl">عنوان المستند</p><p data-st="subtitle" dir="ltr">Subtitle text</p><h1 dir="rtl">عنوان 1</h1><h2 dir="ltr">Heading 2</h2><h3 dir="rtl">Heading 3</h3>
<p dir="rtl" style="text-align:center">فقرة <b>غامقة</b> و<i>مائلة</i> و<u>مسطرة</u> و<s>مشطوبة</s> مع <span style="color:#FF0000">أحمر</span> و<span style="background-color:#FFFF00">تمييز</span> و<span style="font-family:Cairo;font-size:20pt">خط</span> English <sup>sup</sup> <sub>sub</sub> <a href="https://example.com/a?b=1&amp;c=2">رابط</a></p>
<p dir="ltr" style="text-align:end;margin-inline-start:36pt">Right aligned with indent and <b><i>bold italic</i></b></p>
<p dir="ltr" style="text-align:justify;line-height:2;margin-top:12pt;margin-bottom:0pt">Justified double spaced.</p>
<p data-st="quote" dir="rtl">اقتباس</p>
<p dir="rtl" data-list="bullet" data-lvl="0" data-lid="La">بند أول</p><p dir="rtl" data-list="bullet" data-lvl="1" data-lid="La">بند فرعي</p>
<p dir="ltr" data-list="number" data-lvl="0" data-lid="Lb">One</p><p dir="ltr" data-list="number" data-lvl="0" data-lid="Lb">Two</p><p dir="ltr" data-list="number" data-lvl="1" data-lid="Lb">Two a</p>
<p dir="rtl" data-list="number-ar" data-lvl="0" data-lid="Lc">أولاً</p><p dir="rtl" data-list="number-ar" data-lvl="0" data-lid="Lc">ثانياً</p>
<table dir="rtl" data-hdr="1"><colgroup><col style="width:30%"><col style="width:70%"></colgroup><tbody><tr><td style="background-color:#FFE699"><p dir="rtl">رأس</p></td><td><p dir="rtl">Head</p></td></tr><tr><td colspan="2"><p dir="rtl">مدمجة</p></td></tr><tr><td rowspan="2"><p dir="rtl">R</p></td><td><p dir="rtl">x</p></td></tr><tr><td><p dir="rtl">y</p></td></tr></tbody></table>
<p dir="rtl">بعد الجدول</p><hr class="pb"><p dir="ltr">After page break</p>`;
const SETTINGS = { dir: 'rtl', header: '<p dir="rtl" style="text-align:center"><b>ترويسة</b> Header</p>', footer: '<p dir="ltr" style="text-align:right">Page {page} of {pages}</p>', headerFirst: '<p dir="ltr">Cover</p>', footerFirst: '', hfFirst: true, hfSize: 9, page: { size: 'Letter', w: 612, h: 792, landscape: true }, margins: [54, 72, 54, 90] };
const shapeIn = html => {
  const d = new DOMParser().parseFromString('<body>' + html + '</body>', 'text/html').body;
  return [...d.children].map(b => {
    if (b.localName === 'table') return ['table', b.getAttribute('dir'), !!b.getAttribute('data-hdr'), [...b.rows].map(r => [...r.cells].map(c => [c.textContent, c.colSpan, c.rowSpan, (c.getAttribute('style') || '').replace(/\s/g, '')]))];
    if (b.localName === 'hr') return ['pb'];
    return [b.localName, b.getAttribute('data-st'), b.getAttribute('dir'), b.getAttribute('data-list'), b.getAttribute('data-lvl'), b.textContent, [...b.querySelectorAll('b,i,u,s,sup,sub,a')].map(e => e.localName + (e.getAttribute('href') || '') + ':' + e.textContent)];
  });
};
const shape = html => page.evaluate(`(${shapeIn.toString()})(${JSON.stringify(html)})`);

try {
  // ---- round trip ------------------------------------------------------------------------------------------------------
  const bytes = await page.evaluate(async ([h, s]) => {
    const ed = midad.ed; ed.setHTML(h, { ...ed.settings, ...s });
    const { writeDocx } = await import('/midad/js/docx-write.js');
    return Array.from(await writeDocx(ed.page, ed.settings, ed.images, window.JSZip, { title: 'Rich' }));
  }, [RICH, SETTINGS]);
  const file = path.join(tmp, 'rich.docx'); fs.writeFileSync(file, Buffer.from(bytes));
  const original = await page.evaluate(() => midad.ed.serialize());
  const back = await page.evaluate(async arr => {
    const { readDocx } = await import('/midad/js/docx-read.js'); const { Images } = await import('/midad/js/model.js');
    const out = await readDocx(new Uint8Array(arr), window.JSZip, new Images());
    const ed = midad.ed; ed.setContent(out.blocks, { ...out.settings });
    return { html: ed.serialize(), notes: out.notes, settings: out.settings };
  }, bytes);
  assert.deepEqual(back.notes, [], 'our own file raises no fidelity warnings');
  const strip = a => JSON.parse(JSON.stringify(a)).map(x => x);
  const A = await shape(original), B = await shape(back.html);
  assert.equal(B.length, A.length, 'same number of blocks');
  for (let i = 0; i < A.length; i++) assert.deepEqual(strip(B[i]), strip(A[i]), 'block ' + i + ' differs after reopening');
  assert.match(back.html, /color:#FF0000/i); assert.match(back.html, /background-color:#FFFF00/i); assert.match(back.html, /font-size:20pt/); assert.match(back.html, /Cairo/);
  assert.match(back.html, /line-height:2/); assert.match(back.html, /margin-inline-start:36pt/); assert.match(back.html, /text-align:center/);
  const S = back.settings;
  assert.deepEqual([S.dir, S.page.w, S.page.h, S.page.landscape, S.margins], ['rtl', 612, 792, true, [54, 72, 54, 90]]);
  assert.deepEqual([S.header, S.footer, S.headerFirst, S.hfFirst, S.hfSize], [SETTINGS.header, SETTINGS.footer, SETTINGS.headerFirst, true, 9], 'header and footer: text, marks, alignment, direction, page fields, a different first page and size come back');
  console.log('PASS a rich Arabic and English document survives export and reopening');

  // ---- an independent reader accepts the package ------------------------------------------------------------------------
  if (hasPy) {
    const out = execFileSync(python, ['-I', path.join(here, 'tools', 'check-docx.py'), file], { encoding: 'utf8' });
    assert.match(out, /docx structure ok/);
    console.log('PASS independent check of the package:', out.trim().split('\n').join(' | '));
  } else console.log('SKIP independent package check: needs python with lxml (set MIDAD_PYTHON)');

  // ---- a picture, with its size and alternative text -------------------------------------------------------------------------
  const pic = await page.evaluate(async () => {
    const ed = midad.ed; ed.setHTML('<p dir="auto">Before</p><p dir="auto"><br></p>', ed.settings);
    const r = await fetch('/icons/warraq-192.png').catch(() => null);
    const blob = await (r && r.ok ? r.blob() : (await fetch('/icons/midad-192.png')).blob());
    ed.page.lastElementChild.scrollIntoView(); const rg = document.createRange(); rg.selectNodeContents(ed.page.lastElementChild); rg.collapse(true); getSelection().removeAllRanges(); getSelection().addRange(rg);
    await ed.insertImage(new File([blob], 'p.png', { type: 'image/png' }));
    const img = ed.page.querySelector('img'); img.setAttribute('width', '120'); img.setAttribute('alt', 'A blue square');
    const { writeDocx } = await import('/midad/js/docx-write.js');
    const out = await writeDocx(ed.page, ed.settings, ed.images, window.JSZip, { title: 'p' });
    const z = await JSZip.loadAsync(out);
    const media = Object.keys(z.files).filter(n => n.startsWith('word/media/') && !n.endsWith('/'));
    const { readDocx } = await import('/midad/js/docx-read.js'); const { Images } = await import('/midad/js/model.js');
    const imgs = new Images(); const back = await readDocx(out, JSZip, imgs);
    ed.swapImages(imgs); ed.setContent(back.blocks, back.settings);
    const i2 = ed.page.querySelector('img');
    if (i2 && !(i2.complete && i2.naturalWidth)) await new Promise(r => { i2.addEventListener('load', r, { once: true }); setTimeout(r, 2000); });
    return { media, w: i2 && i2.getAttribute('width'), alt: i2 && i2.getAttribute('alt'), shown: i2 && i2.complete && i2.naturalWidth > 0, notes: back.notes };
  });
  assert.equal(pic.media.length, 1, 'the picture is stored once in the package');
  assert.deepEqual([pic.w, pic.alt, pic.shown], ['120', 'A blue square', true], JSON.stringify(pic) + ' size, alternative text and pixels come back');
  console.log('PASS a picture keeps its size and alternative text through export and reopening');

  // ---- files made by other programs ------------------------------------------------------------------------------------
  const importBytes = (name, arr, type = 'application/vnd.openxmlformats-officedocument.wordprocessingml.document') => page.evaluate(async ([name, arr, type]) => {
    document.querySelectorAll('.toast, .dialog').forEach(e => e.remove());
    const { importFile } = await import('/midad/js/files.js');
    const ok = await importFile(midad, new File([new Uint8Array(arr)], name, { type }));
    return { ok, html: ok ? midad.ed.serialize() : null, toast: [...document.querySelectorAll('.toast')].map(t => t.textContent).join('|') };
  }, [name, arr, type]);
  if (hasPy) {
    const gen = path.join(tmp, 'word.docx');
    execFileSync(python, ['-I', '-c', `
import docx, sys
from docx.shared import Pt
d = docx.Document()
d.add_heading('Quarterly report', 1)
p = d.add_paragraph('Plain ')
r = p.add_run('bold'); r.bold = True
p.add_run(' and '); r2 = p.add_run('italic'); r2.italic = True
d.add_paragraph('First', style='List Bullet'); d.add_paragraph('Second', style='List Bullet')
d.add_paragraph('One', style='List Number'); d.add_paragraph('Two', style='List Number')
t = d.add_table(rows=2, cols=2); t.style = 'Table Grid'
t.cell(0,0).text = 'a'; t.cell(0,1).text = 'b'; t.cell(1,0).text = 'c'; t.cell(1,1).text = 'd'
t.cell(0,0).merge(t.cell(0,1))
d.add_paragraph('مرحبا بالعالم')
d.save(sys.argv[1])`, gen]);
    const r = await importBytes('word.docx', [...fs.readFileSync(gen)]);
    assert(r.ok, 'a document written by python-docx opens: ' + r.toast);
    assert.match(r.html, /<h1[^>]*>(<span[^>]*>)?Quarterly report/, 'the Heading 1 style becomes a heading, keeping the look the file gave it'); assert.match(r.html, /<b>bold<\/b>/); assert.match(r.html, /<i>italic<\/i>/);
    assert.equal((r.html.match(/data-list="bullet"/g) || []).length, 2); assert.equal((r.html.match(/data-list="number"/g) || []).length, 2);
    assert.match(r.html, /<table/); assert.match(r.html, /colspan="2"/); assert.match(r.html, /مرحبا بالعالم/);
    console.log('PASS a document written by python-docx opens with headings, marks, lists, a merged table and Arabic');
  }
  // a minimal package built by hand: styles, a hyperlink field, a right-to-left paragraph with the jc swap, a floating picture note
  const hand = await page.evaluate(async () => {
    const z = new JSZip();
    z.file('[Content_Types].xml', '<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>');
    z.file('_rels/.rels', '<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>');
    z.file('word/document.xml', '<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>' +
      '<w:p><w:pPr><w:bidi/><w:jc w:val="left"/></w:pPr><w:r><w:rPr><w:rtl/></w:rPr><w:t>نص عربي</w:t></w:r></w:p>' +
      '<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> HYPERLINK "https://example.com/" </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>site</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r><w:r><w:t xml:space="preserve"> after</w:t></w:r></w:p>' +
      '<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> HYPERLINK "javascript:alert(1)" </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>unsafe</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>' +
      '<w:p><w:r><w:t>Footnote here</w:t></w:r><w:r><w:footnoteReference w:id="2"/></w:r></w:p>' +
      '<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr></w:body></w:document>');
    return Array.from(await z.generateAsync({ type: 'uint8array' }));
  });
  const h = await importBytes('hand.docx', hand);
  assert(h.ok, 'a hand-made package opens: ' + h.toast);
  assert.match(h.html, /<p[^>]*dir="rtl"[^>]*text-align:start/, 'Word counts jc left and right from the reading direction, so left in a right-to-left paragraph is its start');
  assert.match(h.html, /<a href="https:\/\/example\.com\/">site<\/a> after/);
  assert(!/javascript:/.test(h.html) && /unsafe/.test(h.html), 'an unsafe link keeps its text and loses its address');
  assert.match(h.toast, /things? (is|are) handled differently/, 'dropped content is reported');
  await page.click('.toast button');
  await page.waitForSelector('.dialog');
  assert.match(await page.textContent('.dialog'), /Footnotes and endnotes are not kept/, 'and the details say what was dropped');
  await page.keyboard.press('Escape');
  console.log('PASS a hand-made package: direction swap, links, unsafe links and an honest loss notice');

  // ---- damaged and hostile files -----------------------------------------------------------------------------------------
  const before = await page.evaluate(() => midad.meta && midad.meta.id);
  const junk = await importBytes('junk.docx', [1, 2, 3, 4, 5]);
  assert.equal(junk.ok, false); assert.match(junk.toast, /Could not open this file/);
  const noDoc = await page.evaluate(async () => { const z = new JSZip(); z.file('hello.txt', 'hi'); return Array.from(await z.generateAsync({ type: 'uint8array' })); });
  assert.equal((await importBytes('nodoc.docx', noDoc)).ok, false);
  const badXml = await page.evaluate(async () => { const z = new JSZip(); z.file('word/document.xml', '<w:document><w:body><w:p>'); return Array.from(await z.generateAsync({ type: 'uint8array' })); });
  assert.equal((await importBytes('bad.docx', badXml)).ok, false);
  const entity = await page.evaluate(async () => { const z = new JSZip(); z.file('word/document.xml', '<?xml version="1.0"?><!DOCTYPE x [<!ENTITY a "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"><!ENTITY b "&a;&a;&a;&a;&a;&a;&a;&a;&a;&a;&a;&a;&a;&a;&a;&a;">]><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>&b;&b;&b;</w:t></w:r></w:p></w:body></w:document>'); return Array.from(await z.generateAsync({ type: 'uint8array' })); });
  const ent = await importBytes('entity.docx', entity);
  assert.equal(ent.ok, false, 'XML with a DTD is refused before parsing');
  assert.equal(await page.evaluate(() => midad.meta.id), before, 'refusing XML preserves the active document');
  // a package that claims to hold far more than it should is refused before it is inflated
  const bomb = await page.evaluate(async () => {
    const z = new JSZip(); z.file('word/document.xml', '<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>' + '<w:p><w:r><w:t>x</w:t></w:r></w:p>'.repeat(10) + '</w:body></w:document>');
    z.file('word/media/big.bin', new Uint8Array(1024));
    const u8 = await z.generateAsync({ type: 'uint8array', compression: 'DEFLATE' });
    // raise the declared uncompressed size of the media entry in both the local header and the central directory
    const dv = new DataView(u8.buffer); const huge = 3e9 >>> 0; let n = 0;
    for (let i = 0; i < u8.length - 4; i++) { const sig = dv.getUint32(i, true); if (sig === 0x04034b50) { const nameLen = dv.getUint16(i + 26, true); const name = new TextDecoder().decode(u8.subarray(i + 30, i + 30 + nameLen)); if (name.endsWith('big.bin')) { dv.setUint32(i + 22, huge, true); n++; } } if (sig === 0x02014b50) { const nameLen = dv.getUint16(i + 28, true); const name = new TextDecoder().decode(u8.subarray(i + 46, i + 46 + nameLen)); if (name.endsWith('big.bin')) { dv.setUint32(i + 24, huge, true); n++; } } }
    return { arr: Array.from(u8), patched: n };
  });
  assert.equal(bomb.patched, 2);
  const bb = await importBytes('bomb.docx', bomb.arr);
  assert.equal(bb.ok, false, 'a package declaring gigabytes is refused');
  assert.equal(await page.evaluate(() => midad.meta && midad.meta.id), before, 'refused files leave the open document alone');
  for (const bad of ['old.doc', 'old.rtf', 'old.odt']) assert.equal((await importBytes(bad, [1, 2, 3])).ok, false);
  const unsupported = await importBytes('legacy.doc', [1, 2, 3]);
  assert.match(unsupported.toast, /Save it as DOCX first/, 'unsupported formats are explained');
  console.log('PASS damaged, oversized and unsupported files are refused and the open document is untouched');
} catch (e) { console.error(e); process.exitCode = 1; }
console.log(errors.length ? 'ERRORS:\n' + errors.join('\n') : 'no console errors');
if (errors.length) process.exitCode = 1;
fs.rmSync(tmp, { recursive: true, force: true });
await browser.close(); server.close();
