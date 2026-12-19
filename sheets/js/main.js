// Daftar: boot, interface chrome, menus, toolbar, shortcuts and routing.
import { App } from './app.js';
import { registerCommands, MOD, isMac } from './commands.js';
import { ObjectsLayer } from './objects.js';
import { Marks } from './marks.js';
import { renderHome } from './home.js';
import { TEMPLATES } from './templates.js';
import { icon, toolMark, warraqMark, hydrate } from './icons.js';
import { t, isAr, getLang, getTheme, onChange as onI18n, num, toggleLang, toggleTheme, apply as applyI18n } from './i18n.js';
import { el, FONT_CHOICES, fontStack, clamp, download } from './util.js';
import { showMenu, popover, closePops, bindTip, toast, dialog, pickColor, confirmDialog } from './ui-kit.js';
import { fromJSON, toJSON } from './engine/serialize.js';
import { Doc } from './engine/doc.js';
import { MAXR, MAXC, colName, cellName, rangeName, parseRange } from './engine/values.js';
import { normRange } from './engine/model.js';
import { takeHandoff, loadDoc, saveDoc, listDocs, newId } from './store.js';
import * as F from './files.js';
import * as D from './dialogs.js';
import { chartFromRange } from './chart-render.js';

const $ = id => document.getElementById(id);
const dom = { app: $('app'), top: $('top'), menubar: $('menubar'), toolbar: $('toolbar'), fbar: $('fbar'), nameBox: $('nameBox'), fbarInput: $('fbarInput'), fbarUnder: $('fbarUnder'), stage: $('stage'), sheetbar: $('sheetbar'), home: $('home'), docName: $('docName'), saveState: $('saveState'), panel: $('panel') };
const app = new App(dom); window.daftar = app;
registerCommands(app);
app.objects = new ObjectsLayer(app); app.marks = new Marks(app);

// ---------------------------------------------------------------------------------------------------------------------------------------------
// App-level helpers that need the interface
Object.assign(app, {
  currencyCode() { try { return localStorage.getItem('daftar.currency') || (isAr() ? 'SAR' : 'USD'); } catch { return 'SAR'; } },
  currencyFormat() { return ({ SAR: '#,##0.00" ر.س"', USD: '"$"#,##0.00', EUR: '"€"#,##0.00', AED: '#,##0.00" د.إ"', EGP: '"ج.م" #,##0.00', KWD: '#,##0.000" د.ك"' })[this.currencyCode()] || '"$"#,##0.00'; },
  toggleFormulaBar() { dom.app.classList.toggle('no-fbar'); setTimeout(() => app.grid.resize(), 0); app.emit('toolbar'); },
  showEditor() { dom.app.dataset.view = 'editor'; setTimeout(() => { app.grid.resize(); app.grid.canvas.focus({ preventScroll: true }); }, 0); },
  async goHome(push = true) { if (this.editor.active) this.editor.commit({ move: null }); await this.persist(); dom.app.dataset.view = 'home'; document.title = t('Daftar · Warraq', 'دفتر · وَرَّاق'); if (push && location.hash) history.pushState(null, '', location.pathname); renderHome(this, dom.home); this.emit('view'); },
  async newDocument(tpl = 'blank') { const tp = TEMPLATES.find(x => x.id === tpl) || TEMPLATES[0]; const doc = tp.build(); const id = newId(); this.loadDocument(doc, { id, name: tpl === 'blank' ? '' : (isAr() ? tp.ar : tp.en), created: Date.now() }); this.meta.saved = false; this.sel.cell(0, 0, { ensure: false }); this.showEditor(); history.pushState(null, '', '#/doc/' + id); this.persist(); this.emit('doc'); if (tpl === 'blank') setTimeout(() => app.grid.canvas.focus(), 60); },
  async openStoredAndShow(id) { if (await this.openStored(id)) { this.showEditor(); history.pushState(null, '', '#/doc/' + id); document.title = (this.meta.name || t('Untitled spreadsheet', 'جدول بلا عنوان')) + ' · ' + t('Daftar', 'دفتر'); } else toast(t('Could not find that spreadsheet.', 'تعذّر العثور على هذا الجدول.'), { kind: 'bad' }); },
  autoFunction(fn) {
    const sh = this.sheet; const g = normRange(this.sel.last); const isNum = (r, c) => { const x = sh.getCell(r, c); return x && typeof x.v === 'number'; };
    if (g.r1 === g.r2 && g.c1 === g.c2) {
      const { r, c } = this.sel.active; let r0 = r - 1; while (r0 >= 0 && isNum(r0, c)) r0--; r0++;
      if (r0 < r) return this.startEdit(r, c, { text: `=${fn}(${cellName(r0, c)}:${cellName(r - 1, c)})`, mode: 'edit' });
      let c0 = c - 1; while (c0 >= 0 && isNum(r, c0)) c0--; c0++; if (c0 < c) return this.startEdit(r, c, { text: `=${fn}(${cellName(r, c0)}:${cellName(r, c - 1)})`, mode: 'edit' });
      return this.startEdit(r, c, { text: `=${fn}(`, mode: 'edit' });
    }
    this.doc.run('AutoSum', () => { const wide = g.c2 - g.c1 >= 0; for (let c = g.c1; c <= g.c2; c++) this.doc.setInput(sh, g.r2 + 1, c, `=${fn}(${cellName(g.r1, c)}:${cellName(g.r2, c)})`); void wide; });
    this.sel.set([{ r1: g.r2 + 1, c1: g.c1, r2: g.r2 + 1, c2: g.c2 }], { r: g.r2 + 1, c: g.c1 });
  },
  insertChart(type) {
    const sh = this.sheet; let g = normRange(this.sel.last); if (g.r1 === g.r2 && g.c1 === g.c2 || g.r2 === MAXR - 1) g = this.sel.region() || g;
    const def = chartFromRange(this, sh, g, type); if (!def.series.length) { toast(t('Select cells with numbers to chart.', 'حدّد خلايا تحتوي أرقاماً لرسمها.')); return; }
    const w = 520, h = 320; const anchor = this.objects.defaultAnchor(w, h); anchor.c = Math.min(MAXC - 1, Math.max(anchor.c, g.c2 + 2)); anchor.r = g.r1;
    const ch = { id: 'ch' + Math.random().toString(36).slice(2, 8), anchor, w, h, ...def };
    this.objects.add('chart', ch); D.chartPanel(this, ch);
  },
  paintFormat() {
    if (this.painter) { this.painter = null; this.emit('toolbar'); return; }
    this.painter = { ...this.activeStyle() }; this.grid.canvas.style.cursor = 'copy'; this.emit('toolbar'); toast(t('Click or drag over the cells to format.', 'انقر أو اسحب فوق الخلايا لتنسيقها.'), { ms: 2200 });
  },
  handleGlobalKey(e, inField) {
    const mod = e.ctrlKey || e.metaKey, k = e.key.toLowerCase(), sh = e.shiftKey, alt = e.altKey;
    const run = id => { e.preventDefault(); app.run(id); return true; };
    if (mod && k === 's') return run('downloadXlsx'); if (mod && k === 'p' && !sh) return run('print');
    if (mod && sh && k === 'p') return run('palette'); if (mod && (k === '/' || k === '?')) return run('shortcuts');
    if (inField) return false;
    if (mod && k === 'o') return run('open'); if (mod && !sh && k === 'z') return run('undo'); if (mod && (k === 'y' || (sh && k === 'z'))) return run('redo');
    if (mod && k === 'b') return run('bold'); if (mod && k === 'i') return run('italic'); if (mod && k === 'u') return run('underline');
    if (mod && !sh && k === 'f') return run('find'); if (mod && k === 'h') return run('replace'); if (mod && k === 'g') return run('goto'); if (mod && k === 'k') return run('link'); if (mod && k === 'a') return run('selectAll');
    if (mod && k === 'd') return run('fillDown'); if (mod && k === 'r' && !sh) return run('fillRight'); if (mod && k === '1') return run('formatCells');
    if (mod && !sh && k === ';') return run('today'); if (mod && sh && k === ';') return run('now');
    if (mod && sh && k === 'l') return run('filter'); if (mod && k === '\\') return run('clearFormats'); if (e.key === 'F9') return run('recalc'); if (sh && e.key === 'F11') return run('addSheet'); if (sh && e.key === 'F2') return run('note');
    if (mod && sh && (e.code === 'Digit4' || k === '$')) return run('numCurrency'); if (mod && sh && (e.code === 'Digit5' || k === '%')) return run('numPercent'); if (mod && sh && (e.code === 'Digit1' || k === '!')) return run('numNumber'); if (mod && sh && (e.code === 'Digit3' || k === '#')) return run('numDate'); if (mod && sh && (e.code === 'Digit2' || k === '@')) return run('numTime');
    if (mod && (k === '=' || k === '+')) return run('zoomIn'); if (mod && k === '-') return run('zoomOut'); if (mod && k === '0') return run('zoom100');
    if (mod && sh && k === 'e') return run('alignCenter'); if (mod && sh && k === 'r') return run('alignRight'); if (mod && sh && k === 'v') return run('pasteValues'); if (mod && alt && k === 'v') return run('pasteSpecial');
    if (alt && k === '=') { e.preventDefault(); app.run('sum'); return true; } if (mod && e.key === 'PageDown') { e.preventDefault(); app.setActive(app.wb.active + 1); return true; } if (mod && e.key === 'PageUp') { e.preventDefault(); app.setActive(app.wb.active - 1); return true; }
    if (alt && sh && k === '5') return run('strike');
    return false;
  },
});

