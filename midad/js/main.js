import { attachSwitcher } from '../../js/tool-switcher.js';
import { lockPageZoom, canInstall, install, isIOS } from '../../js/pwa.js';
import { followPreferences, revealWhenFontsReady } from '../../js/preferences.js';
// Midad: boot, interface chrome, menus, toolbar, shortcuts and routing.
import { Editor } from './editor.js';
import { App } from './app.js';
import { renderHome } from './home.js';
import { icon, warraqMark } from './icons.js';
import { hydrate } from '../../sheets/js/icons.js';
import { t, isAr, getTheme, onChange as onI18n, num, toggleLang, toggleTheme, apply as applyI18n } from '../../sheets/js/i18n.js';
import { el, clamp, download } from '../../sheets/js/util.js';
import { commandSearch, showMenu, renderMenubar, popover, closePops, bindTip, toast, dialog, pickColor, confirmDialog } from '../../sheets/js/ui-kit.js';
import { visibleHeight } from '../../sheets/js/viewport.js';
import { takeHandoff } from './store.js';
import { PAGE_SIZES, MARGIN_PRESETS, safeHref, plainText, countWords } from './model.js';
import { FONT_MENU, SIZES, DEFAULT_FONT } from './fonts.js';
import { ZOOM_MIN, ZOOM_MAX } from './layout.js';
import * as F from './files.js';

const $ = id => document.getElementById(id);
const dom = { app: $('app'), top: $('top'), menubar: $('menubar'), toolbar: $('toolbar'), canvas: $('canvas'), status: $('statusbar'), home: $('home'), find: $('findBar') };
const ed = new Editor(dom.canvas);
const app = new App(ed);
window.midad = app;
lockPageZoom('#canvas');
const desktop = window.warraqDesktop && await import('../../sheets/js/desktop.js');
const MOD = /Mac|iPhone|iPad/.test(navigator.platform) ? '⌘' : 'Ctrl+';
const coarse = matchMedia('(pointer: coarse)');
const reduceMotion = () => matchMedia('(prefers-reduced-motion: reduce)').matches;
const untitled = () => t('Untitled document', 'مستند بلا عنوان');
const title = () => app.meta ? (app.meta.name || untitled()) + ' · ' + t('Midad', 'مداد') : t('Midad · Warraq', 'مداد · وَرَّاق');
const setTitle = () => { document.title = dom.app.dataset.view === 'editor' ? title() : t('Midad · Warraq', 'مداد · وَرَّاق'); };

// Pressing a tool must not take the selection away from the page.
dom.toolbar.addEventListener('pointerdown', e => { if (e.target.closest('button') && e.pointerType !== 'touch') e.preventDefault(); });
// Scroll overflowing menus with a mouse wheel as well as a touch swipe.
for (const strip of [dom.toolbar, dom.menubar]) {
  strip.addEventListener('wheel', e => {
    if (e.ctrlKey || e.deltaX || strip.scrollWidth <= strip.clientWidth) return;
    e.preventDefault();
    strip.scrollLeft += (isAr() ? -1 : 1) * e.deltaY * (e.deltaMode === 1 ? 32 : 1);
  }, { passive: false });
}

// ---------------------------------------------------------------------------------------------------------------------------------------------
// Commands: one place for the label, keys and action of everything the menus, toolbar and shortcuts can do.
const cmds = new Map();
let fmt = ed.formatState();
let painter = null; // formatting copied with the format painter
const C = (id, en, ar, run, o = {}) => cmds.set(id, { id, en, ar, run, ...o });
const cmdLabel = c => (isAr() ? c.ar : c.en);
const go = (id, anchor) => { const c = cmds.get(id); if (c && !(c.enabled && !c.enabled())) c.run(anchor); };
const inEditor = () => dom.app.dataset.view === 'editor';
const hasDoc = () => app.open && inEditor();

