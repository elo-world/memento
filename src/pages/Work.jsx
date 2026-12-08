import { useEffect, useState } from 'react';
import { api, taskToInput } from '../lib/api';
import { navigate, useRoute } from '../lib/router';
import { useStore } from '../lib/store';
import { classify, SORTS } from '../lib/tasks';
import { clock, dur, fmtWhen } from '../lib/time';
import Icon from '../components/Icon';
import TaskForm from '../components/TaskForm';
import { Empty } from '../components/ui';
import { Ring } from '../components/charts';

const PHASE = { work: 'Focus', rest: 'Rest', long_rest: 'Long rest' };

function Picker() {
  const { tasks, presets, settings, now, act } = useStore();
  const { params } = useRoute();
  const open = tasks.filter((t) => t.status === 'open').sort((a, b) => {
    const rank = (t) => ['overdue', 'today', 'upcoming', 'unscheduled'].indexOf(classify(t, now, null));
    return rank(a) - rank(b) || SORTS.smart(a, b);
  });
  const [sel, setSel] = useState(params.task ? Number(params.task) : null);
  const [creating, setCreating] = useState(false);
  useEffect(() => {
    if (sel == null && open.length) setSel(open[0].id);
  }, [open.length]); // eslint-disable-line react-hooks/exhaustive-deps
  const task = open.find((t) => t.id === sel);
  const presetId = task?.presetId ?? settings?.defaultPresetId;

  if (open.length === 0)
    return (
      <>
        <Empty icon="work" title="No task to work on" text="Every focus session belongs to a task. Create one to begin."
          action={<button className="btn btn--primary" onClick={() => setCreating(true)}>New task</button>} />
        {creating && <TaskForm onClose={() => setCreating(false)} onSaved={(t) => setSel(t.id)} />}
      </>
    );

  return (
    <div className="picker">
      <h2>What are you working on?</h2>
      <ul className="picker__list" role="radiogroup" aria-label="Task">
        {open.map((t) => (
          <li key={t.id}>
            <button role="radio" aria-checked={t.id === sel} className={`pick ${t.id === sel ? 'is-on' : ''}`} onClick={() => setSel(t.id)}>
              <span className="pick__title">{t.title}</span>
              <span className="pick__meta">{t.projectName ?? ''}{t.scheduledAt ? `${t.projectName ? ' · ' : ''}${fmtWhen(t.scheduledAt, now)}` : ''}</span>
            </button>
          </li>
        ))}
      </ul>
      {task && (
        <div className="picker__foot">
          <label className="field field--inline">
            <span className="field__label">Timer</span>
            <select value={presetId} onChange={(e) => act(() => api.updateTask(task.id, taskToInput(task, { presetId: Number(e.target.value) })))}>
              {presets.map((p) => <option key={p.id} value={p.id}>{p.name} · {p.workMin}/{p.restMin}{p.longRestMin ? ` · long ${p.longRestMin}` : ''}</option>)}
            </select>
          </label>
          <button className="btn btn--primary btn--lg" onClick={() => act(() => api.timerStart(task.id))}>
            <Icon name="play" size={18} fill /> Start focus
          </button>
        </div>
      )}
    </div>
  );
}

export default function Work() {
  const { timer, activeTask, summary } = useStore();
  const idle = !timer || timer.status === 'idle';

  return (
    <div className="page page--work">
      {idle || !activeTask ? <Picker /> : <Active />}
      {summary && (
        <p className="today-strip">
          Today · <strong>{dur(summary.workMs)}</strong> focus · {dur(summary.restMs)} rest · {summary.pomodoros} pomodoro{summary.pomodoros === 1 ? '' : 's'}
        </p>
      )}
    </div>
  );
}

