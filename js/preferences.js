// Refresh a restored page and other open tools without reloading a document.
export function followPreferences(language, theme) {
  function refresh() {
    let lang, mode;
    try {
      lang = localStorage.getItem('qalam.lang');
      mode = localStorage.getItem('qalam.theme');
    } catch { return; }
    const root = document.documentElement;
    if (['light', 'dark'].includes(mode) && mode !== root.dataset.theme) theme(mode);
    if (['en', 'ar'].includes(lang) && lang !== root.lang) language(lang);
  }
  addEventListener('pageshow', refresh);
  addEventListener('storage', e => {
    if (e.key === 'qalam.lang' || e.key === 'qalam.theme') refresh();
  });
}

// Reveal the page only once the fonts its first screen uses have arrived (or after a short cap), so text never
// visibly re-renders from a fallback face into the interface face. Safe when fonts are already cached.
export function revealWhenFontsReady(cap = 1500) {
  const root = document.documentElement;
  const done = () => root.classList.remove('boot');
  const fonts = document.fonts;
  if (!fonts || !fonts.ready) return done();
  const settle = new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(() => fonts.ready.then(resolve, resolve))));
  Promise.race([settle, new Promise(resolve => setTimeout(resolve, cap))]).then(done, done);
}
