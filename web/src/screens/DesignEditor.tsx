import { useCallback, useEffect, useMemo, useState } from 'react';
import { Icon } from '../components/Icon';
import { StateChip } from '../components/StateChip';
import { LayoutPreview } from '../components/DesignPreview';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '../components/ui/tabs';
import { Sheet } from '../components/Sheet';
import { Spinner } from '../components/AsyncState';
import { Button } from '../components/ui/button';
import { Checkbox } from '../components/ui/checkbox';
import { Field, FieldLabel } from '../components/ui/field';
import { Input, Textarea } from '../components/ui/input';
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
import {
  blankDocument,
  cloneDocument,
  compactBytes,
  designPreview,
  newDesignId,
  previewFontStack,
  upsertCustomDesign,
  validateDocument,
  type DesignDocument,
} from '../lib/custom-designs';
import type {
  DesignPreviewResponse,
  Job,
  Screen,
} from '../lib/types';

const DRAFT_KEY = 'remotif.designs.draft.v1';

export interface DesignDraft {
  id?: string;
  name: string;
  document: DesignDocument;
}

const COLOR_LABELS: Record<string, string> = {
  bg: 'Background',
  panel: 'Panels',
  text: 'Text',
  muted: 'Muted text',
  accent: 'Accent',
  line: 'Dividers',
};

