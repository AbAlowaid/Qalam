// Builds the downloadable PDF from the store.
//   - copies pages in their current order (with rotation, blank pages, merged pages)
//   - removes the original text behind edited text where the content stream allows it,
//     and covers it with the sampled background color where it does not
//   - draws every object with raw PDF operators in page coordinates
// Text is painted line by line from the browser's own layout (see textlayout.js).

import * as pdfjs from '../vendor/pdf.min.mjs';
import { state as live } from './store.js';
import { familyForText } from './fonts.js';
import { FontEmbedder, shapeLine, lineOps } from './textengine.js';
import { layoutText, effectiveDir, physicalAlign } from './textlayout.js';
import { showOps, analyzePage, rewriteStream, pageContentBytes } from './pdfops.js';
import { signatureCommands, smoothSegments, arrowHead, MARK_PRIMS, markWidth, shapeInner, shapeTextObj, corners, trianglePts } from './objects.js';
import { qrRuns } from './qr.js';
import { recompressImages } from './compress.js';

const { PDFDocument, PDFName, PDFArray, degrees, PDFString } = PDFLib;

const f = n => {
  if (!isFinite(n)) return '0';
  const s = (Math.round(n * 1000) / 1000).toString();
  return s === '-0' ? '0' : s;
};

// matrices: [a b c d e f], x' = a x + c y + e
const mmul = (A, B) => [
  A[0] * B[0] + A[2] * B[1], A[1] * B[0] + A[3] * B[1],
  A[0] * B[2] + A[2] * B[3], A[1] * B[2] + A[3] * B[3],
  A[0] * B[4] + A[2] * B[5] + A[4], A[1] * B[4] + A[3] * B[5] + A[5],
];
const mtrans = (x, y) => [1, 0, 0, 1, x, y];
const mrot = deg => { const a = deg * Math.PI / 180, c = Math.cos(a), s = Math.sin(a); return [c, s, -s, c, 0, 0]; };
function minv(m) {
  const det = m[0] * m[3] - m[1] * m[2];
  return [m[3] / det, -m[1] / det, -m[2] / det, m[0] / det, (m[2] * m[5] - m[3] * m[4]) / det, (m[1] * m[4] - m[0] * m[5]) / det];
}

function rgb(hex) {
  const h = (hex || '#000000').replace('#', '');
  const v = h.length === 3 ? h.split('').map(c => c + c).join('') : h;
  const n = parseInt(v, 16);
  return [((n >> 16) & 255) / 255, ((n >> 8) & 255) / 255, (n & 255) / 255].map(f).join(' ');
}

const K = 0.5522847498;
function ellipseOps(cx, cy, rx, ry) {
  return [
    `${f(cx + rx)} ${f(cy)} m`,
    `${f(cx + rx)} ${f(cy + K * ry)} ${f(cx + K * rx)} ${f(cy + ry)} ${f(cx)} ${f(cy + ry)} c`,
    `${f(cx - K * rx)} ${f(cy + ry)} ${f(cx - rx)} ${f(cy + K * ry)} ${f(cx - rx)} ${f(cy)} c`,
    `${f(cx - rx)} ${f(cy - K * ry)} ${f(cx - K * rx)} ${f(cy - ry)} ${f(cx)} ${f(cy - ry)} c`,
    `${f(cx + K * rx)} ${f(cy - ry)} ${f(cx + rx)} ${f(cy - K * ry)} ${f(cx + rx)} ${f(cy)} c`,
    'h',
  ];
}

const inRegion = (cx, cy, regions, pad = 1.2) => regions.some(r => cx >= r.x - pad && cx <= r.x + r.w + pad && cy >= r.y - pad && cy <= r.y + r.h + pad);
const overlapArea = (b, r) => {
  const w = Math.min(b.x1, r.x + r.w) - Math.max(b.x0, r.x);
  const h = Math.min(b.y1, r.y + r.h) - Math.max(b.y0, r.y);
  return w > 0 && h > 0 ? w * h : 0;
};

