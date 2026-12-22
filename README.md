# Warraq (وَرَّاق)

For the Windows desktop build, see [installation, local project safety and development](desktop/README.md) and [the verification log](desktop/CHECKLIST.md). The web version still runs independently.

Office tools that read Arabic properly. Warraq is a set of editors for PDF files, spreadsheets, documents and slides, built for Arabic and English together. Everything runs in the browser and files are never uploaded.

| Tool | Name | Opens | Status |
| --- | --- | --- | --- |
| PDF editor | **قلم · Qalam** (`/pdf/`) | .pdf, and Word, PowerPoint and Excel files as editable pages | Live |
| Spreadsheets | **دفتر · Daftar** (`/sheets/`) | .xlsx, .csv, .tsv | Live |
| Documents | **مداد · Midad** (`/midad/`) | .docx, .txt, .html | Live |
| Presentations | **منبر · Minbar** (`/minbar/`) | .pptx, .ppsx, text outlines | Live |

The home page (`/`) opens local files in the appropriate editor. All the start pages share the Warraq wordmark, typography and layout. Qalam uses red accents, Daftar green, Midad blue and Minbar amber. Theme and language changes carry across open tabs. Daftar lets you search, rename and duplicate recent spreadsheets on this device.


## Run it

The apps use ES modules and load fonts, so they must be served over http (double-clicking `index.html` will not work):

```
node tests/server.mjs 8099      # or: python3 -m http.server 8000
```

Then open http://localhost:8099. Any static host works (Vercel, Netlify, GitHub Pages, nginx); serve from the site root and over https for installing and offline use (localhost counts). On localhost the offline worker is off unless you add `?sw` to the address, so development never serves stale files. `vercel.json` sets `trailingSlash` so `/pdf` and `/sheets` always resolve with their folder.

After adding or removing files, refresh the offline cache list with `node tests/gen-precache.mjs`.

## Layout

```
index.html, css/platform.css, js/platform.js   Warraq home page
css/warraq.css                                  shared tokens, fonts, buttons, menus, dialogs
pdf/index.html + js/, css/app.css               Qalam (PDF editor)
sheets/                                         Daftar (spreadsheet)
minbar/                                         Minbar (presentations)
  js/model.js, render.js, editor.js, stage.js   deck model, slide drawing, editing and history, the stage with handles and direct typing
  js/pptx-read.js, pptx-write.js, files.js      .pptx reader and writer, outlines, printing
  js/present.js, sorter.js, inspector.js        the show, slide panel, format panel
midad/                                          Midad (word processor)
  js/model.js, docx-read.js, docx-write.js      document model, .docx reader and writer (DOM-light, tested in the browser)
  js/editor.js, layout.js, tables.js            editing, history, pages and zoom, tables
  js/engine/                                    DOM-free spreadsheet engine (runs in Node too)
  js/*.js                                       canvas grid, editor, menus, dialogs, charts
vendor/, fonts/, icons/                         shared libraries, fonts and icons
```

## Midad (مداد): the word processor

- **Word files**: opens and saves .docx. Paragraph and heading styles, direction and alignment of each paragraph, fonts and sizes, bold, italic, underline, strikethrough, super and subscript, colours and highlights, links, bulleted and numbered lists (including Arabic letter numbering), tables (merged cells, shading, borders), pictures, page breaks, page size and margins, a plain header and footer, and page numbers. Plain text and web pages open as documents too, and a document downloads as .docx, .html or .txt. Printing and PDF go through the browser's print dialog.
- **Arabic and English together**: each paragraph takes its direction from its own text, or you can set it. Right-to-left documents open with the right base direction and numbering. Find and replace can ignore diacritics and letter variants (alef forms, ta marbuta, ya). Hijri dates, Arabic-Indic digits, tatweel and the marks palette are in the Insert and Tools menus.
- **Pages on screen**: the page is a real size (A4, A5, A3, Letter, Legal, any margins) whatever the zoom. Zoom with Ctrl and the wheel, pinch, the status bar or Ctrl plus and minus; the point under the cursor stays put. Phones use a web layout that follows the screen width.
- **Right-click and pictures**: right-click (or long-press a picture) for cut, copy, paste, quick formatting, styles, links, table actions and picture actions; Shift plus right-click keeps the browser's own menu. A selected picture has eight resize handles (corners keep proportions), a toolbar for wrapping, size reset, replace and delete, and can be dragged to another place as one undo step.
- **Headers and footers like Word**: double-click the top or bottom margin of a page, or use Insert, to type into it in place with bold, italic, underline, alignment, direction and page number or count fields. A tall header or footer pushes the text away from the edge.
- **Tables**: drag a column border to resize, select cells and merge or split them, set vertical alignment per cell.
- **Also**: change case, a format painter, a headings outline, and selected text that stays readable on the white page in dark mode.
- **Local first**: documents autosave to the browser's IndexedDB and appear on the start screen. A save only counts for the edit it was made from. Document details keep the source file's own details apart from when you last edited and saved on this device.
- **What is not kept** when a .docx is opened is listed right after opening: comments, tracked changes, footnotes, equations, text boxes and shapes, pictures behind text, pictures in headers and footers, tab stops in headers and footers, columns and section changes.

