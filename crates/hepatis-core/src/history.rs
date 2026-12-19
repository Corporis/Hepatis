//! The history as the popup shows it: pinned items in their order, the rest
//! sorted, both narrowed by the search.

use std::collections::HashMap;
use std::ops::Range;

use crate::item::{self, Content, Data, Item, Reading};
use crate::keys::Key;
use crate::pasteboard as pb;
use crate::pins;
use crate::search;
use crate::settings::{PinTo, Settings, SortBy};
use crate::store::{Result, Store};

/// A row of the list.
#[derive(Clone, Debug, PartialEq)]
pub struct Row<'a> {
    pub item: &'a Item,
    /// The key that chooses this row with ⌘ or ⌥: a pin's letter, or 1–9 for
    /// the first nine unpinned rows.
    pub key: Option<Key>,
    /// Characters of the title the search matched.
    pub highlight: &'a [Range<usize>],
}

/// What recording a copy did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Added {
    pub id: i64,
    /// False when the copy was already in the history and only moved up.
    pub is_new: bool,
}

pub struct History {
    store: Store,
    pinned: Vec<Item>,
    unpinned: Vec<Item>,
    query: String,
    /// While there is a query: the ids that match, in result order, with
    /// what to highlight.
    found_pinned: Vec<(i64, Vec<Range<usize>>)>,
    found_unpinned: Vec<(i64, Vec<Range<usize>>)>,
    /// Which item each pasteboard change of this session became, so that an
    /// edit of a copy can find it.
    session: HashMap<i64, i64>,
}

impl History {
    /// Loads the history, drops what is over the size limit and brings the
    /// pin order in line with the pins there are.
    pub fn load(store: Store, settings: &mut Settings) -> Result<Self> {
        let (pinned, mut unpinned): (Vec<Item>, Vec<Item>) =
            store.load()?.into_iter().partition(Item::is_pinned);
        sort(&mut unpinned, settings.sort_by);
        let mut history = Self {
            store,
            pinned,
            unpinned,
            query: String::new(),
            found_pinned: Vec::new(),
            found_unpinned: Vec::new(),
            session: HashMap::new(),
        };
        let assigned: Vec<String> = history.pinned.iter().filter_map(|i| i.pin.clone()).collect();
        pins::reconcile(&mut settings.pin_order, &assigned);
        history.order_pins(settings);
        history.limit(settings.history_size)?;
        Ok(history)
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn is_empty(&self) -> bool {
        self.pinned.is_empty() && self.unpinned.is_empty()
    }

    pub fn get(&self, id: i64) -> Option<&Item> {
        self.pinned.iter().chain(&self.unpinned).find(|item| item.id == id)
    }

    fn get_mut(&mut self, id: i64) -> Option<&mut Item> {
        self.pinned.iter_mut().chain(&mut self.unpinned).find(|item| item.id == id)
    }

    /// The pinned rows that are shown.
    pub fn pinned_rows(&self) -> Vec<Row<'_>> {
        self.shown(&self.pinned, &self.found_pinned)
            .into_iter()
            .map(|(item, highlight)| Row { item, key: pin_key(item), highlight })
            .collect()
    }