// A name the user typed is used as is; otherwise the original name gets "-edited" so it never overwrites the source.
export function pdfFileName(state = live) {
  const base = (state.name || 'document').replace(/\.pdf$/i, '');
  return state.nameCustom ? `${base}.pdf` : `${base}-edited.pdf`;
}

// opts.pages: indices into state.pages to include (default all). opts.level: 'balanced' | 'strong' to shrink pictures.
export async function exportPdf(opts = {}, state = live) {
  const pages = opts.pages ? opts.pages.map(i => state.pages[i]).filter(Boolean) : state.pages;
  const out = await PDFDocument.create();
  // Native PDF print viewers can honor these presets. Printer paper size
  // and hardware margins remain controlled by the printer/print dialog.
  const printPrefs = out.catalog.getOrCreateViewerPreferences();
  printPrefs.setPrintScaling(PDFLib.PrintScaling.None);
  printPrefs.setPickTrayByPDFSize(true);
  const emb = new FontEmbedder(out);
  const warnings = { badChars: new Set(), covered: false, removed: 0 };
  const ctx = out.context;

  // 1. Load every source document once.
  const libs = new Map();
  for (const p of pages) {
    if (p.docId && !libs.has(p.docId)) libs.set(p.docId, await PDFDocument.load(state.docs.get(p.docId).bytes, { updateMetadata: false }));
  }

  // 2. Copy pages. One copyPages call per document keeps shared resources shared.
  const firstUse = new Map(); // "doc:src" -> page index in state.pages
  const need = new Map();     // docId -> unique src indices
  pages.forEach((p, i) => {
    if (!p.docId) return;
    const key = `${p.docId}:${p.src}`;
    if (!firstUse.has(key)) {
      firstUse.set(key, i);
      if (!need.has(p.docId)) need.set(p.docId, []);
      need.get(p.docId).push(p.src);
    }
  });
  const copiedByKey = new Map();
  for (const [docId, list] of need) {
    const copied = await out.copyPages(libs.get(docId), list);
    list.forEach((src, k) => copiedByKey.set(`${docId}:${src}`, copied[k]));
  }

  for (let i = 0; i < pages.length; i++) {
    const p = pages[i];
    let page;
    if (!p.docId) {
      page = out.addPage([p.w, p.h]);
    } else {
      const key = `${p.docId}:${p.src}`;
      if (firstUse.get(key) === i) page = copiedByKey.get(key);
      else page = (await out.copyPages(libs.get(p.docId), [p.src]))[0];
      out.addPage(page);
    }
    // Merged pages can have different writers. Preserve the reading order
    // hint for untouched runs even when our document metadata replaces theirs.
    if (p.fromSkia) page.node.set(PDFName.of('WarraqSkia'), PDFLib.PDFBool.True);
    if (p.rot) page.setRotation(degrees((page.getRotation().angle + p.rot) % 360));

    // A cropped page keeps its rotation and content but shows only the chosen box.
    if (p.crop) {
      let b2 = [1, 0, 0, -1, 0, p.h];
      if (p.docId) b2 = minv((await state.docs.get(p.docId).pdf.getPage(p.src + 1)).getViewport({ scale: 1 }).transform);
      const c = p.crop;
      const q = [[c.x, c.y], [c.x + c.w, c.y], [c.x, c.y + c.h], [c.x + c.w, c.y + c.h]].map(([x, y]) => [b2[0] * x + b2[2] * y + b2[4], b2[1] * x + b2[3] * y + b2[5]]);
      const x0 = Math.min(...q.map(v => v[0])), y0 = Math.min(...q.map(v => v[1]));
      const w = Math.max(...q.map(v => v[0])) - x0, h = Math.max(...q.map(v => v[1])) - y0;
      page.setMediaBox(x0, y0, w, h);
      page.setCropBox(x0, y0, w, h);
    }

    const objs = state.objects[p.id] || [];
    if (!objs.length) continue;

    // 3. Page geometry: base space (displayed, y down) -> PDF user space.
    let base2pdf = [1, 0, 0, -1, 0, p.h];
    let pdfjsPage = null;
    if (p.docId) {
      pdfjsPage = await state.docs.get(p.docId).pdf.getPage(p.src + 1);
      base2pdf = minv(pdfjsPage.getViewport({ scale: 1 }).transform);
    }

    // 4. Remove the original text behind edited text.
    const covers = [];
    const replacing = objs.filter(o => o.type === 'text' && o.replaces);
    if (replacing.length && pdfjsPage) {
      const bytes = pageContentBytes(page);
      const tokens = showOps(bytes);
      const an = await analyzePage(pdfjsPage, pdfjs, false);
      const aligned = tokens.length === an.shows.length;
      const removals = new Map();
      const perObj = new Map();
      if (aligned) {
        for (const s of an.shows) {
          if (!s.glyphCount) continue; // numeric-only TJ left by an earlier edit
          const cx = (s.bbox.x0 + s.bbox.x1) / 2, cy = (s.bbox.y0 + s.bbox.y1) / 2;
          for (const o of replacing) {
            if (!inRegion(cx, cy, o.replaces.regions)) continue;
            if (s.vertical || s.skip == null || o.replaces.scan) continue;
            // A show can span two columns. Removing the whole operator
            // would erase adjacent text outside the edited area.
            if (s.letters > 1 && !o.replaces.regions.some(r =>
              s.bbox.x0 >= r.x - s.size * 0.3 && s.bbox.x1 <= r.x + r.w + s.size * 0.3)) continue;
            removals.set(s.index, s.skip);
            perObj.set(o.id, (perObj.get(o.id) || 0) + 1);
            break;
          }
        }
      }
      const result = aligned && removals.size ? rewriteStream(bytes, removals) : null;
      if (result) {
        page.node.set(PDFName.of('Contents'), ctx.register(ctx.flateStream(result.bytes)));
        warnings.removed += result.removed.size;
      }
      for (const o of replacing) {
        let complete = !!result && (perObj.get(o.id) || 0) > 0;
        if (complete) {
          // Anything still overlapping the area that was not removed means the cover is needed.
          for (const s of an.shows) {
            if (!s.glyphCount || result.removed.has(s.index)) continue;
            const area = (s.bbox.x1 - s.bbox.x0) * (s.bbox.y1 - s.bbox.y0);
            if (area <= 0) continue;
            if (o.replaces.regions.some(r => overlapArea(s.bbox, r) / area > 0.3)) { complete = false; break; }
          }
        }
        if (!complete) {
          for (const r of o.replaces.regions) covers.push({ r, color: o.replaces.bg || '#FFFFFF' });
          warnings.covered = true;
        }
      }
    } else if (replacing.length) {
      for (const o of replacing) for (const r of o.replaces.regions) covers.push({ r, color: o.replaces.bg || '#FFFFFF' });
      warnings.covered = true;
    }

    // 5. Isolate the original content, then append ours.
    const startRef = ctx.register(ctx.flateStream(new TextEncoder().encode('q')));
    const endRef = ctx.register(ctx.flateStream(new TextEncoder().encode('Q')));
    const cur = page.node.get(PDFName.of('Contents'));
    let arr;
    if (cur instanceof PDFArray) arr = cur;
    else { arr = ctx.obj(cur ? [cur] : []); page.node.set(PDFName.of('Contents'), arr); }
    arr.insert(0, startRef);
    arr.push(endRef);

    const gsCache = new Map();
    const gsName = (opacity, blend) => {
      const key = `${opacity}|${blend || ''}`;
      if (!gsCache.has(key)) {
        const d = { Type: 'ExtGState', ca: opacity, CA: opacity };
        if (blend) d.BM = blend;
        gsCache.set(key, page.node.newExtGState('GS', ctx.register(ctx.obj(d))));
      }
      return gsCache.get(key).toString();
    };

    const ops = [];
    const withLocal = (o, body) => {
      const cx = o.x + o.w / 2, cy = o.y + o.h / 2;
      const m = mmul(base2pdf, mmul(mtrans(cx, cy), mmul(mrot(o.rot || 0), mtrans(-o.w / 2, -o.h / 2))));
      ops.push('q', `${m.map(f).join(' ')} cm`, ...body, 'Q');
    };

    for (const c of covers) {
      const m = base2pdf;
      ops.push('q', `${m.map(f).join(' ')} cm`, `${rgb(c.color)} rg`, `${f(c.r.x)} ${f(c.r.y)} ${f(c.r.w)} ${f(c.r.h)} re f`, 'Q');
    }

    for (const o of objs) {
      if (o.type === 'text') {
        const body = await textBody(o, emb, page, gsName, warnings);
        if (body.length) withLocal(o, body);
        if (o.link && o.text && o.text.trim()) addLinkAnnot(out, page, { ...o, url: o.link }, base2pdf);
      } else if (o.type === 'image') {
        const name = await imageName(out, page, o, state.assets);
        if (!name) continue;
        const body = [];
        if ((o.opacity ?? 1) < 1) body.push(`${gsName(o.opacity, null)} gs`);
        body.push(`${f(o.w)} 0 0 ${f(-o.h)} 0 ${f(o.h)} cm`, `${name} Do`);
        withLocal(o, body);
      } else if (o.type === 'signature') {
        withLocal(o, signatureBody(o, gsName));
      } else if (o.type === 'path') {
        withLocal(o, pathBody(o, gsName));
      } else if (o.type === 'shape') {
        withLocal(o, [...shapeBody(o, gsName), ...(await shapeTextBody(o, emb, page, gsName, warnings))]);
      } else if (o.type === 'qr') {
        withLocal(o, qrBody(o));
      } else if (o.type === 'link') {
        if (o.url) addLinkAnnot(out, page, o, base2pdf);
      } else if (o.type === 'markup') {
        withLocal(o, markupBody(o, gsName));
      } else if (o.type === 'mark') {
        withLocal(o, markBody(o, gsName));
      }
    }

    if (ops.length) arr.push(ctx.register(ctx.flateStream(new TextEncoder().encode(ops.join('\n')))));
  }

  await emb.finish();

  const first = [...libs.values()][0];
  try { out.setTitle(first && first.getTitle() ? first.getTitle() : (state.name || '').replace(/\.pdf$/i, '')); } catch { /* optional */ }
  out.setProducer('Warraq');
  out.setCreator('Warraq');
  if (opts.level) warnings.compressed = await recompressImages(out, opts.level);
  const bytes = await out.save({ useObjectStreams: true });
  return { bytes, warnings };
}

