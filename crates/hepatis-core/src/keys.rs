//! Keys, modifiers and what a key press means in the popup.
//!
//! A key is named by the character it types in the current layout, not by
//! where it sits, so ⌥P is ⌥P on Dvorak too.

use std::fmt;
use std::ops::{BitAnd, BitOr, BitOrAssign, Sub};
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::settings::Settings;

/// The four modifiers that matter. Caps lock, the numeric pad flag and fn are
/// dropped before a press gets here.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Mods(u8);

impl Mods {
    pub const NONE: Mods = Mods(0);
    pub const CONTROL: Mods = Mods(1);
    pub const OPTION: Mods = Mods(2);
    pub const SHIFT: Mods = Mods(4);
    pub const COMMAND: Mods = Mods(8);

    pub const fn union(self, other: Mods) -> Mods {
        Mods(self.0 | other.0)
    }

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub const fn contains(self, other: Mods) -> bool {
        self.0 & other.0 == other.0
    }

    pub const fn intersects(self, other: Mods) -> bool {
        self.0 & other.0 != 0
    }

    pub const fn is_subset_of(self, other: Mods) -> bool {
        self.0 & !other.0 == 0
    }
}

impl BitOr for Mods {
    type Output = Mods;
    fn bitor(self, rhs: Mods) -> Mods {
        Mods(self.0 | rhs.0)
    }
}

impl BitOrAssign for Mods {
    fn bitor_assign(&mut self, rhs: Mods) {
        self.0 |= rhs.0;
    }
}

impl BitAnd for Mods {
    type Output = Mods;
    fn bitand(self, rhs: Mods) -> Mods {
        Mods(self.0 & rhs.0)
    }
}

impl Sub for Mods {
    type Output = Mods;
    fn sub(self, rhs: Mods) -> Mods {
        Mods(self.0 & !rhs.0)
    }
}

/// In the order macOS writes them: ⌃⌥⇧⌘.
impl fmt::Display for Mods {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (flag, glyph) in
            [(Mods::CONTROL, "⌃"), (Mods::OPTION, "⌥"), (Mods::SHIFT, "⇧"), (Mods::COMMAND, "⌘")]
        {
            if self.contains(flag) {
                f.write_str(glyph)?;
            }
        }
        Ok(())
    }
}

impl fmt::Debug for Mods {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Mods({self})")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    /// The character the key types with no modifier, lower case.
    Char(char),
    /// ⌫
    Delete,
    /// ⌦
    ForwardDelete,
    Home,
    End,
    Return,
    KeypadEnter,
    Escape,
    Space,
    Tab,
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
}

impl Key {
    pub fn char(c: char) -> Key {
        Key::Char(c.to_lowercase().next().unwrap_or(c))
    }

    fn name(self) -> String {
        match self {
            Key::Char(c) => c.to_uppercase().collect(),
            Key::Delete => "⌫".into(),
            Key::ForwardDelete => "⌦".into(),
            Key::Home => "↖".into(),
            Key::End => "↘".into(),
            Key::Return => "↩".into(),
            Key::KeypadEnter => "⌅".into(),
            Key::Escape => "⎋".into(),
            Key::Space => crate::l10n::t("Space").into(),
            Key::Tab => "⇥".into(),
            Key::Up => "↑".into(),
            Key::Down => "↓".into(),
            Key::Left => "←".into(),
            Key::Right => "→".into(),
            Key::PageUp => "⇞".into(),
            Key::PageDown => "⇟".into(),
        }
    }

    fn from_name(name: &str) -> Option<Key> {
        Some(match name {
            "⌫" => Key::Delete,
            "↩" => Key::Return,
            "⌅" => Key::KeypadEnter,
            "⎋" => Key::Escape,
            "Space" => Key::Space,
            "⇥" => Key::Tab,
            "↑" => Key::Up,
            "↓" => Key::Down,
            "←" => Key::Left,
            "→" => Key::Right,
            "⇞" => Key::PageUp,
            "⇟" => Key::PageDown,
            _ => {
                let mut chars = name.chars();
                let c = chars.next()?;
                if chars.next().is_some() {
                    return None;
                }
                Key::char(c)
            }
        })
    }
}

