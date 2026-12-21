// Edit a chart's data in a local draft. Applying the dialog is one editor
// history step; Escape and Cancel discard the draft.
import * as M from './model.js';
import { t, isAr, num } from '../../sheets/js/i18n.js';
import { el } from '../../sheets/js/util.js';
import { dialog } from '../../sheets/js/ui-kit.js';
import { parseNumber } from '../../sheets/js/engine/values.js';

const colors = ['@accent', '@accent2', '@accent3', '#7A5CA8', '#2E9CA6', '#C2A02E'];
const circular = type => type === 'pie' || type === 'donut';
function initialChart() {
  return {
    type: 'column', title: '', categories: [t('January', 'يناير'), t('February', 'فبراير'), t('March', 'مارس')],
    series: [{ name: t('Series 1', 'السلسلة ١'), color: colors[0], values: [12, 19, 15] }],
    legend: 'none', grid: true, stacked: false, xTitle: '', yTitle: '',
  };
}
const label = (text, control) => el('label', { class: 'chart-field' }, el('span', { text }), control);
const makeSelect = (entries, current) => {
  const select = el('select', { class: 'input' }, entries.map(([value, text]) => el('option', { value, text })));
  select.value = current;
  return select;
};
export function chartDialog(ed, object) {
  if (object?.lock) return;
  const draft = M.clone(object?.chart || initialChart());
  const title = el('input', { class: 'input', type: 'text', maxlength: 300, dir: 'auto', value: draft.title });
  const type = makeSelect(Object.entries(M.CHART_TYPES).map(([key, names]) => [key, names[isAr() ? 1 : 0]]), draft.type);
  const legend = makeSelect([['none', t('None', 'بلا')], ['bottom', t('Bottom', 'أسفل')], ['top', t('Top', 'أعلى')], ['left', t('Left', 'يسار')], ['right', t('Right', 'يمين')]], draft.legend);
  const grid = el('input', { type: 'checkbox' }); grid.checked = draft.grid;
  const stacked = el('input', { type: 'checkbox' }); stacked.checked = draft.stacked;
  const xTitle = el('input', { class: 'input', type: 'text', maxlength: 200, dir: 'auto', value: draft.xTitle });
  const yTitle = el('input', { class: 'input', type: 'text', maxlength: 200, dir: 'auto', value: draft.yTitle });
  const data = el('div', { class: 'chart-data', role: 'region', 'aria-label': t('Chart data', 'بيانات المخطط'), tabindex: '0' });
  const error = el('p', { class: 'chart-error', role: 'alert' });
  const button = (text, run) => el('button', { type: 'button', class: 'btn small', onclick: run }, text);
  const addRow = button(t('Add category', 'إضافة فئة'), () => {
    draft.categories.push(t('Category ', 'فئة ') + num(draft.categories.length + 1));
    draft.series.forEach(s => s.values.push(null)); draw();
  });
  const removeRow = button(t('Remove last category', 'حذف آخر فئة'), () => {
    draft.categories.pop(); draft.series.forEach(s => s.values.pop());
    if (draft.pointColors) draft.pointColors.length = draft.categories.length;
    draw();
  });
  const addSeries = button(t('Add series', 'إضافة سلسلة'), () => {
    const i = draft.series.length;
    draft.series.push({ name: t('Series ', 'سلسلة ') + num(i + 1), color: colors[i % colors.length], values: draft.categories.map(() => null) }); draw();
  });
  const removeSeries = button(t('Remove last series', 'حذف آخر سلسلة'), () => { draft.series.pop(); draw(); });
  function textInput(value, name, change, numeric = false) {
    const input = el('input', { class: 'input', type: 'text', dir: numeric ? 'ltr' : 'auto', 'aria-label': name, value: value ?? '', maxlength: numeric ? 120 : 200, inputmode: numeric ? 'decimal' : 'text' });
    input.addEventListener('input', () => change(input.value));
    return input;
  }
  function draw() {
    const pie = circular(type.value);
    draft.pointColors ||= [];
    const colourInput = (value, name, change) => {
      const input = el('input', { type: 'color', value: M.resolveColor(value, ed.deck.colors), 'aria-label': name });
      input.addEventListener('input', () => change(input.value.toUpperCase()));
      return input;
    };
    const heads = draft.series.map((s, i) => {
      const name = textInput(s.name, t('Series name ', 'اسم السلسلة ') + num(i + 1), v => { s.name = v; });
      const color = pie ? null : colourInput(s.color, t('Series colour ', 'لون السلسلة ') + num(i + 1), v => { s.color = v; });
      return el('th', { scope: 'col' }, el('div', { class: 'chart-series' }, color, name));
    });
    const rows = draft.categories.map((category, i) => el('tr', {},
      el('th', { scope: 'row' }, el('div', { class: 'chart-series' },
        pie ? colourInput(draft.pointColors[i] || colors[i % colors.length], t('Category colour ', 'لون الفئة ') + num(i + 1), v => { draft.pointColors[i] = v; }) : null,
        textInput(category, t('Category ', 'الفئة ') + num(i + 1), v => { draft.categories[i] = v; }))),
      draft.series.map((s, j) => el('td', {}, textInput(s.values[i], t('Value, row ', 'القيمة، الصف ') + num(i + 1) + t(', series ', '، السلسلة ') + num(j + 1), v => { s.values[i] = v; }, true))),
    ));
    data.replaceChildren(el('table', {}, el('thead', {}, el('tr', {}, el('th', { scope: 'col', text: t('Category', 'الفئة') }), heads)), el('tbody', {}, rows)));
    addRow.disabled = draft.categories.length >= M.CHART_LIMITS.categories;
    removeRow.disabled = draft.categories.length <= 1;
    addSeries.disabled = circular(type.value) || draft.series.length >= M.CHART_LIMITS.series;
    removeSeries.disabled = draft.series.length <= 1;
    grid.disabled = circular(type.value); xTitle.disabled = yTitle.disabled = circular(type.value);
    stacked.disabled = !['column', 'bar'].includes(type.value);
  }
  type.addEventListener('change', () => {
    draw();
    error.textContent = '';
  });
  draw();
  dialog({
    title: object ? t('Edit chart', 'تحرير المخطط') : t('Insert chart', 'إدراج مخطط'), icon: 'chart', wide: true, cls: 'chart-dialog',
    body: el('div', { class: 'chart-form' },
      label(t('Chart title', 'عنوان المخطط'), title),
      el('div', { class: 'chart-options' }, label(t('Chart type', 'نوع المخطط'), type), label(t('Legend', 'وسيلة الإيضاح'), legend)),
      el('div', { class: 'chart-options' }, label(t('Horizontal axis', 'المحور الأفقي'), xTitle), label(t('Vertical axis', 'المحور الرأسي'), yTitle)),
      el('div', { class: 'chart-actions' }, el('label', {}, grid, t('Grid lines', 'خطوط الشبكة')), el('label', {}, stacked, t('Stacked series', 'سلاسل مكدّسة'))),
      data, el('div', { class: 'chart-actions' }, addRow, removeRow, addSeries, removeSeries), error),
    buttons: [{ label: t('Cancel', 'إلغاء') }, { label: object ? t('Apply', 'تطبيق') : t('Insert', 'إدراج'), primary: true, run: () => {
      if (circular(type.value) && draft.series.length !== 1) {
        error.textContent = t('Pie and doughnut charts need a single series. Remove the extra series or choose another chart type.', 'تحتاج المخططات الدائرية والحلقية إلى سلسلة واحدة. احذف السلاسل الإضافية أو اختر نوعاً آخر.');
        return false;
      }
      const series = draft.series.map(s => ({
        ...s,
        values: s.values.map(v => v == null || String(v).trim() === '' ? null : parseNumber(v)),
      }));
      if (series.some(s => s.values.some(v => v != null && (!Number.isFinite(v) || Math.abs(v) > 1e100 || circular(type.value) && v < 0)))) {
        error.textContent = circular(type.value) ? t('Enter valid, non-negative numbers for a circular chart.', 'أدخل أرقاماً صحيحة غير سالبة للمخطط الدائري.') : t('Enter valid numbers or leave the cells blank.', 'أدخل أرقاماً صحيحة أو اترك الخلايا فارغة.');
        return false;
      }
      const chart = M.cleanChart({ ...draft, title: title.value, type: type.value, legend: legend.value, grid: !grid.disabled && grid.checked, stacked: !stacked.disabled && stacked.checked, xTitle: xTitle.value, yTitle: yTitle.value, series });
      if (object) ed.patch([object.id], o => { o.chart = chart; });
      else ed.insertChart(chart);
    } }],
  });
}
