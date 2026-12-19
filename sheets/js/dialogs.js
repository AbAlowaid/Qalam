// Dialogs: find and replace, sorting, validation, names, functions, tools, settings, help and the command palette.
import { el, esc, clamp, debounce, safeUrl } from './util.js';
import { dialog, popover, closePops, showMenu, toast, confirmDialog, pickColor } from './ui-kit.js';
import { icon } from './icons.js';
import { t, isAr, setLang, setTheme, getLang, getTheme, getSheetMode, setSheetMode, num, ago, dateStr } from './i18n.js';
import { normRange, rangeContains } from './engine/model.js';
import { MAXR, MAXC, colName, cellName, rangeName, parseRange, parseCell, isErr, dateSerial, ymdFromSerial, todaySerial } from './engine/values.js';
import { hijriParts } from './engine/numfmt.js';
import { hijriToSerial } from './engine/fn-date.js';
import { spellNumber } from './engine/fn-text.js';
import { REG } from './engine/fnutil.js';
import { FN_DOCS, CATEGORIES, CATEGORY_AR } from './funcdocs.js';
import { findRule, describe as describeDv } from './validation.js';
import { setCondFilter } from './marks.js';
import { buildPrintHtml } from './print.js';
import { isMac } from './commands.js';
import { ONLINE_FEATURES, grantedConsents, revokeConsent } from './consent.js';
export { formatCells, pickFormatColor, bordersMenu, rotateMenu, conditionalFormatting, alternatingColors, chartPanel } from './dialog-format.js';

const field = (label, node, cls = '') => el('div', { class: 'field ' + cls }, el('label', { text: label }), node);
const select = (items, value, onchange) => { const s = el('select', { class: 'select' }, ...items.map(([v, l]) => el('option', { value: v, text: l, selected: String(v) === String(value) ? true : null }))); if (onchange) s.addEventListener('change', () => onchange(s.value)); return s; };
const check = (label, checked, onchange) => el('label', { class: 'check-row' }, el('input', { type: 'checkbox', checked: checked ? true : null, onchange: e => onchange(e.target.checked) }), label);
const rangeText = g => rangeName(g.r1, g.c1, g.r2, g.c2);

// ---- find & replace panel ----------------------------------------------------------------------------------------------------------------------------
let findState = null;
export function findPanel(app, withReplace) {
  if (findState) { findState.setReplace(withReplace); findState.focus(); return; }
  const o = { matchCase: false, whole: false, regex: false, formulas: false, scope: 'sheet' };
  const q = el('input', { class: 'input', type: 'search', placeholder: t('Find', 'بحث'), 'aria-label': t('Find', 'بحث'), dir: 'auto' });
  const rp = el('input', { class: 'input', type: 'text', placeholder: t('Replace with', 'استبدل بـ'), 'aria-label': t('Replace with', 'استبدل بـ'), dir: 'auto' });
  const count = el('span', { class: 'find-count muted', 'aria-live': 'polite' });
  let hits = [], idx = -1; const panel = el('div', { class: 'find-panel', role: 'search', 'data-keep-edit': '' });
  const run = (keep) => {
    if (!q.value) { hits = []; idx = -1; count.textContent = ''; return; }
    const scope = o.scope === 'selection' ? normRange(app.sel.last) : null;
    hits = app.doc.find(o.scope === 'book' ? null : app.sheet, q.value, { ...o, inFormulas: o.formulas, scope });
    const a = app.sel.active; idx = keep ? Math.min(idx, hits.length - 1) : hits.findIndex(h => h.sheet === app.sheet && (h.r > a.r || (h.r === a.r && h.c >= a.c))); if (idx < 0 && hits.length) idx = 0;
    show();
  };
  const show = () => { count.textContent = hits.length ? t(`${num(idx + 1)} of ${num(hits.length)}`, `${num(idx + 1)} من ${num(hits.length)}`) : (q.value ? t('No matches', 'لا نتائج') : ''); q.classList.toggle('bad', !!q.value && !hits.length); if (hits[idx]) { const h = hits[idx]; if (h.sheet !== app.sheet) app.setActive(app.wb.sheets.indexOf(h.sheet)); app.sel.cell(h.r, h.c); } };
  const step = d => { if (!hits.length) { run(); return; } idx = (idx + d + hits.length) % hits.length; show(); };
  const doReplace = () => { if (!hits.length) return; const h = hits[idx]; const n = app.doc.replaceIn([h], q.value, rp.value, o); toast(n ? t('Replaced 1 match.', 'تم استبدال تطابق واحد.') : t('Nothing replaced.', 'لم يُستبدل شيء.'), { ms: 1400 }); run(true); step(0); };
  const replaceAll = () => { run(); const n = app.doc.replaceIn(hits, q.value, rp.value, o); toast(t(`Replaced ${num(n)} matches.`, `تم استبدال ${num(n)} تطابق.`), { ms: 2200 }); run(); };
  q.addEventListener('input', debounce(() => run(), 120)); q.addEventListener('keydown', e => { if (e.key === 'Enter') { e.preventDefault(); step(e.shiftKey ? -1 : 1); } });
  rp.addEventListener('keydown', e => { if (e.key === 'Enter') { e.preventDefault(); doReplace(); } });
  const optBtn = (label, key, title) => { const b = el('button', { class: 'btn small quiet opt', type: 'button', 'aria-pressed': 'false', title: title || label, onclick: () => { o[key] = !o[key]; b.setAttribute('aria-pressed', String(o[key])); run(); } }, label); return b; };
  const scopeSel = select([['sheet', t('This sheet', 'هذه الورقة')], ['book', t('All sheets', 'كل الأوراق')], ['selection', t('Selection', 'التحديد')]], o.scope, v => { o.scope = v; run(); });
  const repRow = el('div', { class: 'row find-rep' }, rp, el('button', { class: 'btn small', type: 'button', onclick: doReplace, text: t('Replace', 'استبدال') }), el('button', { class: 'btn small', type: 'button', onclick: replaceAll, text: t('All', 'الكل') }));
  const close = () => { panel.remove(); findState = null; app.grid.focus({ preventScroll: true }); };
  panel.append(el('div', { class: 'row' }, q, count, el('button', { class: 'btn icon quiet small', type: 'button', 'aria-label': t('Previous', 'السابق'), onclick: () => step(-1), html: icon('up', '', 18) }), el('button', { class: 'btn icon quiet small', type: 'button', 'aria-label': t('Next', 'التالي'), onclick: () => step(1), html: icon('down', '', 18) }), el('button', { class: 'btn icon quiet small', type: 'button', 'aria-label': t('Close', 'إغلاق'), onclick: close, html: icon('close', '', 18) })), repRow,
    el('div', { class: 'row opts' }, optBtn('Aa', 'matchCase', t('Match case', 'مطابقة حالة الأحرف')), optBtn('[ ]', 'whole', t('Match entire cell', 'مطابقة الخلية بالكامل')), optBtn('.*', 'regex', t('Regular expression', 'تعبير نمطي')), optBtn('ƒx', 'formulas', t('Search in formulas', 'البحث في الصيغ')), scopeSel));
  panel.addEventListener('keydown', e => { if (e.key === 'Escape') { e.stopPropagation(); close(); } });
  app.dom.stage.append(panel);
  findState = { setReplace: v => { repRow.hidden = !v; }, focus: () => { q.focus(); q.select(); } };
  findState.setReplace(withReplace);
  const a = app.sel.active; const cell = app.sheet.getCell(a.r, a.c); const g = app.sel.last; if (g && g.r1 === g.r2 && g.c1 === g.c2 && cell && typeof cell.v === 'string' && cell.v.length < 60) q.value = cell.v;
  q.focus(); q.select(); if (q.value) run();
}

