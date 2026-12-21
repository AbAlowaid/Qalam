// Word (.docx) -> Midad blocks. Styles are resolved to what each run and paragraph looks like; anything Midad does not
// keep is listed in `notes` so the person is told after opening instead of finding out later.
import { makeBlock, addText, addBreak, addImage, finishBlock, pageBreak, makeCell, sniffImage, defaultSettings, PAGE_SIZES, STYLE_SCALE, STYLE_COLOR, BOLD_STYLES, KIND_SPACING, QUOTE_INDENT, levelFormat, safeHref } from './model.js';
import { cleanFont } from './fonts.js';

const W = 'http://schemas.openxmlformats.org/wordprocessingml/2006/main';
const R = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships';
const LIMIT = { xml: 60e6, image: 25e6, images: 150e6 };

const kid = (el, n) => { if (el) for (const c of el.children) if (c.localName === n) return c; return null; };
const kids = (el, n) => (el ? [...el.children].filter(c => c.localName === n) : []);
const attr = (el, n) => { if (!el) return null; const v = el.getAttributeNS(W, n); return v !== null && v !== '' ? v : el.getAttribute('w:' + n); };
const val = el => attr(el, 'val');
const flag = el => (el ? !['0', 'false', 'off', 'none'].includes((val(el) || '').toLowerCase()) : undefined);
const num = (v, d = 0) => { const n = parseFloat(v); return Number.isFinite(n) ? n : d; };
const parse = text => {
  // Office XML parts do not use a DTD. Reject declarations before parsing entities.
  if (/<!DOCTYPE\b/i.test(text)) throw new Error('XML');
  const d = new DOMParser().parseFromString(text, 'application/xml');
  if (d.getElementsByTagName('parsererror').length) throw new Error('XML');
  return d.documentElement;
};
const all = (el, name) => (el ? [...el.getElementsByTagNameNS('*', name)] : []);
const HL = { yellow: '#FFFF00', green: '#00FF00', cyan: '#00FFFF', magenta: '#FF00FF', blue: '#0000FF', red: '#FF0000', darkBlue: '#000080', darkCyan: '#008080', darkGreen: '#008000', darkMagenta: '#800080', darkRed: '#800000', darkYellow: '#808000', darkGray: '#808080', lightGray: '#C0C0C0', black: '#000000' };
const ARABIC = /[\u0600-\u06FF\u0750-\u077F\u08A0-\u08FF\uFB50-\uFDFF\uFE70-\uFEFF]/;

function readRPr(rPr) {
  const o = {};
  if (!rPr) return o;
  for (const c of rPr.children) {
    switch (c.localName) {
      case 'b': o.b = flag(c); break;
      case 'bCs': o.bCs = flag(c); break;
      case 'i': o.i = flag(c); break;
      case 'iCs': o.iCs = flag(c); break;
      case 'u': o.u = val(c) !== 'none'; break;
      case 'strike': case 'dstrike': o.s = flag(c); break;
      case 'caps': o.caps = flag(c); break;
      case 'vanish': o.vanish = flag(c); break;
      case 'color': { const v = val(c); o.color = v && v !== 'auto' && /^[0-9a-f]{6}$/i.test(v) ? '#' + v.toUpperCase() : null; break; }
      case 'sz': o.sz = num(val(c)) / 2; break;
      case 'szCs': o.szCs = num(val(c)) / 2; break;
      case 'highlight': o.hl = HL[val(c)] || null; break;
      case 'shd': { const f = attr(c, 'fill'); o.shd = f && /^[0-9a-f]{6}$/i.test(f) ? '#' + f.toUpperCase() : null; break; }
      case 'vertAlign': o.vert = val(c); break;
      case 'rStyle': o.rStyle = val(c); break;
      case 'rFonts': o.fonts = { ascii: attr(c, 'ascii') || attr(c, 'hAnsi'), cs: attr(c, 'cs'), asciiTheme: attr(c, 'asciiTheme') || attr(c, 'hAnsiTheme'), csTheme: attr(c, 'cstheme') || attr(c, 'csTheme') }; break;
      default:
    }
  }
  return o;
}
function readPPr(pPr) {
  const o = {};
  if (!pPr) return o;
  for (const c of pPr.children) {
    switch (c.localName) {
      case 'jc': o.jc = val(c); break;
      case 'bidi': o.bidi = flag(c); break;
      case 'spacing': o.spacing = { before: attr(c, 'before'), after: attr(c, 'after'), line: attr(c, 'line'), rule: attr(c, 'lineRule') }; break;
      case 'ind': o.ind = { left: attr(c, 'left') ?? attr(c, 'start'), right: attr(c, 'right') ?? attr(c, 'end'), first: attr(c, 'firstLine'), hanging: attr(c, 'hanging') }; break;
      case 'pStyle': o.pStyle = val(c); break;
      case 'numPr': { const id = kid(c, 'numId'), lv = kid(c, 'ilvl'); o.numId = id ? val(id) : undefined; o.ilvl = lv ? num(val(lv)) : undefined; break; }
      case 'pageBreakBefore': o.pageBreakBefore = flag(c); break;
      case 'outlineLvl': o.outline = num(val(c), 9); break;
      case 'rPr': o.rPr = readRPr(c); break;
      default:
    }
  }
  return o;
}
const defined = o => Object.fromEntries(Object.entries(o).filter(([, v]) => v !== undefined));
const mergeR = (a, b) => ({ ...a, ...defined(b), fonts: { ...(a.fonts || {}), ...defined(b.fonts || {}) } });
const mergeP = (a, b) => {
  const o = { ...a, ...defined(b) };
  for (const k of ['spacing', 'ind']) if (a[k] || b[k]) o[k] = { ...(a[k] || {}), ...Object.fromEntries(Object.entries(b[k] || {}).filter(([, v]) => v !== null && v !== undefined)) };
  if (a.rPr || b.rPr) o.rPr = mergeR(a.rPr || {}, b.rPr || {});
  return o;
};

