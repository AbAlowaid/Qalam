// Word (.docx) -> editable pages. Reads paragraphs, runs, styles, lists, tables, pictures,
// headers and footers, and right-to-left settings; then flows them onto pages of the
// document's own size. Each paragraph becomes one text box in its dominant style.

import {
  NS, parseXml, kids, kid, path, descendants, at, num, readZipText, readRels, Assets, flowParagraphs, placePara,
  splitText, shapeRect, pictureObj, hex, baseLineMul, textObjFor, resolveFont,
} from './core.js';
import { detectDir } from '../fonts.js';

const W = NS.w;
const wv = (el, name = 'val') => (el ? (el.getAttributeNS(W, name) ?? el.getAttribute('w:' + name) ?? el.getAttribute(name)) : null);
const on = el => { if (!el) return undefined; const v = wv(el); return !(v === '0' || v === 'false' || v === 'off'); };
const tw = v => num(v) / 20; // twentieths of a point -> points

// ---- Properties ---------------------------------------------------------------------

function readRPr(rPr) {
  if (!rPr) return {};
  const o = {};
  const b = kid(rPr, 'b'), i = kid(rPr, 'i'), bc = kid(rPr, 'bCs'), ic = kid(rPr, 'iCs');
  if (b) o.b = on(b); if (i) o.i = on(i); if (bc) o.bCs = on(bc); if (ic) o.iCs = on(ic);
  const u = kid(rPr, 'u'); if (u) o.u = wv(u) !== 'none';
  const sz = kid(rPr, 'sz'), szc = kid(rPr, 'szCs');
  if (sz) o.sz = num(wv(sz)) / 2; if (szc) o.szCs = num(wv(szc)) / 2;
  const c = kid(rPr, 'color'); if (c) { const v = wv(c); o.color = hex(v) || (v === 'auto' ? '#000000' : undefined); }
  const f = kid(rPr, 'rFonts');
  if (f) o.fonts = { ascii: wv(f, 'ascii') || wv(f, 'hAnsi'), cs: wv(f, 'cs'), ea: wv(f, 'eastAsia') };
  const rtl = kid(rPr, 'rtl'); if (rtl) o.rtl = on(rtl);
  const va = kid(rPr, 'vertAlign'); if (va) o.vert = wv(va);
  const rs = kid(rPr, 'rStyle'); if (rs) o.rStyle = wv(rs);
  const hl = kid(rPr, 'highlight'); if (hl) o.highlight = wv(hl);
  const caps = kid(rPr, 'caps'); if (caps) o.caps = on(caps);
  return o;
}
function readPPr(pPr) {
  if (!pPr) return {};
  const o = {};
  const jc = kid(pPr, 'jc'); if (jc) o.jc = wv(jc);
  const bidi = kid(pPr, 'bidi'); if (bidi) o.bidi = on(bidi);
  const sp = kid(pPr, 'spacing');
  if (sp) o.spacing = { before: wv(sp, 'before'), after: wv(sp, 'after'), line: wv(sp, 'line'), rule: wv(sp, 'lineRule') };
  const ind = kid(pPr, 'ind');
  if (ind) o.ind = { left: wv(ind, 'left') ?? wv(ind, 'start'), right: wv(ind, 'right') ?? wv(ind, 'end'), first: wv(ind, 'firstLine'), hanging: wv(ind, 'hanging') };
  const ps = kid(pPr, 'pStyle'); if (ps) o.pStyle = wv(ps);
  const np = kid(pPr, 'numPr');
  if (np) { const id = kid(np, 'numId'), lv = kid(np, 'ilvl'); o.numId = id ? wv(id) : undefined; o.ilvl = lv ? num(wv(lv)) : 0; }
  const pb = kid(pPr, 'pageBreakBefore'); if (pb) o.pageBreakBefore = on(pb);
  const rp = kid(pPr, 'rPr'); if (rp) o.rPr = readRPr(rp);
  return o;
}
const mergeP = (a, b) => {
  const o = { ...a };
  for (const k of Object.keys(b)) {
    if (b[k] === undefined) continue;
    if (k === 'spacing' || k === 'ind') o[k] = { ...(a[k] || {}), ...Object.fromEntries(Object.entries(b[k]).filter(([, v]) => v !== undefined && v !== null)) };
    else if (k === 'rPr') o.rPr = { ...(a.rPr || {}), ...b.rPr };
    else o[k] = b[k];
  }
  return o;
};
const mergeR = (a, b) => ({ ...a, ...Object.fromEntries(Object.entries(b).filter(([, v]) => v !== undefined)) });

