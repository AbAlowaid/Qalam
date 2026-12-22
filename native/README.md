# Warraq for Windows, native

One Rust program with its own Direct2D interface. It needs no browser, WebView2, JavaScript or server. Four editors share its window, tabs, settings and recovery.

| Editor | Opens | Saves |
| --- | --- | --- |
| Qalam | PDF, PNG, JPEG, BMP, WebP | PDF |
| Daftar | XLSX, XLSM, ODS, CSV, TSV | XLSX, ODS, CSV, TSV |
| Midad | DOCX, DOCM, DOTX, RTF, TXT, Markdown, HTML | The same formats |
| Minbar | PPTX, PPSX, POTX, PPTM, PPSM, `.minbar` | PPTX |

## Build and test

Windows x64, stable Rust (MSVC) and the Windows SDK. From this directory:

```powershell
cargo build --locked --release
cargo test --locked --workspace --release
cargo clippy --locked --workspace --all-targets -- -D warnings
powershell -NoProfile -ExecutionPolicy Bypass -File smoke.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File package.ps1
```

`smoke.ps1` starts the release program in disposable profiles and drives it through UI Automation. It never touches your own profile. Set `WARRAQ_EXE` to test another copy, or pass `-Case word` to run one case.

`package.ps1` writes a ZIP, an NSIS setup and an MSI to `target\release\bundle`, and checks that each contains the exact program that was built. It uses NSIS and WiX from `%LOCALAPPDATA%\tauri`. Both installers are per user. Use one of them, not both. They add Warraq to "Open with" and do not change default programs.

## Your files

- Files are processed on this computer. The program makes no network requests. Links open in the default browser only when you follow them.
- Saving writes a temporary file beside the original and then replaces it. If another program changed the file, Warraq asks before overwriting.
- If saving in the original format would lose something, Warraq lists it first. Markup it does not understand in Office files is kept.
- Unsaved work is copied to `%LOCALAPPDATA%\WarraqNative\Recovery` every 15 seconds by default. These copies are not encrypted. They are removed when you save or discard the document.
- Settings, recent files and saved signatures are in `%LOCALAPPDATA%\WarraqNative`. Uninstalling keeps them.

## Limits

- Packages are unsigned, so Windows shows a warning. There is no automatic update.
- `.warraq` projects from the earlier desktop app are tied to a local key and do not open here. Export them to PDF or an Office format first.
- Macros never run. Saving a presentation, or saving a macro document as `.docx`, leaves them out.
- Qalam has no text recognition. Redaction over pictures or drawings turns that page into an image. "Cover" and cropping hide content without removing it. Some printed pages are sent as images of up to 300 dpi.
- Daftar has no map charts. ODS files lose charts, pictures, conditional formats, validation, sparklines and page setup. CSV and TSV keep one sheet's values.
- Midad does not track new edits or add comments. Shapes, charts and equations in Word files show as labelled boxes and are kept when saving.

See [ARCHITECTURE.md](ARCHITECTURE.md) for the code layout and [the verification log](../desktop/CHECKLIST.md) for measurements.
