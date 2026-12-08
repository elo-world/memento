//! Full-data export / import as one versioned JSON document.
//! Generic and table-driven so new columns are carried automatically; ids are preserved so every relationship
//! (task ↔ project ↔ tags ↔ sessions ↔ presets) survives the round trip. Import is a *replace*, done in one
//! transaction: either everything is restored or nothing changes.
use crate::db::Db;
use crate::error::{Error, Result};
use rusqlite::types::{Value as Sql, ValueRef};
use serde::Serialize;
use serde_json::{json, Map, Value};

pub const FORMAT: i64 = 1;
/// Parents before children (foreign keys); deletion runs in reverse.
const TABLES: &[&str] = &[
    "projects", "tags", "timer_presets", "tasks", "task_tags", "task_schedules", "pomodoro_sessions", "productivity_events",
];

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ImportSummary {
    pub tasks: i64,
    pub projects: i64,
    pub sessions: i64,
}

fn to_sql(v: &Value) -> Result<Sql> {
    Ok(match v {
        Value::Null => Sql::Null,
        Value::Bool(b) => Sql::Integer(*b as i64),
        Value::Number(n) => n.as_i64().map(Sql::Integer).unwrap_or_else(|| Sql::Real(n.as_f64().unwrap_or(0.0))),
        Value::String(s) => Sql::Text(s.clone()),
        _ => return Err(Error::Invalid("unexpected nested value in backup".into())),
    })
}

impl Db {
    fn dump_table(&self, t: &str) -> Result<Vec<Value>> {
        let mut st = self.conn.prepare(&format!("SELECT * FROM {t}"))?;
        let cols: Vec<String> = st.column_names().into_iter().map(String::from).collect();
        let rows = st.query_map([], |r| {
            let mut m = Map::new();
            for (i, c) in cols.iter().enumerate() {
                let v = match r.get_ref(i)? {
                    ValueRef::Integer(n) => json!(n),
                    ValueRef::Real(f) => json!(f),
                    ValueRef::Text(b) => Value::String(String::from_utf8_lossy(b).into_owned()),
                    _ => Value::Null,
                };
                m.insert(c.clone(), v);
            }
            Ok(Value::Object(m))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Everything the user owns: tasks, projects, tags, presets, schedule history, all sessions, the event log, settings.
    /// (The live timer and per-device notification bookkeeping are intentionally not part of a backup.)
    pub fn export_json(&self, now: i64) -> Result<String> {
        let mut data = Map::new();
        for t in TABLES {
            data.insert((*t).to_string(), Value::Array(self.dump_table(t)?));
        }
        let mut st = self.conn.prepare("SELECT key,value FROM settings")?;
        let settings: Map<String, Value> = st
            .query_map([], |r| Ok((r.get::<_, String>(0)?, Value::String(r.get::<_, String>(1)?))))?
            .collect::<rusqlite::Result<_>>()?;
        let doc = json!({
            "app": "memento", "format": FORMAT, "schemaVersion": self.schema_version()?,
            "exportedAt": now, "settings": settings, "data": data,
        });
        serde_json::to_string_pretty(&doc).map_err(|e| Error::Other(e.to_string()))
    }

    fn insert_rows(&self, table: &str, rows: &[Value]) -> Result<()> {
        let mut st = self.conn.prepare(&format!("PRAGMA table_info({table})"))?;
        let cols: Vec<String> = st.query_map([], |r| r.get::<_, String>(1))?.collect::<rusqlite::Result<_>>()?;
        for row in rows {
            let o = row.as_object().ok_or_else(|| Error::Invalid(format!("bad row in {table}")))?;
            // only known columns: a backup from another version can't inject unknown fields
            let present: Vec<&String> = cols.iter().filter(|c| o.contains_key(c.as_str())).collect();
            if present.is_empty() {
                continue;
            }
            let sql = format!(
                "INSERT INTO {table} ({}) VALUES ({})",
                present.iter().map(|c| c.as_str()).collect::<Vec<_>>().join(","),
                vec!["?"; present.len()].join(",")
            );
            let vals = present.iter().map(|c| to_sql(&o[c.as_str()])).collect::<Result<Vec<_>>>()?;
            self.conn.execute(&sql, rusqlite::params_from_iter(vals))?;
        }
        Ok(())
    }

    /// Replace ALL current data with the backup's. Validates the file first; atomic.
    pub fn import_json(&self, json: &str, now: i64) -> Result<ImportSummary> {
        let doc: Value = serde_json::from_str(json).map_err(|e| Error::Invalid(format!("not a valid backup file ({e})")))?;
        if doc["app"] != "memento" || doc["format"].as_i64() != Some(FORMAT) {
            return Err(Error::Invalid("this file is not a Memento backup".into()));
        }
        let (file_v, app_v) = (doc["schemaVersion"].as_i64().unwrap_or(0), self.schema_version()?);
        if file_v > app_v {
            return Err(Error::Invalid(format!("backup comes from a newer Memento (data v{file_v}, this app v{app_v}); update the app first")));
        }
        let data = doc["data"].as_object().ok_or_else(|| Error::Invalid("backup has no data".into()))?;
        let rows = |t: &str| data.get(t).and_then(Value::as_array).cloned().unwrap_or_default();

        self.atomic(|| {
            self.timer_stop(now)?;
            for t in TABLES.iter().rev() {
                self.conn.execute(&format!("DELETE FROM {t}"), [])?;
            }
            self.conn.execute("DELETE FROM settings", [])?;
            for t in TABLES {
                self.insert_rows(t, &rows(t))?;
            }
            if let Some(s) = doc["settings"].as_object() {
                for (k, v) in s {
                    if let Some(v) = v.as_str() {
                        self.set_setting(k, v)?;
                    }
                }
            }
            // the default preset must exist
            if self.get_preset(self.get_settings()?.default_preset_id).is_err() {
                if let Some(p) = self.list_presets()?.first() {
                    self.set_setting("default_preset_id", &p.id.to_string())?;
                }
            }
            self.log_event("data_imported", None, None, json!({"exportedAt": doc["exportedAt"]}), now)?;
            Ok(ImportSummary {
                tasks: rows("tasks").len() as i64,
                projects: rows("projects").len() as i64,
                sessions: rows("pomodoro_sessions").len() as i64,
            })
        })
    }
}