function registerCommands() {
  C('palette', 'Search commands', 'ابحث عن أمر', () => {
    const available = [...cmds.values()].filter(c => c.id !== 'palette' && (!c.enabled || c.enabled()));
    commandSearch(available, id => go(id, dom.toolbar));
  }, { icon: 'search', keys: MOD + 'Shift+P' });
  const A = a => () => ed[a]();
  C('new', 'New document', 'مستند جديد', () => app.create('blank'), { icon: 'plus', keys: 'Alt+Shift+N' });
  C('open', 'Open file…', 'فتح ملف…', () => F.pickAndOpen(app), { icon: 'open', keys: MOD + 'O' });
  C('home', 'All documents', 'كل المستندات', () => app.goHome(), { icon: 'home' });
  C('downloadDocx', 'Download as Word (.docx)', 'تنزيل بصيغة Word ‏(.docx)', () => F.exportDocx(app), { icon: 'download', keys: MOD + 'S', enabled: hasDoc });
  C('downloadHtml', 'Download as web page (.html)', 'تنزيل كصفحة ويب ‏(.html)', () => F.exportHtml(app), { icon: 'download', enabled: hasDoc });
  C('downloadTxt', 'Download as text (.txt)', 'تنزيل كنص ‏(.txt)', () => F.exportTxt(app), { icon: 'download', enabled: hasDoc });
  C('print', 'Print or save as PDF…', 'طباعة أو حفظ كـ PDF…', () => printDoc(), { icon: 'print', keys: MOD + 'P', enabled: hasDoc });
  C('rename', 'Rename…', 'إعادة تسمية…', () => { const n = $('docName'); n.focus(); n.select(); }, { icon: 'tag', enabled: hasDoc });
  C('copyDoc', 'Make a copy', 'إنشاء نسخة', () => F.makeCopy(app), { icon: 'dup', enabled: hasDoc });
  C('docInfo', 'Document details…', 'تفاصيل المستند…', () => docInfo(), { icon: 'info', enabled: hasDoc });
  C('pageSetup', 'Page setup…', 'إعداد الصفحة…', () => pageSetup(), { icon: 'sliders', enabled: hasDoc });
  C('deleteDoc', 'Delete from this device', 'حذف من هذا الجهاز', async () => {
    if (!app.meta) return;
    if (!await confirmDialog(t('Delete document', 'حذف المستند'), t('Remove “' + (app.meta.name || untitled()) + '” from this device? Download a copy first if you want to keep it.', 'حذف «' + (app.meta.name || untitled()) + '» من هذا الجهاز؟ نزّل نسخة أولاً إن أردت الاحتفاظ بها.'), t('Delete', 'حذف'), true)) return;
    if (!await app.remove()) return toast(t('Could not delete.', 'تعذّر الحذف.'), { kind: 'bad' });
    await ui.goHome(true, true);
  }, { icon: 'trash', enabled: hasDoc });
  C('install', 'Install app', 'تثبيت التطبيق', async () => {
    const r = await install();
    if (r === 'accepted') toast(t('Warraq is installed', 'تم تثبيت وَرَّاق'));
    else if (r === 'manual') dialog({ icon: 'download', title: t('Install Warraq', 'تثبيت وَرَّاق'), body: el('p', { text: isIOS() ? t('In Safari, tap the Share button, then choose Add to Home Screen.', 'في سفاري، اضغط زر المشاركة ثم اختر «إضافة إلى الشاشة الرئيسية».') : t('Use your browser\'s menu and choose Install app, or Add to Home Screen.', 'استخدم قائمة المتصفح واختر «تثبيت التطبيق» أو «إضافة إلى الشاشة الرئيسية».') }), buttons: [{ label: t('OK', 'موافق'), primary: true }] });
  }, { icon: 'download' });

  C('undo', 'Undo', 'تراجع', A('undo'), { icon: 'undo', keys: MOD + 'Z', enabled: () => hasDoc() && ed.canUndo });
  C('redo', 'Redo', 'إعادة', A('redo'), { icon: 'redo', keys: MOD + 'Y', enabled: () => hasDoc() && ed.canRedo });
  C('cut', 'Cut', 'قص', () => { ed.focus(); document.execCommand('cut'); }, { icon: 'cut', keys: MOD + 'X' });
  C('copy', 'Copy', 'نسخ', () => { ed.focus(); document.execCommand('copy'); }, { icon: 'copy', keys: MOD + 'C' });
  C('paste', 'Paste', 'لصق', async () => {
    ed.focus();
    try { const items = await navigator.clipboard.read(); for (const it of items) { if (it.types.includes('text/html')) { ed.insertBlocks((await import('./model.js')).convertHtml(await (await it.getType('text/html')).text(), ed.pasteOptions())); return; } if (it.types.includes('text/plain')) { ed.insertBlocks((await import('./model.js')).textToBlocks(await (await it.getType('text/plain')).text()), { text: true }); return; } } }
    catch { toast(t('Press ' + MOD + 'V to paste.', 'اضغط ' + MOD + 'V للصق.'), { ms: 2500 }); }
  }, { icon: 'paste', keys: MOD + 'V' });
  C('pastePlain', 'Paste as plain text', 'لصق كنص عادي', async () => {
    ed.focus();
    try { ed.insertBlocks((await import('./model.js')).textToBlocks(await navigator.clipboard.readText()), { text: true }); }
    catch { toast(t('Press ' + MOD + 'Shift+V to paste as text.', 'اضغط ' + MOD + 'Shift+V للصق كنص.'), { ms: 2500 }); }
  }, { keys: MOD + 'Shift+V' });
  C('selectAll', 'Select all', 'تحديد الكل', () => { ed.focus(); document.execCommand('selectAll'); }, { keys: MOD + 'A' });
  C('find', 'Find…', 'بحث…', () => openFind(false), { icon: 'search', keys: MOD + 'F', enabled: hasDoc });
  C('replace', 'Find and replace…', 'بحث واستبدال…', () => openFind(true), { icon: 'replace', keys: MOD + 'H', enabled: hasDoc });

  C('bold', 'Bold', 'غامق', A('bold'), { icon: 'bold', keys: MOD + 'B', active: () => fmt.bold });
  C('italic', 'Italic', 'مائل', A('italic'), { icon: 'italic', keys: MOD + 'I', active: () => fmt.italic });
  C('underline', 'Underline', 'تسطير', A('underline'), { icon: 'underline', keys: MOD + 'U', active: () => fmt.underline });
  C('strike', 'Strikethrough', 'يتوسطه خط', A('strike'), { icon: 'strike', keys: MOD + 'Shift+X', active: () => fmt.strike });
  C('superscript', 'Superscript', 'رمز علوي', A('superscript'), { icon: 'superscript', active: () => fmt.sup });
  C('subscript', 'Subscript', 'رمز سفلي', A('subscript'), { icon: 'subscript', active: () => fmt.sub });
  C('clearFormat', 'Clear formatting', 'مسح التنسيق', A('clearFormatting'), { icon: 'clearFmt', keys: MOD + '\\' });
  C('caseUpper', 'UPPERCASE', 'أحرف كبيرة', () => ed.changeCase('upper'), { icon: 'caseIcon', enabled: hasDoc });
  C('caseLower', 'lowercase', 'أحرف صغيرة', () => ed.changeCase('lower'), { icon: 'caseIcon', enabled: hasDoc });
  C('caseTitle', 'Capitalize Each Word', 'تكبير أول كل كلمة', () => ed.changeCase('title'), { icon: 'caseIcon', enabled: hasDoc });
  C('caseSentence', 'Sentence case', 'أول الجملة كبير', () => ed.changeCase('sentence'), { icon: 'caseIcon', enabled: hasDoc });
  C('painter', 'Copy formatting', 'نسخ التنسيق', () => togglePainter(), { icon: 'painter', enabled: hasDoc, active: () => !!painter });
  C('painterApply', 'Apply copied formatting', 'تطبيق التنسيق المنسوخ', () => applyPainter(), { enabled: () => hasDoc() && !!painter });
  C('outline', 'Document outline', 'مخطط المستند', () => outlineMenu(), { icon: 'outline', enabled: hasDoc });
  C('sizeUp', 'Increase font size', 'تكبير الخط', () => stepSize(1), { icon: 'plus', keys: MOD + 'Shift+.' });
  C('sizeDown', 'Decrease font size', 'تصغير الخط', () => stepSize(-1), { icon: 'minus', keys: MOD + 'Shift+,' });
  C('alignLeft', 'Align left', 'محاذاة لليسار', () => ed.setAlign('left'), { icon: 'alignLeft', keys: MOD + 'L', active: () => fmt.align === 'left' });
  C('alignCenter', 'Center', 'توسيط', () => ed.setAlign('center'), { icon: 'alignCenter', keys: MOD + 'E', active: () => fmt.align === 'center' });
  C('alignRight', 'Align right', 'محاذاة لليمين', () => ed.setAlign('right'), { icon: 'alignRight', keys: MOD + 'R', active: () => fmt.align === 'right' });
  C('alignJustify', 'Justify', 'ضبط', () => ed.setAlign('justify'), { icon: 'alignJustify', keys: MOD + 'J', active: () => fmt.align === 'justify' });
  C('dirRtl', 'Right-to-left', 'من اليمين لليسار', () => ed.setDirection('rtl'), { icon: 'rtl', active: () => fmt.dir === 'rtl' });
  C('dirLtr', 'Left-to-right', 'من اليسار لليمين', () => ed.setDirection('ltr'), { icon: 'ltr', active: () => fmt.dir === 'ltr' });
  C('dirAuto', 'Direction from the text', 'الاتجاه حسب النص', () => ed.setDirection('auto'));
  C('bullets', 'Bulleted list', 'قائمة نقطية', () => ed.toggleList('bullet'), { icon: 'bulletList', keys: MOD + 'Shift+L', active: () => fmt.list === 'bullet' });
  C('numbers', 'Numbered list', 'قائمة مرقمة', () => ed.toggleList('number'), { icon: 'numberList', active: () => fmt.list === 'number' });
  C('numbersAr', 'Numbered list (أ، ب، ج)', 'قائمة مرقمة (أ، ب، ج)', () => ed.toggleList('number', 'arabicAlpha'), { icon: 'arabicList' });
  C('numbersLetters', 'Lettered list (a, b, c)', 'قائمة بحروف لاتينية (a, b, c)', () => ed.toggleList('number', 'lowerLetter'));
  C('numbersRoman', 'Roman list (i, ii, iii)', 'قائمة رومانية (i, ii, iii)', () => ed.toggleList('number', 'lowerRoman'));
  C('indentMore', 'Increase indent', 'زيادة المسافة البادئة', () => ed.indent(1), { icon: 'indentMore', keys: 'Tab' });
  C('indentLess', 'Decrease indent', 'تقليل المسافة البادئة', () => ed.indent(-1), { icon: 'indentLess', keys: 'Shift+Tab' });
  for (const [k, en, ar, kind, keys] of [['p', 'Normal text', 'نص عادي', 'p', MOD + 'Alt+0'], ['h1', 'Heading 1', 'عنوان 1', 'h1', MOD + 'Alt+1'], ['h2', 'Heading 2', 'عنوان 2', 'h2', MOD + 'Alt+2'], ['h3', 'Heading 3', 'عنوان 3', 'h3', MOD + 'Alt+3'], ['title', 'Title', 'عنوان رئيسي', 'title'], ['subtitle', 'Subtitle', 'عنوان فرعي', 'subtitle'], ['quote', 'Quote', 'اقتباس', 'quote']]) {
    C('style-' + k, en, ar, () => ed.setKind(kind), { keys, active: () => fmt.kind === kind });
  }
  for (const [v, en, ar] of [[1, 'Single', 'مفرد'], [1.15, '1.15', '١٫١٥'], [1.5, '1.5', '١٫٥'], [2, 'Double', 'مزدوج']]) C('lh-' + v, en, ar, () => ed.setLineHeight(v));
  C('spaceBefore', 'Add space before paragraph', 'إضافة مسافة قبل الفقرة', () => ed.setSpace('before', 12));
  C('spaceAfter', 'Add space after paragraph', 'إضافة مسافة بعد الفقرة', () => ed.setSpace('after', 12));
  C('spaceClear', 'Remove paragraph spacing', 'إزالة مسافات الفقرة', () => { ed.setSpace('before', null); ed.setSpace('after', null); });

  C('link', 'Link…', 'رابط…', () => linkDialog(), { icon: 'link', keys: MOD + 'K', enabled: hasDoc, active: () => !!fmt.link });
  C('unlink', 'Remove link', 'إزالة الرابط', A('removeLink'), { enabled: () => hasDoc() && !!fmt.link });
  C('picture', 'Picture…', 'صورة…', () => pickPicture(), { icon: 'image', enabled: hasDoc });
  C('pictureProps', 'Picture details…', 'تفاصيل الصورة…', () => pictureProps(), { icon: 'sliders', enabled: () => hasDoc() && !!ed.selectedImage() });
  const hasPic = () => hasDoc() && !!ed.selectedImage();
  const withPic = fn => { const img = ed.selectedImage(); if (img) fn(img); };
  for (const [k, en, ar, ic] of [['inline', 'In line with text', 'ضمن سطر النص', 'wrapInline'], ['left', 'Wrap text around, picture on the left', 'التفاف النص، الصورة على اليسار', 'wrapLeft'], ['right', 'Wrap text around, picture on the right', 'التفاف النص، الصورة على اليمين', 'wrapRight'], ['center', 'Break text above and below', 'النص أعلى الصورة وأسفلها', 'wrapCenter']]) {
    C('picWrap-' + k, en, ar, () => withPic(img => ed.setImage(img, { wrap: k })), { icon: ic, enabled: hasPic, active: () => fmt.wrap === k });
  }
  C('picReset', 'Reset picture size', 'استعادة حجم الصورة', () => withPic(img => ed.resetImage(img)), { icon: 'refresh', enabled: hasPic });
  C('picReplace', 'Replace picture…', 'استبدال الصورة…', () => withPic(img => pickPicture(img)), { icon: 'replace', enabled: hasPic });
  C('picDelete', 'Delete picture', 'حذف الصورة', () => withPic(img => ed.removeImage(img)), { icon: 'trash', enabled: hasPic });
  C('editHeader', 'Edit header', 'تعديل الترويسة', () => ed.hf.enter('header', ed.layout.pageAtView()), { icon: 'pageHeader', enabled: hasDoc });
  C('editFooter', 'Edit footer', 'تعديل التذييل', () => ed.hf.enter('footer', ed.layout.pageAtView()), { icon: 'pageFooter', enabled: hasDoc });
  C('pageNumber', 'Page number', 'رقم الصفحة', () => { if (ed.hf.active) ed.hf.insertField('page'); else { ed.hf.enter('footer', ed.layout.pageAtView()); if (!ed.settings.footer) { ed.hf.align('center'); ed.hf.insertField('page'); } } }, { icon: 'pageNum', enabled: hasDoc });
  C('pageCount', 'Number of pages', 'عدد الصفحات', () => { if (ed.hf.active) ed.hf.insertField('pages'); }, { enabled: () => hasDoc() && ed.hf.active });
  C('hfClose', 'Close header and footer', 'إغلاق الترويسة والتذييل', () => ed.hf.exit(true), { icon: 'close', enabled: () => hasDoc() && ed.hf.active });
  C('table', 'Table…', 'جدول…', (a) => tablePicker(a), { icon: 'table', enabled: () => hasDoc() && !fmt.cell });
  C('pageBreak', 'Page break', 'فاصل صفحة', A('pageBreak'), { icon: 'pageBreak', keys: MOD + 'Enter', enabled: () => hasDoc() && !fmt.cell });
  C('specialChars', 'Special characters…', 'رموز خاصة…', (a) => charsMenu(a), { icon: 'lang', enabled: hasDoc });
  C('dateGreg', 'Date', 'التاريخ الميلادي', () => ed.insertText(new Intl.DateTimeFormat(isAr() ? 'ar-SA-u-ca-gregory-nu-arab' : 'en-GB', { dateStyle: 'long' }).format(new Date())), { icon: 'calendar', enabled: hasDoc });
  C('dateHijri', 'Hijri date', 'التاريخ الهجري', () => ed.insertText(new Intl.DateTimeFormat('ar-SA-u-ca-islamic-umalqura-nu-arab', { dateStyle: 'long' }).format(new Date())), { icon: 'calendar', enabled: hasDoc });
  C('time', 'Time', 'الوقت', () => ed.insertText(new Intl.DateTimeFormat(isAr() ? 'ar-SA-nu-arab' : 'en-GB', { timeStyle: 'short' }).format(new Date())), { enabled: hasDoc });
  for (const [op, en, ar] of [['rowAbove', 'Insert row above', 'إدراج صف أعلى'], ['rowBelow', 'Insert row below', 'إدراج صف أسفل'], ['colBefore', 'Insert column before', 'إدراج عمود قبل'], ['colAfter', 'Insert column after', 'إدراج عمود بعد'], ['delRow', 'Delete row', 'حذف الصف'], ['delCol', 'Delete column', 'حذف العمود'], ['delTable', 'Delete table', 'حذف الجدول'], ['header', 'Header row', 'صف العنوان'], ['borders', 'Show or hide borders', 'إظهار الحدود أو إخفاؤها'], ['equalize', 'Equal column widths', 'أعمدة متساوية العرض']]) {
    C('t-' + op, en, ar, () => ed.tableOp(op), { enabled: () => hasDoc() && fmt.cell });
  }
  C('t-merge', 'Merge cells', 'دمج الخلايا', () => ed.tableOp('merge'), { icon: 'merge', enabled: () => hasDoc() && fmt.cell && fmt.cells > 1 });
  C('t-split', 'Split merged cell', 'فصل الخلية المدمجة', () => ed.tableOp('split'), { icon: 'unmerge', enabled: () => hasDoc() && fmt.cell && fmt.merged });
  for (const [v, en, ar, ic] of [['top', 'Align cell to the top', 'محاذاة الخلية للأعلى', 'vTop'], ['middle', 'Center cell vertically', 'توسيط الخلية عمودياً', 'vMid'], ['bottom', 'Align cell to the bottom', 'محاذاة الخلية للأسفل', 'vBottom']]) {
    C('t-v' + v, en, ar, () => ed.tableOp('valign', v), { icon: ic, enabled: () => hasDoc() && fmt.cell, active: () => fmt.valign === v });
  }
  C('t-rtl', 'Table right-to-left', 'الجدول من اليمين لليسار', () => ed.tableOp('dir', 'rtl'), { enabled: () => hasDoc() && fmt.cell });
  C('t-ltr', 'Table left-to-right', 'الجدول من اليسار لليمين', () => ed.tableOp('dir', 'ltr'), { enabled: () => hasDoc() && fmt.cell });
  C('t-shade', 'Cell shading', 'تظليل الخلية', a => pickColor(a, { none: true, noneLabel: t('No shading', 'بلا تظليل'), onPick: c => ed.tableOp('shade', c || 'none') }), { icon: 'fill', enabled: () => hasDoc() && fmt.cell });

  C('zoomIn', 'Zoom in', 'تكبير', () => ed.layout.setZoom(ed.layout.zoom * 1.1), { icon: 'plus', keys: MOD + '+' });
  C('zoomOut', 'Zoom out', 'تصغير', () => ed.layout.setZoom(ed.layout.zoom / 1.1), { icon: 'minus', keys: MOD + '−' });
  C('zoom100', 'Actual size', 'الحجم الفعلي', () => ed.layout.setZoom(1), { keys: MOD + '0' });
  C('zoomFit', 'Fit width', 'ملاءمة العرض', () => ed.layout.fitWidth(), { icon: 'fitW' });
  C('layoutPrint', 'Print layout', 'تخطيط الطباعة', () => ed.layout.setMode('print'), { active: () => ed.layout.print });
  C('layoutWeb', 'Web layout', 'تخطيط الويب', () => ed.layout.setMode('web'), { active: () => !ed.layout.print });
  C('spell', 'Check spelling', 'التدقيق الإملائي', () => { const on = !ed.page.spellcheck; ed.page.spellcheck = on; try { localStorage.setItem('midad.spell', on ? '1' : '0'); } catch { /* private mode */ } refreshAll(); }, { active: () => ed.page.spellcheck });
  C('stats', 'Word count…', 'عدد الكلمات…', () => statsDialog(), { icon: 'sigma', enabled: hasDoc });
  C('digitsAr', 'Use Arabic-Indic digits (١٢٣)', 'استخدام الأرقام العربية (١٢٣)', () => convertDigits(true), { enabled: hasDoc });
  C('digitsWest', 'Use Western digits (123)', 'استخدام الأرقام الغربية (123)', () => convertDigits(false), { enabled: hasDoc });
  C('shortcuts', 'Keyboard shortcuts', 'اختصارات لوحة المفاتيح', () => shortcutsDialog(), { icon: 'keys', keys: MOD + '/' });
  C('about', 'About Midad', 'عن مداد', () => dialog({ icon: 'info', title: t('About Midad', 'عن مداد'), body: el('div', { class: 'about consent' }, el('p', { text: t('Midad is a word processor for Arabic and English. It opens and saves Word (.docx) files and keeps everything on your device.', 'مداد معالج نصوص للعربية والإنجليزية. يفتح ملفات Word ‏(.docx) ويحفظها ويُبقي كل شيء على جهازك.') }), el('p', { text: t('Page breaks on screen are approximate: Word, LibreOffice and the print preview can break pages in slightly different places.', 'فواصل الصفحات على الشاشة تقريبية: قد يقسّم Word وLibreOffice ومعاينة الطباعة الصفحات في مواضع مختلفة قليلاً.') })), buttons: [{ label: t('OK', 'موافق'), primary: true }] }));
}

