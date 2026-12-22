# Warraq desktop verification log

- [x] Branch from main, inspect repository and compare five start pages in one Chromium profile.
- [x] Record browser and workbook baseline.
- [x] Stage local assets and compile Windows host.
- [x] Integrate four live editors with file grants, native dialogs and binary IPC.
- [x] Run 29 browser and engine checks, including independent Office readers and offline reload.
- [x] Verify bilingual workspace, settings, recovery and multi-window behavior.
- [x] Run browser, native, filesystem and document fidelity regressions.
- [x] Review the desktop file boundary, startup, home accessibility and tested editor interactions.
- [x] Package both Windows installers and exercise the per-user NSIS installation.
- [x] Record measurements, limitations and release instructions.
- [x] Push the development branch and verify its remote head without publishing a release.
## Local verification on 22 December 2026

Windows 11 Home 10.0.26300, Intel Core Ultra 9 285H, 16 logical processors, x64 MSVC Rust stable, Node 24.20, Tauri 2.13.1. Tests used an isolated WebView2 data folder, local files and Playwright over a temporary debugging connection. The reference results are individual runs. A fresh profile is a proxy for cold startup. The Windows filesystem cache was not flushed.

| Measurement | Standalone release | Installed NSIS build |
| --- | ---: | ---: |
| Process launch to first contentful paint, new profile | 593 ms | 634 ms |
| Later launches, same profile | 402, 403, 410 ms | 427, 427 ms |
| Ctrl+Tab dispatch median across 20 presses | 5.0 ms | 7.0 ms |
| Idle host working set | 32.0 MiB | 32.1 MiB |
| Idle combined working sets with WebView2 | 402.9 MiB | 409.7 MiB |

Time starts immediately before spawning the process and ends at WebView2's first contentful paint. This excludes document readiness. Earlier tests included a 528 ms restart, so the 500 ms target is not guaranteed. Keyboard timings measure Playwright dispatch through the handler, excluding display latency. Working sets were sampled on the empty workspace after 500 ms, include shared pages counted in multiple processes, and are not private memory. WebView2 is the largest component. No sustained frame-rate, CPU or leak guarantee is implied.

| Daftar 20,000 × 8 workbook | Baseline | Final local run |
| --- | ---: | ---: |
| Paste | 758 ms | 603 ms |
| Full recalc | 187 ms | 149 ms |
| Sort | 764 ms | 621 ms |
| XLSX export | 384 ms | 350 ms |
| XLSX reopen | 370 ms | 338 ms |

The engine budget passed. These are separate Node runs, not evidence of a Rust speedup. The workbook engine remains in JavaScript.

### Evidence

- All 29 scripts in the suite passed. Reran affected PDF, consent and Minbar checks after refinements. Offline web reload passed for five pages. Existing DOCX and PPTX independent checks used lxml, python-docx and python-pptx.
- Nine Rust tests cover SQLite restart, archive checks, tampering, Unicode, missing permissions, read-only writes and conflicts including competing windows. Formatting, strict Clippy and release build passed.
- Debug and release Windows runs exercised the native dialog, revision-safe save, Ctrl+Tab, all editors, Minbar slide selection, native fullscreen, a second window, forced termination, recovery, Cancel, Discard, Arabic dark mode and multi-file launches. Release checks also covered a clean session restart, direct Daftar backup save, DOCX export readback, single-instance forwarding and external modification reporting.
- The home screen passed automated axe checks and width checks using emulated 320, 360, 768 and 1280 px viewports with scaling factors from 1 to 2. This is not physical monitor or screen-reader certification.
- NSIS installed per user and updated in place. Verified Start Menu and desktop shortcuts and 28 supported Open With types. Opening a disposable project through its Windows association launched the installed executable and restored mixed Arabic and English text. The MSI was built and opened via the Windows Installer database API. No second installation was performed. Final binaries are unsigned. Standalone and installed executables differ in the three-byte Tauri installer marker.

### Open verification and product limits

- Physical printing, native OS drag and drop, file clipboard exchange, secondary-monitor transitions, Windows 10, Linux and macOS remain unverified. The MSI installation, uninstall cleanup, runtime provisioning on a machine without WebView2, signing, updates and hosted CI have not been exercised.
- The workspace keeps one active editor instance per live document and does not migrate live undo stacks between windows. Separate windows open the saved version. Recovery is periodic, not continuous. Project files require the original local key. Settings cover a subset of the requested controls. Existing format limitations remain. There is no universal import cancellation or exhaustive fidelity or performance certification.
- Keep the development branch separate from production. See [build and data-safety notes](README.md) and [dependency acknowledgments](THIRD_PARTY.md).
## Standalone native migration · Windows preview