// ---------------------------------------------------------------------------------------------------------------------------------------------
// Top bar
function buildTop() {
  const top = dom.top; top.replaceChildren();
  const apps = el('button', { class: 'btn icon quiet', type: 'button', 'aria-label': t('Warraq tools', 'أدوات وَرَّاق'), 'aria-haspopup': 'menu', onclick: e => toolSwitcher(e.currentTarget), html: icon('apps') });
  const brand = el('a', { class: 'brand-link', href: '../', 'aria-label': 'Warraq', title: 'Warraq' }, el('span', { class: 'brand-mark', html: warraqMark(26) }));
  const toolId = el('button', { class: 'tool-id', type: 'button', onclick: () => app.goHome(), title: t('All spreadsheets', 'كل الجداول') }, el('span', { html: toolMark('daftar', 30) }), el('span', { class: 'tool-name' }, el('b', { lang: 'ar', text: 'دفتر' }), el('small', { text: 'Daftar' })));
  dom.docName = el('input', { class: 'doc-name', id: 'docName', type: 'text', spellcheck: 'false', placeholder: t('Untitled spreadsheet', 'جدول بلا عنوان'), 'aria-label': t('Spreadsheet name', 'اسم الجدول'), dir: 'auto', value: app.meta.name || '', maxlength: 120 });
  dom.docName.addEventListener('input', () => app.setName(dom.docName.value)); dom.docName.addEventListener('keydown', e => { if (e.key === 'Enter' || e.key === 'Escape') { e.preventDefault(); dom.docName.blur(); app.grid.canvas.focus(); } });
  dom.docName.addEventListener('blur', () => { document.title = (app.meta.name || t('Untitled spreadsheet', 'جدول بلا عنوان')) + ' · ' + t('Daftar', 'دفتر'); });
  dom.saveState = el('span', { class: 'save-state', role: 'status', 'aria-live': 'polite' });
  const spacer = el('span', { class: 'grow' });
  const cmdBtn = el('button', { class: 'btn quiet cmd-btn', type: 'button', onclick: () => app.run('palette') }, el('span', { html: icon('search', '', 18) }), el('span', { class: 'cmd-label', text: t('Search commands', 'ابحث عن أمر') }), el('span', { class: 'kbd', text: MOD + 'Shift+P' }));
  const themeBtn = el('button', { class: 'btn icon quiet', type: 'button', 'aria-label': t('Light or dark', 'فاتح أو داكن'), onclick: toggleTheme, html: icon(getTheme() === 'dark' ? 'sun' : 'moon') }); bindTip(themeBtn, t('Light / dark', 'فاتح / داكن'));
  const langBtn = el('button', { class: 'btn quiet lang-btn', type: 'button', lang: isAr() ? 'en' : 'ar', onclick: toggleLang, text: isAr() ? 'EN' : 'عربي' }); bindTip(langBtn, isAr() ? 'English' : 'العربية');
  const dl = el('div', { class: 'split' }, el('button', { class: 'btn primary', type: 'button', onclick: () => app.run('downloadXlsx') }, el('span', { html: icon('download', '', 18) }), el('span', { class: 'dl-label', text: t('Download .xlsx', 'تنزيل Excel') })), el('button', { class: 'btn primary split-caret', type: 'button', 'aria-label': t('More download options', 'خيارات تنزيل أخرى'), 'aria-haspopup': 'menu', onclick: e => showMenu(e.currentTarget, [it('downloadXlsx'), it('downloadCsv'), it('downloadTsv'), it('downloadJson'), { sep: true }, it('pdf'), it('print')], { align: 'end' }), html: icon('down', '', 16) }));
  top.append(apps, brand, toolId, dom.docName, dom.saveState, spacer, cmdBtn, themeBtn, langBtn, dl);
  updateSaveState();
}
const it = (id, extra = {}) => { const c = app.commands.get(id); return { label: app.cmdLabel(c), icon: c.icon, keys: c.keys, disabled: c.enabled ? !c.enabled(app) : false, run: () => app.run(id), ...extra }; };
const sub = (label, items, extra = {}) => ({ label, submenu: items, ...extra });
function updateSaveState() {
  const s = app.saveState || 'saved'; const n = dom.saveState; if (!n) return;
  const map = { saved: [t('Saved on this device', 'محفوظ على هذا الجهاز'), 'cloud'], saving: [t('Saving…', 'جارٍ الحفظ…'), 'clock'], dirty: [t('Unsaved changes', 'تغييرات غير محفوظة'), 'clock'], error: [t('Could not save here', 'تعذّر الحفظ هنا'), 'warn'] };
  const [text, ic] = map[s] || map.saved; n.className = 'save-state ' + s; n.replaceChildren(el('span', { html: icon(ic, '', 15) }), el('span', { class: 'ss-text', text }));
}
function toolSwitcher(anchor) {
  const tools = [['qalam', 'قلم', 'Qalam', t('PDF editor', 'محرر PDF'), '../pdf/', true], ['daftar', 'دفتر', 'Daftar', t('Spreadsheets', 'جداول البيانات'), './', true], ['midad', 'مداد', 'Midad', t('Documents', 'المستندات'), null, false], ['minbar', 'منبر', 'Minbar', t('Presentations', 'العروض'), null, false]];
  const box = el('div', { class: 'switcher' }, el('a', { class: 'sw-home', href: '../' }, el('span', { html: warraqMark(22) }), el('b', { text: t('Warraq home', 'الرئيسية — وَرَّاق') })), el('div', { class: 'sw-grid' }, ...tools.map(([id, ar, en, desc, href, ready]) => el(ready ? 'a' : 'div', { class: 'sw-tool' + (id === 'daftar' ? ' here' : '') + (ready ? '' : ' soon'), href: ready ? href : null, 'aria-current': id === 'daftar' ? 'page' : null, 'aria-disabled': ready ? null : 'true' }, el('span', { html: toolMark(id, 40) }), el('b', { lang: 'ar', text: ar }), el('small', { text: en + ' · ' + desc }), ready ? null : el('em', { text: t('Soon', 'قريباً') })))));
  popover(anchor, box, { class: 'switch-pop' });
}

