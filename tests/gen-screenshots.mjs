// Store screenshots for the install dialog (Chrome shows them when they are in the manifest): node tests/gen-screenshots.mjs [origin]
import { createRequire } from 'node:module';
const { chromium } = createRequire(import.meta.url)('playwright');
const origin = process.argv[2] || 'http://localhost:8098';
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
const shots = [
  ['assets/install-wide-1.jpg', '/', { width: 1280, height: 720 }, 1, 'light', 'en'],
  ['assets/install-wide-2.jpg', '/sheets/', { width: 1280, height: 720 }, 1, 'dark', 'ar'],
  ['assets/install-narrow-1.jpg', '/', { width: 390, height: 844 }, 2, 'light', 'ar'],
  ['assets/install-narrow-2.jpg', '/sheets/', { width: 390, height: 844 }, 2, 'dark', 'en'],
];
for (const [file, path, viewport, scale, theme, lang] of shots) {
  const ctx = await browser.newContext({ viewport, deviceScaleFactor: scale, serviceWorkers: 'block', hasTouch: viewport.width < 600 });
  await ctx.addInitScript(([t, l]) => { localStorage.setItem('qalam.theme', t); localStorage.setItem('qalam.lang', l); }, [theme, lang]);
  const page = await ctx.newPage(); await page.goto(origin + path); await page.waitForSelector('html:not(.boot)'); await page.waitForTimeout(700);
  await page.screenshot({ path: file, type: 'jpeg', quality: 82 }); await ctx.close();
}
await browser.close();