class Styles {
  constructor(root) {
    this.map = new Map();
    this.defR = {}; this.defP = {};
    if (!root) return;
    const dd = kid(root, 'docDefaults');
    if (dd) {
      this.defR = readRPr(path(dd, 'rPrDefault', 'rPr'));
      this.defP = readPPr(path(dd, 'pPrDefault', 'pPr'));
    }
    for (const s of kids(root, 'style')) {
      this.map.set(wv(s, 'styleId'), {
        type: wv(s, 'type'), basedOn: wv(kid(s, 'basedOn')), p: readPPr(kid(s, 'pPr')), r: readRPr(kid(s, 'rPr')),
        def: wv(s, 'default') === '1' || wv(s, 'default') === 'true',
      });
    }
  }
  chain(id) {
    const out = []; const seen = new Set();
    while (id && this.map.has(id) && !seen.has(id)) { seen.add(id); out.unshift(this.map.get(id)); id = this.map.get(id).basedOn; }
    return out;
  }
  defaultId(type) { for (const [id, s] of this.map) if (s.type === type && s.def) return id; return null; }
  para(id) { return this.chain(id || this.defaultId('paragraph')).reduce((acc, s) => ({ p: mergeP(acc.p, s.p), r: mergeR(acc.r, s.r) }), { p: this.defP, r: this.defR }); }
  char(id) { return this.chain(id).reduce((acc, s) => mergeR(acc, s.r), {}); }
}

// ---- Numbering ----------------------------------------------------------------------

class Numbering {
  constructor(root) {
    this.abs = new Map(); this.nums = new Map(); this.count = new Map();
    if (!root) return;
    for (const a of kids(root, 'abstractNum')) {
      const lv = new Map();
      for (const l of kids(a, 'lvl')) {
        lv.set(num(wv(l, 'ilvl')), {
          fmt: wv(kid(l, 'numFmt')) || 'decimal', text: wv(kid(l, 'lvlText')) ?? '', start: num(wv(kid(l, 'start')), 1),
          ind: readPPr(kid(l, 'pPr')).ind || {}, font: (readRPr(kid(l, 'rPr')).fonts || {}).ascii,
        });
      }
      this.abs.set(wv(a, 'abstractNumId'), lv);
    }
    for (const n of kids(root, 'num')) this.nums.set(wv(n, 'numId'), wv(kid(n, 'abstractNumId')));
  }
  level(numId, ilvl) { const a = this.abs.get(this.nums.get(numId)); return a ? a.get(ilvl) : null; }
  // The marker text for the next item at this level.
  next(numId, ilvl) {
    const a = this.abs.get(this.nums.get(numId));
    const lvl = a && a.get(ilvl);
    if (!lvl) return null;
    let c = this.count.get(numId);
    if (!c) { c = []; this.count.set(numId, c); }
    c[ilvl] = c[ilvl] === undefined ? lvl.start : c[ilvl] + 1;
    c.length = ilvl + 1;
    if (lvl.fmt === 'bullet') return { text: bulletChar(lvl.text), lvl };
    const text = lvl.text.replace(/%(\d)/g, (_, d) => {
      const k = num(d) - 1;
      const l2 = a.get(k) || lvl;
      return formatNum(c[k] === undefined ? l2.start : c[k], l2.fmt);
    });
    return { text: text || '', lvl };
  }
}
function bulletChar(t) {
  if (!t) return '•';
  const c = t.codePointAt(0);
  if (c >= 0xF000) return '•';
  if (t === 'o') return '◦';
  if (t === '§' || t === 'Ø' || t === 'ü') return '▪';
  return /[•◦▪●–—-]/.test(t) ? t : '•';
}
const ABJAD = 'أبجدهوزحطيكلمنسعفصقرشتثخذضظغ';
function formatNum(n, fmt) {
  switch (fmt) {
    case 'lowerLetter': return String.fromCharCode(96 + ((n - 1) % 26) + 1);
    case 'upperLetter': return String.fromCharCode(64 + ((n - 1) % 26) + 1);
    case 'lowerRoman': return roman(n).toLowerCase();
    case 'upperRoman': return roman(n);
    case 'arabicAbjad': case 'arabicAlpha': return ABJAD[(n - 1) % ABJAD.length];
    case 'decimalZero': return String(n).padStart(2, '0');
    default: return String(n);
  }
}
function roman(n) {
  const m = [[1000, 'M'], [900, 'CM'], [500, 'D'], [400, 'CD'], [100, 'C'], [90, 'XC'], [50, 'L'], [40, 'XL'], [10, 'X'], [9, 'IX'], [5, 'V'], [4, 'IV'], [1, 'I']];
  let s = '';
  for (const [v, r] of m) while (n >= v) { s += r; n -= v; }
  return s;
}

