// Tiny hash router: works the same in desktop and iOS webviews and lets notifications deep-link ("/work?task=3").
import { useSyncExternalStore } from 'react';

const subscribe = (cb) => {
  window.addEventListener('hashchange', cb);
  return () => window.removeEventListener('hashchange', cb);
};
const snapshot = () => window.location.hash.slice(1) || '/';

export function navigate(to) {
  const next = to.startsWith('/') ? to : `/${to}`;
  if (snapshot() !== next) window.location.hash = next;
}

export function useRoute() {
  const raw = useSyncExternalStore(subscribe, snapshot);
  const [path, query = ''] = raw.split('?');
  return { path, params: Object.fromEntries(new URLSearchParams(query)) };
}