// A clickable area: a PDF link annotation over the object's box.
function addLinkAnnot(out, page, o, base2pdf) {
  const pts = corners(o).map(([x, y]) => [base2pdf[0] * x + base2pdf[2] * y + base2pdf[4], base2pdf[1] * x + base2pdf[3] * y + base2pdf[5]]);
  const xs = pts.map(p => p[0]), ys = pts.map(p => p[1]);
  const annot = out.context.obj({
    Type: 'Annot', Subtype: 'Link',
    Rect: [Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys)],
    Border: [0, 0, 0], F: 4,
    A: { Type: 'Action', S: 'URI', URI: PDFString.of(o.url) },
  });
  page.node.addAnnot(out.context.register(annot));
}

// ---- Per object bodies (local space, y down, origin at the object's top-left) ----

// Text typed inside a shape: laid out like a text box, centered in the shape's inner area.
async function shapeTextBody(o, emb, page, gsName, warnings) {
  if (!o.text || !o.text.trim()) return [];
  const proxy = { ...shapeTextObj(o), opacity: o.opacity ?? 1 };
  const layout = await layoutText(proxy);
  const inner = shapeInner(o);
  const body = await textBody(proxy, emb, page, gsName, warnings);
  if (!body.length) return [];
  const top = inner.y + (inner.h - layout.h) / 2;
  return ['q', `1 0 0 1 ${f(inner.x)} ${f(top)} cm`, ...body, 'Q'];
}

