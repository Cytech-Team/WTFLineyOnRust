use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, params};

use crate::error::Result;
use crate::models::{Chat, ChatKind, HistoryState, Message};

/// SQLite is the local source of truth for the UI. The schema mirrors the
/// cache-first rules used by Liney but contains only what this client renders.
pub struct Database {
    conn: Connection,
}

impl Database {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let db = Self { conn };
        db.migrate()?;
        Ok(db)
    }

    fn migrate(&self) -> Result<()> {
        self.conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS accounts (
              account_id TEXT PRIMARY KEY,
              display_name TEXT NOT NULL DEFAULT '',
              updated_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS chats (
              account_id TEXT NOT NULL,
              chat_id TEXT NOT NULL,
              kind TEXT NOT NULL,
              name TEXT NOT NULL DEFAULT '',
              avatar_url TEXT,
              preview TEXT NOT NULL DEFAULT '',
              unread INTEGER NOT NULL DEFAULT 0,
              last_message_time INTEGER NOT NULL DEFAULT 0,
              history_state TEXT NOT NULL DEFAULT 'available',
              updated_at INTEGER NOT NULL,
              PRIMARY KEY (account_id, chat_id)
            );
            CREATE TABLE IF NOT EXISTS messages (
              account_id TEXT NOT NULL,
              chat_id TEXT NOT NULL,
              id TEXT NOT NULL,
              sender_id TEXT,
              sender_name TEXT,
              text TEXT NOT NULL DEFAULT '',
              content_type TEXT NOT NULL DEFAULT 'NONE',
              created_time INTEGER NOT NULL,
              is_mine INTEGER NOT NULL DEFAULT 0,
              sent INTEGER NOT NULL DEFAULT 1,
              raw_json TEXT,
              updated_at INTEGER NOT NULL,
              PRIMARY KEY (account_id, chat_id, id)
            );
            CREATE INDEX IF NOT EXISTS messages_chat_created
              ON messages(account_id, chat_id, created_time DESC, id DESC);
            CREATE TABLE IF NOT EXISTS outbox (
              account_id TEXT NOT NULL,
              local_id TEXT NOT NULL,
              chat_id TEXT NOT NULL,
              text TEXT NOT NULL,
              state TEXT NOT NULL DEFAULT 'queued',
              attempts INTEGER NOT NULL DEFAULT 0,
              created_at INTEGER NOT NULL,
              updated_at INTEGER NOT NULL,
              PRIMARY KEY (account_id, local_id)
            );
            CREATE TABLE IF NOT EXISTS media_cache (
              account_id TEXT NOT NULL,
              cache_key TEXT NOT NULL,
              path TEXT NOT NULL,
              size INTEGER NOT NULL,
              accessed_at INTEGER NOT NULL,
              PRIMARY KEY (account_id, cache_key)
            );
            CREATE TABLE IF NOT EXISTS sync_state (
              account_id TEXT NOT NULL,
              key TEXT NOT NULL,
              cursor TEXT,
              status TEXT NOT NULL DEFAULT 'idle',
              error TEXT,
              updated_at INTEGER NOT NULL,
              PRIMARY KEY (account_id, key)
            );
            PRAGMA user_version = 1;
            "#,
        )?;
        Ok(())
    }

    pub fn connection(&self) -> &Connection {
        &self.conn
    }

    pub fn set_account(&self, account_id: &str, display_name: &str, updated_at: i64) -> Result<()> {
        self.conn.execute(
            r#"
            INSERT INTO accounts (account_id, display_name, updated_at)
            VALUES (?1, ?2, ?3)
            ON CONFLICT(account_id) DO UPDATE SET
              display_name = excluded.display_name,
              updated_at = excluded.updated_at
            "#,
            params![account_id, display_name, updated_at],
        )?;
        Ok(())
    }

    pub fn last_account_id(&self) -> Result<Option<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT account_id FROM accounts ORDER BY updated_at DESC LIMIT 1")?;
        let mut rows = stmt.query([])?;
        Ok(rows.next()?.map(|row| row.get(0)).transpose()?)
    }

    pub fn replace_chats(&self, account_id: &str, chats: &[Chat]) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "DELETE FROM chats WHERE account_id = ?1",
            params![account_id],
        )?;
        {
            let mut stmt = tx.prepare(
                r#"
                INSERT INTO chats (
                  account_id, chat_id, kind, name, avatar_url, preview, unread,
                  last_message_time, history_state, updated_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                "#,
            )?;
            let now = now_ms();
            for chat in chats {
                stmt.execute(params![
                    account_id,
                    chat.id,
                    chat.kind.as_str(),
                    chat.name,
                    chat.avatar_url,
                    chat.preview,
                    i64::from(chat.unread),
                    chat.last_message_time,
                    chat.history_state.as_str(),
                    now,
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn load_chats(&self, account_id: &str) -> Result<Vec<Chat>> {
        let mut stmt = self.conn.prepare(
            r#"
            SELECT chat_id, kind, name, avatar_url, preview, unread,
                   last_message_time, history_state
            FROM chats
            WHERE account_id = ?1
            ORDER BY last_message_time DESC, chat_id ASC
            "#,
        )?;
        let rows = stmt.query_map(params![account_id], |row| {
            Ok(Chat {
                id: row.get(0)?,
                kind: ChatKind::from_str(&row.get::<_, String>(1)?),
                name: row.get(2)?,
                avatar_url: row.get(3)?,
                preview: row.get(4)?,
                unread: row.get::<_, i64>(5)?.max(0) as u32,
                last_message_time: row.get(6)?,
                history_state: HistoryState::from_str(&row.get::<_, String>(7)?),
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    pub fn upsert_messages(
        &self,
        account_id: &str,
        chat_id: &str,
        messages: &[Message],
    ) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        {
            let mut stmt = tx.prepare(
                r#"
                INSERT INTO messages (
                  account_id, chat_id, id, sender_id, sender_name, text,
                  content_type, created_time, is_mine, sent, raw_json, updated_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, NULL, ?11)
                ON CONFLICT(account_id, chat_id, id) DO UPDATE SET
                  sender_id = excluded.sender_id,
                  sender_name = excluded.sender_name,
                  text = excluded.text,
                  content_type = excluded.content_type,
                  created_time = excluded.created_time,
                  is_mine = excluded.is_mine,
                  sent = excluded.sent,
                  updated_at = excluded.updated_at
                "#,
            )?;
            let now = now_ms();
            for message in messages {
                stmt.execute(params![
                    account_id,
                    chat_id,
                    message.id,
                    message.sender_id,
                    message.sender_name,
                    message.text,
                    message.content_type,
                    message.created_time,
                    i64::from(message.is_mine),
                    i64::from(message.sent),
                    now,
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// The newest N messages, returned in display order (oldest first).
    pub fn load_messages(
        &self,
        account_id: &str,
        chat_id: &str,
        limit: u32,
    ) -> Result<Vec<Message>> {
        let mut stmt = self.conn.prepare(
            r#"
            SELECT id, sender_id, sender_name, text, content_type, created_time, is_mine, sent
            FROM messages
            WHERE account_id = ?1 AND chat_id = ?2
            ORDER BY created_time DESC, id DESC
            LIMIT ?3
            "#,
        )?;
        let rows = stmt.query_map(params![account_id, chat_id, i64::from(limit)], |row| {
            Ok(Message {
                id: row.get(0)?,
                chat_id: chat_id.to_string(),
                sender_id: row.get(1)?,
                sender_name: row.get(2)?,
                text: row.get(3)?,
                content_type: row.get(4)?,
                created_time: row.get(5)?,
                is_mine: row.get::<_, i64>(6)? != 0,
                sent: row.get::<_, i64>(7)? != 0,
            })
        })?;
        let mut messages = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        messages.reverse();
        Ok(messages)
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    use crate::models::{Chat, ChatKind, HistoryState, Message};

    use super::Database;

    fn temp_db() -> (Database, PathBuf) {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let path = std::env::temp_dir().join(format!("wtf-liney-storage-{stamp}.sqlite3"));
        let db = Database::open(&path).expect("open database");
        (db, path)
    }

    fn chat(id: &str, kind: ChatKind, time: i64) -> Chat {
        Chat {
            id: id.into(),
            kind,
            name: format!("name-{id}"),
            avatar_url: None,
            preview: format!("preview-{id}"),
            unread: 3,
            last_message_time: time,
            history_state: HistoryState::Available,
        }
    }

    fn message(id: &str, chat_id: &str, time: i64) -> Message {
        Message {
            id: id.into(),
            chat_id: chat_id.into(),
            sender_id: Some("u1".into()),
            sender_name: Some("Sender".into()),
            text: format!("text-{id}"),
            content_type: "NONE".into(),
            created_time: time,
            is_mine: false,
            sent: true,
        }
    }

    #[test]
    fn remembers_the_last_account() {
        let (db, path) = temp_db();
        assert_eq!(db.last_account_id().expect("last account"), None);

        db.set_account("u1", "First", 10).expect("set first");
        db.set_account("u2", "Second", 20).expect("set second");

        assert_eq!(
            db.last_account_id().expect("last account").as_deref(),
            Some("u2")
        );
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn replaces_and_loads_chats_in_recency_order() {
        let (db, path) = temp_db();
        db.replace_chats(
            "u1",
            &[
                chat("c-old", ChatKind::Group, 10),
                chat("u-new", ChatKind::Dm, 30),
            ],
        )
        .expect("seed chats");

        db.replace_chats("u1", &[chat("c-only", ChatKind::Group, 20)])
            .expect("replace chats");

        let chats = db.load_chats("u1").expect("load chats");
        assert_eq!(chats.len(), 1);
        assert_eq!(chats[0].id, "c-only");
        assert_eq!(chats[0].kind, ChatKind::Group);
        assert_eq!(chats[0].unread, 3);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn upserts_messages_and_returns_the_newest_page_in_ascending_order() {
        let (db, path) = temp_db();
        db.upsert_messages(
            "u1",
            "c1",
            &[
                message("2", "c1", 20),
                message("1", "c1", 10),
                message("3", "c1", 30),
                message("4", "c1", 40),
            ],
        )
        .expect("insert messages");

        let page = db.load_messages("u1", "c1", 2).expect("load messages");
        assert_eq!(
            page.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
            vec!["3", "4"]
        );
        assert_eq!(page[0].content_type, "NONE");

        let mut edited = message("4", "c1", 40);
        edited.text = "edited".into();
        db.upsert_messages("u1", "c1", &[edited])
            .expect("upsert message");
        let page = db.load_messages("u1", "c1", 10).expect("reload messages");
        assert_eq!(page.last().map(|m| m.text.as_str()), Some("edited"));
        let _ = std::fs::remove_file(path);
    }
}
