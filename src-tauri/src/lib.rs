//! Thin Tauri shell around `memento-core`: command bindings + OS notification delivery.
//! All business logic lives in the core crate (unit-tested without a UI).
use memento_core::*;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_notification::NotificationExt;

mod notifier;

pub struct AppState {
    pub db: Mutex<Db>,
    /// Route of the most recent notification (consumed by the UI when the window regains focus).
    pub pending_route: Mutex<Option<(String, i64)>>,
}

type R<T> = std::result::Result<T, String>;

/// Read-only access.
fn read<T>(s: &State<AppState>, f: impl FnOnce(&Db) -> memento_core::Result<T>) -> R<T> {
    let db = s.db.lock().map_err(|e| e.to_string())?;
    f(&db).map_err(|e| e.to_string())
}

/// Mutating access: afterwards re-plan OS notifications (iOS) and tell the UI to refresh.
fn write<T>(app: &AppHandle, s: &State<AppState>, f: impl FnOnce(&Db, i64) -> memento_core::Result<T>) -> R<T> {
    let now = now_ms();
    let out = {
        let db = s.db.lock().map_err(|e| e.to_string())?;
        let out = f(&db, now).map_err(|e| e.to_string())?;
        notifier::replan(app, &db, now);
        out
    };
    let _ = app.emit("memento://changed", ());
    Ok(out)
}

// ---------- tasks ----------
#[tauri::command]
fn get_tasks(s: State<AppState>) -> R<Vec<Task>> {
    read(&s, |d| d.list_tasks())
}
#[tauri::command]
fn get_tags(s: State<AppState>) -> R<Vec<String>> {
    read(&s, |d| d.list_tags())
}
#[tauri::command]
fn create_task(app: AppHandle, s: State<AppState>, input: TaskInput) -> R<Task> {
    write(&app, &s, |d, n| d.create_task(&input, n))
}
#[tauri::command]
fn update_task(app: AppHandle, s: State<AppState>, id: i64, input: TaskInput) -> R<Task> {
    write(&app, &s, |d, n| d.update_task(id, &input, n))
}
#[tauri::command]
fn delete_task(app: AppHandle, s: State<AppState>, id: i64) -> R<()> {
    write(&app, &s, |d, n| d.delete_task(id, n))
}
#[tauri::command]
fn set_task_done(app: AppHandle, s: State<AppState>, id: i64, done: bool) -> R<Task> {
    write(&app, &s, |d, n| d.set_task_done(id, done, n))
}
#[tauri::command]
fn reschedule_task(app: AppHandle, s: State<AppState>, id: i64, at: Option<i64>) -> R<Task> {
    write(&app, &s, |d, n| d.reschedule_task(id, at, n))
}

// ---------- projects / presets / settings ----------
#[tauri::command]
fn get_projects(s: State<AppState>) -> R<Vec<Project>> {
    read(&s, |d| d.list_projects())
}
#[tauri::command]
fn create_project(app: AppHandle, s: State<AppState>, input: ProjectInput) -> R<Project> {
    write(&app, &s, |d, n| d.create_project(&input, n))
}
#[tauri::command]
fn update_project(app: AppHandle, s: State<AppState>, id: i64, input: ProjectInput) -> R<Project> {
    write(&app, &s, |d, _| d.update_project(id, &input))
}
#[tauri::command]
fn delete_project(app: AppHandle, s: State<AppState>, id: i64) -> R<()> {
    write(&app, &s, |d, n| d.delete_project(id, n))
}
#[tauri::command]
fn get_presets(s: State<AppState>) -> R<Vec<Preset>> {
    read(&s, |d| d.list_presets())
}
#[tauri::command]
fn create_preset(app: AppHandle, s: State<AppState>, input: PresetInput) -> R<Preset> {
    write(&app, &s, |d, n| d.create_preset(&input, n))
}
#[tauri::command]
fn update_preset(app: AppHandle, s: State<AppState>, id: i64, input: PresetInput) -> R<Preset> {
    write(&app, &s, |d, _| d.update_preset(id, &input))
}
#[tauri::command]
fn delete_preset(app: AppHandle, s: State<AppState>, id: i64) -> R<()> {
    write(&app, &s, |d, n| d.delete_preset(id, n))
}
#[tauri::command]
fn get_settings(s: State<AppState>) -> R<Settings> {
    read(&s, |d| d.get_settings())
}
#[tauri::command]
fn update_settings(app: AppHandle, s: State<AppState>, input: Settings) -> R<Settings> {
    write(&app, &s, |d, _| d.update_settings(&input))
}

