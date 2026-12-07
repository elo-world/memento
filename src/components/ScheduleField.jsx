import { addDays, fromInput, HOUR, roundUp, startOfDay, toInput } from '../lib/time';

/** Date-time input with quick picks. `value`/`onChange` use epoch ms (or null). */
export default function ScheduleField({ value, onChange, quick = true }) {
  const now = Date.now();
  const picks = [
    ['In 1 hour', roundUp(now + HOUR, 5)],
    ['This evening', startOfDay(now) + 18 * HOUR],
    ['Tomorrow 9:00', addDays(startOfDay(now), 1) + 9 * HOUR],
    ['Next week', addDays(startOfDay(now), 7) + 9 * HOUR],
  ].filter(([, t]) => t > now);
  return (
    <div className="schedule">
      <input type="datetime-local" value={toInput(value)} onChange={(e) => onChange(fromInput(e.target.value))} />
      {quick && (
        <div className="chips">
          {picks.map(([l, t]) => (
            <button type="button" key={l} className="chip chip--btn" onClick={() => onChange(t)}>{l}</button>
          ))}
          {value != null && <button type="button" className="chip chip--btn" onClick={() => onChange(null)}>Clear</button>}
        </div>
      )}
    </div>
  );
}