// ---- Runs and paragraphs ------------------------------------------------------------------

// Walks a paragraph: collects styled text pieces and pictures. Complex fields keep their shown value;
// PAGE and NUMPAGES become markers that are filled in per page.
function readParagraph(p, ctx) {
  const pieces = []; // { text, r } or { image, cx, cy }
  let fieldDepth = 0, instr = '', collecting = false, fieldSkip = 0;
  const walk = (node, inheritedR) => {
    for (const c of node.children) {
      const n = c.localName;
      if (n === 'r') {
        const rpr = readRPr(kid(c, 'rPr'));
        const style = rpr.rStyle ? ctx.styles.char(rpr.rStyle) : {};
        const r = mergeR(mergeR(inheritedR, style), rpr);
        for (const k of c.children) {
          const kn = k.localName;
          if (kn === 'fldChar') {
            const t = wv(k, 'fldCharType');
            if (t === 'begin') { fieldDepth++; instr = ''; collecting = true; fieldSkip = 0; }
            else if (t === 'separate') { collecting = false; const m = /\b(PAGE|NUMPAGES)\b/.exec(instr); if (m) { pieces.push({ text: `\u0001${m[1]}\u0001`, r }); fieldSkip = 1; } }
            else if (t === 'end') {
              // a field with no stored result still gets its page number
              if (collecting || !fieldSkip) { const m = /\b(PAGE|NUMPAGES)\b/.exec(instr); if (m && fieldDepth > 0 && instr) pieces.push({ text: `\u0001${m[1]}\u0001`, r }); }
              fieldDepth = Math.max(0, fieldDepth - 1); collecting = false; fieldSkip = 0; instr = '';
            }
            continue;
          }
          if (kn === 'instrText') { if (collecting) instr += k.textContent; continue; }
          if (fieldSkip) continue;
          if (kn === 't') pieces.push({ text: k.textContent, r });
          else if (kn === 'tab') pieces.push({ text: ' ', r });
          else if (kn === 'br') pieces.push({ text: wv(k, 'type') === 'page' ? '\u0002' : '\n', r });
          else if (kn === 'noBreakHyphen') pieces.push({ text: '-', r });
          else if (kn === 'cr') pieces.push({ text: '\n', r });
          else if (kn === 'drawing') {
            const ext = descendants(k, 'extent')[0];
            const blip = descendants(k, 'blip')[0];
            const emb = blip && (blip.getAttributeNS(NS.r, 'embed') || blip.getAttribute('r:embed'));
            if (emb && ext) pieces.push({ image: emb, cx: num(ext.getAttribute('cx')) / 12700, cy: num(ext.getAttribute('cy')) / 12700 });
          }
        }
      } else if (n === 'hyperlink' || n === 'smartTag' || n === 'sdt' || n === 'ins' || n === 'sdtContent' || n === 'fldSimple') {
        if (n === 'fldSimple') {
          const m = /\b(PAGE|NUMPAGES)\b/.exec(wv(c, 'instr') || '');
          if (m) { pieces.push({ text: `\u0001${m[1]}\u0001`, r: inheritedR }); continue; }
        }
        walk(c, inheritedR);
      }
    }
  };
  walk(p, {});
  return pieces;
}