// ---------------------------------------------------------------------------------------------------------------------------------------------
// Menu bar
function menuDefs() {
  const c = id => it(id); const hasSel = true;
  return [
    [t('File', 'ملف'), () => [c('new'), c('open'), { sep: true }, sub(t('Download', 'تنزيل'), [c('downloadXlsx'), c('downloadCsv'), c('downloadTsv'), c('downloadJson')], { icon: 'download' }), c('print'), c('pdf'), { sep: true }, c('rename'), c('copyDoc'), c('docInfo'), { sep: true }, c('home'), c('deleteDoc')]],
    [t('Edit', 'تحرير'), () => [c('undo'), c('redo'), { sep: true }, c('cut'), c('copy'), c('paste'), sub(t('Paste special', 'لصق خاص'), [c('pasteValues'), c('pasteFormulas'), c('pasteFormats'), c('pasteTranspose'), c('pasteWidths'), { sep: true }, c('pasteSpecial')]), { sep: true }, c('selectAll'), c('find'), c('replace'), c('goto'), { sep: true }, sub(t('Delete', 'حذف'), [c('clearValues'), c('clearFormats'), c('clearAll'), { sep: true }, c('deleteRows'), c('deleteCols')]), sub(t('Fill', 'تعبئة'), [c('fillDown'), c('fillRight'), c('fillSeries')])]],
    [t('View', 'عرض'), () => [sub(t('Freeze', 'تجميد'), [c('freezeNone'), c('freezeRow1'), c('freezeRow2'), c('freezeCol1'), c('freezeCol2'), c('freezeHere')]), { sep: true }, { ...c('gridlines'), checked: app.commands.get('gridlines').active() }, { ...c('headers'), checked: app.commands.get('headers').active() }, { ...c('formulaBar'), checked: app.commands.get('formulaBar').active() }, { ...c('rtl'), checked: !!app.sheet.rtl }, { sep: true }, sub(t('Zoom', 'التكبير'), [c('zoomIn'), c('zoomOut'), c('zoom100'), { sep: true }, ...[50, 75, 90, 100, 125, 150, 200].map(z => ({ label: z + '%', checked: Math.round(app.sheet.zoom * 100) === z, run: () => app.setZoom(z / 100) }))]), c('density'), c('fullscreen')]],
    [t('Insert', 'إدراج'), () => [c('insertRowAbove'), c('insertRowBelow'), c('insertColLeft'), c('insertColRight'), { sep: true }, sub(t('Chart', 'رسم بياني'), chartMenu()), c('picture'), c('link'), c('note'), { sep: true }, c('dropdown'), c('checkbox'), { sep: true }, c('insertFunction'), sub('Σ ' + t('Quick function', 'دالة سريعة'), ['sum', 'average', 'count', 'max', 'min'].map(c)), { sep: true }, c('today'), c('now'), c('addSheet')]],
    [t('Format', 'تنسيق'), () => [sub(t('Number', 'الأرقام'), numberMenu()), sub(t('Text', 'النص'), [c('bold'), c('italic'), c('underline'), c('strike'), { sep: true }, c('fontSizeUp'), c('fontSizeDown')]), sub(t('Align', 'محاذاة'), [c('alignLeft'), c('alignCenter'), c('alignRight'), c('alignJustify'), c('alignAuto'), { sep: true }, c('vTop'), c('vMid'), c('vBottom'), { sep: true }, c('indentMore'), c('indentLess')]), c('wrap'), sub(t('Merge cells', 'دمج الخلايا'), [c('mergeAll'), c('mergeRows'), c('mergeCols'), c('unmerge')]), c('rotate'), { sep: true }, c('conditional'), c('altColors'), { sep: true }, c('formatCells'), c('clearFormats')]],
    [t('Data', 'بيانات'), () => [c('sortAsc'), c('sortDesc'), c('sortRange'), { ...c('filter'), checked: !!app.sheet.filter, icon: undefined }, c('clearFilters'), { sep: true }, c('validation'), c('dedupe'), c('split'), c('trim'), { sep: true }, c('names'), { sep: true }, sub(t('Rows and columns', 'الصفوف والأعمدة'), [c('hideRows'), c('showRows'), c('hideCols'), c('showCols'), { sep: true }, c('resizeCols'), c('resizeRows'), c('fitCols'), c('fitRows')])]],
    [t('Tools', 'أدوات'), () => [c('spellNumbers'), c('hijriTool'), { sep: true }, c('recalc'), c('settings'), c('palette')]],
    [t('Help', 'مساعدة'), () => [c('shortcuts'), c('functions'), c('about')]],
  ];
}
const chartMenu = () => [['column', 'chart', t('Column', 'أعمدة')], ['bar', 'barH', t('Bar', 'أشرطة')], ['line', 'chartLine', t('Line', 'خطي')], ['area', 'area', t('Area', 'مساحة')], ['pie', 'chartPie', t('Pie', 'دائري')], ['donut', 'donut', t('Donut', 'حلقي')], ['scatter', 'scatter', t('Scatter', 'نقطي')]].map(([ty, ic, l]) => ({ label: l, icon: ic, run: () => app.run('chart', ty) }));
const numberMenu = () => { const nf = app.activeStyle().nf || 'General'; const c = id => it(id); return [c('numGeneral'), c('numNumber'), c('numInteger'), c('numPercent'), c('numCurrency'), c('numAccounting'), c('numScientific'), c('numFraction'), { sep: true }, c('numDate'), c('numDateLong'), c('numTime'), c('numDateTime'), { sep: true }, c('numHijri'), c('numHijriLong'), c('numArabicDigits'), { sep: true }, c('numText'), c('formatCells')].map(x => (x.label ? x : x)).map(x => ({ ...x, icon: undefined })); void nf; };
function buildMenubar() {
  const bar = dom.menubar; bar.replaceChildren(); bar.setAttribute('role', 'menubar');
  const defs = menuDefs(); let openIdx = -1;
  defs.forEach(([label, items], i) => {
    const b = el('button', { class: 'mb', type: 'button', role: 'menuitem', 'aria-haspopup': 'menu', onclick: () => open(b, i), onmouseenter: () => { if (openIdx >= 0 && openIdx !== i) open(b, i); } }, label); bar.append(b);
  });
  function open(b, i) { openIdx = i; showMenu(b, menuDefs()[i][1](), { focus: true, onClose: () => { if (openIdx === i) openIdx = -1; }, iconSpace: true }); [...bar.children].forEach((x, j) => x.setAttribute('aria-expanded', String(j === i))); }
  bar.addEventListener('keydown', e => { const bs = [...bar.children]; const i = bs.indexOf(document.activeElement); if (i < 0) return; if (e.key === 'ArrowRight' || e.key === 'ArrowLeft') { e.preventDefault(); const d = (e.key === 'ArrowRight') === !isAr() ? 1 : -1; bs[(i + d + bs.length) % bs.length].focus(); } });
  document.addEventListener('pointerdown', () => { setTimeout(() => { if (!document.querySelector('.pop.menu')) openIdx = -1; }, 0); }, true);
}

