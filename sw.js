// Warraq service worker: makes every tool (home, Qalam, Daftar, Midad) installable and usable offline.
// Code, styles and pages: network first (so a new deploy shows up on the next open), cache when offline.
// Fonts, libraries and icons rarely change: cache first.
// PRECACHE lists the app shell; tests/pwa.mjs checks that it matches the files on disk.
const VERSION = 'warraq-v24';
const PRECACHE = [
  "./",
  "index.html",
  "pdf/index.html",
  "sheets/index.html",
  "midad/index.html",
  "minbar/index.html",
  "manifest.webmanifest",
  "css/app.css",
  "css/landing.css",
  "css/platform.css",
  "css/warraq.css",
  "sheets/css/daftar.css",
  "midad/css/midad.css",
  "midad/js/app.js",
  "midad/js/docx-read.js",
  "midad/js/docx-write.js",
  "midad/js/editor.js",
  "midad/js/files.js",
  "midad/js/fonts.js",
  "midad/js/headerfooter.js",
  "midad/js/home.js",
  "midad/js/icons.js",
  "midad/js/layout.js",
  "midad/js/main.js",
  "midad/js/model.js",
  "midad/js/pictures.js",
  "midad/js/store.js",
  "midad/js/tables.js",
  "midad/js/tableui.js",
  "midad/js/templates.js",
  "minbar/css/minbar.css",
  "minbar/js/app.js",
  "minbar/js/chart-dialog.js",
  "minbar/js/chart.js",
  "minbar/js/colors.js",
  "minbar/js/editor.js",
  "minbar/js/files.js",
  "minbar/js/home.js",
  "minbar/js/icons.js",
  "minbar/js/inspector.js",
  "minbar/js/main.js",
  "minbar/js/model.js",
  "minbar/js/pptx-read.js",
  "minbar/js/pptx-write.js",
  "minbar/js/present.js",
  "minbar/js/render.js",
  "minbar/js/sorter.js",
  "minbar/js/stage.js",
  "minbar/js/store.js",
  "minbar/js/templates.js",
  "js/bgremove.js",
  "js/calendar.js",
  "js/compress.js",
  "js/convert/core.js",
  "js/convert/docx.js",
  "js/convert/index.js",
  "js/convert/pptx.js",
  "js/convert/xlsx.js",
  "js/crop.js",
  "js/cropui.js",
  "js/ctxmenu.js",
  "js/datefmt.js",
  "js/download.js",
  "js/edit-history.js",
  "js/export.js",
  "js/find.js",
  "js/fonts.js",
  "js/i18n.js",
  "js/icons.js",
  "js/main.js",
  "js/objects.js",
  "js/pdfops.js",
  "js/platform.js",
  "js/preferences.js",
  "js/pwa.js",
  "js/qr.js",
  "js/review.js",
  "js/search.js",
  "js/sign.js",
  "js/signature.js",
  "js/sourcefonts.js",
  "js/store.js",
  "js/tabs.js",
  "js/textblocks.js",
  "js/textengine.js",
  "js/textlayout.js",
  "js/thumbs.js",
  "js/tool-switcher.js",
  "js/ui.js",
  "js/viewer.js",
  "sheets/js/app.js",
  "sheets/js/cf.js",
  "sheets/js/chart-render.js",
  "sheets/js/clipboard.js",
  "sheets/js/commands.js",
  "sheets/js/consent.js",
  "sheets/js/dialog-format.js",
  "sheets/js/dialogs.js",
  "sheets/js/editor.js",
  "sheets/js/engine/calc.js",
  "sheets/js/engine/csv.js",
  "sheets/js/engine/doc-ops.js",
  "sheets/js/engine/doc.js",
  "sheets/js/engine/fn-date.js",
  "sheets/js/engine/fn-logic.js",
  "sheets/js/engine/fn-math.js",
  "sheets/js/engine/fn-text.js",
  "sheets/js/engine/fnutil.js",
  "sheets/js/engine/functions.js",
  "sheets/js/engine/model.js",
  "sheets/js/engine/numfmt.js",
  "sheets/js/engine/ods-read.js",
  "sheets/js/engine/parser.js",
  "sheets/js/engine/serialize.js",
  "sheets/js/engine/values.js",
  "sheets/js/engine/xlsx-charts.js",
  "sheets/js/engine/xlsx-read.js",
  "sheets/js/engine/xlsx-write.js",
  "sheets/js/engine/xml.js",
  "sheets/js/files.js",
  "sheets/js/funcdocs.js",
  "sheets/js/geo/geocode.js",
  "sheets/js/geo/match.js",
  "sheets/js/geo/streetmap.js",
  "sheets/js/geo/world.js",
  "sheets/js/grid.js",
  "sheets/js/home.js",
  "sheets/js/i18n.js",
  "sheets/js/icons.js",
  "sheets/js/interaction.js",
  "sheets/js/main.js",
  "sheets/js/marks.js",
  "sheets/js/objects.js",
  "sheets/js/pivot.js",
  "sheets/js/print.js",
  "sheets/js/rates.js",
  "sheets/js/selection.js",
  "sheets/js/sparkline.js",
  "sheets/js/store.js",
  "sheets/js/table-style.js",
  "sheets/js/templates.js",
  "sheets/js/ui-kit.js",
  "sheets/js/util.js",
  "sheets/js/validation.js",
  "sheets/js/viewport.js",
  "vendor/bidi.min.mjs",
  "vendor/fontkit.umd.min.js",
  "vendor/jszip.min.js",
  "vendor/pdf-lib.min.js",
  "vendor/pdf.min.mjs",
  "vendor/pdf.worker.min.mjs",
  "vendor/qrcode.js",
  "assets/alula.jpg",
  "assets/alula-card.webp",
  "assets/field-notes.pdf",
  "icons/apple-touch-icon.png",
  "icons/favicon-32.png",
  "icons/icon-192.png",
  "icons/icon-512.png",
  "icons/icon-maskable-512.png",
  "icons/icon-mono-512.png",
  "icons/qalam-192.png",
  "icons/daftar-192.png",
  "icons/midad-192.png",
  "icons/midad.svg",
  "icons/minbar-192.png",
  "icons/minbar.svg",
  "icons/daftar.svg",
  "icons/qalam.svg",
  "icons/warraq.svg",
  "fonts/plexar-400.ttf",
  "fonts/plexar-500.ttf",
  "fonts/plexar-600.ttf",
  "fonts/plexar-700.ttf",
  "fonts/amiri-400.ttf",
  "fonts/tinos-400.ttf",
  "fonts/tinos-400i.ttf",
  "fonts/arimo-400.ttf"
];

