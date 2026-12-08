use super::*;

const MIN: i64 = 60_000;
const T0: i64 = 1_700_000_000_000;
/// Monday 2023-11-13 00:00 UTC
const MON: i64 = 1_699_833_600_000;

fn db() -> Db {
    Db::open_memory().unwrap()
}
fn ti(t: &str) -> TaskInput {
    TaskInput {
        title: t.into(),
        description: String::new(),
        project_id: None,
        preset_id: None,
        priority: 0,
        estimated_pomodoros: None,
        scheduled_at: None,
        due_at: None,
        tags: vec![],
    }
}
fn preset(db: &Db, w: i64, r: i64, l: i64, n: i64) -> i64 {
    db.create_preset(&PresetInput { name: "t".into(), work_min: w, rest_min: r, long_rest_min: l, sessions_before_long: n }, 0)
        .unwrap()
        .id
}

#[test]
fn migrations_and_default_presets() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("m.db");
    {
        let d = Db::open(&path).unwrap();
        assert_eq!(d.schema_version().unwrap(), 2);
        let p = d.list_presets().unwrap();
        assert_eq!((p[0].work_min, p[0].rest_min), (25, 5));
        assert_eq!((p[1].work_min, p[1].rest_min), (50, 10));
    }
    let d = Db::open(&path).unwrap(); // re-open: no re-seed
    assert_eq!(d.list_presets().unwrap().len(), 2);
}

#[test]
fn task_crud_tags_and_validation() {
    let d = db();
    assert!(d.create_task(&ti("  "), T0).is_err());
    let mut i = ti("Write report");
    i.tags = vec!["Work".into(), "work".into(), "#deep".into(), " ".into()];
    i.scheduled_at = Some(T0 + MIN);
    let t = d.create_task(&i, T0).unwrap();
    assert_eq!(t.tags, vec!["deep", "Work"]);
    let t2 = d.reschedule_task(t.id, Some(T0 + 5 * MIN), T0).unwrap();
    assert_eq!(t2.scheduled_at, Some(T0 + 5 * MIN));
    let n: i64 = d.conn.query_row("SELECT COUNT(*) FROM task_schedules WHERE task_id=?1", [t.id], |r| r.get(0)).unwrap();
    assert_eq!(n, 2); // created + rescheduled
    let done = d.set_task_done(t.id, true, T0).unwrap();
    assert_eq!(done.status, "done");
    assert_eq!(d.set_task_done(t.id, false, T0).unwrap().completed_at, None);
    d.delete_task(t.id, T0).unwrap();
    assert!(d.list_tasks().unwrap().is_empty());
}

#[test]
fn timer_pause_resume_and_natural_completion() {
    let d = db();
    let t = d.create_task(&ti("A"), T0).unwrap();
    d.timer_start(t.id, T0).unwrap();
    let s = d.timer_pause(T0 + 10 * MIN).unwrap();
    assert_eq!(s.elapsed_ms, 10 * MIN);
    // time passing while paused does not count
    d.timer_resume(T0 + 20 * MIN).unwrap();
    assert!(d.timer_sync(T0 + 34 * MIN).unwrap().is_empty());
    // app "wakes" late: end time is still exact
    let ch = d.timer_sync(T0 + 50 * MIN).unwrap();
    assert_eq!(ch.len(), 1);
    assert_eq!((ch[0].from, ch[0].to), (Phase::Work, Some(Phase::Rest)));
    assert_eq!(ch[0].at, T0 + 35 * MIN);
    let s = d.timer_state().unwrap();
    assert_eq!((s.phase, s.status), (Phase::Rest, TimerStatus::Paused));
    let t = d.get_task(t.id).unwrap();
    assert_eq!((t.spent_ms, t.completed_pomodoros), (25 * MIN, 1));
}

