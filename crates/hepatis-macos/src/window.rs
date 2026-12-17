//! Moving and sizing a GPUI window, which GPUI itself can only resize
//! from its bottom-left corner. The popup keeps its top edge still, as
//! Maccy's does, and grows sideways for the preview.
#![allow(unsafe_code)]

use std::ffi::c_void;
use std::ptr::NonNull;

use hepatis_core::layout::Rect;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, class, msg_send};
use objc2_app_kit::{NSView, NSWindow};
use objc2_foundation::{NSPoint, NSRect, NSSize};

fn rect(r: NSRect) -> Rect {
    Rect::new(r.origin.x, r.origin.y, r.size.width, r.size.height)
}

fn window_of(view: NonNull<c_void>) -> Option<Retained<NSWindow>> {
    MainThreadMarker::new()?;
    // SAFETY: `view` is the NSView a live GPUI window handed out through
    // raw-window-handle, used on the main thread while that window exists.
    let view: &NSView = unsafe { view.cast::<NSView>().as_ref() };
    view.window()
}

/// The window's frame and its screen's visible frame, in AppKit's
/// coordinates (origin bottom left, y upwards).
pub fn frame(view: NonNull<c_void>) -> Option<(Rect, Rect)> {
    let window = window_of(view)?;
    let screen = window.screen()?;
    Some((rect(window.frame()), rect(screen.visibleFrame())))
}

/// Sets the window's frame, animated over `seconds` (0: at once) without
/// waiting for the animation. Call it outside any GPUI update: the resize
/// is reported back to GPUI as it happens.
pub fn set_frame(view: NonNull<c_void>, to: Rect, seconds: f64) {
    let Some(window) = window_of(view) else { return };
    let frame =
        NSRect::new(NSPoint::new(to.x, to.y), NSSize::new(to.width.max(1.0), to.height.max(1.0)));
    if seconds <= 0.0 {
        window.setFrame_display(frame, true);
        return;
    }
    // SAFETY: NSAnimationContext's class methods take nothing and pair up
    // begin and end; `setDuration:` takes a double. `-[NSWindow animator]`
    // returns a proxy that takes the same `setFrame:display:` as the window.
    unsafe {
        let _: () = msg_send![class!(NSAnimationContext), beginGrouping];
        let context: *mut AnyObject = msg_send![class!(NSAnimationContext), currentContext];
        let _: () = msg_send![context, setDuration: seconds];
        let animator: *mut AnyObject = msg_send![&*window, animator];
        let _: () = msg_send![animator, setFrame: frame, display: true];
        let _: () = msg_send![class!(NSAnimationContext), endGrouping];
    }
}
