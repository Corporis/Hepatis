//! The plain text inside rich text, for titles. Main thread only: AppKit
//! reads HTML with WebKit.
#![allow(unsafe_code)]

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{AnyThread, msg_send};
use objc2_foundation::{NSAttributedString, NSData};

pub fn of_rtf(bytes: &[u8]) -> Option<String> {
    let data = NSData::with_bytes(bytes);
    let no_attributes = std::ptr::null_mut::<*mut AnyObject>();
    // SAFETY: AppKit's `initWithRTF:documentAttributes:` takes NSData and an
    // optional out-pointer, and returns nil for data it cannot read.
    let text: Option<Retained<NSAttributedString>> = unsafe {
        msg_send![NSAttributedString::alloc(), initWithRTF: &*data, documentAttributes: no_attributes]
    };
    text.map(|text| text.string().to_string())
}

pub fn of_html(bytes: &[u8]) -> Option<String> {
    let data = NSData::with_bytes(bytes);
    let no_attributes = std::ptr::null_mut::<*mut AnyObject>();
    // SAFETY: as above, for `initWithHTML:documentAttributes:`.
    let text: Option<Retained<NSAttributedString>> = unsafe {
        msg_send![NSAttributedString::alloc(), initWithHTML: &*data, documentAttributes: no_attributes]
    };
    text.map(|text| text.string().to_string())
}
