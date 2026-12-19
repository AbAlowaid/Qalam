// Printing: the sheet is laid out as an HTML table (hidden rows and columns left out, merges kept) and handed to the browser's print dialog.
import { MAXC } from './engine/values.js';
import { normRange } from './engine/model.js';
import { fontStack, esc } from './util.js';
import { t } from './i18n.js';

const BW = { thin: 1, medium: 2, thick: 3, dashed: 1, dotted: 1, double: 3, hair: 1 };
function sheetHtml(app, sheet, g, o) {
  const doc = app.doc, st = doc.wb.styles; const cols = [], rows = [];
  for (let c = g.c1; c <= g.c2; c++) if (sheet.colSize.get(c) > 0) cols.push(c);
  for (let r = g.r1; r <= g.r2; r++) if (sheet.rowSize.get(r) > 0) rows.push(r);
  if (!cols.length || !rows.length) return '';
  const colIdx = new Map(cols.map((c, i) => [c, i])), width = cols.reduce((a, c) => a + sheet.colSize.get(c), 0) + (o.headers ? 40 : 0);
  let h = `<table class="pt" dir="${sheet.rtl ? 'rtl' : 'ltr'}" style="width:${width}px"><colgroup>${o.headers ? '<col style="width:40px">' : ''}${cols.map(c => `<col style="width:${sheet.colSize.get(c)}px">`).join('')}</colgroup>`;
  const colLetters = c => { let s = '', n = c + 1; while (n > 0) { const m = (n - 1) % 26; s = String.fromCharCode(65 + m) + s; n = ((n - m) / 26) | 0; } return s; };
  if (o.headers) h += `<thead><tr><th></th>${cols.map(c => `<th>${colLetters(c)}</th>`).join('')}</tr></thead>`;
  else if (o.repeat) h += '<thead>';
  h += '<tbody>';
  rows.forEach((r, ri) => {
    h += `<tr style="height:${sheet.rowSize.get(r)}px">${o.headers ? `<th>${r + 1}</th>` : ''}`;
    for (const c of cols) {
      const m = sheet.mergeAt(r, c); if (m && (m.r1 !== r || m.c1 !== c)) { if (!(m.r1 < g.r1 || m.c1 < g.c1)) continue; if (m.r1 !== r && rows.includes(m.r1)) continue; }
      const s = st.get(sheet.styleAt(r, c)); const cell = sheet.getCell(r, c); const css = [];
      const disp = cell && cell.v !== null && cell.v !== undefined ? doc.display(sheet, r, c, { maxLen: 20 }) : { text: '', color: null };
      const font = `${s.i ? 'italic ' : ''}${s.b ? '700 ' : '400 '}${(s.sz || 11)}pt ${fontStack(s.fn)}`; css.push('font:' + font);
      const col = s.c || disp.color; if (col) css.push('color:' + col); if (s.bg) { css.push('background:' + s.bg); if (!s.c && !disp.color) { css.push('color:' + (parseInt(s.bg.slice(1, 3), 16) * 0.3 + parseInt(s.bg.slice(3, 5), 16) * 0.59 + parseInt(s.bg.slice(5, 7), 16) * 0.11 > 140 ? '#000' : '#fff')); } }
      const num = cell && typeof cell.v === 'number'; const ha = s.ha ? { l: 'left', c: 'center', r: 'right', j: 'justify' }[s.ha] : (num ? 'right' : undefined); if (ha) css.push('text-align:' + ha);
      css.push('vertical-align:' + ({ t: 'top', m: 'middle' }[s.va] || 'bottom')); if (!s.wr) css.push('white-space:nowrap;overflow:hidden;text-overflow:clip'); else css.push('white-space:pre-wrap;word-break:break-word');
      if (s.u || s.st) css.push('text-decoration:' + [s.u ? 'underline' : '', s.st ? 'line-through' : ''].join(' '));
      for (const [k, side] of [['bt', 'top'], ['bb', 'bottom'], ['bl', 'left'], ['br', 'right']]) if (s[k]) { const b = JSON.parse(s[k]); css.push(`border-${side}:${BW[b.s] || 1}px ${b.s === 'dashed' ? 'dashed' : b.s === 'dotted' ? 'dotted' : b.s === 'double' ? 'double' : 'solid'} ${b.c || '#000'}`); }
      const span = m ? `colspan="${cols.filter(x => x >= m.c1 && x <= m.c2).length || 1}" rowspan="${rows.filter(x => x >= m.r1 && x <= m.r2).length || 1}"` : '';
      h += `<td ${span} style="${esc(css.join(';'))}">${esc(disp.text).replace(/\n/g, '<br>')}</td>`;
    }
    h += '</tr>'; if (ri === 0 && o.repeat && !o.headers) h += '</thead><tbody>';
  });
  return h + '</tbody></table>';
}

export function buildPrintHtml(app, o) {
  const targets = [];
  const sheets = o.scope === 'book' ? app.wb.sheets : [app.sheet];
  for (const sh of sheets) { let g; if (o.scope === 'selection' && sh === app.sheet) g = normRange(app.sel.last); else if (sh.print.area) g = sh.print.area; else { const ex = sh.extent(); if (ex.r < 0) continue; g = { r1: 0, c1: 0, r2: ex.r, c2: ex.c }; } targets.push([sh, g]); }
  if (!targets.length) { alert(t('There is nothing to print.', 'لا يوجد ما يُطبع.')); return; }
  const root = document.createElement('div'); root.id = 'printRoot';
  const pageW = (o.orient === 'landscape' ? 1123 : 794) - 76;
  for (const [sh, g] of targets) {
    const wrap = document.createElement('section'); wrap.className = 'psheet'; wrap.innerHTML = (o.scope === 'book' ? `<h2 class="pt-title">${esc(sh.name)}</h2>` : '') + sheetHtml(app, sh, g, o);
    root.append(wrap); const tbl = wrap.querySelector('table'); if (tbl && o.fit) { const w = parseFloat(tbl.style.width); if (w > pageW) tbl.style.zoom = String(Math.max(0.25, pageW / w)); }
    if (tbl && o.grid) tbl.classList.add('grid');
  }
  const style = document.createElement('style'); style.id = 'printStyle'; style.textContent = `@page { size: A4 ${o.orient}; margin: 12mm; }`;
  document.head.append(style); document.body.append(root); document.body.classList.add('printing');
  const done = () => { root.remove(); style.remove(); document.body.classList.remove('printing'); removeEventListener('afterprint', done); };
  addEventListener('afterprint', done); setTimeout(() => window.print(), 80);
  void MAXC;
}