// ---------- timer ----------
#[tauri::command]
fn timer_get(s: State<AppState>) -> R<TimerState> {
    read(&s, |d| d.timer_state())
}
#[tauri::command]
fn timer_start(app: AppHandle, s: State<AppState>, task_id: i64) -> R<TimerState> {
    write(&app, &s, |d, n| d.timer_start(task_id, n))
}
#[tauri::command]
fn timer_pause(app: AppHandle, s: State<AppState>) -> R<TimerState> {
    write(&app, &s, |d, n| d.timer_pause(n))
}
#[tauri::command]
fn timer_resume(app: AppHandle, s: State<AppState>) -> R<TimerState> {
    write(&app, &s, |d, n| d.timer_resume(n))
}
#[tauri::command]
fn timer_reset(app: AppHandle, s: State<AppState>) -> R<TimerState> {
    write(&app, &s, |d, n| d.timer_reset(n))
}
#[tauri::command]
fn timer_skip(app: AppHandle, s: State<AppState>) -> R<TimerState> {
    write(&app, &s, |d, n| d.timer_skip(n))
}
#[tauri::command]
fn timer_finish_early(app: AppHandle, s: State<AppState>) -> R<TimerState> {
    write(&app, &s, |d, n| d.timer_finish_early(n))
}
#[tauri::command]
fn timer_stop(app: AppHandle, s: State<AppState>) -> R<TimerState> {
    write(&app, &s, |d, n| d.timer_stop(n))
}
/// Reconcile with the clock; returns transitions so the UI can ask "is the task done?".
#[tauri::command]
fn timer_sync(app: AppHandle, s: State<AppState>) -> R<Vec<PhaseChange>> {
    let changes = write(&app, &s, |d, n| d.timer_sync(n))?;
    notifier::deliver_changes(&app, &s, &changes);
    Ok(changes)
}

// ---------- stats ----------
#[tauri::command]
fn weekly_stats(s: State<AppState>, day_starts: Vec<i64>, prev_start: i64) -> R<WeeklyStats> {
    read(&s, |d| d.weekly_stats(&day_starts, prev_start, now_ms()))
}
#[tauri::command]
fn home_summary(s: State<AppState>, day_start: i64, day_end: i64, tz_offset_min: i64) -> R<HomeSummary> {
    read(&s, |d| {
        d.set_tz_offset(tz_offset_min)?;
        d.home_summary(day_start, day_end, tz_offset_min, now_ms())
    })
}

#[tauri::command]
fn reset_statistics(app: AppHandle, s: State<AppState>) -> R<()> {
    write(&app, &s, |d, n| d.reset_statistics(n))
}

// ---------- backup ----------
#[tauri::command]
fn export_data(s: State<AppState>) -> R<String> {
    read(&s, |d| d.export_json(now_ms()))
}
/// Desktop: the UI picked a path with the save dialog; the contents were produced by `export_data`.
#[tauri::command]
fn write_export(path: String, contents: String) -> R<()> {
    std::fs::write(path, contents).map_err(|e| e.to_string())
}
#[tauri::command]
fn import_data(app: AppHandle, s: State<AppState>, json: String) -> R<ImportSummary> {
    write(&app, &s, |d, n| d.import_json(&json, n))
}

// ---------- notifications ----------
/// Route of a notification that fired recently (desktop cannot receive click events).
#[tauri::command]
fn take_pending_route(s: State<AppState>) -> Option<String> {
    let mut p = s.pending_route.lock().ok()?;
    match p.take() {
        Some((route, at)) if now_ms() - at < 10 * 60_000 => Some(route),
        _ => None,
    }
}

#[tauri::command]
fn notification_permission(app: AppHandle, request: bool) -> String {
    let n = app.notification();
    let state = if request { n.request_permission() } else { n.permission_state() };
    let state = match state {
        Ok(p) => p.to_string(),
        Err(_) => "denied".into(),
    };
    if request && state == "granted" {
        // notifications planned before permission existed were dropped by the OS: plan again
        let st = app.state::<AppState>();
        if let Ok(db) = st.db.lock() {
            notifier::replan(&app, &db, now_ms());
        };
    }
    state
}

/// Test notification. On iOS it is *scheduled* `delay_secs` ahead (the same path timers use, delivered by the OS
/// even if the app is in the background); on desktop it is shown immediately. Returns the OS error if it fails.
#[tauri::command]
fn test_notification(app: AppHandle, delay_secs: u64) -> R<()> {
    let b = app.notification().builder().title("Memento").body("Notifications are working.");
    #[cfg(mobile)]
    let b = {
        use tauri_plugin_notification::Schedule;
        let tz = app.state::<AppState>().db.lock().ok().and_then(|d| d.get_settings().ok()).map(|x| x.tz_offset_min).unwrap_or(0);
        let date = notifier::plugin_date(now_ms() + delay_secs as i64 * 1000, tz).ok_or_else(|| "invalid date".to_string())?;
        b.schedule(Schedule::At { date, repeating: false, allow_while_idle: true })
    };
    #[cfg(desktop)]
    let _ = delay_secs;
    b.show().map_err(|e| format!("Could not show a notification: {e}"))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let db = Db::open(&dir.join("memento.db")).map_err(|e| e.to_string())?;
            app.manage(AppState { db: Mutex::new(db), pending_route: Mutex::new(None) });
            // Bring state in line with the wall clock after a restart.
            let handle = app.handle().clone();
            {
                let st = handle.state::<AppState>();
                let changes = st.db.lock().unwrap().timer_sync(now_ms()).unwrap_or_default();
                notifier::deliver_changes(&handle, &st, &changes);
                let db = st.db.lock().unwrap();
                notifier::replan(&handle, &db, now_ms());
            }
            notifier::start_poller(handle);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_tasks, get_tags, create_task, update_task, delete_task, set_task_done, reschedule_task,
            get_projects, create_project, update_project, delete_project,
            get_presets, create_preset, update_preset, delete_preset,
            get_settings, update_settings,
            timer_get, timer_start, timer_pause, timer_resume, timer_reset, timer_skip, timer_finish_early,
            timer_stop, timer_sync,
            weekly_stats, home_summary, reset_statistics, export_data, write_export, import_data,
            take_pending_route, notification_permission, test_notification
        ])
        .run(tauri::generate_context!())
        .expect("error while running Memento");
}