async function textBody(o, emb, page, gsName, warnings) {
  if (!o.text || !o.text.trim()) return [];
  const layout = await layoutText(o);
  const family = familyForText(o.family, o.text);
  const dir = effectiveDir(o);
  const align = physicalAlign(o);
  const body = [];
  if ((o.opacity ?? 1) < 1) body.push(`${gsName(o.opacity, null)} gs`);
  body.push(`${rgb(o.color)} rg`, `${rgb(o.color)} RG`);
  for (const ln of layout.lines) {
    const text = ln.text.trim();
    if (!text) continue;
    const shaped = await shapeLine(text, { family, bold: o.bold, italic: o.italic, size: o.size, dir });
    shaped.unsupported.forEach(c => warnings.badChars.add(c));
    let x;
    if (align === 'left') x = ln.x0;
    else if (align === 'right') x = ln.x1 - shaped.width;
    else x = (ln.x0 + ln.x1) / 2 - shaped.width / 2;
    const line = lineOps(shaped, emb, page, x, ln.baseline, o.size);
    // One logical string for the entire line, even when visual glyphs are
    // reordered or split across fonts. Readers can copy the intended text.
    if (line.length) {
      const actual = PDFLib.PDFHexString.fromText(text);
      body.push(`/Span << /ActualText ${actual} /WarraqDir /${dir} >> BDC`, ...line, 'EMC');
    }
    if (o.underline) {
      const th = Math.max(0.5, o.size * 0.055);
      body.push(`${f(x)} ${f(ln.baseline + o.size * 0.1)} ${f(shaped.width)} ${f(th)} re f`);
    }
  }
  return body;
}

