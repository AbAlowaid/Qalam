// Files from other programs: node tests/xlsx-compat.mjs
// Builds small workbooks the way Excel and other writers do and checks what Daftar keeps, converts or reports.
import { createRequire } from 'module'; import assert from 'assert/strict';
const require = createRequire(import.meta.url); const JSZip = require('../vendor/jszip.min.js');
const { Doc } = await import('../sheets/js/engine/doc.js'); await import('../sheets/js/engine/doc-ops.js');
const { readXlsx } = await import('../sheets/js/engine/xlsx-read.js'); const { writeXlsx } = await import('../sheets/js/engine/xlsx-write.js');
const NS = 'xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"';
const REL = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships';
let n = 0; const ok = async (name, fn) => { try { await fn(); n++; } catch (e) { e.message = name + ': ' + e.message; throw e; } };

async function make({ date1904 = false, extra = {}, sheet2 = false } = {}) {
  const z = new JSZip();
  z.file('[Content_Types].xml', '<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/></Types>');
  z.file('_rels/.rels', `<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="${REL}/officeDocument" Target="xl/workbook.xml"/></Relationships>`);
  z.file('xl/workbook.xml', `<?xml version="1.0"?><workbook ${NS}><workbookPr${date1904 ? ' date1904="1"' : ''}/><sheets><sheet name="Data" sheetId="1" r:id="rId1"/></sheets><definedNames><definedName name="Qty">Data!$B$2:$B$4</definedName></definedNames></workbook>`);
  z.file('xl/_rels/workbook.xml.rels', `<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="${REL}/worksheet" Target="worksheets/sheet1.xml"/></Relationships>`);
  z.file('xl/styles.xml', `<?xml version="1.0"?><styleSheet ${NS}><fonts count="1"><font><sz val="11"/><name val="Calibri"/></font></fonts><fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills><borders count="1"><border/></borders><cellStyleXfs count="1"><xf/></cellStyleXfs><cellXfs count="3"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/><xf numFmtId="14" fontId="0" fillId="0" borderId="0" applyNumberFormat="1"/><xf numFmtId="2" fontId="0" fillId="0" borderId="0" applyNumberFormat="1"/></cellXfs></styleSheet>`);
  z.file('xl/sharedStrings.xml', `<?xml version="1.0"?><sst ${NS} count="5" uniqueCount="5"><si><t>Item</t></si><si><t>Qty</t></si><si><r><rPr><b/><sz val="11"/></rPr><t xml:space="preserve">Hello </t></r><r><rPr><i/></rPr><t>world</t></r></si><si><t>A</t></si><si><t>B</t></si></sst>`);
  z.file('xl/worksheets/sheet1.xml', `<?xml version="1.0"?><worksheet ${NS}><sheetData>
    <row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1" t="s"><v>1</v></c><c r="C1" t="s"><v>0</v></c></row>
    <row r="2"><c r="A2" t="s"><v>3</v></c><c r="B2"><v>5</v></c><c r="C2" s="1"><v>43996</v></c></row>
    <row r="3"><c r="A3" t="s"><v>4</v></c><c r="B3"><v>7</v></c><c r="C3" s="1"><v>44012</v></c></row>
    <row r="4"><c r="A4" t="inlineStr"><is><t>Inline مرحبا</t></is></c><c r="B4"><v>0</v></c></row>
    <row r="5"><c r="A5" t="s"><v>2</v></c><c r="B5"><f>SUM(Sales[Qty])</f><v>12</v></c><c r="C5"><f>SUM(Qty)</f><v>12</v></c></row>
    </sheetData>${extra.protect ? '<sheetProtection sheet="1" objects="1"/>' : ''}${extra.table === false ? '' : '<tableParts count="1"><tablePart r:id="rId1"/></tableParts>'}</worksheet>`);
  if (extra.table !== false) {
    z.file('xl/worksheets/_rels/sheet1.xml.rels', `<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="${REL}/table" Target="../tables/table1.xml"/></Relationships>`);
    z.file('xl/tables/table1.xml', `<?xml version="1.0"?><table ${NS} id="1" name="Sales" displayName="Sales" ref="A1:B4" totalsRowShown="0"><autoFilter ref="A1:B4"/><tableColumns count="2"><tableColumn id="1" name="Item"/><tableColumn id="2" name="Qty"/></tableColumns><tableStyleInfo name="TableStyleMedium9" showFirstColumn="0" showLastColumn="0" showRowStripes="1" showColumnStripes="0"/></table>`);
  }
  for (const f of extra.files || []) z.file(f, '<x/>');
  return z.generateAsync({ type: 'uint8array' });
}

