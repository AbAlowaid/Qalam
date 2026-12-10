// Page cropping geometry.
//
// A page can carry `crop: { x, y, w, h }` in base space (points, y down, the page's natural orientation,
// the same space the objects live in). Everything outside that rectangle is hidden: on screen, in the
// thumbnail and in the saved file. "Display space" is what the user sees, with the page's extra rotation
// applied; the helpers below convert between the two.

export const cropRect = p => p.crop || { x: 0, y: 0, w: p.w, h: p.h };

// base -> display (the page rotated clockwise by p.rot)
export function toDisplay(p, x, y) {
  switch (p.rot || 0) {
    case 90: return [p.h - y, x];
    case 180: return [p.w - x, p.h - y];
    case 270: return [y, p.w - x];
    default: return [x, y];
  }
}

// display -> base
export function toBase(p, X, Y) {
  switch (p.rot || 0) {
    case 90: return [Y, p.h - X];
    case 180: return [p.w - X, p.h - Y];
    case 270: return [p.w - Y, X];
    default: return [X, Y];
  }
}

// Size of the whole page as displayed.
export const fullDisplay = p => ((p.rot || 0) % 180 === 0 ? { w: p.w, h: p.h } : { w: p.h, h: p.w });

// The visible area in display space: its top-left corner and size.
export function cropDisplay(p) {
  const c = cropRect(p);
  const pts = [toDisplay(p, c.x, c.y), toDisplay(p, c.x + c.w, c.y), toDisplay(p, c.x, c.y + c.h), toDisplay(p, c.x + c.w, c.y + c.h)];
  const xs = pts.map(q => q[0]), ys = pts.map(q => q[1]);
  const ox = Math.min(...xs), oy = Math.min(...ys);
  return { ox, oy, w: Math.max(...xs) - ox, h: Math.max(...ys) - oy };
}

// A display-space rectangle { x, y, w, h } as a base-space crop.
export function baseCropFromDisplay(p, r) {
  const a = toBase(p, r.x, r.y), b = toBase(p, r.x + r.w, r.y + r.h);
  const x = Math.min(a[0], b[0]), y = Math.min(a[1], b[1]);
  return { x, y, w: Math.abs(b[0] - a[0]), h: Math.abs(b[1] - a[1]) };
}
