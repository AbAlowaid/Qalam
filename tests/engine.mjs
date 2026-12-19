// Daftar engine checks (no browser): node tests/engine.mjs
import { createRequire } from 'module'; import assert from 'assert/strict';
const require = createRequire(import.meta.url);
const JSZip = require('../vendor/jszip.min.js');
const { Doc } = await import('../sheets/js/engine/doc.js'); await import('../sheets/js/engine/doc-ops.js');
const { formatValue } = await import('../sheets/js/engine/numfmt.js');
const { writeXlsx } = await import('../sheets/js/engine/xlsx-write.js'); const { readXlsx } = await import('../sheets/js/engine/xlsx-read.js');
const { parseCsv, decodeBytes } = await import('../sheets/js/engine/csv.js');
let n = 0; const ok = (name, fn) => { fn(); n++; };

const d = new Doc(); const sh = d.wb.sheets[0];
const put = (a, t) => { const m = /([A-Z]+)(\d+)/.exec(a); d.setInput(sh, +m[2] - 1, m[1].charCodeAt(0) - 65, t); };
const val = a => { const m = /([A-Z]+)(\d+)/.exec(a); const c = sh.getCell(+m[2] - 1, m[1].charCodeAt(0) - 65); return c ? c.v : null; };
[10, 20, 30, 40, 50].forEach((v, i) => put('A' + (i + 1), String(v))); ['apple', 'banana', 'cherry', 'apple', 'date'].forEach((v, i) => put('B' + (i + 1), v));

ok('arithmetic and precedence', () => { put('D1', '=-2^2'); put('D2', '=2^3^2'); put('D3', '="a"&1+2'); assert.equal(val('D1'), 4); assert.equal(val('D2'), 64); assert.equal(val('D3'), 'a3'); });
ok('aggregates', () => { put('D1', '=SUM(A1:A5)'); put('D2', '=AVERAGE(A:A)'); put('D3', '=COUNTIF(B1:B5,"apple")'); put('D4', '=SUMIFS(A1:A5,B1:B5,"apple",A1:A5,">5")'); assert.deepEqual([val('D1'), val('D2'), val('D3'), val('D4')], [150, 30, 2, 50]); });
ok('lookup', () => { put('D1', '=XLOOKUP("banana",B1:B5,A1:A5)'); put('D2', '=INDEX(A1:A5,MATCH("date",B1:B5,0))'); put('D3', '=VLOOKUP("cherry",B1:B5,1,FALSE)'); assert.deepEqual([val('D1'), val('D2'), val('D3')], [20, 50, 'cherry']); });
ok('errors', () => { put('D1', '=1/0'); put('D2', '=IFERROR(1/0,"x")'); put('D3', '=NOPE(1)'); assert.equal(val('D1').code, '#DIV/0!'); assert.equal(val('D2'), 'x'); assert.equal(val('D3').code, '#NAME?'); });
ok('dependencies recalculate', () => { put('D1', '=SUM(A1:A5)'); put('A1', '100'); assert.equal(val('D1'), 240); });
ok('spill and block', () => { put('F1', '=SORT(A1:A5)'); assert.equal(val('F1'), 20); assert.equal(val('F5'), 100); put('F3', 'x'); assert.equal(val('F1').code, '#SPILL!'); });
ok('LET and LAMBDA', () => { put('H1', '=LET(x,5,y,x*2,x+y)'); put('H2', '=LAMBDA(x,x*3)(4)'); assert.equal(val('H1'), 15); assert.equal(val('H2'), 12); });
ok('cycles', () => { put('J1', '=J2+1'); put('J2', '=J1+1'); assert.equal(val('J1').code, '#CIRC!'); });
ok('Arabic and Hijri helpers', () => { put('K1', '=SPELLNUMBER(1250.5,"ar","SAR")'); put('K2', '=HIJRIYEAR(DATE(2024,1,1))'); put('K3', '=HIJRIDATE(1445,6,19)-DATE(2024,1,1)'); assert.equal(val('K1'), 'فقط ألف ومئتان وخمسون ريالاً وخمسون هللةً لا غير'); assert.equal(val('K2'), 1445); assert.equal(val('K3'), 0); });
ok('number formats', () => { const f = (v, c, o) => formatValue(v, c, o).text; assert.equal(f(1234567, '#,##0'), '1,234,567'); assert.equal(f(1234567, '0.00,,"M"'), '1.23M'); assert.equal(f(0.256, '0.0%'), '25.6%'); assert.equal(f(45292, 'yyyy-mm-dd'), '2024-01-01'); assert.equal(f(45292, '[$-hijri]dd/mm/yyyy'), '19/06/1445'); assert.equal(f(1.5, '# ?/?'), '1 1/2'); assert.equal(f(1234.5, '#,##0.00', { arabicDigits: true }), '١٬٢٣٤٫٥٠'); });
ok('insert rows shifts references; undo restores', () => { put('M1', '=SUM(A1:A5)'); d.insertLines(sh, 'row', 1, 2); assert.equal(sh.getCell(0, 12).f, 'SUM(A1:A7)'); d.undo(); assert.equal(sh.getCell(0, 12).f, 'SUM(A1:A5)'); });
ok('copy paste adjusts relative references', () => { put('N1', '=A1*2'); const p = d.copyPayload(sh, { r1: 0, c1: 13, r2: 0, c2: 13 }); d.pastePayload(sh, 4, 13, p); assert.equal(sh.getCell(4, 13).f, 'A5*2'); });
ok('autofill series', () => { put('P1', '1'); put('P2', '2'); d.fillRange(sh, { r1: 0, c1: 15, r2: 1, c2: 15 }, { r1: 0, c1: 15, r2: 4, c2: 15 }, 'down'); assert.deepEqual([2, 3, 4].map(i => sh.getCell(i, 15).v), [3, 4, 5]); put('Q1', 'يناير'); d.fillRange(sh, { r1: 0, c1: 16, r2: 0, c2: 16 }, { r1: 0, c1: 16, r2: 2, c2: 16 }, 'down'); assert.equal(sh.getCell(2, 16).v, 'مارس'); });

