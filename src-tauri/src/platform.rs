//! Small bits of AppKit that Tauri doesn't expose.

use std::path::Path;

use tauri::AppHandle;

/// Adds the file to macOS' own recent documents, which feed the Dock menu
/// and Apple menu ▸ Recent Items.
pub fn note_recent_document(app: &AppHandle, path: &Path) {
    #[cfg(target_os = "macos")]
    {
        let path = path.to_string_lossy().into_owned();
        let _ = app.run_on_main_thread(move || {
            use objc2::MainThreadMarker;
            use objc2_app_kit::NSDocumentController;
            use objc2_foundation::{NSString, NSURL};

            let Some(mtm) = MainThreadMarker::new() else {
                return;
            };
            let url = NSURL::fileURLWithPath(&NSString::from_str(&path));
            NSDocumentController::sharedDocumentController(mtm).noteNewRecentDocumentURL(&url);
        });
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (app, path);
}

pub fn clear_recent_documents(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    {
        let _ = app.run_on_main_thread(|| {
            use objc2::MainThreadMarker;
            use objc2_app_kit::NSDocumentController;

            let Some(mtm) = MainThreadMarker::new() else {
                return;
            };
            // SAFETY: `sender` is unused by NSDocumentController.
            unsafe {
                NSDocumentController::sharedDocumentController(mtm).clearRecentDocuments(None)
            };
        });
    }
    #[cfg(not(target_os = "macos"))]
    let _ = app;
}

/// Gives a document window an empty unified toolbar, as in Mail or Notes:
/// macOS then lays out a tall title bar and places the window buttons in it
/// itself. (Moving the buttons by hand made them jump while resizing, because
/// AppKit puts them back on every layout pass.)
pub fn install_unified_toolbar(window: &tauri::WebviewWindow) {
    #[cfg(target_os = "macos")]
    {
        let Ok(ptr) = window.ns_window() else { return };
        let ptr = ptr as usize;
        let _ = window.run_on_main_thread(move || {
            use objc2::{MainThreadMarker, MainThreadOnly};
            use objc2_app_kit::{
                NSTitlebarSeparatorStyle, NSToolbar, NSWindow, NSWindowToolbarStyle,
            };
            use objc2_foundation::NSString;

            let Some(mtm) = MainThreadMarker::new() else {
                return;
            };
            // SAFETY: Tauri hands out a valid NSWindow pointer for the window's
            // lifetime, and we're on the main thread.
            let window = unsafe { &*(ptr as *const NSWindow) };
            let toolbar = NSToolbar::initWithIdentifier(
                NSToolbar::alloc(mtm),
                &NSString::from_str("com.mmmikael.codeleaf.toolbar"),
            );
            window.setToolbar(Some(&toolbar));
            window.setToolbarStyle(NSWindowToolbarStyle::Unified);
            window.setTitlebarSeparatorStyle(NSTitlebarSeparatorStyle::None);
        });
    }
    #[cfg(not(target_os = "macos"))]
    let _ = window;
}

/// Hides the empty toolbar in full screen, where macOS would otherwise draw it as
/// an opaque strip over the page's own toolbar. Must be called on the main thread.
pub fn sync_toolbar_visibility(window: &tauri::WebviewWindow) {
    #[cfg(target_os = "macos")]
    {
        use objc2::MainThreadMarker;
        use objc2_app_kit::{NSWindow, NSWindowStyleMask};

        if MainThreadMarker::new().is_none() {
            return;
        }
        let Ok(ptr) = window.ns_window() else { return };
        // SAFETY: valid NSWindow pointer, used on the main thread (checked above).
        let window = unsafe { &*(ptr as *const NSWindow) };
        let Some(toolbar) = window.toolbar() else {
            return;
        };
        let visible = !window.styleMask().contains(NSWindowStyleMask::FullScreen);
        if toolbar.isVisible() != visible {
            toolbar.setVisible(visible);
        }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = window;
}

/// Where macOS put the title bar and window buttons, in points from the
/// window's top-left, so the page can line its own toolbar up with them.
#[derive(Clone, Copy, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowChrome {
    pub titlebar_height: f64,
    /// Right edge of the zoom (green) button.
    pub controls_end: f64,
    /// Vertical centre of the window buttons.
    pub controls_center_y: f64,
}

/// Must be called on the main thread.
pub fn window_chrome(window: &tauri::WebviewWindow) -> Option<WindowChrome> {
    #[cfg(target_os = "macos")]
    {
        use objc2::MainThreadMarker;
        use objc2_app_kit::{NSWindow, NSWindowButton, NSWindowStyleMask};

        MainThreadMarker::new()?;
        let ptr = window.ns_window().ok()?;
        // SAFETY: valid NSWindow pointer, used on the main thread (checked above).
        let window = unsafe { &*(ptr as *const NSWindow) };
        if window.styleMask().contains(NSWindowStyleMask::FullScreen) {
            // The buttons are in another, usually hidden, window: there's nothing to
            // line up with, so keep the usual toolbar height (see app.css).
            return Some(WindowChrome {
                titlebar_height: 0.0,
                controls_end: 0.0,
                controls_center_y: 26.0,
            });
        }
        let frame = window.frame();
        let zoom = window.standardWindowButton(NSWindowButton::ZoomButton)?;
        let button = zoom.convertRect_toView(zoom.bounds(), None);
        Some(WindowChrome {
            titlebar_height: frame.size.height - window.contentLayoutRect().size.height,
            controls_end: button.origin.x + button.size.width,
            controls_center_y: frame.size.height - (button.origin.y + button.size.height / 2.0),
        })
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = window;
        None
    }
}

/// Shows the "unsaved changes" dot in the window's close button.
/// Must be called on the main thread.
pub fn set_document_edited(window: &tauri::WebviewWindow, edited: bool) {
    #[cfg(target_os = "macos")]
    {
        use objc2::MainThreadMarker;
        use objc2_app_kit::NSWindow;

        if MainThreadMarker::new().is_none() {
            return;
        }
        let Ok(ptr) = window.ns_window() else { return };
        // SAFETY: valid NSWindow pointer, used on the main thread (checked above).
        let window = unsafe { &*(ptr as *const NSWindow) };
        window.setDocumentEdited(edited);
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (window, edited);
}

/// Makes every way to quit (⌘Q, the Dock menu, logging out) ask about unsaved
/// changes first. macOS asks the app delegate, which belongs to Tauri's window
/// library and doesn't answer, so we add the missing method to it.
/// Must be called on the main thread.
pub fn install_quit_guard(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    {
        use std::sync::OnceLock;

        use objc2::ffi::class_addMethod;
        use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
        use objc2::{MainThreadMarker, sel};
        use objc2_app_kit::{NSApplication, NSApplicationTerminateReply};

        static APP: OnceLock<AppHandle> = OnceLock::new();

        extern "C-unwind" fn should_terminate(
            _this: &AnyObject,
            _cmd: Sel,
            _sender: *mut AnyObject,
        ) -> NSApplicationTerminateReply {
            match APP.get() {
                Some(app) if !crate::closing::may_quit(app) => {
                    NSApplicationTerminateReply::TerminateCancel
                }
                _ => NSApplicationTerminateReply::TerminateNow,
            }
        }

        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let _ = APP.set(app.clone());
        let Some(delegate) = NSApplication::sharedApplication(mtm).delegate() else {
            eprintln!("[codeleaf] no app delegate: quitting won’t ask about unsaved changes");
            return;
        };
        let object: &AnyObject = (*delegate).as_ref();
        let class: *const AnyClass = object.class();
        // SAFETY: the function matches applicationShouldTerminate:, which takes
        // an object and returns an NSUInteger ("Q@:@"), and the class is live.
        let added = unsafe {
            class_addMethod(
                class.cast_mut(),
                sel!(applicationShouldTerminate:),
                std::mem::transmute::<
                    extern "C-unwind" fn(
                        &AnyObject,
                        Sel,
                        *mut AnyObject,
                    ) -> NSApplicationTerminateReply,
                    Imp,
                >(should_terminate),
                c"Q@:@".as_ptr(),
            )
        };
        if !added.as_bool() {
            eprintln!("[codeleaf] quitting won’t ask about unsaved changes");
        }
        // AppKit caches which methods a delegate has when it is set.
        let ns_app = NSApplication::sharedApplication(mtm);
        ns_app.setDelegate(None);
        ns_app.setDelegate(Some(&delegate));
    }
    #[cfg(not(target_os = "macos"))]
    let _ = app;
}
