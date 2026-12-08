import { useMemo, useState } from 'react';
import { api } from '../lib/api';
import { useStore } from '../lib/store';
import { classify, GROUPS, SORTS } from '../lib/tasks';
import { dur } from '../lib/time';
import Icon from '../components/Icon';
import TaskForm from '../components/TaskForm';
import TaskRow from '../components/TaskRow';
import { Confirm, Empty, Field, Modal, Segmented } from '../components/ui';

const COLORS = ['#5E8B72', '#E2553A', '#C9962B', '#4F7CAC', '#8E5C9E', '#A0705A', '#3E9AA0'];

function ProjectForm({ project, onClose }) {
  const { act } = useStore();
  const [f, setF] = useState(project ?? { name: '', description: '', color: COLORS[0] });
  const save = async (e) => {
    e.preventDefault();
    const input = { name: f.name, description: f.description, color: f.color };
    const ok = await act(() => (project ? api.updateProject(project.id, input) : api.createProject(input)), 'Project saved');
    if (ok) onClose();
  };
  return (
    <Modal title={project ? 'Edit project' : 'New project'} onClose={onClose}
      footer={<><button className="btn" onClick={onClose}>Cancel</button>
        <button className="btn btn--primary" form="project-form" disabled={!f.name.trim()}>Save</button></>}>
      <form id="project-form" className="form" onSubmit={save}>
        <Field label="Name"><input value={f.name} onChange={(e) => setF({ ...f, name: e.target.value })} required /></Field>
        <Field label="Description"><textarea rows={3} value={f.description} onChange={(e) => setF({ ...f, description: e.target.value })} /></Field>
        <Field label="Color">
          <div className="swatches">
            {COLORS.map((c) => (
              <button type="button" key={c} className={`swatch ${f.color === c ? 'is-on' : ''}`} style={{ background: c }}
                aria-label={`Color ${c}`} onClick={() => setF({ ...f, color: c })} />
            ))}
          </div>
        </Field>
      </form>
    </Modal>
  );
}

function Projects({ onOpen }) {
  const { projects, act } = useStore();
  const [edit, setEdit] = useState(null);
  const [del, setDel] = useState(null);
  return (
    <>
      <div className="section-head">
        <p className="muted">Time spent on a task counts toward its project automatically.</p>
        <button className="btn" onClick={() => setEdit({})}><Icon name="plus" size={16} /> New project</button>
      </div>
      {projects.length === 0 ? (
        <Empty icon="folder" title="No projects yet" text="Group related tasks to see how much time each area of your work takes." />
      ) : (
        <div className="cards">
          {projects.map((p) => {
            const total = p.openTasks + p.doneTasks;
            return (
              <article key={p.id} className="card project" style={{ '--pc': p.color }}>
                <header>
                  <h3><i className="dot" style={{ background: p.color }} />{p.name}</h3>
                  <span>
                    <button className="icon-btn" aria-label="Edit project" onClick={() => setEdit(p)}><Icon name="edit" size={15} /></button>
                    <button className="icon-btn" aria-label="Delete project" onClick={() => setDel(p)}><Icon name="trash" size={15} /></button>
                  </span>
                </header>
                {p.description && <p className="muted clamp">{p.description}</p>}
                <div className="progress"><i style={{ width: total ? `${(p.doneTasks / total) * 100}%` : 0 }} /></div>
                <dl className="kv">
                  <div><dt>Time</dt><dd>{dur(p.totalMs)}</dd></div>
                  <div><dt>Done</dt><dd>{p.doneTasks}</dd></div>
                  <div><dt>Remaining</dt><dd>{p.openTasks}</dd></div>
                </dl>
                <button className="link" onClick={() => onOpen(p.id)}>View tasks <Icon name="chevR" size={14} /></button>
              </article>
            );
          })}
        </div>
      )}
      {edit && <ProjectForm project={edit.id ? edit : null} onClose={() => setEdit(null)} />}
      {del && <Confirm title="Delete project?" text={`“${del.name}” will be removed. Its tasks and their tracked time are kept, just without a project.`}
        onConfirm={() => act(() => api.deleteProject(del.id), 'Project deleted')} onClose={() => setDel(null)} />}
    </>
  );
}

