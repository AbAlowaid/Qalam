// PowerPoint (.pptx) -> one editable page per slide, at the slide's own size.
// Shapes, pictures, tables and text are placed where the slide puts them. Placeholders
// take their position and text size from the slide layout and master.

import {
  NS, parseXml, kids, kid, path, descendants, at, num, readZipText, readRels, Assets, placePara,
  shapeRect, pictureObj, hex,
} from './core.js';
import { makePath } from '../objects.js';
import { detectDir } from '../fonts.js';

const EMU = 12700;
const px = v => num(v) / EMU;
const A = NS.a;

const parseSafe = t => { try { return t ? parseXml(t) : null; } catch { return null; } };

function themeColors(theme) {
  const map = { tx1: '#000000', bg1: '#FFFFFF', tx2: '#44546A', bg2: '#E7E6E6', dk1: '#000000', lt1: '#FFFFFF', accent1: '#4472C4', accent2: '#ED7D31', accent3: '#A5A5A5', accent4: '#FFC000', accent5: '#5B9BD5', accent6: '#70AD47', hlink: '#0563C1' };
  const cs = theme && descendants(theme, 'clrScheme')[0];
  if (cs) {
    for (const c of cs.children) {
      const inner = c.firstElementChild;
      const v = inner && (inner.getAttribute('val') || inner.getAttribute('lastClr'));
      const h = hex(v);
      if (h) map[c.localName] = h;
    }
    map.tx1 = map.dk1; map.bg1 = map.lt1; map.tx2 = map.dk2 || map.tx2; map.bg2 = map.lt2 || map.bg2;
  }
  return map;
}

function shade(hexColor, el) {
  // lumMod / lumOff / tint / shade on a base color: close enough for slides
  let [r, g, b] = [1, 3, 5].map(i => parseInt(hexColor.slice(i, i + 2), 16));
  const get = n => { const e = kid(el, n); return e ? num(e.getAttribute('val')) / 100000 : null; };
  const lm = get('lumMod'), lo = get('lumOff'), tint = get('tint'), sh = get('shade');
  if (lm !== null || lo !== null) {
    const hsl = rgbToHsl(r, g, b);
    hsl[2] = Math.min(1, Math.max(0, hsl[2] * (lm ?? 1) + (lo ?? 0)));
    [r, g, b] = hslToRgb(...hsl);
  }
  if (tint !== null) { r = 255 - (255 - r) * tint; g = 255 - (255 - g) * tint; b = 255 - (255 - b) * tint; }
  if (sh !== null) { r *= sh; g *= sh; b *= sh; }
  return '#' + [r, g, b].map(v => Math.round(Math.max(0, Math.min(255, v))).toString(16).padStart(2, '0')).join('').toUpperCase();
}
function rgbToHsl(r, g, b) {
  r /= 255; g /= 255; b /= 255;
  const mx = Math.max(r, g, b), mn = Math.min(r, g, b);
  let h = 0, s = 0; const l = (mx + mn) / 2;
  if (mx !== mn) {
    const d = mx - mn;
    s = l > 0.5 ? d / (2 - mx - mn) : d / (mx + mn);
    h = mx === r ? (g - b) / d + (g < b ? 6 : 0) : mx === g ? (b - r) / d + 2 : (r - g) / d + 4;
    h /= 6;
  }
  return [h, s, l];
}
function hslToRgb(h, s, l) {
  if (s === 0) return [l * 255, l * 255, l * 255];
  const q = l < 0.5 ? l * (1 + s) : l + s - l * s, p = 2 * l - q;
  const f = t => { if (t < 0) t += 1; if (t > 1) t -= 1; return t < 1 / 6 ? p + (q - p) * 6 * t : t < 1 / 2 ? q : t < 2 / 3 ? p + (q - p) * (2 / 3 - t) * 6 : p; };
  return [f(h + 1 / 3) * 255, f(h) * 255, f(h - 1 / 3) * 255];
}

