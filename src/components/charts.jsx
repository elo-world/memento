import { dur } from '../lib/time';

/** Circular countdown. progress 0..1. */
export function Ring({ progress, kind = 'work', size = 300, stroke = 10, children }) {
  const r = (size - stroke) / 2;
  const c = 2 * Math.PI * r;
  return (
    <div className={`ring ring--${kind}`} style={{ width: size, height: size, maxWidth: '100%' }}>
      <svg viewBox={`0 0 ${size} ${size}`} width="100%" height="100%" aria-hidden="true">
        <circle cx={size / 2} cy={size / 2} r={r} className="ring__track" strokeWidth={stroke} fill="none" />
        <circle
          cx={size / 2} cy={size / 2} r={r} className="ring__bar" strokeWidth={stroke} fill="none"
          strokeLinecap="round" strokeDasharray={c} strokeDashoffset={c * (1 - Math.min(1, Math.max(0, progress)))}
          transform={`rotate(-90 ${size / 2} ${size / 2})`}
        />
      </svg>
      <div className="ring__center">{children}</div>
    </div>
  );
}

// Restrained categorical palette (same hues in light/dark via CSS variables).
export const SERIES = ['var(--s1)', 'var(--s2)', 'var(--s3)', 'var(--s4)', 'var(--s5)', 'var(--s6)'];

/** Donut with legend. slices: [{label, ms}] */
export function Donut({ slices, size = 200, stroke = 26 }) {
  const total = slices.reduce((a, s) => a + s.ms, 0);
  const shown = slices.slice(0, 5);
  const rest = slices.slice(5).reduce((a, s) => a + s.ms, 0);
  const items = rest > 0 ? [...shown, { label: 'Other', ms: rest }] : shown;
  const r = (size - stroke) / 2;
  const c = 2 * Math.PI * r;
  let acc = 0;
  return (
    <div className="donut">
      <div className="donut__chart" style={{ width: size, height: size }}>
        <svg viewBox={`0 0 ${size} ${size}`} width="100%" height="100%" role="img"
          aria-label={items.map((i) => `${i.label} ${dur(i.ms)}`).join(', ')}>
          <circle cx={size / 2} cy={size / 2} r={r} fill="none" className="ring__track" strokeWidth={stroke} />
          {items.map((s, i) => {
            const len = (s.ms / total) * c;
            const el = (
              <circle key={s.label} cx={size / 2} cy={size / 2} r={r} fill="none" stroke={SERIES[i % SERIES.length]}
                strokeWidth={stroke} strokeDasharray={`${Math.max(0, len - 2)} ${c}`} strokeDashoffset={-acc}
                transform={`rotate(-90 ${size / 2} ${size / 2})`}><title>{`${s.label}: ${dur(s.ms)}`}</title></circle>
            );
            acc += len;
            return el;
          })}
        </svg>
        <div className="donut__center"><strong>{dur(total)}</strong><span>total</span></div>
      </div>
      <ul className="legend">
        {items.map((s, i) => (
          <li key={s.label}>
            <i className="dot" style={{ background: SERIES[i % SERIES.length] }} />
            <span className="legend__label">{s.label}</span>
            <span className="legend__val">{dur(s.ms)}</span>
            <span className="legend__pct">{Math.round((s.ms / total) * 100)}%</span>
          </li>
        ))}
      </ul>
    </div>
  );
}

/** Daily work (accent) + rest (sage) bars. days: DayStat[] */
export function DayBars({ days, todayStart }) {
  const max = Math.max(1, ...days.map((d) => d.workMs + d.restMs));
  return (
    <div className="bars" role="img" aria-label="Daily work and rest time">
      {days.map((d) => {
        const label = new Date(d.start).toLocaleDateString([], { weekday: 'short' });
        return (
          <div className={`bars__col ${d.start === todayStart ? 'is-today' : ''}`} key={d.start}
            title={`${label}: ${dur(d.workMs)} work, ${dur(d.restMs)} rest, ${d.pomodoros} pomodoros`}>
            <span className="bars__val">{d.workMs ? dur(d.workMs) : ''}</span>
            <div className="bars__stack">
              <div className="bars__rest" style={{ height: `${(d.restMs / max) * 100}%` }} />
              <div className="bars__work" style={{ height: `${(d.workMs / max) * 100}%` }} />
            </div>
            <span className="bars__label">{label}</span>
          </div>
        );
      })}
    </div>
  );
}
