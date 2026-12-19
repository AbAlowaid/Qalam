// Larger edits built on Doc: paste with formula adjustment, autofill series, moving cells, fill down/right.
import { Doc } from './doc.js';
import { MAXR, MAXC, parseNumber, E, isErr, rangeName } from './values.js';
import { compile, offsetFormula, rewrite } from './parser.js';
import { isDateFormat } from './numfmt.js';
import { normRange } from './model.js';

const P = Doc.prototype;
const cloneCell = c => ({ ...c, spill: undefined, of: undefined });

// Copy a range into a payload that can be pasted anywhere (this workbook or another).
P.copyPayload = function (sheet, range) {
  const g = normRange(range); const rows = [];
  for (let r = g.r1; r <= g.r2; r++) {
    const row = [];
    for (let c = g.c1; c <= g.c2; c++) {
      const cell = sheet.getCell(r, c); const sid = sheet.styleAt(r, c);
      const o = { s: this.wb.styles.get(sid) };
      if (cell) { if (cell.f !== undefined) { o.f = cell.f; o.v = cell.v; } else o.v = cell.v; }
      const k = r * MAXC + c; if (sheet.links.has(k)) o.link = sheet.links.get(k); if (sheet.notes.has(k)) o.note = sheet.notes.get(k);
      row.push(o);
    }
    rows.push(row);
  }
  const merges = sheet.merges.filter(m => m.r1 >= g.r1 && m.r2 <= g.r2 && m.c1 >= g.c1 && m.c2 <= g.c2).map(m => ({ r1: m.r1 - g.r1, c1: m.c1 - g.c1, r2: m.r2 - g.r1, c2: m.c2 - g.c1 }));
  const widths = []; for (let c = g.c1; c <= g.c2; c++) widths.push(sheet.colSize.over.get(c));
  return { rows, h: rows.length, w: rows[0] ? rows[0].length : 0, origin: { r: g.r1, c: g.c1, sheet: sheet.id }, merges, widths };
};