// The color named by a fill element (solidFill, or the first stop of a gradient).
function colorOf(el, theme) {
  if (!el) return null;
  let c = el.localName === 'solidFill' ? el.firstElementChild : null;
  if (el.localName === 'gradFill') { const gs = descendants(el, 'gs')[0]; c = gs ? gs.firstElementChild : null; }
  if (!c) return null;
  if (c.localName === 'srgbClr') return shade(hex(c.getAttribute('val')) || '#000000', c);
  if (c.localName === 'schemeClr') return shade(theme[c.getAttribute('val')] || theme.tx1, c);
  if (c.localName === 'sysClr') return hex(c.getAttribute('lastClr')) || '#000000';
  return null;
}
const fillOf = (spPr, theme) => {
  if (!spPr) return undefined;
  if (kid(spPr, 'noFill')) return null;
  const f = kid(spPr, 'solidFill') || kid(spPr, 'gradFill');
  return f ? colorOf(f, theme) : undefined;
};

class Deck {
  constructor(zip) { this.zip = zip; this.assets = new Assets(); this.cache = new Map(); }
  async part(p) {
    if (!this.cache.has(p)) this.cache.set(p, { root: parseSafe(await readZipText(this.zip, p)), rels: await readRels(this.zip, p), path: p });
    return this.cache.get(p);
  }
}

// Default text sizes from the master (title, body, other), in points.
function masterSizes(master) {
  const out = { title: 44, body: 28, other: 18 };
  if (!master) return out;
  const ts = descendants(master, 'txStyles')[0];
  const read = (name, key) => {
    const l1 = path(kid(ts, name), 'lvl1pPr', 'defRPr');
    const sz = l1 && l1.getAttribute('sz');
    if (sz) out[key] = num(sz) / 100;
  };
  read('titleStyle', 'title'); read('bodyStyle', 'body'); read('otherStyle', 'other');
  return out;
}

// Position of a placeholder in the layout or master (matching by idx, else by type).
function findPlaceholder(rootEl, ph) {
  if (!rootEl || !ph) return null;
  const idx = ph.getAttribute('idx'), type = ph.getAttribute('type');
  for (const sp of descendants(rootEl, 'sp')) {
    const p2 = descendants(sp, 'ph')[0];
    if (!p2) continue;
    const i2 = p2.getAttribute('idx'), t2 = p2.getAttribute('type');
    if ((idx && i2 === idx) || (!idx && type && t2 === type) || (type && t2 === type && !idx)) {
      const xf = descendants(sp, 'xfrm')[0];
      if (xf) return { xf, sp };
    }
  }
  // title and body fall back to the master's own title/body shapes
  for (const sp of descendants(rootEl, 'sp')) {
    const p2 = descendants(sp, 'ph')[0];
    if (p2 && (p2.getAttribute('type') || 'body') === (type || 'body')) { const xf = descendants(sp, 'xfrm')[0]; if (xf) return { xf, sp }; }
  }
  return null;
}

function readXfrm(xf) {
  if (!xf) return null;
  const off = kid(xf, 'off'), ext = kid(xf, 'ext');
  if (!off || !ext) return null;
  return { x: px(off.getAttribute('x')), y: px(off.getAttribute('y')), w: px(ext.getAttribute('cx')), h: px(ext.getAttribute('cy')), rot: num(xf.getAttribute('rot')) / 60000, flipH: xf.getAttribute('flipH') === '1', flipV: xf.getAttribute('flipV') === '1' };
}

// Maps a rectangle through the chain of group transforms.
function mapRect(r, groups) {
  let { x, y, w, h } = r;
  for (const g of groups) {
    const sx = g.chW ? g.w / g.chW : 1, sy = g.chH ? g.h / g.chH : 1;
    x = g.x + (x - g.chX) * sx; y = g.y + (y - g.chY) * sy; w *= sx; h *= sy;
  }
  return { ...r, x, y, w, h };
}

