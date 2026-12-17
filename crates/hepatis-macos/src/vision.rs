//! The text in an image, read by Vision as Maccy does, so that a copied
//! screenshot can be found by what it says.
#![allow(unsafe_code)]

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool};
use objc2::{class, msg_send};
use objc2_foundation::{NSData, NSError, NSString};

#[link(name = "Vision", kind = "framework")]
unsafe extern "C" {}

/// The lines of text Vision finds in the image, joined by newlines; None
/// when it cannot read the image. Slow: call it off the main thread.
pub fn recognize(bytes: &[u8]) -> Option<String> {
    let data = NSData::with_bytes(bytes);
    // SAFETY: each message goes to the class or object it belongs to with
    // the types Vision declares: the handler takes NSData and an options
    // dictionary; the request's level is an NSInteger (0: accurate) and its
    // language detection a BOOL; `performRequests:error:` takes an NSArray
    // and an NSError out-pointer; results are an NSArray of observations,
    // each answering `topCandidates:` (NSUInteger) with an NSArray of
    // candidates that answer `string`. Nils are checked.
    unsafe {
        let options: Retained<AnyObject> = msg_send![class!(NSDictionary), dictionary];
        let handler: Option<Retained<AnyObject>> = msg_send![
            msg_send![class!(VNImageRequestHandler), alloc],
            initWithData: &*data,
            options: &*options
        ];
        let handler = handler?;
        let request: Retained<AnyObject> = msg_send![class!(VNRecognizeTextRequest), new];
        let _: () = msg_send![&*request, setRecognitionLevel: 0isize];
        let _: () = msg_send![&*request, setAutomaticallyDetectsLanguage: true];
        let requests: Retained<AnyObject> = msg_send![class!(NSArray), arrayWithObject: &*request];
        let mut error: *mut NSError = std::ptr::null_mut();
        let done: Bool = msg_send![&*handler, performRequests: &*requests, error: &mut error];
        if !done.as_bool() {
            return None;
        }
        let results: Option<Retained<AnyObject>> = msg_send![&*request, results];
        let results = results?;
        let count: usize = msg_send![&*results, count];
        let mut lines = Vec::with_capacity(count);
        for i in 0..count {
            let observation: *mut AnyObject = msg_send![&*results, objectAtIndex: i];
            let candidates: *mut AnyObject = msg_send![observation, topCandidates: 1usize];
            if candidates.is_null() {
                continue;
            }
            let first: *mut AnyObject = msg_send![candidates, firstObject];
            if first.is_null() {
                continue;
            }
            let text: *mut NSString = msg_send![first, string];
            if let Some(text) = text.as_ref() {
                lines.push(text.to_string());
            }
        }
        Some(lines.join("\n"))
    }
}
