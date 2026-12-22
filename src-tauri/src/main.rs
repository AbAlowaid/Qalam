#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod files;
mod library;
use files::Files;
use std::{collections::HashMap, path::PathBuf, sync::Mutex};
use tauri::{
    DragDropEvent, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
    menu::{MenuBuilder, SubmenuBuilder},
};
use tauri_plugin_window_state::StateFlags;
use uuid::Uuid;

#[derive(Default)]
struct Inbox(Mutex<HashMap<String, Vec<PathBuf>>>);
fn deliver(app: &tauri::AppHandle, label: &str, paths: Vec<PathBuf>) {
    if paths.is_empty() {
        return;
    }
    if let Ok(mut inbox) = app.state::<Inbox>().0.lock() {
        inbox
            .entry(label.to_string())
            .or_default()
            .extend(paths.into_iter().take(64));
    }
    let _ = app.emit_to(label, "open-files", ());
}
#[tauri::command]
async fn pending(window: WebviewWindow) -> Result<Vec<Result<files::Grant, files::FileError>>, ()> {
    let paths = window
        .state::<Inbox>()
        .0
        .lock()
        .map_err(|_| ())?
        .remove(window.label())
        .unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || {
        let files = window.state::<Files>();
        paths.into_iter().map(|p| files.grant(p)).collect()
    })
    .await
    .map_err(|_| ())
}
#[tauri::command]
async fn new_window(window: WebviewWindow, id: Option<String>, tool: Option<u8>) -> Result<(), ()> {
    let app = window.app_handle();
    let label = format!("desk-{}", Uuid::new_v4());
    if let Some(id) = id {
        let path = app.state::<Files>().path(&id).map_err(|_| ())?;
        deliver(app, &label, vec![path]);
    }
    let url = match tool {
        Some(n @ 0..=3) => format!("index.html?new={n}"),
        _ => "index.html".into(),
    };
    WebviewWindowBuilder::new(app, label, WebviewUrl::App(url.into()))
        .title("Warraq")
        .inner_size(1100., 760.)
        .min_inner_size(480., 400.)
        .build()
        .map_err(|_| ())?;
    Ok(())
}

#[tauri::command]
async fn menus(window: WebviewWindow, ar: bool) -> Result<(), ()> {
    let t = |en, arabic| if ar { arabic } else { en };
    let file = SubmenuBuilder::new(&window, t("&File", "&ملف"))
        .text("new", t("New…\tCtrl+N", "جديد…\tCtrl+N"))
        .text("open", t("Open…\tCtrl+O", "فتح…\tCtrl+O"))
        .text("window", t("New window", "نافذة جديدة"))
        .separator()
        .text("save", t("Save project\tCtrl+S", "حفظ المشروع\tCtrl+S"))
        .text(
            "as",
            t(
                "Save project as…\tCtrl+Shift+S",
                "حفظ المشروع باسم…\tCtrl+Shift+S",
            ),
        )
        .text("copy", t("Save a copy…", "حفظ نسخة…"))
        .text("export", t("Export…", "تصدير…"))
        .text("print", t("Print…\tCtrl+P", "طباعة…\tCtrl+P"))
        .separator()
        .text("close", t("Close document\tCtrl+W", "إغلاق المستند\tCtrl+W"))
        .text("all", t("Close all documents", "إغلاق كل المستندات"))
        .text("exit", t("Close window", "إغلاق النافذة"))
        .build()
        .map_err(|_| ())?;
    let view = SubmenuBuilder::new(&window, t("&Workspace", "&مساحة العمل"))
        .text("home", t("Home", "الرئيسية"))
        .text(
            "palette",
            t("Commands…\tCtrl+Shift+P", "الأوامر…\tCtrl+Shift+P"),
        )
        .text(
            "reopen",
            t("Reopen closed document", "إعادة فتح المستند المغلق"),
        )
        .text("fullscreen", t("Full screen\tF11", "ملء الشاشة\tF11"))
        .text("settings", t("Settings…", "الإعدادات…"))
        .build()
        .map_err(|_| ())?;
    let menu = MenuBuilder::new(&window)
        .items(&[&file, &view])
        .build()
        .map_err(|_| ())?;
    window.set_menu(menu).map_err(|_| ())?;
    Ok(())
}
struct PreviousDisplay {
    original: tauri::PhysicalPosition<i32>,
    fullscreen: bool,
    maximized: bool,
    moved: bool,
}
#[derive(Default)]
struct Displays(Mutex<HashMap<String, PreviousDisplay>>);

