//! Pressing ⌘V, or ⌘C for the keep shortcut, in the app in front, which
//! macOS allows only to apps the user has trusted under Accessibility.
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
    fn CGEventSetIntegerValueField(event: *mut c_void, field: u32, value: i64);
    fn CGEventPost(tap: u32, event: *mut c_void);
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(cf: *const c_void);
}

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn TISCopyCurrentKeyboardLayoutInputSource() -> *mut c_void;
    fn TISGetInputSourceProperty(source: *mut c_void, key: *const c_void) -> *mut c_void;
    static kTISPropertyUnicodeKeyLayoutData: *const c_void;
    static kTISPropertyLocalizedName: *const c_void;
    fn LMGetKbdType() -> u8;
    fn UCKeyTranslate(
        layout: *const c_void,
        key: u16,
        action: u16,
        modifiers: u32,
        keyboard: u32,
        options: u32,
        dead_keys: *mut u32,
        max: usize,
        length: *mut usize,
        chars: *mut u16,
    ) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFDataGetBytePtr(data: *const c_void) -> *const u8;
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
/// V and C on an ANSI keyboard.
const KEY_V: u16 = 9;
const KEY_C: u16 = 8;
/// kCGEventSourceUserData.
const SOURCE_USER_DATA: u32 = 42;
/// Set on the keys Hepatis presses, so that its own ⌘C is not counted as
/// the user's (keytap.rs).
pub const OWN_KEYS: i64 = 0x4845_5041; // "HEPA"
/// kUCKeyActionDisplay, kUCKeyTranslateNoDeadKeysBit.
const DISPLAY: u16 = 3;
const NO_DEAD_KEYS: u32 = 1;

/// The key that types "v" on the keyboard layout in use, as Maccy finds
/// it: on Dvorak it is not the ANSI V. Layouts whose name ends in "⌘"
/// switch to QWERTY while ⌘ is held, so there it is the ANSI V again.
pub fn v_key() -> u16 {
    key_for(b'v', KEY_V)
}

/// The key that types "c", found the same way.
pub fn c_key() -> u16 {
    key_for(b'c', KEY_C)
}

/// The key that types `letter` on the layout in use while ⌘ is held, or
/// `ansi` when none does.
fn key_for(letter: u8, ansi: u16) -> u16 {
    // SAFETY: Text Input Sources calls as their headers declare. The input
    // source is a +1 reference, released at the end; the properties belong
    // to it. The layout data is a CFData holding a UCKeyboardLayout, read
    // only while the source is alive. Every pointer is checked for null.
    unsafe {
        let source = TISCopyCurrentKeyboardLayoutInputSource();
        if source.is_null() {
            return ansi;
        }
        let name = TISGetInputSourceProperty(source, kTISPropertyLocalizedName);
        let switches =
            name.cast::<NSString>().as_ref().is_some_and(|name| name.to_string().ends_with('⌘'));
        let data = TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData);
        let mut found = None;
        if !switches && !data.is_null() {
            let layout = CFDataGetBytePtr(data).cast::<c_void>();
            let keyboard = LMGetKbdType() as u32;
            for key in 0..128u16 {
                let mut dead = 0u32;
                let mut chars = [0u16; 4];
                let mut length = 0usize;
                let status = UCKeyTranslate(
                    layout,
                    key,
                    DISPLAY,
                    0,
                    keyboard,
                    NO_DEAD_KEYS,
                    &mut dead,
                    chars.len(),
                    &mut length,
                    chars.as_mut_ptr(),
                );
                if status == 0 && length == 1 && chars[0] == u16::from(letter) {
                    found = Some(key);
                    break;
                }
            }
        }
        CFRelease(source);
        found.unwrap_or(ansi)
    }
}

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
    press_with_command(v_key());
}

/// ⌘C down and up, for the keep shortcut.
pub fn press_copy() {
    press_with_command(c_key());
}

fn press_with_command(key: u16) {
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
            let event = CGEventCreateKeyboardEvent(source, key, down);
            if !event.is_null() {
                CGEventSetFlags(event, COMMAND);
                CGEventSetIntegerValueField(event, SOURCE_USER_DATA, OWN_KEYS);
                CGEventPost(SESSION_EVENT_TAP, event);
                CFRelease(event);
            }
        }
        if !source.is_null() {
            CFRelease(source);
        }
    }
}