// mode: all | values | formulas | formats | widths | valuesFormats ; opts: { transpose, op, skipBlanks, cut }
P.pastePayload = function (sheet, r0, c0, payload, mode = 'all', opts = {}) {
  const { transpose = false, op = null, skipBlanks = false } = opts;
  let { rows } = payload; let h = payload.h, w = payload.w;
  if (transpose) { const t = []; for (let c = 0; c < w; c++) { const row = []; for (let r = 0; r < h; r++) row.push(rows[r][c]); t.push(row); } rows = t; [h, w] = [w, h]; }
  // fill the destination range if it is a whole multiple of the source, otherwise paste once
  let tileR = 1, tileC = 1; if (opts.dest) { const d = normRange(opts.dest); const dh = d.r2 - d.r1 + 1, dw = d.c2 - d.c1 + 1; if (dh > h && dh % h === 0) tileR = dh / h; if (dw > w && dw % w === 0) tileC = dw / w; }
  if (r0 + h * tileR > MAXR || c0 + w * tileC > MAXC) return { ok: false, error: 'range' };
  const sameSheet = payload.origin.sheet === sheet.id;
  const st = this.wb.styles;
  return this.run(opts.cut ? 'Move' : 'Paste', () => {
    for (let tr = 0; tr < tileR; tr++) for (let tc = 0; tc < tileC; tc++) {
      const br = r0 + tr * h, bc = c0 + tc * w;
      for (let i = 0; i < h; i++) for (let j = 0; j < w; j++) {
        const src = rows[i][j]; const r = br + i, c = bc + j; const old = sheet.getCell(r, c);
        if (mode === 'widths') continue;
        if (skipBlanks && (src.v === null || src.v === undefined) && src.f === undefined) continue;
        let cell = old ? { ...old } : {}; delete cell.of; delete cell.spill;
        if (mode === 'all' || mode === 'formulas' || mode === 'values' || mode === 'valuesFormats') {
          if (src.f !== undefined && (mode === 'all' || mode === 'formulas') && !op) {
            const dr = r - (transpose ? 0 : payload.origin.r + i), dc = c - (transpose ? 0 : payload.origin.c + j);
            let f = src.f; if (!opts.cut) { const cp = compile(f); if (cp.ast) f = offsetFormula(f, cp.ast, transpose ? 0 : dr, transpose ? 0 : dc); }
            cell.f = f; cell.v = null;
          } else {
            let v = src.v === undefined ? null : src.v;
            if (op && typeof v === 'number') { const cur = old && typeof old.v === 'number' ? old.v : 0; v = op === 'add' ? cur + v : op === 'sub' ? cur - v : op === 'mul' ? cur * v : op === 'div' ? (v === 0 ? E.DIV0 : cur / v) : v; if (old && old.f !== undefined) { delete cell.f; } }
            else if (op && old && typeof old.v === 'number' && typeof v !== 'number') v = old.v;
            delete cell.f; cell.v = v;
          }
        }
        if (mode === 'all' || mode === 'formats' || mode === 'valuesFormats') {
          const sid = st.intern(mode === 'valuesFormats' ? { nf: src.s.nf } : src.s);
          if (mode === 'valuesFormats') { const cur = { ...st.get(old ? old.s || 0 : 0) }; const nid = st.patch(sheet.styleAt(r, c), { nf: src.s.nf || null }); if (nid) cell.s = nid; else delete cell.s; }
          else if (sid) cell.s = sid; else delete cell.s;
        }
        if (cell.v === undefined && cell.f === undefined && cell.s === undefined) this.setCellRaw(sheet, r, c, null); else this.setCellRaw(sheet, r, c, cell);
        if (mode === 'all') {
          const k = r * MAXC + c; if (src.link) sheet.links.set(k, src.link); else if (!old) sheet.links.delete(k); if (src.note) sheet.notes.set(k, src.note);
        }
      }
      if (mode === 'all' || mode === 'formats') {
        for (const m of payload.merges || []) { const mm = transpose ? { r1: m.c1, c1: m.r1, r2: m.c2, c2: m.r2 } : m; const g = { r1: br + mm.r1, c1: bc + mm.c1, r2: br + mm.r2, c2: bc + mm.c2 }; sheet.merges = sheet.merges.filter(x => !(x.r1 <= g.r2 && x.r2 >= g.r1 && x.c1 <= g.c2 && x.c2 >= g.c1)); sheet.merges.push(g); this.tx.structural = true; }
      }
    }
    if (mode === 'widths' || mode === 'all' && false) { const total = []; payload.widths.forEach((wv, j) => { if (wv !== undefined) this.setSizes(sheet, 'col', [c0 + j], wv); }); }
    if (opts.cut && sameSheet) {
      // clear the source (cells outside the destination block) and repoint references to the moved cells
      const o = payload.origin; const srcG = { r1: o.r, c1: o.c, r2: o.r + payload.h - 1, c2: o.c + payload.w - 1 };
      const dstG = { r1: r0, c1: c0, r2: r0 + h - 1, c2: c0 + w - 1 };
      for (let r = srcG.r1; r <= srcG.r2; r++) for (let c = srcG.c1; c <= srcG.c2; c++) { if (r >= dstG.r1 && r <= dstG.r2 && c >= dstG.c1 && c <= dstG.c2) continue; const x = sheet.getCell(r, c); if (x) this.setCellRaw(sheet, r, c, null); }
      sheet.merges = sheet.merges.filter(m => !(m.r1 >= srcG.r1 && m.r2 <= srcG.r2 && m.c1 >= srcG.c1 && m.c2 <= srcG.c2 && !(m.r1 >= dstG.r1 && m.r2 <= dstG.r2)));
      this.repointReferences(sheet, srcG, r0 - srcG.r1, c0 - srcG.c1);
    }
    return { ok: true };
  });
};

