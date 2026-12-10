# Warraq (وَرَّاق)

A PDF editor for Arabic and English that runs entirely in the browser. Files are never uploaded.

## Run it

The app uses ES modules and loads fonts, so it must be served over http (double-clicking `index.html` will not work):

```
python3 -m http.server 8000
```

Then open http://localhost:8000. Any static host works (Vercel, Netlify, GitHub Pages, nginx); it must be served from the site root and over https for installing and offline use (localhost counts). On localhost the offline worker is off unless you add `?sw` to the address, so development never serves stale files.

## What it does

- Edit the document's own text: double-click it (or use the Text tool). The matching bundled font, size, color and line spacing are picked up automatically, and the original text is removed from the page content, not just covered.
- Add text: click empty space. Near existing text it continues that line or paragraph in the same font, size and baseline. Arabic and mixed Arabic/English text is shaped and ordered correctly, on screen and in the saved file.
- Draw, highlight / underline / strike through, shapes and symbols (rectangle, ellipse, triangle, line, arrow, check, cross, dot, dash), images, signatures (draw, type or upload). A filled rectangle also covers old content, so there is no separate Cover tool.
- Text inside shapes: double-click a shape (or press Enter, or tap it twice on a touch screen) and type. The text takes the same font, size, color and alignment controls as any text.
- Signatures typed with a choice of 12 handwriting fonts: six Latin and six Arabic, switched by a Latin / Arabic selector in the dialog.
- Links and QR codes: the Link tool draws a clickable area that becomes a real link in the saved PDF (addresses without `https://` get it). The same bar makes a QR code for the address, placed on the page as a picture-like object that stays sharp at any size.
- Find (`Ctrl+F`): matches in the document's text and your own text, highlighted on the page, with next and previous. Arabic matches ignore vowel signs, tatweel and alef / hamza / yeh / teh marbuta variants, and Arabic-Indic digits match ordinary digits.
- Print (`Ctrl+P` when nothing is selected to duplicate, or the printer button): prints the edited file; on phones it opens the PDF so the browser's own viewer can print it.
- Date stamps (Shapes, the calendar symbol): pick the day, the calendar (Gregorian or Hijri, Umm al-Qura), the format, the language (English or Arabic) and the digits (123 or ١٢٣). The day is picked in a themed calendar window that works for both calendars (Hijri follows Umm al-Qura month lengths), with month and year controls, a Today button and arrow-key navigation. The stamp is ordinary text; select it later to change any of these, or type over it to make it plain text.
- File name: click the name at the top to rename it. Until you do, the download is called `<name>-edited.pdf` (shown in muted type); once you type a name it is used as is and marked with an underline.
- Install it like an app: on iPhone or iPad open the site in Safari, tap Share, then Add to Home Screen; on Android and desktop Chrome or Edge use the Install app item (phone menu) or the address bar icon. Installed, it opens full screen, respects the notch and home bar, works offline after the first visit, and can be chosen to open PDF, Word, PowerPoint and Excel files where the system allows it. Browser pinch zoom is switched off for the app itself (the document has its own pinch zoom), so the bars never slip out of view.
- Page numbers: the "Page numbers" button opens a small window with a live preview: choose one of six positions, Latin (123) or Arabic-Indic (١٢٣) numerals, plain or "1 / N", a color and a size. The numbers are ordinary text; applying again replaces them, and the window has a Remove button. Undo works too.
- Page numbers can be fine-tuned on the page: click one and drag it to move just that number; double-click one (a note appears) and the next drag moves every page number together, keeping each one's place on its own page. Numbers are placed in the page's visible, upright space, so they stay correct on cropped and rotated pages.
- Right-click menu (mouse and trackpad only; phones keep their touch gestures): on text or an object it offers edit, cut, copy, paste, duplicate, order, rotate and delete; on empty page space it adds text or an image, pastes, selects all and offers page actions; on the desk it offers zoom and fit; on a thumbnail it offers the page actions. Arrow keys, Home, End, Enter and Esc work inside it.
- Crop: the crop button on a page's thumbnail (or the right-click menu) opens a window with a live preview, a draggable frame with eight handles, four margin fields in millimetres, "Fit to content", Reset, and a choice of this page or all pages. The page then shows, prints and saves only the cropped area (the saved file gets the matching MediaBox and CropBox); undo brings it back. The cropped-away content is hidden, not erased.
- Download: the main button saves a PDF at once. The arrow beside it offers Smaller file and Smallest file (large photos are re-encoded in the browser, text stays sharp), This page only, and "More options": file name, PDF / PNG / JPG, all pages / this page / a range such as `1-3, 5, 8-`, the compression level and, for pictures, 96, 150 or 300 dpi. Several pictures arrive as one zip.
- Several documents (desktop only): opening another file while one is open puts it in its own tab beside the first, each with its own undo history, zoom and place. Drag a tab along the strip to put it where you want (Alt + Left/Right does the same from the keyboard). Tabs show a dot when they hold unsaved changes and ask before closing; middle-click closes one, and the + button opens another file. Dropping a PDF on an open document offers "add its pages" or "open in a new tab". Phones and tablets keep a single document.
- Move tool (hand icon, second in the tool bar): drag with a finger or the mouse to move around the page. Nothing can be selected, placed or dragged while it is on, so a phone user can scroll freely without hitting an object by mistake. Pick Select to edit again.
- Symbols (check, cross, dot, dash, date) are sized like a rectangle: press, drag, release. The size follows the pointer and the proportions never change (the date scales its font size); a plain click still drops the usual size, and a finger drops it with a tap. Resizing a placed symbol by its handles also keeps its proportions.
- Choosing a page number shows a short note that a double-click, then a drag, moves all of them together.
- The options bar is never rebuilt when you move between pages or tabs; the document's own colors are updated in place and keep their room, so nothing jumps.
- Colors: every color row offers White, Green, Blue, Red and Black, then up to three round chips for the colors that stand out on the page you are looking at.
- Links on text: select a text and use its Link button to make it open an address when pressed in the saved PDF; it can be underlined and tinted at the same time.
- Duplicate a page from its thumbnail. Dropping a PDF on an open document adds its pages at the end; dropping a picture places it on the page.
- Move around: hold `Shift` and drag anywhere, even over text (or drag the desk beside the page, or middle-drag), to pan with a little momentum. Shift is the only pan key, so it no longer constrains drags or extends a selection. `Ctrl` + wheel and the zoom keys zoom smoothly toward the pointer.
- Open other files: Word (.docx), PowerPoint (.pptx), Excel (.xlsx), CSV, plain text, Markdown and pictures open as editable pages, and are saved back as PDF. Paragraphs, lists, tables, pictures, headers and footers (Word), slide shapes and placeholders (PowerPoint) and cell values and fills (Excel) are carried over, right-to-left included. Layout is approximate: see the limits below.
- Select several things: hold Ctrl (or Cmd) and click, or drag a rectangle on empty page space. On a phone use the "Several" switch in the bar. The bar then changes font, size, color, alignment and so on for all of them at once, and they move, duplicate and delete together.
- `Ctrl+A` selects every text box you made; press it again to select all the text in the document. Changing the font or color then restyles the whole document's text. Text whose letters the PDF does not store (shown as unreadable) is left alone.
- Pictures: select one and choose "Remove background" in the bar. It works in the browser, has a strength slider, can also clear enclosed areas, and "Restore original" brings the picture back. Pasting a picture or text from another program places it on the page.
- Move, resize, rotate; snapping guides to text baselines, edges and centers; undo and redo (works from anywhere, including right after a toolbar click); copy, paste, duplicate (`Ctrl+C` then `Ctrl+V` or `Ctrl+P`).
- Fonts: 16 bundled families (grouped Latin and Arabic) plus "Add a font from a file..." for your own TrueType fonts, which are embedded in the saved PDF and also used to match PDFs that name them.
- Pages: thumbnails, rotate, delete, reorder (drag or Alt+Arrow), blank page, append pages from another PDF.
- English and Arabic interface (right-to-left), light and dark theme, keyboard access, touch sizes.
- Phone layout: one slim top bar (pages, name, undo, redo, download, menu with open, zoom, theme and language), a single scrolling options row, the tools along the bottom, and the page number floating over the document. Alignment, direction and line spacing sit under a "Paragraph" button so the options stay on one row.

