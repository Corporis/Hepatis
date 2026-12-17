//! A line of text being edited: the search field's and the settings'
//! fields. The caret and the other end of the selection are byte offsets
//! on character boundaries; the keys move them as an NSTextField's do.

use std::ops::Range;

use crate::keys::{Key, Mods};

/// How far a key moves or deletes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Char,
    /// ⌥: to the edge of a word.
    Word,
    /// ⌘: to the start or end of the line.
    Line,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LineEdit {
    text: String,
    caret: usize,
    anchor: usize,
}

/// What a key did to the field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edited {
    /// Not a key of the field.
    No,
    /// The caret or the selection moved; the text is the same.
    Moved,
    /// The text changed.
    Changed,
    /// ⌘C or ⌘X: this goes to the pasteboard (after the change, for ⌘X).
    Copy(String),
    /// ⌘V: the caller reads the pasteboard and inserts its first line.
    Paste,
}

impl LineEdit {
    pub fn new(text: &str) -> Self {
        let mut edit = Self::default();
        edit.set_text(text);
        edit
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// Where the caret is.
    pub fn caret(&self) -> usize {
        self.caret
    }

    /// The selected bytes, in order; empty at the caret when none are.
    pub fn selection(&self) -> Range<usize> {
        self.caret.min(self.anchor)..self.caret.max(self.anchor)
    }

    /// Whether the selection runs backwards (the caret at its start).
    pub fn reversed(&self) -> bool {
        self.caret < self.anchor
    }

    pub fn selected(&self) -> &str {
        &self.text[self.selection()]
    }

    /// Replaces the whole text, the caret at its end.
    pub fn set_text(&mut self, text: &str) {
        self.text = one_line(text);
        self.caret = self.text.len();
        self.anchor = self.caret;
    }

    /// Selects `range` (clamped to the text and to character boundaries).
    pub fn select(&mut self, range: Range<usize>, reversed: bool) {
        let start = self.floor(range.start);
        let end = self.floor(range.end).max(start);
        (self.anchor, self.caret) = if reversed { (end, start) } else { (start, end) };
    }

    /// Puts the caret at `at`; with `extend`, the selection's other end
    /// stays where it was.
    pub fn place(&mut self, at: usize, extend: bool) {
        self.caret = self.floor(at);
        if !extend {
            self.anchor = self.caret;
        }
    }

    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.caret = self.text.len();
    }

    /// Types `text` over the selection. Line breaks become spaces; other
    /// control characters are dropped.
    pub fn insert(&mut self, text: &str) {
        let text = one_line(text);
        let range = self.selection();
        self.text.replace_range(range.clone(), &text);
        self.caret = range.start + text.len();
        self.anchor = self.caret;
    }

    pub fn move_left(&mut self, unit: Unit, extend: bool) {
        let range = self.selection();
        // A selection collapses to its edge first, as AppKit does.
        if !extend && !range.is_empty() && unit == Unit::Char {
            return self.place(range.start, false);
        }
        let to = self.left_of(self.caret, unit);
        self.place(to, extend);
    }

    pub fn move_right(&mut self, unit: Unit, extend: bool) {
        let range = self.selection();
        if !extend && !range.is_empty() && unit == Unit::Char {
            return self.place(range.end, false);
        }
        let to = self.right_of(self.caret, unit);
        self.place(to, extend);
    }

    /// ⌫: the selection, or back to the edge `unit` names.
    pub fn delete_backward(&mut self, unit: Unit) {
        if self.selection().is_empty() {
            self.anchor = self.left_of(self.caret, unit);
        }
        self.insert("");
    }

    /// ⌦: the selection, or forward to the edge `unit` names.
    pub fn delete_forward(&mut self, unit: Unit) {
        if self.selection().is_empty() {
            self.anchor = self.right_of(self.caret, unit);
        }
        self.insert("");
    }

