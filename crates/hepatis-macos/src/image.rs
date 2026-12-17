//! Images that only macOS can read (HEIC), turned into PNG.
#![allow(unsafe_code)]

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use objc2_foundation::NSData;

/// `NSBitmapImageFileTypePNG`.
const PNG: usize = 4;

/// Reads any image ImageIO can, and writes it as PNG. Safe off the main
/// thread: no view or window is involved.
pub fn to_png(bytes: &[u8]) -> Option<Vec<u8>> {
    let data = NSData::with_bytes(bytes);
    // SAFETY: `+[NSBitmapImageRep imageRepWithData:]` takes NSData and returns
    // an autoreleased rep or nil. `representationUsingType:properties:` takes
    // a file type and a dictionary and returns NSData or nil. The empty
    // dictionary comes from `+[NSDictionary dictionary]`.
    unsafe {
        let rep: Option<Retained<AnyObject>> =
            msg_send![class!(NSBitmapImageRep), imageRepWithData: &*data];
        let rep = rep?;
        let properties: Retained<AnyObject> = msg_send![class!(NSDictionary), dictionary];
        let png: Option<Retained<NSData>> =
            msg_send![&*rep, representationUsingType: PNG, properties: &*properties];
        png.map(|png| png.to_vec())
    }
}
