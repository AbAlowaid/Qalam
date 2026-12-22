# Warraq for Windows · وَرَّاق

> This describes the earlier WebView2 app in `src-tauri`. The current desktop app is the native one in [`native`](../native/README.md).

## Install or run

Warraq 0.1.0 is an unsigned x64 development build. Use the NSIS setup for a per-user installation under `%LOCALAPPDATA%\Warraq`. It places Warraq on the Start Menu and offers a desktop shortcut. It registers the project extension and advertises supported imports through Open With. Choose defaults in Windows Settings. The MSI is an alternative installer with the project association. Use one installer at a time.

Both installers carry the offline WebView2 runtime installer. The standalone `warraq.exe` uses the runtime already on the computer. All three use the same application data location under `%LOCALAPPDATA%\io.github.abalowaid.warraq`. Running without setup still creates local application data.

**Keep the original file and an exported copy.** Save creates a local editable `.warraq` project. The binary snapshot is authenticated using `project.key` in the application data directory. Deleting that file, removing application data during uninstall, or moving to another Windows profile without the key prevents opening those projects. Back up the application data securely along with your work. Authentication does not encrypt the contents. Use PDF, Office or Daftar backup export for exchange between devices. Imported documents can lose unsupported formatting, fonts, macros or object types on export. Covered PDF text may still be recoverable. See the individual editors' limitations in the root README.

## Workspace

- Start with a blank file, template, recent item or pinned item. Drop files on the window, use Open, or pass one or more paths on the command line. A second launch hands files to the running instance.
- Ctrl+N creates a document, Ctrl+O opens files, Ctrl+Tab cycles tabs and Ctrl+Shift+Tab cycles backwards. Drag a tab within its pinned group. Right-click for duplication, path actions, pinning or opening the saved version in another window.
- Ctrl+S saves a project or updates an opened Daftar backup. Ctrl+Shift+S chooses a new project location. Save a Copy leaves the active target unchanged. Export writes a separate PDF, XLSX, DOCX or PPTX. Other formats are available inside the corresponding editor. Ctrl+P prints through the editor.
- Ctrl+Shift+P searches commands. Ctrl+comma opens settings. F11 toggles fullscreen. Minbar uses F5 to present and Shift+F5 to start from the current slide. Escape exits the show. The optional second-display setting moves the presentation window to another monitor.
- Ctrl+W closes the document, Ctrl+Shift+W closes its window and Ctrl+Shift+T reopens a recently closed file. Reopening a discarded file reads the disk version. Switching live tabs keeps editor state. Reopening a closed tab or restoring a session initializes a fresh history.
- Recovery defaults to a local snapshot every 15 seconds while editing. Changes since the most recent completed snapshot may be lost in a crash. On restart the library offers recovery first. Keep a recovery copy until saving the recovered project or explicitly discarding it. A crash can leave a redundant recovery item. An ordinary restart restores remembered files in the primary window when enabled.
- Daftar's optional online tools retain their consent prompts. The desktop setting to block online tools prevents new requests through this consent flow. No remote frontend, analytics, updater or online fonts are required.

## Build and test

Use Windows x64, Rust stable MSVC, Visual Studio C++ Build Tools with a Windows SDK, WebView2 and Node 24. Run from the repository root. The build tools need network access for the first dependency and packaging tool downloads.

```powershell
npm ci
npx playwright install chromium
npm run web
# Run other commands from a second terminal.
npm run dev
npm test
npm run bench
npm run stage
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --all-features -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml --locked
cargo build --manifest-path src-tauri/Cargo.toml --release --locked
npm run native
npm run package
node tests/desktop.mjs "$env:LOCALAPPDATA\Warraq\warraq.exe"
```

Set `CHROMIUM_PATH` for an installed browser. For independent Office checks set `MIDAD_PYTHON` to Python with lxml, python-docx and python-pptx. Close other Warraq instances before native testing. Run in an interactive Windows desktop. The harness enables a temporary WebView2 debugging port, uses a disposable profile, controls the native save dialog, simulates offline mode and kills its own process to check recovery. Its test data is under the reported temporary directory and an isolated integration-tests subdirectory in app data. Debugging is never enabled by the application. Tests and generated files stay local.

Outputs under `src-tauri/target/release` include the executable, `bundle/nsis/*-setup.exe` and `bundle/msi/*.msi`. GitHub Actions builds on pull requests and manual dispatch. It uploads unsigned artifacts only. No credentials, release publication or automatic updater are configured. Distribution needs a signing identity, protected signing infrastructure, signed update metadata and a user-approved update source.

## Architecture and boundaries

The website still uses its original entry points. The stage script copies runtime directories to ignored `dist`, extracts inline bootstrap scripts for CSP and installs a desktop-only frame adapter. The desktop opens a local WebView2 page. Each tab mounts just its own editor. Inactive frames keep independent selections, scroll and undo state. The application unloads a frame on close. The memory cost increases with the number of live documents.

The shell in `workspace.js` owns tab state, dirty revisions, keyboard dispatch, settings, presentation controls and recovery scheduling. `native.js` holds the binary transport. `frame.js`, `qalam.js` and `sheets/js/desktop.js` adapt the shared editing engines. The in-memory handoff uses File and Blob directly. Web handoffs continue to use the browser store. Language and theme share the existing preference keys within each origin. Settings and session IDs are versioned in WebView storage. SQLite holds recent paths, pins and recovery blobs with schema migration via user_version, WAL and full synchronous writes.

Rust owns the native dialogs, file grants, archive validation, checksums, temporary-file replacement, SQLite, menus, launch queue and window lifecycle. File operations use a two-permit blocking pool. The v1 file contract accepts opaque IDs or a picker-approved destination. Reads and writes use binary IPC. File errors carry a version and stable code. No frontend shell or unrestricted filesystem plugin is enabled. Menu, window and clipboard permissions are scoped to workspace windows. Editors share the same trusted origin, so all imported rendering paths still require sanitization. The CSP allows only the local scripts, bundled workers and the narrow provider list for Daftar.

A project starts with WRQ1, a one-byte tool index (Qalam, Daftar, Midad, Minbar), the editor payload and a keyed integrity tag. Recovery stores the internal payload with its header separately. On disk writes are staged beside the target, flushed, verified, checked against the last read fingerprint and renamed. An out-of-process writer can still race between the final check and replacement. Network shares can provide weaker durability guarantees. File size is limited to 256 MiB, inflated archives to 512 MiB across 16,384 entries, and standalone raster images to 80 megapixels. Large payloads still require in-memory copies.

The existing PDF.js, PDF-lib, JSZip and editor engines retain rendering, formulas and document conversion. Rust zip validates streams before Office imports, imagesize reads raster headers and BLAKE3 fingerprints files. No performance benefit has been established for replacing these editing engines. Native processing does not yet stream whole documents end to end or cancel every long import. See the verification log for measured results and open limits.