function Active() {
const { timer, activeTask, presets, projects, elapsed, remaining, now, act, openFinish } = useStore();
  const t = timer;
  useEffect(() => {
    const onKey = (e) => {
      if (e.code !== 'Space' || e.repeat || /^(INPUT|TEXTAREA|SELECT|BUTTON|A)$/.test(e.target.tagName) || document.querySelector('.modal')) return;
      e.preventDefault();
      act(() => (t.status === 'running' ? api.timerPause() : api.timerResume()));
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [t.status, act]);
  const isWork = t.phase === 'work';
  const awaiting = t.status === 'paused' && t.sessionId == null;
  const project = projects.find((p) => p.id === activeTask.projectId);
  const preset = presets.find((p) => p.id === (activeTask.presetId ?? timer.presetId));
  const live = isWork && t.status === 'running' && t.runStartedAt ? Math.max(0, now - t.runStartedAt) : 0;
  const spent = activeTask.spentMs + live;
  const est = activeTask.estimatedPomodoros;
  const doneCycles = activeTask.completedPomodoros;
  const cycleNo = isWork ? doneCycles + 1 : doneCycles;
  const status = t.status === 'running' ? PHASE[t.phase] : awaiting ? `Ready · ${PHASE[t.phase].toLowerCase()}` : 'Paused';

  return (
    <div className={`work work--${isWork ? 'work' : 'rest'}`}>
      <div className="work__task">
        <p className="eyebrow">{project ? <><i className="dot" style={{ background: project.color }} />{project.name}</> : 'No project'}</p>
        <h1>{activeTask.title}</h1>
        {activeTask.tags.length > 0 && <p className="chips">{activeTask.tags.map((x) => <span className="chip chip--sm" key={x}>#{x}</span>)}</p>}
      </div>

      <Ring kind={isWork ? 'work' : 'rest'} progress={t.plannedMs ? elapsed / t.plannedMs : 0} size={320} stroke={9}>
        <span className="work__phase">{status}</span>
        <span className="work__clock" aria-live="off">{clock(remaining)}</span>
        <span className="work__cycle">
          {isWork ? `Pomodoro ${cycleNo}${est ? ` of ${est}` : ''}` : `${doneCycles} pomodoro${doneCycles === 1 ? '' : 's'} done${est ? ` of ${est}` : ''}`}
        </span>
      </Ring>

      {est ? (
        <div className="dots" aria-label={`${doneCycles} of ${est} pomodoros`}>
          {Array.from({ length: Math.min(est, 12) }, (_, i) => <i key={i} className={i < doneCycles ? 'on' : i === doneCycles && isWork ? 'cur' : ''} />)}
        </div>
      ) : null}

      <div className="controls">
        <button className="icon-btn icon-btn--lg" aria-label="Reset phase" title="Reset this phase" onClick={() => act(() => api.timerReset())}><Icon name="reset" /></button>
        {t.status === 'running' ? (
          <button className="btn btn--primary btn--round" onClick={() => act(() => api.timerPause())} aria-label="Pause"><Icon name="pause" size={26} /></button>
        ) : (
          <button className="btn btn--primary btn--round" onClick={() => act(() => api.timerResume())} aria-label={awaiting ? 'Start' : 'Resume'}><Icon name="play" size={26} fill /></button>
        )}
        <button className="icon-btn icon-btn--lg" aria-label="Skip phase" title="Skip this phase (not counted)" onClick={() => act(() => api.timerSkip())}><Icon name="skip" /></button>
      </div>

      <div className="work__actions">
        <button className="btn" onClick={() => act(() => api.timerFinishEarly())}>
          <Icon name={isWork ? 'coffee' : 'work'} size={16} /> {isWork ? 'End session & rest now' : 'Back to work now'}
        </button>
        <button className="btn" onClick={() => openFinish(activeTask.id, 'live')}><Icon name="check" size={16} /> Finish task</button>
        <button className="btn btn--ghost" onClick={() => act(() => api.timerStop(), 'Timer stopped — time kept')}><Icon name="stop" size={14} fill /> Stop</button>
      </div>

      <dl className="kv kv--center">
        <div><dt>On this task</dt><dd>{dur(spent)}</dd></div>
        <div><dt>Pomodoros</dt><dd>{doneCycles}{est ? ` / ${est}` : ''}</dd></div>
        <div><dt>Cycle</dt><dd>{t.cycleCount} / {t.sessionsBeforeLong}{t.longRestMs ? '' : ' (no long break)'}</dd></div>
        <div>
          <dt>Timer</dt>
          <dd>
            <select className="select-bare" value={preset?.id ?? ''} aria-label="Timer preset for this task"
              onChange={(e) => act(() => api.updateTask(activeTask.id, taskToInput(activeTask, { presetId: Number(e.target.value) })), 'Applies from your next session')}>
              {presets.map((p) => <option key={p.id} value={p.id}>{p.name} · {p.workMin}/{p.restMin}</option>)}
            </select>
          </dd>
        </div>
      </dl>
      <button className="link" onClick={() => navigate('/tasks')}>All tasks</button>
    </div>
  );
}
