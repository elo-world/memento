//! Timer engine. State lives in the `timer_state` row; elapsed time is always derived from
//! timestamps (`elapsed_ms + now - run_started_at`), never from an in-memory counter, so the
//! timer survives restarts, OS suspension and iOS backgrounding.
use crate::db::Db;
use crate::error::{Error, Result};
use crate::models::*;
use rusqlite::params;
use serde::Serialize;
use serde_json::json;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PhaseChange {
    pub from: Phase,
    /// None = timer went idle (e.g. break finished on an already-completed task).
    pub to: Option<Phase>,
    pub task_id: Option<i64>,
    pub task_title: Option<String>,
    pub session_id: Option<i64>,
    pub at: i64,
    pub auto_started: bool,
    /// Length (minutes) of the phase that follows, for notification text.
    pub next_minutes: i64,
}

/// Which phase follows `st.phase`, and the updated work-cycle counter.
pub(crate) fn next_phase(st: &TimerState, counted_work: bool) -> (Phase, i64) {
    match st.phase {
        Phase::Work => {
            let c = st.cycle_count + counted_work as i64;
            if st.long_rest_ms > 0 && c >= st.sessions_before_long {
                (Phase::LongRest, 0)
            } else {
                (Phase::Rest, c)
            }
        }
        _ => (Phase::Work, st.cycle_count),
    }
}

pub(crate) fn phase_ms(st: &TimerState, p: Phase) -> i64 {
    match p {
        Phase::Work => st.work_ms,
        Phase::Rest => st.rest_ms,
        Phase::LongRest => st.long_rest_ms,
    }
}

impl Db {
    pub fn timer_state(&self) -> Result<TimerState> {
        Ok(self.conn.query_row(
            "SELECT status,phase,task_id,session_id,preset_id,planned_ms,elapsed_ms,run_started_at,
                    cycle_count,work_ms,rest_ms,long_rest_ms,sessions_before_long FROM timer_state WHERE id=1",
            [],
            |r| {
                Ok(TimerState {
                    status: TimerStatus::parse(&r.get::<_, String>(0)?),
                    phase: Phase::parse(&r.get::<_, String>(1)?),
                    task_id: r.get(2)?,
                    session_id: r.get(3)?,
                    preset_id: r.get(4)?,
                    planned_ms: r.get(5)?,
                    elapsed_ms: r.get(6)?,
                    run_started_at: r.get(7)?,
                    cycle_count: r.get(8)?,
                    work_ms: r.get(9)?,
                    rest_ms: r.get(10)?,
                    long_rest_ms: r.get(11)?,
                    sessions_before_long: r.get(12)?,
                })
            },
        )?)
    }

    fn save_timer(&self, s: &TimerState) -> Result<()> {
        self.conn.execute(
            "UPDATE timer_state SET status=?1,phase=?2,task_id=?3,session_id=?4,preset_id=?5,planned_ms=?6,
             elapsed_ms=?7,run_started_at=?8,cycle_count=?9,work_ms=?10,rest_ms=?11,long_rest_ms=?12,
             sessions_before_long=?13 WHERE id=1",
            params![
                s.status.as_str(),
                s.phase.as_str(),
                s.task_id,
                s.session_id,
                s.preset_id,
                s.planned_ms,
                s.elapsed_ms,
                s.run_started_at,
                s.cycle_count,
                s.work_ms,
                s.rest_ms,
                s.long_rest_ms,
                s.sessions_before_long
            ],
        )?;
        Ok(())
    }

    /// Sessions are created lazily when a phase first actually runs.
    fn open_session(&self, st: &mut TimerState, at: i64) -> Result<()> {
        if st.session_id.is_none() {
            self.conn.execute(
                "INSERT INTO pomodoro_sessions (task_id,kind,planned_ms,started_at,preset_id) VALUES (?1,?2,?3,?4,?5)",
                params![st.task_id, st.phase.as_str(), st.planned_ms, at, st.preset_id],
            )?;
            st.session_id = Some(self.conn.last_insert_rowid());
        }
        Ok(())
    }

    fn close_session(&self, st: &TimerState, ended_at: i64, active_ms: i64, reason: &str, counted: bool) -> Result<()> {
        if let Some(sid) = st.session_id {
            self.conn.execute(
                "UPDATE pomodoro_sessions SET ended_at=?2,active_ms=?3,end_reason=?4,counted=?5 WHERE id=?1",
                params![sid, ended_at, active_ms, reason, counted as i64],
            )?;
        }
        Ok(())
    }

