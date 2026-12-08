//! Notification delivery.
//!  * Desktop (Linux): a background thread polls the core every 5 s. It is only a *trigger*: what is due
//!    is decided from persisted timestamps, so a late/missed tick never loses or duplicates anything.
//!  * iOS: no permanent background execution. Every state change re-plans the pending notifications and hands
//!    them to the OS as scheduled local notifications, which iOS delivers while the app is suspended.
use crate::AppState;
use memento_core::{now_ms, Db, PhaseChange, Planned};
#[cfg(desktop)]
use tauri::Emitter;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_notification::NotificationExt;

#[cfg(desktop)]
fn remember_route(app: &AppHandle, route: &str) {
    if let Ok(mut p) = app.state::<AppState>().pending_route.lock() {
        *p = Some((route.to_string(), now_ms()));
    }
}

#[cfg(desktop)]
fn show(app: &AppHandle, p: &Planned) {
    remember_route(app, &p.route);
    if let Err(e) = app.notification().builder().title(&p.title).body(&p.body).show() {
        eprintln!("[memento] notification failed: {e}");
    }
}
#[cfg(mobile)]
fn show(_app: &AppHandle, _p: &Planned) {
    // iOS: delivery is handled by OS-scheduled notifications (see `replan`).
}

/// Notify for natural phase transitions discovered by `timer_sync` (deduplicated by key).
pub fn deliver_changes(app: &AppHandle, s: &State<AppState>, changes: &[PhaseChange]) {
    let Ok(db) = s.db.lock() else { return };
    if !db.get_settings().map(|x| x.notifications_enabled).unwrap_or(false) {
        return;
    }
    for c in changes {
        if let Some(p) = db.phase_change_notification(c) {
            if db.mark_notification_sent(&p.key, now_ms()).unwrap_or(false) {
                show(app, &p);
            }
        }
    }
}

#[cfg(desktop)]
pub fn start_poller(app: AppHandle) {
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_secs(5));
        let now = now_ms();
        let state = app.state::<AppState>();
        // 1) due notifications first (a phase that just ended is still "planned" here)
        let due = state.db.lock().ok().and_then(|d| d.take_due_notifications(now).ok()).unwrap_or_default();
        for p in &due {
            show(&app, p);
        }
        // 2) then advance the persisted timer
        let changes = state.db.lock().ok().and_then(|d| d.timer_sync(now).ok()).unwrap_or_default();
        deliver_changes(&app, &state, &changes);
        if !changes.is_empty() || !due.is_empty() {
            let _ = app.emit("memento://changed", ());
        }
    });
}
#[cfg(mobile)]
pub fn start_poller(_app: AppHandle) {}

/// Works around a plugin bug: its iOS side parses the UTC timestamp text *as local wall-clock time* (the trailing
/// `Z` is only a literal), so a notification would fire `offset` too early/late (or be rejected as "in the past" east of UTC).
/// Shifting the instant by the device's UTC offset makes the text match local wall-clock time, which is what iOS reads.
#[cfg(mobile)]
pub fn plugin_date(at_ms: i64, tz_offset_min: i64) -> Option<time::OffsetDateTime> {
    time::OffsetDateTime::from_unix_timestamp_nanos(((at_ms + tz_offset_min * 60_000) as i128) * 1_000_000).ok()
}

/// iOS only: replace all pending OS notifications with the current plan.
#[cfg(mobile)]
pub fn replan(app: &AppHandle, db: &Db, now: i64) {
    use tauri_plugin_notification::Schedule;
    let n = app.notification();
    let _ = n.cancel_all();
    let tz = db.get_settings().map(|x| x.tz_offset_min).unwrap_or(0);
    let plan = db.plan_notifications(now).unwrap_or_default();
    // iOS keeps at most 64 pending local notifications.
    for p in plan.into_iter().take(60) {
        let late = p.fire_at <= now;
        if late && db.was_scheduled(&p.key).unwrap_or(false) {
            // scheduled on an earlier plan and its time has passed: iOS already delivered it. Never schedule it again.
            let _ = db.mark_notification_sent(&p.key, now);
            continue;
        }
        let at = p.fire_at.max(now + 2_000); // a reminder that is already due (never scheduled before) fires once, now
        let Some(date) = plugin_date(at, tz) else { continue };
        let id = key_id(&p.key);
        let scheduled = n
            .builder()
            .id(id)
            .title(&p.title)
            .body(&p.body)
            .extra("route", p.route.clone())
            .schedule(Schedule::At { date, repeating: false, allow_while_idle: true })
            .show();
        if scheduled.is_ok() {
            let _ = db.mark_scheduled(&p.key, now);
            if late {
                let _ = db.mark_notification_sent(&p.key, now);
            }
        }
    }
}
#[cfg(desktop)]
pub fn replan(_app: &AppHandle, _db: &Db, _now: i64) {}

#[cfg(mobile)]
fn key_id(key: &str) -> i32 {
    // stable positive 31-bit id so re-planning replaces instead of duplicating
    let mut h: u32 = 2166136261;
    for b in key.bytes() {
        h = (h ^ b as u32).wrapping_mul(16777619);
    }
    (h & 0x7fff_ffff) as i32
}