// ---------------------------------------------------------------------------------------------------------------------------------------------
// Behaviour the commands lean on
function stepSize(d) {
  const cur = fmt.size || ed.settings.size;
  const next = d > 0 ? SIZES.find(s => s > cur + 0.01) || cur + 4 : [...SIZES].reverse().find(s => s < cur - 0.01) || Math.max(1, cur - 1);
  ed.setSize(next);
}
function convertDigits(arabic) {
  const n = ed.convertDigits(arabic);
  toast(n ? t('Digits changed.', 'تم تغيير الأرقام.') : t('No digits to change.', 'لا توجد أرقام لتغييرها.'), { ms: 2000 });
}
function pickPicture(replace) {
  const inp = document.createElement('input');
  inp.type = 'file'; inp.accept = 'image/png,image/jpeg,image/gif,image/webp';
  inp.addEventListener('change', async () => {
    const f = inp.files && inp.files[0];
    if (!f) return;
    const ok = replace && replace.isConnected ? await ed.replaceImageFile(replace, f) : await ed.insertImage(f);
    if (!ok) toast(t('That isn\'t a picture Midad can use. Use PNG, JPEG, GIF or WebP.', 'هذه ليست صورة يمكن لمداد استخدامها. استخدم PNG أو JPEG أو GIF أو WebP.'), { kind: 'bad', ms: 5000 });
  });
  inp.click();
}
function printDoc() {
  if (!hasDoc()) return;
  closePops();
  const { w, h } = (() => { const s = ed.settings.page; return s.landscape ? { w: Math.max(s.w, s.h), h: Math.min(s.w, s.h) } : { w: Math.min(s.w, s.h), h: Math.max(s.w, s.h) }; })();
  let rule = document.getElementById('pageRule');
  if (!rule) { rule = document.createElement('style'); rule.id = 'pageRule'; document.head.append(rule); }
  rule.textContent = `@page { size: ${w.toFixed(2)}pt ${h.toFixed(2)}pt; margin: 0; }`;
  const restore = ed.layout.forPrint();
  const done = () => { removeEventListener('afterprint', done); restore(); };
  addEventListener('afterprint', done);
  setTimeout(() => print(), 60);
}

function dlg(opts) { return dialog(opts); }
function field(label, node) { return el('label', {}, el('span', { text: label }), node); }
function select(options, value) { const s = el('select', { class: 'select' }, ...options.map(([v, l]) => el('option', { value: v, text: l, selected: String(v) === String(value) ? true : null }))); return s; }

function pageSetup() {
  let ref = null;
  const s = ed.settings, pg = s.page;
  const size = select([...Object.keys(PAGE_SIZES).map(k => [k, k]), ['Custom', t('Custom', 'مخصص')]], pg.size);
  const orient = select([['portrait', t('Portrait', 'عمودي')], ['landscape', t('Landscape', 'أفقي')]], pg.landscape ? 'landscape' : 'portrait');
  const cmIn = pt => Math.round(pt / 72 * 2.54 * 100) / 100, ptOf = cm => cm / 2.54 * 72;
  const num2 = v => el('input', { class: 'input', type: 'number', step: '0.01', min: '0', max: '30', value: String(cmIn(v)), dir: 'ltr' });
  const [mt, mr, mb, ml] = s.margins.map(num2);
  const preset = select([['', t('Custom', 'مخصص')], ['normal', t('Normal (2.54 cm)', 'عادي (٢٫٥٤ سم)')], ['narrow', t('Narrow (1.27 cm)', 'ضيق (١٫٢٧ سم)')], ['moderate', t('Moderate', 'متوسط')], ['wide', t('Wide', 'واسع')]], Object.entries(MARGIN_PRESETS).find(([, v]) => v.every((x, i) => x === s.margins[i]))?.[0] || '');
  preset.addEventListener('change', () => { const m = MARGIN_PRESETS[preset.value]; if (m) [mt, mr, mb, ml].forEach((n, i) => { n.value = String(cmIn(m[i])); }); });
  const dir = select([['rtl', t('Right-to-left (Arabic)', 'من اليمين لليسار (عربي)')], ['ltr', t('Left-to-right (English)', 'من اليسار لليمين (إنجليزي)')]], s.dir);
  const font = select(FONT_MENU.flat().map(f => [f, f]), s.font);
  const sz = el('input', { class: 'input', type: 'number', min: '6', max: '96', step: '0.5', value: String(s.size), dir: 'ltr' });
  const lh = select([[1, t('Single', 'مفرد')], [1.15, '1.15'], [1.5, '1.5'], [2, t('Double', 'مزدوج')]], [1, 1.15, 1.5, 2].includes(s.lineHeight) ? s.lineHeight : 1.5);
  const after = el('input', { class: 'input', type: 'number', min: '0', max: '72', step: '1', value: String(s.spaceAfter), dir: 'ltr' });
  const body = el('div', { class: 'stack' },
    el('div', { class: 'grid2' }, field(t('Paper size', 'حجم الورق'), size), field(t('Orientation', 'الاتجاه'), orient)),
    el('div', { class: 'grid2' }, field(t('Margins', 'الهوامش'), preset)),
    el('div', { class: 'grid2' }, field(t('Top (cm)', 'أعلى (سم)'), mt), field(t('Bottom (cm)', 'أسفل (سم)'), mb), field(t('Left (cm)', 'يسار (سم)'), ml), field(t('Right (cm)', 'يمين (سم)'), mr)),
    el('div', { class: 'grid2' }, field(t('Text direction', 'اتجاه النص'), dir), field(t('Font', 'الخط'), font), field(t('Font size (pt)', 'حجم الخط (نقطة)'), sz), field(t('Line spacing', 'تباعد الأسطر'), lh), field(t('Space after paragraphs (pt)', 'المسافة بعد الفقرات (نقطة)'), after)),
    el('div', { class: 'grid2' }, el('button', { class: 'btn', type: 'button', onclick: () => { ref && ref.close(null); setTimeout(() => ed.hf.enter('header', 0), 30); }, html: icon('pageHeader') + '<span>' + t('Edit header…', 'تعديل الترويسة…') + '</span>' }), el('button', { class: 'btn', type: 'button', onclick: () => { ref && ref.close(null); setTimeout(() => ed.hf.enter('footer', 0), 30); }, html: icon('pageFooter') + '<span>' + t('Edit footer…', 'تعديل التذييل…') + '</span>' })),
    el('p', { class: 'mini-note', text: t('Paper size and margins are real sizes: a page prints at the size you choose whatever the zoom.', 'حجم الورق والهوامش بأحجام حقيقية: تُطبع الصفحة بالحجم الذي تختاره مهما كان التكبير.') }));
  ref = dlg({ title: t('Page setup', 'إعداد الصفحة'), icon: 'sliders', body, wide: true, buttons: [{ label: t('Cancel', 'إلغاء') }, { label: t('Apply', 'تطبيق'), primary: true, run() {
    const m = [mt, mr, mb, ml].map(n => clamp(ptOf(parseFloat(n.value) || 0), 0, 400));
    const dims = PAGE_SIZES[size.value] || [pg.w, pg.h];
    ed.setSettings({ dir: dir.value, font: font.value, size: clamp(parseFloat(sz.value) || s.size, 6, 96), lineHeight: +lh.value, spaceAfter: clamp(parseFloat(after.value) || 0, 0, 72), margins: m, page: { size: size.value, w: dims[0], h: dims[1], landscape: orient.value === 'landscape' } });
    ed.focus();
  } }] });
}

