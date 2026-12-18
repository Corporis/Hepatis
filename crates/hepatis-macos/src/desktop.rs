//! The desktop around the popup: the app in front, the pointer, the
//! screens, the keys held and the accent colour. Screen coordinates are
//! AppKit's: origin at the bottom left of the main screen, y upwards.
#![allow(unsafe_code)]

use hepatis_core::keys::Mods;
use hepatis_core::layout::{Point, Rect};
use objc2::rc::Retained;
use objc2::{MainThreadMarker, class, msg_send};
use objc2_app_kit::{NSColor, NSColorSpace, NSScreen, NSWorkspace};
use objc2_foundation::{
    NSBundle, NSDate, NSDateFormatter, NSDateFormatterStyle, NSPoint, NSProcessInfo, NSRect,
    NSString,
};

/// Bundle id of the app in front, which is where a copy came from.
pub fn front_app() -> Option<String> {
    let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
    app.bundleIdentifier().map(|id| id.to_string())
}

pub fn pointer() -> Point {
    // SAFETY: `+[NSEvent mouseLocation]` takes nothing and returns an NSPoint.
    let p: NSPoint = unsafe { msg_send![class!(NSEvent), mouseLocation] };
    Point { x: p.x, y: p.y }
}

/// The modifier keys held right now, whichever app has the keyboard.
pub fn mods() -> Mods {
    // SAFETY: `+[NSEvent modifierFlags]` takes nothing and returns NSUInteger.
    let flags: usize = unsafe { msg_send![class!(NSEvent), modifierFlags] };
    let mut mods = Mods::NONE;
    for (bit, m) in
        [(17, Mods::SHIFT), (18, Mods::CONTROL), (19, Mods::OPTION), (20, Mods::COMMAND)]
    {
        if flags & (1 << bit) != 0 {
            mods |= m;
        }
    }
    mods
}

pub struct Screen {
    pub frame: Rect,
    /// Without the menu bar and the Dock.
    pub visible: Rect,
}

fn rect(r: NSRect) -> Rect {
    Rect::new(r.origin.x, r.origin.y, r.size.width, r.size.height)
}

/// Every screen; the first is the main one, whose height turns AppKit's
/// coordinates into top-down ones.
pub fn screens() -> Vec<Screen> {
    let Some(marker) = MainThreadMarker::new() else { return Vec::new() };
    NSScreen::screens(marker)
        .to_vec()
        .iter()
        .map(|screen| Screen { frame: rect(screen.frame()), visible: rect(screen.visibleFrame()) })
        .collect()
}

/// The accent colour chosen in System Settings, as sRGB.
pub fn accent() -> Option<(f32, f32, f32)> {
    let color: Retained<NSColor> = NSColor::controlAccentColor();
    let color = color.colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())?;
    // SAFETY: the colour is in an RGB space, where these three take nothing
    // and return CGFloat.
    let (r, g, b): (f64, f64, f64) = unsafe {
        (
            msg_send![&*color, redComponent],
            msg_send![&*color, greenComponent],
            msg_send![&*color, blueComponent],
        )
    };
    Some((r as f32, g as f32, b as f32))
}

/// The major version of macOS: 15, 26.
pub fn os_major() -> u32 {
    NSProcessInfo::processInfo().operatingSystemVersion().majorVersion as u32
}

/// The bundle id of the app at `path`, for the list of ignored apps.
pub fn bundle_id_of(path: &std::path::Path) -> Option<String> {
    let bundle = NSBundle::bundleWithPath(&NSString::from_str(&path.to_string_lossy()))?;
    bundle.bundleIdentifier().map(|id| id.to_string())
}

/// Opens a web address or a file with the app the user chose for it.
pub fn open(link: &str) {
    if let Some(url) = objc2_foundation::NSURL::URLWithString(&NSString::from_str(link)) {
        NSWorkspace::sharedWorkspace().openURL(&url);
    }
}

