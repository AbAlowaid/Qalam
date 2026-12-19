// Midad document -> Word (.docx). Arabic and mixed-direction text is written the way Word writes it:
// bidi paragraphs, rtl runs, complex-script font and size properties, and bidiVisual tables.
import { blockKind, inlineState, splitScripts, firstStrong, normColor, parseStyle, toPt, pageBox, STYLE_SCALE, STYLE_COLOR, paragraphFormat, levelFormat, roundTo, safeHref } from './model.js';
import { cleanFont } from './fonts.js';
import { hasHf, cleanHf } from './headerfooter.js';

const W = 'http://schemas.openxmlformats.org/wordprocessingml/2006/main';
const R = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships';
const NSDECL = `xmlns:w="${W}" xmlns:r="${R}" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"`;
// eslint-disable-next-line no-control-regex
const BAD_XML = /[\u0000-\u0008\u000B\u000C\u000E-\u001F\uFFFE\uFFFF]/g;
export const esc = s => String(s).replace(BAD_XML, '').replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
const tw = pt => Math.round(pt * 20);
const hex = c => (normColor(c) || '#000000').slice(1);
const STYLE_ID = { h1: 'Heading1', h2: 'Heading2', h3: 'Heading3', title: 'Title', subtitle: 'Subtitle', quote: 'Quote' };

// Pictures Word cannot show (WebP in older versions) are written as PNG.
async function toWordImage(entry) {
  let { blob, type } = entry;
  if (type === 'image/webp') {
    const bmp = await createImageBitmap(blob);
    const c = document.createElement('canvas'); c.width = bmp.width; c.height = bmp.height; c.getContext('2d').drawImage(bmp, 0, 0);
    blob = await new Promise(r => c.toBlob(r, 'image/png')); type = 'image/png';
  }
  let w = entry.w, h = entry.h;
  if (!(w > 0 && h > 0)) { const bmp = await createImageBitmap(blob); w = bmp.width; h = bmp.height; }
  return { bytes: new Uint8Array(await blob.arrayBuffer()), type, w, h };
}

