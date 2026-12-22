// Regenerates the PRECACHE list in sw.js from the files on disk: node tests/gen-precache.mjs
import fs from 'fs';

const walk = (d, ext) => fs.readdirSync(d, { withFileTypes: true }).flatMap(e => (e.isDirectory() ? walk(d + '/' + e.name, ext) : (ext.test(e.name) ? [d + '/' + e.name] : [])));
const files = [
  'index.html', 'pdf/index.html', 'sheets/index.html', 'midad/index.html', 'minbar/index.html', 'manifest.webmanifest',
  ...walk('css', /\.css$/), ...walk('sheets/css', /\.css$/), ...walk('midad/css', /\.css$/), ...walk('midad/js', /\.js$/), ...walk('minbar/css', /\.css$/), ...walk('minbar/js', /\.js$/), ...walk('js', /\.js$/), ...walk('sheets/js', /\.js$/),
  'vendor/bidi.min.mjs', 'vendor/fontkit.umd.min.js', 'vendor/jszip.min.js', 'vendor/pdf-lib.min.js', 'vendor/pdf.min.mjs', 'vendor/pdf.worker.min.mjs', 'vendor/qrcode.js',
  'assets/alula.jpg', 'assets/alula-card.webp', 'assets/field-notes.pdf',
  'icons/apple-touch-icon.png', 'icons/favicon-32.png', 'icons/icon-192.png', 'icons/icon-512.png', 'icons/icon-maskable-512.png', 'icons/icon-mono-512.png', 'icons/qalam-192.png', 'icons/daftar-192.png', 'icons/midad-192.png', 'icons/midad.svg', 'icons/minbar-192.png', 'icons/minbar.svg', 'icons/daftar.svg', 'icons/qalam.svg', 'icons/warraq.svg',
  'fonts/plexar-400.ttf', 'fonts/plexar-500.ttf', 'fonts/plexar-600.ttf', 'fonts/plexar-700.ttf',
  'fonts/amiri-400.ttf', 'fonts/tinos-400.ttf', 'fonts/tinos-400i.ttf', 'fonts/arimo-400.ttf',
].filter(f => f !== 'sheets/js/desktop.js' && fs.existsSync(f));

const unique = [...new Set(files)];
let sw = fs.readFileSync('sw.js', 'utf8');
const list = 'const PRECACHE = [\n  "./",\n' + unique.map(f => '  "' + f + '"').join(',\n') + '\n];';
sw = sw.replace(/const PRECACHE = \[[\s\S]*?\n\];/, () => list);
fs.writeFileSync('sw.js', sw);
console.log('precached', unique.length, 'files');
