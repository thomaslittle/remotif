import { useCallback, useEffect, useState } from 'react';
import { Icon } from '../components/Icon';
import { Sheet } from '../components/Sheet';
import { EmptyState, ErrorPanel, JobProgress, Spinner } from '../components/AsyncState';
import { StateChip } from '../components/StateChip';
import { DesignThumb, LayoutPreview, TemplateRender, templateRender } from '../components/DesignPreview';
import { LiveTvThumb } from '../components/Preview';
import { Button } from '../components/ui/button';
import { useTv } from '../lib/store';
import { waitForJob } from '../lib/jobs';
import { messageOf } from '../lib/transport';
import {
  blankDocument,
  cloneDocument,
  designPreview,
  loadCustomDesigns,
  removeCustomDesign,
  type CustomDesign,
} from '../lib/custom-designs';
import { writeDraft } from './DesignEditor';
import type {
  CompanionDraftResponse,
  DesignCatalogItem,
  DesignPreviewResponse,
  DesignsResponse,
  Job,
  Screen,
} from '../lib/types';

export function DesignsScreen({ onNavigate }: { onNavigate: (screen: Screen) => void }) {
  const { status, client, connection, toast, refreshStatus } = useTv();
  const connected = Boolean(status?.tv?.connected);
  const companion = status?.companion ?? null;
  const [data, setData] = useState<DesignsResponse | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [selected, setSelected] = useState<DesignCatalogItem | null>(null);
  const [preview, setPreview] = useState<DesignPreviewResponse | null>(null);
  const [planning, setPlanning] = useState(false);
  const [job, setJob] = useState<Job | null>(null);
  const [busy, setBusy] = useState(false);
  const [confirmUndo, setConfirmUndo] = useState(false);
  const [confirmClear, setConfirmClear] = useState(false);
  const [custom, setCustom] = useState<CustomDesign[]>([]);
  const [deleteTarget, setDeleteTarget] = useState<CustomDesign | null>(null);
  const [tvDraft, setTvDraft] = useState<CompanionDraftResponse | null>(null);

  const load = useCallback(
    async (refresh = false) => {
      if (!connected) return;
      setLoading(true);
      setError(null);
      try {
        setData(await client.designs(refresh));
        if (companion) {
          try {
            setTvDraft(await client.companionDraft());
          } catch {
            setTvDraft(null);
          }
        }
      } catch (problem) {
        setError(messageOf(problem));
      } finally {
        setLoading(false);
      }
    },
    [client, companion, connected],
  );

  useEffect(() => {
    void load();
  }, [load]);

  useEffect(() => {
    if (connection) setCustom(loadCustomDesigns(connection.baseUrl));
  }, [connection]);

  const choose = async (item: DesignCatalogItem, document?: Record<string, unknown>) => {
    if (planning) return;
    setSelected(item);
    setPreview(null);
    setJob(null);
    setPlanning(true);
    try {
      setPreview(
        await client.previewDesign(
          document
            ? { document, base_revision: data?.revision }
            : { design_id: item.id, base_revision: data?.revision },
        ),
      );
    } catch (problem) {
      toast(messageOf(problem), 'error');
      setSelected(null);
    } finally {
      setPlanning(false);
    }
  };

  const customItem = (item: CustomDesign): DesignCatalogItem => {
    const visual = designPreview(item.document);
    return {
      id: item.id,
      meta: { id: item.id, name: item.name, designer: 'You' },
      visual: {
        background: visual.background,
        text: visual.text,
        muted: visual.muted,
        accent: visual.accent,
        fonts: visual.fonts,
        widgets: visual.widgets,
        screensaver: false,
      },
    };
  };

  const startEditor = (name: string, document: Record<string, unknown>, id?: string) => {
    writeDraft({ id, name, document });
    onNavigate('design-editor');
  };

  const duplicate = (name: string, document: Record<string, unknown>, id?: string) => {
    const copy = cloneDocument(document);
    const meta = (copy.meta ?? {}) as Record<string, unknown>;
    meta.name = name;
    if (id) meta.id = id;
    copy.meta = meta;
    startEditor(name, copy, id);
  };

  const customizeBuiltIn = async (item: DesignCatalogItem) => {
    try {
      const next = await client.designCatalog(item.id);
      duplicate(`${item.meta.name ?? item.id} copy`, next.document);
    } catch (problem) {
      toast(messageOf(problem), 'error');
    }
  };

  const chooseCustom = (item: CustomDesign) => {
    void choose(customItem(item), item.document);
  };

  const deleteCustom = () => {
    if (!connection || !deleteTarget) return;
    setCustom(removeCustomDesign(connection.baseUrl, deleteTarget.id));
    setDeleteTarget(null);
    toast('Local design deleted', 'success');
  };

  const run = async (start: () => Promise<Job>, success: string) => {
    setBusy(true);
    setJob(null);
    try {
      const started = await start();
      setJob(started);
      const done = await waitForJob(client, started.id, setJob);
      if (done.state === 'error') {
        toast(done.error ?? 'The design change needs attention.', 'error');
        return false;
      }
      const revision = typeof done.result?.revision === 'number' ? done.result.revision : null;
      const verified = done.result?.verified === true;
      toast(
        revision !== null
          ? `${success} Revision ${revision}${verified ? ' verified on the TV' : ''}.`
          : success,
        'success',
      );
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
    const ok = await run(
      () => client.applyDesign(preview.plan_id, data?.revision),
      'Design applied and verified.',
    );
    if (ok) {
      setSelected(null);
      setPreview(null);
      setJob(null);
    }
  };

  const undo = async () => {
    const ok = await run(
      () => client.undoDesign(data?.revision),
      'The exact previous design was restored.',
    );
    if (ok) {
      setConfirmUndo(false);
      setJob(null);
    }
  };

  const clear = async () => {
    const ok = await run(
      () => client.clearDesign(data?.revision),
      'Classic Home restored.',
    );
    if (ok) {
      setConfirmClear(false);
      setJob(null);
    }
  };

  if (!connected) {
    return (
      <div className="screen screen-designs">
        <header className="screen-head">
          <h1 className="screen-title">Designs</h1>
          <p className="sub">Choose how your TV’s Home looks, preview it, apply it and undo it exactly.</p>
        </header>
        <EmptyState
          icon="palette"
          title="No TV connected"
          body="Designs are read from and applied to a TV. Connect the TV in Remotif on the computer, or pair with the TV directly, then come back here."
          action={
            <Button type="button" variant="secondary" onClick={() => onNavigate('settings')}>
              Connection settings
            </Button>
          }
        />
      </div>
    );
  }

  const design = data?.design;
  const supported = Boolean(design?.supported);
  const activeId = design?.active?.id;
  const activeName = design?.active?.name;
  const activeThumb: DesignCatalogItem | null = (() => {
    if (!data || !activeId) return null;
    const known = data.catalog.find((item) => item.id === activeId);
    if (known) return known;
    if (!data.document) return null;
    const visual = designPreview(data.document as Record<string, unknown>);
    return {
      id: activeId ?? 'active',
      meta: { id: activeId ?? 'active', name: activeName ?? 'Active design', designer: 'You' },
      visual: { ...visual, screensaver: false },
    };
  })();

  const selectedLocal = selected ? custom.find((item) => item.id === selected.id) ?? null : null;
  const templates = (data?.catalog ?? [])
    .filter(({ id }) => !['broadsheet', 'departures', 'night-drive'].includes(id))
    .sort((a, b) => Number(b.id === 'window-seat') - Number(a.id === 'window-seat'));
  const selectedIsTemplate = Boolean(selected && data?.catalog.some((item) => item.id === selected.id));

  return (
    <div className="screen screen-designs is-wide">
      <header className="screen-head">
        <h1 className="screen-title">Designs</h1>
        <p className="sub">
          Choose how your TV’s Home looks. Nothing changes until you confirm a preview, and the design
          it replaces is kept for an exact Undo.
        </p>
        <ol className="journey" aria-label="How a design reaches your TV">
          <li><span>1</span>Pick or edit</li>
          <li><span>2</span>Preview for this TV</li>
          <li><span>3</span>Apply</li>
          <li><span>4</span>Undo any time</li>
        </ol>
      </header>

      {loading && !data && <DesignsSkeleton />}
      {error && <ErrorPanel title="Could not read the TV’s design" message={error} onRetry={() => void load(true)} label="Read the TV again" />}

      {data && (
        <div className="designs-layout">
          <aside className="designs-aside" aria-label="On your TV">
            <section className="card tv-design-card is-stacked">
              <div className="tv-design-thumb">
                <LiveTvThumb active={connected} className="tv-design-live" />
              </div>
              <div className="tv-design-copy">
                <div className="chip-line">
                  <StateChip kind="tv">On your TV</StateChip>
                  {companion && (
                    <StateChip kind="muted" title="The TV owns the applied design">
                      Revision {data.revision ?? 0}
                    </StateChip>
                  )}
                </div>
                <h2>{activeName ?? 'Classic Home'}</h2>
                <p>
                  {activeName
                    ? design?.undo_available
                      ? 'Applied through Remotif. The design it replaced is saved for an exact Undo.'
                      : 'A design document is showing. The classic layout still sits underneath it.'
                    : 'No design document is active, so the classic Remotif Home is showing.'}
                </p>
                <div className="tv-design-actions">
                  {data.document && (
                    <Button
                      variant="secondary"
                      size="sm"
                      type="button"
                      onClick={() => duplicate(`${activeName ?? 'Current'} copy`, data.document as Record<string, unknown>)}
                    >
                      <Icon name="pencil" size={15} />
                      Edit a copy
                    </Button>
                  )}
                  {design?.undo_available && (
                    <Button variant="secondary" size="sm" type="button" onClick={() => setConfirmUndo(true)} disabled={busy}>
                      <Icon name="undo" size={15} />
                      Undo last apply
                    </Button>
                  )}
                  {activeId && (
                    <Button variant="ghost" size="sm" type="button" onClick={() => setConfirmClear(true)} disabled={busy}>
                      <Icon name="homeKey" size={15} />
                      Classic Home
                    </Button>
                  )}
                </div>
              </div>
              <p className="tv-design-note">
                {companion
                  ? 'Captured on the TV itself while Remotif Home is on screen; paused when another app is in front. Template cards below are labelled examples, not this TV.'
                  : 'The TV’s own picture, captured live and paused when this card is off-screen. Template cards below are labelled examples, not this TV.'}
              </p>
            </section>

            {data.conflict && (
              <section className="notice is-warn" role="status">
                <Icon name="alert" size={18} />
                <div>
                  <strong>The TV changed outside this phone</strong>
                  <p>
                    Something else wrote a design, most likely the desktop app. The TV adopted it as
                    revision {data.revision ?? 0} and cleared Undo, so nothing silently overwrites the
                    newer design. Review it and apply again if you want yours.
                  </p>
                </div>
              </section>
            )}

            {!supported && (
              <section className="notice is-warn">
                <Icon name="alert" size={18} />
                <div>
                  <strong>Update Remotif Home to use designs</strong>
                  <p>
                    Designs render on Remotif Home {design?.min_launcher_version ?? 5} or newer.
                    {design?.installed
                      ? ` This TV has version ${design?.launcher_version}.`
                      : ' Remotif Home is not installed on this TV.'}{' '}
                    Use the desktop app’s reviewed setup to install or update it. Nothing here changes the TV.
                  </p>
                </div>
              </section>
            )}

            <p className="aside-meta">
              Remotif Home {design?.launcher_version ?? '—'} ·{' '}
              <button type="button" className="text-link" onClick={() => void load(true)} disabled={loading}>
                {loading ? 'Reading…' : 'Read the TV again'}
              </button>
            </p>
          </aside>

          {supported && (
            <div className="designs-main">
              <section aria-labelledby="mine-title">
                <div className="section-head">
                  <h2 id="mine-title">On this {companion ? 'phone and TV' : 'phone'}</h2>
                  <span>{custom.length + (tvDraft?.document ? 1 : 0)} saved</span>
                </div>

                <div className="design-grid">
                  {companion && tvDraft?.document && (
                    <article className="design-tile">
                      <button
                        type="button"
                        className="design-tile-main"
                        onClick={() =>
                          startEditor(
                            String((tvDraft.document?.meta as Record<string, unknown> | undefined)?.name ?? 'TV draft'),
                            tvDraft.document as Record<string, unknown>,
                          )
                        }
                      >
                        <LayoutPreview document={tvDraft.document} />
                        <span className="design-tile-meta">
                          <strong>
                            {String((tvDraft.document.meta as Record<string, unknown> | undefined)?.name ?? 'Unsaved draft')}
                          </strong>
                          <StateChip kind="tvdraft">Draft on the TV · not applied</StateChip>
                        </span>
                      </button>
                      <div className="design-tile-actions">
                        <button
                          type="button"
                          className="tile-action is-danger"
                          onClick={async () => {
                            try {
                              await client.deleteCompanionDraft();
                              setTvDraft(null);
                              toast('Draft deleted from the TV', 'success');
                            } catch (problem) {
                              toast(messageOf(problem), 'error');
                            }
                          }}
                        >
                          Delete draft
                        </button>
                      </div>
                    </article>
                  )}

                  {custom.map((item) => (
                    <article className="design-tile" key={item.id}>
                      <button
                        type="button"
                        className="design-tile-main"
                        onClick={() => chooseCustom(item)}
                        disabled={planning || busy}
                        aria-label={`Preview ${item.name} for this TV`}
                      >
                        <LayoutPreview document={item.document} />
                        <span className="design-tile-meta">
                          <strong>{item.name}</strong>
                          <StateChip kind="saved">Saved on this phone</StateChip>
                        </span>
                      </button>
                      <div className="design-tile-actions">
                        <button type="button" className="tile-action" onClick={() => startEditor(item.name, item.document, item.id)}>
                          <Icon name="pencil" size={15} />
                          Edit
                        </button>
                        <button type="button" className="tile-action" onClick={() => duplicate(`${item.name} copy`, item.document)}>
                          <Icon name="copy" size={15} />
                          Duplicate
                        </button>
                        <button type="button" className="tile-action is-danger" onClick={() => setDeleteTarget(item)}>
                          <Icon name="x" size={15} />
                          Delete
                        </button>
                      </div>
                    </article>
                  ))}

                  <div className="design-tile is-new">
                    <p>
                      <strong>Make one of your own</strong>
                      Start from a template, the design on your TV, or a blank Home. Edits stay on this
                      phone until you apply them.
                    </p>
                    <div className="design-tile-actions">
                      <Button variant="primary" size="sm" type="button" onClick={() => startEditor('Untitled design', blankDocument())}>
                        <Icon name="pencil" size={15} />
                        Blank design
                      </Button>
                      {templates[0] && (
                        <Button variant="secondary" size="sm" type="button" onClick={() => void customizeBuiltIn(templates[0])}>
                          Start from {templates[0].meta.name ?? 'a template'}
                        </Button>
                      )}
                    </div>
                  </div>
                </div>
              </section>

              <section aria-labelledby="templates-title">
                <div className="section-head">
                  <h2 id="templates-title">Templates</h2>
                  <span>{templates.length} built in</span>
                </div>
                <div className="design-grid is-templates">
                  {templates.map((item) => {
                    const active = activeId === item.id;
                    return (
                      <button
                        key={item.id}
                        type="button"
                        className={`design-tile design-tile-main ${active ? 'is-active' : ''}`}
                        onClick={() => void choose(item)}
                        disabled={planning || busy}
                        aria-label={`${item.meta.name ?? item.id}${active ? ', on your TV' : ''}. Preview for this TV`}
                      >
                        <TemplateRender id={item.id} visual={item.visual} name={item.meta.name} />
                        <span className="design-tile-meta">
                          <strong>{item.meta.name ?? item.id}</strong>
                          {active ? (
                            <StateChip kind="tv">On your TV</StateChip>
                          ) : (
                            <em>{item.meta.inspiration ?? item.meta.description ?? 'Template'}</em>
                          )}
                        </span>
                      </button>
                    );
                  })}
                </div>
                <p className="home-foot">
                  Miniatures use each template’s own colours on this phone’s fonts; they are not TV
                  screenshots. The TV shows the real render after you apply.
                </p>
              </section>
            </div>
          )}
        </div>
      )}

      <Sheet
        open={Boolean(selected)}
        onClose={() => {
          if (!busy) {
            setSelected(null);
            setPreview(null);
            setJob(null);
          }
        }}
        title={selected ? selected.meta.name ?? selected.id : 'Design'}
        subtitle={planning ? 'Checking it against your TV…' : preview ? 'Checked for this TV · nothing has changed yet' : selected?.meta.description}
        footer={
          <>
            <Button variant="secondary"
              type="button"
              onClick={() => {
                setSelected(null);
                setPreview(null);
                setJob(null);
              }}
              disabled={busy}
            >
              Not now
            </Button>
            <Button variant="primary"
              type="button"
              onClick={() => void apply()}
              disabled={!preview || busy}
            >
              {busy ? <Spinner size={17} /> : <Icon name="check" size={17} />}
              Apply to TV
            </Button>
          </>
        }
      >
        {selected && (
          <figure className="sheet-figure">
            {selectedLocal ? (
              <LayoutPreview document={selectedLocal.document} />
            ) : (
              <DesignThumb visual={selected.visual} name={selected.meta.name} />
            )}
            <figcaption>Miniature drawn on this device · the TV renders the real design</figcaption>
          </figure>
        )}
        {planning && (
          <div className="settings-inline-loading">
            <Spinner size={17} /> Checking the document against this TV…
          </div>
        )}
        {preview && (
          <>
            <p className="sheet-copy">
              {preview.active_before?.name
                ? `“${preview.active_before.name}” will be replaced.`
                : 'Classic Home will be replaced.'}{' '}
              The exact previous design and screensaver are saved before the first write.
            </p>
            <dl className="design-facts">
              <div>
                <dt>Document</dt>
                <dd>{((preview.summary.json_bytes ?? 0) / 1024).toFixed(1)} KiB</dd>
              </div>
              <div>
                <dt>Widgets</dt>
                <dd>
                  {Object.values(preview.summary.surfaces ?? {})
                    .reduce((total, surface) => total + surface.widgets, 0)
                    .toString()}
                </dd>
              </div>
              <div>
                <dt>Fonts</dt>
                <dd>{(preview.summary.fonts ?? []).slice(0, 3).join(', ') || '—'}</dd>
              </div>
              <div>
                <dt>Motion</dt>
                <dd>
                  {[preview.summary.motion?.entrance, preview.summary.motion?.ambient]
                    .filter(Boolean)
                    .join(' · ') || 'still'}
                </dd>
              </div>
            </dl>
            {selected && selectedIsTemplate && (
              <Button variant="secondary" size="sm" className="editor-wide"
                type="button"
                onClick={() => void customizeBuiltIn(selected)}
              >
                <Icon name="pencil" size={15} />
                Edit a copy first
              </Button>
            )}
            <p className="settings-note">{preview.note}</p>
          </>
        )}
        <JobProgress job={job} />
        {job?.result && (
          <p className="settings-note">
            {String(job.result.verified ? 'Verified on the TV' : 'Waiting for the TV')}
            {typeof job.result.revision === 'number' ? ` · revision ${job.result.revision}` : ''}
            {job.result.path === 'app' ? ' · rendered by the launcher from its own storage' : ''}
          </p>
        )}
      </Sheet>

      <Sheet
        open={confirmUndo}
        onClose={() => {
          if (!busy) setConfirmUndo(false);
        }}
        title="Restore the previous design?"
        subtitle="Exact saved design and screensaver"
        footer={
          <>
            <Button variant="secondary"
              type="button"
              onClick={() => setConfirmUndo(false)}
              disabled={busy}
            >
              Keep this design
            </Button>
            <Button variant="primary"
              type="button"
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
          {companion
            ? 'The TV kept the exact previous design, its settings value and its screensaver before this apply. Restore writes those back and verifies them.'
            : 'Remotif saved the exact remotif_design value and screensaver component for this physical TV. Restore only writes those two settings.'}
        </p>
        <JobProgress job={job} />
      </Sheet>

      <Sheet
        open={confirmClear}
        onClose={() => {
          if (!busy) setConfirmClear(false);
        }}
        title="Return to the classic Home?"
        subtitle="The v4 layout underneath the design"
        footer={
          <>
            <Button variant="secondary"
              type="button"
              onClick={() => setConfirmClear(false)}
              disabled={busy}
            >
              Keep the design
            </Button>
            <Button variant="primary"
              type="button"
              onClick={() => void clear()}
              disabled={busy}
            >
              {busy ? <Spinner size={17} /> : <Icon name="homeKey" size={17} />}
              Show classic Home
            </Button>
          </>
        }
      >
        <p className="sheet-copy">
          This removes the design document and leaves <code>remotif_home</code> untouched. The
          previous design is saved for Undo.
        </p>
        <JobProgress job={job} />
      </Sheet>

      <Sheet
        open={Boolean(deleteTarget)}
        onClose={() => setDeleteTarget(null)}
        title="Delete this local design?"
        subtitle={deleteTarget?.name}
        tone="danger"
        footer={
          <>
            <Button variant="secondary" type="button" onClick={() => setDeleteTarget(null)}>
              Keep it
            </Button>
            <Button variant="danger" type="button" onClick={deleteCustom}>
              Delete
            </Button>
          </>
        }
      >
        <p className="sheet-copy">
          This removes the saved copy from this phone. It does not touch the TV or an applied
          design; Undo on the TV remains available.
        </p>
      </Sheet>
    </div>
  );
}

function DesignsSkeleton() {
  return (
    <div className="designs-layout" aria-hidden="true">
      <div className="designs-aside">
        <span className="skeleton-block is-tall" />
      </div>
      <div className="designs-main design-grid is-templates">
        {Array.from({ length: 6 }).map((_, index) => (
          <span className="skeleton-block" key={index} />
        ))}
      </div>
    </div>
  );
}