// ---- paste special ---------------------------------------------------------------------------------------------------------------------------------------
export function pasteSpecial(app) {
  const st = { mode: 'all', op: null, skip: false, tr: false };
  const modes = [['all', t('Everything', 'كل شيء')], ['values', t('Values only', 'القيم فقط')], ['formulas', t('Formulas only', 'الصيغ فقط')], ['formats', t('Formatting only', 'التنسيق فقط')], ['valuesFormats', t('Number formats only', 'تنسيق الأرقام فقط')], ['widths', t('Column widths only', 'عرض الأعمدة فقط')]];
  const list = el('div', { class: 'radio-list' }, ...modes.map(([v, l], i) => el('label', { class: 'check-row' }, el('input', { type: 'radio', name: 'ps', value: v, checked: i === 0 ? true : null, onchange: () => { st.mode = v; } }), l)));
  dialog({ icon: 'paste', title: t('Paste special', 'لصق خاص'), body: el('div', {}, list, field(t('Operation with existing numbers', 'عملية مع الأعداد الموجودة'), select([['', t('None', 'بلا')], ['add', t('Add', 'جمع')], ['sub', t('Subtract', 'طرح')], ['mul', t('Multiply', 'ضرب')], ['div', t('Divide', 'قسمة')]], '', v => { st.op = v || null; })), check(t('Skip blank cells', 'تخطي الخلايا الفارغة'), false, v => { st.skip = v; }), check(t('Transpose (swap rows and columns)', 'تبديل الصفوف والأعمدة'), false, v => { st.tr = v; })), buttons: [{ label: t('Cancel', 'إلغاء') }, { label: t('Paste', 'لصق'), primary: true, run: () => { app.paste(st.mode, { op: st.op, skipBlanks: st.skip, transpose: st.tr }); } }] });
}

export function fillSeries(app) {
  const g = normRange(app.sel.last); const st = { type: 'linear', step: 1, stop: '' };
  dialog({ icon: 'series', title: t('Fill series', 'تعبئة سلسلة'), body: el('div', {}, field(t('Type', 'النوع'), select([['linear', t('Linear (add the step)', 'خطية (إضافة الخطوة)')], ['growth', t('Growth (multiply by the step)', 'نمو (الضرب في الخطوة)')]], 'linear', v => { st.type = v; })), field(t('Step', 'الخطوة'), el('input', { class: 'input', type: 'number', value: 1, step: 'any', oninput: e => { st.step = +e.target.value; } })), field(t('Stop value (optional)', 'قيمة التوقف (اختياري)'), el('input', { class: 'input', type: 'number', step: 'any', oninput: e => { st.stop = e.target.value; } }))), buttons: [{ label: t('Cancel', 'إلغاء') }, { label: t('Fill', 'تعبئة'), primary: true, run: () => {
    const vertical = (g.r2 - g.r1) >= (g.c2 - g.c1); const cells = []; const first = app.sheet.getCell(g.r1, g.c1); let v = first && typeof first.v === 'number' ? first.v : 1; const n = vertical ? g.r2 - g.r1 + 1 : g.c2 - g.c1 + 1;
    app.doc.run('Fill series', () => { for (let i = 0; i < n; i++) { if (st.stop !== '' && (st.step >= 0 ? v > +st.stop : v < +st.stop)) break; const r = vertical ? g.r1 + i : g.r1, c = vertical ? g.c1 : g.c1 + i; app.doc.setCellRaw(app.sheet, r, c, { ...(app.sheet.getCell(r, c) || {}), v: +v.toPrecision(14), f: undefined }); v = st.type === 'linear' ? v + st.step : v * st.step; } });
    void cells; } }] });
}

export function resizeDialog(app, axis) {
  const sh = app.sheet; const g = normRange(app.sel.last); const cur = axis === 'col' ? sh.colSize.get(g.c1) : sh.rowSize.get(g.r1); const inp = el('input', { class: 'input', type: 'number', min: 8, max: 1000, value: Math.round(cur), autofocus: true });
  dialog({ icon: axis === 'col' ? 'resizeW' : 'resizeH', title: axis === 'col' ? t('Column width', 'عرض العمود') : t('Row height', 'ارتفاع الصف'), body: field(t('Size in pixels', 'الحجم بالبكسل'), inp), buttons: [{ label: t('Cancel', 'إلغاء') }, { label: t('OK', 'موافق'), primary: true, run: () => { const v = clamp(+inp.value || cur, 4, 1000); const set = new Set(); for (const r of app.ranges.map(normRange)) { if (axis === 'col') for (let c = r.c1; c <= Math.min(r.c2, r.c1 + 2000); c++) set.add(c); else for (let rr = r.r1; rr <= Math.min(r.r2, r.r1 + 20000); rr++) set.add(rr); } app.doc.setSizes(sh, axis, [...set], v); if (axis === 'row') { sh.rowManual = sh.rowManual || new Set(); set.forEach(x => sh.rowManual.add(x)); } } }] });
}
export function densityDialog(app) {
  const opts = [[22, t('Compact', 'مضغوط')], [26, t('Comfortable', 'مريح')], [34, t('Spacious', 'واسع')]]; const sh = app.sheet;
  dialog({ icon: 'density', title: t('Row density', 'كثافة الصفوف'), body: el('div', { class: 'radio-list' }, ...opts.map(([v, l]) => el('label', { class: 'check-row' }, el('input', { type: 'radio', name: 'dn', checked: sh.rowSize.def === v ? true : null, onchange: () => { sh.rowSize.setDefault(v); app.grid.clampScroll(); app.grid.invalidate(); app.layoutObjects(); app.meta.saved = false; app.autosave(); } }), `${l} (${v}px)`))), buttons: [{ label: t('Done', 'تم'), primary: true }] });
}

