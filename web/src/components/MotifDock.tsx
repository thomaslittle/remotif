import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { ProviderMark } from './ProviderMark';
import { Icon } from './Icon';
import { MotifMark } from './MotifMark';
import { Sheet } from './Sheet';
import { Segmented } from './Segmented';
import { JobProgress, Spinner } from './AsyncState';
import { Button } from './ui/button';
import { Textarea } from './ui/input';
import {
  Select,
  SelectContent,
  SelectGroup,
  SelectItem,
  SelectLabel,
  SelectTrigger,
  SelectValue,
} from './ui/select';
import { useTv } from '../lib/store';
import { waitForJob } from '../lib/jobs';
import { messageOf } from '../lib/transport';
import {
  allModels,
  preferredModel,
  useMotifModels,
} from '../lib/motif-models';
import {
  diffDocuments,
  designPreview,
  previewFontStack,
  upsertCustomDesign,
  type DesignDocument,
} from '../lib/custom-designs';
import type {
  DesignsResponse,
  Job,
  MotifDesignMode,
  MotifDesignResult,
  MotifModel,
  Screen,
} from '../lib/types';

const MODES: Array<{ value: MotifDesignMode; label: string; note: string }> = [
  {
    value: 'edit',
    label: 'Edit this design',
    note: 'Small changes to the dashboard on the TV now. Everything you did not ask for stays exactly as it is.',
  },
  {
    value: 'create',
    label: 'Create a new dashboard',
    note: 'A complete new design from your prompt. It is saved in Designs and applied only after you confirm.',
  },
];

/**
 * The global Motif design composer. It opens from any screen, always shows the active design it
 * is working from, and makes the two intents explicit: edit the active document, or build a whole
 * new dashboard. The model only ever produces a document; the person confirms before any write.
 */
