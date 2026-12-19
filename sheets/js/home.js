// The start screen: templates, recent spreadsheets, and a place to drop a file.
import { el } from './util.js';
import { icon, toolMark, warraqMark } from './icons.js';
import { t, isAr, ago, num } from './i18n.js';
import { listDocs, deleteDoc, loadDoc } from './store.js';
import { TEMPLATES } from './templates.js';
import { confirmDialog, showMenu } from './ui-kit.js';
import * as F from './files.js';

export async function renderHome(app, host) {
  host.replaceChildren();
  const hero = el('section', { class: 'home-hero' },
    el('div', { class: 'home-hero-text' },
      el('h1', {}, el('span', { class: 'home-name', lang: 'ar', text: 'دفتر' }), el('span', { class: 'home-sub', text: t('Spreadsheets for Arabic and English', 'جداول بيانات بالعربية والإنجليزية') })),
      el('p', { text: t('Open Excel files, write formulas, make charts and keep working offline. Your data stays on this device.', 'افتح ملفات Excel، واكتب الصيغ، وأنشئ الرسوم، وواصل العمل دون اتصال. تبقى بياناتك على هذا الجهاز.') }),
      el('div', { class: 'home-actions' },
        el('button', { class: 'btn primary big', type: 'button', onclick: () => app.newDocument('blank') }, el('span', { html: icon('plus') }), t('New spreadsheet', 'جدول جديد')),
        el('button', { class: 'btn big', type: 'button', onclick: () => F.pickAndOpen(app) }, el('span', { html: icon('open') }), t('Open a file', 'فتح ملف')))),
    el('div', { class: 'home-mark', html: toolMark('daftar', 112) }));
  const tpls = el('section', { class: 'home-section' }, el('h2', { text: t('Start with a template', 'ابدأ بقالب') }), el('div', { class: 'tpl-row' }, ...TEMPLATES.map(tp => el('button', { class: 'tpl', type: 'button', onclick: () => app.newDocument(tp.id) },
    el('span', { class: 'tpl-art', style: { '--c': tp.color }, html: tplArt(tp.id) }), el('b', { text: isAr() ? tp.ar : tp.en }), el('small', { text: isAr() ? tp.desc[1] : tp.desc[0] })))));
  const recent = el('section', { class: 'home-section' }, el('h2', { text: t('Recent', 'الأحدث') }));
  host.append(hero, tpls, recent);
  const docs = await listDocs();
  if (!docs.length) recent.append(el('p', { class: 'muted home-empty', text: t('Spreadsheets you make here are saved on this device and appear in this list.', 'الجداول التي تنشئها هنا تُحفظ على هذا الجهاز وتظهر في هذه القائمة.') }));
  else {
    const grid = el('div', { class: 'recent-grid' });
    for (const d of docs) {
      const card = el('div', { class: 'recent', tabindex: 0, role: 'button', onclick: () => app.openStoredAndShow(d.id), onkeydown: e => { if (e.key === 'Enter') app.openStoredAndShow(d.id); } },
        el('div', { class: 'recent-prev', 'aria-hidden': 'true' }, miniGrid(d.preview)),
        el('div', { class: 'recent-meta' }, el('b', { text: d.name || t('Untitled spreadsheet', 'جدول بلا عنوان'), dir: 'auto' }), el('small', { text: `${ago(d.updated)} · ${num(d.sheets)} ${t(d.sheets === 1 ? 'sheet' : 'sheets', d.sheets === 1 ? 'ورقة' : 'أوراق')}` })),
        el('button', { class: 'btn icon quiet recent-more', type: 'button', 'aria-label': t('More', 'المزيد'), onclick: ev => { ev.stopPropagation(); showMenu(ev.currentTarget, [{ label: t('Open', 'فتح'), icon: 'open', run: () => app.openStoredAndShow(d.id) }, { label: t('Delete', 'حذف'), icon: 'trash', danger: true, run: async () => { if (await confirmDialog(t('Delete spreadsheet', 'حذف الجدول'), t('This removes it from this device.', 'سيُحذف من هذا الجهاز.'), t('Delete', 'حذف'), true)) { await deleteDoc(d.id); renderHome(app, host); } } }]); }, html: icon('more') }));
      grid.append(card);
    }
    recent.append(grid);
  }
  void loadDoc; void warraqMark;
}
function miniGrid(preview) {
  const tb = el('table', { class: 'mini' }); const rows = preview && preview.length ? preview : null;
  if (!rows) { for (let r = 0; r < 6; r++) tb.append(el('tr', {}, ...Array.from({ length: 5 }, () => el('td', {})))); return tb; }
  rows.forEach((row, ri) => tb.append(el('tr', {}, ...row.map((txt, ci) => el('td', { class: ri === 0 ? 'h' : '', dir: 'auto', text: txt })))));
  return tb;
}
function tplArt(id) {
  const g = (rows, cols, fillCells = []) => { let s = ''; const w = 100 / cols, h = 64 / rows; for (let r = 0; r < rows; r++) for (let c = 0; c < cols; c++) s += `<rect x="${c * w + 1}" y="${r * h + 1}" width="${w - 2}" height="${h - 2}" rx="2" fill="${fillCells.includes(r + ',' + c) ? 'var(--c)' : r === 0 ? 'var(--c)' : 'rgba(23,38,46,.08)'}" ${r === 0 || fillCells.includes(r + ',' + c) ? 'opacity=".9"' : ''}/>`; return s; };
  const wrap = body => `<svg viewBox="0 0 100 64" preserveAspectRatio="none" aria-hidden="true">${body}</svg>`;
  switch (id) {
    case 'budget': return wrap(g(5, 4, ['3,3']) + '<rect x="62" y="30" width="6" height="26" rx="1.5" fill="var(--c)" opacity=".45"/><rect x="71" y="18" width="6" height="38" rx="1.5" fill="var(--c)"/><rect x="80" y="38" width="6" height="18" rx="1.5" fill="var(--c)" opacity=".7"/>');
    case 'invoice': return wrap('<rect x="2" y="2" width="96" height="9" rx="2" fill="var(--c)"/>' + g(4, 4).replace(/y="(\d+(\.\d+)?)"/g, (m, y) => `y="${+y * 0.8 + 14}"`) + '<rect x="58" y="52" width="40" height="9" rx="2" fill="var(--c)" opacity=".9"/>');
    case 'attendance': return wrap(g(5, 7, ['1,1', '1,3', '2,2', '2,4', '3,1', '3,5', '4,3', '4,6']));
    case 'grades': return wrap(g(5, 5, ['1,4', '2,4', '3,4', '4,4']));
    case 'loan': return wrap(g(5, 4) + '<path d="M60 14 Q72 18 78 36 T96 56" stroke="var(--c)" stroke-width="3" fill="none" stroke-linecap="round"/>');
    case 'tracker': return wrap(g(5, 4) + '<rect x="2" y="17" width="96" height="1" fill="none"/><rect x="52" y="14" width="30" height="6" rx="3" fill="var(--c)"/><rect x="52" y="26" width="18" height="6" rx="3" fill="var(--c)" opacity=".7"/><rect x="52" y="38" width="8" height="6" rx="3" fill="var(--c)" opacity=".5"/>');
    default: return wrap(g(5, 6));
  }
}
