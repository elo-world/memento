import { useEffect, useRef, useState } from 'react';
import { api } from '../lib/api';
import { useStore } from '../lib/store';
import Icon from '../components/Icon';
import { save } from '@tauri-apps/plugin-dialog';
import { Confirm, Field, Modal, Segmented } from '../components/ui';

function Toggle({ checked, onChange, label, hint }) {
  return (
    <label className="row">
      <span><strong>{label}</strong>{hint && <small>{hint}</small>}</span>
      <input type="checkbox" role="switch" className="switch" checked={checked} onChange={(e) => onChange(e.target.checked)} />
    </label>
  );
}

function PresetForm({ preset, onClose }) {
  const { act } = useStore();
  const [f, setF] = useState(preset ?? { name: '', workMin: 25, restMin: 5, longRestMin: 15, sessionsBeforeLong: 4 });
  const num = (k) => (e) => setF({ ...f, [k]: Number(e.target.value) });
  const longOn = f.longRestMin > 0;
  const save = async (e) => {
    e.preventDefault();
    const input = { name: f.name, workMin: f.workMin, restMin: f.restMin, longRestMin: longOn ? f.longRestMin : 0, sessionsBeforeLong: f.sessionsBeforeLong };
    const ok = await act(() => (preset ? api.updatePreset(preset.id, input) : api.createPreset(input)), 'Preset saved');
    if (ok) onClose();
  };
  return (
    <Modal title={preset ? 'Edit timer preset' : 'New timer preset'} onClose={onClose}
      footer={<><button className="btn" onClick={onClose}>Cancel</button><button className="btn btn--primary" form="preset-form" disabled={!f.name.trim()}>Save</button></>}>
      <form id="preset-form" className="form" onSubmit={save}>
        <Field label="Name"><input value={f.name} onChange={(e) => setF({ ...f, name: e.target.value })} placeholder="e.g. Deep work 90/15" required /></Field>
        <div className="form__row">
          <Field label="Work (minutes)"><input type="number" min="1" max="600" value={f.workMin} onChange={num('workMin')} /></Field>
          <Field label="Rest (minutes)"><input type="number" min="1" max="600" value={f.restMin} onChange={num('restMin')} /></Field>
        </div>
        <Toggle label="Long break" hint="Take a longer rest every few sessions" checked={longOn}
          onChange={(on) => setF({ ...f, longRestMin: on ? 15 : 0 })} />
        {longOn && (
          <div className="form__row">
            <Field label="Long break (minutes)"><input type="number" min="1" max="600" value={f.longRestMin} onChange={num('longRestMin')} /></Field>
            <Field label="After this many sessions"><input type="number" min="1" max="50" value={f.sessionsBeforeLong} onChange={num('sessionsBeforeLong')} /></Field>
          </div>
        )}
      </form>
    </Modal>
  );
}