// Turns one w:p into the paragraph model (and any pictures it holds).
function buildPara(p, ctx, { tableStyle = null } = {}) {
  const direct = readPPr(kid(p, 'pPr'));
  const base = ctx.styles.para(direct.pStyle);
  let pp = base.p, rr = base.r;
  // A table style adjusts spacing inside its cells; direct formatting still wins.
  if (tableStyle) { pp = mergeP(pp, tableStyle.p); rr = mergeR(rr, tableStyle.r); }
  pp = mergeP(pp, direct);
  const pieces = readParagraph(p, ctx);
  const images = pieces.filter(x => x.image);
  const texts = pieces.filter(x => !x.image);

  // Dominant run: the one with the most letters.
  const weight = new Map();
  let full = '';
  for (const s of texts) { full += s.text; }
  const isRtlText = /[؀-ۿݐ-ݿ]/.test(full);
  const rtlPara = pp.bidi === true;
  let best = null, bestN = -1;
  for (const s of texts) {
    const n = s.text.replace(/[\s \u0001\u0002]/g, '').length;
    if (n > bestN) { bestN = n; best = s; }
  }
  const run = mergeR(rr, (best && best.r) || {});
  const cs = rtlPara || run.rtl || isRtlText;
  const size = (cs ? (run.szCs || run.sz) : run.sz) || run.sz || 11;
  const bold = cs ? (run.bCs ?? run.b) : run.b;
  const italic = cs ? (run.iCs ?? run.i) : run.i;
  const fonts = run.fonts || {};
  const fontName = (cs ? (fonts.cs || fonts.ascii) : (fonts.ascii || fonts.ea)) || '';
  let text = texts.map(s => s.text).join('');
  if (run.caps) text = text.toUpperCase();
  const dir = rtlPara ? 'rtl' : 'ltr';

  // Alignment: Word's "left" and "right" in a right-to-left paragraph are start and end.
  let align = 'left';
  const jc = pp.jc || 'start';
  if (jc === 'center') align = 'center';
  else if (jc === 'right' || jc === 'end') align = rtlPara ? 'left' : 'right';
  else if (jc === 'left' || jc === 'start' || jc === 'both' || jc === 'distribute' || jc === 'justify') align = rtlPara ? 'right' : 'left';
  if (rtlPara && (jc === 'left')) align = 'right';
  if (rtlPara && (jc === 'right')) align = 'left';

  const sp = pp.spacing || {};
  const K = baseLineMul(text);
  let lineMul = K;
  if (sp.line) {
    const l = num(sp.line);
    if (!sp.rule || sp.rule === 'auto') lineMul = Math.max(0.9, (l / 240) * K);
    else lineMul = Math.max(0.8, tw(l) / size);
  }
  const ind = pp.ind || {};
  let startInd = tw(ind.left), endInd = tw(ind.right);
  const hanging = tw(ind.hanging);
  const out = {
    text, fontName, size, bold: !!bold, italic: !!italic, underline: !!run.u,
    color: run.color || '#000000', align, dir, lineMul,
    before: tw(sp.before), after: tw(sp.after),
    // Indents are stored for the paragraph's start and end edge, then turned into left and right.
    indL: rtlPara ? endInd : startInd, indR: rtlPara ? startInd : endInd,
    pageBreakBefore: !!pp.pageBreakBefore, images, raw: pp,
  };
  // A hanging indent makes room for a list marker.
  if (pp.numId && pp.numId !== '0') {
    const m = ctx.numbering.next(pp.numId, pp.ilvl || 0);
    if (m) {
      const li = m.lvl.ind || {};
      const lstart = li.left !== undefined && li.left !== null ? tw(li.left) : startInd;
      const lhang = li.hanging !== undefined && li.hanging !== null ? tw(li.hanging) : (hanging || 18);
      const st = (ind.left !== undefined && ind.left !== null) ? startInd : lstart;
      if (rtlPara) { out.indR = st - 0; out.indL = endInd; } else { out.indL = st; out.indR = endInd; }
      out.bullet = { text: m.text, at: lhang || 18 };
    }
  }
  return out;
}

