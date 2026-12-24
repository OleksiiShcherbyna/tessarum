//! The bridge to the accessibility of macOS. Nothing is built until a screen reader, or another
//! assistive program, asks the window what is in it.
#![allow(unsafe_code)]

use std::cell::RefCell;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use accesskit::{ActionHandler, ActionRequest, ActivationHandler, TreeUpdate};
use accesskit_macos::SubclassingAdapter;
use futures_channel::mpsc;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use crate::{Screen, tree};

static WATCHED: AtomicBool = AtomicBool::new(false);
static WAKE: Mutex<Option<mpsc::UnboundedSender<()>>> = Mutex::new(None);

thread_local! {
    // The adapter stays on the main thread, where the window lives.
    static ADAPTER: RefCell<Option<SubclassingAdapter>> = const { RefCell::new(None) };
    static LAST: RefCell<Screen> = RefCell::new(Screen::default());
}

struct First;

impl ActivationHandler for First {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        if !WATCHED.swap(true, Ordering::Relaxed)
            && let Ok(wake) = WAKE.lock()
            && let Some(wake) = wake.as_ref()
        {
            let _ = wake.unbounded_send(());
        }
        Some(LAST.with_borrow(tree))
    }
}

/// The window can be read, not worked, from here: keys and the mouse do that.
struct Nothing;

impl ActionHandler for Nothing {
    fn do_action(&mut self, _: ActionRequest) {}
}

/// Whether anybody has asked what is in the window: until then nothing needs to be told.
pub fn watched() -> bool {
    WATCHED.load(Ordering::Relaxed)
}

/// Says when somebody first asks, so that what is on screen can be told at once.
pub fn activations() -> mpsc::UnboundedReceiver<()> {
    let (send, receive) = mpsc::unbounded();
    if let Ok(mut wake) = WAKE.lock() {
        *wake = Some(send);
    }
    receive
}

/// Tells what is on screen. To be called on the main thread with the window; the first call
/// puts the bridge on it.
pub fn show(window: &(impl HasWindowHandle + ?Sized), screen: Screen) {
    let Ok(handle) = window.window_handle() else {
        return;
    };
    let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
        return;
    };
    LAST.set(screen);
    ADAPTER.with_borrow_mut(|adapter| {
        let adapter = adapter.get_or_insert_with(|| {
            // SAFETY: the view belongs to the window the caller holds, so it is alive, and the
            // adapter keeps a reference to it of its own.
            unsafe { SubclassingAdapter::new(appkit.ns_view.as_ptr(), First, Nothing) }
        });
        if let Some(events) = adapter.update_if_active(|| LAST.with_borrow(tree)) {
            events.raise();
        }
    });
}

/// The window came to the front or left it.
pub fn focused(is: bool) {
    ADAPTER.with_borrow_mut(|adapter| {
        if let Some(events) = adapter.as_mut().and_then(|a| a.update_view_focus_state(is)) {
            events.raise();
        }
    });
}
