//! Whether macOS can create the system's file window, asked before `rfd`
//! does (CD-434).
//!
//! macOS draws that window in a separate service. When it can't reach the
//! service, `+[NSOpenPanel openPanel]` returns nil, though Apple's header says
//! it never does. The binding `rfd` calls panics on that, which quits the app:
//! release builds abort on a panic, so it can't be caught. One way to get
//! there is to delete the app's file while it runs, before its first file
//! window: then no try works until the app is opened again.
//!
//! `rfd` still creates a window of its own right after, so a service that
//! stops between the two would still quit the app. Remove this file once
//! `rfd` handles the nil itself and lets us tell it from Cancel
//! (PolyMeilex/rfd#361, madsmtm/objc2#813).

use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{MainThreadMarker, class, msg_send};

/// Shown when macOS returns no window.
const NO_WINDOW: &str = "macOS couldn't open the file window. Try again. \
     If it still doesn't open, quit ClueDiff and open it again.";

/// An error to show if macOS can't create the file window now. AppKit makes
/// windows only on the main thread, hence the marker.
pub fn check(_main_thread: MainThreadMarker) -> Result<(), String> {
    // SAFETY: AppKit's `openPanel`, on the main thread.
    unsafe { check_class(class!(NSOpenPanel)) }
}

/// [`check`] on `class`.
///
/// # Safety
///
/// `class` must have an `openPanel` class method that takes no arguments and
/// returns an autoreleased object or nil, callable on this thread.
unsafe fn check_class(class: &AnyClass) -> Result<(), String> {
    // The pool lets go of the window at once, not at the end of the event.
    autoreleasepool(|_| {
        // SAFETY: as the caller promises; `Option` allows the nil.
        let panel: Option<Retained<AnyObject>> = unsafe { msg_send![class, openPanel] };
        panel.map(drop).ok_or_else(|| NO_WINDOW.to_owned())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2::runtime::NSObject;
    use objc2::{ClassType, define_class};

    define_class!(
        // SAFETY: NSObject has no subclassing requirements; no `Drop`.
        #[unsafe(super(NSObject))]
        #[name = "ClueDiffTestNoPanel"]
        struct NoPanel;

        impl NoPanel {
            #[unsafe(method(openPanel))]
            fn open_panel() -> *mut AnyObject {
                std::ptr::null_mut()
            }
        }
    );

    define_class!(
        // SAFETY: NSObject has no subclassing requirements; no `Drop`.
        #[unsafe(super(NSObject))]
        #[name = "ClueDiffTestSomePanel"]
        struct SomePanel;

        impl SomePanel {
            #[unsafe(method(openPanel))]
            fn open_panel() -> *mut AnyObject {
                Retained::autorelease_return(NSObject::new().into())
            }
        }
    );

    #[test]
    fn no_window_from_macos_is_an_error_not_a_panic() {
        // SAFETY: its `openPanel` is above, and works on any thread.
        let result = unsafe { check_class(NoPanel::class()) };
        assert_eq!(result, Err(NO_WINDOW.to_owned()));
    }

    #[test]
    fn a_window_from_macos_is_fine() {
        // SAFETY: its `openPanel` is above, and works on any thread.
        assert_eq!(unsafe { check_class(SomePanel::class()) }, Ok(()));
    }
}
