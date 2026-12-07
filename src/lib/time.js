export const MIN = 60_000;
export const HOUR = 3_600_000;
export const DAY = 86_400_000;
const pad = (n) => String(n).padStart(2, '0');

/** mm:ss countdown text (rounds up so 0:00 only shows when finished). */
export const clock = (ms) => {
  const s = Math.max(0, Math.ceil(ms / 1000));
  return `${pad(Math.floor(s / 60))}:${pad(s % 60)}`;
};

/** "1h 25m", "45m", "<1m" */
export const dur = (ms) => {
  if (!ms || ms <= 0) return '0m';
  const m = Math.round(ms / MIN);
  if (m < 1) return '<1m';
  const h = Math.floor(m / 60);
  return h ? `${h}h ${pad(m % 60)}m` : `${m}m`;
};

export const startOfDay = (t) => {
  const d = new Date(t);
  d.setHours(0, 0, 0, 0);
  return d.getTime();
};
export const addDays = (t, n) => {
  const d = new Date(t);
  d.setDate(d.getDate() + n); // calendar arithmetic: DST-safe
  return d.getTime();
};
/** Local Monday 00:00 of the week containing t. */
export const startOfWeek = (t) => addDays(startOfDay(t), -((new Date(t).getDay() + 6) % 7));
/** 8 local-midnight boundaries Mon..next Mon (the core buckets sessions by these). */
export const weekBoundaries = (weekStart) => Array.from({ length: 8 }, (_, i) => addDays(weekStart, i));
export const tzOffset = (t = Date.now()) => -new Date(t).getTimezoneOffset();

const hm = (t) => new Date(t).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
export const fmtDay = (t, now = Date.now()) => {
  const d0 = startOfDay(now);
  const d = startOfDay(t);
  if (d === d0) return 'Today';
  if (d === addDays(d0, 1)) return 'Tomorrow';
  if (d === addDays(d0, -1)) return 'Yesterday';
  return new Date(t).toLocaleDateString([], { weekday: 'short', day: 'numeric', month: 'short' });
};
export const fmtWhen = (t, now = Date.now()) => `${fmtDay(t, now)} · ${hm(t)}`;
export const fmtHM = hm;

/** <input type="datetime-local"> helpers (local time, minute precision). */
export const toInput = (t) => {
  if (!t) return '';
  const d = new Date(t);
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}`;
};
export const fromInput = (s) => (s ? new Date(s).getTime() : null);

export const roundUp = (t, mins = 15) => Math.ceil(t / (mins * MIN)) * mins * MIN;
