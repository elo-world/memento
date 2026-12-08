use crate::db::Db;
use crate::error::{Error, Result};
use crate::models::*;
use rusqlite::{params, OptionalExtension, Row};
use serde_json::json;

const SELECT: &str = "SELECT t.id,t.title,t.description,t.project_id,p.name,t.preset_id,t.priority,
  t.estimated_pomodoros,t.scheduled_at,t.due_at,t.status,t.created_at,t.completed_at,
  (SELECT group_concat(g.name, char(31)) FROM task_tags tt JOIN tags g ON g.id=tt.tag_id WHERE tt.task_id=t.id),
  COALESCE((SELECT SUM(s.active_ms) FROM pomodoro_sessions s WHERE s.task_id=t.id AND s.kind='work'),0),
  (SELECT COUNT(*) FROM pomodoro_sessions s WHERE s.task_id=t.id AND s.kind='work' AND s.counted=1)
  FROM tasks t LEFT JOIN projects p ON p.id=t.project_id AND p.deleted_at IS NULL ";

fn map_task(r: &Row) -> rusqlite::Result<Task> {
    let tags: Option<String> = r.get(13)?;
    let mut tags: Vec<String> = tags.map(|s| s.split('\u{1f}').map(String::from).collect()).unwrap_or_default();
    tags.sort_by_key(|t| t.to_lowercase());
    Ok(Task {
        id: r.get(0)?,
        title: r.get(1)?,
        description: r.get(2)?,
        project_id: r.get(3)?,
        project_name: r.get(4)?,
        preset_id: r.get(5)?,
        priority: r.get(6)?,
        estimated_pomodoros: r.get(7)?,
        scheduled_at: r.get(8)?,
        due_at: r.get(9)?,
        status: r.get(10)?,
        created_at: r.get(11)?,
        completed_at: r.get(12)?,
        tags,
        spent_ms: r.get(14)?,
        completed_pomodoros: r.get(15)?,
    })
}

fn validate(i: &TaskInput) -> Result<()> {
    if i.title.trim().is_empty() {
        return Err(Error::Invalid("title is required".into()));
    }
    if !(0..=3).contains(&i.priority) {
        return Err(Error::Invalid("priority must be 0-3".into()));
    }
    if i.estimated_pomodoros.map_or(false, |n| n < 1) {
        return Err(Error::Invalid("estimate must be at least 1".into()));
    }
    Ok(())
}

impl Db {
    pub fn get_task(&self, id: i64) -> Result<Task> {
        self.conn
            .query_row(&format!("{SELECT} WHERE t.id=?1 AND t.deleted_at IS NULL"), [id], map_task)
            .optional()?
            .ok_or_else(|| Error::NotFound(format!("task {id}")))
    }

