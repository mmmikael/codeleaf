//! Closing windows and quitting without losing unsaved changes.
//!
//! Quitting walks through the windows with unsaved changes one at a time and
//! asks about each, like TextEdit. Cancelling any of them cancels the quit.

use std::collections::HashSet;
use std::sync::Mutex;

use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogResult};

use crate::documents::{self, Documents};

const SAVE: &str = "Save";
const DISCARD: &str = "Don’t Save";

#[derive(Default)]
pub struct Closing(Mutex<Inner>);

#[derive(Default)]
struct Inner {
    /// Windows with the question (or the save that follows it) in progress.
    asking: HashSet<String>,
    quitting: bool,
}

/// Whether the app may quit right now. If not, starts asking about unsaved
/// changes and quits by itself once every window is settled.
pub fn may_quit(app: &AppHandle) -> bool {
    if app.state::<Documents>().dirty_windows().is_empty() {
        return true;
    }
    app.state::<Closing>().0.lock().unwrap().quitting = true;
    continue_quit(app);
    false
}

fn continue_quit(app: &AppHandle) {
    match app.state::<Documents>().dirty_windows().first() {
        Some(label) => ask(app, label),
        None => app.exit(0),
    }
}

/// Asks what to do with a window's unsaved changes.
pub fn ask(app: &AppHandle, label: &str) {
    let Some(window) = app.get_webview_window(label) else {
        return;
    };
    documents::focus(&window);
    let first = app
        .state::<Closing>()
        .0
        .lock()
        .unwrap()
        .asking
        .insert(label.to_string());
    if !first {
        return;
    }
    let name = app.state::<Documents>().name(label);
    let app = app.clone();
    let label = label.to_string();
    app.dialog()
        .message("Your changes will be lost if you don’t save them.")
        .title(format!(
            "Do you want to save the changes you made to “{name}”?"
        ))
        .buttons(MessageDialogButtons::YesNoCancelCustom(
            SAVE.into(),
            DISCARD.into(),
            "Cancel".into(),
        ))
        .parent(&window)
        .show_with_result({
            let app = app.clone();
            move |result| match result {
                MessageDialogResult::Yes => save_then_close(&app, &label),
                MessageDialogResult::Custom(s) if s == SAVE => save_then_close(&app, &label),
                MessageDialogResult::No => finish(&app, &label, true),
                MessageDialogResult::Custom(s) if s == DISCARD => finish(&app, &label, true),
                _ => finish(&app, &label, false),
            }
        });
}

/// The page has the text, so it saves and answers with `finish_close`.
fn save_then_close(app: &AppHandle, label: &str) {
    if app.emit_to(label, "menu:action", "save-and-close").is_err() {
        finish(app, label, false);
    }
}

/// Closes the window, or keeps it open and calls off a quit in progress.
pub fn finish(app: &AppHandle, label: &str, close: bool) {
    if close {
        if let Some(window) = app.get_webview_window(label) {
            // Skips CloseRequested, so this doesn't ask again.
            let _ = window.destroy();
        }
        return;
    }
    let state = app.state::<Closing>();
    let mut inner = state.0.lock().unwrap();
    inner.asking.remove(label);
    inner.quitting = false;
}

pub fn window_gone(app: &AppHandle, label: &str) {
    let quitting = {
        let state = app.state::<Closing>();
        let mut inner = state.0.lock().unwrap();
        inner.asking.remove(label);
        inner.quitting
    };
    if quitting {
        continue_quit(app);
    }
}
