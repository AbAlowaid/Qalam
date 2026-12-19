// Signatures store editable paths in normalized coordinates, so moving,
// resizing and restyling them does not require regenerating an image.
import { smoothSegments } from './objects.js';
import { SIGNATURE_FONTS, loadFontBytes, detectDir } from './fonts.js';
import { loadChain, shapeLine } from './textengine.js';

function geometry(commands, filled) {
  if (!commands.length) return null;
  let left = Infinity, top = Infinity, right = -Infinity, bottom = -Infinity;
  for (const [, ...points] of commands) {
    for (let i = 0; i < points.length; i += 2) {
      left = Math.min(left, points[i]); right = Math.max(right, points[i]);
      top = Math.min(top, points[i + 1]); bottom = Math.max(bottom, points[i + 1]);
    }
  }
  if (!Number.isFinite(left)) return null;
  // Room for pen caps and a selection box even for a dot or horizontal line.
  const pad = 6;
  left -= pad; top -= pad;
  const w = right - left + pad, h = bottom - top + pad;
  const paths = commands.map(([op, ...points]) => [
    op, ...points.map((p, i) => i % 2 ? (p - top) / h : (p - left) / w),
  ]);
  return { paths, filled, w, h };
}

export function drawnSignature(strokes) {
  const commands = [];
  for (const points of strokes) {
    if (!points.length) continue;
    const { start, segs } = smoothSegments(points);
    commands.push(['M', ...start]);
    if (!segs.length) commands.push(['L', start[0] + 0.01, start[1]]);
    for (const s of segs) commands.push(['C', ...s.c1, ...s.c2, ...s.p]);
  }
  return geometry(commands, false);
}

export async function typedSignature(styleId, text) {
  const style = SIGNATURE_FONTS.find(f => f.id === styleId);
  if (!style) return null;
  const size = 120;
  const fk = window.fontkit.create(new Uint8Array(await loadFontBytes(style.file)));
  const fallback = await loadChain(style.script === 'arabic' ? 'amiri' : 'arimo', false, false);
  const chain = [{ fk, file: style.file }, ...fallback];
  const shaped = await shapeLine(text, { size, dir: detectDir(text) }, chain);
  if (shaped.unsupported.size) return null;
  const commands = [];
  let x = 0;
  for (const run of shaped.runs) {
    const scale = size / run.font.fk.unitsPerEm;
    for (const { g, xo, yo, adv } of run.glyphs) {
      let current = [0, 0], start = current;
      for (const { command, args } of g.path.commands) {
        const pts = args.map((p, i) => i % 2 ? -p * scale - yo : x + p * scale + xo);
        if (command === 'moveTo') { commands.push(['M', ...pts]); start = pts; }
        else if (command === 'lineTo') commands.push(['L', ...pts]);
        else if (command === 'bezierCurveTo') commands.push(['C', ...pts]);
        else if (command === 'quadraticCurveTo') {
          const [cx, cy, ex, ey] = pts;
          commands.push(['C',
            current[0] + 2 / 3 * (cx - current[0]), current[1] + 2 / 3 * (cy - current[1]),
            ex + 2 / 3 * (cx - ex), ey + 2 / 3 * (cy - ey), ex, ey,
          ]);
        } else if (command === 'closePath') { commands.push(['Z']); current = start; continue; }
        current = pts.slice(-2);
      }
      x += adv;
    }
  }
  return geometry(commands, true);
}

// Canvas preview for saved signatures. SVG and PDF use these same commands.
export function signaturePreview(sig, color, width) {
  const pad = Math.ceil(width / 2) + 2;
  const canvas = document.createElement('canvas');
  canvas.width = Math.ceil(sig.w) + pad * 2;
  canvas.height = Math.ceil(sig.h) + pad * 2;
  const ctx = canvas.getContext('2d');
  ctx.translate(pad, pad);
  ctx.beginPath();
  for (const [op, ...args] of sig.paths) {
    const p = args.map((v, i) => v * (i % 2 ? sig.h : sig.w));
    if (op === 'M') ctx.moveTo(...p);
    else if (op === 'L') ctx.lineTo(...p);
    else if (op === 'C') ctx.bezierCurveTo(...p);
    else ctx.closePath();
  }
  ctx.fillStyle = ctx.strokeStyle = color;
  ctx.lineCap = ctx.lineJoin = 'round';
  if (sig.filled) ctx.fill();
  if (width > 0) { ctx.lineWidth = width; ctx.stroke(); }
  return canvas;
}
