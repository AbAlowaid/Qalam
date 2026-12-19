// The start screen. Same layout as the other Warraq tools: headline and two buttons on one side, a short list on the other.
import { el } from '../../sheets/js/util.js';
import { icon } from './icons.js';
import { t, isAr, ago, num } from '../../sheets/js/i18n.js';
import { listDocs, deleteDoc, loadDoc, saveDoc, newId } from './store.js';
import { TEMPLATES } from './templates.js';
import { confirmDialog, showMenu, dialog, toast } from '../../sheets/js/ui-kit.js';
import * as F from './files.js';

const symbols = { letter: 'comment', report: 'chart', minutes: 'check', resume: 'star', blank: 'file' };

function recentMenu(app, host, doc, open) {
  const refresh = () => renderHome(app, host);
  const failed = () => toast(t('Could not update the document.', 'تعذّر تحديث المستند.'), { kind: 'bad' });
  async function update(name, copy = false) {
    const record = await loadDoc(doc.id);
    if (!record) return failed();
    if (copy) { record.id = newId(); record.created = Date.now(); record.source = null; }
    record.name = name;
    record.edited = record.updated = Date.now();
    if (!await saveDoc(record)) return failed();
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
    { label: t('Duplicate', 'تكرار'), icon: 'dup', run: () => update(t('Copy of ', 'نسخة من ') + (doc.name || t('Untitled document', 'مستند بلا عنوان')), true) },
    { sep: true },
    { label: t('Delete', 'حذف'), icon: 'trash', danger: true, run: async () => {
      if (await confirmDialog(t('Delete document', 'حذف المستند'), t('Remove “' + doc.name + '” from this device?', 'حذف «' + doc.name + '» من هذا الجهاز؟'), t('Delete', 'حذف'), true)) {
        if (!await deleteDoc(doc.id)) return failed();
        refresh();
      }
    } },
  ];
}

export async function renderHome(app, host) {
  host.replaceChildren();
  const lang = isAr() ? 'ar' : 'en';
  const card = el('div', { class: 'w-card' },
    el('h1', { class: 'hero-h' }, el('span', { text: t('Documents in', 'مستندات') }), ' ', el('em', { text: t('Arabic & English.', 'بالعربية والإنجليزية.') })),
    el('p', { class: 'w-lede', text: t('Write letters, reports and notes, and open or save Word files, right in your browser.', 'اكتب الخطابات والتقارير والملاحظات، وافتح ملفات Word أو احفظها، داخل متصفحك مباشرة.') }),
    el('div', { class: 'w-actions' },
      el('button', { class: 'btn primary big', type: 'button', onclick: () => F.pickAndOpen(app) }, el('span', { html: icon('open') }), t('Open a file', 'فتح ملف')),
      el('button', { class: 'btn big', type: 'button', onclick: () => app.create('blank') }, el('span', { html: icon('plus') }), t('New document', 'مستند جديد'))),
    el('p', { class: 'w-formats', text: t('Opens DOCX, TXT and HTML files. Or drop a file here.', 'يفتح ملفات DOCX وTXT وHTML. أو أفلت ملفاً هنا.') }),
    el('ul', { class: 'w-features', 'aria-label': t('What Midad does', 'ما يقدمه مداد') }, ...[
      ['rtl', t('Right-to-left text', 'نص من اليمين لليسار')], ['bulletList', t('Lists and tables', 'القوائم والجداول')], ['calendar', t('Hijri dates', 'التاريخ الهجري')], ['file', t('Word files', 'ملفات Word')],
    ].map(([ic, label]) => el('li', {}, el('span', { html: icon(ic, '', 18) }), el('span', { text: label })))));
  const side = el('aside', { class: 'w-side', 'aria-labelledby': 'tplH' },
    el('h2', { id: 'tplH', text: t('Start from a template', 'ابدأ من قالب') }),
    el('ul', { class: 'w-list' }, ...TEMPLATES.filter(x => x.id !== 'blank').map(tp => el('li', {}, el('button', { class: 'w-item template', type: 'button', onclick: () => app.create(tp.id) }, el('span', { class: 'template-icon', html: icon(symbols[tp.id] || 'file', '', 22) }), el('b', { text: isAr() ? tp.ar : tp.en }), el('span', { text: isAr() ? tp.desc[1] : tp.desc[0] }), el('span', { class: 'w-go', html: icon(isAr() ? 'chevL' : 'chevR', '', 16) }))))));
  const recent = el('section', { class: 'w-recent', 'aria-labelledby': 'recH' }, el('h2', { id: 'recH', text: t('Recent', 'الأحدث') }));
  host.append(el('div', { class: 'w-wrap' }, el('div', { class: 'w-top' }, card, side), recent), el('p', { class: 'note-line w-note' }, el('span', { html: icon('lock', '', 16) }), t('Your files stay on this device.', 'ملفاتك تبقى على هذا الجهاز.')));
  void lang;
  const docs = await listDocs();
  if (!docs.length) recent.append(el('p', { class: 'w-empty' }, el('span', { class: 'w-empty-ic', html: icon('file', '', 20) }), el('span', { text: t('Documents you make here are saved on this device and listed here.', 'المستندات التي تنشئها هنا تُحفظ على هذا الجهاز وتظهر هنا.') })));
  else {
    const list = el('ul', { class: 'w-list recent' });
    const noMatch = el('p', { class: 'w-empty', hidden: true, text: t('No documents match.', 'لا توجد مستندات مطابقة.') });
    const label = t('Search recent documents', 'البحث في المستندات الأخيرة');
    const search = el('input', { type: 'search', class: 'input', placeholder: label, 'aria-label': label, oninput: () => {
      const query = search.value.trim().toLocaleLowerCase();
      for (const row of list.children) row.hidden = !(row.querySelector('b').textContent + ' ' + row.dataset.preview).toLocaleLowerCase().includes(query);
      noMatch.hidden = !!list.querySelector('li:not([hidden])');
    } });
    recent.append(search);
    for (const d of docs) {
      const open = () => app.openAndShow(d.id);
      const row = el('li', { class: 'w-row', dataset: { preview: d.preview || '' } },
        el('button', { class: 'w-item', type: 'button', onclick: open }, el('span', { class: 'template-icon', html: icon('file', '', 20) }), el('b', { dir: 'auto', text: d.name || t('Untitled document', 'مستند بلا عنوان') }), el('span', { dir: 'auto', text: `${ago(d.updated)} · ${num(d.words || 0)} ${t(d.words === 1 ? 'word' : 'words', 'كلمة')}` })),
        el('button', { class: 'btn icon quiet', type: 'button', 'aria-label': t('More', 'المزيد'), onclick: ev => showMenu(ev.currentTarget, recentMenu(app, host, d, open)), html: icon('more') }));
      list.append(row);
    }
    recent.append(list, noMatch);
  }
}
