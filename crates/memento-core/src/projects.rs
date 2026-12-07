//! Projects and timer presets (small CRUD sets).
use crate::db::Db;
use crate::error::{Error, Result};
use crate::models::*;
use rusqlite::{params, OptionalExtension, Row};
use serde_json::json;

const PROJECT_SELECT: &str = "SELECT p.id,p.name,p.description,p.color,
  COALESCE((SELECT SUM(s.active_ms) FROM pomodoro_sessions s JOIN tasks t ON t.id=s.task_id
            WHERE t.project_id=p.id AND s.kind='work'),0),
  (SELECT COUNT(*) FROM tasks t WHERE t.project_id=p.id AND t.deleted_at IS NULL AND t.status='open'),
  (SELECT COUNT(*) FROM tasks t WHERE t.project_id=p.id AND t.deleted_at IS NULL AND t.status='done')
  FROM projects p ";

fn map_project(r: &Row) -> rusqlite::Result<Project> {
    Ok(Project {
        id: r.get(0)?,
        name: r.get(1)?,
        description: r.get(2)?,
        color: r.get(3)?,
        total_ms: r.get(4)?,
        open_tasks: r.get(5)?,
        done_tasks: r.get(6)?,
    })
}

fn map_preset(r: &Row) -> rusqlite::Result<Preset> {
    Ok(Preset {
        id: r.get(0)?,
        name: r.get(1)?,
        work_min: r.get(2)?,
        rest_min: r.get(3)?,
        long_rest_min: r.get(4)?,
        sessions_before_long: r.get(5)?,
        builtin: r.get::<_, i64>(6)? == 1,
    })
}
const PRESET_SELECT: &str =
    "SELECT id,name,work_min,rest_min,long_rest_min,sessions_before_long,builtin FROM timer_presets ";

impl Db {
    // ---- projects ----
    pub fn list_projects(&self) -> Result<Vec<Project>> {
        let mut st = self.conn.prepare(&format!("{PROJECT_SELECT} WHERE p.deleted_at IS NULL ORDER BY p.name COLLATE NOCASE"))?;
        let rows = st.query_map([], map_project)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn get_project(&self, id: i64) -> Result<Project> {
        self.conn
            .query_row(&format!("{PROJECT_SELECT} WHERE p.id=?1 AND p.deleted_at IS NULL"), [id], map_project)
            .optional()?
            .ok_or_else(|| Error::NotFound(format!("project {id}")))
    }

    pub fn create_project(&self, i: &ProjectInput, now: i64) -> Result<Project> {
        if i.name.trim().is_empty() {
            return Err(Error::Invalid("name is required".into()));
        }
        self.atomic(|| {
            self.conn.execute(
                "INSERT INTO projects (name,description,color,created_at) VALUES (?1,?2,COALESCE(?3,'#5E8B72'),?4)",
                params![i.name.trim(), i.description, i.color, now],
            )?;
            self.get_project(self.conn.last_insert_rowid())
        })
    }

    pub fn update_project(&self, id: i64, i: &ProjectInput) -> Result<Project> {
        if i.name.trim().is_empty() {
            return Err(Error::Invalid("name is required".into()));
        }
        self.get_project(id)?;
        self.conn.execute(
            "UPDATE projects SET name=?2,description=?3,color=COALESCE(?4,color) WHERE id=?1",
            params![id, i.name.trim(), i.description, i.color],
        )?;
        self.get_project(id)
    }

    /// Soft delete; its tasks are detached (time stays recorded on the tasks/sessions).
    pub fn delete_project(&self, id: i64, now: i64) -> Result<()> {
        self.atomic(|| {
            self.get_project(id)?;
            self.conn.execute("UPDATE tasks SET project_id=NULL,updated_at=?2 WHERE project_id=?1", params![id, now])?;
            self.conn.execute("UPDATE projects SET deleted_at=?2 WHERE id=?1", params![id, now])?;
            self.log_event("project_deleted", None, None, json!({"projectId": id}), now)
        })
    }

    // ---- presets ----
    pub fn list_presets(&self) -> Result<Vec<Preset>> {
        let mut st = self.conn.prepare(&format!("{PRESET_SELECT} WHERE deleted_at IS NULL ORDER BY builtin DESC, id"))?;
        let rows = st.query_map([], map_preset)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn get_preset(&self, id: i64) -> Result<Preset> {
        self.conn
            .query_row(&format!("{PRESET_SELECT} WHERE id=?1 AND deleted_at IS NULL"), [id], map_preset)
            .optional()?
            .ok_or_else(|| Error::NotFound(format!("preset {id}")))
    }

    fn validate_preset(i: &PresetInput) -> Result<()> {
        if i.name.trim().is_empty() {
            return Err(Error::Invalid("name is required".into()));
        }
        if !(1..=600).contains(&i.work_min) || !(1..=600).contains(&i.rest_min) {
            return Err(Error::Invalid("durations must be 1-600 minutes".into()));
        }
        if !(0..=600).contains(&i.long_rest_min) || !(1..=50).contains(&i.sessions_before_long) {
            return Err(Error::Invalid("invalid long break settings".into()));
        }
        Ok(())
    }

    pub fn create_preset(&self, i: &PresetInput, now: i64) -> Result<Preset> {
        Self::validate_preset(i)?;
        self.conn.execute(
            "INSERT INTO timer_presets (name,work_min,rest_min,long_rest_min,sessions_before_long,created_at)
             VALUES (?1,?2,?3,?4,?5,?6)",
            params![i.name.trim(), i.work_min, i.rest_min, i.long_rest_min, i.sessions_before_long, now],
        )?;
        self.get_preset(self.conn.last_insert_rowid())
    }

    /// Editing a preset affects future sessions only; a running timer keeps its snapshot.
    pub fn update_preset(&self, id: i64, i: &PresetInput) -> Result<Preset> {
        Self::validate_preset(i)?;
        self.get_preset(id)?;
        self.conn.execute(
            "UPDATE timer_presets SET name=?2,work_min=?3,rest_min=?4,long_rest_min=?5,sessions_before_long=?6 WHERE id=?1",
            params![id, i.name.trim(), i.work_min, i.rest_min, i.long_rest_min, i.sessions_before_long],
        )?;
        self.get_preset(id)
    }

    pub fn delete_preset(&self, id: i64, now: i64) -> Result<()> {
        self.atomic(|| {
            let p = self.get_preset(id)?;
            if p.builtin {
                return Err(Error::Invalid("built-in presets cannot be deleted".into()));
            }
            if self.get_settings()?.default_preset_id == id {
                return Err(Error::Invalid("choose another default preset first".into()));
            }
            self.conn.execute("UPDATE tasks SET preset_id=NULL WHERE preset_id=?1", [id])?;
            self.conn.execute("UPDATE timer_presets SET deleted_at=?2 WHERE id=?1", params![id, now])?;
            Ok(())
        })
    }

    /// Preset for a task: its own, else the default, else the first available.
    pub(crate) fn preset_for_task(&self, preset_id: Option<i64>) -> Result<Preset> {
        if let Some(id) = preset_id {
            if let Ok(p) = self.get_preset(id) {
                return Ok(p);
            }
        }
        if let Ok(p) = self.get_preset(self.get_settings()?.default_preset_id) {
            return Ok(p);
        }
        self.list_presets()?.into_iter().next().ok_or_else(|| Error::NotFound("no presets".into()))
    }
}
