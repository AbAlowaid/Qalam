// Pivot tables. A pivot is written as ordinary formulas (SUMIFS, COUNTIFS and friends) on its own sheet, so it
// updates when the data's values change, opens the same way in Excel, and is one undo step. "Refresh" re-reads the
// source to pick up new rows and new groups.
import { Doc } from './engine/doc.js';
import { parseRange, rangeName, colName, compareValues, quoteSheet, isErr } from './engine/values.js';
import { normRange } from './engine/model.js';
import { t, isAr } from './i18n.js';
import { dialog, toast } from './ui-kit.js';
import { el } from './util.js';

void Doc;
const FNS = [['sum', 'Sum', 'مجموع'], ['count', 'Count', 'عدد'], ['average', 'Average', 'متوسط'], ['min', 'Min', 'الأدنى'], ['max', 'Max', 'الأعلى']];
const fnLabel = fn => { const f = FNS.find(x => x[0] === fn) || FNS[0]; return isAr() ? f[2] : f[1]; };
const BLANK = '\u0000blank';

// The distinct values of one source column, case-insensitively, in sheet order (numbers, then text, then blanks).
function groups(src, col, r1, r2) {
  const seen = new Map();
  for (let r = r1; r <= r2; r++) {
    const v = src.value(r, col); const blank = v === null || v === undefined || v === '';
    const k = blank ? BLANK : typeof v === 'string' ? 's:' + v.toLowerCase() : typeof v + ':' + String(isErr(v) ? v.code : v);
    if (!seen.has(k)) seen.set(k, blank ? BLANK : v);
  }
  return [...seen.values()].sort((a, b) => (a === BLANK) - (b === BLANK) || (a === BLANK ? 0 : compareValues(a, b)));
}

// The criterion for a key in a formula. A key that looks like an operator or wildcard is escaped so it matches itself.
const crit = (ref, key) => {
  if (key === BLANK) return '""';
  if (typeof key === 'string' && /[*?~]|^[<>=]/.test(key)) return `"="&SUBSTITUTE(SUBSTITUTE(SUBSTITUTE(${ref},"~","~~"),"*","~*"),"?","~?")`;
  return ref;
};

export function fieldNames(doc, def) {
  const src = doc.wb.sheetById(def.src.sheet); const out = [];
  for (let c = def.src.c1; c <= def.src.c2; c++) { const h = doc.display(src, def.src.r1, c, { maxLen: 40 }).text; out.push(h || t('Column ', 'عمود ') + colName(c)); }
  return out;
}

