//! What the popup does. The app feeds events in — a key, the pointer, a
//! copy seen on the pasteboard — and carries out the effects that come back.

use crate::footer::{self, Entry};
use crate::history::{Added, History, Row};
use crate::item::Reading;
use crate::keep::{DoubleCopy, Intent};
use crate::keys::{Chord, ItemAction, Key, Mods};
use crate::pasteboard as pb;
use crate::settings::{PopupPosition, Settings};
use crate::store::Result;

/// What is highlighted: a history row or a footer entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    Item(i64),
    Footer(Entry),
}

/// What the platform is asked to do, in order.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// Show the popup.
    Open(PopupPosition),
    /// Hide it and give the keyboard back to the app that had it.
    Close,
    /// Put an item on the pasteboard.
    Write {
        id: i64,
        remove_formatting: bool,
    },
    /// Put plain text on the pasteboard.
    WriteText(String),
    /// Press ⌘V in the app in front.
    Paste,
    /// Empty the system pasteboard.
    ClearPasteboard,
    /// Ask before clearing; answer with [`App::confirmed`].
    Confirm(Entry),
    OpenPreferences,
    OpenAbout,
    Quit,
    /// Bring a row into view.
    ScrollTo(i64),
    /// The settings changed and want saving.
    SaveSettings,
    /// The popup shortcut changed; the system-wide one must follow.
    HotkeyChanged,
    /// An item was kept: show "Kept" with its title, let ⌘Z call
    /// [`App::undo_keep`], and call [`App::keep_due`] with this token after
    /// [`crate::keep::UNDO_MS`].
    Kept {
        id: i64,
        token: u64,
    },
    /// The keep was taken back: hide the note, give ⌘Z back.
    KeepUndone,
    /// The keep stands: mark the item kept and hand it to the hooks.
    RunHooks {
        id: i64,
        intent: Intent,
    },
    /// Wait for the app in front to put its copy on the pasteboard, read it,
    /// then call [`App::keep_copy`] with `since`. `press`: press ⌘C first.
    CopyThenKeep {
        since: i64,
        press: bool,
    },
    /// Call [`App::preview_due`] with this token after the delay: the
    /// preview opens by itself unless something changed meanwhile.
    PreviewAfter {
        token: u64,
        delay_ms: u32,
    },
    /// Show the item editor for this item; answer with [`App::edited`].
    Edit(i64),
    /// The store failed.
    Failed(String),
}

/// What the item editor shows, as Maccy's: the title (not for an image),
/// the key (for a pinned item) and the content, editable as plain text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Editor {
    pub id: i64,
    pub title: String,
    pub title_editable: bool,
    /// The item's key and the keys it may move to, when it is pinned.
    pub pin: Option<(String, Vec<String>)>,
    pub content: EditorContent,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditorContent {
    /// Text; `rich` warns that formatting goes; `too_long` cannot be edited.
    Text { text: String, rich: bool, too_long: bool },
    /// An image or files.
    NotText,
}

/// A keep that ⌘Z can still take back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PendingKeep {
    token: u64,
    id: i64,
    intent: Intent,
}

/// How the popup shortcut is being used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hotkey {
    /// The shortcut opens and closes.
    Toggle,
    /// Just opened by the shortcut, its modifiers still held.
    Opening,
    /// The key was pressed again with the modifiers held: each press moves
    /// down a row, and letting go chooses.
    Cycle,
}

pub struct App {
    pub settings: Settings,
    pub history: History,
    selection: Option<Target>,
    is_open: bool,
    hotkey: Hotkey,
    mods: Mods,
    keyboard_navigating: bool,
    /// What the pointer rested on while the keyboard was in charge.
    hovered: Option<Target>,
    preview_open: bool,
    /// Closed by hand: it does not open by itself again until the highlight
    /// moves to another item.
    preview_suppressed: bool,
    /// Bumped whenever a pending automatic opening is called off.
    preview_token: u64,
    /// The highlighted item as of the last event, to see it change.
    last_lead: Option<i64>,
    pick: Box<dyn FnMut(usize) -> usize>,
    pending_keep: Option<PendingKeep>,
    keep_token: u64,
    double_copy: DoubleCopy,
}

impl App {
    /// `pick` chooses one of `n` free keys for a new pin.
    pub fn new(history: History, settings: Settings, pick: Box<dyn FnMut(usize) -> usize>) -> Self {
        Self {
            settings,
            history,
            selection: None,
            is_open: false,
            hotkey: Hotkey::Toggle,
            mods: Mods::NONE,
            keyboard_navigating: true,
            hovered: None,
            preview_open: false,
            preview_suppressed: false,
            preview_token: 0,
            last_lead: None,
            pick,
            pending_keep: None,
            keep_token: 0,
            double_copy: DoubleCopy::default(),
        }
    }

    pub fn is_open(&self) -> bool {
        self.is_open
    }

    pub fn selection(&self) -> Option<Target> {
        self.selection
    }

    pub fn mods(&self) -> Mods {
        self.mods
    }

    pub fn preview_open(&self) -> bool {
        self.preview_open
    }

    /// The item the preview shows.
    pub fn selected_item(&self) -> Option<i64> {
        match self.selection {
            Some(Target::Item(id)) => Some(id),
            _ => None,
        }
    }

