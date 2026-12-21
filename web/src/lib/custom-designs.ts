// Local custom launcher designs. Documents stay in this browser until applied; the bridge
// validates them again at preview/apply time and keeps the exact TV backup.

export type DesignDocument = Record<string, unknown>;

export interface CustomDesign {
  id: string;
  name: string;
  document: DesignDocument;
  updatedAt: number;
}

const PREFIX = 'remotif.designs.custom.v1:';
const MAX_DESIGNS = 20;

function key(baseUrl: string): string {
  return `${PREFIX}${baseUrl.replace(/\/+$/, '')}`;
}

function safeId(id: string): boolean {
  return /^[a-z0-9][a-z0-9-]{2,60}$/.test(id);
}

export function loadCustomDesigns(baseUrl: string): CustomDesign[] {
  try {
    const raw = localStorage.getItem(key(baseUrl));
    if (!raw) return [];
    const parsed = JSON.parse(raw) as CustomDesign[];
    if (!Array.isArray(parsed)) return [];
    return parsed
      .filter(
        (item) =>
          item &&
          typeof item.id === 'string' &&
          safeId(item.id) &&
          typeof item.name === 'string' &&
          item.document &&
          typeof item.document === 'object' &&
          Number.isFinite(item.updatedAt),
      )
      .slice(0, MAX_DESIGNS);
  } catch {
    return [];
  }
}

export function saveCustomDesigns(baseUrl: string, designs: CustomDesign[]): void {
  localStorage.setItem(
    key(baseUrl),
    JSON.stringify(designs.filter((item) => safeId(item.id)).slice(0, MAX_DESIGNS)),
  );
}

export function upsertCustomDesign(
  baseUrl: string,
  design: CustomDesign,
): CustomDesign[] {
  const designs = loadCustomDesigns(baseUrl).filter((item) => item.id !== design.id);
  designs.unshift(design);
  const next = designs.slice(0, MAX_DESIGNS);
  saveCustomDesigns(baseUrl, next);
  return next;
}

export function removeCustomDesign(baseUrl: string, id: string): CustomDesign[] {
  const next = loadCustomDesigns(baseUrl).filter((item) => item.id !== id);
  saveCustomDesigns(baseUrl, next);
  return next;
}

export function newDesignId(name: string): string {
  const slug = name
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '')
    .slice(0, 28) || 'custom';
  return `${slug}-${Date.now().toString(36).slice(-5)}`;
}

export function cloneDocument<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

/** A plain, valid starting document for the local editor. */
export function blankDocument(): DesignDocument {
  return {
    schemaVersion: 1,
    meta: {
      id: 'custom',
      name: 'Untitled design',
      designer: 'You',
      version: 1,
      description: 'A local design made with the Remotif phone editor.',
    },
    theme: {
      fonts: {
        display: { family: 'Outfit', weight: 600, size: 210, lineHeight: 1, tracking: -0.03 },
        body: { family: 'Outfit', weight: 400, size: 40, lineHeight: 1.3 },
        label: { family: 'JetBrains Mono', weight: 500, size: 18, tracking: 0.18, case: 'upper' },
      },
      colors: {
        bg: '#17130FFF',
        panel: '#241D17D9',
        text: '#F7F1E6FF',
        muted: '#C7B9A6B8',
        accent: '#E8A31AFF',
        line: '#F7F1E626',
      },
      motion: {
        entrance: { type: 'rise', durationMs: 700, staggerMs: 60, delayMs: 0 },
        focus: { type: 'lift', scale: 1.06, durationMs: 220 },
        ambient: { type: 'none' },
      },
    },
    surfaces: {
      home: {
        background: { source: 'solid', fit: 'cover', scrim: 0.2 },
        widgets: [
          {
            id: 'clock',
            type: 'clock',
            rect: { x: 120, y: 130, w: 900, h: 260 },
            z: 10,
            props: { format: '24h', face: 'digital', showSeconds: false },
            style: { font: 'display', color: 'text' },
          },
          {
            id: 'date',
            type: 'date',
            rect: { x: 124, y: 404, w: 700, h: 48 },
            z: 10,
            props: { pattern: 'EEEE d MMMM' },
            style: { font: 'label', color: 'muted' },
          },
          {
            id: 'dock',
            type: 'dock',
            rect: { x: 120, y: 900, w: 1200, h: 110 },
            z: 20,
            props: { apps: [], tileStyle: 'text', spacing: 40, showLabels: true },
            style: { font: 'body', color: 'text', background: 'panel', radius: 22, padding: 16 },
            focusable: true,
          },
        ],
      },
    },
  };
}

