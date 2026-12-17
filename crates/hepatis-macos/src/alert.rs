//! A warning attached to a window as a sheet, with a "don't ask again"
//! box: the clear confirmation, as Maccy shows it over its popup.
#![allow(unsafe_code)]

use std::ffi::c_void;
use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, class, msg_send};
use objc2_app_kit::NSView;
use objc2_foundation::NSString;

pub struct Texts<'a> {
    pub message: &'a str,
    pub comment: &'a str,
    pub confirm: &'a str,
    pub cancel: &'a str,
    pub suppress: &'a str,
}

/// Shows the alert on the window of `view` and returns at once; `done`
/// gets whether the first button was chosen and whether the box was ticked.
/// Without a window to attach to, `done` is called with a no.
pub fn confirm(view: NonNull<c_void>, texts: &Texts<'_>, done: impl Fn(bool, bool) + 'static) {
    if MainThreadMarker::new().is_none() {
        return done(false, false);
    }
    // SAFETY: `view` is the NSView of a live GPUI window, on the main thread.
    let view: &NSView = unsafe { view.cast::<NSView>().as_ref() };
    let Some(window) = view.window() else { return done(false, false) };
    let s = NSString::from_str;
    // SAFETY: NSAlert's setters take NSStrings, `setAlertStyle:` an
    // NSAlertStyle (NSUInteger, 0: warning), `setShowsSuppressionButton:` a
    // BOOL; `suppressionButton` returns an NSButton, whose `state` is an
    // NSInteger (1: on). `beginSheetModalForWindow:completionHandler:`
    // copies the block, which gets an NSModalResponse (NSInteger, 1000: the
    // first button).
    unsafe {
        let alert: Retained<AnyObject> = msg_send![class!(NSAlert), new];
        let _: () = msg_send![&*alert, setMessageText: &*s(texts.message)];
        let _: () = msg_send![&*alert, setInformativeText: &*s(texts.comment)];
        let _: () = msg_send![&*alert, setAlertStyle: 0usize];
        let _: *mut AnyObject = msg_send![&*alert, addButtonWithTitle: &*s(texts.confirm)];
        let _: *mut AnyObject = msg_send![&*alert, addButtonWithTitle: &*s(texts.cancel)];
        let _: () = msg_send![&*alert, setShowsSuppressionButton: true];
        let suppression: *mut AnyObject = msg_send![&*alert, suppressionButton];
        if !suppression.is_null() {
            let _: () = msg_send![suppression, setTitle: &*s(texts.suppress)];
        }
        let kept = alert.clone();
        let handler = RcBlock::new(move |response: isize| {
            let button: *mut AnyObject = msg_send![&*kept, suppressionButton];
            let ticked = !button.is_null() && {
                let state: isize = msg_send![button, state];
                state == 1
            };
            done(response == 1000, ticked);
        });
        let _: () =
            msg_send![&*alert, beginSheetModalForWindow: &*window, completionHandler: &*handler];
    }
}