    /// The unpinned rows that are shown; the first nine carry 1–9.
    pub fn unpinned_rows(&self) -> Vec<Row<'_>> {
        self.shown(&self.unpinned, &self.found_unpinned)
            .into_iter()
            .enumerate()
            .map(|(index, (item, highlight))| Row {
                item,
                key: char::from_digit(index as u32 + 1, 10).filter(|_| index < 9).map(Key::Char),
                highlight,
            })
            .collect()
    }

    /// Every shown row from top to bottom.
    pub fn rows(&self, pin_to: PinTo) -> Vec<Row<'_>> {
        let (mut first, second) = match pin_to {
            PinTo::Top => (self.pinned_rows(), self.unpinned_rows()),
            PinTo::Bottom => (self.unpinned_rows(), self.pinned_rows()),
        };
        first.extend(second);
        first
    }

    fn shown<'a>(
        &'a self,
        items: &'a [Item],
        found: &'a [(i64, Vec<Range<usize>>)],
    ) -> Vec<(&'a Item, &'a [Range<usize>])> {
        if self.query.is_empty() {
            return items.iter().map(|item| (item, &[][..])).collect();
        }
        found
            .iter()
            .filter_map(|(id, ranges)| {
                items.iter().find(|item| item.id == *id).map(|item| (item, ranges.as_slice()))
            })
            .collect()
    }

    pub fn first_unpinned(&self) -> Option<&Item> {
        self.unpinned_rows().first().map(|row| row.item)
    }

    pub fn first_pinned(&self) -> Option<&Item> {
        self.pinned_rows().first().map(|row| row.item)
    }

    /// Narrows the list to what matches. Returns whether the query changed.
    pub fn set_query(&mut self, query: &str, settings: &Settings) -> bool {
        if self.query == query {
            return false;
        }
        self.query = query.to_string();
        self.refresh_search(settings);
        true
    }

    fn refresh_search(&mut self, settings: &Settings) {
        let find = |items: &[Item]| {
            let titles: Vec<&str> = items.iter().map(|item| item.title.as_str()).collect();
            search::search(&self.query, &titles, settings.search_mode)
                .into_iter()
                .map(|m| (items[m.index].id, m.ranges))
                .collect::<Vec<_>>()
        };
        if self.query.is_empty() {
            self.found_pinned.clear();
            self.found_unpinned.clear();
        } else {
            self.found_pinned = find(&self.pinned);
            self.found_unpinned = find(&self.unpinned);
        }
    }

    /// Records a copy. `change_count` is the pasteboard's count for it.
    ///
    /// A copy that is already in the history moves up and counts once more;
    /// it keeps its first date, its pin and its title. A copy that says it is
    /// an edit of one made this session replaces that one's contents.
    pub fn add(
        &mut self,
        reading: &Reading<'_>,
        application: Option<String>,
        change_count: i64,
        now: i64,
        settings: &Settings,
    ) -> Result<Added> {
        let contents: Vec<Content> = reading.data.iter().map(Content::from).collect();
        let edited = reading.modified().and_then(|count| self.session.get(&count).copied());
        let same = self
            .pinned
            .iter()
            .chain(&self.unpinned)
            .find(|item| item.supersedes(&contents))
            .map(|item| item.id);

        let added = if let Some(id) = same.or(edited).filter(|id| self.get(*id).is_some()) {
            let mut item = self.take(id).expect("the item was just found");
            if edited.is_some() {
                self.store.replace_contents(&mut item, reading.data)?;
            } else if let Some(source) = newer_source(&item, reading.data) {
                // The latest copy says where it came from (HEP-SOURCE-001).
                self.store.set_content(&mut item, source)?;
            }
            item.last_copied_at = now;
            item.number_of_copies += 1;
            if reading.from_hepatis() {
                item.application = application;
            }
            self.store.update(&item)?;
            self.put(item, settings)?;
            Added { id, is_new: false }
        } else {
            let mut item = Item {
                id: 0,
                application,
                first_copied_at: now,
                last_copied_at: now,
                number_of_copies: 1,
                pin: None,
                title: reading.title(settings.show_special_symbols),
                contents: Vec::new(),
                kept_at: None,
            };
            self.store.insert(&mut item, reading.data)?;
            let id = item.id;
            self.put(item, settings)?;
            Added { id, is_new: true }
        };

        self.session.insert(change_count, added.id);
        self.refresh_search(settings);
        Ok(added)
    }

    /// Takes an item out of the lists, leaving it in the store.
    fn take(&mut self, id: i64) -> Option<Item> {
        if let Some(at) = self.unpinned.iter().position(|item| item.id == id) {
            return Some(self.unpinned.remove(at));
        }
        let at = self.pinned.iter().position(|item| item.id == id)?;
        Some(self.pinned.remove(at))
    }

    /// Puts an item where it belongs. An unpinned one first makes room: the
    /// oldest rows over the limit go.
    fn put(&mut self, item: Item, settings: &Settings) -> Result<()> {
        if item.is_pinned() {
            self.pinned.push(item);
            self.order_pins(settings);
            return Ok(());
        }
        self.limit(settings.history_size.saturating_sub(1))?;
        self.unpinned.push(item);
        sort(&mut self.unpinned, settings.sort_by);
        Ok(())
    }

    /// Deletes the unpinned rows from `max` on.
    fn limit(&mut self, max: usize) -> Result<()> {
        while self.unpinned.len() > max {
            let item = self.unpinned.pop().expect("longer than max");
            self.forget(item.id);
            self.store.delete(item.id)?;
        }
        Ok(())
    }

    fn forget(&mut self, id: i64) {
        self.session.retain(|_, item| *item != id);
        self.found_pinned.retain(|(found, _)| *found != id);
        self.found_unpinned.retain(|(found, _)| *found != id);
    }

    fn order_pins(&mut self, settings: &Settings) {
        let place = |item: &Item| {
            let pin = item.pin.as_deref().unwrap_or_default();
            settings.pin_order.iter().position(|p| p == pin).unwrap_or(usize::MAX)
        };
        self.pinned.sort_by_key(place);
    }

    pub fn delete(&mut self, id: i64, settings: &mut Settings) -> Result<()> {
        let Some(item) = self.take(id) else { return Ok(()) };
        if let Some(pin) = &item.pin {
            settings.pin_order.retain(|p| p != pin);
        }
        self.forget(id);
        self.store.delete(id)
    }

    /// Clears the unpinned items.
    pub fn clear(&mut self) -> Result<()> {
        self.unpinned.clear();
        self.found_unpinned.clear();
        let pinned: Vec<i64> = self.pinned.iter().map(|item| item.id).collect();
        self.session.retain(|_, id| pinned.contains(id));
        self.store.delete_unpinned()
    }

    /// Clears everything, pins too.
    pub fn clear_all(&mut self, settings: &mut Settings) -> Result<()> {
        self.pinned.clear();
        self.unpinned.clear();
        self.found_pinned.clear();
        self.found_unpinned.clear();
        self.session.clear();
        settings.pin_order.clear();
        self.store.delete_all()
    }

    /// Pins an item to a key picked from those still free, or unpins it.
    /// `pick` chooses among `n` free keys. The search is cleared.
    pub fn toggle_pin(
        &mut self,
        id: i64,
        settings: &mut Settings,
        pick: &mut dyn FnMut(usize) -> usize,
    ) -> Result<()> {
        let Some(mut item) = self.take(id) else { return Ok(()) };
        match item.pin.take() {
            Some(pin) => settings.pin_order.retain(|p| *p != pin),
            None => {
                let assigned: Vec<&str> =
                    self.pinned.iter().filter_map(|i| i.pin.as_deref()).collect();
                let free = pins::available(settings, &assigned);
                // With every key taken the item is pinned without one.
                let pin = if free.is_empty() {
                    String::new()
                } else {
                    free[pick(free.len()).min(free.len() - 1)].clone()
                };
                if !pin.is_empty() {
                    settings.pin_order.push(pin.clone());
                }
                item.pin = Some(pin);
            }
        }
        self.store.update(&item)?;
        if item.is_pinned() {
            self.pinned.push(item);
            self.order_pins(settings);
        } else {
            // No room is made here: unpinning never evicts.
            self.unpinned.push(item);
            sort(&mut self.unpinned, settings.sort_by);
        }
        self.query.clear();
        self.refresh_search(settings);
        Ok(())
    }

    /// Gives a pinned item another key, or pins an item to a chosen key.
    /// Nothing happens when the key is not offered or another item has it.
    pub fn set_pin(&mut self, id: i64, pin: &str, settings: &mut Settings) -> Result<()> {
        let offered = pins::supported(settings).iter().any(|p| p == pin);
        let taken = self.pinned.iter().any(|i| i.id != id && i.pin.as_deref() == Some(pin));
        if !offered || taken {
            return Ok(());
        }
        let Some(mut item) = self.take(id) else { return Ok(()) };
        match item.pin.replace(pin.to_string()) {
            Some(old) if old == pin => {}
            Some(old) => match settings.pin_order.iter().position(|p| *p == old) {
                Some(at) => settings.pin_order[at] = pin.to_string(),
                None => settings.pin_order.push(pin.to_string()),
            },
            None => settings.pin_order.push(pin.to_string()),
        }
        self.store.update(&item)?;
        self.pinned.push(item);
        self.order_pins(settings);
        self.refresh_search(settings);
        Ok(())
    }

    /// Reorders the pins by a drag. Not while searching: the rows shown are
    /// not all the pins.
    pub fn move_pin(&mut self, from: &[usize], to: usize, settings: &mut Settings) {
        if !self.query.is_empty() {
            return;
        }
        let order: Vec<String> = self.pinned.iter().filter_map(|i| i.pin.clone()).collect();
        settings.pin_order = pins::moved(&order, from, to);
        self.order_pins(settings);
    }

    /// Sets a title found later: the text recognised in an image, or an edit.
    pub fn set_title(&mut self, id: i64, title: &str, settings: &Settings) -> Result<()> {
        let Some(item) = self.get_mut(id) else { return Ok(()) };
        item.title = title.to_string();
        let item = item.clone();
        self.store.update(&item)?;
        self.refresh_search(settings);
        Ok(())
    }

    /// Marks an item kept (HEP-KEEP-*).
    pub fn set_kept(&mut self, id: i64, at: i64) -> Result<()> {
        let Some(item) = self.get_mut(id) else { return Ok(()) };
        item.kept_at = Some(at);
        let item = item.clone();
        self.store.update(&item)
    }

    /// The item copied last, pinned or not; with `since`, only one copied
    /// at or after it.
    pub fn latest_copied(&self, since: Option<i64>) -> Option<&Item> {
        self.pinned
            .iter()
            .chain(&self.unpinned)
            .filter(|item| since.is_none_or(|since| item.last_copied_at >= since))
            .max_by_key(|item| (item.last_copied_at, item.id))
    }

    /// The store, for what the history does not hold in memory: hook runs.
    pub fn store(&self) -> &Store {
        &self.store
    }

    pub fn store_mut(&mut self) -> &mut Store {
        &mut self.store
    }

    /// Replaces an item's contents with plain text, as the item editor
    /// does: every other kind goes, formatting included.
    pub fn set_text(&mut self, id: i64, text: &str, settings: &Settings) -> Result<()> {
        let Some(item) = self.get_mut(id) else { return Ok(()) };
        let mut item = item.clone();
        self.store.replace_contents(&mut item, &[Data::new(pb::STRING, text)])?;
        if let Some(slot) = self.get_mut(id) {
            *slot = item;
        }
        self.refresh_search(settings);
        Ok(())
    }

    /// Sorts again after the order setting changed.
    pub fn resort(&mut self, settings: &Settings) {
        sort(&mut self.unpinned, settings.sort_by);
        self.order_pins(settings);
        self.refresh_search(settings);
    }

    /// Writes the titles again after "show special symbols" changed. Images
    /// keep theirs; so do items whose only text is in a rich format.
    pub fn retitle(&mut self, settings: &Settings) -> Result<()> {
        let ids: Vec<i64> = self
            .pinned
            .iter()
            .chain(&self.unpinned)
            .filter(|item| !item.has_image() && (item.has(pb::STRING) || item.has(pb::FILE_URL)))
            .map(|item| item.id)
            .collect();
        for id in ids {
            let data = self.store.all_data(id)?;
            let title = Reading::plain(&data).title(settings.show_special_symbols);
            if !title.is_empty() {
                self.set_title(id, &title, settings)?;
            }
        }
        Ok(())
    }

    /// Applies a new size limit at once.
    pub fn resize(&mut self, settings: &Settings) -> Result<()> {
        self.limit(settings.history_size)
    }

    /// The whole text of an item, as the preview shows it: the paths of
    /// files, else plain text. Empty when only rich text holds it.
    pub fn preview_text(&self, id: i64) -> Result<String> {
        let data = self.store.all_data(id)?;
        Ok(Reading::plain(&data).previewable_text())
    }

    pub fn data(&self, id: i64, kind: &str) -> Result<Option<Vec<u8>>> {
        self.store.data(id, kind)
    }

    /// What to write back to the pasteboard for an item.
    pub fn data_to_write(&self, id: i64, remove_formatting: bool) -> Result<Vec<Data>> {
        let data = self.store.all_data(id)?;
        let kinds: Vec<&str> = data.iter().map(|d| d.kind.as_str()).collect();
        let keep: Vec<String> =
            pb::kinds_to_write(&kinds, remove_formatting).into_iter().map(String::from).collect();
        Ok(data.into_iter().filter(|d| keep.contains(&d.kind)).collect())
    }

    /// The text beside the menu bar icon: the latest unpinned copy.
    pub fn menu_bar_text(&self) -> String {
        let Some(item) = self.unpinned.first() else { return String::new() };
        let text = self
            .store
            .data(item.id, pb::STRING)
            .ok()
            .flatten()
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .unwrap_or_else(|| item.title.clone());
        item::menu_bar_text(&text)
    }

    pub fn store_size(&self) -> u64 {
        self.store.size().unwrap_or(0)
    }
}