#[test]
fn finish_early_switches_to_rest_and_back() {
    let d = db();
    let t = d.create_task(&ti("A"), T0).unwrap();
    d.timer_start(t.id, T0).unwrap();
    let s = d.timer_finish_early(T0 + 7 * MIN).unwrap();
    assert_eq!((s.phase, s.status, s.planned_ms), (Phase::Rest, TimerStatus::Running, 5 * MIN));
    let t1 = d.get_task(t.id).unwrap();
    assert_eq!((t1.spent_ms, t1.completed_pomodoros), (7 * MIN, 1));
    let s = d.timer_finish_early(T0 + 9 * MIN).unwrap();
    assert_eq!((s.phase, s.status), (Phase::Work, TimerStatus::Running));
}

#[test]
fn skip_and_reset_keep_time_but_do_not_count() {
    let d = db();
    let t = d.create_task(&ti("A"), T0).unwrap();
    d.timer_start(t.id, T0).unwrap();
    let s = d.timer_reset(T0 + 5 * MIN).unwrap();
    assert_eq!((s.status, s.elapsed_ms, s.session_id), (TimerStatus::Paused, 0, None));
    d.timer_resume(T0 + 6 * MIN).unwrap();
    let s = d.timer_skip(T0 + 8 * MIN).unwrap();
    assert_eq!(s.phase, Phase::Rest);
    let t = d.get_task(t.id).unwrap();
    assert_eq!((t.spent_ms, t.completed_pomodoros), (7 * MIN, 0));
}

#[test]
fn timer_survives_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p.db");
    let id = {
        let d = Db::open(&path).unwrap();
        let t = d.create_task(&ti("A"), T0).unwrap();
        d.timer_start(t.id, T0).unwrap();
        t.id
    };
    let d = Db::open(&path).unwrap();
    let s = d.timer_state().unwrap();
    assert_eq!((s.status, s.task_id, s.run_started_at), (TimerStatus::Running, Some(id), Some(T0)));
    assert_eq!(s.elapsed_at(T0 + 3 * MIN), 3 * MIN);
    let ch = d.timer_sync(T0 + 30 * MIN).unwrap(); // app was closed past the end
    assert_eq!(ch[0].at, T0 + 25 * MIN);
    assert_eq!(d.get_task(id).unwrap().spent_ms, 25 * MIN);
}

#[test]
fn long_break_after_n_sessions() {
    let d = db();
    let mut i = ti("A");
    i.preset_id = Some(preset(&d, 1, 1, 2, 2));
    let t = d.create_task(&i, T0).unwrap();
    d.timer_start(t.id, T0).unwrap();
    d.timer_sync(T0 + MIN).unwrap(); // work 1 done -> rest
    d.timer_resume(T0 + MIN).unwrap();
    d.timer_sync(T0 + 2 * MIN).unwrap(); // rest done -> work
    d.timer_resume(T0 + 2 * MIN).unwrap();
    let ch = d.timer_sync(T0 + 3 * MIN).unwrap(); // work 2 done -> long
    assert_eq!(ch[0].to, Some(Phase::LongRest));
    let s = d.timer_state().unwrap();
    assert_eq!((s.phase, s.planned_ms, s.cycle_count), (Phase::LongRest, 2 * MIN, 0));
}

#[test]
fn auto_start_chains_phases() {
    let d = db();
    let mut s = d.get_settings().unwrap();
    s.auto_start_next = true;
    d.update_settings(&s).unwrap();
    let mut i = ti("A");
    i.preset_id = Some(preset(&d, 1, 1, 0, 4));
    let t = d.create_task(&i, T0).unwrap();
    d.timer_start(t.id, T0).unwrap();
    let ch = d.timer_sync(T0 + 2 * MIN + 30_000).unwrap();
    assert_eq!(ch.len(), 2);
    let s = d.timer_state().unwrap();
    assert_eq!((s.phase, s.status, s.run_started_at), (Phase::Work, TimerStatus::Running, Some(T0 + 2 * MIN)));
}

