"""Reads exported PDFs with independent libraries and checks the text they return.

Usage: check-pdf.py sample.pdf   (needs pypdf, pypdfium2 and pymupdf)
"""
import sys
import unicodedata

import pypdf
import pypdfium2
import pymupdf

ARABIC = ["بِسْمِ اللَّهِ الرَّحْمَٰنِ", "هذا نصٌّ عربيّ لا يُكسر", "حروف نستعليق ونسخ"]
ENGLISH = ["Office affine text: fi, AV, Tomorrow.", "Segoe UI Variable", "Bahnschrift 0123"]

path = sys.argv[1]
reader = pypdf.PdfReader(path, strict=True)
assert reader.metadata.title == "عيّنة Sample"
assert reader.metadata.author == "وَرَّاق"
assert reader.trailer["/Root"]["/Lang"] == "ar"
texts = {
    "pypdf": reader.pages[0].extract_text(),
    "pdfium": pypdfium2.PdfDocument(path)[0].get_textpage().get_text_range(),
    "mupdf": pymupdf.open(path)[0].get_text(),
}
# Two marks on one letter may come back in either order. Unicode calls these equal.
nfc = lambda s: unicodedata.normalize("NFC", s)
failed = [
    (k, s) for k, t in texts.items() for s in ARABIC + ENGLISH if nfc(s) not in nfc(t)
]
# Searching must find Arabic words where they are drawn.
for needle in ["نصٌّ", "تقرير", "Warraq"]:
    if not pymupdf.open(path)[0].search_for(needle):
        failed.append(("search", needle))
if failed:
    sys.exit(ascii(failed) + "\n" + ascii(texts))
print("text ok in", ", ".join(texts))
