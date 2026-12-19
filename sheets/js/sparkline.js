// Sparklines: a tiny line, column or win/loss chart drawn inside one cell from a row or column of numbers.
// A sparkline lives on the sheet (sheet.sparks) and reads its data live; it never changes the cell's own value.
import { parseRange, rangeName, quoteSheet } from './engine/values.js';
import { normRange } from './engine/model.js';
import { t } from './i18n.js';
import { dialog, toast } from './ui-kit.js';
import { el } from './util.js';

const MAX_POINTS = 400;
const TYPES = [['line', 'Line', 'خطي'], ['column', 'Column', 'أعمدة'], ['winloss', 'Win/Loss', 'ربح/خسارة']];
const safeColor = c => (/^#[0-9a-f]{6}$/i.test(c || '') ? c : null);

// Numbers in the source range, in reading order. Blanks stay as gaps (null); text and errors count as blanks.
export function sparkValues(doc, sheet, sp) {
  const src = sp.src.sheet ? doc.wb.sheetById(sp.src.sheet) : sheet; if (!src) return [];
  const out = [];
  for (let r = sp.src.r1; r <= sp.src.r2; r++) for (let c = sp.src.c1; c <= sp.src.c2; c++) {
    if (out.length >= MAX_POINTS) return out;
    const v = src.value(r, c); out.push(typeof v === 'number' && Number.isFinite(v) ? v : null);
  }
  return out;
}

// Draw into `rect` (cell pixels). `ink` is the theme text colour, used for the zero line; `rtl` mirrors the series.
export function drawSparkline(ctx, rect, sp, values, { accent, ink, negative = '#C0392B', rtl = false, z = 1 }) {
  const nums = values.filter(v => v !== null); if (!nums.length) return;
  const padX = 4 * Math.min(z, 1.5), padY = 4 * Math.min(z, 1.5);
  const x0 = rect.x + padX, y0 = rect.y + padY, w = rect.w - padX * 2, h = rect.h - padY * 2; if (w < 8 || h < 6) return;
  const n = values.length, color = safeColor(sp.color) || accent;
  const xAt = i => { const f = n === 1 ? 0.5 : i / (n - 1); return x0 + (rtl ? 1 - f : f) * w; };
  let lo = Math.min(...nums), hi = Math.max(...nums);
  ctx.save(); ctx.beginPath(); ctx.rect(rect.x, rect.y, rect.w, rect.h); ctx.clip();
  ctx.lineJoin = 'round'; ctx.lineCap = 'round';
  if (sp.type === 'column' || sp.type === 'winloss') {
    const win = sp.type === 'winloss';
    if (!win) { lo = Math.min(lo, 0); hi = Math.max(hi, 0); }
    const span = hi - lo || 1, bw = Math.max(1, Math.min(w / n * 0.72, 14 * z));
    const yz = win ? y0 + h / 2 : y0 + (hi / span) * h;
    for (let i = 0; i < n; i++) {
      const v = values[i]; if (v === null) continue;
      const neg = v < 0, x = xAt(i) - bw / 2;
      ctx.fillStyle = neg ? negative : color;
      if (win) { if (v === 0) { ctx.fillStyle = ink; ctx.globalAlpha = 0.5; ctx.fillRect(x, yz - 0.75, bw, 1.5); ctx.globalAlpha = 1; continue; } const hh = h / 2 - 1; ctx.fillRect(x, neg ? yz + 1 : yz - 1 - hh, bw, hh); }
      else { const yv = y0 + ((hi - v) / span) * h; const top = Math.min(yv, yz), hh = Math.max(1, Math.abs(yv - yz)); ctx.fillRect(x, top, bw, hh); }
    }
    ctx.globalAlpha = 0.35; ctx.fillStyle = ink; ctx.fillRect(x0, Math.round(yz) - 0.5, w, 1); ctx.globalAlpha = 1;
  } else {
    const span = hi - lo || 1; const yAt = v => (hi === lo ? y0 + h / 2 : y0 + ((hi - v) / span) * h);
    ctx.strokeStyle = color; ctx.lineWidth = Math.max(1.25, 1.6 * Math.min(z, 1.6));
    ctx.beginPath(); let pen = false;
    for (let i = 0; i < n; i++) { const v = values[i]; if (v === null) { pen = false; continue; } const x = xAt(i), y = yAt(v); if (pen) ctx.lineTo(x, y); else ctx.moveTo(x, y); pen = true; }
    ctx.stroke();
    // mark the last point so the current value reads at a glance
    let last = n - 1; while (last >= 0 && values[last] === null) last--;
    if (last >= 0) { ctx.fillStyle = color; ctx.beginPath(); ctx.arc(xAt(last), yAt(values[last]), Math.max(1.8, 2.2 * Math.min(z, 1.5)), 0, Math.PI * 2); ctx.fill(); }
  }
  ctx.restore();
}

const sheetRef = (doc, sheet, g) => (g.sheet && g.sheet !== sheet.id ? quoteSheet(doc.wb.sheetById(g.sheet)?.name || '') + '!' : '') + rangeName(g.r1, g.c1, g.r2, g.c2);
function parseRef(doc, sheet, text) {
  const raw = text.trim(); const m = /^(?:'((?:[^']|'')+)'|([^!]+))!(.+)$/.exec(raw);
  const sh = m ? doc.wb.sheetByName((m[1] ? m[1].replace(/''/g, "'") : m[2]).trim()) : sheet; const g = parseRange(m ? m[3] : raw);
  return sh && g ? { sheet: sh, ...normRange(g) } : null;
}