// ---------------------------------------------------------------------------------------------------------------------------------------------
// Toolbar
const synced = [];
function cmdBtn(id, { label, cls = '', text } = {}) {
  const c = app.commands.get(id);
  const b = el('button', { class: 'tb ' + cls, type: 'button', 'data-cmd': id, 'aria-label': label || app.cmdLabel(c), onclick: () => app.run(id, b) }); if (c.icon) b.innerHTML = icon(c.icon); if (text) b.append(el('span', { class: 'tb-text', text }));
  bindTip(b, () => label || app.cmdLabel(c), c.keys);
  synced.push(() => { b.disabled = !!(c.enabled && !c.enabled(app)); if (c.active) b.setAttribute('aria-pressed', String(!!c.active(app))); });
  return b;
}
function colorBtn(id, key, fallback) {
  const c = app.commands.get(id); const last = () => { try { return localStorage.getItem('daftar.last.' + key) || fallback; } catch { return fallback; } };
  const bar = el('span', { class: 'tb-bar' }); const main = el('button', { class: 'tb', type: 'button', 'aria-label': app.cmdLabel(c), onclick: () => { const v = last(); app.format({ [key]: v }); } }, el('span', { html: icon(c.icon) }), bar);
  const arrow = el('button', { class: 'tb tb-arrow', type: 'button', 'aria-label': app.cmdLabel(c) + ' ▾', 'aria-haspopup': 'menu', onclick: () => D.pickFormatColor(app, wrap, key), html: icon('down', '', 12) });
  const wrap = el('span', { class: 'tb-split' }, main, arrow); bindTip(main, () => app.cmdLabel(c)); bindTip(arrow, () => app.cmdLabel(c));
  const origPick = D.pickFormatColor; void origPick; synced.push(() => { bar.style.background = app.activeStyle()[key] || (key === 'c' ? 'var(--ink)' : 'transparent'); bar.classList.toggle('empty', !app.activeStyle()[key] && key === 'bg'); });
  app.on('format', () => {}); return wrap;
}
function dropBtn(labelFn, build, { cls = '', icn, width } = {}) {
  const b = el('button', { class: 'tb tb-drop ' + cls, type: 'button', 'aria-haspopup': 'menu', onclick: () => showMenu(b, build(), { focus: false, align: 'start' }) }); if (width) b.style.minWidth = width + 'px';
  const txt = el('span', { class: 'tb-label' }); if (icn) b.append(el('span', { html: icon(icn) })); b.append(txt, el('span', { class: 'tb-caret', html: icon('down', '', 12) })); synced.push(() => { const l = labelFn(); if (typeof l === 'string') txt.textContent = l; });
  return b;
}
const sep = () => el('span', { class: 'tb-sep', role: 'separator' });
function buildToolbar() {
  const tb = dom.toolbar; tb.replaceChildren(); synced.length = 0; tb.setAttribute('role', 'toolbar'); tb.setAttribute('aria-label', t('Formatting', 'التنسيق'));
  const font = dropBtn(() => { const f = app.activeStyle().fn || 'Plex'; return f === 'Plex' ? t('Default', 'الافتراضي') : f; }, () => FONT_CHOICES.map(f => ({ label: f === 'Plex' ? t('Default', 'الافتراضي') : f, checked: (app.activeStyle().fn || 'Plex') === f, run: () => app.setFont(f), node: undefined })).map(m => ({ ...m, label: m.label })), { cls: 'font-btn', width: 104 });
  const size = el('span', { class: 'tb-size' }, el('button', { class: 'tb', type: 'button', 'aria-label': t('Smaller', 'أصغر'), onclick: () => app.stepSize(-1), html: icon('minus', '', 16) }), (() => { const inp = el('input', { class: 'size-in', type: 'text', inputmode: 'numeric', 'aria-label': t('Font size', 'حجم الخط'), value: '11' }); inp.addEventListener('change', () => { const v = parseFloat(inp.value); if (v >= 4 && v <= 400) app.setSize(v); inp.value = app.activeStyle().sz || 11; }); inp.addEventListener('keydown', e => { if (e.key === 'Enter') { inp.blur(); app.grid.canvas.focus(); } }); inp.addEventListener('focus', () => inp.select()); synced.push(() => { if (document.activeElement !== inp) inp.value = app.activeStyle().sz || 11; }); return inp; })(), el('button', { class: 'tb', type: 'button', 'aria-label': t('Larger', 'أكبر'), onclick: () => app.stepSize(1), html: icon('plus', '', 16) }));
  const zoom = dropBtn(() => Math.round(app.sheet.zoom * 100) + '%', () => [50, 75, 90, 100, 125, 150, 200].map(z => ({ label: z + '%', checked: Math.round(app.sheet.zoom * 100) === z, run: () => app.setZoom(z / 100) })), { cls: 'zoom-btn', width: 62 });
  const numfmt = dropBtn(() => '123', () => numberMenu().map(x => ({ ...x, icon: undefined })), { cls: 'nf-btn', width: 52 });
  const align = dropBtn(() => '', () => ['alignLeft', 'alignCenter', 'alignRight', 'alignJustify', 'alignAuto'].map(id => ({ ...it(id), checked: undefined })), { icn: 'alignLeft', cls: 'icon-drop' });
  const valign = dropBtn(() => '', () => ['vTop', 'vMid', 'vBottom'].map(id => ({ ...it(id), checked: undefined })), { icn: 'vMid', cls: 'icon-drop' });
  const merge = dropBtn(() => '', () => [it('mergeAll'), it('mergeRows'), it('mergeCols'), it('unmerge')].map(x => ({ ...x, icon: undefined })), { icn: 'merge', cls: 'icon-drop' });
  const chart = dropBtn(() => '', () => chartMenu(), { icn: 'chart', cls: 'icon-drop' });
  const fx = dropBtn(() => '', () => [it('sum'), it('average'), it('count'), it('max'), it('min'), { sep: true }, it('insertFunction')].map(x => ({ ...x, icon: undefined })), { icn: 'sigma', cls: 'icon-drop' });
  const groups = [
    [cmdBtn('undo'), cmdBtn('redo'), cmdBtn('print'), cmdBtn('paintFormat')],
    [zoom],
    [cmdBtn('numCurrency'), cmdBtn('numPercent'), cmdBtn('decDown', { text: '.0←' }), cmdBtn('decUp', { text: '.00→' }), numfmt],
    [font, size],
    [cmdBtn('bold'), cmdBtn('italic'), cmdBtn('underline'), cmdBtn('strike'), colorBtn('textColor', 'c', '#C0392B'), colorBtn('fillColor', 'bg', '#FFE08A')],
    [cmdBtn('borders'), merge, align, valign, cmdBtn('wrap')],
    [cmdBtn('link'), cmdBtn('note'), chart, cmdBtn('filter'), cmdBtn('conditional'), fx],
  ];
  for (const g of groups) { tb.append(el('div', { class: 'tb-group', role: 'group' }, ...g), sep()); }
  tb.lastChild.remove();
  const sync = () => synced.forEach(f => f()); app.on('selection', sync); app.on('change', sync); app.on('toolbar', sync); app.on('zoom', sync); app.on('sheets', sync); sync();
}
// Formatting buttons that open a picker need the anchor; wire "borders" to pass its element
app.commands.get('borders').run = (a, anchor) => D.bordersMenu(app, anchor || document.querySelector('[data-cmd=borders]'));
app.commands.get('rotate').run = (a, anchor) => D.rotateMenu(app, anchor || dom.toolbar);