- [x] Separate Rust desktop target under `native/` with no WebView dependencies. Preserve the earlier suite for unsupported workflows.
- [x] Exercise text editing, CSV/TSV grid, PDF rasterization, Office text previews, bilingual controls, file conflict detection and recovery snapshots.
- [x] Local release build, formatting, strict Clippy, nine Rust tests and Windows smoke test including forced termination. Add independent CI job. Hosted run pending.
- [x] Measure preview executable at 749,568 bytes. A hidden text launch observed the title after 117 ms and sampled 21,680,128 working-set bytes. This is a single observation with polling and excludes visible paint. The previous browser FCP measurements use a different metric.
- [ ] Complete feature parity and release gates in [native notes](../native/README.md). Pending end-to-end restore dialog verification, accessibility review, large-document performance and signed installers.
## Native 0.2.0 checkpoint after custom UI migration

- [x] Rust-drawn bilingual home, editor tabs, toolbar and zoom controls with local fonts, recent paths and language persistence. Added separate PDF canvas, page operations on copies, editable RTF subset, slide text editing and slideshow, formula mode, text-view printing and Office text export.
- [x] Final checkpoint passed strict Clippy, 30 release tests, both native smoke scripts including recovery Yes, Cancel and Discard, and local package payload checks. Unsigned ZIP, NSIS and MSI are in native/target/release/bundle. No preview installer was run on the user's machine.
- [x] Windows x64 release executable 4,033,536 bytes. One hidden launch measured 193 ms to title observation and 23,801,856 bytes working set. Different metric from the older WebView test.
- [ ] Remaining gates include document fidelity, project interoperability, richer editing, PDF annotation, durable history, settings, dark theme, assistive technology, printing on hardware, large file responsiveness, installation and upgrade testing, hosted CI and signing. The earlier measurements and limitations above describe older builds.

## Native 0.3.0

Supersedes the 0.2.0 checkpoint. The Rich Edit, GDI and text-preview code is gone.

- [x] Direct2D interface with tabs, menus, command palette, settings, light and dark themes, Arabic and English, UI Automation tree, multiple windows and session restore.
- [x] Qalam, Daftar, Midad and Minbar connected with their own file formats, undo, find, printing and PDF export.
- [x] Atomic saves, conflict prompt, warnings before lossy saves, recovery copies after a forced exit.
- [x] 157 unit tests, strict Clippy and formatting across the workspace. Eight end to end cases in `smoke.ps1`, also run against the program unpacked from the ZIP.
- [x] Exported Office files read back with independent Python libraries. English and Arabic, light and dark, inspected in the real window.
- [x] ZIP, NSIS and MSI built and their payloads compared with the program. Notices cover every crate and bundled font. "Open with" lists 27 file types.
- [ ] Install, upgrade and uninstall on a clean Windows machine.
- [ ] Touch, pen, input method editors, Snap, mixed-DPI monitors, screen readers and a physical printer.
- [ ] Files round-tripped through Microsoft Office, LibreOffice and Acrobat.
- [ ] Hosted CI run, code signing and updates.
- [ ] Text recognition, change tracking and new comments in Midad, map charts, `.warraq` project import.

Measured on 22 December 2026, Windows 11 26300, Core Ultra 9 285H, 200% scaling, release build, isolated profiles.

| Measurement | Result |
| --- | ---: |
| Program | 36,961,792 bytes, about half of it bundled fonts |
| ZIP, MSI, NSIS setup | 16.2, 16.2, 37.3 MB (NSIS payload is stored uncompressed) |
| Start to visible window, on battery, median of 11 | 325 to 338 ms |
| Same, an earlier build on mains power | 155 to 170 ms |
| Working set, private memory on the home screen | 77 MB, 50 MB |
| Four documents open | 105 MB, 74 MB |
| Workbook with 400,000 cells | 147 MB, 121 MB |
| Three-page PDF at 148% | 315 MB, falling to 241 MB |
| After 20 open and close cycles | 103 MB, 74 MB, steady handle count |
| Workbook of 100,000 by 20: open, save, recalculate an edit | 1.03 s, 1.3 s, 0.7 ms |
| Word file of 638 pages: first page, keystroke | 705 ms, 8.2 ms |
| 500 slides: open, save | 0.39 s, 0.31 s |

The last three rows come from the editors' own timing tests without a window. The power comparison was checked by timing the older build on battery, which gave 320 to 344 ms.
