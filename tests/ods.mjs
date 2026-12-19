// OpenDocument spreadsheets open with their values, formulas, dates, merges and widths; built by hand, no other library.
import { createRequire } from 'node:module';
import assert from 'node:assert/strict';
const require = createRequire(import.meta.url);
const JSZip = require(process.env.JSZIP || '../vendor/jszip.min.js');
const { readOds, convertFormula } = await import('../sheets/js/engine/ods-read.js');
const NS = 'xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0"';
const content = `<?xml version="1.0" encoding="UTF-8"?><office:document-content ${NS}><office:automatic-styles><style:style style:name="co1" style:family="table-column"><style:table-column-properties style:column-width="3cm"/></style:style></office:automatic-styles><office:body><office:spreadsheet>
<table:table table:name="Sales"><table:table-column table:style-name="co1" table:number-columns-repeated="2"/><table:table-column/>
<table:table-row><table:table-cell office:value-type="string"><text:p>Item</text:p></table:table-cell><table:table-cell office:value-type="string"><text:p>Qty</text:p></table:table-cell><table:table-cell office:value-type="string"><text:p>اليوم</text:p></table:table-cell></table:table-row>
<table:table-row><table:table-cell office:value-type="string"><text:p>Tea &amp; milk</text:p></table:table-cell><table:table-cell office:value-type="float" office:value="4"><text:p>4</text:p></table:table-cell><table:table-cell office:value-type="date" office:date-value="2024-03-09"><text:p>2024-03-09</text:p></table:table-cell></table:table-row>
<table:table-row table:number-rows-repeated="2"><table:table-cell office:value-type="string"><text:p>Coffee</text:p></table:table-cell><table:table-cell office:value-type="float" office:value="6"><text:p>6</text:p></table:table-cell><table:table-cell office:value-type="percentage" office:value="0.25"><text:p>25%</text:p></table:table-cell></table:table-row>
<table:table-row><table:table-cell office:value-type="string"><text:p>Total</text:p></table:table-cell><table:table-cell table:formula="of:=SUM([.B2:.B4])" office:value-type="float" office:value="16"><text:p>16</text:p></table:table-cell><table:table-cell table:formula="of:=IF([.B5]&gt;10;&quot;big; ok&quot;;&quot;small&quot;)" office:value-type="string" office:string-value="big; ok"><text:p>big; ok</text:p></table:table-cell></table:table-row>
<table:table-row><table:table-cell table:number-columns-spanned="2" table:number-rows-spanned="1" office:value-type="string"><text:p>Merged</text:p></table:table-cell><table:covered-table-cell/><table:table-cell office:value-type="boolean" office:boolean-value="true"><text:p>TRUE</text:p></table:table-cell></table:table-row>
<table:table-row table:number-rows-repeated="1048000"><table:table-cell table:number-columns-repeated="16384"/></table:table-row>
</table:table>
<table:table table:name="Other sheet"><table:table-row><table:table-cell table:formula="of:=SUM([$Sales.B2:.B4])+[$'Other sheet'.B2]" office:value-type="float" office:value="10"><text:p>10</text:p></table:table-cell><table:table-cell office:value-type="float" office:value="5"><text:p>5</text:p></table:table-cell></table:table-row></table:table>
</office:spreadsheet></office:body></office:document-content>`;
const zip = new JSZip(); zip.file('mimetype', 'application/vnd.oasis.opendocument.spreadsheet'); zip.file('content.xml', content);
const doc = await readOds(await zip.generateAsync({ type: 'uint8array' }), JSZip);
const [s1, s2] = doc.wb.sheets; const d = (s, r, c) => doc.display(s, r, c).text;
assert.deepEqual(doc.wb.sheets.map(s => s.name), ['Sales', 'Other sheet']);
assert.deepEqual([d(s1, 0, 0), d(s1, 1, 0), d(s1, 0, 2)], ['Item', 'Tea & milk', 'اليوم']);
assert.equal(d(s1, 1, 2), '2024-03-09'); assert.equal(d(s1, 2, 2), '25%'); assert.equal(d(s1, 3, 2), '25%', 'repeated rows are kept');
assert.equal(s1.getCell(4, 1).v, 16); assert.equal(s1.getCell(4, 1).f, 'SUM(B2:B4)', 'range converted to A1 form');
assert.equal(s1.getCell(4, 2).f, 'IF(B5>10,"big; ok","small")', 'semicolons separate arguments, but not inside text');
assert.equal(s1.colSize.get(0), 113); assert.equal(s1.colSize.get(1), 113);
assert.deepEqual(s1.merges, [{ r1: 5, c1: 0, r2: 5, c2: 1 }]); assert.equal(s1.getCell(5, 2).v, true);
assert.equal(s2.getCell(0, 0).f, "SUM(Sales!B2:B4)+'Other sheet'!B2", 'sheet references'); assert.equal(doc.display(s2, 0, 0).text, '10');
assert.ok(s1.extent().r < 20, 'a million empty rows are not read');
s1.cells.size; doc.setInput(s1, 1, 1, '40'); assert.equal(s1.getCell(4, 1).v, 52, 'formulas stay live');
assert.equal(convertFormula('of:=[.A1]+1'), 'A1+1'); assert.equal(convertFormula('1+1'), null);
assert.ok(doc.importNotes.length >= 1);
console.log('PASS .ods opens with values, formulas, dates, merges and widths');