    /// Carries out an editing key: arrows, ⌫ and ⌦, Home and End, ⌘A,
    /// ⌘C, ⌘X, ⌘V.
    pub fn key(&mut self, key: Key, mods: Mods) -> Edited {
        let unit = if mods.contains(Mods::COMMAND) {
            Unit::Line
        } else if mods.contains(Mods::OPTION) {
            Unit::Word
        } else {
            Unit::Char
        };
        let extend = mods.contains(Mods::SHIFT);
        let before = (self.text.clone(),);
        match (key, mods - Mods::SHIFT) {
            (Key::Left, m) if m.is_empty() || m == Mods::OPTION || m == Mods::COMMAND => {
                self.move_left(unit, extend)
            }
            (Key::Right, m) if m.is_empty() || m == Mods::OPTION || m == Mods::COMMAND => {
                self.move_right(unit, extend)
            }
            (Key::Home, m) if m.is_empty() => self.place(0, extend),
            (Key::End, m) if m.is_empty() => self.place(self.text.len(), extend),
            (Key::Delete, m)
                if !extend && (m.is_empty() || m == Mods::OPTION || m == Mods::COMMAND) =>
            {
                self.delete_backward(unit)
            }
            (Key::ForwardDelete, m) if !extend && (m.is_empty() || m == Mods::OPTION) => {
                self.delete_forward(unit)
            }
            (Key::Char('a'), m) if m == Mods::COMMAND && !extend => self.select_all(),
            (Key::Char('c'), m) if m == Mods::COMMAND && !extend => {
                return if self.selected().is_empty() {
                    Edited::Moved
                } else {
                    Edited::Copy(self.selected().to_string())
                };
            }
            (Key::Char('x'), m) if m == Mods::COMMAND && !extend => {
                let cut = self.selected().to_string();
                if cut.is_empty() {
                    return Edited::Moved;
                }
                self.insert("");
                return Edited::Copy(cut);
            }
            (Key::Char('v'), m) if m == Mods::COMMAND && !extend => return Edited::Paste,
            _ => return Edited::No,
        }
        // A key of the field with nothing to do, as ⌫ at the start, is
        // still the field's.
        if self.text != before.0 { Edited::Changed } else { Edited::Moved }
    }

    fn floor(&self, mut at: usize) -> usize {
        at = at.min(self.text.len());
        while !self.text.is_char_boundary(at) {
            at -= 1;
        }
        at
    }

    fn left_of(&self, at: usize, unit: Unit) -> usize {
        let before = &self.text[..at];
        match unit {
            Unit::Char => before.char_indices().next_back().map_or(0, |(i, _)| i),
            Unit::Line => 0,
            Unit::Word => {
                // Past the gap before the caret, then to the word's start.
                let chars: Vec<(usize, char)> = before.char_indices().collect();
                let mut i = chars.len();
                while i > 0 && !is_word(chars[i - 1].1) {
                    i -= 1;
                }
                while i > 0 && is_word(chars[i - 1].1) {
                    i -= 1;
                }
                chars.get(i).map_or(0, |(at, _)| *at)
            }
        }
    }