// ---------------------------------------------------------------------------------------------------------------------------------------------
// Formula bar
function buildFormulaBar() {
  const nb = dom.nameBox; nb.setAttribute('aria-label', t('Cell reference', 'مرجع الخلية'));
  nb.addEventListener('keydown', e => { if (e.key === 'Enter') { e.preventDefault(); if (!app.goTo(nb.value)) { toast(t('That isn\'t a cell or range.', 'هذا ليس خلية أو نطاقاً.'), { kind: 'bad' }); return; } app.grid.canvas.focus(); } else if (e.key === 'Escape') { nb.blur(); app.refreshBar(); app.grid.canvas.focus(); } });
  nb.addEventListener('focus', () => nb.select()); nb.addEventListener('blur', () => app.refreshBar());
  $('nameDrop').addEventListener('click', e => { const names = [...app.wb.names.values()]; showMenu(e.currentTarget, names.length ? names.map(n => ({ label: n.name, sub: n.ref, run: () => app.goTo(n.name) })) : [{ label: t('No named ranges', 'لا نطاقات مسماة'), disabled: true }, { sep: true }, it('names')], { align: 'start' }); });
  $('fxBtn').addEventListener('click', () => app.run('insertFunction'));
  $('fxExpand').addEventListener('click', () => { dom.fbar.classList.toggle('open'); $('fxExpand').setAttribute('aria-expanded', String(dom.fbar.classList.contains('open'))); setTimeout(() => app.grid.resize(), 0); });
  dom.fbarInput.addEventListener('keydown', e => { /* editor handles it */ });
  $('fxBtn').setAttribute('aria-label', t('Insert function', 'إدراج دالة')); bindTip($('fxBtn'), t('Insert function', 'إدراج دالة'));
  $('fxExpand').setAttribute('aria-label', t('Expand formula bar', 'توسيع شريط الصيغة'));
  app.editor.bar = dom.fbarInput;
}

