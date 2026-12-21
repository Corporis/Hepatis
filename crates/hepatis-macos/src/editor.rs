//! The item editor, a sheet on the popup as Maccy's is: the title, the key
//! of a pinned item, and the content as plain text.
#![allow(unsafe_code)]

use std::ffi::c_void;
use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, class, msg_send};
use objc2_app_kit::NSView;
use objc2_foundation::{NSArray, NSPoint, NSRect, NSSize, NSString};

pub enum Content<'a> {
    Text {
        text: &'a str,
        editable: bool,
        /// Shown beside "Content", in orange.
        warning: Option<&'a str>,
    },
    /// Said in place of the text: an image or files.
    NotText(&'a str),
}

pub struct Spec<'a> {
    pub heading: &'a str,
    pub title_label: &'a str,
    pub title: &'a str,
    pub title_editable: bool,
    pub key_label: &'a str,
    /// The item's key and the keys it may have, when it is pinned.
    pub pin: Option<(&'a str, &'a [String])>,
    pub content_label: &'a str,
    pub content: Content<'a>,
    pub done: &'a str,
    pub cancel: &'a str,
}

/// What Done took: the title and key as they stand, and the text if it
/// was changed.
pub struct Answer {
    pub title: String,
    pub pin: Option<String>,
    pub text: Option<String>,
}

const WIDTH: f64 = 540.0;
const LABEL: f64 = 80.0;
const ROW: f64 = 24.0;
const CONTENT: f64 = 220.0;

fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}

