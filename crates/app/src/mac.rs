//! macOS only: whether the system lets a press in the title bar move the window.
//!
//! With the tabs in the title bar, the system takes any press there as a window drag, so a tab
//! cannot be dragged to a new place. While the pointer is over the tabs the window is made
//! unmovable, so the press reaches the tab; over the empty part of the strip it is movable
//! again, and a press there moves the window. This is the one place that talks to the system
//! window, which is why it needs `unsafe`.
#![allow(unsafe_code)]

use objc2::rc::Retained;
use objc2_app_kit::NSView;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

/// Makes the window movable or not by a press in its title bar. Does nothing when the window
/// is not an ordinary macOS window.
pub fn set_movable(window: &dyn HasWindowHandle, movable: bool) {
    let Ok(handle) = window.window_handle() else {
        return;
    };
    let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
        return;
    };
    // SAFETY: the handle comes from the window the callback was given, which is alive for the
    // whole callback, and its `ns_view` points to that window's `NSView`. The callback runs on
    // the main thread, where AppKit objects may be used. The reference is only used inside this
    // function.
    let view: Option<Retained<NSView>> =
        unsafe { Retained::retain(appkit.ns_view.as_ptr().cast()) };
    if let Some(window) = view.and_then(|v| v.window()) {
        window.setMovable(movable);
    }
}
