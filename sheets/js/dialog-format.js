// Formatting dialogs: format cells, colours, borders, conditional formatting, alternating colours, chart editor.
import { download, el, FONT_CHOICES, fontStack, clamp, esc } from './util.js';
import { dialog, popover, closePops, pickColor, showMenu, toast } from './ui-kit.js';
import { icon } from './icons.js';
import { t, isAr } from './i18n.js';
import { formatValue, categoryOf, FORMATS, compileFormat } from './engine/numfmt.js';
import { normRange } from './engine/model.js';
import { MAXR, MAXC, parseRange, rangeName, colName } from './engine/values.js';
import { renderChart, chartFromRange } from './chart-render.js';
import { ICON_SETS } from './cf.js';
import { PALETTE } from './engine/xlsx-charts.js';

const recentKey = 'daftar.recentColors';
const getRecent = () => { try { return JSON.parse(localStorage.getItem(recentKey)) || []; } catch { return []; } };
const addRecent = c => { try { const r = [c, ...getRecent().filter(x => x !== c)].slice(0, 10); localStorage.setItem(recentKey, JSON.stringify(r)); } catch { /* ignore */ } };

export function pickFormatColor(app, anchor, key) {
  const cur = app.activeStyle()[key];
  pickColor(anchor || app.dom.app, { current: cur, none: true, noneLabel: key === 'bg' ? t('No fill', 'بلا تعبئة') : t('Automatic', 'تلقائي'), recent: getRecent(), onPick: c => { if (c) addRecent(c); app.format({ [key]: c }); app.emit('toolbar'); } });
}

// ---- borders ------------------------------------------------------------------------------------------------------------------------------------
export function bordersMenu(app, anchor) {
  const state = { style: app._borderStyle || 'thin', color: app._borderColor || null };
  const box = el('div', { class: 'bmenu' });
  const modes = [['all', t('All borders', 'كل الحدود'), 'M3 3H17V17H3Z M10 3V17 M3 10H17'], ['outer', t('Outer borders', 'الحدود الخارجية'), 'M3 3H17V17H3Z'], ['inner', t('Inner borders', 'الحدود الداخلية'), 'M10 3V17 M3 10H17'], ['hinner', t('Horizontal inner', 'أفقية داخلية'), 'M3 10H17'], ['vinner', t('Vertical inner', 'عمودية داخلية'), 'M10 3V17'], ['top', t('Top', 'العلوية'), 'M3 3H17'], ['bottom', t('Bottom', 'السفلية'), 'M3 17H17'], ['left', t('Left', 'اليسرى'), 'M3 3V17'], ['right', t('Right', 'اليمنى'), 'M17 3V17'], ['none', t('Clear borders', 'مسح الحدود'), 'M5 5L15 15 M15 5L5 15']];
  const grid = el('div', { class: 'bm-grid' });
  for (const [m, label, d] of modes) grid.append(el('button', { class: 'bm-btn', type: 'button', title: label, 'aria-label': label, onclick: () => { closePops(); for (const g of app.ranges.map(normRange)) app.doc.setBorders(app.sheet, g, m, state.style, state.color); app._borderStyle = state.style; app._borderColor = state.color; } }, el('span', { html: `<svg viewBox="0 0 20 20" width="22" height="22" fill="none" stroke="currentColor" stroke-width="1.6"><path d="M3 3H17V17H3Z" stroke-dasharray="1.5 2.5" opacity=".35"/><path d="${d}" stroke-linecap="round"/></svg>` })));
  const styles = [['thin', t('Thin', 'رفيع')], ['medium', t('Medium', 'متوسط')], ['thick', t('Thick', 'سميك')], ['dashed', t('Dashed', 'متقطع')], ['dotted', t('Dotted', 'منقط')], ['double', t('Double', 'مزدوج')]];
  const sel = el('select', { class: 'select', 'aria-label': t('Line style', 'نمط الخط') }, ...styles.map(([v, l]) => el('option', { value: v, text: l, selected: v === state.style ? true : null })));
  sel.addEventListener('change', () => { state.style = sel.value; });
  const colorBtn = el('button', { class: 'btn small', type: 'button', onclick: () => pickColor(colorBtn, { current: state.color, none: true, noneLabel: t('Automatic', 'تلقائي'), recent: getRecent(), level: 1, keep: true, onPick: c => { state.color = c; colorBtn.firstChild.style.background = c || 'var(--ink)'; } }) }, el('span', { class: 'swatch-dot', style: { background: state.color || 'var(--ink)' } }), t('Colour', 'اللون'));
  box.append(grid, el('div', { class: 'bm-opts' }, sel, colorBtn));
  popover(anchor, box, { class: 'bm-pop' });
}

export function rotateMenu(app, anchor) {
  const set = v => () => app.format({ rot: v });
  showMenu(anchor || app.dom.app, [{ label: t('No rotation', 'بلا تدوير'), run: set(null) }, { label: t('Tilt up', 'إمالة للأعلى'), run: set(45) }, { label: t('Tilt down', 'إمالة للأسفل'), run: set(-45) }, { label: t('Rotate up', 'تدوير للأعلى'), run: set(90) }, { label: t('Rotate down', 'تدوير للأسفل'), run: set(-90) }]);
}

