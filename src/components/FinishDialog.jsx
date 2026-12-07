import { useState } from 'react';
import { api } from '../lib/api';
import { useStore } from '../lib/store';
import { addDays, HOUR, startOfDay } from '../lib/time';
import { Modal } from './ui';
import ScheduleField from './ScheduleField';

/**
 * Task completion workflow: ask whether the task is done; if not, offer to schedule another session.
 * Recorded time is never discarded (backend guarantees it).
 *  mode 'after' – the work phase already ended; 'live' – user ends the task mid-session.
 */
export default function FinishDialog() {
  const { finish, closeFinish, tasks, timer, act } = useStore();
  const task = tasks.find((t) => t.id === finish?.taskId);
  const [stage, setStage] = useState('ask');
  const [when, setWhen] = useState(() => addDays(startOfDay(Date.now()), 1) + 9 * HOUR);
  if (!finish || !task) return null;

  const working = finish.mode === 'live' && timer?.taskId === task.id && timer.phase === 'work' && timer.status !== 'idle';
  const close = () => { setStage('ask'); closeFinish(); };

  const done = async () => { await act(() => api.setTaskDone(task.id, true), 'Task completed — nice work'); close(); };
  const notDone = async (at) => {
    await act(async () => {
      if (working) await api.timerFinishEarly(); // end the session, keep its time, start the break
      if (at !== undefined) await api.rescheduleTask(task.id, at);
    }, at ? 'Another session scheduled' : undefined);
    close();
  };

  return (
    <Modal title={finish.mode === 'after' ? 'Session complete' : 'Finish this task?'} onClose={close}
      footer={stage === 'ask' ? (
        <>
          <button className="btn" onClick={close}>{working ? 'Keep working' : 'Not now'}</button>
          <button className="btn" onClick={() => setStage('later')}>Not yet</button>
          <button className="btn btn--primary" onClick={done}>Yes, it’s done</button>
        </>
      ) : (
        <>
          <button className="btn" onClick={() => setStage('ask')}>Back</button>
          <button className="btn" onClick={() => notDone(undefined)}>No new session</button>
          <button className="btn btn--primary" disabled={!when} onClick={() => notDone(when)}>Schedule session</button>
        </>
      )}>
      {stage === 'ask' ? (
        <>
          <p className="finish__task">{task.title}</p>
          <p className="muted">Is this task completed? Your tracked time is kept either way.</p>
        </>
      ) : (
        <>
          <p className="muted">When would you like to work on <strong>{task.title}</strong> again?</p>
          <ScheduleField value={when} onChange={setWhen} />
        </>
      )}
    </Modal>
  );
}
