// QR codes: turns a web address into a grid of modules. The grid is stored on the page object
// and painted as vector squares, so the code stays sharp when printed or zoomed.
// The generator itself is vendor/qrcode.js (MIT, Kazuhiko Arase).

const QUIET = 3; // empty modules around the code

export function buildQr(text) {
  const gen = window.qrcode;
  if (!gen) throw new Error('QR generator missing');
  gen.stringToBytes = gen.stringToBytesFuncs['UTF-8']; // addresses and names may hold Arabic letters
  const qr = gen(0, 'M');
  qr.addData(text);
  qr.make();
  const count = qr.getModuleCount();
  const n = count + QUIET * 2;
  let bits = '';
  for (let r = 0; r < n; r++) {
    for (let c = 0; c < n; c++) {
      const rr = r - QUIET, cc = c - QUIET;
      bits += rr >= 0 && cc >= 0 && rr < count && cc < count && qr.isDark(rr, cc) ? '1' : '0';
    }
  }
  return { n, bits };
}

// Horizontal runs of dark modules: [x, y, length]. Fewer shapes than one square per module.
export function qrRuns(o) {
  const runs = [];
  for (let y = 0; y < o.n; y++) {
    let x = 0;
    while (x < o.n) {
      if (o.bits[y * o.n + x] !== '1') { x++; continue; }
      let e = x;
      while (e < o.n && o.bits[y * o.n + e] === '1') e++;
      runs.push([x, y, e - x]);
      x = e;
    }
  }
  return runs;
}
