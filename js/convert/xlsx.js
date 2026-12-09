// Excel (.xlsx) and CSV -> editable table pages. Each sheet becomes one or more landscape pages
// with its cells as text boxes, fills and borders as shapes. Values are shown as Excel shows them
// (numbers, percentages and dates); formulas show their last calculated value.

import { NS, parseXml, kids, kid, descendants, num, readZipText, readRels, Assets, textObjFor, resolveFont, shapeRect, hex } from './core.js';
import { detectDir } from '../fonts.js';

const parseSafe = t => { try { return t ? parseXml(t) : null; } catch { return null; } };
const colIndex = ref => { let n = 0; for (const ch of ref.replace(/\d+/g, '')) n = n * 26 + ch.charCodeAt(0) - 64; return n - 1; };
const rowIndex = ref => num(ref.replace(/\D+/g, '')) - 1;

const BUILTIN = { 1: '0', 2: '0.00', 3: '#,##0', 4: '#,##0.00', 9: '0%', 10: '0.00%', 14: 'date', 15: 'date', 16: 'date', 17: 'date', 22: 'date', 45: 'time', 46: 'time', 47: 'time' };

function excelDate(v) {
  const ms = Math.round((v - 25569) * 86400000);
  const d = new Date(ms);
  const p = n => String(n).padStart(2, '0');
  return `${d.getUTCFullYear()}-${p(d.getUTCMonth() + 1)}-${p(d.getUTCDate())}`;
}
function formatValue(v, code) {
  const n = Number(v);
  if (!Number.isFinite(n)) return String(v);
  if (code === 'date' || /[dmy]{1,4}/i.test(code || '') && !/[#0]/.test(code || '')) return excelDate(n);
  if (!code || code === 'General') return String(Math.round(n * 1e9) / 1e9);
  const pct = /%/.test(code);
  const dec = (/\.(0+)/.exec(code) || [, ''])[1].length;
  const comma = /#,##/.test(code);
  let x = pct ? n * 100 : n;
  let s = x.toFixed(dec);
  if (comma) { const [i, f] = s.split('.'); s = i.replace(/\B(?=(\d{3})+(?!\d))/g, ',') + (f ? '.' + f : ''); }
  const cur = /^\[?\$?([^\d#.,\]]*)/.exec(code);
  const sym = /["\\]?([$€£﷼]|ر\.س|SAR|AED)/.exec(code);
  return (sym ? sym[1] + ' ' : '') + s + (pct ? '%' : '');
}

export async function convertXlsx(zip) {
  const wb = parseSafe(await readZipText(zip, 'xl/workbook.xml'));
  if (!wb) throw new Error('not an Excel file');
  const rels = await readRels(zip, 'xl/workbook.xml');
  const shared = [];
  const sst = parseSafe(await readZipText(zip, 'xl/sharedStrings.xml'));
  if (sst) for (const si of kids(sst, 'si')) shared.push(descendants(si, 't').map(t => t.textContent).join(''));
  // styles
  const styles = parseSafe(await readZipText(zip, 'xl/styles.xml'));
  const numFmts = new Map();
  const fonts = [], fills = [], borders = [], xfs = [];
  if (styles) {
    for (const nf of descendants(styles, 'numFmt')) numFmts.set(num(nf.getAttribute('numFmtId')), nf.getAttribute('formatCode'));
    const clr = c => (c ? (hex((c.getAttribute('rgb') || '').slice(-6)) || null) : null);
    for (const f of descendants(kid(styles, 'fonts'), 'font')) fonts.push({ b: !!kid(f, 'b'), i: !!kid(f, 'i'), sz: num((kid(f, 'sz') || { getAttribute: () => 11 }).getAttribute('val'), 11), color: clr(kid(f, 'color')), name: (kid(f, 'name') || { getAttribute: () => '' }).getAttribute('val') });
    for (const f of kids(kid(styles, 'fills'), 'fill')) { const pf = kid(f, 'patternFill'); fills.push(pf && pf.getAttribute('patternType') === 'solid' ? clr(kid(pf, 'fgColor')) : null); }
    for (const b of kids(kid(styles, 'borders'), 'border')) borders.push(['left', 'right', 'top', 'bottom'].some(s => { const e = kid(b, s); return e && e.getAttribute('style'); }));
    for (const x of kids(kid(styles, 'cellXfs'), 'xf')) {
      const al = kid(x, 'alignment');
      xfs.push({ font: num(x.getAttribute('fontId')), fill: num(x.getAttribute('fillId')), border: num(x.getAttribute('borderId')), fmt: num(x.getAttribute('numFmtId')), h: al && al.getAttribute('horizontal'), wrap: al && al.getAttribute('wrapText') === '1' });
    }
  }
  const pages = [];
  const pageW = 841.9, pageH = 595.3, margin = 36;
  for (const sh of descendants(wb, 'sheet')) {
    const rel = rels.get(sh.getAttributeNS(NS.r, 'id') || sh.getAttribute('r:id'));
    const sheet = rel && parseSafe(await readZipText(zip, rel.target));
    if (!sheet) continue;
    const rtl = (descendants(sheet, 'sheetView')[0] || { getAttribute: () => null }).getAttribute('rightToLeft') === '1';
    const colW = new Map();
    for (const c of descendants(sheet, 'col')) for (let i = num(c.getAttribute('min')); i <= num(c.getAttribute('max')); i++) colW.set(i - 1, num(c.getAttribute('width'), 9) * 5.25);
    const rowH = new Map();
    const cells = [];
    let maxC = 0;
    for (const r of descendants(sheet, 'row')) {
      const ri = num(r.getAttribute('r')) - 1;
      if (r.getAttribute('ht')) rowH.set(ri, num(r.getAttribute('ht')));
      for (const c of kids(r, 'c')) {
        const ref = c.getAttribute('r');
        const t = c.getAttribute('t');
        const vEl = kid(c, 'v');
        let val = vEl ? vEl.textContent : '';
        if (t === 's') val = shared[num(val)] ?? '';
        else if (t === 'inlineStr') val = descendants(c, 't').map(x => x.textContent).join('');
        else if (t === 'b') val = val === '1' ? 'TRUE' : 'FALSE';
        const xf = xfs[num(c.getAttribute('s'))] || {};
        const code = numFmts.get(xf.fmt) || BUILTIN[xf.fmt] || 'General';
        const isNum = !t || t === 'n';
        if (isNum && val !== '') val = formatValue(val, code);
        const ci = colIndex(ref);
        maxC = Math.max(maxC, ci);
        if (val === '' && !(xf.fill && fills[xf.fill]) && !borders[xf.border]) continue;
        cells.push({ r: rowIndex(ref), c: ci, val, xf, isNum });
      }
    }
    if (!cells.length) continue;
    const ncol = maxC + 1;
    // Columns grow to fit their longest value (Excel would clip it; a PDF reads better when nothing is cut).
    const need = new Array(ncol).fill(0);
    for (const c of cells) {
      if (c.xf.wrap) continue;
      const sz = (fonts[c.xf.font] || { sz: 11 }).sz;
      need[c.c] = Math.max(need[c.c], Math.min(260, String(c.val).length * sz * 0.56 + 8));
    }
    const widths = Array.from({ length: ncol }, (_, i) => Math.max(colW.get(i) || 48, need[i]));
    const total = widths.reduce((a, b) => a + b, 0);
    const avail = pageW - margin * 2;
    const k = Math.min(1.4, total > avail ? Math.max(0.45, avail / total) : 1);
    const cw = widths.map(w => w * k);
    const tableW = cw.reduce((a, b) => a + b, 0);
    const left = rtl ? pageW - margin - tableW : margin;
    const colX = i => (rtl ? left + tableW - cw.slice(0, i + 1).reduce((a, b) => a + b, 0) : left + cw.slice(0, i).reduce((a, b) => a + b, 0));
    const rowsUsed = [...new Set(cells.map(c => c.r))].sort((a, b) => a - b);
    const byRow = new Map();
    for (const c of cells) { if (!byRow.has(c.r)) byRow.set(c.r, []); byRow.get(c.r).push(c); }
    let page = { w: pageW, h: pageH, objs: [] }; pages.push(page);
    let y = margin;
    let prevRow = rowsUsed[0];
    for (const ri of rowsUsed) {
      y += Math.max(0, ri - prevRow - 1) * 15 * 0.6; // gaps between used rows stay small
      prevRow = ri;
      const h = (rowH.get(ri) || 15) * Math.max(0.8, k);
      if (y + h > pageH - margin) { page = { w: pageW, h: pageH, objs: [] }; pages.push(page); y = margin; }
      for (const c of byRow.get(ri)) {
        const f = fonts[c.xf.font] || { sz: 11 };
        const fill = fills[c.xf.fill];
        const x = colX(c.c), w = cw[c.c];
        if (fill || borders[c.xf.border]) page.objs.push(shapeRect(x, y, w, h, { fill: fill || null, stroke: borders[c.xf.border] ? '#444444' : null, width: 0.5 }));
        if (c.val === '') continue;
        const dir = detectDir(c.val, 'ltr');
        const align = c.xf.h === 'center' ? 'center' : c.xf.h === 'right' ? 'right' : c.xf.h === 'left' ? 'left' : (c.isNum ? (rtl ? 'left' : 'right') : (dir === 'rtl' ? 'right' : 'left'));
        const p = { text: String(c.val), fontName: f.name, size: Math.max(5, f.sz * Math.max(0.7, k)), bold: f.b, italic: f.i, color: f.color || '#000000', align, dir, lineMul: 1.15 };
        await resolveFont(p);
        const o = textObjFor(p, x + 2, y + 1, Math.max(8, w - 4));
        o.autoWidth = false;
        if (o.h > h * 1.5) { /* long text: let it wrap inside the cell */ }
        o.y = y + Math.max(0, (h - Math.min(o.h, h)) / 2);
        page.objs.push(o);
      }
      y += h;
    }
  }
  if (!pages.length) throw new Error('empty workbook');
  return { pages, assets: [], warnings: {} };
}

// Comma-, semicolon- or tab-separated text.
export function parseDelimited(text) {
  const first = text.split(/\r?\n/, 1)[0] || '';
  const delim = [',', ';', '\t'].map(d => [d, first.split(d).length]).sort((a, b) => b[1] - a[1])[0][0];
  const rows = []; let row = [], cur = '', q = false;
  for (let i = 0; i < text.length; i++) {
    const ch = text[i];
    if (q) { if (ch === '"') { if (text[i + 1] === '"') { cur += '"'; i++; } else q = false; } else cur += ch; }
    else if (ch === '"') q = true;
    else if (ch === delim) { row.push(cur); cur = ''; }
    else if (ch === '\n' || ch === '\r') { if (ch === '\r' && text[i + 1] === '\n') i++; row.push(cur); rows.push(row); row = []; cur = ''; }
    else cur += ch;
  }
  if (cur !== '' || row.length) { row.push(cur); rows.push(row); }
  return rows.filter(r => r.some(c => c !== ''));
}

export async function convertTable(rows) {
  const pageW = 841.9, pageH = 595.3, margin = 36;
  const ncol = Math.max(...rows.map(r => r.length));
  const rtl = rows.slice(0, 5).some(r => r.some(c => /[\u0600-\u06FF]/.test(c)));
  const lens = Array.from({ length: ncol }, (_, i) => Math.min(40, Math.max(4, ...rows.slice(0, 200).map(r => (r[i] || '').length))));
  const raw = lens.map(l => l * 6 + 12);
  const total = raw.reduce((a, b) => a + b, 0);
  const k = total > pageW - margin * 2 ? (pageW - margin * 2) / total : 1;
  const cw = raw.map(w => w * k);
  const tableW = cw.reduce((a, b) => a + b, 0);
  const left = rtl ? pageW - margin - tableW : margin;
  const colX = i => (rtl ? left + tableW - cw.slice(0, i + 1).reduce((a, b) => a + b, 0) : left + cw.slice(0, i).reduce((a, b) => a + b, 0));
  const pages = [];
  let page = { w: pageW, h: pageH, objs: [] }; pages.push(page);
  let y = margin;
  const h = 18;
  for (const [ri, row] of rows.entries()) {
    if (y + h > pageH - margin) { page = { w: pageW, h: pageH, objs: [] }; pages.push(page); y = margin; }
    for (let c = 0; c < ncol; c++) {
      const v = row[c] ?? '';
      page.objs.push(shapeRect(colX(c), y, cw[c], h, { fill: ri === 0 ? '#EEEEEE' : null, stroke: '#999999', width: 0.5 }));
      if (!v) continue;
      const dir = detectDir(v, 'ltr');
      const p = { text: v, fontName: '', size: 10 * Math.max(0.75, k), bold: ri === 0, color: '#000000', align: /^-?[\d.,%\s$€£]+$/.test(v) ? (rtl ? 'left' : 'right') : (dir === 'rtl' ? 'right' : 'left'), dir, lineMul: 1.15 };
      await resolveFont(p);
      const o = textObjFor(p, colX(c) + 3, y + 2, cw[c] - 6);
      o.y = y + Math.max(0, (h - Math.min(o.h, h)) / 2);
      page.objs.push(o);
    }
    y += h;
  }
  return { pages, assets: [], warnings: {} };
}