function linkDialog() {
  ed.focus();
  const existing = ed.linkAt();
  const r = ed.range();
  const text = el('input', { class: 'input', type: 'text', dir: 'auto', value: '', maxlength: 300 });
  const url = el('input', { class: 'input', type: 'text', dir: 'ltr', value: existing ? existing.getAttribute('href') : '', placeholder: 'https://', maxlength: 1500, 'aria-label': t('Address', 'العنوان') });
  const needText = !existing && (!r || r.collapsed);
  const body = el('div', { class: 'stack' }, needText ? field(t('Text to show', 'النص المعروض'), text) : null, field(t('Address', 'العنوان'), url), el('p', { class: 'mini-note', text: t('Links start with https://, http://, mailto: or tel:.', 'تبدأ الروابط بـ https:// أو http:// أو mailto: أو tel:.') }));
  const snap = ed.selSnap();
  const apply = () => {
    let v = url.value.trim();
    if (v && !/^[a-z][a-z0-9+.-]*:/i.test(v) && !v.startsWith('#')) v = (/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(v) ? 'mailto:' : 'https://') + v;
    if (!safeHref(v)) { url.focus(); toast(t('That address can\'t be used for a link.', 'لا يمكن استخدام هذا العنوان كرابط.'), { kind: 'bad' }); return false; }
    ed.restore(snap);
    if (!ed.insertLink(v, text.value.trim() || v)) { text.focus(); return false; }
  };
  const buttons = [{ label: t('Cancel', 'إلغاء') }, ...(existing ? [{ label: t('Remove link', 'إزالة الرابط'), run() { ed.restore(snap); ed.removeLink(); } }] : []), { label: t('Apply', 'تطبيق'), primary: true, run: apply }];
  dlg({ title: t('Link', 'رابط'), icon: 'link', body, buttons });
}
function pictureProps() {
  const img = ed.selectedImage();
  if (!img) return;
  const z = ed.layout.zoom || 1, r = img.getBoundingClientRect();
  const ratio0 = r.width / (r.height || 1);
  const alt = el('input', { class: 'input', type: 'text', maxlength: 500, dir: 'auto', value: img.getAttribute('alt') || '' });
  const w = el('input', { class: 'input', type: 'number', min: '16', max: '4000', step: '1', dir: 'ltr', value: String(Math.round(r.width / z)) });
  const h = el('input', { class: 'input', type: 'number', min: '16', max: '8000', step: '1', dir: 'ltr', value: String(Math.round(r.height / z)) });
  const lock = el('input', { type: 'checkbox', checked: true });
  w.addEventListener('input', () => { if (lock.checked && +w.value > 0) h.value = String(Math.round(+w.value / ratio0)); });
  h.addEventListener('input', () => { if (lock.checked && +h.value > 0) w.value = String(Math.round(+h.value * ratio0)); });
  let wrap = img.getAttribute('data-wrap') || 'inline';
  const wraps = el('div', { class: 'seg', role: 'radiogroup', 'aria-label': t('Wrapping', 'التفاف النص') });
  const wb = [];
  for (const k of ['inline', 'left', 'right', 'center']) {
    const c = cmds.get('picWrap-' + k);
    const b = el('button', { class: 'tb', type: 'button', role: 'radio', 'aria-checked': String(wrap === k), title: cmdLabel(c), 'aria-label': cmdLabel(c), html: icon(c.icon), onclick: () => { wrap = k; wb.forEach(([x, kk]) => x.setAttribute('aria-checked', String(kk === k))); } });
    wb.push([b, k]); wraps.append(b);
  }
  const body = el('div', { class: 'stack' },
    field(t('Description for screen readers', 'وصف لقارئات الشاشة'), alt),
    el('div', { class: 'grid2' }, field(t('Width (pixels)', 'العرض (بكسل)'), w), field(t('Height (pixels)', 'الارتفاع (بكسل)'), h)),
    el('label', { class: 'check-row' }, lock, el('span', { text: t('Keep proportions', 'الحفاظ على النسب') })),
    field(t('Wrapping', 'التفاف النص'), wraps));
  dlg({ title: t('Picture', 'الصورة'), icon: 'image', body, buttons: [
    { label: t('Reset size', 'استعادة الحجم'), run() { ed.resetImage(img); } },
    { label: t('Cancel', 'إلغاء') },
    { label: t('Apply', 'تطبيق'), primary: true, run() { ed.setImage(img, { alt: alt.value, width: parseFloat(w.value), height: parseFloat(h.value), wrap }); } }] });
}
function tablePicker(anchor) {
  const MAXR = 8, MAXC = 8;
  const info = el('div', { class: 'mini-note', style: { textAlign: 'center', padding: '4px 0 2px' } });
  const grid = el('div', { class: 'grid-pick', style: { gridTemplateColumns: `repeat(${MAXC}, 24px)` }, role: 'grid', 'aria-label': t('Table size', 'حجم الجدول') });
  const cells = [];
  const mark = (r, c) => { cells.forEach(([b, rr, cc]) => b.classList.toggle('on', rr <= r && cc <= c)); info.textContent = r && c ? `${num(r)} × ${num(c)}` : t('Choose a size', 'اختر الحجم'); };
  for (let r = 1; r <= MAXR; r++) for (let c = 1; c <= MAXC; c++) {
    const b = el('button', { type: 'button', 'aria-label': `${r} × ${c}`, onclick: () => { closePops(); ed.insertTable(r, c); }, onpointerenter: () => mark(r, c), onfocus: () => mark(r, c) });
    cells.push([b, r, c]); grid.append(b);
  }
  mark(0, 0);
  grid.style.direction = 'ltr';
  const more = el('button', { class: 'btn small', type: 'button', onclick: () => { closePops(); tableDialog(); } }, t('More…', 'المزيد…'));
  popover(anchor || dom.toolbar, el('div', { class: 'stack', style: { padding: '8px' } }, grid, info, more), { class: 'bm-pop' });
}
function tableDialog() {
  const rows = el('input', { class: 'input', type: 'number', min: '1', max: '100', value: '3', dir: 'ltr' }), cols = el('input', { class: 'input', type: 'number', min: '1', max: '20', value: '3', dir: 'ltr' });
  dlg({ title: t('Insert table', 'إدراج جدول'), icon: 'table', body: el('div', { class: 'grid2' }, field(t('Rows', 'الصفوف'), rows), field(t('Columns', 'الأعمدة'), cols)), buttons: [{ label: t('Cancel', 'إلغاء') }, { label: t('Insert', 'إدراج'), primary: true, run() { ed.insertTable(clamp(parseInt(rows.value) || 3, 1, 100), clamp(parseInt(cols.value) || 3, 1, 20)); } }] });
}
const CHARS = ['ـ', '\u200C', '\u200D', '\u200E', '\u200F', '،', '؛', '؟', '«', '»', '“', '”', '‘', '’', '…', '–', '—', '°', '±', '×', '÷', '≈', '≠', '≤', '≥', '©', '®', '™', '€', '£', '§', '¶', '•', '←', '→', '↑', '↓', '✓', 'ﷺ', 'ﷲ', 'ﷻ', '\u064E', '\u064F', '\u0650', '\u0651', '\u0652', '\u064B', '\u064C', '\u064D'];
const CHAR_NAMES = { 'ـ': ['Tatweel', 'تطويل'], '\u200C': ['Zero-width non-joiner', 'فاصل غير واصل'], '\u200D': ['Zero-width joiner', 'واصل'], '\u200E': ['Left-to-right mark', 'علامة اليسار لليمين'], '\u200F': ['Right-to-left mark', 'علامة اليمين لليسار'], '\u064E': ['Fatha', 'فتحة'], '\u064F': ['Damma', 'ضمة'], '\u0650': ['Kasra', 'كسرة'], '\u0651': ['Shadda', 'شدة'], '\u0652': ['Sukun', 'سكون'], '\u064B': ['Fathatan', 'تنوين فتح'], '\u064C': ['Dammatan', 'تنوين ضم'], '\u064D': ['Kasratan', 'تنوين كسر'], 'ﷺ': ['Salla Allahu alayhi wa sallam', 'صلى الله عليه وسلم'], 'ﷲ': ['Allah', 'الله'], 'ﷻ': ['Jalla jalaluhu', 'جل جلاله'] };
function charsMenu(anchor) {
  const marks = /[\u064B-\u0652\u200C-\u200F]/;
  const grid = el('div', { class: 'chars', role: 'group', 'aria-label': t('Special characters', 'رموز خاصة') }, ...CHARS.map(ch => {
    const nm = CHAR_NAMES[ch];
    return el('button', { type: 'button', dir: 'ltr', 'aria-label': nm ? t(nm[0], nm[1]) : ch, title: nm ? t(nm[0], nm[1]) : ch, onclick: () => { closePops(); ed.insertText(ch); } }, marks.test(ch) ? '\u25CC' + ch : ch);
  }));
  popover(anchor, grid, { class: 'bm-pop', align: 'start' });
}
function statsDialog() {
  const s = ed.stats();
  const row = (a, b) => el('tr', {}, el('th', { text: a }), el('td', { text: num(b) }));
  dlg({ title: t('Word count', 'عدد الكلمات'), icon: 'sigma', body: el('table', { class: 'info' }, row(t('Words', 'الكلمات'), s.words), row(t('Characters (with spaces)', 'الأحرف (مع المسافات)'), s.chars), row(t('Characters (no spaces)', 'الأحرف (بلا مسافات)'), s.noSpace), row(t('Paragraphs', 'الفقرات'), s.paragraphs), row(t('Pages (approximate)', 'الصفحات (تقريبي)'), s.pages)), buttons: [{ label: t('OK', 'موافق'), primary: true }] });
}
function docInfo() {
  const m = app.meta;
  if (!m) return;
  const when = ts => new Intl.DateTimeFormat(isAr() ? 'ar-SA-u-ca-gregory-nu-arab' : 'en-GB', { dateStyle: 'medium', timeStyle: 'short' }).format(ts);
  const unavailable = t('Not available', 'غير متاح');
  const kb = n => n < 1024 ? num(n) + ' B' : n < 1048576 ? num(Math.round(n / 1024)) + ' KB' : num(Math.round(n / 104857.6) / 10) + ' MB';
  const rows = [];
  const add = (a, b, auto) => rows.push(el('tr', {}, el('th', { text: a }), el('td', { dir: auto ? 'auto' : null, text: b })));
  add(t('Name', 'الاسم'), m.name || untitled(), true);
  if (m.source) {
    add(t('Opened from', 'فُتح من'), m.source.name, true);
    add(t('File format', 'صيغة الملف'), m.source.format || unavailable);
    add(t('File size', 'حجم الملف'), m.source.size ? kb(m.source.size) : unavailable);
    add(t('File modified', 'تعديل الملف'), m.source.modified ? when(m.source.modified) : unavailable);
  } else add(t('Source', 'المصدر'), t('Made in Midad', 'أُنشئ في مداد'));
  add(t('Created here', 'أُنشئ هنا'), when(m.created));
  add(t('Last edited here', 'آخر تعديل هنا'), m.edited ? when(m.edited) : t('Not edited yet', 'لم يُعدَّل بعد'));
  add(t('Saved on this device', 'حُفظ على هذا الجهاز'), m.updated ? when(m.updated) : t('Not saved yet', 'لم يُحفظ بعد'));
  dlg({ title: t('Document details', 'تفاصيل المستند'), icon: 'info', body: el('div', { class: 'stack' }, el('table', { class: 'info' }, ...rows), el('p', { class: 'mini-note', text: t('The file\'s own details come from the file you opened. The saved and edited times are for the copy kept on this device.', 'تفاصيل الملف تأتي من الملف الذي فتحته. أما أوقات الحفظ والتعديل فهي للنسخة المحفوظة على هذا الجهاز.') })), buttons: [{ label: t('OK', 'موافق'), primary: true }] });
}
function shortcutsDialog() {
  const groups = [
    [t('Document', 'المستند'), ['new', 'open', 'downloadDocx', 'print', 'find', 'replace', 'undo', 'redo']],
    [t('Text', 'النص'), ['bold', 'italic', 'underline', 'strike', 'clearFormat', 'sizeUp', 'sizeDown']],
    [t('Paragraph', 'الفقرة'), ['alignLeft', 'alignCenter', 'alignRight', 'alignJustify', 'bullets', 'indentMore', 'indentLess', 'style-h1', 'style-h2', 'style-h3', 'style-p']],
    [t('Insert', 'إدراج'), ['link', 'pageBreak', 'pastePlain']],
    [t('View', 'العرض'), ['zoomIn', 'zoomOut', 'zoom100', 'shortcuts']],
  ];
  const body = el('div', { class: 'keys-grid' }, ...groups.map(([h, ids]) => el('div', {}, el('h3', { text: h }), ...ids.map(id => cmds.get(id)).filter(c => c && c.keys).map(c => el('div', { class: 'key-row' }, el('span', { text: cmdLabel(c) }), el('span', { class: 'kbd', dir: 'ltr', text: c.keys }))))));
  dlg({ title: t('Keyboard shortcuts', 'اختصارات لوحة المفاتيح'), icon: 'keys', body, wide: true, buttons: [{ label: t('OK', 'موافق'), primary: true }] });
}

// ---------------------------------------------------------------------------------------------------------------------------------------------
// Find and replace
let findState = { q: '', i: -1 };
function buildFind() {
  const bar = dom.find; bar.replaceChildren();
  const q = el('input', { class: 'input', id: 'findQ', type: 'search', dir: 'auto', 'aria-label': t('Find', 'بحث'), placeholder: t('Find', 'بحث'), autocomplete: 'off', spellcheck: 'false', value: findState.q });
  const r = el('input', { class: 'input', id: 'findR', type: 'text', dir: 'auto', 'aria-label': t('Replace with', 'استبدال بـ'), placeholder: t('Replace with', 'استبدال بـ'), autocomplete: 'off', spellcheck: 'false' });
  const count = el('span', { class: 'fb-count', role: 'status', 'aria-live': 'polite' });
  const opt = (k, label) => { const b = el('button', { class: 'tb', type: 'button', 'aria-pressed': 'false', onclick: () => { b.setAttribute('aria-pressed', String(b.getAttribute('aria-pressed') !== 'true')); run(true); } }, label); return b; };
  const cs = opt('case', t('Aa', 'Aa')); cs.title = t('Match case', 'مطابقة حالة الأحرف'); cs.setAttribute('aria-label', cs.title);
  const wd = opt('word', t('Word', 'كلمة')); wd.title = t('Whole words', 'كلمات كاملة'); wd.setAttribute('aria-label', wd.title);
  const dc = opt('marks', t('ـ', 'ـ')); dc.textContent = 'ـَ'; dc.title = t('Ignore Arabic diacritics and letter variants', 'تجاهل التشكيل وصور الألف'); dc.setAttribute('aria-label', dc.title); dc.setAttribute('aria-pressed', 'true');
  const opts = () => ({ matchCase: cs.getAttribute('aria-pressed') === 'true', whole: wd.getAttribute('aria-pressed') === 'true', marks: dc.getAttribute('aria-pressed') === 'true' });
  function run(reset) {
    findState.q = q.value;
    const found = ed.find(q.value, opts());
    if (reset || findState.i >= found.length) findState.i = found.length ? 0 : -1;
    if (found.length) ed.goToMatch(Math.max(0, findState.i)); else ed.paintFind(-1);
    count.textContent = !q.value ? '' : found.length ? t(`${num(findState.i + 1)} of ${num(found.length)}`, `${num(findState.i + 1)} من ${num(found.length)}`) : t('No matches', 'لا توجد نتائج');
  }
  const step = d => { const n = ed.found.length; if (!n) return run(true); findState.i = (findState.i + d + n) % n; ed.goToMatch(findState.i); count.textContent = t(`${num(findState.i + 1)} of ${num(n)}`, `${num(findState.i + 1)} من ${num(n)}`); };
  q.addEventListener('input', () => run(true));
  q.addEventListener('keydown', e => { if (e.key === 'Enter') { e.preventDefault(); step(e.shiftKey ? -1 : 1); } });
  r.addEventListener('keydown', e => { if (e.key === 'Enter') { e.preventDefault(); replaceOne(); } });
  const replaceOne = () => {
    if (!ed.found.length) return run(true);
    const i = Math.max(0, findState.i);
    ed.replaceMatch(i, r.value);
    ed.afterInput(); ed.touch(true);
    run(false);
  };
  const replaceAll = () => {
    if (!q.value) return;
    const n = ed.replaceAll(q.value, r.value, opts());
    toast(n ? t(`Replaced ${num(n)}.`, `تم استبدال ${num(n)}.`) : t('No matches.', 'لا توجد نتائج.'), { ms: 2200 });
    run(true);
  };
  const close = () => closeFind(true);
  const ic = (name, label, fn) => el('button', { class: 'tb', type: 'button', 'aria-label': label, title: label, onclick: fn, html: icon(name, '', 18) });
  bar.append(
    el('div', { class: 'fb-row' }, q, ic('up', t('Previous match', 'النتيجة السابقة'), () => step(-1)), ic('down', t('Next match', 'النتيجة التالية'), () => step(1)), count, el('div', { class: 'fb-opts' }, cs, wd, dc)),
    el('div', { class: 'fb-row', id: 'replaceRow' }, r, el('button', { class: 'btn small', type: 'button', onclick: replaceOne }, t('Replace', 'استبدال')), el('button', { class: 'btn small', type: 'button', onclick: replaceAll }, t('Replace all', 'استبدال الكل')), el('span', { class: 'grow' }), ic('close', t('Close find', 'إغلاق البحث'), close)));
  bar.onkeydown = e => { if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); close(); } };
  bar._run = run;
}
function openFind(withReplace) {
  if (!hasDoc()) return;
  if (!dom.find.firstChild) buildFind();
  const sel = getSelection();
  const text = sel && !sel.isCollapsed && ed.hasSelection() ? sel.toString().trim().split('\n')[0].slice(0, 120) : '';
  dom.find.hidden = false;
  $('replaceRow').hidden = !withReplace;
  const q = $('findQ');
  if (text) q.value = text;
  q.focus(); q.select();
  dom.find._run(true);
}
function closeFind(refocus) {
  if (dom.find.hidden) return;
  dom.find.hidden = true;
  ed.clearFind();
  if (refocus && hasDoc()) ed.focus();
}