Page breaks on screen are approximate. Blocks and table rows are moved whole to the next page, so a single paragraph taller than a page runs past the page edge, and Word or LibreOffice may break pages in slightly different places. Layout is checked by reopening exports, not by comparing against Word.

## Minbar (منبر): presentations

- **PowerPoint files**: opens and saves .pptx (and opens .ppsx and .potx). Text with runs, sizes, colours and fonts, bullets and numbering, paragraph direction, shapes with fill, outline and rotation, lines and arrows, tables with merged cells, pictures with cropping, speaker notes, slide backgrounds, transitions, hidden slides and slide numbers. Text outlines (.txt, .md) become a deck. A deck prints, or saves as PDF, through the browser's print dialog, one slide per page.
- **Right to left that works**: a deck has a direction. Layouts, columns, bullets and the slide number follow it, and switching it mirrors the slide in one undo step. Each paragraph still takes its own direction from its text. Templates (pitch, lesson, report, event) are written in Arabic or English rather than translated.
- **Editing**: click to select, drag to move, corner handles resize (Shift keeps proportions), a handle rotates, guides snap to other objects and the slide centre, arrow keys nudge, and a drag is one undo step that Escape cancels. Type straight into a placeholder or double-click any text; right-click for cut, copy, paste, order, align and table actions. Slides reorder by dragging a thumbnail or with Alt plus the arrow keys.
- **Format panel**: arrange, fill, outline, opacity, shadow, picture crop and mask, table options, slide layout, background and transition, and deck theme, colours, fonts, size (16:9, 16:10, 4:3), direction and footer.
- **Charts**: insert column, bar, line, pie and doughnut charts with editable categories, series, colours, titles and legends. Compatible PowerPoint charts retain their cached values, and a saved PPTX includes an editable chart and its embedded Excel workbook. Chart styling, axis formatting and layouts may differ from the original.
- **Presenting**: F5 starts the show, Shift+F5 from this slide. Arrow keys follow the deck direction, hidden slides are skipped, and there are a laser pointer, a pen, a black or white screen, speaker notes and a timer. Taps and swipes work on phones. Transitions are skipped under reduced motion.
- **Local first**: decks autosave to the browser's IndexedDB and appear on the start screen. A save only counts for the edit it was made from. Nothing is sent anywhere.
- **Import fidelity**: individual table-cell formatting, multiple slide masters, inherited placeholder formatting, linear shape gradients, and rotation and flips are preserved. The import notice reports unsupported charts (including combination or 3D charts and charts without usable cached data), SmartArt, animations, audio and video, embedded objects, non-linear shape gradients and picture fills, vertical text, bent connectors drawn as straight lines, and unsupported picture formats. Old .ppt, .pps, Keynote and OpenDocument presentations are refused with an explanation.

Fidelity is checked by reopening exports with python-pptx and lxml and by importing files that python-pptx wrote. It has not been compared against Microsoft PowerPoint, LibreOffice Impress or Keynote, so expect small differences in text wrapping and spacing in those programs.

## Daftar (دفتر): the spreadsheet

- **Excel files**: opens and saves .xlsx with formulas (shared and array formulas), styles with theme colours, number formats, merges, freeze panes, right-to-left sheets, conditional formats, data validation, hyperlinks, filters, defined names, charts and pictures. CSV and TSV import detect the delimiter and the encoding (UTF-8, UTF-16 and Windows-1256 Arabic exports); sheets export to CSV, TSV and a lossless backup.
- **Formulas**: over 250 functions across math, statistics, text, logic, lookup, date and time, financial and information, including the modern ones (`XLOOKUP`, `FILTER`, `SORT`, `UNIQUE`, `SEQUENCE`, `LET`, `LAMBDA`, `MAP`, `REDUCE`). Array results spill into neighbouring cells, edits recalculate only what depends on them, and circular references are reported. Formulas are written, copied, filled and shifted by rewriting their references in place.
- **Arabic and Hijri**: sheets can run right-to-left (column A on the right, mirrored scrolling and selection); text direction and alignment follow the text; Arabic-Indic digits are a number format; Hijri dates use the Umm al-Qura calendar (`HIJRI`, `HIJRIDATE`, `[$-hijri]` formats and a converter); `SPELLNUMBER` (also `تفقيط`) writes amounts in words in Arabic or English with SAR, AED, EGP, KWD, QAR, USD or EUR; `NETWORKDAYS.INTL(…, 7)` handles a Friday–Saturday weekend.
- **Editing**: virtual canvas grid for very large sheets, formula bar with name box, colour-coded references with click-to-insert, autocomplete and argument hints, fill handle with series (including Arabic month and day names), drag to move, multi-range selection, undo and redo for everything, find and replace (regex, all sheets), sort, filter by values or condition, remove duplicates, split text, named ranges, notes, links, checkboxes, dropdown lists, conditional formatting (rules, colour scales, data bars, icon sets), charts (column, bar, line, area, pie, donut, scatter), pictures, printing and PDF through the print dialog, a command palette (Ctrl+Shift+P) and the shortcuts from Excel and Google Sheets.
- **Local first**: documents autosave to the browser's IndexedDB, appear on the start screen with previews, and work offline once installed. Templates: monthly budget, invoice (with VAT, Hijri date and total in words), attendance, gradebook, loan calculator and project tracker.