// After cells move by (dr, dc), formulas anywhere that pointed into the old block now point at the new place.
P.repointReferences = function (sheet, srcG, dr, dc) {
  for (const sh of this.wb.sheets) for (const [k, cell] of [...sh.cells]) {
    if (cell.f === undefined || cell.of) continue; const cp = compile(cell.f); if (!cp.ast) continue;
    const nf = rewrite(cell.f, cp.ast, n => {
      const on = (n.sheet == null ? sh : this.wb.sheetByName(n.sheet)); if (on !== sheet) return null;
      if (n.r1 >= srcG.r1 && n.r2 <= srcG.r2 && n.c1 >= srcG.c1 && n.c2 <= srcG.c2 && n.kind !== 'col' && n.kind !== 'row') return { ...n, r1: n.r1 + dr, r2: n.r2 + dr, c1: n.c1 + dc, c2: n.c2 + dc };
      return null;
    });
    if (nf !== cell.f) { const r = Math.floor(k / MAXC), c = k - r * MAXC; this.setCellRaw(sh, r, c, { ...cell, f: nf }); }
  }
};

// ---- autofill ------------------------------------------------------------------------------------------------------
const LISTS = [
  ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'],
  ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'],
  ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'], ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'],
  ['يناير', 'فبراير', 'مارس', 'أبريل', 'مايو', 'يونيو', 'يوليو', 'أغسطس', 'سبتمبر', 'أكتوبر', 'نوفمبر', 'ديسمبر'],
  ['كانون الثاني', 'شباط', 'آذار', 'نيسان', 'أيار', 'حزيران', 'تموز', 'آب', 'أيلول', 'تشرين الأول', 'تشرين الثاني', 'كانون الأول'],
  ['محرم', 'صفر', 'ربيع الأول', 'ربيع الآخر', 'جمادى الأولى', 'جمادى الآخرة', 'رجب', 'شعبان', 'رمضان', 'شوال', 'ذو القعدة', 'ذو الحجة'],
  ['الأحد', 'الاثنين', 'الثلاثاء', 'الأربعاء', 'الخميس', 'الجمعة', 'السبت'], ['السبت', 'الأحد', 'الاثنين', 'الثلاثاء', 'الأربعاء', 'الخميس', 'الجمعة'],
  ['Q1', 'Q2', 'Q3', 'Q4'], ['الربع الأول', 'الربع الثاني', 'الربع الثالث', 'الربع الرابع'],
];
const listIndex = v => { if (typeof v !== 'string') return null; const s = v.trim(); for (const l of LISTS) { const i = l.findIndex(x => x.toLowerCase() === s.toLowerCase()); if (i >= 0) return { list: l, i, upper: s === s.toUpperCase() && s.length > 1 }; } return null; };
const trailing = v => { if (typeof v !== 'string') return null; const m = /^(.*?)(\d+)(\D*)$/.exec(v); return m ? { pre: m[1], n: +m[2], width: m[2].length, post: m[3] } : null; };

// values: the source line; n: how many to generate; returns array of generated raw values
function extend(values, n, isDateLike) {
  const out = []; const k = values.length;
  const nums = values.every(v => typeof v === 'number');
  if (nums && k >= 2) {
    const step = (values[k - 1] - values[0]) / (k - 1); const base = values[k - 1];
    for (let i = 1; i <= n; i++) out.push(+(base + step * i).toPrecision(14)); return out;
  }
  if (nums && k === 1 && isDateLike) { for (let i = 1; i <= n; i++) out.push(values[0] + i); return out; }
  const li = values.map(listIndex);
  if (li.every(Boolean) && li.every(x => x.list === li[0].list)) {
    const L = li[0].list; const step = k >= 2 ? (li[k - 1].i - li[0].i) / (k - 1) : 1;
    for (let i = 1; i <= n; i++) out.push(L[((Math.round(li[k - 1].i + step * i)) % L.length + L.length) % L.length]); return out;
  }
  const tr = values.map(trailing);
  if (tr.every(Boolean) && tr.every(x => x.pre === tr[0].pre && x.post === tr[0].post)) {
    const step = k >= 2 ? (tr[k - 1].n - tr[0].n) / (k - 1) : 1; const w = tr[0].width;
    for (let i = 1; i <= n; i++) { const v = tr[k - 1].n + step * i; out.push(tr[0].pre + String(Math.max(0, v)).padStart(w > 1 && String(tr[0].n).length === w ? w : 0, '0') + tr[0].post); } return out;
  }
  for (let i = 0; i < n; i++) out.push(values[i % k]);
  return out;
}

