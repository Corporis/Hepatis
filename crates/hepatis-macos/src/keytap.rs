//! Seeing ⌘C pressed anywhere, so that ⌘C twice can keep a copy
//! (HEP-KEEP-001). A listen-only event tap on key presses: it changes and
//! holds back nothing, and looks at ⌘C alone. macOS allows it only to apps
//! the user has allowed under Input Monitoring.
#![allow(unsafe_code)]

use std::ffi::c_void;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicPtr, Ordering};

use crate::paste;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGPreflightListenEventAccess() -> bool;
    fn CGRequestListenEventAccess() -> bool;
    fn CGEventTapCreate(
        tap: u32,
        place: u32,
        options: u32,
        events_of_interest: u64,
        callback: extern "C" fn(*mut c_void, u32, *mut c_void, *mut c_void) -> *mut c_void,
        user_info: *mut c_void,
    ) -> *mut c_void;
    fn CGEventTapEnable(tap: *mut c_void, enable: bool);
    fn CGEventGetFlags(event: *mut c_void) -> u64;
    fn CGEventGetIntegerValueField(event: *mut c_void, field: u32) -> i64;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFMachPortCreateRunLoopSource(
        allocator: *const c_void,
        port: *mut c_void,
        order: isize,
    ) -> *mut c_void;
    fn CFRunLoopGetMain() -> *mut c_void;
    fn CFRunLoopAddSource(run_loop: *mut c_void, source: *mut c_void, mode: *const c_void);
    fn CFRelease(cf: *const c_void);
    static kCFRunLoopCommonModes: *const c_void;
}

const SESSION_EVENT_TAP: u32 = 1;
const HEAD_INSERT: u32 = 0;
const LISTEN_ONLY: u32 = 1;
const KEY_DOWN: u32 = 10;
const DISABLED_BY_TIMEOUT: u32 = 0xFFFF_FFFE;
const DISABLED_BY_USER_INPUT: u32 = 0xFFFF_FFFF;
const FIELD_AUTOREPEAT: u32 = 8;
const FIELD_KEYCODE: u32 = 9;
const FIELD_USER_DATA: u32 = 42;
const FLAG_SHIFT: u64 = 0x0002_0000;
const FLAG_CONTROL: u64 = 0x0004_0000;
const FLAG_OPTION: u64 = 0x0008_0000;
const FLAG_COMMAND: u64 = 0x0010_0000;

static TAP: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static ON_COPY: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

/// Whether the user allowed Hepatis under Input Monitoring.
pub fn allowed() -> bool {
    // SAFETY: no arguments; reads the TCC state.
    unsafe { CGPreflightListenEventAccess() }
}

/// Shows macOS's own prompt, once; after that, System Settings decides.
pub fn ask() -> bool {
    // SAFETY: no arguments.
    unsafe { CGRequestListenEventAccess() }
}

/// Calls `on_copy` on the main thread for each ⌘C the user presses, from
/// now on. False when macOS would not make the tap: not allowed yet.
/// `on_copy` is set the first time; later calls only turn the tap on.
pub fn watch(on_copy: impl Fn() + Send + Sync + 'static) -> bool {
    let _ = ON_COPY.set(Box::new(on_copy));
    let tap = TAP.load(Ordering::Acquire);
    if !tap.is_null() {
        // SAFETY: the tap made below, never released.
        unsafe { CGEventTapEnable(tap, true) };
        return true;
    }
    // SAFETY: Core Graphics and Core Foundation calls as their headers
    // declare. The tap is kept for the life of the app; its run loop source
    // is added to the main run loop, which retains it, and released here.
    unsafe {
        let tap = CGEventTapCreate(
            SESSION_EVENT_TAP,
            HEAD_INSERT,
            LISTEN_ONLY,
            1 << KEY_DOWN,
            callback,
            std::ptr::null_mut(),
        );
        if tap.is_null() {
            return false;
        }
        let source = CFMachPortCreateRunLoopSource(std::ptr::null(), tap, 0);
        if source.is_null() {
            CFRelease(tap);
            return false;
        }
        CFRunLoopAddSource(CFRunLoopGetMain(), source, kCFRunLoopCommonModes);
        CFRelease(source);
        CGEventTapEnable(tap, true);
        TAP.store(tap, Ordering::Release);
    }
    true
}

/// Stops seeing ⌘C until [`watch`] again.
pub fn stop() {
    let tap = TAP.load(Ordering::Acquire);
    if !tap.is_null() {
        // SAFETY: the tap made by `watch`, never released.
        unsafe { CGEventTapEnable(tap, false) };
    }
}

extern "C" fn callback(
    _proxy: *mut c_void,
    kind: u32,
    event: *mut c_void,
    _user_info: *mut c_void,
) -> *mut c_void {
    if kind == DISABLED_BY_TIMEOUT || kind == DISABLED_BY_USER_INPUT {
        // macOS turns a slow tap off; this one is quick, so it goes on again.
        let tap = TAP.load(Ordering::Acquire);
        if !tap.is_null() {
            // SAFETY: the tap made by `watch`.
            unsafe { CGEventTapEnable(tap, true) };
        }
        return event;
    }
    if kind != KEY_DOWN || event.is_null() {
        return event;
    }
    // SAFETY: a key-down event handed to the callback, alive during it.
    let (flags, repeat, key, user_data) = unsafe {
        (
            CGEventGetFlags(event),
            CGEventGetIntegerValueField(event, FIELD_AUTOREPEAT),
            CGEventGetIntegerValueField(event, FIELD_KEYCODE),
            CGEventGetIntegerValueField(event, FIELD_USER_DATA),
        )
    };
    let only_command =
        flags & FLAG_COMMAND != 0 && flags & (FLAG_SHIFT | FLAG_CONTROL | FLAG_OPTION) == 0;
    if only_command
        && repeat == 0
        && user_data != paste::OWN_KEYS
        && key == i64::from(paste::c_key())
        && let Some(on_copy) = ON_COPY.get()
    {
        on_copy();
    }
    event
}
