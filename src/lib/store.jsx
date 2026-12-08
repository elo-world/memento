// Single app-wide store: mirrors backend state, drives the clock, reacts to timer transitions.
import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { api } from './api';
import { navigate } from './router';
import { addDays, startOfDay, tzOffset } from './time';

const Ctx = createContext(null);
export const useStore = () => useContext(Ctx);

const empty = { tasks: [], projects: [], presets: [], tags: [], settings: null, timer: null, summary: null };

export function StoreProvider({ children }) {
  const [data, setData] = useState(empty);
  const [ready, setReady] = useState(false);
  const [now, setNow] = useState(Date.now());
  const [toasts, setToasts] = useState([]);
  const [finish, setFinish] = useState(null); // { taskId, mode: 'live' | 'after' }
  const prevTimer = useRef(null);
  const prompted = useRef(new Set());
  const syncing = useRef(false);
  const nowRef = useRef(now);
  nowRef.current = now;

  const toast = useCallback((message, kind = 'info') => {
    const id = Math.random();
    setToasts((t) => [...t, { id, message, kind }]);
    setTimeout(() => setToasts((t) => t.filter((x) => x.id !== id)), kind === 'error' ? 5000 : 2500);
  }, []);

  const openFinish = useCallback((taskId, mode = 'live') => setFinish({ taskId, mode }), []);

  /** A work phase just ended: ask whether the task is done (once per session). */
  const onWorkEnded = useCallback((taskId, sessionId) => {
    if (!taskId || prompted.current.has(sessionId)) return;
    prompted.current.add(sessionId);
    setFinish({ taskId, mode: 'after' });
  }, []);

  const refresh = useCallback(async () => {
    const t = Date.now();
    const [tasks, projects, presets, tags, settings, timer, summary] = await Promise.all([
      api.tasks(),
      api.projects(),
      api.presets(),
      api.tags(),
      api.settings(),
      api.timer(),
      api.homeSummary(startOfDay(t), addDays(startOfDay(t), 1), tzOffset(t)),
    ]);
    // Detect a natural work-phase completion that happened outside our own sync call (e.g. background poller).
    const prev = prevTimer.current;
    if (
      prev && prev.phase === 'work' && prev.status === 'running' && prev.sessionId !== timer.sessionId &&
      prev.runStartedAt != null && t - prev.runStartedAt + prev.elapsedMs >= prev.plannedMs - 3000
    ) {
      onWorkEnded(prev.taskId, prev.sessionId);
    }
    prevTimer.current = timer;
    setData({ tasks, projects, presets, tags, settings, timer, summary });
    setReady(true);
  }, [onWorkEnded]);

  /** Run a backend call, surface errors as toasts, then refresh. */
  const act = useCallback(
    async (fn, okMsg) => {
      try {
        const r = await fn();
        await refresh();
        if (okMsg) toast(okMsg);
        return r;
      } catch (e) {
        toast(String(e), 'error');
        return undefined;
      }
    },
    [refresh, toast],
  );

  const sync = useCallback(async () => {
    if (syncing.current) return;
    syncing.current = true;
    try {
      const changes = await api.timerSync();
      changes.forEach((c) => {
        if (c.from === 'work') onWorkEnded(c.taskId, c.sessionId);
        else toast(c.to === 'work' ? 'Break over — back to work' : 'Break over');
      });
      await refresh();
    } catch (e) {
      toast(String(e), 'error');
    } finally {
      syncing.current = false;
    }
  }, [refresh, onWorkEnded, toast]);

  const consumePendingRoute = useCallback(async () => {
    try {
      const r = await api.takePendingRoute();
      if (r) navigate(r);
    } catch { /* not available */ }
  }, []);

  // initial load + resume handling (iOS foreground, desktop focus)
  useEffect(() => {
    sync();
    consumePendingRoute();
    const onVisible = () => {
      if (document.visibilityState === 'visible') {
        sync();
        consumePendingRoute();
      }
    };
    document.addEventListener('visibilitychange', onVisible);
    window.addEventListener('focus', onVisible);
    let un = () => {};
    listen('memento://changed', () => refresh()).then((f) => (un = f)).catch(() => {});
    // iOS: tapping a scheduled notification delivers its `route` extra
    import('@tauri-apps/plugin-notification')
      .then((m) => m.onAction?.((n) => n?.extra?.route && navigate(n.extra.route)))
      .catch(() => {});
    return () => {
      document.removeEventListener('visibilitychange', onVisible);
      window.removeEventListener('focus', onVisible);
      un();
    };
  }, [sync, refresh, consumePendingRoute]);

  // ask the OS for notification permission once (iOS never shows the prompt otherwise)
  const asked = useRef(false);
  useEffect(() => {
    if (!ready || asked.current || !data.settings?.notificationsEnabled) return;
    asked.current = true;
    api.notificationPermission(false)
      .then((p) => (p === 'prompt' || p === 'default' ? api.notificationPermission(true) : p))
      .catch(() => {});
  }, [ready, data.settings?.notificationsEnabled]);

  // theme
  useEffect(() => {
    const theme = data.settings?.theme ?? 'system';
    const mq = window.matchMedia('(prefers-color-scheme: dark)');
    const apply = () => (document.documentElement.dataset.theme = theme === 'system' ? (mq.matches ? 'dark' : 'light') : theme);
    apply();
    mq.addEventListener('change', apply);
    return () => mq.removeEventListener('change', apply);
  }, [data.settings?.theme]);

  // clock: fast while running, slow otherwise
  const running = data.timer?.status === 'running';
  useEffect(() => {
    const id = setInterval(() => setNow(Date.now()), running ? 250 : 15000);
    return () => clearInterval(id);
  }, [running]);

  // countdown reached zero -> reconcile with the persisted timer
  const t = data.timer;
  const elapsed = t ? t.elapsedMs + (t.status === 'running' && t.runStartedAt ? Math.max(0, now - t.runStartedAt) : 0) : 0;
  const remaining = t ? Math.max(0, t.plannedMs - elapsed) : 0;
  useEffect(() => {
    if (t?.status === 'running' && remaining <= 0) sync();
  }, [t?.status, remaining <= 0, sync]); // eslint-disable-line react-hooks/exhaustive-deps

  const value = useMemo(
    () => ({
      ...data, ready, now, toasts, finish, elapsed, remaining,
      activeTask: data.tasks.find((x) => x.id === t?.taskId) ?? null,
      refresh, act, sync, toast, openFinish, closeFinish: () => setFinish(null),
    }),
    [data, ready, now, toasts, finish, elapsed, remaining, t, refresh, act, sync, toast, openFinish],
  );
  return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
}
