//! A real window is asked what is in it, the way a screen reader asks. Runs on the main thread,
//! with no permission needed: the questions come from inside the program.

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
#[allow(unsafe_code, clippy::expect_used)]
fn main() {
    use std::ptr::NonNull;

    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2::{msg_send, msg_send_id};
    use objc2_app_kit::{NSApplication, NSBackingStoreType, NSWindow, NSWindowStyleMask};
    use objc2_foundation::{MainThreadMarker, NSArray, NSPoint, NSRect, NSSize, NSString};
    use raw_window_handle::{
        AppKitWindowHandle, HandleError, HasWindowHandle, RawWindowHandle, WindowHandle,
    };

    struct Handle(NonNull<std::ffi::c_void>);
    impl HasWindowHandle for Handle {
        fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
            let raw = RawWindowHandle::AppKit(AppKitWindowHandle::new(self.0));
            // SAFETY: the view outlives this handle.
            Ok(unsafe { WindowHandle::borrow_raw(raw) })
        }
    }

    let mtm = MainThreadMarker::new().expect("the main thread");
    let _app = NSApplication::sharedApplication(mtm);
    // SAFETY: an ordinary window, never shown, made and used on the main thread.
    let window = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(
            mtm.alloc::<NSWindow>(),
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(400.0, 300.0)),
            NSWindowStyleMask::Titled,
            NSBackingStoreType::NSBackingStoreBuffered,
            false,
        )
    };
    let view = window.contentView().expect("a view");
    let handle = Handle(NonNull::from(&*view).cast());

    let mut screen = term_access::Screen {
        page: Vec::new(),
        title: "Tessarum".into(),
        tabs: vec![("shell".into(), true)],
        lines: vec!["$ echo hello".into(), "hello".into()],
        cursor: Some((1, 5)),
        says: None,
    };
    let mut woken = term_access::activations();
    term_access::show(&handle, screen.clone());
    assert!(!term_access::watched(), "nobody has asked yet");

    fn children(of: &AnyObject) -> Vec<Retained<AnyObject>> {
        // SAFETY: a standard accessibility question, answered with an array of objects.
        let all: Option<Retained<NSArray<AnyObject>>> =
            unsafe { msg_send_id![of, accessibilityChildren] };
        all.map(|a| {
            (0..a.count())
                .map(|i| unsafe { msg_send_id![&*a, objectAtIndex: i] })
                .collect()
        })
        .unwrap_or_default()
    }
    fn role(of: &AnyObject) -> String {
        // SAFETY: as above, answered with a string.
        let s: Option<Retained<NSString>> = unsafe { msg_send_id![of, accessibilityRole] };
        s.map(|s| s.to_string()).unwrap_or_default()
    }
    fn value(of: &AnyObject) -> String {
        // SAFETY: the value of a text area is a string.
        let s: *mut NSString = unsafe { msg_send![of, accessibilityValue] };
        // SAFETY: null or a string that lives as long as the pool.
        unsafe { s.as_ref() }
            .map(|s| s.to_string())
            .unwrap_or_default()
    }
    fn find(of: &AnyObject, wanted: &str) -> Option<Retained<AnyObject>> {
        for child in children(of) {
            if role(&child) == wanted {
                return Some(child);
            }
            if let Some(found) = find(&child, wanted) {
                return Some(found);
            }
        }
        None
    }

    let root: &AnyObject = &view;
    let text = find(root, "AXTextArea").expect("the terminal");
    assert_eq!(value(&text), "$ echo hello\nhello\n");
    assert!(term_access::watched());
    assert!(woken.try_recv().is_ok(), "the app is told");

    screen.lines.push("$ ".into());
    term_access::show(&handle, screen);
    let text = find(root, "AXTextArea").expect("the terminal");
    assert_eq!(value(&text), "$ echo hello\nhello\n$ \n");
    println!("test a_window_answers_a_screen_reader ... ok");
}
