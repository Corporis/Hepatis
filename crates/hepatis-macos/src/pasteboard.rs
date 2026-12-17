//! The general pasteboard.
#![allow(unsafe_code)]

use hepatis_core::capture::{Snapshot, SnapshotItem};
use hepatis_core::item::Data;
use hepatis_core::pasteboard as pb;
use objc2::msg_send;
use objc2::rc::Retained;
use objc2_app_kit::{NSPasteboard, NSPasteboardItem};
use objc2_foundation::{NSArray, NSData, NSString, NSURL};

fn general() -> Retained<NSPasteboard> {
    NSPasteboard::generalPasteboard()
}

fn items(pasteboard: &NSPasteboard) -> Vec<Retained<NSPasteboardItem>> {
    pasteboard.pasteboardItems().map(|items| items.to_vec()).unwrap_or_default()
}

fn strings(array: &NSArray<NSString>) -> Vec<String> {
    array.to_vec().iter().map(|s| s.to_string()).collect()
}

/// Goes up by one, or more, with every change. Polled: macOS does not tell.
pub fn change_count() -> i64 {
    general().changeCount() as i64
}

/// What is on the pasteboard, without reading any format but plain text.
pub fn snapshot(source_app: Option<String>) -> Snapshot {
    let pasteboard = general();
    let types = pasteboard.types().map(|types| strings(&types)).unwrap_or_default();
    let string = NSString::from_str(pb::STRING);
    let items = items(&pasteboard)
        .iter()
        .map(|item| {
            let types = strings(&item.types());
            let has_rich_text = types.iter().any(|t| t == pb::RTF || t == pb::HTML);
            let string = item.stringForType(&string).map(|s| s.to_string());
            SnapshotItem { types, string, has_rich_text }
        })
        .collect();
    Snapshot { source_app, types, items }
}

/// Reads the formats asked for, each as (item index, type), in that order.
pub fn read(wanted: &[(usize, String)]) -> Vec<Data> {
    let items = items(&general());
    wanted
        .iter()
        .filter_map(|(index, kind)| {
            let data = items.get(*index)?.dataForType(&NSString::from_str(kind))?;
            Some(Data { kind: kind.clone(), bytes: data.to_vec() })
        })
        .collect()
}

/// Puts an item back. File URLs go as objects, so that Finder takes them;
/// the rest as data. A marker says the copy is Hepatis's own.
pub fn write(data: &[Data]) {
    let pasteboard = general();
    pasteboard.clearContents();
    let mut urls = Vec::new();
    for d in data {
        if d.kind == pb::FILE_URL {
            let url = std::str::from_utf8(&d.bytes).ok().map(NSString::from_str);
            urls.extend(url.and_then(|url| NSURL::URLWithString(&url)));
        } else {
            pasteboard
                .setData_forType(Some(&NSData::with_bytes(&d.bytes)), &NSString::from_str(&d.kind));
        }
    }
    if !urls.is_empty() {
        let urls = NSArray::from_retained_slice(&urls);
        // SAFETY: `writeObjects:` takes an array of NSPasteboardWriting
        // objects, which NSURL is, and returns BOOL.
        let _: bool = unsafe { msg_send![&*pasteboard, writeObjects: &*urls] };
    }
    mark(&pasteboard);
}

/// Puts plain text on the pasteboard: what was typed in the search field.
pub fn write_text(text: &str) {
    let pasteboard = general();
    pasteboard.clearContents();
    pasteboard.setString_forType(&NSString::from_str(text), &NSString::from_str(pb::STRING));
    mark(&pasteboard);
}

fn mark(pasteboard: &NSPasteboard) {
    pasteboard.setString_forType(&NSString::from_str(""), &NSString::from_str(pb::FROM_HEPATIS));
    pasteboard
        .setString_forType(&NSString::from_str(crate::BUNDLE_ID), &NSString::from_str(pb::SOURCE));
}

pub fn clear() {
    general().clearContents();
}
