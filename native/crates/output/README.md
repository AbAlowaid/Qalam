# warraq-output

Prints and exports any `warraq_ui::editor::Pages` document.

```rust
pdf(pages, &meta)                       // every page at its own size
pdf_with(pages, &meta, &options)        // page range, layout, scaling and grey from the dialog
print(owner, title, pages, &options)    // vector print job, blocks until Windows accepts it
PrintDialog::new(title, current_page)   // call ui() every frame until it returns an action
printer::printers(), printer::capabilities(name)
```

All of it except `printer` must run on the UI thread, because `Pages` and Direct2D belong to it. The dialog reads printers on a worker thread and prints nothing itself.

## What PDF export guarantees

- Text, shapes, clips, dashes, group opacity, masks and gradients stay vectors. A page is `DIPs × 0.75` points, and `UserUnit` covers pages over 200 inches.
- TrueType fonts are subset and lose their hinting. CFF fonts are rewritten as CID-keyed. Variable fonts become Type 3 outlines with searchable text.
- Fonts whose license forbids embedding are drawn as curves, with an empty font that keeps the text searchable. The "no subsetting" bit embeds every glyph.
- Every code maps to exact characters. A letter with separate dots or marks is one composite glyph. In right-to-left runs each character has its own code, because PDFium and MuPDF reverse such text one character at a time.
- Repeated bitmaps are stored once. Photographs use JPEG (lossy). Other pictures and all transparency use lossless Flate.

## Limits

- A page that uses a Direct2D effect, blend mode, mesh or clamped bitmap brush is exported as a 240 dpi picture, so its text is not searchable.
- Gradients extend past their ends as a solid colour. Repeating and mirrored gradients are not reproduced.
- Emoji have one colour, as the painter draws them.
- There are no links, outlines, tags (PDF/UA) or PDF/A. Links need a new `Pages` method, for example `fn links(&self, page) -> Vec<(Rect, String)>`.
- Readers apply their own bidirectional rules to lines that mix Arabic and Latin, so word order there can differ between readers.
- Text must reach Direct2D with a glyph run description, as `TextLayout::draw` does. Otherwise it is drawn but cannot be searched.
- Printer margins are read once per printer from its default paper.

## Tests

`cargo test -p warraq-output` writes its files to `native/target/output-check`. It prints only to "Microsoft Print to PDF", into a file. Set `MIDAD_PYTHON` to a Python with `pypdf`, `pypdfium2` and `pymupdf` to check text in those readers. `tests/data/cff.otf` is a nine-glyph subset of Lato Bold (SIL Open Font License) converted to CFF.