#[test]
fn completing_task_during_work_ends_session_then_idles_after_break() {
    let d = db();
    let t = d.create_task(&ti("A"), T0).unwrap();
    d.timer_start(t.id, T0).unwrap();
    d.set_task_done(t.id, true, T0 + 3 * MIN).unwrap();
    let s = d.timer_state().unwrap();
    assert_eq!((s.phase, s.status), (Phase::Rest, TimerStatus::Running));
    let task = d.get_task(t.id).unwrap();
    assert_eq!((task.spent_ms, task.completed_pomodoros), (3 * MIN, 1)); // time preserved
    let ch = d.timer_sync(T0 + 8 * MIN).unwrap();
    assert_eq!(ch[0].to, None);
    assert_eq!(d.timer_state().unwrap().status, TimerStatus::Idle);
    assert!(d.timer_start(t.id, T0 + 9 * MIN).is_err()); // done tasks can't be started
}

#[test]
fn switching_tasks_keeps_time_of_previous() {
    let d = db();
    let a = d.create_task(&ti("A"), T0).unwrap();
    let b = d.create_task(&ti("B"), T0).unwrap();
    d.timer_start(a.id, T0).unwrap();
    d.timer_start(b.id, T0 + 4 * MIN).unwrap();
    assert_eq!(d.get_task(a.id).unwrap().spent_ms, 4 * MIN);
    assert_eq!(d.timer_state().unwrap().task_id, Some(b.id));
}

#[test]
fn projects_aggregate_task_time() {
    let d = db();
    let p = d.create_project(&ProjectInput { name: "P".into(), description: "".into(), color: None }, T0).unwrap();
    let mut i = ti("A");
    i.project_id = Some(p.id);
    let a = d.create_task(&i, T0).unwrap();
    d.timer_start(a.id, T0).unwrap();
    d.timer_finish_early(T0 + 10 * MIN).unwrap();
    d.set_task_done(a.id, true, T0 + 11 * MIN).unwrap();
    let pr = d.get_project(p.id).unwrap();
    assert_eq!((pr.total_ms, pr.done_tasks, pr.open_tasks), (10 * MIN, 1, 0));
    d.delete_project(p.id, T0).unwrap();
    assert_eq!(d.get_task(a.id).unwrap().project_id, None);
    assert_eq!(d.get_task(a.id).unwrap().spent_ms, 10 * MIN);
}

#[test]
fn preset_rules() {
    let d = db();
    assert!(d.delete_preset(1, 0).is_err()); // builtin
    let id = preset(&d, 30, 5, 0, 4);
    let mut s = d.get_settings().unwrap();
    s.default_preset_id = id;
    d.update_settings(&s).unwrap();
    assert!(d.delete_preset(id, 0).is_err()); // current default
    assert!(d.create_preset(&PresetInput { name: "x".into(), work_min: 0, rest_min: 5, long_rest_min: 0, sessions_before_long: 4 }, 0).is_err());
}

#[test]
fn weekly_stats_from_recorded_events() {
    let d = db();
    let p = d.create_project(&ProjectInput { name: "P".into(), description: "".into(), color: None }, T0).unwrap();
    let mut i = ti("A");
    i.project_id = Some(p.id);
    i.tags = vec!["x".into()];
    let a = d.create_task(&i, MON).unwrap();
    let b = d.create_task(&ti("B"), MON).unwrap();
    // previous week: B for 10 min
    let tb = MON - 3 * DAY_MS + 9 * 3_600_000;
    d.timer_start(b.id, tb).unwrap();
    d.timer_finish_early(tb + 10 * MIN).unwrap();
    d.timer_stop(tb + 10 * MIN).unwrap();
    // this week, Tuesday: A 20 min work, 5 min rest, then done
    let ta = MON + DAY_MS + 10 * 3_600_000;
    d.timer_start(a.id, ta).unwrap();
    d.timer_finish_early(ta + 20 * MIN).unwrap();
    d.timer_finish_early(ta + 25 * MIN).unwrap();
    d.timer_stop(ta + 25 * MIN).unwrap();
    d.set_task_done(a.id, true, ta + 26 * MIN).unwrap();

    let days: Vec<i64> = (0..8).map(|i| MON + i * DAY_MS).collect();
    let w = d.weekly_stats(&days, MON - 7 * DAY_MS, ta + 30 * MIN).unwrap();
    assert_eq!((w.current.work_ms, w.current.rest_ms, w.current.pomodoros, w.current.completed_tasks), (20 * MIN, 5 * MIN, 1, 1));
    assert_eq!(w.previous.work_ms, 10 * MIN);
    assert_eq!(w.daily[1].work_ms, 20 * MIN);
    assert_eq!(w.daily.iter().map(|x| x.work_ms).sum::<i64>(), 20 * MIN);
    assert_eq!((w.by_project[0].label.as_str(), w.by_project[0].ms), ("P", 20 * MIN));
    assert_eq!(w.by_tag[0].label, "x");
    assert_eq!(w.by_task[0].label, "A");
}