// ---------------------------------------------------------------------------------------------------------------------------------------------
// Top bar
const it = (id, extra = {}) => { const c = cmds.get(id); return { label: cmdLabel(c), icon: c.icon, keys: c.keys, disabled: c.enabled ? !c.enabled() : false, run: () => c.run(), ...extra }; };
const sub = (label, items, extra = {}) => ({ label, submenu: items, ...extra });
const subI = (name, label, items) => sub(label, items, { icon: name });
let docNameInput, saveStateEl;
function buildTop() {
  const top = dom.top; top.replaceChildren();
  const brand = el('a', { class: 'brandline', href: '../', 'aria-label': t('Warraq home', 'الصفحة الرئيسية لوَرَّاق'), title: t('Warraq', 'وَرَّاق') }, el('span', { class: 'mark', html: warraqMark(30) }), el('span', { class: 'wm', text: t('Warraq', 'وَرَّاق') }));
  const toolLabel = el('button', { class: 'tool-label', disabled: dom.app.dataset.view === 'home', type: 'button', onclick: () => ui.goHome(), title: t('All documents', 'كل المستندات') }, el('b', { lang: 'ar', text: 'مداد' }), el('span', { text: 'Midad' }));
  docNameInput = el('input', { class: 'doc-name', id: 'docName', type: 'text', spellcheck: 'false', placeholder: untitled(), 'aria-label': t('Document name', 'اسم المستند'), dir: 'auto', value: app.meta ? app.meta.name : '', maxlength: 120 });
  docNameInput.addEventListener('input', () => { app.setName(docNameInput.value); setTitle(); });
  docNameInput.addEventListener('keydown', e => { if (e.key === 'Enter' || e.key === 'Escape') { e.preventDefault(); docNameInput.blur(); ed.focus(); } });
  docNameInput.addEventListener('blur', setTitle);
  saveStateEl = el('span', { class: 'save-state', role: 'status', 'aria-live': 'polite' });
  const themeBtn = el('button', { class: 'btn icon quiet theme-btn', type: 'button', 'aria-label': t('Light or dark', 'فاتح أو داكن'), onclick: toggleTheme, html: icon(getTheme() === 'dark' ? 'sun' : 'moon') });
  const langBtn = el('button', { class: 'btn quiet lang-btn', type: 'button', lang: isAr() ? 'en' : 'ar', onclick: toggleLang, text: isAr() ? 'English' : 'العربية' });
  const dl = el('div', { class: 'split' },
    el('button', { class: 'btn primary', type: 'button', onclick: () => go('downloadDocx') }, el('span', { html: icon('download', '', 18) }), el('span', { class: 'dl-label', text: t('Download', 'تنزيل') })),
    el('button', { class: 'btn primary split-caret', type: 'button', 'aria-label': t('More download options', 'خيارات تنزيل أخرى'), 'aria-haspopup': 'menu', onclick: e => showMenu(e.currentTarget, [it('downloadDocx'), it('downloadHtml'), it('downloadTxt'), { sep: true }, it('print')], { align: 'end' }), html: icon('down', '', 14) }));
  brand.addEventListener('click', async e => {
    if (dom.app.dataset.view !== 'editor' || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
    e.preventDefault();
    if (await app.prepareSwitch()) location.assign(brand.href);
  });
  const search = el('button', { class: 'btn quiet icon cmd-btn', type: 'button', 'aria-label': cmdLabel(cmds.get('palette')),
    onclick: () => go('palette'), html: icon('search') });
  bindTip(search, cmdLabel(cmds.get('palette')), MOD + 'Shift+P');
  const more = el('button', { class: 'btn icon quiet compact-menu', type: 'button', 'aria-label': t('More options', 'خيارات إضافية'), 'aria-haspopup': 'menu', html: icon('more'),
    onclick: e => showMenu(e.currentTarget, [it('palette'), it('find'), it('pageSetup'), it('docInfo'), { sep: true }, { label: t('Light or dark', 'فاتح أو داكن'), icon: getTheme() === 'dark' ? 'sun' : 'moon', run: toggleTheme }, { label: isAr() ? 'English' : 'العربية', icon: 'lang', run: toggleLang }, { sep: true }, it('home')], { align: 'end' }) });
  top.append(brand, toolLabel, docNameInput, saveStateEl, el('span', { class: 'grow' }), search, themeBtn, langBtn, more, dl);
  if (desktop) desktop.topBar(brand, toolLabel, dl, saveStateEl);
  else attachSwitcher(toolLabel, 'midad');
  updateSaveState();
}
function updateSaveState() {
  if (desktop) return;
  const n = saveStateEl; if (!n) return;
  const map = { saved: [t('Saved on this device', 'محفوظ على هذا الجهاز'), 'cloud'], saving: [t('Saving…', 'جارٍ الحفظ…'), 'clock'], dirty: [t('Unsaved changes', 'تغييرات غير محفوظة'), 'clock'], error: [t('Could not save here', 'تعذّر الحفظ هنا'), 'warn'] };
  const [text, ic] = map[app.state] || map.saved;
  n.title = text; n.className = 'save-state ' + app.state;
  n.replaceChildren(el('span', { html: icon(ic, '', 15) }), el('span', { class: 'ss-text', text }));
}

// ---------------------------------------------------------------------------------------------------------------------------------------------
// Menu bar
function menuDefs() {
  const c = id => it(id);
  const ck = (id) => ({ ...it(id), checked: !!cmds.get(id).active() });
  return [
    [t('File', 'ملف'), () => [c('new'), c('open'), { sep: true }, sub(desktop ? t('Save and export', 'حفظ وتصدير') : t('Download', 'تنزيل'), [c('downloadDocx'), c('downloadHtml'), c('downloadTxt')], { icon: 'download' }), c('print'), { sep: true }, c('pageSetup'), c('rename'), c('copyDoc'), c('docInfo'), { sep: true }, c('home'), ...(desktop ? [] : [c('deleteDoc')]), ...(!desktop && canInstall() ? [{ sep: true }, c('install')] : [])]],
    [t('Edit', 'تحرير'), () => [c('undo'), c('redo'), { sep: true }, c('cut'), c('copy'), c('paste'), c('pastePlain'), { sep: true }, c('selectAll'), c('find'), c('replace')]],
    [t('View', 'عرض'), () => [ck('layoutPrint'), ck('layoutWeb'), { sep: true }, c('zoomIn'), c('zoomOut'), c('zoom100'), c('zoomFit'), { sep: true }, c('outline'), ck('spell')]],
    [t('Insert', 'إدراج'), () => [c('link'), c('picture'), c('table'), c('pageBreak'), { sep: true }, c('editHeader'), c('editFooter'), c('pageNumber'), { sep: true }, c('dateGreg'), c('dateHijri'), c('time'), { sep: true }, { label: cmdLabel(cmds.get('specialChars')), icon: 'lang', run: () => charsMenu(dom.menubar.children[3]) }]],
    [t('Format', 'تنسيق'), () => [
      subI('textColor', t('Text', 'النص'), [ck('bold'), ck('italic'), ck('underline'), ck('strike'), ck('superscript'), ck('subscript'), { sep: true }, c('sizeUp'), c('sizeDown'), { sep: true }, c('caseUpper'), c('caseLower'), c('caseTitle'), c('caseSentence'), { sep: true }, c('painter'), c('painterApply'), c('clearFormat')]),
      subI('heading', t('Paragraph style', 'نمط الفقرة'), ['p', 'h1', 'h2', 'h3', 'title', 'subtitle', 'quote'].map(k => ({ ...it('style-' + k), icon: undefined, checked: cmds.get('style-' + k).active() }))),
      subI('alignLeft', t('Align', 'محاذاة'), [ck('alignLeft'), ck('alignCenter'), ck('alignRight'), ck('alignJustify')]),
      subI('rtl', t('Direction', 'الاتجاه'), [ck('dirRtl'), ck('dirLtr'), c('dirAuto')]),
      subI('bulletList', t('Lists', 'القوائم'), [c('bullets'), c('numbers'), c('numbersAr'), c('numbersLetters'), c('numbersRoman'), { sep: true }, c('indentMore'), c('indentLess')]),
      subI('lineSpacing', t('Spacing', 'التباعد'), [...[1, 1.15, 1.5, 2].map(v => it('lh-' + v)), { sep: true }, c('spaceBefore'), c('spaceAfter'), c('spaceClear')]),
    ]],
    [t('Table', 'جدول'), () => [c('table'), { sep: true }, c('t-rowAbove'), c('t-rowBelow'), c('t-colBefore'), c('t-colAfter'), { sep: true }, c('t-delRow'), c('t-delCol'), c('t-delTable'), { sep: true }, c('t-merge'), c('t-split'), subI('vMid', t('Cell alignment', 'محاذاة الخلية'), ['t-vtop', 't-vmiddle', 't-vbottom'].map(id => ({ ...it(id), icon: undefined, checked: !!cmds.get(id).active() }))), { sep: true }, c('t-header'), c('t-borders'), c('t-equalize'), c('t-shade'), c('t-rtl'), c('t-ltr')]],
    [t('Tools', 'أدوات'), () => [c('stats'), c('digitsAr'), c('digitsWest')]],
    [t('Help', 'مساعدة'), () => [c('palette'), c('shortcuts'), c('about')]],
  ];
}

// ---------------------------------------------------------------------------------------------------------------------------------------------
// Toolbar
const synced = [];
function cmdBtn(id, { label, cls = '', text } = {}) {
  const c = cmds.get(id);
  const b = el('button', { class: 'tb ' + cls, type: 'button', 'data-cmd': id, 'aria-label': label || cmdLabel(c), onclick: () => go(id, b) });
  if (c.icon) b.innerHTML = icon(c.icon);
  if (text) b.append(el('span', { class: 'tb-text', text }));
  bindTip(b, () => label || cmdLabel(c), c.keys);
  synced.push(() => { b.disabled = !!(c.enabled && !c.enabled()); if (c.active) b.setAttribute('aria-pressed', String(!!c.active())); });
  return b;
}
// Right-click menus: what you can do with the text, picture or table under the pointer. Shift + right-click keeps the browser's own menu (spelling suggestions).
function formatRow(ids) {
  const row = el('div', { class: 'ctx-row', role: 'group', 'aria-label': t('Quick formatting', 'تنسيق سريع') });
  for (const id of ids) {
    const c = cmds.get(id);
    const b = el('button', { class: 'tb', type: 'button', 'aria-label': cmdLabel(c), 'aria-pressed': c.active ? String(!!c.active()) : undefined, html: icon(c.icon), onclick: () => { closePops(); go(id); } });
    bindTip(b, () => cmdLabel(c), c.keys);
    row.append(b);
  }
  return { node: row };
}
function contextItems(img) {
  const c = id => it(id);
  if (img) {
    return [c('cut'), c('copy'), c('paste'), { sep: true },
      subI('wrapInline', t('Wrap text', 'التفاف النص'), ['inline', 'left', 'right', 'center'].map(k => ({ ...it('picWrap-' + k), checked: !!cmds.get('picWrap-' + k).active() }))),
      c('picReset'), c('picReplace'), c('pictureProps'), { sep: true }, c('picDelete')];
  }
  const inCell = !!fmt.cell;
  const items = [
    formatRow(['bold', 'italic', 'underline', 'strike', 'alignLeft', 'alignCenter', 'alignRight', 'alignJustify', 'bullets', 'numbers']), { sep: true },
    c('cut'), c('copy'), c('paste'), c('pastePlain'), { sep: true },
    subI('textColor', t('Font', 'الخط'), [c('bold'), c('italic'), c('underline'), c('strike'), c('superscript'), c('subscript'), { sep: true }, c('sizeUp'), c('sizeDown'), c('clearFormat')]),
    subI('alignLeft', t('Paragraph', 'الفقرة'), [c('alignLeft'), c('alignCenter'), c('alignRight'), c('alignJustify'), { sep: true }, c('dirRtl'), c('dirLtr'), { sep: true }, c('bullets'), c('numbers'), c('numbersAr'), { sep: true }, c('indentMore'), c('indentLess'), { sep: true }, ...[1, 1.15, 1.5, 2].map(v => it('lh-' + v))]),
    subI('heading', t('Style', 'النمط'), ['p', 'h1', 'h2', 'h3', 'title', 'subtitle', 'quote'].map(k => ({ ...it('style-' + k), icon: undefined, checked: cmds.get('style-' + k).active() }))),
    { sep: true },
    fmt.link ? { label: t('Open link', 'فتح الرابط'), icon: 'globe', run: () => { const h = safeHref(fmt.link.getAttribute('href')); if (h && !h.startsWith('#')) window.open(h, '_blank', 'noopener,noreferrer'); } } : null,
    c('link'), fmt.link ? c('unlink') : null,
    subI('plus', t('Insert', 'إدراج'), [c('picture'), c('table'), c('pageBreak'), { sep: true }, c('dateGreg'), c('dateHijri'), c('time'), { label: cmdLabel(cmds.get('specialChars')), icon: 'lang', run: () => charsMenu(dom.canvas) }]),
  ].filter(Boolean);
  if (inCell) {
    items.push({ sep: true },
      subI('cells', t('Table', 'الجدول'), [
        subI('insertRow', t('Insert row or column', 'إدراج صف أو عمود'), ['t-rowAbove', 't-rowBelow', 't-colBefore', 't-colAfter'].map(id => ({ ...it(id), icon: undefined }))),
        subI('trash', t('Delete', 'حذف'), ['t-delRow', 't-delCol', 't-delTable'].map(id => ({ ...it(id), icon: undefined }))),
        { sep: true }, c('t-merge'), c('t-split'),
        subI('vMid', t('Cell alignment', 'محاذاة الخلية'), ['t-vtop', 't-vmiddle', 't-vbottom'].map(id => ({ ...it(id), icon: undefined, checked: !!cmds.get(id).active() }))),
        c('t-shade'), { sep: true }, c('t-header'), c('t-borders'), c('t-equalize')]));
  }
  items.push({ sep: true }, c('selectAll'));
  return items;
}
function onContextMenu(e) {
  if (!hasDoc() || e.shiftKey || e.defaultPrevented) return;
  const target = e.target;
  if (!(target === dom.canvas || target === ed.page || ed.page.contains(target) || (target.closest && target.closest('.paper-wrap, .pgs')))) return;
  if (target.closest && target.closest('.pic-bar, .pic-box')) return e.preventDefault();
  const img = target.closest && ed.page.contains(target) ? target.closest('img') : null;
  if (e.pointerType === 'touch' && !img) return; // a long press keeps the phone's own text handles
  e.preventDefault();
  if (img) ed.pics.select(img);
  else {
    ed.pics.deselect();
    // Right-clicking outside the selection puts the caret where you clicked, as in other editors.
    const r = ed.range();
    const inside = r && !r.collapsed && [...r.getClientRects()].some(b => e.clientX >= b.left - 1 && e.clientX <= b.right + 1 && e.clientY >= b.top - 1 && e.clientY <= b.bottom + 1);
    if (!inside && ed.page.contains(target)) ed.placeCaretAt(e.clientX, e.clientY);
    ed.focus();
  }
  fmt = ed.formatState();
  showMenu({ x: e.clientX, y: e.clientY }, contextItems(img), { focus: true, iconSpace: true, onClose: () => setTimeout(() => { const a = document.activeElement; if ((!a || a === document.body || a.closest('.menu')) && !document.querySelector('.veil')) ed.focus(); }, 0) });
}
dom.canvas.addEventListener('contextmenu', onContextMenu);
// Copy the look of some text and apply it to other text. It stays armed until it is used or Escape is pressed.
function togglePainter() {
  if (painter) { painter = null; ed.page.classList.remove('painting'); refreshAll(); return; }
  const f = ed.formatState();
  painter = { bold: f.bold, italic: f.italic, underline: f.underline, strike: f.strike, sup: f.sup, sub: f.sub, font: f.font, size: f.size, color: f.color, bg: f.bg };
  ed.page.classList.add('painting');
  toast(t('Formatting copied. Select text to apply it, or choose Apply copied formatting.', 'نُسخ التنسيق. حدد نصاً لتطبيقه أو اختر «تطبيق التنسيق المنسوخ».'));
  refreshAll();
}
function applyPainter() {
  const p = painter; if (!p) return;
  painter = null; ed.page.classList.remove('painting');
  ed.group(() => {
    for (const [k, fn] of [['bold', 'bold'], ['italic', 'italic'], ['underline', 'underline'], ['strike', 'strike'], ['sup', 'superscript'], ['sub', 'subscript']]) { if (ed.formatState()[k] !== p[k]) ed[fn](); }
    const cur = ed.formatState();
    if (cur.font !== p.font) ed.setFont(p.font);
    if (cur.size !== p.size) ed.setSize(p.size);
    if (cur.color !== p.color) ed.setColor(p.color);
    if ((cur.bg || null) !== (p.bg || null)) ed.setHighlight(p.bg || 'transparent');
  });
  refreshAll();
}
ed.page.addEventListener('pointerup', () => { if (!painter) return; setTimeout(() => { const s = getSelection(); if (painter && s.rangeCount && !s.isCollapsed && ed.page.contains(s.anchorNode)) applyPainter(); }, 0); });
document.addEventListener('keydown', e => { if (e.key === 'Escape' && painter && !document.querySelector('.veil, .pop')) { painter = null; ed.page.classList.remove('painting'); refreshAll(); } });

// The headings of the document, to jump between them.
function outlineMenu() {
  const heads = [...ed.page.children].filter(b => /^H[1-3]$/.test(b.tagName) || b.getAttribute('data-st') === 'title');
  const items = heads.length ? heads.map(h => {
    const lvl = h.tagName === 'H2' ? 1 : h.tagName === 'H3' ? 2 : 0;
    const text = h.textContent.replace(/\s+/g, ' ').trim() || t('(empty heading)', '(عنوان فارغ)');
    return { label: text, indent: lvl, run: () => { h.scrollIntoView({ block: 'start', behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth' }); ed.focus(); const r = document.createRange(); r.selectNodeContents(h); r.collapse(true); const s = getSelection(); s.removeAllRanges(); s.addRange(r); } };
  }) : [{ label: t('No headings yet. Use Paragraph style to add some.', 'لا عناوين بعد. استخدم نمط الفقرة لإضافتها.'), disabled: true }];
  const anchor = dom.menubar.children[2] || dom.menubar;
  const menu = showMenu(anchor, items, { focus: true, class: 'outline-menu' });
  const top = dom.canvas.getBoundingClientRect().top + 24;
  const current = heads.findLastIndex(h => h.getBoundingClientRect().top <= top);
  menu.el.querySelectorAll('.mi').forEach((row, i) => {
    row.style.setProperty('--depth', items[i].indent || 0);
    row.querySelector('.grow').dir = 'auto';
    if (i === current) {
      row.classList.add('current');
      row.setAttribute('aria-current', 'location');
      row.focus();
    }
  });
}
// The strip that replaces the toolbar while a header or footer is open.
function buildHfBar() {
  const bar = $('hfBar'); if (!bar) return;
  bar.setAttribute('aria-label', t('Header and footer', 'الترويسة والتذييل'));
  ed.hf.labels = { header: t('Header', 'الترويسة'), footer: t('Footer', 'التذييل') };
  const hf = ed.hf;
  const btn = (icn, label, run, keys) => { const b = el('button', { class: 'tb', type: 'button', 'aria-label': label, html: icn ? icon(icn) : '', onclick: run }); bindTip(b, () => label, keys); return b; };
  const sp = () => el('span', { class: 'sep', 'aria-hidden': 'true' });
  const name = el('span', { class: 'tb-label', role: 'status' });
  const sizeIn = el('span', { class: 'tb-text', dir: 'ltr' });
  const first = el('input', { type: 'checkbox', onchange: () => hf.setFirstPage(first.checked) });
  const text = (txt, label, run) => { const b = el('button', { class: 'tb', type: 'button', 'aria-label': label, onclick: run }, el('span', { class: 'tb-text', text: txt })); return b; };
  const goto = el('button', { class: 'tb', type: 'button', onclick: () => hf.enter(hf.zone === 'header' ? 'footer' : 'header', hf.index) });
  const close = el('button', { class: 'btn primary', type: 'button', onclick: () => hf.exit(true), text: t('Close', 'إغلاق') });
  bar.replaceChildren(name, sp(),
    btn(cmds.get('bold').icon, cmdLabel(cmds.get('bold')), () => hf.exec('bold'), MOD + 'B'), btn(cmds.get('italic').icon, cmdLabel(cmds.get('italic')), () => hf.exec('italic'), MOD + 'I'), btn(cmds.get('underline').icon, cmdLabel(cmds.get('underline')), () => hf.exec('underline'), MOD + 'U'), sp(),
    btn('alignLeft', t('Align left', 'محاذاة لليسار'), () => hf.align('left')), btn('alignCenter', t('Center', 'توسيط'), () => hf.align('center')), btn('alignRight', t('Align right', 'محاذاة لليمين'), () => hf.align('right')),
    btn('rtl', t('Right-to-left', 'من اليمين لليسار'), () => hf.dir('rtl')), btn('ltr', t('Left-to-right', 'من اليسار لليمين'), () => hf.dir('ltr')), sp(),
    text(t('Page number', 'رقم الصفحة'), t('Insert page number', 'إدراج رقم الصفحة'), () => hf.insertField('page')), text(t('Page count', 'عدد الصفحات'), t('Insert number of pages', 'إدراج عدد الصفحات'), () => hf.insertField('pages')), sp(),
    btn('sizeDown', t('Smaller text', 'تصغير النص'), () => hf.setSize((ed.settings.hfSize || 10) - 1)), sizeIn, btn('sizeUp', t('Larger text', 'تكبير النص'), () => hf.setSize((ed.settings.hfSize || 10) + 1)), sp(),
    el('label', { class: 'check-row' }, first, el('span', { text: t('Different first page', 'صفحة أولى مختلفة') })), sp(), goto, close);
  bar.addEventListener('pointerdown', e => { if (!/INPUT|SELECT|TEXTAREA/.test(e.target.tagName)) e.preventDefault(); });
  const refresh = () => {
    if (!hf.active) return;
    name.textContent = (hf.zone === 'header' ? t('Header', 'الترويسة') : t('Footer', 'التذييل')) + (ed.settings.hfFirst && hf.index === 0 ? t(' · first page', ' · الصفحة الأولى') : '');
    sizeIn.textContent = num(ed.settings.hfSize || 10) + ' pt';
    first.checked = !!ed.settings.hfFirst;
    goto.textContent = hf.zone === 'header' ? t('Go to footer', 'الانتقال إلى التذييل') : t('Go to header', 'الانتقال إلى الترويسة');
  };
  ed.hfRefresh = refresh;
  refresh();
}
ed.on('hf', () => { if (ed.hfRefresh) ed.hfRefresh(); refreshAll(); });
// The bar that floats over a selected picture.
function buildPicBar() {
  const bar = ed.pics.bar;
  bar.setAttribute('aria-label', t('Picture', 'الصورة'));
  const sp = () => el('span', { class: 'sep', 'aria-hidden': 'true' });
  bar.replaceChildren(cmdBtn('picWrap-inline'), cmdBtn('picWrap-left'), cmdBtn('picWrap-right'), cmdBtn('picWrap-center'), sp(), cmdBtn('picReset'), cmdBtn('picReplace'), cmdBtn('pictureProps'), sp(), cmdBtn('picDelete'));
  bar.addEventListener('pointerdown', e => { if (!/INPUT|SELECT|TEXTAREA/.test(e.target.tagName)) e.preventDefault(); });
  ed.pics.last = ''; ed.pics.update();
}
function dropBtn(labelFn, build, { cls = '', icn, width, tip } = {}) {
  const b = el('button', { class: 'tb tb-drop ' + cls, type: 'button', 'aria-haspopup': 'menu', onclick: e => showMenu(b, build(), { focus: e.detail === 0, align: 'start' }) });
  if (width) b.style.minWidth = width + 'px';
  const txt = el('span', { class: 'tb-label' });
  if (icn) b.append(el('span', { html: icon(icn) }));
  b.append(txt, el('span', { class: 'tb-caret', html: icon('down', '', 12) }));
  if (tip) { b.setAttribute('aria-label', tip); bindTip(b, tip); }
  synced.push(() => { const l = labelFn(); if (typeof l === 'string') { txt.textContent = l; if (!tip) b.setAttribute('aria-label', l); } });
  return b;
}
function colorBtn(kind) {
  const isText = kind === 'text';
  const key = 'midad.last.' + kind;
  const last = () => { try { return localStorage.getItem(key) || (isText ? '#C00000' : '#FFFF00'); } catch { return isText ? '#C00000' : '#FFFF00'; } };
  const apply = c => { try { localStorage.setItem(key, c || ''); } catch { /* private mode */ } if (isText) ed.setColor(c || '#000000'); else ed.setHighlight(c || 'transparent'); refreshAll(); };
  const label = isText ? t('Text colour', 'لون النص') : t('Highlight', 'تمييز');
  const bar = el('span', { class: 'tb-bar' });
  const main = el('button', { class: 'tb', type: 'button', 'aria-label': label, onclick: () => apply(last()) }, el('span', { html: icon(isText ? 'textColor' : 'marker') }), bar);
  const arrow = el('button', { class: 'tb tb-arrow', type: 'button', 'aria-label': label + ' ▾', 'aria-haspopup': 'dialog', onclick: () => { ed.focus(); pickColor(wrap, { current: isText ? fmt.color : fmt.bg, none: !isText, noneLabel: t('No highlight', 'بلا تمييز'), onPick: c => apply(c) }); }, html: icon('down', '', 12) });
  const wrap = el('span', { class: 'tb-split' }, main, arrow);
  bindTip(main, label); bindTip(arrow, label);
  synced.push(() => { bar.style.background = isText ? fmt.color : (fmt.bg || last()); });
  return wrap;
}
const sep = () => el('span', { class: 'tb-sep', role: 'separator' });
const KIND_LABEL = { p: ['Normal', 'عادي'], h1: ['Heading 1', 'عنوان 1'], h2: ['Heading 2', 'عنوان 2'], h3: ['Heading 3', 'عنوان 3'], title: ['Title', 'عنوان رئيسي'], subtitle: ['Subtitle', 'عنوان فرعي'], quote: ['Quote', 'اقتباس'] };
let toolbarEdges;
function buildToolbar() {
  const tb = dom.toolbar; tb.replaceChildren(); synced.length = 0;
  $('toolHistory').replaceChildren(cmdBtn('undo'), cmdBtn('redo'));
  tb.setAttribute('role', 'toolbar'); tb.setAttribute('aria-label', t('Formatting', 'التنسيق'));
  const style = dropBtn(() => { const k = KIND_LABEL[fmt.kind] || KIND_LABEL.p; return t(k[0], k[1]); }, () => ['p', 'h1', 'h2', 'h3', 'title', 'subtitle', 'quote'].map(k => ({ ...it('style-' + k), icon: undefined, checked: cmds.get('style-' + k).active() })), { cls: 'tb-style', tip: t('Paragraph style', 'نمط الفقرة') });
  const font = dropBtn(() => fmt.font || DEFAULT_FONT, () => FONT_MENU.flatMap((g, i) => [...(i ? [{ sep: true }] : []), ...g.map(f => ({ label: f, checked: (fmt.font || '').toLowerCase() === f.toLowerCase(), run: () => ed.setFont(f) }))]), { cls: 'tb-font', tip: t('Font', 'الخط') });
  const sizeIn = el('input', { class: 'size-in', type: 'text', inputmode: 'decimal', 'aria-label': t('Font size', 'حجم الخط'), value: '12', dir: 'ltr' });
  sizeIn.addEventListener('keydown', e => { if (e.key === 'Enter') { e.preventDefault(); const v = parseFloat(sizeIn.value); if (v > 0) ed.setSize(v); ed.focus(); } else if (e.key === 'Escape') { sizeIn.value = String(fmt.size); ed.focus(); } else if (e.key === 'ArrowUp' || e.key === 'ArrowDown') { e.preventDefault(); stepSize(e.key === 'ArrowUp' ? 1 : -1); } });
  sizeIn.addEventListener('change', () => { const v = parseFloat(sizeIn.value); if (v > 0) ed.setSize(v); });
  const size = el('span', { class: 'tb-size' }, el('button', { class: 'tb', type: 'button', 'aria-label': t('Smaller', 'أصغر'), onclick: () => go('sizeDown'), html: icon('minus', '', 16) }), sizeIn, el('button', { class: 'tb', type: 'button', 'aria-label': t('Larger', 'أكبر'), onclick: () => go('sizeUp'), html: icon('plus', '', 16) }));
  synced.push(() => { if (document.activeElement !== sizeIn) sizeIn.value = String(Math.round(fmt.size * 10) / 10); });
  const lineBtn = dropBtn(() => '', () => [...[1, 1.15, 1.5, 2].map(v => ({ ...it('lh-' + v), icon: undefined, checked: Math.abs((fmt.lh || 0) - v) < 0.01 })), { sep: true }, it('spaceBefore'), it('spaceAfter'), it('spaceClear')], { icn: 'lineSpacing', cls: 'icon-drop', tip: t('Line spacing', 'تباعد الأسطر') });
  const listBtn = dropBtn(() => '', () => [it('numbers'), it('numbersAr'), it('numbersLetters'), it('numbersRoman')].map(x => ({ ...x, icon: undefined })), { icn: 'numberList', cls: 'icon-drop', tip: t('Numbered list', 'قائمة مرقمة') });
  const tableMenu = dropBtn(() => '', () => ['t-rowAbove', 't-rowBelow', 't-colBefore', 't-colAfter', 't-delRow', 't-delCol', 't-merge', 't-split', 't-vtop', 't-vmiddle', 't-vbottom', 't-header', 't-borders', 't-equalize', 't-shade', 't-delTable'].map(id => ({ ...it(id), icon: undefined })), { icn: 'cells', cls: 'icon-drop tb-table on-table', tip: t('Table tools', 'أدوات الجدول') });
  tableMenu.hidden = true;
  synced.push(() => { tableMenu.hidden = !fmt.cell; });
  const picture = cmdBtn('pictureProps', { cls: 'tb-pic' }); picture.hidden = true;
  synced.push(() => { picture.hidden = !fmt.image; });
  tb.append(style, font, size, sep(),
    cmdBtn('bold'), cmdBtn('italic'), cmdBtn('underline'), cmdBtn('strike'), colorBtn('text'), colorBtn('highlight'), sep(),
    cmdBtn('alignLeft'), cmdBtn('alignCenter'), cmdBtn('alignRight'), cmdBtn('alignJustify'), cmdBtn('dirRtl'), cmdBtn('dirLtr'), sep(),
    cmdBtn('bullets'), cmdBtn('numbers'), listBtn, cmdBtn('indentLess'), cmdBtn('indentMore'), lineBtn, sep(),
    cmdBtn('link'), cmdBtn('picture'), picture, el('button', { class: 'tb', type: 'button', 'aria-label': cmdLabel(cmds.get('table')), 'aria-haspopup': 'dialog', onclick: e => go('table', e.currentTarget), html: icon('table') }), tableMenu, cmdBtn('pageBreak'), sep(),
    cmdBtn('clearFormat'), cmdBtn('find'));
  for (const b of tb.querySelectorAll('[data-cmd]')) if (!b.dataset.bound) b.dataset.bound = '1';
  tb.scrollLeft = 0;
  // Step buttons keep the tools past the edge reachable for a mouse, keyboard or touch.
  const mk = (id, delta) => {
    let b = $(id);
    if (!b) { b = el('button', { class: 'tool-step', id, type: 'button', hidden: true }); (id === 'toolsBack' ? $('toolbar').before(b) : $('toolbar').after(b)); }
    const rtl = isAr();
    b.innerHTML = icon((delta < 0) !== rtl ? 'chevL' : 'chevR', '', 16);
    b.setAttribute('aria-label', delta < 0 ? t('Previous tools', 'الأدوات السابقة') : t('More tools', 'المزيد من الأدوات'));
    b.onclick = () => tb.scrollBy({ left: delta * (rtl ? -1 : 1) * Math.max(100, tb.clientWidth - 110), behavior: reduceMotion() ? 'instant' : 'smooth' });
    return b;
  };
  const back = mk('toolsBack', -1), next = mk('toolsNext', 1);
  const edges = () => { const left = Math.abs(tb.scrollLeft); back.hidden = left < 1; next.hidden = left >= tb.scrollWidth - tb.clientWidth - 1; };
  toolbarEdges?.disconnect();
  toolbarEdges = new ResizeObserver(edges); toolbarEdges.observe(tb);
  tb.onscroll = edges; edges();
  refreshAll();
}

// ---------------------------------------------------------------------------------------------------------------------------------------------
// Status bar
let statusParts = {};
function buildStatus() {
  const s = dom.status; s.replaceChildren();
  const page = el('span', { class: 'stat st-page' });
  const words = el('button', { class: 'stat st-words', type: 'button', onclick: () => go('stats') });
  const grow = el('span', { class: 'grow' });
  const layoutBtn = el('button', { class: 'stat', type: 'button', 'aria-pressed': 'false', onclick: () => ed.layout.setMode(ed.layout.print ? 'web' : 'print') });
  const out = el('button', { class: 'btn quiet icon', type: 'button', 'aria-label': t('Zoom out', 'تصغير'), onclick: () => go('zoomOut'), html: icon('minus', '', 16) });
  const inn = el('button', { class: 'btn quiet icon', type: 'button', 'aria-label': t('Zoom in', 'تكبير'), onclick: () => go('zoomIn'), html: icon('plus', '', 16) });
  const range = el('input', { type: 'range', min: String(Math.round(ZOOM_MIN * 100)), max: '300', step: '5', 'aria-label': t('Zoom', 'التكبير') });
  range.addEventListener('input', () => ed.layout.setZoom(range.value / 100));
  const val = el('button', { class: 'stat zoom-val', type: 'button', 'aria-haspopup': 'menu', onclick: e => showMenu(e.currentTarget, [...[50, 75, 100, 125, 150, 200].map(z => ({ label: num(z / 100, { style: 'percent' }), checked: Math.round(ed.layout.zoom * 100) === z, run: () => ed.layout.setZoom(z / 100) })), { sep: true }, it('zoomFit')], { align: 'end' }) });
  val.setAttribute('aria-label', t('Zoom level', 'مستوى التكبير'));
  s.append(page, words, grow, layoutBtn, el('span', { class: 'zoom-ctl' }, out, range, inn, val));
  statusParts = { page, words, layoutBtn, range, val };
  refreshStatus();
}
function currentPage() {
  const L = ed.layout, c = dom.canvas;
  if (!L.print) return 1;
  const s = ed.settings.page, h = (s.landscape ? Math.min(s.w, s.h) : Math.max(s.w, s.h)) * 96 / 72;
  const stride = h + L.gap;
  return clamp(Math.floor(((c.scrollTop + c.clientHeight / 3) / L.zoom - L.pad) / stride) + 1, 1, L.pages);
}
function refreshStatus() {
  if (!statusParts.page) return;
  const st = ed.stats();
  statusParts.words.textContent = t(`${num(st.words)} ${st.words === 1 ? 'word' : 'words'}`, `${num(st.words)} كلمة`);
  statusParts.page.textContent = ed.layout.print ? t(`Page ${num(currentPage())} of ${num(st.pages)}`, `صفحة ${num(currentPage())} من ${num(st.pages)}`) : '';
  statusParts.layoutBtn.textContent = ed.layout.print ? t('Print layout', 'تخطيط الطباعة') : t('Web layout', 'تخطيط الويب');
  statusParts.layoutBtn.title = t('Switch between print and web layout', 'التبديل بين تخطيط الطباعة وتخطيط الويب');
  statusParts.layoutBtn.setAttribute('aria-pressed', String(ed.layout.print));
  const z = Math.round(ed.layout.zoom * 100);
  statusParts.val.textContent = num(z / 100, { style: 'percent' });
  statusParts.range.value = String(z);
}

// ---------------------------------------------------------------------------------------------------------------------------------------------
// Keeping the interface in step with the document
let raf = 0;
function refreshAll() {
  if (raf) return;
  raf = requestAnimationFrame(() => {
    raf = 0;
    fmt = ed.formatState();
    synced.forEach(f => f());
    refreshStatus();
  });
}
ed.on('selection', refreshAll); ed.on('picture', refreshAll); ed.on('change', refreshAll); ed.on('history', refreshAll); ed.on('load', refreshAll); ed.on('zoom', refreshAll); ed.on('pages', refreshAll); ed.on('stats', () => { clearTimeout(refreshAll.t); refreshAll.t = setTimeout(refreshAll, 200); });
dom.canvas.addEventListener('scroll', () => { if (ed.layout.print) refreshStatus(); }, { passive: true });
app.on('savestate', state => {
  updateSaveState();
  if (state === 'error') toast(t('Storage unavailable. Download a copy to keep your changes.', 'التخزين غير متاح. نزّل نسخة لحفظ تغييراتك.'), { kind: 'bad', ms: 7000 });
});
app.on('doc', () => { if (docNameInput && document.activeElement !== docNameInput) docNameInput.value = app.meta ? app.meta.name : ''; setTitle(); });
let findTimer = 0;
ed.on('change', () => { if (dom.find.hidden || !$('findQ')) return; clearTimeout(findTimer); findTimer = setTimeout(() => { if (!dom.find.hidden) dom.find._run(false); }, 400); });
if (!desktop) addEventListener('beforeunload', e => { if (app.open && app.state !== 'saved') { app.persist(); e.preventDefault(); e.returnValue = ''; } });
document.addEventListener('visibilitychange', () => { if (document.visibilityState === 'hidden' && app.open && app.state !== 'saved') app.persist(); });
addEventListener('pagehide', () => { if (app.open && app.state !== 'saved') app.persist(); });

// ---------------------------------------------------------------------------------------------------------------------------------------------
// Views and routing
const ui = {
  async create(tpl = 'blank') {
    if (!await app.newDoc(tpl, isAr() ? 'ar' : 'en')) return;
    ui.showEditor(true, true);
  },
  async openAndShow(id) {
    if (await app.openStored(id)) ui.showEditor(true, true);
    else toast(t('Could not find that document.', 'تعذّر العثور على هذا المستند.'), { kind: 'bad' });
  },
  showEditor(push = true, focus = false) {
    dom.app.dataset.view = 'editor';
    dom.top.querySelector('.tool-label').disabled = false;
    const hash = '#/doc/' + app.meta.id;
    if (!desktop && push && location.hash !== hash) history.pushState(null, '', hash);
    setTitle();
    docNameInput.value = app.meta.name || '';
    requestAnimationFrame(() => {
      ed.layout.setMode(innerWidth < 700 ? 'web' : 'print');
      ed.layout.zoom = 1;
      ed.layout.apply();
      if (ed.layout.print) ed.layout.fitWidth(); // never wider than the screen; never magnified past real size
      if (ed.layout.zoom > 1) ed.layout.setZoom(1);
      ed.layout.paginate();
      dom.canvas.scrollTop = 0;
      if (focus && !coarse.matches) ed.focus();
      refreshAll();
    });
  },
  async goHome(push = true, closed = false) {
    if (desktop) return app.desktop.home();
    if (!closed && !await app.close()) return;
    closeFind(false);
    dom.app.dataset.view = 'home';
    dom.top.querySelector('.tool-label').disabled = true;
    setTitle();
    if (push && location.hash) history.pushState(null, '', location.pathname);
    renderHome(app, dom.home);
    hydrate();
  },
};
Object.assign(app, { create: ui.create, openAndShow: ui.openAndShow, goHome: ui.goHome, showEditor: ui.showEditor });
app.on('shown', () => ui.showEditor(true, true));

async function route() {
  const params = new URLSearchParams(location.search);
  if (dom.app.dataset.view === 'editor' && !/^#\/doc\//.test(location.hash) && app.open && !params.get('handoff')) { /* going back to the list */ }
  if (params.get('handoff')) {
    const f = await takeHandoff(); // the file is read once; a reload does not open it again
    history.replaceState(null, '', location.pathname);
    if (f && f.blob) { if (await F.importFile(app, f.blob instanceof File ? f.blob : new File([f.blob], f.name || 'file.docx'))) return; }
  }
  const h = location.hash, m = /^#\/doc\/([\w-]+)/.exec(h);
  if (m) {
    if (app.meta && app.meta.id === m[1] && dom.app.dataset.view === 'editor') return;
    if (await app.openStored(m[1])) { ui.showEditor(false); return; }
    toast(t('Could not find that document.', 'تعذّر العثور على هذا المستند.'), { kind: 'bad' });
    history.replaceState(null, '', location.pathname);
  }
  const tpl = /^#\/new(?:\/(\w+))?/.exec(h);
  if (tpl) { history.replaceState(null, '', location.pathname); await ui.create(tpl[1] || 'blank'); return; }
  if (dom.app.dataset.view === 'editor' || !dom.home.firstChild) await ui.goHome(false);
}
if (!desktop) addEventListener('popstate', () => route());
if ('launchQueue' in window) window.launchQueue.setConsumer(async p => { if (p.files && p.files.length) { try { F.importFile(app, await p.files[0].getFile()); } catch { /* ignore */ } } });

// Dropping a file anywhere opens it; a picture dropped on the page is handled by the page itself.
addEventListener('dragover', e => { if ([...(e.dataTransfer?.types || [])].includes('Files')) { e.preventDefault(); dom.app.classList.add('dropping'); } });
addEventListener('dragleave', e => { if (!e.relatedTarget) dom.app.classList.remove('dropping'); });
addEventListener('drop', e => {
  dom.app.classList.remove('dropping');
  if (e.defaultPrevented) return;
  const f = e.dataTransfer && e.dataTransfer.files && e.dataTransfer.files[0];
  if (!f) return;
  e.preventDefault();
  if (/^image\//.test(f.type) && hasDoc()) ed.insertImage(f); else F.importFile(app, f);
});

// ---------------------------------------------------------------------------------------------------------------------------------------------
// Keyboard
const KEYS = [
  ['b', 'bold'], ['i', 'italic'], ['u', 'underline'], ['k', 'link'], ['l', 'alignLeft'], ['e', 'alignCenter'], ['r', 'alignRight'], ['j', 'alignJustify'],
  ['f', 'find'], ['h', 'replace'], ['s', 'downloadDocx'], ['p', 'print'], ['o', 'open'], ['\\', 'clearFormat'], ['/', 'shortcuts'],
];
document.addEventListener('keydown', e => {
  if (document.querySelector('.veil')) return;
  if (!e.isComposing && !e.defaultPrevented && (e.ctrlKey || e.metaKey) && e.shiftKey && !e.altKey && e.code === 'KeyP'
      && inEditor() && !ed.hf.active && !e.target.closest('input,textarea,select')) {
    e.preventDefault();
    go('palette');
    return;
  }
  if (e.isComposing || e.defaultPrevented && e.key !== 'Escape') return;
  const mod = e.ctrlKey || e.metaKey;
  const text = e.target.closest && e.target.closest('input, textarea, select');
  if (!mod) {
    if (e.altKey && e.shiftKey && e.code === 'KeyN') { e.preventDefault(); go('new'); }
    return;
  }
  const view = inEditor();
  const k = e.key.toLowerCase();
  // zoom belongs to the page, not the whole app
  const z = { Equal: 'zoomIn', NumpadAdd: 'zoomIn', Minus: 'zoomOut', NumpadSubtract: 'zoomOut', Digit0: 'zoom100', Numpad0: 'zoom100' }[e.code];
  if (z && !e.altKey) { e.preventDefault(); if (view && !text) go(z); return; }
  if (!view) { if (k === 'o') { e.preventDefault(); go('open'); } return; }
  if (text && !(k === 'f' || k === 's' || k === 'p')) return; // typing in a field keeps its native keys
  if (ed.hf.active && !(k === 's' || k === 'p')) return; // the header or footer handles its own keys
  if (k === 'z' && !e.altKey) { e.preventDefault(); go(e.shiftKey ? 'redo' : 'undo'); return; }
  if (k === 'y' && !e.altKey) { e.preventDefault(); go('redo'); return; }
  if (e.altKey && /^[0-3]$/.test(e.key) || e.altKey && /^Digit[0-3]$/.test(e.code)) { e.preventDefault(); go('style-' + ['p', 'h1', 'h2', 'h3'][+e.code.slice(-1)]); return; }
  if (e.shiftKey) {
    const shifted = { x: 'strike', l: 'bullets', '.': 'sizeUp', '>': 'sizeUp', ',': 'sizeDown', '<': 'sizeDown', v: 'pastePlain' }[k];
    if (shifted === 'pastePlain') { ed.plainNext = true; setTimeout(() => { ed.plainNext = false; }, 600); return; }
    if (shifted) { e.preventDefault(); go(shifted); }
    return;
  }
  if (k === 'enter' && !e.altKey) { if (ed.hasSelection() && !fmt.cell) { e.preventDefault(); go('pageBreak'); } return; }
  const hit = KEYS.find(([key]) => key === k);
  if (hit && !e.altKey) { e.preventDefault(); go(hit[1]); }
}, true);

// ---------------------------------------------------------------------------------------------------------------------------------------------
// Language, theme, and the first screen
function buildChrome() {
  document.querySelector('.skip-link').textContent = t('Skip to the page', 'انتقل إلى الصفحة');
  document.querySelector('.drop-veil b').textContent = t('Drop a file to open it', 'أفلت ملفاً لفتحه');
  ed.page.setAttribute('aria-label', t('Document', 'المستند'));
  dom.canvas.setAttribute('aria-label', t('Document', 'المستند'));
  buildTop(); renderMenubar(dom.menubar, menuDefs); buildToolbar(); buildPicBar(); buildHfBar(); buildStatus();
  if (!dom.find.hidden || dom.find.firstChild) { const was = !dom.find.hidden; findState.q = $('findQ')?.value || ''; dom.find.replaceChildren(); buildFind(); dom.find.hidden = !was; if (was) dom.find._run(false); }
  setTitle(); hydrate();
}
onI18n(kind => {
  if (kind === 'lang') ed.page.dispatchEvent(new Event('midad:lang'));
  buildChrome();
  if (dom.app.dataset.view === 'home') renderHome(app, dom.home);
  ed.layout.apply();
});
try { ed.page.spellcheck = localStorage.getItem('midad.spell') !== '0'; } catch { /* private mode */ }

// The on-screen keyboard covers the bottom of the page on phones. While it is open, size the app to what is still visible.
(() => {
  const vv = window.visualViewport; if (!vv) return;
  const root = document.documentElement; let last = null, pending = false;
  const sync = () => {
    const h = visibleHeight({ innerHeight, height: vv.height, scale: vv.scale });
    if (h === last) return; last = h;
    if (h === null) root.style.removeProperty('--vvh'); else root.style.setProperty('--vvh', h + 'px');
    if (h !== null) { scrollTo(0, 0); const r = ed.range(); if (r) { const rect = r.getBoundingClientRect(), c = dom.canvas.getBoundingClientRect(); if (rect.bottom > c.bottom - 8) dom.canvas.scrollTop += rect.bottom - c.bottom + 40; } }
    ed.layout.schedule();
  };
  const queue = () => { if (pending) return; pending = true; requestAnimationFrame(() => { pending = false; sync(); }); };
  vv.addEventListener('resize', queue); vv.addEventListener('scroll', queue); sync();
})();

if (!desktop && 'serviceWorker' in navigator && location.protocol.startsWith('http')) { const local = ['localhost', '127.0.0.1', '[::1]'].includes(location.hostname); if (!local || /[?&]sw\b/.test(location.search)) addEventListener('load', () => navigator.serviceWorker.register(new URL('../../sw.js', import.meta.url).href).catch(() => {})); }

registerCommands();
if (desktop) desktop.configure(app, cmds, 'downloadDocx');
applyI18n();
buildChrome();
followPreferences(toggleLang, toggleTheme);
dom.app.dataset.view = 'home';
if (desktop) {
  desktop.register('midad', app, F, ui.create, printDoc);
  revealWhenFontsReady();
} else route().catch(err => { console.error(err); return ui.goHome(false, true); }).finally(() => revealWhenFontsReady());
void plainText; void countWords; void download;
