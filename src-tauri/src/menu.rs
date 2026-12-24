//! The macOS menu bar.
//!
//! Actions that need native APIs run here; the rest are forwarded to the
//! focused window as a `menu:action` event.

use std::path::Path;
use std::sync::Mutex;

use tauri::menu::{
    AboutMetadata, CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu,
    WINDOW_SUBMENU_ID,
};
use tauri::{AppHandle, Emitter, Manager, Wry};
use tauri_plugin_opener::OpenerExt;

use crate::documents::{self, Documents};
use crate::settings::{self, Settings};

#[derive(Default)]
pub struct MenuState(Mutex<Option<Handles>>);

struct Handles {
    recent: Submenu<Wry>,
    /// Items that only make sense in a window with an editor.
    editor_items: Vec<MenuItem<Wry>>,
    /// Items that need the file to exist on disk.
    file_items: Vec<MenuItem<Wry>>,
    wrap: CheckMenuItem<Wry>,
    format_on_save: CheckMenuItem<Wry>,
}

pub fn build(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let name = app.package_info().name.clone();
    let settings = settings::current(app);
    let item =
        |id: &str, text: &str, accel: Option<&str>| MenuItem::with_id(app, id, text, true, accel);
    let sep = || PredefinedMenuItem::separator(app);

    let about = PredefinedMenuItem::about(
        app,
        Some("About Codeleaf"),
        Some(AboutMetadata {
            name: Some("Codeleaf".into()),
            version: Some(app.package_info().version.to_string()),
            comments: Some("A small single-file code editor.".into()),
            ..Default::default()
        }),
    )?;
    let app_menu = Submenu::with_items(
        app,
        &name,
        true,
        &[
            &about,
            &sep()?,
            &PredefinedMenuItem::services(app, None)?,
            &sep()?,
            &PredefinedMenuItem::hide(app, None)?,
            &PredefinedMenuItem::hide_others(app, None)?,
            &PredefinedMenuItem::show_all(app, None)?,
            &sep()?,
            // Asks about unsaved changes through platform::install_quit_guard.
            &PredefinedMenuItem::quit(app, None)?,
        ],
    )?;

    let recent = Submenu::with_id(app, "recent", "Open Recent", true)?;
    let save = item("save", "Save", Some("CmdOrCtrl+S"))?;
    let save_as = item("save-as", "Save As…", Some("CmdOrCtrl+Shift+S"))?;
    let reveal = item("reveal", "Reveal in Finder", Some("CmdOrCtrl+Shift+R"))?;
    let file_menu = Submenu::with_items(
        app,
        "File",
        true,
        &[
            &item("new", "New", Some("CmdOrCtrl+N"))?,
            &item("open", "Open…", Some("CmdOrCtrl+O"))?,
            &recent,
            &sep()?,
            &PredefinedMenuItem::close_window(app, None)?,
            &save,
            &save_as,
            &sep()?,
            &reveal,
        ],
    )?;

    // Undo, redo and select all are ours: WebKit's own versions don't know
    // about the editor's history or the lines that aren't on screen.
    let undo = item("undo", "Undo", Some("CmdOrCtrl+Z"))?;
    let redo = item("redo", "Redo", Some("CmdOrCtrl+Shift+Z"))?;
    let select_all = item("select-all", "Select All", Some("CmdOrCtrl+A"))?;
    let find = item("find", "Find and Replace…", Some("CmdOrCtrl+F"))?;
    let find_next = item("find-next", "Find Next", Some("CmdOrCtrl+G"))?;
    let find_prev = item("find-prev", "Find Previous", Some("CmdOrCtrl+Shift+G"))?;
    let go_to_line = item("go-to-line", "Go to Line…", Some("CmdOrCtrl+L"))?;
    let comment = item("toggle-comment", "Toggle Comment", Some("CmdOrCtrl+/"))?;
    let format = item("format", "Format Document", Some("Alt+Shift+F"))?;
    let format_on_save = CheckMenuItem::with_id(
        app,
        "format-on-save",
        "Format on Save",
        true,
        settings.format_on_save,
        None::<&str>,
    )?;
    let edit_menu = Submenu::with_items(
        app,
        "Edit",
        true,
        &[
            &undo,
            &redo,
            &sep()?,
            &PredefinedMenuItem::cut(app, None)?,
            &PredefinedMenuItem::copy(app, None)?,
            &PredefinedMenuItem::paste(app, None)?,
            &select_all,
            &sep()?,
            &find,
            &find_next,
            &find_prev,
            &go_to_line,
            &sep()?,
            &comment,
            &format,
            &format_on_save,
        ],
    )?;

    let wrap = CheckMenuItem::with_id(
        app,
        "wrap",
        "Wrap Lines",
        true,
        settings.wrap,
        Some("Alt+Z"),
    )?;
    let zoom_reset = item("zoom-reset", "Actual Size", Some("CmdOrCtrl+0"))?;
    let zoom_in = item("zoom-in", "Zoom In", Some("CmdOrCtrl+="))?;
    let zoom_out = item("zoom-out", "Zoom Out", Some("CmdOrCtrl+-"))?;
    // macOS adds "Show Tab Bar" etc. to the menu titled "View".
    let view_menu = Submenu::with_items(
        app,
        "View",
        true,
        &[
            &wrap,
            &sep()?,
            &zoom_reset,
            &zoom_in,
            &zoom_out,
            &sep()?,
            &PredefinedMenuItem::fullscreen(app, None)?,
        ],
    )?;

    // Using WINDOW_SUBMENU_ID makes this the app's Windows menu, so macOS adds
    // the window list and tab commands (Merge All Windows, …) itself.
    let window_menu = Submenu::with_id_and_items(
        app,
        WINDOW_SUBMENU_ID,
        "Window",
        true,
        &[
            &PredefinedMenuItem::minimize(app, None)?,
            &PredefinedMenuItem::maximize(app, None)?,
        ],
    )?;

    let menu = Menu::with_items(
        app,
        &[&app_menu, &file_menu, &edit_menu, &view_menu, &window_menu],
    )?;

    *app.state::<MenuState>().0.lock().unwrap() = Some(Handles {
        recent,
        editor_items: vec![
            save, save_as, undo, redo, select_all, find, find_next, find_prev, go_to_line, comment,
            format, zoom_reset, zoom_in, zoom_out,
        ],
        file_items: vec![reveal],
        wrap,
        format_on_save,
    });
    Ok(menu)
}