await ok('1904 workbooks keep their days', async () => {
  const d = await readXlsx(await make({ date1904: true }), JSZip); const s = d.wb.sheets[0];
  assert.equal(s.getCell(1, 2).v, 45458, '43996 in the 1904 system is 15 June 2024'); assert.equal(s.getCell(2, 2).v, 45474);
  assert.equal(d.wb.props.date1904, false); assert.equal(d.display(s, 1, 2, {}).text.length > 0, true);
  assert.equal(s.getCell(1, 1).v, 5, 'plain numbers are not shifted'); assert(d.importNotes.some(x => /1904/.test(x.en) && /1904/.test(x.ar)), 'the person is told');
  const out = await JSZip.loadAsync(await writeXlsx(d, JSZip)); assert(!/date1904/.test(await out.file('xl/workbook.xml').async('string')), 'saved in the 1900 system');
  const again = await readXlsx(await writeXlsx(d, JSZip), JSZip); assert.equal(again.wb.sheets[0].getCell(1, 2).v, 45458, 'a second save does not shift again'); assert.equal(again.importNotes.length > 0 && again.importNotes.some(x => /1904/.test(x.en)), false);
  const plain = await readXlsx(await make(), JSZip); assert.equal(plain.wb.sheets[0].getCell(1, 2).v, 43996, '1900 workbooks are untouched'); assert(!plain.importNotes.some(x => /1904/.test(x.en)));
});

await ok('Excel Tables stay tables: structured references survive recalculation and saving', async () => {
  const d = await readXlsx(await make(), JSZip); const t = d.wb.tables.get('SALES');
  assert(t && t.r1 === 0 && t.r2 === 3 && t.c1 === 0 && t.c2 === 1 && t.headers && !t.totals && t.style === 'TableStyleMedium9', JSON.stringify(t));
  d.calc.rebuild(); d.calc.recalc([], true); assert.equal(d.wb.sheets[0].getCell(4, 1).v, 12, 'SUM(Sales[Qty]) still works after a full recalculation');
  d.setInput(d.wb.sheets[0], 1, 1, '10'); assert.equal(d.wb.sheets[0].getCell(4, 1).v, 17);
  const bytes = await writeXlsx(d, JSZip); const z = await JSZip.loadAsync(bytes); const tx = await z.file('xl/tables/table1.xml').async('string');
  assert(/ref="A1:B4"/.test(tx) && /name="Sales"/.test(tx) && /tableColumn id="2" name="Qty"/.test(tx) && /TableStyleMedium9/.test(tx) && /showRowStripes="1"/.test(tx));
  assert(/<tableParts count="1"><tablePart r:id="rId\d+"\/><\/tableParts>/.test(await z.file('xl/worksheets/sheet1.xml').async('string')));
  assert(/spreadsheetml\.table\+xml/.test(await z.file('[Content_Types].xml').async('string')));
  const back = await readXlsx(bytes, JSZip); assert(back.wb.tables.get('SALES')); assert.equal(back.wb.sheets[0].getCell(4, 1).v, 17);
  // a table with unusable headers is saved as a plain range instead of a file Excel must repair
  const e = new Doc(); const es = e.wb.sheets[0]; e.setInput(es, 0, 0, '2024'); e.setInput(es, 0, 1, 'Qty'); e.setInput(es, 1, 0, 'x'); e.setInput(es, 1, 1, '1');
  e.wb.tables.set('T1', { name: 'T1', sheet: es.id, r1: 0, c1: 0, r2: 1, c2: 1, headers: true, totals: false, style: '' });
  const ez = await JSZip.loadAsync(await writeXlsx(e, JSZip)); assert.equal(ez.file('xl/tables/table1.xml'), null);
});

await ok('other writers: inline strings, rich text, and a notice for what is not kept', async () => {
  const d = await readXlsx(await make({ extra: { protect: true, files: ['xl/pivotTables/pivotTable1.xml', 'xl/vbaProject.bin', 'xl/threadedComments/threadedComment1.xml', 'xl/externalLinks/externalLink1.xml', 'xl/slicers/slicer1.xml'] } }), JSZip); const s = d.wb.sheets[0];
  assert.equal(s.getCell(3, 0).v, 'Inline مرحبا', 'inline string'); assert.equal(s.getCell(4, 0).v, 'Hello world', 'rich text runs join into one string');
  const all = d.importNotes.map(x => x.en).join(' | '); for (const k of ['Sheet protection', 'PivotTables', 'Macros', 'Threaded comments', 'Links to other workbooks', 'Slicers', 'mixed fonts']) assert(all.includes(k), k + ' is reported: ' + all);
  assert(d.importNotes.every(x => x.en && x.ar), 'every note has both languages');
  assert.equal((await readXlsx(await make(), JSZip)).importNotes.some(x => /protection|Macros/.test(x.en)), false, 'no notice when nothing is lost');
});
console.log(`xlsx-compat: ${n} checks passed`);