/// A key with modifiers, written as macOS writes it: `⇧⌘C`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Shortcut {
    pub key: Key,
    pub mods: Mods,
}

impl Shortcut {
    pub const fn new(key: Key, mods: Mods) -> Self {
        Self { key, mods }
    }

    pub fn matches(&self, key: Key, mods: Mods) -> bool {
        self.key == key && self.mods == mods
    }
}

impl fmt::Display for Shortcut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", self.mods, self.key.name())
    }
}

impl FromStr for Shortcut {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let mut mods = Mods::NONE;
        let mut rest = text;
        loop {
            let flag = match rest.chars().next() {
                Some('⌃') => Mods::CONTROL,
                Some('⌥') => Mods::OPTION,
                Some('⇧') => Mods::SHIFT,
                Some('⌘') => Mods::COMMAND,
                _ => break,
            };
            // A modifier glyph at the very end is the key itself: there is none.
            mods |= flag;
            rest = &rest[rest.chars().next().map_or(0, char::len_utf8)..];
        }
        let key = Key::from_name(rest).ok_or_else(|| format!("not a shortcut: {text:?}"))?;
        Ok(Shortcut { key, mods })
    }
}

impl Serialize for Shortcut {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Shortcut {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

/// What choosing an item does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemAction {
    Copy,
    Paste,
    PasteWithoutFormatting,
}

impl ItemAction {
    /// What the modifiers held while choosing mean. "Paste automatically"
    /// swaps ⌘ and ⌥; "paste without formatting" swaps the plain and the
    /// ⇧ variants. Any other combination chooses nothing.
    pub fn from_mods(mods: Mods, settings: &Settings) -> Option<ItemAction> {
        let paste = settings.paste_by_default;
        let plain = settings.remove_formatting_by_default;
        let opt_shift = Mods::OPTION | Mods::SHIFT;
        let cmd_shift = Mods::COMMAND | Mods::SHIFT;
        Some(if mods == Mods::COMMAND {
            match (paste, plain) {
                (false, _) => ItemAction::Copy,
                (true, false) => ItemAction::Paste,
                (true, true) => ItemAction::PasteWithoutFormatting,
            }
        } else if mods == Mods::OPTION {
            match (paste, plain) {
                (false, false) => ItemAction::Paste,
                (false, true) => ItemAction::PasteWithoutFormatting,
                (true, _) => ItemAction::Copy,
            }
        } else if (mods == opt_shift && !paste) || (mods == cmd_shift && paste) {
            if plain { ItemAction::Paste } else { ItemAction::PasteWithoutFormatting }
        } else {
            return None;
        })
    }
}

/// The three ways a row's shortcut key can be pressed, as shown at its right.
pub fn row_shortcuts(key: Key, settings: &Settings) -> [Shortcut; 3] {
    let third = if settings.paste_by_default { Mods::COMMAND } else { Mods::OPTION };
    [
        Shortcut::new(key, Mods::COMMAND),
        Shortcut::new(key, Mods::OPTION),
        Shortcut::new(key, third | Mods::SHIFT),
    ]
}

/// Which of a row's shortcuts is drawn while `pressed` is held: the ⌘ one at
/// rest, the one that matches otherwise, and the ⌘ one again when none does.
pub fn visible_shortcut(all: &[Shortcut], pressed: Mods) -> Option<Shortcut> {
    if let [only] = all {
        return Some(*only);
    }
    all.iter()
        .copied()
        .find(|s| s.mods == pressed)
        .or_else(|| all.iter().copied().find(|s| s.mods == Mods::COMMAND))
}

/// What a key press in the popup asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chord {
    ClearHistory,
    ClearHistoryAll,
    ClearSearch,
    DeleteCurrentItem,
    DeleteOneCharFromSearch,
    DeleteLastWordFromSearch,
    MoveToNext,
    MoveToLast,
    MoveToPrevious,
    MoveToFirst,
    OpenPreferences,
    PinOrUnpin,
    SelectCurrentItem,
    Close,
    TogglePreview,
    /// Keep the highlighted item (HEP-KEEP-003; not in Maccy).
    Keep,
    /// A modified key that means nothing to the list: a row's shortcut, or
    /// an editing key of the search field.
    Ignored,
    /// Anything else: text for the search field, or a row's shortcut.
    Unknown,
}