// Write the pivot onto `target` (a sheet that is empty, or being refreshed). Everything happens inside the caller's undo step.
export function writePivot(doc, def, target) {
  const wb = doc.wb; const src = wb.sheetById(def.src.sheet);
  const r1 = def.src.r1 + 1, r2 = Math.min(def.src.r2, src.extent().r);
  if (r2 < r1) throw new Error('nodata');
  const names = fieldNames(doc, def); const idx = c => c - def.src.c1;
  const rowKeys = groups(src, def.rowCol, r1, r2); const colKeys = def.colCol >= 0 ? groups(src, def.colCol, r1, r2) : [];
  if (rowKeys.length * (colKeys.length || 1) > 200000) throw new Error('toobig');
  const q = quoteSheet(src.name) + '!';
  const rng = c => `${q}$${colName(c)}$${r1 + 1}:$${colName(c)}$${r2 + 1}`;
  const RR = rng(def.rowCol), CR = def.colCol >= 0 ? rng(def.colCol) : '', VR = rng(def.valCol);
  const label = `${fnLabel(def.fn)} ${t('of', 'لـ')} ${names[idx(def.valCol)]}`;
  const blankText = t('(blank)', '(فارغ)'), totalText = t('Grand total', 'المجموع الكلي');
  const two = def.colCol >= 0, top = two ? 2 : 1, left = 0;
  const put = (r, c, cell) => doc.setCellRaw(target, r, c, cell);
  const text = (r, c, s) => put(r, c, { v: s });
  // headers
  if (two) { text(0, 0, label); text(0, 1, names[idx(def.colCol)]); text(1, 0, names[idx(def.rowCol)]); }
  else { text(0, 0, names[idx(def.rowCol)]); text(0, 1, label); }
  const keyCell = (key, nf) => (key === BLANK ? { v: blankText } : { v: key, ...(nf ? { s: nf } : {}) });
  const rowNf = src.styleAt(r1, def.rowCol), colNf = def.colCol >= 0 ? src.styleAt(r1, def.colCol) : 0;
  const rowStyle = wb.styles.get(rowNf).nf ? rowNf : 0, colStyle = colNf && wb.styles.get(colNf).nf ? colNf : 0;
  colKeys.forEach((k, j) => put(1, 1 + j, keyCell(k, colStyle)));
  const nCols = two ? colKeys.length : 1, totalCol = 1 + nCols;
  if (two && def.totals) text(1, totalCol, totalText);
  rowKeys.forEach((k, i) => put(top + i, left, keyCell(k, rowStyle)));
  const lastRow = top + rowKeys.length - 1, totalRow = lastRow + 1;
  if (def.totals) text(totalRow, 0, totalText);
  // body: one formula per cell, built from the key cells so editing a key relabels the cell it controls
  const cond = (rowRef, colRef, rk, ck) => [rowRef ? `${RR},${crit(rowRef, rk)}` : '', colRef && two ? `${CR},${crit(colRef, ck)}` : ''].filter(Boolean).join(',');
  const body = (rowRef, colRef, rk, ck) => {
    const cs = cond(rowRef, colRef, rk, ck); const none = !cs;
    switch (def.fn) {
      case 'count': return none ? `COUNTIFS(${VR},"<>")` : `COUNTIFS(${cs},${VR},"<>")`;
      case 'average': return none ? `IFERROR(AVERAGE(${VR}),"")` : `IFERROR(AVERAGEIFS(${VR},${cs}),"")`;
      case 'min': return none ? `IF(COUNT(${VR})=0,"",MIN(${VR}))` : `IF(COUNTIFS(${cs})=0,"",MINIFS(${VR},${cs}))`;
      case 'max': return none ? `IF(COUNT(${VR})=0,"",MAX(${VR}))` : `IF(COUNTIFS(${cs})=0,"",MAXIFS(${VR},${cs}))`;
      default: return none ? `SUM(${VR})` : `SUMIFS(${VR},${cs})`;
    }
  };
  const valStyle = def.fn === 'count' ? 0 : (() => { const s = src.styleAt(r1, def.valCol); return wb.styles.get(s).nf ? s : 0; })();
  const F = f => ({ f, v: null, ...(valStyle ? { s: valStyle } : {}) });
  rowKeys.forEach((rk, i) => {
    const r = top + i, rowRef = `$A${r + 1}`;
    if (two) { colKeys.forEach((ck, j) => put(r, 1 + j, F(body(rowRef, `${colName(1 + j)}$2`, rk, ck)))); if (def.totals) put(r, totalCol, F(body(rowRef, null, rk, null))); }
    else put(r, 1, F(body(rowRef, null, rk, null)));
  });
  if (def.totals) {
    if (two) { colKeys.forEach((ck, j) => put(totalRow, 1 + j, F(body(null, `${colName(1 + j)}$2`, null, ck)))); put(totalRow, totalCol, F(body(null, null, null, null))); }
    else put(totalRow, 1, F(body(null, null, null, null)));
  }
  // look: bold headers and totals, the label column in bold, readable widths, header rows kept in view
  const lastCol = two ? (def.totals ? totalCol : nCols) : 1, endRow = def.totals ? totalRow : lastRow;
  const hdr = { r1: 0, c1: 0, r2: top - 1, c2: lastCol };
  doc.styleRange(target, [hdr], { b: true, bb: JSON.stringify({ s: 'medium', c: '#7A8589' }) }, 'Pivot table');
  doc.styleRange(target, [{ r1: top, c1: 0, r2: endRow, c2: 0 }], { b: true }, 'Pivot table');
  if (def.totals) { doc.styleRange(target, [{ r1: totalRow, c1: 0, r2: totalRow, c2: lastCol }], { b: true, bt: JSON.stringify({ s: 'thin', c: '#7A8589' }) }, 'Pivot table'); if (two) doc.styleRange(target, [{ r1: top, c1: totalCol, r2: totalRow, c2: totalCol }], { b: true }, 'Pivot table'); }
  doc.styleRange(target, [{ r1: top - 1, c1: 1, r2: top - 1, c2: lastCol }], { ha: 'r' }, 'Pivot table');
  target.colSize.set(0, 170); for (let c = 1; c <= lastCol; c++) target.colSize.set(c, 120);
  target.freeze = { r: top, c: 1 };
  target.pivot = { ...def, src: { ...def.src } };
  return { rows: rowKeys.length, cols: colKeys.length };
}