#[test]
fn live_running_time_is_included_in_stats() {
    let d = db();
    let a = d.create_task(&ti("A"), MON).unwrap();
    d.timer_start(a.id, MON + 3_600_000).unwrap();
    let h = d.home_summary(MON, MON + DAY_MS, 0, MON + 3_600_000 + 12 * MIN).unwrap();
    assert_eq!(h.work_ms, 12 * MIN);
}

#[test]
fn streak_counts_consecutive_days() {
    let d = db();
    let a = d.create_task(&ti("A"), MON).unwrap();
    for day in [2, 3, 4] {
        let t = MON + day * DAY_MS + 10 * 3_600_000;
        d.timer_start(a.id, t).unwrap();
        d.timer_finish_early(t + 5 * MIN).unwrap();
        d.timer_stop(t + 5 * MIN).unwrap();
    }
    let now = MON + 4 * DAY_MS + 12 * 3_600_000;
    let h = d.home_summary(MON + 4 * DAY_MS, MON + 5 * DAY_MS, 0, now).unwrap();
    assert_eq!((h.streak_days, h.work_ms, h.pomodoros), (3, 5 * MIN, 1));
    // a day later with nothing yet today: streak still alive (ends yesterday)
    let h = d.home_summary(MON + 5 * DAY_MS, MON + 6 * DAY_MS, 0, now + DAY_MS).unwrap();
    assert_eq!(h.streak_days, 3);
    let h = d.home_summary(MON + 6 * DAY_MS, MON + 7 * DAY_MS, 0, now + 2 * DAY_MS).unwrap();
    assert_eq!(h.streak_days, 0);
}

#[test]
fn task_reminders_phase_end_and_dedup() {
    let d = db();
    let mut i = ti("Standup");
    i.scheduled_at = Some(T0 + 60 * MIN);
    let t = d.create_task(&i, T0).unwrap();
    let key = format!("task-{}-{}", t.id, T0 + 60 * MIN);
    let plan = d.plan_notifications(T0).unwrap();
    let r = plan.iter().find(|p| p.key == key).unwrap();
    assert_eq!(r.fire_at, T0 + 50 * MIN);
    assert_eq!(r.title, "Starting in 10 min");
    assert_eq!(r.body, "Standup");
    assert!(r.route.starts_with("/work"));
    assert!(d.take_due_notifications(T0 + 49 * MIN).unwrap().iter().all(|p| p.key != key));
    assert_eq!(d.take_due_notifications(T0 + 51 * MIN).unwrap().iter().filter(|p| p.key == key).count(), 1);
    assert!(d.take_due_notifications(T0 + 52 * MIN).unwrap().iter().all(|p| p.key != key)); // once only
    // rescheduling creates a fresh reminder
    d.reschedule_task(t.id, Some(T0 + 120 * MIN), T0 + 53 * MIN).unwrap();
    assert!(d.plan_notifications(T0 + 53 * MIN).unwrap().iter().any(|p| p.fire_at == T0 + 110 * MIN));

    // phase end: delivered by poller, then not duplicated via the sync path
    let w = d.create_task(&ti("Focus"), T0).unwrap();
    d.timer_start(w.id, T0).unwrap();
    let due = d.take_due_notifications(T0 + 26 * MIN).unwrap();
    let ph = due.iter().find(|p| p.key.starts_with("phase-")).unwrap();
    assert_eq!(ph.title, "Time to rest");
    let ch = d.timer_sync(T0 + 26 * MIN).unwrap();
    let again = d.phase_change_notification(&ch[0]).unwrap();
    assert_eq!(again.key, ph.key);
    assert!(!d.mark_notification_sent(&again.key, T0).unwrap());
}