async function paragraphsOf(txBody, ctx) {
  const out = [];
  const body = kid(txBody, 'bodyPr');
  const fit = body && kid(body, 'normAutofit');
  const fontScale = fit && fit.getAttribute('fontScale') ? num(fit.getAttribute('fontScale')) / 100000 : 1;
  for (const p of kids(txBody, 'p')) {
    const pPr = kid(p, 'pPr');
    const runs = [];
    for (const c of p.children) {
      if (c.localName === 'r' || c.localName === 'fld') runs.push({ rPr: kid(c, 'rPr'), text: (kid(c, 't') || {}).textContent || '' });
      else if (c.localName === 'br') runs.push({ rPr: kid(c, 'rPr'), text: '\n' });
    }
    const endRPr = kid(p, 'endParaRPr');
    let best = null, bn = -1;
    for (const r of runs) { const n = r.text.replace(/\s/g, '').length; if (n > bn) { bn = n; best = r; } }
    const text = runs.map(r => r.text).join('');
    const rPr = (best && best.rPr) || endRPr;
    const get = n => (rPr ? rPr.getAttribute(n) : null);
    const lvl = pPr ? num(pPr.getAttribute('lvl')) : 0;
    const rtl = pPr && pPr.getAttribute('rtl') === '1';
    const algn = pPr && pPr.getAttribute('algn');
    const marL = pPr && pPr.getAttribute('marL') ? px(pPr.getAttribute('marL')) : null;
    const indent = pPr && pPr.getAttribute('indent') ? px(pPr.getAttribute('indent')) : null;
    const buChar = pPr && kid(pPr, 'buChar'), buNum = pPr && kid(pPr, 'buAutoNum'), buNone = pPr && kid(pPr, 'buNone');
    const lnSpc = pPr && path(pPr, 'lnSpc', 'spcPct');
    const spcBef = pPr && path(pPr, 'spcBef', 'spcPts'), spcAft = pPr && path(pPr, 'spcAft', 'spcPts');
    const lat = rPr && kid(rPr, 'latin'), cs = rPr && kid(rPr, 'cs');
    const fill = rPr && kid(rPr, 'solidFill');
    out.push({
      text, rtl, algn, lvl, marL, indent, buChar: buChar ? buChar.getAttribute('char') : null, buNum: !!buNum, buNone: !!buNone,
      size: get('sz') ? num(get('sz')) / 100 * fontScale : null,
      bold: get('b') === '1', italic: get('i') === '1', underline: get('u') && get('u') !== 'none',
      color: fill ? colorOf(fill, ctx.theme) : null,
      fontName: (rtl || /[؀-ۿ]/.test(text) ? (cs && cs.getAttribute('typeface')) : null) || (lat && lat.getAttribute('typeface')) || '',
      lineMul: lnSpc ? num(lnSpc.getAttribute('val')) / 100000 : null,
      before: spcBef ? num(spcBef.getAttribute('val')) / 100 : 0, after: spcAft ? num(spcAft.getAttribute('val')) / 100 : 0,
    });
  }
  return out;
}

