// Regenerates the PRECACHE list in sw.js from the files on disk: node tests/gen-precache.mjs
import fs from 'fs';
const walk = (d, ext) => fs.readdirSync(d, { withFileTypes: true }).flatMap(e => e.isDirectory() ? walk(d + '/' + e.name, ext) : (ext.test(e.name) ? [d + '/' + e.name] : []));
const files = ['index.html', 'pdf/index.html', 'sheets/index.html', 'manifest.webmanifest', ...walk('css', /.css$/), ...walk('sheets/css', /.css$/), ...walk('js', /.js$/), ...walk('sheets/js', /.js$/), 'vendor/bidi.min.mjs', 'vendor/fontkit.umd.min.js', 'vendor/jszip.min.js', 'vendor/pdf-lib.min.js', 'vendor/pdf.min.mjs', 'vendor/pdf.worker.min.mjs', 'vendor/qrcode.js', 'assets/alula.jpg', 'assets/field-notes.pdf', 'icons/apple-touch-icon.png', 'icons/favicon-32.png', 'icons/icon-192.png', 'icons/icon-512.png', 'icons/icon-maskable-512.png', 'icons/daftar.svg', 'fonts/plexar-400.ttf', 'fonts/plexar-500.ttf', 'fonts/plexar-600.ttf', 'fonts/plexar-700.ttf', 'fonts/amiri-400.ttf', 'fonts/amiri-700.ttf', 'fonts/amiri-400i.ttf', 'fonts/amiri-700i.ttf', 'fonts/tinos-400.ttf', 'fonts/tinos-400i.ttf', 'fonts/arimo-400.ttf'].filter(f => fs.existsSync(f));
let sw = fs.readFileSync('sw.js', 'utf8');
sw = sw.replace(/const PRECACHE = [[sS]*?
];/, 'const PRECACHE = [
  "./",
' + [...new Set(files)].map(f => '  "' + f + '"').join(',
') + '
];');
fs.writeFileSync('sw.js', sw);
console.log('precached', new Set(files).size, 'files');
