# Memento

Local-first Pomodoro productivity app. Tauri 2 (Rust) + React. Targets: Linux desktop, iPhone. No account, no network.

## Layout
```
crates/memento-core/   Pure Rust: SQLite schema+migrations, tasks/projects/presets, timer engine, stats,
                       notification planning. 18 unit tests, no UI/OS dependencies.
src-tauri/             Thin Tauri shell: command bindings, notification delivery (desktop poller / iOS scheduling)
src/                   React frontend (Vite). lib/ = api, store, router, time; components/; pages/; styles/ (modular CSS)
```
Rule: business logic only in `memento-core`; the shell only binds and delivers; the UI only renders.

## Data model (`crates/memento-core/migrations/001_init.sql`)
`tasks`, `projects`, `tags`+`task_tags`, `timer_presets`, `task_schedules` (every scheduling change),
`pomodoro_sessions` (one row per phase that actually ran: start/end, `active_ms`, `end_reason`
completed|early|skipped|interrupted, `counted`), `timer_state` (singleton live timer), `productivity_events`
(append-only log), `settings`, `notifications_sent` (dedup). Timestamps are epoch ms UTC. Deletes are soft, so
history/statistics survive. Statistics are computed only from recorded sessions/tasks.

**Migrations:** ordered list in `db.rs` (`MIGRATIONS`), version in `PRAGMA user_version`, each applied in a
transaction at startup. Add `002_*.sql` and append it; never edit a released file. A DB newer than the app is refused.

## Timer reliability
Elapsed = `elapsed_ms + (now - run_started_at)` from persisted timestamps, never an in-memory counter. On launch/resume
`timer_sync(now)` reconciles with the clock and records phase ends at their *exact* end time even if noticed late.
Pause/reset/skip/stop never discard time (it stays on the session; reset/skip/stop mark it `interrupted`/`skipped`).
Finishing a work phase early (or completing the task) counts as a pomodoro and starts the rest immediately.
After a natural phase end the next phase waits for you (setting "auto-start next phase" changes that), so rest time is only
counted when taken.

## Notifications
Core plans them (`plan_notifications`): phase end, task reminder (default 10 min before, configurable), Saturday weekly recap.
- **Linux:** a 5 s poller delivers what is due (state comes from timestamps, so a late tick never loses/duplicates one).
  `tauri-plugin-notification` cannot report clicks on desktop: the notification's route is remembered and the app navigates to
  it (e.g. Statistics) when the window next gains focus (within 10 min).
- **iOS:** no background timers. After every change the shell replaces all pending OS local notifications with the plan
  (max 60 of iOS's 64); iOS delivers them while suspended. Taps carry a `route` extra handled by `onAction`.
  Timer display is recomputed from timestamps on foreground.

## Build & run — Linux
```bash
sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libssl-dev build-essential pkg-config
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh      # Rust >= 1.77
npm install
npm run tauri dev          # development
npm run tauri build        # .deb / .AppImage / .rpm in src-tauri/target/release/bundle
```
Tests: `cargo test -p memento-core` and `npm test`.

## Build & deploy — iOS (requires a Mac with Xcode, Apple developer account)
```bash
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
brew install cocoapods
# set bundle id / team in src-tauri/tauri.conf.json: identifier + "bundle.iOS.developmentTeam"
npm install
npm run tauri ios init
npm run tauri ios dev                 # simulator / device
npm run tauri ios build               # IPA for TestFlight / App Store
```
No extra entitlements are needed for local notifications; the app asks permission at runtime (Settings → Allow).

## Platform limitations
- Desktop notification clicks aren't delivered by the plugin → focus-based navigation (above).
- iOS cannot run code in the background: phase-end alerts are OS-scheduled; the in-app state catches up on foreground.
  iOS caps pending local notifications at 64 (reminders beyond the soonest 60 are re-planned as time passes).
- Saturday reminder time uses the UTC offset saved at last launch (DST changes apply after the next launch).
- Per-tag time counts a task's time in every one of its tags (pie shares can exceed 100% of work time).

## Status / verification
Verified here: core tests (18), frontend tests, production frontend build, `cargo check` of the Linux shell, UI smoke
test in a browser with a stubbed backend (no JS errors, all 5 pages). **Not verified here:** running the Tauri app on
Linux/iOS and the iOS-only notification code path (compiled only on an iOS target).

## iOS without a Mac (GitHub Actions + SideStore)
`.github/workflows/ios-unsigned.yml` (push to `main` or manual run) builds the native app on a macOS runner and
uploads `Memento-unsigned-ipa` (an **unsigned** IPA). It is not installable as-is: open the SideStore app on your iPhone,
add the IPA (download the artifact, unzip, transfer it) and SideStore signs it with your Apple ID. Free accounts: 7-day
signing, refreshed by SideStore; max 3 sideloaded apps. No certificates or secrets are stored in GitHub; signing is
disabled in CI via an xcconfig and a placeholder team id. Note: the `gen/` Xcode project is regenerated in CI (git-ignored).

## Backup: export / import
Settings → Data → **Export** writes one versioned JSON file (`{app, format, schemaVersion, exportedAt, settings, data}`) with tasks, projects, tags, presets, schedule history, all sessions, the event log and settings, so statistics are rebuilt exactly. On iOS it opens the share sheet (Save to Files, AirDrop…); on desktop a save dialog. **Import** validates the file, then *replaces* all data in a single transaction (a bad file changes nothing) and stops any running timer. The live timer and per-device notification bookkeeping are not exported. Files from a newer app version are refused.
