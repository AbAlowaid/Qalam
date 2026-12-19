// The start screen. Same layout as Qalam's welcome screen: headline and two buttons on one side, a short list on the other.
import { el } from './util.js';
import { icon } from './icons.js';
import { t, isAr, ago, num } from './i18n.js';
import { listDocs, deleteDoc } from './store.js';
import { TEMPLATES } from './templates.js';
import { confirmDialog, showMenu } from './ui-kit.js';
import * as F from './files.js';

export async function renderHome(app, host) {
  host.replaceChildren();
  const card = el('div', { class: 'w-card' },
    el('h1', { class: 'hero-h' }, el('span', { text: t('Spreadsheets in', 'جداول البيانات') }), ' ', el('em', { text: t('Arabic & English.', 'بالعربية والإنجليزية.') })),
    el('p', { class: 'w-lede', text: t('Write formulas, make charts and work with Excel files, right in your browser.', 'اكتب الصيغ، وأنشئ الرسوم، واعمل على ملفات Excel، داخل متصفحك مباشرة.') }),
    el('div', { class: 'w-actions' },
      el('button', { class: 'btn primary big', type: 'button', onclick: () => F.pickAndOpen(app) }, el('span', { html: icon('open') }), t('Open a file', 'فتح ملف')),
      el('button', { class: 'btn big', type: 'button', onclick: () => app.newDocument('blank') }, el('span', { html: icon('plus') }), t('New spreadsheet', 'جدول جديد'))),
    el('p', { class: 'w-formats', text: t('Opens .xlsx, .csv and .tsv files. Or drop a file here.', 'يفتح ملفات ‎.xlsx و‎.csv و‎.tsv. أو أفلت ملفاً هنا.') }));
  const side = el('aside', { class: 'w-side', 'aria-labelledby': 'tplH' },
    el('h2', { id: 'tplH', text: t('Start from a template', 'ابدأ من قالب') }),
    el('ul', { class: 'w-list' }, ...TEMPLATES.filter(x => x.id !== 'blank').map(tp => el('li', {}, el('button', { class: 'w-item', type: 'button', onclick: () => app.newDocument(tp.id) }, el('b', { text: isAr() ? tp.ar : tp.en }), el('span', { text: isAr() ? tp.desc[1] : tp.desc[0] }), el('span', { class: 'w-go', html: icon(isAr() ? 'chevL' : 'chevR', '', 16) }))))));
  const recent = el('section', { class: 'w-recent', 'aria-labelledby': 'recH' }, el('h2', { id: 'recH', text: t('Recent', 'الأحدث') }));
  host.append(el('div', { class: 'w-wrap' }, el('div', { class: 'w-top' }, card, side), recent), el('p', { class: 'note-line w-note' }, el('span', { html: icon('lock', '', 16) }), t('Your files stay on this device.', 'ملفاتك تبقى على هذا الجهاز.')));
  const docs = await listDocs();
  if (!docs.length) recent.append(el('p', { class: 'w-empty', text: t('Spreadsheets you make here are saved on this device and listed here.', 'الجداول التي تنشئها هنا تُحفظ على هذا الجهاز وتظهر هنا.') }));
  else {
    const list = el('ul', { class: 'w-list recent' });
    for (const d of docs) {
      const open = () => app.openStoredAndShow(d.id);
      list.append(el('li', { class: 'w-row' },
        el('button', { class: 'w-item', type: 'button', onclick: open }, el('b', { dir: 'auto', text: d.name || t('Untitled spreadsheet', 'جدول بلا عنوان') }), el('span', { text: `${ago(d.updated)} · ${num(d.sheets)} ${t(d.sheets === 1 ? 'sheet' : 'sheets', d.sheets === 1 ? 'ورقة' : 'أوراق')}` })),
        el('button', { class: 'btn icon quiet', type: 'button', 'aria-label': t('More', 'المزيد'), onclick: ev => showMenu(ev.currentTarget, [{ label: t('Open', 'فتح'), icon: 'open', run: open }, { label: t('Delete', 'حذف'), icon: 'trash', danger: true, run: async () => { if (await confirmDialog(t('Delete spreadsheet', 'حذف الجدول'), t('This removes it from this device.', 'سيُحذف من هذا الجهاز.'), t('Delete', 'حذف'), true)) { await deleteDoc(d.id); renderHome(app, host); } } }]), html: icon('more') })));
    }
    recent.append(list);
  }
}
