// Background removal for pictures, entirely in the browser.
//
// The method is the classic one that works well for scans, signatures, logos and
// product shots on a plain backdrop:
//   1. learn the backdrop colors from a ring of pixels around the picture,
//   2. flood from the edges through every pixel close to a backdrop color,
//   3. fade the pixels on the border of the removed area so edges stay smooth,
//   4. optionally clear enclosed areas of the same color too (the inside of an "O").
// Nothing is uploaded; the result is a new PNG with transparency.

const MAX_SIDE = 2400; // work on a reduced copy for speed, then scale the mask back up

function loadBitmap(bytes, mime) {
  return createImageBitmap(new Blob([bytes], { type: mime }));
}

// Squared distance with a little more weight on green, close to how the eye sees it.
const dist2 = (r1, g1, b1, r2, g2, b2) => {
  const dr = r1 - r2, dg = g1 - g2, db = b1 - b2;
  return 0.3 * dr * dr + 0.55 * dg * dg + 0.15 * db * db;
};

// Dominant colors along the border (up to 3), by coarse bucket counting.
function backdropColors(d, w, h) {
  const buckets = new Map();
  const add = (x, y) => {
    const i = (y * w + x) * 4;
    if (d[i + 3] < 16) return; // already transparent
    const key = ((d[i] >> 4) << 8) | ((d[i + 1] >> 4) << 4) | (d[i + 2] >> 4);
    let b = buckets.get(key);
    if (!b) { b = { n: 0, r: 0, g: 0, b: 0 }; buckets.set(key, b); }
    b.n++; b.r += d[i]; b.g += d[i + 1]; b.b += d[i + 2];
  };
  const ring = Math.max(1, Math.min(3, Math.floor(Math.min(w, h) / 40)));
  for (let k = 0; k < ring; k++) {
    for (let x = 0; x < w; x++) { add(x, k); add(x, h - 1 - k); }
    for (let y = 0; y < h; y++) { add(k, y); add(w - 1 - k, y); }
  }
  const list = [...buckets.values()].sort((a, c) => c.n - a.n);
  const total = list.reduce((s, b) => s + b.n, 0) || 1;
  const out = [];
  for (const b of list) {
    if (out.length >= 3) break;
    if (b.n / total < 0.12 && out.length) break;
    out.push([b.r / b.n, b.g / b.n, b.b / b.n]);
  }
  return out;
}

// strength: 0..100 (how different from the backdrop a pixel may be and still be removed)
export async function removeBackground(bytes, mime, { strength = 40, enclosed = false } = {}) {
  const bmp = await loadBitmap(bytes, mime);
  const k = Math.min(1, MAX_SIDE / Math.max(bmp.width, bmp.height));
  const w = Math.max(1, Math.round(bmp.width * k)), h = Math.max(1, Math.round(bmp.height * k));
  const c = document.createElement('canvas');
  c.width = w; c.height = h;
  const g = c.getContext('2d', { willReadFrequently: true });
  g.drawImage(bmp, 0, 0, w, h);
  const img = g.getImageData(0, 0, w, h);
  const d = img.data;

  const colors = backdropColors(d, w, h);
  if (!colors.length) return { bytes: null, w, h, removed: 0 };

  // strength 0..100 -> color distance 6..90 (in the weighted metric)
  const tol = 6 + (strength / 100) * 84;
  const tol2 = tol * tol;
  const soft2 = (tol * 1.7) * (tol * 1.7);
  const near = (i) => {
    let best = Infinity;
    for (const c0 of colors) {
      const v = dist2(d[i], d[i + 1], d[i + 2], c0[0], c0[1], c0[2]);
      if (v < best) best = v;
    }
    return best;
  };

  const N = w * h;
  const removed = new Uint8Array(N); // 1 = background
  if (enclosed) {
    for (let p = 0; p < N; p++) if (near(p * 4) <= tol2) removed[p] = 1;
  } else {
    const stack = new Int32Array(N);
    let sp = 0;
    const seed = (x, y) => {
      const p = y * w + x;
      if (removed[p]) return;
      if (d[p * 4 + 3] < 16 || near(p * 4) <= tol2) { removed[p] = 1; stack[sp++] = p; }
    };
    for (let x = 0; x < w; x++) { seed(x, 0); seed(x, h - 1); }
    for (let y = 0; y < h; y++) { seed(0, y); seed(w - 1, y); }
    while (sp) {
      const p = stack[--sp];
      const x = p % w, y = (p - x) / w;
      if (x > 0) { const q = p - 1; if (!removed[q] && near(q * 4) <= tol2) { removed[q] = 1; stack[sp++] = q; } }
      if (x < w - 1) { const q = p + 1; if (!removed[q] && near(q * 4) <= tol2) { removed[q] = 1; stack[sp++] = q; } }
      if (y > 0) { const q = p - w; if (!removed[q] && near(q * 4) <= tol2) { removed[q] = 1; stack[sp++] = q; } }
      if (y < h - 1) { const q = p + w; if (!removed[q] && near(q * 4) <= tol2) { removed[q] = 1; stack[sp++] = q; } }
    }
  }

  // Fade the rim: kept pixels touching the removed area get partial alpha according
  // to how close they are to the backdrop, so cut edges are not jagged.
  let count = 0;
  const out = new Uint8ClampedArray(d);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const p = y * w + x, i = p * 4;
      if (removed[p]) { out[i + 3] = 0; count++; continue; }
      const touches = (x > 0 && removed[p - 1]) || (x < w - 1 && removed[p + 1]) || (y > 0 && removed[p - w]) || (y < h - 1 && removed[p + w]);
      if (!touches) continue;
      const v = near(i);
      if (v < soft2) {
        const a = Math.max(0, Math.min(1, (Math.sqrt(v) - tol * 0.55) / (tol * 1.15)));
        out[i + 3] = Math.round(d[i + 3] * a);
      }
    }
  }
  img.data.set(out);
  g.putImageData(img, 0, 0);

  // Back to the original size when the work was done on a reduced copy.
  let target = c;
  if (k < 1) {
    target = document.createElement('canvas');
    target.width = bmp.width; target.height = bmp.height;
    const tg = target.getContext('2d');
    tg.imageSmoothingQuality = 'high';
    tg.drawImage(c, 0, 0, target.width, target.height);
  }
  const blob = await new Promise(r => target.toBlob(r, 'image/png'));
  if (!blob) throw new Error('encode failed');
  return { bytes: new Uint8Array(await blob.arrayBuffer()), w: target.width, h: target.height, removed: count / N };
}
