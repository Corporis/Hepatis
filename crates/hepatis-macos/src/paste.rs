//! Pressing ⌘V in the app in front, which macOS allows only to apps the
//! user has trusted under Accessibility.
#![allow(unsafe_code)]

use std::ffi::c_void;

use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use objc2_foundation::NSString;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventSourceCreate(state: i32) -> *mut c_void;
    fn CGEventSourceSetLocalEventsFilterDuringSuppressionState(
        source: *mut c_void,
        filter: u32,
        state: u32,
    );
    fn CGEventCreateKeyboardEvent(source: *mut c_void, key: u16, down: bool) -> *mut c_void;
    fn CGEventSetFlags(event: *mut c_void, flags: u64);
    fn CGEventPost(tap: u32, event: *mut c_void);
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(cf: *const c_void);
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn AXIsProcessTrustedWithOptions(options: *const c_void) -> bool;
}

const COMBINED_SESSION_STATE: i32 = 0;
const SESSION_EVENT_TAP: u32 = 1;
/// Mouse and system events stay allowed while the keys are posted.
const PERMIT_MOUSE_AND_SYSTEM: u32 = 1 | 4;
const SUPPRESSION_INTERVAL: u32 = 0;
/// ⌘, with the bit that says it is the left one.
const COMMAND: u64 = 0x0010_0000 | 0x0000_0008;
/// V on an ANSI keyboard.
const KEY_V: u16 = 9;

pub fn is_trusted() -> bool {
    // SAFETY: no arguments; reads the TCC state.
    unsafe { AXIsProcessTrusted() }
}

/// Shows macOS's own "would like to control this computer" prompt, which
/// leads to System Settings › Privacy & Security › Accessibility.
pub fn ask_to_be_trusted() {
    let key = NSString::from_str("AXTrustedCheckOptionPrompt");
    // SAFETY: an NSDictionary is a CFDictionary; the key is the value of
    // kAXTrustedCheckOptionPrompt and the object is a boolean NSNumber. Both
    // messages are standard class constructors returning autoreleased objects.
    unsafe {
        let yes: *mut AnyObject = msg_send![class!(NSNumber), numberWithBool: true];
        let options: *mut AnyObject =
            msg_send![class!(NSDictionary), dictionaryWithObject: yes, forKey: &*key];
        AXIsProcessTrustedWithOptions(options.cast());
    }
}

/// ⌘V down and up. Does nothing when macOS will not make the events.
pub fn press() {
    // SAFETY: Core Graphics calls with the values their headers name. Every
    // object made here is checked for null and released before returning.
    unsafe {
        let source = CGEventSourceCreate(COMBINED_SESSION_STATE);
        if !source.is_null() {
            CGEventSourceSetLocalEventsFilterDuringSuppressionState(
                source,
                PERMIT_MOUSE_AND_SYSTEM,
                SUPPRESSION_INTERVAL,
            );
        }
        for down in [true, false] {
            let event = CGEventCreateKeyboardEvent(source, KEY_V, down);
            if !event.is_null() {
                CGEventSetFlags(event, COMMAND);
                CGEventPost(SESSION_EVENT_TAP, event);
                CFRelease(event);
            }
        }
        if !source.is_null() {
            CFRelease(source);
        }
    }
}