async function placeText(txBody, box, ctx, defaults, objs) {
  const paras = await paragraphsOf(txBody, ctx);
  if (!paras.length) return;
  const body = kid(txBody, 'bodyPr');
  const lI = body && body.getAttribute('lIns') !== null ? px(body.getAttribute('lIns')) : 7.2;
  const rI = body && body.getAttribute('rIns') !== null ? px(body.getAttribute('rIns')) : 7.2;
  const tI = body && body.getAttribute('tIns') !== null ? px(body.getAttribute('tIns')) : 3.6;
  const bI = body && body.getAttribute('bIns') !== null ? px(body.getAttribute('bIns')) : 3.6;
  const anchor = (body && body.getAttribute('anchor')) || defaults.anchor || 't';
  const innerW = Math.max(10, box.w - lI - rI);
  const placed = [];
  let y = 0;
  for (const p of paras) {
    const dir = p.rtl ? 'rtl' : (defaults.rtl ? 'rtl' : detectDir(p.text, 'ltr'));
    const size = p.size || defaults.size;
    const bulleted = !p.buNone && (p.buChar || p.buNum || defaults.bullet) && p.text.trim();
    const hang = bulleted ? Math.max(12, p.indent !== null ? Math.abs(p.indent) : 18) : 0;
    const lvlIndent = p.marL !== null ? p.marL : (bulleted ? hang + p.lvl * 18 : 0);
    let align = p.algn === 'ctr' ? 'center' : p.algn === 'r' ? 'right' : p.algn === 'l' ? 'left' : p.algn === 'just' ? (dir === 'rtl' ? 'right' : 'left') : (dir === 'rtl' ? 'right' : 'left');
    if (dir === 'rtl' && p.algn === 'l' && !p.rtl) align = 'left';
    const para = {
      text: p.text, fontName: p.fontName || defaults.font, size, bold: p.bold || defaults.bold, italic: p.italic, underline: p.underline,
      color: p.color || defaults.color || '#000000', align, dir, lineMul: p.lineMul ? Math.max(0.8, p.lineMul * 1.2) : (/[؀-ۿ]/.test(p.text) ? 1.38 : 1.2),
      before: p.before, after: p.after, indL: dir === 'rtl' ? 0 : lvlIndent, indR: dir === 'rtl' ? lvlIndent : 0,
      bullet: bulleted ? { text: p.buNum ? '1.' : (p.buChar && p.buChar.codePointAt(0) < 0xF000 && /[•◦▪–—-]/.test(p.buChar) ? p.buChar : '•'), at: hang } : null,
    };
    const r = await placePara(para, box.x + lI, y, innerW);
    placed.push(...r.objs);
    y = r.bottom;
  }
  const total = y;
  const room = box.h - tI - bI;
  const dy = anchor === 'ctr' ? (room - total) / 2 : anchor === 'b' ? room - total : 0;
  for (const o of placed) { o.y += box.y + tI + Math.max(dy, anchor === 't' ? 0 : -1e9); }
  objs.push(...placed);
}

async function readShapes(treeEl, ctx, groups, objs, slide) {
  for (const el of treeEl.children) {
    const n = el.localName;
    if (n === 'grpSp') {
      const xf = kid(kid(el, 'grpSpPr'), 'xfrm');
      const off = kid(xf, 'off'), ext = kid(xf, 'ext'), co = kid(xf, 'chOff'), ce = kid(xf, 'chExt');
      const g = { x: px(off && off.getAttribute('x')), y: px(off && off.getAttribute('y')), w: px(ext && ext.getAttribute('cx')), h: px(ext && ext.getAttribute('cy')), chX: px(co && co.getAttribute('x')), chY: px(co && co.getAttribute('y')), chW: px(ce && ce.getAttribute('cx')), chH: px(ce && ce.getAttribute('cy')) };
      await readShapes(el, ctx, [g, ...groups], objs, slide);
    } else if (n === 'sp' || n === 'cxnSp') await readShape(el, ctx, groups, objs, slide);
    else if (n === 'pic') await readPic(el, ctx, groups, objs, slide);
    else if (n === 'graphicFrame') await readFrame(el, ctx, groups, objs, slide);
  }
}

function lineOf(spPr, theme, style) {
  const ln = spPr && kid(spPr, 'ln');
  if (ln) {
    if (kid(ln, 'noFill')) return null;
    const c = colorOf(kid(ln, 'solidFill'), theme);
    if (c) return { color: c, width: Math.max(0.5, px(ln.getAttribute('w') || 12700)) };
  }
  if (!ln || !kid(ln, 'noFill')) {
    const lr = style && kid(style, 'lnRef');
    if (lr && num(lr.getAttribute('idx')) > 0) { const c = colorOf({ localName: 'solidFill', firstElementChild: lr.firstElementChild }, theme); if (c) return { color: c, width: 1 }; }
  }
  return undefined;
}

