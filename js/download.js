// The Download button is a split button: the large part saves at once, the arrow offers a few quick
// choices (smaller file, smallest file, this page only) and a window with every option
// (file name, PDF or pictures, which pages, file size, resolution).

import { state } from './store.js';
import { t } from './i18n.js';
import { viewer } from './viewer.js';
import { openMenu } from './ctxmenu.js';
import { pdfFileName } from './export.js';

const $ = id => document.getElementById(id);
const isMac = /Mac|iPhone|iPad/.test(navigator.platform || '');
const M = isMac ? '⌘' : 'Ctrl+';

// "1-3, 5, 8-" -> [0, 1, 2, 4, 7, ...]; null when nothing valid was written
export function parseRange(text, n) {
  const idx = new Set();
  const norm = String(text).replace(/[٠-٩]/g, d => d.charCodeAt(0) - 0x660).replace(/[۰-۹]/g, d => d.charCodeAt(0) - 0x6F0).replace(/[،;]/g, ',');
  for (const part of norm.split(/[,\s]+/).filter(Boolean)) {
    const m = /^(\d*)\s*[-–]\s*(\d*)$/.exec(part);
    let a, b;
    if (m && (m[1] || m[2])) { a = m[1] ? Number(m[1]) : 1; b = m[2] ? Number(m[2]) : n; }
    else if (/^\d+$/.test(part)) { a = b = Number(part); }
    else return null;
    if (a > b) [a, b] = [b, a];
    if (a < 1 || b > n) return null;
    for (let i = a; i <= b; i++) idx.add(i - 1);
  }
  return idx.size ? [...idx].sort((x, y) => x - y) : null;
}

export function initDownload(run) {
  const caret = $('dlMenuBtn'), dlg = $('dlDialog');
  const cfg = { format: 'pdf', pages: 'all', level: 'none', dpi: 150 };

  const stripExt = n => n.replace(/\.(pdf|png|jpe?g|zip)$/i, '');
  const sum = () => {
    const n = state.pages.length;
    const pages = cfg.pages === 'all' ? n : cfg.pages === 'current' ? 1 : (parseRange($('dlRange').value, n) || []).length;
    $('dlSummary').textContent = t(cfg.format === 'pdf' ? 'dl.sumPdf' : 'dl.sumImg', { n: pages, of: n });
  };
  const seg = (box, items, get, set) => {
    box.replaceChildren();
    for (const it of items) {
      const b = document.createElement('button');
      b.type = 'button'; b.className = 'btn toggle'; b.setAttribute('role', 'radio'); b.textContent = it.label;
      b.addEventListener('click', () => { set(it.id); sync(); });
      b.dataset.id = String(it.id);
      box.appendChild(b);
    }
    box._get = get;
  };
  const sync = () => {
    for (const box of [$('dlFormat'), $('dlPages'), $('dlDpi')]) for (const b of box.children) { const on = String(box._get()) === b.dataset.id; b.setAttribute('aria-checked', String(on)); b.setAttribute('aria-pressed', String(on)); }
    for (const c of $('dlLevel').children) { const on = c.dataset.id === cfg.level; c.setAttribute('aria-checked', String(on)); c.classList.toggle('on', on); }
    $('dlLevelRow').hidden = cfg.format !== 'pdf';
    $('dlDpiRow').hidden = cfg.format === 'pdf';
    $('dlRange').hidden = cfg.pages !== 'range';
    sum();
  };

  const build = () => {
    seg($('dlFormat'), [{ id: 'pdf', label: 'PDF' }, { id: 'png', label: 'PNG' }, { id: 'jpg', label: 'JPG' }], () => cfg.format, v => { cfg.format = v; });
    seg($('dlPages'), [{ id: 'all', label: t('dl.all') }, { id: 'current', label: t('dl.current') }, { id: 'range', label: t('dl.range') }], () => cfg.pages, v => { cfg.pages = v; if (v === 'range') setTimeout(() => $('dlRange').focus(), 0); });
    seg($('dlDpi'), [{ id: 96, label: '96 dpi' }, { id: 150, label: '150 dpi' }, { id: 300, label: '300 dpi' }], () => cfg.dpi, v => { cfg.dpi = Number(v); });
    const lv = $('dlLevel'); lv.replaceChildren();
    for (const [id, title, desc] of [['none', 'dl.lvNone', 'dl.lvNoneD'], ['balanced', 'dl.lvBal', 'dl.lvBalD'], ['strong', 'dl.lvMin', 'dl.lvMinD']]) {
      const b = document.createElement('button');
      b.type = 'button'; b.className = 'dl-level'; b.setAttribute('role', 'radio'); b.dataset.id = id;
      b.innerHTML = '<strong></strong><span></span>';
      b.firstChild.textContent = t(title); b.lastChild.textContent = t(desc);
      b.addEventListener('click', () => { cfg.level = id; sync(); });
      lv.appendChild(b);
    }
  };

  const openDialog = () => {
    if (!state.pages.length) return;
    Object.assign(cfg, { format: 'pdf', pages: 'all', level: 'none', dpi: 150 });
    build();
    $('dlName').value = stripExt(pdfFileName());
    $('dlRange').value = '';
    $('dlRange').classList.remove('bad');
    sync();
    dlg.showModal();
  };

  $('dlRange').addEventListener('input', () => { $('dlRange').classList.remove('bad'); sum(); });
  $('dlCancel').addEventListener('click', () => dlg.close());
  $('dlForm').addEventListener('submit', e => {
    e.preventDefault();
    let pages;
    if (cfg.pages === 'current') pages = [viewer.currentPage];
    else if (cfg.pages === 'range') {
      pages = parseRange($('dlRange').value, state.pages.length);
      if (!pages) { $('dlRange').classList.add('bad'); $('dlRange').focus(); return; }
    }
    dlg.close();
    run({ format: cfg.format, pages, level: cfg.format === 'pdf' ? cfg.level : null, dpi: cfg.dpi, name: $('dlName').value.trim() });
  });
  let pressedOutside = false;
  dlg.addEventListener('pointerdown', e => { pressedOutside = e.target === dlg; });
  dlg.addEventListener('click', e => { if (pressedOutside && e.target === dlg) dlg.close(); pressedOutside = false; });

  caret.addEventListener('click', () => {
    if (caret.disabled) return;
    caret.setAttribute('aria-expanded', 'true');
    openMenu(0, 0, [
      { label: t('dl.quick'), icon: 'download', hint: M + 'S', run: () => run({}) },
      { label: t('dl.smaller'), icon: 'compress', run: () => run({ level: 'balanced' }) },
      { label: t('dl.smallest'), icon: 'compress', run: () => run({ level: 'strong' }) },
      { label: t('dl.thisPage'), icon: 'file', disabled: state.pages.length < 2, run: () => run({ pages: [viewer.currentPage] }) },
      '-',
      { label: t('dl.options'), icon: 'sliders', run: openDialog },
    ], caret);
    // the menu closes itself; keep the arrow's state honest once it has
    const watch = setInterval(() => { if (!document.querySelector('.menu.cm')) { clearInterval(watch); caret.setAttribute('aria-expanded', 'false'); } }, 200);
  });
  return { openDialog };
}
