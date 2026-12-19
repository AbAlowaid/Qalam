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
