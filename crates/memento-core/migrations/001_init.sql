-- Memento schema v1. All timestamps are unix epoch milliseconds (UTC).
-- Rows are soft-deleted (deleted_at) so historical records survive deletion.

CREATE TABLE projects (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL,
  description TEXT NOT NULL DEFAULT '',
  color TEXT NOT NULL DEFAULT '#5E8B72',
  created_at INTEGER NOT NULL,
  deleted_at INTEGER
);

CREATE TABLE tags (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL UNIQUE COLLATE NOCASE
);

CREATE TABLE timer_presets (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL,
  work_min INTEGER NOT NULL CHECK (work_min > 0),
  rest_min INTEGER NOT NULL CHECK (rest_min > 0),
  long_rest_min INTEGER NOT NULL DEFAULT 0 CHECK (long_rest_min >= 0), -- 0 = no long break
  sessions_before_long INTEGER NOT NULL DEFAULT 4 CHECK (sessions_before_long > 0),
  builtin INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  deleted_at INTEGER
);

CREATE TABLE tasks (
  id INTEGER PRIMARY KEY,
  title TEXT NOT NULL,
  description TEXT NOT NULL DEFAULT '',
  project_id INTEGER REFERENCES projects(id),
  preset_id INTEGER REFERENCES timer_presets(id),
  priority INTEGER NOT NULL DEFAULT 0 CHECK (priority BETWEEN 0 AND 3),
  estimated_pomodoros INTEGER,
  scheduled_at INTEGER,
  due_at INTEGER,
  status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open','done')),
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  completed_at INTEGER,
  deleted_at INTEGER
);
CREATE INDEX idx_tasks_sched ON tasks(scheduled_at);
CREATE INDEX idx_tasks_project ON tasks(project_id);

CREATE TABLE task_tags (
  task_id INTEGER NOT NULL REFERENCES tasks(id),
  tag_id INTEGER NOT NULL REFERENCES tags(id),
  PRIMARY KEY (task_id, tag_id)
);

-- History of every (re)scheduling of a task.
CREATE TABLE task_schedules (
  id INTEGER PRIMARY KEY,
  task_id INTEGER NOT NULL REFERENCES tasks(id),
  scheduled_at INTEGER,          -- NULL = unscheduled
  set_at INTEGER NOT NULL,
  reason TEXT NOT NULL           -- created | edited | rescheduled
);
CREATE INDEX idx_sched_task ON task_schedules(task_id);

-- One row per phase that actually started. active_ms = real elapsed running time.
CREATE TABLE pomodoro_sessions (
  id INTEGER PRIMARY KEY,
  task_id INTEGER REFERENCES tasks(id),
  kind TEXT NOT NULL CHECK (kind IN ('work','rest','long_rest')),
  planned_ms INTEGER NOT NULL,
  started_at INTEGER NOT NULL,
  ended_at INTEGER,              -- NULL while in progress
  active_ms INTEGER NOT NULL DEFAULT 0,
  end_reason TEXT,               -- completed | early | skipped | interrupted
  counted INTEGER NOT NULL DEFAULT 0, -- 1 = counts as a finished pomodoro
  preset_id INTEGER REFERENCES timer_presets(id)
);
CREATE INDEX idx_sessions_started ON pomodoro_sessions(started_at);
CREATE INDEX idx_sessions_task ON pomodoro_sessions(task_id);

-- Singleton row: the live timer. Elapsed = elapsed_ms + (now - run_started_at) while running.
CREATE TABLE timer_state (
  id INTEGER PRIMARY KEY CHECK (id = 1),
  status TEXT NOT NULL DEFAULT 'idle',
  phase TEXT NOT NULL DEFAULT 'work',
  task_id INTEGER,
  session_id INTEGER,
  preset_id INTEGER,
  planned_ms INTEGER NOT NULL DEFAULT 0,
  elapsed_ms INTEGER NOT NULL DEFAULT 0,
  run_started_at INTEGER,
  cycle_count INTEGER NOT NULL DEFAULT 0,
  work_ms INTEGER NOT NULL DEFAULT 0,
  rest_ms INTEGER NOT NULL DEFAULT 0,
  long_rest_ms INTEGER NOT NULL DEFAULT 0,
  sessions_before_long INTEGER NOT NULL DEFAULT 4
);
INSERT INTO timer_state (id) VALUES (1);

-- Append-only event log for future analytics / sync.
CREATE TABLE productivity_events (
  id INTEGER PRIMARY KEY,
  ts INTEGER NOT NULL,
  kind TEXT NOT NULL,
  task_id INTEGER,
  project_id INTEGER,
  session_id INTEGER,
  payload TEXT NOT NULL DEFAULT '{}'
);
CREATE INDEX idx_events_ts ON productivity_events(ts);
CREATE INDEX idx_events_kind ON productivity_events(kind);

CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);

-- De-duplication of delivered notifications.
CREATE TABLE notifications_sent (key TEXT PRIMARY KEY, sent_at INTEGER NOT NULL);

-- Seed: default presets (long break is optional and editable).
INSERT INTO timer_presets (id,name,work_min,rest_min,long_rest_min,sessions_before_long,builtin,created_at)
VALUES (1,'Short cycle',25,5,15,4,1,0),
       (2,'Long cycle',50,10,30,3,1,0);
INSERT INTO settings (key,value) VALUES ('default_preset_id','1');