// ---- format cells ------------------------------------------------------------------------------------------------------------------------------------
export function formatCells(app, tab = 'number') {
  const base = { ...app.activeStyle() }; const draft = { ...base }; const changed = new Set();
  const set = (k, v) => { if (v === '' || v === false) v = null; draft[k] = v; changed.add(k); preview(); };
  const tabs = [['number', t('Number', 'الأرقام')], ['align', t('Alignment', 'المحاذاة')], ['font', t('Font', 'الخط')], ['border', t('Borders', 'الحدود')], ['fill', t('Fill', 'التعبئة')]];
  const pages = {}; const head = el('div', { class: 'tabs', role: 'tablist' }); const holder = el('div', { class: 'tab-body' });
  const prev = el('div', { class: 'fc-preview' }, el('span', { class: 'fc-sample' }));
  const sample = prev.firstChild; const a = app.sel.active; const cell = app.sheet.getCell(a.r, a.c); const sampleVal = cell && cell.v !== null && cell.v !== undefined ? cell.v : 1234.5;
  function preview() {
    const nf = draft.nf || 'General'; const r = formatValue(sampleVal, nf, { maxLen: 20 });
    sample.textContent = r.text || '—'; sample.style.cssText = `font:${draft.i ? 'italic ' : ''}${draft.b ? '700 ' : '400 '}${Math.round((draft.sz || 11) * 96 / 72)}px ${fontStack(draft.fn)};color:${draft.c || r.color || 'var(--ink)'};background:${draft.bg || 'transparent'};text-decoration:${[draft.u ? 'underline' : '', draft.st ? 'line-through' : ''].join(' ')};text-align:${{ l: 'left', c: 'center', r: 'right', j: 'justify' }[draft.ha] || 'start'}`;
  }
  // number page
  const cats = [['general', t('General', 'عام'), 'General'], ['number', t('Number', 'رقم'), '#,##0.00'], ['currency', t('Currency', 'عملة'), '"$"#,##0.00'], ['accounting', t('Accounting', 'محاسبي'), FORMATS.accounting], ['percent', t('Percentage', 'نسبة مئوية'), '0.00%'], ['date', t('Date', 'تاريخ'), 'yyyy-mm-dd'], ['time', t('Time', 'وقت'), 'h:mm AM/PM'], ['fraction', t('Fraction', 'كسر'), '# ?/?'], ['scientific', t('Scientific', 'علمي'), '0.00E+00'], ['text', t('Text', 'نص'), '@'], ['custom', t('Custom', 'مخصص'), null]];
  const presets = {
    number: ['#,##0.00', '#,##0', '0.00', '0', '#,##0.00;[Red]-#,##0.00', '#,##0;(#,##0)'], currency: ['"$"#,##0.00', '#,##0.00" ر.س"', '"€"#,##0.00', '"£"#,##0.00', '#,##0.00" د.إ"', '#,##0.000" د.ك"', '"ج.م" #,##0.00'], accounting: [FORMATS.accounting],
    percent: ['0%', '0.0%', '0.00%'], date: ['yyyy-mm-dd', 'm/d/yyyy', 'dd/mm/yyyy', 'd mmm yyyy', 'dddd, mmmm d, yyyy', '[$-ar]dd/mm/yyyy', '[$-ar]dddd d mmmm yyyy', '[$-hijri]dd/mm/yyyy', '[$-hijri][$-ar]d mmmm yyyy', '[$-hijri]yyyy/mm/dd'], time: ['h:mm AM/PM', 'hh:mm', 'hh:mm:ss', 'h:mm:ss AM/PM', '[h]:mm:ss', 'yyyy-mm-dd hh:mm'], fraction: ['# ?/?', '# ??/??', '?/?'], scientific: ['0.00E+00', '0.0E+00'],
  };
  const numPage = el('div', { class: 'fc-num' });
  const catList = el('div', { class: 'fc-cats', role: 'listbox' }); const opts = el('div', { class: 'fc-opts' });
  const code = el('input', { class: 'input', type: 'text', dir: 'ltr', 'aria-label': t('Format code', 'رمز التنسيق'), value: draft.nf || 'General', style: { fontFamily: 'var(--mono)' } });
  code.addEventListener('input', () => { set('nf', code.value === 'General' ? null : code.value); syncCat(false); });
  let curCat = categoryOf(draft.nf);
  function syncCat(redraw = true) { curCat = categoryOf(draft.nf || 'General'); [...catList.children].forEach(b => b.setAttribute('aria-selected', String(b.dataset.cat === curCat))); if (redraw) drawOpts(); }
  function drawOpts() {
    opts.replaceChildren();
    const list = presets[curCat];
    if (list) { opts.append(el('div', { class: 'lbl', text: t('Examples', 'أمثلة') })); const sv = typeof sampleVal === 'number' ? sampleVal : 45292.5; for (const p of list) opts.append(el('button', { class: 'fc-ex' + ((draft.nf || '') === p ? ' on' : ''), type: 'button', onclick: () => { set('nf', p); code.value = p; drawOpts(); } }, el('span', { class: 'fc-ex-v', text: formatValue(curCat === 'date' || curCat === 'time' ? 45292.5625 : sv, p, { maxLen: 20 }).text }), el('span', { class: 'fc-ex-c', dir: 'ltr', text: p.length > 36 ? p.slice(0, 35) + '…' : p }))); }
    else if (curCat === 'general') opts.append(el('p', { class: 'muted', text: t('General shows numbers as you typed them.', 'التنسيق العام يعرض الأرقام كما كتبتها.') }));
    else if (curCat === 'text') opts.append(el('p', { class: 'muted', text: t('Text cells show exactly what you type, including leading zeros.', 'خلايا النص تعرض ما تكتبه كما هو، بما في ذلك الأصفار في البداية.') }));
    else opts.append(el('p', { class: 'muted', text: t('Write a format code below. Examples: 0.00, #,##0, yyyy-mm-dd, [Red]0.', 'اكتب رمز تنسيق أدناه. أمثلة: 0.00، ‎#,##0، yyyy-mm-dd، ‎[Red]0.') }));
    const arab = el('label', { class: 'check-row' }, el('input', { type: 'checkbox', checked: /\[\$-arab\]/.test(draft.nf || '') ? true : null, onchange: ev => { let nf = (draft.nf || 'General').replace('[$-arab]', ''); if (ev.target.checked) nf = '[$-arab]' + (nf === 'General' ? '#,##0.##' : nf); set('nf', nf); code.value = nf; } }), t('Arabic-Indic digits (٠١٢٣)', 'الأرقام العربية (٠١٢٣)'));
    opts.append(arab);
  }
  for (const [id, label, def] of cats) catList.append(el('button', { class: 'fc-cat', type: 'button', role: 'option', 'aria-selected': String(id === curCat), dataset: { cat: id }, onclick: () => { if (def !== null) { set('nf', def === 'General' ? null : def); code.value = def; } curCat = id; syncCat(); } }, label));
  numPage.append(catList, el('div', { class: 'fc-right' }, opts, el('div', { class: 'field' }, el('label', { text: t('Format code', 'رمز التنسيق') }), code)));
  pages.number = numPage; drawOpts();
  // alignment
  const al = el('div', { class: 'fc-pad' });
  const seg = (key, items) => el('div', { class: 'seg', role: 'group' }, ...items.map(([v, l]) => { const b = el('button', { type: 'button', 'aria-pressed': String((draft[key] || null) === v), text: l, onclick: () => { set(key, v); [...b.parentNode.children].forEach(x => x.setAttribute('aria-pressed', String(x === b))); } }); return b; }));
  al.append(el('div', { class: 'field' }, el('div', { class: 'lbl', text: t('Horizontal', 'أفقي') }), seg('ha', [[null, t('Auto', 'تلقائي')], ['l', t('Left', 'يسار')], ['c', t('Center', 'وسط')], ['r', t('Right', 'يمين')], ['j', t('Justify', 'ضبط')]])),
    el('div', { class: 'field' }, el('div', { class: 'lbl', text: t('Vertical', 'رأسي') }), seg('va', [['t', t('Top', 'أعلى')], ['m', t('Middle', 'وسط')], [null, t('Bottom', 'أسفل')]])),
    el('div', { class: 'row' }, el('label', { class: 'check-row grow' }, el('input', { type: 'checkbox', checked: draft.wr ? true : null, onchange: e => set('wr', e.target.checked) }), t('Wrap text', 'التفاف النص')), el('label', { class: 'check-row grow' }, el('input', { type: 'checkbox', checked: draft.sh ? true : null, onchange: e => set('sh', e.target.checked) }), t('Shrink to fit', 'تصغير ليلائم'))),
    el('div', { class: 'row' }, el('div', { class: 'field grow' }, el('label', { text: t('Indent', 'مسافة بادئة') }), el('input', { class: 'input', type: 'number', min: 0, max: 15, value: draft.ind || 0, onchange: e => set('ind', +e.target.value || null) })), el('div', { class: 'field grow' }, el('label', { text: t('Rotation (degrees)', 'التدوير (درجات)') }), el('input', { class: 'input', type: 'number', min: -90, max: 90, value: draft.rot || 0, onchange: e => set('rot', +e.target.value || null) }))),
    el('div', { class: 'field' }, el('div', { class: 'lbl', text: t('Text direction', 'اتجاه النص') }), seg('dir', [[null, t('Automatic', 'تلقائي')], ['ltr', t('Left to right', 'من اليسار لليمين')], ['rtl', t('Right to left', 'من اليمين لليسار')]])));
  pages.align = al;
  // font
  const fp = el('div', { class: 'fc-pad' });
  const fontSel = el('select', { class: 'select', 'aria-label': t('Font', 'الخط') }, ...FONT_CHOICES.map(f => el('option', { value: f, text: f === 'Plex' ? t('Default (IBM Plex)', 'الافتراضي (IBM Plex)') : f, selected: (draft.fn || 'Plex') === f ? true : null, style: { fontFamily: fontStack(f) } })));
  fontSel.addEventListener('change', () => set('fn', fontSel.value === 'Plex' ? null : fontSel.value));
  const colorBtn = (key, label, none) => { const b = el('button', { class: 'btn', type: 'button', onclick: () => pickColor(b, { current: draft[key], none, noneLabel: t('Automatic', 'تلقائي'), recent: getRecent(), keep: true, level: 1, onPick: c => { set(key, c); b.firstChild.style.background = c || 'transparent'; b.firstChild.classList.toggle('none', !c); } }) }, el('span', { class: 'swatch-dot' + (draft[key] ? '' : ' none'), style: { background: draft[key] || 'transparent' } }), label); return b; };
  fp.append(el('div', { class: 'row' }, el('div', { class: 'field grow' }, el('label', { text: t('Font', 'الخط') }), fontSel), el('div', { class: 'field', style: { width: '90px' } }, el('label', { text: t('Size', 'الحجم') }), el('input', { class: 'input', type: 'number', min: 4, max: 400, value: draft.sz || 11, onchange: e => set('sz', +e.target.value === 11 ? null : +e.target.value) }))),
    el('div', { class: 'row', style: { flexWrap: 'wrap' } }, ...[['b', t('Bold', 'غامق')], ['i', t('Italic', 'مائل')], ['st', t('Strikethrough', 'يتوسطه خط')]].map(([k, l]) => el('label', { class: 'check-row' }, el('input', { type: 'checkbox', checked: draft[k] ? true : null, onchange: e => set(k, e.target.checked) }), l)), el('label', { class: 'check-row' }, el('input', { type: 'checkbox', checked: draft.u ? true : null, onchange: e => set('u', e.target.checked ? 1 : null) }), t('Underline', 'تسطير'))),
    el('div', { class: 'row' }, colorBtn('c', t('Text colour', 'لون النص'), true)));
  pages.font = fp;
  // borders
  const bp = el('div', { class: 'fc-pad' });
  const sides = [['bt', t('Top', 'أعلى')], ['bb', t('Bottom', 'أسفل')], ['bl', t('Left', 'يسار')], ['br', t('Right', 'يمين')]];
  const bstyle = { style: 'thin', color: null }; const bsel = el('select', { class: 'select' }, ...['thin', 'medium', 'thick', 'dashed', 'dotted', 'double'].map(s => el('option', { value: s, text: { thin: t('Thin', 'رفيع'), medium: t('Medium', 'متوسط'), thick: t('Thick', 'سميك'), dashed: t('Dashed', 'متقطع'), dotted: t('Dotted', 'منقط'), double: t('Double', 'مزدوج') }[s] })));
  bsel.addEventListener('change', () => { bstyle.style = bsel.value; });
  const bbtn = {}; const sw = el('div', { class: 'bp-box' });
  for (const [k, l] of sides) { const b = el('button', { class: 'bp-side bp-' + k, type: 'button', 'aria-pressed': String(!!draft[k]), text: l, onclick: () => { const on = !draft[k]; set(k, on ? JSON.stringify({ s: bstyle.style, c: bstyle.color }) : null); b.setAttribute('aria-pressed', String(on)); } }); bbtn[k] = b; sw.append(b); }
  const presetRow = el('div', { class: 'row' }, el('button', { class: 'btn small', type: 'button', text: t('None', 'بلا'), onclick: () => { for (const [k] of sides) { set(k, null); bbtn[k].setAttribute('aria-pressed', 'false'); } } }), el('button', { class: 'btn small', type: 'button', text: t('Box', 'مربع'), onclick: () => { for (const [k] of sides) { set(k, JSON.stringify({ s: bstyle.style, c: bstyle.color })); bbtn[k].setAttribute('aria-pressed', 'true'); } } }));
  bp.append(el('div', { class: 'row' }, el('div', { class: 'field grow' }, el('label', { text: t('Line style', 'نمط الخط') }), bsel), (() => { const b = el('button', { class: 'btn', type: 'button', onclick: () => pickColor(b, { current: bstyle.color, none: true, noneLabel: t('Automatic', 'تلقائي'), keep: true, level: 1, onPick: c => { bstyle.color = c; b.firstChild.style.background = c || 'var(--ink)'; } }) }, el('span', { class: 'swatch-dot', style: { background: 'var(--ink)' } }), t('Colour', 'اللون')); return b; })()), presetRow, sw, el('p', { class: 'muted', text: t('Choose a style and colour, then press the sides to switch them on or off.', 'اختر النمط واللون ثم اضغط الجوانب لتفعيلها أو إلغائها.') }));
  pages.border = bp;
  // fill
  const fl = el('div', { class: 'fc-pad' }); fl.append(el('div', { class: 'row' }, colorBtn('bg', t('Fill colour', 'لون التعبئة'), true)), el('div', { class: 'cp-grid wide' }, ...[].concat(...[['#FFF3C4', '#FFE08A', '#FFD0B8', '#FFC9D6', '#E6D4F5', '#CFE3FF', '#C9F0E1', '#D8EFC4', '#E8E2D4', '#D0D5D9']]).map(c => el('button', { class: 'cp-sw', type: 'button', style: { background: c }, 'aria-label': c, onclick: () => set('bg', c) }))));
  pages.fill = fl;
  for (const [id, label] of tabs) head.append(el('button', { class: 'tab', type: 'button', role: 'tab', 'aria-selected': String(id === tab), dataset: { tab: id }, onclick: () => show(id) }, label));
  function show(id) { [...head.children].forEach(b => b.setAttribute('aria-selected', String(b.dataset.tab === id))); holder.replaceChildren(pages[id]); }
  show(tab); preview();
  dialog({ icon: 'sliders', title: t('Format cells', 'تنسيق الخلايا'), wide: true, body: el('div', { class: 'fc' }, head, holder, prev), buttons: [{ label: t('Cancel', 'إلغاء') }, { label: t('Apply', 'تطبيق'), primary: true, run: () => { const patch = {}; for (const k of changed) patch[k] = draft[k]; if (Object.keys(patch).length) app.format(patch); } }] });
}