// Fill dst (which contains src as its first block) by extending the pattern. dir: 'down' | 'up' | 'right' | 'left'
P.fillRange = function (sheet, src, dst, dir, opts = {}) {
  const s = normRange(src), d = normRange(dst); const vertical = dir === 'down' || dir === 'up'; const forward = dir === 'down' || dir === 'right';
  const lines = vertical ? s.c2 - s.c1 + 1 : s.r2 - s.r1 + 1; const srcLen = vertical ? s.r2 - s.r1 + 1 : s.c2 - s.c1 + 1;
  const total = vertical ? d.r2 - d.r1 + 1 : d.c2 - d.c1 + 1; const extra = total - srcLen; if (extra <= 0) return;
  this.run('Fill', () => {
    for (let ln = 0; ln < lines; ln++) {
      const cells = []; for (let i = 0; i < srcLen; i++) { const r = vertical ? (forward ? s.r1 + i : s.r2 - i) : s.r1 + ln, c = vertical ? s.c1 + ln : (forward ? s.c1 + i : s.c2 - i); cells.push({ r, c, cell: sheet.getCell(r, c) }); }
      const anyFormula = cells.some(x => x.cell && x.cell.f !== undefined);
      const sid0 = sheet.styleAt(cells[cells.length - 1].r, cells[cells.length - 1].c);
      const dateLike = cells.some(x => { const st = this.wb.styles.get(sheet.styleAt(x.r, x.c)); return st.nf && isDateFormat(st.nf); });
      const vals = cells.map(x => (x.cell && x.cell.f === undefined ? (x.cell.v === undefined ? null : x.cell.v) : null));
      const seriesOK = !opts.copyOnly && !anyFormula && vals.every(v => v !== null);
      const gen = seriesOK ? extend(forward ? vals : vals.slice().reverse().reverse(), extra, dateLike) : null;
      for (let k = 1; k <= extra; k++) {
        const r = vertical ? (forward ? s.r2 + k : s.r1 - k) : s.r1 + ln, c = vertical ? s.c1 + ln : (forward ? s.c2 + k : s.c1 - k);
        // the source cell this one repeats, and the offset from it
        const idx = (k - 1) % srcLen; const base = cells[forward ? idx : idx];
        const srcCell = cells[Math.min(srcLen - 1, forward ? idx : idx)];
        let cell = srcCell.cell ? cloneCell(srcCell.cell) : null;
        const sid = sheet.styleAt(srcCell.r, srcCell.c);
        if (cell && cell.f !== undefined) { const dr = r - srcCell.r, dc = c - srcCell.c; const cp = compile(cell.f); if (cp.ast) cell.f = offsetFormula(cell.f, cp.ast, dr, dc); cell.v = null; }
        else if (gen) { cell = cell || {}; cell.v = gen[k - 1]; }
        void base; void sid0;
        if (sid) { cell = cell || { v: null }; cell.s = sid; }
        Object.keys(cell || {}).forEach(key => cell[key] === undefined && delete cell[key]);
        this.setCellRaw(sheet, r, c, cell && (cell.v !== null || cell.f !== undefined || cell.s !== undefined) ? cell : null);
      }
    }
  });
};

// Fill down / right from the first row/column of each selected range
P.fillFromEdge = function (sheet, range, dir) {
  const g = normRange(range);
  if (dir === 'down') { if (g.r1 === g.r2) return; this.fillRange(sheet, { ...g, r2: g.r1 }, g, 'down', { copyOnly: true }); }
  else { if (g.c1 === g.c2) return; this.fillRange(sheet, { ...g, c2: g.c1 }, g, 'right', { copyOnly: true }); }
};
export { Doc };