async function readShape(el, ctx, groups, objs, slide) {
  const spPr = kid(el, 'spPr');
  const style = kid(el, 'style');
  const ph = descendants(el, 'ph')[0] || null;
  let xf = readXfrm(kid(spPr, 'xfrm'));
  let phSp = null;
  if (!xf && ph) {
    phSp = findPlaceholder(slide.layoutRoot, ph) || findPlaceholder(slide.masterRoot, ph);
    xf = phSp ? readXfrm(phSp.xf) : null;
    if (xf && phSp && !kid(spPr, 'xfrm') && slide.layoutRoot && !findPlaceholder(slide.layoutRoot, ph)) { /* master fallback used */ }
  }
  if (!xf) return;
  const r = mapRect(xf, groups);
  const geom = kid(spPr, 'prstGeom'), prst = geom ? geom.getAttribute('prst') : 'rect';
  let fill = fillOf(spPr, ctx.theme);
  if (fill === undefined) { const fr = style && kid(style, 'fillRef'); fill = fr && num(fr.getAttribute('idx')) > 0 ? colorOf({ localName: 'solidFill', firstElementChild: fr.firstElementChild }, ctx.theme) : null; }
  const line = lineOf(spPr, ctx.theme, style);
  if (el.localName === 'cxnSp' || prst === 'line' || prst === 'straightConnector1') {
    const stroke = (line && line.color) || '#000000';
    const x1 = r.flipH ? r.w : 0, x2 = r.flipH ? 0 : r.w, y1 = r.flipV ? r.h : 0, y2 = r.flipV ? 0 : r.h;
    objs.push(makePath({ kind: 'line', x: r.x, y: r.y, w: r.w, h: r.h, pts: [[x1, y1], [x2, y2]], stroke, width: (line && line.width) || 1 }));
    return;
  }
  const isText = !!kid(el, 'txBody') && !ph && !fill && !line;
  if (!isText && (fill || (line && line.color))) {
    const kind = prst === 'ellipse' ? 'ellipse' : 'rect';
    const o = shapeRect(r.x, r.y, r.w, r.h, { fill, stroke: line ? line.color : null, width: line ? line.width : 0, kind });
    o.rot = r.rot || 0;
    objs.push(o);
  }
  const tx = kid(el, 'txBody');
  if (tx && tx.textContent.trim()) {
    const type = ph ? (ph.getAttribute('type') || 'body') : null;
    const sizes = ctx.sizes;
    const defaults = {
      size: type === 'title' || type === 'ctrTitle' ? sizes.title : type === 'subTitle' ? Math.min(sizes.body, 24) : ph && type !== 'sldNum' && type !== 'dt' && type !== 'ftr' ? sizes.body : sizes.other,
      bullet: ph && (type === 'body' || (!ph.getAttribute('type') && ph.getAttribute('idx'))) && type !== 'subTitle',
      anchor: type === 'title' || type === 'ctrTitle' ? 'ctr' : undefined,
      color: ctx.textColor,
      bold: false, font: '',
    };
    // layout placeholders may carry their own default size
    if (phSp) {
      const lv = descendants(phSp.sp, 'lvl1pPr')[0];
      const d = lv && kid(lv, 'defRPr');
      if (d && d.getAttribute('sz')) defaults.size = num(d.getAttribute('sz')) / 100;
      const bp = descendants(phSp.sp, 'bodyPr')[0];
      if (bp && bp.getAttribute('anchor')) defaults.anchor = bp.getAttribute('anchor');
      if (d) { const f = kid(d, 'solidFill'); if (f) defaults.color = colorOf(f, ctx.theme) || defaults.color; }
    }
    // text on a dark fill reads best in white when the author did not choose a color
    if (fill && !defaults.color) { const [rr, gg, bb] = [1, 3, 5].map(i => parseInt(fill.slice(i, i + 2), 16)); if (rr * 0.3 + gg * 0.59 + bb * 0.11 < 110) defaults.color = '#FFFFFF'; }
    const rot = r.rot;
    const before = objs.length;
    await placeText(tx, r, ctx, defaults, objs);
    if (rot) for (const o of objs.slice(before)) o.rot = rot;
  }
}

