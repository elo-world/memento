//! Platform-neutral notification planning.
//! The core only decides *what* should be shown and *when*; the Tauri shell delivers it:
//!  - desktop: a poller calls `take_due_notifications` every few seconds;
//!  - iOS: the shell schedules every `plan_notifications` entry as a local notification (the OS fires them
//!    even when the app is suspended), re-planning after each state change.
use crate::db::{Db, DAY_MS};
use crate::error::Result;
use crate::models::*;
use crate::timer::{next_phase, phase_ms, PhaseChange};
use rusqlite::params;
use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Planned {
    /// Stable de-duplication key.
    pub key: String,
    pub fire_at: i64,
    pub title: String,
    pub body: String,
    /// In-app route to open when the notification is tapped.
    pub route: String,
}

fn phase_text(from: Phase, to: Option<Phase>, minutes: i64, task: &str) -> (String, String) {
    match (from, to) {
        (Phase::Work, Some(Phase::LongRest)) => ("Time for a long break".into(), format!("{task} · {minutes} min rest")),
        (Phase::Work, Some(_)) => ("Time to rest".into(), format!("{task} · {minutes} min break")),
        (_, Some(Phase::Work)) => ("Back to work".into(), format!("{task} · {minutes} min focus session")),
        (_, None) => ("Break over".into(), "Pick your next task when you're ready.".into()),
        _ => ("Phase finished".into(), task.to_string()),
    }
}

impl Db {
    fn is_sent(&self, key: &str) -> Result<bool> {
        Ok(self
            .conn
            .query_row("SELECT COUNT(*) FROM notifications_sent WHERE key=?1", [key], |r| r.get::<_, i64>(0))?
            > 0)
    }

    /// Returns true if this call claimed the key (i.e. it had not been delivered before).
    pub fn mark_notification_sent(&self, key: &str, now: i64) -> Result<bool> {
        Ok(self.conn.execute(
            "INSERT OR IGNORE INTO notifications_sent (key,sent_at) VALUES (?1,?2)",
            params![key, now],
        )? == 1)
    }

    /// iOS bookkeeping: remember that a notification was handed to the OS scheduler, so that when its time has
    /// passed on a later re-plan we know the OS already delivered it (instead of scheduling it again).
    pub fn was_scheduled(&self, key: &str) -> Result<bool> {
        self.is_sent(&format!("sched:{key}"))
    }
    pub fn mark_scheduled(&self, key: &str, now: i64) -> Result<bool> {
        self.mark_notification_sent(&format!("sched:{key}"), now)
    }

    pub fn phase_change_notification(&self, c: &PhaseChange) -> Option<Planned> {
        let (title, body) = phase_text(c.from, c.to, c.next_minutes, c.task_title.as_deref().unwrap_or("Memento"));
        Some(Planned {
            key: format!("phase-{}", c.session_id?),
            fire_at: c.at,
            title,
            body,
            route: "/work".into(),
        })
    }

    /// Everything that should still be delivered (not yet sent), soonest first.
    pub fn plan_notifications(&self, now: i64) -> Result<Vec<Planned>> {
        let s = self.get_settings()?;
        if !s.notifications_enabled {
            return Ok(vec![]);
        }
        let mut out: Vec<Planned> = vec![];

        // 1. running timer: end of this phase and, with auto-start, the whole chain that will follow
        //    (iOS can only deliver what was scheduled in advance, so chain them while the app is closed)
        let t = self.timer_state()?;
        if let (TimerStatus::Running, Some(rs), Some(sid)) = (t.status, t.run_started_at, t.session_id) {
            let task = t.task_id.and_then(|i| self.get_task(i).ok());
            let title = task.as_ref().map(|k| k.title.clone()).unwrap_or_default();
            let open = task.map_or(false, |k| k.status == "open");
            let mut st = t.clone();
            let mut at = rs + (t.planned_ms - t.elapsed_ms);
            for n in 0..8 {
                let (np, cyc) = next_phase(&st, st.phase == Phase::Work);
                let next = if np == Phase::Work && !open { None } else { Some(np) };
                let (ti, bo) = phase_text(st.phase, next, phase_ms(&st, np) / 60_000, &title);
                let key = if n == 0 { format!("phase-{sid}") } else { format!("phase-{sid}-{n}") };
                out.push(Planned { key, fire_at: at, title: ti, body: bo, route: "/work".into() });
                if !s.auto_start_next || next.is_none() {
                    break;
                }
                st.phase = np;
                st.cycle_count = cyc;
                at += phase_ms(&st, np);
            }
        }

        // 2. scheduled-task reminders
        let lead = s.reminder_lead_min * 60_000;
        let mut st = self.conn.prepare(
            "SELECT id,title,scheduled_at FROM tasks WHERE status='open' AND deleted_at IS NULL
             AND scheduled_at>?1 AND scheduled_at<?2",
        )?;
        let rows = st.query_map([now, now + 14 * DAY_MS], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)))?;
        for r in rows {
            let (id, title, sched) = r?;
            let fire_at = sched - lead;
            let mins = if fire_at <= now { ((sched - now) + 59_999) / 60_000 } else { s.reminder_lead_min };
            out.push(Planned {
                key: format!("task-{id}-{sched}"),
                fire_at,
                title: format!("Starting in {mins} min"),
                body: title,
                route: format!("/work?task={id}"),
            });
        }

        // 3. weekly recap, Saturday at the configured local hour
        if s.weekly_reminder {
            let off = s.tz_offset_min * 60_000;
            let d = (now + off).div_euclid(DAY_MS);
            let weekday = (d + 3).rem_euclid(7); // 1970-01-01 was a Thursday; Monday = 0
            let mut sat = d - (weekday - 5).rem_euclid(7);
            let mut fire = sat * DAY_MS + s.weekly_reminder_hour * 3_600_000 - off;
            // too old to still be worth showing, or already delivered -> next Saturday
            while fire <= now - 12 * 3_600_000 || self.is_sent(&format!("weekly-{sat}"))? {
                sat += 7;
                fire += 7 * DAY_MS;
            }
            out.push(Planned {
                key: format!("weekly-{sat}"),
                fire_at: fire,
                title: "Your week in review".into(),
                body: "See how you spent your time this week.".into(),
                route: "/stats".into(),
            });
        }

        let mut res = vec![];
        for p in out {
            if !self.is_sent(&p.key)? {
                res.push(p);
            }
        }
        res.sort_by_key(|p| p.fire_at);
        Ok(res)
    }

    /// Notifications whose time has come; each is returned exactly once.
    /// Call *before* `timer_sync` so a phase that just ended is still planned.
    pub fn take_due_notifications(&self, now: i64) -> Result<Vec<Planned>> {
        let mut out = vec![];
        for p in self.plan_notifications(now)?.into_iter().filter(|p| p.fire_at <= now) {
            if self.mark_notification_sent(&p.key, now)? {
                out.push(p);
            }
        }
        Ok(out)
    }
}
