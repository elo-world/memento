use crate::error::{Error, Result};
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub const DAY_MS: i64 = 86_400_000;

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// Ordered migrations. Index i upgrades schema version i -> i+1 (tracked via PRAGMA user_version).
/// Append new files here; never edit a released one.
const MIGRATIONS: &[&str] = &[
    include_str!("../migrations/001_init.sql"),
    include_str!("../migrations/002_purge_deleted_tasks.sql"),
];

pub struct Db {
    pub(crate) conn: Connection,
}

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        Self::init(Connection::open(path)?)
    }
    pub fn open_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON; PRAGMA synchronous=NORMAL;")?;
        let db = Db { conn };
        db.migrate()?;
        Ok(db)
    }

    pub fn schema_version(&self) -> Result<i64> {
        Ok(self.conn.query_row("PRAGMA user_version", [], |r| r.get(0))?)
    }

    fn migrate(&self) -> Result<()> {
        let current = self.schema_version()?;
        if current > MIGRATIONS.len() as i64 {
            return Err(Error::Other(format!("database schema v{current} is newer than this app")));
        }
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(current as usize) {
            self.atomic(|| {
                self.conn.execute_batch(sql)?;
                self.conn.execute_batch(&format!("PRAGMA user_version={}", i + 1))?;
                Ok(())
            })?;
        }
        Ok(())
    }

    /// Run `f` inside a (nestable) savepoint; roll back on error.
    pub(crate) fn atomic<T>(&self, f: impl FnOnce() -> Result<T>) -> Result<T> {
        self.conn.execute_batch("SAVEPOINT a")?;
        match f() {
            Ok(v) => {
                self.conn.execute_batch("RELEASE a")?;
                Ok(v)
            }
            Err(e) => {
                let _ = self.conn.execute_batch("ROLLBACK TO a; RELEASE a");
                Err(e)
            }
        }
    }

    pub(crate) fn log_event(
        &self,
        kind: &str,
        task_id: Option<i64>,
        session_id: Option<i64>,
        payload: serde_json::Value,
        ts: i64,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO productivity_events (ts,kind,task_id,project_id,session_id,payload)
             VALUES (?1,?2,?3,(SELECT project_id FROM tasks WHERE id=?3),?4,?5)",
            params![ts, kind, task_id, session_id, payload.to_string()],
        )?;
        Ok(())
    }

    pub(crate) fn get_setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM settings WHERE key=?1", [key], |r| r.get(0))
            .optional()?)
    }

    pub(crate) fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO settings (key,value) VALUES (?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![key, value],
        )?;
        Ok(())
    }
}