// ---------------------------------------------------------------------------------------------------------------------------------------------
// Sheet bar: tabs, add, status numbers, zoom
function buildSheetBar() {
  const bar = dom.sheetbar; bar.replaceChildren();
  const add = el('button', { class: 'btn icon quiet', type: 'button', 'aria-label': t('Add sheet', 'إضافة ورقة'), onclick: () => app.run('addSheet'), html: icon('plus') }); bindTip(add, t('Add sheet', 'إضافة ورقة'), 'Shift+F11');
  const all = el('button', { class: 'btn icon quiet', type: 'button', 'aria-label': t('All sheets', 'كل الأوراق'), 'aria-haspopup': 'menu', onclick: e => showMenu(e.currentTarget, app.wb.sheets.map((s, i) => ({ label: s.name + (s.visible ? '' : ' ' + t('(hidden)', '(مخفية)')), checked: i === app.wb.active, run: () => app.setActive(i) }))), html: icon('menu') });
  const tabs = el('div', { class: 'tabs-scroll', role: 'tablist', 'aria-label': t('Sheets', 'الأوراق') });
  const stats = el('button', { class: 'stats', type: 'button', 'aria-haspopup': 'menu', title: t('Selection totals', 'مجاميع التحديد'), onclick: e => statsMenu(e.currentTarget) });
  const zoomWrap = el('div', { class: 'zoom-ctl' }, el('button', { class: 'btn icon quiet small', type: 'button', 'aria-label': t('Zoom out', 'تصغير'), onclick: () => app.zoomBy(-0.1), html: icon('minus', '', 16) }), (() => { const r = el('input', { type: 'range', min: 25, max: 300, step: 5, value: 100, 'aria-label': t('Zoom', 'التكبير'), oninput: () => app.setZoom(r.value / 100) }); app.on('zoom', () => { r.value = Math.round(app.sheet.zoom * 100); }); app.on('sheets', () => { r.value = Math.round(app.sheet.zoom * 100); }); return r; })(), el('button', { class: 'btn icon quiet small', type: 'button', 'aria-label': t('Zoom in', 'تكبير'), onclick: () => app.zoomBy(0.1), html: icon('plus', '', 16) }), el('button', { class: 'zoom-pct', type: 'button', onclick: () => app.setZoom(1), 'aria-label': t('Reset zoom', 'إعادة التكبير'), id: 'zoomPct', text: '100%' }));
  bar.append(add, all, tabs, el('span', { class: 'grow' }), stats, zoomWrap);
  let dragFrom = null;
  const renderTabs = () => {
    tabs.replaceChildren(...app.wb.sheets.map((s, i) => {
      const b = el('button', { class: 'stab' + (i === app.wb.active ? ' on' : '') + (s.visible ? '' : ' hid'), type: 'button', role: 'tab', 'aria-selected': String(i === app.wb.active), draggable: 'true', title: s.name, onclick: () => app.setActive(i), ondblclick: () => renameTab(i, b), oncontextmenu: e => { e.preventDefault(); tabMenu(i, e.clientX, e.clientY); } }, s.tabColor ? el('span', { class: 'stab-dot', style: { background: s.tabColor } }) : null, el('span', { class: 'stab-name', text: s.name }), el('span', { class: 'stab-more', role: 'button', 'aria-label': t('Sheet options', 'خيارات الورقة'), onclick: e => { e.stopPropagation(); tabMenu(i, 0, 0, e.currentTarget); }, html: icon('down', '', 12) }));
      b.addEventListener('dragstart', e => { dragFrom = i; e.dataTransfer.effectAllowed = 'move'; try { e.dataTransfer.setData('text/plain', s.name); } catch { /* ignore */ } });
      b.addEventListener('dragover', e => { if (dragFrom !== null) { e.preventDefault(); b.classList.add('drop'); } }); b.addEventListener('dragleave', () => b.classList.remove('drop'));
      b.addEventListener('drop', e => { e.preventDefault(); b.classList.remove('drop'); if (dragFrom !== null && dragFrom !== i) app.doc.moveSheet(app.wb.sheets[dragFrom], i); dragFrom = null; app.emit('sheets'); });
      return b;
    }));
    const on = tabs.querySelector('.on'); if (on) on.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  };
  function renameTab(i, b) { const s = app.wb.sheets[i]; const inp = el('input', { class: 'stab-edit', type: 'text', value: s.name, maxlength: 31, 'aria-label': t('Sheet name', 'اسم الورقة') }); const nm = b.querySelector('.stab-name'); nm.replaceWith(inp); inp.focus(); inp.select(); let done = false; const fin = ok => { if (done) return; done = true; if (ok && inp.value !== s.name) { const r = app.doc.renameSheet(s, inp.value); if (!r.ok) toast(r.error === 'duplicate' ? t('There is already a sheet with that name.', 'توجد ورقة بهذا الاسم.') : t('Sheet names can\'t be empty or contain  [ ] : * ? / \\', 'لا يمكن أن يكون اسم الورقة فارغاً أو يحتوي  [ ] : * ? / \\'), { kind: 'bad' }); } app.emit('sheets'); }; inp.addEventListener('keydown', e => { if (e.key === 'Enter') fin(true); else if (e.key === 'Escape') fin(false); }); inp.addEventListener('blur', () => fin(true)); }
  function tabMenu(i, x, y, anchor) {
    const s = app.wb.sheets[i]; const items = [
      { label: t('Rename', 'إعادة تسمية'), run: () => { app.setActive(i); setTimeout(() => renameTab(i, tabs.children[i]), 30); } }, { label: t('Duplicate', 'تكرار'), icon: 'dup', run: () => { app.setActive(i); app.doc.duplicateSheet(s); app.grid.setSheet(app.sheet); app.emit('sheets'); } },
      { label: t('Tab colour', 'لون اللسان'), run: () => pickColor(anchor || tabs, { current: s.tabColor, none: true, noneLabel: t('No colour', 'بلا لون'), onPick: c => { app.doc.setSheetProp(s, 'tabColor', c); app.emit('sheets'); } }) },
      { sep: true }, { label: t('Move left', 'تحريك لليسار'), disabled: i === 0, run: () => { app.doc.moveSheet(s, i - 1); app.emit('sheets'); } }, { label: t('Move right', 'تحريك لليمين'), disabled: i === app.wb.sheets.length - 1, run: () => { app.doc.moveSheet(s, i + 1); app.emit('sheets'); } },
      { sep: true }, { label: s.visible ? t('Hide', 'إخفاء') : t('Show', 'إظهار'), disabled: s.visible && app.wb.sheets.filter(x2 => x2.visible).length < 2, run: () => { app.doc.setSheetProp(s, 'visible', !s.visible); if (!s.visible && i === app.wb.active) app.setActive(app.wb.sheets.findIndex(z => z.visible)); app.emit('sheets'); } },
      { label: t('Delete', 'حذف'), danger: true, disabled: app.wb.sheets.length < 2, run: async () => { if (await confirmDialog(t('Delete sheet', 'حذف الورقة'), t(`Delete “${s.name}” and everything in it?`, `حذف «${s.name}» وكل ما فيها؟`), t('Delete', 'حذف'), true)) { app.doc.deleteSheet(s); app.grid.setSheet(app.sheet); app.sel.cell(0, 0, { ensure: false }); app.emit('sheets'); } } }];
    showMenu(anchor || { x, y, getBoundingClientRect: undefined }, items);
  }
  const refreshStats = () => {
    const s = app.selectionStats(); const mode = app.status.stats; const f = v => num(+v.toFixed(2), { maximumFractionDigits: 2 });
    let text = '';
    if (s.count > 1 || s.nums > 0) { const parts = s.nums ? [[t('Sum', 'المجموع'), f(s.sum)], [t('Average', 'المتوسط'), f(s.avg)], [t('Count', 'العدد'), num(s.count)]] : [[t('Count', 'العدد'), num(s.count)]]; text = (mode === 'auto' ? parts.slice(0, 3) : parts.filter(p => p[0] === mode)).map(p => `${p[0]}: ${p[1]}`).join('   '); }
    stats.textContent = text; stats.hidden = !text;
  };
  const refreshStatsSoon = debounceFn(refreshStats, 60);
  app.on('selection', refreshStatsSoon); app.on('change', refreshStatsSoon);
  app.on('sheets', renderTabs); app.on('doc', renderTabs); app.on('zoom', () => { const p = $('zoomPct'); if (p) p.textContent = Math.round(app.sheet.zoom * 100) + '%'; }); app.on('sheets', () => { const p = $('zoomPct'); if (p) p.textContent = Math.round(app.sheet.zoom * 100) + '%'; });
  renderTabs();
  function statsMenu(anchor) { const s = app.selectionStats(); const f = v => num(+v.toFixed(2), { maximumFractionDigits: 2 }); const set = m => () => { app.status.stats = m; refreshStats(); }; showMenu(anchor, [{ label: t('Summary', 'ملخص'), checked: app.status.stats === 'auto', run: set('auto') }, { sep: true }, ...[[t('Sum', 'المجموع'), f(s.sum)], [t('Average', 'المتوسط'), f(s.avg)], [t('Count', 'العدد'), num(s.count)], [t('Numbers', 'الأعداد'), num(s.nums)], [t('Min', 'الأصغر'), f(s.min)], [t('Max', 'الأكبر'), f(s.max)]].map(([l, v]) => ({ label: l, sub: v, run: () => { navigator.clipboard && navigator.clipboard.writeText(v); toast(t('Copied ', 'تم نسخ ') + v, { ms: 1200 }); } }))], { align: 'end' }); }
}
function debounceFn(fn, ms) { let tt; return () => { clearTimeout(tt); tt = setTimeout(fn, ms); }; }

