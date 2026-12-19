# Working on Warraq

Warraq is an Arabic and English document platform. Before changing an interface, open the platform and both editors in the same browser profile. Compare the page you are changing against the other two at the same viewport size, language and theme.

## Shared identity

| Page | Route | Browser title in English | Browser title in Arabic | Icon | Accent in light and dark themes |
| --- | --- | --- | --- | --- | --- |
| Warraq | `/` | Warraq | وَرَّاق | `icons/warraq.svg` | Neutral ink |
| Qalam | `/pdf/` | Qalam · Warraq | قلم · وَرَّاق | `icons/qalam.svg` | `#BF3B24` and `#F07456` |
| Daftar | `/sheets/` | Daftar · Warraq | دفتر · وَرَّاق | `icons/daftar.svg` | `#1B7A53` and `#4CC38A` |
| Midad | `/midad/` | Midad · Warraq | مداد · وَرَّاق | `icons/midad.svg` | `#2D5FA8` and `#7FAEF0` |
| Minbar | `/minbar/` | Minbar · Warraq | منبر · وَرَّاق | `icons/minbar.svg` | `#B8620A` and `#F0A24A` |

- Use **وَرَّاق** in Arabic and **Warraq** in English. Preserve the diacritics. The shared caret and wordmark link to the platform. Place the localized tool name beside them on a tool's start screen.
- Give each editor a recognizable favicon and a localized title. An open document may replace the platform part of the title. Keep the tool name visible. Update both the initial HTML and any script that changes the title.
- Reuse `css/landing.css` for the start pages. It owns the 1080px content width, gutters, header height, wordmark, lead spacing, action sizing and mobile breakpoints. Fix a shared alignment issue there. Keep editor-specific controls in `css/app.css` or `sheets/css/daftar.css`.
- Reuse the paper, ink, line, focus, raised surface and accent tokens from `css/warraq.css`. Qalam maintains matching tokens in `css/app.css`. Check both themes when updating tokens. Keep imported document colors separate from interface colors.
- Use the bundled Plex UI fonts, Tinos for English display headings and Amiri for Arabic display headings. Leave space above and below Arabic diacritics. Avoid letter spacing and artificial italics in Arabic.
- Use simple line icons with consistent weight and clear accessible names. Use accent color for primary actions, selection and focus. Reserve stronger shadows for floating surfaces. Keep transitions short, honor reduced motion, and keep the active document still during toolbar updates.

## Language, navigation and layout

1. Read `qalam.lang` and `qalam.theme` before first paint. Set the document language, direction, theme, title and browser theme color. Use browser preferences when storage is absent. Reveal localized content as soon as it is ready and keep a fallback if initialization fails.
2. Register `followPreferences` from `js/preferences.js` for other tabs and browser history restoration. Rebuild text and labels without losing edits, duplicating listeners or changing a workbook's own sheet direction.
3. Translate all interface strings, including tooltips, error messages, empty states, keyboard help and accessible labels. Use `dir="auto"` for user text and isolate file names. Keep cell references and formulas readable left to right.
4. Use logical CSS properties. Mirror navigation arrows with the interface. Keep resize handles at their physical edges and calculate sheet coordinates with the sheet's RTL flag. On mobile, allow room for the keyboard, safe areas and larger touch targets.
5. Keep the document canvas separate from the editor chrome. Route editor zoom gestures to the canvas, preserve the point under the cursor or fingers and provide keyboard and visible zoom controls. Preserve normal browser zoom on the platform.
6. Make every action reachable by keyboard and touch. Keep focus visible, support Escape and return focus after dialogs. Keep overflow actions discoverable. Avoid intercepting typing, native text undo or composition in fields.

## Document integrity and performance

- Process user documents on the device. Keep dependencies and assets local.
- A feature that contacts a third party (map tiles, geocoding, fonts, analytics) must ask first. Register it in `ONLINE_FEATURES` in `sheets/js/consent.js` with its provider, what it receives and what stays local, and call `requestConsent(id)` before any request or script load. Send only what the feature needs, never cell contents or file names. Keep the library itself in `vendor/` with its license. Settings lists each allowed feature and can withdraw it. Test that nothing is requested before consent (see `tests/daftar-online.mjs`). Treat imported text, metadata, URLs, styles and chart values as untrusted. Use text nodes and validate attributes before generating SVG or HTML.
- Route changes through the editor's history. A drag produces one undo step. Use animation frames for previews, release pointer capture cleanly and cancel without committing. Avoid copying or recalculating a whole workbook for a geometry change.
- Keep source metadata, file timestamps, local edits and local saves distinct. Show unavailable metadata honestly. Test save, reload, browser Back, failed storage and rapid document switching. An earlier save must never mark a later edit as saved.
- Keep actual document dimensions independent of screen zoom. Verify exports by reopening them. Check mixed Arabic and English text, styles, formulas, sheet direction, charts, page sizes and rotation as applicable. Explain unsupported formats and any loss of fidelity.
- For a new tool, update the shared switcher in `js/tool-switcher.js` and add its route, localized tool entry, icon, manifest shortcut and file routing. Preserve existing routes and storage keys. Use the shared handoff in `sheets/js/store.js` and consume each file once.

## Verification

Serve the repository over HTTP with `node tests/server.mjs 8099`. Use Playwright with Chromium. The portable checks accept `CHROMIUM_PATH` when using a locally installed browser.

```sh
node tests/warraq.mjs
node tests/daftar-details.mjs
node tests/daftar-mobile.mjs
node tests/undo-redo.mjs
node tests/text-recovery.mjs
node tests/signature-tabs-print.mjs
node tests/engine.mjs
node tests/xlsx-compat.mjs
node tests/ods.mjs
node tests/bench-large.mjs --budget
node tests/daftar-save.mjs
node tests/daftar-pivot.mjs
node tests/daftar-sparkline.mjs
node tests/daftar-paste.mjs
node tests/daftar-touch.mjs
node tests/daftar-online.mjs
node tests/viewport.mjs
node tests/midad.mjs
node tests/midad-save.mjs
node tests/midad-docx.mjs
node tests/midad-edit.mjs
node tests/minbar.mjs
node tests/minbar-save.mjs
node tests/minbar-pptx.mjs
node tests/minbar-edit.mjs
git diff --check
```

`tests/minbar-pptx.mjs` also runs `tests/tools/check-pptx.py` on the exported file and imports files from `tests/tools/make-pptx.py` when `MIDAD_PYTHON` (or `python3`) has `lxml` and `python-pptx`. `tests/midad-docx.mjs` also runs `tests/tools/check-docx.py` on the exported file when `MIDAD_PYTHON` (or `python3`) has `lxml`; `python-docx` adds an independent reader. The engine, `.xlsx`, `.ods` and large-workbook checks need no browser. When you change calculation, sorting, row insertion or file import, run them and keep the large-workbook budget passing.

- Test the affected flows in English and Arabic, light and dark, desktop and touch. Compare header and action alignment at 320, 360, 768 and 1280px. Check narrow screens for clipped menus and page-level overflow. Verify the first visible frame after a cold load.
- Add regression coverage for new behavior. Check the console and network for errors. Explain what was tested and what remains unverified.
- When adding or moving shell assets, update `tests/gen-precache.mjs`, run `node tests/gen-precache.mjs`, and bump the cache version in `sw.js`. Check a fresh load and an offline reload.
- When publishing is requested, verify the production commit and run the platform checks with `WARRAQ_URL` pointing at the deployed origin.
