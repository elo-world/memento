import { api } from '../lib/api';
import { navigate } from '../lib/router';
import { useStore } from '../lib/store';
import { classify, PRIORITY_LABEL } from '../lib/tasks';
import { dur, fmtWhen } from '../lib/time';
import Icon from './Icon';

export default function TaskRow({ task, onEdit, onDelete, compact = false }) {
  const { act, now, timer, projects } = useStore();
  const kind = classify(task, now, timer?.taskId);
  const done = task.status === 'done';
  const project = projects.find((p) => p.id === task.projectId);
  const live = timer?.taskId === task.id && timer.phase === 'work' && timer.status === 'running' && timer.runStartedAt
    ? Math.max(0, now - timer.runStartedAt) : 0;
  const spent = task.spentMs + live;

  const start = async () => {
    const t = await act(() => api.timerStart(task.id));
    if (t) navigate('/work');
  };

  return (
    <li className={`task task--${kind}`}>
      <button
        className={`check ${done ? 'is-on' : ''}`} aria-label={done ? 'Reopen task' : 'Mark as done'}
        onClick={() => act(() => api.setTaskDone(task.id, !done), done ? 'Task reopened' : 'Task completed')}
      >
        {done && <Icon name="check" size={14} />}
      </button>

      <div className="task__main" onClick={() => onEdit?.(task)}>
        <div className="task__title">
          {task.priority > 0 && <span className={`prio prio--${task.priority}`} title={`${PRIORITY_LABEL[task.priority]} priority`}><Icon name="flag" size={13} fill /></span>}
          <span className={done ? 'is-done' : ''}>{task.title}</span>
          {kind === 'active' && <span className="badge badge--live">In progress</span>}
          {kind === 'overdue' && <span className="badge badge--late">Overdue</span>}
        </div>
        <div className="task__meta">
          {project && <span className="meta"><i className="dot" style={{ background: project.color }} />{project.name}</span>}
          {task.scheduledAt && <span className="meta"><Icon name="calendar" size={13} />{fmtWhen(task.scheduledAt, now)}</span>}
          {task.dueAt && !compact && <span className={`meta ${task.dueAt < now && !done ? 'meta--late' : ''}`}>Due {fmtWhen(task.dueAt, now)}</span>}
          {(task.estimatedPomodoros || task.completedPomodoros > 0) && (
            <span className="meta"><Icon name="target" size={13} />{task.completedPomodoros}{task.estimatedPomodoros ? ` / ${task.estimatedPomodoros}` : ''}</span>
          )}
          {spent > 0 && <span className="meta">{dur(spent)}</span>}
          {!compact && task.tags.map((t) => <span className="chip chip--sm" key={t}>#{t}</span>)}
        </div>
      </div>

      {!compact && (
        <div className="task__actions">
          {!done && <button className="icon-btn" aria-label="Start working" title="Start working" onClick={start}><Icon name="play" size={16} fill /></button>}
          <button className="icon-btn" aria-label="Edit" title="Edit" onClick={() => onEdit?.(task)}><Icon name="edit" size={16} /></button>
          <button className="icon-btn" aria-label="Delete" title="Delete" onClick={() => onDelete?.(task)}><Icon name="trash" size={16} /></button>
        </div>
      )}
    </li>
  );
}