// ---- conditional formatting --------------------------------------------------------------------------------------------------------------------------
export function conditionalFormatting(app) {
  const sheet = app.sheet; const body = el('div', { class: 'cf' }); let editing = null;
  const rangeLabel = r => (r.ranges || []).map(g => rangeName(g.r1, g.c1, g.r2, g.c2)).join(', ');
  const ruleText = r => ({ cellIs: t('Cell value', 'قيمة الخلية'), expression: t('Formula', 'صيغة'), containsText: t('Text contains', 'النص يحتوي'), notContainsText: t('Text does not contain', 'النص لا يحتوي'), beginsWith: t('Text begins with', 'النص يبدأ بـ'), endsWith: t('Text ends with', 'النص ينتهي بـ'), duplicateValues: t('Duplicate values', 'قيم مكررة'), uniqueValues: t('Unique values', 'قيم فريدة'), top10: t('Top / bottom', 'الأعلى / الأدنى'), aboveAverage: t('Above / below average', 'أعلى / أدنى من المتوسط'), colorScale: t('Colour scale', 'تدرج لوني'), dataBar: t('Data bar', 'شريط بيانات'), iconSet: t('Icon set', 'مجموعة أيقونات'), containsBlanks: t('Is blank', 'فارغة'), containsErrors: t('Has an error', 'بها خطأ') }[r.type] || r.type);
  function list() {
    body.replaceChildren(); const rules = sheet.cf;
    body.append(el('div', { class: 'cf-head' }, el('span', { class: 'muted', text: rules.length ? (rules.length === 1 ? t('1 rule on this sheet', 'قاعدة واحدة في هذه الورقة') : t(`${rules.length} rules on this sheet`, `${rules.length} قواعد في هذه الورقة`)) : t('No rules yet. Rules colour cells automatically from their values.', 'لا توجد قواعد بعد. القواعد تلوّن الخلايا تلقائياً بحسب قيمها.') }), el('button', { class: 'btn primary small', type: 'button', onclick: () => form(null), text: t('Add rule', 'إضافة قاعدة') })));
    const ul = el('div', { class: 'cf-list' });
    rules.forEach((r, i) => ul.append(el('div', { class: 'cf-item' }, el('span', { class: 'cf-prev', style: { background: r.dxf && r.dxf.bg || (r.colors ? `linear-gradient(90deg, ${r.colors.join(',')})` : r.type === 'dataBar' ? r.color : 'var(--paper-3)'), color: r.dxf && r.dxf.c || 'inherit', fontWeight: r.dxf && r.dxf.b ? 700 : 400 }, text: 'Aa' }), el('div', { class: 'grow' }, el('b', { text: ruleText(r) + (r.formulas && r.formulas[0] ? ': ' + r.formulas.join(' / ') : r.text ? ': ' + r.text : '') }), el('div', { class: 'muted', text: rangeLabel(r) })), el('button', { class: 'btn icon quiet', type: 'button', 'aria-label': t('Edit', 'تعديل'), onclick: () => form(i), html: icon('sliders') }), el('button', { class: 'btn icon quiet', type: 'button', 'aria-label': t('Delete', 'حذف'), onclick: () => { app.doc.structural('Delete rule', () => sheet.cf.splice(i, 1)); list(); }, html: icon('trash') }))));
    body.append(ul);
  }
  function form(idx) {
    const src = idx === null ? null : sheet.cf[idx]; const g = normRange(app.sel.last);
    const rule = src ? JSON.parse(JSON.stringify(src)) : { id: 'cf' + Math.random().toString(36).slice(2, 7), ranges: app.ranges.map(normRange), type: 'cellIs', op: 'greaterThan', formulas: ['0'], dxf: { bg: '#FFE08A', c: '#7A4B00' } };
    body.replaceChildren();
    const types = [['cellIs', t('Cell value is…', 'قيمة الخلية…')], ['containsText', t('Text contains…', 'النص يحتوي…')], ['beginsWith', t('Text begins with…', 'النص يبدأ بـ…')], ['endsWith', t('Text ends with…', 'النص ينتهي بـ…')], ['duplicateValues', t('Duplicate values', 'قيم مكررة')], ['uniqueValues', t('Unique values', 'قيم فريدة')], ['containsBlanks', t('Is blank', 'فارغة')], ['containsErrors', t('Has an error', 'بها خطأ')], ['top10', t('Top / bottom N', 'الأعلى / الأدنى N')], ['aboveAverage', t('Above / below average', 'أعلى / أدنى من المتوسط')], ['expression', t('Custom formula', 'صيغة مخصصة')], ['colorScale', t('Colour scale', 'تدرج لوني')], ['dataBar', t('Data bar', 'شريط بيانات')], ['iconSet', t('Icon set', 'مجموعة أيقونات')]];
    const typeSel = el('select', { class: 'select' }, ...types.map(([v, l]) => el('option', { value: v, text: l, selected: v === rule.type ? true : null })));
    const rng = el('input', { class: 'input', type: 'text', dir: 'ltr', value: rangeLabel(rule), 'aria-label': t('Apply to range', 'تطبيق على النطاق') });
    const dyn = el('div', { class: 'cf-dyn' }); const fmt = el('div', { class: 'cf-fmt' });
    const ops = [['greaterThan', t('is greater than', 'أكبر من')], ['lessThan', t('is less than', 'أصغر من')], ['greaterThanOrEqual', t('is at least', 'أكبر من أو يساوي')], ['lessThanOrEqual', t('is at most', 'أصغر من أو يساوي')], ['equal', t('is equal to', 'يساوي')], ['notEqual', t('is not equal to', 'لا يساوي')], ['between', t('is between', 'بين')], ['notBetween', t('is not between', 'ليس بين')]];
    function draw() {
      dyn.replaceChildren(); fmt.replaceChildren(); const ty = rule.type;
      const inp = (i, ph) => el('input', { class: 'input', type: 'text', dir: 'auto', placeholder: ph || '', value: (rule.formulas && rule.formulas[i]) || '', oninput: e => { rule.formulas = rule.formulas || []; rule.formulas[i] = e.target.value; } });
      if (ty === 'cellIs') { const opSel = el('select', { class: 'select', onchange: e => { rule.op = e.target.value; draw(); } }, ...ops.map(([v, l]) => el('option', { value: v, text: l, selected: v === rule.op ? true : null }))); dyn.append(opSel, inp(0, t('Value or formula', 'قيمة أو صيغة'))); if (/between/i.test(rule.op)) dyn.append(inp(1, t('and', 'و'))); }
      else if (/containsText|beginsWith|endsWith|notContainsText/.test(ty)) dyn.append(el('input', { class: 'input', type: 'text', dir: 'auto', value: rule.text || '', placeholder: t('Text', 'النص'), oninput: e => { rule.text = e.target.value; } }));
      else if (ty === 'top10') { dyn.append(el('select', { class: 'select', onchange: e => { rule.bottom = e.target.value === 'bottom'; } }, el('option', { value: 'top', text: t('Top', 'الأعلى'), selected: !rule.bottom ? true : null }), el('option', { value: 'bottom', text: t('Bottom', 'الأدنى'), selected: rule.bottom ? true : null })), el('input', { class: 'input', type: 'number', min: 1, value: rule.rank || 10, style: { width: '90px' }, oninput: e => { rule.rank = +e.target.value || 10; } }), el('label', { class: 'check-row' }, el('input', { type: 'checkbox', checked: rule.percent ? true : null, onchange: e => { rule.percent = e.target.checked; } }), t('percent', 'نسبة مئوية'))); }
      else if (ty === 'aboveAverage') dyn.append(el('select', { class: 'select', onchange: e => { rule.aboveAverage = e.target.value; } }, el('option', { value: '1', text: t('Above average', 'أعلى من المتوسط'), selected: rule.aboveAverage !== '0' ? true : null }), el('option', { value: '0', text: t('Below average', 'أدنى من المتوسط'), selected: rule.aboveAverage === '0' ? true : null })));
      else if (ty === 'expression') dyn.append(inp(0, t('=A1>10 (written for the first cell of the range)', '=A1>10 (مكتوبة للخلية الأولى في النطاق)')), el('p', { class: 'muted', text: t('Use references relative to the first cell of the range. The formula must give TRUE to colour the cell.', 'استخدم مراجع نسبية للخلية الأولى في النطاق. يجب أن تُرجع الصيغة صح لتلوين الخلية.') }));
      if (ty === 'colorScale') {
        const presets = [[t('Green – Yellow – Red', 'أخضر – أصفر – أحمر'), ['#63BE7B', '#FFEB84', '#F8696B']], [t('Red – Yellow – Green', 'أحمر – أصفر – أخضر'), ['#F8696B', '#FFEB84', '#63BE7B']], [t('White – Green', 'أبيض – أخضر'), ['#FFFFFF', '#63BE7B']], [t('White – Blue', 'أبيض – أزرق'), ['#FFFFFF', '#5A8AC6']], [t('Blue – White – Red', 'أزرق – أبيض – أحمر'), ['#5A8AC6', '#FCFCFF', '#F8696B']]];
        if (!rule.colors) { rule.colors = presets[0][1]; rule.cfvo = [{ type: 'min' }, { type: 'percentile', val: '50' }, { type: 'max' }]; }
        fmt.append(...presets.map(([l, cs]) => el('button', { class: 'cf-scale' + (JSON.stringify(cs) === JSON.stringify(rule.colors) ? ' on' : ''), type: 'button', title: l, onclick: () => { rule.colors = cs; rule.cfvo = cs.length === 3 ? [{ type: 'min' }, { type: 'percentile', val: '50' }, { type: 'max' }] : [{ type: 'min' }, { type: 'max' }]; draw(); }, style: { background: `linear-gradient(90deg,${cs.join(',')})` } })));
      } else if (ty === 'dataBar') { rule.color = rule.color || '#2F7D5B'; rule.cfvo = [{ type: 'min' }, { type: 'max' }]; fmt.append(...['#2F7D5B', '#3F6FB5', '#D9822B', '#B3445A', '#7A5CA8', '#2E9CA6'].map(c => el('button', { class: 'cp-sw' + (rule.color === c ? ' on' : ''), type: 'button', style: { background: c }, 'aria-label': c, onclick: () => { rule.color = c; draw(); } }))); }
      else if (ty === 'iconSet') { rule.iconSet = rule.iconSet || '3TrafficLights1'; const n = ICON_SETS[rule.iconSet]; rule.cfvo = Array.from({ length: n }, (_, i) => ({ type: 'percent', val: String(Math.round(100 * i / n)), gte: true })); const sel = el('select', { class: 'select', onchange: e => { rule.iconSet = e.target.value; draw(); } }, ...Object.keys(ICON_SETS).map(k => el('option', { value: k, text: k.replace(/(\d)/, '$1 ').replace(/([a-z])([A-Z])/g, '$1 $2'), selected: k === rule.iconSet ? true : null }))); fmt.append(sel, el('label', { class: 'check-row' }, el('input', { type: 'checkbox', checked: rule.reverse ? true : null, onchange: e => { rule.reverse = e.target.checked; } }), t('Reverse order', 'عكس الترتيب'))); }
      else {
        rule.dxf = rule.dxf || { bg: '#FFE08A', c: '#7A4B00' };
        const mk = (key, label) => { const b = el('button', { class: 'btn small', type: 'button', onclick: () => pickColor(b, { current: rule.dxf[key], none: true, keep: true, level: 1, onPick: c => { if (c) rule.dxf[key] = c; else delete rule.dxf[key]; b.firstChild.style.background = c || 'transparent'; sampleEl(); } }) }, el('span', { class: 'swatch-dot', style: { background: rule.dxf[key] || 'transparent' } }), label); return b; };
        const sampleBox = el('span', { class: 'cf-sample', text: 'AaBb 123' }); const sampleEl = () => { sampleBox.style.background = rule.dxf.bg || 'transparent'; sampleBox.style.color = rule.dxf.c || 'inherit'; sampleBox.style.fontWeight = rule.dxf.b ? 700 : 400; sampleBox.style.fontStyle = rule.dxf.i ? 'italic' : 'normal'; sampleBox.style.textDecoration = [rule.dxf.u ? 'underline' : '', rule.dxf.st ? 'line-through' : ''].join(' '); }; sampleEl();
        const presets = [['#FFC7CE', '#9C0006'], ['#FFEB9C', '#7A5200'], ['#C6EFCE', '#006100'], ['#BDD7EE', '#1F4E79'], ['#E4DFEC', '#3F3151'], ['#F4B183', '#5A2A00']];
        fmt.append(el('div', { class: 'row', style: { flexWrap: 'wrap' } }, mk('bg', t('Fill', 'التعبئة')), mk('c', t('Text', 'النص')), ...[['b', t('Bold', 'غامق')], ['i', t('Italic', 'مائل')], ['u', t('Underline', 'تسطير')], ['st', t('Strike', 'شطب')]].map(([k, l]) => el('label', { class: 'check-row' }, el('input', { type: 'checkbox', checked: rule.dxf[k] ? true : null, onchange: e => { rule.dxf[k] = e.target.checked || undefined; if (!e.target.checked) delete rule.dxf[k]; sampleEl(); } }), l))), el('div', { class: 'row' }, ...presets.map(([bg, c]) => el('button', { class: 'cf-preset', type: 'button', style: { background: bg, color: c }, onclick: () => { rule.dxf.bg = bg; rule.dxf.c = c; draw(); }, text: 'Aa' })), sampleBox));
      }
    }
    typeSel.addEventListener('change', () => { rule.type = typeSel.value; if (rule.type === 'cellIs' && !rule.formulas) rule.formulas = ['0']; if (!['colorScale', 'dataBar', 'iconSet'].includes(rule.type)) { rule.dxf = rule.dxf || { bg: '#FFE08A', c: '#7A4B00' }; } draw(); });
    draw();
    body.append(el('div', { class: 'field' }, el('label', { text: t('Apply to range', 'تطبيق على النطاق') }), rng), el('div', { class: 'field' }, el('label', { text: t('Format cells if…', 'نسّق الخلايا إذا…') }), typeSel), dyn, el('div', { class: 'field' }, el('label', { text: t('Formatting', 'التنسيق') }), fmt),
      el('div', { class: 'row', style: { justifyContent: 'flex-end' } }, el('button', { class: 'btn', type: 'button', text: t('Back', 'رجوع'), onclick: list }), el('button', { class: 'btn primary', type: 'button', text: t('Save rule', 'حفظ القاعدة'), onclick: () => {
        const rs = rng.value.split(/[,;\s]+/).map(s => parseRange(s.replace(/^.*!/, ''))).filter(Boolean); if (!rs.length) { toast(t('Enter a valid range, like A1:D20.', 'أدخل نطاقاً صحيحاً مثل A1:D20.'), { kind: 'bad' }); return; }
        rule.ranges = rs; if (rule.type === 'cellIs') { rule.formulas = (rule.formulas || ['0']).map(x => String(x).replace(/^=/, '')); }
        if (rule.type === 'expression') rule.formulas = [String(rule.formulas && rule.formulas[0] || '').replace(/^=/, '')];
        if (rule.type === 'duplicateValues' || rule.type === 'uniqueValues' || rule.type === 'containsBlanks' || rule.type === 'containsErrors' || rule.type === 'aboveAverage' || rule.type === 'top10') rule.formulas = [];
        rule.priority = idx === null ? sheet.cf.length + 1 : rule.priority;
        app.doc.structural(idx === null ? 'Add rule' : 'Edit rule', () => { if (idx === null) sheet.cf.push(rule); else sheet.cf[idx] = rule; }); list();
      } })));
    void g;
  }
  list(); dialog({ icon: 'spark', title: t('Conditional formatting', 'التنسيق الشرطي'), body, wide: true, buttons: [{ label: t('Done', 'تم'), primary: true }], cls: 'cf-dialog' });
}

