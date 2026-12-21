// Writing a .pptx. One master, three layouts (title, title and content, blank) and an explicit position, size, colour and font on
// everything, so the slides look the same wherever they open. The deck's own text direction is written as paragraph direction.
import * as M from './model.js';
import { writeChartParts } from './chart.js';

const NS_A = 'http://schemas.openxmlformats.org/drawingml/2006/main';
const NS_R = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships';
const NS_P = 'http://schemas.openxmlformats.org/presentationml/2006/main';
const REL = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships/';
const XML = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n';
export const PPTX = 'application/vnd.openxmlformats-officedocument.presentationml.presentation';

// Characters XML 1.0 cannot hold are dropped; the rest are escaped.
const clean = s => String(s == null ? '' : s).replace(/[\u0000-\u0008\u000B\u000C\u000E-\u001F\uFFFE\uFFFF]/g, '');
const E = s => clean(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
const emu = pt => Math.round(pt * M.EMU);
const hex = (c, deck) => (M.resolveColor(c, deck.colors) || '#000000').slice(1).toUpperCase();
const ARABIC = /[\u0600-\u06FF\u0750-\u077F\u08A0-\u08FF\uFB50-\uFDFF\uFE70-\uFEFF]/;
const SAFE_URL = /^(https?:|mailto:|tel:)/i;
const famOf = (f, deck) => (!f || f === '@body' ? deck.body : f === '@head' ? deck.head : f);
const GUID = n => '{' + [8, 4, 4, 4, 12].map((len, i) => (n * 7919 + i * 104729 + 0xA1B2C3D4).toString(16).toUpperCase().padStart(len, '0').slice(-len)).join('-') + '}';

// ---- text --------------------------------------------------------------------------------------------------------------------------
function solid(c, deck, alpha) {
  const a = alpha != null && alpha < 1 ? `<a:alpha val="${Math.round(alpha * 100000)}"/>` : '';
  return `<a:solidFill><a:srgbClr val="${hex(c, deck)}">${a}</a:srgbClr></a:solidFill>`;
}
function shapeFill(o, deck) {
  if (o.gradient) {
    const stops = o.gradient.stops.map(s => {
      const alpha = s.a * (o.op ?? 1);
      return `<a:gs pos="${Math.round(s.p * 100000)}"><a:srgbClr val="${hex(s.c, deck)}">${alpha < 1 ? `<a:alpha val="${Math.round(alpha * 100000)}"/>` : ''}</a:srgbClr></a:gs>`;
    }).join('');
    return `<a:gradFill rotWithShape="1"><a:gsLst>${stops}</a:gsLst><a:lin ang="${Math.round(o.gradient.angle * 60000)}" scaled="0"/></a:gradFill>`;
  }
  return o.fill ? solid(o.fill, deck, (o.op ?? 1) * (o.fa ?? 1)) : '<a:noFill/>';
}
function rPr(r, tx, deck, rels, tag = 'a:rPr') {
  const text = r ? r.t : '';
  const sz = Math.round((r && r.z ? r.z : tx.z) * 100);
  const b = r && r.b != null ? r.b : tx.b, i = r && r.i != null ? r.i : tx.i;
  const col = (r && r.c) || tx.c, fam = famOf((r && r.f) || tx.f, deck);
  const lang = ARABIC.test(text) ? 'ar-SA' : 'en-US';
  let x = `<${tag} lang="${lang}" sz="${Math.min(400000, Math.max(100, sz))}" b="${b ? 1 : 0}" i="${i ? 1 : 0}"${r && r.u ? ' u="sng"' : ''}${r && r.s ? ' strike="sngStrike"' : ''} dirty="0">`;
  x += solid(col, deck);
  if (r && r.h) x += `<a:highlight><a:srgbClr val="${hex(r.h, deck)}"/></a:highlight>`;
  x += `<a:latin typeface="${E(fam)}"/><a:ea typeface="${E(fam)}"/><a:cs typeface="${E(fam)}"/>`;
  if (r && r.a && SAFE_URL.test(r.a) && rels) x += `<a:hlinkClick r:id="${rels.link(r.a)}"/>`;
  return x + `</${tag}>`;
}
function bullet(p, deck, tx) {
  if (!p.bu) return '<a:buNone/>';
  const col = `<a:buClr><a:srgbClr val="${hex(deck.colors.accent ? '@accent' : tx.c, deck)}"/></a:buClr>`;
  if (p.bu === 'dot') return col + '<a:buFont typeface="Arial"/><a:buChar char="&#8226;"/>';
  if (p.bu === 'dash') return col + '<a:buFont typeface="Arial"/><a:buChar char="&#8211;"/>';
  const type = { num: 'arabicPeriod', anum: 'arabicIndicPeriod', alpha: 'alphaLcPeriod', roman: 'romanLcPeriod' }[p.bu] || 'arabicPeriod';
  return col + `<a:buFont typeface="+mj-lt"/><a:buAutoNum type="${type}"/>`;
}
function para(p, tx, deck, rels) {
  const rtl = M.paraDir(p, deck.dir) === 'rtl';
  const al = p.al || 'start';
  const algn = al === 'center' ? 'ctr' : al === 'just' ? 'just' : (al === 'start') === rtl ? 'r' : 'l';
  const lv = Math.min(8, p.lv || 0);
  const step = 28; // points per level
  const marL = p.bu ? emu(step * (lv + 1)) : emu(step * lv), indent = p.bu ? -emu(step) : 0;
  let x = `<a:p><a:pPr marL="${marL}" indent="${indent}" algn="${algn}" rtl="${rtl ? 1 : 0}"${lv ? ` lvl="${lv}"` : ''}>`;
  if (p.ls) x += `<a:lnSpc><a:spcPct val="${Math.round(p.ls * 100000)}"/></a:lnSpc>`;
  if (p.sb) x += `<a:spcBef><a:spcPts val="${Math.round(p.sb * 100)}"/></a:spcBef>`;
  if (p.sa) x += `<a:spcAft><a:spcPts val="${Math.round(p.sa * 100)}"/></a:spcAft>`;
  x += bullet(p, deck, tx) + '</a:pPr>';
  for (const r of p.r) {
    const parts = clean(r.t).split('\n');
    parts.forEach((part, i) => {
      if (i) x += `<a:br>${rPr(r, tx, deck, null)}</a:br>`;
      if (part) x += `<a:r>${rPr(r, tx, deck, rels)}<a:t>${E(part)}</a:t></a:r>`;
    });
  }
  return x + rPr(null, tx, deck, null, 'a:endParaRPr') + '</a:p>';
}
function txBody(tx, deck, rels, { anchorOnly = false, ins } = {}) {
  const a = tx.va === 'm' ? 'ctr' : tx.va === 'b' ? 'b' : 't';
  const [l, t, r, b] = ins || tx.ins;
  let x = `<p:txBody><a:bodyPr wrap="square" lIns="${emu(l)}" tIns="${emu(t)}" rIns="${emu(r)}" bIns="${emu(b)}" rtlCol="0" anchor="${a}">${tx.fit ? '<a:normAutofit/>' : '<a:noAutofit/>'}</a:bodyPr><a:lstStyle/>`;
  const ps = tx.p.length ? tx.p : [{ r: [] }];
  void anchorOnly;
  for (const p of ps) x += para(p, tx, deck, rels);
  return x + '</p:txBody>';
}

// ---- geometry, fill and line ---------------------------------------------------------------------------------------------------
function xfrm(o, tag = 'a:xfrm') {
  const flip = (o.fx ? ' flipH="1"' : '') + (o.fy ? ' flipV="1"' : '');
  const rot = o.rot ? ` rot="${Math.round(o.rot * 60000)}"` : '';
  return `<${tag}${rot}${flip}><a:off x="${emu(o.x)}" y="${emu(o.y)}"/><a:ext cx="${emu(Math.max(0, o.w))}" cy="${emu(Math.max(0, o.h))}"/></${tag}>`;
}
function lnXml(ln, deck, o) {
  if (!ln) return '<a:ln><a:noFill/></a:ln>';
  const dash = ln.d === 'dash' ? '<a:prstDash val="dash"/>' : ln.d === 'dot' ? '<a:prstDash val="sysDot"/>' : '';
  let ends = '';
  if (o && o.k === 'line') {
    const e = k => (k === 'arrow' ? 'triangle' : k === 'dot' ? 'oval' : 'none');
    ends = `<a:headEnd type="${e(o.hd)}"/><a:tailEnd type="${e(o.tl)}"/>`;
  }
  return `<a:ln w="${emu(ln.w)}" cap="rnd">${solid(ln.c, deck, o && o.op)}${dash}<a:round/>${ends}</a:ln>`;
}
const SHADOW = '<a:effectLst><a:outerShdw blurRad="76200" dist="38100" dir="5400000" algn="t" rotWithShape="0"><a:srgbClr val="000000"><a:alpha val="35000"/></a:srgbClr></a:outerShdw></a:effectLst>';
function geom(o) {
  const def = M.SHAPES[o.shape] || M.SHAPES.rect;
  const adj = def.prst === 'roundRect' && o.adj != null ? `<a:avLst><a:gd name="adj" fmla="val ${Math.round(M.clamp(o.adj, 0, 0.5) * 100000)}"/></a:avLst>` : '<a:avLst/>';
  return `<a:prstGeom prst="${def.prst}">${adj}</a:prstGeom>`;
}

class Ctx {
  constructor() { this.n = 1; this.rels = []; this.links = new Map(); }
  id() { return ++this.n; }
  add(type, target, external) { const id = 'rId' + (this.rels.length + 1); this.rels.push({ id, type, target, external }); return id; }
  link(url) { if (!this.links.has(url)) this.links.set(url, this.add(REL + 'hyperlink', url, true)); return this.links.get(url); }
}

function nv(ctx, o, label, extra = '') {
  const id = ctx.id();
  const name = o.name || label + ' ' + (id - 1);
  return `<p:cNvPr id="${id}" name="${E(name)}"${o.alt ? ` descr="${E(o.alt)}"` : ''}${o.lock ? '' : ''}>${extra}</p:cNvPr>`;
}
function phTag(o, kind) {
  if (!o.ph) return '';
  if (kind === 1) { if (o.ph === 'title') return '<p:ph type="ctrTitle"/>'; if (o.ph === 'sub') return '<p:ph type="subTitle" idx="1"/>'; }
  if (kind === 2) { if (o.ph === 'title') return '<p:ph type="title"/>'; if (o.ph === 'body') return '<p:ph idx="1"/>'; }
  return '';
}
function textSp(o, deck, ctx, kind) {
  const ph = phTag(o, kind);
  const label = o.ph === 'title' ? 'Title' : o.k === 'shape' ? 'Shape' : 'TextBox';
  let sp = `<p:sp><p:nvSpPr>${nv(ctx, o, label)}<p:cNvSpPr${ph || o.k === 'shape' ? '' : ' txBox="1"'}>${ph ? '<a:spLocks noGrp="1"/>' : ''}</p:cNvSpPr><p:nvPr>${ph}</p:nvPr></p:nvSpPr>`;
  sp += `<p:spPr>${xfrm(o)}${o.k === 'shape' ? geom(o) : '<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>'}`;
  sp += shapeFill(o, deck);
  sp += lnXml(o.ln, deck, null).replace(/<a:ln /, '<a:ln ');
  if (o.shd) sp += SHADOW;
  sp += '</p:spPr>' + txBody(o.tx, deck, ctx);
  return sp + '</p:sp>';
}
function lineCxn(o, deck, ctx) {
  const id = ctx.id();
  return `<p:cxnSp><p:nvCxnSpPr><p:cNvPr id="${id}" name="${E(o.name || 'Line ' + (id - 1))}"${o.alt ? ` descr="${E(o.alt)}"` : ''}/><p:cNvCxnSpPr/><p:nvPr/></p:nvCxnSpPr><p:spPr>${xfrm(o)}<a:prstGeom prst="line"><a:avLst/></a:prstGeom>${lnXml(o.ln, deck, o)}${o.shd ? SHADOW : ''}</p:spPr></p:cxnSp>`;
}
function picture(o, deck, ctx, media) {
  const m = media.get(o.img); if (!m) return '';
  const rid = ctx.add(REL + 'image', '../media/' + m.name);
  const c = o.crop;
  const src = c ? `<a:srcRect l="${Math.round(c.l * 100000)}" t="${Math.round(c.t * 100000)}" r="${Math.round(c.r * 100000)}" b="${Math.round(c.b * 100000)}"/>` : '';
  const prst = o.mask === 'ellipse' ? 'ellipse' : o.mask === 'round' ? 'roundRect' : 'rect';
  const id = ctx.id();
  return `<p:pic><p:nvPicPr><p:cNvPr id="${id}" name="${E(o.name || 'Picture ' + (id - 1))}" descr="${E(o.alt || '')}"/><p:cNvPicPr><a:picLocks noChangeAspect="1"/></p:cNvPicPr><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="${rid}">${o.op != null && o.op < 1 ? `<a:alphaModFix amt="${Math.round(o.op * 100000)}"/>` : ''}</a:blip>${src}<a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr>${xfrm(o)}<a:prstGeom prst="${prst}"><a:avLst/></a:prstGeom>${o.ln ? lnXml(o.ln, deck, null) : ''}${o.shd ? SHADOW : ''}</p:spPr></p:pic>`;
}
function table(o, deck, ctx) {
  const id = ctx.id();
  const rows = o.rows.length, cols = o.rows[0].length;
  // which cells are covered by a span, and in which direction
  const cover = o.rows.map(r => r.map(() => null));
  o.rows.forEach((r, ri) => r.forEach((c, ci) => {
    if (c.merged) return;
    for (let y = 0; y < Math.min(c.rs || 1, rows - ri); y++) for (let x = 0; x < Math.min(c.cs || 1, cols - ci); x++) if (x || y) cover[ri + y][ci + x] = { h: x > 0, v: y > 0 };
  }));
  let x = `<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="${id}" name="${E(o.name || 'Table ' + (id - 1))}"${o.alt ? ` descr="${E(o.alt)}"` : ''}/><p:cNvGraphicFramePr><a:graphicFrameLocks noGrp="1"/></p:cNvGraphicFramePr><p:nvPr/></p:nvGraphicFramePr>`;
  x += xfrm(o, 'p:xfrm') + `<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/table"><a:tbl><a:tblPr${o.hdr ? ' firstRow="1"' : ''}${o.band ? ' bandRow="1"' : ''}/><a:tblGrid>`;
  for (const w of o.cw) x += `<a:gridCol w="${emu(w)}"/>`;
  x += '</a:tblGrid>';
  const line = '@line';
  const border = tag => `<a:${tag} w="9525" cap="flat" cmpd="sng" algn="ctr">${solid(line, deck)}<a:prstDash val="solid"/></a:${tag}>`;
  o.rows.forEach((r, ri) => {
    x += `<a:tr h="${emu(o.rh[ri])}">`;
    r.forEach((c, ci) => {
      const cv = cover[ri][ci];
      const tx = M.tableCellStyle(o, c, ri);
      const ps = c.p.map(p => (c.al && !p.al ? { ...p, al: c.al } : p));
      const attrs = (c.cs > 1 ? ` gridSpan="${c.cs}"` : '') + (c.rs > 1 ? ` rowSpan="${c.rs}"` : '') + (cv && cv.h ? ' hMerge="1"' : '') + (cv && cv.v ? ' vMerge="1"' : '');
      x += `<a:tc${attrs}><a:txBody><a:bodyPr/><a:lstStyle/>`;
      for (const p of (ps.length ? ps : [{ r: [] }])) x += para(p, tx, deck, ctx);
      x += '</a:txBody>';
      const bg = M.tableCellFill(o, c, ri);
      const anchor = c.va === 'm' ? 'ctr' : c.va === 'b' ? 'b' : 't';
      const [l, t, r, b] = c.ins || M.TABLE_INSETS;
      x += `<a:tcPr marL="${emu(l)}" marR="${emu(r)}" marT="${emu(t)}" marB="${emu(b)}" anchor="${anchor}">${border('lnL')}${border('lnR')}${border('lnT')}${border('lnB')}${bg ? solid(bg, deck) : '<a:noFill/>'}</a:tcPr></a:tc>`;
    });
    x += '</a:tr>';
  });
  return x + '</a:tbl></a:graphicData></a:graphic></p:graphicFrame>';
}

// ---- slides ------------------------------------------------------------------------------------------------------------------------
const bgXml = (slide, deck) => {
  const b = slide.bg;
  if (b && b.g) {
    return `<p:bg><p:bgPr><a:gradFill rotWithShape="1"><a:gsLst><a:gs pos="0"><a:srgbClr val="${hex(b.g[0], deck)}"/></a:gs><a:gs pos="100000"><a:srgbClr val="${hex(b.g[1], deck)}"/></a:gs></a:gsLst><a:lin ang="${Math.round(((b.g[2] - 90 + 360) % 360) * 60000)}" scaled="0"/></a:gradFill><a:effectLst/></p:bgPr></p:bg>`;
  }
  return `<p:bg><p:bgPr>${solid(b && b.c ? b.c : '@bg', deck)}<a:effectLst/></p:bgPr></p:bg>`;
};
function decoShapes(deck, ctx) {
  const [W, H] = deck.size, rtl = deck.dir === 'rtl';
  const rect = (x, y, w, h) => `<p:sp><p:nvSpPr><p:cNvPr id="${ctx.id()}" name="mb:deco"/><p:cNvSpPr/><p:nvPr userDrawn="1"/></p:nvSpPr><p:spPr><a:xfrm><a:off x="${emu(x)}" y="${emu(y)}"/><a:ext cx="${emu(w)}" cy="${emu(h)}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom>${solid('@accent', deck)}<a:ln><a:noFill/></a:ln></p:spPr><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:endParaRPr lang="en-US"/></a:p></p:txBody></p:sp>`;
  if (deck.deco === 'side') return rect(rtl ? W - 16 : 0, 0, 16, H);
  if (deck.deco === 'top') return rect(0, 0, W, 12);
  if (deck.deco === 'band') return rect(0, H - 14, W, 14);
  return '';
}
function footerShapes(deck, ctx, index) {
  const f = deck.footer;
  if (!f || (!f.num && !f.text) || (index === 0 && !f.first)) return '';
  const [W, H] = deck.size, rtl = deck.dir === 'rtl', m = Math.round(W * 0.0667);
  const tx = { z: 12, c: '@muted', f: '@body', b: false, i: false, va: 'm', ins: [0, 0, 0, 0], fit: false };
  const box = (name, x, w, inner) => `<p:sp><p:nvSpPr><p:cNvPr id="${ctx.id()}" name="${name}"/><p:cNvSpPr txBox="1"/><p:nvPr userDrawn="1"/></p:nvSpPr><p:spPr><a:xfrm><a:off x="${emu(x)}" y="${emu(H - 38)}"/><a:ext cx="${emu(w)}" cy="${emu(24)}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/></p:spPr><p:txBody><a:bodyPr wrap="square" lIns="0" tIns="0" rIns="0" bIns="0" rtlCol="0" anchor="ctr"><a:noAutofit/></a:bodyPr><a:lstStyle/>${inner}</p:txBody></p:sp>`;
  let x = '';
  if (f.text) x += box('mb:footer', rtl ? W - m - 520 : m, 520, para({ r: [{ t: f.text }], al: 'start' }, tx, deck, null));
  if (f.num) {
    const shown = rtl ? (index + 1).toLocaleString('ar-EG') : String(index + 1);
    const rp = rPr({ t: shown }, tx, deck, null);
    x += box('mb:num', rtl ? m : W - m - 120, 120, `<a:p><a:pPr algn="${rtl ? 'l' : 'r'}" rtl="${rtl ? 1 : 0}"><a:buNone/></a:pPr><a:fld id="${GUID(index + 1)}" type="slidenum">${rp}<a:t>${shown}</a:t></a:fld>${rPr(null, tx, deck, null, 'a:endParaRPr')}</a:p>`);
  }
  return x;
}
const TRANS = (t, rtl) => {
  const dir = rtl ? 'r' : 'l';
  switch (t) {
    case 'fade': return '<p:transition spd="med"><p:fade/></p:transition>';
    case 'push': return `<p:transition spd="med"><p:push dir="${dir}"/></p:transition>`;
    case 'wipe': return `<p:transition spd="med"><p:wipe dir="${dir}"/></p:transition>`;
    case 'zoom': return '<p:transition spd="med"><p:zoom dir="in"/></p:transition>';
    case 'cover': return `<p:transition spd="med"><p:cover dir="${dir}"/></p:transition>`;
    default: return '';
  }
};
function layoutKind(slide) {
  const has = ph => slide.objs.some(o => o.ph === ph && o.tx);
  if (has('title') && has('sub') && slide.layout === 'title') return 1;
  if (has('title') || has('body')) return 2;
  return 3;
}
function chartFrame(o, ctx, index) {
  const rid = ctx.add(REL + 'chart', '../charts/chart' + index + '.xml');
  return `<p:graphicFrame><p:nvGraphicFramePr>${nv(ctx, o, 'Chart')}<p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr>${xfrm(o, 'p:xfrm')}<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" r:id="${rid}"/></a:graphicData></a:graphic></p:graphicFrame>`;
}
function slideXml(slide, index, deck, media, charts) {
  const ctx = new Ctx();
  const kind = layoutKind(slide);
  ctx.add(REL + 'slideLayout', `../slideLayouts/slideLayout${kind}.xml`);
  let tree = '<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>';
  tree += decoShapes(deck, ctx);
  for (const o of slide.objs) {
    if (o.ph === 'pic' && o.k === 'shape') continue; // an empty picture frame is a hint in the editor, not content
    if (o.k === 'text' || o.k === 'shape') tree += textSp(o, deck, ctx, kind);
    else if (o.k === 'line') tree += lineCxn(o, deck, ctx);
    else if (o.k === 'image') tree += picture(o, deck, ctx, media);
    else if (o.k === 'table') tree += table(o, deck, ctx);
    else if (o.k === 'chart') tree += chartFrame(o, ctx, charts.get(o));
  }
  tree += footerShapes(deck, ctx, index);
  if (slide.notes) ctx.add(REL + 'notesSlide', `../notesSlides/notesSlide${index + 1}.xml`);
  const trans = slide.trans || deck.trans;
  const xml = `${XML}<p:sld xmlns:a="${NS_A}" xmlns:r="${NS_R}" xmlns:p="${NS_P}"${slide.hide ? ' show="0"' : ''}><p:cSld name="${E(M.deckTitle({ slides: [slide] }) || 'Slide ' + (index + 1))}">${bgXml(slide, deck)}<p:spTree>${tree}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>${TRANS(trans, deck.dir === 'rtl')}</p:sld>`;
  return { xml, rels: ctx.rels };
}
function notesXml(slide, index, deck) {
  const tx = { z: 12, c: '@ink', f: '@body', b: false, i: false, va: 't', ins: [7.2, 3.6, 7.2, 3.6], fit: false };
  const lines = slide.notes.split('\n').map(l => ({ r: l ? [{ t: l }] : [] }));
  let body = '<p:txBody><a:bodyPr/><a:lstStyle/>';
  for (const p of lines) body += para(p, tx, deck, null);
  body += '</p:txBody>';
  return `${XML}<p:notes xmlns:a="${NS_A}" xmlns:r="${NS_R}" xmlns:p="${NS_P}"><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr><p:sp><p:nvSpPr><p:cNvPr id="2" name="Slide Image Placeholder 1"/><p:cNvSpPr><a:spLocks noGrp="1" noRot="1" noChangeAspect="1"/></p:cNvSpPr><p:nvPr><p:ph type="sldImg"/></p:nvPr></p:nvSpPr><p:spPr/></p:sp><p:sp><p:nvSpPr><p:cNvPr id="3" name="Notes Placeholder 2"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph type="body" idx="1"/></p:nvPr></p:nvSpPr><p:spPr/>${body}</p:sp></p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:notes>`;
}

// ---- master, layouts, theme ----------------------------------------------------------------------------------------------------
function themeXml(deck, name) {
  const c = deck.colors, h = k => c[k].slice(1).toUpperCase();
  const mix = (a, b, k) => M.mix(a, b, k).slice(1);
  const font = f => E(f);
  const lines = '<a:lnStyleLst><a:ln w="6350" cap="flat" cmpd="sng" algn="ctr"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:prstDash val="solid"/><a:miter lim="800000"/></a:ln><a:ln w="12700" cap="flat" cmpd="sng" algn="ctr"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:prstDash val="solid"/><a:miter lim="800000"/></a:ln><a:ln w="19050" cap="flat" cmpd="sng" algn="ctr"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:prstDash val="solid"/><a:miter lim="800000"/></a:ln></a:lnStyleLst>';
  const fills = '<a:fillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:fillStyleLst>';
  const effects = '<a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst>';
  const bgs = '<a:bgFillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:bgFillStyleLst>';
  return `${XML}<a:theme xmlns:a="${NS_A}" name="${E(name)}"><a:themeElements><a:clrScheme name="Minbar"><a:dk1><a:srgbClr val="${h('ink')}"/></a:dk1><a:lt1><a:srgbClr val="${h('bg')}"/></a:lt1><a:dk2><a:srgbClr val="${h('muted')}"/></a:dk2><a:lt2><a:srgbClr val="${h('card')}"/></a:lt2><a:accent1><a:srgbClr val="${h('accent')}"/></a:accent1><a:accent2><a:srgbClr val="${h('accent2')}"/></a:accent2><a:accent3><a:srgbClr val="${h('accent3')}"/></a:accent3><a:accent4><a:srgbClr val="${mix(c.accent, c.bg, 0.4)}"/></a:accent4><a:accent5><a:srgbClr val="${mix(c.accent2, c.bg, 0.4)}"/></a:accent5><a:accent6><a:srgbClr val="${mix(c.accent3, c.bg, 0.4)}"/></a:accent6><a:hlink><a:srgbClr val="${h('accent')}"/></a:hlink><a:folHlink><a:srgbClr val="${h('muted')}"/></a:folHlink></a:clrScheme><a:fontScheme name="Minbar"><a:majorFont><a:latin typeface="${font(deck.head)}"/><a:ea typeface=""/><a:cs typeface="${font(deck.head)}"/></a:majorFont><a:minorFont><a:latin typeface="${font(deck.body)}"/><a:ea typeface=""/><a:cs typeface="${font(deck.body)}"/></a:minorFont></a:fontScheme><a:fmtScheme name="Minbar">${fills}${lines}${effects}${bgs}</a:fmtScheme></a:themeElements><a:objectDefaults/><a:extraClrSchemeLst/></a:theme>`;
}
function levels(tag, sizes, deck, bullets) {
  const rtl = deck.dir === 'rtl';
  let x = `<p:${tag}>`;
  sizes.forEach((sz, i) => {
    const bu = bullets ? `<a:buFont typeface="Arial"/><a:buChar char="&#8226;"/>` : '<a:buNone/>';
    x += `<a:lvl${i + 1}pPr marL="${bullets ? emu(28 * (i + 1)) : 0}" indent="${bullets ? -emu(28) : 0}" algn="${rtl ? 'r' : 'l'}" defTabSz="914400" rtl="${rtl ? 1 : 0}" eaLnBrk="1" latinLnBrk="0" hangingPunct="1"><a:lnSpc><a:spcPct val="100000"/></a:lnSpc><a:spcBef><a:spcPts val="${bullets ? 600 : 0}"/></a:spcBef>${bu}<a:defRPr sz="${sz * 100}" kern="1200"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="${bullets ? '+mn-lt' : '+mj-lt'}"/><a:ea typeface="+mn-ea"/><a:cs typeface="${bullets ? '+mn-cs' : '+mj-cs'}"/></a:defRPr></a:lvl${i + 1}pPr>`;
  });
  return x + `</p:${tag}>`;
}
const GRP = '<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>';
const phSp = (id, name, ph, x, y, w, h, body = '<a:p><a:endParaRPr lang="en-US"/></a:p>') => `<p:sp><p:nvSpPr><p:cNvPr id="${id}" name="${name}"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr>${ph}</p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x="${emu(x)}" y="${emu(y)}"/><a:ext cx="${emu(w)}" cy="${emu(h)}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr><p:txBody><a:bodyPr/><a:lstStyle/>${body}</p:txBody></p:sp>`;
function masterXml(deck) {
  const [W, H] = deck.size, m = Math.round(W * 0.0667), full = W - 2 * m;
  const shapes = phSp(2, 'Title Placeholder 1', '<p:ph type="title"/>', m, 36, full, Math.round(H * 0.19)) + phSp(3, 'Text Placeholder 2', '<p:ph type="body" idx="1"/>', m, 36 + Math.round(H * 0.19) + 14, full, H - 36 - Math.round(H * 0.19) - 14 - 48);
  return `${XML}<p:sldMaster xmlns:a="${NS_A}" xmlns:r="${NS_R}" xmlns:p="${NS_P}"><p:cSld><p:bg><p:bgRef idx="1001"><a:schemeClr val="bg1"/></p:bgRef></p:bg><p:spTree>${GRP}${shapes}</p:spTree></p:cSld><p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/><p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/><p:sldLayoutId id="2147483650" r:id="rId2"/><p:sldLayoutId id="2147483651" r:id="rId3"/></p:sldLayoutIdLst><p:txStyles>${levels('titleStyle', [40], deck, false)}${levels('bodyStyle', [26, 22, 20, 18, 16, 16, 16, 16, 16], deck, true)}${levels('otherStyle', [18, 16, 16, 16, 16, 16, 16, 16, 16], deck, false).replace(/<a:buNone\/>/g, '<a:buNone/>')}</p:txStyles></p:sldMaster>`;
}
function layoutXml(kind, deck) {
  const [W, H] = deck.size, m = Math.round(W * 0.0667), full = W - 2 * m;
  const names = ['', 'Title Slide', 'Title and Content', 'Blank'];
  let shapes = '';
  if (kind === 1) shapes = phSp(2, 'Title 1', '<p:ph type="ctrTitle"/>', m, Math.round(H * 0.27), full, Math.round(H * 0.24)) + phSp(3, 'Subtitle 2', '<p:ph type="subTitle" idx="1"/>', m, Math.round(H * 0.54), full, Math.round(H * 0.16));
  if (kind === 2) shapes = phSp(2, 'Title 1', '<p:ph type="title"/>', m, 36, full, Math.round(H * 0.19)) + phSp(3, 'Content Placeholder 2', '<p:ph idx="1"/>', m, 36 + Math.round(H * 0.19) + 14, full, H - 36 - Math.round(H * 0.19) - 14 - 48);
  return `${XML}<p:sldLayout xmlns:a="${NS_A}" xmlns:r="${NS_R}" xmlns:p="${NS_P}" type="${['', 'title', 'obj', 'blank'][kind]}" preserve="1"><p:cSld name="${names[kind]}"><p:spTree>${GRP}${shapes}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>`;
}
function notesMasterXml(deck) {
  void deck;
  return `${XML}<p:notesMaster xmlns:a="${NS_A}" xmlns:r="${NS_R}" xmlns:p="${NS_P}"><p:cSld><p:bg><p:bgRef idx="1001"><a:schemeClr val="bg1"/></p:bgRef></p:bg><p:spTree>${GRP}<p:sp><p:nvSpPr><p:cNvPr id="2" name="Slide Image Placeholder 1"/><p:cNvSpPr><a:spLocks noGrp="1" noRot="1" noChangeAspect="1"/></p:cNvSpPr><p:nvPr><p:ph type="sldImg" idx="2"/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x="685800" y="1143000"/><a:ext cx="5486400" cy="3086100"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/><a:ln w="12700"><a:solidFill><a:prstClr val="black"/></a:solidFill></a:ln></p:spPr></p:sp><p:sp><p:nvSpPr><p:cNvPr id="3" name="Notes Placeholder 2"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph type="body" sz="quarter" idx="3"/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x="685800" y="4400550"/><a:ext cx="5486400" cy="3600450"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:endParaRPr lang="en-US"/></a:p></p:txBody></p:sp></p:spTree></p:cSld><p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/><p:notesStyle><a:lvl1pPr marL="0" algn="l" defTabSz="914400" rtl="0" eaLnBrk="1" latinLnBrk="0" hangingPunct="1"><a:defRPr sz="1200" kern="1200"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mn-lt"/><a:ea typeface="+mn-ea"/><a:cs typeface="+mn-cs"/></a:defRPr></a:lvl1pPr></p:notesStyle></p:notesMaster>`;
}
const relsXml = rels => `${XML}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">${rels.map(r => `<Relationship Id="${r.id}" Type="${r.type}" Target="${E(r.target)}"${r.external ? ' TargetMode="External"' : ''}/>`).join('')}</Relationships>`;

// ---- pictures PowerPoint can open --------------------------------------------------------------------------------------------------
async function toPng(blob) {
  const url = URL.createObjectURL(blob);
  try {
    const img = await new Promise((res, rej) => { const i = new Image(); i.onload = () => res(i); i.onerror = () => rej(new Error('decode')); i.src = url; });
    const c = document.createElement('canvas'); c.width = img.naturalWidth || 1; c.height = img.naturalHeight || 1;
    c.getContext('2d').drawImage(img, 0, 0);
    const out = await new Promise(res => c.toBlob(res, 'image/png'));
    return out ? new Uint8Array(await out.arrayBuffer()) : null;
  } finally { URL.revokeObjectURL(url); }
}
async function collectMedia(deck, images) {
  const media = new Map(), files = [];
  let n = 0;
  for (const id of M.usedImages(deck)) {
    const e = images.get(id); if (!e) continue;
    const type = (e.blob.type || '').toLowerCase();
    let bytes, ext;
    if (type === 'image/png') { ext = 'png'; bytes = new Uint8Array(await e.blob.arrayBuffer()); }
    else if (type === 'image/jpeg') { ext = 'jpeg'; bytes = new Uint8Array(await e.blob.arrayBuffer()); }
    else if (type === 'image/gif') { ext = 'gif'; bytes = new Uint8Array(await e.blob.arrayBuffer()); }
    else { ext = 'png'; bytes = await toPng(e.blob); }
    if (!bytes) continue;
    const name = `image${++n}.${ext}`;
    media.set(id, { name, ext });
    files.push([`ppt/media/${name}`, bytes]);
  }
  return { media, files };
}

export async function writePptx(deck, images, JSZip, { title = '' } = {}) {
  deck = M.clone(deck);
  const zip = new JSZip();
  const { media, files } = await collectMedia(deck, images);
  const exts = new Set(files.map(f => f[0].split('.').pop()));
  const slides = deck.slides;
  const charts = new Map();
  for (const slide of slides) for (const o of slide.objs) if (o.k === 'chart') charts.set(o, charts.size + 1);
  const withNotes = slides.map((s, i) => (s.notes ? i : -1)).filter(i => i >= 0);

  let ct = `${XML}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/>`;
  for (const e of exts) ct += `<Default Extension="${e}" ContentType="image/${e}"/>`;
  if (charts.size) ct += '<Default Extension="xlsx" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"/>';
  const ov = (p, t) => { ct += `<Override PartName="${p}" ContentType="application/vnd.openxmlformats-officedocument.${t}+xml"/>`; };
  ov('/ppt/presentation.xml', 'presentationml.presentation.main'); ov('/ppt/slideMasters/slideMaster1.xml', 'presentationml.slideMaster');
  for (let k = 1; k <= 3; k++) ov(`/ppt/slideLayouts/slideLayout${k}.xml`, 'presentationml.slideLayout');
  ov('/ppt/theme/theme1.xml', 'theme');
  slides.forEach((_, i) => ov(`/ppt/slides/slide${i + 1}.xml`, 'presentationml.slide'));
  for (const n of charts.values()) ov(`/ppt/charts/chart${n}.xml`, 'drawingml.chart');
  ov('/ppt/presProps.xml', 'presentationml.presProps'); ov('/ppt/viewProps.xml', 'presentationml.viewProps'); ov('/ppt/tableStyles.xml', 'presentationml.tableStyles');
  if (withNotes.length) { ov('/ppt/notesMasters/notesMaster1.xml', 'presentationml.notesMaster'); ov('/ppt/theme/theme2.xml', 'theme'); for (const i of withNotes) ov(`/ppt/notesSlides/notesSlide${i + 1}.xml`, 'presentationml.notesSlide'); }
  ct += '<Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/><Override PartName="/docProps/app.xml" ContentType="application/vnd.openxmlformats-officedocument.extended-properties+xml"/></Types>';
  zip.file('[Content_Types].xml', ct);
  zip.file('_rels/.rels', relsXml([
    { id: 'rId1', type: REL + 'officeDocument', target: 'ppt/presentation.xml' },
    { id: 'rId2', type: 'http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties', target: 'docProps/core.xml' },
    { id: 'rId3', type: REL + 'extended-properties', target: 'docProps/app.xml' },
  ]));
  const now = new Date().toISOString().replace(/\.\d+Z$/, 'Z');
  zip.file('docProps/core.xml', `${XML}<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:dcterms="http://purl.org/dc/terms/" xmlns:dcmitype="http://purl.org/dc/dcmitype/" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"><dc:title>${E(title)}</dc:title><dc:creator></dc:creator><dc:language>${deck.lang === 'ar' ? 'ar-SA' : 'en-US'}</dc:language><dcterms:created xsi:type="dcterms:W3CDTF">${now}</dcterms:created><dcterms:modified xsi:type="dcterms:W3CDTF">${now}</dcterms:modified></cp:coreProperties>`);
  zip.file('docProps/app.xml', `${XML}<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties"><Application>Warraq Minbar</Application><Slides>${slides.length}</Slides><Notes>${withNotes.length}</Notes></Properties>`);

  // presentation
  const prels = [{ id: 'rId1', type: REL + 'slideMaster', target: 'slideMasters/slideMaster1.xml' }];
  slides.forEach((_, i) => prels.push({ id: 'rId' + (i + 2), type: REL + 'slide', target: `slides/slide${i + 1}.xml` }));
  let next = slides.length + 2;
  const notesRid = withNotes.length ? 'rId' + next++ : '';
  if (notesRid) prels.push({ id: notesRid, type: REL + 'notesMaster', target: 'notesMasters/notesMaster1.xml' });
  for (const [name, target] of [['presProps', 'presProps.xml'], ['viewProps', 'viewProps.xml'], ['theme', 'theme/theme1.xml'], ['tableStyles', 'tableStyles.xml']]) prels.push({ id: 'rId' + next++, type: REL + name, target });
  const [W, H] = deck.size;
  zip.file('ppt/presentation.xml', `${XML}<p:presentation xmlns:a="${NS_A}" xmlns:r="${NS_R}" xmlns:p="${NS_P}"${deck.dir === 'rtl' ? ' rtl="1"' : ''} saveSubsetFonts="1"><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst>${notesRid ? `<p:notesMasterIdLst><p:notesMasterId r:id="${notesRid}"/></p:notesMasterIdLst>` : ''}<p:sldIdLst>${slides.map((_, i) => `<p:sldId id="${256 + i}" r:id="rId${i + 2}"/>`).join('')}</p:sldIdLst><p:sldSz cx="${emu(W)}" cy="${emu(H)}"/><p:notesSz cx="6858000" cy="9144000"/><p:defaultTextStyle><a:defPPr><a:defRPr lang="en-US"/></a:defPPr><a:lvl1pPr marL="0" algn="${deck.dir === 'rtl' ? 'r' : 'l'}" defTabSz="914400" rtl="${deck.dir === 'rtl' ? 1 : 0}" eaLnBrk="1" latinLnBrk="0" hangingPunct="1"><a:defRPr sz="1800" kern="1200"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mn-lt"/><a:ea typeface="+mn-ea"/><a:cs typeface="+mn-cs"/></a:defRPr></a:lvl1pPr></p:defaultTextStyle></p:presentation>`);
  zip.file('ppt/_rels/presentation.xml.rels', relsXml(prels));
  zip.file('ppt/presProps.xml', `${XML}<p:presentationPr xmlns:a="${NS_A}" xmlns:r="${NS_R}" xmlns:p="${NS_P}"/>`);
  zip.file('ppt/viewProps.xml', `${XML}<p:viewPr xmlns:a="${NS_A}" xmlns:r="${NS_R}" xmlns:p="${NS_P}"><p:normalViewPr><p:restoredLeft sz="15620"/><p:restoredTop sz="94660"/></p:normalViewPr><p:gridSpacing cx="76200" cy="76200"/></p:viewPr>`);
  zip.file('ppt/tableStyles.xml', `${XML}<a:tblStyleLst xmlns:a="${NS_A}" def="{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}"/>`);
  zip.file('ppt/theme/theme1.xml', themeXml(deck, 'Minbar'));
  zip.file('ppt/slideMasters/slideMaster1.xml', masterXml(deck));
  zip.file('ppt/slideMasters/_rels/slideMaster1.xml.rels', relsXml([1, 2, 3].map(k => ({ id: 'rId' + k, type: REL + 'slideLayout', target: `../slideLayouts/slideLayout${k}.xml` })).concat([{ id: 'rId4', type: REL + 'theme', target: '../theme/theme1.xml' }])));
  for (let k = 1; k <= 3; k++) {
    zip.file(`ppt/slideLayouts/slideLayout${k}.xml`, layoutXml(k, deck));
    zip.file(`ppt/slideLayouts/_rels/slideLayout${k}.xml.rels`, relsXml([{ id: 'rId1', type: REL + 'slideMaster', target: '../slideMasters/slideMaster1.xml' }]));
  }
  if (withNotes.length) {
    zip.file('ppt/notesMasters/notesMaster1.xml', notesMasterXml(deck));
    zip.file('ppt/notesMasters/_rels/notesMaster1.xml.rels', relsXml([{ id: 'rId1', type: REL + 'theme', target: '../theme/theme2.xml' }]));
    zip.file('ppt/theme/theme2.xml', themeXml(deck, 'Minbar notes'));
  }
  slides.forEach((s, i) => {
    const { xml, rels } = slideXml(s, i, deck, media, charts);
    zip.file(`ppt/slides/slide${i + 1}.xml`, xml);
    zip.file(`ppt/slides/_rels/slide${i + 1}.xml.rels`, relsXml(rels));
    if (s.notes) {
      zip.file(`ppt/notesSlides/notesSlide${i + 1}.xml`, notesXml(s, i, deck));
      zip.file(`ppt/notesSlides/_rels/notesSlide${i + 1}.xml.rels`, relsXml([{ id: 'rId1', type: REL + 'notesMaster', target: '../notesMasters/notesMaster1.xml' }, { id: 'rId2', type: REL + 'slide', target: `../slides/slide${i + 1}.xml` }]));
    }
  });
  for (const [o, index] of charts) await writeChartParts(zip, JSZip, o.chart, deck, index);
  for (const [path, bytes] of files) zip.file(path, bytes);
  return zip.generateAsync({ type: 'uint8array', compression: 'DEFLATE', compressionOptions: { level: 6 }, mimeType: PPTX });
}