export default function Tasks() {
  const { tasks, projects, tags, now, timer, act } = useStore();
  const [tab, setTab] = useState('open');
  const [project, setProject] = useState('');
  const [tag, setTag] = useState('');
  const [prio, setPrio] = useState('');
  const [sort, setSort] = useState('smart');
  const [q, setQ] = useState('');
  const [form, setForm] = useState(null); // {task?}
  const [del, setDel] = useState(null);
  const [quick, setQuick] = useState('');

  const addQuick = async (e) => {
    e.preventDefault();
    if (!quick.trim()) return;
    const ok = await act(() => api.createTask({ title: quick.trim(), description: '', projectId: project && project !== 'none' ? Number(project) : null,
      presetId: null, priority: 0, estimatedPomodoros: null, scheduledAt: null, dueAt: null, tags: tag ? [tag] : [] }));
    if (ok) setQuick('');
  };

  const filtered = useMemo(() => tasks.filter((t) =>
    (project === '' || (project === 'none' ? t.projectId == null : t.projectId === Number(project))) &&
    (tag === '' || t.tags.includes(tag)) &&
    (prio === '' || t.priority >= Number(prio)) &&
    (!q || t.title.toLowerCase().includes(q.toLowerCase()))), [tasks, project, tag, prio, q]);

  const open = filtered.filter((t) => t.status === 'open');
  const done = filtered.filter((t) => t.status === 'done').sort((a, b) => b.completedAt - a.completedAt);
  const sorted = [...open].sort(SORTS[sort]);
  const grouped = GROUPS.map(([k, label]) => [label, open.filter((t) => classify(t, now, timer?.taskId) === k).sort(SORTS.smart)]).filter(([, l]) => l.length);
  const filtersOn = project || tag || prio || q;

  const row = (t) => <TaskRow key={t.id} task={t} onEdit={(x) => setForm({ task: x })} onDelete={setDel} />;

  return (
    <div className="page">
      <header className="page__head">
        <h1>Tasks</h1>
        {tab !== 'projects' && <button className="btn btn--primary" onClick={() => setForm({})}><Icon name="plus" size={16} /> New task</button>}
      </header>

      {tab === 'open' && (
        <form className="quickadd" onSubmit={addQuick}>
          <Icon name="plus" size={18} />
          <input value={quick} onChange={(e) => setQuick(e.target.value)} placeholder="Add a task and press Enter" aria-label="Quick add task" />
        </form>
      )}

      <Segmented label="View" value={tab} onChange={setTab} options={[
        { value: 'open', label: `Open · ${tasks.filter((t) => t.status === 'open').length}` },
        { value: 'done', label: 'Completed' },
        { value: 'projects', label: 'Projects' },
      ]} />

      {tab === 'projects' ? (
        <Projects onOpen={(id) => { setProject(String(id)); setTab('open'); }} />
      ) : (
        <>
          <div className="filters">
            <input type="search" placeholder="Search" value={q} onChange={(e) => setQ(e.target.value)} aria-label="Search tasks" />
            <select value={project} onChange={(e) => setProject(e.target.value)} aria-label="Project">
              <option value="">All projects</option><option value="none">No project</option>
              {projects.map((p) => <option key={p.id} value={p.id}>{p.name}</option>)}
            </select>
            <select value={tag} onChange={(e) => setTag(e.target.value)} aria-label="Tag">
              <option value="">All tags</option>{tags.map((t) => <option key={t}>{t}</option>)}
            </select>
            <select value={prio} onChange={(e) => setPrio(e.target.value)} aria-label="Priority">
              <option value="">Any priority</option><option value="3">High</option><option value="2">Medium +</option><option value="1">Low +</option>
            </select>
            {tab === 'open' && (
              <select value={sort} onChange={(e) => setSort(e.target.value)} aria-label="Sort">
                <option value="smart">Smart order</option><option value="scheduled">Scheduled date</option>
                <option value="due">Due date</option><option value="priority">Priority</option><option value="created">Newest</option>
              </select>
            )}
            {filtersOn && <button className="link" onClick={() => { setProject(''); setTag(''); setPrio(''); setQ(''); }}>Clear</button>}
          </div>

          {tab === 'open' && (open.length === 0 ? (
            <Empty icon="tasks" title={filtersOn ? 'No matching tasks' : 'Your list is clear'}
              text={filtersOn ? 'Try changing or clearing the filters.' : 'Add a task, give it a time, and Memento will remind you.'}
              action={!filtersOn && <button className="btn btn--primary" onClick={() => setForm({})}>Create a task</button>} />
          ) : sort === 'smart' ? (
            grouped.map(([label, list]) => (
              <div className="group" key={label}>
                <h3 className="group__title">{label} <span>{list.length}</span></h3>
                <ul className="tasklist">{list.map(row)}</ul>
              </div>
            ))
          ) : (
            <ul className="tasklist">{sorted.map(row)}</ul>
          ))}

          {tab === 'done' && (done.length === 0 ? (
            <Empty icon="check" title="Nothing completed yet" text="Finished tasks appear here, with all their tracked time." />
          ) : (
            <ul className="tasklist">{done.map(row)}</ul>
          ))}
        </>
      )}

      {form && <TaskForm task={form.task} onClose={() => setForm(null)} />}
      {del && <Confirm title="Delete task?" text={`“${del.title}” and all time tracked on it will be permanently removed, including from your statistics.`}
        onConfirm={() => act(() => api.deleteTask(del.id), 'Task deleted')} onClose={() => setDel(null)} />}
    </div>
  );
}