export function readDraft(): DesignDraft | null {
  try {
    const raw = sessionStorage.getItem(DRAFT_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as DesignDraft;
    if (!parsed?.document || typeof parsed.document !== 'object') return null;
    return parsed;
  } catch {
    return null;
  }
}

export function writeDraft(draft: DesignDraft): void {
  sessionStorage.setItem(DRAFT_KEY, JSON.stringify(draft));
}

const FAMILIES = [
  'Outfit', 'Anton', 'Archivo Black', 'Montserrat', 'Oswald', 'League Spartan',
  'Lilita One', 'Jaro', 'Geist', 'Instrument Serif', 'Rethink Sans', 'Inter',
  'Poppins', 'Fraunces', 'IBM Plex Mono', 'Space Grotesk', 'JetBrains Mono',
  'Bebas Neue', 'Barlow Condensed', 'Bricolage Grotesque', 'Syne',
  'Cormorant Garamond', 'Unbounded',
];

const WIDGET_TYPES = [
  'clock', 'date', 'greeting', 'text', 'quote', 'weather', 'forecast', 'moon',
  'sun', 'divider', 'progress', 'dock', 'applist', 'system', 'image', 'shape',
];

export function DesignEditorScreen({ onNavigate }: { onNavigate: (screen: Screen) => void }) {
  const { client, connection, refreshStatus, toast, status } = useTv();
  const companion = status?.companion ?? null;
  const [draft] = useState<DesignDraft>(() => readDraft() ?? {
    name: 'Untitled design',
    document: blankDocument(),
  });
  const [document, setDocument] = useState<DesignDocument>(() => cloneDocument(draft.document));
  const [name, setName] = useState(draft.name);
  const [jsonText, setJsonText] = useState(() => JSON.stringify(draft.document, null, 2));
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [preview, setPreview] = useState<DesignPreviewResponse | null>(null);
  const [job, setJob] = useState<Job | null>(null);
  const [busy, setBusy] = useState(false);
  const [savedId, setSavedId] = useState<string | null>(draft.id ?? null);
  const [dirty, setDirty] = useState(false);
  const [installedApps, setInstalledApps] = useState<string[] | null>(null);
  const [readingApps, setReadingApps] = useState(false);
  const [appSearch, setAppSearch] = useState('');

  const loadApps = useCallback(async () => {
    setReadingApps(true);
    try {
      const inventory = await client.apps();
      setInstalledApps(inventory.apps);
    } catch (problem) {
      toast(messageOf(problem), 'error');
    } finally {
      setReadingApps(false);
    }
  }, [client, toast]);

  useEffect(() => {
    void loadApps();
  }, [loadApps]);

  const surfaces = (document.surfaces ?? {}) as Record<string, unknown>;
  const home = (surfaces.home ?? {}) as Record<string, unknown>;
  const widgets = Array.isArray(home.widgets) ? (home.widgets as Array<Record<string, unknown>>) : [];
  const colors = ((document.theme as Record<string, unknown> | undefined)?.colors ?? {}) as Record<string, unknown>;
  const fonts = ((document.theme as Record<string, unknown> | undefined)?.fonts ?? {}) as Record<string, unknown>;
  const background = (home.background ?? {}) as Record<string, unknown>;
  const sources = (Array.isArray(document.sources) ? document.sources : [])
    .filter((item): item is Record<string, unknown> => Boolean(item) && typeof item === 'object')
    .map((item, index) => ({
      id: typeof item.id === 'string' && item.id ? item.id : `source-${index}`,
      type: typeof item.type === 'string' ? item.type.toLowerCase() : 'image',
      label: typeof item.title === 'string' && item.title
        ? item.title
        : typeof item.id === 'string' && item.id
          ? item.id.replace(/[-_]/g, ' ').replace(/^./, (c) => c.toUpperCase())
          : `Source ${index + 1}`,
    }));
  const activeSource = sources.find((item) => item.id === String(background.source ?? ''));
  const visual = useMemo(() => designPreview(document), [document]);

  const mutate = useCallback((change: (copy: DesignDocument) => void) => {
    setDocument((current) => {
      const copy = cloneDocument(current);
      change(copy);
      setJsonText(JSON.stringify(copy, null, 2));
      return copy;
    });
    setNotice(null);
    setDirty(true);
  }, []);

  const setMeta = (key: string, value: unknown) => {
    mutate((copy) => {
      const meta = (copy.meta ?? {}) as Record<string, unknown>;
      meta[key] = value;
      copy.meta = meta;
    });
  };

  const setColor = (key: string, value: string) => {
    mutate((copy) => {
      const theme = (copy.theme ?? {}) as Record<string, unknown>;
      const colorMap = (theme.colors ?? {}) as Record<string, unknown>;
      colorMap[key] = value;
      theme.colors = colorMap;
      copy.theme = theme;
    });
  };

  const setFont = (token: string, field: string, value: unknown) => {
    mutate((copy) => {
      const theme = (copy.theme ?? {}) as Record<string, unknown>;
      const fontMap = (theme.fonts ?? {}) as Record<string, unknown>;
      const font = (fontMap[token] ?? {}) as Record<string, unknown>;
      font[field] = value;
      fontMap[token] = font;
      theme.fonts = fontMap;
      copy.theme = theme;
    });
  };

  const setBackground = (field: string, value: unknown) => {
    mutate((copy) => {
      const surface = ((copy.surfaces as Record<string, unknown>).home ?? {}) as Record<string, unknown>;
      const bg = (surface.background ?? {}) as Record<string, unknown>;
      bg[field] = value;
      surface.background = bg;
      copy.surfaces = { ...(copy.surfaces as Record<string, unknown>), home: surface };
    });
  };

  const setWidget = (index: number, change: (widget: Record<string, unknown>) => void) => {
    mutate((copy) => {
      const surface = ((copy.surfaces as Record<string, unknown>).home ?? {}) as Record<string, unknown>;
      const list = Array.isArray(surface.widgets)
        ? (surface.widgets as Array<Record<string, unknown>>)
        : [];
      if (!list[index]) return;
      change(list[index]);
      surface.widgets = list;
      copy.surfaces = { ...(copy.surfaces as Record<string, unknown>), home: surface };
    });
  };

  const moveWidget = (index: number, direction: -1 | 1) => {
    mutate((copy) => {
      const surface = ((copy.surfaces as Record<string, unknown>).home ?? {}) as Record<string, unknown>;
      const list = Array.isArray(surface.widgets)
        ? (surface.widgets as Array<Record<string, unknown>>)
        : [];
      const target = index + direction;
      if (target < 0 || target >= list.length) return;
      [list[index], list[target]] = [list[target], list[index]];
      surface.widgets = list;
      copy.surfaces = { ...(copy.surfaces as Record<string, unknown>), home: surface };
    });
  };

  const removeWidget = (index: number) => {
    mutate((copy) => {
      const surface = ((copy.surfaces as Record<string, unknown>).home ?? {}) as Record<string, unknown>;
      const list = Array.isArray(surface.widgets)
        ? (surface.widgets as Array<Record<string, unknown>>)
        : [];
      list.splice(index, 1);
      surface.widgets = list;
      copy.surfaces = { ...(copy.surfaces as Record<string, unknown>), home: surface };
    });
  };

  const addWidget = (type: string) => {
    mutate((copy) => {
      const surface = ((copy.surfaces as Record<string, unknown>).home ?? {}) as Record<string, unknown>;
      const list = Array.isArray(surface.widgets)
        ? (surface.widgets as Array<Record<string, unknown>>)
        : [];
      const id = `${type}-${Date.now().toString(36).slice(-4)}`;
      const base: Record<string, unknown> = {
        id,
        type,
        rect: { x: 120, y: 120, w: 420, h: 140 },
        z: 10,
        props: {},
        style: { font: 'body', color: 'text' },
      };
      if (type === 'text') base.props = { text: 'Your text' };
      if (type === 'quote') base.props = { quote: 'A quiet line.', by: 'Remotif' };
      if (type === 'greeting') base.props = { morning: 'Good morning', evening: 'Good evening' };
      if (type === 'divider') base.props = { orientation: 'horizontal', thickness: 1 };
      if (type === 'image') base.props = { source: '', fit: 'cover' };
      if (type === 'shape') base.props = { shape: 'rect' };
      if (type === 'dock') base.props = { apps: [], tileStyle: 'text', spacing: 40, showLabels: true };
      if (type === 'applist') base.props = { columns: 2, rows: 3, showLabels: true };
      if (type === 'clock') base.props = { format: '24h', face: 'digital', showSeconds: false };
      if (type === 'date') base.props = { pattern: 'EEEE d MMMM' };
      if (type === 'progress') base.props = { kind: 'day', style: 'bar', label: 'today' };
      list.push(base);
      surface.widgets = list;
      copy.surfaces = { ...(copy.surfaces as Record<string, unknown>), home: surface };
    });
  };

  const applyJson = () => {
    try {
      const parsed = JSON.parse(jsonText) as DesignDocument;
      const problem = validateDocument(parsed);
      if (problem) {
        setError(problem);
        return;
      }
      setDocument(parsed);
      setName(String((parsed.meta as Record<string, unknown> | undefined)?.name ?? name));
      setDirty(true);
      setError(null);
      setNotice('JSON applied to the editor. Preview or save when ready.');
    } catch (problem) {
      setError(`That is not valid JSON: ${messageOf(problem)}`);
    }
  };

  const save = async (): Promise<boolean> => {
    const problem = validateDocument(document);
    if (problem) {
      setError(problem);
      toast(problem, 'error');
      return false;
    }
    if (!connection) {
      toast('Connect to the bridge to save a design for this TV.', 'error');
      return false;
    }
    const id = savedId ?? newDesignId(name);
    const clean = cloneDocument(document);
    const meta = (clean.meta ?? {}) as Record<string, unknown>;
    meta.name = name;
    meta.id = id;
    clean.meta = meta;
    upsertCustomDesign(connection.baseUrl, {
      id,
      name,
      document: clean,
      updatedAt: Date.now(),
    });
    writeDraft({ id, name, document: clean });
    setSavedId(id);
    setDocument(clean);
    setDirty(false);
    setError(null);

    let onTv = false;
    if (companion) {
      try {
        await client.saveCompanionDraft(clean, companion.draft_revision);
        onTv = true;
        await refreshStatus();
      } catch (problem) {
        toast(messageOf(problem), 'error');
      }
    }
    setNotice(
      onTv
        ? 'Saved on this phone and as a draft on the TV. Apply to make it the Home screen.'
        : 'Saved on this phone. Apply to send it to the TV.',
    );
    toast(onTv ? 'Draft saved on the TV' : 'Design saved on this phone', 'success');
    return true;
  };

  const review = async () => {
    if ((dirty || !savedId) && !(await save())) return;
    setBusy(true);
    setJob(null);
    setError(null);
    try {
      const next = await client.previewDesign({
        document,
        base_revision: companion?.revision,
      });
      setPreview(next);
    } catch (problem) {
      setError(messageOf(problem));
      toast(messageOf(problem), 'error');
    } finally {
      setBusy(false);
    }
  };

  const apply = async () => {
    if (!preview) return;
    setBusy(true);
    setJob(null);
    try {
      const started = await client.applyDesign(preview.plan_id, companion?.revision);
      setJob(started);
      const done = await waitForJob(client, started.id, setJob);
      if (done.state === 'error') {
        toast(done.error ?? 'The design change needs attention.', 'error');
        return;
      }
      const revision = typeof done.result?.revision === 'number' ? done.result.revision : null;
      toast(
        revision !== null
          ? `Design applied and verified on the TV · revision ${revision}.`
          : 'Design applied and verified on the TV.',
        'success',
      );
      if (companion) {
        try {
          await client.deleteCompanionDraft();
        } catch {
          // The applied design is what matters; a stale draft is still visible in Designs.
        }
      }
      await refreshStatus();
      setPreview(null);
      setJob(null);
      onNavigate('designs');
    } catch (problem) {
      toast(messageOf(problem), 'error');
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="screen screen-editor is-wide">
      <div className="editor-layout">
        <div className="editor-stage">
          <div className="editor-titlebar">
            <div>
              <StateChip kind={!savedId ? 'draft' : dirty ? 'draft' : 'saved'}>
                {!savedId ? 'New draft · not saved' : dirty ? 'Edited · not saved' : 'Saved on this phone · not applied'}
              </StateChip>
              <h1 className="screen-title">{name || 'Untitled design'}</h1>
            </div>
          </div>
          {notice && <p className="editor-notice" role="status">{notice}</p>}
          {error && <p className="editor-error" role="alert">{error}</p>}
        </div>

        <Tabs className="editor-inspector" defaultValue="style">
          <TabsList className="editor-tabs" aria-label="Design sections">
            <TabsTrigger value="style">Style</TabsTrigger>
            <TabsTrigger value="background">Background</TabsTrigger>
            <TabsTrigger value="apps">Apps</TabsTrigger>
            <TabsTrigger value="widgets">Widgets</TabsTrigger>
            <TabsTrigger value="details">Details</TabsTrigger>
          </TabsList>
          <TabsContent value="style" className="editor-pane">
            <figure className="editor-canvas">
            <LayoutPreview document={document} />
            <figcaption>
              <span>Layout preview drawn in this browser · fonts approximate · not a TV screenshot</span>
              <span className="mono">{(compactBytes(document) / 1024).toFixed(1)} KiB of 48</span>
            </figcaption>
          </figure>
            <section className="editor-card">
            <h3>Colours</h3>
            <div className="editor-color-grid">
              {Object.entries(colors).map(([token, value]) => (
                <label key={token} className="editor-color">
                  <span>{COLOR_LABELS[token] ?? token.replace(/^./, (c) => c.toUpperCase())}</span>
                  <span className="editor-color-input">
                    <input
                      type="color"
                      value={typeof value === 'string' && /^#[0-9a-f]{6}/i.test(value) ? value.slice(0, 7) : '#17130F'}
                      onChange={(event) => setColor(token, `${event.target.value.toUpperCase()}${typeof value === 'string' && value.length === 9 ? value.slice(7) : 'FF'}`)}
                      aria-label={`${token} color`}
                    />
                    <Input
                      className="is-mono"
                      value={String(value)}
                      onChange={(event) => setColor(token, event.target.value)}
                      spellCheck={false}
                      aria-label={`${token} value`}
                    />
                  </span>
                </label>
              ))}
            </div>
          </section>

          <section className="editor-card">
            <h3>Type</h3>
            {Object.entries(fonts).map(([token, raw]) => {
              const font = (raw ?? {}) as Record<string, unknown>;
              return (
                <div className="editor-font" key={token}>
                  <strong>{token}</strong>
                  <Select
                    value={String(font.family ?? 'Outfit')}
                    onValueChange={(value) => setFont(token, 'family', value)}
                  >
                    <SelectTrigger className="col-span-2" size="sm" aria-label={`${token} font family`}>
                      <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                      {FAMILIES.map((family) => (
                        <SelectItem key={family} value={family}>{family}</SelectItem>
                      ))}
                    </SelectContent>
                  </Select>
                  <Field className="editor-mini">
                    <FieldLabel htmlFor={`font-${token}-weight`}>Weight</FieldLabel>
                    <Input
                      id={`font-${token}-weight`}
                      className="is-mono"
                      type="number"
                      min={100}
                      max={1000}
                      step={50}
                      value={Number(font.weight ?? 400)}
                      onChange={(event) => setFont(token, 'weight', Number(event.target.value))}
                    />
                  </Field>
                  <Field className="editor-mini">
                    <FieldLabel htmlFor={`font-${token}-size`}>Size</FieldLabel>
                    <Input
                      id={`font-${token}-size`}
                      className="is-mono"
                      type="number"
                      min={8}
                      max={400}
                      value={Number(font.size ?? 32)}
                      onChange={(event) => setFont(token, 'size', Number(event.target.value))}
                    />
                  </Field>
                </div>
              );
            })}
          </section>

          </TabsContent>
          <TabsContent value="background" className="editor-pane">
            <section className="editor-card">
            <h3>Background</h3>
            <p className="settings-note">
              {sources.length
                ? 'Pick which of this design’s backgrounds fills the screen. The palette behind it stays as the fallback.'
                : 'This design has no picture sources; its palette fills the background.'}
            </p>
            <div className="editor-grid-2">
              {sources.length > 0 && (
                <Field>
                  <FieldLabel htmlFor="editor-bg-source">Background source</FieldLabel>
                  <Select
                    value={String(background.source ?? sources[0].id)}
                    onValueChange={(value) => setBackground('source', value)}
                  >
                    <SelectTrigger id="editor-bg-source" aria-label="Background source">
                      <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                      {sources.map((source) => (
                        <SelectItem key={source.id} value={source.id}>
                          {source.label} · {backgroundKind(source.type)}
                        </SelectItem>
                      ))}
                    </SelectContent>
                  </Select>
                </Field>
              )}
              {(activeSource?.type === 'nasa' || activeSource?.type === 'wikimedia'
                || activeSource?.type === 'urls' || activeSource?.type === 'feed'
                || activeSource?.type === 'image') && (
                <Field>
                  <FieldLabel htmlFor="editor-bg-fit">Picture fit</FieldLabel>
                  <Select
                    value={String(background.fit ?? 'cover')}
                    onValueChange={(value) => setBackground('fit', value)}
                  >
                    <SelectTrigger id="editor-bg-fit" aria-label="Picture fit">
                      <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                      <SelectItem value="cover">Fill the screen</SelectItem>
                      <SelectItem value="contain">Show the whole picture</SelectItem>
                      <SelectItem value="tile">Tile</SelectItem>
                    </SelectContent>
                  </Select>
                </Field>
              )}
              <Field className="editor-span-2">
                <FieldLabel htmlFor="editor-bg-scrim">Readability overlay</FieldLabel>
                <div className="editor-range">
                  <input
                    id="editor-bg-scrim"
                    type="range"
                    min={0}
                    max={100}
                    step={5}
                    value={Math.round(Number(background.scrim ?? 0) * 100)}
                    onChange={(event) => setBackground('scrim', Number(event.target.value) / 100)}
                  />
                  <output htmlFor="editor-bg-scrim">{Math.round(Number(background.scrim ?? 0) * 100)}%</output>
                </div>
                <p className="settings-note">
                  Darkens the picture behind text so the clock and widgets stay readable.
                </p>
              </Field>
              <Field>
                <FieldLabel htmlFor="editor-bg-scrim-color">Overlay colour</FieldLabel>
                <span className="editor-color-input">
                  <input
                    id="editor-bg-scrim-color"
                    type="color"
                    value={String(background.scrimColor ?? '#00000066').slice(0, 7)}
                    onChange={(event) => setBackground('scrimColor', event.target.value.toUpperCase())}
                    aria-label="Overlay colour"
                  />
                  <span className="settings-note">Usually black</span>
                </span>
              </Field>
            </div>
          </section>

          </TabsContent>
          <TabsContent value="apps" className="editor-pane">
            <section className="editor-card">
            <h3>Dock and app list</h3>
            {widgets.map((widget, index) => {
              if (widget.type !== 'dock' && widget.type !== 'applist') return null;
              const props = (widget.props ?? {}) as Record<string, unknown>;
              return (
                <div className="editor-apps" key={String(widget.id ?? index)}>
                  <div className="editor-widget-title">
                    <strong>{String(widget.type)} · {String(widget.id)}</strong>
                  </div>
                  {(() => {
                    const key = widget.type === 'dock' ? 'apps' : 'exclude';
                    const selected = Array.isArray(props[key]) ? (props[key] as string[]) : [];
                    const query = appSearch.trim().toLowerCase();
                    const visible = (installedApps ?? []).filter((pkg) => {
                      if (!query) return true;
                      return (
                        pkg.toLowerCase().includes(query) ||
                        prettyPackage(pkg).toLowerCase().includes(query)
                      );
                    });
                    const toggle = (pkg: string) =>
                      setWidget(index, (w) => {
                        const p = (w.props ?? {}) as Record<string, unknown>;
                        const current = Array.isArray(p[key]) ? (p[key] as string[]) : [];
                        p[key] = current.includes(pkg)
                          ? current.filter((value) => value !== pkg)
                          : [...current, pkg];
                        w.props = p;
                      });
                    return (
                      <div className="field app-picker">
                        <div className="app-picker-head">
                          <span>
                            {widget.type === 'dock' ? 'Apps in this dock' : 'Apps hidden from the list'}
                          </span>
                          <span className="app-picker-count">{selected.length} selected</span>
                        </div>
                        <Input
                          placeholder="Search installed apps"
                          value={appSearch}
                          onChange={(event) => setAppSearch(event.target.value)}
                          aria-label="Search installed apps"
                        />
                        <div className="app-picker-list">
                          {readingApps && !installedApps && (
                            <p className="settings-note">Reading apps from the TV…</p>
                          )}
                          {installedApps && installedApps.length === 0 && (
                            <p className="settings-note">No launchable apps were reported.</p>
                          )}
                          {visible.map((pkg) => {
                            const label = prettyPackage(pkg);
                            const active = selected.includes(pkg);
                            return (
                              <div
                                key={pkg}
                                role="checkbox"
                                aria-checked={active}
                                tabIndex={0}
                                className={`app-pick${active ? ' is-on' : ''}`}
                                onClick={() => toggle(pkg)}
                                onKeyDown={(event) => {
                                  if (event.key === ' ' || event.key === 'Enter') {
                                    event.preventDefault();
                                    toggle(pkg);
                                  }
                                }}
                              >
                                <span className="app-monogram" aria-hidden="true">
                                  {label.slice(0, 2).toUpperCase()}
                                </span>
                                <span className="app-pick-text">
                                  <strong>{label}</strong>
                                  <em>{pkg}</em>
                                </span>
                                <Checkbox
                                  checked={active}
                                  tabIndex={-1}
                                  aria-hidden="true"
                                  className="pointer-events-none"
                                />
                              </div>
                            );
                          })}
                        </div>
                        <div className="app-picker-actions">
                          <Button
                            type="button"
                            variant="link"
                            size="none"
                            onClick={() =>
                              setWidget(index, (w) => {
                                const p = (w.props ?? {}) as Record<string, unknown>;
                                p[key] = [];
                                w.props = p;
                              })
                            }
                          >
                            {widget.type === 'dock' ? 'Use this TV’s dock' : 'Show all apps'}
                          </Button>
                          <Button
                            type="button"
                            variant="link"
                            size="none"
                            onClick={() => void loadApps()}
                            disabled={readingApps}
                          >
                            {readingApps ? 'Reading…' : 'Refresh list'}
                          </Button>
                        </div>
                      </div>
                    );
                  })()}
                  <div className="editor-inline">
                    <span>Show labels</span>
                    <Switch
                      checked={props.showLabels !== false}
                      onCheckedChange={(value) => setWidget(index, (w) => {
                        const p = (w.props ?? {}) as Record<string, unknown>;
                        p.showLabels = value;
                        w.props = p;
                      })}
                      aria-label="Show labels"
                    />
                  </div>
                  <div className="editor-grid-2">
                    <Field>
                      <FieldLabel htmlFor={`widget-${index}-columns`}>Columns (0 = auto)</FieldLabel>
                      <Input
                        id={`widget-${index}-columns`}
                        className="is-mono"
                        type="number"
                        min={0}
                        max={8}
                        value={Number(props.columns ?? 0)}
                        onChange={(event) => setWidget(index, (w) => {
                          const p = (w.props ?? {}) as Record<string, unknown>;
                          p.columns = Number(event.target.value);
                          w.props = p;
                        })}
                      />
                    </Field>
                    {widget.type === 'applist' && (
                      <Field>
                        <FieldLabel htmlFor={`widget-${index}-rows`}>Rows</FieldLabel>
                        <Input
                          id={`widget-${index}-rows`}
                          className="is-mono"
                          type="number"
                          min={0}
                          max={8}
                          value={Number(props.rows ?? 0)}
                          onChange={(event) => setWidget(index, (w) => {
                            const p = (w.props ?? {}) as Record<string, unknown>;
                            p.rows = Number(event.target.value);
                            w.props = p;
                          })}
                        />
                      </Field>
                    )}
                  </div>
                </div>
              );
            })}
          </section>

          </TabsContent>
          <TabsContent value="widgets" className="editor-pane">
            <section className="editor-card">
            <h3>Widgets</h3>
            <p className="settings-note">
              Draw order, visibility and add/remove are local. Advanced props, shaders, motion
              and data sources remain desktop-only; the TV validates the document on Apply.
            </p>
            <div className="editor-widgets">
              {widgets.map((widget, index) => (
                <div className="editor-widget" key={`${String(widget.id ?? index)}-${index}`}>
                  <div>
                    <strong>{String(widget.type ?? 'widget')}</strong>
                    <em>{String(widget.id ?? '')}{widget.visible === false ? ' · hidden' : ''}</em>
                  </div>
                  <div className="editor-widget-actions">
                    <button
                      type="button"
                      className="editor-icon-action"
                      aria-label="Move widget up"
                      title="Move up"
                      onClick={() => moveWidget(index, -1)}
                      disabled={index === 0}
                    >
                      <span className="is-up"><Icon name="chevron" size={16} /></span>
                    </button>
                    <button
                      type="button"
                      className="editor-icon-action"
                      aria-label="Move widget down"
                      title="Move down"
                      onClick={() => moveWidget(index, 1)}
                      disabled={index === widgets.length - 1}
                    >
                      <span className="is-down"><Icon name="chevron" size={16} /></span>
                    </button>
                    <button
                      type="button"
                      className="editor-icon-action"
                      aria-label={widget.visible === false ? 'Show widget' : 'Hide widget'}
                      title={widget.visible === false ? 'Show' : 'Hide'}
                      onClick={() => setWidget(index, (w) => { w.visible = w.visible === false ? true : false; })}
                    >
                      <Icon name="eye" size={16} />
                    </button>
                    <button
                      type="button"
                      className="editor-icon-action is-danger"
                      aria-label="Remove widget"
                      title="Remove"
                      onClick={() => removeWidget(index)}
                    >
                      <Icon name="x" size={16} />
                    </button>
                  </div>
                </div>
              ))}
            </div>
            <div className="editor-add">
              <Select
                value="text"
                onValueChange={(value) => addWidget(value)}
              >
                <SelectTrigger size="sm" className="w-auto min-w-[112px]" aria-label="Add widget" data-testid="add-widget">
                  <SelectValue placeholder="Widget type" />
                </SelectTrigger>
                <SelectContent>
                  {WIDGET_TYPES.map((type) => (
                    <SelectItem key={type} value={type}>{type}</SelectItem>
                  ))}
                </SelectContent>
              </Select>
              <span>Add widget</span>
            </div>
          </section>
</TabsContent>
          <TabsContent value="details" className="editor-pane">
            <section className="editor-card">
            <h3>Identity</h3>
            <Field>
              <FieldLabel htmlFor="editor-name">Name</FieldLabel>
              <Input
                id="editor-name"
                value={name}
                maxLength={60}
                onChange={(event) => {
                  setName(event.target.value);
                  setMeta('name', event.target.value);
                  setDirty(true);
                }}
              />
            </Field>
            <Field>
              <FieldLabel htmlFor="editor-description">Description</FieldLabel>
              <Textarea
                id="editor-description"
                rows={2}
                value={String((document.meta as Record<string, unknown> | undefined)?.description ?? '')}
                onChange={(event) => setMeta('description', event.target.value)}
              />
            </Field>
          </section>

          <details className="editor-advanced">
              <summary>Advanced: edit the document JSON</summary>
              <div className="editor-json">
                <Textarea
                  className="editor-json-input is-mono"
                  aria-label="Design JSON"
                  value={jsonText}
                  onChange={(event) => setJsonText(event.target.value)}
                  spellCheck={false}
                />
                <div className="editor-actions">
                  <Button type="button" variant="secondary" size="sm" onClick={() => { setJsonText(JSON.stringify(document, null, 2)); setError(null); }}>
                    Revert
                  </Button>
                  <Button type="button" variant="primary" size="sm" onClick={applyJson}>
                    Apply JSON
                  </Button>
                </div>
              </div>
            </details>

</TabsContent>
        </Tabs>
      </div>

      <div className="editor-bar">
        <div className="editor-bar-actions">
          <Button type="button" variant="secondary" onClick={() => void save()} disabled={busy || (Boolean(savedId) && !dirty)}>
            <Icon name="check" size={16} />
            {savedId && !dirty ? 'Saved' : 'Save'}
          </Button>
          <Button type="button" variant="primary" onClick={() => void review()} disabled={busy}>
            {busy ? <Spinner size={16} /> : <Icon name="eye" size={16} />}
            Preview for TV
          </Button>
        </div>
      </div>

      <Sheet
        open={Boolean(preview)}
        onClose={() => {
          if (!busy) {
            setPreview(null);
            setJob(null);
          }
        }}
        title={name}
        subtitle="Checked for this TV · nothing has changed yet"
        footer={
          <>
            <Button type="button" variant="secondary" onClick={() => setPreview(null)} disabled={busy}>
              Not now
            </Button>
            <Button type="button" variant="primary" onClick={() => void apply()} disabled={busy}>
              {busy ? <Spinner size={17} /> : <Icon name="check" size={17} />}
              Apply to TV
            </Button>
          </>
        }
      >
        <figure className="sheet-figure">
          <LayoutPreview document={document} />
          <figcaption>Miniature drawn on this device · the TV renders the real design</figcaption>
        </figure>
        <p className="sheet-copy">
          {companion ? 'The TV' : 'The bridge'} checked this document for your TV. Applying replaces
          {preview?.active_before?.name ? ` “${preview.active_before.name}”` : ' the current Home'} and
          saves the exact previous design and screensaver for Undo.
        </p>
        <dl className="design-facts">
          <div><dt>Document</dt><dd>{Math.round((preview?.summary.json_bytes ?? compactBytes(document)) / 102.4) / 10} KiB</dd></div>
          <div><dt>Widgets</dt><dd>{widgets.length}</dd></div>
          <div><dt>Fonts</dt><dd>{(preview?.summary.fonts ?? visual.fonts).slice(0, 3).join(', ')}</dd></div>
        </dl>
        {job && <p className="settings-note">{job.error ?? job.message}</p>}
      </Sheet>
    </div>
  );
}

function backgroundKind(type: string): string {
  switch (type) {
    case 'gradient':
      return 'gradient';
    case 'sky':
      return 'time-of-day sky';
    case 'solid':
      return 'solid colour';
    case 'image':
      return 'picture';
    case 'nasa':
      return 'NASA picture';
    case 'wikimedia':
      return 'Wikimedia picture';
    case 'urls':
      return 'picture list';
    case 'feed':
      return 'picture feed';
    default:
      return 'picture';
  }
}
