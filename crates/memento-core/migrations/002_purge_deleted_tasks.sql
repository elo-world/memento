-- Deleting a task now removes its history too. Purge tasks soft-deleted by v1 (and everything that pointed at them).
DELETE FROM pomodoro_sessions WHERE task_id IN (SELECT id FROM tasks WHERE deleted_at IS NOT NULL);
DELETE FROM productivity_events WHERE task_id IN (SELECT id FROM tasks WHERE deleted_at IS NOT NULL);
DELETE FROM task_schedules WHERE task_id IN (SELECT id FROM tasks WHERE deleted_at IS NOT NULL);
DELETE FROM task_tags WHERE task_id IN (SELECT id FROM tasks WHERE deleted_at IS NOT NULL);
DELETE FROM tasks WHERE deleted_at IS NOT NULL;
