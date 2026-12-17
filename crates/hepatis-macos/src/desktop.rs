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
