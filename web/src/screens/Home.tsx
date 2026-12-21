import { useEffect, useState } from 'react';
import { StateChip } from '../components/StateChip';
import { DesignThumb, LayoutPreview, TemplateRender, templateRender } from '../components/DesignPreview';
import { connectionLabel } from '../components/AppChrome';
import { messageOf } from '../lib/transport';
import { Icon } from '../components/Icon';
import { MotifMark } from '../components/MotifMark';
import { Dpad, KeyButton } from '../components/Dpad';
import { CompanionPanel } from '../components/CompanionPanel';
import { PreviewCard, PreviewOverlay, usePreview } from '../components/Preview';
import { Sheet } from '../components/Sheet';
import { JobProgress, Spinner } from '../components/AsyncState';
import { Button } from '../components/ui/button';
import { useTv } from '../lib/store';
import { greeting, prettyPackage } from '../lib/format';
import { waitForJob } from '../lib/jobs';
import type { DesignsResponse, Job, Screen } from '../lib/types';

export function HomeScreen({ onNavigate }: { onNavigate: (screen: Screen) => void }) {
  const { status, client, sendKey, refreshStatus, scanTv, toast, linkLost } = useTv();
  const tv = status?.tv ?? null;
  const demo = status?.server.demo ?? false;
  const companion = status?.companion ?? null;
  const caps = status?.capabilities;
  const frame = usePreview(Boolean(tv?.connected));
  const [expanded, setExpanded] = useState(false);
  const [undoOpen, setUndoOpen] = useState(false);
  const [undoJob, setUndoJob] = useState<Job | null>(null);
  const [undoing, setUndoing] = useState(false);
  const connected = Boolean(tv?.connected);
  const undo = status?.undo ?? null;

  const press = (key: Parameters<typeof sendKey>[0]) => {
    void sendKey(key);
  };

  const restore = async () => {
    if (!undo || undoing) return;
    setUndoing(true);
    setUndoJob(null);
    try {
      const job = await client.undoCleanup(undo.backup_id);
      setUndoJob(job);
      const done = await waitForJob(client, job.id, setUndoJob);
      if (done.state === 'error') {
        toast(done.error ?? 'The restore needs attention.', 'error');
        return;
      }
      toast('Original app states restored and verified.', 'success');
      setUndoOpen(false);
      await refreshStatus();
    } catch (problem) {
      toast(problem instanceof Error ? problem.message : 'The restore did not finish.', 'error');
    } finally {
      setUndoing(false);
    }
  };

  const scan = async () => {
    await scanTv();
    await refreshStatus();
  };

  const state = connectionLabel(status, linkLost);

  return (
    <div className="screen screen-home is-wide">
      <section className="home-intro">
        <p className="state-line">
          <StateChip kind={demo ? 'demo' : connected ? 'tv' : 'muted'}>
            {state.word} · {state.detail}
          </StateChip>
        </p>
        <h1 className="screen-title">{connected ? tv?.name ?? 'Your TV' : 'Let’s find your TV'}</h1>
        <p className="sub">
          {connected
            ? demo
              ? `${greeting()}. Simulated screen, apps and cleanup; nothing here reaches a TV.`
              : companion
                ? `${greeting()}. Paired directly with the TV: designs are applied and undone on the TV itself.`
                : `${greeting()}. Everything here talks only to this TV, on your network.`
            : companion
              ? 'The TV is not answering. Check the companion is still on in the TV’s Phone screen.'
              : 'Remotif on the computer holds the TV connection. Select the TV there, or pair this phone with the TV directly.'}
        </p>
      </section>

      {connected ? (
        <div className="home-grid">
          <div className="home-main">
            <PreviewCard
              frame={frame}
              tvName={tv?.name ?? 'Your TV'}
              demo={demo}
              onExpand={() => setExpanded(true)}
            />
            {companion && <CompanionPanel revision={companion.revision} path={companion.path} />}

            {undo && (
              <button type="button" className="undo-banner" onClick={() => setUndoOpen(true)}>
                <span className="undo-icon">
                  <Icon name="undo" size={19} />
                </span>
                <span>
                  <strong>Clean up can be undone</strong>
                  <em>{undo.changes} apps can return to their exact original state</em>
                </span>
                <Icon name="chevron" size={17} />
              </button>
            )}

            <CurrentDesignCard onNavigate={onNavigate} />
          </div>

          <aside className="home-side">
            <section className="card quick-card" aria-labelledby="quick-remote-title">
              <header className="card-head">
                <div>
                  <h2 id="quick-remote-title">Quick remote</h2>
                  <p>{companion ? 'D-pad and OK inside Remotif Home' : demo ? 'Simulated keys; no TV is contacted' : 'Keys go straight to this TV'}</p>
                </div>
                <button type="button" className="link-button" onClick={() => onNavigate('remote')}>
                  Full remote
                  <Icon name="chevron" size={15} />
                </button>
              </header>
              <div className="quick-grid">
                <Dpad onKey={press} disabled={!connected} />
                {!companion && (
                  <div className="quick-volume">
                    <KeyButton icon="volumeUp" label="Volume up" onPress={() => press('volume_up')} disabled={!connected} />
                    <KeyButton icon="mute" label="Mute" onPress={() => press('mute')} disabled={!connected} />
                    <KeyButton icon="volumeDown" label="Volume down" onPress={() => press('volume_down')} disabled={!connected} />
                  </div>
                )}
              </div>
              <div className="quick-media">
                <KeyButton icon="back" label="Back" onPress={() => press('back')} disabled={!connected} subtle />
                <KeyButton icon="homeKey" label="Home" onPress={() => press('home')} disabled={!connected} subtle />
                {companion ? (
                  <KeyButton icon="menu" label="Recents" onPress={() => press('recents')} disabled={!connected} subtle />
                ) : (
                  <>
                    <KeyButton icon="rewind" label="Rewind" onPress={() => press('rewind')} disabled={!connected} subtle />
                    <KeyButton icon="play" label="Play or pause" onPress={() => press('play_pause')} disabled={!connected} subtle />
                    <KeyButton icon="forward" label="Fast forward" onPress={() => press('fast_forward')} disabled={!connected} subtle />
                  </>
                )}
              </div>
            </section>

            <nav className="shortcut-list" aria-label="More for this TV">
              {caps?.motif && (
                <button type="button" className="shortcut" onClick={() => onNavigate('motif')}>
                  <MotifMark size={18} />
                  <span>
                    <strong>Ask Motif</strong>
                    <em>Talk a change through; it never writes to the TV on its own</em>
                  </span>
                  <Icon name="chevron" size={16} />
                </button>
              )}
              {caps?.cleanup && (
                <button type="button" className="shortcut" onClick={() => onNavigate('cleanup')}>
                  <Icon name="sparkle" size={18} />
                  <span>
                    <strong>Clean up</strong>
                    <em>Preview which apps turn off, with a saved original</em>
                  </span>
                  <Icon name="chevron" size={16} />
                </button>
              )}
              <button type="button" className="shortcut" onClick={() => onNavigate('library')}>
                <Icon name="library" size={18} />
                <span>
                  <strong>Health &amp; apps</strong>
                  <em>Storage, memory and what is installed</em>
                </span>
                <Icon name="chevron" size={16} />
              </button>
            </nav>
          </aside>
        </div>
      ) : (
        <section className="no-tv card">
          <div className="no-tv-visual" aria-hidden="true">
            <span className="no-tv-screen" />
            <Icon name="tv" size={34} />
          </div>
          <h2>No TV selected</h2>
          <p>
            {companion
              ? 'The TV companion is not answering. Turn it on in the TV’s Phone screen, then check again.'
              : 'Connect the TV in Remotif on the computer, or pair this phone directly with the TV from the TV’s Phone screen.'}
          </p>
          {status?.tv_error && <p className="no-tv-error">{status.tv_error}</p>}
          <div className="no-tv-actions">
            <Button type="button" variant="primary" onClick={() => void scan()}>
              <Icon name="refresh" size={17} />
              Check again
            </Button>
            <Button type="button" variant="secondary" onClick={() => onNavigate('settings')}>
              Connection settings
            </Button>
          </div>
        </section>
      )}

      <p className="home-foot">
        {connected
          ? companion
            ? 'A direct LAN connection to the launcher. No computer, no cloud; revoke this phone from the TV’s Phone screen.'
            : demo
              ? 'Demo frame: a stored image, not a live picture from a TV.'
              : frame.mode === 'stream'
                ? 'Live picture from the TV over your network. Protected apps may show black.'
                : 'Live still frames over HTTP because the smooth stream was unavailable. Protected apps may show black.'
          : 'The connection is local. Nothing is signed in or uploaded.'}
      </p>

      {expanded && (
        <PreviewOverlay
          frame={frame}
          tvName={tv?.name ?? 'Your TV'}
          demo={demo}
          onClose={() => setExpanded(false)}
        />
      )}

      <Sheet
        open={undoOpen}
        onClose={() => {
          if (!undoing) setUndoOpen(false);
        }}
        title="Restore original app states"
        subtitle={undo ? `${undo.changes} apps from the last cleanup` : undefined}
        footer={
          <>
            <Button
              type="button"
              variant="secondary"
              onClick={() => setUndoOpen(false)}
              disabled={undoing}
            >
              Keep as is
            </Button>
            <Button
              type="button"
              variant="primary"
              onClick={() => void restore()}
              disabled={undoing || undoJob?.state === 'running'}
            >
              {undoing ? <Spinner size={17} /> : <Icon name="undo" size={17} />}
              Restore apps
            </Button>
          </>
        }
      >
        <p className="sheet-copy">
          Remotif saved the exact per-user state of each app before changing it. Restore only
          touches those apps; APKs and data stayed on the TV the whole time.
        </p>
        {undo && (
          <ul className="package-list">
            {undo.packages.slice(0, 8).map((packageName) => (
              <li key={packageName}>
                <span>{prettyPackage(packageName)}</span>
                <code>{packageName}</code>
              </li>
            ))}
            {undo.packages.length > 8 && (
              <li className="package-more">and {undo.packages.length - 8} more</li>
            )}
          </ul>
        )}
        <JobProgress job={undoJob} />
      </Sheet>
    </div>
  );
}

