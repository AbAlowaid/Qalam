import { createRequire } from 'module';
const require = createRequire('/tmp/claude-1000/s/943202106052/scratchpad/deps/');
const { chromium } = require('playwright');
import { serve } from './server.mjs';
const { server, port } = await serve();
const browser = await chromium.launch({ executablePath: '/home/dxgam/.cache/ms-playwright/chromium-1248/chrome-linux64/chrome', args: ['--no-sandbox'] });
const page = await browser.newPage();
page.on('console', m => console.log('[console]', m.text())); page.on('pageerror', e => console.log('[pageerror]', e.message));
await page.goto(`http://localhost:${port}/tests/harness3.html`); await page.waitForFunction(() => window.ready);
const res = await page.evaluate(u => window.run(u), process.argv[2] || '/tests/samples/sample1.pdf');
for (const p of res) { console.log('--- page', p.n, 'shows(pdfjs)=', p.showCount, 'shows(tokens)=', p.tokenShowCount, 'colors', p.colors); console.log(JSON.stringify(p.fonts)); for (const b of p.blocks) console.log(JSON.stringify(b)); console.log(JSON.stringify(p.sample)); }
await browser.close(); server.close();