export function createPivot(app, def) {
  const doc = app.doc; let made = null;
  doc.run('Pivot table', () => {
    const src = doc.wb.sheetById(def.src.sheet);
    const name = doc.wb.freeName(t('Pivot', 'محوري'));
    made = doc.addSheet(name, undefined, src.rtl);
    writePivot(doc, def, made);
  });
  app.grid.setSheet(app.sheet); app.sel.cell(0, 0, { ensure: false }); app.emit('sheets');
  return made;
}

export function refreshPivot(app) {
  const sh = app.sheet; if (!sh.pivot) return toast(t('This sheet is not a pivot table.', 'هذه الورقة ليست جدولاً محورياً.'), { kind: 'bad' });
  const def = sh.pivot; const doc = app.doc;
  try {
    doc.run('Refresh pivot table', () => {
      const ex = sh.extent();
      if (ex.r >= 0) doc.clear(sh, [{ r1: 0, c1: 0, r2: ex.r, c2: ex.c }], 'all');
      writePivot(doc, def, sh);
    });
  } catch (e) { return toast(problem(e), { kind: 'bad' }); }
  app.grid.invalidate(); app.emit('sheets');
  toast(t('Pivot table refreshed.', 'تم تحديث الجدول المحوري.'), { ms: 1800 });
}

const problem = e => (e.message === 'nodata' ? t('The source has no data rows under its headings.', 'لا توجد صفوف بيانات تحت العناوين في المصدر.') : e.message === 'toobig' ? t('This pivot would be too large. Choose a field with fewer distinct values.', 'سيكون هذا الجدول المحوري كبيراً جداً. اختر حقلاً بقيم متميزة أقل.') : t('Could not build the pivot table.', 'تعذّر إنشاء الجدول المحوري.'));

