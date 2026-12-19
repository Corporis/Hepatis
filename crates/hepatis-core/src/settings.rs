//! Every setting, with Maccy 2.8.0's defaults, kept as TOML. Keeping
//! (spec/hooks.md) is Hepatis's own, and moves the popup to ⇧⌘V.

use serde::{Deserialize, Serialize};

use crate::keys::{Key, Mods, Shortcut};
use crate::pasteboard;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchMode {
    #[default]
    Exact,
    Fuzzy,
    Regexp,
    Mixed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SortBy {
    #[default]
    LastCopiedAt,
    FirstCopiedAt,
    NumberOfCopies,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PinTo {
    #[default]
    Top,
    Bottom,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PopupPosition {
    #[default]
    Cursor,
    StatusItem,
    Window,
    Center,
    LastPosition,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HighlightMatch {
    #[default]
    Bold,
    Italic,
    Underline,
    Color,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchVisibility {
    #[default]
    Always,
    DuringSearch,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MenuIcon {
    #[default]
    Hepatis,
    Clipboard,
    Scissors,
    Paperclip,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    // General
    pub popup_shortcut: Shortcut,
    pub pin_shortcut: Shortcut,
    pub delete_shortcut: Shortcut,
    pub preview_shortcut: Shortcut,
    pub search_mode: SearchMode,
    pub paste_by_default: bool,
    pub remove_formatting_by_default: bool,

    // Keep (HEP-KEEP-*; not in Maccy)
    /// System-wide: copy, and keep what was copied.
    pub keep_shortcut: Shortcut,
    /// In the popup: keep the highlighted item.
    pub keep_item_shortcut: Shortcut,
    /// ⌘C twice keeps the copy.
    pub keep_on_double_copy: bool,

    // Storage
    pub enabled_types: Vec<String>,
    pub history_size: usize,
    pub sort_by: SortBy,

    // Appearance
    pub popup_position: PopupPosition,
    pub popup_screen: usize,
    pub pin_to: PinTo,
    pub image_max_height: u32,
    pub preview_delay_ms: u32,
    pub open_preview_automatically: bool,
    pub highlight_match: HighlightMatch,
    pub show_special_symbols: bool,
    pub show_hex_color_swatch: bool,
    pub show_in_status_bar: bool,
    pub menu_icon: MenuIcon,
    pub show_recent_copy_in_menu_bar: bool,
    pub show_search: bool,
    pub search_visibility: SearchVisibility,
    pub show_title: bool,
    pub show_application_icons: bool,
    pub show_footer: bool,

    // Ignore
    pub ignored_apps: Vec<String>,
    pub ignore_all_apps_except_listed: bool,
    pub ignored_types: Vec<String>,
    pub ignore_regexp: Vec<String>,

    // Advanced
    pub ignore_events: bool,
    pub ignore_only_next_event: bool,
    pub clear_on_quit: bool,
    pub clear_system_clipboard: bool,
    pub clipboard_check_interval: f64,

    // What the app remembers rather than what the user sets.
    pub suppress_clear_alert: bool,
    pub pin_order: Vec<String>,
    pub window_size: (f64, f64),
    /// Where the popup's top centre sits, as fractions of the visible screen.
    pub window_position: (f64, f64),
    pub preview_width: f64,
}

impl Default for Settings {
    fn default() -> Self {
        let all = [&pasteboard::FILES[..], &pasteboard::IMAGES[..], &pasteboard::TEXT[..]];
        Self {
            // Maccy's ⇧⌘C keeps here (spec/hooks.md).
            popup_shortcut: Shortcut::new(Key::Char('v'), Mods::COMMAND | Mods::SHIFT),
            pin_shortcut: Shortcut::new(Key::Char('p'), Mods::OPTION),
            delete_shortcut: Shortcut::new(Key::Delete, Mods::OPTION),
            preview_shortcut: Shortcut::new(Key::Space, Mods::CONTROL),
            search_mode: SearchMode::Exact,
            paste_by_default: false,
            remove_formatting_by_default: false,
            keep_shortcut: Shortcut::new(Key::Char('c'), Mods::COMMAND | Mods::SHIFT),
            keep_item_shortcut: Shortcut::new(Key::Char('s'), Mods::COMMAND),
            keep_on_double_copy: true,
            enabled_types: all.concat().iter().map(|s| s.to_string()).collect(),
            history_size: 200,
            sort_by: SortBy::LastCopiedAt,
            popup_position: PopupPosition::Cursor,
            popup_screen: 0,
            pin_to: PinTo::Top,
            image_max_height: 40,
            preview_delay_ms: 1500,
            open_preview_automatically: true,
            highlight_match: HighlightMatch::Bold,
            show_special_symbols: true,
            show_hex_color_swatch: true,
            show_in_status_bar: true,
            menu_icon: MenuIcon::Hepatis,
            show_recent_copy_in_menu_bar: false,
            show_search: true,
            search_visibility: SearchVisibility::Always,
            show_title: true,
            show_application_icons: false,
            show_footer: true,
            ignored_apps: Vec::new(),
            ignore_all_apps_except_listed: false,
            ignored_types: pasteboard::DEFAULT_IGNORED.iter().map(|s| s.to_string()).collect(),
            ignore_regexp: Vec::new(),
            ignore_events: false,
            ignore_only_next_event: false,
            clear_on_quit: false,
            clear_system_clipboard: false,
            clipboard_check_interval: 0.5,
            suppress_clear_alert: false,
            pin_order: Vec::new(),
            window_size: (450.0, 800.0),
            window_position: (0.5, 0.8),
            preview_width: 400.0,
        }
    }
}

impl Settings {
    /// Reads settings; a key that is missing keeps its default, and values
    /// out of range are brought back into it.
    pub fn from_toml(text: &str) -> Result<Self, toml::de::Error> {
        let table: toml::Table = toml::from_str(text)?;
        let from_before_keeping = !table.contains_key("keep_shortcut");
        let mut settings: Settings = table.try_into()?;
        // A file from before keeping holds Maccy's ⇧⌘C for the popup, which
        // now keeps: the popup moves to ⇧⌘V, once.
        if from_before_keeping && settings.popup_shortcut == settings.keep_shortcut {
            settings.popup_shortcut = Settings::default().popup_shortcut;
        }
        settings.clamp();
        Ok(settings)
    }

    pub fn to_toml(&self) -> String {
        toml::to_string_pretty(self).expect("settings hold nothing TOML cannot write")
    }

    /// The ranges the settings window allows.
    pub fn clamp(&mut self) {
        self.history_size = self.history_size.clamp(1, 999);
        self.image_max_height = self.image_max_height.clamp(1, 200);
        self.preview_delay_ms = self.preview_delay_ms.clamp(200, 100_000);
        if self.clipboard_check_interval.is_nan() || self.clipboard_check_interval < 0.1 {
            self.clipboard_check_interval = 0.1;
        }
    }

    pub fn is_enabled(&self, kind: &str) -> bool {
        self.enabled_types.iter().any(|k| k == kind)
    }

    /// The search field is shown: always, or only while there is a query.
    pub fn search_visible(&self, query: &str) -> bool {
        self.show_search
            && match self.search_visibility {
                SearchVisibility::Always => true,
                SearchVisibility::DuringSearch => !query.is_empty(),
            }
    }

    /// Nothing can be recorded: paused, or every type switched off. The menu
    /// bar icon greys.
    pub fn recording_disabled(&self) -> bool {
        self.ignore_events || self.enabled_types.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_maccys() {
        let s = Settings::default();
        assert_eq!(s.history_size, 200);
        assert_eq!(s.image_max_height, 40);
        assert_eq!(s.preview_delay_ms, 1500);
        assert_eq!(s.window_size, (450.0, 800.0));
        assert_eq!(s.enabled_types.len(), 8);
        assert_eq!(s.ignored_types.len(), 5);
        assert_eq!(s.pin_shortcut.to_string(), "⌥P");
        assert_eq!(s.delete_shortcut.to_string(), "⌥⌫");
        assert_eq!(s.preview_shortcut.to_string(), "⌃Space");
    }

    #[test]
    fn keeping_takes_maccys_popup_shortcut() {
        let s = Settings::default();
        assert_eq!(s.popup_shortcut.to_string(), "⇧⌘V");
        assert_eq!(s.keep_shortcut.to_string(), "⇧⌘C");
        assert_eq!(s.keep_item_shortcut.to_string(), "⌘S");
        assert!(s.keep_on_double_copy);
    }

    #[test]
    fn a_file_from_before_keeping_moves_the_popup_once() {
        let old = Settings::from_toml("popup_shortcut = \"⇧⌘C\"\n").unwrap();
        assert_eq!(old.popup_shortcut.to_string(), "⇧⌘V");
        let own = Settings::from_toml("popup_shortcut = \"⌥⌘V\"\n").unwrap();
        assert_eq!(own.popup_shortcut.to_string(), "⌥⌘V");
        // Saved since: what the user chose stays, even ⇧⌘C.
        let chosen =
            Settings::from_toml("popup_shortcut = \"⇧⌘C\"\nkeep_shortcut = \"⌃⌘C\"\n").unwrap();
        assert_eq!(chosen.popup_shortcut.to_string(), "⇧⌘C");
    }

    #[test]
    fn toml_round_trips() {
        let s = Settings {
            search_mode: SearchMode::Mixed,
            pin_order: vec!["b".into(), "[".into()],
            popup_shortcut: Shortcut::new(Key::Char('v'), Mods::COMMAND | Mods::OPTION),
            ..Settings::default()
        };
        assert_eq!(Settings::from_toml(&s.to_toml()).unwrap(), s);
    }

    #[test]
    fn a_missing_key_keeps_its_default() {
        let s = Settings::from_toml("history_size = 50\n").unwrap();
        assert_eq!(s.history_size, 50);
        assert_eq!(s.popup_position, PopupPosition::Cursor);
    }

    #[test]
    fn values_out_of_range_are_brought_back() {
        let s = Settings::from_toml(
            "history_size = 5000\nimage_max_height = 0\npreview_delay_ms = 1\nclipboard_check_interval = 0.01\n",
        )
        .unwrap();
        assert_eq!(s.history_size, 999);
        assert_eq!(s.image_max_height, 1);
        assert_eq!(s.preview_delay_ms, 200);
        assert_eq!(s.clipboard_check_interval, 0.1);
    }

    #[test]
    fn the_search_field_can_hide_until_there_is_a_query() {
        let mut s = Settings::default();
        assert!(s.search_visible(""));
        s.search_visibility = SearchVisibility::DuringSearch;
        assert!(!s.search_visible(""));
        assert!(s.search_visible("a"));
        s.show_search = false;
        assert!(!s.search_visible("a"));
    }
}
