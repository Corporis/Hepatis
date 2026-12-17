//! What Hepatis asks of macOS beyond the popup: to be opened at login, to
//! post a notification with a sound, to open a System Settings page.
#![allow(unsafe_code)]

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool};
use objc2::{class, msg_send};
use objc2_foundation::{NSBundle, NSError, NSString, NSURL};

#[link(name = "ServiceManagement", kind = "framework")]
unsafe extern "C" {}
#[link(name = "UserNotifications", kind = "framework")]
unsafe extern "C" {}

/// Whether Hepatis runs from its .app bundle. Login items and
/// notifications need one; a bare binary would crash asking for them.
pub fn bundled() -> bool {
    NSBundle::mainBundle().bundlePath().to_string().ends_with(".app")
}

fn main_app_service() -> Option<Retained<AnyObject>> {
    if !bundled() {
        return None;
    }
    // SAFETY: `+[SMAppService mainAppService]` takes nothing and returns
    // the service for this app (macOS 13 and later).
    unsafe { msg_send![class!(SMAppService), mainAppService] }
}

/// Whether Hepatis is opened at login (the service is enabled).
pub fn launches_at_login() -> bool {
    let Some(service) = main_app_service() else { return false };
    // SAFETY: `status` takes nothing and returns SMAppServiceStatus
    // (NSInteger); 1 is "enabled".
    let status: isize = unsafe { msg_send![&*service, status] };
    status == 1
}

/// Asks to be opened at login, or not.
pub fn set_launch_at_login(on: bool) -> Result<(), String> {
    let service = main_app_service().ok_or("Hepatis is not running from its app bundle")?;
    // SAFETY: both take an NSError out-pointer and return BOOL; objc2 turns
    // that into a Result.
    let done: Result<(), Retained<NSError>> = unsafe {
        if on {
            msg_send![&*service, registerAndReturnError: _]
        } else {
            msg_send![&*service, unregisterAndReturnError: _]
        }
    };
    done.map_err(|error| error.localizedDescription().to_string())
}

/// Plays one of the system's sounds, by name ("Tink", "Pop").
pub fn play(sound: &str) {
    let name = NSString::from_str(sound);
    // SAFETY: `+[NSSound soundNamed:]` takes a name and returns a shared
    // NSSound or nil; `play` takes nothing and returns BOOL.
    unsafe {
        let sound: Option<Retained<AnyObject>> = msg_send![class!(NSSound), soundNamed: &*name];
        if let Some(sound) = sound {
            let _: Bool = msg_send![&*sound, play];
        }
    }
}

/// Opens a URL with the app that handles it: System Settings for
/// `x-apple.systempreferences:`.
pub fn open_url(url: &str) {
    let Some(url) = NSURL::URLWithString(&NSString::from_str(url)) else { return };
    let _ = objc2_app_kit::NSWorkspace::sharedWorkspace().openURL(&url);
}

/// System Settings' page for Hepatis's notifications.
pub fn notification_settings_url() -> String {
    format!("x-apple.systempreferences:com.apple.preference.notifications?id={}", crate::BUNDLE_ID)
}

/// Posts `body` as a notification, as Maccy does on a copy: only what the
/// user allowed in System Settings shows, and `sound` plays only if sounds
/// are allowed. Asks for permission the first time.
pub fn notify(body: &str, sound: &'static str) {
    if !bundled() {
        return;
    }
    let body = body.to_string();
    // SAFETY: UNUserNotificationCenter's methods are sent with the argument
    // types its header declares: option bits (NSUInteger) and completion
    // blocks taking (BOOL, NSError*), (UNNotificationSettings*) and
    // (NSError*). The blocks are copied by the callee. The settings object
    // answers `authorizationStatus`, `alertSetting`, `soundSetting` with
    // NSIntegers. Content, request and identifier are made by their own
    // class methods; nil checks stand before every use.
    unsafe {
        let center: Retained<AnyObject> =
            msg_send![class!(UNUserNotificationCenter), currentNotificationCenter];
        // UNAuthorizationOptionSound | UNAuthorizationOptionAlert.
        let options: usize = 2 | 4;
        let asked = RcBlock::new(|_granted: Bool, _error: *mut AnyObject| {});
        let _: () = msg_send![&*center, requestAuthorizationWithOptions: options, completionHandler: &*asked];
        let center_for_settings = center.clone();
        let with_settings = RcBlock::new(move |settings: *mut AnyObject| {
            if settings.is_null() {
                return;
            }
            let status: isize = msg_send![settings, authorizationStatus];
            // Authorized or provisional.
            if status != 2 && status != 3 {
                return;
            }
            let alert: isize = msg_send![settings, alertSetting];
            let sounds: isize = msg_send![settings, soundSetting];
            // UNNotificationSettingEnabled.
            let (alert, sounds) = (alert == 2, sounds == 2);
            let content: Retained<AnyObject> = msg_send![class!(UNMutableNotificationContent), new];
            if alert {
                let _: () = msg_send![&*content, setBody: &*NSString::from_str(&body)];
            }
            let uuid: Retained<AnyObject> = msg_send![class!(NSUUID), UUID];
            let id: Retained<NSString> = msg_send![&*uuid, UUIDString];
            let nothing: *const AnyObject = std::ptr::null();
            let request: Retained<AnyObject> = msg_send![
                class!(UNNotificationRequest),
                requestWithIdentifier: &*id,
                content: &*content,
                trigger: nothing
            ];
            let added = RcBlock::new(move |error: *mut AnyObject| {
                if error.is_null() && sounds {
                    play(sound);
                }
            });
            let _: () = msg_send![
                &*center_for_settings,
                addNotificationRequest: &*request,
                withCompletionHandler: &*added
            ];
        });
        let _: () =
            msg_send![&*center, getNotificationSettingsWithCompletionHandler: &*with_settings];
    }
}