/** What the TV is showing, in one card, with the next step into Designs. */
function CurrentDesignCard({ onNavigate }: { onNavigate: (screen: Screen) => void }) {
  const { client, status } = useTv();
  const [data, setData] = useState<DesignsResponse | null>(null);
  const [error, setError] = useState<string | null>(null);
  const supported = Boolean(status?.capabilities.designs);

  useEffect(() => {
    if (!supported) return;
    let cancelled = false;
    client
      .designs(false)
      .then((next) => {
        if (!cancelled) setData(next);
      })
      .catch((problem: unknown) => {
        if (!cancelled) setError(messageOf(problem));
      });
    return () => {
      cancelled = true;
    };
  }, [client, supported]);

  if (!supported) return null;
  const active = data?.design.active ?? null;
  const known = active ? data?.catalog.find((item) => item.id === active.id) : null;

  return (
    <section className="card tv-design-card" aria-labelledby="tv-design-title">
      <div className="tv-design-thumb">
        {known && templateRender(known.id) ? (
          <TemplateRender id={known.id} visual={known.visual} name={known.meta.name} />
        ) : data?.document ? (
          <LayoutPreview document={data.document} />
        ) : known ? (
          <DesignThumb visual={known.visual} name={known.meta.name} />
        ) : (
          <span className="design-mini is-empty" aria-hidden="true" />
        )}
      </div>
      <div className="tv-design-copy">
        {data ? (
          <StateChip kind="tv">{active ? 'On your TV' : 'Classic Home on your TV'}</StateChip>
        ) : error ? (
          <StateChip kind="warn">Design not read</StateChip>
        ) : (
          <StateChip kind="muted">Reading the TV…</StateChip>
        )}
        <h2 id="tv-design-title">{data ? active?.name ?? 'Classic Home' : error ? 'Open Designs to retry' : 'None'}</h2>
        <p>
          {error
            ? error
            : data?.design.undo_available
              ? 'Applied through Remotif. The exact previous design is saved for Undo.'
              : 'Pick a template or edit a copy. Nothing changes until you confirm on the preview.'}
        </p>
        <div className="tv-design-actions">
          <Button type="button" variant="primary" size="sm" onClick={() => onNavigate('designs')}>
            <Icon name="palette" size={16} />
            Change the design
          </Button>
        </div>
      </div>
      <p className="tv-design-note">
        {known && templateRender(known.id)
          ? 'Captured on a TV running this template'
          : 'Miniature drawn on this device · not a TV screenshot'}
      </p>
    </section>
  );
}
