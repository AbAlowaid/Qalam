// Starter spreadsheets. Each one is built with the same editing calls a person would use, so formulas, formats and charts are real.
import { Doc } from './engine/doc.js';
import './engine/doc-ops.js';
import { MAXC, parseCell, colName } from './engine/values.js';
import { isAr } from './i18n.js';

const A1 = a => parseCell(a);
function put(doc, sh, at, v) { const { r, c } = A1(at); if (v === null || v === undefined || v === '') return; if (typeof v === 'number') doc.setCellRaw(sh, r, c, { ...(sh.getCell(r, c) || {}), v }); else doc.setInput(sh, r, c, v); }
function grid(doc, sh, at, rows) { const { r, c } = A1(at); rows.forEach((row, i) => row.forEach((v, j) => put(doc, sh, colName(c + j) + (r + i + 1), v))); }
const fmt = (doc, sh, rng, patch) => { const [a, b] = rng.split(':'); const p = A1(a), q = A1(b || a); doc.styleRange(sh, [{ r1: p.r, c1: p.c, r2: q.r, c2: q.c }], patch); };
const widths = (sh, arr) => arr.forEach((w, i) => w && sh.colSize.set(i, w));
const L = (en, ar) => (isAr() ? ar : en);
const GREEN = '#1B7A53', SOFT = '#E6F2EC', INK = '#17262E';
function title(doc, sh, at, text) {
  put(doc, sh, at, text);
  sh.rowSize.set(A1(at).r, 42);
  fmt(doc, sh, at, { b: true, sz: 18, c: GREEN, va: 'm' });
}
function header(doc, sh, rng) { fmt(doc, sh, rng, { b: true, bg: GREEN, c: '#FFFFFF', ha: 'c', va: 'm' }); }
const q = n => (/[^A-Za-z0-9_]/.test(n) ? "'" + n.replace(/'/g, "''") + "'" : n);

function make(build) { const doc = new Doc(); const sh = doc.wb.sheets[0]; doc.run('Template', () => build(doc, sh)); doc.undoStack.length = 0; doc.redoStack.length = 0; doc.dirty = false; doc.calc.fullRecalc(); return doc; }
function chart(sh, o) { sh.charts.push({ id: 'ch' + Math.random().toString(36).slice(2, 7), grid: true, ...o }); }

export const TEMPLATES = [
  { id: 'blank', en: 'Blank', ar: 'جدول فارغ', desc: [ 'Start from an empty sheet.', 'ابدأ من ورقة فارغة.' ], color: '#1B7A53', build: () => { const d = new Doc(); d.wb.sheets[0].rtl = isAr(); return d; } },
  { id: 'budget', en: 'Monthly budget', ar: 'الميزانية الشهرية', desc: ['Plan income and spending, see what is left.', 'خطّط للدخل والإنفاق وتعرّف على المتبقي.'], color: '#2D5FA8', build: () => make((doc, sh) => {
    sh.name = L('Budget', 'الميزانية'); sh.rtl = isAr(); sh.showGrid = false;
    title(doc, sh, 'A1', L('Monthly budget', 'الميزانية الشهرية'));
    grid(doc, sh, 'A3', [[L('Income', 'الدخل'), L('Planned', 'المخطط'), L('Actual', 'الفعلي'), L('Difference', 'الفرق')], [L('Salary', 'الراتب'), 9000, 9000, '=C4-B4'], [L('Side work', 'عمل إضافي'), 1500, 1800, '=C5-B5'], [L('Other', 'أخرى'), 300, 150, '=C6-B6'], [L('Total income', 'إجمالي الدخل'), '=SUM(B4:B6)', '=SUM(C4:C6)', '=C7-B7']]);
    grid(doc, sh, 'A9', [[L('Spending', 'الإنفاق'), L('Planned', 'المخطط'), L('Actual', 'الفعلي'), L('Difference', 'الفرق')], [L('Housing', 'السكن'), 3000, 3000, '=B10-C10'], [L('Food', 'الطعام'), 1800, 2100, '=B11-C11'], [L('Transport', 'المواصلات'), 900, 760, '=B12-C12'], [L('Utilities', 'الفواتير'), 600, 640, '=B13-C13'], [L('Health', 'الصحة'), 400, 250, '=B14-C14'], [L('Education', 'التعليم'), 800, 800, '=B15-C15'], [L('Leisure', 'الترفيه'), 500, 680, '=B16-C16'], [L('Savings', 'الادخار'), 1500, 1500, '=B17-C17'], [L('Total spending', 'إجمالي الإنفاق'), '=SUM(B10:B17)', '=SUM(C10:C17)', '=B18-C18']]);
    grid(doc, sh, 'A20', [[L('Left over this month', 'المتبقي هذا الشهر'), '=B7-B18', '=C7-C18', '=C20-B20']]);
    header(doc, sh, 'A3:D3'); header(doc, sh, 'A9:D9'); fmt(doc, sh, 'A7:D7', { b: true, bg: SOFT }); fmt(doc, sh, 'A18:D18', { b: true, bg: SOFT }); fmt(doc, sh, 'A20:D20', { b: true, sz: 13, bg: '#FFF3C4' });
    fmt(doc, sh, 'B4:D7', { nf: '#,##0' }); fmt(doc, sh, 'B10:D18', { nf: '#,##0' }); fmt(doc, sh, 'B20:D20', { nf: '#,##0' });
    doc.setBorders(sh, { r1: 2, c1: 0, r2: 6, c2: 3 }, 'all', 'thin', '#CFC9B8'); doc.setBorders(sh, { r1: 8, c1: 0, r2: 17, c2: 3 }, 'all', 'thin', '#CFC9B8');
    sh.cf.push({ id: 'b1', ranges: [{ r1: 9, c1: 3, r2: 17, c2: 3 }], type: 'cellIs', op: 'lessThan', formulas: ['0'], dxf: { bg: '#FFC7CE', c: '#9C0006' }, priority: 1 }, { id: 'b2', ranges: [{ r1: 3, c1: 3, r2: 6, c2: 3 }], type: 'cellIs', op: 'lessThan', formulas: ['0'], dxf: { bg: '#FFC7CE', c: '#9C0006' }, priority: 2 });
    widths(sh, [190, 110, 110, 110]);
    chart(sh, { type: 'column', title: L('Planned vs actual spending', 'الإنفاق المخطط مقابل الفعلي'), anchor: { r: 2, c: 5, dx: 10, dy: 0 }, w: 520, h: 330, legend: 'bottom', series: [{ name: `${q(sh.name)}!$B$9`, cats: `${q(sh.name)}!$A$10:$A$17`, vals: `${q(sh.name)}!$B$10:$B$17`, color: '#9CB7D8' }, { name: `${q(sh.name)}!$C$9`, cats: `${q(sh.name)}!$A$10:$A$17`, vals: `${q(sh.name)}!$C$10:$C$17`, color: '#2D5FA8' }] });
  }) },
  { id: 'invoice', en: 'Invoice', ar: 'فاتورة', desc: ['Totals, VAT and the amount written in words.', 'المجاميع والضريبة والمبلغ بالحروف.'], color: '#B8620A', build: () => make((doc, sh) => {
    sh.name = L('Invoice', 'فاتورة'); sh.rtl = isAr(); sh.showGrid = false; const ar = isAr();
    title(doc, sh, 'A1', L('Tax invoice', 'فاتورة ضريبية')); put(doc, sh, 'A2', L('Your company name', 'اسم شركتك')); fmt(doc, sh, 'A2', { b: true, sz: 12 });
    grid(doc, sh, 'A4', [[L('Invoice no.', 'رقم الفاتورة'), 'INV-1001', '', L('Date', 'التاريخ'), '=TODAY()'], [L('Customer', 'العميل'), L('Customer name', 'اسم العميل'), '', L('Hijri date', 'التاريخ الهجري'), `=HIJRI(E4,"${ar ? '[$-ar]' : ''}d mmmm yyyy")`]]);
    fmt(doc, sh, 'E4', { nf: ar ? 'dd/mm/yyyy' : 'yyyy-mm-dd', ha: ar ? 'r' : 'l' }); fmt(doc, sh, 'A4:A5', { b: true }); fmt(doc, sh, 'D4:D5', { b: true });
    grid(doc, sh, 'A8', [[L('Description', 'البيان'), L('Qty', 'الكمية'), L('Unit price', 'سعر الوحدة'), '', L('Amount', 'المبلغ')], [L('Consulting hours', 'ساعات استشارية'), 12, 350, '', '=B9*C9'], [L('Design work', 'أعمال تصميم'), 1, 2800, '', '=B10*C10'], [L('Hosting (annual)', 'استضافة (سنوية)'), 1, 960, '', '=B11*C11'], ['', '', '', '', ''], ['', '', '', '', '']]);
    header(doc, sh, 'A8:E8'); fmt(doc, sh, 'C9:E13', { nf: '#,##0.00' }); fmt(doc, sh, 'B9:B13', { ha: 'c' });
    for (let r = 9; r <= 13; r++) if (r > 11) put(doc, sh, `E${r}`, `=IF(B${r}="","",B${r}*C${r})`);
    doc.setBorders(sh, { r1: 7, c1: 0, r2: 12, c2: 4 }, 'all', 'thin', '#CFC9B8');
    grid(doc, sh, 'D15', [[L('Subtotal', 'المجموع الفرعي'), '=SUM(E9:E13)'], [L('VAT 15%', 'ضريبة القيمة المضافة 15%'), '=E15*0.15'], [L('Total', 'الإجمالي'), '=E15+E16']]);
    fmt(doc, sh, 'E15:E17', { nf: '#,##0.00' }); fmt(doc, sh, 'D17:E17', { b: true, sz: 13, bg: '#FFF3C4' }); doc.setBorders(sh, { r1: 14, c1: 3, r2: 16, c2: 4 }, 'outer', 'thin', '#CFC9B8');
    put(doc, sh, 'A15', L('Total in words', 'المبلغ بالحروف')); fmt(doc, sh, 'A15', { b: true }); put(doc, sh, 'A16', `=SPELLNUMBER(E17,"${ar ? 'ar' : 'en'}","SAR")`); fmt(doc, sh, 'A16:C17', { wr: true, va: 't' }); doc.merge(sh, { r1: 15, c1: 0, r2: 16, c2: 2 });
    put(doc, sh, 'A19', L('Thank you for your business.', 'نشكر لكم تعاملكم معنا.')); fmt(doc, sh, 'A19', { i: true });
    widths(sh, [230, 70, 110, 140, 120]);
  }) },
  { id: 'attendance', en: 'Attendance', ar: 'سجل الحضور', desc: ['Tick the days. Totals and percentages follow.', 'ضع علامة على الأيام، والمجاميع والنسب تُحسب تلقائياً.'], color: '#6B3E8C', build: () => make((doc, sh) => {
    sh.name = L('Attendance', 'الحضور'); sh.rtl = isAr(); const days = 15; const names = isAr() ? ['أحمد', 'سارة', 'خالد', 'نورة', 'فهد', 'ريم', 'عمر', 'لينا'] : ['Ahmed', 'Sara', 'Khaled', 'Noura', 'Fahad', 'Reem', 'Omar', 'Lina'];
    put(doc, sh, 'A1', L('Name', 'الاسم')); for (let d = 1; d <= days; d++) doc.setCellRaw(sh, 0, d, { v: d }); put(doc, sh, colName(days + 1) + '1', L('Present', 'حضور')); put(doc, sh, colName(days + 2) + '1', L('%', 'النسبة'));
    names.forEach((n, i) => { put(doc, sh, 'A' + (i + 2), n); for (let d = 1; d <= days; d++) doc.setCellRaw(sh, i + 1, d, { v: (i * 7 + d * 3) % 5 !== 0 }); put(doc, sh, colName(days + 1) + (i + 2), `=COUNTIF(B${i + 2}:${colName(days)}${i + 2},TRUE)`); put(doc, sh, colName(days + 2) + (i + 2), `=${colName(days + 1)}${i + 2}/COUNTA($B$1:$${colName(days)}$1)`); });
    header(doc, sh, `A1:${colName(days + 2)}1`); fmt(doc, sh, `${colName(days + 2)}2:${colName(days + 2)}${names.length + 1}`, { nf: '0%', ha: 'c' }); fmt(doc, sh, `B2:${colName(days + 1)}${names.length + 1}`, { ha: 'c' });
    sh.dv.push({ ranges: [{ r1: 1, c1: 1, r2: names.length, c2: days }], type: 'checkbox', allowBlank: true, stop: 'stop' });
    sh.freeze = { r: 1, c: 1 }; widths(sh, [140]); for (let d = 1; d <= days; d++) sh.colSize.set(d, 40); sh.colSize.set(days + 1, 80); sh.colSize.set(days + 2, 80);
    sh.cf.push({ id: 'a1', ranges: [{ r1: 1, c1: days + 2, r2: names.length, c2: days + 2 }], type: 'dataBar', cfvo: [{ type: 'num', val: '0' }, { type: 'num', val: '1' }], color: '#6B3E8C', priority: 1 });
  }) },
  { id: 'grades', en: 'Gradebook', ar: 'كشف الدرجات', desc: ['Weighted grades, letter marks and a class summary.', 'درجات موزونة وتقديرات وملخص للصف.'], color: '#0B8A7A', build: () => make((doc, sh) => {
    sh.name = L('Grades', 'الدرجات'); sh.rtl = isAr(); const st = isAr() ? ['ليلى', 'يوسف', 'مها', 'سلمان', 'هدى', 'ماجد', 'دانة', 'طارق'] : ['Layla', 'Yousef', 'Maha', 'Salman', 'Huda', 'Majed', 'Dana', 'Tariq'];
    grid(doc, sh, 'A1', [[L('Weight', 'الوزن'), 0.1, 0.25, 0.25, 0.4, '=SUM(B1:E1)']]); fmt(doc, sh, 'A1:F1', { i: true, b: true }); fmt(doc, sh, 'B1:F1', { nf: '0%', ha: 'c' });
    grid(doc, sh, 'A3', [[L('Student', 'الطالب'), L('Quiz', 'اختبار قصير'), L('Midterm', 'نصفي'), L('Project', 'مشروع'), L('Final', 'نهائي'), L('Total', 'المجموع'), L('Grade', 'التقدير')]]); header(doc, sh, 'A3:G3');
    st.forEach((n, i) => { const r = i + 4; put(doc, sh, 'A' + r, n); [60 + (i * 9) % 35, 55 + (i * 17) % 40, 60 + (i * 11) % 38, 52 + (i * 23) % 46].forEach((v, j) => doc.setCellRaw(sh, r - 1, j + 1, { v })); put(doc, sh, 'F' + r, `=SUMPRODUCT(B${r}:E${r},$B$1:$E$1)`); put(doc, sh, 'G' + r, `=IFS(F${r}>=90,"A",F${r}>=80,"B",F${r}>=70,"C",F${r}>=60,"D",TRUE,"F")`); });
    const last = st.length + 3; grid(doc, sh, 'A' + (last + 2), [[L('Class average', 'متوسط الصف'), ...['B', 'C', 'D', 'E', 'F'].map(c => `=AVERAGE(${c}4:${c}${last})`)], [L('Highest', 'الأعلى'), ...['B', 'C', 'D', 'E', 'F'].map(c => `=MAX(${c}4:${c}${last})`)], [L('Lowest', 'الأدنى'), ...['B', 'C', 'D', 'E', 'F'].map(c => `=MIN(${c}4:${c}${last})`)]]);
    fmt(doc, sh, `B4:F${last + 4}`, { nf: '0.0', ha: 'c' }); fmt(doc, sh, `G4:G${last}`, { ha: 'c', b: true }); fmt(doc, sh, `A${last + 2}:F${last + 4}`, { b: true, bg: SOFT });
    sh.cf.push({ id: 'g1', ranges: [{ r1: 3, c1: 5, r2: last - 1, c2: 5 }], type: 'colorScale', colors: ['#F8696B', '#FFEB84', '#63BE7B'], cfvo: [{ type: 'min' }, { type: 'percentile', val: '50' }, { type: 'max' }], priority: 1 });
    sh.freeze = { r: 3, c: 1 }; widths(sh, [150, 90, 90, 90, 90, 90, 80]);
  }) },
  { id: 'loan', en: 'Loan calculator', ar: 'حاسبة القرض', desc: ['Monthly payment and a full repayment schedule.', 'القسط الشهري وجدول السداد الكامل.'], color: '#C2358F', build: () => make((doc, sh) => {
    sh.name = L('Loan', 'القرض'); sh.rtl = isAr(); sh.showGrid = false; title(doc, sh, 'A1', L('Loan calculator', 'حاسبة القرض'));
    grid(doc, sh, 'A3', [[L('Loan amount', 'مبلغ القرض'), 250000], [L('Annual interest rate', 'نسبة الفائدة السنوية'), 0.065], [L('Years', 'عدد السنوات'), 5], [L('Payments per year', 'الدفعات في السنة'), 12], [L('Payment', 'القسط'), '=-PMT(B4/B6,B5*B6,B3)'], [L('Total paid', 'إجمالي المدفوع'), '=B7*B5*B6'], [L('Total interest', 'إجمالي الفائدة'), '=B8-B3']]);
    fmt(doc, sh, 'B3:B4', { bg: '#FFF3C4' }); fmt(doc, sh, 'B5:B6', { bg: '#FFF3C4' }); fmt(doc, sh, 'B3', { nf: '#,##0' }); fmt(doc, sh, 'B4', { nf: '0.00%' }); fmt(doc, sh, 'B7:B9', { nf: '#,##0.00', b: true }); fmt(doc, sh, 'A3:A9', { b: true });
    doc.setBorders(sh, { r1: 2, c1: 0, r2: 8, c2: 1 }, 'all', 'thin', '#CFC9B8');
    grid(doc, sh, 'A12', [[L('No.', 'الرقم'), L('Opening balance', 'الرصيد الافتتاحي'), L('Interest', 'الفائدة'), L('Principal', 'الأصل'), L('Closing balance', 'الرصيد الختامي')]]); header(doc, sh, 'A12:E12');
    for (let i = 1; i <= 24; i++) { const r = 12 + i; grid(doc, sh, 'A' + r, [[`=IF(ROW()-12<=$B$5*$B$6,ROW()-12,"")`, i === 1 ? '=$B$3' : `=IF(A${r}="","",E${r - 1})`, `=IF(A${r}="","",B${r}*$B$4/$B$6)`, `=IF(A${r}="","",$B$7-C${r})`, `=IF(A${r}="","",B${r}-D${r})`]]); }
    fmt(doc, sh, 'B13:E36', { nf: '#,##0.00' }); fmt(doc, sh, 'A13:A36', { ha: 'c' }); widths(sh, [190, 150, 120, 120, 150]);
    chart(sh, { type: 'area', title: L('Remaining balance', 'الرصيد المتبقي'), anchor: { r: 2, c: 3, dx: 20, dy: 0 }, w: 430, h: 240, legend: 'none', series: [{ name: `${q(sh.name)}!$E$12`, cats: `${q(sh.name)}!$A$13:$A$36`, vals: `${q(sh.name)}!$E$13:$E$36`, color: '#C2358F' }] });
  }) },
  { id: 'tracker', en: 'Project tracker', ar: 'متابعة المشروع', desc: ['Tasks, owners, status and progress at a glance.', 'المهام والمسؤولون والحالة والتقدم بنظرة واحدة.'], color: '#B3445A', build: () => make((doc, sh) => {
    sh.name = L('Tasks', 'المهام'); sh.rtl = isAr(); const ar = isAr(); const S = ar ? ['لم تبدأ', 'قيد التنفيذ', 'مكتملة', 'متوقفة'] : ['Not started', 'In progress', 'Done', 'Blocked'];
    grid(doc, sh, 'A1', [[L('Task', 'المهمة'), L('Owner', 'المسؤول'), L('Status', 'الحالة'), L('Start', 'البداية'), L('Due', 'الاستحقاق'), L('Progress', 'التقدم'), L('Days left', 'الأيام المتبقية')]]); header(doc, sh, 'A1:G1');
    const tasks = ar ? [['تصميم الهوية', 'ريم', S[2], 0, 6, 1], ['بناء الصفحة الرئيسية', 'فهد', S[1], 3, 14, 0.6], ['كتابة المحتوى', 'سارة', S[1], 5, 12, 0.4], ['اختبار الجودة', 'خالد', S[0], 12, 20, 0], ['الإطلاق', 'نورة', S[3], 20, 24, 0.05]] : [['Brand design', 'Reem', S[2], 0, 6, 1], ['Build homepage', 'Fahad', S[1], 3, 14, 0.6], ['Write content', 'Sara', S[1], 5, 12, 0.4], ['Quality testing', 'Khaled', S[0], 12, 20, 0], ['Launch', 'Noura', S[3], 20, 24, 0.05]];
    tasks.forEach((t2, i) => { const r = i + 2; put(doc, sh, 'A' + r, t2[0]); put(doc, sh, 'B' + r, t2[1]); put(doc, sh, 'C' + r, t2[2]); put(doc, sh, 'D' + r, `=TODAY()+${t2[3] - 3}`); put(doc, sh, 'E' + r, `=TODAY()+${t2[4] - 3}`); doc.setCellRaw(sh, r - 1, 5, { v: t2[5] }); put(doc, sh, 'G' + r, `=IF(C${r}="${S[2]}","",MAX(0,E${r}-TODAY()))`); });
    fmt(doc, sh, 'D2:E30', { nf: ar ? 'dd/mm/yyyy' : 'd mmm yyyy', ha: 'c' }); fmt(doc, sh, 'F2:F30', { nf: '0%' }); fmt(doc, sh, 'G2:G30', { ha: 'c' });
    sh.dv.push({ ranges: [{ r1: 1, c1: 2, r2: 29, c2: 2 }], type: 'list', f1: '"' + S.join(',') + '"', allowBlank: true, dropdown: true, stop: 'stop' });
    sh.cf.push({ id: 't1', ranges: [{ r1: 1, c1: 2, r2: 29, c2: 2 }], type: 'cellIs', op: 'equal', formulas: [`"${S[2]}"`], dxf: { bg: '#C6EFCE', c: '#006100' }, priority: 1 }, { id: 't2', ranges: [{ r1: 1, c1: 2, r2: 29, c2: 2 }], type: 'cellIs', op: 'equal', formulas: [`"${S[3]}"`], dxf: { bg: '#FFC7CE', c: '#9C0006' }, priority: 2 }, { id: 't3', ranges: [{ r1: 1, c1: 2, r2: 29, c2: 2 }], type: 'cellIs', op: 'equal', formulas: [`"${S[1]}"`], dxf: { bg: '#FFEB9C', c: '#7A5200' }, priority: 3 }, { id: 't4', ranges: [{ r1: 1, c1: 5, r2: 29, c2: 5 }], type: 'dataBar', cfvo: [{ type: 'num', val: '0' }, { type: 'num', val: '1' }], color: '#B3445A', priority: 4 });
    sh.freeze = { r: 1, c: 0 }; widths(sh, [220, 110, 130, 120, 120, 130, 120]);
  }) },
];
void MAXC;