self.addEventListener('install', e => {
  e.waitUntil(caches.open(VERSION).then(c => Promise.all(PRECACHE.map(u => c.add(new Request(u, { cache: 'reload' })).catch(() => {})))).then(() => self.skipWaiting()));
});

self.addEventListener('activate', e => {
  e.waitUntil(Promise.all([caches.keys().then(keys => Promise.all(keys.filter(k => k !== VERSION).map(k => caches.delete(k)))), self.registration.navigationPreload ? self.registration.navigationPreload.enable().catch(() => {}) : null]).then(() => self.clients.claim()));
});

const STATIC = /\/(fonts|vendor|icons)\//;

async function cacheFirst(req) {
  const hit = await caches.match(req, { ignoreSearch: true });
  if (hit) return hit;
  const res = await fetch(req);
  if (res.ok) (await caches.open(VERSION)).put(req, res.clone());
  return res;
}

// Network first, so a new deploy shows up on the next open, but never make an installed app wait on a bad connection:
// when a saved copy exists and the network has not answered within SLOW ms, open the saved copy and let the
// request finish in the background so the next launch is current. Without a saved copy, wait for the network.
const SLOW = 1500;
// Once one request has been slow the connection is poor: for a while, answer straight from the saved copies
// (still refreshing them in the background) instead of making every module of the page wait its own turn.
let poorUntil = 0;
async function networkFirst(e) {
  const req = e.request;
  const cache = await caches.open(VERSION);
  let saved = await cache.match(req, { ignoreSearch: true });
  if (!saved && req.mode === 'navigate') {
    // The shell is saved as sheets/index.html; a visit to /sheets/ or /sheets is the same page.
    const u = new URL(req.url); const dir = u.pathname.endsWith('/') ? u.pathname : u.pathname + '/';
    saved = await cache.match(dir + 'index.html') || null;
  }
  const net = (async () => {
    const pre = req.mode === 'navigate' && e.preloadResponse ? await e.preloadResponse : null;
    const res = pre || await fetch(req);
    if (res.ok) await cache.put(req, res.clone());
    return res;
  })();
  e.waitUntil(net.catch(() => {}));
  if (saved) {
    if (Date.now() < poorUntil) return saved;
    try {
      const res = await Promise.race([net, new Promise((_, no) => setTimeout(() => no(new Error('slow')), SLOW))]);
      return res.ok || res.status === 404 ? res : saved;
    } catch { poorUntil = Date.now() + 30000; return saved; }
  }
  try { return await net; } catch {
    if (req.mode === 'navigate') {
      const shell = await cache.match('index.html'); if (shell) return shell;
    }
    return new Response('Offline', { status: 503, statusText: 'Offline', headers: { 'Content-Type': 'text/plain' } });
  }
}

self.addEventListener('fetch', e => {
  const req = e.request;
  if (req.method !== 'GET') return;
  const url = new URL(req.url);
  if (url.origin !== location.origin) return;
  e.respondWith(STATIC.test(url.pathname) ? cacheFirst(req) : networkFirst(e));
});