    fn right_of(&self, at: usize, unit: Unit) -> usize {
        let after = &self.text[at..];
        match unit {
            Unit::Char => after.chars().next().map_or(at, |c| at + c.len_utf8()),
            Unit::Line => self.text.len(),
            Unit::Word => {
                let mut chars = after.char_indices().peekable();
                while chars.next_if(|(_, c)| !is_word(*c)).is_some() {}
                while chars.next_if(|(_, c)| is_word(*c)).is_some() {}
                chars.peek().map_or(self.text.len(), |(i, _)| at + i)
            }
        }
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn one_line(text: &str) -> String {
    text.chars()
        .map(|c| if c == '\n' || c == '\r' || c == '\t' { ' ' } else { c })
        .filter(|c| !c.is_control())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPT: Mods = Mods::OPTION;
    const CMD: Mods = Mods::COMMAND;
    const SHIFT: Mods = Mods::SHIFT;

    /// `|` marks the caret; `[` and `]` a selection with the caret at `]`.
    fn show(edit: &LineEdit) -> String {
        let mut text = edit.text().to_string();
        let range = edit.selection();
        if range.is_empty() {
            text.insert(range.start, '|');
        } else {
            text.insert(range.end, ']');
            text.insert(range.start, '[');
        }
        text
    }

    fn at(text: &str, caret: usize) -> LineEdit {
        let mut edit = LineEdit::new(text);
        edit.place(caret, false);
        edit
    }

    #[test]
    fn typing_goes_in_at_the_caret_and_over_a_selection() {
        let mut edit = at("helo", 3);
        edit.insert("l");
        assert_eq!(show(&edit), "hell|o");
        edit.select(0..4, false);
        edit.insert("y");
        assert_eq!(show(&edit), "y|o");
        edit.insert("a\nb\tc");
        assert_eq!(show(&edit), "ya b c|o");
    }

    #[test]
    fn arrows_move_by_character_word_and_line() {
        let mut edit = at("one two three", 13);
        edit.key(Key::Left, OPT);
        assert_eq!(show(&edit), "one two |three");
        edit.key(Key::Left, OPT);
        assert_eq!(show(&edit), "one |two three");
        edit.key(Key::Right, OPT);
        assert_eq!(show(&edit), "one two| three");
        edit.key(Key::Left, Mods::NONE);
        assert_eq!(show(&edit), "one tw|o three");
        edit.key(Key::Left, CMD);
        assert_eq!(show(&edit), "|one two three");
        edit.key(Key::Right, CMD);
        assert_eq!(show(&edit), "one two three|");
    }

    #[test]
    fn shift_extends_and_an_arrow_collapses_to_the_edge() {
        let mut edit = at("one two", 3);
        edit.key(Key::Right, OPT | SHIFT);
        assert_eq!(show(&edit), "one[ two]");
        edit.key(Key::Left, Mods::NONE);
        assert_eq!(show(&edit), "one| two");
        edit.key(Key::Left, CMD | SHIFT);
        assert_eq!(show(&edit), "[one] two");
        assert!(edit.reversed());
        edit.key(Key::Right, Mods::NONE);
        assert_eq!(show(&edit), "one| two");
    }

    #[test]
    fn deleting_by_character_word_and_line() {
        let mut edit = at("one two three", 13);
        assert_eq!(edit.key(Key::Delete, Mods::NONE), Edited::Changed);
        assert_eq!(show(&edit), "one two thre|");
        edit.key(Key::Delete, OPT);
        assert_eq!(show(&edit), "one two |");
        edit.place(0, false);
        edit.key(Key::ForwardDelete, OPT);
        assert_eq!(show(&edit), "| two ");
        edit.key(Key::End, Mods::NONE);
        edit.key(Key::Delete, CMD);
        assert_eq!(show(&edit), "|");
        assert_eq!(edit.key(Key::Delete, Mods::NONE), Edited::Moved);
    }

    #[test]
    fn select_all_copy_cut_and_paste() {
        let mut edit = at("abc", 1);
        assert_eq!(edit.key(Key::Char('c'), CMD), Edited::Moved);
        edit.key(Key::Char('a'), CMD);
        assert_eq!(edit.key(Key::Char('c'), CMD), Edited::Copy("abc".into()));
        assert_eq!(edit.key(Key::Char('x'), CMD), Edited::Copy("abc".into()));
        assert_eq!(show(&edit), "|");
        assert_eq!(edit.key(Key::Char('v'), CMD), Edited::Paste);
        assert_eq!(edit.key(Key::Char('v'), OPT), Edited::No);
        assert_eq!(edit.key(Key::Up, Mods::NONE), Edited::No);
    }

    #[test]
    fn several_bytes_to_a_character() {
        let mut edit = LineEdit::new("日本語");
        edit.key(Key::Left, Mods::NONE);
        assert_eq!(show(&edit), "日本|語");
        edit.key(Key::Delete, Mods::NONE);
        assert_eq!(show(&edit), "日|語");
        edit.select(1..100, false);
        assert_eq!(edit.selection(), 0..6);
    }
}