// Plan which sparkline goes in which cell: one cell for the whole data, or one per row/column of data.
export function planSparklines(data, loc) {
  const rows = data.r2 - data.r1 + 1, cols = data.c2 - data.c1 + 1, lr = loc.r2 - loc.r1 + 1, lc = loc.c2 - loc.c1 + 1, out = [];
  if (lr === 1 && lc === 1) return [{ r: loc.r1, c: loc.c1, src: { r1: data.r1, c1: data.c1, r2: data.r2, c2: data.c2 } }];
  if (lc === 1 && lr === rows) { for (let i = 0; i < rows; i++) out.push({ r: loc.r1 + i, c: loc.c1, src: { r1: data.r1 + i, c1: data.c1, r2: data.r1 + i, c2: data.c2 } }); return out; }
  if (lr === 1 && lc === cols) { for (let i = 0; i < cols; i++) out.push({ r: loc.r1, c: loc.c1 + i, src: { r1: data.r1, c1: data.c1 + i, r2: data.r2, c2: data.c1 + i } }); return out; }
  return null;
}

export function addSparklines(doc, sheet, plan, { type = 'line', color = null } = {}) {
  doc.structural('Sparkline', () => {
    const keep = sheet.sparks.filter(s => !plan.some(p => p.r === s.r && p.c === s.c));
    sheet.sparks = [...keep, ...plan.map(p => ({ r: p.r, c: p.c, src: p.src.sheet ? p.src : { ...p.src }, type, color: safeColor(color) }))];
  });
}
export function removeSparklines(doc, sheet, ranges) {
  const inRange = s => ranges.some(g => s.r >= g.r1 && s.r <= g.r2 && s.c >= g.c1 && s.c <= g.c2);
  if (!sheet.sparks.some(inRange)) return 0;
  const n = sheet.sparks.filter(inRange).length;
  doc.structural('Remove sparklines', () => { sheet.sparks = sheet.sparks.filter(s => !inRange(s)); });
  return n;
}

export function sparklineDialog(app) {
  const doc = app.doc, sheet = app.sheet; let g = normRange(app.sel.last);
  // Selecting the numbers is the common case: put the charts in the first empty column to the right.
  const guessLoc = d => { const c = d.c2 + 1; return d.r1 === d.r2 ? { r1: d.r1, c1: d.c2 + 1, r2: d.r1, c2: d.c2 + 1 } : { r1: d.r1, c1: c, r2: d.r2, c2: c }; };
  const range = el('input', { class: 'input', dir: 'ltr', value: rangeName(g.r1, g.c1, g.r2, g.c2), 'aria-label': t('Data range', 'نطاق البيانات') });
  const loc = el('input', { class: 'input', dir: 'ltr', value: (() => { const l = guessLoc(g); return rangeName(l.r1, l.c1, l.r2, l.c2); })(), 'aria-label': t('Place in', 'مكان الوضع') });
  range.addEventListener('change', () => { const d = parseRef(doc, sheet, range.value); if (d) { const l = guessLoc(d); loc.value = rangeName(l.r1, l.c1, l.r2, l.c2); } });
  const type = el('select', { class: 'select' }, ...TYPES.map(([v, en, ar]) => el('option', { value: v, text: t(en, ar) })));
  const color = el('input', { type: 'color', class: 'color-input', value: '#1b7a53', 'aria-label': t('Colour', 'اللون') });
  const useColor = el('input', { type: 'checkbox', id: 'spAccent', checked: true });
  const mk = (label, node) => el('div', { class: 'field' }, el('label', { text: label }), node);
  dialog({ icon: 'sparkline', title: t('Sparkline', 'مخطط مصغّر'), body: el('div', { class: 'pivot-form' },
    mk(t('Data range', 'نطاق البيانات'), range), mk(t('Place in', 'مكان الوضع'), loc),
    el('div', { class: 'row2' }, mk(t('Type', 'النوع'), type), mk(t('Colour', 'اللون'), color)),
    el('label', { class: 'consent-remember', for: 'spAccent' }, useColor, el('span', { text: t('Use the theme colour', 'استخدام لون السمة') })),
    el('p', { class: 'consent-note', text: t('Choose one row or column of numbers per cell. With several rows of data, give a column of cells and each row gets its own sparkline.', 'اختر صفاً أو عموداً من الأرقام لكل خلية. عند وجود عدة صفوف، حدّد عموداً من الخلايا ليأخذ كل صف مخططه.') })),
  buttons: [{ label: t('Cancel', 'إلغاء') }, { label: t('Insert', 'إدراج'), primary: true, run: close => {
    const d = parseRef(doc, sheet, range.value), l = parseRef(doc, sheet, loc.value);
    if (!d || !l || l.sheet !== sheet) { toast(t('Enter a data range and a place on this sheet.', 'أدخل نطاق بيانات ومكاناً في هذه الورقة.'), { kind: 'bad' }); return false; }
    const plan = planSparklines(d, l); if (!plan) { toast(t('The place must be one cell, or one cell for each row or column of data.', 'يجب أن يكون المكان خلية واحدة أو خلية لكل صف أو عمود من البيانات.'), { kind: 'bad' }); return false; }
    const ext = d.sheet !== sheet ? d.sheet.id : null; if (ext) for (const p of plan) p.src = { ...p.src, sheet: ext };
    addSparklines(doc, sheet, plan, { type: type.value, color: useColor.checked ? null : color.value });
    app.grid.invalidate(); close(true);
  } }] });
  void sheetRef;
}
