//! Hepatis: lives in the menu bar, records what is copied, and shows it in
//! a popup under the pointer. What every key and click does is decided in
//! `hepatis-core`; this crate draws the popup and carries out the effects.

#[cfg(target_os = "macos")]
mod field;
#[cfg(target_os = "macos")]
mod hotkey;
#[cfg(target_os = "macos")]
mod images;
#[cfg(target_os = "macos")]
mod popup;
#[cfg(target_os = "macos")]
mod preview;
#[cfg(target_os = "macos")]
mod settings;
#[cfg(target_os = "macos")]
mod shell;
#[cfg(target_os = "macos")]
mod theme;

#[cfg(target_os = "macos")]
fn main() {
    shell::run();
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("Hepatis runs on macOS only.");
    std::process::exit(1);
}
