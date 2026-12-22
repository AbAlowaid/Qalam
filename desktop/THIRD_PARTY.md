# Third-party acknowledgments

Warraq uses Tauri and its plugins, Wry, Tao, Rust, rusqlite and SQLite, rfd, tempfile, ZIP, BLAKE3 and other crates in the locked dependency graph. Run `node desktop/notices.mjs` after a Windows build to collect the exact versions, license expressions and root-level license notices into `src-tauri/target/release/THIRD-PARTY.txt`. This inventory includes build tools. Review the licenses before public distribution.

Shared, bundled editor components include PDF.js (Apache-2.0), PDF-lib (MIT), fontkit (MIT), JSZip (MIT or GPL), bidi-js (MIT), qrcode-generator (MIT), Leaflet (BSD-2-Clause) and Tesseract.js, its core and trained data (Apache-2.0). Retain the source notices, [Leaflet license](../vendor/leaflet/LICENSE) and [OCR notices](../vendor/ocr/NOTICE.md). The shared application also includes open-licensed fonts including IBM Plex, Amiri, Tinos and Arimo.

Microsoft Edge WebView2 Runtime is distributed by Microsoft under its own terms. NSIS and WiX build the installers. Node, Playwright and axe-core support development and testing.
