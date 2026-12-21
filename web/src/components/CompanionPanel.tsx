import { useEffect, useState } from 'react';
import { Icon } from './Icon';
import { Spinner } from './AsyncState';
import { Button } from './ui/button';
import { useTv } from '../lib/store';
import { messageOf } from '../lib/transport';
import type { CompanionControlApp, RemoteKey } from '../lib/types';

/**
 * The everyday controls the TV itself can honestly do: open an installed app, and Home / Back /
 * Recents plus D-pad while Remotif Home is in front. Volume, power, capture and installs stay in
 * the desktop app and are not offered here.
 */
export function CompanionPanel({ revision, path }: { revision: number; path: string }) {
  const { client, sendKey, status } = useTv();
  const [apps, setApps] = useState<CompanionControlApp[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [launching, setLaunching] = useState<string | null>(null);
  const accessibility = status?.companion?.accessibility ?? false;

  useEffect(() => {
    let cancelled = false;
    client
      .companionControls()
      .then((controls) => {
        if (!cancelled) setApps(controls.apps);
      })
      .catch((problem: unknown) => {
        if (!cancelled) setError(messageOf(problem));
      });
    return () => {
      cancelled = true;
    };
  }, [client]);

  const press = (key: RemoteKey) => {
    void sendKey(key);
  };

  const launch = async (app: CompanionControlApp) => {
    setLaunching(app.package);
    setError(null);
    try {
      await client.launchCompanionApp(app.package);
    } catch (problem) {
      setError(messageOf(problem));
    } finally {
      setLaunching(null);
    }
  };

  return (
    <section className="card companion-card">
      <header className="card-head">
        <div>
          <h2>Straight to the TV</h2>
          <p>
            Revision {revision} · {path === 'app' ? 'stored on the TV' : 'written to the TV settings'}
          </p>
        </div>
        <span className="status-chip is-inline is-on">
          <i className="is-on" aria-hidden="true" />
          Paired
        </span>
      </header>

      <div className="companion-keys">
        <Button variant="secondary" size="sm" type="button" onClick={() => press('home')}>
          <Icon name="homeKey" size={16} />
          Home
        </Button>
        <Button variant="secondary" size="sm" type="button" onClick={() => press('back')}>
          <Icon name="back" size={16} />
          Back
        </Button>
        <Button variant="secondary" size="sm" type="button" onClick={() => press('recents')}>
          <Icon name="menu" size={16} />
          Recents
        </Button>
      </div>
      {!accessibility && (
        <div className="notice">
          <Icon name="alert" size={17} />
          <div>
            <strong>Back, Home and Recents need one TV setting</strong>
            <p>
              Turn Remotif on under Settings › Accessibility on the TV. D-pad keys already work while
              Remotif Home is in front.
            </p>
          </div>
        </div>
      )}

      <div className="section-head is-tight">
        <h2>Apps on the TV</h2>
        <span>{apps ? `${apps.length} launchable` : 'reading…'}</span>
      </div>
      {error && <p className="settings-note is-warn">{error}</p>}
      {!apps && !error && (
        <div className="settings-inline-loading">
          <Spinner size={16} /> Reading the TV's apps…
        </div>
      )}
      {apps && (
        <div className="companion-apps">
          {apps.slice(0, 18).map((app) => (
            <button
              key={app.package}
              type="button"
              className="companion-app"
              onClick={() => void launch(app)}
              disabled={launching === app.package}
            >
              <span>{app.label}</span>
              {launching === app.package ? <Spinner size={14} /> : <Icon name="chevron" size={14} />}
            </button>
          ))}
        </div>
      )}
      <p className="settings-note">
        Launching uses the app's own TV intent. The phone never gets shell access, package installs
        or system-wide input.
      </p>
    </section>
  );
}
