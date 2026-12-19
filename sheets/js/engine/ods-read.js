// OpenDocument spreadsheets (.ods, from LibreOffice, Apple Numbers exports and others): values, formulas, merged
// cells, sheet names and column widths. Fonts, colours and borders are not carried over; the person is told.
import { parseXml, kid, kids, attr, textOf } from './xml.js';
import { Doc } from './doc.js';
import { MAXC, MAXR, dateSerial, quoteSheet } from './values.js';

const MAX_REPEAT = 256, MAX_ROW_REPEAT = 1000;
const NF = { date: 'yyyy-mm-dd', datetime: 'yyyy-mm-dd hh:mm', time: 'hh:mm:ss', percent: '0%', currency: '#,##0.00' };

// "2.267cm", "0.9in", "12pt" -> CSS pixels
const toPx = s => { const m = /^([\d.]+)\s*(cm|mm|in|pt|px)?$/.exec(s || ''); if (!m) return null; const n = +m[1]; return Math.round(n * ({ cm: 37.8, mm: 3.78, in: 96, pt: 1.333, px: 1 }[m[2] || 'px'])); };

// ODF formulas: of:=SUM([.A1:.B2];[$Sheet2.C3]) -> SUM(A1:B2,Sheet2!C3)
export function convertFormula(raw) {
  let s = String(raw || ''); const m = /^(?:of:|oooc:|ooow:)?=/.exec(s); if (!m) return null; s = s.slice(m[0].length);
  let out = '';
  const sheetPart = t => { // "$'My sheet'.A1" | "$Sheet.A1" | ".A1" -> { sheet, ref }
    let rest = t.replace(/^\$(?!\$?[A-Z]+\$?\d)/, ''); let sheet = null;
    if (rest[0] === "'") { const e = rest.search(/'\./); if (e > 0) { sheet = rest.slice(1, e).replace(/''/g, "'"); rest = rest.slice(e + 1); } }
    else { const dot = rest.indexOf('.'); if (dot > 0) { sheet = rest.slice(0, dot); rest = rest.slice(dot); } }
    return { sheet, ref: rest.replace(/^\./, '') };
  };
  for (let i = 0; i < s.length; i++) {
    const ch = s[i];
    if (ch === '"') { let j = i + 1; while (j < s.length && !(s[j] === '"' && s[j + 1] !== '"')) j += s[j] === '"' ? 2 : 1; out += s.slice(i, j + 1); i = j; continue; }
    if (ch === '[') {
      const j = s.indexOf(']', i); if (j < 0) return null;
      const parts = s.slice(i + 1, j).split(/:(?=[$.'])/).map(sheetPart); const first = parts[0];
      const refs = parts.map(p => p.ref).join(':');
      out += (first.sheet ? quoteSheet(first.sheet) + '!' : '') + refs; i = j; continue;
    }
    out += ch === ';' ? ',' : ch;
  }
  return out;
}

const cellText = c => {
  const ps = kids(c, 'p'); if (!ps.length) return '';
  return ps.map(p => { let t = textOf(p); for (const x of p.c) if (x.n === 'tab') t += '\t'; return t; }).join('\n');
};

export async function readOds(bytes, JSZip) {
  const zip = await JSZip.loadAsync(bytes); const file = zip.file('content.xml'); if (!file) throw new Error('not an OpenDocument file');
  const root = parseXml(await file.async('string')); const body = kid(kid(root, 'body'), 'spreadsheet');
  if (!body) throw new Error('no spreadsheet');
  const doc = new Doc(); const wb = doc.wb; wb.sheets.length = 0;
  // column widths by style name
  const widths = new Map();
  for (const st of kids(kid(root, 'automatic-styles'), 'style')) { const p = kid(st, 'table-column-properties'); if (p && p.a['column-width']) widths.set(st.a.name, toPx(p.a['column-width'])); }
  let formulas = 0, droppedFormulas = 0, tables = 0;
  const styleOf = k => wb.styles.intern({ nf: NF[k] });
  for (const t of kids(body, 'table')) {
    const sh = wb.addSheet((t.a.name || 'Sheet' + (wb.sheets.length + 1)).slice(0, 31)); tables++;
    // columns
    let col = 0;
    const colsOf = el => { for (const c of el.c) { if (c.n === 'table-column') { const rep = Math.min(+(c.a['number-columns-repeated'] || 1), 1024), w = widths.get(c.a['default-cell-style-name'] ? '' : c.a['style-name']) ?? widths.get(c.a['style-name']); if (w) for (let i = 0; i < rep && col + i < MAXC; i++) sh.colSize.set(col + i, w); col += rep; } else if (c.n === 'table-header-columns' || c.n === 'table-columns') colsOf(c); } };
    colsOf(t);
    let r = 0;
    const rowsOf = el => {
      for (const row of el.c) {
        if (row.n === 'table-header-rows' || row.n === 'table-rows' || row.n === 'table-row-group') { rowsOf(row); continue; }
        if (row.n !== 'table-row') continue;
        const rep = +(row.a['number-rows-repeated'] || 1); let c = 0; const cells = [];
        for (const cell of row.c) {
          if (cell.n !== 'table-cell' && cell.n !== 'covered-table-cell') continue;
          const crep = +(cell.a['number-columns-repeated'] || 1); const type = cell.a['value-type'];
          const f = cell.a.formula; const text = cellText(cell);
          if (cell.n === 'table-cell' && (type || f || text)) {
            let v = null, nf = null;
            switch (type) {
              case 'float': v = +cell.a.value; break;
              case 'percentage': v = +cell.a.value; nf = 'percent'; break;
              case 'currency': v = +cell.a.value; nf = 'currency'; break;
              case 'boolean': v = cell.a['boolean-value'] === 'true'; break;
              case 'date': { const m = /^(-?\d+)-(\d\d)-(\d\d)(?:T(\d\d):(\d\d)(?::(\d\d(?:\.\d+)?))?)?/.exec(cell.a['date-value'] || ''); if (m) { v = dateSerial(+m[1], +m[2], +m[3]) + (m[4] ? (+m[4] * 3600 + +m[5] * 60 + +(m[6] || 0)) / 86400 : 0); nf = m[4] ? 'datetime' : 'date'; } break; }
              case 'time': { const m = /^PT(\d+)H(\d+)M(\d+(?:\.\d+)?)S/.exec(cell.a['time-value'] || ''); if (m) { v = (+m[1] * 3600 + +m[2] * 60 + +m[3]) / 86400; nf = 'time'; } break; }
              case 'string': v = cell.a['string-value'] !== undefined ? cell.a['string-value'] : text; break;
              default: v = text || null;
            }
            if (typeof v === 'number' && !Number.isFinite(v)) v = null;
            const fx = f ? convertFormula(f) : null; if (f) { if (fx) formulas++; else droppedFormulas++; }
            if (v !== null || fx) {
              const o = fx ? { f: fx, v } : { v }; if (nf) o.s = styleOf(nf);
              for (let i = 0; i < Math.min(crep, MAX_REPEAT) && c + i < MAXC; i++) cells.push([c + i, o]);
              const cs = +(cell.a['number-columns-spanned'] || 1), rs = +(cell.a['number-rows-spanned'] || 1);
              if ((cs > 1 || rs > 1) && crep === 1) sh.merges.push({ r1: r, c1: c, r2: Math.min(r + rs - 1, MAXR - 1), c2: Math.min(c + cs - 1, MAXC - 1) });
            }
          }
          c += crep;
        }
        if (cells.length) for (let k = 0; k < Math.min(rep, MAX_ROW_REPEAT) && r + k < MAXR; k++) for (const [cc, o] of cells) sh.putCell(r + k, cc, { ...o });
        r += rep;
      }
    };
    rowsOf(t);
  }
  if (!tables) throw new Error('no sheets');
  wb.active = 0;
  doc.calc.rebuild(); doc.calc.recalc([]);
  const notes = [{ en: 'Fonts, colours and borders are not read from OpenDocument files. Values, formulas, merged cells, sheet names and column widths are kept.', ar: 'لا تُقرأ الخطوط والألوان والحدود من ملفات OpenDocument. تُحفظ القيم والصيغ والخلايا المدمجة وأسماء الأوراق وعروض الأعمدة.' }];
  if (droppedFormulas) notes.push({ en: droppedFormulas + ' formulas could not be converted and kept their last values.', ar: 'تعذّر تحويل ' + droppedFormulas + ' من الصيغ وبقيت قيمها الأخيرة.' });
  doc.importNotes = notes; doc.undoStack.length = 0; doc.dirty = false; void formulas; void attr;
  return doc;
}