    /// All non-deleted tasks. Grouping/filtering/sorting is done by the UI (local data set).
    pub fn list_tasks(&self) -> Result<Vec<Task>> {
        let mut st = self.conn.prepare(&format!("{SELECT} WHERE t.deleted_at IS NULL ORDER BY t.created_at DESC"))?;
        let rows = st.query_map([], map_task)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn list_tags(&self) -> Result<Vec<String>> {
        let mut st = self.conn.prepare(
            "SELECT DISTINCT g.name FROM tags g JOIN task_tags tt ON tt.tag_id=g.id
             JOIN tasks t ON t.id=tt.task_id AND t.deleted_at IS NULL ORDER BY g.name",
        )?;
        let rows = st.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    fn set_tags(&self, task_id: i64, tags: &[String]) -> Result<()> {
        self.conn.execute("DELETE FROM task_tags WHERE task_id=?1", [task_id])?;
        let mut seen: Vec<String> = vec![];
        for t in tags {
            let t = t.trim().trim_start_matches('#').trim();
            if t.is_empty() || seen.iter().any(|s| s.eq_ignore_ascii_case(t)) {
                continue;
            }
            seen.push(t.to_string());
            self.conn.execute("INSERT OR IGNORE INTO tags (name) VALUES (?1)", [t])?;
            self.conn.execute(
                "INSERT OR IGNORE INTO task_tags (task_id,tag_id) SELECT ?1,id FROM tags WHERE name=?2",
                params![task_id, t],
            )?;
        }
        Ok(())
    }

    fn log_schedule(&self, task_id: i64, at: Option<i64>, reason: &str, now: i64) -> Result<()> {
        self.conn.execute(
            "INSERT INTO task_schedules (task_id,scheduled_at,set_at,reason) VALUES (?1,?2,?3,?4)",
            params![task_id, at, now, reason],
        )?;
        Ok(())
    }

    pub fn create_task(&self, i: &TaskInput, now: i64) -> Result<Task> {
        validate(i)?;
        self.atomic(|| {
            self.conn.execute(
                "INSERT INTO tasks (title,description,project_id,preset_id,priority,estimated_pomodoros,
                 scheduled_at,due_at,created_at,updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?9)",
                params![
                    i.title.trim(),
                    i.description,
                    i.project_id,
                    i.preset_id,
                    i.priority,
                    i.estimated_pomodoros,
                    i.scheduled_at,
                    i.due_at,
                    now
                ],
            )?;
            let id = self.conn.last_insert_rowid();
            self.set_tags(id, &i.tags)?;
            if i.scheduled_at.is_some() {
                self.log_schedule(id, i.scheduled_at, "created", now)?;
            }
            self.log_event("task_created", Some(id), None, json!({"title": i.title.trim()}), now)?;
            self.get_task(id)
        })
    }

    pub fn update_task(&self, id: i64, i: &TaskInput, now: i64) -> Result<Task> {
        validate(i)?;
        self.atomic(|| {
            let old = self.get_task(id)?;
            self.conn.execute(
                "UPDATE tasks SET title=?2,description=?3,project_id=?4,preset_id=?5,priority=?6,
                 estimated_pomodoros=?7,scheduled_at=?8,due_at=?9,updated_at=?10 WHERE id=?1",
                params![
                    id,
                    i.title.trim(),
                    i.description,
                    i.project_id,
                    i.preset_id,
                    i.priority,
                    i.estimated_pomodoros,
                    i.scheduled_at,
                    i.due_at,
                    now
                ],
            )?;
            self.set_tags(id, &i.tags)?;
            if old.scheduled_at != i.scheduled_at {
                self.log_schedule(id, i.scheduled_at, "edited", now)?;
            }
            self.log_event("task_updated", Some(id), None, json!({}), now)?;
            self.get_task(id)
        })
    }

    pub fn reschedule_task(&self, id: i64, at: Option<i64>, now: i64) -> Result<Task> {
        self.atomic(|| {
            let old = self.get_task(id)?;
            self.conn
                .execute("UPDATE tasks SET scheduled_at=?2,updated_at=?3 WHERE id=?1", params![id, at, now])?;
            self.log_schedule(id, at, "rescheduled", now)?;
            self.log_event("task_rescheduled", Some(id), None, json!({"from": old.scheduled_at, "to": at}), now)?;
            self.get_task(id)
        })
    }

    /// Permanently delete a task together with its sessions, schedule history and events,
    /// so it also disappears from every statistic. (Stops the timer if it was running on this task.)
    pub fn delete_task(&self, id: i64, now: i64) -> Result<()> {
        self.atomic(|| {
            self.get_task(id)?;
            if self.timer_state()?.task_id == Some(id) {
                self.timer_stop(now)?;
            }
            for q in [
                "DELETE FROM pomodoro_sessions WHERE task_id=?1",
                "DELETE FROM productivity_events WHERE task_id=?1",
                "DELETE FROM task_schedules WHERE task_id=?1",
                "DELETE FROM task_tags WHERE task_id=?1",
                "DELETE FROM tasks WHERE id=?1",
            ] {
                self.conn.execute(q, [id])?;
            }
            Ok(())
        })
    }

    /// Complete or reopen a task. Completing while its work phase is live ends that phase
    /// (counted as a pomodoro if it ran at all) and moves the timer to the break; tracked time is never discarded.
    pub fn set_task_done(&self, id: i64, done: bool, now: i64) -> Result<Task> {
        self.atomic(|| {
            self.get_task(id)?;
            if done {
                self.conn.execute(
                    "UPDATE tasks SET status='done',completed_at=?2,updated_at=?2 WHERE id=?1",
                    params![id, now],
                )?;
                let t = self.timer_state()?;
                if t.task_id == Some(id) && t.phase == Phase::Work && t.status != TimerStatus::Idle {
                    if t.elapsed_at(now) >= 1000 {
                        self.timer_finish_early(now)?;
                    } else {
                        self.timer_stop(now)?;
                    }
                }
                self.log_event("task_completed", Some(id), None, json!({}), now)?;
            } else {
                self.conn.execute(
                    "UPDATE tasks SET status='open',completed_at=NULL,updated_at=?2 WHERE id=?1",
                    params![id, now],
                )?;
                self.log_event("task_reopened", Some(id), None, json!({}), now)?;
            }
            self.get_task(id)
        })
    }
}