export function alternatingColors(app) {
  const styles = [[t('Green', 'أخضر'), '#1B7A53', '#E6F2EC'], [t('Blue', 'أزرق'), '#2D5FA8', '#E7EEF8'], [t('Amber', 'كهرماني'), '#B8620A', '#FBEFDF'], [t('Slate', 'رمادي'), '#3C4F58', '#EDEFF0'], [t('Plum', 'برقوقي'), '#6B3E8C', '#F1EAF6']];
  const body = el('div', { class: 'alt' }); let choice = 0; let header = true;
  const row = el('div', { class: 'alt-list' });
  styles.forEach(([n, h, b], i) => row.append(el('button', { class: 'alt-card', type: 'button', 'aria-pressed': String(i === 0), onclick: ev => { choice = i; [...row.children].forEach(x => x.setAttribute('aria-pressed', 'false')); ev.currentTarget.setAttribute('aria-pressed', 'true'); } }, el('span', { class: 'alt-h', style: { background: h } }), el('span', { class: 'alt-b', style: { background: b } }), el('span', { class: 'alt-b' }), el('span', { class: 'alt-b', style: { background: b } }), el('b', { text: n }))));
  body.append(row, el('label', { class: 'check-row' }, el('input', { type: 'checkbox', checked: true, onchange: e => { header = e.target.checked; } }), t('First row is a header', 'الصف الأول ترويسة')));
  dialog({ icon: 'table', title: t('Alternating colours', 'ألوان متناوبة'), body, buttons: [{ label: t('Cancel', 'إلغاء') }, { label: t('Apply', 'تطبيق'), primary: true, run: () => {
    const [, h, b] = styles[choice]; const g = normRange(app.sel.last); const rg = (g.r1 === g.r2 && g.c1 === g.c2) ? (app.sel.region() || g) : g; const sheet = app.sheet;
    const first = rg; app.doc.run('Alternating colours', () => {
      if (header) app.doc.styleRange(sheet, [{ ...rg, r2: rg.r1 }], { bg: h, c: '#FFFFFF', b: true }, 'Header');
    });
    app.doc.structural('Alternating colours', () => { const start = header ? rg.r1 + 1 : rg.r1; sheet.cf.push({ id: 'alt' + Date.now(), ranges: [{ r1: start, c1: rg.c1, r2: rg.r2, c2: rg.c2 }], type: 'expression', formulas: [`MOD(ROW()-${start + 1},2)=1`], dxf: { bg: b }, priority: sheet.cf.length + 1 }); });
    void first; } }] });
}

