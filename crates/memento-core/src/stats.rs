//! Statistics, derived exclusively from recorded sessions/tasks (no estimates).
//! Session time is attributed to the day (and week) the session *started*.
use crate::db::{Db, DAY_MS};
use crate::error::{Error, Result};
use crate::models::*;
use serde::Serialize;
use std::collections::HashMap;

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Totals {
    pub work_ms: i64,
    pub rest_ms: i64,
    pub completed_tasks: i64,
    pub pomodoros: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Slice {
    pub label: String,
    pub ms: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DayStat {
    pub start: i64,
    pub work_ms: i64,
    pub rest_ms: i64,
    pub pomodoros: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WeeklyStats {
    pub start: i64,
    pub end: i64,
    pub current: Totals,
    pub previous: Totals,
    pub daily: Vec<DayStat>,
    pub by_project: Vec<Slice>,
    /// Work time per task.
    pub by_task: Vec<Slice>,
    /// A task's time counts fully toward each of its tags.
    pub by_tag: Vec<Slice>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HomeSummary {
    pub work_ms: i64,
    pub rest_ms: i64,
    pub completed_tasks: i64,
    pub pomodoros: i64,
    /// Consecutive days (ending today, or yesterday if nothing yet today) with >= 1 min of work.
    pub streak_days: i64,
    pub best_day_ms: i64,
}

struct Row {
    task_id: Option<i64>,
    kind: Phase,
    started_at: i64,
    ms: i64,
    counted: bool,
}

struct Meta {
    title: String,
    project: Option<String>,
    tags: Vec<String>,
}

impl Db {
    fn session_rows(&self, from: i64, to: i64, now: i64) -> Result<Vec<Row>> {
        let t = self.timer_state()?;
        // the running session's current segment is not in the DB yet
        let live = match (t.status, t.session_id, t.run_started_at) {
            (TimerStatus::Running, Some(sid), Some(rs)) => Some((sid, ((now - rs).max(0)).min(t.planned_ms - t.elapsed_ms).max(0))),
            _ => None,
        };
        let mut st = self.conn.prepare(
            "SELECT id,task_id,kind,started_at,active_ms,counted FROM pomodoro_sessions WHERE started_at>=?1 AND started_at<?2",
        )?;
        let rows = st.query_map([from, to], |r| {
            let id: i64 = r.get(0)?;
            let mut ms: i64 = r.get(4)?;
            if let Some((sid, add)) = live {
                if sid == id {
                    ms += add;
                }
            }
            Ok(Row {
                task_id: r.get(1)?,
                kind: Phase::parse(&r.get::<_, String>(2)?),
                started_at: r.get(3)?,
                ms,
                counted: r.get::<_, i64>(5)? == 1,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    fn completed_tasks_between(&self, from: i64, to: i64) -> Result<i64> {
        // completions before the last statistics reset are not counted
        let reset = self.get_setting("stats_reset_at")?.and_then(|v| v.parse().ok()).unwrap_or(0);
        let from = from.max(reset);
        Ok(self.conn.query_row(
            "SELECT COUNT(*) FROM tasks WHERE status='done' AND deleted_at IS NULL AND completed_at>=?1 AND completed_at<?2",
            [from, to],
            |r| r.get(0),
        )?)
    }

    fn totals(&self, rows: &[Row], from: i64, to: i64) -> Result<Totals> {
        let mut t = Totals { completed_tasks: self.completed_tasks_between(from, to)?, ..Default::default() };
        for r in rows {
            if r.kind == Phase::Work {
                t.work_ms += r.ms;
                t.pomodoros += r.counted as i64;
            } else {
                t.rest_ms += r.ms;
            }
        }
        Ok(t)
    }

    fn task_meta(&self) -> Result<HashMap<i64, Meta>> {
        let mut st = self.conn.prepare(
            "SELECT t.id,t.title,p.name,(SELECT group_concat(g.name,char(31)) FROM task_tags tt JOIN tags g ON g.id=tt.tag_id WHERE tt.task_id=t.id)
             FROM tasks t LEFT JOIN projects p ON p.id=t.project_id AND p.deleted_at IS NULL",
        )?;
        let rows = st.query_map([], |r| {
            let tags: Option<String> = r.get(3)?;
            Ok((
                r.get::<_, i64>(0)?,
                Meta {
                    title: r.get(1)?,
                    project: r.get(2)?,
                    tags: tags.map(|s| s.split('\u{1f}').map(String::from).collect()).unwrap_or_default(),
                },
            ))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// `day_starts`: 8 local-midnight timestamps (Mon..next Mon) supplied by the UI so DST is handled correctly.
    /// `prev_start`: local midnight of the previous week's Monday.
    pub fn weekly_stats(&self, day_starts: &[i64], prev_start: i64, now: i64) -> Result<WeeklyStats> {
        if day_starts.len() != 8 {
            return Err(Error::Invalid("expected 8 day boundaries".into()));
        }
        let (start, end) = (day_starts[0], day_starts[7]);
        let rows = self.session_rows(start, end, now)?;
        let prev_rows = self.session_rows(prev_start, start, now)?;
        let meta = self.task_meta()?;

        let daily = (0..7)
            .map(|i| {
                let mut d = DayStat { start: day_starts[i], work_ms: 0, rest_ms: 0, pomodoros: 0 };
                for r in rows.iter().filter(|r| r.started_at >= day_starts[i] && r.started_at < day_starts[i + 1]) {
                    if r.kind == Phase::Work {
                        d.work_ms += r.ms;
                        d.pomodoros += r.counted as i64;
                    } else {
                        d.rest_ms += r.ms;
                    }
                }
                d
            })
            .collect();

        let (mut by_p, mut by_t, mut by_g): (HashMap<String, i64>, HashMap<String, i64>, HashMap<String, i64>) =
            Default::default();
        for r in rows.iter().filter(|r| r.kind == Phase::Work && r.ms > 0) {
            let m = r.task_id.and_then(|id| meta.get(&id));
            *by_p.entry(m.and_then(|m| m.project.clone()).unwrap_or_else(|| "No project".into())).or_default() += r.ms;
            *by_t.entry(m.map(|m| m.title.clone()).unwrap_or_else(|| "Deleted task".into())).or_default() += r.ms;
            match m.map(|m| &m.tags) {
                Some(tags) if !tags.is_empty() => tags.iter().for_each(|g| *by_g.entry(g.clone()).or_default() += r.ms),
                _ => *by_g.entry("Untagged".into()).or_default() += r.ms,
            }
        }
        let slices = |m: HashMap<String, i64>| {
            let mut v: Vec<Slice> = m.into_iter().map(|(label, ms)| Slice { label, ms }).collect();
            v.sort_by(|a, b| b.ms.cmp(&a.ms).then(a.label.cmp(&b.label)));
            v
        };

        Ok(WeeklyStats {
            start,
            end,
            current: self.totals(&rows, start, end)?,
            previous: self.totals(&prev_rows, prev_start, start)?,
            daily,
            by_project: slices(by_p),
            by_task: slices(by_t),
            by_tag: slices(by_g),
        })
    }

    pub fn home_summary(&self, day_start: i64, day_end: i64, tz_offset_min: i64, now: i64) -> Result<HomeSummary> {
        let rows = self.session_rows(day_start, day_end, now)?;
        let t = self.totals(&rows, day_start, day_end)?;

        // streak from distinct local days with work
        let off = tz_offset_min * 60_000;
        let mut st = self.conn.prepare(
            "SELECT (started_at+?1)/?2 AS d, SUM(active_ms) FROM pomodoro_sessions WHERE kind='work' GROUP BY d",
        )?;
        let mut days: HashMap<i64, i64> = st
            .query_map([off, DAY_MS], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let today = (now + off).div_euclid(DAY_MS);
        if t.work_ms > 0 {
            days.insert(today, t.work_ms.max(days.get(&today).copied().unwrap_or(0)));
        }
        let ok = |d: i64| days.get(&d).map_or(false, |ms| *ms >= 60_000);
        let mut d = if ok(today) { today } else { today - 1 };
        let mut streak = 0;
        while ok(d) {
            streak += 1;
            d -= 1;
        }
        let best_day_ms = days.values().copied().max().unwrap_or(0);

        Ok(HomeSummary {
            work_ms: t.work_ms,
            rest_ms: t.rest_ms,
            completed_tasks: t.completed_tasks,
            pomodoros: t.pomodoros,
            streak_days: streak,
            best_day_ms,
        })
    }

    /// Erase all recorded history (sessions, events, schedule history). Tasks, projects and presets are kept;
    /// task time, pomodoro counts, project totals and all charts start from zero. Stops any running timer.
    pub fn reset_statistics(&self, now: i64) -> Result<()> {
        self.atomic(|| {
            self.timer_stop(now)?;
            for q in ["DELETE FROM pomodoro_sessions", "DELETE FROM productivity_events", "DELETE FROM task_schedules"] {
                self.conn.execute(q, [])?;
            }
            self.set_setting("stats_reset_at", &now.to_string())?;
            self.log_event("statistics_reset", None, None, serde_json::json!({}), now)
        })
    }
}
