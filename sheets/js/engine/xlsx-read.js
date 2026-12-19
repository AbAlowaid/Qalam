// Read an .xlsx workbook into the model: values, formulas, styles (with theme colours), sizes, merges,
// freeze panes, number formats, conditional formats, validation, hyperlinks, filters, defined names, charts and pictures.
import { parseXml, kid, kids, attr, textOf, stringItem } from './xml.js';
import { Doc } from './doc.js';
import { Workbook, keyOf } from './model.js';
import { compile, offsetFormula } from './parser.js';
import { MAXC, MAXR, E, errFromCode, colIndex, parseRange, parseCell } from './values.js';
import { readCharts } from './xlsx-charts.js';
import { isDateFormat } from './numfmt.js';

const safeUrl = s => { const v = String(s || '').trim(); return /^(https?:\/\/|mailto:|tel:|#)/i.test(v) ? v : ''; };

const BUILTIN_NF = { 0: 'General', 1: '0', 2: '0.00', 3: '#,##0', 4: '#,##0.00', 9: '0%', 10: '0.00%', 11: '0.00E+00', 12: '# ?/?', 13: '# ??/??', 14: 'm/d/yyyy', 15: 'd-mmm-yy', 16: 'd-mmm', 17: 'mmm-yy', 18: 'h:mm AM/PM', 19: 'h:mm:ss AM/PM', 20: 'h:mm', 21: 'h:mm:ss', 22: 'm/d/yyyy h:mm', 37: '#,##0 ;(#,##0)', 38: '#,##0 ;[Red](#,##0)', 39: '#,##0.00;(#,##0.00)', 40: '#,##0.00;[Red](#,##0.00)', 45: 'mm:ss', 46: '[h]:mm:ss', 47: 'mmss.0', 48: '##0.0E+0', 49: '@' };
const INDEXED = ['000000', 'FFFFFF', 'FF0000', '00FF00', '0000FF', 'FFFF00', 'FF00FF', '00FFFF', '000000', 'FFFFFF', 'FF0000', '00FF00', '0000FF', 'FFFF00', 'FF00FF', '00FFFF', '800000', '008000', '000080', '808000', '800080', '008080', 'C0C0C0', '808080', '9999FF', '993366', 'FFFFCC', 'CCFFFF', '660066', 'FF8080', '0066CC', 'CCCCFF', '000080', 'FF00FF', 'FFFF00', '00FFFF', '800080', '800000', '008080', '0000FF', '00CCFF', 'CCFFFF', 'CCFFCC', 'FFFF99', '99CCFF', 'FF99CC', 'CC99FF', 'FFCC99', '3366FF', '33CCCC', '99CC00', 'FFCC00', 'FF9900', 'FF6600', '666699', '969696', '003366', '339966', '003300', '333300', '993300', '993366', '333399', '333333'];
const THEME_ORDER = ['lt1', 'dk1', 'lt2', 'dk2', 'accent1', 'accent2', 'accent3', 'accent4', 'accent5', 'accent6', 'hlink', 'folHlink'];
const DEFAULT_THEME = { dk1: '000000', lt1: 'FFFFFF', dk2: '44546A', lt2: 'E7E6E6', accent1: '4472C4', accent2: 'ED7D31', accent3: 'A5A5A5', accent4: 'FFC000', accent5: '5B9BD5', accent6: '70AD47', hlink: '0563C1', folHlink: '954F72' };

function hslOf(hex) { const r = parseInt(hex.slice(0, 2), 16) / 255, g = parseInt(hex.slice(2, 4), 16) / 255, b = parseInt(hex.slice(4, 6), 16) / 255; const mx = Math.max(r, g, b), mn = Math.min(r, g, b); let h = 0, s = 0; const l = (mx + mn) / 2; if (mx !== mn) { const d = mx - mn; s = l > 0.5 ? d / (2 - mx - mn) : d / (mx + mn); h = mx === r ? (g - b) / d + (g < b ? 6 : 0) : mx === g ? (b - r) / d + 2 : (r - g) / d + 4; h /= 6; } return [h, s, l]; }
function hexOf(h, s, l) { const f = (p, q, t) => { if (t < 0) t += 1; if (t > 1) t -= 1; return t < 1 / 6 ? p + (q - p) * 6 * t : t < 1 / 2 ? q : t < 2 / 3 ? p + (q - p) * (2 / 3 - t) * 6 : p; }; let r, g, b; if (s === 0) r = g = b = l; else { const q = l < 0.5 ? l * (1 + s) : l + s - l * s, p = 2 * l - q; r = f(p, q, h + 1 / 3); g = f(p, q, h); b = f(p, q, h - 1 / 3); } const x = v => Math.round(v * 255).toString(16).padStart(2, '0'); return x(r) + x(g) + x(b); }
function tint(hex, t) { if (!t) return hex; const [h, s, l] = hslOf(hex); const nl = t < 0 ? l * (1 + t) : l * (1 - t) + t; return hexOf(h, s, Math.max(0, Math.min(1, nl))); }

const bytesToText = u8 => new TextDecoder('utf-8').decode(u8);

export async function readXlsx(data, JSZip, opts = {}) {
  const zip = await JSZip.loadAsync(data);
  const text = async p => { const f = zip.file(p); return f ? f.async('string') : null; };
  const xml = async p => { const t = await text(p); return t ? parseXml(t) : null; };
  const wbx = await xml('xl/workbook.xml'); if (!wbx) throw new Error('Not an Excel workbook');
  const rels = await readRels(zip, 'xl/_rels/workbook.xml.rels');
  const doc = new Doc(); const wb = doc.wb; wb.sheets.length = 0;
  doc.calc.wb = wb;

  // Optional source properties are distinct from the local autosave record.
  const [core, extended] = await Promise.all(['docProps/core.xml', 'docProps/app.xml'].map(p => xml(p).catch(() => null)));
  const property = (name, part = core) => textOf(kid(part, name)).trim();
  const timestamp = name => {
    const value = property(name);
    const time = Date.parse(value);
    return /^\d{4}-\d{2}-\d{2}/.test(value) && Number.isFinite(time) ? time : null;
  };
  Object.assign(wb.props, {
    title: property('title'), author: property('creator'), subject: property('subject'),
    description: property('description'), modifiedBy: property('lastModifiedBy'),
    created: timestamp('created'), modified: timestamp('modified'),
    application: property('Application', extended), company: property('Company', extended),
  });

  // theme
  const theme = { ...DEFAULT_THEME };
  const th = await xml('xl/theme/theme1.xml');
  if (th) { const cs = findDeep(th, 'clrScheme'); if (cs) for (const e of cs.c) { const v = e.c[0]; if (v) { const hx = String(v.a.val || v.a.lastClr || '').toUpperCase(); theme[e.n] = /^[0-9A-F]{6}$/.test(hx) ? hx : theme[e.n]; } if (v && v.n === 'sysClr' && v.a.lastClr) theme[e.n] = v.a.lastClr.toUpperCase(); } }
  wb.theme = theme; // table styles use the accent colours
  const color = el => {
    if (!el) return null;
    if (el.a.rgb) { const hx = el.a.rgb.slice(-6).toUpperCase(); return /^[0-9A-F]{6}$/.test(hx) ? '#' + hx : null; }
    if (el.a.theme !== undefined) { const k = THEME_ORDER[+el.a.theme]; const base = theme[k] || '000000'; return '#' + tint(base, parseFloat(el.a.tint || 0)).toUpperCase(); }
    if (el.a.indexed !== undefined) { const i = +el.a.indexed; return i === 64 ? null : '#' + (customPalette[i] || INDEXED[i] || '000000'); }
    if (el.a.auto) return null;
    return null;
  };
  // styles
  const sx = await xml('xl/styles.xml');
  let customPalette = [];
  const numFmts = new Map(); const fonts = [], fills = [], borders = [], xfs = [], dxfs = [];
  if (sx) {
    const ic = kid(kid(sx, 'colors'), 'indexedColors'); if (ic) customPalette = kids(ic, 'rgbColor').map(x => (x.a.rgb || 'FF000000').slice(-6));
    for (const nf of kids(kid(sx, 'numFmts'), 'numFmt')) numFmts.set(+nf.a.numFmtId, nf.a.formatCode);
    for (const f of kids(kid(sx, 'fonts'), 'font')) fonts.push(parseFont(f, color));
    for (const f of kids(kid(sx, 'fills'), 'fill')) fills.push(parseFill(f, color));
    for (const b of kids(kid(sx, 'borders'), 'border')) borders.push(parseBorder(b, color));
    for (const x of kids(kid(sx, 'cellXfs'), 'xf')) xfs.push(x);
    for (const d of kids(kid(sx, 'dxfs'), 'dxf')) dxfs.push(parseDxf(d, color, numFmts));
  }
  const baseFont = fonts[0] || {};
  const xfStyle = [];
  const styleOfXf = i => {
    if (xfStyle[i] !== undefined) return xfStyle[i];
    const x = xfs[i]; if (!x) return (xfStyle[i] = 0);
    const o = {};
    const f = fonts[+x.a.fontId || 0] || {};
    if (f.b) o.b = true; if (f.i) o.i = true; if (f.u) o.u = f.u; if (f.st) o.st = true;
    if (f.sz && f.sz !== baseFont.sz) o.sz = f.sz;
    if (f.name && f.name !== baseFont.name) o.fn = f.name;
    if (f.color) o.c = f.color;
    const fl = fills[+x.a.fillId || 0]; if (fl) o.bg = fl;
    const b = borders[+x.a.borderId || 0]; if (b) for (const k of ['bl', 'br', 'bt', 'bb']) if (b[k]) o[k] = JSON.stringify(b[k]);
    const nid = +x.a.numFmtId || 0; const code = numFmts.get(nid) || BUILTIN_NF[nid];
    if (code && code !== 'General') o.nf = code;
    const al = kid(x, 'alignment');
    if (al) {
      const h = al.a.horizontal; if (h) o.ha = { left: 'l', center: 'c', right: 'r', justify: 'j', fill: 'l', centerContinuous: 'c', distributed: 'j', general: undefined }[h];
      const v = al.a.vertical; if (v) o.va = { top: 't', center: 'm', bottom: undefined, justify: 't', distributed: 'm' }[v];
      if (al.a.wrapText === '1' || al.a.wrapText === 'true') o.wr = true;
      if (al.a.indent && +al.a.indent) o.ind = +al.a.indent;
      if (al.a.textRotation && +al.a.textRotation && +al.a.textRotation !== 255) o.rot = +al.a.textRotation > 90 ? 90 - +al.a.textRotation : +al.a.textRotation;
      if (al.a.shrinkToFit === '1') o.sh = true;
      if (al.a.readingOrder === '2') o.dir = 'rtl'; else if (al.a.readingOrder === '1') o.dir = 'ltr';
    }
    return (xfStyle[i] = wb.styles.intern(o));
  };

  // shared strings
  const shared = [];
  const sst = await xml('xl/sharedStrings.xml'); if (sst) for (const si of kids(sst, 'si')) shared.push(stringItem(si));

  // workbook-level
  const wbPr = kid(wbx, 'workbookPr'); if (wbPr && wbPr.a.date1904 === '1') wb.props.date1904 = true;
  const sheetEls = kids(kid(wbx, 'sheets'), 'sheet');
  const sheets = [];
  for (const se of sheetEls) {
    const rid = se.a['r:id']; const target = rels.get(rid); if (!target) continue;
    const sh = wb.addSheet(se.a.name); if (se.a.state === 'hidden' || se.a.state === 'veryHidden') sh.visible = false;
    sheets.push({ sh, path: target.startsWith('/') ? target.slice(1) : 'xl/' + target });
  }
  const bv = kid(kid(wbx, 'bookViews'), 'workbookView'); if (bv && bv.a.activeTab) wb.active = Math.min(+bv.a.activeTab, wb.sheets.length - 1);
  const needCalc = [], filters = [];
  const pendingSparks = [];
  const notes = [], protectedSheets = [], richText = { found: /<r>\s*<rPr/.test(await text('xl/sharedStrings.xml') || '') };

  for (const { sh, path } of sheets) {
    const heights = {};
    const sheetXml = await text(path); if (!sheetXml) continue;
    const root = parseXml(sheetXml);
    const sheetRels = await readRels(zip, path.replace(/([^/]+)$/, '_rels/$1.rels'), path.replace(/[^/]+$/, ''));
    if (kid(root, 'sheetProtection')) protectedSheets.push(sh.name);
    // sheet properties
    const pr = kid(root, 'sheetPr'); const tc = pr && kid(pr, 'tabColor'); if (tc) sh.tabColor = color(tc);
    const sv = kid(kid(root, 'sheetViews'), 'sheetView');
    if (sv) {
      if (sv.a.rightToLeft === '1') sh.rtl = true; if (sv.a.showGridLines === '0') sh.showGrid = false; if (sv.a.showRowColHeaders === '0') sh.showHeaders = false;
      if (sv.a.zoomScale) sh.zoom = Math.max(0.25, Math.min(4, +sv.a.zoomScale / 100));
      const pane = kid(sv, 'pane'); if (pane && (pane.a.state === 'frozen' || pane.a.state === 'frozenSplit')) { sh.freeze = { r: +pane.a.ySplit || 0, c: +pane.a.xSplit || 0 }; }
    }
    const fp = kid(root, 'sheetFormatPr');
    const defRowPt = fp && fp.a.defaultRowHeight ? +fp.a.defaultRowHeight : null;
    const defColW = fp && (fp.a.defaultColWidth || fp.a.baseColWidth);
    if (defRowPt) { sh.rowSize.setDefault(Math.round(defRowPt * 4 / 3)); } else sh.rowSize.setDefault(20);
    if (fp && fp.a.defaultColWidth) sh.colSize.setDefault(Math.round(+fp.a.defaultColWidth * 7 + 5)); else sh.colSize.setDefault(64);
    void defColW;
    for (const col of kids(kid(root, 'cols'), 'col')) {
      const mn = +col.a.min - 1, mx = Math.min(+col.a.max - 1, MAXC - 1);
      const hidden = col.a.hidden === '1'; const w = col.a.width ? Math.round(+col.a.width * 7 + 5) : null;
      const style = col.a.style ? styleOfXf(+col.a.style) : 0;
      if (mx - mn > 1000 && !hidden && w === null && !style) continue;
      for (let c = mn; c <= mx && c - mn < 16384; c++) { if (hidden) sh.colSize.over.set(c, 0); else if (w !== null) sh.colSize.over.set(c, w); if (style && mx - mn < 200) sh.colStyle.set(c, style); }
      if (mx - mn >= 200 && style) for (let c = mn; c <= mx; c++) sh.colStyle.set(c, style);
    }
    sh.colSize._keys = null;
    const sd = kid(root, 'sheetData'); const shared_f = new Map();
    if (sd) for (const row of sd.c) {
      if (row.n !== 'row') continue;
      const r = +row.a.r - 1;
      if (row.a.ht && row.a.customHeight !== '0') sh.rowSize.over.set(r, Math.round(+row.a.ht * 4 / 3));
      if (row.a.hidden === '1' || row.a.hidden === 'true') {
        if (sh.rowSize.over.has(r)) heights[r] = sh.rowSize.get(r);
        sh.rowSize.over.set(r, 0);
      }
      if (row.a.s && row.a.customFormat === '1') sh.rowStyle.set(r, styleOfXf(+row.a.s));
      if (row.a.outlineLevel) sh.groups.rows.set(r, +row.a.outlineLevel);
      let ci = 0;
      for (const c of row.c) {
        if (c.n !== 'c') continue;
        let col, rr = r;
        if (c.a.r) { const m = /^([A-Z]+)(\d+)$/.exec(c.a.r); col = colIndex(m[1]); rr = +m[2] - 1; } else col = ci;
        ci = col + 1;
        const t = c.a.t || 'n'; const fe = kid(c, 'f'), ve = kid(c, 'v');
        const cell = {};
        const style = c.a.s ? styleOfXf(+c.a.s) : 0; if (style) cell.s = style;
        let v = null;
        const raw = ve ? ve.t : null;
        if (t === 's') v = raw !== null ? shared[+raw] ?? '' : null;
        else if (t === 'str') v = raw !== null ? raw : null;
        else if (t === 'inlineStr') { const is = kid(c, 'is'); v = is ? stringItem(is) : ''; }
        else if (t === 'b') v = raw === '1';
        else if (t === 'e') v = errFromCode(raw) || E.VALUE;
        else if (t === 'd') v = raw;
        else if (raw !== null && raw !== '') v = parseFloat(raw);
        if (fe) {
          let f = fe.t;
          if (fe.a.t === 'shared') {
            const si = fe.a.si;
            if (f) { shared_f.set(si, { f, r: rr, c: col }); }
            else { const m = shared_f.get(si); if (m) { const cp = compile(m.f); f = cp.ast ? offsetFormula(m.f, cp.ast, rr - m.r, col - m.c) : m.f; } }
          }
          if (f) {
            cell.f = f.replace(/^=/, '');
            cell.v = v;
            if (fe.a.t === 'array' && fe.a.ref) { const g = parseRange(fe.a.ref); if (g && (g.r2 > g.r1 || g.c2 > g.c1)) { cell.spill = { r2: g.r2, c2: g.c2 }; for (let a = g.r1; a <= g.r2; a++) for (let b = g.c1; b <= g.c2; b++) if (a !== g.r1 || b !== g.c1) pendingChild.push([sh, a, b, keyOf(rr, col)]); } }
            if (v === null && raw === null) needCalc.push([sh, rr, col]);
          } else cell.v = v;
        } else cell.v = v;
        if (col < MAXC && rr < MAXR) { sh.cells.set(rr * MAXC + col, cell); if (rr > sh.ext.r) sh.ext.r = rr; if (col > sh.ext.c) sh.ext.c = col; }
      }
    }
    for (const [s2, a, b, ak] of pendingChild.splice(0)) { const k = a * MAXC + b; const ex = s2.cells.get(k); if (ex && ex.f === undefined) ex.of = ak; }
    // merges
    for (const m of kids(kid(root, 'mergeCells'), 'mergeCell')) { const g = parseRange(m.a.ref); if (g) sh.merges.push(g); }
    // hyperlinks
    for (const h of kids(kid(root, 'hyperlinks'), 'hyperlink')) {
      const g = parseRange(h.a.ref); if (!g) continue;
      const url = h.a.location ? '#' + h.a.location : safeUrl(sheetRels.get(h.a['r:id']));
      if (url) sh.links.set(keyOf(g.r1, g.c1), { url, tip: h.a.tooltip || '' });
    }
    // cell comments (notes): kept as plain text with their author
    for (const cp of await readRelsOfType(zip, path.replace(/([^/]+)$/, '_rels/$1.rels'), path.replace(/[^/]+$/, ''), 'comments')) {
      const cx = await xml(cp); if (!cx) continue;
      const authors = kids(kid(cx, 'authors'), 'author').map(a => textOf(a).trim());
      for (const cm of kids(kid(cx, 'commentList'), 'comment')) {
        const g = parseCell(cm.a.ref || ''); if (!g) continue;
        const author = authors[+cm.a.authorId] || ''; const body = commentText(cm, author);
        if (body.trim()) sh.notes.set(keyOf(g.r, g.c), author ? { text: body, author } : { text: body });
      }
    }
    // Excel Tables: the range, header and total rows, and the style. Structured references like Sales[Qty] resolve against these.
    for (const tp of await readRelsOfType(zip, path.replace(/([^/]+)$/, '_rels/$1.rels'), path.replace(/[^/]+$/, ''), 'table')) {
      const tx = await xml(tp); if (!tx || tx.n !== 'table') continue;
      const g = parseRange(tx.a.ref || ''); const name = tx.a.displayName || tx.a.name; if (!g || !name) continue;
      const si = kid(tx, 'tableStyleInfo');
      wb.tables.set(name.toUpperCase(), { name, sheet: sh.id, r1: g.r1, c1: g.c1, r2: g.r2, c2: g.c2, headers: tx.a.headerRowCount !== '0', totals: +(tx.a.totalsRowCount || 0) > 0, style: si && si.a.name || '', opts: si ? { rows: si.a.showRowStripes === '1', cols: si.a.showColumnStripes === '1', first: si.a.showFirstColumn === '1', last: si.a.showLastColumn === '1' } : null });
    }
    // sparklines (Excel 2010 extension)
    for (const ext of kids(kid(root, 'extLst'), 'ext')) for (const grp of kids(kid(ext, 'sparklineGroups'), 'sparklineGroup')) {
      const type = grp.a.type === 'column' ? 'column' : grp.a.type === 'stacked' ? 'winloss' : 'line';
      const cs = kid(grp, 'colorSeries'); const color = cs && /^[0-9a-f]{8}$/i.test(cs.a.rgb || '') ? '#' + cs.a.rgb.slice(2).toUpperCase() : null;
      for (const sp of kids(kid(grp, 'sparklines'), 'sparkline')) {
        const f = textOf(kid(sp, 'f')).trim(), at = parseCell((textOf(kid(sp, 'sqref')) || '').trim().split(/\s+/)[0] || '');
        const m = /^(?:'((?:[^']|'')+)'|([^!]+))!(.+)$/.exec(f); const g = parseRange(m ? m[3] : f);
        if (at && g && (g.r2 - g.r1 + 1) * (g.c2 - g.c1 + 1) <= 400) pendingSparks.push({ sh, sp: { r: at.r, c: at.c, src: { r1: g.r1, c1: g.c1, r2: g.r2, c2: g.c2 }, type, color }, name: m ? (m[1] ? m[1].replace(/''/g, "'") : m[2]) : null });
      }
    }
    // data validation
    for (const dv of kids(kid(root, 'dataValidations'), 'dataValidation')) {
      const ranges = (dv.a.sqref || '').split(/\s+/).map(parseRange).filter(Boolean);
      const f1 = kid(dv, 'formula1'), f2 = kid(dv, 'formula2');
      sh.dv.push({ ranges, type: dv.a.type || 'any', op: dv.a.operator || 'between', f1: f1 ? f1.t : '', f2: f2 ? f2.t : '', allowBlank: dv.a.allowBlank === '1', dropdown: dv.a.showDropDown !== '1', error: dv.a.error || '', errorTitle: dv.a.errorTitle || '', prompt: dv.a.prompt || '', promptTitle: dv.a.promptTitle || '', stop: (dv.a.errorStyle || 'stop') });
    }
    // conditional formatting
    for (const cf of kids(root, 'conditionalFormatting')) {
      const ranges = (cf.a.sqref || '').split(/\s+/).map(parseRange).filter(Boolean);
      for (const rule of kids(cf, 'cfRule')) {
        const r = { ranges, type: rule.a.type, op: rule.a.operator, priority: +rule.a.priority || 99, text: rule.a.text, stop: rule.a.stopIfTrue === '1', formulas: kids(rule, 'formula').map(f => f.t), rank: rule.a.rank, percent: rule.a.percent === '1', bottom: rule.a.bottom === '1', timePeriod: rule.a.timePeriod, aboveAverage: rule.a.aboveAverage };
        if (rule.a.dxfId !== undefined && dxfs[+rule.a.dxfId]) r.dxf = dxfs[+rule.a.dxfId];
        const cs = kid(rule, 'colorScale'); if (cs) { r.type = 'colorScale'; r.cfvo = kids(cs, 'cfvo').map(x => ({ type: x.a.type, val: x.a.val })); r.colors = kids(cs, 'color').map(x => color(x)); }
        const db = kid(rule, 'dataBar'); if (db) { r.type = 'dataBar'; r.cfvo = kids(db, 'cfvo').map(x => ({ type: x.a.type, val: x.a.val })); r.color = color(kid(db, 'color')); r.showValue = db.a.showValue !== '0'; }
        const is = kid(rule, 'iconSet'); if (is) { r.type = 'iconSet'; r.iconSet = is.a.iconSet || '3TrafficLights1'; r.cfvo = kids(is, 'cfvo').map(x => ({ type: x.a.type, val: x.a.val, gte: x.a.gte !== '0' })); r.reverse = is.a.reverse === '1'; r.showValue = is.a.showValue !== '0'; }
        sh.cf.push(r);
      }
    }
    // auto filter
    let af = kid(root, 'autoFilter');
    if (!af) {
      for (const part of kids(kid(root, 'tableParts'), 'tablePart')) {
        const target = sheetRels.get(part.a['r:id']);
        const table = target && await text(target);
        if (table) af = kid(parseXml(table), 'autoFilter');
        if (af) break; // Daftar currently has one filter range per sheet.
      }
    }
    const range = af?.a.ref && parseRange(af.a.ref);
    if (range) {
      sh.filter = { ...range, cols: {}, hiddenRows: [], heights };
      for (const fc of kids(af, 'filterColumn')) {
        const c = range.c1 + Number(fc.a.colId), fl = kid(fc, 'filters');
        if (!fl || !Number.isInteger(c) || c < range.c1 || c > range.c2 || kids(fl, 'dateGroupItem').length) continue;
        const allowed = new Set(kids(fl, 'filter').map(x => x.a.val));
        if (['1', 'true'].includes(fl.a.blank)) allowed.add('\u0000blank');
        filters.push({ sh, c, allowed });
      }
    }
    const ps = kid(root, 'pageSetup'); if (ps) { sh.print.orientation = ps.a.orientation === 'landscape' ? 'landscape' : 'portrait'; }
    // outline columns
    // drawings (charts, pictures)
    const dr = kid(root, 'drawing'); if (dr && sheetRels.get(dr.a['r:id'])) { try { await readCharts(zip, sheetRels.get(dr.a['r:id']), sh, { parseXml, readRels, color, theme }); } catch (e) { /* unreadable drawing: keep going */ } }
    sh.version++;
  }
  // defined names
  for (const dn of kids(kid(wbx, 'definedNames'), 'definedName')) {
    const nm = dn.a.name; if (!nm || nm.startsWith('_xlnm.') && !nm.startsWith('_xlnm.Print')) continue;
    const ref = dn.t.replace(/^=/, ''); const scope = dn.a.localSheetId !== undefined ? wb.sheets[+dn.a.localSheetId] : null;
    if (nm.startsWith('_xlnm.Print_Area')) { const sh = scope; const g = parseRange(ref.replace(/^.*!/, '')); if (sh && g) sh.print.area = g; continue; }
    if (nm.startsWith('_xlnm')) continue;
    wb.names.set((scope ? scope.id + ':' : '') + nm.toUpperCase(), { name: nm, ref, sheet: scope ? scope.id : null });
  }
  if (!wb.sheets.length) wb.addSheet('Sheet1');
  // Workbooks from old Mac Excel count dates from 1904. Daftar counts from 1900, so move date cells by the 1,462 day difference.
  if (wb.props.date1904) {
    const isDate = new Map();
    for (const sh of wb.sheets) for (const [k, cell] of sh.cells) {
      if (typeof cell.v !== 'number' || cell.of) continue;
      const r = Math.floor(k / MAXC), sid = sh.styleAt(r, k - r * MAXC); let d = isDate.get(sid);
      if (d === undefined) { const nf = wb.styles.get(sid).nf; d = !!nf && isDateFormat(nf); isDate.set(sid, d); }
      if (d) cell.v += 1462;
    }
    wb.props.date1904 = false;
    notes.push({ en: 'This workbook counted dates from 1904 (an older Mac Excel setting). Daftar moved the dates to the usual 1900 system so they show the same day.', ar: 'كان هذا الملف يحسب التواريخ من عام 1904 (إعداد قديم في Excel لنظام Mac). نقل دفتر التواريخ إلى النظام المعتاد من 1900 لتظهر بالأيام نفسها.' });
  }
  doc.calc.rebuild();
  // evaluate formulas that came without cached values, plus volatile ones
  if (needCalc.length) doc.calc.recalc(needCalc);
  else doc.calc.recalc([]);
  // Convert Excel's inclusion list after cached and calculated values are available.
  for (const { sh, c, allowed } of filters) {
    const f = sh.filter, hide = new Set(), end = Math.min(f.r2, sh.extent().r);
    for (let r = f.r1 + 1; r <= end; r++) {
      const v = sh.getCell(r, c)?.v;
      const key = v == null || v === '' ? '\u0000blank' : doc.display(sh, r, c, { maxLen: 30 }).text;
      if (allowed.has(key) || (v != null && allowed.has(String(v)))) continue;
      hide.add(key);
      if (sh.rowSize.isHidden(r)) f.hiddenRows.push(r);
    }
    f.cols[c] = { type: 'values', hide };
  }
  for (const sh of wb.sheets) if (sh.filter) sh.filter.hiddenRows = [...new Set(sh.filter.hiddenRows)];
  for (const { sh, sp, name } of pendingSparks) {
    const from = name && name.toLowerCase() !== sh.name.toLowerCase() ? wb.sheetByName(name) : sh; if (!from) continue;
    if (from !== sh) sp.src.sheet = from.id; sh.sparks.push(sp);
  }
  // Things in the file that Daftar does not keep, so the person is told instead of finding out later.
  const parts = Object.keys(zip.files);
  const has = re => parts.some(p => re.test(p));
  if (protectedSheets.length) notes.push({ en: 'Sheet protection is not kept (' + protectedSheets.join(', ') + '). The sheets are open for editing.', ar: 'لا تُحفظ حماية الأوراق (' + protectedSheets.join('، ') + '). الأوراق مفتوحة للتحرير.' });
  if (has(/^xl\/pivotTables\//)) notes.push({ en: 'PivotTables become plain cells with their last values.', ar: 'تتحول الجداول المحورية إلى خلايا عادية بآخر قيمها.' });
  if (has(/^xl\/vbaProject\.bin$/)) notes.push({ en: 'Macros (VBA) are not kept and will not run.', ar: 'لا تُحفظ وحدات الماكرو (VBA) ولن تعمل.' });
  if (has(/^xl\/threadedComments\//)) notes.push({ en: 'Threaded comments are kept as plain notes.', ar: 'تُحفظ التعليقات المتسلسلة كملاحظات نصية عادية.' });
  if (has(/^xl\/externalLinks\//)) notes.push({ en: 'Links to other workbooks keep their last values and no longer update.', ar: 'تحتفظ الروابط إلى مصنفات أخرى بآخر قيمها ولا تتحدث بعد الآن.' });
  if (has(/^xl\/slicers\//)) notes.push({ en: 'Slicers are not kept.', ar: 'لا تُحفظ مقسّمات البيانات.' });
  if (richText.found) notes.push({ en: 'Text with mixed fonts or colours inside one cell is shown in the cell\'s single style.', ar: 'النص المختلف الخطوط أو الألوان داخل خلية واحدة يظهر بنمط الخلية الواحد.' });
  doc.importNotes = notes;
  doc.undoStack.length = 0; doc.dirty = false;
  return doc;
}
const pendingChild = [];

function findDeep(el, name) { if (!el) return null; if (el.n === name) return el; for (const c of el.c) { const r = findDeep(c, name); if (r) return r; } return null; }

// Targets of the relationships of one type (e.g. 'comments'), resolved against the source part's folder.
export async function readRelsOfType(zip, path, base, suffix) {
  const f = zip.file(path); const out = []; if (!f) return out;
  const x = parseXml(await f.async('string'));
  for (const r of x.c) {
    if (r.n !== 'Relationship' || r.a.TargetMode === 'External' || !String(r.a.Type || '').endsWith('/' + suffix)) continue;
    let t = r.a.Target || ''; if (t.startsWith('/')) { out.push(t.slice(1)); continue; }
    const st = []; for (const p of (base + t).split('/')) { if (p === '..') st.pop(); else if (p && p !== '.') st.push(p); }
    out.push(st.join('/'));
  }
  return out;
}

// Plain text of a cell comment. Excel writes the author as a bold first run ("Author:"); it is not part of the note.
function commentText(el, author) {
  const runs = kids(kid(el, 'text'), 'r'); let text = '';
  if (runs.length) {
    runs.forEach((r, i) => {
      const t = kids(r, 't').map(textOf).join('');
      if (i === 0 && kid(kid(r, 'rPr'), 'b') && author && t.replace(/\s+$/, '') === author + ':') return;
      text += t;
    });
  } else text = textOf(kid(kid(el, 'text'), 't'));
  return text.replace(/^\r?\n/, '').replace(/\r\n?/g, '\n');
}

export async function readRels(zip, path, base = 'xl/') {
  const f = zip.file(path); const out = new Map(); if (!f) return out;
  const x = parseXml(await f.async('string'));
  for (const r of x.c) {
    if (r.n !== 'Relationship') continue;
    let t = r.a.Target; if (r.a.TargetMode === 'External') { out.set(r.a.Id, t); continue; }
    if (t.startsWith('/')) t = t.slice(1); else { const parts = (base + t).split('/'); const st = []; for (const p of parts) { if (p === '..') st.pop(); else if (p && p !== '.') st.push(p); } t = st.join('/'); }
    if (base === 'xl/' && path === 'xl/_rels/workbook.xml.rels') t = t.replace(/^xl\//, '');
    out.set(r.a.Id, t);
  }
  return out;
}

function parseFont(f, color) {
  const o = {}; const g = n => kid(f, n);
  if (g('b') && g('b').a.val !== '0') o.b = true; if (g('i') && g('i').a.val !== '0') o.i = true; if (g('strike') && g('strike').a.val !== '0') o.st = true;
  const u = g('u'); if (u && u.a.val !== 'none') o.u = u.a.val === 'double' ? 2 : 1;
  const sz = g('sz'); if (sz) o.sz = +sz.a.val; const nm = g('name'); if (nm) o.name = nm.a.val;
  const c = g('color'); if (c) { const col = color(c); o.color = col === '#000000' ? null : col; }
  return o;
}
function parseFill(f, color) {
  const pf = kid(f, 'patternFill'); if (!pf) { const gf = kid(f, 'gradientFill'); if (gf) { const st = kids(gf, 'stop')[0]; return st ? color(kid(st, 'color')) : null; } return null; }
  if (pf.a.patternType === 'solid') return color(kid(pf, 'fgColor')) || null;
  if (pf.a.patternType && pf.a.patternType !== 'none' && pf.a.patternType !== 'gray125') return color(kid(pf, 'fgColor')) || null;
  return null;
}
function parseBorder(b, color) {
  const o = {}; let any = false;
  for (const [k, n] of [['bl', 'left'], ['br', 'right'], ['bt', 'top'], ['bb', 'bottom']]) { const e = kid(b, n) || kid(b, n === 'left' ? 'start' : n === 'right' ? 'end' : n); if (e && e.a.style) { o[k] = { s: e.a.style, c: color(kid(e, 'color')) }; any = true; } }
  return any ? o : null;
}
function parseDxf(d, color, numFmts) {
  const o = {}; const f = kid(d, 'font');
  if (f) { if (kid(f, 'b') && kid(f, 'b').a.val !== '0') o.b = true; if (kid(f, 'i') && kid(f, 'i').a.val !== '0') o.i = true; if (kid(f, 'strike') && kid(f, 'strike').a.val !== '0') o.st = true; if (kid(f, 'u')) o.u = 1; const c = kid(f, 'color'); if (c) o.c = color(c); }
  const fl = kid(d, 'fill'); if (fl) { const pf = kid(fl, 'patternFill'); if (pf) o.bg = color(kid(pf, 'bgColor')) || color(kid(pf, 'fgColor')); }
  const bd = kid(d, 'border'); if (bd) { const b = parseBorder(bd, color); if (b) for (const k of Object.keys(b)) o[k] = JSON.stringify(b[k]); }
  const nf = kid(d, 'numFmt'); if (nf) o.nf = nf.a.formatCode;
  return o;
}