// ---- Tables ----------------------------------------------------------------------------------

function cellBorder(el, name) {
  const b = kid(el, name);
  if (!b) return undefined;
  const v = wv(b);
  if (!v || v === 'nil' || v === 'none') return null;
  return { color: hex(wv(b, 'color')) || '#000000', size: Math.max(0.25, num(wv(b, 'sz'), 4) / 8) };
}

async function layoutTable(tbl, x, y, width, ctx, flow) {
  const grid = kids(kid(tbl, 'tblGrid'), 'gridCol').map(g => tw(wv(g, 'w')));
  const tblPr = kid(tbl, 'tblPr');
  const bidiVisual = on(kid(tblPr, 'bidiVisual')) === true;
  const borders = kid(tblPr, 'tblBorders');
  const tblBorder = n => cellBorder(borders, n);
  const styleId = wv(kid(tblPr, 'tblStyle'));
  const tstyle = ctx.styles.chain(styleId).reduce((a, s) => ({ p: mergeP(a.p, s.p), r: mergeR(a.r, s.r) }), { p: {}, r: {} });
  const hasStyleBorders = /grid/i.test(styleId || '');
  const total = grid.reduce((a, b) => a + b, 0) || width;
  const k = total > width ? width / total : 1;
  const cols = grid.map(g => g * k);
  const tableW = cols.reduce((a, b) => a + b, 0);
  const left = bidiVisual ? x + width - tableW : x; // the table's visual left edge
  const colX = i => { // left edge of column i
    if (bidiVisual) { let r = left + tableW; for (let j = 0; j <= i; j++) r -= cols[j]; return r; }
    return left + cols.slice(0, i).reduce((a, b) => a + b, 0);
  };
  const rows = kids(tbl, 'tr');
  const merge = []; // vMerge tracking: col -> { cell record }
  let cy = y;
  for (const tr of rows) {
    const cells = [];
    let col = 0;
    let rowH = 0;
    for (const tc of kids(tr, 'tc')) {
      const pr = kid(tc, 'tcPr');
      const span = Math.max(1, num(wv(kid(pr, 'gridSpan')), 1));
      const vm = kid(pr, 'vMerge');
      const w = cols.slice(col, col + span).reduce((a, b) => a + b, 0);
      const fill = hex(wv(kid(pr, 'shd'), 'fill'));
      const tcb = kid(pr, 'tcBorders');
      const b = { top: cellBorder(tcb, 'top'), bottom: cellBorder(tcb, 'bottom'), left: cellBorder(tcb, 'left') ?? cellBorder(tcb, 'start'), right: cellBorder(tcb, 'right') ?? cellBorder(tcb, 'end') };
      const cell = { col, span, w, x: colX(col + (bidiVisual ? 0 : 0)), fill, b, vm: vm ? (wv(vm) === 'restart' ? 'restart' : 'cont') : null, tc };
      if (bidiVisual) cell.x = colX(col + span - 1);
      // Content: flow paragraphs at the cell's padding.
      const padX = 5.4, padY = 2;
      const paras = [];
      for (const cp of kids(tc, 'p')) paras.push(buildPara(cp, ctx, { tableStyle: tstyle }));
      if (cell.vm !== 'cont') {
        const r = await flowParagraphs(paras, { x: cell.x + padX, w: w - padX * 2 }, { startY: cy + padY });
        cell.objs = r.objs; cell.h = r.height + padY * 2;
      } else { cell.objs = []; cell.h = 0; }
      cells.push(cell);
      col += span;
      if (cell.vm !== 'cont') rowH = Math.max(rowH, cell.h);
    }
    const trH = kid(kid(tr, 'trPr'), 'trHeight');
    if (trH) rowH = Math.max(rowH, tw(wv(trH)));
    rowH = Math.max(rowH, 14);
    flow.row(cy, rowH, cells, { tblBorder, hasStyleBorders, borders: !!borders, left, tableW });
    cy += rowH;
  }
  return cy - y;
}