// ---------------------------------------------------------------------------------------------------------------------------------------------
// Context menus
app.openContextMenu = (x, y, hit) => {
  const c = id => it(id); const type = hit ? hit.type : 'cell'; const anchor = { x, y }; let items;
  const clip = [c('cut'), c('copy'), c('paste'), sub(t('Paste special', 'لصق خاص'), [c('pasteValues'), c('pasteFormats'), c('pasteFormulas'), c('pasteTranspose'), c('pasteSpecial')])];
  if (type === 'colHeader') items = [...clip, { sep: true }, c('insertColLeft'), c('insertColRight'), c('deleteCols'), c('clearValues'), { sep: true }, c('hideCols'), c('showCols'), c('resizeCols'), c('fitCols'), { sep: true }, c('sortAsc'), c('sortDesc')];
  else if (type === 'rowHeader') items = [...clip, { sep: true }, c('insertRowAbove'), c('insertRowBelow'), c('deleteRows'), c('clearValues'), { sep: true }, c('hideRows'), c('showRows'), c('resizeRows'), c('fitRows')];
  else items = [...clip, { sep: true }, sub(t('Insert', 'إدراج'), [c('insertRowAbove'), c('insertRowBelow'), c('insertColLeft'), c('insertColRight')]), sub(t('Delete', 'حذف'), [c('deleteRows'), c('deleteCols'), c('clearValues'), c('clearFormats')]), { sep: true }, c('sortAsc'), c('sortDesc'), { ...c('filter'), checked: !!app.sheet.filter, icon: undefined }, { sep: true }, c('link'), c('note'), c('validation'), c('chart'), { sep: true }, c('formatCells')];
  showMenu(anchor, items.filter(Boolean), { focus: true });
};
app.openObjectMenu = (x, y, ob) => showMenu({ x, y }, [ob.kind === 'chart' ? { label: t('Edit chart', 'تعديل الرسم'), icon: 'chart', run: () => app.run('chartEdit', ob.o) } : null, { label: t('Delete', 'حذف'), icon: 'trash', danger: true, run: () => app.objects.remove(ob) }].filter(Boolean));