    fn begin_run(&self, st: &mut TimerState, at: i64) -> Result<()> {
        self.open_session(st, at)?;
        st.status = TimerStatus::Running;
        st.run_started_at = Some(at);
        Ok(())
    }

    fn enter_phase(&self, st: &mut TimerState, p: Phase, cycle: i64) {
        st.phase = p;
        st.planned_ms = phase_ms(st, p);
        st.cycle_count = cycle;
        st.session_id = None;
        st.elapsed_ms = 0;
        st.run_started_at = None;
        st.status = TimerStatus::Paused; // waiting for start
    }

    fn go_idle(&self, st: &mut TimerState) {
        st.status = TimerStatus::Idle;
        st.phase = Phase::Work;
        st.task_id = None;
        st.session_id = None;
        st.planned_ms = 0;
        st.elapsed_ms = 0;
        st.run_started_at = None;
        st.cycle_count = 0;
    }

    fn task_is_open(&self, id: Option<i64>) -> bool {
        id.and_then(|i| self.get_task(i).ok()).map_or(false, |t| t.status == "open")
    }

    /// Move to `next`; after a break the timer idles if its task is no longer open.
    fn move_to(&self, st: &mut TimerState, next: Phase, cycle: i64, run: bool, at: i64) -> Result<bool> {
        if next == Phase::Work && !self.task_is_open(st.task_id) {
            self.go_idle(st);
            return Ok(false);
        }
        self.enter_phase(st, next, cycle);
        if run {
            self.begin_run(st, at)?;
        }
        Ok(true)
    }

    /// Start working on a task (or resume if it is already the active one).
    /// Switching to another task ends the current phase as "interrupted"; its time is kept.
    pub fn timer_start(&self, task_id: i64, now: i64) -> Result<TimerState> {
        self.atomic(|| {
            let cur = self.timer_state()?;
            if cur.status != TimerStatus::Idle {
                if cur.task_id == Some(task_id) {
                    return self.timer_resume(now);
                }
                self.timer_stop(now)?;
            }
            let task = self.get_task(task_id)?;
            if task.status == "done" {
                return Err(Error::Invalid("task is already completed; reopen it first".into()));
            }
            let p = self.preset_for_task(task.preset_id)?;
            let mut st = TimerState {
                status: TimerStatus::Paused,
                phase: Phase::Work,
                task_id: Some(task_id),
                session_id: None,
                preset_id: Some(p.id),
                planned_ms: p.work_min * 60_000,
                elapsed_ms: 0,
                run_started_at: None,
                cycle_count: 0,
                work_ms: p.work_min * 60_000,
                rest_ms: p.rest_min * 60_000,
                long_rest_ms: p.long_rest_min * 60_000,
                sessions_before_long: p.sessions_before_long,
            };
            self.begin_run(&mut st, now)?;
            self.save_timer(&st)?;
            self.log_event("timer_started", Some(task_id), st.session_id, json!({"presetId": p.id}), now)?;
            Ok(st)
        })
    }

    pub fn timer_resume(&self, now: i64) -> Result<TimerState> {
        self.atomic(|| {
            let mut st = self.timer_state()?;
            match st.status {
                TimerStatus::Idle => return Err(Error::Invalid("no active timer".into())),
                TimerStatus::Running => return Ok(st),
                TimerStatus::Paused => {}
            }
            self.begin_run(&mut st, now)?;
            self.save_timer(&st)?;
            self.log_event("timer_resumed", st.task_id, st.session_id, json!({"phase": st.phase}), now)?;
            Ok(st)
        })
    }

    pub fn timer_pause(&self, now: i64) -> Result<TimerState> {
        self.atomic(|| {
            let mut st = self.timer_state()?;
            if st.status != TimerStatus::Running {
                return Ok(st);
            }
            st.elapsed_ms = st.elapsed_at(now).min(st.planned_ms);
            st.run_started_at = None;
            st.status = TimerStatus::Paused;
            if let Some(sid) = st.session_id {
                // keep the open session's active time current so nothing is lost on a crash
                self.conn.execute("UPDATE pomodoro_sessions SET active_ms=?2 WHERE id=?1", params![sid, st.elapsed_ms])?;
            }
            self.save_timer(&st)?;
            self.log_event("timer_paused", st.task_id, st.session_id, json!({"elapsedMs": st.elapsed_ms}), now)?;
            Ok(st)
        })
    }

