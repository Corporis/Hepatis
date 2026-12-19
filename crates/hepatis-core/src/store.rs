//! The history on disk: one SQLite file.
//!
//! Items and their formats are two tables. The bytes of a format are read
//! only when something asks for them: a write back to the pasteboard, a
//! thumbnail, the preview.

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};
use thiserror::Error;

use crate::item::{Content, Data, Hash, Item};
use crate::keep::{Outcome, retry_after_ms};

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("database: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("the database is from a newer Hepatis (schema {0})")]
    Newer(i64),
}

pub type Result<T> = std::result::Result<T, StoreError>;

/// Each entry takes the schema one version further. Never edit one that has
/// shipped; add the next.
const MIGRATIONS: [&str; 2] = [
    "
    CREATE TABLE items (
        id               INTEGER PRIMARY KEY AUTOINCREMENT,
        application      TEXT,
        first_copied_at  INTEGER NOT NULL,
        last_copied_at   INTEGER NOT NULL,
        number_of_copies INTEGER NOT NULL,
        pin              TEXT,
        title            TEXT NOT NULL
    );
    CREATE TABLE contents (
        item_id INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE,
        position INTEGER NOT NULL,
        kind    TEXT NOT NULL,
        hash    BLOB NOT NULL,
        data    BLOB NOT NULL,
        PRIMARY KEY (item_id, position)
    );
",
    // Keeping (HEP-KEEP-*): when an item was kept, and each hook run with
    // its own copy of what it sends, so that clearing leaves it.
    "
    ALTER TABLE items ADD COLUMN kept_at INTEGER;
    CREATE TABLE runs (
        id         INTEGER PRIMARY KEY AUTOINCREMENT,
        hook       TEXT NOT NULL,
        title      TEXT NOT NULL,
        payload    BLOB NOT NULL,
        state      TEXT NOT NULL,
        attempts   INTEGER NOT NULL,
        created_at INTEGER NOT NULL,
        next_at    INTEGER NOT NULL,
        message    TEXT
    );
",
];

/// Finished runs kept to be shown; older ones go.
const FINISHED_RUNS_KEPT: i64 = 100;

/// Where a hook run stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunState {
    Waiting,
    Done,
    Failed,
}

impl RunState {
    fn as_str(self) -> &'static str {
        match self {
            RunState::Waiting => "waiting",
            RunState::Done => "done",
            RunState::Failed => "failed",
        }
    }

    fn parse(text: &str) -> RunState {
        match text {
            "done" => RunState::Done,
            "failed" => RunState::Failed,
            _ => RunState::Waiting,
        }
    }
}

/// One hook run for one kept item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub id: i64,
    pub hook: String,
    /// The kept item's title, to say which it was.
    pub title: String,
    pub state: RunState,
    pub attempts: u32,
    pub created_at: i64,
    /// When a waiting run is tried next, Unix milliseconds.
    pub next_at: i64,
    /// The last line a failed hook wrote to its standard error.
    pub message: Option<String>,
}

const RUN_COLUMNS: &str = "id, hook, title, state, attempts, created_at, next_at, message";

fn run_of(row: &rusqlite::Row<'_>) -> rusqlite::Result<Run> {
    Ok(Run {
        id: row.get(0)?,
        hook: row.get(1)?,
        title: row.get(2)?,
        state: RunState::parse(&row.get::<_, String>(3)?),
        attempts: row.get(4)?,
        created_at: row.get(5)?,
        next_at: row.get(6)?,
        message: row.get(7)?,
    })
}