const imageCache = new WeakMap();
async function imageName(out, page, o, assets) {
  const asset = assets.get(o.asset);
  if (!asset) return null;
  if (!imageCache.has(out)) imageCache.set(out, new Map());
  const cache = imageCache.get(out);
  let img = cache.get(o.asset);
  if (!img) {
    img = asset.mime === 'image/jpeg' ? await out.embedJpg(asset.bytes) : await out.embedPng(asset.bytes);
    cache.set(o.asset, img);
  }
  return page.node.newXObject('Im', img.ref).toString();
}

function strokeSetup(o) {
  return [`${rgb(o.stroke)} RG`, `${f(o.width)} w`, '1 J', '1 j'];
}

function signatureBody(o, gsName) {
  const body = [];
  if ((o.opacity ?? 1) < 1) body.push(`${gsName(o.opacity, null)} gs`);
  body.push(...strokeSetup(o));
  if (o.filled) body.push(`${rgb(o.stroke)} rg`);
  const operators = { M: 'm', L: 'l', C: 'c', Z: 'h' };
  for (const [op, ...args] of signatureCommands(o)) body.push([...args.map(f), operators[op]].join(' '));
  body.push(o.filled ? (o.width > 0 ? 'B' : 'f') : 'S');
  return body;
}

function pathBody(o, gsName) {
  const body = [];
  if ((o.opacity ?? 1) < 1) body.push(`${gsName(o.opacity, null)} gs`);
  body.push(...strokeSetup(o));
  if (o.kind === 'draw') {
    const { start, segs } = smoothSegments(o.pts);
    body.push(`${f(start[0])} ${f(start[1])} m`);
    if (!segs.length) body.push(`${f(start[0] + 0.01)} ${f(start[1])} l`);
    for (const s of segs) body.push(`${f(s.c1[0])} ${f(s.c1[1])} ${f(s.c2[0])} ${f(s.c2[1])} ${f(s.p[0])} ${f(s.p[1])} c`);
    body.push('S');
  } else if (o.pts.length === 2) {
    const [a, b] = o.pts;
    body.push(`${f(a[0])} ${f(a[1])} m ${f(b[0])} ${f(b[1])} l S`);
    if (o.kind === 'arrow') {
      const h = arrowHead(a, b, o.width);
      body.push(`${rgb(o.stroke)} rg`, `${f(h[0][0])} ${f(h[0][1])} m ${f(h[1][0])} ${f(h[1][1])} l ${f(h[2][0])} ${f(h[2][1])} l h B`);
    }
  }
  return body;
}

