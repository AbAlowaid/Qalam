// Consent for features that contact a third party. Everything else in Warraq runs on the device;
// anything that does not must say so first, name who receives what, and be easy to withdraw.
// The choice is remembered per feature in this browser only.
import { el } from './util.js';
import { dialog } from './ui-kit.js';
import { icon } from './icons.js';
import { t } from './i18n.js';

const KEY = id => 'warraq.consent.' + id;

// What each online feature talks to. Add an entry here before shipping any new one.
export const ONLINE_FEATURES = {
  streetmap: {
    icon: 'pin',
    name: () => t('Street map', 'خريطة الشوارع'),
    provider: 'OpenStreetMap',
    policy: 'https://osmfoundation.org/wiki/Privacy_Policy',
    intro: () => t('Street maps are drawn from OpenStreetMap, a community-run service. To show one, your browser asks OpenStreetMap’s servers for small map pictures.', 'تُرسم خرائط الشوارع من OpenStreetMap، وهي خدمة يديرها مجتمع من المتطوعين. ولعرضها يطلب متصفحك صوراً صغيرة للخريطة من خوادمها.'),
    sends: () => [
      t('Your IP address, as with any website you visit', 'عنوان IP الخاص بك، كأي موقع تزوره'),
      t('Which part of the world you are looking at', 'الجزء من العالم الذي تعرضه على الخريطة'),
      t('This site’s address, without the page or file', 'عنوان هذا الموقع، دون الصفحة أو الملف'),
    ],
    stays: () => [
      t('Your spreadsheet, its values and its file name', 'جدولك وقيمه واسم ملفه'),
      t('The exact coordinates and labels in your cells', 'الإحداثيات والتسميات الدقيقة في خلاياك'),
    ],
    library: () => t('The map library, Leaflet, is open source and bundled with Warraq, so it runs on your device.', 'مكتبة الخرائط Leaflet مفتوحة المصدر ومضمّنة مع وَرَّاق، فتعمل على جهازك.'),
  },
  // Turns place names into coordinates. Each place you select is sent to the service as text, one at a time.
  geocode: {
    icon: 'pin',
    name: () => t('Look up coordinates', 'البحث عن الإحداثيات'),
    provider: 'OpenStreetMap Nominatim',
    policy: 'https://osmfoundation.org/wiki/Privacy_Policy',
    action: () => t('Allow and look up', 'السماح والبحث'),
    intro: () => t('To find a latitude and longitude, Daftar asks OpenStreetMap’s search service (Nominatim) about each place name you select, one at a time and at a polite pace. Results are written into your sheet.', 'للعثور على خط العرض وخط الطول، يسأل دفتر خدمة البحث في OpenStreetMap (Nominatim) عن كل اسم مكان تحدده، واحداً تلو الآخر وبوتيرة هادئة. تُكتب النتائج في جدولك.'),
    sends: () => [
      t('The text of each place name you select, and nothing else from your sheet', 'نص كل اسم مكان تحدده، ولا شيء آخر من جدولك'),
      t('Your IP address, as with any website you visit', 'عنوان IP الخاص بك، كأي موقع تزوره'),
      t('This site’s address, without the page or file', 'عنوان هذا الموقع، دون الصفحة أو الملف'),
    ],
    stays: () => [
      t('The rest of your spreadsheet, its values and its file name', 'بقية جدولك وقيمه واسم ملفه'),
      t('Places you did not select', 'الأماكن التي لم تحددها'),
    ],
    library: () => t('Nothing is loaded from the network: the request is made by Daftar itself. At most 50 places are looked up at a time.', 'لا يُحمَّل شيء من الشبكة: يرسل دفتر الطلب بنفسه. يُبحث عن 50 مكاناً كحد أقصى في كل مرة.'),
  },
  // Currency conversion rates, saved on the device so they can be used offline afterwards.
  rates: {
    icon: 'currency',
    name: () => t('Exchange rates', 'أسعار الصرف'),
    provider: 'ExchangeRate-API',
    policy: 'https://www.exchangerate-api.com/terms',
    action: () => t('Allow and get rates', 'السماح وجلب الأسعار'),
    intro: () => t('To fill a table of exchange rates, Daftar asks ExchangeRate-API’s free open service for the latest daily rates of one currency. The rates are then saved on your device, so you can insert them again offline.', 'لملء جدول أسعار الصرف، يطلب دفتر من خدمة ExchangeRate-API المفتوحة المجانية أحدث الأسعار اليومية لعملة واحدة. تُحفظ الأسعار بعد ذلك على جهازك، فيمكنك إدراجها مجدداً دون اتصال.'),
    sends: () => [
      t('The three-letter code of the currency you chose, such as SAR', 'رمز العملة المكوّن من ثلاثة أحرف الذي اخترته، مثل SAR'),
      t('Your IP address, as with any website you visit', 'عنوان IP الخاص بك، كأي موقع تزوره'),
      t('This site’s address, without the page or file', 'عنوان هذا الموقع، دون الصفحة أو الملف'),
    ],
    stays: () => [
      t('Your spreadsheet, its values and its file name', 'جدولك وقيمه واسم ملفه'),
      t('Which cells you insert the rates into', 'الخلايا التي تدرج فيها الأسعار'),
    ],
    library: () => t('Nothing is loaded from the network: the request is made by Daftar itself.', 'لا يُحمَّل شيء من الشبكة: يرسل دفتر الطلب بنفسه.'),
  },
};