/// Shows the editor on the window of `view`; `done` gets the answer, or
/// None for Cancel (or no window to show it on).
pub fn open(view: NonNull<c_void>, spec: &Spec<'_>, done: impl Fn(Option<Answer>) + 'static) {
    if MainThreadMarker::new().is_none() {
        return done(None);
    }
    // SAFETY: `view` is the NSView of a live GPUI window, on the main thread.
    let view: &NSView = unsafe { view.cast::<NSView>().as_ref() };
    let Some(window) = view.window() else { return done(None) };
    let s = NSString::from_str;
    let rows = if spec.pin.is_some() { 3.0 } else { 2.0 };
    let height = rows * (ROW + 8.0) + CONTENT;
    // SAFETY: AppKit messages sent with the types AppKit declares: frames
    // are NSRects, titles NSStrings, flags BOOLs, the border type an
    // NSBorderType (NSUInteger, 2: bezel). `+[NSTextView scrollableTextView]`
    // returns a scroll view whose document view is the text view. The
    // completion block gets an NSModalResponse (1000: the first button)
    // and reads the controls it keeps alive.
    unsafe {
        let accessory: Retained<AnyObject> = msg_send![
            msg_send![class!(NSView), alloc],
            initWithFrame: rect(0.0, 0.0, WIDTH, height)
        ];
        let label = |text: &str, frame: NSRect| {
            let label: Retained<AnyObject> =
                msg_send![class!(NSTextField), labelWithString: &*s(text)];
            let _: () = msg_send![&*label, setFrame: frame];
            let _: () = msg_send![&*accessory, addSubview: &*label];
            label
        };
        let mut top = height - ROW;
        label(spec.title_label, rect(0.0, top, LABEL, ROW - 4.0));
        let title: Retained<AnyObject> =
            msg_send![class!(NSTextField), textFieldWithString: &*s(spec.title)];
        let _: () =
            msg_send![&*title, setFrame: rect(LABEL + 10.0, top, WIDTH - LABEL - 10.0, ROW - 2.0)];
        let _: () = msg_send![&*title, setEnabled: spec.title_editable];
        let _: () = msg_send![&*accessory, addSubview: &*title];

        let key: Option<Retained<AnyObject>> = spec.pin.map(|(current, keys)| {
            top -= ROW + 8.0;
            label(spec.key_label, rect(0.0, top, LABEL, ROW - 4.0));
            let button: Retained<AnyObject> = msg_send![
                msg_send![class!(NSPopUpButton), alloc],
                initWithFrame: rect(LABEL + 6.0, top - 2.0, 220.0, ROW + 2.0),
                pullsDown: false
            ];
            let label = |k: &str| s(if k.is_empty() { "—" } else { k });
            let titles: Vec<Retained<NSString>> = keys.iter().map(|k| label(k)).collect();
            let titles = NSArray::from_retained_slice(&titles);
            let _: () = msg_send![&*button, addItemsWithTitles: &*titles];
            let _: () = msg_send![&*button, selectItemWithTitle: &*label(current)];
            let _: () = msg_send![&*accessory, addSubview: &*button];
            button
        });

        top -= ROW + 8.0;
        let heading: Retained<AnyObject> =
            label(spec.content_label, rect(0.0, top, LABEL, ROW - 4.0));
        let bold: Retained<AnyObject> = msg_send![class!(NSFont), boldSystemFontOfSize: 13.0f64];
        let _: () = msg_send![&*heading, setFont: &*bold];
        let (original, text_view): (String, Option<Retained<AnyObject>>) = match spec.content {
            Content::Text { text, editable, warning } => {
                if let Some(warning) = warning {
                    let warn = label(
                        &format!("⚠︎ {warning}"),
                        rect(LABEL + 10.0, top, WIDTH - LABEL - 10.0, ROW - 4.0),
                    );
                    let orange: Retained<AnyObject> = msg_send![class!(NSColor), systemOrangeColor];
                    let _: () = msg_send![&*warn, setTextColor: &*orange];
                }
                let scroll: Retained<AnyObject> = msg_send![class!(NSTextView), scrollableTextView];
                let _: () = msg_send![&*scroll, setFrame: rect(0.0, 0.0, WIDTH, top - 6.0)];
                let _: () = msg_send![&*scroll, setBorderType: 2usize];
                let view: Retained<AnyObject> = msg_send![&*scroll, documentView];
                let _: () = msg_send![&*view, setRichText: false];
                let _: () = msg_send![&*view, setString: &*s(text)];
                let _: () = msg_send![&*view, setEditable: editable];
                let _: () = msg_send![&*accessory, addSubview: &*scroll];
                (text.to_string(), Some(view))
            }
            Content::NotText(said) => {
                let note = label(said, rect(0.0, top - 30.0, WIDTH, ROW - 4.0));
                let gray: Retained<AnyObject> = msg_send![class!(NSColor), secondaryLabelColor];
                let _: () = msg_send![&*note, setTextColor: &*gray];
                (String::new(), None)
            }
        };

        let alert: Retained<AnyObject> = msg_send![class!(NSAlert), new];
        let _: () = msg_send![&*alert, setMessageText: &*s(spec.heading)];
        let _: *mut AnyObject = msg_send![&*alert, addButtonWithTitle: &*s(spec.done)];
        let _: *mut AnyObject = msg_send![&*alert, addButtonWithTitle: &*s(spec.cancel)];
        let _: () = msg_send![&*alert, setAccessoryView: &*accessory];
        let _: () = msg_send![&*alert, layout];
        let alert_window: *mut AnyObject = msg_send![&*alert, window];
        if !alert_window.is_null() {
            let first: &AnyObject =
                if spec.title_editable { &title } else { key.as_deref().unwrap_or(&title) };
            let _: () = msg_send![alert_window, setInitialFirstResponder: first];
        }
        let handler = RcBlock::new(move |response: isize| {
            if response != 1000 {
                return done(None);
            }
            let title_text: Retained<NSString> = msg_send![&*title, stringValue];
            let pin = key.as_ref().and_then(|button| {
                let chosen: Option<Retained<NSString>> = msg_send![&**button, titleOfSelectedItem];
                chosen.map(|c| c.to_string()).map(|k| if k == "—" { String::new() } else { k })
            });
            let text = text_view.as_ref().and_then(|view| {
                let now: Retained<NSString> = msg_send![&**view, string];
                let now = now.to_string();
                (now != original).then_some(now)
            });
            done(Some(Answer { title: title_text.to_string(), pin, text }));
        });
        let _: () =
            msg_send![&*alert, beginSheetModalForWindow: &*window, completionHandler: &*handler];
    }
}
