//! The entries under the history: clear, preferences, about, quit.

use crate::keys::{Key, Mods, Shortcut};
use crate::settings::Settings;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Entry {
    Clear,
    ClearAll,
    Preferences,
    About,
    Quit,
}

const CLEAR_MODS: Mods = Mods::COMMAND.union(Mods::OPTION);
const CLEAR_ALL_MODS: Mods = CLEAR_MODS.union(Mods::SHIFT);

/// What the alert before clearing says.
pub struct Confirmation {
    pub message: &'static str,
    pub comment: &'static str,
    pub confirm: &'static str,
    pub cancel: &'static str,
    /// The checkbox that stops the alert from showing again.
    pub suppress: &'static str,
}

pub const CLEAR_CONFIRMATION: Confirmation = Confirmation {
    message: "Are you sure you want to clear the history?",
    comment: "You can't undo this action.",
    confirm: "Clear",
    cancel: "Cancel",
    suppress: "Don't ask again",
};

impl Entry {
    pub fn title(self) -> &'static str {
        crate::l10n::t(match self {
            Entry::Clear => "Clear",
            Entry::ClearAll => "Clear all",
            Entry::Preferences => "Preferences…",
            Entry::About => "About",
            Entry::Quit => "Quit",
        })
    }

    pub fn help(self) -> Option<&'static str> {
        let help = match self {
            Entry::Clear => Some("Clear unpinned items.\nSelect with ⇧ to clear all."),
            Entry::ClearAll => Some("Clear all items."),
            Entry::Preferences => None,
            Entry::About => Some("Read more about the application."),
            Entry::Quit => Some("Quit the application."),
        };
        help.map(crate::l10n::t)
    }

    pub fn shortcut(self) -> Option<Shortcut> {
        match self {
            Entry::Clear => Some(Shortcut::new(Key::Delete, CLEAR_MODS)),
            Entry::ClearAll => Some(Shortcut::new(Key::Delete, CLEAR_ALL_MODS)),
            Entry::Preferences => Some(Shortcut::new(Key::Char(','), Mods::COMMAND)),
            Entry::About => None,
            Entry::Quit => Some(Shortcut::new(Key::Char('q'), Mods::COMMAND)),
        }
    }

    /// Clearing asks first, unless the user said not to ask again.
    pub fn confirmation(self) -> Option<&'static Confirmation> {
        matches!(self, Entry::Clear | Entry::ClearAll).then_some(&CLEAR_CONFIRMATION)
    }
}

/// Whether the held modifiers turn "Clear" into "Clear all": some of ⇧⌥⌘
/// that is more than ⌥⌘ — in practice, ⇧ held.
pub fn clear_all_pressed(mods: Mods) -> bool {
    !mods.is_empty() && !mods.is_subset_of(CLEAR_MODS) && mods.is_subset_of(CLEAR_ALL_MODS)
}

/// The entries shown, top to bottom. "Clear" and "Clear all" share a row.
pub fn visible(settings: &Settings, mods: Mods) -> Vec<Entry> {
    if !settings.show_footer {
        return Vec::new();
    }
    let clear = if clear_all_pressed(mods) { Entry::ClearAll } else { Entry::Clear };
    vec![clear, Entry::Preferences, Entry::About, Entry::Quit]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shift_turns_clear_into_clear_all() {
        let settings = Settings::default();
        assert_eq!(visible(&settings, Mods::NONE)[0], Entry::Clear);
        assert_eq!(visible(&settings, Mods::COMMAND | Mods::OPTION)[0], Entry::Clear);
        assert_eq!(visible(&settings, Mods::SHIFT)[0], Entry::ClearAll);
        assert_eq!(visible(&settings, CLEAR_ALL_MODS)[0], Entry::ClearAll);
        // ⌃ is in neither shortcut.
        assert_eq!(visible(&settings, Mods::SHIFT | Mods::CONTROL)[0], Entry::Clear);
    }

    #[test]
    fn a_hidden_footer_has_no_entries() {
        let settings = Settings { show_footer: false, ..Settings::default() };
        assert!(visible(&settings, Mods::NONE).is_empty());
    }

    #[test]
    fn shortcuts_read_as_in_the_menu() {
        assert_eq!(Entry::Clear.shortcut().unwrap().to_string(), "⌥⌘⌫");
        assert_eq!(Entry::ClearAll.shortcut().unwrap().to_string(), "⌥⇧⌘⌫");
        assert_eq!(Entry::Preferences.shortcut().unwrap().to_string(), "⌘,");
        assert_eq!(Entry::Quit.shortcut().unwrap().to_string(), "⌘Q");
    }
}