pub struct Store {
    db: Connection,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        Self::prepare(Connection::open(path)?)
    }

    pub fn in_memory() -> Result<Self> {
        Self::prepare(Connection::open_in_memory()?)
    }

    fn prepare(db: Connection) -> Result<Self> {
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "foreign_keys", true)?;
        let mut store = Self { db };
        store.migrate()?;
        Ok(store)
    }

    fn version(&self) -> Result<i64> {
        Ok(self.db.query_row("PRAGMA user_version", [], |row| row.get(0))?)
    }

    fn migrate(&mut self) -> Result<()> {
        let version = self.version()?;
        if version > MIGRATIONS.len() as i64 {
            return Err(StoreError::Newer(version));
        }
        for (index, sql) in MIGRATIONS.iter().enumerate().skip(version as usize) {
            let tx = self.db.transaction()?;
            tx.execute_batch(sql)?;
            tx.pragma_update(None, "user_version", index as i64 + 1)?;
            tx.commit()?;
        }
        Ok(())
    }

    /// Every item, without the bytes of its formats, oldest first.
    pub fn load(&self) -> Result<Vec<Item>> {
        let mut items: Vec<Item> = self
            .db
            .prepare(
                "SELECT id, application, first_copied_at, last_copied_at, number_of_copies, pin, title,
                        kept_at
                 FROM items ORDER BY id",
            )?
            .query_map([], |row| {
                Ok(Item {
                    id: row.get(0)?,
                    application: row.get(1)?,
                    first_copied_at: row.get(2)?,
                    last_copied_at: row.get(3)?,
                    number_of_copies: row.get(4)?,
                    pin: row.get(5)?,
                    title: row.get(6)?,
                    contents: Vec::new(),
                    kept_at: row.get(7)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;

        let mut statement = self.db.prepare(
            "SELECT item_id, kind, hash, length(data) FROM contents ORDER BY item_id, position",
        )?;
        let rows = statement.query_map([], |row| {
            let hash: Hash = row.get(2)?;
            Ok((row.get::<_, i64>(0)?, Content { kind: row.get(1)?, hash, len: row.get(3)? }))
        })?;
        for row in rows {
            let (item_id, content) = row?;
            if let Ok(at) = items.binary_search_by_key(&item_id, |item| item.id) {
                items[at].contents.push(content);
            }
        }
        Ok(items)
    }

    /// Stores a new item with its data and gives it its id.
    pub fn insert(&mut self, item: &mut Item, data: &[Data]) -> Result<()> {
        let tx = self.db.transaction()?;
        tx.execute(
            "INSERT INTO items (application, first_copied_at, last_copied_at, number_of_copies, pin, title,
                                kept_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                item.application,
                item.first_copied_at,
                item.last_copied_at,
                item.number_of_copies,
                item.pin,
                item.title,
                item.kept_at
            ],
        )?;
        item.id = tx.last_insert_rowid();
        write_contents(&tx, item.id, data)?;
        tx.commit()?;
        item.contents = data.iter().map(Content::from).collect();
        Ok(())
    }

    /// Writes an item's own fields; its formats stay as they are.
    pub fn update(&mut self, item: &Item) -> Result<()> {
        self.db.execute(
            "UPDATE items SET application = ?2, first_copied_at = ?3, last_copied_at = ?4,
                 number_of_copies = ?5, pin = ?6, title = ?7, kept_at = ?8 WHERE id = ?1",
            params![
                item.id,
                item.application,
                item.first_copied_at,
                item.last_copied_at,
                item.number_of_copies,
                item.pin,
                item.title,
                item.kept_at
            ],
        )?;
        Ok(())
    }

    /// Replaces an item's formats: it was edited and copied again.
    pub fn replace_contents(&mut self, item: &mut Item, data: &[Data]) -> Result<()> {
        let tx = self.db.transaction()?;
        tx.execute("DELETE FROM contents WHERE item_id = ?1", [item.id])?;
        write_contents(&tx, item.id, data)?;
        tx.commit()?;
        item.contents = data.iter().map(Content::from).collect();
        Ok(())
    }

    /// Puts `data` in place of the item's format of its kind, or after the
    /// others if it has none. The rest stays as it is.
    pub fn set_content(&mut self, item: &mut Item, data: &Data) -> Result<()> {
        let tx = self.db.transaction()?;
        let position: i64 = tx.query_row(
            "SELECT coalesce(
               (SELECT position FROM contents WHERE item_id = ?1 AND kind = ?2),
               (SELECT coalesce(max(position) + 1, 0) FROM contents WHERE item_id = ?1))",
            params![item.id, data.kind],
            |row| row.get(0),
        )?;
        tx.execute(
            "DELETE FROM contents WHERE item_id = ?1 AND kind = ?2",
            params![item.id, data.kind],
        )?;
        let hash = crate::item::hash(&data.bytes);
        tx.execute(
            "INSERT INTO contents (item_id, position, kind, hash, data) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![item.id, position, data.kind, hash, data.bytes],
        )?;
        tx.commit()?;
        let content = Content::from(data);
        match item.contents.iter_mut().find(|c| c.kind == data.kind) {
            Some(mine) => *mine = content,
            None => item.contents.push(content),
        }
        Ok(())
    }

    pub fn delete(&mut self, id: i64) -> Result<()> {
        self.db.execute("DELETE FROM items WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn delete_unpinned(&mut self) -> Result<()> {
        self.db.execute("DELETE FROM items WHERE pin IS NULL", [])?;
        Ok(())
    }

    pub fn delete_all(&mut self) -> Result<()> {
        self.db.execute("DELETE FROM items", [])?;
        Ok(())
    }

    /// The bytes of one format of an item.
    pub fn data(&self, item_id: i64, kind: &str) -> Result<Option<Vec<u8>>> {
        Ok(self
            .db
            .query_row(
                "SELECT data FROM contents WHERE item_id = ?1 AND kind = ?2 ORDER BY position LIMIT 1",
                params![item_id, kind],
                |row| row.get(0),
            )
            .optional()?)
    }

    /// Every format of an item, in the order it was copied.
    pub fn all_data(&self, item_id: i64) -> Result<Vec<Data>> {
        let mut statement = self
            .db
            .prepare("SELECT kind, data FROM contents WHERE item_id = ?1 ORDER BY position")?;
        let rows = statement
            .query_map([item_id], |row| Ok(Data { kind: row.get(0)?, bytes: row.get(1)? }))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    // Hook runs (spec/hooks.md). The history never reads them.

    /// A run that waits to be tried now, carrying what it sends.
    pub fn add_run(&mut self, hook: &str, title: &str, payload: &[u8], now: i64) -> Result<i64> {
        self.db.execute(
            "INSERT INTO runs (hook, title, payload, state, attempts, created_at, next_at)
             VALUES (?1, ?2, ?3, 'waiting', 0, ?4, ?4)",
            params![hook, title, payload, now],
        )?;
        Ok(self.db.last_insert_rowid())
    }

    /// The waiting runs whose time has come, oldest first, with what they send.
    pub fn due_runs(&self, now: i64) -> Result<Vec<(Run, Vec<u8>)>> {
        let sql = format!(
            "SELECT {RUN_COLUMNS}, payload FROM runs
             WHERE state = 'waiting' AND next_at <= ?1 ORDER BY id"
        );
        let mut statement = self.db.prepare(&sql)?;
        let rows = statement.query_map([now], |row| Ok((run_of(row)?, row.get(8)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// When the next waiting run is due, if any.
    pub fn next_run_at(&self) -> Result<Option<i64>> {
        Ok(self.db.query_row(
            "SELECT min(next_at) FROM runs WHERE state = 'waiting'",
            [],
            |row| row.get(0),
        )?)
    }

    /// Records how a run ended. A finished run lets go of what it sent.
    pub fn finish_run(&mut self, id: i64, outcome: &Outcome, now: i64) -> Result<()> {
        let attempts: u32 =
            self.db.query_row("SELECT attempts FROM runs WHERE id = ?1", [id], |row| row.get(0))?;
        let attempts = attempts + 1;
        match outcome {
            Outcome::Done => self.db.execute(
                "UPDATE runs SET state = 'done', attempts = ?2, payload = x'', message = NULL
                 WHERE id = ?1",
                params![id, attempts],
            )?,
            Outcome::Retry => self.db.execute(
                "UPDATE runs SET attempts = ?2, next_at = ?3 WHERE id = ?1",
                params![id, attempts, now + retry_after_ms(attempts)],
            )?,
            Outcome::Failed(message) => self.db.execute(
                "UPDATE runs SET state = 'failed', attempts = ?2, message = ?3 WHERE id = ?1",
                params![id, attempts, message],
            )?,
        };
        self.db.execute(
            "DELETE FROM runs WHERE state = 'done' AND id NOT IN
               (SELECT id FROM runs WHERE state = 'done' ORDER BY id DESC LIMIT ?1)",
            [FINISHED_RUNS_KEPT],
        )?;
        Ok(())
    }

    /// The latest runs, newest first.
    pub fn runs(&self, limit: usize) -> Result<Vec<Run>> {
        let sql = format!("SELECT {RUN_COLUMNS} FROM runs ORDER BY id DESC LIMIT ?1");
        let mut statement = self.db.prepare(&sql)?;
        let rows = statement.query_map([limit as i64], run_of)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// A failed or waiting run is tried again now.
    pub fn retry_run(&mut self, id: i64, now: i64) -> Result<()> {
        self.db.execute(
            "UPDATE runs SET state = ?2, next_at = ?3 WHERE id = ?1 AND state != 'done'",
            params![id, RunState::Waiting.as_str(), now],
        )?;
        Ok(())
    }

    pub fn discard_run(&mut self, id: i64) -> Result<()> {
        self.db.execute("DELETE FROM runs WHERE id = ?1", [id])?;
        Ok(())
    }

    /// The file's size as the Storage pane shows it, in bytes.
    pub fn size(&self) -> Result<u64> {
        let pages: u64 = self.db.query_row("PRAGMA page_count", [], |row| row.get(0))?;
        let page: u64 = self.db.query_row("PRAGMA page_size", [], |row| row.get(0))?;
        Ok(pages * page)
    }
}

fn write_contents(tx: &rusqlite::Transaction<'_>, item_id: i64, data: &[Data]) -> Result<()> {
    let mut statement = tx.prepare(
        "INSERT INTO contents (item_id, position, kind, hash, data) VALUES (?1, ?2, ?3, ?4, ?5)",
    )?;
    for (position, one) in data.iter().enumerate() {
        let hash = crate::item::hash(&one.bytes);
        statement.execute(params![item_id, position as i64, one.kind, hash, one.bytes])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pasteboard as pb;

    fn new_item(title: &str) -> Item {
        Item {
            id: 0,
            application: Some("com.apple.TextEdit".into()),
            first_copied_at: 10,
            last_copied_at: 20,
            number_of_copies: 1,
            pin: None,
            title: title.into(),
            contents: Vec::new(),
            kept_at: None,
        }
    }

    #[test]
    fn an_item_comes_back_as_it_went_in() {
        let mut store = Store::in_memory().unwrap();
        let mut item = new_item("hello");
        let data = [Data::new(pb::STRING, "hello"), Data::new(pb::RTF, "{hello}")];
        store.insert(&mut item, &data).unwrap();
        assert!(item.id > 0);
        assert_eq!(store.load().unwrap(), [item.clone()]);
        assert_eq!(store.data(item.id, pb::RTF).unwrap().unwrap(), b"{hello}");
        assert_eq!(store.data(item.id, pb::PNG).unwrap(), None);
        assert_eq!(store.all_data(item.id).unwrap(), data);
    }

    #[test]
    fn updating_writes_the_fields_and_keeps_the_formats() {
        let mut store = Store::in_memory().unwrap();
        let mut item = new_item("a");
        store.insert(&mut item, &[Data::new(pb::STRING, "a")]).unwrap();
        item.pin = Some("b".into());
        item.number_of_copies = 3;
        item.title = "A".into();
        store.update(&item).unwrap();
        assert_eq!(store.load().unwrap(), [item]);
    }

    #[test]
    fn deleting_an_item_deletes_its_formats() {
        let mut store = Store::in_memory().unwrap();
        let mut item = new_item("a");
        store.insert(&mut item, &[Data::new(pb::STRING, "a")]).unwrap();
        store.delete(item.id).unwrap();
        assert!(store.load().unwrap().is_empty());
        assert_eq!(store.data(item.id, pb::STRING).unwrap(), None);
    }

    #[test]
    fn clearing_keeps_pins_unless_asked_for_all() {
        let mut store = Store::in_memory().unwrap();
        let mut plain = new_item("plain");
        let mut pinned = new_item("pinned");
        pinned.pin = Some("b".into());
        store.insert(&mut plain, &[Data::new(pb::STRING, "plain")]).unwrap();
        store.insert(&mut pinned, &[Data::new(pb::STRING, "pinned")]).unwrap();
        store.delete_unpinned().unwrap();
        assert_eq!(store.load().unwrap(), [pinned]);
        store.delete_all().unwrap();
        assert!(store.load().unwrap().is_empty());
    }

    #[test]
    fn replacing_formats() {
        let mut store = Store::in_memory().unwrap();
        let mut item = new_item("a");
        store.insert(&mut item, &[Data::new(pb::STRING, "a"), Data::new(pb::RTF, "{a}")]).unwrap();
        store.replace_contents(&mut item, &[Data::new(pb::STRING, "ab")]).unwrap();
        assert_eq!(item.kinds(), [pb::STRING]);
        assert_eq!(store.all_data(item.id).unwrap(), [Data::new(pb::STRING, "ab")]);
    }

    #[test]
    fn a_file_is_migrated_once_and_reopens() {
        let dir = std::env::temp_dir().join(format!("hepatis-store-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("history.db");
        {
            let mut store = Store::open(&path).unwrap();
            store.insert(&mut new_item("kept"), &[Data::new(pb::STRING, "kept")]).unwrap();
            assert_eq!(store.version().unwrap(), MIGRATIONS.len() as i64);
        }
        let store = Store::open(&path).unwrap();
        assert_eq!(store.load().unwrap().len(), 1);
        assert!(store.size().unwrap() > 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_database_from_the_future_is_refused() {
        let db = Connection::open_in_memory().unwrap();
        db.pragma_update(None, "user_version", 99).unwrap();
        assert!(matches!(Store::prepare(db), Err(StoreError::Newer(99))));
    }

    #[test]
    fn a_history_from_before_keeping_gains_it() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(MIGRATIONS[0]).unwrap();
        db.pragma_update(None, "user_version", 1).unwrap();
        db.execute(
            "INSERT INTO items (application, first_copied_at, last_copied_at, number_of_copies, title)
             VALUES (NULL, 1, 2, 1, 'old')",
            [],
        )
        .unwrap();
        let store = Store::prepare(db).unwrap();
        let items = store.load().unwrap();
        assert_eq!(items[0].title, "old");
        assert_eq!(items[0].kept_at, None);
        assert!(store.runs(10).unwrap().is_empty());
    }

    #[test]
    fn the_kept_time_is_stored() {
        let mut store = Store::in_memory().unwrap();
        let mut item = new_item("a");
        store.insert(&mut item, &[Data::new(pb::STRING, "a")]).unwrap();
        item.kept_at = Some(42);
        store.update(&item).unwrap();
        assert_eq!(store.load().unwrap()[0].kept_at, Some(42));
    }

    #[test]
    fn a_run_waits_until_it_is_done() {
        let mut store = Store::in_memory().unwrap();
        let id = store.add_run("cerebri", "a title", b"{}", 1_000).unwrap();
        assert_eq!(store.next_run_at().unwrap(), Some(1_000));
        let due = store.due_runs(1_000).unwrap();
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].0.hook, "cerebri");
        assert_eq!(due[0].0.state, RunState::Waiting);
        assert_eq!(due[0].1, b"{}");
        assert!(store.due_runs(999).unwrap().is_empty());

        store.finish_run(id, &Outcome::Done, 1_100).unwrap();
        let run = &store.runs(10).unwrap()[0];
        assert_eq!((run.state, run.attempts), (RunState::Done, 1));
        assert!(store.due_runs(i64::MAX).unwrap().is_empty());
        assert_eq!(store.next_run_at().unwrap(), None);
    }

    #[test]
    fn a_run_that_asks_is_tried_again_later() {
        let mut store = Store::in_memory().unwrap();
        let id = store.add_run("h", "t", b"x", 0).unwrap();
        store.finish_run(id, &Outcome::Retry, 5_000).unwrap();
        assert_eq!(store.next_run_at().unwrap(), Some(15_000));
        store.finish_run(id, &Outcome::Retry, 15_000).unwrap();
        assert_eq!(store.next_run_at().unwrap(), Some(45_000));
        let (run, payload) = store.due_runs(45_000).unwrap().remove(0);
        assert_eq!((run.attempts, payload), (2, b"x".to_vec()));
    }

    #[test]
    fn a_failed_run_says_why_and_can_be_tried_again_or_discarded() {
        let mut store = Store::in_memory().unwrap();
        let id = store.add_run("h", "t", b"x", 0).unwrap();
        store.finish_run(id, &Outcome::Failed("no token".into()), 10).unwrap();
        let run = store.runs(10).unwrap().remove(0);
        assert_eq!(run.state, RunState::Failed);
        assert_eq!(run.message.as_deref(), Some("no token"));
        assert!(store.due_runs(i64::MAX).unwrap().is_empty());
        store.retry_run(id, 20).unwrap();
        assert_eq!(store.due_runs(20).unwrap()[0].1, b"x");
        store.discard_run(id).unwrap();
        assert!(store.runs(10).unwrap().is_empty());
    }

    #[test]
    fn clearing_the_history_leaves_the_runs() {
        let mut store = Store::in_memory().unwrap();
        store.add_run("h", "t", b"x", 0).unwrap();
        store.delete_all().unwrap();
        assert_eq!(store.due_runs(0).unwrap().len(), 1);
    }

    #[test]
    fn only_the_latest_finished_runs_are_kept() {
        let mut store = Store::in_memory().unwrap();
        for n in 0..(FINISHED_RUNS_KEPT + 5) {
            let id = store.add_run("h", &n.to_string(), b"x", 0).unwrap();
            store.finish_run(id, &Outcome::Done, 0).unwrap();
        }
        let runs = store.runs(1000).unwrap();
        assert_eq!(runs.len() as i64, FINISHED_RUNS_KEPT);
        assert_eq!(runs[0].title, (FINISHED_RUNS_KEPT + 4).to_string());
    }
}
