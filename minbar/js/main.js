import { attachSwitcher } from '../../js/tool-switcher.js';
import { lockPageZoom, canInstall, install, isIOS } from '../../js/pwa.js';
import { followPreferences, revealWhenFontsReady } from '../../js/preferences.js';
// Minbar: boot, interface chrome, menus, toolbar, shortcuts and routing.
import { Editor } from './editor.js';
import { Stage } from './stage.js';
import { Filmstrip } from './sorter.js';
import { Inspector } from './inspector.js';
import { Presenter } from './present.js';
import { App } from './app.js';
import { renderHome } from './home.js';
import { icon, warraqMark } from './icons.js';
import { hydrate } from '../../sheets/js/icons.js';
import { t, isAr, getTheme, onChange as onI18n, num, toggleLang, toggleTheme, apply as applyI18n } from '../../sheets/js/i18n.js';
import { el, clamp } from '../../sheets/js/util.js';
import { commandSearch, showMenu, renderMenubar, popover, closePops, bindTip, toast, dialog, confirmDialog } from '../../sheets/js/ui-kit.js';
import { visibleHeight } from '../../sheets/js/viewport.js';
import { takeHandoff } from './store.js';
import { colorPop, swatchOf } from './colors.js';
import * as M from './model.js';
import * as F from './files.js';
import { chartDialog } from './chart-dialog.js';

const $ = id => document.getElementById(id);
const dom = { app: $('app'), top: $('top'), menubar: $('menubar'), toolbar: $('toolbar'), work: $('work'), film: $('film'), canvas: $('canvas'), notes: $('notesBox'), notesPane: $('notesPane'), insp: $('insp'), status: $('statusbar'), home: $('home') };
const ed = new Editor();
const app = new App(ed);
const stage = new Stage(ed, dom.canvas);
const film = new Filmstrip(ed, dom.film);
const insp = new Inspector(ed, dom.insp, { replacePicture: o => pickPicture(o), editChart: o => chartDialog(ed, o) });
const presenter = new Presenter(ed);
window.minbar = Object.assign(app, { stage, presenter });
lockPageZoom('#canvas');
const desktop = window.warraqDesktop && await import('../../sheets/js/desktop.js');
const MOD = /Mac|iPhone|iPad/.test(navigator.platform) ? '⌘' : 'Ctrl+';
const coarse = matchMedia('(pointer: coarse)');
const reduceMotion = () => matchMedia('(prefers-reduced-motion: reduce)').matches;
const untitled = () => t('Untitled presentation', 'عرض بلا عنوان');
const title = () => app.meta ? (app.meta.name || M.deckTitle(ed.deck) || untitled()) + ' · ' + t('Minbar', 'منبر') : t('Minbar · Warraq', 'منبر · وَرَّاق');
const setTitle = () => { document.title = dom.app.dataset.view === 'editor' ? title() : t('Minbar · Warraq', 'منبر · وَرَّاق'); };
let docNameInput = null, saveStateEl = null;

// Pressing a tool must not take the selection away from the text being typed.
dom.toolbar.addEventListener('pointerdown', e => { if (e.target.closest('button') && !e.target.closest('input') && e.pointerType !== 'touch') e.preventDefault(); });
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
const C = (id, en, ar, run, o = {}) => cmds.set(id, { id, en, ar, run, ...o });
const cmdLabel = c => (isAr() ? c.ar : c.en);
const go = (id, anchor) => { const c = cmds.get(id); if (c && !(c.enabled && !c.enabled())) c.run(anchor); };
const inEditor = () => dom.app.dataset.view === 'editor';
const hasDoc = () => app.open && inEditor();
const hasSel = () => hasDoc() && ed.sel.length > 0;
const typing = () => !!stage.edit;
const resolveFont = f => (f === '@head' ? ed.deck.head : f === '@body' || !f ? ed.deck.body : f);

// Text formatting works on the characters being typed, or on the whole text of the chosen objects.
function textFmt(key, value) {
  if (typing()) {
    switch (key) {
      case 'b': return stage.exec('bold'); case 'i': return stage.exec('italic'); case 'u': return stage.exec('underline'); case 's': return stage.exec('strikeThrough');
      case 'c': return stage.setColor(value); case 'h': return stage.setHighlight(value); case 'f': return stage.setFont(value); case 'z': return stage.setSize(value);
      default: return null;
    }
  }
  if (!ed.sel.length) return null;
  return ed.format({ [key]: value });
}
function paraFmt(key, value) {
  if (typing()) {
    stage.paraSet(p => {
      if (key === 'al') p.style.textAlign = value === 'start' ? 'start' : value === 'just' ? 'justify' : value;
      else if (key === 'dir') p.setAttribute('dir', value || 'auto');
      else if (key === 'bu') { if (value && p.getAttribute('data-bu') !== value) { p.setAttribute('data-bu', value); if (!p.hasAttribute('data-lv')) p.setAttribute('data-lv', '0'); } else { p.removeAttribute('data-bu'); p.removeAttribute('data-m'); } }
      else if (key === 'ls') p.style.lineHeight = value ? String(Math.round(value * 1.2 * 1000) / 1000) : '';
    });
    return;
  }
  if (!ed.sel.length) return;
  ed.format({ [key]: value });
}
function indent(d) {
  if (typing()) { stage.paraSet(p => { const lv = clamp((+p.getAttribute('data-lv') || 0) + d, 0, 6); p.setAttribute('data-lv', String(lv)); if (!p.hasAttribute('data-bu') && lv) p.style.paddingInlineStart = lv * 28 + 'px'; if (!lv && !p.hasAttribute('data-bu')) p.style.paddingInlineStart = ''; }); return; }
  const objs = ed.selected; if (!objs.length) return;
  ed.mutate(() => { for (const o of objs) for (const tg of ed.targets(o)) for (const p of tg.p) { const lv = clamp((p.lv || 0) + d, 0, 6); if (lv) p.lv = lv; else delete p.lv; } });
}
const stepSizes = M.SIZE_STEPS;
function stepSize(dir) {
  const cur = fmt.z || 18;
  const next = dir > 0 ? stepSizes.find(s => s > cur + 0.01) || cur + 8 : [...stepSizes].reverse().find(s => s < cur - 0.01) || Math.max(1, cur - 2);
  textFmt('z', next);
}
function safeUrl(raw) {
  let v = String(raw || '').trim();
  if (!v) return '';
  if (/^[\w.+-]+@[\w-]+\.[\w.-]+$/.test(v)) v = 'mailto:' + v;
  else if (!/^[a-z][a-z0-9+.-]*:/i.test(v)) v = 'https://' + v;
  return /^(https?:|mailto:|tel:)/i.test(v) ? v : '';
}

