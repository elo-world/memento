import { describe, expect, it } from 'vitest';
import { clock, dur, fromInput, startOfWeek, toInput, weekBoundaries, addDays } from './time';

describe('time utils', () => {
  it('formats countdowns, rounding up', () => {
    expect(clock(25 * 60_000)).toBe('25:00');
    expect(clock(1)).toBe('00:01');
    expect(clock(-5)).toBe('00:00');
  });
  it('formats durations', () => {
    expect(dur(0)).toBe('0m');
    expect(dur(20_000)).toBe('<1m');
    expect(dur(85 * 60_000)).toBe('1h 25m');
  });
  it('weeks start on Monday and have 8 boundaries', () => {
    const wed = new Date(2023, 10, 15, 14, 0).getTime();
    const mon = startOfWeek(wed);
    expect(new Date(mon).getDay()).toBe(1);
    expect(new Date(mon).getHours()).toBe(0);
    const b = weekBoundaries(mon);
    expect(b).toHaveLength(8);
    expect(b[7]).toBe(addDays(mon, 7));
  });
  it('round-trips datetime-local values', () => {
    const t = new Date(2024, 2, 5, 9, 30).getTime();
    expect(fromInput(toInput(t))).toBe(t);
    expect(fromInput('')).toBeNull();
  });
});
