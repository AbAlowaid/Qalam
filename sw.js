// Warraq service worker: makes the app installable and usable offline.
// Code, styles and pages: network first (so a new deploy shows up on the next open), cache when offline.
// Fonts, libraries and icons rarely change: cache first.
// PRECACHE lists the app shell; tests/pwa.mjs checks that it matches the files on disk.
const VERSION = 'warraq-v7';
const PRECACHE = [
  "./",
  "index.html",
  "manifest.webmanifest",
  "css/app.css",
  "js/bgremove.js",
  "js/calendar.js",
  "js/ctxmenu.js",
  "js/crop.js",
  "js/cropui.js",
  "js/compress.js",
  "js/download.js",
  "js/tabs.js",
  "js/convert/core.js",
  "js/convert/docx.js",
  "js/convert/index.js",
  "js/convert/pptx.js",
  "js/convert/xlsx.js",
  "js/datefmt.js",
  "js/export.js",
  "js/edit-history.js",
  "js/find.js",
  "js/fonts.js",
  "js/i18n.js",
  "js/icons.js",
  "js/main.js",
  "js/objects.js",
  "js/pdfops.js",
  "js/pwa.js",
  "js/qr.js",
  "js/search.js",
  "js/review.js",
  "js/sourcefonts.js",
  "assets/alula.jpg",
  "assets/field-notes.pdf",
  "fonts/tinos-400.ttf",
  "fonts/tinos-400i.ttf",
  "fonts/amiri-400.ttf",
  "fonts/arimo-400.ttf",
  "js/sign.js",
  "js/signature.js",
  "js/store.js",
  "js/textblocks.js",
  "js/textengine.js",
  "js/textlayout.js",
  "js/thumbs.js",
  "js/ui.js",
  "js/viewer.js",
  "vendor/bidi.min.mjs",
  "vendor/fontkit.umd.min.js",
  "vendor/jszip.min.js",
  "vendor/pdf-lib.min.js",
  "vendor/pdf.min.mjs",
  "vendor/pdf.worker.min.mjs",
  "vendor/qrcode.js",
  "icons/apple-touch-icon.png",
  "icons/favicon-32.png",
  "icons/icon-192.png",
  "icons/icon-512.png",
  "icons/icon-maskable-512.png",
  "fonts/plexar-400.ttf",
  "fonts/plexar-500.ttf",
  "fonts/plexar-600.ttf"
];

self.addEventListener('install', e => {
  e.waitUntil(caches.open(VERSION).then(c => Promise.all(PRECACHE.map(u => c.add(new Request(u, { cache: 'reload' })).catch(() => {})))).then(() => self.skipWaiting()));
});

self.addEventListener('activate', e => {
  e.waitUntil(caches.keys().then(keys => Promise.all(keys.filter(k => k !== VERSION).map(k => caches.delete(k)))).then(() => self.clients.claim()));
});

const STATIC = /\/(fonts|vendor|icons)\//;

async function cacheFirst(req) {
  const hit = await caches.match(req, { ignoreSearch: true });
  if (hit) return hit;
  const res = await fetch(req);
  if (res.ok) (await caches.open(VERSION)).put(req, res.clone());
  return res;
}

async function networkFirst(req) {
  const cache = await caches.open(VERSION);
  try {
    const res = await Promise.race([fetch(req), new Promise((_, no) => setTimeout(() => no(new Error('slow')), 4000))]);
    if (res.ok) cache.put(req, res.clone());
    return res;
  } catch {
    const hit = await cache.match(req, { ignoreSearch: true });
    if (hit) return hit;
    if (req.mode === 'navigate') { const shell = await cache.match('index.html'); if (shell) return shell; }
    return fetch(req); // slow but online: wait for the real answer
  }
}

self.addEventListener('fetch', e => {
  const req = e.request;
  if (req.method !== 'GET') return;
  const url = new URL(req.url);
  if (url.origin !== location.origin) return;
  e.respondWith(STATIC.test(url.pathname) ? cacheFirst(req) : networkFirst(req));
});