/**
 * Design fonts are not bundled in the phone web app. Map them to a loaded
 * family for gallery/editor previews so an unknown design face never falls
 * back to a browser serif.
 */
export function previewFontStack(family?: string): string {
  if (family === 'JetBrains Mono' || family === 'IBM Plex Mono') {
    return "'JetBrains Mono', ui-monospace, monospace";
  }
  return "'Outfit', ui-sans-serif, system-ui, sans-serif";
}

/** A compact palette used for local gallery cards and the live editor preview. */
export function designPreview(document: DesignDocument): {
  background: string;
  text: string;
  muted: string;
  accent: string;
  fonts: string[];
  widgets: string[];
  name: string;
} {
  const theme = (document.theme ?? {}) as Record<string, unknown>;
  const colors = (theme.colors ?? {}) as Record<string, unknown>;
  const fonts = (theme.fonts ?? {}) as Record<string, unknown>;
  const surfaces = (document.surfaces ?? {}) as Record<string, unknown>;
  const home = (surfaces.home ?? {}) as Record<string, unknown>;
  const background = (home.background ?? {}) as Record<string, unknown>;
  const widgets = Array.isArray(home.widgets) ? (home.widgets as Array<Record<string, unknown>>) : [];
  const fontFamilies = Object.values(fonts)
    .map((font) => (font as Record<string, unknown>)?.family)
    .filter((family): family is string => typeof family === 'string');
  const color = (key: string, fallback: string) =>
    typeof colors[key] === 'string' ? (colors[key] as string) : fallback;
  const backgroundSource = (() => {
    if (typeof background.color === 'string') return background.color as string;
    if (typeof background.source === 'string' && (background.source as string).startsWith('#')) {
      return background.source as string;
    }
    return color('bg', '#17130F');
  })();
  return {
    background: backgroundSource,
    text: color('text', '#F7F1E6'),
    muted: color('muted', '#C7B9A6'),
    accent: color('accent', '#E8A31A'),
    fonts: [...new Set(fontFamilies)].slice(0, 4),
    widgets: [...new Set(widgets.map((widget) => String(widget.type ?? '')))].filter(Boolean),
    name:
      typeof (document.meta as Record<string, unknown> | undefined)?.name === 'string'
        ? String((document.meta as Record<string, unknown>).name)
        : 'Custom design',
  };
}

export function compactBytes(document: DesignDocument): number {
  return new TextEncoder().encode(JSON.stringify(document)).length;
}

export function validateDocument(document: DesignDocument): string | null {
  if (!document || typeof document !== 'object' || Array.isArray(document)) {
    return 'The document must be a JSON object.';
  }
  if (document.schemaVersion !== 1) return 'schemaVersion must be 1.';
  const surfaces = document.surfaces as Record<string, unknown> | undefined;
  if (!surfaces || typeof surfaces.home !== 'object') {
    return 'The document needs a surfaces.home object.';
  }
  return null;
}

/**
 * A short, human list of what changed between the active document and a proposed one, so the
 * person can see an edit stayed an edit (or a create is genuinely new). Never a full diff engine:
 * it names the fields that moved and stops.
 */
