import { api } from '../lib/api';
import { navigate } from '../lib/router';
import { useStore } from '../lib/store';
import { classify, SORTS } from '../lib/tasks';
import { clock, dur } from '../lib/time';
import Icon from '../components/Icon';
import TaskRow from '../components/TaskRow';
import { Empty } from '../components/ui';
import { Ring } from '../components/charts';

const PHASE = { work: 'Focus', rest: 'Rest', long_rest: 'Long rest' };

function Stat({ icon, label, value, sub }) {
  return (
    <div className="stat">
      <span className="stat__icon"><Icon name={icon} size={16} /></span>
      <span className="stat__value">{value}</span>
      <span className="stat__label">{label}</span>
      {sub && <span className="stat__sub">{sub}</span>}
    </div>
  );
}

export default function Home() {
  const { summary, timer, activeTask, tasks, now, remaining, elapsed, projects, act } = useStore();
  const h = new Date(now).getHours();
  const greeting = h < 12 ? 'Good morning' : h < 18 ? 'Good afternoon' : 'Good evening';
  const idle = !timer || timer.status === 'idle';
  const project = projects.find((p) => p.id === activeTask?.projectId);

  const upcoming = tasks
    .filter((t) => ['overdue', 'today', 'upcoming'].includes(classify(t, now, timer?.taskId)))
    .sort(SORTS.scheduled);
  const next = upcoming.find((t) => t.scheduledAt && t.scheduledAt >= now) ?? upcoming[0];
  const groups = [['overdue', 'Overdue'], ['today', 'Today'], ['upcoming', 'Upcoming']].map(([k, l]) => [
    l, upcoming.filter((t) => classify(t, now, timer?.taskId) === k),
  ]).filter(([, l]) => l.length);

  return (
    <div className="page">
      <header className="page__head">
        <div>
          <p className="eyebrow">{new Date(now).toLocaleDateString([], { weekday: 'long', day: 'numeric', month: 'long' })}</p>
          <h1>{greeting}</h1>
        </div>
      </header>

      <section className={`current card ${idle ? 'current--idle' : `current--${timer.phase === 'work' ? 'work' : 'rest'}`}`}>
        {idle ? (
          <div className="current__idle">
            <div>
              <h2>Nothing in progress</h2>
              <p className="muted">{next ? <>Next up: <strong>{next.title}</strong></> : 'Pick a task and start a focus session.'}</p>
            </div>
            <button className="btn btn--primary" onClick={async () => {
              if (next) { const t = await act(() => api.timerStart(next.id)); if (t) navigate('/work'); }
              else navigate('/work');
            }}>
              <Icon name="play" size={16} fill /> {next ? 'Start next task' : 'Go to Work'}
            </button>
          </div>
        ) : (
          <div className="current__live" onClick={() => navigate('/work')} role="button" tabIndex={0}
            onKeyDown={(e) => e.key === 'Enter' && navigate('/work')}>
            <Ring size={120} stroke={7} kind={timer.phase === 'work' ? 'work' : 'rest'} progress={timer.plannedMs ? elapsed / timer.plannedMs : 0}>
              <span className="mini-clock">{clock(remaining)}</span>
            </Ring>
            <div className="current__info">
              <span className="badge badge--live">{PHASE[timer.phase]}{timer.status === 'paused' ? ' · paused' : ''}</span>
              <h2>{activeTask?.title}</h2>
              <p className="muted">{project ? project.name : 'No project'}{activeTask?.estimatedPomodoros ? ` · ${activeTask.completedPomodoros}/${activeTask.estimatedPomodoros} pomodoros` : ''}</p>
              <span className="link">Open Work <Icon name="chevR" size={14} /></span>
            </div>
          </div>
        )}
      </section>

      <section className="stats-grid">
        <Stat icon="work" label="Focus today" value={dur(summary?.workMs)} sub={summary?.restMs ? `${dur(summary.restMs)} rest` : null} />
        <Stat icon="check" label="Tasks done" value={summary?.completedTasks ?? 0} />
        <Stat icon="target" label="Pomodoros" value={summary?.pomodoros ?? 0} />
        <Stat icon="fire" label="Streak" value={`${summary?.streakDays ?? 0}d`} sub={summary?.bestDayMs ? `best day ${dur(summary.bestDayMs)}` : null} />
      </section>

      <section>
        <div className="section-head">
          <h2>Coming up</h2>
          <button className="link" onClick={() => navigate('/tasks')}>All tasks <Icon name="chevR" size={14} /></button>
        </div>
        {groups.length === 0 ? (
          <Empty icon="calendar" title="Nothing scheduled" text="Schedule a task to see it here, in order, with a reminder 10 minutes before it starts."
            action={<button className="btn" onClick={() => navigate('/tasks')}>Plan your day</button>} />
        ) : (
          groups.map(([label, list]) => (
            <div key={label} className="group">
              <h3 className="group__title">{label}</h3>
              <ul className="tasklist">{list.slice(0, 6).map((t) => <TaskRow key={t.id} task={t} compact />)}</ul>
            </div>
          ))
        )}
      </section>
    </div>
  );
}
