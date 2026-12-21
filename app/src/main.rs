//! Hepatis: lives in the menu bar, records what is copied, and shows it in
//! a popup under the pointer. What every key and click does is decided in
//! `hepatis-core`; this crate draws the popup and carries out the effects.

#[cfg(target_os = "macos")]
mod corporis_form;
#[cfg(target_os = "macos")]
mod corporis_tray;
#[cfg(target_os = "macos")]
mod corporis_window;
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
#[cfg(all(target_os = "macos", feature = "snapshot"))]
mod snapshot;
#[cfg(target_os = "macos")]
mod theme;
#[cfg(target_os = "macos")]
fn main() {
    // `hepatis --snapshot <dir>`, built with `--features snapshot`.
    #[cfg(feature = "snapshot")]
    {
        let args: Vec<String> = std::env::args().collect();
        if let [_, flag, dir] = args.as_slice()
            && flag == "--snapshot"
        {
            std::process::exit(match snapshot::draw(std::path::Path::new(dir)) {
                Ok(()) => 0,
                Err(error) => {
                    eprintln!("hepatis: {error}");
                    1
                }
            });
        }
    }
    shell::run();
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("Hepatis runs on macOS only.");
    std::process::exit(1);
}