function registerCommands() {
  C('palette', 'Search commands', 'ابحث عن أمر', () => {
    const available = [...cmds.values()].filter(c => c.id !== 'palette' && (!c.enabled || c.enabled()));
    commandSearch(available, id => go(id, dom.toolbar));
  }, { icon: 'search', keys: MOD + 'Shift+P' });
  C('new', 'New presentation', 'عرض جديد', () => app.create('blank'), { icon: 'plus', keys: 'Alt+Shift+N' });
  C('open', 'Open file…', 'فتح ملف…', () => F.pickAndOpen(app), { icon: 'open', keys: MOD + 'O' });
  C('home', 'All presentations', 'كل العروض', () => app.goHome(), { icon: 'home' });
  C('downloadPptx', 'Download as PowerPoint (.pptx)', 'تنزيل بصيغة PowerPoint ‏(.pptx)', () => F.exportPptx(app), { icon: 'download', keys: MOD + 'S', enabled: hasDoc });
  C('downloadOutline', 'Download outline (.txt)', 'تنزيل المخطط ‏(.txt)', () => F.exportOutline(app), { icon: 'download', enabled: hasDoc });
  C('print', 'Print or save as PDF…', 'طباعة أو حفظ كـ PDF…', () => F.printDeck(app), { icon: 'print', keys: MOD + 'P', enabled: hasDoc });
  C('rename', 'Rename…', 'إعادة تسمية…', () => { const n = $('docName'); n.focus(); n.select(); }, { icon: 'tag', enabled: hasDoc });
  C('copyDoc', 'Make a copy', 'إنشاء نسخة', () => F.makeCopy(app), { icon: 'dup', enabled: hasDoc });
  C('docInfo', 'Presentation details…', 'تفاصيل العرض…', () => docInfo(), { icon: 'info', enabled: hasDoc });
  C('deleteDoc', 'Delete from this device', 'حذف من هذا الجهاز', async () => {
    if (!app.meta) return;
    if (!await confirmDialog(t('Delete presentation', 'حذف العرض'), t('Remove “' + (app.meta.name || untitled()) + '” from this device? Download a copy first if you want to keep it.', 'حذف «' + (app.meta.name || untitled()) + '» من هذا الجهاز؟ نزّل نسخة أولاً إن أردت الاحتفاظ بها.'), t('Delete', 'حذف'), true)) return;
    if (!await app.remove()) return toast(t('Could not delete.', 'تعذّر الحذف.'), { kind: 'bad' });
    await ui.goHome(true, true);
  }, { icon: 'trash', enabled: hasDoc });
  C('install', 'Install app', 'تثبيت التطبيق', async () => {
    const r = await install();
    if (r === 'accepted') toast(t('Warraq is installed', 'تم تثبيت وَرَّاق'));
    else if (r === 'manual') dialog({ icon: 'download', title: t('Install Warraq', 'تثبيت وَرَّاق'), body: el('p', { text: isIOS() ? t('In Safari, tap the Share button, then choose Add to Home Screen.', 'في سفاري، اضغط زر المشاركة ثم اختر «إضافة إلى الشاشة الرئيسية».') : t('Use your browser menu and choose Install app.', 'استخدم قائمة المتصفح واختر «تثبيت التطبيق».') }), buttons: [{ label: t('OK', 'موافق'), primary: true }] });
  }, { icon: 'download' });

  C('present', 'Present from the start', 'عرض من البداية', () => present(0), { icon: 'present', keys: 'F5', enabled: hasDoc });
  C('presentHere', 'Present from this slide', 'عرض من هذه الشريحة', () => present(ed.cur), { icon: 'playFrom', keys: 'Shift+F5', enabled: hasDoc });

  C('undo', 'Undo', 'تراجع', () => { if (typing()) { document.execCommand('undo'); stage.input(); } else ed.undo(); }, { icon: 'undo', keys: MOD + 'Z', enabled: () => hasDoc() && (typing() || ed.canUndo) });
  C('redo', 'Redo', 'إعادة', () => { if (typing()) { document.execCommand('redo'); stage.input(); } else ed.redo(); }, { icon: 'redo', keys: MOD + 'Y', enabled: () => hasDoc() && (typing() || ed.canRedo) });
  C('cut', 'Cut', 'قص', () => { if (typing()) { stage.box && 0; document.execCommand('cut'); } else cutObjects(); }, { icon: 'cut', keys: MOD + 'X', enabled: () => hasDoc() && (typing() || ed.sel.length > 0) });
  C('copy', 'Copy', 'نسخ', () => { if (typing()) document.execCommand('copy'); else copyObjects(); }, { icon: 'copy', keys: MOD + 'C', enabled: () => hasDoc() && (typing() || ed.sel.length > 0) });
  C('paste', 'Paste', 'لصق', async () => {
    if (typing()) { try { const txt = await navigator.clipboard.readText(); document.execCommand('insertText', false, txt); stage.input(); } catch { toast(t('Press ' + MOD + 'V to paste.', 'اضغط ' + MOD + 'V للصق.'), { ms: 2500 }); } return; }
    if (ed.clip) ed.paste(); else toast(t('Press ' + MOD + 'V to paste.', 'اضغط ' + MOD + 'V للصق.'), { ms: 2500 });
  }, { icon: 'paste', keys: MOD + 'V', enabled: hasDoc });
  C('duplicate', 'Duplicate', 'تكرار', () => ed.duplicate(), { icon: 'dup', keys: MOD + 'D', enabled: hasSel });
  C('delete', 'Delete', 'حذف', () => ed.remove(), { icon: 'trash', keys: 'Del', enabled: hasSel });
  C('selectAll', 'Select all', 'تحديد الكل', () => { if (typing()) document.execCommand('selectAll'); else ed.selectAll(); }, { keys: MOD + 'A', enabled: hasDoc });

  C('bold', 'Bold', 'غامق', () => textFmt('b', !fmt.b), { icon: 'bold', keys: MOD + 'B', active: () => fmt.b, enabled: hasSelOrTyping });
  C('italic', 'Italic', 'مائل', () => textFmt('i', !fmt.i), { icon: 'italic', keys: MOD + 'I', active: () => fmt.i, enabled: hasSelOrTyping });
  C('underline', 'Underline', 'تسطير', () => textFmt('u', !fmt.u), { icon: 'underline', keys: MOD + 'U', active: () => fmt.u, enabled: hasSelOrTyping });
  C('strike', 'Strikethrough', 'يتوسطه خط', () => textFmt('s', !fmt.s), { icon: 'strike', active: () => fmt.s, enabled: hasSelOrTyping });
  C('sizeUp', 'Increase font size', 'تكبير الخط', () => stepSize(1), { icon: 'sizeUp', keys: MOD + 'Shift+.', enabled: hasSelOrTyping });
  C('sizeDown', 'Decrease font size', 'تصغير الخط', () => stepSize(-1), { icon: 'sizeDown', keys: MOD + 'Shift+,', enabled: hasSelOrTyping });
  C('clearFormat', 'Clear formatting', 'مسح التنسيق', () => { if (typing()) { stage.exec('removeFormat'); } else if (ed.sel.length) ed.format({ b: false, i: false, u: false, s: false, h: null, a: null }); }, { icon: 'clearFmt', keys: MOD + '\\', enabled: hasSelOrTyping });
  C('alignStart', 'Align to the start', 'محاذاة للبداية', () => paraFmt('al', 'start'), { icon: 'alignLeft', active: () => fmt.al === 'start', enabled: hasSelOrTyping });
  C('alignCenter', 'Center', 'توسيط', () => paraFmt('al', 'center'), { icon: 'alignCenter', keys: MOD + 'E', active: () => fmt.al === 'center', enabled: hasSelOrTyping });
  C('alignEnd', 'Align to the end', 'محاذاة للنهاية', () => paraFmt('al', 'end'), { icon: 'alignRight', active: () => fmt.al === 'end' || fmt.al === 'left' || fmt.al === 'right', enabled: hasSelOrTyping });
  C('alignJustify', 'Justify', 'ضبط', () => paraFmt('al', 'just'), { icon: 'alignJustify', keys: MOD + 'J', active: () => fmt.al === 'just' || fmt.al === 'justify', enabled: hasSelOrTyping });
  C('dirRtl', 'Right-to-left', 'من اليمين لليسار', () => paraFmt('dir', 'rtl'), { icon: 'rtl', active: () => fmt.dir === 'rtl', enabled: hasSelOrTyping });
  C('dirLtr', 'Left-to-right', 'من اليسار لليمين', () => paraFmt('dir', 'ltr'), { icon: 'ltr', active: () => fmt.dir === 'ltr', enabled: hasSelOrTyping });
  C('dirAuto', 'Direction from the text', 'الاتجاه حسب النص', () => paraFmt('dir', null), { enabled: hasSelOrTyping });
  const bulletToggle = kind => () => paraFmt('bu', fmt.bu === kind ? null : kind);
  C('bullets', 'Bulleted list', 'قائمة نقطية', bulletToggle('dot'), { icon: 'bulletList', keys: MOD + 'Shift+L', active: () => fmt.bu === 'dot', enabled: hasSelOrTyping });
  C('numbers', 'Numbered list', 'قائمة مرقمة', bulletToggle('num'), { icon: 'numberList', active: () => fmt.bu === 'num', enabled: hasSelOrTyping });
  C('numbersAr', 'Numbered list (أ، ب، ج)', 'قائمة مرقمة (أ، ب، ج)', bulletToggle('alpha'), { icon: 'arabicList', active: () => fmt.bu === 'alpha', enabled: hasSelOrTyping });
  C('numbersAr2', 'Numbered list (١، ٢، ٣)', 'قائمة مرقمة (١، ٢، ٣)', bulletToggle('anum'), { active: () => fmt.bu === 'anum', enabled: hasSelOrTyping });
  C('dashes', 'Dashed list', 'قائمة بشرطات', bulletToggle('dash'), { active: () => fmt.bu === 'dash', enabled: hasSelOrTyping });
  C('indentMore', 'Increase indent', 'زيادة المسافة البادئة', () => indent(1), { icon: 'indentMore', keys: 'Tab', enabled: hasSelOrTyping });
  C('indentLess', 'Decrease indent', 'تقليل المسافة البادئة', () => indent(-1), { icon: 'indentLess', keys: 'Shift+Tab', enabled: hasSelOrTyping });
  for (const v of [1, 1.15, 1.5, 2]) C('ls-' + v, v === 1 ? 'Single' : String(v), v === 1 ? 'مفرد' : num(v), () => paraFmt('ls', v === 1 ? null : v), { enabled: hasSelOrTyping });
  C('link', 'Link…', 'رابط…', () => linkDialog(), { icon: 'link', keys: MOD + 'K', enabled: hasSelOrTyping, active: () => !!fmt.a });
  C('unlink', 'Remove link', 'إزالة الرابط', () => { if (typing()) stage.setLink(null); else ed.format({ a: null }); }, { enabled: () => hasSelOrTyping() && !!fmt.a });

  C('newSlide', 'New slide', 'شريحة جديدة', () => ed.addSlide(newSlideLayout()), { icon: 'plus', keys: MOD + 'M', enabled: hasDoc });
  C('dupSlide', 'Duplicate slide', 'تكرار الشريحة', () => ed.duplicateSlides(), { icon: 'dup', enabled: hasDoc });
  C('delSlide', 'Delete slide', 'حذف الشريحة', () => ed.deleteSlides(), { icon: 'trash', enabled: () => hasDoc() });
  C('hideSlide', 'Hide slide in the show', 'إخفاء الشريحة في العرض', () => ed.setSlides({ hide: !ed.slide.hide }), { icon: 'hide', active: () => !!(ed.slide && ed.slide.hide), enabled: hasDoc });
  C('slideUp', 'Move slide up', 'نقل الشريحة للأعلى', () => ed.moveSlideBy(-1), { enabled: () => hasDoc() && Math.min(...ed.slides) > 0 });
  C('slideDown', 'Move slide down', 'نقل الشريحة للأسفل', () => ed.moveSlideBy(1), { enabled: () => hasDoc() && Math.max(...ed.slides) < ed.count - 1 });
  C('slideFirst', 'Move slide to the start', 'نقل الشريحة إلى البداية', () => ed.moveSlides(ed.slides, 0), { enabled: () => hasDoc() && Math.min(...ed.slides) > 0 });
  C('slideLast', 'Move slide to the end', 'نقل الشريحة إلى النهاية', () => ed.moveSlides(ed.slides, ed.count), { enabled: () => hasDoc() && Math.max(...ed.slides) < ed.count - 1 });
  C('prevSlide', 'Previous slide', 'الشريحة السابقة', () => ed.goSlide(ed.cur - 1), { keys: 'PageUp', enabled: () => hasDoc() && ed.cur > 0 });
  C('nextSlide', 'Next slide', 'الشريحة التالية', () => ed.goSlide(ed.cur + 1), { keys: 'PageDown', enabled: () => hasDoc() && ed.cur < ed.count - 1 });

  C('textBox', 'Text box', 'مربع نص', () => { const o = ed.insertText(); stage.startEdit(o.id, { at: 'all' }); }, { icon: 'textBox', keys: MOD + 'Alt+T', enabled: hasDoc });
  C('shapeMenu', 'Shape', 'شكل', a => shapePicker(a), { icon: 'shapes', enabled: hasDoc });
  C('line', 'Line', 'خط', () => ed.insertLine('line'), { icon: 'line', enabled: hasDoc });
  C('arrow', 'Arrow', 'سهم', () => ed.insertLine('arrow'), { icon: 'arrow', enabled: hasDoc });
  C('table', 'Table…', 'جدول…', a => tablePicker(a), { icon: 'table', enabled: hasDoc });
  C('chart', 'Chart…', 'مخطط…', () => { stage.endEdit(); chartDialog(ed); }, { icon: 'chart', enabled: hasDoc });
  C('picture', 'Picture…', 'صورة…', () => pickPicture(), { icon: 'image', enabled: hasDoc });
  C('editText', 'Edit text', 'تحرير النص', () => { const o = ed.selected[0]; if (o) stage.startEdit(o.id, { at: 'end' }); }, { keys: 'Enter', enabled: () => hasDoc() && ed.selected.length === 1 && ['text', 'shape', 'table'].includes(ed.selected[0].k) });
  C('editChart', 'Edit chart…', 'تحرير المخطط…', () => { const o = ed.selected[0]; if (o?.k === 'chart') chartDialog(ed, o); }, { icon: 'chart', enabled: () => hasDoc() && ed.selected.length === 1 && ed.selected[0].k === 'chart' && !ed.selected[0].lock });

  for (const [id, en, ar, how, ic] of [['front', 'Bring to front', 'إحضار إلى الأمام', 'front', 'front'], ['forward', 'Bring forward', 'تقديم', 'forward', 'forward'], ['backward', 'Send backward', 'تأخير', 'backward', 'backward'], ['back', 'Send to back', 'إرسال إلى الخلف', 'back', 'back']]) C(id, en, ar, () => ed.order(how), { icon: ic, enabled: hasSel });
  for (const [k, en, ar, ic] of [['left', 'Align left edges', 'محاذاة الحافة اليسرى', 'alignL'], ['center', 'Align centres', 'توسيط أفقي', 'alignC'], ['right', 'Align right edges', 'محاذاة الحافة اليمنى', 'alignR'], ['top', 'Align tops', 'محاذاة الأعلى', 'alignT'], ['middle', 'Align middles', 'توسيط رأسي', 'alignM'], ['bottom', 'Align bottoms', 'محاذاة الأسفل', 'alignB']]) C('align-' + k, en, ar, () => ed.align(k), { icon: ic, enabled: hasSel });
  C('distH', 'Distribute horizontally', 'توزيع أفقي', () => ed.distribute('h'), { icon: 'distH', enabled: () => hasDoc() && ed.sel.length > 2 });
  C('distV', 'Distribute vertically', 'توزيع رأسي', () => ed.distribute('v'), { icon: 'distV', enabled: () => hasDoc() && ed.sel.length > 2 });
  C('lock', 'Lock position and size', 'قفل الموضع والحجم', () => { const on = ed.selected.every(o => o.lock); ed.patch(ed.sel, x => { if (on) delete x.lock; else x.lock = true; }); }, { icon: 'lockObj', enabled: hasSel, active: () => hasSel() && ed.selected.every(o => o.lock) });
  C('rotate90', 'Rotate 90°', 'تدوير 90°', () => ed.patch(ed.sel, x => { x.rot = (((x.rot || 0) + 90) % 360); }), { icon: 'rotateR', enabled: hasSel });
  C('flipH', 'Flip horizontally', 'قلب أفقي', () => ed.patch(ed.sel, x => { if (x.k === 'image' || x.k === 'line') x.fx = !x.fx; }), { icon: 'flipH', enabled: () => hasSel() && ed.selected.some(o => o.k === 'image' || o.k === 'line') });
  C('flipV', 'Flip vertically', 'قلب رأسي', () => ed.patch(ed.sel, x => { if (x.k === 'image' || x.k === 'line') x.fy = !x.fy; }), { icon: 'flipV', enabled: () => hasSel() && ed.selected.some(o => o.k === 'image' || o.k === 'line') });
  C('fillColor', 'Fill colour', 'لون التعبئة', a => colorPop(a, ed.deck, { current: (ed.selected.find(o => o.k === 'text' || o.k === 'shape') || {}).fill, none: true, noneLabel: t('No fill', 'بلا تعبئة'), onPick: c => ed.patch(ed.selected.filter(o => o.k === 'text' || o.k === 'shape').map(o => o.id), x => { x.fill = c; delete x.gradient; delete x.fa; }) }), { icon: 'fillBucket', enabled: () => hasSel() && ed.selected.some(o => o.k === 'text' || o.k === 'shape') });
  C('lineColor', 'Outline colour', 'لون الحد', a => colorPop(a, ed.deck, { current: (ed.selected[0] && ed.selected[0].ln || {}).c, none: true, noneLabel: t('No outline', 'بلا حد'), onPick: c => ed.patch(ed.selected.filter(o => !['table', 'chart'].includes(o.k)).map(o => o.id), x => { x.ln = c ? { c, w: (x.ln && x.ln.w) || (x.k === 'line' ? 3 : 2), d: (x.ln && x.ln.d) || 'solid' } : (x.k === 'line' ? x.ln : null); }) }), { icon: 'border', enabled: () => hasSel() && ed.selected.some(o => !['table', 'chart'].includes(o.k)) });

  C('zoomIn', 'Zoom in', 'تكبير', () => stage.setZoom(stage.zoom * 1.2), { icon: 'plus', keys: MOD + '+', enabled: inEditor });
  C('zoomOut', 'Zoom out', 'تصغير', () => stage.setZoom(stage.zoom / 1.2), { icon: 'minus', keys: MOD + '−', enabled: inEditor });
  C('zoom100', 'Actual size', 'الحجم الفعلي', () => stage.setZoom(1), { keys: MOD + '0', enabled: inEditor });
  C('zoomFit', 'Fit to window', 'ملاءمة النافذة', () => stage.fitNow(), { icon: 'fitW', enabled: inEditor });
  C('toggleFilm', 'Slide panel', 'لوحة الشرائح', () => togglePane('film'), { icon: 'slides', active: () => dom.work.classList.contains('show-film') });
  C('toggleInsp', 'Format panel', 'لوحة التنسيق', () => togglePane('insp'), { icon: 'sliders', active: () => dom.work.classList.contains('show-insp') });
  C('toggleNotes', 'Speaker notes', 'ملاحظات المتحدث', () => toggleNotes(), { icon: 'notes', active: () => !dom.notesPane.hidden });
  C('stats', 'Word count…', 'عدد الكلمات…', () => statsDialog(), { icon: 'hash', enabled: hasDoc });
  C('shortcuts', 'Keyboard shortcuts', 'اختصارات لوحة المفاتيح', () => shortcutsDialog(), { icon: 'keys', keys: MOD + '/' });
  C('about', 'About Minbar', 'عن منبر', () => dialog({ icon: 'present', title: t('About Minbar', 'عن منبر'), body: el('div', { class: 'consent' }, el('p', { text: t('Minbar (منبر) makes presentations in Arabic and English. It opens and saves PowerPoint files. Everything stays on your device.', 'منبر يصنع عروضاً تقديمية بالعربية والإنجليزية. يفتح ملفات PowerPoint ويحفظها. كل شيء يبقى على جهازك.') }), el('p', { class: 'consent-note', text: t('Charts, SmartArt, animations and video are not supported.', 'المخططات وSmartArt والحركات والفيديو غير مدعومة.') })), buttons: [{ label: t('OK', 'موافق'), primary: true }] }), { icon: 'info' });
}
function hasSelOrTyping() { return hasDoc() && (typing() || ed.sel.length > 0); }
const newSlideLayout = () => { const cur = ed.slide && ed.slide.layout; return cur === 'title' || cur === 'section' ? 'titleContent' : (cur && cur !== 'blank' ? cur : 'titleContent'); };