export async function writeDocx(root, settings, images, JSZip, info = {}) {
  const box = pageBox(settings);
  const [mt, mr, mb, ml] = settings.margins;
  const textWidth = box.w - mr - ml;
  const base = settings.size;
  const rels = []; // { id, type, target, external }
  const media = new Map(); // image id -> { name, rid, ... }
  const lists = new Map(); // lid -> { kind, levels: Map(lvl -> fmt) }
  let relN = 0, docPrN = 0;
  const addRel = (type, target, external = false) => { const id = 'rId' + (++relN); rels.push({ id, type, target, external }); return id; };

  // ---- pictures ----
  const used = new Set();
  root.querySelectorAll('img[data-id]').forEach(i => used.add(i.getAttribute('data-id')));
  for (const id of used) {
    const entry = images.get(id);
    if (!entry) continue;
    const img = await toWordImage(entry);
    const ext = img.type === 'image/jpeg' ? 'jpeg' : img.type === 'image/gif' ? 'gif' : 'png';
    const name = `image${media.size + 1}.${ext}`;
    media.set(id, { ...img, name, rid: addRel(R + '/image', 'media/' + name) });
  }

  // ---- runs ----
  const dirOf = el => {
    const holder = el.closest('[dir]');
    const d = holder ? holder.getAttribute('dir') : settings.dir;
    if (d === 'rtl' || d === 'ltr') return d;
    return firstStrong(el.textContent) || settings.dir;
  };
  function rPr(st, rtl, extra = '') {
    let x = '';
    if (st.href) x += '<w:rStyle w:val="Hyperlink"/>';
    if (st.font) { const f = esc(cleanFont(st.font)); x += `<w:rFonts w:ascii="${f}" w:hAnsi="${f}" w:cs="${f}"/>`; }
    if (st.b !== undefined) x += st.b ? '<w:b/><w:bCs/>' : '<w:b w:val="0"/><w:bCs w:val="0"/>';
    if (st.i !== undefined) x += st.i ? '<w:i/><w:iCs/>' : '<w:i w:val="0"/><w:iCs w:val="0"/>';
    if (st.s) x += '<w:strike/>';
    if (st.color) x += `<w:color w:val="${hex(st.color)}"/>`;
    if (st.size) { const h = Math.round(st.size * 2); x += `<w:sz w:val="${h}"/><w:szCs w:val="${h}"/>`; }
    if (st.u && !st.href) x += '<w:u w:val="single"/>';
    if (st.bg) x += `<w:shd w:val="clear" w:color="auto" w:fill="${hex(st.bg)}"/>`;
    if (st.sup) x += '<w:vertAlign w:val="superscript"/>'; else if (st.sub) x += '<w:vertAlign w:val="subscript"/>';
    if (rtl) x += '<w:rtl/>';
    x += extra;
    return x ? `<w:rPr>${x}</w:rPr>` : '';
  }
  let hfMode = false;
  const fieldRuns = (instr, st) => { const pr = rPr(st, false); return `<w:r>${pr}<w:fldChar w:fldCharType="begin"/></w:r><w:r>${pr}<w:instrText xml:space="preserve"> ${instr} </w:instrText></w:r><w:r>${pr}<w:fldChar w:fldCharType="separate"/></w:r><w:r>${pr}<w:t>1</w:t></w:r><w:r>${pr}<w:fldChar w:fldCharType="end"/></w:r>`; };
  const textRun = (text, st, rtl) => {
    const parts = text.split('\t');
    let inner = '';
    parts.forEach((p, i) => { if (i) inner += '<w:tab/>'; if (p) inner += `<w:t xml:space="preserve">${esc(p)}</w:t>`; });
    return inner ? `<w:r>${rPr(st, rtl)}${inner}</w:r>` : '';
  };
  function drawing(img, widthPx) {
    const m = media.get(img.getAttribute('data-id'));
    if (!m) return '';
    const wPx = widthPx || m.w;
    const hAttr = parseFloat(img.getAttribute('height'));
    const hPx = hAttr > 0 ? hAttr : wPx * (m.h / m.w);
    const cx = Math.round(wPx * 9525), cy = Math.round(hPx * 9525);
    const id = ++docPrN, alt = esc(img.getAttribute('alt') || '');
    const wrap = img.getAttribute('data-wrap');
    const graphic = `<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="${id}" name="${esc(m.name)}" descr="${alt}"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="${m.rid}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="${cx}" cy="${cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic>`;
    const common = `<wp:extent cx="${cx}" cy="${cy}"/><wp:effectExtent l="0" t="0" r="0" b="0"/>`;
    const props = `<wp:docPr id="${id}" name="Picture ${id}" descr="${alt}"/><wp:cNvGraphicFramePr><a:graphicFrameLocks noChangeAspect="1"/></wp:cNvGraphicFramePr>`;
    if (wrap === 'left' || wrap === 'right' || wrap === 'center') {
      const dist = Math.round(12 * 9525);
      const wrapEl = wrap === 'center' ? '<wp:wrapTopAndBottom/>' : '<wp:wrapSquare wrapText="bothSides"/>';
      return `<w:r><w:drawing><wp:anchor distT="${Math.round(4 * 9525)}" distB="${Math.round(8 * 9525)}" distL="${wrap === 'right' ? dist : 0}" distR="${wrap === 'left' ? dist : 0}" simplePos="0" relativeHeight="${251658240 + id}" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="0"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="column"><wp:align>${wrap}</wp:align></wp:positionH><wp:positionV relativeFrom="paragraph"><wp:posOffset>0</wp:posOffset></wp:positionV>${common}${wrapEl}${props}${graphic}</wp:anchor></w:drawing></w:r>`;
    }
    return `<w:r><w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0">${common.replace('<wp:effectExtent l="0" t="0" r="0" b="0"/>', '')}${props}${graphic}</wp:inline></w:drawing></w:r>`;
  }
  // The runs of one paragraph, grouped into hyperlinks.
  function runsOf(block, blockRtl) {
    const items = [];
    const walk = (node, st) => {
      for (const n of node.childNodes) {
        if (n.nodeType === 3) {
          const text = n.nodeValue.replace(/\u200B/g, '');
          if (text) items.push({ t: 'text', text, st });
        } else if (n.nodeType === 1) {
          if (n.localName === 'br') items.push({ t: 'br', st });
          else if (n.localName === 'img') items.push({ t: 'img', el: n, st });
          else walk(n, inlineState(n, st));
        }
      }
    };
    walk(block, {});
    let out = '', i = 0;
    const one = it => {
      if (it.t === 'br') return '<w:r><w:br/></w:r>';
      if (it.t === 'img') return drawing(it.el, parseFloat(it.el.getAttribute('width')) || 0);
      let x = '';
      if (hfMode) { // the page number and count become Word fields
        const st = it.st.size ? it.st : { ...it.st, size: settings.hfSize || 10 };
        for (const part of it.text.split(/(\{pages?\})/)) {
          if (part === '{page}' || part === '{pages}') x += fieldRuns(part === '{page}' ? 'PAGE' : 'NUMPAGES', st);
          else for (const seg of splitScripts(part, blockRtl)) x += textRun(seg.text, st, seg.rtl);
        }
        return x;
      }
      for (const seg of splitScripts(it.text, blockRtl)) x += textRun(seg.text, it.st, seg.rtl);
      return x;
    };
    while (i < items.length) {
      const href = items[i].st.href;
      if (href && safeHref(href)) {
        let x = '';
        while (i < items.length && items[i].st.href === href) x += one(items[i++]);
        if (href.startsWith('#')) out += `<w:hyperlink w:anchor="${esc(href.slice(1))}">${x}</w:hyperlink>`;
        else out += `<w:hyperlink r:id="${addRel(R + '/hyperlink', href, true)}">${x}</w:hyperlink>`;
      } else out += one(items[i++]);
    }
    return out;
  }

  // ---- paragraphs ----
  function pPr(block, kind, rtl) {
    const css = parseStyle(block.getAttribute('style'));
    let x = '';
    if (STYLE_ID[kind]) x += `<w:pStyle w:val="${STYLE_ID[kind]}"/>`;
    const list = block.getAttribute('data-list');
    if (list) {
      const lid = block.getAttribute('data-lid') || 'L0', lvl = +block.getAttribute('data-lvl') || 0;
      let rec = lists.get(lid);
      if (!rec) lists.set(lid, rec = { kind: list, levels: new Map(), n: lists.size + 1 });
      rec.levels.set(lvl, list === 'bullet' ? 'bullet' : paragraphFormat(block));
      if (!STYLE_ID[kind]) x += '<w:pStyle w:val="ListParagraph"/>';
      x += `<w:numPr><w:ilvl w:val="${lvl}"/><w:numId w:val="${rec.n}"/></w:numPr>`;
    }
    if (rtl) x += '<w:bidi/>';
    const before = toPt(css['margin-top']), after = toPt(css['margin-bottom']);
    const lh = parseFloat(css['line-height']);
    if (before !== null || after !== null || lh > 0) {
      x += `<w:spacing${before !== null ? ` w:before="${tw(before)}"` : ''}${after !== null ? ` w:after="${tw(after)}"` : ''}${lh > 0 ? ` w:line="${Math.round(lh * 240)}" w:lineRule="auto"` : ''}/>`;
    }
    if (!list) {
      const ind = toPt(css['margin-inline-start']), indEnd = toPt(css['margin-inline-end']), first = toPt(css['text-indent']);
      if (ind || indEnd || first) x += `<w:ind${ind ? ` w:left="${tw(ind)}"` : ''}${indEnd ? ` w:right="${tw(indEnd)}"` : ''}${first > 0 ? ` w:firstLine="${tw(first)}"` : first < 0 ? ` w:hanging="${tw(-first)}"` : ''}/>`;
    }
    // Word's left and right in a bidi paragraph mean the leading and trailing edge.
    const ta = css['text-align'];
    let jc = '';
    if (ta === 'center') jc = 'center';
    else if (ta === 'justify') jc = 'both';
    else if (ta === 'start') jc = 'left';
    else if (ta === 'end') jc = 'right';
    else if (ta === 'left') jc = rtl ? 'right' : 'left';
    else if (ta === 'right') jc = rtl ? 'left' : 'right';
    if (jc) x += `<w:jc w:val="${jc}"/>`;
    return x ? `<w:pPr>${x}</w:pPr>` : '';
  }
  function paragraph(block) {
    const kind = blockKind(block);
    const rtl = dirOf(block) === 'rtl';
    return `<w:p>${pPr(block, kind, rtl)}${runsOf(block, rtl)}</w:p>`;
  }

  // ---- tables ----
  function table(t) {
    const rows = [...t.rows].filter(r => !r.classList.contains('pgsp')); // page-break spacers are screen-only
    const rtl = dirOf(t) === 'rtl';
    // grid with merged cells resolved
    const occ = []; // occ[r][c] = { cell, kind: 'origin'|'down'|'across' }
    let cols = 0;
    rows.forEach((tr, r) => {
      occ[r] = occ[r] || [];
      let c = 0;
      for (const td of tr.cells) {
        while (occ[r][c]) c++;
        const cs = Math.max(1, parseInt(td.getAttribute('colspan')) || 1), rs = Math.max(1, parseInt(td.getAttribute('rowspan')) || 1);
        for (let dr = 0; dr < rs && r + dr < rows.length; dr++) {
          occ[r + dr] = occ[r + dr] || [];
          for (let dc = 0; dc < cs; dc++) occ[r + dr][c + dc] = { td, origin: dr === 0 && dc === 0, down: dr > 0, cs, first: dc === 0 };
        }
        c += cs;
      }
      cols = Math.max(cols, c);
    });
    const colEls = [...t.querySelectorAll(':scope > colgroup > col')];
    let pct = colEls.map(c => parseFloat(parseStyle(c.getAttribute('style')).width) || 0);
    if (pct.length !== cols || pct.some(p => !(p > 0))) pct = Array(cols).fill(100 / cols);
    const sum = pct.reduce((a, b) => a + b, 0);
    const grid = pct.map(p => Math.round(textWidth * 20 * p / sum));
    const none = t.getAttribute('data-borders') === 'none';
    let x = `<w:tbl><w:tblPr>${none ? '' : '<w:tblStyle w:val="TableGrid"/>'}${rtl ? '<w:bidiVisual/>' : ''}<w:tblW w:w="${grid.reduce((a, b) => a + b, 0)}" w:type="dxa"/><w:tblLayout w:type="fixed"/><w:tblLook w:val="04A0" w:firstRow="1" w:lastRow="0" w:firstColumn="0" w:lastColumn="0" w:noHBand="0" w:noVBand="1"/></w:tblPr>`;
    x += '<w:tblGrid>' + grid.map(g => `<w:gridCol w:w="${g}"/>`).join('') + '</w:tblGrid>';
    rows.forEach((tr, r) => {
      x += `<w:tr>${r === 0 && t.getAttribute('data-hdr') ? '<w:trPr><w:tblHeader/></w:trPr>' : ''}`;
      for (let c = 0; c < cols;) {
        const o = occ[r][c];
        if (!o) { x += `<w:tc><w:tcPr><w:tcW w:w="${grid[c]}" w:type="dxa"/></w:tcPr><w:p/></w:tc>`; c++; continue; }
        const span = o.cs;
        const width = grid.slice(c, c + span).reduce((a, b) => a + b, 0);
        const css = parseStyle(o.td.getAttribute('style'));
        const rs = Math.max(1, parseInt(o.td.getAttribute('rowspan')) || 1);
        let pr = `<w:tcW w:w="${width}" w:type="dxa"/>`;
        if (span > 1) pr += `<w:gridSpan w:val="${span}"/>`;
        if (o.down) pr += '<w:vMerge/>'; else if (rs > 1) pr += '<w:vMerge w:val="restart"/>';
        const bg = normColor(css['background-color']); if (bg) pr += `<w:shd w:val="clear" w:color="auto" w:fill="${bg.slice(1)}"/>`;
        const va = css['vertical-align']; if (va === 'middle') pr += '<w:vAlign w:val="center"/>'; else if (va === 'bottom') pr += '<w:vAlign w:val="bottom"/>';
        x += `<w:tc><w:tcPr>${pr}</w:tcPr>`;
        x += o.down ? '<w:p/>' : (blocks(o.td) || '<w:p/>');
        x += '</w:tc>';
        c += span;
      }
      x += '</w:tr>';
    });
    return x + '</w:tbl>';
  }
  function blocks(container) {
    let x = '', afterTable = false;
    for (const b of container.children) {
      const t = b.localName;
      if (t === 'table') { if (afterTable) x += '<w:p/>'; x += table(b); afterTable = true; continue; }
      if (t === 'hr') x += '<w:p><w:r><w:br w:type="page"/></w:r></w:p>';
      else if (t === 'p' || t === 'h1' || t === 'h2' || t === 'h3') x += paragraph(b);
      afterTable = false;
    }
    // Word wants a paragraph after a table that ends a cell or the body.
    return afterTable ? x + '<w:p/>' : x;
  }
  const body = blocks(root);

  // ---- header and footer ----
  // Each is a few paragraphs; the page number and count are Word fields. A different first page is a second pair of parts.
  const hfParas = html => {
    const tpl = globalThis.document.createElement('template'); // `document` below is the Word part
    tpl.innerHTML = cleanHf(html);
    hfMode = true;
    let x = '';
    for (const p of tpl.content.children) x += paragraph(p);
    hfMode = false;
    return x || '<w:p/>';
  };
  const hdrs = [], ftrs = [];
  const parts = [];
  const addPart = (kind, type, html, name) => {
    if (!hasHf(html)) return null;
    const rid = addRel(R + '/' + kind, name);
    parts.push({ name, xml: `<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:${kind === 'header' ? 'hdr' : 'ftr'} ${NSDECL}>${hfParas(html)}</w:${kind === 'header' ? 'hdr' : 'ftr'}>`, kind });
    return `<w:${kind}Reference w:type="${type}" r:id="${rid}"/>`;
  };
  const refs = [addPart('header', 'default', settings.header, 'header1.xml'), addPart('footer', 'default', settings.footer, 'footer1.xml')];
  if (settings.hfFirst) refs.push(addPart('header', 'first', settings.headerFirst, 'header2.xml'), addPart('footer', 'first', settings.footerFirst, 'footer2.xml'));
  void hdrs; void ftrs;
  const rtlDoc = settings.dir === 'rtl';

  const sect = `<w:sectPr>${refs.filter(Boolean).join('')}<w:pgSz w:w="${tw(box.w)}" w:h="${tw(box.h)}"${settings.page.landscape ? ' w:orient="landscape"' : ''}/><w:pgMar w:top="${tw(mt)}" w:right="${tw(mr)}" w:bottom="${tw(mb)}" w:left="${tw(ml)}" w:header="720" w:footer="720" w:gutter="0"/><w:cols w:space="708"/>${settings.hfFirst ? '<w:titlePg/>' : ''}${rtlDoc ? '<w:bidi/>' : ''}</w:sectPr>`;
  const document = `<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document ${NSDECL}><w:body>${body}${sect}</w:body></w:document>`;

  // ---- numbering ----
  let numbering = null;
  if (lists.size) {
    let abs = '', nums = '';
    for (const [, rec] of lists) {
      const id = rec.n;
      let lv = '';
      for (let l = 0; l < 9; l++) {
        const fmt = rec.levels.get(l) || (rec.kind === 'bullet' ? 'bullet' : levelFormat(rec.kind, l));
        const left = 720 * (l + 1);
        if (fmt === 'bullet') {
          lv += `<w:lvl w:ilvl="${l}"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="${['•', '◦', '▪'][l % 3]}"/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="${left}" w:hanging="360"/></w:pPr><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial" w:cs="Arial" w:hint="default"/></w:rPr></w:lvl>`;
        } else {
          lv += `<w:lvl w:ilvl="${l}"><w:start w:val="1"/><w:numFmt w:val="${fmt}"/><w:lvlText w:val="%${l + 1}."/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="${left}" w:hanging="360"/></w:pPr></w:lvl>`;
        }
      }
      abs += `<w:abstractNum w:abstractNumId="${id}"><w:multiLevelType w:val="hybridMultilevel"/>${lv}</w:abstractNum>`;
      nums += `<w:num w:numId="${id}"><w:abstractNumId w:val="${id}"/></w:num>`;
    }
    numbering = `<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:numbering ${NSDECL}>${abs}${nums}</w:numbering>`;
    addRel(R + '/numbering', 'numbering.xml');
  }

  // ---- styles ----
  const lh = settings.lineHeight, after = tw(settings.spaceAfter);
  const sz = pt => Math.round(pt * 2);
  const hStyle = (id, name, scale, extra = '', rExtra = '') => `<w:style w:type="paragraph" w:styleId="${id}"><w:name w:val="${name}"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr>${extra}</w:pPr><w:rPr>${rExtra}<w:sz w:val="${sz(base * scale)}"/><w:szCs w:val="${sz(base * scale)}"/></w:rPr></w:style>`;
  const f = esc(cleanFont(settings.font) || 'Arial');
  const styles = `<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles ${NSDECL}>
<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="${f}" w:hAnsi="${f}" w:eastAsia="${f}" w:cs="${f}"/><w:sz w:val="${sz(base)}"/><w:szCs w:val="${sz(base)}"/><w:lang w:val="en-US" w:eastAsia="en-US" w:bidi="ar-SA"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="${after}" w:line="${Math.round(lh * 240)}" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults>
<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/></w:style>
<w:style w:type="character" w:default="1" w:styleId="DefaultParagraphFont"><w:name w:val="Default Paragraph Font"/><w:uiPriority w:val="1"/><w:semiHidden/></w:style>
<w:style w:type="table" w:default="1" w:styleId="TableNormal"><w:name w:val="Normal Table"/><w:uiPriority w:val="99"/><w:semiHidden/><w:tblPr><w:tblInd w:w="0" w:type="dxa"/><w:tblCellMar><w:top w:w="0" w:type="dxa"/><w:left w:w="108" w:type="dxa"/><w:bottom w:w="0" w:type="dxa"/><w:right w:w="108" w:type="dxa"/></w:tblCellMar></w:tblPr></w:style>
<w:style w:type="table" w:styleId="TableGrid"><w:name w:val="Table Grid"/><w:basedOn w:val="TableNormal"/><w:uiPriority w:val="39"/><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr><w:tblPr><w:tblBorders><w:top w:val="single" w:sz="4" w:space="0" w:color="auto"/><w:left w:val="single" w:sz="4" w:space="0" w:color="auto"/><w:bottom w:val="single" w:sz="4" w:space="0" w:color="auto"/><w:right w:val="single" w:sz="4" w:space="0" w:color="auto"/><w:insideH w:val="single" w:sz="4" w:space="0" w:color="auto"/><w:insideV w:val="single" w:sz="4" w:space="0" w:color="auto"/></w:tblBorders></w:tblPr></w:style>
${hStyle('Heading1', 'heading 1', STYLE_SCALE.h1, '<w:keepNext/><w:spacing w:before="320" w:after="120"/><w:outlineLvl w:val="0"/>', '<w:b/><w:bCs/>')}
${hStyle('Heading2', 'heading 2', STYLE_SCALE.h2, '<w:keepNext/><w:spacing w:before="280" w:after="100"/><w:outlineLvl w:val="1"/>', '<w:b/><w:bCs/>')}
${hStyle('Heading3', 'heading 3', STYLE_SCALE.h3, '<w:keepNext/><w:spacing w:before="240" w:after="80"/><w:outlineLvl w:val="2"/>', '<w:b/><w:bCs/>')}
${hStyle('Title', 'Title', STYLE_SCALE.title, '<w:spacing w:before="0" w:after="200"/>', '<w:b/><w:bCs/>')}
${hStyle('Subtitle', 'Subtitle', STYLE_SCALE.subtitle, '<w:spacing w:after="200"/>', `<w:color w:val="${STYLE_COLOR.subtitle.slice(1)}"/>`)}
<w:style w:type="paragraph" w:styleId="Quote"><w:name w:val="Quote"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:pBdr><w:left w:val="single" w:sz="18" w:space="12" w:color="BFBFBF"/></w:pBdr><w:ind w:left="567" w:right="567"/></w:pPr><w:rPr><w:i/><w:iCs/><w:color w:val="${STYLE_COLOR.quote.slice(1)}"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="ListParagraph"><w:name w:val="List Paragraph"/><w:basedOn w:val="Normal"/><w:uiPriority w:val="34"/><w:qFormat/><w:pPr><w:contextualSpacing/></w:pPr></w:style>
<w:style w:type="character" w:styleId="Hyperlink"><w:name w:val="Hyperlink"/><w:basedOn w:val="DefaultParagraphFont"/><w:uiPriority w:val="99"/><w:unhideWhenUsed/><w:rPr><w:color w:val="0563C1"/><w:u w:val="single"/></w:rPr></w:style>
</w:styles>`;
  addRel(R + '/styles', 'styles.xml');
  addRel(R + '/settings', 'settings.xml');
  const settingsXml = `<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:settings ${NSDECL}><w:zoom w:percent="100"/><w:defaultTabStop w:val="720"/><w:characterSpacingControl w:val="doNotCompress"/><w:compat><w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="15"/></w:compat><w:themeFontLang w:val="${settings.lang === 'ar' ? 'ar-SA' : 'en-US'}" w:bidi="ar-SA"/></w:settings>`;

  // ---- package ----
  const zip = new JSZip();
  const types = [...new Set([...media.values()].map(m => m.name.split('.').pop()))].map(e => `<Default Extension="${e}" ContentType="image/${e}"/>`).join('');
  zip.file('[Content_Types].xml', `<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/>${types}<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/><Override PartName="/word/settings.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml"/>${numbering ? '<Override PartName="/word/numbering.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml"/>' : ''}${parts.map(p => `<Override PartName="/word/${p.name}" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.${p.kind}+xml"/>`).join('')}<Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/><Override PartName="/docProps/app.xml" ContentType="application/vnd.openxmlformats-officedocument.extended-properties+xml"/></Types>`);
  zip.file('_rels/.rels', `<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="${R}/officeDocument" Target="word/document.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/><Relationship Id="rId3" Type="${R}/extended-properties" Target="docProps/app.xml"/></Relationships>`);
  zip.file('word/_rels/document.xml.rels', `<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">${rels.map(r => `<Relationship Id="${r.id}" Type="${r.type}" Target="${esc(r.target)}"${r.external ? ' TargetMode="External"' : ''}/>`).join('')}</Relationships>`);
  zip.file('word/document.xml', document);
  zip.file('word/styles.xml', styles);
  zip.file('word/settings.xml', settingsXml);
  if (numbering) zip.file('word/numbering.xml', numbering);
  for (const p of parts) zip.file('word/' + p.name, p.xml);
  for (const m of media.values()) zip.file('word/media/' + m.name, m.bytes);
  const now = new Date().toISOString().replace(/\.\d+Z$/, 'Z');
  zip.file('docProps/core.xml', `<?xml version="1.0" encoding="UTF-8" standalone="yes"?><cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:dcterms="http://purl.org/dc/terms/" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"><dc:title>${esc(info.title || '')}</dc:title><dcterms:created xsi:type="dcterms:W3CDTF">${now}</dcterms:created><dcterms:modified xsi:type="dcterms:W3CDTF">${now}</dcterms:modified></cp:coreProperties>`);
  zip.file('docProps/app.xml', '<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties"><Application>Midad</Application></Properties>');
  return zip.generateAsync({ type: 'uint8array', compression: 'DEFLATE' });
}
void roundTo;