async function readPic(el, ctx, groups, objs, slide) {
  const blip = descendants(el, 'blip')[0];
  const rid = blip && (blip.getAttributeNS(NS.r, 'embed') || blip.getAttribute('r:embed'));
  const rel = rid && slide.rels.get(rid);
  const xf = readXfrm(descendants(el, 'xfrm')[0]);
  if (!rel || !xf) return;
  const r = mapRect(xf, groups);
  const sr = descendants(el, 'srcRect')[0];
  const crop = sr ? { l: num(sr.getAttribute('l')) / 100000, t: num(sr.getAttribute('t')) / 100000, r: num(sr.getAttribute('r')) / 100000, b: num(sr.getAttribute('b')) / 100000 } : null;
  const id = await ctx.assets.add(ctx.zip, rel.target, { crop: crop && (crop.l || crop.t || crop.r || crop.b) ? crop : null });
  if (!id) return;
  const o = pictureObj(id, r.x, r.y, r.w, r.h);
  o.rot = r.rot || 0;
  objs.push(o);
}

async function readFrame(el, ctx, groups, objs, slide) {
  const xf = readXfrm(kid(el, 'xfrm'));
  const tbl = descendants(el, 'tbl')[0];
  if (!xf || !tbl) return;
  const r = mapRect(xf, groups);
  const cols = kids(kid(tbl, 'tblGrid'), 'gridCol').map(g => px(g.getAttribute('w')));
  const scale = cols.reduce((a, b) => a + b, 0) ? r.w / cols.reduce((a, b) => a + b, 0) : 1;
  let y = r.y;
  const rtl = (kid(kid(tbl, 'tblPr'), 'tableStyleId') || {}).textContent && false;
  const bidi = kid(tbl, 'tblPr') && kid(tbl, 'tblPr').getAttribute('rtl') === '1';
  const colX = i => { const w = cols.slice(0, i).reduce((a, b) => a + b, 0) * scale; return bidi ? r.x + r.w - w - cols[i] * scale : r.x + w; };
  let rowIdx = 0;
  for (const tr of kids(tbl, 'tr')) {
    const rowH = px(tr.getAttribute('h'));
    let col = 0, used = rowH;
    const cellObjs = [];
    for (const tc of kids(tr, 'tc')) {
      const span = num(tc.getAttribute('gridSpan'), 1);
      if (tc.getAttribute('hMerge') === '1' || tc.getAttribute('vMerge') === '1') { col += 1; continue; }
      const w = cols.slice(col, col + span).reduce((a, b) => a + b, 0) * scale;
      const x = bidi ? colX(col + span - 1) : colX(col);
      const tcPr = kid(tc, 'tcPr');
      const fill = fillOf(tcPr, ctx.theme);
      const header = rowIdx === 0 && !fill;
      cellObjs.push(shapeRect(x, y, w, rowH, { fill: fill || null, stroke: '#9AA0A6', width: 0.5 }));
      const tx = kid(tc, 'txBody');
      if (tx) {
        const tmp = [];
        await placeText(tx, { x, y, w, h: rowH }, ctx, { size: 14, color: '#000000', bullet: false }, tmp);
        for (const o of tmp) used = Math.max(used, o.y + o.h - y + 3);
        cellObjs.push(...tmp);
      }
      col += span;
    }
    objs.push(...cellObjs);
    y += Math.max(rowH, used);
    rowIdx++;
  }
}

async function slideBackground(rootEl, theme) {
  const bg = descendants(rootEl, 'bg')[0];
  const pr = bg && kid(bg, 'bgPr');
  if (pr) { const f = fillOf(pr, theme); if (f) return { color: f }; const bl = kid(pr, 'blipFill'); if (bl) return { blip: descendants(bl, 'blip')[0] }; }
  const ref = bg && kid(bg, 'bgRef');
  if (ref && ref.firstElementChild) return { color: colorOf({ localName: 'solidFill', firstElementChild: ref.firstElementChild }, theme) };
  return null;
}

