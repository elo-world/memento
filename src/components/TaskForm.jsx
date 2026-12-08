import { useState } from 'react';
import { api, taskToInput } from '../lib/api';
import { useStore } from '../lib/store';
import { Confirm, Field, Modal, Segmented } from './ui';
import ScheduleField from './ScheduleField';
import Icon from './Icon';

const PRIORITIES = [
  { value: 0, label: 'None' }, { value: 1, label: 'Low' }, { value: 2, label: 'Medium' }, { value: 3, label: 'High' },
];

/** Create / edit a task. `task` = existing task or null; `initial` = prefilled fields for new tasks. */
export default function TaskForm({ task, initial = {}, onClose, onSaved }) {
  const { projects, presets, tags: allTags, settings, act } = useStore();
  const [f, setF] = useState(() => (task ? taskToInput(task) : {
    title: '', description: '', projectId: null, presetId: null, priority: 0,
    estimatedPomodoros: null, scheduledAt: null, dueAt: null, tags: [], ...initial,
  }));
  const [tagText, setTagText] = useState('');
  const [newProject, setNewProject] = useState(null);
  const [confirmDel, setConfirmDel] = useState(false);
  const set = (k) => (v) => setF((s) => ({ ...s, [k]: v }));
  const defaultPreset = presets.find((p) => p.id === settings?.defaultPresetId);

  const addTags = (raw) => {
    const add = raw.split(',').map((s) => s.trim().replace(/^#/, '')).filter(Boolean);
    if (add.length) setF((s) => ({ ...s, tags: [...new Set([...s.tags, ...add])] }));
    setTagText('');
  };

  const save = async (e) => {
    e.preventDefault();
    if (!f.title.trim()) return;
    let projectId = f.projectId;
    if (newProject?.trim()) {
      const p = await act(() => api.createProject({ name: newProject.trim(), description: '' }));
      if (p) projectId = p.id;
    }
    const input = { ...f, projectId, tags: tagText.trim() ? [...f.tags, ...tagText.split(',').map((s) => s.trim()).filter(Boolean)] : f.tags };
    const saved = await act(() => (task ? api.updateTask(task.id, input) : api.createTask(input)), task ? 'Task updated' : 'Task created');
    if (saved) {
      onSaved?.(saved);
      onClose();
    }
  };

  return (
    <Modal
      title={task ? 'Edit task' : 'New task'} onClose={onClose} wide
      footer={
        <>
          {task && <button type="button" className="btn btn--danger-ghost" style={{ marginRight: 'auto' }} onClick={() => setConfirmDel(true)}><Icon name="trash" size={15} /> Delete</button>}
          <button type="button" className="btn" onClick={onClose}>Cancel</button>
          <button type="submit" form="task-form" className="btn btn--primary" disabled={!f.title.trim()}>
            {task ? 'Save' : 'Create task'}
          </button>
        </>
      }
    >
      <form id="task-form" className="form" onSubmit={save}>
        <Field label="Title">
          <input value={f.title} onChange={(e) => set('title')(e.target.value)} placeholder="What needs to get done?" required />
        </Field>
        <Field label="Description">
          <textarea rows={3} value={f.description} onChange={(e) => set('description')(e.target.value)} placeholder="Optional details" />
        </Field>

        <div className="form__row">
          <Field label="Project">
            {newProject === null ? (
              <select value={f.projectId ?? ''} onChange={(e) => e.target.value === '__new' ? setNewProject('') : set('projectId')(e.target.value ? Number(e.target.value) : null)}>
                <option value="">No project</option>
                {projects.map((p) => <option key={p.id} value={p.id}>{p.name}</option>)}
                <option value="__new">+ New project…</option>
              </select>
            ) : (
              <input autoFocus value={newProject} onChange={(e) => setNewProject(e.target.value)} placeholder="New project name"
                onKeyDown={(e) => e.key === 'Escape' && (e.stopPropagation(), setNewProject(null))} />
            )}
          </Field>
          <Field label="Timer">
            <select value={f.presetId ?? ''} onChange={(e) => set('presetId')(e.target.value ? Number(e.target.value) : null)}>
              <option value="">Default{defaultPreset ? ` (${defaultPreset.name})` : ''}</option>
              {presets.map((p) => <option key={p.id} value={p.id}>{p.name} · {p.workMin}/{p.restMin}</option>)}
            </select>
          </Field>
        </div>

        <Field label="Tags" hint="Press Enter or comma to add">
          <div className="taginput">
            {f.tags.map((t) => (
              <span className="chip" key={t}>#{t}
                <button type="button" aria-label={`Remove ${t}`} onClick={() => set('tags')(f.tags.filter((x) => x !== t))}><Icon name="x" size={12} /></button>
              </span>
            ))}
            <input list="tag-suggestions" value={tagText} placeholder={f.tags.length ? '' : 'e.g. deep-work'}
              onChange={(e) => (e.target.value.endsWith(',') ? addTags(e.target.value) : setTagText(e.target.value))}
              onKeyDown={(e) => {
                if (e.key === 'Enter' && tagText.trim()) { e.preventDefault(); addTags(tagText); }
                if (e.key === 'Backspace' && !tagText && f.tags.length) set('tags')(f.tags.slice(0, -1));
              }}
              onBlur={() => tagText.trim() && addTags(tagText)} />
            <datalist id="tag-suggestions">{allTags.map((t) => <option key={t} value={t} />)}</datalist>
          </div>
        </Field>

        <Field label="Priority">
          <Segmented label="Priority" value={f.priority} onChange={set('priority')} options={PRIORITIES} />
        </Field>

        <div className="form__row">
          <Field label="Scheduled"><ScheduleField value={f.scheduledAt} onChange={set('scheduledAt')} /></Field>
          <Field label="Due"><ScheduleField value={f.dueAt} onChange={set('dueAt')} quick={false} /></Field>
        </div>

        <Field label="Estimated Pomodoros" hint="Optional — progress is shown against this target">
          <input type="number" min="1" max="99" value={f.estimatedPomodoros ?? ''} style={{ maxWidth: 120 }}
            onChange={(e) => set('estimatedPomodoros')(e.target.value ? Math.max(1, Number(e.target.value)) : null)} />
        </Field>
      </form>
      {confirmDel && <Confirm title="Delete task?" text={`“${task.title}” and all time tracked on it will be permanently removed, including from your statistics.`}
        onConfirm={async () => { if (await act(() => api.deleteTask(task.id), 'Task deleted') !== undefined) onClose(); }} onClose={() => setConfirmDel(false)} />}
    </Modal>
  );
}