// ---- chart editor panel ----------------------------------------------------------------------------------------------------------------------------------
export function chartPanel(app, ch) {
  ch = ch || (app.objects.selected && app.objects.selected.kind === 'chart' ? app.objects.selected.o : app.sheet.charts[app.sheet.charts.length - 1]); if (!ch) { toast(t('Select a chart first.', 'حدّد رسماً بيانياً أولاً.')); return; }
  const host = app.dom.panel;
  const previousTab = host.chart?.id === ch.id ? host.dataset.tab : null;
  host.hidden = false; app.dom.app.classList.add('has-panel'); host.replaceChildren();
  const commit = (label, fn) => {
    if (app.sheet.charts.includes(ch)) app.doc.editObject(app.sheet, ch, label, fn);
  };
  const types = [['column', 'chart', t('Column', 'أعمدة')], ['bar', 'barH', t('Bar', 'أشرطة')], ['line', 'chartLine', t('Line', 'خطي')], ['area', 'area', t('Area', 'مساحة')], ['pie', 'chartPie', t('Pie', 'دائري')], ['donut', 'donut', t('Donut', 'حلقي')], ['scatter', 'scatter', t('Scatter', 'نقطي')], ['map', 'globe', t('Map', 'خريطة')]];
  const close = el('button', { class: 'btn icon quiet', type: 'button', 'aria-label': t('Close', 'إغلاق'), onclick: () => { host.hidden = true; host.chart = host.syncSize = null; host.replaceChildren(); app.dom.app.classList.remove('has-panel'); setTimeout(() => app.grid.resize(), 0); }, html: icon('close') });
  const typeRow = el('div', { class: 'ch-types' }, ...types.map(([v, ic, l]) => el('button', { class: 'ch-type', type: 'button', 'aria-pressed': String(ch.type === v), title: l, onclick: ev => { commit('Chart type', () => { ch.type = v; if (v === 'pie' || v === 'donut') ch.legend = ch.legend === 'none' ? 'right' : ch.legend; }); mapHint.hidden = v !== 'map'; [...typeRow.children].forEach(b => b.setAttribute('aria-pressed', 'false')); ev.currentTarget.setAttribute('aria-pressed', 'true'); } }, el('span', { html: icon(ic, '', 22) }), el('small', { text: l }))));
  const mapHint = el('p', { class: 'ch-hint', hidden: ch.type !== 'map', text: t('Put country names or ISO codes in the category range. Excel has no map chart, so the data is saved there as columns.', 'ضع أسماء الدول أو رموزها الدولية في نطاق الفئات. لا يدعم Excel رسم الخرائط، فتُحفظ البيانات هناك كأعمدة.') });
  const field = (label, node) => el('label', { class: 'field' }, el('span', { text: label }), node);
  const title = el('input', { class: 'input', type: 'text', dir: 'auto', value: ch.title || '', placeholder: t('Chart title', 'عنوان الرسم') }); title.addEventListener('change', () => commit('Chart title', () => { ch.title = title.value; }));
  const dataSeries = el('div', { class: 'ch-series' });
  const drawSeries = () => { dataSeries.replaceChildren(...ch.series.map((s, i) => el('div', { class: 'ch-ser' }, (() => { const b = el('button', { class: 'swatch-btn', type: 'button', 'aria-label': t('Series colour', 'لون السلسلة'), style: { background: s.color || PALETTE[i % PALETTE.length] }, onclick: () => pickColor(b, { current: s.color, keep: true, level: 1, onPick: c => { commit('Series colour', () => { s.color = c; }); b.style.background = c; } }) }); return b; })(), el('input', { class: 'input', type: 'text', dir: 'ltr', value: s.vals || '', 'aria-label': t('Values range', 'نطاق القيم'), onchange: e => commit('Series data', () => { s.vals = e.target.value; }) }), el('button', { class: 'btn icon quiet', type: 'button', 'aria-label': t('Remove series', 'إزالة السلسلة'), onclick: () => { commit('Remove series', () => ch.series.splice(i, 1)); drawSeries(); }, html: icon('close', '', 16) })))); };
  drawSeries();
  const catsIn = el('input', { class: 'input', type: 'text', dir: 'ltr', value: (ch.series[0] && ch.series[0].cats) || '', placeholder: 'Sheet1!$A$2:$A$10' }); catsIn.addEventListener('change', () => commit('Chart categories', () => { for (const s of ch.series) s.cats = catsIn.value || null; }));
  const addSer = el('button', { class: 'btn small', type: 'button', text: t('Add series', 'إضافة سلسلة'), onclick: () => { const g = normRange(app.sel.last); const q = /[^A-Za-z0-9_]/.test(app.sheet.name) ? "'" + app.sheet.name.replace(/'/g, "''") + "'" : app.sheet.name; commit('Add series', () => ch.series.push({ name: '', cats: ch.series[0] && ch.series[0].cats, vals: `${q}!$${colName(g.c1)}$${g.r1 + 1}:$${colName(g.c2)}$${g.r2 + 1}` })); drawSeries(); } });
  const legend = el('select', { class: 'select', onchange: e => commit('Legend', () => { ch.legend = e.target.value; }) }, ...[['bottom', t('Bottom', 'أسفل')], ['right', t('Right', 'يمين')], ['top', t('Top', 'أعلى')], ['left', t('Left', 'يسار')], ['none', t('None', 'بلا')]].map(([v, l]) => el('option', { value: v, text: l, selected: (ch.legend || 'bottom') === v ? true : null })));
  const chk = (label, key, extra) => el('label', { class: 'check-row' }, el('input', { type: 'checkbox', checked: (key === 'grid' ? ch.grid !== false : ch[key]) ? true : null, onchange: e => commit(label, () => { ch[key] = e.target.checked; if (extra) extra(e.target.checked); }) }), label);
  const xT = el('input', { class: 'input', type: 'text', dir: 'auto', value: ch.xTitle || '', onchange: e => commit('Axis title', () => { ch.xTitle = e.target.value; }) });
  const yT = el('input', { class: 'input', type: 'text', dir: 'auto', value: ch.yTitle || '', onchange: e => commit('Axis title', () => { ch.yTitle = e.target.value; }) });
  const width = dimension('w', 200, t('Width (px)', 'العرض (بكسل)'));
  const height = dimension('h', 140, t('Height (px)', 'الارتفاع (بكسل)'));
  function dimension(key, min, label) {
    const input = el('input', { class: 'input', type: 'number', inputmode: 'numeric', 'aria-label': label, min, max: 8192, value: Math.round(ch[key]), dir: 'ltr' });
    input.onchange = () => {
      if (!Number.isFinite(input.valueAsNumber)) { input.value = Math.round(ch[key]); return; }
      const size = clamp(Math.round(input.valueAsNumber), min, 8192);
      commit('Resize chart', () => {
        if (ch.lockRatio) {
          const scale = clamp(size / ch[key], Math.max(200 / ch.w, 140 / ch.h), Math.min(8192 / ch.w, 8192 / ch.h));
          ch.w = Math.round(ch.w * scale); ch.h = Math.round(ch.h * scale);
        } else ch[key] = size;
      });
      input.value = Math.round(ch[key]);
    };
    input.onkeydown = e => { if (e.key === 'Enter') input.blur(); };
    return input;
  }
  const syncSize = () => { width.value = Math.round(ch.w); height.value = Math.round(ch.h); };
  const fit = el('button', { class: 'btn small', type: 'button', text: t('Fit to view', 'ملاءمة مساحة العرض'), onclick: () => {
    const g = app.grid, margin = 18;
    const available = g.H - g.headH - 2 * margin - (getComputedStyle(host).position === 'absolute' ? host.offsetHeight : 0);
    const scale = Math.min((g.W - g.headW - 2 * margin) / (ch.w * g.z), available / (ch.h * g.z));
    commit('Fit chart', () => {
      const ratio = clamp(scale, Math.max(200 / ch.w, 140 / ch.h), Math.min(8192 / ch.w, 8192 / ch.h));
      ch.w = Math.round(ch.w * ratio);
      ch.h = Math.round(ch.h * ratio);
      ch.anchor = app.objects.pointToAnchor(g.rtl ? g.W - g.headW - margin : g.headW + margin, g.headH + margin);
    });
  } });
  const saveChart = el('button', { type: 'button', class: 'btn small', onclick: () => {
    const svg = renderChart(app, ch, ch.w, ch.h, app.sheet);
    if (svg.includes('data-range-limit="true"')) return toast(t('Choose a smaller chart range.', 'حدّد نطاقاً أصغر للرسم.'), { kind: 'bad' });
    download((ch.title || t('Chart', 'رسم بياني')).replace(/[/\\]/g, '-') + '.svg', svg, 'image/svg+xml');
  } }, el('span', { html: icon('download', '', 16) }), t('Save SVG', 'تنزيل SVG'));
  const controls = el('div', { class: 'chart-controls' },
    el('div', { class: 'chart-dimensions' }, field(width.getAttribute('aria-label'), width), field(height.getAttribute('aria-label'), height)),
    chk(t('Lock aspect ratio', 'تثبيت نسبة الأبعاد'), 'lockRatio'),
    el('div', { class: 'chart-actions' }, fit, saveChart));
  host.chart = ch;
  host.syncSize = syncSize;
  const sections = [
    [t('Design', 'التصميم'), [typeRow, mapHint, field(t('Title', 'العنوان'), title), field(t('Legend', 'مفتاح الرسم'), legend)]],
    [t('Size', 'الحجم'), [controls]],
    [t('Data', 'البيانات'), [dataSeries, addSer, field(t('Category labels', 'تسميات الفئات'), catsIn)]],
    [t('Axes', 'المحاور'), [chk(t('Stacked', 'متراكم'), 'stacked'), chk(t('Smooth lines', 'خطوط منحنية'), 'smooth'),
      chk(t('Show gridlines', 'إظهار خطوط الشبكة'), 'grid'), field(t('Horizontal axis title', 'عنوان المحور الأفقي'), xT), field(t('Vertical axis title', 'عنوان المحور الرأسي'), yT)]],
  ];
  const body = el('div', { class: 'panel-body' });
  const nav = el('div', { class: 'chart-nav' }, ...sections.map(([label], i) =>
    el('button', { type: 'button', text: label, onclick: () => activate(i) })));
  function activate(index) {
    host.dataset.tab = index;
    [...nav.children].forEach((btn, i) => btn.setAttribute('aria-pressed', String(i === index)));
    body.replaceChildren(...sections[index][1]);
    body.scrollTop = 0;
  }
  host.append(el('header', { class: 'panel-head' }, el('h2', { text: t('Chart', 'الرسم البياني') }), close), nav, body);
  activate(Number(previousTab || 0));
  if (previousTab == null) requestAnimationFrame(() => {
    if (host.chart !== ch || host.hidden) return;
    const g = app.grid;
    g.resize();
    const mobile = getComputedStyle(host).position === 'absolute';
    const bottom = g.H - (mobile ? host.offsetHeight : 0);
    if (mobile) {
      const fitZoom = Math.min((g.W - g.headW - 28) / ch.w, (bottom - g.headH - 28) / ch.h);
      if (fitZoom < g.z) app.setZoom(Math.floor(100 * fitZoom) / 100);
    }
    const box = g.anchorRect(ch.anchor, ch.w, ch.h);
    const x = g.rtl ? g.W - box.x - box.w : box.x;
    const reveal = (start, size, lo, hi) => start - clamp(start, lo + 12, Math.max(lo + 12, hi - size - 12));
    g.scrollBy(reveal(x, box.w, g.headW, g.W), reveal(box.y, box.h, g.headH, bottom));
  });
  app.emit('panel');
}
void MAXR; void MAXC; void esc; void clamp; void isAr; void renderChart; void chartFromRange; void compileFormat;