fn pin_key(item: &Item) -> Option<Key> {
    item.pin.as_deref()?.chars().next().map(Key::char)
}

/// Newest, or most copied, first. Ties keep the order they were in.
fn sort(items: &mut [Item], by: SortBy) {
    match by {
        SortBy::LastCopiedAt => items.sort_by_key(|item| std::cmp::Reverse(item.last_copied_at)),
        SortBy::FirstCopiedAt => items.sort_by_key(|item| std::cmp::Reverse(item.first_copied_at)),
        SortBy::NumberOfCopies => {
            items.sort_by_key(|item| std::cmp::Reverse(item.number_of_copies))
        }
    }
}

/// The source a new copy brings, if it differs from the item's.
fn newer_source<'a>(item: &Item, data: &'a [Data]) -> Option<&'a Data> {
    let source = data.iter().find(|d| d.kind == pb::CORPORIS_SOURCE)?;
    let hash = Content::from(source).hash;
    let known = item.contents.iter().any(|c| c.kind == pb::CORPORIS_SOURCE && c.hash == hash);
    (!known).then_some(source)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::SearchMode;

    struct Fixture {
        history: History,
        settings: Settings,
        clock: i64,
    }

    impl Fixture {
        fn new() -> Self {
            let mut settings = Settings::default();
            let history = History::load(Store::in_memory().unwrap(), &mut settings).unwrap();
            Self { history, settings, clock: 0 }
        }

        fn copy_data(&mut self, data: &[Data]) -> Added {
            self.clock += 1;
            self.history
                .add(
                    &Reading::plain(data),
                    Some("app".into()),
                    self.clock,
                    self.clock,
                    &self.settings,
                )
                .unwrap()
        }

        fn copy(&mut self, text: &str) -> Added {
            self.copy_data(&[Data::new(pb::STRING, text)])
        }

        fn titles(&self) -> Vec<&str> {
            self.history.rows(self.settings.pin_to).iter().map(|r| r.item.title.as_str()).collect()
        }

        fn pin(&mut self, id: i64) {
            self.history.toggle_pin(id, &mut self.settings, &mut |_| 0).unwrap();
        }
    }

    #[test]
    fn the_latest_copy_is_on_top() {
        let mut f = Fixture::new();
        f.copy("one");
        f.copy("two");
        assert_eq!(f.titles(), ["two", "one"]);
    }

    #[test]
    fn copying_the_same_thing_again_moves_it_up_and_counts() {
        let mut f = Fixture::new();
        let first = f.copy("one");
        f.copy("two");
        let again = f.copy("one");
        assert_eq!(again, Added { id: first.id, is_new: false });
        assert_eq!(f.titles(), ["one", "two"]);
        let item = f.history.get(first.id).unwrap();
        assert_eq!((item.number_of_copies, item.first_copied_at, item.last_copied_at), (2, 1, 3));
    }

    #[test]
    fn the_same_thing_copied_again_keeps_the_latest_source() {
        let mut f = Fixture::new();
        let source = |url: &str| Data::new(pb::CORPORIS_SOURCE, format!("{{\"url\":\"{url}\"}}"));
        let rich = [Data::new(pb::STRING, "one"), Data::new(pb::RTF, "{one}")];
        let first = f.copy_data(&[rich[0].clone(), rich[1].clone(), source("https://a.org")]);
        let again = f.copy_data(&[rich[0].clone(), source("https://b.org")]);
        assert_eq!(again, Added { id: first.id, is_new: false });
        let kept = f.history.data(first.id, pb::CORPORIS_SOURCE).unwrap().unwrap();
        assert_eq!(kept, source("https://b.org").bytes);
        // Its other formats stay, even those the second copy lacked.
        assert_eq!(f.history.data(first.id, pb::RTF).unwrap().unwrap(), b"{one}");
        let item = f.history.get(first.id).unwrap();
        assert_eq!(item.contents.iter().filter(|c| c.kind == pb::CORPORIS_SOURCE).count(), 1);
        // A copy without a source leaves the last one there.
        f.copy_data(&rich);
        assert_eq!(
            f.history.data(first.id, pb::CORPORIS_SOURCE).unwrap().unwrap(),
            source("https://b.org").bytes
        );
    }

    #[test]
    fn a_copy_with_one_more_format_is_a_new_item() {
        let mut f = Fixture::new();
        f.copy("one");
        let rich = f.copy_data(&[Data::new(pb::STRING, "one"), Data::new(pb::RTF, "{one}")]);
        assert!(rich.is_new);
        // The plain copy is the rich one again: its text is all there.
        let plain = f.copy("one");
        assert!(!plain.is_new);
    }

    #[test]
    fn the_oldest_rows_go_when_the_history_is_full() {
        let mut f = Fixture::new();
        f.settings.history_size = 3;
        for text in ["a", "b", "c", "d"] {
            f.copy(text);
        }
        assert_eq!(f.titles(), ["d", "c", "b"]);
        // A repeat evicts nothing.
        f.copy("b");
        assert_eq!(f.titles(), ["b", "d", "c"]);
    }

    #[test]
    fn pinned_items_do_not_count_towards_the_limit() {
        let mut f = Fixture::new();
        f.settings.history_size = 2;
        let a = f.copy("a");
        f.pin(a.id);
        f.copy("b");
        f.copy("c");
        f.copy("d");
        assert_eq!(f.titles(), ["a", "d", "c"]);
    }

    #[test]
    fn pinning_gives_a_key_and_moves_the_row_to_the_pins() {
        let mut f = Fixture::new();
        let a = f.copy("a");
        f.copy("b");
        f.pin(a.id);
        assert_eq!(f.titles(), ["a", "b"]);
        assert_eq!(f.history.get(a.id).unwrap().pin.as_deref(), Some("b"));
        assert_eq!(f.settings.pin_order, ["b"]);
        assert_eq!(f.history.pinned_rows()[0].key, Some(Key::Char('b')));
        f.settings.pin_to = PinTo::Bottom;
        assert_eq!(f.titles(), ["b", "a"]);
    }

    #[test]
    fn unpinning_puts_the_row_back_by_date() {
        let mut f = Fixture::new();
        let a = f.copy("a");
        f.copy("b");
        f.pin(a.id);
        f.pin(a.id);
        assert_eq!(f.titles(), ["b", "a"]);
        assert!(f.settings.pin_order.is_empty());
    }

    #[test]
    fn a_pinned_copy_made_again_stays_pinned_where_it_is() {
        let mut f = Fixture::new();
        let a = f.copy("a");
        let b = f.copy("b");
        f.pin(a.id);
        f.history.toggle_pin(b.id, &mut f.settings, &mut |_| 0).unwrap();
        f.copy("a");
        assert_eq!(f.titles(), ["a", "b"]);
        assert_eq!(f.history.get(a.id).unwrap().number_of_copies, 2);
    }

    #[test]
    fn pins_keep_the_order_they_were_dragged_into() {
        let mut f = Fixture::new();
        let ids: Vec<i64> = ["a", "b", "c"].iter().map(|t| f.copy(t).id).collect();
        for id in &ids {
            f.pin(*id);
        }
        assert_eq!(f.titles(), ["a", "b", "c"]);
        f.history.move_pin(&[2], 0, &mut f.settings);
        assert_eq!(f.titles(), ["c", "a", "b"]);
    }

    #[test]
    fn the_first_nine_unpinned_rows_carry_digits() {
        let mut f = Fixture::new();
        for n in 0..11 {
            f.copy(&format!("item {n}"));
        }
        let keys: Vec<Option<Key>> = f.history.unpinned_rows().iter().map(|r| r.key).collect();
        assert_eq!(keys[0], Some(Key::Char('1')));
        assert_eq!(keys[8], Some(Key::Char('9')));
        assert_eq!(keys[9], None);
    }

    #[test]
    fn searching_narrows_both_lists_and_renumbers() {
        let mut f = Fixture::new();
        let apple = f.copy("apple pie");
        f.copy("banana");
        f.copy("green apple");
        f.pin(apple.id);
        assert!(f.history.set_query("APPLE", &f.settings));
        assert_eq!(f.titles(), ["apple pie", "green apple"]);
        let rows = f.history.unpinned_rows();
        assert_eq!(rows[0].key, Some(Key::Char('1')));
        assert_eq!(rows[0].highlight, [6..11]);
        assert!(!f.history.set_query("APPLE", &f.settings));
        f.history.set_query("", &f.settings);
        assert_eq!(f.titles(), ["apple pie", "green apple", "banana"]);
    }

    #[test]
    fn a_copy_made_while_searching_joins_the_results_if_it_matches() {
        let mut f = Fixture::new();
        f.copy("apple");
        f.history.set_query("app", &f.settings);
        f.copy("application");
        f.copy("banana");
        assert_eq!(f.titles(), ["application", "apple"]);
    }

    #[test]
    fn fuzzy_results_come_best_first() {
        let mut f = Fixture::new();
        f.settings.search_mode = SearchMode::Fuzzy;
        f.copy("git commit");
        f.copy("a much longer line that mentions git commit somewhere far along");
        f.history.set_query("git commit", &f.settings);
        assert_eq!(f.titles()[0], "git commit");
    }

    #[test]
    fn pinning_clears_the_search() {
        let mut f = Fixture::new();
        let a = f.copy("apple");
        f.copy("banana");
        f.history.set_query("app", &f.settings);
        f.pin(a.id);
        assert_eq!(f.history.query(), "");
        assert_eq!(f.titles(), ["apple", "banana"]);
    }

    #[test]
    fn deleting_and_clearing() {
        let mut f = Fixture::new();
        let a = f.copy("a");
        let b = f.copy("b");
        f.copy("c");
        f.pin(a.id);
        f.history.delete(b.id, &mut f.settings).unwrap();
        assert_eq!(f.titles(), ["a", "c"]);
        f.history.clear().unwrap();
        assert_eq!(f.titles(), ["a"]);
        f.history.clear_all(&mut f.settings).unwrap();
        assert!(f.history.is_empty());
        assert!(f.settings.pin_order.is_empty());
    }

    #[test]
    fn deleting_a_pin_frees_its_key() {
        let mut f = Fixture::new();
        let a = f.copy("a");
        f.pin(a.id);
        f.history.delete(a.id, &mut f.settings).unwrap();
        assert!(f.settings.pin_order.is_empty());
        let b = f.copy("b");
        f.pin(b.id);
        assert_eq!(f.history.get(b.id).unwrap().pin.as_deref(), Some("b"));
    }

    #[test]
    fn an_edit_of_a_copy_from_this_session_replaces_it() {
        let mut f = Fixture::new();
        let first = f.copy("draft");
        let edit = [Data::new(pb::STRING, "final"), Data::new(pb::MODIFIED, "1")];
        let second = f.copy_data(&edit);
        assert_eq!(second, Added { id: first.id, is_new: false });
        assert_eq!(f.history.data(first.id, pb::STRING).unwrap().unwrap(), b"final");
        // The title is the one the item already had.
        assert_eq!(f.titles(), ["draft"]);
    }

    #[test]
    fn what_hepatis_wrote_back_takes_the_app_in_front() {
        let mut f = Fixture::new();
        let a = f.copy("a");
        f.clock += 1;
        let back = [Data::new(pb::STRING, "a"), Data::new(pb::FROM_HEPATIS, "")];
        f.history
            .add(&Reading::plain(&back), Some("other".into()), f.clock, f.clock, &f.settings)
            .unwrap();
        assert_eq!(f.history.get(a.id).unwrap().application.as_deref(), Some("other"));
    }

    #[test]
    fn sorting_by_number_of_copies() {
        let mut f = Fixture::new();
        f.copy("once");
        f.copy("twice");
        f.copy("twice");
        f.copy("last");
        f.settings.sort_by = SortBy::NumberOfCopies;
        f.history.resort(&f.settings);
        assert_eq!(f.titles()[0], "twice");
        f.settings.sort_by = SortBy::FirstCopiedAt;
        f.history.resort(&f.settings);
        assert_eq!(f.titles(), ["last", "twice", "once"]);
    }

    #[test]
    fn the_history_survives_a_restart_and_is_cut_to_size() {
        let dir = std::env::temp_dir().join(format!("hepatis-history-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("history.db");
        let mut settings = Settings::default();
        {
            let mut history = History::load(Store::open(&path).unwrap(), &mut settings).unwrap();
            for (n, text) in ["a", "b", "c"].iter().enumerate() {
                let data = [Data::new(pb::STRING, *text)];
                history.add(&Reading::plain(&data), None, n as i64, n as i64, &settings).unwrap();
            }
            let id = history.rows(PinTo::Top)[2].item.id;
            history.toggle_pin(id, &mut settings, &mut |_| 0).unwrap();
        }
        settings.history_size = 1;
        settings.pin_order = vec!["stale".into()];
        let history = History::load(Store::open(&path).unwrap(), &mut settings).unwrap();
        let titles: Vec<&str> =
            history.rows(PinTo::Top).iter().map(|r| r.item.title.as_str()).collect();
        assert_eq!(titles, ["a", "c"]);
        assert_eq!(settings.pin_order, ["b"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn writing_back_without_formatting_keeps_the_text() {
        let mut f = Fixture::new();
        let a = f.copy_data(&[Data::new(pb::RTF, "{a}"), Data::new(pb::STRING, "a")]);
        assert_eq!(f.history.data_to_write(a.id, true).unwrap(), [Data::new(pb::STRING, "a")]);
        assert_eq!(f.history.data_to_write(a.id, false).unwrap().len(), 2);
    }

    #[test]
    fn titles_follow_the_special_symbols_setting() {
        let mut f = Fixture::new();
        f.copy(" a\tb ");
        assert_eq!(f.titles(), ["·a⇥b·"]);
        f.settings.show_special_symbols = false;
        f.history.retitle(&f.settings).unwrap();
        assert_eq!(f.titles(), ["a\tb"]);
    }

    #[test]
    fn the_menu_bar_shows_the_latest_copy() {
        let mut f = Fixture::new();
        assert_eq!(f.history.menu_bar_text(), "");
        f.copy("first line\nsecond line of text");
        assert_eq!(f.history.menu_bar_text(), "first linesecond lin");
    }
}
