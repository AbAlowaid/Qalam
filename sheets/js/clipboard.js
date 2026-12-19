// Clipboard: copy and cut keep formulas, formats and merges for pasting inside Daftar, and also write plain text
// and an HTML table so other programs get something useful. Paste understands Daftar, Excel, Google Sheets,
// web tables and plain tab/comma separated text.
import './engine/doc-ops.js';
import { MAXC, MAXR } from './engine/values.js';
import { normRange } from './engine/model.js';
import { parseCsv } from './engine/csv.js';
import { esc } from './util.js';
import { t } from './i18n.js';

const MARK = 'daftar-clip-';
let last = null; // most recent internal payload { id, payload, text }

function tsv(app, sheet, g) {
  const lines = [];
  for (let r = g.r1; r <= g.r2; r++) {
    const row = [];
    for (let c = g.c1; c <= g.c2; c++) {
      const cell = sheet.getCell(r, c); let s = '';
      if (cell && cell.v !== null && cell.v !== undefined) s = app.doc.display(sheet, r, c, { maxLen: 40 }).text;
      row.push(/[\t\n\r"]/.test(s) ? '"' + s.replace(/"/g, '""') + '"' : s);
    }
    lines.push(row.join('\t'));
  }
  return lines.join('\r\n');
}
function htmlTable(app, sheet, g, id) {
  const st = app.doc.wb.styles; let out = `<meta charset="utf-8"><table data-${MARK}${id}="1" dir="${sheet.rtl ? 'rtl' : 'ltr'}" style="border-collapse:collapse"><tbody>`;
  for (let r = g.r1; r <= g.r2; r++) {
    out += '<tr>';
    for (let c = g.c1; c <= g.c2; c++) {
      const cell = sheet.getCell(r, c); const s = st.get(sheet.styleAt(r, c)); const m = sheet.mergeAt(r, c);
      if (m && (m.r1 !== r || m.c1 !== c)) continue;
      const css = []; if (s.b) css.push('font-weight:700'); if (s.i) css.push('font-style:italic'); if (s.u) css.push('text-decoration:underline'); if (s.c) css.push('color:' + s.c); if (s.bg) css.push('background:' + s.bg);
      if (s.ha) css.push('text-align:' + { l: 'left', c: 'center', r: 'right', j: 'justify' }[s.ha]); if (s.sz) css.push(`font-size:${s.sz}pt`);
      const text = cell && cell.v !== null && cell.v !== undefined ? app.doc.display(sheet, r, c, { maxLen: 40 }).text : '';
      out += `<td${m ? ` colspan="${m.c2 - m.c1 + 1}" rowspan="${m.r2 - m.r1 + 1}"` : ''} style="${esc(css.join(';'))}">${esc(text).replace(/\n/g, '<br>')}</td>`;
    }
    out += '</tr>';
  }
  return out + '</tbody></table>';
}

export function copy(app, { cut = false } = {}, ev = null) {
  const g = app.sel.last; if (!g) return false; const sheet = app.sheet;
  const range = normRange(g); if ((range.r2 - range.r1 + 1) * (range.c2 - range.c1 + 1) > 1500000) { app.toast(t('That range is too large to copy.', 'النطاق أكبر من أن يُنسخ.'), { kind: 'bad' }); return false; }
  // many selected ranges: only when they share rows or columns, like other spreadsheets
  const ranges = app.sel.ranges; if (ranges.length > 1) {
    const sameRows = ranges.every(x => x.r1 === ranges[0].r1 && x.r2 === ranges[0].r2), sameCols = ranges.every(x => x.c1 === ranges[0].c1 && x.c2 === ranges[0].c2);
    if (!sameRows && !sameCols) { app.toast(t("Can't copy several separate ranges at once.", 'لا يمكن نسخ عدة نطاقات منفصلة معاً.'), { kind: 'bad' }); return false; }
  }
  const id = Math.random().toString(36).slice(2, 9);
  const payload = app.doc.copyPayload(sheet, range); const text = tsv(app, sheet, range); const html = htmlTable(app, sheet, range, id);
  last = { id, payload, text, cut, sheet: sheet.id, range };
  app.grid.copyRange = { ...range, sheet };
  app.grid.invalidate();
  if (ev && ev.clipboardData) { ev.clipboardData.setData('text/plain', text); ev.clipboardData.setData('text/html', html); ev.preventDefault(); }
  else if (navigator.clipboard && navigator.clipboard.write && window.ClipboardItem) {
    navigator.clipboard.write([new ClipboardItem({ 'text/plain': new Blob([text], { type: 'text/plain' }), 'text/html': new Blob([html], { type: 'text/html' }) })]).catch(() => navigator.clipboard.writeText(text).catch(() => {}));
  } else if (navigator.clipboard) navigator.clipboard.writeText(text).catch(() => {});
  return true;
}

// What a cell shows, the way a browser would lay it out: runs of white space collapse, <br> and block ends break lines.
function cellTextOf(td) {
  const walk = (node, out) => {
    for (const n of node.childNodes) {
      if (n.nodeType === 3) out.push(n.nodeValue.replace(/[ \t\r\n\f]+/g, ' '));
      else if (n.nodeType === 1) {
        const tag = n.tagName.toLowerCase(); if (tag === 'script' || tag === 'style' || tag === 'template') continue;
        if (tag === 'br') { out.push('\n'); continue; }
        const block = /^(p|div|li|tr|h[1-6])$/.test(tag); if (block && out.length && !/\n$/.test(out[out.length - 1])) out.push('\n');
        walk(n, out); if (block && !/\n$/.test(out[out.length - 1] || '')) out.push('\n');
      }
    }
  };
  const out = []; walk(td, out);
  return out.join('').replace(/\u00a0/g, ' ').split('\n').map(l => l.trim()).join('\n').replace(/^\n+|\n+$/g, '');
}
// Google Sheets keeps the real value next to the text it shows: {"1":3,"3":1234.5} number, {"1":2,"2":"x"} text, {"1":4,"4":1} boolean.
function sheetsValue(td) {
  const raw = td.getAttribute('data-sheets-value'); if (!raw) return null;
  try { const v = JSON.parse(raw); if (v[1] === 3 && Number.isFinite(v[3])) return String(v[3]); if (v[1] === 4 && (v[4] === 0 || v[4] === 1)) return v[4] ? 'TRUE' : 'FALSE'; } catch { /* use the shown text */ }
  return null;
}

export function parseHtmlTable(html, app) {
  const doc = new DOMParser().parseFromString(html, 'text/html'); const table = doc.querySelector('table'); if (!table) return null;
  const rows = []; const merges = []; const taken = [];
  [...table.rows].forEach((tr, r) => {
    rows[r] = rows[r] || []; taken[r] = taken[r] || []; let c = 0;
    [...tr.children].forEach(td => {
      if (!/^t[dh]$/i.test(td.tagName)) return; while (taken[r][c]) c++;
      const cs = Math.min(parseInt(td.getAttribute('colspan') || '1', 10) || 1, 1000), rs = Math.min(parseInt(td.getAttribute('rowspan') || '1', 10) || 1, 100000);
      const style = td.style; const s = {};
      if (/bold|[7-9]00/.test(style.fontWeight)) s.b = true; if (style.fontStyle === 'italic') s.i = true; if (/underline/.test(style.textDecoration)) s.u = 1;
      const col = cssColor(style.color), bg = cssColor(style.backgroundColor); if (col && col !== '#000000') s.c = col; if (bg && bg !== '#FFFFFF') s.bg = bg;
      if (style.textAlign && /left|right|center|justify/.test(style.textAlign)) s.ha = style.textAlign[0];
      rows[r][c] = { text: sheetsValue(td) ?? cellTextOf(td), s };
      for (let i = 0; i < rs; i++) for (let j = 0; j < cs; j++) { taken[r + i] = taken[r + i] || []; taken[r + i][c + j] = true; if (i || j) { rows[r + i] = rows[r + i] || []; rows[r + i][c + j] = { text: '', s: {} }; } }
      if (cs > 1 || rs > 1) merges.push({ r1: r, c1: c, r2: r + rs - 1, c2: c + cs - 1 });
      c += cs;
    });
  });
  void app; return { rows, merges };
}
function cssColor(v) { if (!v) return null; const m = /rgba?\((\d+),\s*(\d+),\s*(\d+)/.exec(v); if (m) return '#' + [m[1], m[2], m[3]].map(x => (+x).toString(16).padStart(2, '0')).join('').toUpperCase(); if (/^#[0-9a-f]{6}$/i.test(v)) return v.toUpperCase(); return null; }

// Paste text/html/internal into the selection. mode: 'all' | 'values' | 'formulas' | 'formats' | ...
export function pasteData(app, data, mode = 'all', opts = {}) {
  const sheet = app.sheet; const dest = app.sel.last; if (!dest) return false;
  const r0 = Math.min(dest.r1, dest.r2), c0 = Math.min(dest.c1, dest.c2);
  const html = data.html || '', text = data.text || '';
  // 1. internal
  const mk = new RegExp(MARK + '([a-z0-9]+)').exec(html);
  if (last && ((mk && mk[1] === last.id) || (!html && text === last.text))) {
    const res = app.doc.pastePayload(sheet, r0, c0, last.payload, mode, { ...opts, dest: normRange(dest), cut: last.cut && last.sheet === sheet.id && mode === 'all' });
    if (res && res.ok === false) { app.toast(t("Can't paste here: it would go past the edge of the sheet.", 'لا يمكن اللصق هنا: سيتجاوز حدّ الورقة.'), { kind: 'bad' }); return false; }
    if (last.cut) { last.cut = false; app.grid.copyRange = null; }
    app.afterPaste(r0, c0, last.payload.h, last.payload.w, !!opts.transpose); return true;
  }
  // 2. HTML table from another program
  if (html && /<table/i.test(html) && mode !== 'formats') {
    const tbl = parseHtmlTable(html, app);
    if (tbl && tbl.rows.length) {
      const h = tbl.rows.length, w = Math.max(...tbl.rows.map(r => r.length));
      const payloadRows = [];
      app.doc.run('Paste', () => {
        for (let i = 0; i < h; i++) for (let j = 0; j < w; j++) {
          const cell = (tbl.rows[i] || [])[j]; if (!cell) continue; const r = r0 + i, c = c0 + j; if (r >= MAXR || c >= MAXC) continue;
          app.doc.setInput(sheet, r, c, cell.text);
          if (mode === 'all' && Object.keys(cell.s).length) app.doc.styleRange(sheet, [{ r1: r, c1: c, r2: r, c2: c }], cell.s);
        }
        if (mode === 'all') for (const m of tbl.merges) app.doc.merge(sheet, { r1: r0 + m.r1, c1: c0 + m.c1, r2: r0 + m.r2, c2: c0 + m.c2 });
      });
      void payloadRows; app.afterPaste(r0, c0, h, w); return true;
    }
  }
  // 3. text: tab separated (Excel, Sheets) or comma separated
  if (text) {
    const hasTab = text.includes('\t'); const rows = parseCsv(text.replace(/\r\n?/g, '\n').replace(/\n$/, ''), hasTab ? '\t' : (opts.csv ? ',' : '\u0000')).rows;
    const h = rows.length, w = Math.max(1, ...rows.map(r => r.length));
    // one value pasted over a bigger selection fills it
    const d = normRange(dest); const dh = d.r2 - d.r1 + 1, dw = d.c2 - d.c1 + 1;
    if (h === 1 && w === 1 && (dh > 1 || dw > 1)) { app.doc.run('Paste', () => { for (const g of app.sel.ranges) for (let r = g.r1; r <= Math.min(g.r2, g.r1 + 5e5); r++) for (let c = g.c1; c <= g.c2; c++) app.doc.setInput(sheet, r, c, rows[0][0]); }); app.afterPaste(d.r1, d.c1, dh, dw); return true; }
    if (r0 + h > MAXR || c0 + w > MAXC) { app.toast(t("Can't paste here: it would go past the edge of the sheet.", 'لا يمكن اللصق هنا: سيتجاوز حدّ الورقة.'), { kind: 'bad' }); return false; }
    app.doc.setMatrix(sheet, r0, c0, rows); app.afterPaste(r0, c0, h, w); return true;
  }
  return false;
}

export async function pasteFromSystem(app, mode = 'all', opts = {}) {
  try {
    if (navigator.clipboard && navigator.clipboard.read) {
      const items = await navigator.clipboard.read(); let html = '', text = '';
      for (const it of items) { if (it.types.includes('text/html')) html = await (await it.getType('text/html')).text(); if (it.types.includes('text/plain')) text = await (await it.getType('text/plain')).text(); }
      return pasteData(app, { html, text }, mode, opts);
    }
    if (navigator.clipboard && navigator.clipboard.readText) return pasteData(app, { text: await navigator.clipboard.readText() }, mode, opts);
  } catch { /* permission denied */ }
  if (last) return pasteData(app, { html: '', text: last.text }, mode, opts);
  app.toast(t('Press Ctrl+V to paste. The browser only allows it from the keyboard.', 'اضغط Ctrl+V للصق. يسمح المتصفح بذلك من لوحة المفاتيح فقط.'));
  return false;
}
export const hasInternal = () => !!last;
