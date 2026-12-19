// Large-workbook timings: node tests/bench-large.mjs [rows] [--budget]   (prints a table; with --budget exits 1 when an operation is much slower than it should be)
import { createRequire } from 'module';
const require = createRequire(import.meta.url);
const JSZip = require('../vendor/jszip.min.js');
const { Doc } = await import('../sheets/js/engine/doc.js'); await import('../sheets/js/engine/doc-ops.js');
const { writeXlsx } = await import('../sheets/js/engine/xlsx-write.js'); const { readXlsx } = await import('../sheets/js/engine/xlsx-read.js');
const { parseCsv } = await import('../sheets/js/engine/csv.js'); const { docFromMatrix } = await import('../sheets/js/files.js').catch(() => ({}));
const BUDGET = process.argv.includes('--budget'); const N = +process.argv.find(a => /^\d+$/.test(a)) || (BUDGET ? 20000 : 200000);
const rows = []; const names = ['Riyadh', 'جدة', 'Dubai', 'القاهرة', 'Amman', 'مكة'];
rows.push(['ID', 'City', 'Qty', 'Price', 'Total', 'Date', 'Lookup', 'Flag']);
for (let i = 1; i <= N; i++) rows.push([String(i), names[i % 6], String((i * 7) % 100), String(((i * 13) % 5000) / 10), `=C${i + 1}*D${i + 1}`, `2024-${String(1 + (i % 12)).padStart(2, '0')}-${String(1 + (i % 28)).padStart(2, '0')}`, `=IF(C${i + 1}>50,"high","low")`, i % 3 ? 'TRUE' : 'FALSE']);
const T = {}; const time = async (k, f) => { const t = performance.now(); const r = await f(); T[k] = Math.round(performance.now() - t); console.log(String(T[k]).padStart(7), 'ms ', k); return r; };
const doc = await time('paste ' + N + ' rows x 8 cols (' + (N * 8 / 1e6).toFixed(2) + 'M cells)', () => { const d = new Doc(); const sh = d.wb.sheets[0]; d.setMatrix(sh, 0, 0, rows); return d; });
const sh = doc.wb.sheets[0];
await time('full recalculation', () => { doc.calc.rebuild(); doc.calc.recalc([], true); });
await time('edit one input (dependents recalc)', () => doc.setInput(sh, 5, 2, '99'));
await time('SUM over a whole column', () => { doc.setInput(sh, 0, 9, '=SUM(E:E)'); });
await time('COUNTIF / SUMIF over 200k rows', () => { doc.setInput(sh, 0, 10, '=COUNTIF(B:B,"Riyadh")'); doc.setInput(sh, 0, 11, '=SUMIF(B:B,"Dubai",E:E)'); });
await time('XLOOKUP in 1,000 rows', () => { for (let r = 1; r <= 1000; r++) doc.setInput(sh, r, 12, `=XLOOKUP(A${r + 1},A:A,E:E)`); });
await time('sort by city then total', () => doc.sortRange(sh, { r1: 0, c1: 0, r2: N, c2: 7 }, [{ col: 1, asc: true }, { col: 4, asc: false }], true));
await time('undo the sort', () => doc.undo());
await time('find "Dubai"', () => doc.find(sh, 'Dubai', {}));
await time('insert 1 row at top (references shift)', () => doc.insertLines(sh, 'row', 1, 1));
await time('undo insert', () => doc.undo());
await time('delete a column', () => doc.deleteLines(sh, 'col', 7, 1));
await time('undo delete', () => doc.undo());
const bytes = await time('export .xlsx', () => writeXlsx(doc, JSZip));
await time('reopen .xlsx', () => readXlsx(bytes, JSZip));
console.log('rows:', N); console.table(T);
if (BUDGET) {
  // generous ceilings (about 4x what a normal laptop needs) so slow machines pass and real regressions do not
  const ceil = { paste: 4000, 'full recalculation': 2000, 'XLOOKUP in 1,000 rows': 4000, 'sort by city then total': 5000, 'undo the sort': 4000, 'insert 1 row at top (references shift)': 4000, 'delete a column': 4000, 'export .xlsx': 3000, 'reopen .xlsx': 3000 };
  const bad = Object.entries(T).filter(([k, v]) => Object.entries(ceil).some(([p, max]) => k.startsWith(p) && v > max));
  if (bad.length) { console.error('SLOW:', bad.map(([k, v]) => k + ' ' + v + ' ms').join('; ')); process.exit(1); }
  console.log('PASS ' + N + '-row workbook operations are within budget');
}
console.log('xlsx size', (bytes.length / 1e6).toFixed(1), 'MB; heap', Math.round(process.memoryUsage().heapUsed / 1e6), 'MB');
