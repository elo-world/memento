import { useEffect } from 'react';
import { navigate, useRoute } from './lib/router';
import { StoreProvider, useStore } from './lib/store';
import { clock } from './lib/time';
import Icon from './components/Icon';
import FinishDialog from './components/FinishDialog';
import { Toasts } from './components/ui';
import Home from './pages/Home';
import Tasks from './pages/Tasks';
import Work from './pages/Work';
import Stats from './pages/Stats';
import Settings from './pages/Settings';

const NAV = [
  { path: '/', label: 'Home', icon: 'home', page: Home },
  { path: '/tasks', label: 'Tasks', icon: 'tasks', page: Tasks },
  { path: '/work', label: 'Work', icon: 'work', page: Work },
  { path: '/stats', label: 'Stats', icon: 'stats', page: Stats },
  { path: '/settings', label: 'Settings', icon: 'settings', page: Settings },
];

function Shell() {
  const { path } = useRoute();
  const { ready, timer, remaining } = useStore();
  const current = NAV.find((n) => n.path === path) ?? NAV[0];
  const Page = current.page;
  const live = timer && timer.status !== 'idle';

  useEffect(() => { document.querySelector('.main')?.scrollTo(0, 0); }, [path]);

  return (
    <div className="app">
      <nav className="nav" aria-label="Main">
        <div className="nav__brand"><span className="logo" />Memento</div>
        {NAV.map((n) => (
          <a key={n.path} href={`#${n.path}`} className={`nav__item ${n.path === current.path ? 'is-on' : ''}`}
            aria-current={n.path === current.path ? 'page' : undefined} onClick={(e) => { e.preventDefault(); navigate(n.path); }}>
            <Icon name={n.icon} size={20} />
            <span>{n.label}</span>
            {n.path === '/work' && live && (
              <em className={`nav__live ${timer.status === 'running' ? 'is-running' : ''}`}>{clock(remaining)}</em>
            )}
          </a>
        ))}
      </nav>
      <main className="main" key={current.path}>{ready ? <Page /> : <div className="page" />}</main>
      <FinishDialog />
      <Toasts />
    </div>
  );
}

export default function App() {
  return <StoreProvider><Shell /></StoreProvider>;
}
