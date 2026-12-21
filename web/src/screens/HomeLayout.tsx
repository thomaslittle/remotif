import { useCallback, useEffect, useMemo, useState } from 'react';
import { Icon } from '../components/Icon';
import { Sheet } from '../components/Sheet';
import { EmptyState, ErrorPanel, JobProgress, SkeletonRows, Spinner } from '../components/AsyncState';
import { Button } from '../components/ui/button';
import { Card } from '../components/ui/card';
import { Field, FieldLabel } from '../components/ui/field';
import { Input } from '../components/ui/input';
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '../components/ui/select';
import { Switch } from '../components/ui/switch';
import { useTv } from '../lib/store';
import { waitForJob } from '../lib/jobs';
import { messageOf } from '../lib/transport';
import { prettyPackage } from '../lib/format';
import type { HomeLayout, HomePreviewResponse, HomeResponse, Job } from '../lib/types';

const HEX = /^#[0-9A-Fa-f]{6}([0-9A-Fa-f]{2})?$/;

export function HomeLayoutScreen() {
  const { status, client, toast, refreshStatus } = useTv();
  const connected = Boolean(status?.tv?.connected);
  const [data, setData] = useState<HomeResponse | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [form, setForm] = useState<HomeLayout>({});
  const [preview, setPreview] = useState<HomePreviewResponse | null>(null);
  const [planning, setPlanning] = useState(false);
  const [job, setJob] = useState<Job | null>(null);
  const [busy, setBusy] = useState(false);
  const [confirmUndo, setConfirmUndo] = useState(false);

  const load = useCallback(
    async (refresh = false) => {
      if (!connected) return;
      setLoading(true);
      setError(null);
      try {
        const next = await client.home(refresh);
        setData(next);
        setForm(next.layout ?? {});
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

  const patch = useMemo(() => {
    const base = data?.layout ?? {};
    const next: Record<string, unknown> = {};
    for (const key of ['showClock', 'showQuote', 'quote', 'quoteBy', 'homeColor', 'backdropColor', 'backdropSource'] as const) {
      const value = form[key];
      if (value !== undefined && value !== base[key]) next[key] = value;
    }
    return next;
  }, [data, form]);

  const change = <K extends keyof HomeLayout>(key: K, value: HomeLayout[K]) => {
    setForm((current) => ({ ...current, [key]: value }));
  };

  const review = async () => {
    if (Object.keys(patch).length === 0) {
      toast('Change at least one field first.', 'info');
      return;
    }
    setPlanning(true);
    setJob(null);
    try {
      setPreview(await client.previewHome(patch));
    } catch (problem) {
      toast(messageOf(problem), 'error');
    } finally {
      setPlanning(false);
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
        toast(done.error ?? 'That Home change needs attention.', 'error');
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
    const ok = await run(() => client.applyHome(preview.plan_id), 'Home layout applied and verified.');
    if (ok) {
      setPreview(null);
      setJob(null);
    }
  };

  const undo = async () => {
    const ok = await run(() => client.undoHome(), 'Saved Home layout restored and verified.');
    if (ok) {
      setConfirmUndo(false);
      setJob(null);
    }
  };

  if (!connected) {
    return (
      <div className="screen">
        <header className="page-head">
          <h1 className="screen-title">Home layout</h1>
        </header>
        <EmptyState icon="home" title="No TV selected" body="Connect the TV in Remotif first." />
      </div>
    );
  }

  const layout = data?.layout;
  const version = data?.launcher_version_code ?? 0;
  const installed = Boolean(data?.installed);

  return (
    <div className="screen screen-home-layout">
      <header className="page-head">
        <h1 className="screen-title">Home layout</h1>
        <p className="head-meta">{installed ? `Remotif Home ${version} on this TV` : `Remotif Home is not installed on this TV`}</p>
        <p className="sub">
          These fields are the v4 live layout. They stay underneath a whole-Home design and come
          back unchanged when it is cleared.
        </p>
      </header>

      {loading && <SkeletonRows count={3} />}
      {error && <ErrorPanel title="Could not read the Home layout" message={error} onRetry={() => void load(true)} />}

      {data && !installed && (
        <section className="card design-gate">
          <span className="feature-icon">
            <Icon name="alert" size={21} />
          </span>
          <div>
            <h2>Remotif Home is not installed</h2>
            <p>Install or update it from the desktop app's reviewed setup. Nothing here writes.</p>
          </div>
        </section>
      )}

      {data && installed && (
        <>
          <Card className="home-layout-card">
            <div className="settings-head">
              <h2>Clock &amp; colour</h2>
              <span className="settings-meta">Live fields</span>
            </div>
            <div className="layout-row">
              <div>
                <strong>Clock, greeting and date</strong>
                <p>Hide the whole clock region without deleting the layout.</p>
              </div>
              <Switch
                checked={form.showClock !== false}
                onCheckedChange={(value) => change('showClock', value)}
                aria-label="Show clock"
              />
            </div>
            <div className="layout-row">
              <div>
                <strong>Home colour</strong>
                <p>The solid background behind cards and the dock.</p>
              </div>
              <ColorField
                value={form.homeColor ?? '#10243F'}
                onChange={(value) => change('homeColor', value)}
              />
            </div>
            <div className="layout-row">
              <div>
                <strong>Backdrop</strong>
                <p>Solid colour or the existing NASA picture source.</p>
              </div>
              <Select
                value={form.backdropSource ?? 'solid'}
                onValueChange={(value) => change('backdropSource', value)}
              >
                <SelectTrigger aria-label="Backdrop source">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value="solid">Solid</SelectItem>
                  <SelectItem value="nasa">NASA</SelectItem>
                  <SelectItem value="urls">Custom URLs (desktop)</SelectItem>
                  <SelectItem value="feed">Feed (desktop)</SelectItem>
                  <SelectItem value="folder">Folder (desktop)</SelectItem>
                  <SelectItem value="image">Image (desktop)</SelectItem>
                </SelectContent>
              </Select>
            </div>
            <div className="layout-row">
              <div>
                <strong>Backdrop colour</strong>
                <p>#RRGGBB or alpha-last #RRGGBBAA.</p>
              </div>
              <Input
                className="is-mono"
                value={form.backdropColor ?? '#17191DFF'}
                onChange={(event) => change('backdropColor', event.target.value)}
                spellCheck={false}
              />
            </div>
          </Card>

          <Card className="home-layout-card">
            <div className="settings-head">
              <h2>Quote</h2>
              <span className="settings-meta">Up to 80 characters</span>
            </div>
            <div className="layout-row">
              <div>
                <strong>Show the quote</strong>
                <p>A short line under the clock.</p>
              </div>
              <Switch
                checked={form.showQuote === true}
                onCheckedChange={(value) => change('showQuote', value)}
                aria-label="Show quote"
              />
            </div>
            <Field>
              <FieldLabel htmlFor="home-quote">Quote</FieldLabel>
              <Input
                id="home-quote"
                maxLength={80}
                value={form.quote ?? ''}
                onChange={(event) => change('quote', event.target.value)}
              />
            </Field>
            <Field>
              <FieldLabel htmlFor="home-quote-by">Attribution</FieldLabel>
              <Input
                id="home-quote-by"
                maxLength={40}
                value={form.quoteBy ?? ''}
                onChange={(event) => change('quoteBy', event.target.value)}
              />
            </Field>
          </Card>

          <section className="settings-group">
            <div className="settings-head">
              <h2>Read-only here</h2>
              <span className="settings-meta">Desktop</span>
            </div>
            <div className="settings-card">
              <p className="settings-copy">
                Dock order, static cards, weather and custom backdrop URLs stay in the desktop app.
                They are shown for context, never silently rewritten.
              </p>
              <Row label="Dock" value={(layout?.dock ?? []).map(prettyPackage).join(' · ') || 'Compiled default'} />
              <Row label="Cards" value={layout?.cards?.length ? `${layout.cards.length} saved` : 'None'} />
              <Row
                label="Weather"
                value={layout?.weather ? `${layout.weather.place} · ${layout.weather.units}` : 'Not set'}
              />
              <Row label="Screensaver" value={data.screensaver ?? 'Not set'} mono />
            </div>
          </section>

          <div className="layout-actions">
            <Button
              type="button"
              variant="primary"
              onClick={() => void review()}
              disabled={planning || busy || Object.keys(patch).length === 0}
            >
              {planning ? <Spinner size={17} /> : <Icon name="check" size={17} />}
              Review {Object.keys(patch).length || ''} change{Object.keys(patch).length === 1 ? '' : 's'}
            </Button>
            {data.undo_available && (
              <Button
                type="button"
                variant="secondary"
                onClick={() => setConfirmUndo(true)}
                disabled={busy}
              >
                <Icon name="undo" size={16} />
                Undo saved layout
              </Button>
            )}
          </div>
        </>
      )}

      <Sheet
        open={Boolean(preview)}
        onClose={() => {
          if (!busy) {
            setPreview(null);
            setJob(null);
          }
        }}
        title="Apply Home layout"
        subtitle="Exact previous layout is saved"
        footer={
          <>
            <Button
              type="button"
              variant="secondary"
              onClick={() => setPreview(null)}
              disabled={busy}
            >
              Not now
            </Button>
            <Button
              type="button"
              variant="primary"
              onClick={() => void apply()}
              disabled={busy}
            >
              {busy ? <Spinner size={17} /> : <Icon name="home" size={17} />}
              Apply layout
            </Button>
          </>
        }
      >
        <p className="sheet-copy">{preview?.note}</p>
        <pre className="layout-preview">{JSON.stringify(preview?.layout ?? {}, null, 2)}</pre>
        <JobProgress job={job} />
      </Sheet>

      <Sheet
        open={confirmUndo}
        onClose={() => {
          if (!busy) setConfirmUndo(false);
        }}
        title="Restore the saved Home layout?"
        footer={
          <>
            <Button
              type="button"
              variant="secondary"
              onClick={() => setConfirmUndo(false)}
              disabled={busy}
            >
              Keep this layout
            </Button>
            <Button
              type="button"
              variant="primary"
              onClick={() => void undo()}
              disabled={busy}
            >
              {busy ? <Spinner size={17} /> : <Icon name="undo" size={17} />}
              Restore saved
            </Button>
          </>
        }
      >
        <p className="sheet-copy">
          Restores the exact `remotif_home` and screensaver component saved before Remotif's first
          layout change on this physical TV.
        </p>
        <JobProgress job={job} />
      </Sheet>
    </div>
  );
}

function Row({ label, value, mono = false }: { label: string; value: string; mono?: boolean }) {
  return (
    <div className="settings-row">
      <span>{label}</span>
      <strong className={mono ? 'is-mono' : undefined}>{value}</strong>
    </div>
  );
}

function ColorField({ value, onChange }: { value: string; onChange: (value: string) => void }) {
  const six = /^#[0-9A-Fa-f]{8}$/.test(value) ? value.slice(0, 7) : value;
  return (
    <span className="color-field">
      <input
        type="color"
        value={HEX.test(six) ? six : '#10243F'}
        onChange={(event) => onChange(event.target.value.toUpperCase())}
        aria-label="Home colour"
      />
      <Input
        className="is-mono"
        value={value}
        onChange={(event) => onChange(event.target.value)}
        spellCheck={false}
      />
    </span>
  );
}