## Keyboard

`V` select, `T` text, `P` draw, `H` highlight, `R` shapes, `I` image, `S` sign, `L` link, `Ctrl+F` find.
`Ctrl+Z` / `Ctrl+Y` undo and redo, `Ctrl+D` duplicate, `Ctrl+C` / `Ctrl+V` copy and paste, `Ctrl+P` paste the copied object again (duplicates the selection when nothing was copied), `Ctrl+A` select your text, again for all text, `Ctrl+S` download, `Ctrl+O` open,
`Enter` edit the selected text, `Esc` finish, `Delete` or `Backspace` remove, arrow keys nudge (Shift for 10), `Ctrl` + click add to the selection.
`Ctrl+B` / `Ctrl+I` / `Ctrl+U` bold, italic, underline, `Ctrl+]` / `Ctrl+[` bring to front or send to back, `Ctrl+=` / `Ctrl+-` zoom, `Ctrl+0` fit width, `Ctrl+1` fit page, `Shift` + drag pan. Press `?` (or the keyboard icon in the top bar) for the full list.

On touch screens: tap to select, tap selected text again to edit, drag a selected object to move it, drag empty page space to scroll, pinch with two fingers to zoom.

## Known limits

- Password-protected PDFs are refused with a message (remove the password first).
- Some PDFs do not store the Unicode letters of certain glyphs (seen with fully voweled Arabic made by some generators). That text is flagged as unreadable: it can be retyped or deleted but not restyled in place.
- Only TrueType fonts (.ttf) can be added; OpenType files with CFF outlines are refused with a message.
- Fonts added from files last until the tab is closed.
- Background removal assumes a fairly plain backdrop; photos with busy backgrounds need a high strength or will keep parts of it.
- Rotated text on the page cannot be edited in place; draw a filled rectangle over it and type over that.
- Converted Word and PowerPoint files are approximate: each paragraph keeps one style (the one used most), so a bold word inside a sentence becomes plain; fonts that are not bundled are replaced by the closest family, so line breaks can move. Old binary formats (.doc, .ppt, .xls), OpenDocument and RTF are not read; save them as .docx, .pptx, .xlsx or PDF first. Charts, SmartArt and equations in Office files are skipped.
- Arabic PDFs made by Chrome / Skia store some letters in an unusual order or without names; the editor repairs joined letter pairs, vowel signs and numbers on read. Lines whose letters the file does not name are flagged as unreadable instead of being edited into a damaged copy.
- Edited paragraphs do not push the content below them down.
- A PDF font that is not bundled or added is mapped to the closest family by name and flags (serif, mono, bold, italic, Arabic style).

## Tests

`tests/` holds Playwright scripts (`gate.mjs` clicks every control, `feat1.mjs` / `feat2.mjs` cover selection, clipboard, delete, undo, background removal, fonts; `mobile1.mjs` and `tap.mjs` cover touch; `fonts1.mjs` exports every font; `feat3.mjs` shapes, links, QR and signature fonts; `feat4.mjs` find and print; `feat5.mjs` page numbers; `conv1.mjs` / `conv2.mjs` open Word, PowerPoint, Excel, CSV and Markdown; `arabic1.mjs` Arabic text read-back and editing; `e2e*.mjs` cover editing and export) and a tiny static server. They expect Playwright and Chromium to be installed.

`feat6.mjs` covers the opening theme, date stamps, renaming, phone wording, the install files and offline start.

Bundled libraries live in `vendor/` (pdf.js, pdf-lib, fontkit, bidi-js, JSZip, qrcode-generator); fonts in `fonts/` are open-licensed (SIL OFL or Apache).