export function MotifDock({
  open,
  onClose,
  onNavigate,
}: {
  open: boolean;
  onClose: () => void;
  onNavigate: (screen: Screen) => void;
}) {
  const { client, connection, status, toast, refreshStatus } = useTv();
  const connected = Boolean(status?.tv?.connected);
  const { models, error: modelsError, loading: loadingModels, load: loadModels } = useMotifModels();

  const [context, setContext] = useState<DesignsResponse | null>(null);
  const [contextError, setContextError] = useState<string | null>(null);
  const [loadingContext, setLoadingContext] = useState(false);
  const [mode, setMode] = useState<MotifDesignMode>('edit');
  const [text, setText] = useState('');
  const [modelKey, setModelKey] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [statusLine, setStatusLine] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [job, setJob] = useState<Job | null>(null);
  const [result, setResult] = useState<MotifDesignResult | null>(null);
  const [applying, setApplying] = useState(false);
  const [applied, setApplied] = useState(false);
  const [undoAvailable, setUndoAvailable] = useState(false);
  const [consentOpen, setConsentOpen] = useState(false);
  const wasOpen = useRef(false);

  const activeMeta = context?.design.active ?? null;
  const activeDocument = (context?.document as DesignDocument | null) ?? null;
  const supported = Boolean(context?.design.supported);
  const activeName = activeMeta?.name ?? activeMeta?.id ?? null;

  const loadContext = useCallback(async () => {
    if (!connected) return;
    setLoadingContext(true);
    setContextError(null);
    try {
      setContext(await client.designs(false));
    } catch (problem) {
      setContextError(messageOf(problem));
    } finally {
      setLoadingContext(false);
    }
  }, [client, connected]);

  // Refresh context and models each time the dock is opened.
  useEffect(() => {
    if (open && !wasOpen.current) {
      wasOpen.current = true;
      setError(null);
      setResult(null);
      setJob(null);
      setApplied(false);
      setStatusLine(null);
      void loadContext();
      void loadModels(false);
    }
    if (!open) wasOpen.current = false;
  }, [open, loadContext, loadModels]);

  // Default the intent from what is on the TV, without overriding a person's choice.
  useEffect(() => {
    if (!open || !context) return;
    setMode((current) => {
      if (activeMeta) return current;
      return 'create';
    });
  }, [open, context, activeMeta]);

  useEffect(() => {
    if (!models || modelKey) return;
    const preferred = preferredModel(models);
    if (preferred) setModelKey(preferred.key);
  }, [models, modelKey]);

  useEffect(() => {
    if (!open) return;
    return client.subscribe((event) => {
      if (event.type !== 'motif-design') return;
      if (event.mode && event.mode !== mode) return;
      if (event.message) setStatusLine(event.message);
    });
  }, [client, open, mode]);

  const selectedModel: MotifModel | null = useMemo(
    () => allModels(models).find((model) => model.key === modelKey) ?? null,
    [models, modelKey],
  );

  const diff = useMemo(
    () =>
      result
        ? diffDocuments(result.mode === 'edit' ? activeDocument : null, result.document)
        : null,
    [result, activeDocument],
  );

  const canGenerate =
    connected && supported && !busy && text.trim().length > 0 && Boolean(modelKey) &&
    (mode === 'create' || Boolean(activeDocument));

  const generate = useCallback(
    async (meteredConsent = false) => {
      const prompt = text.trim();
      if (!prompt || busy) return;
      if (!modelKey) {
        setError('Choose a model first.');
        return;
      }
      if (mode === 'edit' && !activeDocument) {
        setError('No design is active on the TV. Switch to Create a new dashboard.');
        return;
      }
      if (selectedModel?.paid && !meteredConsent) {
        setConsentOpen(true);
        return;
      }
      setConsentOpen(false);
      setBusy(true);
      setError(null);
      setResult(null);
      setApplied(false);
      setJob(null);
      setStatusLine('Drafting…');
      try {
        const input = { text: prompt, model_key: modelKey, allow_paid: Boolean(selectedModel?.paid) };
        const started =
          mode === 'edit' ? await client.motifDesignEdit(input) : await client.motifDesignCreate(input);
        setJob(started);
        const done = await waitForJob(client, started.id, setJob, 600000);
        if (done.state === 'error') {
          setError(done.error ?? 'Motif could not draft that design. Nothing was changed.');
          return;
        }
        const value = done.result as unknown as MotifDesignResult | null;
        if (!value || !value.plan_id || !value.document) {
          setError('Motif returned no usable design. Nothing was changed.');
          return;
        }
        setResult(value);
        setStatusLine(null);
      } catch (problem) {
        setError(messageOf(problem));
      } finally {
        setBusy(false);
        setStatusLine(null);
      }
    },
    [activeDocument, busy, client, mode, modelKey, selectedModel, text],
  );

  const apply = useCallback(async () => {
    if (!result || applying) return;
    setApplying(true);
    setError(null);
    try {
      const started = await client.applyDesign(result.plan_id);
      setJob(started);
      const done = await waitForJob(client, started.id, setJob);
      if (done.state === 'error') {
        setError(done.error ?? 'The TV did not accept that design. Nothing was changed.');
        return;
      }
      if (result.mode === 'create' && result.created_id && connection) {
        upsertCustomDesign(connection.baseUrl, {
          id: result.created_id,
          name: result.created_name ?? result.design?.name ?? 'Motif dashboard',
          document: result.document,
          updatedAt: Date.now(),
        });
      }
      setApplied(true);
      setUndoAvailable(true);
      await refreshStatus();
      await loadContext();
      toast(
        result.mode === 'edit'
          ? 'The active design was updated on the TV.'
          : 'New dashboard applied and saved in Designs.',
        'success',
      );
    } catch (problem) {
      setError(messageOf(problem));
    } finally {
      setApplying(false);
    }
  }, [applying, client, connection, loadContext, refreshStatus, result, toast]);

  const undo = useCallback(async () => {
    if (applying) return;
    setApplying(true);
    setError(null);
    try {
      const started = await client.undoDesign();
      setJob(started);
      const done = await waitForJob(client, started.id, setJob);
      if (done.state === 'error') {
        setError(done.error ?? 'The previous design was not restored.');
        return;
      }
      setApplied(false);
      setUndoAvailable(false);
      setResult(null);
      await refreshStatus();
      await loadContext();
      toast('Previous design and screensaver restored.', 'success');
    } catch (problem) {
      setError(messageOf(problem));
    } finally {
      setApplying(false);
    }
  }, [applying, client, loadContext, refreshStatus, toast]);

  const go = (screen: Screen) => {
    onNavigate(screen);
    onClose();
  };

  const activeLine = loadingContext
    ? 'Reading the active design…'
    : activeMeta
      ? `Editing: ${activeName}`
      : supported
        ? 'No design — classic Home'
        : 'Remotif Home 5 is not installed';

  return (
    <>
      <Sheet
        open={open}
        onClose={onClose}
        title="Motif"
        subtitle="Draft a design, then confirm on the TV"
        className="sheet-motif-dock"
      >
        <div className="motif-dock">
          <div className="motif-dock-context">
            <span className={`motif-dock-dot ${activeMeta ? 'is-on' : ''}`} aria-hidden="true" />
            <div>
              <strong>{activeLine}</strong>
              <em>
                {mode === 'create'
                  ? activeMeta
                    ? `This new dashboard replaces ${activeName} when you apply it; Undo restores it exactly.`
                    : 'A new dashboard starts from your prompt, not from a copy of the classic Home.'
                  : activeMeta
                    ? 'Changes are built from this document; unrelated fields are preserved.'
                    : 'No design document is active.'}
              </em>
            </div>
            <button
              type="button"
              className="link-button"
              onClick={() => void loadContext()}
              disabled={loadingContext}
            >
              {loadingContext ? <Spinner size={13} /> : <Icon name="refresh" size={13} />}
              Refresh
            </button>
          </div>

          {contextError && (
            <div className="motif-error is-inline">
              <Icon name="alert" size={17} />
              <p>{contextError}</p>
            </div>
          )}

          <Segmented
            ariaLabel="Design intent"
            value={mode}
            onChange={(next) => {
              setMode(next);
              setResult(null);
              setJob(null);
              setApplied(false);
              setError(null);
            }}
            options={MODES.map((item) => ({ value: item.value, label: item.label }))}
          />
          <p className="motif-dock-mode-note">
            {MODES.find((item) => item.value === mode)?.note}
          </p>

          {!supported && !loadingContext && (
            <div className="motif-error is-inline">
              <Icon name="alert" size={17} />
              <p>
                Designs render on Remotif Home 5 or newer. Update the launcher from the desktop app,
                then try again. Nothing here changes the TV.
              </p>
            </div>
          )}
          {mode === 'edit' && !activeDocument && supported && !loadingContext && (
            <div className="motif-error is-inline">
              <Icon name="alert" size={17} />
              <p>
                No design document is active, so there is nothing to edit. Switch to{' '}
                <strong>Create a new dashboard</strong>, or apply a design in Designs first.
              </p>
            </div>
          )}

          <Textarea
            className="motif-input"
            value={text}
            onChange={(event) => setText(event.target.value)}
            rows={3}
            maxLength={16000}
            placeholder={
              mode === 'edit'
                ? 'Make the clock larger and the accent teal'
                : 'Build a warm minimal dashboard with a big clock and my apps'
            }
            disabled={busy || !supported}
          />

          <div className="motif-dock-model">
            <label>
              <span>Model</span>
              <Select
                value={modelKey ?? '__none'}
                onValueChange={(value) => setModelKey(value === '__none' ? null : value)}
                disabled={loadingModels || busy}
              >
                <SelectTrigger aria-label="Motif model">
                  <SelectValue placeholder="Choose a model" />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value="__none">
                    {loadingModels ? 'Finding models…' : models ? 'Choose a model' : 'No models found'}
                  </SelectItem>
                  {(models?.providers ?? []).map((provider) => (
                    <SelectGroup key={provider.id}>
                      <SelectLabel>
                        <ProviderMark provider={provider.id} />
                        {provider.label}
                      </SelectLabel>
                      {provider.models.map((model) => (
                        <SelectItem key={model.key} value={model.key}>
                          {model.name}
                          {model.declared ? ' · declared' : model.paid ? ' · metered' : ''}
                          {model.eligible ? '' : ' · not verified'}
                        </SelectItem>
                      ))}
                    </SelectGroup>
                  ))}
                </SelectContent>
              </Select>
            </label>
            <button
              type="button"
              className="link-button"
              onClick={() => void loadModels(true)}
              disabled={loadingModels}
            >
              {loadingModels ? <Spinner size={13} /> : <Icon name="refresh" size={13} />}
              Refresh
            </button>
          </div>

          {modelsError && (
            <div className="motif-error is-inline">
              <Icon name="alert" size={17} />
              <p>
                Could not reach local-ai-kit. Start it on the computer, sign in to a provider, then
                refresh. {modelsError}
              </p>
            </div>
          )}

          {statusLine && (
            <div className="motif-status">
              {busy && <Spinner size={15} />}
              <span>{statusLine}</span>
            </div>
          )}
          {error && (
            <div className="motif-error is-inline">
              <Icon name="alert" size={17} />
              <p>{error}</p>
            </div>
          )}

          {!result && (
            <Button variant="primary" className="motif-dock-generate"
              type="button"
              onClick={() => void generate()}
              disabled={!canGenerate}
            >
              {busy ? <Spinner size={16} /> : <MotifMark size={16} />}
              {mode === 'edit' ? 'Draft the edit' : 'Draft a new dashboard'}
            </Button>
          )}
          {!result && job && <JobProgress job={job} />}

          {result && diff && (
            <section className="motif-dock-result">
              <div className="design-beforeafter">
                <figure>
                  <DesignMini
                    document={activeDocument}
                    label={activeName ?? 'Classic Home'}
                  />
                  <figcaption>
                    Before · {activeName ?? 'classic Home'}
                  </figcaption>
                </figure>
                <Icon name="chevron" size={18} />
                <figure>
                  <DesignMini
                    document={result.document}
                    label={result.design?.name ?? 'Proposed'}
                  />
                  <figcaption>
                    After · {result.design?.name ?? result.created_name ?? 'Proposed'}
                  </figcaption>
                </figure>
              </div>

              <p className="motif-dock-summary">
                {result.mode === 'edit'
                  ? diff.identical
                    ? 'Motif returned the active document unchanged. Nothing to apply.'
                    : 'This is the active design with only these changes:'
                  : 'A new design document, saved in Designs when you apply it:'}
              </p>
              {diff.notes.length > 0 && (
                <ul className="motif-dock-diff">
                  {diff.notes.map((note) => (
                    <li key={note}>{note}</li>
                  ))}
                </ul>
              )}
              <dl className="design-facts">
                <div>
                  <dt>Document</dt>
                  <dd>{((result.summary.json_bytes ?? 0) / 1024).toFixed(1)} KiB</dd>
                </div>
                <div>
                  <dt>Widgets</dt>
                  <dd>
                    {Object.values(result.summary.surfaces ?? {})
                      .reduce((total, surface) => total + surface.widgets, 0)
                      .toString()}
                  </dd>
                </div>
                <div>
                  <dt>Fonts</dt>
                  <dd>{(result.summary.fonts ?? []).slice(0, 3).join(', ') || '—'}</dd>
                </div>
                <div>
                  <dt>Motion</dt>
                  <dd>
                    {[result.summary.motion?.entrance, result.summary.motion?.ambient]
                      .filter(Boolean)
                      .join(' · ') || 'still'}
                  </dd>
                </div>
              </dl>

              <div className="motif-dock-actions">
                <Button variant="secondary"
                  type="button"
                  onClick={() => {
                    setResult(null);
                    setJob(null);
                  }}
                  disabled={applying}
                >
                  Discard draft
                </Button>
                {applied ? (
                  <Button variant="primary"
                    type="button"
                    onClick={() => void undo()}
                    disabled={applying || !undoAvailable}
                  >
                    {applying ? <Spinner size={16} /> : <Icon name="undo" size={16} />}
                    Undo on TV
                  </Button>
                ) : (
                  <Button variant="primary"
                    type="button"
                    onClick={() => void apply()}
                    disabled={applying || diff.identical}
                  >
                    {applying ? <Spinner size={16} /> : <Icon name="check" size={16} />}
                    {result.mode === 'edit' ? 'Apply to TV' : 'Save & apply'}
                  </Button>
                )}
              </div>
              {applied && (
                <p className="settings-note">
                  Applied and verified. Undo restores the exact previous design and screensaver.
                </p>
              )}
              <p className="settings-note">{result.note}</p>
              {job && <JobProgress job={job} />}
            </section>
          )}

          <p className="motif-disclaimer">
            The model drafts only. Nothing is written until you press Apply and the bridge verifies
            the TV.{' '}
            <button type="button" onClick={() => go('motif')}>
              Open Motif chat
            </button>{' '}
            ·{' '}
            <button type="button" onClick={() => go('designs')}>
              Designs
            </button>
          </p>
        </div>
      </Sheet>

      <Sheet
        open={consentOpen}
        onClose={() => setConsentOpen(false)}
        title="Draft with a metered route?"
        subtitle={selectedModel?.name}
        footer={
          <>
            <Button variant="secondary" type="button" onClick={() => setConsentOpen(false)}>
              Not now
            </Button>
            <Button variant="primary" type="button" onClick={() => void generate(true)}>
              <MotifMark size={16} />
              Draft metered
            </Button>
          </>
        }
      >
        <p className="sheet-copy">
          {selectedModel?.declared
            ? 'This route is declared as part of your subscription because the provider did not report billing. '
            : 'The provider meters this route. '}
          This draft carries explicit paid consent for this route only. Nothing is auto-selected.
        </p>
      </Sheet>
    </>
  );
}