// ---------------------------------------------------------------------------------------------------------------------------------------------
// Objects and the clipboard
function copyObjects() {
  const clip = ed.copy(); if (!clip) return false;
  const text = clip.objs.map(o => (o.k === 'table' ? o.rows.map(r => r.map(c => c.p.map(M.paraText).join(' ')).join('\t')).join('\n') : M.textOf(o.tx))).filter(Boolean).join('\n');
  try { navigator.clipboard && navigator.clipboard.writeText && navigator.clipboard.writeText(text).catch(() => {}); } catch { /* clipboard unavailable */ }
  return true;
}
function cutObjects() { if (copyObjects()) ed.remove(); }
document.addEventListener('paste', async e => {
  if (!hasDoc() || typing() || e.target.closest('input, textarea, select')) return;
  const files = [...(e.clipboardData && e.clipboardData.files || [])].filter(f => /^image\//.test(f.type));
  if (files.length) { e.preventDefault(); for (const f of files) await insertPicture(f); return; }
  const text = e.clipboardData && e.clipboardData.getData('text/plain');
  if (ed.clip && (!text || text === ed.clipText)) { e.preventDefault(); ed.paste(); return; }
  if (ed.clip && !text) return;
  if (text && text.trim()) {
    e.preventDefault();
    const o = ed.insertText();
    ed.patch([o.id], x => { x.tx.p = text.replace(/\r\n?/g, '\n').split('\n').slice(0, 200).map(l => M.para(l)); x.h = Math.min(ed.deck.size[1] - 40, 24 + text.split('\n').length * 40); });
  }
});
document.addEventListener('copy', e => { if (!hasDoc() || typing() || e.target.closest('input, textarea, select') || getSelection().toString()) return; if (ed.sel.length) { e.preventDefault(); if (copyObjects()) e.clipboardData.setData('text/plain', M.textOf((ed.clip.objs.find(o => o.tx) || {}).tx)); ed.clipText = e.clipboardData.getData('text/plain'); } });
document.addEventListener('cut', e => { if (!hasDoc() || typing() || e.target.closest('input, textarea, select') || getSelection().toString()) return; if (ed.sel.length) { e.preventDefault(); copyObjects(); ed.clipText = M.textOf((ed.clip.objs.find(o => o.tx) || {}).tx); e.clipboardData.setData('text/plain', ed.clipText); ed.remove(); } });

async function insertPicture(file, at) {
  try { await ed.insertImage(file, at); }
  catch (e) { toast(e && e.message === 'size' ? t('This picture is too large.', 'هذه الصورة كبيرة جداً.') : t('Could not add this picture. Use a PNG, JPEG, GIF, WebP or SVG file.', 'تعذّرت إضافة الصورة. استخدم ملف PNG أو JPEG أو GIF أو WebP أو SVG.'), { kind: 'bad', ms: 5000 }); }
}
function pickPicture(replace) {
  const inp = document.createElement('input');
  inp.type = 'file'; inp.accept = 'image/png,image/jpeg,image/gif,image/webp,image/svg+xml,image/bmp,image/avif'; inp.multiple = !replace;
  inp.addEventListener('change', async () => {
    const files = [...inp.files]; if (!files.length) return;
    if (replace) { try { await ed.replaceImage(replace, files[0]); } catch { toast(t('Could not use this picture.', 'تعذّر استخدام هذه الصورة.'), { kind: 'bad' }); } return; }
    for (const f of files) await insertPicture(f);
  });
  inp.click();
}
function linkDialog() {
  const input = el('input', { class: 'input', type: 'text', dir: 'ltr', placeholder: 'https://', value: fmt.a || '', 'aria-label': t('Address', 'العنوان') });
  const saved = typing() ? (() => { const s = getSelection(); return s.rangeCount ? s.getRangeAt(0).cloneRange() : null; })() : null;
  dialog({ icon: 'link', title: t('Link', 'رابط'), body: input, buttons: [
    { label: t('Cancel', 'إلغاء') },
    { label: t('Remove link', 'إزالة الرابط'), run() { if (typing()) { restore(saved); stage.setLink(null); } else ed.format({ a: null }); } },
    { label: t('Apply', 'تطبيق'), primary: true, run() {
      const url = safeUrl(input.value);
      if (!url) { input.focus(); toast(t('Use an address that starts with http, https, mailto or tel.', 'استخدم عنواناً يبدأ بـ http أو https أو mailto أو tel.'), { kind: 'bad' }); return false; }
      if (typing()) { restore(saved); stage.setLink(url); } else ed.format({ a: url });
    } },
  ] });
  function restore(r) { if (!r) return; stage.edit && stage.edit.box.focus({ preventScroll: true }); const s = getSelection(); s.removeAllRanges(); s.addRange(r); }
}

// ---------------------------------------------------------------------------------------------------------------------------------------------
// Small pickers and dialogs
function shapePicker(anchor) {
  const grid = el('div', { class: 'shape-grid', role: 'menu', 'aria-label': t('Shapes', 'الأشكال') });
  for (const k of M.SHAPE_ORDER) {
    const d = M.shapePath(k, 28, 28, M.SHAPES[k].adj);
    const b = el('button', { class: 'bm-btn', type: 'button', role: 'menuitem', 'aria-label': isAr() ? M.SHAPES[k].ar : M.SHAPES[k].en, title: isAr() ? M.SHAPES[k].ar : M.SHAPES[k].en, onclick: () => { closePops(); ed.insertShape(k); }, html: `<svg viewBox="-2 -2 32 32" width="26" height="26" aria-hidden="true"><path d="${d}" fill="currentColor" fill-opacity=".18" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round"/></svg>` });
    grid.append(b);
  }
  popover(anchor, el('div', { class: 'bmenu' }, grid), { class: 'bm-pop' });
}
function tablePicker(anchor) {
  const R = 6, Cn = 8;
  const label = el('div', { class: 'tp-label', 'aria-live': 'polite', text: t('Choose a size', 'اختر الحجم') });
  const grid = el('div', { class: 'grid-pick', style: { gridTemplateColumns: `repeat(${Cn}, 1fr)`, width: Cn * 26 + 'px' }, role: 'grid', 'aria-label': t('Table size', 'حجم الجدول') });
  const cells = [];
  const mark = (r, c) => { cells.forEach(([b, rr, cc]) => b.classList.toggle('on', rr <= r && cc <= c)); label.textContent = r < 0 ? t('Choose a size', 'اختر الحجم') : t(`${r + 1} × ${c + 1}`, `${num(r + 1)} × ${num(c + 1)}`); };
  for (let r = 0; r < R; r++) for (let c = 0; c < Cn; c++) {
    const b = el('button', { type: 'button', role: 'gridcell', 'aria-label': t(`${r + 1} rows, ${c + 1} columns`, `${num(r + 1)} صفوف، ${num(c + 1)} أعمدة`), onmouseenter: () => mark(r, c), onfocus: () => mark(r, c), onclick: () => { closePops(); ed.insertTable(r + 1, c + 1); } });
    cells.push([b, r, c]); grid.append(b);
  }
  grid.addEventListener('keydown', e => { const i = cells.findIndex(x => x[0] === document.activeElement); if (i < 0) return; const d = { ArrowRight: isAr() ? -1 : 1, ArrowLeft: isAr() ? 1 : -1, ArrowDown: Cn, ArrowUp: -Cn }[e.key]; if (d) { e.preventDefault(); const n = cells[clamp(i + d, 0, cells.length - 1)]; n[0].focus(); } });
  const pop = popover(anchor, el('div', { class: 'bmenu' }, grid, label), { class: 'bm-pop' });
  setTimeout(() => cells[0][0].focus({ preventScroll: true }), 0);
  return pop;
}
function docInfo() {
  const m = app.meta; if (!m) return;
  const fmtDate = ts => (ts ? new Intl.DateTimeFormat(isAr() ? 'ar-SA-u-ca-gregory-nu-arab' : 'en-GB', { dateStyle: 'medium', timeStyle: 'short' }).format(ts) : t('Not available', 'غير متاح'));
  const rows = [
    [t('Name', 'الاسم'), m.name || untitled()], [t('Slides', 'الشرائح'), num(ed.count)], [t('Words', 'الكلمات'), num(M.words(ed.deck))],
    [t('Size', 'الحجم'), `${num(Math.round(ed.deck.size[0] / 72 * 100) / 100)} × ${num(Math.round(ed.deck.size[1] / 72 * 100) / 100)} ${t('in', 'بوصة')}`],
    [t('Direction', 'الاتجاه'), ed.deck.dir === 'rtl' ? t('Right to left', 'يمين إلى يسار') : t('Left to right', 'يسار إلى يمين')],
    [t('Created here', 'أُنشئ هنا'), fmtDate(m.created)], [t('Last edited here', 'آخر تعديل هنا'), fmtDate(m.edited)], [t('Last saved on this device', 'آخر حفظ على هذا الجهاز'), fmtDate(m.updated)],
  ];
  if (m.source) rows.push([t('Opened from', 'فُتح من'), m.source.name], [t('Original format', 'الصيغة الأصلية'), m.source.format || '—'], [t('Original size', 'الحجم الأصلي'), m.source.size ? num(Math.round(m.source.size / 1024)) + ' KB' : '—'], [t('Original modified', 'تعديل الملف الأصلي'), fmtDate(m.source.modified)]);
  dialog({ icon: 'info', title: t('Presentation details', 'تفاصيل العرض'), body: el('table', { class: 'info' }, ...rows.map(([k, v]) => el('tr', {}, el('th', { text: k }), el('td', { dir: 'auto', text: String(v) })))), buttons: [{ label: t('OK', 'موافق'), primary: true }] });
}
function statsDialog() {
  const d = ed.deck, w = M.words(d);
  const chars = d.slides.reduce((n, s) => n + s.objs.reduce((m, o) => m + (o.tx ? M.textOf(o.tx).replace(/\s/g, '').length : 0), 0), 0);
  dialog({ icon: 'hash', title: t('Word count', 'عدد الكلمات'), body: el('table', { class: 'info' }, el('tr', {}, el('th', { text: t('Slides', 'الشرائح') }), el('td', { text: num(d.slides.length) })), el('tr', {}, el('th', { text: t('Words', 'الكلمات') }), el('td', { text: num(w) })), el('tr', {}, el('th', { text: t('Characters (no spaces)', 'الأحرف (بلا مسافات)') }), el('td', { text: num(chars) })), el('tr', {}, el('th', { text: t('Notes', 'الملاحظات') }), el('td', { text: num(d.slides.filter(s => s.notes).length) + ' / ' + num(d.slides.length) }))), buttons: [{ label: t('OK', 'موافق'), primary: true }] });
}
function shortcutsDialog() {
  const k = (keys, en, ar) => el('div', { class: 'key-row' }, el('span', { text: t(en, ar) }), el('span', { class: 'kbd', text: keys }));
  const rtl = ed.deck.dir === 'rtl';
  dialog({ icon: 'keys', title: t('Keyboard shortcuts', 'اختصارات لوحة المفاتيح'), wide: true, body: el('div', { class: 'keys-grid' },
    el('div', {}, el('h3', { text: t('Editing', 'التحرير') }), k(MOD + 'Z / ' + MOD + 'Y', 'Undo / redo', 'تراجع / إعادة'), k(MOD + 'C / X / V', 'Copy / cut / paste', 'نسخ / قص / لصق'), k(MOD + 'D', 'Duplicate', 'تكرار'), k('Del', 'Delete', 'حذف'), k('Enter / F2', 'Edit text', 'تحرير النص'), k('Esc', 'Leave the text / deselect', 'مغادرة النص / إلغاء التحديد'), k('Tab', 'Next object', 'العنصر التالي'), k('← ↑ → ↓', 'Nudge (Shift: ×10)', 'تحريك (Shift: ×10)'), k('Shift + drag', 'Keep proportions or a straight line', 'حفظ النسب أو خط مستقيم'), k('Alt + drag', 'Move without snapping', 'تحريك بلا التقاط'), k(MOD + 'M', 'New slide', 'شريحة جديدة')),
    el('div', {}, el('h3', { text: t('Text', 'النص') }), k(MOD + 'B / I / U', 'Bold / italic / underline', 'غامق / مائل / تسطير'), k(MOD + 'K', 'Link', 'رابط'), k(MOD + 'E / J', 'Centre / justify', 'توسيط / ضبط'), k(MOD + 'Shift+L', 'Bulleted list', 'قائمة نقطية'), k(MOD + 'Shift+. / ,', 'Larger / smaller text', 'نص أكبر / أصغر'), k('Tab / Shift+Tab', 'Indent in a list or move between cells', 'إزاحة في قائمة أو التنقل بين الخلايا'),
      el('h3', { text: t('Present', 'العرض') }), k('F5 / Shift+F5', 'From the start / from this slide', 'من البداية / من هذه الشريحة'), k(rtl ? '←' : '→', 'Next slide', 'الشريحة التالية'), k(rtl ? '→' : '←', 'Previous slide', 'الشريحة السابقة'), k('Space / Enter', 'Next slide', 'الشريحة التالية'), k('B / W', 'Black / white screen', 'شاشة سوداء / بيضاء'), k('L / P / E', 'Laser / pen / erase ink', 'ليزر / قلم / مسح الحبر'), k('N', 'Speaker notes', 'ملاحظات المتحدث'), k('3 Enter', 'Go to slide 3', 'انتقل إلى الشريحة 3'), k('Esc', 'End the show', 'إنهاء العرض'))), buttons: [{ label: t('OK', 'موافق'), primary: true }] });
}

// ---------------------------------------------------------------------------------------------------------------------------------------------
// Tables
function cellAt(ctx) {
  const td = ctx && ctx.td; if (!td) return null;
  const o = ed.obj(td.closest('.ob').dataset.id); if (!o || o.k !== 'table') return null;
  return { o, r: +td.dataset.r, c: +td.dataset.c };
}
const hasSpans = o => o.rows.some(r => r.some(c => c.merged || c.cs > 1 || c.rs > 1));
function tableOp(info, op) {
  const { o, r, c } = info;
  const blank = () => ({ p: [{ r: [] }], fill: null, cs: 1, rs: 1 });
  const structural = ['rowAbove', 'rowBelow', 'colBefore', 'colAfter', 'delRow', 'delCol'].includes(op);
  if (structural && hasSpans(o)) return toast(t('Split the merged cells first.', 'افصل الخلايا المدمجة أولاً.'), { kind: 'bad' });
  ed.patch([o.id], x => {
    const cols = x.rows[0].length;
    if (op === 'rowAbove' || op === 'rowBelow') { const at = op === 'rowAbove' ? r : r + 1; x.rows.splice(at, 0, Array.from({ length: cols }, blank)); x.rh.splice(at, 0, x.rh[r]); }
    else if (op === 'colBefore' || op === 'colAfter') { const at = op === 'colBefore' ? c : c + 1; x.rows.forEach(row => row.splice(at, 0, blank())); x.cw.splice(at, 0, x.cw[c]); }
    else if (op === 'delRow') { if (x.rows.length > 1) { x.rows.splice(r, 1); x.rh.splice(r, 1); } }
    else if (op === 'delCol') { if (cols > 1) { x.rows.forEach(row => row.splice(c, 1)); x.cw.splice(c, 1); } }
    else if (op === 'mergeRight') { const a = x.rows[r][c], b = x.rows[r][c + a.cs]; if (b && !b.merged && b.rs === 1 && a.rs === 1) { a.p = [...a.p.filter(p => p.r.length), ...b.p.filter(p => p.r.length)]; if (!a.p.length) a.p = [{ r: [] }]; a.cs += b.cs; b.merged = true; } }
    else if (op === 'mergeDown') { const a = x.rows[r][c], row = x.rows[r + a.rs], b = row && row[c]; if (b && !b.merged && b.cs === 1 && a.cs === 1) { a.p = [...a.p.filter(p => p.r.length), ...b.p.filter(p => p.r.length)]; if (!a.p.length) a.p = [{ r: [] }]; a.rs += b.rs; b.merged = true; } }
    else if (op === 'split') { const a = x.rows[r][c]; a.cs = 1; a.rs = 1; }
    else if (op === 'shade') { /* handled by caller */ }
    M.repairTable(x);
  });
}

// ---------------------------------------------------------------------------------------------------------------------------------------------
// Right-click menus. Shift + right-click keeps the browser's own menu (spelling suggestions).
const item = (id, extra = {}) => { const c = cmds.get(id); return { label: cmdLabel(c), icon: c.icon, keys: c.keys, disabled: c.enabled ? !c.enabled() : false, run: () => c.run(), ...extra }; };
const sub = (label, items, extra = {}) => ({ label, submenu: items, ...extra });
const subI = (name, label, items) => sub(label, items, { icon: name });
function layoutMenu() { return M.LAYOUT_ORDER.map(k => ({ label: isAr() ? M.LAYOUTS[k].ar : M.LAYOUTS[k].en, checked: ed.slide.layout === k, run: () => ed.setLayout(k) })); }
function transitionMenu() { return Object.keys(M.TRANSITIONS).map(k => ({ label: isAr() ? M.TRANSITIONS[k][1] : M.TRANSITIONS[k][0], checked: (ed.slide.trans || ed.deck.trans) === k, run: () => ed.setSlides({ trans: k }) })); }
function orderMenu() { return [item('front'), item('forward'), item('backward'), item('back')]; }
function alignMenu() { return [...['left', 'center', 'right', 'top', 'middle', 'bottom'].map(k => item('align-' + k)), { sep: true }, item('distH'), item('distV')]; }
function contextItems(ctx) {
  const o = ctx.id ? ed.obj(ctx.id) : null;
  if (ctx.text) return [item('cut'), item('copy'), item('paste'), { sep: true }, item('selectAll'), { sep: true }, item('link'), item('bold'), item('italic'), item('underline'), { sep: true }, item('clearFormat')];
  if (!o) return [item('paste'), item('newSlide'), { sep: true }, sub(t('Layout', 'التخطيط'), layoutMenu(), { icon: 'layout' }), sub(t('Transition', 'الانتقال'), transitionMenu(), { icon: 'transition' }), item('hideSlide'), { sep: true }, item('selectAll'), item('presentHere')];
  const items = [];
  if (o.k === 'text' || o.k === 'shape' || o.k === 'table') items.push({ label: t('Edit text', 'تحرير النص'), icon: 'textBox', run: () => { const cell = cellAt(ctx); stage.startEdit(o.id, cell ? { r: cell.r, c: cell.c, at: 'end' } : { at: 'end' }); }, disabled: o.lock || o.ph === 'pic' }, { sep: true });
  items.push(item('cut'), item('copy'), item('paste'), item('duplicate'), item('delete'), { sep: true });
  if (o.k === 'image') items.push({ label: t('Replace picture…', 'استبدال الصورة…'), icon: 'image', run: () => pickPicture(o) }, { label: t('Fill the frame', 'ملء الإطار'), icon: 'crop', run: () => ed.fitImage(o, 'fill') }, { label: t('Fit inside the frame', 'احتواء داخل الإطار'), icon: 'fitW', run: () => ed.fitImage(o, 'fit') }, { label: t('Description (alt text)…', 'الوصف (نص بديل)…'), icon: 'note', run: () => altDialog(o) }, { sep: true });
  if (o.k === 'chart') items.push({ label: t('Edit chart…', 'تحرير المخطط…'), icon: 'chart', run: () => chartDialog(ed, o), disabled: o.lock }, { sep: true });
  if (o.ph === 'pic') items.push({ label: t('Add a picture…', 'إضافة صورة…'), icon: 'image', run: () => pickPicture() }, { sep: true });
  const cell = o.k === 'table' ? cellAt(ctx) : null;
  if (cell) {
    const a = cell.o.rows[cell.r][cell.c];
    items.push(subI('cells', t('Table', 'الجدول'), [
      { label: t('Insert row above', 'إدراج صف أعلى'), icon: 'insertRow', run: () => tableOp(cell, 'rowAbove') }, { label: t('Insert row below', 'إدراج صف أسفل'), icon: 'insertRow', run: () => tableOp(cell, 'rowBelow') },
      { label: t('Insert column before', 'إدراج عمود قبل'), icon: 'insertCol', run: () => tableOp(cell, 'colBefore') }, { label: t('Insert column after', 'إدراج عمود بعد'), icon: 'insertCol', run: () => tableOp(cell, 'colAfter') }, { sep: true },
      { label: t('Delete row', 'حذف الصف'), icon: 'trash', run: () => tableOp(cell, 'delRow'), disabled: cell.o.rows.length < 2 }, { label: t('Delete column', 'حذف العمود'), icon: 'trash', run: () => tableOp(cell, 'delCol'), disabled: cell.o.rows[0].length < 2 }, { sep: true },
      { label: t('Merge with the next cell', 'دمج مع الخلية التالية'), icon: 'merge', run: () => tableOp(cell, 'mergeRight') }, { label: t('Merge with the cell below', 'دمج مع الخلية أسفل'), icon: 'merge', run: () => tableOp(cell, 'mergeDown') }, { label: t('Split cell', 'فصل الخلية'), icon: 'unmerge', run: () => tableOp(cell, 'split'), disabled: !(a.cs > 1 || a.rs > 1) },
      { sep: true }, { label: t('Cell shading…', 'تظليل الخلية…'), icon: 'fill', run: () => { const td = ctx.td; colorPop(td, ed.deck, { current: a.fill, none: true, noneLabel: t('No shading', 'بلا تظليل'), onPick: c => ed.patch([cell.o.id], x => { const target = x.rows[cell.r][cell.c]; target.fill = c; if (c) delete target.noFill; else target.noFill = true; }) }); } },
    ]), { sep: true });
  }
  items.push(subI('front', t('Order', 'الترتيب'), orderMenu()), subI('alignL', t('Align', 'محاذاة'), alignMenu()), item('lock', { checked: undefined }));
  if (o.k === 'image' || o.k === 'line') items.push(item('flipH'));
  items.push({ sep: true }, item('rotate90'));
  return items;
}
function altDialog(o) {
  const ta = el('textarea', { class: 'input', rows: 3, maxlength: 500, dir: 'auto', value: o.alt || '', 'aria-label': t('Description for screen readers', 'وصف لقارئات الشاشة') });
  ta.value = o.alt || '';
  dialog({ icon: 'note', title: t('Description', 'الوصف'), body: el('div', { class: 'stack' }, el('p', { class: 'mini-note', text: t('Describe this picture for people who cannot see it.', 'صف هذه الصورة لمن لا يستطيعون رؤيتها.') }), ta), buttons: [{ label: t('Cancel', 'إلغاء') }, { label: t('Save', 'حفظ'), primary: true, run() { ed.patch([o.id], x => { if (ta.value.trim()) x.alt = ta.value.trim(); else delete x.alt; }); } }] });
}
ed.on('context', ({ e, id, text }) => {
  if (text && e.shiftKey) return; // the browser's own menu, for spelling
  const td = e.target.closest && e.target.closest('td');
  const ctx = { id, text, td };
  if (text) e.preventDefault();
  closePops();
  showMenu({ x: e.clientX, y: e.clientY }, contextItems(ctx), { focus: true, iconSpace: true });
});
film.onMenu = (e, i) => {
  e.preventDefault && e.preventDefault();
  closePops();
  const more = i >= 0 ? [item('newSlide'), item('dupSlide'), item('delSlide'), item('hideSlide'), { sep: true }, sub(t('Layout', 'التخطيط'), layoutMenu(), { icon: 'layout' }), sub(t('Transition', 'الانتقال'), transitionMenu(), { icon: 'transition' }), { sep: true }, item('slideUp'), item('slideDown'), item('slideFirst'), item('slideLast'), { sep: true }, item('presentHere')] : [item('newSlide'), item('paste')];
  showMenu({ x: e.clientX, y: e.clientY }, more, { focus: true, iconSpace: true });
};
ed.on('focusstage', () => dom.canvas.focus({ preventScroll: true }));
ed.on('pickpicture', () => { /* a click on an empty picture frame selects it; the action bar offers the picture */ });
ed.on('dblimage', o => pickPicture(o));
ed.on('dblchart', o => chartDialog(ed, o));

// ---------------------------------------------------------------------------------------------------------------------------------------------
// The little bar above the selection
const objBar = el('div', { class: 'obj-bar', role: 'toolbar', 'aria-label': t('Selected object', 'العنصر المحدد'), hidden: true });
stage.bar = objBar;
function buildObjBar() {
  objBar.replaceChildren();
  objBar.setAttribute('aria-label', t('Selected object', 'العنصر المحدد'));
  const b = (id, label, ic, fn) => { const x = el('button', { class: 'tb', type: 'button', 'aria-label': label, onclick: fn || (() => go(id)), html: icon(ic) }); bindTip(x, label); return x; };
  objBar.append(
    b('edit', t('Edit text', 'تحرير النص'), 'textBox', () => go('editText')), b('fill', t('Fill colour', 'لون التعبئة'), 'fillBucket', e => go('fillColor', e.currentTarget)), b('line', t('Outline colour', 'لون الحد'), 'border', e => go('lineColor', e.currentTarget)),
    b('dup', t('Duplicate', 'تكرار'), 'dup', () => go('duplicate')), b('del', t('Delete', 'حذف'), 'trash', () => go('delete')), b('more', t('More', 'المزيد'), 'more', e => { const r = e.currentTarget.getBoundingClientRect(); showMenu(e.currentTarget, contextItems({ id: ed.sel[0] }), { focus: true, iconSpace: true }); void r; }),
    b('editChart', t('Edit chart…', 'تحرير المخطط…'), 'chart', () => go('editChart')));
  objBar.addEventListener('pointerdown', e => e.stopPropagation());
}
function syncObjBar() {
  const o = ed.selected[0];
  const canText = o && (o.k === 'text' || o.k === 'shape' || o.k === 'table') && o.ph !== 'pic';
  objBar.querySelector('[aria-label]'); // keep first
  const btns = [...objBar.children];
  if (btns[0]) btns[0].hidden = !canText; if (btns[1]) btns[1].hidden = !(o && (o.k === 'text' || o.k === 'shape')); if (btns[2]) btns[2].hidden = !(o && !['table', 'chart'].includes(o.k));
  if (btns[6]) btns[6].hidden = !(o?.k === 'chart' && ed.sel.length === 1 && !o.lock);
  stage.schedule();
}
ed.on('selection', syncObjBar);

// ---------------------------------------------------------------------------------------------------------------------------------------------
// Top bar, menus, toolbar, status
const it = item;
function buildTop() {
  const top = dom.top; top.replaceChildren();
  const brand = el('a', { class: 'brandline', href: '../', 'aria-label': t('Warraq home', 'الصفحة الرئيسية لوَرَّاق'), title: t('Warraq', 'وَرَّاق') }, el('span', { class: 'mark', html: warraqMark(30) }), el('span', { class: 'wm', text: t('Warraq', 'وَرَّاق') }));
  const toolLabel = el('button', { class: 'tool-label', disabled: dom.app.dataset.view === 'home', type: 'button', onclick: () => ui.goHome(), title: t('All presentations', 'كل العروض') }, el('b', { lang: 'ar', text: 'منبر' }), el('span', { text: 'Minbar' }));
  docNameInput = el('input', { class: 'doc-name', id: 'docName', type: 'text', spellcheck: 'false', placeholder: untitled(), 'aria-label': t('Presentation name', 'اسم العرض'), dir: 'auto', value: app.meta ? app.meta.name : '', maxlength: 120 });
  docNameInput.addEventListener('input', () => { app.setName(docNameInput.value); setTitle(); });
  docNameInput.addEventListener('keydown', e => { if (e.key === 'Enter' || e.key === 'Escape') { e.preventDefault(); docNameInput.blur(); dom.canvas.focus({ preventScroll: true }); } });
  docNameInput.addEventListener('blur', setTitle);
  saveStateEl = el('span', { class: 'save-state', role: 'status', 'aria-live': 'polite' });
  const themeBtn = el('button', { class: 'btn icon quiet theme-btn', type: 'button', 'aria-label': t('Light or dark', 'فاتح أو داكن'), onclick: toggleTheme, html: icon(getTheme() === 'dark' ? 'sun' : 'moon') });
  const langBtn = el('button', { class: 'btn quiet lang-btn', type: 'button', lang: isAr() ? 'en' : 'ar', onclick: toggleLang, text: isAr() ? 'English' : 'العربية' });
  const dl = el('div', { class: 'split' },
    el('button', { class: 'btn', type: 'button', onclick: () => go('downloadPptx') }, el('span', { html: icon('download', '', 18) }), el('span', { class: 'dl-label', text: t('Download', 'تنزيل') })),
    el('button', { class: 'btn split-caret', type: 'button', 'aria-label': t('More download options', 'خيارات تنزيل أخرى'), 'aria-haspopup': 'menu', onclick: e => showMenu(e.currentTarget, [it('downloadPptx'), it('downloadOutline'), { sep: true }, it('print')], { align: 'end' }), html: icon('down', '', 14) }));
  const presentBtn = el('button', { class: 'btn primary present-btn', type: 'button', onclick: () => go('present'), 'aria-label': t('Present', 'عرض') }, el('span', { html: icon('present', '', 18) }), el('span', { class: 'dl-label', text: t('Present', 'عرض') }));
  bindTip(presentBtn, t('Present from the start', 'عرض من البداية'), 'F5');
  const presentCaret = el('button', { class: 'btn primary split-caret present-caret', type: 'button', 'aria-label': t('Presenting options', 'خيارات العرض'), 'aria-haspopup': 'menu', onclick: e => showMenu(e.currentTarget, [it('present'), it('presentHere')], { align: 'end' }), html: icon('down', '', 14) });
  brand.addEventListener('click', async e => {
    if (dom.app.dataset.view !== 'editor' || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
    e.preventDefault();
    if (await app.prepareSwitch()) location.assign(brand.href);
  });
  const search = el('button', { class: 'btn quiet icon cmd-btn', type: 'button', 'aria-label': cmdLabel(cmds.get('palette')),
    onclick: () => go('palette'), html: icon('search') });
  bindTip(search, cmdLabel(cmds.get('palette')), MOD + 'Shift+P');
  const more = el('button', { class: 'btn icon quiet compact-menu', type: 'button', 'aria-label': t('More options', 'خيارات إضافية'), 'aria-haspopup': 'menu', html: icon('more'),
    onclick: e => showMenu(e.currentTarget, [it('palette'), it('downloadPptx'), it('print'), it('docInfo'), { sep: true }, it('toggleNotes'), it('toggleFilm'), it('toggleInsp'), { sep: true }, { label: t('Light or dark', 'فاتح أو داكن'), icon: getTheme() === 'dark' ? 'sun' : 'moon', run: toggleTheme }, { label: isAr() ? 'English' : 'العربية', icon: 'lang', run: toggleLang }, { sep: true }, it('home')], { align: 'end' }) });
  top.append(brand, toolLabel, docNameInput, saveStateEl, el('span', { class: 'grow' }), search, themeBtn, langBtn, more, dl, el('span', { class: 'split present-split' }, presentBtn, presentCaret));
  if (desktop) desktop.topBar(brand, toolLabel, dl, saveStateEl);
  else attachSwitcher(toolLabel, 'minbar');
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
function menuDefs() {
  const c = id => it(id);
  const ck = id => ({ ...it(id), checked: !!cmds.get(id).active() });
  return [
    [t('File', 'ملف'), () => [c('new'), c('open'), { sep: true }, sub(desktop ? t('Save and export', 'حفظ وتصدير') : t('Download', 'تنزيل'), [c('downloadPptx'), c('downloadOutline')], { icon: 'download' }), c('print'), { sep: true }, c('rename'), c('copyDoc'), c('docInfo'), { sep: true }, c('home'), ...(desktop ? [] : [c('deleteDoc')]), ...(!desktop && canInstall() ? [{ sep: true }, c('install')] : [])]],
    [t('Edit', 'تحرير'), () => [c('undo'), c('redo'), { sep: true }, c('cut'), c('copy'), c('paste'), c('duplicate'), c('delete'), { sep: true }, c('selectAll')]],
    [t('View', 'عرض'), () => [c('zoomIn'), c('zoomOut'), c('zoom100'), c('zoomFit'), { sep: true }, ck('toggleFilm'), ck('toggleInsp'), ck('toggleNotes'), { sep: true }, c('present'), c('presentHere')]],
    [t('Insert', 'إدراج'), () => [c('newSlide'), { sep: true }, c('textBox'), { label: cmdLabel(cmds.get('shapeMenu')), icon: 'shapes', run: () => shapePicker(dom.menubar.children[3]) }, c('line'), c('arrow'), c('table'), c('chart'), c('picture'), { sep: true }, c('link')]],
    [t('Slide', 'الشريحة'), () => [c('newSlide'), c('dupSlide'), c('delSlide'), c('hideSlide'), { sep: true }, sub(t('Layout', 'التخطيط'), layoutMenu(), { icon: 'layout' }), sub(t('Transition', 'الانتقال'), transitionMenu(), { icon: 'transition' }), { sep: true }, c('slideUp'), c('slideDown'), c('slideFirst'), c('slideLast')]],
    [t('Format', 'تنسيق'), () => [
      subI('textColor', t('Text', 'النص'), [ck('bold'), ck('italic'), ck('underline'), ck('strike'), { sep: true }, c('sizeUp'), c('sizeDown'), { sep: true }, c('link'), c('unlink'), c('clearFormat')]),
      subI('alignLeft', t('Align text', 'محاذاة النص'), [ck('alignStart'), ck('alignCenter'), ck('alignEnd'), ck('alignJustify')]),
      subI('rtl', t('Direction', 'الاتجاه'), [ck('dirRtl'), ck('dirLtr'), c('dirAuto')]),
      subI('bulletList', t('Lists', 'القوائم'), [ck('bullets'), ck('numbers'), ck('numbersAr'), ck('numbersAr2'), ck('dashes'), { sep: true }, c('indentMore'), c('indentLess')]),
      subI('lineSpacing', t('Line spacing', 'تباعد الأسطر'), [1, 1.15, 1.5, 2].map(v => c('ls-' + v))),
      { sep: true }, c('fillColor'), c('lineColor'),
    ]],
    [t('Arrange', 'ترتيب'), () => [...orderMenu(), { sep: true }, ...alignMenu(), { sep: true }, c('rotate90'), c('flipH'), c('flipV'), { sep: true }, c('lock')]],
    [t('Tools', 'أدوات'), () => [c('stats')]],
    [t('Help', 'مساعدة'), () => [c('palette'), c('shortcuts'), c('about')]],
  ];
}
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
function dropBtn(labelFn, build, { cls = '', icn, width, tip } = {}) {
  const b = el('button', { class: 'tb tb-drop ' + cls, type: 'button', 'aria-haspopup': 'menu', onclick: e => showMenu(b, build(), { focus: e.detail === 0, align: 'start' }) });
  if (width) b.style.minWidth = width + 'px';
  const txt = el('span', { class: 'tb-label' });
  if (icn) b.append(el('span', { html: icon(icn) }));
  b.append(txt, el('span', { class: 'tb-caret', html: icon('down', '', 12) }));
  if (tip) { b.setAttribute('aria-label', tip); bindTip(b, tip); }
  synced.push(() => { const l = labelFn(); if (typeof l === 'string') { txt.textContent = l; if (!tip) b.setAttribute('aria-label', l); } b.disabled = !hasDoc(); });
  return b;
}
function colorBtn(kind) {
  const isText = kind === 'text';
  const label = isText ? t('Text colour', 'لون النص') : t('Highlight', 'تمييز');
  const bar = el('span', { class: 'tb-bar' });
  const apply = c => { if (isText) textFmt('c', c || '@ink'); else textFmt('h', c); refreshAll(); };
  const lastKey = 'minbar.last.' + kind;
  const last = () => { try { return localStorage.getItem(lastKey) || (isText ? '@accent' : '#FFE066'); } catch { return isText ? '@accent' : '#FFE066'; } };
  const remember = c => { try { localStorage.setItem(lastKey, c || ''); } catch { /* private mode */ } };
  const main = el('button', { class: 'tb', type: 'button', 'aria-label': label, onclick: () => { const c = last(); apply(c); } }, el('span', { html: icon(isText ? 'textColor' : 'marker') }), bar);
  const wrap = el('span', { class: 'tb-split' }, main);
  const arrow = el('button', { class: 'tb tb-arrow', type: 'button', 'aria-label': label + ' ▾', 'aria-haspopup': 'dialog', onclick: () => colorPop(wrap, ed.deck, { current: isText ? fmt.c : fmt.h, none: !isText, noneLabel: t('No highlight', 'بلا تمييز'), onPick: c => { remember(c); apply(c); } }), html: icon('down', '', 12) });
  wrap.append(arrow);
  bindTip(main, label); bindTip(arrow, label);
  synced.push(() => { const c = isText ? fmt.c : (fmt.h || last()); bar.style.background = swatchOf(ed.deck, c || '@ink'); main.disabled = arrow.disabled = !hasSelOrTyping(); });
  return wrap;
}
const sep = () => el('span', { class: 'tb-sep', role: 'separator' });
let toolbarEdges;
function buildToolbar() {
  const tb = dom.toolbar; tb.replaceChildren(); synced.length = 0;
  $('toolHistory').replaceChildren(cmdBtn('undo'), cmdBtn('redo'));
  tb.setAttribute('role', 'toolbar'); tb.setAttribute('aria-label', t('Tools', 'الأدوات'));
  const newSlide = el('span', { class: 'tb-split' }, cmdBtn('newSlide', { cls: 'tb-newslide', text: t('Slide', 'شريحة') }), (() => { const a = el('button', { class: 'tb tb-arrow', type: 'button', 'aria-label': t('Choose a layout for the new slide', 'اختر تخطيطاً للشريحة الجديدة'), 'aria-haspopup': 'menu', html: icon('down', '', 12), onclick: () => showMenu(a, M.LAYOUT_ORDER.map(k => ({ label: isAr() ? M.LAYOUTS[k].ar : M.LAYOUTS[k].en, run: () => ed.addSlide(k) })), { focus: false }) }); bindTip(a, t('New slide with a layout', 'شريحة جديدة بتخطيط')); synced.push(() => { a.disabled = !hasDoc(); }); return a; })());
  const font = dropBtn(() => resolveFont(fmt.f) || ed.deck.body, () => [
    { label: t('Heading font', 'خط العناوين'), sub: ed.deck.head, checked: fmt.f === '@head', run: () => textFmt('f', '@head') }, { label: t('Body font', 'خط النص'), sub: ed.deck.body, checked: fmt.f === '@body' || !fmt.f, run: () => textFmt('f', '@body') }, { sep: true },
    ...M.FONT_MENU.flatMap((g, i) => [...(i ? [{ sep: true }] : []), ...g.map(f => ({ label: f, checked: (fmt.f || '').toLowerCase() === f.toLowerCase(), run: () => textFmt('f', f) }))]),
  ], { cls: 'tb-font', tip: t('Font', 'الخط') });
  const sizeIn = el('input', { class: 'size-in', type: 'text', inputmode: 'decimal', 'aria-label': t('Font size', 'حجم الخط'), value: '24', dir: 'ltr' });
  sizeIn.addEventListener('keydown', e => { if (e.key === 'Enter') { e.preventDefault(); const v = parseFloat(sizeIn.value); if (v > 0) textFmt('z', Math.min(400, v)); if (typing()) stage.edit.box.focus(); else dom.canvas.focus(); } else if (e.key === 'Escape') { sizeIn.value = String(fmt.z); dom.canvas.focus(); } else if (e.key === 'ArrowUp' || e.key === 'ArrowDown') { e.preventDefault(); stepSize(e.key === 'ArrowUp' ? 1 : -1); } });
  sizeIn.addEventListener('change', () => { const v = parseFloat(sizeIn.value); if (v > 0) textFmt('z', Math.min(400, v)); });
  const size = el('span', { class: 'tb-size' }, cmdBtn('sizeDown'), sizeIn, cmdBtn('sizeUp'));
  synced.push(() => { if (document.activeElement !== sizeIn) sizeIn.value = String(Math.round((fmt.z || 24) * 10) / 10); sizeIn.disabled = !hasSelOrTyping(); });
  const listBtn = dropBtn(() => '', () => [it('numbers'), it('numbersAr'), it('numbersAr2'), it('dashes')].map(x => ({ ...x, icon: undefined })), { icn: 'numberList', cls: 'icon-drop', tip: t('Numbered list', 'قائمة مرقمة') });
  const lineBtn = dropBtn(() => '', () => [1, 1.15, 1.5, 2].map(v => ({ ...it('ls-' + v), checked: Math.abs((fmt.ls || 1) - v) < 0.01 })), { icn: 'lineSpacing', cls: 'icon-drop', tip: t('Line spacing', 'تباعد الأسطر') });
  const arrange = dropBtn(() => '', () => [...orderMenu(), { sep: true }, ...alignMenu(), { sep: true }, it('rotate90'), it('lock')], { icn: 'front', cls: 'icon-drop', tip: t('Arrange', 'ترتيب') });
  synced.push(() => { arrange.disabled = !hasSel(); });
  tb.append(newSlide, sep(),
    cmdBtn('textBox'), cmdBtn('shapeMenu', { cls: 'tb-shape' }), cmdBtn('line'), cmdBtn('arrow'), cmdBtn('picture'), cmdBtn('table'), cmdBtn('chart'), sep(),
    font, size, cmdBtn('bold'), cmdBtn('italic'), cmdBtn('underline'), cmdBtn('strike'), colorBtn('text'), colorBtn('highlight'), sep(),
    cmdBtn('alignStart'), cmdBtn('alignCenter'), cmdBtn('alignEnd'), cmdBtn('alignJustify'), cmdBtn('dirRtl'), cmdBtn('dirLtr'), sep(),
    cmdBtn('bullets'), cmdBtn('numbers'), listBtn, cmdBtn('indentLess'), cmdBtn('indentMore'), lineBtn, sep(),
    cmdBtn('link'), cmdBtn('fillColor'), cmdBtn('lineColor'), arrange);
  tb.scrollLeft = 0;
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
let statusParts = {};
function buildStatus() {
  const s = dom.status; s.replaceChildren();
  const slide = el('span', { class: 'stat st-slide' });
  const words = el('button', { class: 'stat st-words', type: 'button', onclick: () => go('stats') });
  const grow = el('span', { class: 'grow' });
  const pane = (id, label, ic) => { const b = el('button', { class: 'stat pane-btn', type: 'button', 'data-pane': id, 'aria-pressed': 'false', 'aria-label': label, title: label, onclick: () => go(id), html: icon(ic, '', 16) }); synced.push(() => b.setAttribute('aria-pressed', String(!!cmds.get(id).active()))); return b; };
  const out = el('button', { class: 'btn quiet icon', type: 'button', 'aria-label': t('Zoom out', 'تصغير'), onclick: () => go('zoomOut'), html: icon('minus', '', 16) });
  const inn = el('button', { class: 'btn quiet icon', type: 'button', 'aria-label': t('Zoom in', 'تكبير'), onclick: () => go('zoomIn'), html: icon('plus', '', 16) });
  const range = el('input', { type: 'range', min: '10', max: '300', step: '5', 'aria-label': t('Zoom', 'التكبير') });
  range.addEventListener('input', () => stage.setZoom(range.value / 100));
  const val = el('button', { class: 'stat zoom-val', type: 'button', 'aria-haspopup': 'menu', onclick: e => showMenu(e.currentTarget, [...[25, 50, 75, 100, 150, 200].map(z => ({ label: num(z / 100, { style: 'percent' }), checked: Math.round(stage.zoom * 100) === z && !stage.fit, run: () => stage.setZoom(z / 100) })), { sep: true }, it('zoomFit')], { align: 'end' }) });
  val.setAttribute('aria-label', t('Zoom level', 'مستوى التكبير'));
  s.append(slide, words, grow, pane('toggleFilm', t('Slide panel', 'لوحة الشرائح'), 'slides'), pane('toggleNotes', t('Speaker notes', 'ملاحظات المتحدث'), 'notes'), pane('toggleInsp', t('Format panel', 'لوحة التنسيق'), 'sliders'), el('span', { class: 'zoom-ctl' }, out, range, inn, val));
  statusParts = { slide, words, range, val };
  refreshStatus();
}
let wordDeck, wordRevision, wordCount;
function refreshStatus() {
  if (!statusParts.slide) return;
  statusParts.slide.textContent = t(`Slide ${ed.cur + 1} of ${ed.count}`, `الشريحة ${num(ed.cur + 1)} من ${num(ed.count)}`);
  if (wordDeck !== ed.deck || wordRevision !== ed.revision) {
    wordDeck = ed.deck; wordRevision = ed.revision;
    wordCount = M.words(ed.deck);
  }
  const w = wordCount;
  statusParts.words.textContent = t(`${num(w)} ${w === 1 ? 'word' : 'words'}`, `${num(w)} كلمة`);
  const z = Math.round(stage.zoom * 100);
  statusParts.val.textContent = num(z / 100, { style: 'percent' });
  statusParts.range.value = String(z);
}
function currentFmt() {
  if (typing()) { const s = stage.editState(); if (s) return { ...ed.formatState(), ...s, f: s.f || '' }; }
  return ed.formatState();
}
let raf = 0;
function refreshAll() {
  if (raf) return;
  raf = requestAnimationFrame(() => {
    raf = 0;
    fmt = currentFmt();
    synced.forEach(f => f());
    refreshStatus();
  });
}
for (const e of ['selection', 'change', 'history', 'load', 'zoom', 'slide', 'editing']) ed.on(e, refreshAll);
document.addEventListener('selectionchange', () => { if (typing()) refreshAll(); });
stage.onEditChange = refreshAll;
app.on('savestate', state => {
  updateSaveState();
  if (state === 'error') toast(t('Storage unavailable. Download a copy to keep your changes.', 'التخزين غير متاح. نزّل نسخة لحفظ تغييراتك.'), { kind: 'bad', ms: 7000 });
});
app.on('doc', () => { if (docNameInput && document.activeElement !== docNameInput) docNameInput.value = app.meta ? app.meta.name : ''; setTitle(); });
if (!desktop) addEventListener('beforeunload', e => { if (app.open && app.state !== 'saved') { stage.edit && stage.endEdit(true); app.persist(); e.preventDefault(); e.returnValue = ''; } });
document.addEventListener('visibilitychange', () => { if (document.visibilityState === 'hidden' && app.open && app.state !== 'saved') { stage.edit && stage.sync(); app.persist(); } });
addEventListener('pagehide', () => { if (app.open && app.state !== 'saved') { stage.edit && stage.sync(); app.persist(); } });

// Speaker notes under the slide
function buildNotes() {
  const label = t('Speaker notes', 'ملاحظات المتحدث');
  dom.notesPane.setAttribute('aria-label', label);
  dom.notes.setAttribute('aria-label', label);
  dom.notes.setAttribute('placeholder', t('Click to add notes for this slide', 'انقر لإضافة ملاحظات لهذه الشريحة'));
}
dom.notes.addEventListener('input', () => ed.setNotes(dom.notes.value));
dom.notes.addEventListener('keydown', e => { if (e.key === 'Escape') { dom.canvas.focus({ preventScroll: true }); } });
const syncNotes = () => { if (document.activeElement !== dom.notes) dom.notes.value = ed.slide ? ed.slide.notes || '' : ''; else if (dom.notes.dataset.slide !== (ed.slide && ed.slide.id)) dom.notes.value = ed.slide.notes || ''; dom.notes.dataset.slide = ed.slide ? ed.slide.id : ''; };
ed.on('slide', syncNotes); ed.on('load', syncNotes); ed.on('history', syncNotes);
function toggleNotes(force) { dom.notesPane.hidden = force != null ? !force : !dom.notesPane.hidden; try { localStorage.setItem('minbar.notes', dom.notesPane.hidden ? '0' : '1'); } catch { /* private mode */ } requestAnimationFrame(() => { if (stage.fit) stage.fitNow(); refreshAll(); }); }
// Side panels: shown beside the slide on wide screens, and as drawers on narrow ones.
function togglePane(which) {
  const cls = 'show-' + which, on = !dom.work.classList.contains(cls);
  dom.work.classList.toggle(cls, on);
  if (innerWidth < 820 && on) dom.work.classList.toggle('show-' + (which === 'film' ? 'insp' : 'film'), false);
  requestAnimationFrame(() => { if (stage.fit) stage.fitNow(); film.measure(); refreshAll(); });
  const target = which === 'film' ? dom.film : dom.insp;
  if (on && innerWidth < 820) { const f = target.querySelector('[tabindex="0"], button, input, select'); f && f.focus({ preventScroll: true }); }
}
function initPanes() {
  const w = innerWidth;
  dom.work.classList.toggle('show-film', w >= 820);
  dom.work.classList.toggle('show-insp', w >= 1180);
  let notes = true; try { notes = localStorage.getItem('minbar.notes') !== '0'; } catch { /* private mode */ }
  dom.notesPane.hidden = !(notes && innerHeight >= 640 && w >= 820);
}
// Escape closes a drawer on narrow screens
document.addEventListener('keydown', e => { if (e.key === 'Escape' && innerWidth < 820 && inEditor() && !document.querySelector('.veil, .pop') && !presenter.on && !stage.edit && (dom.work.classList.contains('show-film') || dom.work.classList.contains('show-insp')) && dom.work.contains(document.activeElement) && !ed.sel.length) { dom.work.classList.remove('show-film', 'show-insp'); stage.fitNow(); dom.canvas.focus({ preventScroll: true }); refreshAll(); } });

// ---------------------------------------------------------------------------------------------------------------------------------------------
// Presenting
function present(from) {
  if (!hasDoc()) return;
  stage.edit && stage.endEdit(true);
  ed.commit();
  presenter.start(from);
}
presenter.onExit(i => { if (i !== ed.cur) ed.goSlide(i); dom.canvas.focus({ preventScroll: true }); stage.refit(); refreshAll(); });

// ---------------------------------------------------------------------------------------------------------------------------------------------
// Views and routing
const ui = {
  async create(tpl = 'blank') {
    if (!await app.newDeck(tpl, isAr() ? 'ar' : 'en')) return;
    ui.showEditor(true, true);
  },
  async openAndShow(id) {
    if (await app.openStored(id)) ui.showEditor(true, true);
    else toast(t('Could not find that presentation.', 'تعذّر العثور على هذا العرض.'), { kind: 'bad' });
  },
  showEditor(push = true, focus = false) {
    dom.app.dataset.view = 'editor';
    dom.top.querySelector('.tool-label').disabled = false;
    const hash = '#/deck/' + app.meta.id;
    if (!desktop && push && location.hash !== hash) history.pushState(null, '', hash);
    setTitle();
    docNameInput.value = app.meta.name || '';
    initPanes();
    requestAnimationFrame(() => {
      ed.emit('render');
      stage.fitNow();
      film.measure(); film.render();
      syncNotes();
      if (focus && !coarse.matches) dom.canvas.focus({ preventScroll: true });
      refreshAll();
    });
  },
  async goHome(push = true, closed = false) {
    if (desktop) return app.desktop.home();
    if (presenter.on) presenter.stop();
    if (!closed && !await app.close()) return;
    dom.app.dataset.view = 'home';
    dom.top.querySelector('.tool-label').disabled = true;
    closePops();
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
  if (params.get('handoff')) {
    const f = await takeHandoff(); // the file is read once; a reload does not open it again
    history.replaceState(null, '', location.pathname);
    if (f && f.blob) { if (await F.importFile(app, f.blob instanceof File ? f.blob : new File([f.blob], f.name || 'file.pptx'))) return; }
  }
  const h = location.hash, m = /^#\/deck\/([\w-]+)/.exec(h);
  if (m) {
    if (app.meta && app.meta.id === m[1] && dom.app.dataset.view === 'editor') return;
    if (await app.openStored(m[1])) { ui.showEditor(false); return; }
    toast(t('Could not find that presentation.', 'تعذّر العثور على هذا العرض.'), { kind: 'bad' });
    history.replaceState(null, '', location.pathname);
  }
  const tpl = /^#\/new(?:\/(\w+))?/.exec(h);
  if (tpl) { history.replaceState(null, '', location.pathname); await ui.create(tpl[1] || 'blank'); return; }
  if (dom.app.dataset.view === 'editor' || !dom.home.firstChild) await ui.goHome(false);
}
if (!desktop) addEventListener('popstate', () => route());
if ('launchQueue' in window) window.launchQueue.setConsumer(async p => { if (p.files && p.files.length) { try { F.importFile(app, await p.files[0].getFile()); } catch { /* ignore */ } } });

// Dropping a file anywhere opens it; a picture dropped on the slide is added to it.
addEventListener('dragover', e => { if ([...(e.dataTransfer?.types || [])].includes('Files')) { e.preventDefault(); dom.app.classList.add('dropping'); } });
addEventListener('dragleave', e => { if (!e.relatedTarget) dom.app.classList.remove('dropping'); });
addEventListener('drop', e => {
  dom.app.classList.remove('dropping');
  if (e.defaultPrevented) return;
  const f = e.dataTransfer && e.dataTransfer.files && e.dataTransfer.files[0];
  if (!f) return;
  e.preventDefault();
  if (/^image\//.test(f.type) && hasDoc()) { const [x, y] = stage.toSlide(e.clientX, e.clientY); insertPicture(f, { x: Math.round(x - 100), y: Math.round(y - 75) }); } else F.importFile(app, f);
});

// ---------------------------------------------------------------------------------------------------------------------------------------------
// Keyboard
const KEYS = [
  ['b', 'bold'], ['i', 'italic'], ['u', 'underline'], ['k', 'link'], ['e', 'alignCenter'], ['j', 'alignJustify'],
  ['s', 'downloadPptx'], ['p', 'print'], ['o', 'open'], ['d', 'duplicate'], ['m', 'newSlide'], ['\\', 'clearFormat'], ['/', 'shortcuts'],
];
document.addEventListener('keydown', e => {
  if (document.querySelector('.veil')) return;
  if (!e.isComposing && !e.defaultPrevented && (e.ctrlKey || e.metaKey) && e.shiftKey && !e.altKey && e.code === 'KeyP'
      && inEditor() && !presenter.on && !e.target.closest('input,textarea,select')) {
    e.preventDefault();
    go('palette');
    return;
  }
  if (e.isComposing || presenter.on) return;
  const view = inEditor();
  if (e.key === 'F5' && view) { e.preventDefault(); go(e.shiftKey ? 'presentHere' : 'present'); return; }
  const inField = e.target.closest && e.target.closest('input, textarea, select');
  const mod = e.ctrlKey || e.metaKey;
  if (!mod) {
    if (e.altKey && e.shiftKey && e.code === 'KeyN') { e.preventDefault(); go('new'); return; }
    if (!view || inField) return;
    if (typing()) return;
    if (document.querySelector('.pop.menu')) return;
    // keys on the slide itself
    const k = e.key;
    if (!(dom.canvas.contains(e.target) || e.target === document.body || dom.work.contains(e.target) && !dom.film.contains(e.target) && !dom.insp.contains(e.target))) return;
    if (k === 'Delete' || k === 'Backspace') { if (ed.sel.length) { e.preventDefault(); ed.remove(); } return; }
    if (k === 'Enter' || k === 'F2') { if (ed.sel.length === 1) { e.preventDefault(); go(ed.selected[0].k === 'chart' ? 'editChart' : 'editText'); } return; }
    if (k === 'Escape') { if (stage.cancelGesture()) { e.preventDefault(); return; } if (ed.sel.length) { e.preventDefault(); ed.select([]); } return; }
    if (k === 'Tab') { e.preventDefault(); ed.cycle(e.shiftKey ? -1 : 1); return; }
    if (k.startsWith('Arrow') && ed.sel.length) {
      e.preventDefault();
      const d = e.shiftKey ? 10 : 1;
      ed.nudge(k === 'ArrowLeft' ? -d : k === 'ArrowRight' ? d : 0, k === 'ArrowUp' ? -d : k === 'ArrowDown' ? d : 0);
      return;
    }
    if (k === 'PageDown') { e.preventDefault(); go('nextSlide'); return; }
    if (k === 'PageUp') { e.preventDefault(); go('prevSlide'); return; }
    // typing on a selected text object starts editing it
    if (ed.sel.length === 1 && k.length === 1 && !e.altKey) { const o = ed.selected[0]; if ((o.k === 'text' || o.k === 'shape') && o.ph !== 'pic' && !o.lock) { e.preventDefault(); stage.startEdit(o.id, { at: 'end' }); document.execCommand('insertText', false, k); stage.input(); } }
    return;
  }
  const k = e.key.toLowerCase();
  // zoom belongs to the slide, not the whole app
  const z = { Equal: 'zoomIn', NumpadAdd: 'zoomIn', Minus: 'zoomOut', NumpadSubtract: 'zoomOut', Digit0: 'zoom100', Numpad0: 'zoom100' }[e.code];
  if (z && !e.altKey) { e.preventDefault(); if (view && !inField) go(z); return; }
  if (!view) { if (k === 'o') { e.preventDefault(); go('open'); } return; }
  if (inField && !(k === 's' || k === 'p')) return; // typing in a field keeps its native keys
  if (typing() && !(k === 's' || k === 'p' || k === 'k' || k === 'b' || k === 'i' || k === 'u' || k === 'e' || k === 'j' || k === '\\' || k === '.' || k === ',' || k === '>' || k === '<' || k === 'l' || k === '/')) return; // the browser handles native undo, copy and paste while typing
  if (k === 'z' && !e.altKey && !typing()) { e.preventDefault(); go(e.shiftKey ? 'redo' : 'undo'); return; }
  if (k === 'y' && !e.altKey && !typing()) { e.preventDefault(); go('redo'); return; }
  if (e.shiftKey) {
    const shifted = { l: 'bullets', '.': 'sizeUp', '>': 'sizeUp', ',': 'sizeDown', '<': 'sizeDown' }[k];
    if (shifted) { e.preventDefault(); go(shifted); }
    return;
  }
  if (k === 'c' && !typing()) { if (ed.sel.length && !getSelection().toString()) { e.preventDefault(); go('copy'); } return; }
  if (k === 'x' && !typing()) { if (ed.sel.length && !getSelection().toString()) { e.preventDefault(); go('cut'); } return; }
  if (k === 'a' && !typing()) { e.preventDefault(); go('selectAll'); return; }
  if (e.altKey && k === 't') { e.preventDefault(); go('textBox'); return; }
  const hit = KEYS.find(([key]) => key === k);
  if (hit && !e.altKey) { e.preventDefault(); go(hit[1]); }
}, true);

// ---------------------------------------------------------------------------------------------------------------------------------------------
// Language, theme, and the first screen
function buildChrome() {
  document.querySelector('.skip-link').textContent = t('Skip to the slide', 'انتقل إلى الشريحة');
  document.querySelector('.drop-veil b').textContent = t('Drop a file to open it', 'أفلت ملفاً لفتحه');
  dom.canvas.setAttribute('aria-label', t('Slide', 'الشريحة'));
  dom.film.setAttribute('aria-label', t('Slides', 'الشرائح'));
  dom.insp.setAttribute('aria-label', t('Format panel', 'لوحة التنسيق'));
  film.list.setAttribute('aria-label', t('Slides', 'الشرائح'));
  buildTop(); renderMenubar(dom.menubar, menuDefs); buildToolbar(); buildObjBar(); buildNotes(); buildStatus();
  setTitle(); hydrate();
}
onI18n(kind => {
  buildChrome();
  if (dom.app.dataset.view === 'home') renderHome(app, dom.home);
  else if (app.open) { ed.emit('render'); film.cache.clear(); film.render(); insp.later(true); }
  void kind;
});

// The on-screen keyboard covers the bottom of the page on phones. While it is open, size the app to what is still visible.
(() => {
  const vv = window.visualViewport; if (!vv) return;
  const root = document.documentElement; let last = null, pending = false;
  const sync = () => {
    const h = visibleHeight({ innerHeight, height: vv.height, scale: vv.scale });
    if (h === last) return; last = h;
    if (h === null) root.style.removeProperty('--vvh'); else root.style.setProperty('--vvh', h + 'px');
    if (h !== null) { scrollTo(0, 0); const a = document.activeElement; if (a && a.scrollIntoView && dom.app.contains(a)) a.scrollIntoView({ block: 'nearest' }); }
    if (stage.fit) stage.fitNow();
  };
  const queue = () => { if (pending) return; pending = true; requestAnimationFrame(() => { pending = false; sync(); }); };
  vv.addEventListener('resize', queue); vv.addEventListener('scroll', queue); sync();
})();

if (!desktop && 'serviceWorker' in navigator && location.protocol.startsWith('http')) { const local = ['localhost', '127.0.0.1', '[::1]'].includes(location.hostname); if (!local || /[?&]sw\b/.test(location.search)) addEventListener('load', () => navigator.serviceWorker.register(new URL('../../sw.js', import.meta.url).href).catch(() => {})); }

registerCommands();
if (desktop) desktop.configure(app, cmds, 'downloadPptx');
applyI18n();
buildChrome();
followPreferences(toggleLang, toggleTheme);
dom.app.dataset.view = 'home';
if (desktop) {
  desktop.register('minbar', app, F, ui.create, () => F.printDeck(app), { present, stage });
  revealWhenFontsReady();
} else route().catch(err => { console.error(err); return ui.goHome(false, true); }).finally(() => revealWhenFontsReady());