impl Chord {
    /// `first_highlighted`: ⌃K moves up, except on the first row, where it is
    /// left to the search field.
    pub fn from_press(key: Key, mods: Mods, settings: &Settings, first_highlighted: bool) -> Chord {
        const CTRL: Mods = Mods::CONTROL;
        let cmd_opt = Mods::COMMAND | Mods::OPTION;
        let jump = mods.contains(Mods::COMMAND) || mods.contains(Mods::OPTION);
        let c = |ch| key == Key::Char(ch);

        if key == Key::Delete && mods == cmd_opt {
            Chord::ClearHistory
        } else if key == Key::Delete && mods == cmd_opt | Mods::SHIFT {
            Chord::ClearHistoryAll
        } else if c('u') && mods == CTRL {
            Chord::ClearSearch
        } else if settings.delete_shortcut.matches(key, mods) {
            Chord::DeleteCurrentItem
        } else if c('h') && mods == CTRL {
            Chord::DeleteOneCharFromSearch
        } else if c('w') && mods == CTRL {
            Chord::DeleteLastWordFromSearch
        } else if (key == Key::Down && (mods == Mods::SHIFT || mods.is_empty()))
            || (c('n') && (mods == CTRL || mods == CTRL | Mods::SHIFT))
            || (c('j') && mods == CTRL)
        {
            Chord::MoveToNext
        } else if (key == Key::Down && jump)
            || (c('n') && mods.contains(CTRL | Mods::OPTION) && !mods.contains(Mods::COMMAND))
            || (key == Key::PageDown && mods.is_empty())
        {
            Chord::MoveToLast
        } else if (key == Key::Up && (mods == Mods::SHIFT || mods.is_empty()))
            || (c('p') && (mods == CTRL || mods == CTRL | Mods::SHIFT))
            || (c('k') && mods == CTRL && !first_highlighted)
        {
            Chord::MoveToPrevious
        } else if (key == Key::Up && jump)
            || (c('p') && mods.contains(CTRL | Mods::OPTION) && !mods.contains(Mods::COMMAND))
            || (key == Key::PageUp && mods.is_empty())
        {
            Chord::MoveToFirst
        } else if settings.pin_shortcut.matches(key, mods) {
            Chord::PinOrUnpin
        } else if c(',') && mods == Mods::COMMAND {
            Chord::OpenPreferences
        } else if key == Key::Return || key == Key::KeypadEnter {
            Chord::SelectCurrentItem
        } else if key == Key::Escape {
            Chord::Close
        } else if settings.preview_shortcut.matches(key, mods) {
            Chord::TogglePreview
        } else if settings.keep_item_shortcut.matches(key, mods) {
            Chord::Keep
        } else if mods.intersects(Mods::COMMAND | Mods::CONTROL | Mods::OPTION) {
            Chord::Ignored
        } else {
            Chord::Unknown
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chord(key: Key, mods: Mods) -> Chord {
        Chord::from_press(key, mods, &Settings::default(), false)
    }

    #[test]
    fn shortcuts_read_as_macos_writes_them() {
        let s = Shortcut::new(Key::Char('c'), Mods::COMMAND | Mods::SHIFT);
        assert_eq!(s.to_string(), "⇧⌘C");
        assert_eq!("⇧⌘C".parse::<Shortcut>().unwrap(), s);
        assert_eq!("⌥⌫".parse::<Shortcut>().unwrap(), Shortcut::new(Key::Delete, Mods::OPTION));
        assert_eq!("⌃Space".parse::<Shortcut>().unwrap(), Shortcut::new(Key::Space, Mods::CONTROL));
        assert_eq!("[".parse::<Shortcut>().unwrap(), Shortcut::new(Key::Char('['), Mods::NONE));
        assert!("⌘".parse::<Shortcut>().is_err());
        assert!("⌘Foo".parse::<Shortcut>().is_err());
    }

    #[test]
    fn choosing_with_the_default_settings() {
        let s = Settings::default();
        assert_eq!(ItemAction::from_mods(Mods::COMMAND, &s), Some(ItemAction::Copy));
        assert_eq!(ItemAction::from_mods(Mods::OPTION, &s), Some(ItemAction::Paste));
        assert_eq!(
            ItemAction::from_mods(Mods::OPTION | Mods::SHIFT, &s),
            Some(ItemAction::PasteWithoutFormatting)
        );
        assert_eq!(ItemAction::from_mods(Mods::COMMAND | Mods::SHIFT, &s), None);
        assert_eq!(ItemAction::from_mods(Mods::CONTROL, &s), None);
    }

    #[test]
    fn paste_automatically_swaps_command_and_option() {
        let s = Settings { paste_by_default: true, ..Settings::default() };
        assert_eq!(ItemAction::from_mods(Mods::COMMAND, &s), Some(ItemAction::Paste));
        assert_eq!(ItemAction::from_mods(Mods::OPTION, &s), Some(ItemAction::Copy));
        assert_eq!(
            ItemAction::from_mods(Mods::COMMAND | Mods::SHIFT, &s),
            Some(ItemAction::PasteWithoutFormatting)
        );
        assert_eq!(ItemAction::from_mods(Mods::OPTION | Mods::SHIFT, &s), None);
    }

    #[test]
    fn without_formatting_by_default_swaps_the_shift_variants() {
        let s = Settings { remove_formatting_by_default: true, ..Settings::default() };
        assert_eq!(
            ItemAction::from_mods(Mods::OPTION, &s),
            Some(ItemAction::PasteWithoutFormatting)
        );
        assert_eq!(ItemAction::from_mods(Mods::OPTION | Mods::SHIFT, &s), Some(ItemAction::Paste));
        let both = Settings { paste_by_default: true, ..s };
        assert_eq!(
            ItemAction::from_mods(Mods::COMMAND, &both),
            Some(ItemAction::PasteWithoutFormatting)
        );
        assert_eq!(
            ItemAction::from_mods(Mods::COMMAND | Mods::SHIFT, &both),
            Some(ItemAction::Paste)
        );
        assert_eq!(ItemAction::from_mods(Mods::OPTION, &both), Some(ItemAction::Copy));
    }

    #[test]
    fn a_row_shows_the_shortcut_for_the_modifiers_held() {
        let all = row_shortcuts(Key::Char('1'), &Settings::default());
        assert_eq!(visible_shortcut(&all, Mods::NONE).unwrap().to_string(), "⌘1");
        assert_eq!(visible_shortcut(&all, Mods::OPTION).unwrap().to_string(), "⌥1");
        assert_eq!(visible_shortcut(&all, Mods::OPTION | Mods::SHIFT).unwrap().to_string(), "⌥⇧1");
        assert_eq!(visible_shortcut(&all, Mods::CONTROL).unwrap().to_string(), "⌘1");
    }

    #[test]
    fn moving() {
        assert_eq!(chord(Key::Down, Mods::NONE), Chord::MoveToNext);
        assert_eq!(chord(Key::Char('n'), Mods::CONTROL), Chord::MoveToNext);
        assert_eq!(chord(Key::Char('j'), Mods::CONTROL), Chord::MoveToNext);
        assert_eq!(chord(Key::Up, Mods::NONE), Chord::MoveToPrevious);
        assert_eq!(chord(Key::Char('p'), Mods::CONTROL), Chord::MoveToPrevious);
        assert_eq!(chord(Key::Down, Mods::COMMAND), Chord::MoveToLast);
        assert_eq!(chord(Key::Down, Mods::OPTION), Chord::MoveToLast);
        assert_eq!(chord(Key::PageDown, Mods::NONE), Chord::MoveToLast);
        assert_eq!(chord(Key::Char('n'), Mods::CONTROL | Mods::OPTION), Chord::MoveToLast);
        assert_eq!(chord(Key::Up, Mods::COMMAND), Chord::MoveToFirst);
        assert_eq!(chord(Key::PageUp, Mods::NONE), Chord::MoveToFirst);
        assert_eq!(chord(Key::Char('p'), Mods::CONTROL | Mods::OPTION), Chord::MoveToFirst);
    }

    #[test]
    fn control_k_moves_up_except_on_the_first_row() {
        let s = Settings::default();
        assert_eq!(
            Chord::from_press(Key::Char('k'), Mods::CONTROL, &s, false),
            Chord::MoveToPrevious
        );
        assert_eq!(Chord::from_press(Key::Char('k'), Mods::CONTROL, &s, true), Chord::Ignored);
    }

    #[test]
    fn editing_the_search_and_the_history() {
        assert_eq!(chord(Key::Char('u'), Mods::CONTROL), Chord::ClearSearch);
        assert_eq!(chord(Key::Char('h'), Mods::CONTROL), Chord::DeleteOneCharFromSearch);
        assert_eq!(chord(Key::Char('w'), Mods::CONTROL), Chord::DeleteLastWordFromSearch);
        assert_eq!(chord(Key::Delete, Mods::OPTION), Chord::DeleteCurrentItem);
        assert_eq!(chord(Key::Delete, Mods::COMMAND | Mods::OPTION), Chord::ClearHistory);
        assert_eq!(
            chord(Key::Delete, Mods::COMMAND | Mods::OPTION | Mods::SHIFT),
            Chord::ClearHistoryAll
        );
        assert_eq!(chord(Key::Char('p'), Mods::OPTION), Chord::PinOrUnpin);
        assert_eq!(chord(Key::Space, Mods::CONTROL), Chord::TogglePreview);
        assert_eq!(chord(Key::Char(','), Mods::COMMAND), Chord::OpenPreferences);
    }

    #[test]
    fn return_and_escape_work_with_any_modifier() {
        assert_eq!(chord(Key::Return, Mods::NONE), Chord::SelectCurrentItem);
        assert_eq!(chord(Key::Return, Mods::OPTION | Mods::SHIFT), Chord::SelectCurrentItem);
        assert_eq!(chord(Key::KeypadEnter, Mods::NONE), Chord::SelectCurrentItem);
        assert_eq!(chord(Key::Escape, Mods::COMMAND), Chord::Close);
    }

    #[test]
    fn plain_keys_are_text_and_other_modified_keys_are_swallowed() {
        assert_eq!(chord(Key::Char('a'), Mods::NONE), Chord::Unknown);
        assert_eq!(chord(Key::Char('a'), Mods::SHIFT), Chord::Unknown);
        assert_eq!(chord(Key::Char('1'), Mods::COMMAND), Chord::Ignored);
    }

    #[test]
    fn a_changed_shortcut_takes_over() {
        let s = Settings {
            delete_shortcut: Shortcut::new(Key::Char('d'), Mods::CONTROL),
            ..Settings::default()
        };
        assert_eq!(
            Chord::from_press(Key::Char('d'), Mods::CONTROL, &s, false),
            Chord::DeleteCurrentItem
        );
        assert_eq!(Chord::from_press(Key::Delete, Mods::OPTION, &s, false), Chord::Ignored);
    }
}