#[test]
fn weekly_reminder_is_saturday() {
    let d = db();
    let sat = MON + 5 * DAY_MS; // Saturday 00:00 UTC
    let w = |now: i64| d.plan_notifications(now).unwrap().into_iter().find(|p| p.key.starts_with("weekly-"));
    assert_eq!(w(sat + 9 * 3_600_000).unwrap().fire_at, sat + 10 * 3_600_000); // default 10:00
    assert_eq!(w(MON).unwrap().fire_at, sat + 10 * 3_600_000);
    let due = d.take_due_notifications(sat + 10 * 3_600_000 + MIN).unwrap();
    assert_eq!(due.iter().find(|p| p.key.starts_with("weekly-")).unwrap().route, "/stats");
    // after delivery the next one is a week later
    assert_eq!(w(sat + 11 * 3_600_000).unwrap().fire_at, sat + 7 * DAY_MS + 10 * 3_600_000);
    // timezone offset shifts it (UTC+1 -> 09:00 UTC)
    let mut s = d.get_settings().unwrap();
    s.tz_offset_min = 60;
    d.update_settings(&s).unwrap();
    assert_eq!(w(sat - DAY_MS).unwrap().fire_at, sat + 7 * DAY_MS + 9 * 3_600_000);
}

#[test]
fn notifications_can_be_disabled() {
    let d = db();
    let mut s = d.get_settings().unwrap();
    s.notifications_enabled = false;
    d.update_settings(&s).unwrap();
    assert!(d.plan_notifications(T0).unwrap().is_empty());
}

#[test]
fn deleting_a_task_removes_it_from_statistics() {
    let d = db();
    let a = d.create_task(&ti("A"), MON).unwrap();
    let b = d.create_task(&ti("B"), MON).unwrap();
    for (t, h) in [(&a, 10), (&b, 12)] {
        let at = MON + DAY_MS + h * 3_600_000;
        d.timer_start(t.id, at).unwrap();
        d.timer_finish_early(at + 10 * MIN).unwrap();
        d.timer_stop(at + 10 * MIN).unwrap();
    }
    let days: Vec<i64> = (0..8).map(|i| MON + i * DAY_MS).collect();
    let now = MON + 3 * DAY_MS;
    assert_eq!(d.weekly_stats(&days, MON - 7 * DAY_MS, now).unwrap().current.work_ms, 20 * MIN);
    d.delete_task(a.id, now).unwrap();
    let w = d.weekly_stats(&days, MON - 7 * DAY_MS, now).unwrap();
    assert_eq!((w.current.work_ms, w.current.pomodoros), (10 * MIN, 1));
    assert!(w.by_task.iter().all(|s| s.label == "B"));
    // deleting the task being timed stops the timer cleanly
    d.timer_start(b.id, now).unwrap();
    d.delete_task(b.id, now + MIN).unwrap();
    assert_eq!(d.timer_state().unwrap().status, TimerStatus::Idle);
    assert_eq!(d.weekly_stats(&days, MON - 7 * DAY_MS, now + 2 * MIN).unwrap().current.work_ms, 0);
}

