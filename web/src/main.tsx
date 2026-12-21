import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { App } from './App';
import './tailwind.css';
import './styles.css';
import './surfaces.css';
import { applyTheme, readTheme, registerServiceWorker, watchKeyboard } from './lib/platform';

// DEV ONLY: `?demo=bridge|companion|notv|connect|error` swaps in a labelled in-browser demo
// transport for design review and captures. `import.meta.env.DEV` is false in builds, so the
// branch and the demo module are removed from production bundles.
if (import.meta.env.DEV) {
  const scenario = new URLSearchParams(window.location.search).get('demo');
  if (scenario) {
    const [{ createDemoTransport }, { installDevTransport }] = await Promise.all([
      import('./dev/demo-transport'),
      import('./lib/transport'),
    ]);
    installDevTransport(createDemoTransport(scenario));
  }
}

applyTheme(readTheme());
registerServiceWorker();
watchKeyboard();

const root = document.getElementById('root');
if (!root) throw new Error('Remotif root element is missing');

createRoot(root).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