/// The name an app goes by in Finder, from its bundle id.
pub fn app_name(bundle_id: &str) -> Option<String> {
    let url = NSWorkspace::sharedWorkspace()
        .URLForApplicationWithBundleIdentifier(&NSString::from_str(bundle_id))?;
    let name = url.URLByDeletingPathExtension()?.lastPathComponent()?;
    Some(name.to_string())
}

/// A moment as the user's locale writes it: long date, short time.
pub fn date_time(unix_ms: i64) -> String {
    let date = NSDate::dateWithTimeIntervalSince1970(unix_ms as f64 / 1000.0);
    let formatter = NSDateFormatter::new();
    formatter.setDateStyle(NSDateFormatterStyle::LongStyle);
    formatter.setTimeStyle(NSDateFormatterStyle::ShortStyle);
    formatter.stringFromDate(&date).to_string()
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGWindowListCopyWindowInfo(option: u32, relative_to: u32) -> *mut objc2::runtime::AnyObject;
}

/// The frame of the front app's frontmost window on screen, as Maccy finds
/// it: the first of that app's windows in the window list, front to back.
/// Needs no permission; the frame is all it reads.
pub fn front_window() -> Option<Rect> {
    use objc2::runtime::AnyObject;
    let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
    // SAFETY: `processIdentifier` takes nothing and returns a pid_t.
    let pid: i32 = unsafe { msg_send![&*app, processIdentifier] };
    let main_height = screens().first()?.frame.height;
    // kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements.
    const OPTIONS: u32 = (1 << 0) | (1 << 4);
    // SAFETY: CGWindowListCopyWindowInfo returns a +1 CFArray of
    // CFDictionaries (or NULL), toll-free bridged to NSArray/NSDictionary;
    // `from_raw` takes that reference over and releases it. Each value is
    // checked for nil before use; numbers answer `doubleValue`/`intValue`.
    unsafe {
        let list: Retained<AnyObject> = Retained::from_raw(CGWindowListCopyWindowInfo(OPTIONS, 0))?;
        let count: usize = msg_send![&*list, count];
        let key = |name: &str| NSString::from_str(name);
        for i in 0..count {
            let info: *mut AnyObject = msg_send![&*list, objectAtIndex: i];
            let owner: *mut AnyObject = msg_send![info, objectForKey: &*key("kCGWindowOwnerPID")];
            if owner.is_null() {
                continue;
            }
            let owner: i32 = msg_send![owner, intValue];
            if owner != pid {
                continue;
            }
            let bounds: *mut AnyObject = msg_send![info, objectForKey: &*key("kCGWindowBounds")];
            if bounds.is_null() {
                return None;
            }
            let mut v = [0.0f64; 4];
            for (slot, name) in v.iter_mut().zip(["X", "Y", "Width", "Height"]) {
                let n: *mut AnyObject = msg_send![bounds, objectForKey: &*key(name)];
                if n.is_null() {
                    return None;
                }
                *slot = msg_send![n, doubleValue];
            }
            // Window bounds count down from the main screen's top.
            return Some(Rect::new(v[0], main_height - v[1] - v[3], v[2], v[3]));
        }
        None
    }
}

/// The screens' names, as System Settings shows them, in `screens` order.
pub fn screen_names() -> Vec<String> {
    let Some(marker) = MainThreadMarker::new() else { return Vec::new() };
    NSScreen::screens(marker)
        .to_vec()
        .iter()
        .map(|screen| screen.localizedName().to_string())
        .collect()
}

/// The user's languages, most preferred first, as BCP 47 tags.
pub fn preferred_languages() -> Vec<String> {
    // SAFETY: `+[NSLocale preferredLanguages]` takes nothing and returns an
    // NSArray of NSStrings.
    let languages: Retained<objc2_foundation::NSArray<NSString>> =
        unsafe { msg_send![class!(NSLocale), preferredLanguages] };
    languages.iter().map(|tag| tag.to_string()).collect()
}