// ---- Pages ----------------------------------------------------------------------------------------

class Pager {
  constructor() { this.pages = []; this.sec = null; this.y = 0; this.page = null; }
  begin(sec) { this.sec = sec; this.fresh(); }
  fresh() {
    const s = this.sec;
    this.page = { w: s.w, h: s.h, objs: [], sec: s };
    this.pages.push(this.page);
    this.y = s.top;
  }
  get bottom() { return this.sec.h - this.sec.bottom; }
  get left() { return this.sec.left; }
  get width() { return this.sec.w - this.sec.left - this.sec.right; }
  push(...objs) { this.page.objs.push(...objs); }
  // Rows of a table: moved to a new page as a whole when they do not fit.
  row(y, h, cells, st) {
    const { tblBorder, hasStyleBorders, borders, left, tableW } = st;
    for (const c of cells) {
      if (c.vm === 'cont') continue;
      // Merged cells grow over the rows below them.
      let ch = h;
      const border = {
        top: c.b.top !== undefined ? c.b.top : (tblBorder('top') ?? (hasStyleBorders ? { color: '#000000', size: 0.5 } : null)),
        bottom: c.b.bottom !== undefined ? c.b.bottom : (tblBorder('bottom') ?? (hasStyleBorders ? { color: '#000000', size: 0.5 } : null)),
        left: c.b.left !== undefined ? c.b.left : (tblBorder('left') ?? (hasStyleBorders ? { color: '#000000', size: 0.5 } : null)),
        right: c.b.right !== undefined ? c.b.right : (tblBorder('right') ?? (hasStyleBorders ? { color: '#000000', size: 0.5 } : null)),
      };
      const inner = tblBorder('insideH') ?? tblBorder('insideV');
      const stroke = [border.top, border.bottom, border.left, border.right, inner].find(Boolean) || (hasStyleBorders ? { color: '#000000', size: 0.5 } : null);
      if (c.fill || stroke) this.push(shapeRect(c.x, y, c.w, ch, { fill: c.fill, stroke: stroke ? stroke.color : null, width: stroke ? stroke.size : 0 }));
      this.push(...c.objs);
    }
  }
}

function sectionOf(sectPr, fallback) {
  const pg = kid(sectPr, 'pgSz'), mar = kid(sectPr, 'pgMar');
  const s = { ...fallback };
  if (pg) { s.w = tw(wv(pg, 'w')) || s.w; s.h = tw(wv(pg, 'h')) || s.h; if (wv(pg, 'orient') === 'landscape' && s.w < s.h) [s.w, s.h] = [s.h, s.w]; }
  if (mar) {
    s.top = tw(wv(mar, 'top')); s.bottom = tw(wv(mar, 'bottom')); s.left = tw(wv(mar, 'left') ?? wv(mar, 'start')); s.right = tw(wv(mar, 'right') ?? wv(mar, 'end'));
    s.header = tw(wv(mar, 'header')) || 36; s.footer = tw(wv(mar, 'footer')) || 36;
    s.top = Math.abs(s.top); s.bottom = Math.abs(s.bottom);
  }
  s.type = wv(kid(sectPr, 'type')) || 'nextPage';
  s.refs = kids(sectPr, 'headerReference').concat(kids(sectPr, 'footerReference')).map(r => ({ kind: r.localName, type: wv(r, 'type'), id: r.getAttributeNS(NS.r, 'id') || r.getAttribute('r:id') }));
  // a section without its own headers and footers carries on with the previous section's
  for (const kind of ['headerReference', 'footerReference']) if (!s.refs.some(r => r.kind === kind)) s.refs.push(...(fallback.refs || []).filter(r => r.kind === kind));
  return s;
}

