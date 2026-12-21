//! Clipboard history logic. No platform API and no UI toolkit: everything
//! here runs, and is tested, on Linux.
//!
//! Behaviour follows Maccy 2.8.0. The platform layer reads the pasteboard and
//! posts keys; the app draws. What is recorded, how it is ordered, what a key
//! does and where the popup goes is decided here.

// Highlights are lists of ranges, and a list of one range is common.
#![allow(clippy::single_range_in_vec_init)]

pub mod app;
pub mod capture;
pub mod edit;
pub mod footer;
pub mod history;
pub mod hook;
pub mod item;
pub mod keys;
pub mod l10n;
pub mod layout;
pub mod pasteboard;
pub mod pins;
pub mod preview;
pub mod search;
pub mod settings;
pub mod source;
pub mod store;
pub mod thumbnail;

pub use app::{App, Effect, Target};
pub use history::History;
pub use item::Item;
pub use settings::Settings;
pub use store::Store;
