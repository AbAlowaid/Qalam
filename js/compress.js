// Smaller files. Photos inside a PDF are what make it big, so this re-encodes the large ones as lower
// quality JPEGs (and shrinks them when they hold more pixels than a screen or a printer can use).
// Text, vector art, pictures with transparency, masks, CMYK and anything already small are left exactly
// as they are, so nothing looks different except the photos.

const { PDFName, PDFNumber, PDFRawStream, PDFDict, PDFArray, PDFRef, decodePDFRawStream } = PDFLib;

export const LEVELS = {
  balanced: { maxSide: 2000, quality: 0.78 },
  strong: { maxSide: 1200, quality: 0.55 },
};

const N = s => PDFName.of(s);
const MIN_BYTES = 30 * 1024;   // pictures smaller than this are not worth touching

const nameOf = v => (v instanceof PDFName ? v.asString().slice(1) : null);

function components(ctx, cs) {
  let c = cs;
  if (c instanceof PDFRef) c = ctx.lookup(c);
  const nm = nameOf(c);
  if (nm === 'DeviceRGB') return 3;
  if (nm === 'DeviceGray') return 1;
  if (c instanceof PDFArray && nameOf(c.get(0)) === 'ICCBased') {
    const prof = ctx.lookup(c.get(1));
    const n = prof && prof.dict && prof.dict.get(N('N'));
    return n instanceof PDFNumber ? n.asNumber() : 0;
  }
  return 0;
}

const toJpeg = (canvas, q) => new Promise(r => canvas.toBlob(r, 'image/jpeg', q));

async function recode(src, w, h, level) {
  const k = Math.min(1, level.maxSide / Math.max(w, h));
  const cw = Math.max(1, Math.round(w * k)), ch = Math.max(1, Math.round(h * k));
  const c = document.createElement('canvas');
  c.width = cw; c.height = ch;
  const g = c.getContext('2d');
  g.fillStyle = '#fff'; g.fillRect(0, 0, cw, ch);
  g.imageSmoothingQuality = 'high';
  g.drawImage(src, 0, 0, cw, ch);
  const blob = await toJpeg(c, level.quality);
  if (!blob) return null;
  return { bytes: new Uint8Array(await blob.arrayBuffer()), w: cw, h: ch };
}

// Returns { before, after } in bytes for the pictures that were replaced.
export async function recompressImages(doc, levelName) {
  const level = LEVELS[levelName];
  const stats = { before: 0, after: 0, count: 0 };
  if (!level) return stats;
  const ctx = doc.context;
  const entries = [...ctx.enumerateIndirectObjects()];
  for (const [ref, obj] of entries) {
    if (!(obj instanceof PDFRawStream)) continue;
    const d = obj.dict;
    if (nameOf(d.get(N('Subtype'))) !== 'Image') continue;
    if (d.get(N('ImageMask')) || d.get(N('SMask')) || d.get(N('Mask')) || d.get(N('Decode'))) continue;
    const size = obj.contents.length;
    if (size < MIN_BYTES) continue;
    const w = d.get(N('Width')) instanceof PDFNumber ? d.get(N('Width')).asNumber() : 0;
    const h = d.get(N('Height')) instanceof PDFNumber ? d.get(N('Height')).asNumber() : 0;
    if (!w || !h) continue;
    let filter = d.get(N('Filter'));
    if (filter instanceof PDFArray) filter = filter.size() === 1 ? filter.get(0) : null;
    const f = nameOf(filter);
    const comps = components(ctx, d.get(N('ColorSpace')));
    if (!comps) continue;
    try {
      let out = null;
      if (f === 'DCTDecode') {
        const bmp = await createImageBitmap(new Blob([obj.contents], { type: 'image/jpeg' }));
        out = await recode(bmp, bmp.width, bmp.height, level);
        bmp.close && bmp.close();
      } else if (f === 'FlateDecode' && d.get(N('BitsPerComponent')) instanceof PDFNumber && d.get(N('BitsPerComponent')).asNumber() === 8) {
        const raw = decodePDFRawStream(obj).decode();
        if (raw.length !== w * h * comps) continue;
        const rgba = new Uint8ClampedArray(w * h * 4);
        for (let i = 0, j = 0; i < w * h; i++) {
          if (comps === 1) { const v = raw[i]; rgba[j++] = v; rgba[j++] = v; rgba[j++] = v; }
          else { rgba[j++] = raw[i * comps]; rgba[j++] = raw[i * comps + 1]; rgba[j++] = raw[i * comps + 2]; }
          rgba[j++] = 255;
        }
        const src = document.createElement('canvas');
        src.width = w; src.height = h;
        src.getContext('2d').putImageData(new ImageData(rgba, w, h), 0, 0);
        out = await recode(src, w, h, level);
      } else continue;
      if (!out || out.bytes.length > size * 0.9) continue;
      const dict = ctx.obj({ Type: 'XObject', Subtype: 'Image', Width: out.w, Height: out.h, ColorSpace: 'DeviceRGB', BitsPerComponent: 8, Filter: 'DCTDecode' });
      if (d.get(N('Interpolate'))) dict.set(N('Interpolate'), d.get(N('Interpolate')));
      ctx.assign(ref, PDFRawStream.of(dict, out.bytes));
      stats.before += size; stats.after += out.bytes.length; stats.count++;
    } catch { /* a picture that cannot be decoded here stays as it is */ }
  }
  return stats;
}
