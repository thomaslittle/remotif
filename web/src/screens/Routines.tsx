import { useCallback, useEffect, useState } from 'react';
import { Icon } from '../components/Icon';
import { Sheet } from '../components/Sheet';
import { EmptyState, ErrorPanel, JobProgress, SkeletonRows, Spinner } from '../components/AsyncState';
import { Button } from '../components/ui/button';
import { Card } from '../components/ui/card';
import { Switch } from '../components/ui/switch';
import { ToggleGroup, ToggleGroupItem } from '../components/ui/toggle-group';
import { useTv } from '../lib/store';
import { waitForJob } from '../lib/jobs';
import { messageOf } from '../lib/transport';
import type { Job, RoutinePreviewResponse, RoutinesResponse } from '../lib/types';

export function RoutinesScreen() {
  const { status, client, toast, refreshStatus } = useTv();
  const connected = Boolean(status?.tv?.connected);
  const [data, setData] = useState<RoutinesResponse | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [scale, setScale] = useState<string | null>(null);
  const [screensaver, setScreensaver] = useState<boolean | null>(null);
  const [preview, setPreview] = useState<RoutinePreviewResponse | null>(null);
  const [previewing, setPreviewing] = useState(false);
  const [job, setJob] = useState<Job | null>(null);
  const [busy, setBusy] = useState(false);
  const [undoKind, setUndoKind] = useState<'animation' | 'screensaver' | null>(null);

  const load = useCallback(
    async (refresh = false) => {
      if (!connected) return;
      setLoading(true);
      setError(null);
      try {
        const next = await client.routines(refresh);
        setData(next);
        setScale(next.animation.scale ?? null);
        setScreensaver(next.screensaver.enabled === '1' ? true : next.screensaver.enabled === '0' ? false : null);
      } catch (problem) {
        setError(messageOf(problem));
      } finally {
        setLoading(false);
      }
    },
    [client, connected],
  );

  useEffect(() => {
    void load();
  }, [load]);

  const review = async (change: { animation_scale?: string; screensaver_enabled?: boolean }) => {
    setPreviewing(true);
    setJob(null);
    try {
      setPreview(await client.previewRoutine(change));
    } catch (problem) {
      toast(messageOf(problem), 'error');
    } finally {
      setPreviewing(false);
    }
  };

  const run = async (start: () => Promise<Job>, success: string) => {
    setBusy(true);
    setJob(null);
    try {
      const started = await start();
      setJob(started);
      const done = await waitForJob(client, started.id, setJob);
      if (done.state === 'error') {
        toast(done.error ?? 'The routine needs attention.', 'error');
        return false;
      }
      toast(success, 'success');
      await refreshStatus();
      await load(true);
      return true;
    } catch (problem) {
      toast(messageOf(problem), 'error');
      return false;
    } finally {
      setBusy(false);
    }
  };

  const apply = async () => {
    if (!preview) return;
    const ok = await run(() => client.applyRoutine(preview.plan_id), 'Routine applied and verified.');
    if (ok) {
      setPreview(null);
      setJob(null);
    }
  };

  const undo = async () => {
    if (!undoKind) return;
    const ok = await run(
      () => client.undoRoutine(undoKind),
      'Saved display setting restored and verified.',
    );
    if (ok) {
      setUndoKind(null);
      setJob(null);
    }
  };

  if (!connected) {
    return (
      <div className="screen">
        <header className="page-head">
          <h1 className="screen-title">Routines</h1>
        </header>
        <EmptyState icon="bolt" title="No TV selected" body="Connect the TV in Remotif first." />
      </div>
    );
  }

  const animation = data?.animation;
  const saved = data?.screensaver;

  return (
    <div className="screen screen-routines">
      <header className="page-head">
        <h1 className="screen-title">Routines</h1>
        <p className="sub">
          Read the real animation scales and screensaver switch. Every change saves the exact
          previous value for this physical TV.
        </p>
      </header>

      {loading && <SkeletonRows count={2} />}
      {error && <ErrorPanel title="Could not read the routines" message={error} onRetry={() => void load(true)} />}

      {data && (
        <>
          <Card className="routine-card">
            <div className="settings-head">
              <h2>Animation speed</h2>
              <span className={`status-chip is-inline ${animation?.scale ? 'is-on' : ''}`}>
                <i className={animation?.scale ? 'is-on' : ''} aria-hidden="true" />
                {animation?.scale ? `${animation.scale}×` : 'mixed'}
              </span>
            </div>
            <p className="routine-copy">
              Window {animation?.window ?? 'unset'} · Transition {animation?.transition ?? 'unset'} ·
              Animator {animation?.animator ?? 'unset'}
            </p>
            <ToggleGroup
              type="single"
              value={scale ?? ''}
              onValueChange={(next) => {
                if (next) setScale(next);
              }}
              aria-label="Animation speed"
              className="scale-picker"
            >
              {(animation?.options ?? []).map((option) => (
                <ToggleGroupItem key={option} value={option} className="scale-chip">
                  {option === 'off' ? 'Off' : `${option}×`}
                </ToggleGroupItem>
              ))}
            </ToggleGroup>
            <div className="routine-actions">
              <Button
                type="button"
                variant="primary"
                size="sm"
                disabled={!scale || scale === animation?.scale || previewing || busy}
                onClick={() => scale && void review({ animation_scale: scale })}
              >
                {previewing ? <Spinner size={15} /> : <Icon name="check" size={15} />}
                Review scale
              </Button>
              {data.animation_undo && (
                <Button
                  type="button"
                  variant="secondary"
                  size="sm"
                  onClick={() => setUndoKind('animation')}
                  disabled={busy}
                >
                  <Icon name="undo" size={15} />
                  Undo animation
                </Button>
              )}
            </div>
          </Card>

          <Card className="routine-card">
            <div className="settings-head">
              <h2>Screensaver</h2>
              <span className={`status-chip is-inline ${saved?.enabled === '1' ? 'is-on' : ''}`}>
                <i className={saved?.enabled === '1' ? 'is-on' : ''} aria-hidden="true" />
                {saved?.enabled === '1' ? 'On' : saved?.enabled === '0' ? 'Off' : 'TV default'}
              </span>
            </div>
            <p className="routine-copy">
              {saved?.components ?? 'No screensaver component is set.'}
              {saved?.remotif && <span className="routine-badge">Remotif</span>}
            </p>
            <div className="routine-row">
              <div>
                <strong>Allow the screensaver</strong>
                <p>
                  {screensaver === null
                    ? 'This TV reports no explicit switch value.'
                    : screensaver
                      ? 'The TV may start its screensaver after idle.'
                      : 'The TV will stay awake after idle.'}
                </p>
              </div>
              {saved?.enabled !== null && saved?.enabled !== undefined && (
                <Switch
                  checked={screensaver ?? saved?.enabled === '1'}
                  onCheckedChange={(value) => {
                    setScreensaver(value);
                    void review({ screensaver_enabled: value });
                  }}
                  aria-label="Allow the screensaver"
                  disabled={previewing || busy}
                />
              )}
            </div>
            <div className="routine-actions">
              {data.screensaver_undo && (
                <Button
                  type="button"
                  variant="secondary"
                  size="sm"
                  onClick={() => setUndoKind('screensaver')}
                  disabled={busy}
                >
                  <Icon name="undo" size={15} />
                  Undo switch
                </Button>
              )}
            </div>
            <p className="settings-note">
              Remotif never changes <code>screensaver_components</code> here. That belongs to
              launcher designs.
            </p>
          </Card>
        </>
      )}

      <Sheet
        open={Boolean(preview)}
        onClose={() => {
          if (!busy) {
            setPreview(null);
            setJob(null);
            setScale(data?.animation.scale ?? null);
            setScreensaver(
              data?.screensaver.enabled === '1'
                ? true
                : data?.screensaver.enabled === '0'
                  ? false
                  : null,
            );
          }
        }}
        title="Apply this routine?"
        subtitle="Exact previous values are saved first"
        footer={
          <>
            <Button
              type="button"
              variant="secondary"
              onClick={() => setPreview(null)}
              disabled={busy}
            >
              Cancel
            </Button>
            <Button
              type="button"
              variant="primary"
              onClick={() => void apply()}
              disabled={busy}
            >
              {busy ? <Spinner size={17} /> : <Icon name="check" size={17} />}
              Apply
            </Button>
          </>
        }
      >
        {preview && (
          <ul className="change-list">
            {preview.before.map((line, index) => (
              <li key={`before-${index}`}>
                <span>{line}</span>
                <em>→</em>
                <strong>{preview.after[index] ?? ''}</strong>
              </li>
            ))}
          </ul>
        )}
        <p className="settings-note">{preview?.note}</p>
        <JobProgress job={job} />
      </Sheet>

      <Sheet
        open={Boolean(undoKind)}
        onClose={() => {
          if (!busy) setUndoKind(null);
        }}
        title={undoKind === 'animation' ? 'Restore the saved animation scales?' : 'Restore the saved screensaver switch?'}
        footer={
          <>
            <Button
              type="button"
              variant="secondary"
              onClick={() => setUndoKind(null)}
              disabled={busy}
            >
              Keep this
            </Button>
            <Button
              type="button"
              variant="primary"
              onClick={() => void undo()}
              disabled={busy}
            >
              {busy ? <Spinner size={17} /> : <Icon name="undo" size={17} />}
              Restore
            </Button>
          </>
        }
      >
        <p className="sheet-copy">
          Restores the exact values saved before Remotif's first change to this setting on this
          physical TV.
        </p>
        <JobProgress job={job} />
      </Sheet>
    </div>
  );
}