function shapeBody(o, gsName) {
  const body = [];
  if ((o.opacity ?? 1) < 1) body.push(`${gsName(o.opacity, null)} gs`);
  const hasFill = !!o.fill, hasStroke = !!o.stroke && o.width > 0;
  if (!hasFill && !hasStroke) return [];
  if (hasFill) body.push(`${rgb(o.fill)} rg`);
  if (hasStroke) body.push(...strokeSetup(o));
  const hw = hasStroke ? o.width / 2 : 0;
  if (o.kind === 'ellipse') body.push(...ellipseOps(o.w / 2, o.h / 2, Math.max(0.5, o.w / 2 - hw), Math.max(0.5, o.h / 2 - hw)));
  else if (o.kind === 'triangle') { const [a, b, c] = trianglePts(o); body.push('0 j', `${f(a[0])} ${f(a[1])} m`, `${f(b[0])} ${f(b[1])} l`, `${f(c[0])} ${f(c[1])} l`, 'h'); }
  else body.push(`${f(hw)} ${f(hw)} ${f(Math.max(0.5, o.w - hw * 2))} ${f(Math.max(0.5, o.h - hw * 2))} re`);
  body.push(hasFill && hasStroke ? 'B' : hasFill ? 'f' : 'S');
  return body;
}

function qrBody(o) {
  const sx = o.w / o.n, sy = o.h / o.n;
  const body = ['1 1 1 rg', `0 0 ${f(o.w)} ${f(o.h)} re f`, `${rgb(o.color)} rg`];
  for (const [x, y, l] of qrRuns(o)) body.push(`${f(x * sx)} ${f(y * sy)} ${f(l * sx)} ${f(sy)} re`);
  body.push('f');
  return body;
}

function markupBody(o, gsName) {
  const body = [];
  if (o.mode === 'highlight') {
    body.push(`${gsName(0.55, 'Multiply')} gs`, `${rgb(o.color)} rg`);
    for (const r of o.rects) body.push(`${f(r.x)} ${f(r.y)} ${f(r.w)} ${f(r.h)} re f`);
  } else {
    body.push(`${rgb(o.color)} rg`);
    for (const r of o.rects) {
      const th = Math.max(1, r.h * 0.07);
      const y = o.mode === 'underline' ? r.y + r.h - th * 1.4 : r.y + r.h * 0.55;
      body.push(`${f(r.x)} ${f(y)} ${f(r.w)} ${f(th)} re f`);
    }
  }
  return body;
}

function markBody(o, gsName) {
  const body = [];
  if ((o.opacity ?? 1) < 1) body.push(`${gsName(o.opacity, null)} gs`);
  const sw = markWidth(o);
  body.push(`${rgb(o.color)} RG`, `${rgb(o.color)} rg`, `${f(sw)} w`, '1 J', '1 j');
  for (const p of MARK_PRIMS[o.kind] || []) {
    if (p.t === 'poly') {
      p.pts.forEach((q, i) => body.push(`${f(q[0] * o.w)} ${f(q[1] * o.h)} ${i ? 'l' : 'm'}`));
      body.push('S');
    } else {
      const inset = p.fill ? 0 : sw / 2;
      body.push(...ellipseOps(o.w / 2, o.h / 2, Math.max(0.5, o.w / 2 - inset), Math.max(0.5, o.h / 2 - inset)), p.fill ? 'f' : 'S');
    }
  }
  return body;
}
