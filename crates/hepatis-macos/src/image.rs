//! Images that only macOS can read (HEIC), turned into PNG.
#![allow(unsafe_code)]

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use objc2_foundation::NSData;

/// A CGImage, only ever handled by pointer.
#[repr(C)]
struct CGImage {
    _opaque: [u8; 0],
}

// SAFETY: CGImageRef is a pointer to the opaque struct CGImage.
unsafe impl objc2::encode::RefEncode for CGImage {
    const ENCODING_REF: objc2::encode::Encoding =
        objc2::encode::Encoding::Pointer(&objc2::encode::Encoding::Struct("CGImage", &[]));
}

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

/// An app's icon as PNG, `pixels` square, from its bundle id; the
/// unknown-app symbol when there is no such app here, as in Maccy.
pub fn app_icon(bundle_id: Option<&str>, pixels: u32) -> Option<Vec<u8>> {
    use objc2_app_kit::NSWorkspace;
    use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
    let workspace = NSWorkspace::sharedWorkspace();
    let path = bundle_id
        .and_then(|id| workspace.URLForApplicationWithBundleIdentifier(&NSString::from_str(id)))
        .and_then(|url| url.path());
    let side = pixels as f64;
    // SAFETY: `iconForFile:` takes a path and returns an NSImage;
    // `imageWithSystemSymbolName:accessibilityDescription:` a name and nil,
    // returning an NSImage or nil. `CGImageForProposedRect:context:hints:`
    // takes a rect pointer and two nils and returns a CGImage the image
    // owns (or NULL); `initWithCGImage:` copies from it. The rest as above.
    unsafe {
        let image: Option<Retained<AnyObject>> = match path {
            Some(path) => msg_send![&*workspace, iconForFile: &*path],
            None => {
                let name = NSString::from_str("questionmark.app.dashed");
                let nothing: *const AnyObject = std::ptr::null();
                msg_send![class!(NSImage), imageWithSystemSymbolName: &*name, accessibilityDescription: nothing]
            }
        };
        let image = image?;
        let mut rect = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(side, side));
        let nothing: *const AnyObject = std::ptr::null();
        let cg: *mut CGImage =
            msg_send![&*image, CGImageForProposedRect: &mut rect, context: nothing, hints: nothing];
        if cg.is_null() {
            return None;
        }
        let rep: Option<Retained<AnyObject>> =
            msg_send![msg_send![class!(NSBitmapImageRep), alloc], initWithCGImage: cg];
        let rep = rep?;
        let properties: Retained<AnyObject> = msg_send![class!(NSDictionary), dictionary];
        let png: Option<Retained<NSData>> =
            msg_send![&*rep, representationUsingType: PNG, properties: &*properties];
        png.map(|png| png.to_vec())
    }
}

/// An SF Symbol drawn in white or black, as PNG at twice `points`, with
/// the size in points it is drawn at: the preview's toolbar icons.
pub fn symbol(name: &str, points: f64, white: bool) -> Option<(Vec<u8>, f64, f64)> {
    use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
    let name = NSString::from_str(name);
    // SAFETY: as in `app_icon`; the configurations are made by their class
    // methods from a CGFloat size and weight and an NSColor, and applied
    // with `imageWithSymbolConfiguration:`, which returns a new image.
    unsafe {
        let nothing: *const AnyObject = std::ptr::null();
        let image: Option<Retained<AnyObject>> = msg_send![class!(NSImage), imageWithSystemSymbolName: &*name, accessibilityDescription: nothing];
        let image = image?;
        let color: Retained<AnyObject> = msg_send![class!(NSColor), colorWithWhite: if white { 1.0f64 } else { 0.0f64 }, alpha: 0.85f64];
        let sized: Retained<AnyObject> = msg_send![class!(NSImageSymbolConfiguration), configurationWithPointSize: points, weight: 0.0f64];
        let tinted: Retained<AnyObject> = msg_send![class!(NSImageSymbolConfiguration), configurationWithHierarchicalColor: &*color];
        let both: Retained<AnyObject> =
            msg_send![&*sized, configurationByApplyingConfiguration: &*tinted];
        let image: Option<Retained<AnyObject>> =
            msg_send![&*image, imageWithSymbolConfiguration: &*both];
        let image = image?;
        let size: NSSize = msg_send![&*image, size];
        let mut rect =
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(size.width * 2.0, size.height * 2.0));
        let cg: *mut CGImage =
            msg_send![&*image, CGImageForProposedRect: &mut rect, context: nothing, hints: nothing];
        if cg.is_null() {
            return None;
        }
        let rep: Option<Retained<AnyObject>> =
            msg_send![msg_send![class!(NSBitmapImageRep), alloc], initWithCGImage: cg];
        let properties: Retained<AnyObject> = msg_send![class!(NSDictionary), dictionary];
        let png: Option<Retained<NSData>> =
            msg_send![&*rep?, representationUsingType: PNG, properties: &*properties];
        png.map(|png| (png.to_vec(), size.width, size.height))
    }
}
