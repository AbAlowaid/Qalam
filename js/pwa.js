// Installing the app: a service worker for offline use, and the install prompt where the browser offers one.
let deferred = null;
const listeners = new Set();

export const isStandalone = () => matchMedia('(display-mode: standalone)').matches || matchMedia('(display-mode: fullscreen)').matches || navigator.standalone === true;
export const isIOS = () => /iphone|ipad|ipod/i.test(navigator.userAgent) || (navigator.platform === 'MacIntel' && navigator.maxTouchPoints > 1);
export const canInstall = () => !isStandalone() && (!!deferred || isIOS());
export const onInstallChange = fn => { listeners.add(fn); return () => listeners.delete(fn); };

window.addEventListener('beforeinstallprompt', e => { e.preventDefault(); deferred = e; listeners.forEach(fn => fn()); });
window.addEventListener('appinstalled', () => { deferred = null; listeners.forEach(fn => fn()); });

// Resolves 'accepted', 'dismissed', or 'manual' when the person has to use the share sheet (iPhone, iPad).
export async function install() {
  if (deferred) {
    const p = deferred; deferred = null;
    p.prompt();
    const r = await p.userChoice.catch(() => ({ outcome: 'dismissed' }));
    listeners.forEach(fn => fn());
    return r.outcome;
  }
  return 'manual';
}

export function registerWorker() {
  if (!('serviceWorker' in navigator) || !location.protocol.startsWith('http')) return;
  const local = ['localhost', '127.0.0.1', '[::1]'].includes(location.hostname);
  if (local && !/[?&]sw\b/.test(location.search)) return; // keep local development free of cached files
  window.addEventListener('load', () => navigator.serviceWorker.register(new URL('../sw.js', import.meta.url).href).catch(() => {}));
}

// An open file handed over by the system (double-clicking a PDF with the installed app).
export function onLaunchFiles(fn) {
  if (!('launchQueue' in window)) return;
  window.launchQueue.setConsumer(async params => {
    if (!params.files || !params.files.length) return;
    try { fn(await params.files[0].getFile()); } catch { /* ignore */ }
  });
}

// The browser's own pinch zoom (double-tap zoom is off in the CSS) would scale the whole app and push the bars off screen.
// The document has its own zoom; everything else stays at its designed size.
export function lockPageZoom(surface = '#workspace') {
  for (const ev of ['gesturestart', 'gesturechange', 'gestureend']) document.addEventListener(ev, e => e.preventDefault(), { passive: false });
  document.addEventListener('wheel', e => { if ((e.ctrlKey || e.metaKey) && !e.target.closest?.(surface)) e.preventDefault(); }, { passive: false });
}
