//! macOS only: whether the system lets a press in the title bar move the window.
//!
//! With the tabs in the title bar, the system takes any press there as a window drag, so a tab
//! cannot be dragged to a new place. While the pointer is over the tabs the window is made
//! unmovable, so the press reaches the tab; over the empty part of the strip it is movable
//! again, and a press there moves the window. This is the one place that talks to the system
//! window, which is why it needs `unsafe`.
//!
//! The same window is asked to lower its three buttons: the system centres them in a title bar
//! of its own height, which is less than the strip of tabs. A new title is one of the things
//! that make it put them back, so the title is set here too, in one go with lowering them.
#![allow(unsafe_code)]

use std::cell::Cell;
use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSColor, NSView, NSWindow, NSWindowButton, NSWindowDidResizeNotification, NSWindowStyleMask,
};
use objc2_foundation::{NSNotification, NSNotificationCenter, NSString};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

/// The system window behind the handle. `None` when it is not an ordinary macOS window.
fn system_window(window: &dyn HasWindowHandle) -> Option<Retained<NSWindow>> {
    let handle = window.window_handle().ok()?;
    let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
        return None;
    };
    // SAFETY: the handle comes from the window the callback was given, which is alive for the
    // whole callback, and its `ns_view` points to that window's `NSView`. The callback runs on
    // the main thread, where AppKit objects may be used.
    let view: Retained<NSView> = unsafe { Retained::retain(appkit.ns_view.as_ptr().cast()) }?;
    view.window()
}

/// Makes the window movable or not by a press in its title bar.
pub fn set_movable(window: &dyn HasWindowHandle, movable: bool) {
    if let Some(window) = system_window(window) {
        window.setMovable(movable);
    }
}

/// Keeps what is blurred behind a see-through window inside its rounded corners. On a window
/// whose own background is entirely clear the system blurs a squarer shape than it draws, and
/// each corner gets a pale wedge; a background that is all but clear does not.
pub fn round_the_blur(window: &dyn HasWindowHandle) {
    if let Some(window) = system_window(window) {
        // SAFETY: a colour made from two numbers, on the main thread.
        let all_but_clear = unsafe { NSColor::colorWithWhite_alpha(1.0, 0.001) };
        window.setBackgroundColor(Some(&all_but_clear));
    }
}

/// Gives the window a new title and centres its buttons before anything is drawn: the title
/// bar is laid out at once, so the system does not move the buttons back a frame later.
pub fn set_title(window: &dyn HasWindowHandle, title: &str, height: f64) {
    let Some(system) = system_window(window) else {
        return;
    };
    system.setTitle(&NSString::from_str(title));
    // SAFETY: on the main thread (see `system_window`); only lays out what is pending.
    unsafe { system.layoutIfNeeded() };
    center_buttons(window, height);
}

/// Centres the window buttons in a strip `height` points tall at the top of the window, and
/// keeps them there while the window is resized. The system puts them back when it lays the
/// title bar out again, so this is also asked for after a new title.
pub fn center_buttons(window: &dyn HasWindowHandle, height: f64) {
    let Some(window) = system_window(window) else {
        return;
    };
    watch(&window, height);
    center(&window, height);
}

/// Puts the buttons back within the resize itself, before it is drawn: put back a frame later,
/// as the toolkit reports the new size, they jump up and down while the edge is dragged.
fn watch(window: &Retained<NSWindow>, height: f64) {
    thread_local!(static WATCHING: Cell<bool> = const { Cell::new(false) });
    if WATCHING.replace(true) {
        return;
    }
    let watched = window.clone();
    let block = RcBlock::new(move |_: NonNull<NSNotification>| center(&watched, height));
    let object: &objc2::runtime::AnyObject = window;
    // SAFETY: with no queue given the block runs on the thread that posts, and a window's
    // notifications are posted on the main thread. The observer is never removed: it lives as
    // long as the application's one window.
    let observer = unsafe {
        NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
            Some(NSWindowDidResizeNotification),
            Some(object),
            None,
            &block,
        )
    };
    std::mem::forget(observer);
}

/// Left alone in full screen, where the system shows the buttons.
fn center(window: &NSWindow, height: f64) {
    if window.styleMask().contains(NSWindowStyleMask::FullScreen) {
        return;
    }
    for which in [
        NSWindowButton::NSWindowCloseButton,
        NSWindowButton::NSWindowMiniaturizeButton,
        NSWindowButton::NSWindowZoomButton,
    ] {
        let Some(button) = window.standardWindowButton(which) else {
            continue;
        };
        // SAFETY: on the main thread (see above), and the superview is only read.
        let Some(bar) = (unsafe { button.superview() }) else {
            continue;
        };
        let frame = button.frame();
        // The title bar counts from its bottom edge; its top is the top of the window.
        let mut origin = frame.origin;
        origin.y = bar.frame().size.height - height / 2.0 - frame.size.height / 2.0;
        // SAFETY: on the main thread; moving a view has no other requirement.
        unsafe { button.setFrameOrigin(origin) };
    }
}