export function linkDialog(app) {
  const a = app.sel.active; const k = a.r * MAXC + a.c; const cur = app.sheet.links.get(k); const cell = app.sheet.getCell(a.r, a.c);
  const text = el('input', { class: 'input', type: 'text', dir: 'auto', value: cell && cell.v !== null && cell.v !== undefined && cell.f === undefined ? String(cell.v) : '' });
  const url = el('input', { class: 'input', type: 'text', dir: 'ltr', value: cur ? cur.url : '', placeholder: 'https://… ' + t('or', 'أو') + ' #Sheet1!A1', autofocus: true });
  dialog({ icon: 'link', title: t('Insert link', 'إدراج رابط'), body: el('div', {}, field(t('Text to show', 'النص المعروض'), text), field(t('Link', 'الرابط'), url)), buttons: [{ label: t('Remove link', 'إزالة الرابط'), run: () => { app.doc.structural('Remove link', () => app.sheet.links.delete(k)); } }, { label: t('Cancel', 'إلغاء') }, { label: t('Apply', 'تطبيق'), primary: true, run: () => {
    let u = url.value.trim(); if (!u) return false; if (!/^([a-z]+:|#|\/)/i.test(u)) u = 'https://' + u;
    app.doc.structural('Insert link', () => { app.sheet.links.set(k, { url: u }); }); if (text.value && (!cell || cell.f === undefined)) app.doc.setInput(app.sheet, a.r, a.c, text.value); else if (!cell || cell.v === null) app.doc.setInput(app.sheet, a.r, a.c, u); app.grid.invalidate(); } }] });
}
export function noteDialog(app) {
  const a = app.sel.active; const k = a.r * MAXC + a.c; const cur = app.sheet.notes.get(k); const ta = el('textarea', { class: 'input', rows: 5, dir: 'auto', autofocus: true, text: cur ? (cur.text || cur) : '' });
  dialog({ icon: 'note', title: t('Note', 'ملاحظة') + ' · ' + cellName(a.r, a.c), body: ta, buttons: [{ label: t('Delete note', 'حذف الملاحظة'), run: () => { app.doc.structural('Delete note', () => app.sheet.notes.delete(k)); } }, { label: t('Cancel', 'إلغاء') }, { label: t('Save', 'حفظ'), primary: true, run: () => { app.doc.structural('Note', () => { if (ta.value.trim()) app.sheet.notes.set(k, { text: ta.value }); else app.sheet.notes.delete(k); }); app.grid.invalidate(); } }] });
}

// ---- data validation ----------------------------------------------------------------------------------------------------------------------------------------
export function validationDialog(app, preset) {
  const a = app.sel.active; const existing = findRule(app.sheet, a.r, a.c);
  const rule = existing ? JSON.parse(JSON.stringify(existing)) : { ranges: app.ranges.map(normRange), type: preset || 'list', op: 'between', f1: '', f2: '', allowBlank: true, dropdown: true, stop: 'stop', error: '', prompt: '' };
  const types = [['any', t('Any value', 'أي قيمة')], ['list', t('Dropdown list', 'قائمة منسدلة')], ['checkbox', t('Checkbox', 'خانة اختيار')], ['whole', t('Whole number', 'عدد صحيح')], ['decimal', t('Number', 'عدد')], ['date', t('Date', 'تاريخ')], ['textLength', t('Text length', 'طول النص')], ['custom', t('Custom formula', 'صيغة مخصصة')]];
  const ops = [['between', t('between', 'بين')], ['notBetween', t('not between', 'ليس بين')], ['equal', t('equal to', 'يساوي')], ['notEqual', t('not equal to', 'لا يساوي')], ['greaterThan', t('greater than', 'أكبر من')], ['lessThan', t('less than', 'أصغر من')], ['greaterThanOrEqual', t('at least', 'على الأقل')], ['lessThanOrEqual', t('at most', 'على الأكثر')]];
  const dyn = el('div', { class: 'stack' });
  const rng = el('input', { class: 'input', type: 'text', dir: 'ltr', value: rule.ranges.map(rangeText).join(', ') });
  const draw = () => {
    dyn.replaceChildren();
    const inp = (k, ph, ta) => el(ta ? 'textarea' : 'input', { class: 'input', type: 'text', dir: 'auto', rows: 2, placeholder: ph || '', value: rule[k] || '', oninput: e => { rule[k] = e.target.value; } });
    if (rule.type === 'list') dyn.append(field(t('Items', 'العناصر'), inp('f1', t('Yes, No, Maybe  —  or a range like Sheet1!A1:A10', 'نعم، لا، ربما — أو نطاق مثل Sheet1!A1:A10'))), el('p', { class: 'muted', text: t('Type items separated by commas, or give a range. Items from a range update as the cells change.', 'اكتب العناصر مفصولة بفواصل أو أدخل نطاقاً. عناصر النطاق تتحدّث مع تغيّر الخلايا.') }), check(t('Show the dropdown arrow', 'إظهار سهم القائمة'), rule.dropdown !== false, v => { rule.dropdown = v; }));
    else if (['whole', 'decimal', 'date', 'textLength'].includes(rule.type)) { dyn.append(field(t('Allow values', 'السماح بقيم'), select(ops, rule.op, v => { rule.op = v; draw(); })), el('div', { class: 'row' }, inp('f1', t('Value', 'القيمة')), /between/i.test(rule.op) ? inp('f2', t('and', 'و')) : null)); }
    else if (rule.type === 'custom') dyn.append(field(t('Formula (TRUE accepts the value)', 'الصيغة (صح تقبل القيمة)'), inp('f1', '=ISNUMBER(A1)')));
    else if (rule.type === 'checkbox') dyn.append(el('p', { class: 'muted', text: t('Cells show a box you can tick. Ticked means TRUE.', 'تعرض الخلايا مربعاً يمكن تأشيره. المؤشّر يعني صح.') }));
    if (rule.type !== 'any') dyn.append(check(t('Allow blank cells', 'السماح بالخلايا الفارغة'), rule.allowBlank !== false, v => { rule.allowBlank = v; }), field(t('When the value is not allowed', 'عند إدخال قيمة غير مسموحة'), select([['stop', t('Reject it', 'ارفضها')], ['warning', t('Warn but accept', 'حذّر واقبلها')], ['information', t('Just inform', 'أبلغ فقط')]], rule.stop || 'stop', v => { rule.stop = v; })), field(t('Message (optional)', 'الرسالة (اختياري)'), el('input', { class: 'input', type: 'text', dir: 'auto', value: rule.error || '', oninput: e => { rule.error = e.target.value; } })));
  };
  const typeSel = select(types, rule.type, v => { rule.type = v; draw(); }); draw();
  dialog({ icon: 'check', title: t('Data validation', 'التحقق من صحة البيانات'), body: el('div', {}, field(t('Apply to', 'تطبيق على'), rng), field(t('Allow', 'السماح بـ'), typeSel), dyn), buttons: [{ label: t('Remove', 'إزالة'), run: () => { const gs = rule.ranges; app.doc.structural('Remove validation', () => { app.sheet.dv = app.sheet.dv.map(d => ({ ...d, ranges: (d.ranges || []).filter(g => !gs.some(x => x.r1 <= g.r1 && x.r2 >= g.r2 && x.c1 <= g.c1 && x.c2 >= g.c2)) })).filter(d => d.ranges.length); }); app.grid.invalidate(); } }, { label: t('Cancel', 'إلغاء') }, { label: t('Save', 'حفظ'), primary: true, run: () => {
    const rs = rng.value.split(/[,;\s]+/).map(s => parseRange(s.replace(/^.*!/, ''))).filter(Boolean); if (!rs.length) { toast(t('Enter a valid range.', 'أدخل نطاقاً صحيحاً.'), { kind: 'bad' }); return false; }
    if (rule.type === 'list' && !rule.f1) { toast(t('Add at least one item.', 'أضف عنصراً واحداً على الأقل.'), { kind: 'bad' }); return false; }
    if (rule.type === 'list' && rule.f1 && !/^=?[A-Za-z_'$]/.test(rule.f1.trim()) && !/^".*"$/.test(rule.f1.trim())) rule.f1 = '"' + rule.f1.replace(/"/g, '') + '"';
    rule.ranges = rs; app.doc.structural('Data validation', () => { app.sheet.dv = app.sheet.dv.filter(d => d !== existing); if (rule.type !== 'any') app.sheet.dv.push(rule); });
    if (rule.type === 'checkbox') app.doc.run('Checkbox', () => { for (const g of rs) for (let r = g.r1; r <= Math.min(g.r2, g.r1 + 5000); r++) for (let c = g.c1; c <= g.c2; c++) { const x = app.sheet.getCell(r, c); if (!x || typeof x.v !== 'boolean') app.doc.setCellRaw(app.sheet, r, c, { ...(x || {}), v: false }); } });
    app.grid.invalidate(); app.layoutMarks(); } }] });
}

// ---- sorting & data tools ---------------------------------------------------------------------------------------------------------------------------------------------
export function looksLikeHeader(app, g) {
  const sh = app.sheet; if (g.r2 <= g.r1) return false; let strs = 0, n = 0, below = 0;
  for (let c = g.c1; c <= g.c2; c++) { const a = sh.getCell(g.r1, c), b = sh.getCell(g.r1 + 1, c); if (a && a.v !== null && a.v !== undefined) { n++; if (typeof a.v === 'string') strs++; } if (b && typeof b.v === 'number') below++; }
  return n > 0 && strs === n && (below > 0 || g.r2 - g.r1 > 1);
}
export function sortDialog(app) {
  let g = normRange(app.sel.last); if (g.r1 === g.r2 && g.c1 === g.c2 || g.r2 === MAXR - 1) g = app.sel.region() || g; const sh = app.sheet;
  const st = { header: looksLikeHeader(app, g), keys: [{ col: Math.min(Math.max(app.sel.active.c, g.c1), g.c2), asc: true }] };
  const body = el('div', {}); const levels = el('div', { class: 'sort-levels' });
  const colLabel = c => (st.header && sh.getCell(g.r1, c) && sh.getCell(g.r1, c).v !== null ? `${colName(c)} · ${app.doc.display(sh, g.r1, c).text}` : t('Column ', 'العمود ') + colName(c));
  const draw = () => { levels.replaceChildren(...st.keys.map((k, i) => el('div', { class: 'row sort-level' }, el('span', { class: 'muted', text: i ? t('then by', 'ثم حسب') : t('Sort by', 'ترتيب حسب'), style: { minWidth: '70px' } }), select(Array.from({ length: g.c2 - g.c1 + 1 }, (_, j) => [g.c1 + j, colLabel(g.c1 + j)]), k.col, v => { k.col = +v; }), select([['1', t('A → Z', 'أ → ي')], ['0', t('Z → A', 'ي → أ')]], k.asc ? '1' : '0', v => { k.asc = v === '1'; }), i ? el('button', { class: 'btn icon quiet', type: 'button', 'aria-label': t('Remove', 'إزالة'), onclick: () => { st.keys.splice(i, 1); draw(); }, html: icon('close', '', 16) }) : null))); };
  draw();
  body.append(el('p', { class: 'muted', text: t('Sorting ', 'ترتيب ') + rangeText(g) }), check(t('First row is a header', 'الصف الأول ترويسة'), st.header, v => { st.header = v; draw(); }), levels, el('button', { class: 'btn small', type: 'button', text: t('Add another sort column', 'إضافة عمود ترتيب آخر'), onclick: () => { if (st.keys.length < 5) { st.keys.push({ col: g.c1, asc: true }); draw(); } } }));
  dialog({ icon: 'sort', title: t('Sort range', 'ترتيب النطاق'), body, buttons: [{ label: t('Cancel', 'إلغاء') }, { label: t('Sort', 'ترتيب'), primary: true, run: () => { app.doc.sortRange(sh, g, st.keys, st.header); app.sel.set([g], { r: g.r1, c: g.c1 }); } }] });
}
export function dedupeDialog(app) {
  let g = normRange(app.sel.last); if (g.r1 === g.r2 && g.c1 === g.c2) g = app.sel.region() || g; const sh = app.sheet; const st = { header: looksLikeHeader(app, g), cols: new Set(Array.from({ length: g.c2 - g.c1 + 1 }, (_, i) => g.c1 + i)) };
  const list = el('div', {}); const draw = () => { list.replaceChildren(...Array.from({ length: g.c2 - g.c1 + 1 }, (_, i) => { const c = g.c1 + i; const h = st.header && sh.getCell(g.r1, c) && sh.getCell(g.r1, c).v !== null ? app.doc.display(sh, g.r1, c).text : t('Column ', 'العمود ') + colName(c); return check(h, st.cols.has(c), v => { v ? st.cols.add(c) : st.cols.delete(c); }); })); }; draw();
  dialog({ icon: 'dedupe', title: t('Remove duplicates', 'إزالة التكرارات'), body: el('div', {}, el('p', { class: 'muted', text: rangeText(g) }), check(t('First row is a header', 'الصف الأول ترويسة'), st.header, v => { st.header = v; draw(); }), el('div', { class: 'lbl', text: t('Compare these columns', 'قارن هذه الأعمدة') }), list), buttons: [{ label: t('Cancel', 'إلغاء') }, { label: t('Remove duplicates', 'إزالة التكرارات'), primary: true, run: () => {
    const seen = new Set(); const kill = []; for (let r = g.r1 + (st.header ? 1 : 0); r <= g.r2; r++) { const key = [...st.cols].map(c => { const x = sh.getCell(r, c); const v = x && x.v !== null && x.v !== undefined ? app.doc.display(sh, r, c).text.toLowerCase() : ''; return v; }).join('\u0001'); if (seen.has(key)) kill.push(r); else seen.add(key); }
    if (!kill.length) { toast(t('No duplicates found.', 'لم يُعثر على تكرارات.')); return; }
    app.doc.run('Remove duplicates', () => { for (const r of kill) for (let c = g.c1; c <= g.c2; c++) { const x = sh.getCell(r, c); if (x) app.doc.setCellRaw(sh, r, c, null); } });
    // close gaps by sorting blank rows to the bottom
    app.doc.run('Close gaps', () => { const rowsKeep = []; for (let r = g.r1 + (st.header ? 1 : 0); r <= g.r2; r++) if (!kill.includes(r)) rowsKeep.push(r); const snap = rowsKeep.map(r => { const o = []; for (let c = g.c1; c <= g.c2; c++) o.push(sh.getCell(r, c)); return o; }); const start = g.r1 + (st.header ? 1 : 0); for (let i = 0; i < snap.length; i++) for (let c = g.c1; c <= g.c2; c++) app.doc.setCellRaw(sh, start + i, c, snap[i][c - g.c1] ? { ...snap[i][c - g.c1] } : null); for (let r = start + snap.length; r <= g.r2; r++) for (let c = g.c1; c <= g.c2; c++) if (sh.getCell(r, c)) app.doc.setCellRaw(sh, r, c, null); });
    toast(t(`Removed ${num(kill.length)} duplicate rows.`, `تمت إزالة ${num(kill.length)} صفاً مكرراً.`)); } }] });
}
export function splitDialog(app) {
  const g = normRange(app.sel.last); const sh = app.sheet; const st = { sep: ',', custom: '' };
  const seps = [[',', t('Comma', 'فاصلة')], [';', t('Semicolon', 'فاصلة منقوطة')], ['،', t('Arabic comma', 'فاصلة عربية')], ['\t', t('Tab', 'مسافة جدولة')], [' ', t('Space', 'مسافة')], ['-', t('Hyphen', 'شرطة')], ['/', t('Slash', 'مائلة')], ['custom', t('Custom…', 'مخصص…')]];
  const custom = el('input', { class: 'input', type: 'text', maxlength: 8, placeholder: t('Custom separator', 'فاصل مخصص'), hidden: true, oninput: e => { st.custom = e.target.value; } });
  dialog({ icon: 'splitCols', title: t('Split text to columns', 'تقسيم النص إلى أعمدة'), body: el('div', {}, el('p', { class: 'muted', text: t('Splits the text in each selected cell into the cells to its right. Cells on the right are overwritten.', 'يقسّم النص في كل خلية محددة إلى الخلايا المجاورة. تُستبدل الخلايا المجاورة.') }), field(t('Separator', 'الفاصل'), select(seps, ',', v => { st.sep = v; custom.hidden = v !== 'custom'; })), custom), buttons: [{ label: t('Cancel', 'إلغاء') }, { label: t('Split', 'تقسيم'), primary: true, run: () => {
    const sep = st.sep === 'custom' ? st.custom : st.sep; if (!sep) return false; let maxw = 0;
    app.doc.run('Split text', () => { for (let r = g.r1; r <= g.r2; r++) for (let c = g.c1; c <= g.c2; c++) { const x = sh.getCell(r, c); if (!x || typeof x.v !== 'string') continue; const parts = x.v.split(sep).map(s => s.trim()); maxw = Math.max(maxw, parts.length); parts.forEach((p, i) => { if (c + i < MAXC) app.doc.setInput(sh, r, c + i, p); }); } });
    toast(t('Split into up to ' + num(maxw) + ' columns.', 'تم التقسيم إلى ' + num(maxw) + ' أعمدة كحد أقصى.')); } }] });
}
export function filterCondition(app, c) {
  const st = { op: 'contains', v1: '', v2: '' }; const ops = [['contains', t('Text contains', 'النص يحتوي')], ['notContains', t('Text does not contain', 'النص لا يحتوي')], ['begins', t('Begins with', 'يبدأ بـ')], ['ends', t('Ends with', 'ينتهي بـ')], ['equals', t('Is exactly', 'يساوي تماماً')], ['neq', t('Is not', 'لا يساوي')], ['gt', t('Greater than', 'أكبر من')], ['gte', t('Greater than or equal', 'أكبر من أو يساوي')], ['lt', t('Less than', 'أصغر من')], ['lte', t('Less than or equal', 'أصغر من أو يساوي')], ['between', t('Between', 'بين')], ['empty', t('Is empty', 'فارغة')], ['notEmpty', t('Is not empty', 'غير فارغة')]];
  const v1 = el('input', { class: 'input', type: 'text', dir: 'auto', autofocus: true, oninput: e => { st.v1 = e.target.value; } }), v2 = el('input', { class: 'input', type: 'text', dir: 'auto', hidden: true, placeholder: t('and', 'و'), oninput: e => { st.v2 = e.target.value; } });
  dialog({ icon: 'filter', title: t('Filter by condition', 'تصفية بشرط') + ' · ' + colName(c), body: el('div', {}, select(ops, st.op, v => { st.op = v; v1.hidden = v === 'empty' || v === 'notEmpty'; v2.hidden = v !== 'between'; }), v1, v2), buttons: [{ label: t('Cancel', 'إلغاء') }, { label: t('Apply', 'تطبيق'), primary: true, run: () => setCondFilter(app, c, { ...st }) }] });
}
export function namesDialog(app) {
  const body = el('div', { class: 'names' }); const draw = () => {
    body.replaceChildren(); const items = [...app.wb.names.entries()];
    const nm = el('input', { class: 'input', type: 'text', dir: 'ltr', placeholder: t('Name', 'الاسم') }); const ref = el('input', { class: 'input', type: 'text', dir: 'ltr', placeholder: "Sheet1!$A$1:$B$10", value: `${/[^A-Za-z0-9_]/.test(app.sheet.name) ? "'" + app.sheet.name + "'" : app.sheet.name}!${rangeText(normRange(app.sel.last)).replace(/([A-Z]+)(\d+)/g, '$$$1$$$2')}` });
    body.append(el('div', { class: 'row' }, nm, ref, el('button', { class: 'btn primary', type: 'button', text: t('Add', 'إضافة'), onclick: () => { const r = app.doc.setName(nm.value.trim(), ref.value.trim()); if (r.ok) draw(); else toast(t('Names start with a letter and can\'t look like cell references.', 'تبدأ الأسماء بحرف ولا يمكن أن تشبه مراجع الخلايا.'), { kind: 'bad' }); } })));
    if (!items.length) body.append(el('p', { class: 'muted', text: t('No named ranges yet. Names make formulas easier to read, like =SUM(Sales).', 'لا توجد نطاقات مسماة بعد. الأسماء تجعل الصيغ أوضح، مثل =SUM(المبيعات).') }));
    for (const [k, v] of items) body.append(el('div', { class: 'cf-item' }, el('b', { text: v.name }), el('span', { class: 'grow muted', dir: 'ltr', text: v.ref }), el('button', { class: 'btn small quiet', type: 'button', text: t('Go', 'انتقال'), onclick: () => app.goTo(v.name) }), el('button', { class: 'btn icon quiet', type: 'button', 'aria-label': t('Delete', 'حذف'), onclick: () => { app.doc.deleteName(k); draw(); }, html: icon('trash') })));
  }; draw(); dialog({ icon: 'tag', title: t('Named ranges', 'النطاقات المسماة'), body, buttons: [{ label: t('Done', 'تم'), primary: true }] });
}

// ---- functions, tools ---------------------------------------------------------------------------------------------------------------------------------------------------------
export function functionDialog(app, browse = false) {
  let cat = 'all', q = ''; const search = el('input', { class: 'input', type: 'search', placeholder: t('Search functions', 'ابحث في الدوال'), autofocus: true, dir: 'auto' });
  const cats = el('div', { class: 'fn-cats' }); const list = el('div', { class: 'fn-list', role: 'listbox' }); const detail = el('div', { class: 'fn-detail' }); let chosen = null;
  const all = () => [...FN_DOCS.values()].filter(d => REG.has(d.name) || /\./.test(d.name));
  const draw = () => {
    cats.replaceChildren(...[['all', t('All', 'الكل')], ...CATEGORIES.map(c => [c, isAr() ? CATEGORY_AR[c] : c])].map(([v, l]) => el('button', { class: 'fc-cat', type: 'button', 'aria-selected': String(cat === v), onclick: () => { cat = v; draw(); } }, l)));
    const items = all().filter(d => (cat === 'all' || d.cat === cat) && (!q || d.name.toLowerCase().includes(q) || d.en.toLowerCase().includes(q) || d.ar.includes(q))).sort((a, b) => a.name.localeCompare(b.name));
    list.replaceChildren(...items.slice(0, 300).map(d => el('button', { class: 'fn-item', type: 'button', role: 'option', 'aria-selected': String(chosen === d.name), onclick: () => { chosen = d.name; draw(); }, ondblclick: () => insert() }, el('b', { text: d.name }), el('span', { text: isAr() ? d.ar : d.en }))));
    const d = FN_DOCS.get(chosen); detail.replaceChildren(d ? el('div', {}, el('div', { class: 'fn-sig', dir: 'ltr', text: d.sig }), el('p', { text: isAr() ? d.ar : d.en }), el('div', { class: 'muted', text: isAr() ? CATEGORY_AR[d.cat] : d.cat })) : el('p', { class: 'muted', text: t('Pick a function to see how it works.', 'اختر دالة لمعرفة طريقة عملها.') }));
  };
  const insert = () => { if (!chosen) return false; const a = app.sel.active; if (!app.editor.active) app.startEdit(a.r, a.c, { text: '=' + chosen + '(', mode: 'edit' }); else { const e = app.editor.edit; e.text += chosen + '('; app.editor.syncAll(); } };
  search.addEventListener('input', () => { q = search.value.trim().toLowerCase(); draw(); }); draw();
  dialog({ icon: 'fx', title: browse ? t('Function list', 'قائمة الدوال') : t('Insert function', 'إدراج دالة'), wide: true, cls: 'fn-dialog', body: el('div', { class: 'fn' }, search, el('div', { class: 'fn-cols' }, cats, list, detail)), buttons: browse ? [{ label: t('Close', 'إغلاق'), primary: true }] : [{ label: t('Cancel', 'إلغاء') }, { label: t('Insert', 'إدراج'), primary: true, run: () => { if (!chosen) return false; setTimeout(insert, 40); } }] });
}
export function spellDialog(app) {
  const st = { lang: isAr() ? 'ar' : 'en', cur: isAr() ? 'SAR' : '' }; const g = normRange(app.sel.last);
  dialog({ icon: 'lang', title: t('Spell out numbers', 'كتابة الأرقام بالحروف'), body: el('div', {}, el('p', { class: 'muted', text: t('Writes each number as words in the column next to your selection, using the SPELLNUMBER function — handy for cheques and invoices.', 'يكتب كل رقم بالحروف في العمود المجاور للتحديد باستخدام الدالة SPELLNUMBER — مفيد للشيكات والفواتير.') }), field(t('Language', 'اللغة'), select([['ar', 'العربية'], ['en', 'English']], st.lang, v => { st.lang = v; })), field(t('Currency', 'العملة'), select([['', t('None (just the number)', 'بلا (الرقم فقط)')], ['SAR', 'SAR · ريال سعودي'], ['AED', 'AED · درهم إماراتي'], ['EGP', 'EGP · جنيه مصري'], ['KWD', 'KWD · دينار كويتي'], ['QAR', 'QAR · ريال قطري'], ['USD', 'USD · US dollar'], ['EUR', 'EUR · euro']], st.cur, v => { st.cur = v; })), el('p', { class: 'muted sample', id: 'spellSample', dir: 'auto', text: spellNumber(1250.5, st.lang, st.cur) })), buttons: [{ label: t('Cancel', 'إلغاء') }, { label: t('Write in next column', 'اكتب في العمود التالي'), primary: true, run: () => {
    app.doc.run('Spell numbers', () => { for (let r = g.r1; r <= Math.min(g.r2, g.r1 + 20000); r++) { const x = app.sheet.getCell(r, g.c1); if (!x || typeof x.v !== 'number') continue; app.doc.setInput(app.sheet, r, g.c2 + 1, `=SPELLNUMBER(${cellName(r, g.c1)},"${st.lang}"${st.cur ? ',"' + st.cur + '"' : ''})`); } });
    app.grid.invalidate(); } }] });
}
export function hijriDialog(app) {
  const today = todaySerial(); const d0 = ymdFromSerial(today), h0 = hijriParts(today);
  const g = { y: el('input', { class: 'input', type: 'number', value: d0.y }), m: el('input', { class: 'input', type: 'number', min: 1, max: 12, value: d0.m }), d: el('input', { class: 'input', type: 'number', min: 1, max: 31, value: d0.d }) };
  const h = { y: el('input', { class: 'input', type: 'number', value: h0.y }), m: el('input', { class: 'input', type: 'number', min: 1, max: 12, value: h0.m }), d: el('input', { class: 'input', type: 'number', min: 1, max: 30, value: h0.d }) };
  const out = el('p', { class: 'hijri-out', dir: 'auto' }); let serial = today;
  const MN = ['محرم', 'صفر', 'ربيع الأول', 'ربيع الآخر', 'جمادى الأولى', 'جمادى الآخرة', 'رجب', 'شعبان', 'رمضان', 'شوال', 'ذو القعدة', 'ذو الحجة']; const GM = ['يناير', 'فبراير', 'مارس', 'أبريل', 'مايو', 'يونيو', 'يوليو', 'أغسطس', 'سبتمبر', 'أكتوبر', 'نوفمبر', 'ديسمبر'];
  const show = () => { const dd = ymdFromSerial(serial), hh = hijriParts(serial); out.textContent = `${dd.d} ${GM[dd.m - 1]} ${dd.y}م  =  ${hh.d} ${MN[hh.m - 1]} ${hh.y}هـ`; };
  const fromG = () => { serial = dateSerial(+g.y.value, +g.m.value, +g.d.value); const hh = hijriParts(serial); h.y.value = hh.y; h.m.value = hh.m; h.d.value = hh.d; show(); };
  const fromH = () => { const s = hijriToSerial(+h.y.value, +h.m.value, +h.d.value); if (typeof s === 'number') { serial = s; const dd = ymdFromSerial(s); g.y.value = dd.y; g.m.value = dd.m; g.d.value = dd.d; show(); } };
  Object.values(g).forEach(i => i.addEventListener('input', fromG)); Object.values(h).forEach(i => i.addEventListener('input', fromH)); show();
  const trio = o => el('div', { class: 'row' }, o.y, o.m, o.d);
  dialog({ icon: 'calendar', title: t('Hijri date converter', 'محوّل التاريخ الهجري'), body: el('div', {}, el('p', { class: 'muted', text: t('Uses the Umm al-Qura calendar. Fields are year, month, day.', 'يعتمد تقويم أم القرى. الحقول: السنة، الشهر، اليوم.') }), field(t('Gregorian', 'ميلادي'), trio(g)), field(t('Hijri', 'هجري'), trio(h)), out), buttons: [{ label: t('Close', 'إغلاق') }, { label: t('Put in selected cell', 'ضعه في الخلية المحددة'), primary: true, run: () => { const a = app.sel.active; app.doc.run('Insert date', () => { app.doc.setInput(app.sheet, a.r, a.c, String(serial)); app.doc.styleRange(app.sheet, [{ r1: a.r, c1: a.c, r2: a.r, c2: a.c }], { nf: '[$-hijri][$-ar]d mmmm yyyy' }); }); } }] });
}
export function docInfo(app) {
  const { wb, meta } = app;
  const { source } = meta, p = wb.props;
  let cells = 0, formulas = 0, errors = 0, charts = 0, images = 0;
  for (const sheet of wb.sheets) {
    charts += sheet.charts.length;
    images += sheet.images.length;
    for (const c of sheet.cells.values()) {
      if (c.v != null || c.f != null) cells++;
      if (c.f != null) formulas++;
      if (isErr(c.v)) errors++;
    }
  }
  const date = ts => Number.isFinite(ts) && Math.abs(ts) <= 8.64e15 ? dateStr(ts) : t('Unavailable', 'غير متاح');
  const section = (title, rows) => el('section', {}, el('h3', { text: title }),
    el('dl', {}, ...rows.filter(([, value]) => value).flatMap(([label, value]) =>
      [el('dt', { text: label }), el('dd', { dir: 'auto', text: value })])));
  const body = el('div', { class: 'workbook-info' },
    el('h3', { dir: 'auto', text: meta.name || t('Untitled spreadsheet', 'جدول بلا عنوان') }),
    source && section(t('Original file', 'الملف الأصلي'), [
      [t('File name', 'اسم الملف'), source.name],
      [t('Format', 'الصيغة'), source.format],
      [t('Size', 'الحجم'), num(source.size) + t(' bytes', ' بايت')],
      [t('Workbook modified', 'آخر تعديل للمصنف'), date(p.modified)],
      [t('File timestamp', 'تاريخ تعديل الملف'), date(source.modified)],
      [t('Workbook created', 'إنشاء المصنف'), p.created != null && date(p.created)],
      [t('Author', 'المؤلف'), p.author], [t('Last edited by', 'آخر من عدّل الملف'), p.modifiedBy],
      [t('Application', 'التطبيق'), p.application], [t('Company', 'الشركة'), p.company],
      [t('Title', 'العنوان'), p.title], [t('Subject', 'الموضوع'), p.subject],
      [t('Description', 'الوصف'), p.description],
    ]),
    section(t('On this device', 'على هذا الجهاز'), [
      [source ? t('Imported', 'تاريخ الاستيراد') : t('Created', 'تاريخ الإنشاء'), date(meta.created)],
      [t('Last local edit', 'آخر تعديل محلي'), meta.edited ? date(meta.edited) : t('No recorded edits', 'لا توجد تعديلات مسجّلة')],
      [t('Last saved', 'آخر حفظ'), date(meta.updated)],
    ]),
    section(t('Contents', 'المحتويات'), [
      [t('Sheets', 'الأوراق'), num(wb.sheets.length)],
      [t('Cells with content', 'خلايا بها محتوى'), num(cells)],
      [t('Formulas', 'الصيغ'), num(formulas)], [t('Cell errors', 'أخطاء الخلايا'), num(errors)],
      [t('Charts', 'الرسوم البيانية'), num(charts)], [t('Pictures', 'الصور'), num(images)],
      [t('Named ranges', 'النطاقات المسماة'), num(wb.names.size)],
    ]));
  dialog({ icon: 'info', title: t('Document details', 'تفاصيل المستند'), body, buttons: [{ label: t('Close', 'إغلاق'), primary: true }] });
}
// Online features: what has been allowed to contact a third party, with a way to take it back.
function onlineBlock() {
  const host = el('div', { class: 'online-features' });
  const draw = () => {
    const granted = grantedConsents();
    host.replaceChildren(el('h3', { text: t('Online features', 'الميزات التي تحتاج الإنترنت') }),
      el('p', { class: 'online-note', text: t('Daftar works on your device. These features contact another service, and only after you agree.', 'يعمل دفتر على جهازك. هذه الميزات تتصل بخدمة أخرى، ولا تعمل إلا بعد موافقتك.') }),
      ...Object.entries(ONLINE_FEATURES).map(([id, f]) => el('div', { class: 'online-row' },
        el('span', { class: 'online-ic', html: icon(f.icon, '', 18) }),
        el('span', { class: 'grow' }, el('b', { text: f.name() }), el('small', { text: ' · ' + f.provider })),
        granted.includes(id)
          ? el('button', { class: 'btn small', type: 'button', onclick: () => { revokeConsent(id); draw(); }, text: t('Withdraw', 'سحب الموافقة') })
          : el('span', { class: 'online-off', text: t('Asks first', 'يسأل أولاً') }))));
  };
  draw();
  return host;
}
export function settingsDialog(app) {
  const wb = app.wb;
  dialog({ icon: 'sliders', title: t('Settings', 'الإعدادات'), body: el('div', {}, field(t('Language', 'اللغة'), select([['en', 'English'], ['ar', 'العربية']], getLang(), v => setLang(v))), field(t('Appearance', 'المظهر'), select([['light', t('Light', 'فاتح')], ['dark', t('Dark', 'داكن')]], getTheme(), v => setTheme(v))), field(t('Sheet appearance', 'مظهر الجدول'), select([['match', t('Same as the interface', 'مثل الواجهة')], ['light', t('Always light', 'فاتح دائماً')], ['dark', t('Always dark', 'داكن دائماً')]], getSheetMode(), v => setSheetMode(v))), field(t('Typed dates are read as', 'تُقرأ التواريخ المكتوبة بصيغة'), select([['mdy', t('Month / Day / Year', 'شهر / يوم / سنة')], ['dmy', t('Day / Month / Year', 'يوم / شهر / سنة')]], wb.locale.dateOrder, v => { wb.locale.dateOrder = v; app.meta.saved = false; app.autosave(); })), field(t('Default currency for the currency button', 'العملة الافتراضية لزر العملة'), select([['SAR', 'SAR · ر.س'], ['USD', 'USD · $'], ['EUR', 'EUR · €'], ['AED', 'AED · د.إ'], ['EGP', 'EGP · ج.م'], ['KWD', 'KWD · د.ك']], app.currencyCode(), v => { try { localStorage.setItem('daftar.currency', v); } catch { /* ignore */ } })), onlineBlock()), buttons: [{ label: t('Done', 'تم'), primary: true }] });
}
export function shortcutsDialog() {
  const M = isMac ? '⌘' : 'Ctrl'; const groups = [[t('General', 'عام'), [[`${M}+Z / ${M}+Y`, t('Undo / redo', 'تراجع / إعادة')], [`${M}+C / X / V`, t('Copy / cut / paste', 'نسخ / قص / لصق')], [`${M}+F / ${M}+H`, t('Find / replace', 'بحث / استبدال')], [`${M}+S`, t('Download as Excel', 'تنزيل بصيغة Excel')], [`${M}+Shift+P`, t('Search commands', 'ابحث عن أمر')], [`${M}+/`, t('Show shortcuts', 'عرض الاختصارات')]]], [t('Moving', 'التنقل'), [['← ↑ → ↓', t('Move one cell', 'خلية واحدة')], [`${M}+←↑→↓`, t('Jump to edge of data', 'إلى طرف البيانات')], ['Tab / Enter', t('Next cell right / down', 'الخلية التالية يميناً / أسفل')], ['Home / End', t('Row start / last used cell', 'بداية الصف / آخر خلية')], [`${M}+Home`, 'A1'], ['Shift+Space', t('Select row', 'تحديد الصف')], [`${M}+Space`, t('Select column', 'تحديد العمود')], [`${M}+A`, t('Select data, then all', 'تحديد البيانات ثم الكل')]]], [t('Editing', 'التحرير'), [['F2 / Enter', t('Edit cell', 'تحرير الخلية')], ['Alt+Enter', t('New line in a cell', 'سطر جديد في الخلية')], ['F4', t('Cycle $ in a reference', 'تبديل $ في المرجع')], [`${M}+D / ${M}+R`, t('Fill down / right', 'تعبئة لأسفل / لليمين')], [`${M}+;`, t('Insert today', 'إدراج تاريخ اليوم')], [`${M}+K`, t('Insert link', 'إدراج رابط')], ['Delete', t('Clear contents', 'مسح المحتوى')]]], [t('Format', 'التنسيق'), [[`${M}+B / I / U`, t('Bold / italic / underline', 'غامق / مائل / تسطير')], [`${M}+1`, t('Format cells', 'تنسيق الخلايا')], [`${M}+Shift+4 / 5`, t('Currency / percent', 'عملة / نسبة')], [`${M}+Shift+L`, t('Toggle filter', 'تشغيل/إيقاف التصفية')], [`${M}+\\`, t('Clear formatting', 'مسح التنسيق')]]]];
  dialog({ icon: 'keys', title: t('Keyboard shortcuts', 'اختصارات لوحة المفاتيح'), wide: true, body: el('div', { class: 'keys-grid' }, ...groups.map(([h, rows]) => el('div', {}, el('h3', { text: h }), ...rows.map(([k, d]) => el('div', { class: 'key-row' }, el('span', { class: 'kbd', dir: 'ltr', text: k }), el('span', { text: d })))))), buttons: [{ label: t('Close', 'إغلاق'), primary: true }] });
}
export function aboutDialog() {
  dialog({ icon: 'info', title: t('About Daftar', 'عن دفتر'), body: el('div', { class: 'about' }, el('p', { text: t('Daftar (دفتر) is Warraq\'s spreadsheet. It opens and saves Excel files, speaks Arabic and English, and keeps your data on this device.', 'دفتر هو جدول وَرَّاق الحسابي. يفتح ملفات Excel ويحفظها، ويتحدث العربية والإنجليزية، ويُبقي بياناتك على هذا الجهاز.') }), el('p', { class: 'muted', text: t('Formulas, charts, filters, validation, conditional formats, Hijri dates and number-to-words are built in. Nothing is uploaded.', 'الصيغ والرسوم والتصفية والتحقق والتنسيق الشرطي والتاريخ الهجري وكتابة الأرقام بالحروف مدمجة. لا يُرفع شيء.') }) ), buttons: [{ label: t('Close', 'إغلاق'), primary: true }] });
}

// ---- command palette --------------------------------------------------------------------------------------------------------------------------------------------------------------
export function palette(app) {
  const input = el('input', { class: 'input pal-input', type: 'search', placeholder: t('Type a command or a function…', 'اكتب أمراً أو اسم دالة…'), autofocus: true, 'aria-label': t('Search commands', 'ابحث عن أمر') });
  const list = el('div', { class: 'pal-list', role: 'listbox' }); let items = [], idx = 0; const d = { close: null };
  const entries = () => [...app.commands.values()].filter(c => c.id !== 'palette').map(c => ({ label: app.cmdLabel(c), keys: c.keys, icon: c.icon, run: () => app.run(c.id), disabled: c.enabled && !c.enabled(app) }));
  const draw = () => {
    const q = input.value.trim().toLowerCase(); let es = entries().filter(e => !e.disabled && (!q || e.label.toLowerCase().includes(q)));
    if (q.length > 1) for (const f of FN_DOCS.values()) if (f.name.toLowerCase().startsWith(q)) es.push({ label: f.name + ' — ' + (isAr() ? f.ar : f.en), icon: 'fx', run: () => { const a = app.sel.active; app.startEdit(a.r, a.c, { text: '=' + f.name + '(', mode: 'edit' }); } });
    items = es.slice(0, 40); idx = Math.min(idx, Math.max(0, items.length - 1));
    list.replaceChildren(...items.map((e, i) => el('button', { class: 'pal-item', type: 'button', role: 'option', 'aria-selected': String(i === idx), onclick: () => { d.close(); setTimeout(e.run, 20); }, onmousemove: () => { idx = i; [...list.children].forEach((x, j) => x.setAttribute('aria-selected', String(j === i))); } }, e.icon ? el('span', { html: icon(e.icon, '', 18) }) : el('span', { style: { width: '18px' } }), el('span', { class: 'grow', text: e.label }), e.keys ? el('span', { class: 'kbd', text: e.keys }) : null)));
    if (!items.length) list.append(el('p', { class: 'muted', style: { padding: '14px' }, text: t('Nothing matches.', 'لا شيء يطابق.') }));
  };
  input.addEventListener('input', () => { idx = 0; draw(); });
  input.addEventListener('keydown', e => { if (e.key === 'ArrowDown') { e.preventDefault(); idx = Math.min(items.length - 1, idx + 1); draw(); list.children[idx] && list.children[idx].scrollIntoView({ block: 'nearest' }); } else if (e.key === 'ArrowUp') { e.preventDefault(); idx = Math.max(0, idx - 1); draw(); list.children[idx] && list.children[idx].scrollIntoView({ block: 'nearest' }); } else if (e.key === 'Enter') { e.preventDefault(); e.stopPropagation(); const it = items[idx]; if (it) { d.close(); setTimeout(it.run, 20); } } });
  Object.assign(d, dialog({ icon: 'search', title: t('Search commands', 'ابحث عن أمر'), cls: 'palette no-enter', body: el('div', {}, input, list) })); draw();
}

// ---- printing ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------
export function printDialog(app, pdf) {
  const o = { scope: 'sheet', orient: app.sheet.print.orientation || 'portrait', fit: true, grid: app.sheet.print.gridlines, headers: app.sheet.print.headers, repeat: false };
  const hasSel = app.sel.last && (app.sel.last.r1 !== app.sel.last.r2 || app.sel.last.c1 !== app.sel.last.c2);
  dialog({ icon: 'print', title: pdf ? t('Save as PDF', 'حفظ بصيغة PDF') : t('Print', 'طباعة'), body: el('div', {}, pdf ? el('p', { class: 'muted', text: t('Your browser will open its print window. Choose “Save as PDF” as the destination.', 'سيفتح المتصفح نافذة الطباعة. اختر «حفظ بصيغة PDF» كوجهة.') }) : null, field(t('What to print', 'ما سيُطبع'), select([['sheet', t('This sheet', 'هذه الورقة')], ...(hasSel ? [['selection', t('Selected cells', 'الخلايا المحددة')]] : []), ['book', t('All sheets', 'كل الأوراق')]], o.scope, v => { o.scope = v; })), field(t('Orientation', 'الاتجاه'), select([['portrait', t('Portrait', 'عمودي')], ['landscape', t('Landscape', 'أفقي')]], o.orient, v => { o.orient = v; })), check(t('Fit to page width', 'ملاءمة عرض الصفحة'), true, v => { o.fit = v; }), check(t('Show gridlines', 'إظهار خطوط الشبكة'), o.grid, v => { o.grid = v; app.sheet.print.gridlines = v; }), check(t('Show row and column headers', 'إظهار ترويسات الصفوف والأعمدة'), o.headers, v => { o.headers = v; app.sheet.print.headers = v; }), check(t('Repeat the first row on every page', 'تكرار الصف الأول في كل صفحة'), false, v => { o.repeat = v; })), buttons: [{ label: t('Cancel', 'إلغاء') }, { label: pdf ? t('Open print window', 'فتح نافذة الطباعة') : t('Print', 'طباعة'), primary: true, run: () => { app.commitActive(); buildPrintHtml(app, o); } }] });
}
void closePops; void showMenu; void popover; void confirmDialog; void pickColor; void esc; void rangeContains; void parseCell; void isErr; void describeDv; void ago;
