// The start screen. Same layout as the other Warraq tools: headline and two buttons on one side, a short list on the other.
import { el } from '../../sheets/js/util.js';
import { icon } from './icons.js';
import { t, isAr, ago, num } from '../../sheets/js/i18n.js';
import { listDecks, deleteDeck, loadDeck, saveDeck, newId } from './store.js';
import { TEMPLATES } from './templates.js';
import { confirmDialog, showMenu, dialog, toast } from '../../sheets/js/ui-kit.js';
import * as F from './files.js';

const symbols = { pitch: 'star', lesson: 'note', report: 'chart', event: 'calendar', blank: 'slide' };

function recentMenu(app, host, doc, open) {
  const refresh = () => renderHome(app, host);
  const failed = () => toast(t('Could not update the presentation.', 'تعذّر تحديث العرض.'), { kind: 'bad' });
  async function update(name, copy = false) {
    const record = await loadDeck(doc.id);
    if (!record) return failed();
    if (copy) { record.id = newId(); record.created = Date.now(); record.source = null; }
    record.name = name;
    record.edited = record.updated = Date.now();
    if (!await saveDeck(record)) return failed();
    refresh();
  }
  function rename() {
    const label = t('Rename', 'إعادة تسمية');
    const input = el('input', { class: 'input', type: 'text', maxlength: 120, value: doc.name, dir: 'auto', 'aria-label': label });
    dialog({ title: label, body: input, buttons: [
      { label: t('Cancel', 'إلغاء') },
      { label, primary: true, run() { if (!input.value.trim()) { input.focus(); return false; } update(input.value.trim()); } },
    ] });
  }
  return [
    { label: t('Open', 'فتح'), icon: 'open', run: open },
    { label: t('Rename', 'إعادة تسمية'), icon: 'tag', run: rename },
    { label: t('Duplicate', 'تكرار'), icon: 'dup', run: () => update(t('Copy of ', 'نسخة من ') + (doc.name || t('Untitled presentation', 'عرض بلا عنوان')), true) },
    { sep: true },
    { label: t('Delete', 'حذف'), icon: 'trash', danger: true, run: async () => {
      if (await confirmDialog(t('Delete presentation', 'حذف العرض'), t('Remove “' + doc.name + '” from this device?', 'حذف «' + doc.name + '» من هذا الجهاز؟'), t('Delete', 'حذف'), true)) {
        if (!await deleteDeck(doc.id)) return failed();
        refresh();
      }
    } },
  ];
}

export async function renderHome(app, host) {
  host.replaceChildren();
  const card = el('div', { class: 'w-card' },
    el('h1', { class: 'hero-h' }, el('span', { text: t('Presentations in', 'عروض تقديمية') }), ' ', el('em', { text: t('Arabic & English.', 'بالعربية والإنجليزية.') })),
    el('p', { class: 'w-lede', text: t('Slides that work right-to-left without extra effort. Open and save PowerPoint files, right in your browser.', 'شرائح تعمل من اليمين إلى اليسار بلا جهد إضافي. افتح ملفات PowerPoint واحفظها داخل متصفحك مباشرة.') }),
    el('div', { class: 'w-actions' },
      el('button', { class: 'btn primary big', type: 'button', onclick: () => F.pickAndOpen(app) }, el('span', { html: icon('open') }), t('Open a file', 'فتح ملف')),
      el('button', { class: 'btn big', type: 'button', onclick: () => app.create('blank') }, el('span', { html: icon('plus') }), t('New presentation', 'عرض جديد'))),
    el('p', { class: 'w-formats', text: t('Opens PPTX, PPSX and text outlines. Or drop a file here.', 'يفتح ملفات PPTX وPPSX والمخططات النصية. أو أفلت ملفاً هنا.') }),
    el('ul', { class: 'w-features', 'aria-label': t('What Minbar does', 'ما يقدمه منبر') }, ...[
      ['rtl', t('Right-to-left slides', 'شرائح من اليمين لليسار')], ['present', t('Present from any screen', 'عرض من أي شاشة')], ['table', t('Tables and shapes', 'جداول وأشكال')], ['file', t('PowerPoint files', 'ملفات PowerPoint')],
    ].map(([ic, label]) => el('li', {}, el('span', { html: icon(ic, '', 18) }), el('span', { text: label })))));
  const side = el('aside', { class: 'w-side', 'aria-labelledby': 'tplH' },
    el('h2', { id: 'tplH', text: t('Start from a template', 'ابدأ من قالب') }),
    el('ul', { class: 'w-list' }, ...TEMPLATES.filter(x => x.id !== 'blank').map(tp => el('li', {}, el('button', { class: 'w-item template', type: 'button', onclick: () => app.create(tp.id) }, el('span', { class: 'template-icon', html: icon(symbols[tp.id] || 'slide', '', 22) }), el('b', { text: isAr() ? tp.ar : tp.en }), el('span', { text: isAr() ? tp.desc.ar : tp.desc.en }), el('span', { class: 'w-go', html: icon(isAr() ? 'chevL' : 'chevR', '', 16) }))))));
  const recent = el('section', { class: 'w-recent', 'aria-labelledby': 'recH' }, el('h2', { id: 'recH', text: t('Recent', 'الأحدث') }));
  host.append(el('div', { class: 'w-wrap' }, el('div', { class: 'w-top' }, card, side), recent), el('p', { class: 'note-line w-note' }, el('span', { html: icon('lock', '', 16) }), t('Your files stay on this device.', 'ملفاتك تبقى على هذا الجهاز.')));
  const docs = await listDecks();
  if (!docs.length) recent.append(el('p', { class: 'w-empty' }, el('span', { class: 'w-empty-ic', html: icon('slide', '', 20) }), el('span', { text: t('Presentations you make here are saved on this device and listed here.', 'العروض التي تنشئها هنا تُحفظ على هذا الجهاز وتظهر هنا.') })));
  else {
    const list = el('ul', { class: 'w-list recent' });
    const noMatch = el('p', { class: 'w-empty', hidden: true, text: t('No presentations match.', 'لا توجد عروض مطابقة.') });
    const label = t('Search recent presentations', 'البحث في العروض الأخيرة');
    const search = el('input', { type: 'search', class: 'input', placeholder: label, 'aria-label': label, oninput: () => {
      const query = search.value.trim().toLocaleLowerCase();
      for (const row of list.children) row.hidden = !(row.querySelector('b').textContent + ' ' + row.dataset.preview).toLocaleLowerCase().includes(query);
      noMatch.hidden = !!list.querySelector('li:not([hidden])');
    } });
    recent.append(search);
    for (const d of docs) {
      const open = () => app.openAndShow(d.id);
      const row = el('li', { class: 'w-row', dataset: { preview: d.preview || '' } },
        el('button', { class: 'w-item', type: 'button', onclick: open }, el('span', { class: 'template-icon', html: icon('slide', '', 20) }), el('b', { dir: 'auto', text: d.name || d.preview || t('Untitled presentation', 'عرض بلا عنوان') }), el('span', { dir: 'auto', text: `${t(d.slides === 1 ? '1 slide' : (d.slides || 0) + ' slides', num(d.slides || 0) + ' شريحة')} · ${ago(d.updated)}` })),
        el('button', { class: 'btn icon quiet', type: 'button', 'aria-label': t('More', 'المزيد'), onclick: ev => showMenu(ev.currentTarget, recentMenu(app, host, d, open)), html: icon('more') }));
      list.append(row);
    }
    recent.append(list, noMatch);
  }
}