The engine in `sheets/js/engine/` has no DOM dependency, so it can be tested from Node:

```js
import { Doc } from './sheets/js/engine/doc.js';
const d = new Doc(); const s = d.wb.sheets[0];
d.setInput(s, 0, 0, '10'); d.setInput(s, 1, 0, '=A1*2');
console.log(s.getCell(1, 0).v); // 20
```

## Qalam (قلم): the PDF editor

- Double-click existing text or tap twice on a phone. The editor keeps the baseline, size and color and looks for an editable font in the PDF. Finish with the check mark or Esc. Opening and closing a text block without changing it leaves the original intact. Select an edit and use Restore original to revert it.
- Try the three-page [AlUla field notes](assets/field-notes.pdf) from the welcome screen. The sample includes selectable Arabic and English text.
- For a scan, choose Read text and drag across the words. For an unreadable selection, open the review dialog. Compare the original image with the suggested text, correct it and apply or copy it. Recognition runs locally in a WebAssembly worker. The language data and engine download on first use, so first use requires a connection. Manual entry also works without recognition.
- Add text: click empty space. Near existing text it continues that line or paragraph in the same font, size and baseline. Arabic and mixed Arabic/English text is shaped and ordered correctly, on screen and in the saved file.
- Draw, highlight / underline / strike through, shapes and symbols (rectangle, ellipse, triangle, line, arrow, check, cross, dot, dash), images, signatures (draw, type or upload). Newly drawn and typed signatures keep editable colour, thickness and opacity. Uploaded and legacy image signatures stay as images. A filled rectangle also covers old content, so there is no separate Cover tool.
- Text inside shapes: double-click a shape (or press Enter, or tap it twice on a touch screen) and type. The text takes the same font, size, color and alignment controls as any text.
- Signatures typed with a choice of 12 handwriting fonts: six Latin and six Arabic, switched by a Latin / Arabic selector in the dialog.
- Links and QR codes: the Link tool draws a clickable area that becomes a real link in the saved PDF (addresses without `https://` get it). The same bar makes a QR code for the address, placed on the page as a picture-like object that stays sharp at any size.
- Find and replace with Ctrl+F or the phone menu. Search ignores Arabic vowel marks and tatweel and matches common alef, ya and kaf variants and Arabic-Indic digits. Replace All skips unreadable text and can be undone in one step.
- Print (`Ctrl+P` when nothing is selected to duplicate, or the printer button): preserves PDF page dimensions and requests actual size. Select matching paper and 100% scaling in the print dialog. Phones open the PDF in the browser viewer.
- Date stamps (Shapes, the calendar symbol): pick the day, the calendar (Gregorian or Hijri, Umm al-Qura), the format, the language (English or Arabic) and the digits (123 or ١٢٣). The day is picked in a themed calendar window that works for both calendars (Hijri follows Umm al-Qura month lengths), with month and year controls, a Today button and arrow-key navigation. The stamp is ordinary text; select it later to change any of these, or type over it to make it plain text.
- File name: click the name at the top to rename it. Until you do, the download is called `<name>-edited.pdf` (shown in muted type); once you type a name it is used as is and marked with an underline.
- Install it like an app: on iPhone or iPad open the site in Safari, tap Share, then Add to Home Screen; on Android and desktop Chrome or Edge use the Install app item (phone menu) or the address bar icon. Installed, it opens full screen, respects the notch and home bar, works offline after the first visit, and can be chosen to open PDF, Word, PowerPoint and Excel files where the system allows it. Browser pinch zoom is switched off for the app itself (the document has its own pinch zoom), so the bars never slip out of view.
- Page numbers: the "Page numbers" button opens a small window with a live preview: choose one of six positions, Latin (123) or Arabic-Indic (١٢٣) numerals, plain or "1 / N", a color and a size. The numbers are ordinary text; applying again replaces them, and the window has a Remove button. Undo works too.
- Page numbers can be fine-tuned on the page: click one and drag it to move just that number; double-click one (a note appears) and the next drag moves every page number together, keeping each one's place on its own page. Numbers are placed in the page's visible, upright space, so they stay correct on cropped and rotated pages.
- Right-click menu (mouse and trackpad only; phones keep their touch gestures): on text or an object it offers edit, cut, copy, paste, duplicate, order, rotate and delete; on empty page space it adds text or an image, pastes, selects all and offers page actions; on the desk it offers zoom and fit; on a thumbnail it offers the page actions. Arrow keys, Home, End, Enter and Esc work inside it.
- Crop: the crop button on a page's thumbnail (or the right-click menu) opens a window with a live preview, a draggable frame with eight handles, four margin fields in millimetres, "Fit to content", Reset, and a choice of this page or all pages. The page then shows, prints and saves only the cropped area (the saved file gets the matching MediaBox and CropBox); undo brings it back. The cropped-away content is hidden, not erased.
- Download: the main button saves a PDF at once. The arrow beside it offers Smaller file and Smallest file (large photos are re-encoded in the browser, text stays sharp), This page only, and "More options": file name, PDF / PNG / JPG, all pages / this page / a range such as `1-3, 5, 8-`, the compression level and, for pictures, 96, 150 or 300 dpi. Several pictures arrive as one zip.
- Several documents (desktop only): opening another file while one is open puts it in its own tab beside the first, each with its own undo history, zoom and place. Drag a tab along the strip to put it where you want (Alt + Left/Right does the same from the keyboard). Tabs show a dot when they hold unsaved changes and ask before closing; middle-click closes one, and the + button offers a blank page or another file. Dropping a PDF on an open document offers "add its pages" or "open in a new tab". Phones and tablets keep a single document.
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
- The font picker includes bundled Arabic and Latin families and accepts editable TrueType and OpenType/CFF files. Where supported, choose the device font option and grant access to look for a matching installed font. A document's embedded face is scoped to its source font resource.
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
- A PDF may store drawing instructions instead of readable characters. When recovering glyph sequences, the editor checks that shaping the proposed text reproduces the original glyphs. Some encodings and ligatures remain ambiguous. Verify spelling, numbers and vowel marks before saving, especially after OCR.
- Some PDF fonts are incomplete subsets, lack the character mapping or Arabic joining rules needed for new text, or restrict embedding. The editor uses a matching bundled or fallback face when needed. Import an editable font file to supply a missing font.
- Fonts added from files last until the tab is closed.
- Background removal assumes a fairly plain backdrop; photos with busy backgrounds need a high strength or will keep parts of it.
- Rotated text on the page cannot be edited in place; draw a filled rectangle over it and type over that.
- Converted Word and PowerPoint files are approximate: each paragraph keeps one style (the one used most), so a bold word inside a sentence becomes plain; fonts that are not bundled are replaced by the closest family, so line breaks can move. Old binary formats (.doc, .ppt, .xls), OpenDocument and RTF are not read; save them as .docx, .pptx, .xlsx or PDF first. Charts, SmartArt and equations in Office files are skipped.
- Saving tries to remove replaced text operators. Scans and some complex PDF layouts require a visual cover. Underlying text or images may remain accessible. Do not use these edits to redact confidential information.
- Edited paragraphs do not push the content below them down.