export async function convertDocx(zip, { onProgress } = {}) {
  const docXml = await readZipText(zip, 'word/document.xml');
  if (!docXml) throw new Error('not a Word file');
  const root = parseXml(docXml);
  const body = kid(root, 'body');
  const ctx = {
    styles: new Styles(parseXmlSafe(await readZipText(zip, 'word/styles.xml'))),
    numbering: new Numbering(parseXmlSafe(await readZipText(zip, 'word/numbering.xml'))),
    rels: await readRels(zip, 'word/document.xml'),
    assets: new Assets(),
  };
  const defSec = { w: 595.3, h: 841.9, top: 72, bottom: 72, left: 72, right: 72, header: 36, footer: 36, type: 'nextPage', refs: [] };

  // Split the body into sections: a section ends at a paragraph that carries its properties.
  const sections = [];
  let cur = [];
  const bodyKids = [...body.children];
  for (const el of bodyKids) {
    if (el.localName === 'sectPr') continue;
    cur.push(el);
    const sp = el.localName === 'p' ? path(el, 'pPr', 'sectPr') : null;
    if (sp) { sections.push({ items: cur, sect: sectionOf(sp, defSec) }); cur = []; }
  }
  sections.push({ items: cur, sect: sectionOf(kid(body, 'sectPr'), sections.length ? sections[sections.length - 1].sect : defSec) });

  const pager = new Pager();
  const warnings = { pictures: 0 };
  let count = 0;
  for (const [si, sec] of sections.entries()) {
    if (!sec.items.length && si < sections.length - 1) continue;
    const s = sec.sect;
    if (!pager.page || s.type !== 'continuous' || s.w !== pager.sec.w || s.h !== pager.sec.h) pager.begin(s); else pager.sec = s;
    for (const el of sec.items) {
      if (++count % 40 === 0) { onProgress && onProgress(count / bodyKids.length); await new Promise(r => setTimeout(r)); }
      if (pager.pages.length > 500) throw new Error('too long');
      if (el.localName === 'p') await placeParagraph(el, ctx, pager, warnings, zip);
      else if (el.localName === 'tbl') {
        // Tables are laid out row by row; a row that does not fit starts a new page.
        await placeTable(el, ctx, pager);
      }
    }
  }
  if (!pager.pages.length) pager.begin(defSec);

  await addHeadersFooters(zip, pager, ctx);
  const pages = pager.pages.map(p => ({ w: p.w, h: p.h, objs: p.objs }));
  return { pages, assets: ctx.assets.list, warnings };
}

const parseXmlSafe = t => { try { return t ? parseXml(t) : null; } catch { return null; } };

async function placeParagraph(el, ctx, pager, warnings, zip) {
  const para = buildPara(el, ctx);
  para.text = para.text.replace(/\u0001PAGE\u0001/g, String(pager.pages.length)).replace(/\u0001NUMPAGES\u0001/g, '');
  // A page break inside the text ends the page there.
  const segs = para.text.split('\u0002');
  if (para.pageBreakBefore && pager.page.objs.length) pager.fresh();
  for (let si = 0; si < segs.length; si++) {
    if (si > 0) pager.fresh();
    const seg = { ...para, text: segs[si], before: si > 0 ? 0 : para.before };
    await placeSegment(seg, pager, si === segs.length - 1 ? para.images : [], ctx, zip, warnings);
  }
}

