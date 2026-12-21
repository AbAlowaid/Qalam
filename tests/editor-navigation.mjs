import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { serve } from './server.mjs';

const { chromium } = createRequire(import.meta.url)('playwright');
const { server, port } = await serve();
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
const errors = [];
try {
  for (const mobile of [false, true]) {
    const context = await browser.newContext({
      locale: mobile ? 'ar' : 'en', colorScheme: mobile ? 'dark' : 'light', hasTouch: mobile,
      viewport: { width: mobile ? 320 : 1280, height: 760 }, serviceWorkers: 'block',
    });
    const p = await context.newPage();
    p.setDefaultTimeout(5000);
    p.on('pageerror', e => errors.push(e.message));
    for (const tool of ['pdf', 'sheets', 'midad', 'minbar']) {
      await p.goto('http://localhost:' + port + '/' + tool + '/');
      await p.locator('#emptyBlank,.w-actions .btn:not(.primary)').first().click();
      await p.waitForSelector('#app:is([data-view=editor],[data-state=ready])');
      if (tool === 'pdf') {
        if (mobile) {
          await p.tap('#moreBtn');
          await p.locator('#moreMenuBox .menu-item').filter({ hasText: 'اختصارات' }).tap();
        } else await p.keyboard.press('?');
        const search = p.locator('#keysSearch');
        await search.fill(mobile ? 'تَرَاجُع' : 'Undo');
        assert.equal(await p.locator('.keys-row:visible').count(), 1);
        await search.fill('xyzzy');
        assert(await p.locator('#keysEmpty').isVisible());
        await search.fill('');
        await p.keyboard.press('Escape');
        await p.waitForSelector('#keysDialog', { state: 'hidden' });
        continue;
      }
      if (mobile) {
        await p.tap('.compact-menu');
        await p.locator('.pop.menu .mi').first().tap();
      } else {
        const file = p.locator('.menubar .mb').first();
        await file.press('ArrowDown');
        await p.keyboard.press('ArrowRight');
        assert.equal(await p.locator('.menubar .mb').nth(1).getAttribute('aria-expanded'), 'true');
        await p.keyboard.press('ArrowLeft');
        await p.keyboard.press('End');
        assert(await p.locator('.pop.menu .mi:enabled').last().evaluate(el => document.activeElement === el));
        await p.keyboard.press('Escape');
        assert(await file.evaluate(el => document.activeElement === el));
        const dropdown = p.locator('.toolbar button.tb-drop:enabled:visible').first();
        await dropdown.press('Enter');
        await p.waitForSelector('.pop.menu .mi:focus');
        await p.keyboard.press('Escape');
        assert(await dropdown.evaluate(el => document.activeElement === el));
        await p.hover('.cmd-btn');
        await p.waitForSelector('.tip');
        await p.click('.cmd-btn');
        assert.equal(await p.locator('.tip').count(), 0);
      }
      const search = p.locator('.pal-input');
      await search.waitFor();
      assert(await p.locator('.palette').evaluate(el => el.scrollWidth <= el.clientWidth));
      const first = await search.getAttribute('aria-activedescendant');
      await search.press('ArrowDown');
      assert.notEqual(await search.getAttribute('aria-activedescendant'), first);
      await search.fill('xyzzy');
      assert.equal(await search.getAttribute('aria-activedescendant'), null);
      if (tool === 'sheets') {
        await search.fill('sumif');
        assert.match(await p.locator('.pal-list').innerText(), /SUMIF/);
      }
      await search.fill(mobile ? 'Keyboard shortcuts' : 'اِختصارات لوحة المفاتيح');
      assert.equal(await p.locator('.pal-item').count(), 1);
      await search.press('Enter');
      await p.waitForSelector('.dialog:not(.palette)');
      await p.keyboard.press('Escape');
      await p.waitForSelector('.veil', { state: 'hidden' });
      if (!mobile) {
        await p.keyboard.press('Control+Shift+p');
        await search.waitFor();
        await p.keyboard.press('Escape');
        await p.waitForSelector('.veil', { state: 'hidden' });
      }
    }
    console.log('PASS editor navigation and search', mobile ? 'Arabic touch' : 'English desktop');
    await context.close();
  }
  assert.deepEqual(errors, []);
} finally {
  await browser.close();
  server.close();
}