// A header or footer part as paragraphs of HTML: text with bold, italic and underline, the paragraph's direction and alignment,
// and the page number and page count as the tokens {page} and {pages}. Pictures and tab stops are not kept.
function readHf(part, note) {
  const out = [];
  let size = 0, tabs = false;
  for (const p of kids(part, 'p')) {
    const pp = readPPr(kid(p, 'pPr'));
    const rtl = !!pp.bidi;
    let align = null;
    if (pp.jc === 'center') align = 'center'; else if (pp.jc === 'both') align = 'justify';
    else if (pp.jc === 'left' || pp.jc === 'start') align = rtl ? 'start' : 'left';
    else if (pp.jc === 'right' || pp.jc === 'end') align = rtl ? 'end' : 'right';
    const block = makeBlock('p', { dir: rtl ? 'rtl' : 'ltr', align });
    const fields = [];
    const run = r => {
      const rp = readRPr(kid(r, 'rPr'));
      if (!size && rp.sz) size = rp.sz;
      const st = {};
      if (rp.b) st.b = true; if (rp.i) st.i = true; if (rp.u) st.u = true; if (rp.s) st.s = true;
      if (rp.color && rp.color !== '#000000') st.color = rp.color;
      for (const c of r.children) {
        const n = c.localName;
        if (n === 'fldChar') {
          const t = attr(c, 'fldCharType');
          if (t === 'begin') fields.push({ instr: '', res: false, page: false });
          else if (t === 'separate' && fields.length) {
            const f = fields.at(-1); f.res = true;
            const m = /\b(NUMPAGES|PAGE)\b/.exec(f.instr);
            if (m) { f.page = true; addText(block, m[1] === 'PAGE' ? '{page}' : '{pages}', st); }
          } else if (t === 'end') fields.pop();
        } else if (n === 'instrText') { if (fields.length) fields.at(-1).instr += c.textContent; }
        else if (fields.some(f => f.page && f.res) || fields.some(f => !f.res)) { /* the shown result of a page field, or a field code */ }
        else if (n === 't') addText(block, c.textContent, st);
        else if (n === 'tab') { tabs = true; addText(block, '\u2003\u2003', st); }
        else if (n === 'noBreakHyphen') addText(block, '\u2011', st);
      }
    };
    const walk = node => {
      for (const c of node.children) {
        const n = c.localName;
        if (n === 'r') run(c);
        else if (n === 'fldSimple') {
          const m = /\b(NUMPAGES|PAGE)\b/.exec(attr(c, 'instr') || '');
          if (m) addText(block, m[1] === 'PAGE' ? '{page}' : '{pages}', {}); else walk(c);
        } else if (n === 'hyperlink' || n === 'ins' || n === 'smartTag' || n === 'sdt' || n === 'sdtContent') walk(c);
      }
    };
    walk(p);
    out.push(finishBlock(block));
  }
  if (tabs) note('hf-tabs', 'Tab stops in headers and footers became spaces.', 'تحولت علامات الجدولة في الترويسة والتذييل إلى مسافات.');
  const html = out.map(b => b.outerHTML).join('');
  return { html: /<br>\s*<\/p>/.test(html) && !out.some(b => b.textContent.trim()) ? '' : html, size };
}
export async function readDocx(bytes, JSZip, images, opts = {}) {
  const zip = await JSZip.loadAsync(bytes);
  // Refuse a package that declares far more data than any real document before anything is inflated.
  let declared = 0;
  zip.forEach((path, f) => {
    const n = f._data ? (f._data.uncompressedSize >>> 0) : 0; // sizes above 2 GB read back negative
    declared += n;
    if (n > (/\.(xml|rels)$/i.test(path) ? LIMIT.xml : LIMIT.image * 2) || declared > LIMIT.images * 3) throw new Error('large');
  });
  const text = async name => { const f = zip.file(name); if (!f) return null; const s = await f.async('string'); if (s.length > LIMIT.xml) throw new Error('large'); return s; };
  const docText = await text('word/document.xml');
  if (!docText) throw new Error('not-docx');
  const doc = parse(docText);
  const body = kid(doc, 'body');
  if (!body) throw new Error('not-docx');
  const notes = [];
  const noted = new Set();
  const note = (key, en, ar) => { if (!noted.has(key)) { noted.add(key); notes.push({ en, ar }); } };

  // ---- relationships, styles, numbering, theme ----
  const readRels = async part => {
    const dir = part.slice(0, part.lastIndexOf('/') + 1), file = dir + '_rels/' + part.slice(dir.length) + '.rels';
    const map = new Map();
    const t = await text(file);
    if (!t) return map;
    for (const r of all(parse(t), 'Relationship')) {
      const external = r.getAttribute('TargetMode') === 'External';
      let target = r.getAttribute('Target') || '';
      if (!external) {
        const parts = (target.startsWith('/') ? target.slice(1) : dir + target).split('/'), out = [];
        for (const p of parts) { if (p === '..') out.pop(); else if (p && p !== '.') out.push(p); }
        target = out.join('/');
      }
      map.set(r.getAttribute('Id'), { target, type: r.getAttribute('Type') || '', external });
    }
    return map;
  };
  const rels = await readRels('word/document.xml');
  const themeText = await text('word/theme/theme1.xml');
  const theme = { major: {}, minor: {} };
  if (themeText) {
    try {
      const t = parse(themeText);
      for (const [k, tag] of [['major', 'majorFont'], ['minor', 'minorFont']]) {
        const f = all(t, tag)[0];
        if (!f) continue;
        theme[k].latin = kid(f, 'latin')?.getAttribute('typeface') || '';
        theme[k].cs = [...f.children].find(c => c.localName === 'font' && c.getAttribute('script') === 'Arab')?.getAttribute('typeface') || kid(f, 'cs')?.getAttribute('typeface') || '';
      }
    } catch { /* theme is optional */ }
  }
  const styles = new Map();
  let defaultsR = {}, defaultsP = {}, normalId = 'Normal';
  const stylesText = await text('word/styles.xml');
  if (stylesText) {
    const s = parse(stylesText);
    const dd = kid(s, 'docDefaults');
    if (dd) { defaultsR = readRPr(kid(kid(dd, 'rPrDefault'), 'rPr')); defaultsP = readPPr(kid(kid(dd, 'pPrDefault'), 'pPr')); }
    for (const st of kids(s, 'style')) {
      const id = attr(st, 'styleId');
      if (!id) continue;
      const type = attr(st, 'type');
      const borders = kid(kid(st, 'tblPr'), 'tblBorders');
      styles.set(id, { id, type, name: (val(kid(st, 'name')) || '').toLowerCase(), basedOn: val(kid(st, 'basedOn')), pPr: readPPr(kid(st, 'pPr')), rPr: readRPr(kid(st, 'rPr')), borders: borders ? [...borders.children].some(b => !['nil', 'none'].includes(val(b))) : null });
      if (type === 'paragraph' && attr(st, 'default') === '1') normalId = id;
    }
  }
  const chain = id => {
    const out = [];
    for (let i = 0; id && i < 20; i++) { const st = styles.get(id); if (!st) break; out.unshift(st); id = st.basedOn; }
    return out;
  };
  const numText = await text('word/numbering.xml');
  const abstracts = new Map(), nums = new Map();
  if (numText) {
    const n = parse(numText);
    for (const a of kids(n, 'abstractNum')) {
      const lv = [];
      for (const l of kids(a, 'lvl')) lv[num(attr(l, 'ilvl'))] = { fmt: val(kid(l, 'numFmt')) || 'decimal' };
      abstracts.set(attr(a, 'abstractNumId'), lv);
    }
    for (const m of kids(n, 'num')) nums.set(attr(m, 'numId'), val(kid(m, 'abstractNumId')));
  }

  // ---- which script dominates decides the document's base font and size ----
  const bodyText = all(body, 't').map(t => t.textContent).join('');
  let ar = 0, lat = 0;
  for (const ch of bodyText.slice(0, 40000)) { if (ARABIC.test(ch)) ar++; else if (/[A-Za-z]/.test(ch)) lat++; }
  const arabicDoc = ar > lat;

  const themeFont = (r, cs) => {
    const f = r.fonts || {};
    const t = cs ? f.csTheme : f.asciiTheme;
    if (cs) return cleanFont(f.cs || (t ? (/major/i.test(t) ? theme.major.cs : theme.minor.cs) : ''));
    return cleanFont(f.ascii || (t ? (/major/i.test(t) ? theme.major.latin : theme.minor.latin) : ''));
  };
  const settings = defaultSettings(arabicDoc ? 'ar' : 'en');
  const normal = chain(normalId).reduce((a, s) => mergeR(a, s.rPr), defaultsR);
  const baseSize = (arabicDoc ? (normal.szCs ?? normal.sz) : normal.sz) || 11;
  settings.size = Math.min(72, Math.max(6, baseSize));
  settings.font = themeFont(normal, arabicDoc) || themeFont(normal, !arabicDoc) || settings.font;
  const normalP = chain(normalId).reduce((a, s) => mergeP(a, s.pPr), defaultsP);
  if (normalP.spacing) {
    if (normalP.spacing.line && (normalP.spacing.rule || 'auto') === 'auto') settings.lineHeight = Math.round(num(normalP.spacing.line) / 240 * 100) / 100;
    if (normalP.spacing.after != null) settings.spaceAfter = Math.round(num(normalP.spacing.after) / 20 * 10) / 10;
    else settings.spaceAfter = 0;
  } else { settings.lineHeight = 1; settings.spaceAfter = 0; }
  if (!(settings.lineHeight >= 0.8 && settings.lineHeight <= 3)) settings.lineHeight = 1.15;

  // ---- page setup ----
  const sects = all(body, 'sectPr');
  const sect = kid(body, 'sectPr') || sects[0];
  if (sects.length > 1) note('sections', 'Section breaks are removed; the whole document uses one page setup.', 'تُزال فواصل الأقسام ويستخدم المستند كله إعداد صفحة واحداً.');
  if (sect) {
    const sz = kid(sect, 'pgSz'), mar = kid(sect, 'pgMar');
    if (sz) {
      const w = num(attr(sz, 'w')) / 20, h = num(attr(sz, 'h')) / 20;
      if (w >= 100 && h >= 100 && w < 3000 && h < 3000) {
        settings.page = { w: Math.min(w, h), h: Math.max(w, h), landscape: w > h || attr(sz, 'orient') === 'landscape' && w >= h };
        for (const [k, [a, b]] of Object.entries(PAGE_SIZES)) if (Math.abs(a - settings.page.w) < 3 && Math.abs(b - settings.page.h) < 3) settings.page.size = k;
        if (!settings.page.size) settings.page.size = 'Custom';
      }
    }
    if (mar) {
      const m = k => Math.max(0, Math.min(400, num(attr(mar, k), 1440) / 20));
      settings.margins = [m('top'), m('right'), m('bottom'), m('left')];
    }
    const cols = kid(sect, 'cols');
    if (cols && num(attr(cols, 'num'), 1) > 1) note('columns', 'Text columns become a single column.', 'تتحول أعمدة النص إلى عمود واحد.');
    settings.dir = kid(sect, 'bidi') ? 'rtl' : 'ltr';
    if (!kid(sect, 'bidi')) {
      // a document whose paragraphs are mostly right-to-left, written without a section flag
      const ps = all(body, 'p'), rtl = ps.filter(p => kid(kid(p, 'pPr'), 'bidi')).length;
      if (ps.length && rtl > ps.length / 2) settings.dir = 'rtl';
    }
    const part = async (type, refType) => {
      const refs = kids(sect, type + 'Reference');
      const ref = refs.find(r => attr(r, 'type') === refType) || (refType === 'default' ? refs[0] : null);
      const rel = ref && rels.get(R && (ref.getAttributeNS(R, 'id') || ref.getAttribute('r:id')));
      if (!rel) return null;
      const t = await text(rel.target);
      return t ? parse(t) : null;
    };
    const titlePg = !!kid(sect, 'titlePg');
    settings.hfFirst = titlePg;
    for (const type of ['header', 'footer']) {
      for (const [refType, key] of [['default', type], ['first', type + 'First']]) {
        if (refType === 'first' && !titlePg) continue;
        const p = await part(type, refType);
        if (!p) continue;
        const { html, size } = readHf(p, note);
        if (html) settings[key] = html.slice(0, 6000);
        if (size && refType === 'default') settings.hfSize = Math.max(6, Math.min(24, size));
        if (all(p, 'drawing').length) note('hf-pictures', 'Pictures in headers and footers are not kept.', 'لا تُحفظ الصور في الترويسة والتذييل.');
      }
    }
  }
  if (/<w:footnoteReference|<w:endnoteReference/.test(docText)) note('footnotes', 'Footnotes and endnotes are not kept.', 'لا تُحفظ الحواشي السفلية وحواشي النهاية.');
  if (/<w:commentReference/.test(docText)) note('comments', 'Comments are not kept.', 'لا تُحفظ التعليقات.');
  if (/<w:del[ >]/.test(docText)) note('revisions', 'Tracked changes: deleted text is removed and inserted text is kept as normal text.', 'التعديلات المتعقبة: يُحذف النص المحذوف ويبقى النص المضاف نصاً عادياً.');
  if (/<m:oMath/.test(docText)) note('math', 'Equations are kept as plain text.', 'تُحفظ المعادلات نصاً عادياً.');
  if (/<w:txbxContent|<v:textbox|<w:object|<c:chart|<dgm:/.test(docText)) note('shapes', 'Text boxes, shapes, charts and embedded objects are not kept.', 'لا تُحفظ مربعات النص والأشكال والرسوم والكائنات المضمنة.');
  if (/<w:fldChar|<w:fldSimple/.test(docText)) note('fields', 'Fields such as page numbers and tables of contents are kept as the text they showed.', 'تُحفظ الحقول مثل أرقام الصفحات وفهارس المحتويات كنص كما كانت تظهر.');

  // ---- pictures ----
  const usedFonts = new Set();
  let imageBytes = 0;
  const pictureCache = new Map();
  async function picture(rid) {
    if (pictureCache.has(rid)) return pictureCache.get(rid);
    const rel = rels.get(rid);
    let id = null;
    if (rel && !rel.external) {
      const f = zip.file(rel.target);
      if (f) {
        const data = await f.async('uint8array');
        imageBytes += data.length;
        const type = data.length <= LIMIT.image && imageBytes <= LIMIT.images ? sniffImage(data) : null;
        if (type) id = images.add(new Blob([data], { type }));
        else note('image-format', 'Some pictures are in formats Midad cannot show (such as EMF, WMF or SVG) and were left out.', 'بعض الصور بصيغ لا يعرضها مداد (مثل EMF وWMF وSVG) وقد تُركت.');
      }
    }
    pictureCache.set(rid, id);
    return id;
  }

  // ---- paragraphs ----
  const textWidthPx = settings.page ? (settings.page.w - settings.margins[1] - settings.margins[3]) * 96 / 72 : 600;
  const kindOf = (p, styleChain) => {
    for (const s of [...styleChain].reverse()) {
      const n = s.name, id = (s.id || '').toLowerCase();
      const h = /^heading (\d)$/.exec(n) || /^heading(\d)$/.exec(id);
      if (h) return +h[1] === 1 ? 'h1' : +h[1] === 2 ? 'h2' : 'h3';
      if (n === 'title') return 'title';
      if (n === 'subtitle') return 'subtitle';
      if (n === 'quote' || n === 'intense quote') return 'quote';
    }
    if (p.outline >= 0 && p.outline <= 2) return ['h1', 'h2', 'h3'][p.outline];
    return 'p';
  };
  const dflt = kind => ({ b: BOLD_STYLES.has(kind), i: kind === 'quote', size: settings.size * (STYLE_SCALE[kind] || 1), color: STYLE_COLOR[kind] || null });

  function stateOf(r, text, kind) {
    const cs = ARABIC.test(text);
    const d = dflt(kind);
    const st = {};
    const size = (cs ? (r.szCs ?? r.sz) : r.sz) || settings.size;
    if (Math.abs(size - d.size) > 0.26) st.size = Math.round(size * 2) / 2;
    const font = themeFont(r, cs) || themeFont(r, !cs);
    if (font) usedFonts.add(font);
    if (font && font !== settings.font) st.font = font;
    const b = !!(cs ? (r.bCs ?? r.b) : r.b), i = !!(cs ? (r.iCs ?? r.i) : r.i);
    if (b !== d.b) st.b = b;
    if (i !== d.i) st.i = i;
    if (r.u) st.u = true;
    if (r.s) st.s = true;
    const color = r.color && r.color !== '#000000' ? r.color : null;
    if (color && color !== d.color) st.color = color;
    else if (!color && d.color && r.color === '#000000') st.color = '#000000';
    const bg = r.hl || r.shd;
    if (bg && bg !== '#FFFFFF') st.bg = bg;
    if (r.vert === 'superscript') st.sup = true; else if (r.vert === 'subscript') st.sub = true;
    return st;
  }
  const listFor = p => {
    if (!p.numId || p.numId === '0') return null;
    const lvl = Math.max(0, Math.min(8, p.ilvl || 0));
    const levels = abstracts.get(nums.get(p.numId));
    const fmt = (levels && levels[lvl] && levels[lvl].fmt) || 'decimal';
    const lid = 'n' + p.numId;
    if (fmt === 'bullet' || fmt === 'none') return { kind: 'bullet', lvl, lid };
    const known = ['decimal', 'lowerLetter', 'upperLetter', 'lowerRoman', 'upperRoman', 'arabicAlpha', 'arabicAbjad'];
    const nf = known.includes(fmt) ? fmt : 'decimal';
    const kind = nf === 'arabicAlpha' && lvl === 0 ? 'number-ar' : 'number';
    return { kind, lvl, lid, nf: nf === levelFormat(kind, lvl) ? undefined : nf };
  };

  async function paragraph(p, out, cell) {
    const direct = readPPr(kid(p, 'pPr'));
    const sc = chain(direct.pStyle || normalId);
    const resolved = [...(normalId !== direct.pStyle ? chain(normalId) : []), ...sc].reduce((a, s) => mergeP(a, s.pPr), defaultsP);
    const eff = mergeP(resolved, direct);
    const kind = kindOf(eff, sc);
    const sp = eff.spacing || {};
    const [kb, ka] = kind === 'p' ? [0, settings.spaceAfter] : KIND_SPACING[kind] || [0, settings.spaceAfter];
    const attrs = { dir: eff.bidi ? 'rtl' : 'ltr' };
    const before = sp.before != null ? num(sp.before) / 20 : 0, after = sp.after != null ? num(sp.after) / 20 : 0;
    if (Math.abs(before - kb) > 0.5) attrs.before = before;
    if (Math.abs(after - ka) > 0.5) attrs.after = after;
    if (sp.line) {
      const rule = sp.rule || 'auto';
      const lh = rule === 'auto' ? num(sp.line) / 240 : (num(sp.line) / 20) / (settings.size * 1.2);
      if (lh >= 0.8 && lh <= 4 && Math.abs(lh - settings.lineHeight) > 0.03) attrs.lh = Math.round(lh * 100) / 100;
    }
    const jc = eff.jc;
    if (jc === 'left' || jc === 'start') attrs.align = 'start';
    else if (jc === 'right' || jc === 'end') attrs.align = 'end';
    else if (jc === 'center') attrs.align = 'center';
    else if (jc === 'both' || jc === 'distribute' || jc === 'justify') attrs.align = 'justify';
    const list = listFor(eff);
    if (!list && eff.ind) {
      const left = num(eff.ind.left) / 20, right = num(eff.ind.right) / 20, first = num(eff.ind.first) / 20, hang = num(eff.ind.hanging) / 20;
      const quote = kind === 'quote';
      if (left > 0 && !(quote && Math.abs(left - QUOTE_INDENT) < 1.5)) attrs.ind = left;
      if (right > 0 && !(quote && Math.abs(right - QUOTE_INDENT) < 1.5)) attrs.indEnd = right;
      if (first - hang) attrs.first = first - hang;
    }
    if (list) attrs.list = list;
    if (eff.pageBreakBefore && !cell) out.push(pageBreak());
    const styleR = sc.reduce((a, s) => mergeR(a, s.rPr), {});
    const baseR = mergeR(mergeR(defaultsR, chain(normalId).reduce((a, s) => mergeR(a, s.rPr), {})), styleR);
    let cur = makeBlock(kind, attrs);
    const fields = [];
    const ctx = { link: null };
    const commit = () => { out.push(finishBlock(cur)); };
    const runR = r => {
      const rs = chain(attrOf(r, 'rStyle')).reduce((a, s) => mergeR(a, s.rPr), {});
      return mergeR(mergeR(baseR, rs), readRPr(kid(r, 'rPr')));
    };
    const attrOf = (r, name) => { const rp = kid(r, 'rPr'); const e = kid(rp, name); return e ? val(e) : null; };
    const emit = (text, r) => {
      if (!text) return;
      if (r.vanish) return;
      if (r.caps) text = text.toUpperCase();
      if (ctx.link && (r.color === '#0563C1' || r.color === '#0000FF')) r = { ...r, color: null, u: r.u && r.rStyle ? false : r.u }; // the link's own blue and underline are not text formatting
      const st = stateOf(r, text, kind);
      if (ctx.link) { st.href = ctx.link; }
      addText(cur, text, st);
    };
    async function walkRun(r) {
      const rr = runR(r);
      for (const c of r.children) {
        const n = c.localName;
        if (n === 'fldChar') {
          const t = attr(c, 'fldCharType');
          if (t === 'begin') fields.push({ instr: '', result: false, link: null });
          else if (t === 'separate' && fields.length) {
            const f = fields.at(-1); f.result = true;
            const m = /HYPERLINK\s+"([^"]+)"/i.exec(f.instr);
            if (m && safeHref(m[1])) { f.link = m[1]; ctx.prevLink = ctx.link; ctx.link = m[1]; }
          } else if (t === 'end' && fields.length) { const f = fields.pop(); if (f.link) ctx.link = ctx.prevLink || null; }
        } else if (n === 'instrText') { if (fields.length) fields.at(-1).instr += c.textContent; }
        else if (fields.length && !fields.at(-1).result) { /* field code, not shown */ }
        else if (n === 't') emit(c.textContent, rr);
        else if (n === 'tab') emit('\t', rr);
        else if (n === 'noBreakHyphen') emit('\u2011', rr);
        else if (n === 'br' || n === 'cr') {
          if (attr(c, 'type') === 'page' && !cell) {
            if (cur.firstChild) commit(); else if (cur.lastChild === null) { /* nothing yet */ }
            out.push(pageBreak());
            cur = makeBlock(kind, attrs);
          } else addBreak(cur);
        } else if (n === 'drawing' || n === 'pict') {
          const blip = all(c, 'blip')[0];
          const rid = blip && (blip.getAttributeNS(R, 'embed') || blip.getAttribute('r:embed'));
          if (rid) {
            const id = await picture(rid);
            if (id) {
              const ext = all(c, 'extent')[0];
              let w = ext ? num(ext.getAttribute('cx')) / 9525 : 0;
              if (w > textWidthPx) w = textWidthPx;
              const dp = all(c, 'docPr')[0];
              let hpx = ext ? num(ext.getAttribute('cy')) / 9525 : 0;
              const rawW = ext ? num(ext.getAttribute('cx')) / 9525 : 0;
              if (rawW > textWidthPx && rawW) hpx *= textWidthPx / rawW;
              const anchor = all(c, 'anchor')[0];
              let wrap = null;
              if (anchor) {
                const kinds = [...anchor.children].map(k => k.localName);
                const posH = kid(anchor, 'positionH');
                const al = posH && kid(posH, 'align') ? kid(posH, 'align').textContent.trim() : '';
                const off = posH && kid(posH, 'posOffset') ? num(kid(posH, 'posOffset').textContent) / 9525 : null;
                if (kinds.includes('wrapTopAndBottom')) wrap = 'center';
                else if (kinds.some(k => /^wrap(Square|Tight|Through)$/.test(k))) wrap = al === 'right' ? 'right' : al === 'center' ? 'center' : al === 'left' ? 'left' : (off !== null && off + w / 2 > textWidthPx / 2 ? 'right' : 'left');
                if (anchor.getAttribute('behindDoc') === '1' || kinds.includes('wrapNone') || !wrap) { wrap = null; note('floating', 'Pictures placed freely on the page, or behind the text, are placed in the line of text.', 'توضع الصور الحرة أو الموضوعة خلف النص ضمن سطر النص.'); }
              }
              addImage(cur, id, dp ? (dp.getAttribute('descr') || dp.getAttribute('title') || '') : '', w, { height: hpx, wrap });
            }
          }
        } else if (n === 'sym') {
          const ch = parseInt(attr(c, 'char'), 16);
          if (ch) emit(String.fromCodePoint(ch > 0xF000 ? ch - 0xF000 : ch), rr);
        }
      }
    }
    async function walk(node) {
      for (const c of node.children) {
        const n = c.localName;
        if (n === 'r') await walkRun(c);
        else if (n === 'hyperlink') {
          const rid = c.getAttributeNS(R, 'id') || c.getAttribute('r:id');
          const rel = rid && rels.get(rid);
          const href = rel && rel.external ? safeHref(rel.target) : '';
          const saved = ctx.link; ctx.link = href || saved;
          await walk(c); ctx.link = saved;
        } else if (n === 'ins' || n === 'smartTag' || n === 'sdt' || n === 'sdtContent' || n === 'customXml' || n === 'fldSimple') await walk(c);
        else if (n === 'oMath' || n === 'oMathPara') emit(all(c, 't').map(t => t.textContent).join(''), baseR);
        else if (n === 'AlternateContent') { const ch = kid(c, 'Choice') || kid(c, 'Fallback'); if (ch) await walk(ch); }
      }
    }
    await walk(p);
    // A paragraph that held only a page break leaves no empty line behind it.
    if (cur.firstChild || !out.length || out.at(-1).localName !== 'hr') commit();
  }

  // ---- tables ----
  const shade = tcPr => { const s = kid(tcPr, 'shd'); const f = s && attr(s, 'fill'); return f && /^[0-9a-f]{6}$/i.test(f) ? '#' + f.toUpperCase() : null; };
  async function table(t, out, nested) {
    if (nested) {
      note('nested-tables', 'Tables inside table cells are kept as plain text.', 'تُحفظ الجداول داخل الخلايا نصاً عادياً.');
      const flat = [];
      for (const tr of kids(t, 'tr')) {
        const cells = [];
        for (const tc of kids(tr, 'tc')) cells.push(all(tc, 'p').map(p => all(p, 't').map(x => x.textContent).join('')).join(' '));
        flat.push(cells.join('\t'));
      }
      for (const line of flat) { const b = makeBlock('p', { dir: settings.dir }); addText(b, line); out.push(finishBlock(b)); }
      return;
    }
    const tblPr = kid(t, 'tblPr');
    const tb = document.createElement('table');
    const rtl = !!kid(tblPr, 'bidiVisual');
    tb.setAttribute('dir', rtl ? 'rtl' : 'ltr');
    const tstyle = chain(val(kid(tblPr, 'tblStyle')));
    const direct = kid(tblPr, 'tblBorders');
    let borders = direct ? [...direct.children].some(b => !['nil', 'none'].includes(val(b))) : null;
    if (borders === null) borders = tstyle.some(s => s.borders) || false;
    if (!borders) tb.setAttribute('data-borders', 'none');
    const grid = kids(kid(t, 'tblGrid'), 'gridCol').map(g => num(attr(g, 'w')));
    const body = document.createElement('tbody');
    const origin = []; // column -> cell that started a vertical merge
    let cols = grid.length;
    for (const [ri, tr] of kids(t, 'tr').entries()) {
      const row = document.createElement('tr');
      let col = num(attr(kid(kid(tr, 'trPr'), 'gridBefore'), 'val'));
      if (ri === 0 && kid(kid(tr, 'trPr'), 'tblHeader')) tb.setAttribute('data-hdr', '1');
      for (const tc of kids(tr, 'tc')) {
        const pr = kid(tc, 'tcPr');
        const span = Math.max(1, num(val(kid(pr, 'gridSpan')), 1));
        const vm = kid(pr, 'vMerge');
        if (vm && (val(vm) || 'continue') === 'continue') {
          const o = origin[col];
          if (o) o.setAttribute('rowspan', String((parseInt(o.getAttribute('rowspan')) || 1) + 1));
          col += span;
          continue;
        }
        const td = makeCell({ col: span, bg: shade(pr) });
        const va = val(kid(pr, 'vAlign'));
        if (va === 'center') td.setAttribute('style', (td.getAttribute('style') ? td.getAttribute('style') + ';' : '') + 'vertical-align:middle');
        else if (va === 'bottom') td.setAttribute('style', (td.getAttribute('style') ? td.getAttribute('style') + ';' : '') + 'vertical-align:bottom');
        const inner = await blocks(tc, true);
        if (!inner.length) inner.push(finishBlock(makeBlock('p', { dir: rtl ? 'rtl' : 'ltr' })));
        td.append(...inner);
        if (vm) origin[col] = td;
        else for (let k = 0; k < span; k++) origin[col + k] = null;
        row.append(td);
        col += span;
      }
      cols = Math.max(cols, col);
      if (row.children.length) body.append(row);
    }
    if (!body.children.length) return;
    const cg = document.createElement('colgroup');
    const total = grid.reduce((a, b) => a + b, 0);
    for (let i = 0; i < cols; i++) {
      const c = document.createElement('col');
      const pct = grid.length === cols && total > 0 ? grid[i] / total * 100 : 100 / cols;
      c.setAttribute('style', 'width:' + Math.round(pct * 100) / 100 + '%');
      cg.append(c);
    }
    tb.append(cg, body);
    out.push(tb);
  }
  async function blocks(container, cell = false) {
    const out = [];
    for (const c of container.children) {
      const n = c.localName;
      if (n === 'p') await paragraph(c, out, cell);
      else if (n === 'tbl') await table(c, out, cell);
      else if (n === 'sdt') { const content = kid(c, 'sdtContent'); if (content) out.push(...await blocks(content, cell)); }
      else if (n === 'ins' || n === 'customXml') out.push(...await blocks(c, cell));
    }
    return out;
  }
  const result = await blocks(body);
  if (!result.length) result.push(finishBlock(makeBlock('p', { dir: settings.dir })));
  // a Word file starts and ends with whatever the author left; keep it, but never leave the page without a final paragraph
  if (result.at(-1).localName === 'table') result.push(finishBlock(makeBlock('p', { dir: settings.dir })));
  const missing = [...usedFonts].filter(f => !['Arial', 'Times New Roman', 'Courier New', 'Georgia', 'Cambria', 'Amiri', 'Cairo', 'Tajawal', 'Almarai', 'Lato', 'PT Serif', 'Lateef', 'Scheherazade New', 'Noto Naskh Arabic', 'Reem Kufi', 'Aref Ruqaa', 'Caveat', 'Dancing Script', 'IBM Plex Sans Arabic'].includes(f));
  if (missing.length) {
    const shown = missing.slice(0, 6).join('، ');
    note('fonts', 'Fonts not included with Midad are shown with a similar one, so line breaks can differ from Word: ' + missing.slice(0, 6).join(', ') + (missing.length > 6 ? '…' : ''), 'الخطوط غير المرفقة بمداد تُعرض بخط مشابه، فقد تختلف فواصل الأسطر عن Word: ' + shown + (missing.length > 6 ? '…' : ''));
  }
  return { blocks: result, settings, notes };
}