// xlsx round trip
ok('xlsx round trip', async () => {});
const style = d.wb.styles; d.styleRange(sh, [{ r1: 0, c1: 0, r2: 0, c2: 1 }], { b: true, bg: '#2F7D5B', nf: '#,##0.00' });
sh.charts.push({ id: 'c', type: 'column', title: 'T', anchor: { r: 8, c: 8, dx: 0, dy: 0 }, w: 400, h: 240, series: [{ name: 'Sheet1!$A$1', cats: 'Sheet1!$B$1:$B$5', vals: 'Sheet1!$A$1:$A$5' }] });
const bytes = await writeXlsx(d, JSZip); const back = await readXlsx(bytes, JSZip); const s2 = back.wb.sheets[0];
assert.equal(s2.getCell(0, 3).f, 'SUM(A1:A5)'); assert.equal(s2.getCell(0, 3).v, 240); assert.equal(back.wb.styles.get(s2.styleAt(0, 0)).b, true); assert.equal(s2.charts.length, 1); assert.equal(s2.charts[0].series[0].vals, "Sheet1!$A$1:$A$5"); n++;

// cell notes survive XLSX export and import, including Arabic text, line breaks and markup-like characters
{
  const nd = new Doc(); const ns = nd.wb.sheets[0]; nd.setInput(ns, 0, 0, '1');
  ns.notes.set(0 * 16384 + 0, { text: 'Check <this> & "that"\nسطر ثانٍ' }); ns.notes.set(4 * 16384 + 2, { text: 'Second', author: 'Sara' });
  const bytes = await writeXlsx(nd, JSZip); const zip = await JSZip.loadAsync(bytes);
  for (const part of ['xl/comments1.xml', 'xl/drawings/vmlDrawing1.vml']) assert.ok(zip.file(part), part + ' is written');
  assert.match(await zip.file('[Content_Types].xml').async('string'), /spreadsheetml\.comments\+xml/); assert.match(await zip.file('xl/worksheets/sheet1.xml').async('string'), /<legacyDrawing r:id=/);
  const back = await readXlsx(bytes, JSZip); const bn = back.wb.sheets[0].notes;
  assert.equal(bn.get(0).text, 'Check <this> & "that"\nسطر ثانٍ'); assert.equal(bn.get(4 * 16384 + 2).text, 'Second'); assert.equal(bn.get(4 * 16384 + 2).author, 'Sara'); assert.equal(bn.size, 2);
  // Excel puts the author in a bold first run; it must not leak into the note
  const z2 = await JSZip.loadAsync(bytes);
  z2.file('xl/comments1.xml', '<?xml version="1.0"?><comments xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><authors><author>Ali</author></authors><commentList><comment ref="B2" authorId="0"><text><r><rPr><b/><sz val="9"/></rPr><t>Ali:</t></r><r><rPr><sz val="9"/></rPr><t xml:space="preserve">\nملاحظة </t></r><r><t>مهمة</t></r></text></comment></commentList></comments>');
  const ex = await readXlsx(await z2.generateAsync({ type: 'uint8array' }), JSZip); const en = ex.wb.sheets[0].notes;
  assert.deepEqual([...en], [[1 * 16384 + 1, { text: 'ملاحظة مهمة', author: 'Ali' }]]);
  n += 3;
}