/** A palette miniature of a document. Not a screenshot; the TV shows the real render after apply. */
function DesignMini({ document, label }: { document: DesignDocument | null; label: string }) {
  if (!document) {
    return (
      <span
        className="design-thumb"
        style={{
          background: 'linear-gradient(145deg, #1b1b21, #1b1b21 55%, #2c2c36)',
          color: '#f5f5f7',
        }}
      >
        <span className="design-thumb-top" style={{ color: '#9a9aa6' }}>
          Classic Home
        </span>
        <span className="design-thumb-time">21:04</span>
        <span className="design-thumb-bottom">
          <span style={{ background: '#8a8a96' }} />
          <span style={{ background: '#5a5a66' }} />
          <span style={{ background: '#c8c8d0' }} />
        </span>
      </span>
    );
  }
  const visual = designPreview(document);
  const font = previewFontStack(visual.fonts[0]);
  return (
    <span
      className="design-thumb"
      style={{
        background: `linear-gradient(145deg, ${visual.background}, ${visual.background} 55%, ${visual.accent}22)`,
        color: visual.text,
      }}
    >
      <span className="design-thumb-glow" style={{ background: visual.accent }} aria-hidden="true" />
      <span className="design-thumb-top" style={{ color: visual.muted, fontFamily: font }}>
        {label.slice(0, 28)}
      </span>
      <span className="design-thumb-time" style={{ fontFamily: font }}>
        21:04
      </span>
      <span className="design-thumb-bottom">
        <span style={{ background: visual.accent }} />
        <span style={{ background: visual.muted }} />
        <span style={{ background: visual.text }} />
      </span>
    </span>
  );
}