export async function convertPptx(zip, { onProgress } = {}) {
  const deck = new Deck(zip);
  const pres = await deck.part('ppt/presentation.xml');
  if (!pres.root) throw new Error('not a PowerPoint file');
  const sz = descendants(pres.root, 'sldSz')[0];
  const pw = sz ? px(sz.getAttribute('cx')) : 720, ph = sz ? px(sz.getAttribute('cy')) : 405;
  const ids = descendants(pres.root, 'sldId').map(s => s.getAttributeNS(NS.r, 'id') || s.getAttribute('r:id'));
  const themeRel = [...pres.rels.values()].find(r => /theme/.test(r.type));
  const theme = themeColors(themeRel ? (await deck.part(themeRel.target)).root : null);
  const ctx = { zip, assets: deck.assets, theme, sizes: { title: 44, body: 28, other: 18 }, textColor: null };
  const pages = [];
  let n = 0;
  for (const id of ids) {
    const rel = pres.rels.get(id);
    if (!rel) continue;
    const slidePart = await deck.part(rel.target);
    if (!slidePart.root) continue;
    const layoutRel = [...slidePart.rels.values()].find(r => /slideLayout$/.test(r.type));
    const layout = layoutRel ? await deck.part(layoutRel.target) : null;
    const masterRel = layout && [...layout.rels.values()].find(r => /slideMaster$/.test(r.type));
    const master = masterRel ? await deck.part(masterRel.target) : null;
    ctx.sizes = masterSizes(master && master.root);
    const slide = { rels: slidePart.rels, layoutRoot: layout && layout.root, masterRoot: master && master.root };
    const objs = [];
    const bg = (await slideBackground(slidePart.root, theme)) || (layout && layout.root && await slideBackground(layout.root, theme)) || (master && master.root && await slideBackground(master.root, theme));
    if (bg && bg.color) objs.push(shapeRect(0, 0, pw, ph, { fill: bg.color }));
    else if (bg && bg.blip) {
      const owner = slidePart.root && descendants(slidePart.root, 'bg')[0] ? slidePart : (layout && descendants(layout.root, 'bg')[0] ? layout : master);
      const rid = bg.blip.getAttributeNS(NS.r, 'embed') || bg.blip.getAttribute('r:embed');
      const rr = owner && owner.rels.get(rid);
      const aid = rr && await deck.assets.add(zip, rr.target);
      if (aid) objs.push(pictureObj(aid, 0, 0, pw, ph));
    }
    // dark backgrounds get light default text
    ctx.textColor = null;
    if (bg && bg.color) { const [r, g, b] = [1, 3, 5].map(i => parseInt(bg.color.slice(i, i + 2), 16)); if (r * 0.3 + g * 0.59 + b * 0.11 < 110) ctx.textColor = '#FFFFFF'; }
    // master / layout decorations (non-placeholder shapes) sit behind the slide's own shapes
    for (const holder of [master, layout]) {
      const tree = holder && holder.root && descendants(holder.root, 'spTree')[0];
      if (!tree) continue;
      const deco = [];
      for (const el of tree.children) {
        if (el.localName === 'sp' && descendants(el, 'ph').length) continue;
        if (el.localName === 'nvGrpSpPr' || el.localName === 'grpSpPr') continue;
        deco.push(el);
      }
      const holderSlide = { rels: holder.rels, layoutRoot: null, masterRoot: null };
      const wrap = { children: deco };
      await readShapes(wrap, ctx, [], objs, holderSlide);
    }
    const tree = descendants(slidePart.root, 'spTree')[0];
    if (tree) await readShapes(tree, ctx, [], objs, slide);
    pages.push({ w: pw, h: ph, objs });
    if (++n % 5 === 0) { onProgress && onProgress(n / ids.length); await new Promise(r => setTimeout(r)); }
  }
  if (!pages.length) throw new Error('empty deck');
  return { pages, assets: ctx.assets.list, warnings: {} };
}
