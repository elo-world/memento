import { addDays, startOfDay } from './time';

/** active | overdue | today | upcoming | unscheduled | done */
export function classify(task, now, activeTaskId) {
  if (task.status === 'done') return 'done';
  if (task.id === activeTaskId) return 'active';
  if (task.dueAt && task.dueAt < now) return 'overdue';
  if (task.scheduledAt) {
    if (task.scheduledAt < now) return 'overdue';
    return task.scheduledAt < addDays(startOfDay(now), 1) ? 'today' : 'upcoming';
  }
  return 'unscheduled';
}

const bySched = (a, b) => (a.scheduledAt ?? Infinity) - (b.scheduledAt ?? Infinity);
const byPrio = (a, b) => b.priority - a.priority;

export const SORTS = {
  smart: (a, b) => bySched(a, b) || byPrio(a, b) || b.createdAt - a.createdAt,
  scheduled: (a, b) => bySched(a, b) || b.createdAt - a.createdAt,
  due: (a, b) => (a.dueAt ?? Infinity) - (b.dueAt ?? Infinity) || bySched(a, b),
  priority: (a, b) => byPrio(a, b) || bySched(a, b),
  created: (a, b) => b.createdAt - a.createdAt,
};

export const GROUPS = [
  ['active', 'In progress'],
  ['overdue', 'Overdue'],
  ['today', 'Today'],
  ['upcoming', 'Upcoming'],
  ['unscheduled', 'Unscheduled'],
];

export const PRIORITY_LABEL = ['', 'Low', 'Medium', 'High'];