/// Rebuilds File ▸ Open Recent from the stored list.
pub fn rebuild_recent(app: &AppHandle) {
    let state = app.state::<MenuState>();
    let guard = state.0.lock().unwrap();
    let Some(handles) = guard.as_ref() else {
        return;
    };
    let submenu = &handles.recent;
    for item in submenu.items().unwrap_or_default() {
        let _ = submenu.remove(&item);
    }
    let recent = settings::recent(app);
    for (i, path) in recent.iter().enumerate() {
        let id = format!("recent:{i}");
        if let Ok(item) = MenuItem::with_id(app, id, recent_label(path), true, None::<&str>) {
            let _ = submenu.append(&item);
        }
    }
    if !recent.is_empty()
        && let Ok(sep) = PredefinedMenuItem::separator(app)
    {
        let _ = submenu.append(&sep);
    }
    if let Ok(clear) = MenuItem::with_id(
        app,
        "recent-clear",
        "Clear Menu",
        !recent.is_empty(),
        None::<&str>,
    ) {
        let _ = submenu.append(&clear);
    }
}

fn recent_label(path: &Path) -> String {
    let name = documents::file_name(path);
    match path.parent().and_then(Path::file_name) {
        Some(parent) => format!("{name} — {}", parent.to_string_lossy()),
        None => name,
    }
}

/// Enables editor commands only while a window with an editor is focused.
pub fn refresh(app: &AppHandle) {
    let docs = app.state::<Documents>();
    let focused = documents::focused_window(app);
    let label = focused.as_ref().map(|w| w.label());
    let editing = label.is_some_and(|l| docs.is_editing(l));
    let on_disk = label.is_some_and(|l| docs.path_for(l).is_some());
    let state = app.state::<MenuState>();
    if let Some(handles) = state.0.lock().unwrap().as_ref() {
        for item in &handles.editor_items {
            let _ = item.set_enabled(editing);
        }
        for item in &handles.file_items {
            let _ = item.set_enabled(on_disk);
        }
    }
}

pub fn sync_checks(app: &AppHandle, settings: &Settings) {
    let state = app.state::<MenuState>();
    if let Some(handles) = state.0.lock().unwrap().as_ref() {
        let _ = handles.wrap.set_checked(settings.wrap);
        let _ = handles.format_on_save.set_checked(settings.format_on_save);
    }
}

pub fn handle(app: &AppHandle, event: MenuEvent) {
    let id = event.id().as_ref();
    let focused = documents::focused_window(app);

    match id {
        "new" => documents::new_file(app),
        "open" => documents::show_open_dialog(app, focused.map(|w| w.label().to_string())),
        "recent-clear" => settings::clear_recent(app),
        _ if id.starts_with("recent:") => {
            let index: usize = id["recent:".len()..].parse().unwrap_or(usize::MAX);
            if let Some(path) = settings::recent(app).get(index).cloned() {
                documents::open_paths(app, vec![path], focused.as_ref().map(|w| w.label()));
            }
        }
        "wrap" | "format-on-save" => {
            let mut settings = settings::current(app);
            if id == "wrap" {
                settings.wrap = !settings.wrap;
            } else {
                settings.format_on_save = !settings.format_on_save;
            }
            settings::update(app, settings);
        }
        "reveal" => {
            if let Some(path) = focused.and_then(|w| app.state::<Documents>().path_for(w.label())) {
                let _ = app.opener().reveal_item_in_dir(path);
            }
        }
        _ => {
            if let Some(window) = focused {
                let _ = app.emit_to(window.label(), "menu:action", id);
            }
        }
    }
}