#[tauri::command]
async fn presentation(
    window: WebviewWindow,
    displays: tauri::State<'_, Displays>,
    start: bool,
    secondary: bool,
) -> Result<(), ()> {
    let label = window.label().to_owned();
    if start {
        let original = window.outer_position().map_err(|_| ())?;
        let fullscreen = window.is_fullscreen().map_err(|_| ())?;
        let maximized = window.is_maximized().map_err(|_| ())?;
        let current = window.current_monitor().map_err(|_| ())?;
        let other = window
            .available_monitors()
            .map_err(|_| ())?
            .into_iter()
            .find(|m| {
                current
                    .as_ref()
                    .is_some_and(|c| c.position() != m.position())
            });
        displays.0.lock().map_err(|_| ())?.insert(
            label,
            PreviousDisplay {
                original,
                fullscreen,
                maximized,
                moved: other.is_some() && secondary && !fullscreen,
            },
        );
        if let Some(screen) = other.filter(|_| secondary && !fullscreen) {
            if maximized {
                window.unmaximize().map_err(|_| ())?;
            }
            window.set_position(*screen.position()).map_err(|_| ())?;
        }
        window.hide_menu().map_err(|_| ())?;
        window.set_fullscreen(true).map_err(|_| ())?;
    } else {
        let prior = displays.0.lock().map_err(|_| ())?.remove(&label);
        if let Some(PreviousDisplay {
            original,
            fullscreen,
            maximized,
            moved,
        }) = prior
        {
            window.set_fullscreen(fullscreen).map_err(|_| ())?;
            if moved {
                window.set_position(original).map_err(|_| ())?;
                if maximized {
                    window.maximize().map_err(|_| ())?;
                }
            }
        }
        window.show_menu().map_err(|_| ())?;
    }
    Ok(())
}
fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            if let Some(win) = app
                .get_webview_window("main")
                .or_else(|| app.webview_windows().into_values().next())
            {
                let _ = win.unminimize();
                let _ = win.set_focus();
                deliver(
                    app,
                    win.label(),
                    args.into_iter()
                        .skip(1)
                        .map(|p| PathBuf::from(&cwd).join(p))
                        .collect(),
                );
            }
        }))
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_filter(|label| label == "main")
                .with_state_flags(StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED)
                .build(),
        )
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(
            tauri::plugin::Builder::<tauri::Wry>::new("local-navigation")
                .on_navigation(|_, url| {
                    matches!(
                        (url.scheme(), url.host_str()),
                        ("http" | "https", Some("tauri.localhost")) | ("tauri", Some("localhost"))
                    ) || url.as_str() == "about:blank"
                })
                .build(),
        )
        .manage(Inbox::default())
        .manage(Displays::default())
        .setup(|app| {
            let mut path = app.path().app_local_data_dir()?;
            if let Ok(profile) = std::env::var("WARRAQ_TEST_PROFILE") {
                path.push("integration-tests");
                if let Ok(id) = Uuid::parse_str(&profile) {
                    path.push(id.to_string());
                }
            }
            std::fs::create_dir_all(&path)?;
            app.manage(Files::new(&path)?);
            app.manage(library::Library::open(&path.join("workspace.sqlite"))?);
            deliver(
                app.handle(),
                "main",
                std::env::args_os().skip(1).map(PathBuf::from).collect(),
            );
            Ok(())
        })
        .on_window_event(|view, event| {
            if let WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) = event {
                deliver(view.app_handle(), view.label(), paths.clone());
            }
        })
        .on_menu_event(|app, event| {
            if let Some(win) = app
                .webview_windows()
                .into_values()
                .find(|w| w.is_focused().unwrap_or(false))
            {
                let _ = win.emit_to(win.label(), "command", event.id().as_ref());
            }
        })
        .invoke_handler(tauri::generate_handler![
            pending,
            new_window,
            menus,
            presentation,
            files::pick_files,
            files::read_file,
            files::save_file,
            files::file_changed,
            files::release_file,
            files::reveal_file,
            library::library,
            library::remember,
            library::recent_file,
            library::edit_recent,
            library::checkpoint,
            library::recover,
            library::discard
        ])
        .run(tauri::generate_context!())
        .expect("Warraq failed to start");
}
