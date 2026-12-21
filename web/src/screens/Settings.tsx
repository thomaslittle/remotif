import { useEffect, useState } from 'react';
import { Icon } from '../components/Icon';
import { Segmented } from '../components/Segmented';
import { Sheet } from '../components/Sheet';
import { Spinner } from '../components/AsyncState';
import { Button } from '../components/ui/button';
import { Separator } from '../components/ui/separator';
import { useTv } from '../lib/store';
import { messageOf } from '../lib/transport';
import { applyTheme, isStandalone, readTheme } from '../lib/platform';
import type { CompanionSession, PairInfo, ThemeChoice } from '../lib/types';

export function SettingsScreen() {
  const { status, connection, client, disconnect, scanTv, refreshStatus, toast } = useTv();
  const companion = status?.companion ?? null;
  const [theme, setTheme] = useState<ThemeChoice>(() => readTheme());
  const [pair, setPair] = useState<PairInfo | null>(null);
  const [pairError, setPairError] = useState<string | null>(null);
  const [showToken, setShowToken] = useState(false);
  const [disconnectOpen, setDisconnectOpen] = useState(false);
  const [refreshing, setRefreshing] = useState(false);
  const [sessions, setSessions] = useState<CompanionSession[]>([]);
  const [revokeTarget, setRevokeTarget] = useState<CompanionSession | null>(null);

  useEffect(() => {
    let cancelled = false;
    client
      .pair()
      .then((info) => {
        if (!cancelled) {
          setPair(info);
          setPairError(null);
        }
      })
      .catch((problem: unknown) => {
        if (!cancelled) setPairError(messageOf(problem));
      });
    if (companion) {
      client
        .companionSessions()
        .then((list) => {
          if (!cancelled) setSessions(list.sessions);
        })
        .catch(() => undefined);
    }
    return () => {
      cancelled = true;
    };
  }, [client, companion]);

  const chooseTheme = (choice: ThemeChoice) => {
    setTheme(choice);
    applyTheme(choice);
  };

  const copyLink = async () => {
    if (!pair) return;
    const ok = await client.copyText(pair.pair_url);
    toast(ok ? 'Pair link copied' : 'Copy is unavailable in this browser', ok ? 'success' : 'error');
  };

  const copyToken = async () => {
    if (!connection) return;
    const ok = await client.copyText(connection.token);
    toast(ok ? 'Token copied' : 'Copy is unavailable in this browser', ok ? 'success' : 'error');
  };

  const refresh = async () => {
    setRefreshing(true);
    await scanTv();
    await refreshStatus();
    setRefreshing(false);
  };

  const tv = status?.tv ?? null;
  const demo = status?.server.demo ?? false;
  const maskedToken = connection
    ? showToken
      ? connection.token
      : `${connection.token.slice(0, 4)}${'•'.repeat(Math.max(4, connection.token.length - 8))}${connection.token.slice(-4)}`
    : '';

  return (
    <div className="screen screen-settings">
      <header className="page-head">
        <h1 className="screen-title">Settings</h1>
        <p className="sub">The bridge, the TV and this phone. That is the whole network.</p>
      </header>

      <section className="settings-group">
        <div className="settings-head">
          <h2>Connection</h2>
          <span className={`status-chip is-inline ${tv?.connected ? 'is-on' : ''}`}>
            <i className={tv?.connected ? 'is-on' : ''} aria-hidden="true" />
            {demo ? 'Demo TV' : tv?.connected ? 'Live TV' : 'No TV'}
          </span>
        </div>
        <div className="settings-card">
          <Row
            label={companion ? 'TV companion' : 'Bridge'}
            value={connection?.baseUrl ?? 'Not paired'}
            mono
          />
          <Row
            label="Mode"
            value={
              companion
                ? 'TV direct — paired with the launcher, no desktop'
                : demo
                  ? 'Demo — simulated, no TV contacted'
                  : 'Live — through the desktop bridge'
            }
          />
          <Row label="TV" value={tv ? `${tv.name}${tv.transport === 'adb' ? ' · ADB' : ''}` : 'Not selected'} />
          <Row
            label="Change how this phone connects"
            value={companion ? 'Direct to TV is active' : 'Desktop bridge is active'}
          >
            <button
              type="button"
              className="inline-action"
              aria-label="Switch connection mode"
              onClick={() => {
                if (window.confirm('Switch how this phone connects? You will pair again with the other mode.')) {
                  disconnect();
                }
              }}
            >
              Switch…
            </button>
          </Row>
          <p className="settings-note">
            Direct to TV gives designs with exact Undo, the real TV picture, the D-pad and app
            opening. The desktop bridge adds clean up, Home layout, routines and Motif. Switching
            signs this phone out of the current bridge; your TV and its designs are not changed.
          </p>
          {companion ? (
            <Row label="Applied revision" value={`${companion.revision} · ${companion.source}`} mono />
          ) : (
            <Row label="Token" value={maskedToken} mono>
              <button
                type="button"
                className="inline-action"
                onClick={() => setShowToken((value) => !value)}
                aria-label={showToken ? 'Hide token' : 'Show token'}
              >
                {showToken ? 'Hide' : 'Show'}
              </button>
              <button type="button" className="inline-action" onClick={() => void copyToken()}>
                Copy
              </button>
            </Row>
          )}
          {companion && (
            <>
              <Row
                label="Design storage"
                value={
                  companion.path === 'app'
                    ? 'Remotif storage on the TV'
                    : 'Settings.Global remotif_design'
                }
              />
              <Row
                label="Back / Home / Recents"
                value={companion.accessibility ? 'On · accessibility service' : 'Needs accessibility'}
              />
              <Row label="Session" value={companion.session} mono />
            </>
          )}
          {status?.tv_error && <p className="settings-note is-warn">{status.tv_error}</p>}
          {demo && (
            <p className="settings-note is-demo">
              <Icon name="bolt" size={15} />
              Demo bridge: every TV action is simulated and labelled in the status document.
            </p>
          )}
          <div className="settings-actions">
            <Button type="button" variant="secondary" size="sm" onClick={() => void refresh()} disabled={refreshing}>
              {refreshing ? <Spinner size={14} /> : <Icon name="refresh" size={15} />}
              Check TV
            </Button>
            <Button type="button" variant="secondary" size="sm" onClick={() => setDisconnectOpen(true)}>
              <Icon name="x" size={15} />
              Disconnect
            </Button>
          </div>
        </div>
      </section>

      <section className="settings-group">
        <div className="settings-head">
          <h2>{companion ? 'Paired phones' : 'Another phone'}</h2>
          <span className="settings-meta">
            {companion ? 'Revoke from here or on the TV' : 'Pair link'}
          </span>
        </div>
        <div className="settings-card">
          {companion ? (
            <>
              <p className="settings-copy">
                Each phone gets its own token. Revoking one here closes its access immediately;
                the design and Undo on the TV are untouched. A new phone pairs with the code on the
                TV.
              </p>
              <code className="pair-code">{pair?.base_url ?? connection?.baseUrl}</code>
              <div className="settings-actions">
                <Button
                  type="button"
                  variant="primary"
                  size="sm"
                  onClick={async () => {
                    const ok = await client.copyText(pair?.pair_url ?? connection?.baseUrl ?? '');
                    toast(ok ? 'TV address copied' : 'Copy is unavailable in this browser',
                      ok ? 'success' : 'error');
                  }}
                >
                  <Icon name="copy" size={15} />
                  Copy the TV address
                </Button>
              </div>
              {sessions.length === 0 ? (
                <p className="settings-note">Reading paired phones…</p>
              ) : (
                <ul className="package-list">
                  {sessions.map((session) => (
                    <li key={session.id}>
                      <span>
                        {session.label}
                        {session.current ? ' · this phone' : ''}
                      </span>
                      <button
                        type="button"
                        className="inline-action is-danger"
                        onClick={() => setRevokeTarget(session)}
                      >
                        Revoke
                      </button>
                    </li>
                  ))}
                </ul>
              )}
              <p className="settings-note">
                The TV shows the same code to every phone, but a token is issued once per pairing.
                Turning the companion off stops the listener, not the tokens.
              </p>
            </>
          ) : pairError ? (
            <p className="settings-note is-warn">{pairError}</p>
          ) : pair ? (
            <>
              <p className="settings-copy">
                Open this link on another device on the same network, or paste it into the Connect
                screen. It contains the current bridge token.
              </p>
              <code className="pair-code">{showToken ? pair.pair_url : pair.base_url + '/#token=••••'}</code>
              <div className="settings-actions">
                <Button type="button" variant="primary" size="sm" onClick={() => void copyLink()}>
                  <Icon name="copy" size={15} />
                  Copy pair link
                </Button>
                <Button
                  type="button"
                  variant="secondary"
                  size="sm"
                  onClick={() => setShowToken((value) => !value)}
                >
                  {showToken ? 'Hide' : 'Reveal'}
                </Button>
              </div>
              <p className="settings-note">
                The token only works while this bridge is running. A new bridge run creates a new
                token.
              </p>
            </>
          ) : (
            <div className="settings-inline-loading">
              <Spinner size={16} /> Reading the pairing link…
            </div>
          )}
        </div>
      </section>

      <section className="settings-group">
        <div className="settings-head">
          <h2>Appearance</h2>
          <span className="settings-meta">Follows the light</span>
        </div>
        <Segmented
          value={theme}
          onChange={chooseTheme}
          ariaLabel="Theme"
          options={[
            { value: 'system', label: 'System', icon: <Icon name="system" size={16} /> },
            { value: 'light', label: 'Light', icon: <Icon name="sun" size={16} /> },
            { value: 'dark', label: 'Dark', icon: <Icon name="moon" size={16} /> },
          ]}
        />
      </section>

      <section className="settings-group">
        <div className="settings-head">
          <h2>On this phone</h2>
          <span className="settings-meta">{isStandalone() ? 'Installed' : 'Safari / Chrome'}</span>
        </div>
        <div className="settings-card">
          <p className="settings-copy">
            Add Remotif to your Home Screen for a full-screen remote: share → <strong>Add to Home
            Screen</strong>. The app shell is cached; TV actions always need the bridge.
          </p>
        </div>
      </section>

      <section className="settings-group">
        <div className="settings-head">
          <h2>This bridge</h2>
          <span className="settings-meta">API v{status?.api_version ?? 1}</span>
        </div>
        <div className="settings-card">
          <Row label="Bridge version" value={status?.server.version ?? '—'} mono />
          <Row label="App version" value={status?.app.version ?? '—'} mono />
          <Row
            label="Uptime"
            value={status ? formatUptime(status.server.uptime_s) : '—'}
          />
          <div className="capability-grid">
            <Capability
              on={Boolean(status?.capabilities.preview) && !companion}
              label="Preview"
              hint={companion ? 'Desktop' : undefined}
            />
            <Capability
              on={Boolean(status?.capabilities.preview_stream) && !companion}
              label="Live stream"
              hint={companion ? 'Desktop' : status?.capabilities.preview_stream ? 'H.264 to JPEG' : 'Polling'}
            />
            <Capability
              on={Boolean(status?.capabilities.remote)}
              label="Remote"
              hint={companion ? 'Keys + apps' : undefined}
            />
            <Capability
              on={Boolean(status?.capabilities.cleanup)}
              label="Cleanup"
              hint={companion ? 'Desktop' : undefined}
            />
            <Capability
              on={Boolean(status?.capabilities.backups)}
              label="Backups"
              hint={companion ? 'Desktop' : undefined}
            />
            <Capability
              on={Boolean(status?.capabilities.designs)}
              label="Designs"
              hint={status?.capabilities.designs ? (companion ? 'TV-owned' : undefined) : 'Real TV'}
            />
            <Capability
              on={Boolean(status?.capabilities.home)}
              label="Home layout"
              hint="Desktop"
            />
            <Capability
              on={Boolean(status?.capabilities.routines)}
              label="Routines"
              hint="Desktop"
            />
            <Capability
              on={Boolean(status?.capabilities.motif)}
              label="Motif"
              hint={companion ? 'Desktop' : 'Text'}
            />
            <Capability on={false} label="Mirroring" hint="Desktop" />
            <Capability on={false} label="APK install" hint="Desktop" />
          </div>
          <p className="settings-note">
            {companion
              ? 'The TV companion owns designs, applied revisions and exact Undo. Cleanup, routines, Motif, capture and APK installs need the desktop bridge because they use ADB.'
              : 'Designs need Remotif Home 5+ on the TV. Mirroring stays in the desktop app; this bridge pushes live screenshots instead. APK installs need a reviewed package file on the computer.'}
          </p>
          <Separator className="my-2" />
          <p className="settings-note">
            No account. No upstream provider. The bridge only answers on your LAN and requires the
            token on every request.
          </p>
        </div>
      </section>

      <p className="settings-foot">
        Remotif · built for the TV in the room, not a dashboard in the cloud.
      </p>

      <Sheet
        open={disconnectOpen}
        onClose={() => setDisconnectOpen(false)}
        title="Disconnect this phone?"
        tone="danger"
        footer={
          <>
            <Button type="button" variant="secondary" onClick={() => setDisconnectOpen(false)}>
              Stay connected
            </Button>
            <Button type="button" variant="danger" onClick={disconnect}>
              Disconnect
            </Button>
          </>
        }
      >
        <p className="sheet-copy">
          {companion
            ? 'This removes the TV address and this phone’s token from the browser. The TV keeps the applied design, its revision and Undo. Pair again with the code on the TV.'
            : 'This removes the saved bridge address and token from this phone. The TV and the computer are not touched. You can pair again with a new link.'}
        </p>
      </Sheet>

      <Sheet
        open={Boolean(revokeTarget)}
        onClose={() => setRevokeTarget(null)}
        title="Revoke this phone?"
        subtitle={revokeTarget?.label}
        tone="danger"
        footer={
          <>
            <Button type="button" variant="secondary" onClick={() => setRevokeTarget(null)}>
              Keep access
            </Button>
            <Button
              type="button"
              variant="danger"
              onClick={async () => {
                if (!revokeTarget) return;
                const target = revokeTarget;
                setRevokeTarget(null);
                try {
                  await client.revokeCompanionSession(target.id);
                  if (target.current) {
                    disconnect();
                    toast('This phone was revoked. Pair again with the TV’s code.', 'info');
                  } else {
                    setSessions((current) => current.filter((item) => item.id !== target.id));
                    toast(`${target.label} revoked`, 'success');
                  }
                } catch (problem) {
                  toast(messageOf(problem), 'error');
                }
              }}
            >
              Revoke
            </Button>
          </>
        }
      >
        <p className="sheet-copy">
          The token stops working on the next request. The TV keeps its design and Undo; this does
          not change what the TV is showing.
        </p>
      </Sheet>
    </div>
  );
}

function Row({
  label,
  value,
  mono = false,
  children,
}: {
  label: string;
  value: string;
  mono?: boolean;
  children?: React.ReactNode;
}) {
  return (
    <div className="settings-row">
      <span>{label}</span>
      <strong className={mono ? 'is-mono' : undefined}>{value}</strong>
      {children && <span className="settings-row-actions">{children}</span>}
    </div>
  );
}

function Capability({ on, label, hint }: { on: boolean; label: string; hint?: string }) {
  return (
    <span className={`capability ${on ? 'is-on' : ''}`}>
      <Icon name={on ? 'check' : 'x'} size={13} />
      {label}
      {hint && <em>{hint}</em>}
    </span>
  );
}

function formatUptime(seconds: number): string {
  if (seconds < 60) return `${seconds}s`;
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return `${minutes} min`;
  const hours = Math.floor(minutes / 60);
  return `${hours} h ${minutes % 60} min`;
}