#[test]
fn reset_statistics_zeroes_history_but_keeps_tasks() {
    let d = db();
    let p = d.create_project(&ProjectInput { name: "P".into(), description: "".into(), color: None }, MON).unwrap();
    let mut i = ti("A");
    i.project_id = Some(p.id);
    let a = d.create_task(&i, MON).unwrap();
    let t = MON + DAY_MS + 10 * 3_600_000;
    d.timer_start(a.id, t).unwrap();
    d.timer_finish_early(t + 10 * MIN).unwrap(); // leaves a running rest phase
    d.set_task_done(a.id, true, t + 11 * MIN).unwrap();
    let days: Vec<i64> = (0..8).map(|i| MON + i * DAY_MS).collect();
    let now = t + 20 * MIN;
    assert_eq!(d.weekly_stats(&days, MON - 7 * DAY_MS, now).unwrap().current.completed_tasks, 1);

    d.reset_statistics(now).unwrap();
    let w = d.weekly_stats(&days, MON - 7 * DAY_MS, now + MIN).unwrap();
    assert_eq!((w.current.work_ms, w.current.rest_ms, w.current.pomodoros, w.current.completed_tasks), (0, 0, 0, 0));
    assert_eq!(d.timer_state().unwrap().status, TimerStatus::Idle);
    let task = d.get_task(a.id).unwrap(); // task itself survives, with zeroed tracking
    assert_eq!((task.spent_ms, task.completed_pomodoros, task.status.as_str()), (0, 0, "done"));
    assert_eq!(d.get_project(p.id).unwrap().total_ms, 0);
    // new activity after the reset is counted normally
    let b = d.create_task(&ti("B"), now).unwrap();
    d.timer_start(b.id, now + 2 * MIN).unwrap();
    d.timer_finish_early(now + 7 * MIN).unwrap();
    d.set_task_done(b.id, true, now + 8 * MIN).unwrap();
    let w = d.weekly_stats(&days, MON - 7 * DAY_MS, now + 9 * MIN).unwrap();
    assert_eq!((w.current.work_ms, w.current.completed_tasks), (5 * MIN, 1));
}

#[test]
fn auto_start_plans_the_whole_chain_of_notifications() {
    let d = db();
    let mut i = ti("A");
    i.preset_id = Some(preset(&d, 1, 1, 0, 4));
    let t = d.create_task(&i, T0).unwrap();
    d.timer_start(t.id, T0).unwrap();
    let ph = |d: &Db| d.plan_notifications(T0).unwrap().into_iter().filter(|p| p.key.starts_with("phase-")).collect::<Vec<_>>();
    assert_eq!(ph(&d).len(), 1); // manual mode: only the running phase (rest waits for you to start it)
    let mut s = d.get_settings().unwrap();
    s.auto_start_next = true;
    d.update_settings(&s).unwrap();
    let p = ph(&d);
    assert_eq!(p.len(), 8);
    assert_eq!(p.iter().take(3).map(|x| x.fire_at).collect::<Vec<_>>(), vec![T0 + MIN, T0 + 2 * MIN, T0 + 3 * MIN]);
    assert_eq!(p.iter().take(3).map(|x| x.title.as_str()).collect::<Vec<_>>(), vec!["Time to rest", "Back to work", "Time to rest"]);
}

#[test]
fn scheduled_markers_are_independent_of_sent_keys() {
    let d = db();
    assert!(!d.was_scheduled("k").unwrap());
    assert!(d.mark_scheduled("k", T0).unwrap());
    assert!(d.was_scheduled("k").unwrap());
    assert!(!d.mark_scheduled("k", T0).unwrap());
    // a scheduling marker must not hide the notification from planning
    let mut i = ti("X");
    i.scheduled_at = Some(T0 + 60 * MIN);
    let t = d.create_task(&i, T0).unwrap();
    let key = format!("task-{}-{}", t.id, T0 + 60 * MIN);
    d.mark_scheduled(&key, T0).unwrap();
    assert!(d.plan_notifications(T0).unwrap().iter().any(|p| p.key == key));
}

fn populated() -> (Db, Vec<i64>) {
    let d = db();
    let p = d.create_project(&ProjectInput { name: "Proj".into(), description: "d".into(), color: Some("#123456".into()) }, MON).unwrap();
    let mut i = ti("Alpha");
    i.project_id = Some(p.id);
    i.tags = vec!["x".into(), "y".into()];
    i.scheduled_at = Some(MON + 5 * DAY_MS);
    i.estimated_pomodoros = Some(3);
    let a = d.create_task(&i, MON).unwrap();
    let b = d.create_task(&ti("Beta \"quoted\" é日本"), MON).unwrap();
    let t = MON + DAY_MS + 10 * 3_600_000;
    d.timer_start(a.id, t).unwrap();
    d.timer_finish_early(t + 20 * MIN).unwrap();
    d.timer_stop(t + 25 * MIN).unwrap();
    d.set_task_done(b.id, true, t + 30 * MIN).unwrap();
    d.create_preset(&PresetInput { name: "Mine".into(), work_min: 40, rest_min: 8, long_rest_min: 0, sessions_before_long: 4 }, 0).unwrap();
    let mut s = d.get_settings().unwrap();
    s.theme = "dark".into();
    s.reminder_lead_min = 15;
    d.update_settings(&s).unwrap();
    (d, vec![a.id, b.id])
}