const read = id => { try { return localStorage.getItem(KEY(id)); } catch { return null; } };
export const hasConsent = id => !!read(id);
export function grantConsent(id) { try { localStorage.setItem(KEY(id), String(Date.now())); } catch { /* storage blocked: asked again next time */ } }
export function revokeConsent(id) { try { localStorage.removeItem(KEY(id)); } catch { /* ignore */ } }
export const grantedConsents = () => Object.keys(ONLINE_FEATURES).filter(hasConsent);

const list = items => el('ul', { class: 'consent-list' }, ...items.map(x => el('li', { text: x })));

// Resolves true when the feature may go online: already agreed, or the user agrees now.
export function requestConsent(id) {
  if (globalThis.warraqDesktop?.offline) {
    dialog({ title: t('Offline', 'دون اتصال'),
      body: el('p', { text: t('Online tools are blocked in Warraq settings.', 'الأدوات المتصلة بالإنترنت محظورة في إعدادات وَرَّاق.') }),
      buttons: [{ label: t('Close', 'إغلاق') }] });
    return Promise.resolve(false);
  }
  const f = ONLINE_FEATURES[id];
  if (!f) return Promise.resolve(false);
  if (hasConsent(id)) return Promise.resolve(true);
  return new Promise(resolve => {
    const remember = el('input', { type: 'checkbox', checked: true, id: 'consentRemember' });
    const body = el('div', { class: 'consent' },
      el('p', { text: f.intro() }),
      el('h3', { text: t('What ' + f.provider + ' receives', 'ما تتلقاه ' + f.provider) }), list(f.sends()),
      el('h3', { text: t('What stays on your device', 'ما يبقى على جهازك') }), list(f.stays()),
      el('p', { class: 'consent-note' }, f.library(), ' ', el('a', { href: f.policy, target: '_blank', rel: 'noopener noreferrer', text: t(f.provider + ' privacy policy', 'سياسة الخصوصية لدى ' + f.provider) })),
      el('label', { class: 'consent-remember', for: 'consentRemember' }, remember, el('span', { text: t('Remember my choice on this device. You can withdraw it in Settings.', 'تذكّر اختياري على هذا الجهاز. يمكنك سحبه من الإعدادات.') })));
    dialog({
      icon: 'shield', title: t('Online feature: ', 'ميزة تحتاج الإنترنت: ') + f.name(), body,
      buttons: [{ label: t('Cancel', 'إلغاء') }, { label: f.action ? f.action() : t('Allow and open', 'السماح والفتح'), primary: true, value: true, run: () => { if (remember.checked) grantConsent(id); } }],
      onClose: v => resolve(v === true),
    });
  });
}
