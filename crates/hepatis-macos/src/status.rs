//! The menu bar icon: the picture, dimmed while recording is off, and where
//! it sits, for a popup opened from it. The item itself is tray-icon's.
#![allow(unsafe_code)]

use std::ffi::c_void;
use std::ptr::NonNull;

use hepatis_core::layout::Rect;
use hepatis_core::settings::MenuIcon;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, class, msg_send};
use objc2_foundation::{NSData, NSRect, NSSize, NSString};

/// Hepatis's own icon: the logo, whole, as the other Corporis apps have it; the
/// menu bar tints it by its alpha.
const LOGO: &[u8] = include_bytes!("../../../assets/MenuIcon@2x.png");

fn button(item: NonNull<c_void>) -> Option<*mut AnyObject> {
    MainThreadMarker::new()?;
    // SAFETY: `item` is the NSStatusItem tray-icon keeps alive for the app's
    // life, used on the main thread; `button` takes nothing.
    let button: *mut AnyObject = unsafe { msg_send![item.cast::<AnyObject>().as_ptr(), button] };
    (!button.is_null()).then_some(button)
}

fn image(icon: MenuIcon) -> Option<Retained<AnyObject>> {
    // SAFETY: each message below is sent to the class or object it belongs
    // to with the argument types AppKit declares; nil results are checked.
    unsafe {
        let image: Option<Retained<AnyObject>> = match icon {
            MenuIcon::Hepatis => {
                let data = NSData::with_bytes(LOGO);
                let image: Option<Retained<AnyObject>> =
                    msg_send![msg_send![class!(NSImage), alloc], initWithData: &*data];
                if let Some(image) = &image {
                    // The picture is drawn at twice the size, for Retina.
                    let _: () = msg_send![&**image, setSize: NSSize::new(22.0, 22.0)];
                }
                image
            }
            other => {
                let name = match other {
                    MenuIcon::Clipboard => "clipboard.fill",
                    MenuIcon::Scissors => "scissors",
                    _ => "paperclip",
                };
                let name = NSString::from_str(name);
                let nothing: *const NSString = std::ptr::null();
                msg_send![class!(NSImage), imageWithSystemSymbolName: &*name, accessibilityDescription: nothing]
            }
        };
        if let Some(image) = &image {
            let _: () = msg_send![&**image, setTemplate: true];
        }
        image
    }
}

/// Shows `icon`, dimmed when `disabled`, as Maccy's is while paused.
pub fn set(item: NonNull<c_void>, icon: MenuIcon, disabled: bool) {
    let Some(button) = button(item) else { return };
    let Some(image) = image(icon) else { return };
    // SAFETY: `button` is the item's live NSStatusBarButton; `setImage:`
    // takes an NSImage, `setAppearsDisabled:` a BOOL, `setImagePosition:`
    // an NSCellImagePosition (2: image left of the title).
    unsafe {
        let _: () = msg_send![button, setImage: &*image];
        let _: () = msg_send![button, setImagePosition: 2usize];
        let _: () = msg_send![button, setAppearsDisabled: disabled];
    }
}

/// The icon's frame on screen, in AppKit's coordinates, and its screen's
/// visible frame.
pub fn frame(item: NonNull<c_void>) -> Option<(Rect, Rect)> {
    let button = button(item)?;
    // SAFETY: the button is live; `bounds` and `window` take nothing,
    // `convertRect:toView:` takes an NSRect and a nil view (the window),
    // `convertRectToScreen:` an NSRect, `screen` nothing; nils are checked.
    unsafe {
        let window: *mut AnyObject = msg_send![button, window];
        if window.is_null() {
            return None;
        }
        let bounds: NSRect = msg_send![button, bounds];
        let nothing: *const AnyObject = std::ptr::null();
        let in_window: NSRect = msg_send![button, convertRect: bounds, toView: nothing];
        let on_screen: NSRect = msg_send![window, convertRectToScreen: in_window];
        let screen: *mut AnyObject = msg_send![window, screen];
        let screen: *mut AnyObject =
            if screen.is_null() { msg_send![class!(NSScreen), mainScreen] } else { screen };
        if screen.is_null() {
            return None;
        }
        let visible: NSRect = msg_send![screen, visibleFrame];
        let rect = |r: NSRect| Rect::new(r.origin.x, r.origin.y, r.size.width, r.size.height);
        Some((rect(on_screen), rect(visible)))
    }
}
