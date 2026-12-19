// Every action in Daftar, in one registry shared by menus, the toolbar, the context menu, the palette and shortcuts.
import { MAXR, MAXC, colName, cellName, rangeName, parseRange } from './engine/values.js';
import { normRange } from './engine/model.js';
import { FORMATS } from './engine/numfmt.js';
import { t, isAr, toggleLang, toggleTheme, getSheetMode, setSheetMode } from './i18n.js';
import { toast, confirmDialog, closePops, dialog } from './ui-kit.js';
import { el } from './util.js';
import { install, isIOS } from '../../js/pwa.js';
import { applyFilter, restoreRows } from './marks.js';
import * as D from './dialogs.js';
import * as F from './files.js';
import { chartFromRange } from './chart-render.js';

export const isMac = /Mac|iPhone|iPad/.test(navigator.platform);
export const MOD = isMac ? '⌘' : 'Ctrl+';
const K = (s) => (isMac ? s.replace('Ctrl+', '⌘').replace('Alt+', '⌥').replace('Shift+', '⇧') : s);

export function registerCommands(app) {
  const cmds = new Map();
  const C = (id, en, ar, run, o = {}) => cmds.set(id, { id, en, ar, run, ...o, keys: o.keys ? K(o.keys) : undefined });
  const sh = () => app.sheet, doc = () => app.doc, sel = () => app.sel;
  const ranges = () => app.ranges.map(normRange);
  const last = () => normRange(app.sel.last);
  const cols = () => { const s = new Set(); for (const g of ranges()) for (let c = g.c1; c <= Math.min(g.c2, g.c1 + 3000); c++) s.add(c); return [...s]; };
  const rows = () => { const s = new Set(); for (const g of ranges()) for (let r = g.r1; r <= Math.min(g.r2, g.r1 + 30000); r++) s.add(r); return [...s]; };
  const st = () => app.activeStyle();

  // ---- file ----------------------------------------------------------------------------------------------------------------------------
  C('install', 'Install app', 'تثبيت التطبيق', async () => {
    const r = await install();
    if (r === 'accepted') toast(t('Warraq is installed', 'تم تثبيت وَرَّاق'));
    else if (r === 'manual') dialog({ icon: 'download', title: isIOS() ? t('Install Warraq on iPhone or iPad', 'تثبيت وَرَّاق على آيفون أو آيباد') : t('Install Warraq', 'تثبيت وَرَّاق'), body: el('p', { text: isIOS() ? t('In Safari, tap the Share button, then choose Add to Home Screen.', 'في سفاري، اضغط زر المشاركة ثم اختر «إضافة إلى الشاشة الرئيسية».') : t('Use your browser\'s menu and choose Install app, or Add to Home Screen.', 'استخدم قائمة المتصفح واختر «تثبيت التطبيق» أو «إضافة إلى الشاشة الرئيسية».'), style: { lineHeight: 1.6 } }), buttons: [{ label: t('OK', 'حسناً'), primary: true }] });
  }, { icon: 'download' });
  C('home', 'All spreadsheets', 'كل الجداول', () => app.goHome(), { icon: 'home' });
  C('new', 'New spreadsheet', 'جدول جديد', () => app.newDocument(), { icon: 'plus', keys: 'Alt+Shift+N' });
  C('open', 'Open file…', 'فتح ملف…', () => F.pickAndOpen(app), { icon: 'open', keys: 'Ctrl+O' });
  C('downloadXlsx', 'Download as Excel (.xlsx)', 'تنزيل بصيغة Excel ‏(.xlsx)', () => F.exportXlsx(app), { icon: 'download', keys: 'Ctrl+S' });
  C('downloadCsv', 'Download as CSV (.csv)', 'تنزيل بصيغة CSV ‏(.csv)', () => F.exportCsv(app, ','), { icon: 'download' });
  C('downloadTsv', 'Download as TSV (.tsv)', 'تنزيل بصيغة TSV ‏(.tsv)', () => F.exportCsv(app, '\t'), { icon: 'download' });
  C('downloadJson', 'Download backup (.daftar.json)', 'تنزيل نسخة احتياطية (.daftar.json)', () => F.exportBackup(app), { icon: 'download' });
  C('print', 'Print…', 'طباعة…', () => D.printDialog(app), { icon: 'print', keys: 'Ctrl+P' });
  C('pdf', 'Save as PDF…', 'حفظ بصيغة PDF…', () => D.printDialog(app, true), { icon: 'file' });
  C('rename', 'Rename', 'إعادة تسمية', () => { app.dom.docName.focus(); app.dom.docName.select(); }, { icon: 'tag' });
  C('copyDoc', 'Make a copy', 'إنشاء نسخة', () => F.makeCopy(app), { icon: 'copy' });
  C('deleteDoc', 'Delete this spreadsheet', 'حذف هذا الجدول', async () => { if (await confirmDialog(t('Delete spreadsheet', 'حذف الجدول'), t('This removes it from this device. Download a copy first if you may need it.', 'سيُحذف من هذا الجهاز. نزّل نسخة أولاً إن كنت قد تحتاجه.'), t('Delete', 'حذف'), true)) F.deleteCurrent(app); }, { icon: 'trash', danger: true });
  C('docInfo', 'Document details', 'تفاصيل المستند', () => D.docInfo(app), { icon: 'info' });

  // ---- edit ------------------------------------------------------------------------------------------------------------------------------------
  C('undo', 'Undo', 'تراجع', () => { app.commitActive(); doc().undo(); app.emit('selection'); }, { icon: 'undo', keys: 'Ctrl+Z', enabled: () => doc().canUndo });
  C('redo', 'Redo', 'إعادة', () => { doc().redo(); app.emit('selection'); }, { icon: 'redo', keys: 'Ctrl+Y', enabled: () => doc().canRedo });
  C('cut', 'Cut', 'قص', () => app.copySelection(true), { icon: 'cut', keys: 'Ctrl+X' });
  C('copy', 'Copy', 'نسخ', () => app.copySelection(false), { icon: 'copy', keys: 'Ctrl+C' });
  C('paste', 'Paste', 'لصق', () => app.paste('all'), { icon: 'paste', keys: 'Ctrl+V' });
  C('pasteValues', 'Paste values only', 'لصق القيم فقط', () => app.paste('values'), { keys: 'Ctrl+Shift+V' });
  C('pasteFormulas', 'Paste formulas only', 'لصق الصيغ فقط', () => app.paste('formulas'));
  C('pasteFormats', 'Paste formatting only', 'لصق التنسيق فقط', () => app.paste('formats'));
  C('pasteTranspose', 'Paste transposed', 'لصق مع تبديل الصفوف والأعمدة', () => app.paste('all', { transpose: true }));
  C('pasteWidths', 'Paste column widths', 'لصق عرض الأعمدة', () => app.paste('widths'));
  C('pasteSpecial', 'Paste special…', 'لصق خاص…', () => D.pasteSpecial(app), { keys: 'Ctrl+Alt+V' });
  C('selectAll', 'Select all', 'تحديد الكل', () => { const g = sel().region(); const a = sel().ranges.length === 1 && g && !(sel().last.r1 === g.r1 && sel().last.r2 === g.r2 && sel().last.c1 === g.c1 && sel().last.c2 === g.c2) ? g : null; if (a) sel().set([a], sel().active, sel().active); else sel().all(); }, { keys: 'Ctrl+A' });
  C('clearValues', 'Clear contents', 'مسح المحتوى', () => app.clearSelection('values'), { keys: 'Delete' });
  C('clearFormats', 'Clear formatting', 'مسح التنسيق', () => app.clearSelection('formats'), { icon: 'clearFmt', keys: 'Ctrl+\\' });
  C('clearAll', 'Clear all', 'مسح الكل', () => app.clearSelection('all'), { icon: 'eraser' });
  C('find', 'Find…', 'بحث…', () => D.findPanel(app, false), { icon: 'search', keys: 'Ctrl+F' });
  C('replace', 'Find and replace…', 'بحث واستبدال…', () => D.findPanel(app, true), { icon: 'replace', keys: 'Ctrl+H' });
  C('goto', 'Go to…', 'انتقال إلى…', () => { app.dom.nameBox.focus(); app.dom.nameBox.select(); }, { keys: 'Ctrl+G' });
  C('fillDown', 'Fill down', 'تعبئة لأسفل', () => doc().fillFromEdge(sh(), last(), 'down'), { keys: 'Ctrl+D' });
  C('fillRight', 'Fill right', 'تعبئة لليمين', () => doc().fillFromEdge(sh(), last(), 'right'), { keys: 'Ctrl+R' });
  C('fillSeries', 'Fill series…', 'تعبئة سلسلة…', () => D.fillSeries(app));
  C('today', 'Insert today\'s date', 'إدراج تاريخ اليوم', () => { const n = new Date(); app.startEdit(sel().active.r, sel().active.c, { text: `${n.getFullYear()}-${String(n.getMonth() + 1).padStart(2, '0')}-${String(n.getDate()).padStart(2, '0')}`, mode: 'edit' }); app.editor.commit({ move: 'stay' }); }, { keys: 'Ctrl+;' });
  C('now', 'Insert current time', 'إدراج الوقت الحالي', () => { const n = new Date(); app.startEdit(sel().active.r, sel().active.c, { text: `${String(n.getHours()).padStart(2, '0')}:${String(n.getMinutes()).padStart(2, '0')}`, mode: 'edit' }); app.editor.commit({ move: 'stay' }); }, { keys: 'Ctrl+Shift+;' });

  // ---- insert / delete cells ---------------------------------------------------------------------------------------------------------------------
  C('insertRowAbove', 'Insert row above', 'إدراج صف أعلى', () => { const g = last(); const n = g.r2 - g.r1 + 1; doc().insertLines(sh(), 'row', g.r1, n); sel().set([{ r1: g.r1, c1: g.c1, r2: g.r2, c2: g.c2 }], { r: g.r1, c: sel().active.c }); }, { icon: 'insertRow' });
  C('insertRowBelow', 'Insert row below', 'إدراج صف أسفل', () => { const g = last(); const n = g.r2 - g.r1 + 1; doc().insertLines(sh(), 'row', g.r2 + 1, n); sel().set([{ r1: g.r2 + 1, c1: g.c1, r2: g.r2 + n, c2: g.c2 }], { r: g.r2 + 1, c: sel().active.c }); }, { icon: 'insertRow' });
  C('insertColLeft', 'Insert column left', 'إدراج عمود قبل', () => { const g = last(); const n = g.c2 - g.c1 + 1; doc().insertLines(sh(), 'col', g.c1, n); sel().set([{ r1: g.r1, c1: g.c1, r2: g.r2, c2: g.c2 }], { r: sel().active.r, c: g.c1 }); }, { icon: 'insertCol' });
  C('insertColRight', 'Insert column right', 'إدراج عمود بعد', () => { const g = last(); const n = g.c2 - g.c1 + 1; doc().insertLines(sh(), 'col', g.c2 + 1, n); sel().set([{ r1: g.r1, c1: g.c2 + 1, r2: g.r2, c2: g.c2 + n }], { r: sel().active.r, c: g.c2 + 1 }); }, { icon: 'insertCol' });
  C('deleteRows', 'Delete rows', 'حذف الصفوف', () => { const g = last(); doc().deleteLines(sh(), 'row', g.r1, g.r2 - g.r1 + 1); sel().cell(g.r1, sel().active.c); }, { icon: 'trash' });
  C('deleteCols', 'Delete columns', 'حذف الأعمدة', () => { const g = last(); doc().deleteLines(sh(), 'col', g.c1, g.c2 - g.c1 + 1); sel().cell(sel().active.r, g.c1); }, { icon: 'trash' });
  C('hideRows', 'Hide rows', 'إخفاء الصفوف', () => app.setRowHidden(rows(), true), { icon: 'eyeOff' });
  C('showRows', 'Show hidden rows', 'إظهار الصفوف المخفية', () => { const g = last(); const hid = []; for (let r = Math.max(0, g.r1 - 1); r <= g.r2 + 1; r++) if (sh().rowSize.get(r) === 0) hid.push(r); if (hid.length) { doc().setSizes(sh(), 'row', hid, sh().rowSize.def); } }, { icon: 'eye' });
  C('hideCols', 'Hide columns', 'إخفاء الأعمدة', () => app.setColHidden(cols(), true), { icon: 'eyeOff' });
  C('showCols', 'Show hidden columns', 'إظهار الأعمدة المخفية', () => { const g = last(); const hid = []; for (let c = Math.max(0, g.c1 - 1); c <= g.c2 + 1; c++) if (sh().colSize.get(c) === 0) hid.push(c); if (hid.length) doc().setSizes(sh(), 'col', hid, sh().colSize.def); }, { icon: 'eye' });
  C('resizeCols', 'Resize columns…', 'تغيير عرض الأعمدة…', () => D.resizeDialog(app, 'col'));
  C('resizeRows', 'Resize rows…', 'تغيير ارتفاع الصفوف…', () => D.resizeDialog(app, 'row'));
  C('fitCols', 'Fit column width to data', 'ملاءمة العرض مع المحتوى', () => app.autofitCols(cols()));
  C('fitRows', 'Fit row height to data', 'ملاءمة الارتفاع مع المحتوى', () => app.autofitRows(rows().slice(0, 2000)));
  C('addSheet', 'Add sheet', 'إضافة ورقة', () => app.addSheet(), { icon: 'plus', keys: 'Shift+F11' });
  C('link', 'Insert link…', 'إدراج رابط…', () => D.linkDialog(app), { icon: 'link', keys: 'Ctrl+K' });
  C('note', 'Add note…', 'إضافة ملاحظة…', () => D.noteDialog(app), { icon: 'note', keys: 'Shift+F2' });
  C('picture', 'Insert picture…', 'إدراج صورة…', () => F.pickPicture(app), { icon: 'image' });
  C('dropdown', 'Dropdown list…', 'قائمة منسدلة…', () => D.validationDialog(app, 'list'), { icon: 'down' });
  C('checkbox', 'Checkbox', 'خانة اختيار', () => { const g = ranges(); const sheet = sh(); doc().structural('Checkbox', () => { sheet.dv.push({ ranges: g, type: 'checkbox', allowBlank: true, stop: 'stop' }); }); doc().run('Checkbox', () => { for (const rg of g) for (let r = rg.r1; r <= Math.min(rg.r2, rg.r1 + 5000); r++) for (let c = rg.c1; c <= rg.c2; c++) { const x = sheet.getCell(r, c); if (!x || typeof x.v !== 'boolean') doc().setCellRaw(sheet, r, c, { ...(x || {}), v: false }); } }); }, { icon: 'check' });
  C('insertFunction', 'Insert function…', 'إدراج دالة…', () => D.functionDialog(app), { icon: 'fx' });
  for (const [id, en, ar, fn] of [['sum', 'Sum', 'المجموع', 'SUM'], ['average', 'Average', 'المتوسط', 'AVERAGE'], ['count', 'Count numbers', 'عدّ الأعداد', 'COUNT'], ['max', 'Max', 'الأكبر', 'MAX'], ['min', 'Min', 'الأصغر', 'MIN']]) C(id, en, ar, () => app.autoFunction(fn), { icon: 'sigma' });

  // ---- view ----------------------------------------------------------------------------------------------------------------------------------------
  const freeze = (r, c) => { doc().setSheetProp(sh(), 'freeze', { r, c }); app.grid.invalidate(); app.emit('selection'); };
  C('freezeNone', 'No frozen rows or columns', 'بلا تجميد', () => freeze(0, 0));
  C('freezeRow1', 'Freeze 1 row', 'تجميد صف واحد', () => freeze(1, sh().freeze.c), { icon: 'freeze' });
  C('freezeRow2', 'Freeze 2 rows', 'تجميد صفين', () => freeze(2, sh().freeze.c));
  C('freezeCol1', 'Freeze 1 column', 'تجميد عمود واحد', () => freeze(sh().freeze.r, 1), { icon: 'freeze' });
  C('freezeCol2', 'Freeze 2 columns', 'تجميد عمودين', () => freeze(sh().freeze.r, 2));
  C('freezeHere', 'Freeze up to current cell', 'تجميد حتى الخلية الحالية', () => freeze(sel().active.r, sel().active.c), { icon: 'freeze' });
  C('gridlines', 'Gridlines', 'خطوط الشبكة', () => { sh().showGrid = !sh().showGrid; app.grid.invalidate(); app.emit('selection'); app.meta.saved = false; app.autosave(); }, { active: () => sh().showGrid });
  C('headers', 'Row and column headers', 'ترويسات الصفوف والأعمدة', () => { sh().showHeaders = sh().showHeaders === false; app.grid.invalidate(); app.layoutObjects(); app.emit('selection'); app.meta.saved = false; app.autosave(); }, { active: () => sh().showHeaders !== false });
  C('formulaBar', 'Formula bar', 'شريط الصيغة', () => app.toggleFormulaBar(), { active: () => !app.dom.app.classList.contains('no-fbar') });
  C('rtl', 'Right-to-left sheet', 'ورقة من اليمين إلى اليسار', () => { doc().setSheetProp(sh(), 'rtl', !sh().rtl); app.grid.clampScroll(); app.grid.invalidate(); app.layoutObjects(); app.emit('selection'); }, { icon: 'rtl', active: () => sh().rtl });
  C('zoomIn', 'Zoom in', 'تكبير', () => app.zoomBy(0.1), { icon: 'zoom', keys: 'Ctrl+=' });
  C('zoomOut', 'Zoom out', 'تصغير', () => app.zoomBy(-0.1), { icon: 'minus', keys: 'Ctrl+-' });
  C('zoomSelection', 'Zoom to selection', 'تكبير التحديد', () => app.zoomToSelection(), { icon: 'zoom' });
  C('zoom100', 'Zoom 100%', 'تكبير 100%', () => app.setZoom(1), { keys: 'Ctrl+0' });
  C('fullscreen', 'Full screen', 'ملء الشاشة', () => { if (document.fullscreenElement) document.exitFullscreen(); else document.documentElement.requestFullscreen && document.documentElement.requestFullscreen(); });
  C('theme', 'Light / dark', 'فاتح / داكن', () => toggleTheme(), { icon: 'moon' });
  C('lang', 'English / العربية', 'العربية / English', () => toggleLang(), { icon: 'lang' });
  C('density', 'Row density', 'كثافة الصفوف', () => D.densityDialog(app));

  // ---- format ------------------------------------------------------------------------------------------------------------------------------------------
  C('bold', 'Bold', 'غامق', () => app.toggle('b'), { icon: 'bold', keys: 'Ctrl+B', active: () => !!st().b });
  C('italic', 'Italic', 'مائل', () => app.toggle('i'), { icon: 'italic', keys: 'Ctrl+I', active: () => !!st().i });
  C('underline', 'Underline', 'تسطير', () => app.toggle('u', { value: 1 }), { icon: 'underline', keys: 'Ctrl+U', active: () => !!st().u });
  C('strike', 'Strikethrough', 'يتوسطه خط', () => app.toggle('st'), { icon: 'strike', keys: 'Alt+Shift+5', active: () => !!st().st });
  C('alignLeft', 'Align left', 'محاذاة لليسار', () => app.format({ ha: 'l' }), { icon: 'alignLeft', keys: 'Ctrl+Shift+L', active: () => st().ha === 'l' });
  C('alignCenter', 'Align center', 'توسيط', () => app.format({ ha: 'c' }), { icon: 'alignCenter', keys: 'Ctrl+Shift+E', active: () => st().ha === 'c' });
  C('alignRight', 'Align right', 'محاذاة لليمين', () => app.format({ ha: 'r' }), { icon: 'alignRight', keys: 'Ctrl+Shift+R', active: () => st().ha === 'r' });
  C('alignAuto', 'Automatic alignment', 'محاذاة تلقائية', () => app.format({ ha: null }));
  C('alignJustify', 'Justify', 'ضبط', () => app.format({ ha: 'j' }), { icon: 'alignJustify', active: () => st().ha === 'j' });
  C('vTop', 'Align top', 'محاذاة للأعلى', () => app.format({ va: 't' }), { icon: 'vTop', active: () => st().va === 't' });
  C('vMid', 'Align middle', 'محاذاة للوسط', () => app.format({ va: 'm' }), { icon: 'vMid', active: () => st().va === 'm' });
  C('vBottom', 'Align bottom', 'محاذاة للأسفل', () => app.format({ va: null }), { icon: 'vBottom', active: () => !st().va });
  C('wrap', 'Wrap text', 'التفاف النص', () => { app.format({ wr: st().wr ? null : true }); }, { icon: 'wrap', active: () => !!st().wr });
  C('indentMore', 'Increase indent', 'زيادة المسافة البادئة', () => app.format(s => ({ ind: Math.min(15, (s.ind || 0) + 1) })));
  C('indentLess', 'Decrease indent', 'تقليل المسافة البادئة', () => app.format(s => ({ ind: Math.max(0, (s.ind || 0) - 1) || null })));
  C('rotate', 'Text rotation', 'تدوير النص', () => D.rotateMenu(app), { icon: 'rotate' });
  C('fontSizeUp', 'Increase font size', 'تكبير الخط', () => app.stepSize(1), { keys: 'Ctrl+Shift+.' });
  C('fontSizeDown', 'Decrease font size', 'تصغير الخط', () => app.stepSize(-1), { keys: 'Ctrl+Shift+,' });
  C('mergeAll', 'Merge all', 'دمج الكل', () => { for (const g of ranges()) doc().merge(sh(), g, 'all'); app.sel.set(app.ranges, sel().active); }, { icon: 'merge' });
  C('mergeRows', 'Merge horizontally', 'دمج أفقياً', () => { for (const g of ranges()) doc().merge(sh(), g, 'rows'); }, { icon: 'merge' });
  C('mergeCols', 'Merge vertically', 'دمج عمودياً', () => { for (const g of ranges()) doc().merge(sh(), g, 'cols'); }, { icon: 'merge' });
  C('unmerge', 'Unmerge', 'إلغاء الدمج', () => { for (const g of ranges()) doc().unmerge(sh(), g); });
  C('formatCells', 'Format cells…', 'تنسيق الخلايا…', () => D.formatCells(app), { icon: 'sliders', keys: 'Ctrl+1' });
  C('numGeneral', 'Automatic', 'تلقائي', () => app.setNumFmt('General'), { keys: 'Ctrl+Shift+`' });
  C('numNumber', 'Number', 'رقم', () => app.setNumFmt(FORMATS.number), { icon: 'hash', keys: 'Ctrl+Shift+1' });
  C('numInteger', 'Number, no decimals', 'رقم بدون كسور', () => app.setNumFmt(FORMATS.integer));
  C('numPercent', 'Percent', 'نسبة مئوية', () => app.setNumFmt(st().nf && /%/.test(st().nf) ? 'General' : FORMATS.percent), { icon: 'percent', keys: 'Ctrl+Shift+5', active: () => /%/.test(st().nf || '') });
  C('numCurrency', 'Currency', 'عملة', () => app.setNumFmt(app.currencyFormat()), { icon: 'currency', keys: 'Ctrl+Shift+4' });
  C('numAccounting', 'Accounting', 'محاسبي', () => app.setNumFmt(FORMATS.accounting));
  C('numScientific', 'Scientific', 'علمي', () => app.setNumFmt(FORMATS.scientific));
  C('numDate', 'Date', 'تاريخ', () => app.setNumFmt(FORMATS.dateISO), { keys: 'Ctrl+Shift+3' });
  C('numDateLong', 'Long date', 'تاريخ طويل', () => app.setNumFmt(isAr() ? '[$-ar]dddd d mmmm yyyy' : FORMATS.dateLong));
  C('numHijri', 'Hijri date', 'تاريخ هجري', () => app.setNumFmt(FORMATS.dateHijri));
  C('numHijriLong', 'Hijri date, long', 'تاريخ هجري طويل', () => app.setNumFmt(FORMATS.dateHijriLong));
  C('numTime', 'Time', 'وقت', () => app.setNumFmt(FORMATS.time), { keys: 'Ctrl+Shift+2' });
  C('numDateTime', 'Date and time', 'تاريخ ووقت', () => app.setNumFmt(FORMATS.dateTime));
  C('numText', 'Plain text', 'نص عادي', () => app.setNumFmt('@'));
  C('numFraction', 'Fraction', 'كسر', () => app.setNumFmt(FORMATS.fraction));
  C('numArabicDigits', 'Arabic digits (٠١٢)', 'الأرقام العربية (٠١٢)', () => app.format(s => ({ nf: (s.nf && /\[\$-arab\]/.test(s.nf) ? s.nf.replace('[$-arab]', '') : '[$-arab]' + (s.nf && s.nf !== 'General' ? s.nf : '#,##0.##')) })), { active: () => /\[\$-arab\]/.test(st().nf || '') });
  C('decUp', 'Increase decimal places', 'زيادة الخانات العشرية', () => app.decimals(1), { keys: 'Ctrl+Shift+.' });
  C('decDown', 'Decrease decimal places', 'تقليل الخانات العشرية', () => app.decimals(-1));
  C('textColor', 'Text colour', 'لون النص', (a, anchor) => D.pickFormatColor(app, anchor, 'c'), { icon: 'textColor' });
  C('fillColor', 'Fill colour', 'لون التعبئة', (a, anchor) => D.pickFormatColor(app, anchor, 'bg'), { icon: 'fill' });
  C('borders', 'Borders', 'الحدود', (a, anchor) => D.bordersMenu(app, anchor), { icon: 'borders' });
  C('paintFormat', 'Paint format', 'نسخ التنسيق', () => app.paintFormat(), { icon: 'paint', active: () => !!app.painter });
  C('conditional', 'Conditional formatting…', 'التنسيق الشرطي…', () => D.conditionalFormatting(app), { icon: 'spark' });
  C('altColors', 'Alternating colours', 'ألوان متناوبة', () => D.alternatingColors(app), { icon: 'table' });

  // ---- data ------------------------------------------------------------------------------------------------------------------------------------------------
  const sortBy = (o, asc) => { const f = sh().filter; let g = o && o.filterRange && f ? { r1: f.r1, c1: f.c1, r2: f.r2, c2: f.c2 } : last(); const col = o && o.col !== undefined ? o.col : sel().active.c; if (g.r1 === g.r2 && g.c1 === g.c2 || (g.r1 === 0 && g.r2 === MAXR - 1)) { const reg = sel().region(); if (reg) g = reg; } const header = !!(f && o && o.filterRange) || D.looksLikeHeader(app, g); doc().sortRange(sh(), g, [{ col, asc }], header); };
  C('sortAsc', 'Sort A → Z', 'ترتيب أ → ي', (o) => sortBy(o, true), { icon: 'sortAsc' });
  C('sortDesc', 'Sort Z → A', 'ترتيب ي → أ', (o) => sortBy(o, false), { icon: 'sortDesc' });
  C('sortRange', 'Sort range…', 'ترتيب النطاق…', () => D.sortDialog(app), { icon: 'sort' });
  C('sparkline', 'Sparkline…', 'مخطط مصغّر…', () => import('./sparkline.js').then(m => m.sparklineDialog(app)), { icon: 'sparkline' });
  C('sparklineClear', 'Remove sparklines', 'إزالة المخططات المصغّرة', () => import('./sparkline.js').then(m => m.removeSparklines(app.doc, app.sheet, app.ranges.map(normRange)) && app.grid.invalidate()), { icon: 'trash', enabled: () => app.sheet.sparks.length > 0 });
  C('geocode', 'Look up coordinates…', 'البحث عن الإحداثيات…', () => import('./geo/geocode.js').then(m => m.geocodeSelection(app)), { icon: 'pin' });
  C('rates', 'Exchange rates…', 'أسعار الصرف…', () => import('./rates.js').then(m => m.ratesDialog(app)), { icon: 'currency' });
  C('pivot', 'Pivot table…', 'جدول محوري…', () => import('./pivot.js').then(m => m.pivotDialog(app)), { icon: 'pivot' });
  C('pivotRefresh', 'Refresh pivot table', 'تحديث الجدول المحوري', () => import('./pivot.js').then(m => m.refreshPivot(app)), { icon: 'refresh', enabled: () => !!app.sheet.pivot });
  C('filter', 'Create a filter', 'إنشاء تصفية', () => {
    const s = sh(); if (s.filter) { doc().structural('Remove filter', () => { restoreRows(s); s.filter = null; }); app.emit('selection'); return; }
    let g = last(); if (g.r1 === g.r2 && g.c1 === g.c2 || g.r2 === MAXR - 1) { const reg = sel().region(); if (reg) g = reg; else { toast(t('Select the cells with your data first.', 'حدّد الخلايا التي تحتوي بياناتك أولاً.')); return; } }
    doc().structural('Create filter', () => { s.filter = { ...g, cols: {}, hiddenRows: [] }; }); app.emit('selection'); app.layoutMarks();
  }, { icon: 'filter', keys: 'Ctrl+Shift+L', active: () => !!sh().filter });
  C('clearFilters', 'Clear all filters', 'مسح كل التصفيات', () => { if (sh().filter) { applyFilter(app, f => { f.cols = {}; }); } });
  C('validation', 'Data validation…', 'التحقق من صحة البيانات…', () => D.validationDialog(app), { icon: 'shield' });
  C('dedupe', 'Remove duplicates…', 'إزالة التكرارات…', () => D.dedupeDialog(app));
  C('split', 'Split text to columns…', 'تقسيم النص إلى أعمدة…', () => D.splitDialog(app));
  C('trim', 'Trim whitespace', 'إزالة المسافات الزائدة', () => { let n = 0; doc().run('Trim', () => { for (const g of ranges()) doc()._eachExisting(sh(), g, (r, c, cell) => { if (typeof cell.v === 'string' && cell.f === undefined) { const v = cell.v.replace(/\s+/g, ' ').trim(); if (v !== cell.v) { doc().setCellRaw(sh(), r, c, { ...cell, v }); n++; } } }); }); toast(n ? t(`Cleaned ${n} cells.`, `تم تنظيف ${n} خلية.`) : t('Nothing to clean.', 'لا شيء للتنظيف.')); });
  C('names', 'Named ranges…', 'النطاقات المسماة…', () => D.namesDialog(app), { icon: 'tag' });
  C('chart', 'Chart', 'رسم بياني', (type) => app.insertChart(typeof type === 'string' ? type : 'column'), { icon: 'chart' });
  C('chartEdit', 'Edit chart', 'تعديل الرسم', (o) => D.chartPanel(app, o), { icon: 'chart' });
  C('recalc', 'Recalculate', 'إعادة الحساب', () => { app.doc.calc.fullRecalc(); app.grid.invalidate(); toast(t('Recalculated.', 'تمت إعادة الحساب.'), { ms: 1200 }); }, { keys: 'F9' });
  C('spellNumbers', 'Spell out numbers…', 'كتابة الأرقام بالحروف…', () => D.spellDialog(app), { icon: 'spark' });
  C('hijriTool', 'Hijri date converter…', 'محوّل التاريخ الهجري…', () => D.hijriDialog(app), { icon: 'calendar' });
  C('sheetMatch', 'Sheet follows the interface', 'الجدول مثل الواجهة', () => setSheetMode('match'), { icon: 'sliders', active: () => getSheetMode() === 'match' });
  C('sheetLight', 'Light sheet', 'جدول فاتح', () => setSheetMode('light'), { icon: 'sun', active: () => getSheetMode() === 'light' });
  C('sheetDark', 'Dark sheet', 'جدول داكن', () => setSheetMode('dark'), { icon: 'moon', active: () => getSheetMode() === 'dark' });
  C('streetMap', 'Street map…', 'خريطة الشوارع…', () => import('./geo/streetmap.js').then(m => m.openStreetMap(app)), { icon: 'pin' });
  C('settings', 'Settings…', 'الإعدادات…', () => D.settingsDialog(app), { icon: 'sliders' });
  C('shortcuts', 'Keyboard shortcuts', 'اختصارات لوحة المفاتيح', () => D.shortcutsDialog(app), { icon: 'keys', keys: 'Ctrl+/' });
  C('functions', 'Function list', 'قائمة الدوال', () => D.functionDialog(app, true), { icon: 'fx' });
  C('palette', 'Search commands…', 'ابحث عن أمر…', () => D.palette(app), { icon: 'search', keys: 'Ctrl+Shift+P' });
  C('about', 'About Daftar', 'عن دفتر', () => D.aboutDialog(app), { icon: 'info' });

  app.commands = cmds;
  app.run = (id, ...args) => { const c = cmds.get(id); if (!c) return; if (c.enabled && !c.enabled(app)) return; closePops(); return c.run(...args.length ? args : [undefined], args[0] && args[0].nodeType ? args[0] : undefined); };
  app.cmdLabel = c => (isAr() ? c.ar : c.en);
  // Icons for commands that do not name one above, so every menu row has a glyph.
  const ICONS_BY_ID = {"pasteValues": "hash", "pasteFormulas": "fx", "pasteFormats": "paint", "pasteTranspose": "swap", "pasteWidths": "ruler", "pasteSpecial": "paste", "selectAll": "grid", "clearValues": "eraser", "goto": "goto", "fillDown": "fillDown", "fillRight": "fillRight", "fillSeries": "series", "today": "calendar", "now": "clock", "resizeCols": "resizeW", "resizeRows": "resizeH", "fitCols": "fitW", "fitRows": "fitH", "freezeNone": "freeze", "freezeRow2": "freeze", "freezeCol2": "freeze", "gridlines": "grid", "headers": "headers", "formulaBar": "fx", "zoom100": "zoom", "fullscreen": "expand", "density": "density", "alignAuto": "alignAuto", "indentMore": "indentMore", "indentLess": "indentLess", "fontSizeUp": "sizeUp", "fontSizeDown": "sizeDown", "unmerge": "unmerge", "numGeneral": "hash", "numInteger": "hash", "numAccounting": "currency", "numScientific": "sci", "numDate": "calendar", "numDateLong": "calendar", "numHijri": "calendar", "numHijriLong": "calendar", "numTime": "clock", "numDateTime": "calendar", "numText": "textT", "numFraction": "fraction", "numArabicDigits": "lang", "decUp": "decUp", "decDown": "decDown", "clearFilters": "filterClear", "dedupe": "dedupe", "split": "splitCols", "trim": "trim", "recalc": "refresh"};
  for (const [id, name] of Object.entries(ICONS_BY_ID)) { const c = cmds.get(id); if (c && !c.icon) c.icon = name; }
  return cmds;
}
void colName; void cellName; void rangeName; void parseRange; void chartFromRange;
