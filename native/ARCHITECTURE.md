# Warraq native architecture

One Rust process, one window class, no browser. `warraq-native` (the shell) owns windows, tabs, files, recovery, settings and packaging. Each editor is a library crate that knows nothing about windows.

| Crate | Role |
| --- | --- |
| `crates/ui` | Direct2D painter, DirectWrite text, theme tokens, immediate-mode widgets, clipboard, rich-text model, `Editor` contract, windowless test harness |
| `crates/ooxml` | Bounded ZIP packages, relationships, safe XML tree that keeps unknown markup |
| `crates/chart` | Chart model, renderer and DrawingML chart XML, shared by Daftar and Minbar |
| `crates/output` | Printing and vector PDF export from any `Pages` |
| `crates/qalam` `daftar` `midad` `minbar` | The editors |

## Editor contract

Each editor crate exports

```rust
pub const OPENS: &[&str];                       // lowercase extensions it reads
pub fn blank(ar: bool) -> Box<dyn Editor>;      // new document, direction follows `ar`
pub fn open(bytes: Vec<u8>, ext: &str) -> Result<Opened, String>; // runs on a worker thread
```

See `crates/ui/src/editor.rs`. `ui()` receives one input event per call, updates state and paints everything in `area`: toolbar (40 DIPs), content, side panels, status bar (30 DIPs). The shell paints the title row, tabs and menu bar, routes `Item::key` shortcuts from `menus()` and sends the common commands (undo, copy, find and so on). Side effects such as file dialogs go through `Cx::requests`.

## Rules

- Interface text exists in Arabic and English, chosen with `ui.tr(en, ar)` or `cx.ar`. Mirror layout with `Rect::start` and `Rect::end`. Document direction is separate from interface direction.
- Colours come from `ui.t`. Document colours never change with the theme. Paper stays white in dark mode for documents, slides and PDF pages; the Daftar grid follows the theme like the web version.
- Hover never selects or moves anything. A gesture commits one undo step on release. `Event::Cancel` and Escape restore the state before the press.
- Lay out and paint only what is visible. Never block a frame on decoding or parsing: use `Request::Work`.
- Treat file contents as untrusted: no panics, bounded sizes and recursion, checked arithmetic on lengths from files.
- Keep markup that the editor does not understand and write it back when saving, or report it in `losses()`.
- Undo uses snapshots with `Arc` sharing (`edit::History`).
- Tests drive the real interface through `ui::Harness`, in both languages and themes. Set `WARRAQ_RENDER_DIR` to an absolute folder to save frames.
