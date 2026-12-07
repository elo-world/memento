import { useEffect, useState } from 'react';
import { api } from '../lib/api';
import { useStore } from '../lib/store';
import { addDays, dur, startOfDay, startOfWeek, weekBoundaries } from '../lib/time';
import Icon from '../components/Icon';
import { DayBars, Donut } from '../components/charts';
import { Empty, Segmented } from '../components/ui';

function Delta({ cur, prev }) {
  if (!prev && !cur) return <span className="delta">—</span>;
  if (!prev) return <span className="delta delta--up">new</span>;
  const pct = Math.round(((cur - prev) / prev) * 100);
  return <span className={`delta ${pct >= 0 ? 'delta--up' : 'delta--down'}`}>{pct >= 0 ? '↑' : '↓'} {Math.abs(pct)}% vs last week</span>;
}

function Card({ label, value, children }) {
  return (
    <div className="stat stat--card">
      <span className="stat__label">{label}</span>
      <span className="stat__value">{value}</span>
      {children}
    </div>
  );
}

export default function Stats() {
  const { timer, now, tasks } = useStore();
  const [offset, setOffset] = useState(0); // weeks back
  const [by, setBy] = useState('project');
  const [data, setData] = useState(null);
  const weekStart = addDays(startOfWeek(now), -7 * offset);
  const live = timer?.status === 'running' ? Math.floor(now / 30000) : 0; // refresh twice a minute while running

  useEffect(() => {
    let alive = true;
    api.weeklyStats(weekBoundaries(weekStart), addDays(weekStart, -7)).then((d) => alive && setData(d)).catch(() => {});
    return () => { alive = false; };
  }, [weekStart, live, tasks]);

  if (!data) return <div className="page" />;
  const { current: c, previous: p } = data;
  const range = `${new Date(weekStart).toLocaleDateString([], { day: 'numeric', month: 'short' })} – ${new Date(addDays(weekStart, 6)).toLocaleDateString([], { day: 'numeric', month: 'short' })}`;
  const empty = c.workMs === 0 && c.restMs === 0 && c.completedTasks === 0;
  const slices = by === 'mix'
    ? [{ label: 'Work', ms: c.workMs }, { label: 'Rest', ms: c.restMs }].filter((s) => s.ms > 0)
    : { project: data.byProject, task: data.byTask, tag: data.byTag }[by];
  const best = [...data.daily].sort((a, b) => b.workMs - a.workMs)[0];

  return (
    <div className="page">
      <header className="page__head">
        <div>
          <p className="eyebrow">Weekly recap</p>
          <h1>{offset === 0 ? 'This week' : offset === 1 ? 'Last week' : range}</h1>
        </div>
        <div className="weeknav">
          <button className="icon-btn" aria-label="Previous week" onClick={() => setOffset(offset + 1)}><Icon name="chevL" /></button>
          <span>{range}</span>
          <button className="icon-btn" aria-label="Next week" disabled={offset === 0} onClick={() => setOffset(offset - 1)}><Icon name="chevR" /></button>
        </div>
      </header>

      {empty ? (
        <Empty icon="stats" title="No activity this week" text="Complete a focus session and your recap will appear here, built from your real tracked time." />
      ) : (
        <>
          <section className="stats-grid">
            <Card label="Focus time" value={dur(c.workMs)}><Delta cur={c.workMs} prev={p.workMs} /></Card>
            <Card label="Rest time" value={dur(c.restMs)}><Delta cur={c.restMs} prev={p.restMs} /></Card>
            <Card label="Pomodoros" value={c.pomodoros}><Delta cur={c.pomodoros} prev={p.pomodoros} /></Card>
            <Card label="Tasks completed" value={c.completedTasks}><Delta cur={c.completedTasks} prev={p.completedTasks} /></Card>
          </section>

          <section className="card">
            <div className="section-head"><h2>Daily focus</h2>
              {best?.workMs > 0 && <span className="muted">Best day: {new Date(best.start).toLocaleDateString([], { weekday: 'long' })} · {dur(best.workMs)}</span>}
            </div>
            <DayBars days={data.daily} todayStart={startOfDay(now)} />
            <p className="legend-inline"><i className="dot dot--work" /> Focus <i className="dot dot--rest" /> Rest</p>
          </section>

          <section className="card">
            <div className="section-head">
              <h2>Where your time went</h2>
              <Segmented label="Breakdown" value={by} onChange={setBy} options={[
                { value: 'project', label: 'Project' }, { value: 'task', label: 'Task' },
                { value: 'tag', label: 'Tag' }, { value: 'mix', label: 'Work / rest' },
              ]} />
            </div>
            {slices.length ? <Donut slices={slices} /> : <p className="muted">No focus time recorded for this breakdown.</p>}
            {by === 'tag' && <p className="muted small">A task’s time counts toward each of its tags.</p>}
          </section>
        </>
      )}
    </div>
  );
}