export function pivotDialog(app) {
  const doc = app.doc, active = app.sheet, editing = active.pivot;
  let g = normRange(app.sel.last);
  if (!editing && g.r1 === g.r2 && g.c1 === g.c2) { const reg = app.sel.region(); if (reg) g = normRange(reg); }
  const ex = active.extent(); if (!editing) { g = { r1: g.r1, c1: g.c1, r2: Math.min(g.r2, Math.max(ex.r, g.r1)), c2: Math.min(g.c2, Math.max(ex.c, g.c1)) }; }
  const srcSheet = editing ? doc.wb.sheetById(editing.src.sheet) : active;
  const start = editing ? editing.src : { sheet: srcSheet.id, ...g };
  const range = el('input', { class: 'input', dir: 'ltr', value: `${quoteSheet(srcSheet.name)}!${rangeName(start.r1, start.c1, start.r2, start.c2)}`, 'aria-label': t('Source data', 'بيانات المصدر') });
  const mk = (label, node) => el('div', { class: 'field' }, el('label', { text: label }), node);
  const selRow = el('select', { class: 'select' }), selCol = el('select', { class: 'select' }), selVal = el('select', { class: 'select' });
  const selFn = el('select', { class: 'select' }, ...FNS.map(([v, en, ar]) => el('option', { value: v, text: isAr() ? ar : en })));
  const totals = el('input', { type: 'checkbox', id: 'pvTotals', checked: editing ? !!editing.totals : true });
  const note = el('p', { class: 'consent-note', text: '' });
  const parseSrc = () => {
    const raw = range.value.trim(); const m = /^(?:'((?:[^']|'')+)'|([^!]+))!(.+)$/.exec(raw); const sh = m ? doc.wb.sheetByName((m[1] ? m[1].replace(/''/g, "'") : m[2]).trim()) : srcSheet;
    const gg = parseRange(m ? m[3] : raw); return sh && gg ? { sheet: sh.id, r1: gg.r1, c1: gg.c1, r2: gg.r2, c2: gg.c2 } : null;
  };
  const fill = keep => {
    const src = parseSrc(); const opts = [];
    if (src) { const def = { src }; const names = fieldNames(doc, def); names.forEach((n, i) => opts.push([src.c1 + i, n])); note.textContent = t('The first row of the range is read as the field names.', 'يُقرأ الصف الأول من النطاق على أنه أسماء الحقول.'); }
    else note.textContent = t('Enter a range such as A1:D200.', 'أدخل نطاقاً مثل A1:D200.');
    const set = (s, withNone, pick) => { s.replaceChildren(...(withNone ? [el('option', { value: -1, text: t('(none)', '(بلا)') })] : []), ...opts.map(([v, n]) => el('option', { value: v, text: n }))); s.value = String(pick); if (s.value !== String(pick)) s.selectedIndex = 0; };
    const first = opts.length ? opts[0][0] : 0, last = opts.length ? opts[opts.length - 1][0] : 0;
    set(selRow, false, keep ? keep.rowCol : editing ? editing.rowCol : first); set(selCol, true, keep ? keep.colCol : editing ? editing.colCol : -1); set(selVal, false, keep ? keep.valCol : editing ? editing.valCol : last);
  };
  range.addEventListener('change', () => fill(null)); fill(null);
  if (editing) selFn.value = editing.fn;
  const submit = close => {
    const src = parseSrc(); if (!src || src.r2 <= src.r1 || src.c2 <= src.c1) { toast(t('Choose a source range with a heading row and at least two columns.', 'اختر نطاقاً فيه صف عناوين وعمودان على الأقل.'), { kind: 'bad' }); return false; }
    const def = { src, rowCol: +selRow.value, colCol: +selCol.value, valCol: +selVal.value, fn: selFn.value, totals: totals.checked };
    if (def.colCol === def.rowCol) { toast(t('Rows and columns need two different fields.', 'يجب أن يكون حقل الصفوف غير حقل الأعمدة.'), { kind: 'bad' }); return false; }
    try {
      if (editing) { doc.run('Pivot table', () => { const ex2 = active.extent(); if (ex2.r >= 0) doc.clear(active, [{ r1: 0, c1: 0, r2: ex2.r, c2: ex2.c }], 'all'); writePivot(doc, def, active); }); app.grid.invalidate(); app.emit('sheets'); }
      else createPivot(app, def);
    } catch (e) { toast(problem(e), { kind: 'bad' }); return false; }
    close(true);
  };
  dialog({ icon: 'pivot', title: editing ? t('Pivot table options', 'خيارات الجدول المحوري') : t('Pivot table', 'جدول محوري'), body: el('div', { class: 'pivot-form' },
    mk(t('Source data', 'بيانات المصدر'), range), note,
    el('div', { class: 'row2' }, mk(t('Rows', 'الصفوف'), selRow), mk(t('Columns', 'الأعمدة'), selCol)),
    el('div', { class: 'row2' }, mk(t('Values', 'القيم'), selVal), mk(t('Summarize by', 'التلخيص بـ'), selFn)),
    el('label', { class: 'consent-remember', for: 'pvTotals' }, totals, el('span', { text: t('Grand totals', 'المجاميع الكلية') })),
    el('p', { class: 'consent-note', text: t('The pivot is made of ordinary formulas on its own sheet. Use Data → Refresh pivot table after adding rows to the source.', 'يتكوّن الجدول المحوري من صيغ عادية في ورقته الخاصة. استخدم «بيانات ← تحديث الجدول المحوري» بعد إضافة صفوف إلى المصدر.') })),
  buttons: [{ label: t('Cancel', 'إلغاء') }, { label: editing ? t('Update', 'تحديث') : t('Create', 'إنشاء'), primary: true, run: submit }] });
}
