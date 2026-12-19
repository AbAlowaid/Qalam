// Write the workbook as a standards-compliant .xlsx (opens in Excel, Google Sheets, LibreOffice, Numbers).
import { escapeXml } from './xml.js';
import { MAXC, MAXR, colName, cellName, rangeName, XlError, isErr } from './values.js';
import { tokenize } from './parser.js';
import { writeCharts } from './xlsx-charts.js';

const BUILTIN = { 'General': 0, '0': 1, '0.00': 2, '#,##0': 3, '#,##0.00': 4, '0%': 9, '0.00%': 10, '0.00E+00': 11, '# ?/?': 12, '# ??/??': 13, 'm/d/yyyy': 14, 'd-mmm-yy': 15, 'd-mmm': 16, 'mmm-yy': 17, 'h:mm AM/PM': 18, 'h:mm:ss AM/PM': 19, 'h:mm': 20, 'h:mm:ss': 21, 'm/d/yyyy h:mm': 22, 'mm:ss': 45, '[h]:mm:ss': 46, '@': 49 };
const XLFN = new Set(['IFNA', 'IFS', 'SWITCH', 'TEXTJOIN', 'CONCAT', 'MAXIFS', 'MINIFS', 'XLOOKUP', 'XMATCH', 'UNIQUE', 'SORTBY', 'SEQUENCE', 'RANDARRAY', 'LET', 'LAMBDA', 'MAP', 'REDUCE', 'SCAN', 'BYROW', 'BYCOL', 'MAKEARRAY', 'TEXTBEFORE', 'TEXTAFTER', 'TEXTSPLIT', 'TAKE', 'DROP', 'VSTACK', 'HSTACK', 'TOCOL', 'TOROW', 'CHOOSECOLS', 'CHOOSEROWS', 'EXPAND', 'WRAPROWS', 'WRAPCOLS', 'STDEV.S', 'STDEV.P', 'VAR.S', 'VAR.P', 'MODE.SNGL', 'MODE.MULT', 'PERCENTILE.INC', 'PERCENTILE.EXC', 'QUARTILE.INC', 'QUARTILE.EXC', 'RANK.EQ', 'RANK.AVG', 'PERCENTRANK.INC', 'NORM.DIST', 'NORM.S.DIST', 'NORM.INV', 'NORM.S.INV', 'BINOM.DIST', 'POISSON.DIST', 'EXPON.DIST', 'CONFIDENCE.NORM', 'COVARIANCE.P', 'COVARIANCE.S', 'CEILING.MATH', 'FLOOR.MATH', 'DAYS', 'ISOWEEKNUM', 'NETWORKDAYS.INTL', 'WORKDAY.INTL', 'NUMBERVALUE', 'UNICHAR', 'UNICODE', 'FORMULATEXT', 'ISFORMULA', 'SHEET', 'SHEETS', 'FORECAST.LINEAR', 'AGGREGATE', 'PDURATION', 'RRI', 'MUNIT']);
const XLWS = new Set(['FILTER', 'SORT']);
// Cell notes: a comments part plus the legacy VML shapes Excel needs in order to show them. Returns the part number.
function writeComments(zip, sh, sheetNo, part, esc) {
  const list = [...sh.notes].map(([k, v]) => ({ r: Math.floor(k / MAXC), c: k % MAXC, text: String(v && v.text !== undefined ? v.text : v || ''), author: String((v && v.author) || '') })).sort((a, b) => a.r - b.r || a.c - b.c);
  const authors = [...new Set(list.map(x => x.author || 'Warraq'))];
  const body = list.map(x => `<comment ref="${cellName(x.r, x.c)}" authorId="${authors.indexOf(x.author || 'Warraq')}"><text><r><t xml:space="preserve">${esc(x.text)}</t></r></text></comment>`).join('');
  zip.file(`xl/comments${part}.xml`, `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n<comments xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><authors>${authors.map(a => `<author>${esc(a)}</author>`).join('')}</authors><commentList>${body}</commentList></comments>`);
  const shapes = list.map((x, i) => `<v:shape id="_x0000_s${sheetNo * 1024 + i + 1}" type="#_x0000_t202" style="position:absolute;margin-left:80pt;margin-top:5pt;width:160pt;height:70pt;z-index:${i + 1};visibility:hidden" fillcolor="#ffffe1" o:insetmode="auto"><v:fill color2="#ffffe1"/><v:shadow on="t" color="black" obscured="t"/><v:path o:connecttype="none"/><v:textbox style="mso-direction-alt:auto"><div style="text-align:left"></div></v:textbox><x:ClientData ObjectType="Note"><x:MoveWithCells/><x:SizeWithCells/><x:Anchor>${x.c + 1}, 15, ${Math.max(0, x.r - 1)}, 10, ${x.c + 3}, 15, ${x.r + 3}, 4</x:Anchor><x:AutoFill>False</x:AutoFill><x:Row>${x.r}</x:Row><x:Column>${x.c}</x:Column></x:ClientData></v:shape>`).join('');
  zip.file(`xl/drawings/vmlDrawing${part}.vml`, `<xml xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office" xmlns:x="urn:schemas-microsoft-com:office:excel"><o:shapelayout v:ext="edit"><o:idmap v:ext="edit" data="${sheetNo}"/></o:shapelayout><v:shapetype id="_x0000_t202" coordsize="21600,21600" o:spt="202" path="m,l,21600r21600,l21600,xe"><v:stroke joinstyle="miter"/><v:path gradientshapeok="t" o:connecttype="rect"/></v:shapetype>${shapes}</xml>`);
  return part;
}

