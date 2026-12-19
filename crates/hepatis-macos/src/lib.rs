//! What macOS does for Hepatis: reading and writing the pasteboard, pressing
//! ⌘V in the app in front, seeing ⌘C, running the user's hooks, and the
//! screens and pointer the popup is placed by. The only crate with
//! `unsafe`, one module at a time.
//!
//! Empty on any other system, so the workspace still builds and tests there.
#![cfg(target_os = "macos")]

pub mod alert;
pub mod desktop;
pub mod editor;
pub mod hooks;
pub mod image;
pub mod keytap;
pub mod paste;
pub mod pasteboard;
pub mod status;
pub mod system;
pub mod text;
pub mod vision;
pub mod window;

/// The bundle id; also written to the pasteboard as the source of a copy.
pub const BUNDLE_ID: &str = "dev.corporis.hepatis";