    pub fn rows(&self) -> Vec<Row<'_>> {
        self.history.rows(self.settings.pin_to)
    }

    pub fn footer(&self) -> Vec<Entry> {
        footer::visible(&self.settings, self.mods)
    }

    pub fn search_visible(&self) -> bool {
        self.settings.search_visible(self.history.query())
    }

    fn row_ids(&self) -> Vec<i64> {
        self.rows().iter().map(|row| row.item.id).collect()
    }

    // The popup shortcut.

    /// The global shortcut was pressed while the popup was closed, or while
    /// it was open without the shortcut's own key handling in the way.
    pub fn hotkey_pressed(&mut self) -> Vec<Effect> {
        if self.is_open {
            return vec![Effect::Close];
        }
        self.hotkey = Hotkey::Opening;
        vec![Effect::Open(self.settings.popup_position)]
    }

    /// A click on the menu bar icon. ⌥ pauses recording; ⌥⇧ pauses for the
    /// next copy only.
    pub fn status_item_clicked(&mut self, mods: Mods) -> Vec<Effect> {
        if mods.contains(Mods::OPTION) {
            self.settings.ignore_events = !self.settings.ignore_events;
            if mods.contains(Mods::SHIFT) {
                self.settings.ignore_only_next_event = self.settings.ignore_events;
            }
            return vec![Effect::SaveSettings];
        }
        if self.is_open {
            vec![Effect::Close]
        } else {
            vec![Effect::Open(PopupPosition::StatusItem)]
        }
    }

    /// The popup got the keyboard.
    pub fn opened(&mut self) -> Vec<Effect> {
        self.is_open = true;
        self.keyboard_navigating = true;
        self.hovered = None;
        self.preview_suppressed = false;
        self.last_lead = None;
        let first = self.history.first_unpinned().or(self.history.first_pinned()).map(|i| i.id);
        let effects = self.select(first.map(Target::Item));
        self.settled(effects)
    }

    /// The popup lost the keyboard or was closed.
    pub fn closed(&mut self) {
        self.is_open = false;
        self.hotkey = Hotkey::Toggle;
        self.mods = Mods::NONE;
        self.keyboard_navigating = true;
        self.hovered = None;
        self.preview_open = false;
        self.preview_token += 1;
        self.last_lead = None;
        self.swap_clear_entry();
    }

    // The preview.

    /// After every event: when the highlight moved to another item, the
    /// preview may open by itself once the delay has passed.
    fn settled(&mut self, mut effects: Vec<Effect>) -> Vec<Effect> {
        let lead = self.selected_item();
        if lead == self.last_lead {
            return effects;
        }
        self.last_lead = lead;
        self.preview_token += 1;
        if lead.is_some() {
            self.preview_suppressed = false;
            if self.settings.open_preview_automatically && !self.preview_open && self.is_open {
                effects.push(Effect::PreviewAfter {
                    token: self.preview_token,
                    delay_ms: self.settings.preview_delay_ms,
                });
            }
        }
        effects
    }

    /// The delay of an [`Effect::PreviewAfter`] has passed. Returns whether
    /// the preview opened.
    pub fn preview_due(&mut self, token: u64) -> bool {
        let opens = token == self.preview_token
            && self.is_open
            && !self.preview_open
            && !self.preview_suppressed
            && self.settings.open_preview_automatically
            && self.selected_item().is_some();
        self.preview_open |= opens;
        opens
    }

    /// The preview key. It does not open with nothing to show; closed by
    /// hand, it stays closed for this item.
    fn toggle_preview(&mut self) -> Vec<Effect> {
        if !self.preview_open && self.selected_item().is_none() {
            return Vec::new();
        }
        self.preview_suppressed = self.preview_open;
        self.preview_open = !self.preview_open;
        self.preview_token += 1;
        Vec::new()
    }

    // Keys.

    /// The modifiers held changed.
    pub fn mods_changed(&mut self, mods: Mods) -> Vec<Effect> {
        let effects = self.mods_changed_inner(mods);
        self.settled(effects)
    }

    fn mods_changed_inner(&mut self, mods: Mods) -> Vec<Effect> {
        self.mods = mods;
        self.swap_clear_entry();
        if mods.is_empty() {
            match self.hotkey {
                Hotkey::Cycle => return self.choose(mods),
                Hotkey::Opening => self.hotkey = Hotkey::Toggle,
                Hotkey::Toggle => {}
            }
        }
        Vec::new()
    }

    /// "Clear" and "Clear all" share a row; the highlight follows the swap.
    fn swap_clear_entry(&mut self) {
        let shown =
            if footer::clear_all_pressed(self.mods) { Entry::ClearAll } else { Entry::Clear };
        if matches!(self.selection, Some(Target::Footer(Entry::Clear | Entry::ClearAll))) {
            self.selection = Some(Target::Footer(shown));
        }
    }

    /// A key went down in the popup. `None`: the key is not for the popup and
    /// goes on to the search field.
    pub fn key_down(&mut self, key: Key, mods: Mods) -> Option<Vec<Effect>> {
        let effects = self.key_down_inner(key, mods)?;
        Some(self.settled(effects))
    }

    fn key_down_inner(&mut self, key: Key, mods: Mods) -> Option<Vec<Effect>> {
        self.mods = mods;
        if key == self.settings.popup_shortcut.key {
            if let Some(id) = self.pressed_shortcut_item(key, mods) {
                return Some(self.choose_row(id, mods));
            }
            if self.hotkey == Hotkey::Opening {
                self.hotkey = Hotkey::Cycle;
            }
            if self.hotkey == Hotkey::Cycle {
                return Some(self.highlight_next(true));
            }
            if mods == self.settings.popup_shortcut.mods {
                return Some(vec![Effect::Close]);
            }
        }

        let first = self.is_first_highlighted();
        let effects = match Chord::from_press(key, mods, &self.settings, first) {
            Chord::ClearHistory => self.ask(Entry::Clear),
            Chord::ClearHistoryAll => self.ask(Entry::ClearAll),
            Chord::ClearSearch => self.set_query(""),
            Chord::DeleteCurrentItem => self.delete_selection(),
            Chord::DeleteOneCharFromSearch => {
                let mut query = self.history.query().to_string();
                query.pop();
                self.set_query(&query)
            }
            Chord::DeleteLastWordFromSearch => {
                let query = self.history.query().to_string();
                let mut words: Vec<&str> = query.split(' ').filter(|w| !w.is_empty()).collect();
                words.pop();
                let rest = if words.is_empty() { String::new() } else { words.join(" ") + " " };
                self.set_query(&rest)
            }
            Chord::MoveToNext => self.highlight_next(false),
            Chord::MoveToLast => self.highlight_last(),
            Chord::MoveToPrevious => self.highlight_previous(),
            Chord::MoveToFirst => self.highlight_first(),
            Chord::OpenPreferences => vec![Effect::OpenPreferences],
            Chord::PinOrUnpin => self.toggle_pin(),
            Chord::SelectCurrentItem => self.choose(mods),
            Chord::Close => vec![Effect::Close],
            Chord::TogglePreview => self.toggle_preview(),
            Chord::Keep => match self.selection {
                Some(Target::Item(id)) => self.keep(id, Intent::Explicit),
                _ => Vec::new(),
            },
            Chord::Ignored | Chord::Unknown => {
                if let Some(id) = self.pressed_shortcut_item(key, mods) {
                    return Some(self.choose_row(id, mods));
                }
                if key == Key::Char('q') && mods == Mods::COMMAND {
                    return Some(vec![Effect::Quit]);
                }
                // Text and editing keys (⌘A, ⌘V) for the search field.
                return None;
            }
        };
        Some(effects)
    }

    /// The row whose 1–9 or pin key was pressed with modifiers that choose.
    fn pressed_shortcut_item(&self, key: Key, mods: Mods) -> Option<i64> {
        ItemAction::from_mods(mods, &self.settings)?;
        self.rows().iter().find(|row| row.key == Some(key)).map(|row| row.item.id)
    }

    fn choose_row(&mut self, id: i64, mods: Mods) -> Vec<Effect> {
        self.selection = Some(Target::Item(id));
        self.choose_item(id, mods)
    }

    // The search.

    /// The search field's text changed. Call it once the typing has paused
    /// for [`crate::layout::SEARCH_THROTTLE_SECONDS`].
    pub fn set_query(&mut self, query: &str) -> Vec<Effect> {
        let effects = self.set_query_inner(query);
        self.settled(effects)
    }

    fn set_query_inner(&mut self, query: &str) -> Vec<Effect> {
        if !self.history.set_query(query, &self.settings) {
            return Vec::new();
        }
        if query.is_empty() {
            let first = self.history.first_unpinned().map(|item| item.id);
            self.select(first.map(Target::Item))
        } else {
            self.highlight_first()
        }
    }

    // The highlight.

    fn select(&mut self, target: Option<Target>) -> Vec<Effect> {
        self.selection = target;
        match target {
            Some(Target::Item(id)) => vec![Effect::ScrollTo(id)],
            _ => Vec::new(),
        }
    }

    fn select_from_keyboard(&mut self, target: Option<Target>) -> Vec<Effect> {
        self.keyboard_navigating = true;
        self.select(target)
    }

    fn is_first_highlighted(&self) -> bool {
        match (self.selection, self.row_ids().first()) {
            (Some(Target::Item(id)), Some(first)) => id == *first,
            (None, None) => true,
            _ => false,
        }
    }

    fn highlight_first(&mut self) -> Vec<Effect> {
        let first = self.row_ids().first().copied();
        self.select_from_keyboard(first.map(Target::Item))
    }

    fn highlight_next(&mut self, cycle: bool) -> Vec<Effect> {
        let (rows, entries) = (self.row_ids(), self.footer());
        match self.selection {
            Some(Target::Item(id)) => {
                let Some(at) = rows.iter().position(|row| *row == id) else { return Vec::new() };
                if let Some(next) = rows.get(at + 1) {
                    self.select_from_keyboard(Some(Target::Item(*next)))
                } else if let Some(entry) = entries.first() {
                    self.select_from_keyboard(Some(Target::Footer(*entry)))
                } else if cycle {
                    self.highlight_first()
                } else {
                    Vec::new()
                }
            }
            Some(Target::Footer(entry)) => {
                let at = entries.iter().position(|e| *e == entry);
                let next = at.and_then(|at| entries.get(at + 1)).or(entries.first());
                match next {
                    // Cycling with the shortcut wraps from the last entry
                    // to the top of the history.
                    Some(_) if cycle && at.is_some_and(|at| at + 1 == entries.len()) => {
                        self.highlight_first()
                    }
                    Some(next) => self.select_from_keyboard(Some(Target::Footer(*next))),
                    None => Vec::new(),
                }
            }
            None => Vec::new(),
        }
    }

    fn highlight_previous(&mut self) -> Vec<Effect> {
        let (rows, entries) = (self.row_ids(), self.footer());
        match self.selection {
            Some(Target::Item(id)) => match rows.iter().position(|row| *row == id) {
                Some(at) if at > 0 => self.select_from_keyboard(Some(Target::Item(rows[at - 1]))),
                Some(_) => self.highlight_first(),
                None => Vec::new(),
            },
            Some(Target::Footer(entry)) => match entries.iter().position(|e| *e == entry) {
                Some(at) if at > 0 => {
                    self.select_from_keyboard(Some(Target::Footer(entries[at - 1])))
                }
                Some(_) => match rows.last() {
                    Some(last) => self.select_from_keyboard(Some(Target::Item(*last))),
                    None => Vec::new(),
                },
                None => Vec::new(),
            },
            None => Vec::new(),
        }
    }

    fn highlight_last(&mut self) -> Vec<Effect> {
        let (rows, entries) = (self.row_ids(), self.footer());
        match self.selection {
            Some(Target::Item(id)) if rows.contains(&id) => {
                let target = match (rows.last(), entries.first()) {
                    (Some(last), Some(entry)) if *last == id => Some(Target::Footer(*entry)),
                    (last, _) => last.copied().map(Target::Item),
                };
                self.select_from_keyboard(target)
            }
            Some(Target::Footer(_)) => {
                self.select_from_keyboard(entries.last().copied().map(Target::Footer))
            }
            _ => Vec::new(),
        }
    }

    /// The pointer came to rest on a row or an entry. While the keyboard is
    /// in charge the highlight waits until the pointer moves.
    pub fn hovered(&mut self, target: Target) -> Vec<Effect> {
        if self.keyboard_navigating {
            self.hovered = Some(target);
        } else {
            self.selection = Some(target);
        }
        self.settled(Vec::new())
    }

    /// The pointer moved over the popup.
    pub fn mouse_moved(&mut self) -> Vec<Effect> {
        self.keyboard_navigating = false;
        if let Some(target) = self.hovered.take() {
            self.selection = Some(target);
        }
        self.settled(Vec::new())
    }

    /// A click on a row or an entry.
    pub fn clicked(&mut self, target: Target, mods: Mods) -> Vec<Effect> {
        self.selection = Some(target);
        let effects = self.choose(mods);
        self.settled(effects)
    }

    /// The preview's Pin / Unpin button.
    pub fn pin_clicked(&mut self) -> Vec<Effect> {
        let effects = self.toggle_pin();
        self.settled(effects)
    }

    /// The preview's "Copy extracted text" button, for an image whose text
    /// was read: puts that text on the pasteboard.
    pub fn copy_text_clicked(&self) -> Vec<Effect> {
        self.extracted_text().map(|text| vec![Effect::WriteText(text)]).unwrap_or_default()
    }

    /// The text read in the highlighted image, if any.
    pub fn extracted_text(&self) -> Option<String> {
        let item = self.history.get(self.selected_item()?)?;
        (item.has_image() && !item.title.trim().is_empty()).then(|| item.title.clone())
    }

    /// The preview's Edit button: for one item with text or an image.
    pub fn edit_clicked(&self) -> Vec<Effect> {
        self.editor().map(|editor| vec![Effect::Edit(editor.id)]).unwrap_or_default()
    }

    /// The editor for the highlighted item, if it can be edited.
    pub fn editor(&self) -> Option<Editor> {
        let item = self.history.get(self.selected_item()?)?;
        let image = item.has_image();
        let files = pb::FILES.iter().any(|kind| item.has(kind));
        let plain = item.has(pb::STRING);
        let rich = item.has(pb::RTF) || item.has(pb::HTML);
        if !(plain || rich || image) {
            return None;
        }
        let pin = item.pin.clone().map(|pin| {
            let assigned: Vec<&str> = self
                .history
                .pinned_rows()
                .iter()
                .filter_map(|row| row.item.pin.as_deref())
                .collect();
            let mut keys = crate::pins::available(&self.settings, &assigned);
            keys.push(pin.clone());
            keys.sort_by(|a, b| {
                let letter = |s: &String| s.chars().next().is_some_and(char::is_alphabetic);
                letter(b).cmp(&letter(a)).then_with(|| a.cmp(b))
            });
            (pin, keys)
        });
        let content = if (plain || rich) && !image && !files {
            let text = self.history.preview_text(item.id).unwrap_or_default();
            let too_long = text.chars().count() > crate::preview::MAX_TEXT_CHARS;
            EditorContent::Text { text, rich, too_long }
        } else {
            EditorContent::NotText
        };
        Some(Editor {
            id: item.id,
            title: item.title.clone(),
            title_editable: !image,
            pin,
            content,
        })
    }

    /// The editor's Done: the changes given are kept.
    pub fn edited(
        &mut self,
        id: i64,
        title: Option<&str>,
        pin: Option<&str>,
        text: Option<&str>,
    ) -> Vec<Effect> {
        let Some(item) = self.history.get(id) else { return Vec::new() };
        let (image, old_title, old_pin) = (item.has_image(), item.title.clone(), item.pin.clone());
        let mut effects = Vec::new();
        let mut done = || -> Result<()> {
            if let Some(title) = title.filter(|t| !image && *t != old_title) {
                self.history.set_title(id, title, &self.settings)?;
            }
            if let Some(pin) = pin.filter(|p| old_pin.as_deref().is_some_and(|old| old != *p)) {
                self.history.set_pin(id, pin, &mut self.settings)?;
                effects.push(Effect::SaveSettings);
            }
            if let Some(text) = text {
                self.history.set_text(id, text, &self.settings)?;
            }
            Ok(())
        };
        if let Err(error) = done() {
            return vec![Effect::Failed(error.to_string())];
        }
        effects
    }

    /// A pin dropped on another: it takes that pin's place, the others
    /// moving up or down by one, as in a list being reordered.
    pub fn pin_dropped(&mut self, id: i64, on: i64) -> Vec<Effect> {
        let rows = self.history.pinned_rows();
        let at = |id: i64| rows.iter().position(|row| row.item.id == id);
        let (Some(from), Some(to)) = (at(id), at(on)) else { return Vec::new() };
        if from == to || !self.history.query().is_empty() {
            return Vec::new();
        }
        let to = if from < to { to + 1 } else { to };
        self.history.move_pin(&[from], to, &mut self.settings);
        vec![Effect::SaveSettings]
    }

    /// The preview's Delete button.
    pub fn delete_clicked(&mut self) -> Vec<Effect> {
        let effects = self.delete_selection();
        self.settled(effects)
    }

    // Choosing.

    /// Return was pressed, or the shortcut's modifiers were let go while
    /// cycling. With nothing highlighted, what was typed is copied.
    fn choose(&mut self, mods: Mods) -> Vec<Effect> {
        match self.selection {
            Some(Target::Item(id)) => self.choose_item(id, mods),
            Some(Target::Footer(entry)) => self.ask(entry),
            None => {
                let text = self.history.query().to_string();
                let mut effects = vec![Effect::WriteText(text)];
                effects.extend(self.set_query(""));
                effects
            }
        }
    }

    fn choose_item(&mut self, id: i64, mods: Mods) -> Vec<Effect> {
        let plain = self.settings.remove_formatting_by_default;
        let (remove_formatting, paste) = if mods.is_empty() {
            (plain, self.settings.paste_by_default)
        } else {
            match ItemAction::from_mods(mods, &self.settings) {
                Some(ItemAction::Copy) => (false, false),
                Some(ItemAction::Paste) => (false, true),
                Some(ItemAction::PasteWithoutFormatting) => (true, true),
                None => return Vec::new(),
            }
        };
        let mut effects = vec![Effect::Close, Effect::Write { id, remove_formatting }];
        if paste {
            effects.push(Effect::Paste);
        }
        self.set_query("");
        effects
    }

    /// Runs a footer entry, asking first where it clears.
    fn ask(&mut self, entry: Entry) -> Vec<Effect> {
        if entry.confirmation().is_some() && !self.settings.suppress_clear_alert {
            return vec![Effect::Confirm(entry)];
        }
        self.run(entry)
    }

    /// The answer to [`Effect::Confirm`]. `suppress`: do not ask again.
    pub fn confirmed(&mut self, entry: Entry, suppress: bool) -> Vec<Effect> {
        let mut effects = Vec::new();
        if suppress && !self.settings.suppress_clear_alert {
            self.settings.suppress_clear_alert = true;
            effects.push(Effect::SaveSettings);
        }
        effects.extend(self.run(entry));
        effects
    }

    fn run(&mut self, entry: Entry) -> Vec<Effect> {
        match entry {
            Entry::Clear => {
                let cleared = self.history.clear();
                self.after_clear(cleared, false)
            }
            Entry::ClearAll => {
                let cleared = self.history.clear_all(&mut self.settings);
                self.after_clear(cleared, true)
            }
            Entry::Preferences => vec![Effect::OpenPreferences],
            Entry::About => vec![Effect::OpenAbout],
            Entry::Quit => vec![Effect::Quit],
        }
    }

    fn after_clear(&mut self, cleared: Result<()>, pins_too: bool) -> Vec<Effect> {
        if let Err(error) = cleared {
            return vec![Effect::Failed(error.to_string())];
        }
        if matches!(self.selection, Some(Target::Item(id)) if self.history.get(id).is_none()) {
            self.selection = None;
        }
        let mut effects = Vec::new();
        if pins_too {
            effects.push(Effect::SaveSettings);
        }
        if self.settings.clear_system_clipboard {
            effects.push(Effect::ClearPasteboard);
        }
        effects.push(Effect::Close);
        effects
    }

    /// What quitting does first.
    pub fn quitting(&mut self) -> Vec<Effect> {
        if !self.settings.clear_on_quit {
            return Vec::new();
        }
        let cleared = self.history.clear();
        let mut effects = self.after_clear(cleared, false);
        effects.retain(|effect| *effect != Effect::Close);
        effects
    }

    // The settings window.

    /// Takes the settings as the window changed them and brings the
    /// history in line: order, titles, size.
    pub fn apply_settings(&mut self, mut new: Settings) -> Vec<Effect> {
        new.clamp();
        let old = std::mem::replace(&mut self.settings, new);
        let mut effects = Vec::new();
        if old.show_special_symbols != self.settings.show_special_symbols
            && let Err(error) = self.history.retitle(&self.settings)
        {
            effects.push(Effect::Failed(error.to_string()));
        }
        if old.history_size != self.settings.history_size
            && let Err(error) = self.history.resize(&self.settings)
        {
            effects.push(Effect::Failed(error.to_string()));
        }
        // Also searches again, in the mode now chosen.
        self.history.resort(&self.settings);
        if matches!(self.selection, Some(Target::Item(id)) if self.history.get(id).is_none()) {
            self.selection = None;
        }
        self.swap_clear_entry();
        if old.popup_shortcut != self.settings.popup_shortcut
            || old.keep_shortcut != self.settings.keep_shortcut
        {
            effects.push(Effect::HotkeyChanged);
        }
        effects.push(Effect::SaveSettings);
        self.settled(effects)
    }

    // Changing the history.

    fn toggle_pin(&mut self) -> Vec<Effect> {
        let Some(Target::Item(id)) = self.selection else { return Vec::new() };
        match self.history.toggle_pin(id, &mut self.settings, &mut self.pick) {
            Ok(()) => vec![Effect::SaveSettings, Effect::ScrollTo(id)],
            Err(error) => vec![Effect::Failed(error.to_string())],
        }
    }

    /// Deletes the highlighted row; the highlight goes to the next one, or
    /// the one before at the end of the list.
    fn delete_selection(&mut self) -> Vec<Effect> {
        let Some(Target::Item(id)) = self.selection else { return Vec::new() };
        let rows = self.row_ids();
        let Some(at) = rows.iter().position(|row| *row == id) else { return Vec::new() };
        let neighbour = rows.get(at + 1).or(at.checked_sub(1).and_then(|at| rows.get(at))).copied();
        let was_pinned = self.history.get(id).is_some_and(|item| item.is_pinned());
        if let Err(error) = self.history.delete(id, &mut self.settings) {
            return vec![Effect::Failed(error.to_string())];
        }
        let mut effects = self.select(neighbour.map(Target::Item));
        if was_pinned {
            effects.push(Effect::SaveSettings);
        }
        effects
    }

    // Keeping (spec/hooks.md, HEP-KEEP-*; not in Maccy).

    /// Keeps an item, for ⌘Z to take back until [`App::keep_due`]. A keep
    /// still pending stands at once.
    fn keep(&mut self, id: i64, intent: Intent) -> Vec<Effect> {
        let mut effects = self.commit_keep();
        self.keep_token += 1;
        self.pending_keep = Some(PendingKeep { token: self.keep_token, id, intent });
        effects.push(Effect::Kept { id, token: self.keep_token });
        effects
    }

    fn commit_keep(&mut self) -> Vec<Effect> {
        match self.pending_keep.take() {
            Some(keep) if self.history.get(keep.id).is_some() => {
                vec![Effect::RunHooks { id: keep.id, intent: keep.intent }]
            }
            _ => Vec::new(),
        }
    }

    /// The time to take a keep back has passed.
    pub fn keep_due(&mut self, token: u64) -> Vec<Effect> {
        if self.pending_keep.is_some_and(|keep| keep.token == token) {
            return self.commit_keep();
        }
        Vec::new()
    }

    /// ⌘Z while "Kept" shows.
    pub fn undo_keep(&mut self) -> Vec<Effect> {
        match self.pending_keep.take() {
            Some(_) => vec![Effect::KeepUndone],
            None => Vec::new(),
        }
    }

    /// The system-wide keep shortcut, pressed at `now`.
    pub fn keep_shortcut_pressed(&mut self, now: i64) -> Vec<Effect> {
        vec![Effect::CopyThenKeep { since: now, press: true }]
    }

    /// ⌘C went down anywhere at `now`. The second of two close together
    /// keeps what they copied.
    pub fn copy_key_pressed(&mut self, now: i64) -> Vec<Effect> {
        if !self.settings.keep_on_double_copy {
            return Vec::new();
        }
        match self.double_copy.pressed(now) {
            Some(first) => vec![Effect::CopyThenKeep { since: first, press: false }],
            None => Vec::new(),
        }
    }

    /// The pasteboard was read after [`Effect::CopyThenKeep`]: keeps what was
    /// copied since `since`. If nothing was, `or_latest` keeps the latest copy.
    pub fn keep_copy(&mut self, since: i64, or_latest: bool) -> Vec<Effect> {
        let item = self
            .history
            .latest_copied(Some(since))
            .or_else(|| self.history.latest_copied(None).filter(|_| or_latest));
        match item.map(|item| item.id) {
            Some(id) => self.keep(id, Intent::Explicit),
            None => Vec::new(),
        }
    }

    /// A copy the platform read off the pasteboard.
    pub fn copied(
        &mut self,
        reading: &Reading<'_>,
        application: Option<String>,
        change_count: i64,
        now: i64,
    ) -> std::result::Result<Added, Effect> {
        let added = self
            .history
            .add(reading, application, change_count, now, &self.settings)
            .map_err(|error| Effect::Failed(error.to_string()))?;
        // The highlighted row may have been the one evicted.
        if matches!(self.selection, Some(Target::Item(id)) if self.history.get(id).is_none()) {
            self.selection = None;
        }
        // An item that is gone starts no preview.
        let _ = self.settled(Vec::new());
        Ok(added)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::Data;
    use crate::keys::Shortcut;
    use crate::pasteboard as pb;
    use crate::store::Store;

    const CMD: Mods = Mods::COMMAND;
    const OPT: Mods = Mods::OPTION;
    const CTRL: Mods = Mods::CONTROL;

    /// An open popup over the copies given, oldest first.
    fn app(copies: &[&str]) -> App {
        let mut settings = Settings::default();
        let history = History::load(Store::in_memory().unwrap(), &mut settings).unwrap();
        let mut app = App::new(history, settings, Box::new(|_| 0));
        for (n, text) in copies.iter().enumerate() {
            let data = [Data::new(pb::STRING, *text)];
            app.copied(&Reading::plain(&data), None, n as i64, n as i64).unwrap();
        }
        assert_eq!(app.hotkey_pressed(), [Effect::Open(PopupPosition::Cursor)]);
        app.opened();
        app.mods_changed(Mods::NONE);
        app
    }

    fn id(app: &App, title: &str) -> i64 {
        app.rows().iter().find(|row| row.item.title == title).unwrap().item.id
    }

    fn selected(app: &App) -> String {
        match app.selection() {
            Some(Target::Item(id)) => app.history.get(id).unwrap().title.clone(),
            Some(Target::Footer(entry)) => format!("<{}>", entry.title()),
            None => "<nothing>".into(),
        }
    }

    fn press(app: &mut App, key: Key, mods: Mods) -> Vec<Effect> {
        app.key_down(key, mods).expect("the popup handles this key")
    }

    #[test]
    fn opening_highlights_the_latest_copy() {
        let app = app(&["a", "b", "c"]);
        assert!(app.is_open());
        assert_eq!(selected(&app), "c");
    }

    #[test]
    fn opening_with_only_pins_highlights_the_first_pin() {
        let mut app = app(&["a"]);
        press(&mut app, Key::Char('p'), OPT);
        app.closed();
        app.opened();
        assert_eq!(selected(&app), "a");
    }

    #[test]
    fn return_copies_and_closes() {
        let mut app = app(&["a", "b"]);
        let b = id(&app, "b");
        assert_eq!(
            press(&mut app, Key::Return, Mods::NONE),
            [Effect::Close, Effect::Write { id: b, remove_formatting: false }]
        );
    }

    #[test]
    fn option_return_pastes_and_shift_pastes_plain() {
        let mut app = app(&["a"]);
        let a = id(&app, "a");
        let write = Effect::Write { id: a, remove_formatting: false };
        assert_eq!(press(&mut app, Key::Return, OPT), [Effect::Close, write, Effect::Paste]);
        let plain = Effect::Write { id: a, remove_formatting: true };
        assert_eq!(
            press(&mut app, Key::Return, OPT | Mods::SHIFT),
            [Effect::Close, plain, Effect::Paste]
        );
        // ⌃ chooses nothing.
        assert_eq!(app.key_down(Key::Return, CTRL), Some(vec![]));
    }

    #[test]
    fn paste_by_default_swaps_the_modifiers() {
        let mut app = app(&["a"]);
        app.settings.paste_by_default = true;
        let a = id(&app, "a");
        let write = Effect::Write { id: a, remove_formatting: false };
        assert_eq!(
            press(&mut app, Key::Return, Mods::NONE),
            [Effect::Close, write.clone(), Effect::Paste]
        );
        assert_eq!(press(&mut app, Key::Return, OPT), [Effect::Close, write]);
    }

    #[test]
    fn arrows_walk_the_history_and_then_the_footer() {
        let mut app = app(&["a", "b"]);
        let mut seen = vec![selected(&app)];
        for _ in 0..6 {
            press(&mut app, Key::Down, Mods::NONE);
            seen.push(selected(&app));
        }
        assert_eq!(seen, ["b", "a", "<Clear>", "<Preferences…>", "<About>", "<Quit>", "<Clear>"]);
        press(&mut app, Key::Up, Mods::NONE);
        assert_eq!(selected(&app), "a");
        press(&mut app, Key::Up, Mods::NONE);
        press(&mut app, Key::Up, Mods::NONE);
        assert_eq!(selected(&app), "b");
    }

    #[test]
    fn jumping_to_the_ends() {
        let mut app = app(&["a", "b", "c"]);
        press(&mut app, Key::Down, CMD);
        assert_eq!(selected(&app), "a");
        // From the last row the same key goes on to the footer, then its end.
        press(&mut app, Key::PageDown, Mods::NONE);
        assert_eq!(selected(&app), "<Clear>");
        press(&mut app, Key::Down, OPT);
        assert_eq!(selected(&app), "<Quit>");
        press(&mut app, Key::Up, CMD);
        assert_eq!(selected(&app), "c");
    }

    #[test]
    fn control_keys_move_too() {
        let mut app = app(&["a", "b", "c"]);
        press(&mut app, Key::Char('n'), CTRL);
        press(&mut app, Key::Char('j'), CTRL);
        assert_eq!(selected(&app), "a");
        press(&mut app, Key::Char('p'), CTRL);
        press(&mut app, Key::Char('k'), CTRL);
        assert_eq!(selected(&app), "c");
        // On the first row ⌃K is the search field's.
        assert_eq!(app.key_down(Key::Char('k'), CTRL), None);
    }

    #[test]
    fn without_a_footer_the_list_ends_at_its_last_row() {
        let mut app = app(&["a", "b"]);
        app.settings.show_footer = false;
        press(&mut app, Key::Down, Mods::NONE);
        press(&mut app, Key::Down, Mods::NONE);
        assert_eq!(selected(&app), "a");
    }

    #[test]
    fn a_digit_with_command_chooses_that_row() {
        let mut app = app(&["a", "b", "c"]);
        let a = id(&app, "a");
        assert_eq!(
            press(&mut app, Key::Char('3'), CMD),
            [Effect::Close, Effect::Write { id: a, remove_formatting: false }]
        );
        assert_eq!(app.selection(), Some(Target::Item(a)));
        // A bare digit is text for the search.
        assert_eq!(app.key_down(Key::Char('3'), Mods::NONE), None);
    }

    #[test]
    fn pinning_gives_the_row_a_letter_that_chooses_it() {
        let mut app = app(&["a", "b"]);
        let b = id(&app, "b");
        assert_eq!(
            press(&mut app, Key::Char('p'), OPT),
            [Effect::SaveSettings, Effect::ScrollTo(b)]
        );
        assert_eq!(app.rows()[0].key, Some(Key::Char('b')));
        assert_eq!(
            press(&mut app, Key::Char('b'), OPT),
            [Effect::Close, Effect::Write { id: b, remove_formatting: false }, Effect::Paste]
        );
    }

    #[test]
    fn deleting_moves_the_highlight_to_the_next_row() {
        let mut app = app(&["a", "b", "c"]);
        press(&mut app, Key::Delete, OPT);
        assert_eq!(selected(&app), "b");
        press(&mut app, Key::Down, Mods::NONE);
        press(&mut app, Key::Delete, OPT);
        assert_eq!(selected(&app), "b");
        press(&mut app, Key::Delete, OPT);
        assert_eq!(selected(&app), "<nothing>");
        assert!(app.history.is_empty());
    }

    #[test]
    fn typing_highlights_the_first_result() {
        let mut app = app(&["apple", "banana", "apricot"]);
        app.set_query("ap");
        assert_eq!(selected(&app), "apricot");
        app.set_query("zzz");
        assert_eq!(selected(&app), "<nothing>");
        app.set_query("");
        assert_eq!(selected(&app), "apricot");
    }

    #[test]
    fn return_with_no_result_copies_what_was_typed() {
        let mut app = app(&["apple"]);
        app.set_query("zzz");
        let effects = press(&mut app, Key::Return, Mods::NONE);
        assert_eq!(effects[0], Effect::WriteText("zzz".into()));
        assert_eq!(app.history.query(), "");
    }

    #[test]
    fn choosing_clears_the_search() {
        let mut app = app(&["apple", "banana"]);
        app.set_query("app");
        press(&mut app, Key::Return, Mods::NONE);
        assert_eq!(app.history.query(), "");
    }

    #[test]
    fn search_editing_keys() {
        let mut app = app(&["one"]);
        app.set_query("git commit -m");
        press(&mut app, Key::Char('h'), CTRL);
        assert_eq!(app.history.query(), "git commit -");
        press(&mut app, Key::Char('w'), CTRL);
        assert_eq!(app.history.query(), "git commit ");
        press(&mut app, Key::Char('w'), CTRL);
        assert_eq!(app.history.query(), "git ");
        press(&mut app, Key::Char('u'), CTRL);
        assert_eq!(app.history.query(), "");
    }

    #[test]
    fn clearing_asks_first() {
        let mut app = app(&["a", "b"]);
        let cmd_opt = CMD | OPT;
        assert_eq!(press(&mut app, Key::Delete, cmd_opt), [Effect::Confirm(Entry::Clear)]);
        assert!(!app.history.is_empty());
        assert_eq!(app.confirmed(Entry::Clear, true), [Effect::SaveSettings, Effect::Close]);
        assert!(app.history.is_empty());
        assert_eq!(app.selection(), None);
        // Told not to ask again, the next clear goes ahead.
        assert_eq!(press(&mut app, Key::Delete, cmd_opt), [Effect::Close]);
    }

    #[test]
    fn clear_keeps_the_pins_and_clear_all_does_not() {
        let mut app = app(&["a", "b"]);
        app.settings.suppress_clear_alert = true;
        app.settings.clear_system_clipboard = true;
        press(&mut app, Key::Char('p'), OPT);
        assert_eq!(
            press(&mut app, Key::Delete, CMD | OPT),
            [Effect::ClearPasteboard, Effect::Close]
        );
        assert_eq!(app.rows().len(), 1);
        press(&mut app, Key::Delete, CMD | OPT | Mods::SHIFT);
        assert!(app.history.is_empty());
        assert!(app.settings.pin_order.is_empty());
    }

    #[test]
    fn shift_swaps_clear_for_clear_all_under_the_highlight() {
        let mut app = app(&["a"]);
        press(&mut app, Key::Down, Mods::NONE);
        assert_eq!(selected(&app), "<Clear>");
        app.mods_changed(Mods::SHIFT);
        assert_eq!(selected(&app), "<Clear all>");
        assert_eq!(press(&mut app, Key::Return, Mods::SHIFT), [Effect::Confirm(Entry::ClearAll)]);
        app.mods_changed(Mods::NONE);
        assert_eq!(selected(&app), "<Clear>");
    }

    #[test]
    fn footer_entries_and_their_keys() {
        let mut app = app(&["a"]);
        assert_eq!(press(&mut app, Key::Char(','), CMD), [Effect::OpenPreferences]);
        assert_eq!(press(&mut app, Key::Char('q'), CMD), [Effect::Quit]);
        assert_eq!(app.clicked(Target::Footer(Entry::About), Mods::NONE), [Effect::OpenAbout]);
        assert_eq!(press(&mut app, Key::Escape, Mods::NONE), [Effect::Close]);
    }

    #[test]
    fn the_shortcut_pressed_again_after_release_closes() {
        let mut app = app(&["a", "b"]);
        let shortcut = app.settings.popup_shortcut;
        assert_eq!(press(&mut app, shortcut.key, shortcut.mods), [Effect::Close]);
    }

    #[test]
    fn holding_the_modifiers_and_pressing_again_cycles_then_chooses() {
        let mut settings = Settings::default();
        let history = History::load(Store::in_memory().unwrap(), &mut settings).unwrap();
        let mut app = App::new(history, settings, Box::new(|_| 0));
        for (n, text) in ["a", "b", "c"].iter().enumerate() {
            let data = [Data::new(pb::STRING, *text)];
            app.copied(&Reading::plain(&data), None, n as i64, n as i64).unwrap();
        }
        let Shortcut { key, mods } = app.settings.popup_shortcut;
        app.hotkey_pressed();
        app.opened();
        press(&mut app, key, mods);
        assert_eq!(selected(&app), "b");
        press(&mut app, key, mods);
        assert_eq!(selected(&app), "a");
        let a = id(&app, "a");
        assert_eq!(
            app.mods_changed(Mods::NONE),
            [Effect::Close, Effect::Write { id: a, remove_formatting: false }]
        );
    }

    #[test]
    fn cycling_wraps_from_the_end_to_the_top() {
        let mut settings = Settings { show_footer: false, ..Settings::default() };
        let history = History::load(Store::in_memory().unwrap(), &mut settings).unwrap();
        let mut app = App::new(history, settings, Box::new(|_| 0));
        for (n, text) in ["a", "b"].iter().enumerate() {
            let data = [Data::new(pb::STRING, *text)];
            app.copied(&Reading::plain(&data), None, n as i64, n as i64).unwrap();
        }
        let Shortcut { key, mods } = app.settings.popup_shortcut;
        app.hotkey_pressed();
        app.opened();
        press(&mut app, key, mods);
        press(&mut app, key, mods);
        assert_eq!(selected(&app), "b");
    }

    #[test]
    fn the_pointer_takes_the_highlight_only_once_it_moves() {
        let mut app = app(&["a", "b"]);
        let a = id(&app, "a");
        app.hovered(Target::Item(a));
        assert_eq!(selected(&app), "b");
        app.mouse_moved();
        assert_eq!(selected(&app), "a");
        app.hovered(Target::Footer(Entry::Quit));
        assert_eq!(selected(&app), "<Quit>");
        // A key puts the keyboard back in charge.
        press(&mut app, Key::Up, Mods::NONE);
        app.hovered(Target::Item(a));
        assert_ne!(selected(&app), "a");
    }

    #[test]
    fn clicking_a_row_chooses_it() {
        let mut app = app(&["a", "b"]);
        let a = id(&app, "a");
        assert_eq!(
            app.clicked(Target::Item(a), Mods::NONE),
            [Effect::Close, Effect::Write { id: a, remove_formatting: false }]
        );
    }

    #[test]
    fn the_menu_bar_icon_opens_closes_and_pauses() {
        let mut app = app(&[]);
        assert_eq!(app.status_item_clicked(Mods::NONE), [Effect::Close]);
        app.closed();
        assert_eq!(app.status_item_clicked(Mods::NONE), [Effect::Open(PopupPosition::StatusItem)]);
        assert_eq!(app.status_item_clicked(OPT), [Effect::SaveSettings]);
        assert!(app.settings.ignore_events && !app.settings.ignore_only_next_event);
        app.status_item_clicked(OPT);
        app.status_item_clicked(OPT | Mods::SHIFT);
        assert!(app.settings.ignore_events && app.settings.ignore_only_next_event);
    }

    fn auto_preview(copies: &[&str]) -> App {
        let mut settings = Settings::default();
        let history = History::load(Store::in_memory().unwrap(), &mut settings).unwrap();
        let mut app = App::new(history, settings, Box::new(|_| 0));
        for (n, text) in copies.iter().enumerate() {
            let data = [Data::new(pb::STRING, *text)];
            app.copied(&Reading::plain(&data), None, n as i64, n as i64).unwrap();
        }
        app.hotkey_pressed();
        app
    }

    fn token(effects: &[Effect]) -> Option<u64> {
        effects.iter().find_map(|effect| match effect {
            Effect::PreviewAfter { token, delay_ms: 1500 } => Some(*token),
            _ => None,
        })
    }

    #[test]
    fn the_preview_opens_by_itself_after_the_delay() {
        let mut app = auto_preview(&["a", "b"]);
        let first = token(&app.opened()).expect("asked to wait");
        assert!(app.preview_due(first));
        assert!(app.preview_open());
        // Moving on keeps it open and asks for nothing.
        assert_eq!(token(&press(&mut app, Key::Down, Mods::NONE)), None);
    }

    #[test]
    fn moving_before_the_delay_restarts_it() {
        let mut app = auto_preview(&["a", "b"]);
        let first = token(&app.opened()).unwrap();
        let second = token(&press(&mut app, Key::Down, Mods::NONE)).unwrap();
        assert!(!app.preview_due(first));
        assert!(app.preview_due(second));
    }

    #[test]
    fn closed_by_hand_it_waits_for_another_item() {
        let mut app = auto_preview(&["a", "b"]);
        let first = token(&app.opened()).unwrap();
        app.preview_due(first);
        press(&mut app, Key::Space, CTRL);
        assert!(!app.preview_open());
        // The same item does not reopen it; the next one does.
        assert!(!app.preview_due(first));
        let next = token(&press(&mut app, Key::Down, Mods::NONE)).unwrap();
        assert!(app.preview_due(next));
    }

    #[test]
    fn no_automatic_preview_when_switched_off() {
        let mut app = app(&["a", "b"]);
        app.settings.open_preview_automatically = false;
        assert_eq!(token(&press(&mut app, Key::Down, Mods::NONE)), None);
    }

    #[test]
    fn the_preview_does_not_open_on_the_footer() {
        let mut app = app(&["a"]);
        press(&mut app, Key::Down, Mods::NONE);
        press(&mut app, Key::Space, CTRL);
        assert!(!app.preview_open());
    }

    #[test]
    fn a_closed_popup_ends_a_pending_preview() {
        let mut app = auto_preview(&["a"]);
        let first = token(&app.opened()).unwrap();
        app.closed();
        assert!(!app.preview_due(first));
    }

    #[test]
    fn the_preview_buttons_pin_and_delete() {
        let mut app = app(&["a", "b"]);
        let b = id(&app, "b");
        app.pin_clicked();
        assert!(app.history.get(b).unwrap().is_pinned());
        app.delete_clicked();
        assert!(app.history.get(b).is_none());
        assert_eq!(selected(&app), "a");
    }

    #[test]
    fn the_preview_key_toggles_the_preview_and_closing_hides_it() {
        let mut app = app(&["a"]);
        press(&mut app, Key::Space, CTRL);
        assert!(app.preview_open());
        app.closed();
        assert!(!app.preview_open());
    }

    #[test]
    fn changed_settings_reach_the_history() {
        let mut app = app(&[" a", "b", "c"]);
        let mut new = app.settings.clone();
        new.history_size = 2;
        new.show_special_symbols = false;
        new.sort_by = crate::settings::SortBy::FirstCopiedAt;
        assert_eq!(app.apply_settings(new), [Effect::SaveSettings]);
        let titles: Vec<&str> = app.rows().iter().map(|row| row.item.title.as_str()).collect();
        assert_eq!(titles, ["c", "b"]);

        let mut new = app.settings.clone();
        new.popup_shortcut = Shortcut::new(Key::Char('v'), CMD | OPT);
        new.history_size = 5000;
        assert_eq!(app.apply_settings(new), [Effect::HotkeyChanged, Effect::SaveSettings]);
        assert_eq!(app.settings.history_size, 999);
    }

    #[test]
    fn a_smaller_history_can_take_the_highlighted_row_away() {
        let mut app = app(&["a", "b"]);
        press(&mut app, Key::Down, Mods::NONE);
        let mut new = app.settings.clone();
        new.history_size = 1;
        app.apply_settings(new);
        assert_eq!(app.selection(), None);
    }

    #[test]
    fn clear_on_quit() {
        let mut app = app(&["a"]);
        assert!(app.quitting().is_empty());
        app.settings.clear_on_quit = true;
        app.quitting();
        assert!(app.history.is_empty());
    }

    #[test]
    fn other_keys_go_to_the_search_field() {
        let mut app = app(&["a"]);
        assert_eq!(app.key_down(Key::Char('z'), Mods::NONE), None);
        assert_eq!(app.key_down(Key::Char('v'), CMD), None);
    }

    #[test]
    fn the_editor_changes_title_key_and_text() {
        let mut app = app(&["one", "two"]);
        let two = app.selected_item().unwrap();
        app.pin_clicked();
        let editor = app.editor().unwrap();
        assert_eq!(editor.title, "two");
        assert!(editor.title_editable);
        let (pin, keys) = editor.pin.clone().unwrap();
        assert_eq!(pin, "b");
        assert!(keys.contains(&"b".to_string()) && keys.contains(&"c".to_string()));
        assert!(
            matches!(&editor.content, EditorContent::Text { text, rich: false, too_long: false } if text == "two")
        );

        let effects = app.edited(two, Some("deux"), Some("c"), Some("zwei"));
        assert_eq!(effects, [Effect::SaveSettings]);
        let item = app.history.get(two).unwrap();
        assert_eq!((item.title.as_str(), item.pin.as_deref()), ("deux", Some("c")));
        assert_eq!(app.history.preview_text(two).unwrap(), "zwei");
        assert_eq!(app.settings.pin_order, ["c"]);
    }

    #[test]
    fn an_unpinned_item_has_no_key_to_edit_and_nothing_changes_unasked() {
        let mut app = app(&["one"]);
        let id = app.selected_item().unwrap();
        assert_eq!(app.editor().unwrap().pin, None);
        assert_eq!(app.edit_clicked(), [Effect::Edit(id)]);
        assert!(app.edited(id, Some("one"), Some("x"), None).is_empty());
        assert_eq!(app.history.get(id).unwrap().pin, None);
    }

    #[test]
    fn a_dragged_pin_moves() {
        let mut app = app(&["a", "b", "c"]);
        let ids: Vec<i64> = app.history.unpinned_rows().iter().map(|r| r.item.id).collect();
        for id in &ids {
            app.mouse_moved();
            app.hovered(Target::Item(*id));
            app.pin_clicked();
        }
        let order = |app: &App| -> Vec<String> {
            app.history.pinned_rows().iter().map(|r| r.item.title.clone()).collect()
        };
        let before = order(&app);
        let pins: Vec<i64> = app.history.pinned_rows().iter().map(|r| r.item.id).collect();
        assert_eq!(app.pin_dropped(pins[2], pins[0]), [Effect::SaveSettings]);
        assert_eq!(order(&app), [before[2].clone(), before[0].clone(), before[1].clone()]);
        app.pin_dropped(pins[2], pins[1]);
        assert_eq!(order(&app), before);
        assert!(app.pin_dropped(pins[0], pins[0]).is_empty());
        assert_eq!(ids.len(), 3);
    }

    #[test]
    fn the_text_of_an_image_can_be_copied() {
        let mut app = app(&["text"]);
        assert!(app.copy_text_clicked().is_empty());
        let data = [Data::new(pb::PNG, [1u8, 2, 3].as_slice())];
        let added = app.copied(&Reading::plain(&data), None, 9, 9).unwrap();
        app.history.set_title(added.id, "hello", &app.settings).unwrap();
        app.mouse_moved();
        app.hovered(Target::Item(added.id));
        assert_eq!(app.copy_text_clicked(), [Effect::WriteText("hello".into())]);
    }

    // Keeping.

    #[test]
    fn command_s_keeps_the_highlighted_item_once_the_undo_time_is_over() {
        let mut app = app(&["a", "b"]);
        let b = id(&app, "b");
        assert_eq!(press(&mut app, Key::Char('s'), CMD), [Effect::Kept { id: b, token: 1 }]);
        assert_eq!(app.keep_due(1), [Effect::RunHooks { id: b, intent: Intent::Explicit }]);
        assert_eq!(app.keep_due(1), []);
        assert_eq!(app.undo_keep(), []);
    }

    #[test]
    fn command_z_takes_a_keep_back_before_anything_runs() {
        let mut app = app(&["a"]);
        press(&mut app, Key::Char('s'), CMD);
        assert_eq!(app.undo_keep(), [Effect::KeepUndone]);
        assert_eq!(app.keep_due(1), []);
    }

    #[test]
    fn a_second_keep_lets_the_first_stand_at_once() {
        let mut app = app(&["a", "b"]);
        let (a, b) = (id(&app, "a"), id(&app, "b"));
        press(&mut app, Key::Char('s'), CMD);
        press(&mut app, Key::Down, Mods::NONE);
        assert_eq!(
            press(&mut app, Key::Char('s'), CMD),
            [
                Effect::RunHooks { id: b, intent: Intent::Explicit },
                Effect::Kept { id: a, token: 2 }
            ]
        );
        // The first one's time passing changes nothing now.
        assert_eq!(app.keep_due(1), []);
        assert_eq!(app.undo_keep(), [Effect::KeepUndone]);
    }

    #[test]
    fn an_item_deleted_before_its_keep_stands_is_not_handed_on() {
        let mut app = app(&["a", "b"]);
        press(&mut app, Key::Char('s'), CMD);
        press(&mut app, Key::Delete, OPT);
        assert_eq!(app.keep_due(1), []);
    }

    #[test]
    fn command_c_twice_asks_for_the_copy_then_keeps_it() {
        let mut app = app(&["a", "b", "c"]);
        assert_eq!(app.copy_key_pressed(1_000), []);
        assert_eq!(
            app.copy_key_pressed(1_250),
            [Effect::CopyThenKeep { since: 1_000, press: false }]
        );
        app.settings.keep_on_double_copy = false;
        assert_eq!(app.copy_key_pressed(2_000), []);
        assert_eq!(app.copy_key_pressed(2_100), []);
    }

    #[test]
    fn the_keep_shortcut_presses_copy_first() {
        let mut app = app(&["a"]);
        assert_eq!(app.keep_shortcut_pressed(5), [Effect::CopyThenKeep { since: 5, press: true }]);
    }

    #[test]
    fn what_was_copied_since_is_kept_or_else_the_latest_copy_if_asked() {
        // The helper copies a, b, c at times 0, 1, 2.
        let mut app = app(&["a", "b", "c"]);
        let c = id(&app, "c");
        assert_eq!(app.keep_copy(2, false), [Effect::Kept { id: c, token: 1 }]);
        app.undo_keep();
        assert_eq!(app.keep_copy(10, false), []);
        assert_eq!(app.keep_copy(10, true), [Effect::Kept { id: c, token: 2 }]);
    }

    #[test]
    fn command_s_is_not_given_to_a_pin() {
        let app = app(&["a"]);
        assert!(!crate::pins::supported(&app.settings).contains(&"s".to_string()));
    }
}
