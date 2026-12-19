//! What the preview beside the popup says about the highlighted item.

use crate::item::Item;
use crate::settings::Settings;

/// Text longer than this is cut in the preview; the rest is still copied.
pub const MAX_TEXT_CHARS: usize = 10_000;

/// The text the preview shows, cut to [`MAX_TEXT_CHARS`].
pub fn text(full: &str) -> String {
    match full.char_indices().nth(MAX_TEXT_CHARS) {
        Some((at, _)) => format!("{}…", &full[..at]),
        None => full.to_string(),
    }
}

/// A size on disk as Finder writes it: decimal units.
pub fn byte_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1000 {
        return format!("{bytes} {}", crate::l10n::t("bytes"));
    }
    let mut value = bytes as f64 / 1000.0;
    let mut unit = 0;
    while value >= 1000.0 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    // Kilobytes are whole; larger units keep one decimal.
    if unit == 0 {
        format!("{value:.0} {}", UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// The lines under the preview's two buttons.
pub fn hints(item: &Item, settings: &Settings, preview_open: bool) -> Vec<String> {
    let pin = if item.is_pinned() { "Press {} to unpin." } else { "Press {} to pin." };
    let preview =
        if preview_open { "Press {} to hide preview." } else { "Press {} to show preview." };
    [
        (pin, settings.pin_shortcut),
        ("Press {} to delete.", settings.delete_shortcut),
        (preview, settings.preview_shortcut),
    ]
    .into_iter()
    .map(|(text, shortcut)| crate::l10n::t(text).replace("{}", &shortcut.to_string()))
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_read_as_in_finder() {
        assert_eq!(byte_size(512), "512 bytes");
        assert_eq!(byte_size(1_500), "2 KB");
        assert_eq!(byte_size(250_000), "250 KB");
        assert_eq!(byte_size(3_400_000), "3.4 MB");
        assert_eq!(byte_size(25_300_000), "25.3 MB");
    }

    #[test]
    fn long_text_is_cut() {
        let long = "字".repeat(MAX_TEXT_CHARS + 5);
        let cut = text(&long);
        assert_eq!(cut.chars().count(), MAX_TEXT_CHARS + 1);
        assert!(cut.ends_with('…'));
        assert_eq!(text("short"), "short");
    }

    #[test]
    fn hints_name_the_shortcuts() {
        let settings = Settings::default();
        let mut item = Item {
            id: 1,
            application: None,
            first_copied_at: 0,
            last_copied_at: 0,
            number_of_copies: 1,
            pin: None,
            title: String::new(),
            contents: Vec::new(),
            kept_at: None,
        };
        assert_eq!(
            hints(&item, &settings, true),
            ["Press ⌥P to pin.", "Press ⌥⌫ to delete.", "Press ⌃Space to hide preview."]
        );
        item.pin = Some("b".into());
        assert_eq!(hints(&item, &settings, true)[0], "Press ⌥P to unpin.");
    }
}
