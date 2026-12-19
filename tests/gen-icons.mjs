// Regenerates the installed-app icons from the Warraq caret: node tests/gen-icons.mjs
// Warraq is neutral ink on paper. The tool icons used by shortcuts keep their own colour.
import { createRequire } from 'node:module';
import fs from 'node:fs';
const { chromium } = createRequire(import.meta.url)('playwright');
const INK = '#17262E', PAPER = '#FBF8F1';
// The caret path lives in a 32-unit box; its centre is (16, 15.5) and it is 20 units wide with a 4 unit stroke.
const caret = (size, unit, color) => { const s = unit; return `<path d="M6 22 L16 9 L26 22" transform="translate(${size / 2 - 16 * s} ${size / 2 - 15.5 * s}) scale(${s})" fill="none" stroke="${color}" stroke-width="4" stroke-linejoin="miter" stroke-linecap="butt"/>`; };
const svg = (size, body) => `<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}" viewBox="0 0 ${size} ${size}">${body}</svg>`;
const jobs = [
  // purpose "any": a rounded paper tile, as desktop launchers show it
  ['icons/icon-512.png', 512, svg(512, `<rect width="512" height="512" rx="112" fill="${PAPER}"/>${caret(512, 15, INK)}`), true],
  ['icons/icon-192.png', 192, svg(192, `<rect width="192" height="192" rx="42" fill="${PAPER}"/>${caret(192, 5.625, INK)}`), true],
  // maskable: full bleed, the caret stays inside the central 80% circle
  ['icons/icon-maskable-512.png', 512, svg(512, `<rect width="512" height="512" fill="${PAPER}"/>${caret(512, 12, INK)}`), false],
  // iOS rounds the corners itself
  ['icons/apple-touch-icon.png', 180, svg(180, `<rect width="180" height="180" fill="${PAPER}"/>${caret(180, 5.1, INK)}`), false],
  ['icons/favicon-32.png', 32, svg(32, `<rect width="32" height="32" rx="7" fill="${PAPER}"/>${caret(32, 1.05, INK)}`), true],
  // monochrome: Android themes this one, so it is a single flat shape on transparency
  ['icons/icon-mono-512.png', 512, svg(512, caret(512, 12, '#000')), true],
  ['icons/qalam-192.png', 192, fs.readFileSync('icons/qalam.svg', 'utf8').replace('<svg ', '<svg width="192" height="192" '), true],
  ['icons/daftar-192.png', 192, fs.readFileSync('icons/daftar.svg', 'utf8').replace('<svg ', '<svg width="192" height="192" '), true],
];
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
for (const [file, size, markup, transparent] of jobs) {
  const page = await browser.newPage({ viewport: { width: size, height: size }, deviceScaleFactor: 1 });
  await page.setContent(`<style>html,body{margin:0;background:transparent}svg{display:block}</style>${markup}`);
  fs.writeFileSync(file, await page.screenshot({ omitBackground: transparent, clip: { x: 0, y: 0, width: size, height: size } }));
  await page.close();
  console.log(file, fs.statSync(file).size);
}
await browser.close();