export default function Settings() {
  const { settings, presets, act, toast } = useStore();
  const [perm, setPerm] = useState('…');
  const [edit, setEdit] = useState(null);
  const [del, setDel] = useState(null);
  const [resetOpen, setResetOpen] = useState(false);
  const [pending, setPending] = useState(null); // { json, summary } awaiting import confirmation
  const fileRef = useRef(null);
  const exportData = async () => {
    try {
      const json = await api.exportData();
      const name = `memento-backup-${new Date().toISOString().slice(0, 10)}.json`;
      const file = new File([json], name, { type: 'application/json' });
      if (navigator.canShare?.({ files: [file] })) { // iOS: share sheet → Save to Files / AirDrop
        await navigator.share({ files: [file], title: name });
      } else {
        const path = await save({ defaultPath: name, filters: [{ name: 'Memento backup', extensions: ['json'] }] });
        if (!path) return;
        await api.writeExport(path, json);
        toast('Backup saved');
      }
    } catch (e) { if (e?.name !== 'AbortError') toast(String(e?.message ?? e), 'error'); }
  };
  const pickFile = async (e) => {
    const f = e.target.files?.[0];
    e.target.value = '';
    if (!f) return;
    try {
      const json = await f.text();
      const d = JSON.parse(json);
      if (d.app !== 'memento') throw new Error('This file is not a Memento backup');
      const n = (t) => d.data?.[t]?.length ?? 0;
      setPending({ json, tasks: n('tasks'), projects: n('projects'), sessions: n('pomodoro_sessions'), at: d.exportedAt });
    } catch (err) { toast(err instanceof SyntaxError ? 'Not a valid backup file' : String(err.message), 'error'); }
  };
  useEffect(() => { api.notificationPermission(false).then(setPerm).catch(() => setPerm('unavailable')); }, []);
  if (!settings) return null;
  const upd = (patch) => act(() => api.updateSettings({ ...settings, ...patch }));
  const granted = perm === 'granted';

  return (
    <div className="page">
      <header className="page__head"><h1>Settings</h1></header>

      <section className="card">
        <h2>Appearance</h2>
        <Segmented label="Theme" value={settings.theme} onChange={(theme) => upd({ theme })}
          options={[{ value: 'system', label: 'System' }, { value: 'light', label: 'Light' }, { value: 'dark', label: 'Dark' }]} />
      </section>

      <section className="card">
        <div className="section-head">
          <h2>Timer presets</h2>
          <button className="btn" onClick={() => setEdit({})}><Icon name="plus" size={16} /> New preset</button>
        </div>
        <ul className="presets">
          {presets.map((p) => (
            <li key={p.id}>
              <label className="preset">
                <input type="radio" name="default-preset" checked={settings.defaultPresetId === p.id} onChange={() => upd({ defaultPresetId: p.id })} />
                <span className="preset__main">
                  <strong>{p.name}</strong>
                  <small>{p.workMin} min work · {p.restMin} min rest{p.longRestMin ? ` · ${p.longRestMin} min long break every ${p.sessionsBeforeLong}` : ''}</small>
                </span>
                {settings.defaultPresetId === p.id && <span className="badge">Default</span>}
              </label>
              <span>
                <button className="icon-btn" aria-label={`Edit ${p.name}`} onClick={() => setEdit(p)}><Icon name="edit" size={16} /></button>
                {!p.builtin && settings.defaultPresetId !== p.id && <button className="icon-btn" aria-label={`Delete ${p.name}`} onClick={() => setDel(p)}><Icon name="trash" size={16} /></button>}
              </span>
            </li>
          ))}
        </ul>
        <p className="muted small">The default applies to tasks without their own timer. Assign a preset per task when creating or editing it.</p>
        <Toggle label="Auto-start the next phase" hint="Off by default, so rest time is only counted when you actually take it."
          checked={settings.autoStartNext} onChange={(autoStartNext) => upd({ autoStartNext })} />
      </section>

      <section className="card">
        <h2>Notifications</h2>
        <Toggle label="Enable notifications" checked={settings.notificationsEnabled} onChange={(notificationsEnabled) => upd({ notificationsEnabled })} />
        {settings.notificationsEnabled && !granted && (
          <div className="notice">
            <span>System permission: <strong>{perm}</strong>. Memento can’t notify you until it’s granted.</span>
            <button className="btn" onClick={async () => { const r = await api.notificationPermission(true); setPerm(r); if (r !== 'granted') toast('Enable notifications for Memento in system settings', 'error'); }}>Allow</button>
          </div>
        )}
        <div className="row">
          <span><strong>Test notification</strong><small>iPhone: arrives in 10 s — switch apps or lock the screen to check. Linux: shows now.</small></span>
          <button className="btn" onClick={async () => { try { await api.testNotification(); toast('Scheduled — lock your phone / switch apps and wait ~10 s'); } catch (e) { toast(String(e), 'error'); } }}>Send test</button>
        </div>
        <Field label="Remind me before scheduled tasks">
          <select value={settings.reminderLeadMin} onChange={(e) => upd({ reminderLeadMin: Number(e.target.value) })} style={{ maxWidth: 200 }}>
            {[0, 5, 10, 15, 30, 60].map((m) => <option key={m} value={m}>{m === 0 ? 'At start time' : `${m} minutes before`}</option>)}
          </select>
        </Field>
        <Toggle label="Weekly recap on Saturday" hint="Opens your statistics" checked={settings.weeklyReminder} onChange={(weeklyReminder) => upd({ weeklyReminder })} />
        {settings.weeklyReminder && (
          <Field label="Recap time">
            <select value={settings.weeklyReminderHour} onChange={(e) => upd({ weeklyReminderHour: Number(e.target.value) })} style={{ maxWidth: 200 }}>
              {Array.from({ length: 24 }, (_, h) => <option key={h} value={h}>{String(h).padStart(2, '0')}:00</option>)}
            </select>
          </Field>
        )}
      </section>

      <section className="card">
        <h2>Data</h2>
        <div className="row">
          <span><strong>Reset statistics</strong><small>Erases all tracked time, pomodoros and history. Your tasks, projects and presets are kept.</small></span>
          <button className="btn btn--danger-ghost" onClick={() => setResetOpen(true)}>Reset…</button>
        </div>
        <div className="row">
          <span><strong>Export data</strong><small>Save everything (tasks, projects, presets, history, settings) to a single file.</small></span>
          <button className="btn" onClick={exportData}>Export…</button>
        </div>
        <div className="row">
          <span><strong>Import data</strong><small>Restore from a Memento backup. This replaces all current data.</small></span>
          <button className="btn" onClick={() => fileRef.current?.click()}>Import…</button>
          <input ref={fileRef} type="file" accept=".json,application/json" hidden onChange={pickFile} />
        </div>
      </section>

      <section className="card">
        <h2>About</h2>
        <p className="muted">Memento stores everything on this device in a local database. No account, no network. Version 0.1.0.</p>
      </section>

      {resetOpen && <Confirm title="Reset all statistics?" confirmLabel="Reset statistics"
        text="All tracked work and rest time, pomodoro counts, project totals and weekly history will be permanently erased, and any running timer is stopped. Tasks, projects and presets stay. This cannot be undone."
        onConfirm={() => act(() => api.resetStatistics(), 'Statistics reset')} onClose={() => setResetOpen(false)} />}
      {pending && <Confirm title="Replace all data with this backup?" confirmLabel="Import and replace"
        text={`The backup has ${pending.tasks} tasks, ${pending.projects} projects and ${pending.sessions} sessions${pending.at ? `, exported ${new Date(pending.at).toLocaleString()}` : ''}. Everything currently in Memento will be replaced, and any running timer is stopped. Export first if you want to keep the current data.`}
        onConfirm={() => act(() => api.importData(pending.json), 'Data imported')} onClose={() => setPending(null)} />}
      {edit && <PresetForm preset={edit.id ? edit : null} onClose={() => setEdit(null)} />}
      {del && <Confirm title="Delete preset?" text={`Tasks using “${del.name}” will fall back to the default timer.`}
        onConfirm={() => act(() => api.deletePreset(del.id), 'Preset deleted')} onClose={() => setDel(null)} />}
    </div>
  );
}
