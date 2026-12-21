import { useCallback, useEffect, useMemo, useState } from 'react';
import { Icon } from '../components/Icon';
import { MotifMark } from '../components/MotifMark';
import { Sheet } from '../components/Sheet';
import { EmptyState, ErrorPanel, JobProgress, SkeletonRows, Spinner } from '../components/AsyncState';
import { Button } from '../components/ui/button';
import { Checkbox } from '../components/ui/checkbox';
import { Input } from '../components/ui/input';
import { ToggleGroup, ToggleGroupItem } from '../components/ui/toggle-group';
import { useTv } from '../lib/store';
import { waitForJob } from '../lib/jobs';
import { messageOf } from '../lib/transport';
import {
  categoryLabel,
  monogram,
  prettyPackage,
  riskLabel,
  riskTone,
  shortTime,
} from '../lib/format';
import type {
  CleanupApp,
  CleanupPlanResponse,
  CleanupResponse,
  Job,
} from '../lib/types';

type Filter = 'recommended' | 'all' | 'protected' | string;

export function CleanupScreen() {
  const { status, client, refreshStatus, toast } = useTv();
  const connected = Boolean(status?.tv?.connected);
  const [data, setData] = useState<CleanupResponse | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [filter, setFilter] = useState<Filter>('recommended');
  const [search, setSearch] = useState('');
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [plan, setPlan] = useState<CleanupPlanResponse | null>(null);
  const [planning, setPlanning] = useState(false);
  const [job, setJob] = useState<Job | null>(null);
  const [busy, setBusy] = useState(false);
  const [success, setSuccess] = useState<{ count: number; backupId?: string } | null>(null);
  const [undoOpen, setUndoOpen] = useState(false);
  const [undoJob, setUndoJob] = useState<Job | null>(null);

  const load = useCallback(
    async (refresh = false) => {
      if (!connected) return;
      setLoading(true);
      setError(null);
      try {
        const next = await client.cleanup(refresh);
        setData(next);
        setSelected((current) => {
          const eligible = new Set(next.apps.filter((app) => app.eligible).map((app) => app.package));
          return new Set([...current].filter((packageName) => eligible.has(packageName)));
        });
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

  const categories = useMemo(() => {
    const map = new Map<string, number>();
    for (const app of data?.apps ?? []) {
      if (!app.eligible) continue;
      map.set(app.category, (map.get(app.category) ?? 0) + 1);
    }
    return [...map.entries()].sort((a, b) => b[1] - a[1]);
  }, [data]);

  const protectedCount = useMemo(
    () => (data?.apps ?? []).filter((app) => app.blocked).length,
    [data],
  );

  const visible = useMemo(() => {
    const apps = data?.apps ?? [];
    const query = search.trim().toLowerCase();
    const matches = (app: CleanupApp) =>
      !query ||
      app.package.toLowerCase().includes(query) ||
      (app.name || prettyPackage(app.package)).toLowerCase().includes(query);
    if (filter === 'recommended') {
      return apps.filter((app) => app.eligible && app.category !== 'ask_first' && matches(app));
    }
    if (filter === 'all') return apps.filter((app) => app.eligible && matches(app));
    if (filter === 'protected') return apps.filter((app) => app.blocked && matches(app));
    return apps.filter((app) => app.category === filter && matches(app));
  }, [data, filter, search]);

  const toggle = (app: CleanupApp) => {
    if (!app.eligible) return;
    setSelected((current) => {
      const next = new Set(current);
      if (next.has(app.package)) next.delete(app.package);
      else next.add(app.package);
      return next;
    });
  };

  const review = async () => {
    if (selected.size === 0 || planning) return;
    setPlanning(true);
    setJob(null);
    setSuccess(null);
    try {
      const next = await client.previewCleanup([...selected]);
      setPlan(next);
    } catch (problem) {
      toast(messageOf(problem), 'error');
    } finally {
      setPlanning(false);
    }
  };

  const apply = async () => {
    if (!plan || busy) return;
    setBusy(true);
    setJob(null);
    try {
      const started = await client.applyCleanup(plan.plan_id);
      setJob(started);
      const done = await waitForJob(client, started.id, setJob);
      if (done.state === 'error') {
        toast(done.error ?? 'The cleanup needs attention.', 'error');
        return;
      }
      const backupId =
        done.result && typeof done.result.backup_id === 'string' ? done.result.backup_id : undefined;
      setSuccess({ count: plan.count, backupId });
      setUndoJob(null);
      setPlan(null);
      setSelected(new Set());
      await refreshStatus();
      await load(true);
    } catch (problem) {
      toast(messageOf(problem), 'error');
    } finally {
      setBusy(false);
    }
  };

  const restore = async (backupId?: string) => {
    if (busy) return;
    setBusy(true);
    setUndoJob(null);
    setJob(null);
    try {
      const started = await client.undoCleanup(backupId);
      setUndoJob(started);
      const done = await waitForJob(client, started.id, setUndoJob);
      if (done.state === 'error') {
        toast(done.error ?? 'The restore needs attention.', 'error');
        return;
      }
      toast('Original app states restored and verified.', 'success');
      setUndoOpen(false);
      setSuccess(null);
      await refreshStatus();
      await load(true);
    } catch (problem) {
      toast(messageOf(problem), 'error');
    } finally {
      setBusy(false);
    }
  };

  if (!connected) {
    return (
      <div className="screen">
        <header className="page-head">
          <h1 className="screen-title">Clean up</h1>
        </header>
        <EmptyState
          icon="sparkle"
          title="Connect the TV first"
          body="Cleanup reads the exact app state from the selected TV. The bridge follows the TV chosen in Remotif on the computer."
        />
      </div>
    );
  }

  return (
    <div className={`screen screen-cleanup ${selected.size > 0 ? 'has-selection' : ''}`}>
      <header className="page-head">
        <h1 className="screen-title">Clean up</h1>
        <p className="sub">
          Exact per-user changes, saved first. APKs and app data stay on the TV.
        </p>
      </header>

      {status?.undo && (
        <button type="button" className="undo-banner" onClick={() => setUndoOpen(true)}>
          <span className="undo-icon">
            <Icon name="undo" size={19} />
          </span>
          <span>
            <strong>Last cleanup can be undone</strong>
            <em>{status.undo.changes} apps have a saved original state</em>
          </span>
          <Icon name="chevron" size={17} />
        </button>
      )}

      {loading && !data ? (
        <>
          <div className="section-label">
            <span>Reading the TV</span>
            <Spinner size={16} />
          </div>
          <SkeletonRows count={6} />
          <p className="cleanup-scan-note">
            Checking each app's exact Android user state. This can take a moment on a real TV.
          </p>
        </>
      ) : error && !data ? (
        <ErrorPanel title="Could not read the TV’s apps" message={error} onRetry={() => void load(true)} label="Read again" />
      ) : data ? (
        <>
          <div className="cleanup-summary">
            <div>
              <strong>{data.eligible}</strong>
              <span>optional apps</span>
            </div>
            <div>
              <strong>{data.installed}</strong>
              <span>installed</span>
            </div>
            <button
              type="button"
              className="link-button"
              onClick={() => void load(true)}
              disabled={loading}
            >
              <Icon name="refresh" size={15} className={loading ? 'spin' : undefined} />
              Rescan
            </button>
          </div>

          <div className="search-field">
            <Icon name="search" size={17} />
            <Input
              className="border-0 bg-transparent px-0 focus-visible:ring-0"
              value={search}
              onChange={(event) => setSearch(event.target.value)}
              placeholder="Find an app or package"
              aria-label="Find an app"
              autoCapitalize="none"
              autoCorrect="off"
              spellCheck={false}
            />
            {search && (
              <Button
                type="button"
                variant="link"
                size="none"
                className="input-action"
                onClick={() => setSearch('')}
                aria-label="Clear search"
              >
                <Icon name="x" size={15} />
              </Button>
            )}
          </div>

          <ToggleGroup
            type="single"
            value={filter}
            onValueChange={(next) => {
              if (next) setFilter(next);
            }}
            aria-label="App groups"
            className="chip-row"
          >
            <ToggleGroupItem value="recommended" className="chip">
              Recommended
            </ToggleGroupItem>
            <ToggleGroupItem value="all" className="chip">
              All optional
            </ToggleGroupItem>
            {categories.map(([category, count]) => (
              <ToggleGroupItem key={category} value={category} className="chip">
                {categoryLabel(category)}
                <span>{count}</span>
              </ToggleGroupItem>
            ))}
            {protectedCount > 0 && (
              <ToggleGroupItem value="protected" className="chip">
                Protected
                <span>{protectedCount}</span>
              </ToggleGroupItem>
            )}
          </ToggleGroup>

          <div className="app-list">
            {visible.length === 0 && (
              <EmptyState
                icon="check"
                title="Nothing in this group"
                body="Try another group. Protected apps stay on for TV safety and never enter a cleanup."
              />
            )}
            {visible.map((app) => (
              <AppRow
                key={app.package}
                app={app}
                checked={selected.has(app.package)}
                onToggle={() => toggle(app)}
              />
            ))}
          </div>

          <p className="cleanup-foot">
            {data.demo ? 'Demo data. ' : ''}
            Reads and writes use the same exact, identity-bound cleanup engine as the desktop.
            Last read {shortTime(data.scanned_at_ms)}.
          </p>
        </>
      ) : null}

      {selected.size > 0 && (
        <div className="selection-bar">
          <span>
            <strong>{selected.size}</strong> selected
          </span>
          <Button
            type="button"
            variant="primary"
            onClick={() => void review()}
            disabled={planning}
          >
            {planning ? <Spinner size={16} /> : <MotifMark size={16} />}
            Review
          </Button>
        </div>
      )}

      <Sheet
        open={Boolean(plan || success)}
        onClose={() => {
          if (busy) return;
          setPlan(null);
          setSuccess(null);
          setJob(null);
        }}
        title={success ? 'Cleanup complete' : 'Review this cleanup'}
        subtitle={
          success
            ? `${success.count} apps turned off for user 0`
            : plan
              ? `${plan.count} apps · preview expires in ${Math.round(plan.expires_in_s / 60)} min`
              : undefined
        }
        footer={
          success ? (
            <>
              <Button type="button" variant="secondary" onClick={() => setSuccess(null)}>
                Done
              </Button>
              <Button
                type="button"
                variant="primary"
                onClick={() => void restore(success.backupId)}
                disabled={busy}
              >
                {busy ? <Spinner size={16} /> : <Icon name="undo" size={16} />}
                Undo now
              </Button>
            </>
          ) : (
            <>
              <Button
                type="button"
                variant="secondary"
                onClick={() => setPlan(null)}
                disabled={busy}
              >
                Not now
              </Button>
              <Button
                type="button"
                variant="primary"
                onClick={() => void apply()}
                disabled={busy || job?.state === 'running'}
              >
                {busy ? <Spinner size={16} /> : <Icon name="power" size={16} />}
                Turn off {plan?.count ?? 0} apps
              </Button>
            </>
          )
        }
      >
        {success ? (
          <div className="cleanup-success">
            <span className="success-mark">
              <Icon name="check" size={30} />
            </span>
            <p>
              The selected apps are off for the TV owner. Their APKs and data are still on the TV,
              and the original state is saved for one-tap undo.
            </p>
            <JobProgress job={undoJob ?? job} />
          </div>
        ) : plan ? (
          <>
            <p className="sheet-copy">{plan.note}</p>
            <ul className="plan-list">
              {plan.changes.map((change) => (
                <li key={change.package}>
                  <span className="plan-mono">{monogram(change.name || change.package)}</span>
                  <span className="plan-copy">
                    <strong>{change.name}</strong>
                    <code>{change.package}</code>
                    <em>
                      {categoryLabel(change.category)} · was {change.before}
                    </em>
                  </span>
                  <span className={`risk risk-${riskTone(change.risk)}`}>{riskLabel(change.risk)}</span>
                </li>
              ))}
            </ul>
            <JobProgress job={job} />
          </>
        ) : null}
      </Sheet>

      <Sheet
        open={undoOpen}
        onClose={() => {
          if (!busy) setUndoOpen(false);
        }}
        title="Restore original app states"
        subtitle={status?.undo ? `${status.undo.changes} apps from the last cleanup` : undefined}
        footer={
          <>
            <Button type="button" variant="secondary" onClick={() => setUndoOpen(false)} disabled={busy}>
              Keep as is
            </Button>
            <Button
              type="button"
              variant="primary"
              onClick={() => void restore(status?.undo?.backup_id)}
              disabled={busy}
            >
              {busy ? <Spinner size={16} /> : <Icon name="undo" size={16} />}
              Restore apps
            </Button>
          </>
        }
      >
        <p className="sheet-copy">
          Restore uses the exact per-user state saved before the last cleanup. It does not touch
          DNS, Home or any app outside that cleanup.
        </p>
        <JobProgress job={undoJob} />
      </Sheet>
    </div>
  );
}

function AppRow({
  app,
  checked,
  onToggle,
}: {
  app: CleanupApp;
  checked: boolean;
  onToggle: () => void;
}) {
  const disabled = !app.eligible;
  return (
    <div className={`app-row ${checked ? 'is-selected' : ''} ${disabled ? 'is-blocked' : ''}`}>
      <span className={`app-mono risk-bg-${riskTone(app.risk)}`} aria-hidden="true">
        {monogram(app.name || prettyPackage(app.package))}
      </span>
      <button
        type="button"
        className="app-copy"
        onClick={onToggle}
        disabled={disabled}
        aria-pressed={!disabled ? checked : undefined}
      >
        <span className="app-name">{app.name || prettyPackage(app.package)}</span>
        <span className="app-package">{app.package}</span>
        <span className="app-tags">
          <span className={`risk risk-${riskTone(app.risk)}`}>{riskLabel(app.risk)}</span>
          <span className="tag">{categoryLabel(app.category)}</span>
          {app.blocked && (
            <span className="tag is-locked">
              <Icon name="lock" size={11} />
              Protected
            </span>
          )}
        </span>
        {app.blocked && <span className="app-blocked-reason">{app.blocked}</span>}
      </button>
      <Checkbox
        checked={checked}
        onCheckedChange={() => onToggle()}
        disabled={disabled}
        aria-label={`Turn off ${app.name || prettyPackage(app.package)}`}
      />
    </div>
  );
}