// ---------------------------------------------------------------------------------------------------------------------------------------------
// Painter, drag and drop, routing, offline
app.grid.canvas.addEventListener('pointerup', () => { if (app.painter) { const src = app.painter; app.painter = null; app.grid.canvas.style.cursor = ''; const keys = ['b', 'i', 'u', 'st', 'sz', 'fn', 'c', 'bg', 'ha', 'va', 'wr', 'ind', 'rot', 'nf', 'bl', 'br', 'bt', 'bb', 'sh', 'dir']; app.format(Object.fromEntries(keys.map(k => [k, src[k] ?? null])), t('Paint format', 'نسخ التنسيق')); app.emit('toolbar'); } });
addEventListener('dragover', e => { if ([...(e.dataTransfer.types || [])].includes('Files')) { e.preventDefault(); dom.app.classList.add('dropping'); } });
addEventListener('dragleave', e => { if (!e.relatedTarget) dom.app.classList.remove('dropping'); });
addEventListener('drop', async e => { dom.app.classList.remove('dropping'); const f = e.dataTransfer && e.dataTransfer.files && e.dataTransfer.files[0]; if (!f) return; e.preventDefault(); if (/^image\//.test(f.type) && dom.app.dataset.view === 'editor') F.addPicture(app, f); else F.importFile(app, f); });
document.addEventListener('paste', e => { const items = e.clipboardData && e.clipboardData.files; if (items && items.length && /^image\//.test(items[0].type) && dom.app.dataset.view === 'editor' && !app.editor.active) { e.preventDefault(); F.addPicture(app, items[0]); } }, true);

async function route() {
  const h = location.hash; const m = /^#\/doc\/([\w-]+)/.exec(h);
  if (new URLSearchParams(location.search).get('handoff')) { const f = await takeHandoff(); if (f && f.blob) { history.replaceState(null, '', location.pathname); await F.importFile(app, new File([f.blob], f.name || 'file.xlsx')); return; } }
  if (m) { if (app.meta.id === m[1] && dom.app.dataset.view === 'editor') return; if (await app.openStored(m[1])) { app.showEditor(); document.title = (app.meta.name || t('Untitled spreadsheet', 'جدول بلا عنوان')) + ' · ' + t('Daftar', 'دفتر'); return; } }
  const tpl = /^#\/new(?:\/(\w+))?/.exec(h); if (tpl) { history.replaceState(null, '', location.pathname); await app.newDocument(tpl[1] || 'blank'); return; }
  app.goHome(false);
}
addEventListener('popstate', () => route());
if ('launchQueue' in window) window.launchQueue.setConsumer(async p => { if (p.files && p.files.length) { try { F.importFile(app, await p.files[0].getFile()); } catch { /* ignore */ } } });

// Rebuild text-bearing chrome when the language changes
function buildChrome() { applyI18n(); buildTop(); buildMenubar(); buildToolbar(); buildFormulaBar(); buildSheetBar(); app.grid.readTheme(); app.refreshBar(); if (dom.app.dataset.view === 'home') renderHome(app, dom.home); }
onI18n(k => { if (k === 'lang') { buildChrome(); app.grid.invalidate(); } else if (k === 'theme') { app.grid.readTheme(); buildTop(); app.layoutObjects(); } });
app.on('savestate', updateSaveState);
app.on('doc', () => { if (dom.docName && document.activeElement !== dom.docName) dom.docName.value = app.meta.name || ''; });
app.on('selection', () => app.refreshBar());

// Offline support and install
if ('serviceWorker' in navigator && location.protocol.startsWith('http')) { const local = ['localhost', '127.0.0.1', '[::1]'].includes(location.hostname); if (!local || /[?&]sw\b/.test(location.search)) addEventListener('load', () => navigator.serviceWorker.register(new URL('../sw.js', import.meta.url).href).catch(() => {})); }

buildChrome(); hydrate();
dom.app.dataset.view = 'home';
route().then(() => { document.documentElement.classList.remove('boot'); });
document.documentElement.classList.remove('boot');
void isMac; void getLang; void download; void fromJSON; void toJSON; void Doc; void rangeName; void parseRange; void colName; void clamp; void closePops; void dialog; void saveDoc; void loadDoc; void listDocs; void fontStack;
