(() => {
  const html = document.documentElement;
  let lang, theme;
  try {
    lang = localStorage.getItem('qalam.lang');
    theme = localStorage.getItem('qalam.theme');
  } catch {}
  html.lang = ['ar','en'].includes(lang) ? lang : navigator.language.startsWith('ar') ? 'ar' : 'en';
  html.dir = html.lang === 'ar' ? 'rtl' : 'ltr';
  if (!['light','dark'].includes(theme)) theme = matchMedia('(prefers-color-scheme:dark)').matches ? 'dark' : 'light';
  html.dataset.theme = theme;
  html.style.backgroundColor = theme === 'dark' ? '#172226' : '#FBF8F1';
  document.title = html.lang === 'ar' ? 'وَرَّاق' : 'Warraq';
})();