// map chart: countries match by English or Arabic name, ISO code and alias; Excel gets a column chart
{
  const { loadWorld, matchCountry, normalizeName } = await import('../sheets/js/geo/match.js');
  const world = await loadWorld(); assert.ok(world.countries.length > 150);
  const code = v => (matchCountry(v) || [])[0];
  assert.deepEqual(['Saudi Arabia', 'السعودية', 'المملكة العربية السعودية', 'SA', 'KSA', 'sau'].map(code), ['SA', 'SA', 'SA', 'SA', 'SA', 'SA']);
  assert.deepEqual(['United States', 'USA', 'US', 'الولايات المتحدة'].map(code), ['US', 'US', 'US', 'US']);
  assert.deepEqual(['UK', 'United Kingdom', 'Great Britain', 'UAE', 'Dominican Republic', 'Democratic Republic of the Congo', 'Congo (Kinshasa)', 'Côte d’Ivoire', 'Czech Republic', 'south sudan', 'مصر', 'اليابان'].map(code), ['GB', 'GB', 'GB', 'AE', 'DO', 'CD', 'CD', 'CI', 'CZ', 'SS', 'EG', 'JP']);
  assert.equal(matchCountry('Narnia'), null); assert.equal(matchCountry(''), null); assert.equal(matchCountry(null), null);
  assert.equal(normalizeName('  Côte d’Ivoire. '), normalizeName("cote d'ivoire")); assert.equal(normalizeName('المملكة'), normalizeName('المملكه'));
  const md = new Doc(); const ms = md.wb.sheets[0]; md.setInput(ms, 0, 0, 'France'); md.setInput(ms, 0, 1, '5');
  ms.charts.push({ id: 'm1', type: 'map', title: 'Users', series: [{ name: 'Users', cats: 'A1:A1', vals: 'B1:B1' }], anchor: { r: 2, c: 2 }, w: 360, h: 240 });
  const mz = await JSZip.loadAsync(await writeXlsx(md, JSZip));
  const chartXml = await mz.file('xl/charts/chart1.xml').async('string');
  assert.match(chartXml, /<c:barChart>/); assert.doesNotMatch(chartXml, /scatterChart/);
  n += 3;
}

// csv
const csv = parseCsv('a;b;c\r\n1;"x;y";3\r\n'); assert.deepEqual(csv.rows, [['a', 'b', 'c'], ['1', 'x;y', '3']]); n++;
assert.equal(decodeBytes(new Uint8Array([0xC7, 0xE1, 0xDA, 0xD1, 0xC8, 0xED, 0xC9, 0xC7, 0xC7, 0xC7, 0xC7, 0xC7, 0xC7, 0xC7, 0xC7, 0xC7, 0xC7, 0xC7])).startsWith('العربية'), true); n++;
// imported styles and links are sanitised
const st = d.wb.styles; const bad = st.get(st.intern({ c: '"><img src=x onerror=alert(1)>', bg: 'red;position:fixed', fn: 'Arial";x:y', b: true, bl: JSON.stringify({ s: 'thin', c: '"><b>' }) })); assert.deepEqual(bad, { b: true }); const okS = st.get(st.intern({ c: '#12ab34', fn: 'Cairo' })); assert.equal(okS.c, '#12ab34'); assert.equal(okS.fn, 'Cairo'); n++;

