use std::path::Path;

use rusqlite::Connection;

use crate::error::Result;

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
              content_type INTEGER NOT NULL DEFAULT 0,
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
}