## Tests

Run `node tests/text-recovery.mjs` with Playwright and Chromium installed. You can set `CHROMIUM_PATH` to an existing Chromium executable. This test generates local PDF fixtures and checks Arabic glyph recovery, eight embedded Arabic fonts, Latin alternates, repeated edits, scan recognition, mobile replacement and undo.

`tests/` holds Playwright scripts (`gate.mjs` clicks every control, `feat1.mjs` / `feat2.mjs` cover selection, clipboard, delete, undo, background removal, fonts; `mobile1.mjs` and `tap.mjs` cover touch; `fonts1.mjs` exports every font; `feat3.mjs` shapes, links, QR and signature fonts; `feat4.mjs` find and print; `feat5.mjs` page numbers; `conv1.mjs` / `conv2.mjs` open Word, PowerPoint, Excel, CSV and Markdown; `arabic1.mjs` Arabic text read-back and editing; `e2e*.mjs` cover editing and export) and a tiny static server. They expect Playwright and Chromium to be installed.

`feat6.mjs` covers the opening theme, date stamps, renaming, phone wording, the install files and offline start.

Bundled libraries live in `vendor/` (pdf.js, pdf-lib, fontkit, bidi-js, JSZip, qrcode-generator and [Tesseract](vendor/ocr/NOTICE.md)); fonts in `fonts/` are open-licensed (SIL OFL or Apache).