#[test]
fn export_import_round_trip_preserves_everything() {
    let (src, _) = populated();
    let json = src.export_json(T0).unwrap();
    let dst = db(); // fresh DB with only seeded defaults
    dst.create_task(&ti("Will be replaced"), T0).unwrap();
    let sum = dst.import_json(&json, T0 + MIN).unwrap();
    assert_eq!((sum.tasks, sum.projects, sum.sessions), (2, 1, 2));
    assert_eq!(dst.list_tasks().unwrap(), src.list_tasks().unwrap());
    assert_eq!(dst.list_projects().unwrap(), src.list_projects().unwrap());
    assert_eq!(dst.list_presets().unwrap(), src.list_presets().unwrap());
    assert_eq!(dst.list_tags().unwrap(), src.list_tags().unwrap());
    let (s, d2) = (src.get_settings().unwrap(), dst.get_settings().unwrap());
    assert_eq!((s.theme, s.reminder_lead_min), (d2.theme, d2.reminder_lead_min));
    let days: Vec<i64> = (0..8).map(|i| MON + i * DAY_MS).collect();
    let (w1, w2) = (src.weekly_stats(&days, MON - 7 * DAY_MS, T0).unwrap(), dst.weekly_stats(&days, MON - 7 * DAY_MS, T0).unwrap());
    assert_eq!((w1.current, w1.daily, w1.by_task), (w2.current, w2.daily, w2.by_task));
    // the restored database keeps working (ids/sequences intact)
    let n = dst.create_task(&ti("New after import"), T0).unwrap();
    assert!(dst.list_tasks().unwrap().iter().filter(|t| t.id == n.id).count() == 1);
    // exporting again yields the same data tables
    let again: serde_json::Value = serde_json::from_str(&dst.export_json(T0).unwrap()).unwrap();
    assert_eq!(again["data"]["pomodoro_sessions"], serde_json::from_str::<serde_json::Value>(&json).unwrap()["data"]["pomodoro_sessions"]);
}

#[test]
fn import_rejects_bad_files_and_changes_nothing() {
    let (d, _) = populated();
    let before = d.list_tasks().unwrap();
    for bad in ["not json", "{}", r#"{"app":"other","format":1}"#, r#"{"app":"memento","format":99,"schemaVersion":2,"data":{}}"#,
                r#"{"app":"memento","format":1,"schemaVersion":999,"data":{}}"#, r#"{"app":"memento","format":1,"schemaVersion":2}"#] {
        assert!(d.import_json(bad, T0).is_err(), "{bad}");
    }
    // corrupt content mid-way (bad row) rolls back completely
    let mut doc: serde_json::Value = serde_json::from_str(&d.export_json(T0).unwrap()).unwrap();
    doc["data"]["tasks"][0]["project_id"] = serde_json::json!(424242); // violates a foreign key
    assert!(d.import_json(&doc.to_string(), T0).is_err());
    assert_eq!(d.list_tasks().unwrap(), before);
    assert_eq!(d.timer_state().unwrap().status, TimerStatus::Idle);
}

#[test]
fn import_stops_running_timer() {
    let (src, _) = populated();
    let json = src.export_json(T0).unwrap();
    let d = db();
    let t = d.create_task(&ti("Running"), T0).unwrap();
    d.timer_start(t.id, T0).unwrap();
    d.import_json(&json, T0 + MIN).unwrap();
    assert_eq!(d.timer_state().unwrap().status, TimerStatus::Idle);
}
