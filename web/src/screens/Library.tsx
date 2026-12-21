import { useCallback, useEffect, useMemo, useState } from 'react';
import { Icon } from '../components/Icon';
import { Sheet } from '../components/Sheet';
import {
  EmptyState,
  ErrorPanel,
  JobProgress,
  SkeletonRows,
  Spinner,
} from '../components/AsyncState';
import { Button } from '../components/ui/button';
import { Input } from '../components/ui/input';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '../components/ui/tabs';
import { useTv } from '../lib/store';
import { waitForJob } from '../lib/jobs';
import { messageOf } from '../lib/transport';
import { monogram, prettyPackage, shortTime } from '../lib/format';
import type {
  AppsResponse,
  BackupItem,
  BackupsResponse,
  HealthResponse,
  Job,
} from '../lib/types';

type LibraryTab = 'apps' | 'health' | 'backups';

export function LibraryScreen() {
  const { status, client, refreshStatus, toast } = useTv();
  const connected = Boolean(status?.tv?.connected);
  const demo = status?.server.demo ?? false;
  const [tab, setTab] = useState<LibraryTab>('apps');

  const [apps, setApps] = useState<AppsResponse | null>(null);
  const [appsLoading, setAppsLoading] = useState(false);
  const [appsError, setAppsError] = useState<string | null>(null);
  const [query, setQuery] = useState('');

  const [health, setHealth] = useState<HealthResponse | null>(null);
  const [healthLoading, setHealthLoading] = useState(false);
  const [healthError, setHealthError] = useState<string | null>(null);

  const [backups, setBackups] = useState<BackupsResponse | null>(null);
  const [backupsLoading, setBackupsLoading] = useState(false);
  const [backupsError, setBackupsError] = useState<string | null>(null);
  const [restoreItem, setRestoreItem] = useState<BackupItem | null>(null);
  const [restoreJob, setRestoreJob] = useState<Job | null>(null);
  const [restoring, setRestoring] = useState(false);

  const loadApps = useCallback(
    async (force = false) => {
      if (!connected) return;
      if (apps && !force) return;
      setAppsLoading(true);
      setAppsError(null);
      try {
        setApps(await client.apps());
      } catch (problem) {
        setAppsError(messageOf(problem));
      } finally {
        setAppsLoading(false);
      }
    },
    [apps, client, connected],
  );

  const loadHealth = useCallback(
    async (force = false) => {
      if (!connected) return;
      if (health && !force) return;
      setHealthLoading(true);
      setHealthError(null);
      try {
        setHealth(await client.health());
      } catch (problem) {
        setHealthError(messageOf(problem));
      } finally {
        setHealthLoading(false);
      }
    },
    [client, connected, health],
  );

  const loadBackups = useCallback(async () => {
    setBackupsLoading(true);
    setBackupsError(null);
    try {
      setBackups(await client.backups());
    } catch (problem) {
      setBackupsError(messageOf(problem));
    } finally {
      setBackupsLoading(false);
    }
  }, [client]);

  useEffect(() => {
    if (tab === 'apps') void loadApps();
    if (tab === 'health') void loadHealth();
    if (tab === 'backups') void loadBackups();
  }, [tab, loadApps, loadHealth, loadBackups]);

  const filteredApps = useMemo(() => {
    const value = query.trim().toLowerCase();
    if (!apps) return [];
    if (!value) return apps.apps;
    return apps.apps.filter((packageName) => packageName.toLowerCase().includes(value));
  }, [apps, query]);

  const restore = async () => {
    if (!restoreItem || restoring) return;
    setRestoring(true);
    setRestoreJob(null);
    try {
      const job = await client.undoCleanup(restoreItem.id);
      setRestoreJob(job);
      const done = await waitForJob(client, job.id, setRestoreJob);
      if (done.state === 'error') {
        toast(done.error ?? 'The restore needs attention.', 'error');
        return;
      }
      toast('Restore finished and was verified on the TV.', 'success');
      setRestoreItem(null);
      await refreshStatus();
      await loadBackups();
    } catch (problem) {
      toast(messageOf(problem), 'error');
    } finally {
      setRestoring(false);
    }
  };

  if (!connected) {
    return (
      <div className="screen">
        <header className="page-head">
          <h1 className="screen-title">Health &amp; apps</h1>
        </header>
        <EmptyState
          icon="library"
          title="Connect the TV first"
          body="Apps, health and cleanup backups are read from the selected TV. The bridge follows Remotif on the computer."
        />
      </div>
    );
  }

  return (
    <div className="screen screen-library">
      <header className="page-head">
        <h1 className="screen-title">Health &amp; apps</h1>
        <p className="sub">Apps, health and saved cleanup restore points.</p>
      </header>

      <Tabs value={tab} onValueChange={(value) => setTab(value as LibraryTab)}>
        <TabsList className="tabs" aria-label="Library sections">
          <TabsTrigger className="tab-pill" value="apps">
            Apps
            {typeof apps?.count === 'number' && <span className="tab-count">{apps.count}</span>}
          </TabsTrigger>
          <TabsTrigger className="tab-pill" value="health">Health</TabsTrigger>
          <TabsTrigger className="tab-pill" value="backups">
            Backups
            {typeof backups?.items.length === 'number' && (
              <span className="tab-count">{backups.items.length}</span>
            )}
          </TabsTrigger>
        </TabsList>

        <TabsContent value="apps">
        <section className="library-panel">
          <div className="search-field">
            <Icon name="search" size={18} />
            <Input
              className="border-0 bg-transparent px-0 focus-visible:ring-0"
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              placeholder="Find an app or package"
              aria-label="Find an app"
              autoCapitalize="none"
              autoCorrect="off"
              spellCheck={false}
            />
            {query && (
              <Button
                type="button"
                variant="link"
                size="none"
                className="input-action"
                onClick={() => setQuery('')}
                aria-label="Clear search"
              >
                <Icon name="x" size={15} />
              </Button>
            )}
          </div>
          <div className="section-label">
            <span>
              {apps ? `${filteredApps.length} of ${apps.count} third-party apps` : 'Third-party apps'}
            </span>
            <button
              type="button"
              className="link-button"
              onClick={() => void loadApps(true)}
              disabled={appsLoading}
            >
              <Icon name="refresh" size={15} className={appsLoading ? 'spin' : undefined} />
              Refresh
            </button>
          </div>
          {appsLoading && !apps ? (
            <SkeletonRows count={7} />
          ) : appsError ? (
            <ErrorPanel message={appsError} onRetry={() => void loadApps(true)} />
          ) : filteredApps.length === 0 ? (
            <EmptyState icon="apps" title="No matching apps" body="Try a different name or package." />
          ) : (
            <ul className="simple-list">
              {filteredApps.map((packageName) => (
                <li key={packageName}>
                  <span className="app-mono" aria-hidden="true">
                    {monogram(prettyPackage(packageName))}
                  </span>
                  <span className="simple-copy">
                    <strong>{prettyPackage(packageName)}</strong>
                    <code>{packageName}</code>
                  </span>
                  <Icon name="tv" size={16} className="simple-tail" />
                </li>
              ))}
            </ul>
          )}
          <p className="library-foot">
            {demo ? 'Demo data. ' : ''}
            Installed for the TV owner (user 0), sorted by package.
          </p>
        </section>
        </TabsContent>

        <TabsContent value="health">
        <section className="library-panel">
          <div className="section-label">
            <span>{health ? `Read ${shortTime(health.captured_at_ms)}` : 'Reading the TV'}</span>
            <button
              type="button"
              className="link-button"
              onClick={() => void loadHealth(true)}
              disabled={healthLoading}
            >
              <Icon name="refresh" size={15} className={healthLoading ? 'spin' : undefined} />
              Refresh
            </button>
          </div>
          {healthLoading && !health ? (
            <div className="health-grid">
              {Array.from({ length: 4 }).map((_, index) => (
                <div className="metric skeleton" key={index} />
              ))}
            </div>
          ) : healthError ? (
            <ErrorPanel message={healthError} onRetry={() => void loadHealth(true)} />
          ) : health ? (
            <>
              <div className="health-grid">
                {health.metrics.map((metric) => (
                  <article className="metric" key={metric.label}>
                    <span className="metric-label">{metric.label}</span>
                    <strong>{metric.value}</strong>
                    {typeof metric.fraction === 'number' ? (
                      <span className="meter" aria-hidden="true">
                        <span style={{ width: `${Math.min(100, Math.max(3, metric.fraction * 100))}%` }} />
                      </span>
                    ) : (
                      <span className="metric-note">Reported by the TV</span>
                    )}
                  </article>
                ))}
              </div>
              <div className="log-card">
                <span className="feature-icon is-amber">
                  <Icon name="clock" size={19} />
                </span>
                <div>
                  <strong>Recent log</strong>
                  <p>
                    {health.log
                      ? `${health.log.lines} lines · ${health.log.anr} ANR · ${health.log.low_memory} low-memory`
                      : 'The TV did not return a log summary.'}
                  </p>
                </div>
              </div>
              <p className="library-foot">
                Read-only. No process is killed and no log text leaves the TV.
              </p>
            </>
          ) : null}
        </section>
        </TabsContent>

        <TabsContent value="backups">
        <section className="library-panel">
          <div className="section-label">
            <span>Cleanup restore points</span>
            <button
              type="button"
              className="link-button"
              onClick={() => void loadBackups()}
              disabled={backupsLoading}
            >
              <Icon name="refresh" size={15} className={backupsLoading ? 'spin' : undefined} />
              Refresh
            </button>
          </div>
          {backupsLoading && !backups ? (
            <SkeletonRows count={3} />
          ) : backupsError ? (
            <ErrorPanel message={backupsError} onRetry={() => void loadBackups()} />
          ) : !backups || backups.items.length === 0 ? (
            <EmptyState
              icon="undo"
              title="No backups yet"
              body="Every cleanup saves the exact prior app state on this computer. Restore points appear here."
            />
          ) : (
            <ul className="backup-list">
              {backups.items.map((item) => (
                <li key={item.id} className={item.available ? '' : 'is-muted'}>
                  <div className="backup-head">
                    <span className="backup-mark">
                      <Icon name="undo" size={17} />
                    </span>
                    <div>
                      <strong>{shortTime(item.created_at_ms)}</strong>
                      <span>
                        {item.changes} apps · {item.demo ? 'demo TV' : item.device}
                      </span>
                    </div>
                  </div>
                  <p className="backup-packages">
                    {item.packages.slice(0, 3).map(prettyPackage).join(', ')}
                    {item.packages.length > 3 ? ` +${item.packages.length - 3} more` : ''}
                  </p>
                  <Button variant="secondary" size="sm"
                    type="button"
                    onClick={() => setRestoreItem(item)}
                    disabled={!item.available}
                  >
                    <Icon name="undo" size={15} />
                    {item.available ? 'Restore' : 'Different TV'}
                  </Button>
                </li>
              ))}
            </ul>
          )}
          <p className="library-foot">
            Restoring only turns the saved apps back to their original state. DNS, Home and other
            apps are untouched.
          </p>
        </section>
        </TabsContent>
      </Tabs>

      <Sheet
        open={Boolean(restoreItem)}
        onClose={() => {
          if (!restoring) setRestoreItem(null);
        }}
        title="Restore this cleanup"
        subtitle={restoreItem ? shortTime(restoreItem.created_at_ms) : undefined}
        footer={
          <>
            <Button
              type="button"
              variant="secondary"
              onClick={() => setRestoreItem(null)}
              disabled={restoring}
            >
              Cancel
            </Button>
            <Button
              type="button"
              variant="primary"
              onClick={() => void restore()}
              disabled={restoring}
            >
              {restoring ? <Spinner size={16} /> : <Icon name="undo" size={16} />}
              Restore apps
            </Button>
          </>
        }
      >
        <p className="sheet-copy">
          The TV identity and each app's current state are checked again before anything changes.
          If an app changed since this backup, restore stops instead of overwriting it.
        </p>
        {restoreItem && (
          <ul className="package-list">
            {restoreItem.packages.map((packageName) => (
              <li key={packageName}>
                <span>{prettyPackage(packageName)}</span>
                <code>{packageName}</code>
              </li>
            ))}
          </ul>
        )}
        <JobProgress job={restoreJob} />
      </Sheet>
    </div>
  );
}
