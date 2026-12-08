// Thin typed-by-convention wrapper over the Rust commands. No logic here.
import { invoke } from '@tauri-apps/api/core';

const c = (name, args) => invoke(name, args);

export const api = {
  tasks: () => c('get_tasks'),
  tags: () => c('get_tags'),
  createTask: (input) => c('create_task', { input }),
  updateTask: (id, input) => c('update_task', { id, input }),
  deleteTask: (id) => c('delete_task', { id }),
  setTaskDone: (id, done) => c('set_task_done', { id, done }),
  rescheduleTask: (id, at) => c('reschedule_task', { id, at }),

  projects: () => c('get_projects'),
  createProject: (input) => c('create_project', { input }),
  updateProject: (id, input) => c('update_project', { id, input }),
  deleteProject: (id) => c('delete_project', { id }),

  presets: () => c('get_presets'),
  createPreset: (input) => c('create_preset', { input }),
  updatePreset: (id, input) => c('update_preset', { id, input }),
  deletePreset: (id) => c('delete_preset', { id }),

  settings: () => c('get_settings'),
  updateSettings: (input) => c('update_settings', { input }),

  timer: () => c('timer_get'),
  timerStart: (taskId) => c('timer_start', { taskId }),
  timerPause: () => c('timer_pause'),
  timerResume: () => c('timer_resume'),
  timerReset: () => c('timer_reset'),
  timerSkip: () => c('timer_skip'),
  timerFinishEarly: () => c('timer_finish_early'),
  timerStop: () => c('timer_stop'),
  timerSync: () => c('timer_sync'),

  weeklyStats: (dayStarts, prevStart) => c('weekly_stats', { dayStarts, prevStart }),
  homeSummary: (dayStart, dayEnd, tzOffsetMin) => c('home_summary', { dayStart, dayEnd, tzOffsetMin }),

  exportData: () => c('export_data'),
  writeExport: (path, contents) => c('write_export', { path, contents }),
  importData: (json) => c('import_data', { json }),
  resetStatistics: () => c('reset_statistics'),

  takePendingRoute: () => c('take_pending_route'),
  testNotification: (delaySecs = 10) => c('test_notification', { delaySecs }),
  notificationPermission: (request) => c('notification_permission', { request }),
};

/** Convert a Task back into a TaskInput (for partial updates). */
export const taskToInput = (t, patch = {}) => ({
  title: t.title,
  description: t.description,
  projectId: t.projectId,
  presetId: t.presetId,
  priority: t.priority,
  estimatedPomodoros: t.estimatedPomodoros,
  scheduledAt: t.scheduledAt,
  dueAt: t.dueAt,
  tags: t.tags,
  ...patch,
});