    /// Restart the current phase from zero. Time already spent is kept as an interrupted session.
    pub fn timer_reset(&self, now: i64) -> Result<TimerState> {
        self.atomic(|| {
            let mut st = self.timer_state()?;
            if st.status == TimerStatus::Idle {
                return Ok(st);
            }
            let el = st.elapsed_at(now);
            self.close_session(&st, now, el, "interrupted", false)?;
            self.log_event("timer_reset", st.task_id, st.session_id, json!({"elapsedMs": el}), now)?;
            let (p, c) = (st.phase, st.cycle_count);
            self.enter_phase(&mut st, p, c);
            self.save_timer(&st)?;
            Ok(st)
        })
    }

    /// Stop entirely (no next phase). Time spent is kept.
    pub fn timer_stop(&self, now: i64) -> Result<TimerState> {
        self.atomic(|| {
            let mut st = self.timer_state()?;
            if st.status == TimerStatus::Idle {
                return Ok(st);
            }
            let el = st.elapsed_at(now);
            self.close_session(&st, now, el, "interrupted", false)?;
            self.log_event("timer_stopped", st.task_id, st.session_id, json!({"elapsedMs": el}), now)?;
            self.go_idle(&mut st);
            self.save_timer(&st)?;
            Ok(st)
        })
    }

    fn advance(&self, now: i64, reason: &str) -> Result<TimerState> {
        self.atomic(|| {
            let mut st = self.timer_state()?;
            if st.status == TimerStatus::Idle {
                return Err(Error::Invalid("no active timer".into()));
            }
            let el = st.elapsed_at(now);
            let counted = st.phase == Phase::Work && reason == "early" && el >= 1000;
            self.close_session(&st, now, el, reason, counted)?;
            self.log_event(&format!("phase_{reason}"), st.task_id, st.session_id, json!({"phase": st.phase, "activeMs": el}), now)?;
            let (np, cyc) = next_phase(&st, counted);
            self.move_to(&mut st, np, cyc, true, now)?;
            self.save_timer(&st)?;
            Ok(st)
        })
    }

    /// Manually end the current phase now and start the next one (work → rest early, or rest → work).
    /// A work phase that ran counts as a completed pomodoro.
    pub fn timer_finish_early(&self, now: i64) -> Result<TimerState> {
        self.advance(now, "early")
    }

    /// Skip the current phase: starts the next one, the skipped phase is not counted as completed.
    pub fn timer_skip(&self, now: i64) -> Result<TimerState> {
        self.advance(now, "skipped")
    }

    /// Reconcile with the wall clock. Call on launch, on resume from background, and when the countdown reaches zero.
    /// Returns the phase transitions that happened (for notifications / UI prompts).
    pub fn timer_sync(&self, now: i64) -> Result<Vec<PhaseChange>> {
        self.atomic(|| {
            let auto = self.get_settings()?.auto_start_next;
            let mut out = vec![];
            for _ in 0..20 {
                let mut st = self.timer_state()?;
                if st.status != TimerStatus::Running || st.elapsed_at(now) < st.planned_ms {
                    break;
                }
                // exact moment the phase ended, even if we are only noticing now
                let end_at = st.run_started_at.unwrap_or(now) + (st.planned_ms - st.elapsed_ms);
                let counted = st.phase == Phase::Work;
                self.close_session(&st, end_at, st.planned_ms, "completed", counted)?;
                self.log_event("phase_completed", st.task_id, st.session_id, json!({"phase": st.phase}), end_at)?;
                let (from, sid, tid) = (st.phase, st.session_id, st.task_id);
                let (np, cyc) = next_phase(&st, counted);
                let alive = self.move_to(&mut st, np, cyc, auto, end_at)?;
                self.save_timer(&st)?;
                out.push(PhaseChange {
                    from,
                    to: alive.then_some(np),
                    task_id: tid,
                    task_title: tid.and_then(|i| self.get_task(i).ok()).map(|t| t.title),
                    session_id: sid,
                    at: end_at,
                    auto_started: alive && auto,
                    next_minutes: phase_ms(&st, np) / 60_000,
                });
                if !(alive && auto) {
                    break;
                }
            }
            Ok(out)
        })
    }
}
