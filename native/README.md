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
- PDF pages use the Windows renderer. Word, PowerPoint and Excel previews extract text, including stored spreadsheet values. They omit styling, embedded objects and formula recalculation. All four previews are read-only. This build cannot open .warraq projects. Keep the previous suite for these workflows.

## Release gates

Before replacing the existing desktop application, implement editable PDF, rich text, formula and presentation models, interoperable project import, export, print, preferences and accessibility parity. Audit native callbacks and file handling, test recovery across upgrades, benchmark large files, verify touch and DPI changes, complete license notices and verify signed packaging. No public release has been made.