// dependency graph and lookups behave the same after the range-group and hash-index changes
{
  const g = new Doc(); const gs = g.wb.sheets[0]; const gp = (a, t) => { const m = /([A-Z]+)(\d+)/.exec(a); g.setInput(gs, +m[2] - 1, m[1].charCodeAt(0) - 65, t); }; const gv = a => { const m = /([A-Z]+)(\d+)/.exec(a); const c = gs.getCell(+m[2] - 1, m[1].charCodeAt(0) - 65); return c ? c.v : null; };
  // many formulas share one range; editing a cell inside it updates all of them
  for (let i = 1; i <= 200; i++) { gp('A' + i, String(i)); gp('B' + i, 'Item' + (i % 40)); }
  for (let i = 1; i <= 50; i++) gp('D' + i, `=SUM($A:$A)+${i}`);
  assert.equal(gv('D1'), 20101); gp('A7', '1000'); assert.equal(gv('D1'), 21094); assert.equal(gv('D50'), 21143);
  gp('D1', 'text'); gp('A8', '0'); assert.equal(gv('D2'), 21087, 'readers of the column follow an edit inside it');
  // moving many cells at once (sort) keeps the totals right, and so does undoing it
  g.sortRange(gs, { r1: 0, c1: 0, r2: 199, c2: 1 }, [{ col: 1, asc: true }], false); assert.equal(gv('D50'), 21135);
  g.undo(); assert.equal(gv('D50'), 21135, 'undo of the sort keeps the total'); assert.equal(gv('D2'), 21087);
  // removing the readers leaves the others working
  for (let i = 1; i <= 25; i++) gp('D' + i, ''); gp('A9', '10'); assert.equal(gv('D50'), 21135 - 9 + 10);
  // a formula inside the range it reads is circular, but other readers of that range still calculate
  gp('F1', '=SUM(F:F)'); assert.equal(gv('F1').code, '#CIRC!'); gp('G1', '=SUM(A:A)'); assert.equal(typeof gv('G1'), 'number');
  // exact lookups on long lists: first and last match, case-insensitive text, numbers are not text, not found
  const h = new Doc(); const hs = h.wb.sheets[0];
  for (let i = 0; i < 700; i++) { h.setInput(hs, i, 0, i % 3 === 0 ? 'Key' + (i % 50) : String(i)); h.setInput(hs, i, 1, String(i * 10)); }
  h.run('lookups', () => {
    ['=XLOOKUP("KEY7",A1:A700,B1:B700)', '=XLOOKUP("key7",A1:A700,B1:B700,"none",0,-1)', '=XLOOKUP(5,A1:A700,B1:B700)', '=XLOOKUP("5",A1:A700,B1:B700,"none")', '=MATCH("nope",A1:A700,0)', '=XLOOKUP("Key0",A:A,B:B)', '=XLOOKUP(5,A:A,B:B)', '=VLOOKUP("key49",A1:B700,2,FALSE)']
      .forEach((f, k) => h.setInput(hs, k, 3, f));
  });
  const hv = k => hs.getCell(k, 3).v;
  assert.equal(hv(0), 570, 'first match, case-insensitive'); assert.equal(hv(1), 6570, 'search from the last'); assert.equal(hv(2), 50, 'number 5 finds the number');
  assert.equal(hv(3), 'none', 'text "5" is not the number 5'); assert.equal(hv(4).code, '#N/A'); assert.equal(hv(5), 0, 'whole-column lookup'); assert.equal(hv(6), 50); assert.equal(hv(7), 990, "VLOOKUP exact, case-insensitive");
  n++;
}
// find and replace: every sheet, regular expressions with capture groups, plain text is literal, one undo step
{
  const f = new Doc(); const a = f.wb.sheets[0]; const b = f.addSheet('Second'); const c = f.addSheet('Third');
  const put = (sh, r, col, t) => f.setInput(sh, r, col, t);
  put(a, 0, 0, 'Price USD 5'); put(a, 1, 0, 'usd only'); put(b, 0, 0, 'Total USD'); put(c, 0, 0, 'نص USD عربي'); put(a, 2, 0, '=A1&"!"'); put(a, 3, 0, 'order-123'); put(b, 1, 0, 'order-456');
  let hits = f.find(null, 'usd', {}); assert.equal(hits.length, 5, 'finds across all three sheets, ignoring case, including a formula whose result shows the text');
  assert.equal(f.find(a, 'usd', {}).length, 3, 'one sheet only when asked');
  const before = f.wb.sheets.map(s => [...s.cells].map(([k, x]) => k + ':' + x.v).join());
  assert.equal(f.replaceIn(hits, 'usd', '$&$1', {}), 4, 'the formula result is not text to replace'); assert.equal(a.getCell(0, 0).v, 'Price $&$1 5', 'plain text replacement is literal');
  assert.equal(c.getCell(0, 0).v, 'نص $&$1 عربي', 'Arabic text around the match is kept');
  f.undo(); assert.deepEqual(f.wb.sheets.map(s => [...s.cells].map(([k, x]) => k + ':' + x.v).join()), before, 'all sheets come back with one undo');
  hits = f.find(null, '^order-(\\d+)$', { regex: true }); assert.equal(hits.length, 2);
  assert.equal(f.replaceIn(hits, '^order-(\\d+)$', 'No. $1', { regex: true }), 2); assert.equal(a.getCell(3, 0).v, 'No. 123'); assert.equal(b.getCell(1, 0).v, 'No. 456', 'capture groups work');
  assert.deepEqual(f.find(null, '(', { regex: true }), [], 'an invalid pattern finds nothing and does not throw');
  // formulas are matched only when asked, and a spilled result is never overwritten
  assert.equal(f.find(a, 'A1&', { inFormulas: true }).length, 1); assert.equal(f.find(a, 'A1&', {}).length, 0);
  const sp = new Doc(); const ss = sp.wb.sheets[0]; sp.setInput(ss, 0, 0, '=SEQUENCE(3,1,1,1)');
  const sh = sp.find(null, '2', {}); assert.equal(sh.length, 1); assert.equal(sp.replaceIn(sh, '2', '9', {}), 0); assert.equal(ss.getCell(1, 0).v, 2, 'a spilled cell is left to its formula');
  n++;
}
console.log(`engine: ${n} checks passed`);