async function placeSegment(para, pager, images, ctx, zip, warnings) {
  const w = pager.width;
  const r = await placePara(para, pager.left, pager.y, w);
  if (r.empty) {
    // an empty line that would start a page is dropped
    if (r.bottom > pager.bottom && pager.page.objs.length) pager.fresh(); else pager.y = r.bottom;
  } else if (r.top + r.main.h <= pager.bottom + 0.5) {
    pager.push(...r.objs);
    pager.y = r.bottom;
  } else {
    // Too tall for what is left: split at a line boundary, keeping going on the next page.
    let cur = r.main, y = r.top, justStarted = false;
    let marks = r.objs.filter(o => o !== r.main);
    for (let guard = 0; guard < 400; guard++) {
      const fit = pager.bottom - y;
      const [a, b] = cur.h <= fit + 0.5 ? [cur, null] : await splitText(cur, fit);
      if (a) {
        a.y = y; marks.forEach(m => { m.y = y; });
        pager.push(a, ...marks); marks = [];
        pager.y = y + a.h;
        if (!b) break;
        cur = b; pager.fresh(); y = pager.y; cur.y = y; justStarted = true;
      } else if (justStarted || pager.y <= pager.sec.top + 1) {
        // Nothing fits even on a fresh page (a tiny page): place it as is.
        cur.y = y; pager.push(cur, ...marks); pager.y = y + cur.h; break;
      } else {
        pager.fresh(); y = pager.y; cur.y = y; justStarted = true;
      }
    }
    pager.y += para.after || 0;
  }
  for (const im of images) await placeImage(im, pager, ctx, zip, para, warnings);
}

async function placeImage(im, pager, ctx, zip, para, warnings) {
  const rel = ctx.rels.get(im.image);
  if (!rel) return;
  const id = await ctx.assets.add(zip, rel.target);
  if (!id) { warnings.pictures++; return; }
  let w = Math.max(4, im.cx), h = Math.max(4, im.cy);
  const maxW = pager.width, maxH = pager.bottom - pager.sec.top;
  const k = Math.min(1, maxW / w, maxH / h);
  w *= k; h *= k;
  if (pager.y + h > pager.bottom && pager.page.objs.length) pager.fresh();
  let x = pager.left;
  if (para.align === 'center') x += (maxW - w) / 2; else if (para.align === 'right') x += maxW - w;
  pager.push(pictureObj(id, x, pager.y, w, h));
  pager.y += h + 4;
}

async function placeTable(tbl, ctx, pager) {
  // Lay the table out on a scratch pager at y = 0, then move whole rows onto pages.
  const scratch = { rowsOut: [], push() {}, row(y, h, cells, st) { this.rowsOut.push({ y, h, cells, st }); } };
  const total = await layoutTable(tbl, pager.left, 0, pager.width, ctx, scratch);
  for (const r of scratch.rowsOut) {
    if (pager.y + r.h > pager.bottom && pager.y > pager.sec.top + 1) pager.fresh();
    const dy = pager.y - r.y;
    for (const c of r.cells) { c.objs.forEach(o => { o.y += dy; }); }
    pager.row(pager.y, r.h, r.cells, r.st);
    pager.y += r.h;
  }
  pager.y += 6;
  return total;
}

// Headers and footers repeat on every page of their section.
async function addHeadersFooters(zip, pager, ctx) {
  const cache = new Map();
  const total = pager.pages.length;
  const load = async id => {
    if (cache.has(id)) return cache.get(id);
    const rel = ctx.rels.get(id);
    const txt = rel ? await readZipText(zip, rel.target) : null;
    const rootEl = parseXmlSafe(txt);
    cache.set(id, rootEl ? { root: rootEl, rels: await readRels(zip, rel.target) } : null);
    return cache.get(id);
  };
  for (const [pi, page] of pager.pages.entries()) {
    const s = page.sec;
    for (const kind of ['headerReference', 'footerReference']) {
      const ref = s.refs.find(r => r.kind === kind && (r.type === 'default' || !r.type));
      if (!ref) continue;
      const part = await load(ref.id);
      if (!part) continue;
      const paras = kids(part.root, 'p').map(p => buildPara(p, ctx));
      const filled = paras.map(p => ({ ...p, text: p.text.replace(/\u0001PAGE\u0001/g, String(pi + 1)).replace(/\u0001NUMPAGES\u0001/g, String(total)), before: 0, after: 0 }));
      if (!filled.some(p => p.text.trim())) continue;
      const left = s.left, w = s.w - s.left - s.right;
      const r = await flowParagraphs(filled, { x: left, w }, { startY: 0 });
      const dy = kind === 'headerReference' ? s.header : s.h - s.footer - r.height;
      r.objs.forEach(o => { o.y += dy; });
      page.objs.push(...r.objs);
    }
  }
}
