//! The history on disk: one SQLite file.
//!
//! Items and their formats are two tables. The bytes of a format are read
//! only when something asks for them: a write back to the pasteboard, a
//! thumbnail, the preview.

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};
use thiserror::Error;

use crate::item::{Content, Data, Hash, Item};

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
const MIGRATIONS: [&str; 1] = ["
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
"];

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
                "SELECT id, application, first_copied_at, last_copied_at, number_of_copies, pin, title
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
            "INSERT INTO items (application, first_copied_at, last_copied_at, number_of_copies, pin, title)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                item.application,
                item.first_copied_at,
                item.last_copied_at,
                item.number_of_copies,
                item.pin,
                item.title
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
                 number_of_copies = ?5, pin = ?6, title = ?7 WHERE id = ?1",
            params![
                item.id,
                item.application,
                item.first_copied_at,
                item.last_copied_at,
                item.number_of_copies,
                item.pin,
                item.title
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
}