export function exportFormula(f) {
  let toks; try { toks = tokenize(f); } catch { return f; }
  let out = '', last = 0;
  for (const t of toks) {
    if (t.t !== 'func') continue;
    const nm = t.v; let pre = '';
    if (XLWS.has(nm)) pre = '_xlfn._xlws.'; else if (XLFN.has(nm)) pre = '_xlfn.';
    if (pre) { out += f.slice(last, t.start) + pre + f.slice(t.start, t.end); last = t.end; }
  }
  return last ? out + f.slice(last) : f;
}
const cleanNf = code => (code || 'General').replace(/\[\$-(?:[a-z-]*(?:hijri|arab|ar)[a-z,-]*)\]/gi, '');

const pxToPt = px => Math.round(px * 3) / 4;       // 96dpi px -> points (0.25 precision)
const pxToWidth = px => Math.max(0, Math.round(((px - 5) / 7) * 100) / 100);
const hex = c => (c ? c.replace('#', '').toUpperCase().padStart(6, '0') : null);
const rgb = c => `<color rgb="FF${hex(c)}"/>`;
const BSTYLE = { thin: 'thin', medium: 'medium', thick: 'thick', dashed: 'dashed', dotted: 'dotted', double: 'double', hair: 'hair' };

export async function writeXlsx(doc, JSZip) {
  const wb = doc.wb; const zip = new JSZip();
  const styles = wb.styles.list;
  // ---- style tables ----
  const fonts = [], fontKey = new Map(), fills = ['<fill><patternFill patternType="none"/></fill>', '<fill><patternFill patternType="gray125"/></fill>'], fillKey = new Map(), borders = ['<border><left/><right/><top/><bottom/><diagonal/></border>'], borderKey = new Map(), numFmts = [], nfKey = new Map();
  const addFont = s => {
    const x = `<font>${s.b ? '<b/>' : ''}${s.i ? '<i/>' : ''}${s.st ? '<strike/>' : ''}${s.u ? (s.u === 2 ? '<u val="double"/>' : '<u/>') : ''}<sz val="${s.sz || 11}"/>${s.c ? rgb(s.c) : '<color theme="1"/>'}<name val="${escapeXml(fontName(s.fn))}"/><family val="2"/></font>`;
    let i = fontKey.get(x); if (i === undefined) { i = fonts.length; fonts.push(x); fontKey.set(x, i); } return i;
  };
  addFont({});
  const addFill = bg => { if (!bg) return 0; const x = `<fill><patternFill patternType="solid"><fgColor rgb="FF${hex(bg)}"/><bgColor indexed="64"/></patternFill></fill>`; let i = fillKey.get(x); if (i === undefined) { i = fills.length; fills.push(x); fillKey.set(x, i); } return i; };
  const addBorder = s => {
    if (!s.bl && !s.br && !s.bt && !s.bb) return 0;
    const side = (n, v) => { if (!v) return `<${n}/>`; const o = typeof v === 'string' ? JSON.parse(v) : v; return `<${n} style="${BSTYLE[o.s] || 'thin'}">${o.c ? rgb(o.c) : '<color auto="1"/>'}</${n}>`; };
    const x = `<border>${side('left', s.bl)}${side('right', s.br)}${side('top', s.bt)}${side('bottom', s.bb)}<diagonal/></border>`;
    let i = borderKey.get(x); if (i === undefined) { i = borders.length; borders.push(x); borderKey.set(x, i); } return i;
  };
  const addNf = code => {
    code = cleanNf(code); if (BUILTIN[code] !== undefined) return BUILTIN[code];
    let i = nfKey.get(code); if (i === undefined) { i = 164 + numFmts.length; numFmts.push(`<numFmt numFmtId="${i}" formatCode="${escapeXml(code)}"/>`); nfKey.set(code, i); } return i;
  };
  const xfs = styles.map(s => {
    const al = [];
    const H = { l: 'left', c: 'center', r: 'right', j: 'justify' }[s.ha], V = { t: 'top', m: 'center', b: 'bottom' }[s.va];
    if (H) al.push(`horizontal="${H}"`); if (V) al.push(`vertical="${V}"`); if (s.wr) al.push('wrapText="1"'); if (s.ind) al.push(`indent="${s.ind}"`); if (s.rot) al.push(`textRotation="${s.rot < 0 ? 90 - s.rot : s.rot}"`); if (s.sh) al.push('shrinkToFit="1"'); if (s.dir) al.push(`readingOrder="${s.dir === 'rtl' ? 2 : 1}"`);
    const fid = addFont(s), fl = addFill(s.bg), bd = addBorder(s), nf = addNf(s.nf);
    return `<xf numFmtId="${nf}" fontId="${fid}" fillId="${fl}" borderId="${bd}" xfId="0"${nf ? ' applyNumberFormat="1"' : ''}${fid ? ' applyFont="1"' : ''}${fl ? ' applyFill="1"' : ''}${bd ? ' applyBorder="1"' : ''}${al.length ? ' applyAlignment="1"><alignment ' + al.join(' ') + '/></xf>' : '/>'}`;
  });
  // conditional-format differential styles
  const dxfs = []; const dxfIdx = new Map();
  const dxfOf = d => {
    if (!d) return null; const key = JSON.stringify(d); let i = dxfIdx.get(key); if (i !== undefined) return i;
    const f = (d.b || d.i || d.c || d.st || d.u) ? `<font>${d.b ? '<b/>' : ''}${d.i ? '<i/>' : ''}${d.st ? '<strike/>' : ''}${d.u ? '<u/>' : ''}${d.c ? rgb(d.c) : ''}</font>` : '';
    const fl = d.bg ? `<fill><patternFill patternType="solid"><fgColor rgb="FF${hex(d.bg)}"/><bgColor rgb="FF${hex(d.bg)}"/></patternFill></fill>` : '';
    const bd = (d.bl || d.br || d.bt || d.bb) ? '<border>' + [['left', 'bl'], ['right', 'br'], ['top', 'bt'], ['bottom', 'bb']].map(([n, k]) => (d[k] ? `<${n} style="${BSTYLE[JSON.parse(d[k]).s] || 'thin'}">${JSON.parse(d[k]).c ? rgb(JSON.parse(d[k]).c) : '<color auto="1"/>'}</${n}>` : `<${n}/>`)).join('') + '</border>' : '';
    const nf = d.nf ? `<numFmt numFmtId="${addNf(d.nf) < 164 ? 200 + dxfs.length : addNf(d.nf)}" formatCode="${escapeXml(cleanNf(d.nf))}"/>` : '';
    i = dxfs.length; dxfs.push(`<dxf>${f}${nf}${fl}${bd}</dxf>`); dxfIdx.set(key, i); return i;
  };

  // ---- shared strings ----
  const sst = [], sstMap = new Map();
  const si = s => { let i = sstMap.get(s); if (i === undefined) { i = sst.length; sst.push(s); sstMap.set(s, i); } return i; };

  // ---- sheets ----
  const sheetFiles = []; const ctRows = [];
  let drawingCount = 0, chartCount = 0, commentCount = 0, tableCount = 0; const media = []; const tableIdOf = new Map();
  for (let n = 0; n < wb.sheets.length; n++) {
    const sh = wb.sheets[n]; const rels = []; let relId = 0;
    const rows = new Map();
    for (const [k, cell] of sh.cells) { const r = Math.floor(k / MAXC); let a = rows.get(r); if (!a) rows.set(r, a = []); a.push([k - r * MAXC, cell]); }
    for (const r of sh.rowSize.over.keys()) if (!rows.has(r)) rows.set(r, []);
    for (const r of sh.rowStyle.keys()) if (!rows.has(r)) rows.set(r, []);
    const rowIdx = [...rows.keys()].sort((a, b) => a - b);
    let sd = '';
    for (const r of rowIdx) {
      const cells = rows.get(r).sort((a, b) => a[0] - b[0]);
      const ov = sh.rowSize.over.get(r); const rs = sh.rowStyle.get(r);
      let attrs = `r="${r + 1}"`;
      if (rs) attrs += ` s="${rs}" customFormat="1"`;
      if (ov === 0) {
        attrs += ' hidden="1"';
        if (sh.filter?.heights?.[r]) attrs += ` ht="${pxToPt(sh.filter.heights[r])}" customHeight="1"`;
      } else if (ov !== undefined) attrs += ` ht="${pxToPt(ov)}" customHeight="1"`;
      const og = sh.groups.rows.get(r); if (og) attrs += ` outlineLevel="${og}"`;
      let rowXml = '';
      for (const [c, cell] of cells) {
        if (cell.v === null && cell.f === undefined && cell.s === undefined) continue;
        const ref = colName(c) + (r + 1); const sAttr = cell.s ? ` s="${cell.s}"` : '';
        const v = cell.v === undefined ? null : cell.v;
        if (cell.f !== undefined) {
          const f = escapeXml(exportFormula(cell.f)); let t = '', vx = '';
          if (typeof v === 'number') vx = `<v>${v}</v>`; else if (typeof v === 'string') { t = ' t="str"'; vx = `<v>${escapeXml(v)}</v>`; } else if (typeof v === 'boolean') { t = ' t="b"'; vx = `<v>${v ? 1 : 0}</v>`; } else if (isErr(v)) { t = ' t="e"'; vx = `<v>${v.code === '#CIRC!' ? '#REF!' : v.code}</v>`; }
          const fa = cell.spill ? ` t="array" ref="${rangeName(r, c, cell.spill.r2, cell.spill.c2)}"` : '';
          rowXml += `<c r="${ref}"${sAttr}${t}><f${fa}>${f}</f>${vx}</c>`;
        } else if (v === null) rowXml += `<c r="${ref}"${sAttr}/>`;
        else if (typeof v === 'number') rowXml += isFinite(v) ? `<c r="${ref}"${sAttr}><v>${v}</v></c>` : `<c r="${ref}"${sAttr} t="e"><v>#NUM!</v></c>`;
        else if (typeof v === 'string') rowXml += `<c r="${ref}"${sAttr} t="s"><v>${si(v)}</v></c>`;
        else if (typeof v === 'boolean') rowXml += `<c r="${ref}"${sAttr} t="b"><v>${v ? 1 : 0}</v></c>`;
        else if (isErr(v)) rowXml += `<c r="${ref}"${sAttr} t="e"><v>${v.code === '#CIRC!' ? '#REF!' : v.code}</v></c>`;
      }
      sd += rowXml || attrs.includes('s=') || ov !== undefined || og ? `<row ${attrs}>${rowXml}</row>` : '';
    }
    // cols
    let colsXml = '';
    const colKeys = new Set([...sh.colSize.over.keys(), ...sh.colStyle.keys()]); const ck = [...colKeys].sort((a, b) => a - b);
    for (let i = 0; i < ck.length;) {
      const c = ck[i]; const w = sh.colSize.over.get(c), st = sh.colStyle.get(c) || 0; let j = i;
      while (j + 1 < ck.length && ck[j + 1] === ck[j] + 1 && sh.colSize.over.get(ck[j + 1]) === w && (sh.colStyle.get(ck[j + 1]) || 0) === st) j++;
      const width = w === undefined ? sh.colSize.def : w;
      colsXml += `<col min="${c + 1}" max="${ck[j] + 1}" width="${pxToWidth(w === 0 ? sh.colSize.def : width)}"${w !== undefined ? ' customWidth="1"' : ''}${w === 0 ? ' hidden="1"' : ''}${st ? ` style="${st}"` : ''}/>`;
      i = j + 1;
    }
    // sheet views
    const fz = sh.freeze; let pane = '';
    if (fz.r || fz.c) { const tl = cellName(fz.r, fz.c); pane = `<pane${fz.c ? ` xSplit="${fz.c}"` : ''}${fz.r ? ` ySplit="${fz.r}"` : ''} topLeftCell="${tl}" activePane="${fz.r && fz.c ? 'bottomRight' : fz.r ? 'bottomLeft' : 'topRight'}" state="frozen"/>`; }
    const view = `<sheetViews><sheetView${sh.rtl ? ' rightToLeft="1"' : ''}${sh.showGrid ? '' : ' showGridLines="0"'}${sh.showHeaders === false ? ' showRowColHeaders="0"' : ''}${n === wb.active ? ' tabSelected="1"' : ''} zoomScale="${Math.round(sh.zoom * 100)}" zoomScaleNormal="${Math.round(sh.zoom * 100)}" workbookViewId="0">${pane}</sheetView></sheetViews>`;
    const ex = sh.extent();
    let xml = `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">`;
    xml += `<sheetPr>${sh.tabColor ? `<tabColor rgb="FF${hex(sh.tabColor)}"/>` : ''}<outlinePr summaryBelow="0"/></sheetPr>`;
    xml += `<dimension ref="${ex.r >= 0 ? rangeName(0, 0, ex.r, ex.c) : 'A1'}"/>${view}`;
    xml += `<sheetFormatPr defaultRowHeight="${pxToPt(sh.rowSize.def)}" defaultColWidth="${pxToWidth(sh.colSize.def)}" customHeight="1"/>`;
    if (colsXml) xml += `<cols>${colsXml}</cols>`;
    xml += `<sheetData>${sd}</sheetData>`;
    const tables = [...wb.tables.values()].filter(t => t.sheet === sh.id && tableColumns(sh, t, doc));
    // A table carries its own filter buttons; a sheet filter over the same cells would clash with it in Excel.
    if (sh.filter && !tables.some(t => !(t.r2 < sh.filter.r1 || t.r1 > sh.filter.r2 || t.c2 < sh.filter.c1 || t.c1 > sh.filter.c2))) {
      const f = sh.filter, end = Math.min(sh.extent().r, f.r2);
      xml += `<autoFilter ref="${rangeName(f.r1, f.c1, f.r2, f.c2)}">`;
      for (const [column, rule] of Object.entries(f.cols || {})) {
        if (!rule.hide?.size) continue;
        const c = +column, values = new Set();
        for (let r = f.r1 + 1; r <= end; r++) {
          const v = sh.getCell(r, c)?.v;
          const key = v == null || v === '' ? '\u0000blank' : doc.display(sh, r, c, { maxLen: 30 }).text;
          if (!rule.hide.has(key)) values.add(key);
        }
        const blank = values.delete('\u0000blank');
        xml += `<filterColumn colId="${c - f.c1}"><filters${blank ? ' blank="1"' : ''}>`;
        for (const value of values) xml += `<filter val="${escapeXml(value)}"/>`;
        xml += '</filters></filterColumn>';
      }
      xml += '</autoFilter>';
    }
    if (sh.merges.length) xml += `<mergeCells count="${sh.merges.length}">${sh.merges.map(m => `<mergeCell ref="${rangeName(m.r1, m.c1, m.r2, m.c2)}"/>`).join('')}</mergeCells>`;
    // conditional formatting
    let prio = 1;
    for (const rule of sh.cf) {
      const sq = (rule.ranges || []).map(g => rangeName(g.r1, g.c1, g.r2, g.c2)).join(' '); if (!sq) continue;
      const dx = rule.dxf ? dxfOf(rule.dxf) : null; const dxA = dx !== null ? ` dxfId="${dx}"` : '';
      let inner = '';
      const fs = (rule.formulas || []).map(f => `<formula>${escapeXml(f)}</formula>`).join('');
      if (rule.type === 'colorScale') inner = `<cfRule type="colorScale" priority="${prio++}"><colorScale>${rule.cfvo.map(v => `<cfvo type="${v.type}"${v.val !== undefined ? ` val="${escapeXml(v.val)}"` : ''}/>`).join('')}${rule.colors.map(c => `<color rgb="FF${hex(c)}"/>`).join('')}</colorScale></cfRule>`;
      else if (rule.type === 'dataBar') inner = `<cfRule type="dataBar" priority="${prio++}"><dataBar>${rule.cfvo.map(v => `<cfvo type="${v.type}"${v.val !== undefined ? ` val="${escapeXml(v.val)}"` : ''}/>`).join('')}<color rgb="FF${hex(rule.color || '#4472C4')}"/></dataBar></cfRule>`;
      else if (rule.type === 'iconSet') inner = `<cfRule type="iconSet" priority="${prio++}"><iconSet iconSet="${rule.iconSet}"${rule.reverse ? ' reverse="1"' : ''}${rule.showValue === false ? ' showValue="0"' : ''}>${rule.cfvo.map(v => `<cfvo type="${v.type}"${v.val !== undefined ? ` val="${escapeXml(v.val)}"` : ''}${v.gte === false ? ' gte="0"' : ''}/>`).join('')}</iconSet></cfRule>`;
      else inner = `<cfRule type="${rule.type}" priority="${prio++}"${dxA}${rule.op ? ` operator="${rule.op}"` : ''}${rule.text !== undefined ? ` text="${escapeXml(rule.text)}"` : ''}${rule.stop ? ' stopIfTrue="1"' : ''}${rule.rank ? ` rank="${rule.rank}"` : ''}${rule.percent ? ' percent="1"' : ''}${rule.bottom ? ' bottom="1"' : ''}${rule.aboveAverage !== undefined ? ` aboveAverage="${rule.aboveAverage}"` : ''}${rule.timePeriod ? ` timePeriod="${rule.timePeriod}"` : ''}>${fs}</cfRule>`;
      xml += `<conditionalFormatting sqref="${sq}">${inner}</conditionalFormatting>`;
    }
    if (sh.dv.length) {
      xml += `<dataValidations count="${sh.dv.length}">` + sh.dv.map(d => `<dataValidation type="${d.type}"${d.op && d.op !== 'between' ? ` operator="${d.op}"` : ''}${d.stop && d.stop !== 'stop' ? ` errorStyle="${d.stop}"` : ''} allowBlank="${d.allowBlank ? 1 : 0}" showInputMessage="1" showErrorMessage="1"${d.dropdown === false ? ' showDropDown="1"' : ''}${d.errorTitle ? ` errorTitle="${escapeXml(d.errorTitle)}"` : ''}${d.error ? ` error="${escapeXml(d.error)}"` : ''}${d.promptTitle ? ` promptTitle="${escapeXml(d.promptTitle)}"` : ''}${d.prompt ? ` prompt="${escapeXml(d.prompt)}"` : ''} sqref="${(d.ranges || []).map(g => rangeName(g.r1, g.c1, g.r2, g.c2)).join(' ')}">${d.f1 !== '' && d.f1 !== undefined ? `<formula1>${escapeXml(d.f1)}</formula1>` : ''}${d.f2 ? `<formula2>${escapeXml(d.f2)}</formula2>` : ''}</dataValidation>`).join('') + '</dataValidations>';
    }
    if (sh.links.size) {
      let hl = '';
      for (const [k, l] of sh.links) { const r = Math.floor(k / MAXC), c = k % MAXC; const ref = cellName(r, c); if (l.url.startsWith('#')) hl += `<hyperlink ref="${ref}" location="${escapeXml(l.url.slice(1))}"${l.tip ? ` tooltip="${escapeXml(l.tip)}"` : ''}/>`; else { const id = 'rId' + (++relId); rels.push(`<Relationship Id="${id}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="${escapeXml(l.url)}" TargetMode="External"/>`); hl += `<hyperlink ref="${ref}" r:id="${id}"${l.tip ? ` tooltip="${escapeXml(l.tip)}"` : ''}/>`; } }
      xml += `<hyperlinks>${hl}</hyperlinks>`;
    }
    xml += `<pageMargins left="0.7" right="0.7" top="0.75" bottom="0.75" header="0.3" footer="0.3"/>`;
    xml += `<pageSetup paperSize="9" orientation="${sh.print.orientation}"/>`;
    if (sh.charts.length || sh.images.length) {
      const res = await writeCharts(zip, sh, { drawingIndex: ++drawingCount, chartStart: chartCount + 1, escapeXml, media });
      chartCount += res.charts;
      const id = 'rId' + (++relId); rels.push(`<Relationship Id="${id}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing" Target="../drawings/drawing${drawingCount}.xml"/>`);
      xml += `<drawing r:id="${id}"/>`;
    }
    if (sh.notes.size) {
      const c = writeComments(zip, sh, n + 1, ++commentCount, escapeXml);
      const cid = 'rId' + (++relId), vid = 'rId' + (++relId);
      rels.push(`<Relationship Id="${cid}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments" Target="../comments${c}.xml"/>`, `<Relationship Id="${vid}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/vmlDrawing" Target="../drawings/vmlDrawing${c}.vml"/>`);
      xml += `<legacyDrawing r:id="${vid}"/>`;
    }
    if (tables.length) {
      let parts = '';
      for (const t of tables) {
        const id = ++tableCount; tableIdOf.set(t, id);
        const nm = t.name.replace(/[^\p{L}\p{N}_.]/gu, '_').replace(/^(?=\d)/, '_');
        const cols = tableColumns(sh, t, doc); const ref = rangeName(t.r1, t.c1, t.r2, t.c2); const o = t.opts || { rows: true };
        zip.file(`xl/tables/table${id}.xml`, `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n<table xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" id="${id}" name="${escapeXml(nm)}" displayName="${escapeXml(nm)}" ref="${ref}"${t.headers ? '' : ' headerRowCount="0"'}${t.totals ? ' totalsRowCount="1"' : ' totalsRowShown="0"'}>${t.headers ? `<autoFilter ref="${rangeName(t.r1, t.c1, t.totals ? t.r2 - 1 : t.r2, t.c2)}"/>` : ''}<tableColumns count="${cols.length}">${cols.map((c, i) => `<tableColumn id="${i + 1}" name="${escapeXml(c)}"/>`).join('')}</tableColumns><tableStyleInfo name="${escapeXml(t.style || 'TableStyleMedium2')}" showFirstColumn="${o.first ? 1 : 0}" showLastColumn="${o.last ? 1 : 0}" showRowStripes="${o.rows ? 1 : 0}" showColumnStripes="${o.cols ? 1 : 0}"/></table>`);
        const rid = 'rId' + (++relId); rels.push(`<Relationship Id="${rid}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/table" Target="../tables/table${id}.xml"/>`);
        parts += `<tablePart r:id="${rid}"/>`;
      }
      xml += `<tableParts count="${tables.length}">${parts}</tableParts>`;
    }
    if (sh.sparks && sh.sparks.length) {
      const groups = new Map();
      for (const sp of sh.sparks) { const k = sp.type + '|' + (sp.color || ''); if (!groups.has(k)) groups.set(k, []); groups.get(k).push(sp); }
      const argb = c => 'FF' + (/^#[0-9a-f]{6}$/i.test(c || '') ? c.slice(1).toUpperCase() : '1B7A53');
      let g = '';
      for (const list of groups.values()) {
        const first = list[0]; const typeAttr = first.type === 'column' ? ' type="column"' : first.type === 'winloss' ? ' type="stacked"' : '';
        let items = '';
        for (const sp of list) {
          const srcSheet = sp.src.sheet ? wb.sheetById(sp.src.sheet) : sh; if (!srcSheet) continue;
          const nm = /^[A-Za-z_][\w.]*$/.test(srcSheet.name) ? srcSheet.name : "'" + srcSheet.name.replace(/'/g, "''") + "'";
          items += `<x14:sparkline><xm:f>${escapeXml(nm + '!' + rangeName(sp.src.r1, sp.src.c1, sp.src.r2, sp.src.c2))}</xm:f><xm:sqref>${rangeName(sp.r, sp.c, sp.r, sp.c)}</xm:sqref></x14:sparkline>`;
        }
        g += `<x14:sparklineGroup${typeAttr} displayEmptyCellsAs="gap"${sh.rtl ? ' rightToLeft="1"' : ''}><x14:colorSeries rgb="${argb(first.color)}"/><x14:colorNegative rgb="FFC0392B"/><x14:colorAxis rgb="FF000000"/><x14:colorMarkers rgb="FFD00000"/><x14:colorFirst rgb="FFD00000"/><x14:colorLast rgb="FFD00000"/><x14:colorHigh rgb="FFD00000"/><x14:colorLow rgb="FFD00000"/><x14:sparklines>${items}</x14:sparklines></x14:sparklineGroup>`;
      }
      xml += `<extLst><ext uri="{05C60535-1F16-4fd2-B633-F4F36F0B64E0}" xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main"><x14:sparklineGroups xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main">${g}</x14:sparklineGroups></ext></extLst>`;
    }
    xml += '</worksheet>';
    zip.file(`xl/worksheets/sheet${n + 1}.xml`, xml);
    if (rels.length) zip.file(`xl/worksheets/_rels/sheet${n + 1}.xml.rels`, `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">${rels.join('')}</Relationships>`);
    sheetFiles.push(`xl/worksheets/sheet${n + 1}.xml`);
  }

  // ---- workbook parts ----
  const dn = [...wb.names.values()].map(v => `<definedName name="${escapeXml(v.name)}"${v.sheet ? ` localSheetId="${wb.sheets.findIndex(s => s.id === v.sheet)}"` : ''}>${escapeXml(v.ref)}</definedName>`);
  wb.sheets.forEach((s, i) => { if (s.print.area) dn.push(`<definedName name="_xlnm.Print_Area" localSheetId="${i}">${escapeXml("'" + s.name.replace(/'/g, "''") + "'!" + rangeName(s.print.area.r1, s.print.area.c1, s.print.area.r2, s.print.area.c2).replace(/([A-Z]+)(\d+)/g, '$$$1$$$2'))}</definedName>`); });
  zip.file('xl/workbook.xml', `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><workbookPr defaultThemeVersion="124226"/><bookViews><workbookView xWindow="0" yWindow="0" windowWidth="28800" windowHeight="15000" activeTab="${wb.active}"/></bookViews><sheets>${wb.sheets.map((s, i) => `<sheet name="${escapeXml(s.name)}" sheetId="${i + 1}"${s.visible ? '' : ' state="hidden"'} r:id="rId${i + 1}"/>`).join('')}</sheets>${dn.length ? `<definedNames>${dn.join('')}</definedNames>` : ''}<calcPr calcId="191029" fullCalcOnLoad="1"/></workbook>`);
  zip.file('xl/_rels/workbook.xml.rels', `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">${wb.sheets.map((s, i) => `<Relationship Id="rId${i + 1}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet${i + 1}.xml"/>`).join('')}<Relationship Id="rId${wb.sheets.length + 1}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/><Relationship Id="rId${wb.sheets.length + 2}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings" Target="sharedStrings.xml"/><Relationship Id="rId${wb.sheets.length + 3}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="theme/theme1.xml"/></Relationships>`);
  zip.file('xl/styles.xml', `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">${numFmts.length ? `<numFmts count="${numFmts.length}">${numFmts.join('')}</numFmts>` : ''}<fonts count="${fonts.length}">${fonts.join('')}</fonts><fills count="${fills.length}">${fills.join('')}</fills><borders count="${borders.length}">${borders.join('')}</borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="${xfs.length}">${xfs.join('')}</cellXfs><cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles><dxfs count="${dxfs.length}">${dxfs.join('')}</dxfs><tableStyles count="0" defaultTableStyle="TableStyleMedium2" defaultPivotStyle="PivotStyleLight16"/></styleSheet>`);
  zip.file('xl/sharedStrings.xml', `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="${sst.length}" uniqueCount="${sst.length}">${sst.map(s => `<si><t xml:space="preserve">${escapeXml(s)}</t></si>`).join('')}</sst>`);
  zip.file('xl/theme/theme1.xml', THEME);
  const created = Number.isFinite(wb.props.created) && Math.abs(wb.props.created) <= 8.64e15 ? new Date(wb.props.created) : new Date();
  zip.file('docProps/core.xml', `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:dcterms="http://purl.org/dc/terms/" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"><dc:title>${escapeXml(wb.props.title || '')}</dc:title><dc:creator>${escapeXml(wb.props.author || 'Warraq Daftar')}</dc:creator><dcterms:created xsi:type="dcterms:W3CDTF">${created.toISOString()}</dcterms:created><dcterms:modified xsi:type="dcterms:W3CDTF">${new Date().toISOString()}</dcterms:modified><dc:subject>${escapeXml(wb.props.subject || '')}</dc:subject><dc:description>${escapeXml(wb.props.description || '')}</dc:description></cp:coreProperties>`);
  zip.file('docProps/app.xml', `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties"><Application>Warraq Daftar</Application></Properties>`);
  zip.file('_rels/.rels', `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/><Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties" Target="docProps/app.xml"/></Relationships>`);
  const ct = [`<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>`, `<Default Extension="xml" ContentType="application/xml"/>`, `<Default Extension="vml" ContentType="application/vnd.openxmlformats-officedocument.vmlDrawing"/>`, `<Default Extension="png" ContentType="image/png"/>`, `<Default Extension="jpeg" ContentType="image/jpeg"/>`, `<Default Extension="gif" ContentType="image/gif"/>`,
    `<Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>`,
    ...sheetFiles.map(f => `<Override PartName="/${f}" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>`),
    `<Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>`, `<Override PartName="/xl/sharedStrings.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml"/>`, `<Override PartName="/xl/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/>`,
    `<Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/>`, `<Override PartName="/docProps/app.xml" ContentType="application/vnd.openxmlformats-officedocument.extended-properties+xml"/>`];
  for (let i = 1; i <= drawingCount; i++) ct.push(`<Override PartName="/xl/drawings/drawing${i}.xml" ContentType="application/vnd.openxmlformats-officedocument.drawing+xml"/>`);
  for (let i = 1; i <= commentCount; i++) ct.push(`<Override PartName="/xl/comments${i}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.comments+xml"/>`);
  for (let i = 1; i <= tableCount; i++) ct.push(`<Override PartName="/xl/tables/table${i}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.table+xml"/>`);
  for (let i = 1; i <= chartCount; i++) ct.push(`<Override PartName="/xl/charts/chart${i}.xml" ContentType="application/vnd.openxmlformats-officedocument.drawingml.chart+xml"/>`);
  zip.file('[Content_Types].xml', `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">${ct.join('')}</Types>`);
  return zip.generateAsync({ type: 'uint8array', compression: 'DEFLATE', compressionOptions: { level: 6 } });
}

// Column names of a table are its header cells, which Excel requires to be unique text. A table that cannot be written
// that way is saved as a plain range instead of producing a file Excel has to repair.
function tableColumns(sh, t, doc) {
  const out = [], seen = new Set();
  for (let c = t.c1; c <= t.c2; c++) {
    if (!t.headers) { out.push('Column' + (c - t.c1 + 1)); continue; }
    const cell = sh.getCell(t.r1, c); const v = cell ? cell.v : null;
    if (typeof v !== 'string' || !v.trim() || cell.f !== undefined || seen.has(v.toLowerCase())) return null;
    seen.add(v.toLowerCase()); out.push(v);
  }
  return out;
}

const FONT_MAP = { Plex: 'Calibri', 'IBM Plex Sans Arabic': 'Calibri' };
const fontName = n => (!n ? 'Calibri' : FONT_MAP[n] || n);

const THEME = `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Office Theme"><a:themeElements><a:clrScheme name="Office"><a:dk1><a:sysClr val="windowText" lastClr="000000"/></a:dk1><a:lt1><a:sysClr val="window" lastClr="FFFFFF"/></a:lt1><a:dk2><a:srgbClr val="44546A"/></a:dk2><a:lt2><a:srgbClr val="E7E6E6"/></a:lt2><a:accent1><a:srgbClr val="4472C4"/></a:accent1><a:accent2><a:srgbClr val="ED7D31"/></a:accent2><a:accent3><a:srgbClr val="A5A5A5"/></a:accent3><a:accent4><a:srgbClr val="FFC000"/></a:accent4><a:accent5><a:srgbClr val="5B9BD5"/></a:accent5><a:accent6><a:srgbClr val="70AD47"/></a:accent6><a:hlink><a:srgbClr val="0563C1"/></a:hlink><a:folHlink><a:srgbClr val="954F72"/></a:folHlink></a:clrScheme><a:fontScheme name="Office"><a:majorFont><a:latin typeface="Calibri Light"/><a:ea typeface=""/><a:cs typeface=""/></a:majorFont><a:minorFont><a:latin typeface="Calibri"/><a:ea typeface=""/><a:cs typeface=""/></a:minorFont></a:fontScheme><a:fmtScheme name="Office"><a:fillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:fillStyleLst><a:lnStyleLst><a:ln w="9525"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln><a:ln w="25400"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln><a:ln w="38100"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln></a:lnStyleLst><a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst><a:bgFillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>`;