export function diffDocuments(
  before: DesignDocument | null,
  after: DesignDocument,
): { notes: string[]; identical: boolean } {
  if (!before || typeof before !== 'object') {
    return { notes: ['A complete new document, not derived from the active design.'], identical: false };
  }
  if (JSON.stringify(before) === JSON.stringify(after)) {
    return { notes: [], identical: true };
  }
  const notes: string[] = [];
  const object = (value: unknown): Record<string, unknown> =>
    value && typeof value === 'object' && !Array.isArray(value) ? (value as Record<string, unknown>) : {};

  const beforeTheme = object(before.theme);
  const afterTheme = object(after.theme);

  const beforeColors = object(beforeTheme.colors);
  const afterColors = object(afterTheme.colors);
  for (const key of Object.keys({ ...beforeColors, ...afterColors }).slice(0, 40)) {
    if (beforeColors[key] !== afterColors[key]) {
      notes.push(
        `colour ${key}: ${String(beforeColors[key] ?? 'None')} → ${String(afterColors[key] ?? 'None')}`,
      );
    }
  }

  const families = (theme: Record<string, unknown>): string[] =>
    [...new Set(Object.values(object(theme.fonts)).map((font) => object(font).family))]
      .filter((family): family is string => typeof family === 'string')
      .sort();
  const beforeFonts = families(beforeTheme);
  const afterFonts = families(afterTheme);
  if (beforeFonts.join('|') !== afterFonts.join('|')) {
    notes.push(`fonts: ${beforeFonts.join(', ') || 'None'} → ${afterFonts.join(', ') || 'None'}`);
  }

  const widgets = (doc: DesignDocument): Map<string, Record<string, unknown>> => {
    const home = object(object(doc.surfaces).home);
    const list = Array.isArray(home.widgets) ? (home.widgets as unknown[]) : [];
    const map = new Map<string, Record<string, unknown>>();
    list.forEach((widget, index) => {
      const item = object(widget);
      const id = typeof item.id === 'string' ? item.id : `${String(item.type ?? 'widget')}#${index}`;
      map.set(id, item);
    });
    return map;
  };
  const beforeWidgets = widgets(before);
  const afterWidgets = widgets(after);
  const added = [...afterWidgets.keys()].filter((id) => !beforeWidgets.has(id));
  const removed = [...beforeWidgets.keys()].filter((id) => !afterWidgets.has(id));
  const updated: string[] = [];
  for (const [id, widget] of afterWidgets) {
    const previous = beforeWidgets.get(id);
    if (previous && JSON.stringify(previous) !== JSON.stringify(widget)) {
      const parts: string[] = [];
      for (const part of ['rect', 'style', 'props', 'type', 'z', 'visible', 'motion']) {
        if (JSON.stringify(previous[part]) !== JSON.stringify(widget[part])) parts.push(part);
      }
      updated.push(`${id} (${parts.join(', ') || 'changed'})`);
    }
  }
  if (added.length) notes.push(`added widgets: ${added.join(', ')}`);
  if (removed.length) notes.push(`removed widgets: ${removed.join(', ')}`);
  if (updated.length) notes.push(`changed widgets: ${updated.slice(0, 6).join('; ')}`);

  const motion = (theme: Record<string, unknown>): string => {
    const value = object(theme.motion);
    return [object(value.entrance).type, object(value.focus).type, object(value.ambient).type]
      .map((part) => String(part ?? ''))
      .join('|');
  };
  if (motion(beforeTheme) !== motion(afterTheme)) {
    notes.push(`motion: ${motion(beforeTheme).replace(/\|/g, ' · ') || 'None'} → ${motion(afterTheme).replace(/\|/g, ' · ')}`);
  }

  const beforeBackground = JSON.stringify(object(object(before.surfaces).home).background);
  const afterBackground = JSON.stringify(object(object(after.surfaces).home).background);
  if (beforeBackground !== afterBackground) notes.push('background changed');
  if (JSON.stringify(before.shader) !== JSON.stringify(after.shader)) {
    notes.push(after.shader ? 'shader background changed' : 'shader background removed');
  }
  if (JSON.stringify(before.meta) !== JSON.stringify(after.meta)) notes.push('meta changed');
  if (JSON.stringify(before.sources) !== JSON.stringify(after.sources)) notes.push('sources changed');
  if (JSON.stringify(before.surfaces) !== JSON.stringify(after.surfaces) && notes.length === 0) {
    notes.push('surfaces changed');
  }

  return { notes: notes.slice(0, 10), identical: false };
}
