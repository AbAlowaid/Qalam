# Qalam

A PDF editor for Arabic and English that runs entirely in the browser. Files are never uploaded.

## Run it

The app uses ES modules and loads fonts, so it must be served over http (double-clicking `index.html` will not work):

```
python3 -m http.server 8000
```

Then open http://localhost:8000. Any static host works (Vercel, Netlify, GitHub Pages, nginx).

## What it does

- Edit the document's own text: double-click it (or use the Text tool). The matching bundled font, size, color and line spacing are picked up automatically, and the original text is removed from the page content, not just covered.
- Add text: click empty space. Near existing text it continues that line or paragraph in the same font, size and baseline. Arabic and mixed Arabic/English text is shaped and ordered correctly, on screen and in the saved file.
- Draw, highlight / underline / strike through, shapes, arrows, images, signatures (draw, type or upload), cover boxes, marks (check, cross, dot, date).
- Select several things: hold Ctrl (or Cmd, or Shift) and click, or drag a rectangle on empty page space. On a phone use the "Several" switch in the bar. The bar then changes font, size, color, alignment and so on for all of them at once, and they move, duplicate and delete together.
- `Ctrl+A` selects every text box you made; press it again to select all the text in the document. Changing the font or color then restyles the whole document's text. Text whose letters the PDF does not store (shown as unreadable) is left alone.
- Pictures: select one and choose "Remove background" in the bar. It works in the browser, has a strength slider, can also clear enclosed areas, and "Restore original" brings the picture back. Pasting a picture or text from another program places it on the page.
- Move, resize, rotate; snapping guides to text baselines, edges and centers; undo and redo (works from anywhere, including right after a toolbar click); copy, paste, duplicate (`Ctrl+C` then `Ctrl+V` or `Ctrl+P`).
- Fonts: 16 bundled families (grouped Latin and Arabic) plus "Add a font from a file..." for your own TrueType fonts, which are embedded in the saved PDF and also used to match PDFs that name them.
- Pages: thumbnails, rotate, delete, reorder (drag or Alt+Arrow), blank page, append pages from another PDF.
- English and Arabic interface (right-to-left), light and dark theme, keyboard access, touch sizes.
- Phone layout: one slim top bar (pages, name, undo, redo, download, menu with open, zoom, theme and language), a single scrolling options row, the tools along the bottom, and the page number floating over the document. Alignment, direction and line spacing sit under a "Paragraph" button so the options stay on one row.

## Keyboard

`V` select, `T` text, `P` draw, `H` highlight, `R` shapes, `I` image, `S` sign, `W` cover, `M` marks.
`Ctrl+Z` / `Ctrl+Y` undo and redo, `Ctrl+D` duplicate, `Ctrl+C` / `Ctrl+V` copy and paste, `Ctrl+P` paste the copied object again (duplicates the selection when nothing was copied), `Ctrl+A` select your text, again for all text, `Ctrl+S` download, `Ctrl+O` open,
`Enter` edit the selected text, `Esc` finish, `Delete` or `Backspace` remove, arrow keys nudge (Shift for 10), `Ctrl` + click add to the selection.

On touch screens: tap to select, tap selected text again to edit, drag a selected object to move it, drag empty page space to scroll, pinch with two fingers to zoom.

## Known limits

- Password-protected PDFs are refused with a message (remove the password first).
- Some PDFs do not store the Unicode letters of certain glyphs (seen with fully voweled Arabic made by some generators). That text is flagged as unreadable: it can be retyped or deleted but not restyled in place.
- Only TrueType fonts (.ttf) can be added; OpenType files with CFF outlines are refused with a message.
- Fonts added from files last until the tab is closed.
- Background removal assumes a fairly plain backdrop; photos with busy backgrounds need a high strength or will keep parts of it.
- Rotated text on the page cannot be edited in place; cover it and type over it.
- Edited paragraphs do not push the content below them down.
- A PDF font that is not bundled or added is mapped to the closest family by name and flags (serif, mono, bold, italic, Arabic style).

## Tests

`tests/` holds Playwright scripts (`gate.mjs` clicks every control, `feat1.mjs` / `feat2.mjs` cover selection, clipboard, delete, undo, background removal, fonts; `mobile1.mjs` and `tap.mjs` cover touch; `fonts1.mjs` exports every font; `e2e*.mjs` cover editing and export) and a tiny static server. They expect Playwright and Chromium to be installed.

Bundled libraries live in `vendor/` (pdf.js, pdf-lib, fontkit, bidi-js); fonts in `fonts/` are open-licensed (SIL OFL or Apache).
