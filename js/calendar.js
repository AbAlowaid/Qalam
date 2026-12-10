// A calendar pop-up for the date stamp. It shows the Gregorian or the Hijri (Umm al-Qura) month,
// follows the interface theme, and answers with the Gregorian day ("YYYY-MM-DD") so the rest of the
// app never has to care which calendar picked it.

import { t } from './i18n.js';
import { icon } from './icons.js';
import { todayISO, isoOf, hijriOf, hijriToISO, hijriMonthDays, monthName } from './datefmt.js';

const pad = n => String(n).padStart(2, '0');
const noon = iso => { const [y, m, d] = iso.split('-').map(Number); return new Date(y, m - 1, d, 12); };
const addDays = (iso, n) => { const d = noon(iso); d.setDate(d.getDate() + n); return isoOf(d); };

// What the month view needs, for either calendar: { y, m } -> { first (ISO), days, startDow (0 = Sunday) }.
function monthInfo(cal, y, m) {
  if (cal === 'hijri') {
    const first = hijriToISO(y, m, 1);
    return { first, days: hijriMonthDays(y, m), startDow: noon(first).getDay() };
  }
  const first = `${String(y).padStart(4, '0')}-${pad(m)}-01`;
  return { first, days: new Date(y, m, 0).getDate(), startDow: new Date(y, m - 1, 1).getDay() };
}
const partsOfIso = (cal, iso) => (cal === 'hijri' ? hijriOf(iso) : (([y, m, d]) => ({ y, m, d }))(iso.split('-').map(Number)));
const stepMonth = (cal, y, m, by) => { let mm = m + by, yy = y; while (mm > 12) { mm -= 12; yy++; } while (mm < 1) { mm += 12; yy--; } return { y: yy, m: mm }; };

let current = null; // the open calendar: { el, close }

export function closeCalendar() { if (current) current.close(); }

