# Warraq native Windows preview

This is the standalone Windows desktop target. Rust owns the event loop and document state. The UI uses Win32, Windows Rich Edit, GDI and Windows.Data.Pdf. No browser runtime, JavaScript, Node installation or local server is required to run it. The earlier Tauri suite remains separate while editor features migrate.

Build on Windows with stable Rust MSVC and the Windows SDK. From this directory run

```powershell
cargo build --locked --release
.\target\release\warraq-native.exe --ar
cargo test --locked --release
cargo clippy --locked --all-targets -- -D warnings
powershell.exe -NoProfile -ExecutionPolicy Bypass -File smoke.ps1
```

Use --en or --ar before file paths to override Windows UI language. Drop files on the window or press Ctrl+O. Ctrl+N creates plain text and Ctrl+Shift+N creates a grid. Ctrl+S saves, Ctrl+Shift+S chooses a location, Ctrl+Tab cycles documents and Ctrl+W closes a tab. Double-click or press F2 to edit a cell. Enter commits and Escape cancels.

## Data safety

- Midad edits UTF-8 TXT and Markdown as plain text. Daftar edits CSV and TSV as literal values. Editable files are limited to 8 MiB. Saving can normalize quoting and mixed line endings. Keep originals when exact bytes matter. Opening delimited text in other software may execute formulas.
- Saves use a temporary file in the destination folder. The app checks existing content before replacing it. Concurrent writes during the final check and rename remain possible.
- Recovery writes unencrypted snapshots to %LOCALAPPDATA%\WarraqNative\Recovery at 15-second intervals. Recovered tabs require a new save location. Declining recovery leaves drafts on disk. Save or explicitly discard a recovered tab to clear its draft.
- Use File for rich text (text-only RTF subset) and editable text slides (.minbar). Slides support adding, duplicating, deleting, reordering and presenting with F5. Use Data to opt into arithmetic and aggregate formulas. Files retain the original formula strings.
- Qalam uses the Windows PDF renderer. The Pages menu can rotate, extract, move or remove a page in a new file. Page removal is unsuitable for secure redaction. Complex, encrypted and signed files may be rejected.
- Word, PowerPoint and Excel previews extract text and stored values. Edit text copy creates a separate document, deck or current worksheet. Ctrl+E creates a new Office file using text or literal cell values. These conversions omit styling and embedded objects. Ctrl+P prints the current text view. Existing .warraq projects require the earlier suite.
- Recent file paths and language are stored under %LOCALAPPDATA%\WarraqNative. The Recent menu clears the list. The separate per-user preview installers target %LOCALAPPDATA%\WarraqNative\bin. Choose one installer. Run package.ps1 after a locked build to generate the ZIP, NSIS and MSI packages using cached NSIS and WiX tooling.

## Release gates

Before replacing the existing desktop application, complete editor fidelity and project interoperability, printing coverage, preferences and accessibility. Audit native callbacks and file handling, test recovery across upgrades, benchmark large files, verify touch and DPI changes and validate signed packaging. No public release has been made.