// opts: { anchor, cal, iso, lang, digits, onPick(iso) }
export function openCalendar(opts) {
  closeCalendar();
  const { anchor, cal, lang, digits } = opts;
  let selected = opts.iso || todayISO();
  const today = todayISO();
  const num = new Intl.NumberFormat(`${lang}-u-nu-${digits === 'arab' ? 'arab' : 'latn'}`, { useGrouping: false });
  const view = partsOfIso(cal, selected);
  let { y, m } = view;
  const rtl = document.documentElement.dir === 'rtl';

  const root = document.createElement('div');
  root.className = 'cal';
  root.setAttribute('role', 'dialog');
  root.setAttribute('aria-label', t('cal.pick'));
  root.lang = lang; root.dir = lang === 'ar' ? 'rtl' : 'ltr';

  const mkBtn = (cls, iconName, label) => {
    const b = document.createElement('button');
    b.type = 'button'; b.className = cls; b.title = label; b.setAttribute('aria-label', label);
    b.innerHTML = icon(iconName);
    return b;
  };
  // "previous" sits at the start of the row, so its arrow points the way the page reads backwards
  const prev = mkBtn('btn icon-btn', lang === 'ar' ? 'chevR' : 'chevL', t('cal.prev'));
  const next = mkBtn('btn icon-btn', lang === 'ar' ? 'chevL' : 'chevR', t('cal.next'));
  const monthSel = document.createElement('select');
  monthSel.className = 'select'; monthSel.setAttribute('aria-label', t('cal.month'));
  const yearIn = document.createElement('input');
  yearIn.type = 'number'; yearIn.className = 'input'; yearIn.setAttribute('aria-label', t('cal.year'));
  yearIn.min = cal === 'hijri' ? '1300' : '1900'; yearIn.max = cal === 'hijri' ? '1600' : '2200'; yearIn.dir = 'ltr';
  const title = document.createElement('div');
  title.className = 'cal-title';
  title.append(monthSel, yearIn);
  const head = document.createElement('div');
  head.className = 'cal-head';
  head.append(prev, title, next);

  const note = document.createElement('div');
  note.className = 'cal-note';
  note.textContent = t(cal === 'hijri' ? 'cal.hijriNote' : 'cal.gregorianNote');

  const grid = document.createElement('div');
  grid.className = 'cal-grid';
  grid.setAttribute('role', 'grid');

  const foot = document.createElement('div');
  foot.className = 'cal-foot';
  const todayBtn = document.createElement('button');
  todayBtn.type = 'button'; todayBtn.className = 'btn small'; todayBtn.textContent = t('cal.today');
  foot.append(todayBtn);

  root.append(head, note, grid, foot);
  document.body.appendChild(root);

  const dowNames = () => {
    // a week starting on Sunday, named in the calendar's language
    const f = new Intl.DateTimeFormat(lang, { weekday: 'short' });
    const sun = new Date(2024, 0, 7, 12); // a Sunday
    return Array.from({ length: 7 }, (_, i) => f.format(new Date(sun.getFullYear(), sun.getMonth(), sun.getDate() + i, 12)));
  };

  const fillMonths = () => {
    monthSel.replaceChildren();
    for (let k = 1; k <= 12; k++) { const o = document.createElement('option'); o.value = String(k); o.textContent = monthName(cal, k, lang, y); monthSel.appendChild(o); }
  };

  let focusIso = selected;
  const render = (slide = '') => {
    fillMonths();
    monthSel.value = String(m);
    if (document.activeElement !== yearIn) yearIn.value = String(y);
    const info = monthInfo(cal, y, m);
    grid.replaceChildren();
    for (const n of dowNames()) { const d = document.createElement('div'); d.className = 'cal-dow'; d.setAttribute('role', 'columnheader'); d.textContent = n; grid.appendChild(d); }
    for (let k = 0; k < info.startDow; k++) { const b = document.createElement('span'); b.className = 'cal-day blank'; grid.appendChild(b); }
    const inMonth = [];
    for (let d = 1; d <= info.days; d++) {
      const iso = addDays(info.first, d - 1);
      inMonth.push(iso);
      const b = document.createElement('button');
      b.type = 'button'; b.className = 'cal-day'; b.dataset.iso = iso; b.textContent = num.format(d);
      b.setAttribute('role', 'gridcell');
      b.setAttribute('aria-selected', String(iso === selected));
      if (iso === today) b.classList.add('today');
      b.tabIndex = -1;
      b.addEventListener('click', () => { selected = iso; opts.onPick(iso); close(); });
      grid.appendChild(b);
    }
    const tab = inMonth.includes(focusIso) ? focusIso : inMonth.includes(selected) ? selected : inMonth[0];
    const tb = grid.querySelector(`[data-iso="${tab}"]`);
    if (tb) tb.tabIndex = 0;
    grid.classList.remove('slide-next', 'slide-prev');
    if (slide) { void grid.offsetWidth; grid.classList.add(slide); }
  };

  const go = (by, focusFirst = true) => {
    const n = stepMonth(cal, y, m, by);
    y = n.y; m = n.m;
    if (focusFirst) focusIso = monthInfo(cal, y, m).first;
    render(by > 0 ? 'slide-next' : 'slide-prev');
  };
  prev.addEventListener('click', () => go(-1));
  next.addEventListener('click', () => go(1));
  monthSel.addEventListener('change', () => { m = Number(monthSel.value); focusIso = monthInfo(cal, y, m).first; render(); });
  const commitYear = () => {
    const v = parseInt(yearIn.value, 10);
    if (!(v >= Number(yearIn.min) && v <= Number(yearIn.max))) { yearIn.value = String(y); return; }
    y = v; focusIso = monthInfo(cal, y, m).first; render();
  };
  yearIn.addEventListener('change', commitYear);
  yearIn.addEventListener('keydown', e => { if (e.key === 'Enter') { e.preventDefault(); commitYear(); yearIn.blur(); } });
  todayBtn.addEventListener('click', () => { opts.onPick(today); close(); });

  // Arrow keys move by day and week; Page keys by month.
  grid.addEventListener('keydown', e => {
    const cell = e.target.closest('.cal-day');
    if (!cell || !cell.dataset.iso) return;
    const step = { ArrowLeft: rtl ? 1 : -1, ArrowRight: rtl ? -1 : 1, ArrowUp: -7, ArrowDown: 7 }[e.key];
    if (e.key === 'PageDown' || e.key === 'PageUp') { e.preventDefault(); focusIso = cell.dataset.iso; go(e.key === 'PageDown' ? 1 : -1, false); focusDay(); return; }
    if (step === undefined) return;
    e.preventDefault();
    const target = addDays(cell.dataset.iso, step);
    const p = partsOfIso(cal, target);
    if (p.y !== y || p.m !== m) { y = p.y; m = p.m; focusIso = target; render(step > 0 ? 'slide-next' : 'slide-prev'); }
    else focusIso = target;
    focusDay(target);
  });
  const focusDay = (iso = focusIso) => { const c = grid.querySelector(`[data-iso="${iso}"]`) || grid.querySelector('.cal-day[tabindex="0"]'); if (c) { grid.querySelectorAll('.cal-day').forEach(x => { x.tabIndex = -1; }); c.tabIndex = 0; c.focus(); } };

  const place = () => {
    const r = anchor.getBoundingClientRect();
    const w = root.offsetWidth, h = root.offsetHeight;
    let left = rtl ? r.right - w : r.left;
    left = Math.max(8, Math.min(left, innerWidth - w - 8));
    let top = r.bottom + 6;
    if (top + h > innerHeight - 8) top = Math.max(8, r.top - h - 6);
    root.style.left = left + 'px'; root.style.top = top + 'px';
  };

  const outside = e => { if (!root.contains(e.target) && !anchor.contains(e.target)) close(); };
  const onKey = e => { if (e.key === 'Escape') { e.stopPropagation(); close(); anchor.focus(); } };
  function close() {
    document.removeEventListener('pointerdown', outside, true);
    document.removeEventListener('keydown', onKey, true);
    window.removeEventListener('resize', close);
    root.remove();
    if (current && current.el === root) current = null;
  }
  render();
  place();
  document.addEventListener('pointerdown', outside, true);
  document.addEventListener('keydown', onKey, true);
  window.addEventListener('resize', close);
  current = { el: root, close };
  focusDay(selected);
  return close;
}
