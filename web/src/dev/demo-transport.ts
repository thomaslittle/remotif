// DEV ONLY. An in-browser stand-in for the bridge / TV companion so every screen can be
// reviewed and captured without a TV. It is loaded only when `import.meta.env.DEV` is true and
// the page is opened with `?demo=<scenario>` (see main.tsx); production builds never include it.
//
// Every status it returns has `server.demo = true`, so the app labels the session "Demo" and the
// captures read "demo data". It never contacts a TV, a bridge or a model provider.
//
// Scenarios:
//   bridge      desktop bridge with a selected TV and every bridge capability (default)
//   companion   paired directly with the TV companion (TV direct)
//   notv        bridge connected, no TV selected
//   connect     start at the Connect screen; any address + token/code "connects" to bridge/companion
//   error       bridge connected, but design and library reads fail

import frameUrl from './demo-frame.webp?url';
import type { Transport } from '../lib/transport';
import { TransportError } from '../lib/transport';
import type {
  CleanupApp,
  Connection,
  DesignCatalogItem,
  DesignMeta,
  Job,
  MotifThread,
  RemoteKey,
  ServerEvent,
  Status,
} from '../lib/types';
import { blankDocument, cloneDocument } from '../lib/custom-designs';

type Scenario = 'bridge' | 'companion' | 'notv' | 'connect' | 'error';

const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

const CATALOG: Array<{ id: string; name: string; inspiration: string; description: string; c: [string, string, string, string]; fonts: string[]; widgets: string[] }> = [
  { id: 'broadsheet', name: 'Broadsheet', inspiration: 'Mid-century front page', description: 'Cream paper, bold headlines and an editorial layout.', c: ['#EFE6D2', '#1D1A16', '#6B6255', '#B8321C'], fonts: ['Instrument Serif', 'IBM Plex Mono'], widgets: ['text', 'image', 'dock'] },
  { id: 'departures', name: 'Departures', inspiration: 'Station signage', description: 'A crisp departure board with orderly rows.', c: ['#161616', '#F4F1EA', '#9A968E', '#FCCC0A'], fonts: ['Space Grotesk', 'JetBrains Mono'], widgets: ['clock', 'applist'] },
  { id: 'bauhaus', name: 'Bauhaus', inspiration: 'Primary geometry', description: 'Playful geometry and bold modern type.', c: ['#1E1C1A', '#F2EEE6', '#A59F94', '#E25A2C'], fonts: ['League Spartan'], widgets: ['clock', 'shape', 'dock'] },
  { id: 'ma', name: 'Ma', inspiration: 'Quiet night', description: 'Quiet typography, open space and a restrained palette.', c: ['#101A33', '#E8ECF4', '#8D97AD', '#C9D4F0'], fonts: ['Cormorant Garamond'], widgets: ['clock', 'quote', 'dock'] },
  { id: 'terminal', name: 'Terminal', inspiration: 'Console', description: 'A dark console look with precise monospaced type.', c: ['#0B0F0C', '#B5F5C4', '#5E8A68', '#6CF08A'], fonts: ['JetBrains Mono'], widgets: ['clock', 'text', 'applist'] },
  { id: 'sunroom', name: 'Sunroom', inspiration: 'Warm daylight', description: 'Soft colours and an airy arrangement.', c: ['#F3EEE4', '#2A251E', '#7D7466', '#C9772E'], fonts: ['Fraunces', 'Outfit'], widgets: ['clock', 'weather', 'dock'] },
  { id: 'marquee', name: 'Marquee', inspiration: 'Cinema lobby', description: 'Lit letters and a red-carpet dock.', c: ['#1A0E0E', '#FFF3DD', '#C7A98A', '#F2B33D'], fonts: ['Bebas Neue', 'Outfit'], widgets: ['text', 'clock', 'dock'] },
  { id: 'neon-glass', name: 'Neon Glass', inspiration: 'Native shader backdrop', description: 'Smoked glass over a soft shader aurora.', c: ['#0A1418', '#EAFBFC', '#8FB5BA', '#35E8F3'], fonts: ['Outfit'], widgets: ['clock', 'weather', 'applist', 'dock'] },
];

function catalogItem(entry: (typeof CATALOG)[number]): DesignCatalogItem {
  return {
    id: entry.id,
    meta: { id: entry.id, name: entry.name, designer: 'Remotif', inspiration: entry.inspiration, description: entry.description, version: 1 },
    visual: { background: entry.c[0], text: entry.c[1], muted: entry.c[2], accent: entry.c[3], fonts: entry.fonts, widgets: entry.widgets, screensaver: true },
  };
}

function catalogDocument(id: string): Record<string, unknown> {
  const entry = CATALOG.find((item) => item.id === id) ?? CATALOG[0];
  const doc = blankDocument();
  const meta = doc.meta as Record<string, unknown>;
  meta.id = entry.id;
  meta.name = entry.name;
  meta.designer = 'Remotif';
  meta.description = entry.description;
  const theme = doc.theme as Record<string, unknown>;
  const colors = theme.colors as Record<string, string>;
  colors.bg = `${entry.c[0]}FF`;
  colors.text = `${entry.c[1]}FF`;
  colors.muted = `${entry.c[2]}B8`;
  colors.accent = `${entry.c[3]}FF`;
  const fonts = theme.fonts as Record<string, Record<string, unknown>>;
  fonts.display.family = entry.fonts[0];
  if (entry.fonts[1]) fonts.label.family = entry.fonts[1];
  return doc;
}

const APPS = [
  'com.google.android.youtube.tv',
  'com.netflix.ninja',
  'com.spotify.tv.android',
  'com.plexapp.android',
  'com.disney.disneyplus',
  'tv.twitch.android.app',
  'com.teamsmart.videomanager.tv',
  'com.apple.atve.androidtv.appletv',
  'org.videolan.vlc',
  'com.sony.dtv.bravianotifications',
];

const CLEANUP_APPS: CleanupApp[] = [
  { package: 'com.sony.dtv.promos', name: 'Sony promotional recommendations', risk: 'low', category: 'manufacturer_content', state: 'Default', enabled: 0, eligible: true, blocked: null },
  { package: 'com.sony.dtv.store', name: 'Optional Sony recommendations and store', risk: 'low', category: 'manufacturer_content', state: 'Enabled', enabled: 1, eligible: true, blocked: null },
  { package: 'com.google.android.tvrecommendations', name: 'Google TV recommendations', risk: 'medium', category: 'background', state: 'Enabled', enabled: 1, eligible: true, blocked: null },
  { package: 'com.sony.dtv.analytics', name: 'Usage reporting', risk: 'low', category: 'telemetry', state: 'Enabled', enabled: 1, eligible: true, blocked: null },
  { package: 'com.amazon.amazonvideo.livingroom', name: 'Prime Video (preloaded)', risk: 'medium', category: 'preloaded', state: 'Enabled', enabled: 1, eligible: true, blocked: null },
  { package: 'com.google.android.tvlauncher', name: 'Google TV Home', risk: 'protected', category: 'Protected', state: 'Enabled', enabled: 1, eligible: false, blocked: 'Keeps the TV usable if Remotif Home is removed.' },
];

export class DemoTransport implements Transport {
  private scenario: Scenario;
  private connected: boolean;
  private mode: 'bridge' | 'companion';
  private revision = 12;
  private active: DesignMeta | null = { id: 'broadsheet', name: 'Broadsheet' };
  private previous: DesignMeta[] = [{ id: 'sunroom', name: 'Sunroom' }];
  private jobs = new Map<string, Job>();
  private listeners = new Set<(event: ServerEvent) => void>();
  private undo: Status['undo'] = null;
  private draft: Record<string, unknown> | null = null;
  private draftRevision = 0;
  private thread: MotifThread = {
    id: 'demo-thread',
    title: 'A calmer evening Home',
    created_at_ms: Date.now() - 3600_000,
    updated_at_ms: Date.now() - 600_000,
    settled: false,
    model: { key: 'demo/local', name: 'Local model (demo)', provider: 'ollama' },
    messages: [
      { role: 'user', text: 'What would make the living room Home feel calmer at night?', at_ms: Date.now() - 900_000 },
      {
        role: 'assistant',
        text: 'Demo reply, no model was contacted. A darker background, one large clock, fewer apps in the dock and no ambient motion after 22:00 would all reduce visual noise. Open Designs to preview any of these before they reach the TV.',
        at_ms: Date.now() - 880_000,
        model: 'Local model (demo)',
      },
    ],
  };

  constructor(scenario: Scenario) {
    this.scenario = scenario;
    this.connected = scenario !== 'connect';
    this.mode = scenario === 'companion' ? 'companion' : 'bridge';
  }

  private status_(): Status {
    const companion = this.mode === 'companion';
    const tv = this.scenario === 'notv' ? null : { id: 'demo-tv', name: 'Living Room · BRAVIA', state: 'device', connected: true, transport: companion ? 'lan' : 'adb' };
    return {
      api_version: 1,
      app: { name: 'remotifd', version: '0.0.0-demo' },
      server: { version: '0.0.0-demo', demo: true, lan: true, started_at: Date.now() - 60_000, uptime_s: 60 },
      tv,
      tv_error: tv ? null : 'No TV is selected in Remotif on the computer. (demo)',
      capabilities: {
        preview: !companion,
        remote: true,
        cleanup: !companion,
        backups: !companion,
        power: !companion,
        mirroring: false,
        preview_stream: false,
        preview_h264: false,
        designs: true,
        home: !companion,
        routines: !companion,
        motif: !companion,
        apps_install: false,
      },
      pending_plan: null,
      undo: this.undo,
      busy: false,
      last_scan_ms: Date.now() - 30_000,
      companion: companion
        ? {
            revision: this.revision,
            source: 'phone',
            path: 'app',
            undo_available: this.previous.length > 0,
            draft_revision: this.draftRevision,
            write_settings: false,
            accessibility: false,
            session: 'demo-session',
            app_served: true,
            keys: ['up', 'down', 'left', 'right', 'ok', 'back', 'home', 'recents'],
          }
        : undefined,
    };
  }

  private fail(what: string): never {
    throw new TransportError('request_failed', `${what} could not be read. (demo error scenario)`, 500);
  }

  private startJob(kind: string, label: string, finish: () => Record<string, unknown> | null, ms = 1400): Job {
    const id = `demo-${Math.random().toString(36).slice(2, 8)}`;
    const job: Job = { id, kind, label, state: 'running', message: `${label}…`, started_at: Date.now(), finished_at: null, result: null, error: null };
    this.jobs.set(id, job);
    window.setTimeout(() => {
      const result = finish();
      this.jobs.set(id, { ...job, state: 'done', message: 'Done', finished_at: Date.now(), result });
    }, ms);
    return job;
  }

  savedConnection(): Connection | null {
    return this.connected ? { baseUrl: 'http://demo.local:8787', token: 'demo', savedAt: Date.now(), mode: this.mode } : null;
  }
  async connect(connection: Connection): Promise<Status> {
    await wait(500);
    this.mode = connection.mode === 'companion' ? 'companion' : 'bridge';
    this.connected = true;
    return this.status_();
  }
  async useSaved(): Promise<Status> {
    await wait(150);
    return this.status_();
  }
  disconnect(): void {
    this.connected = false;
  }
  async status(): Promise<Status> {
    return this.status_();
  }
  async refresh(): Promise<Status> {
    await wait(400);
    return this.status_();
  }
  async pair() {
    return { base_url: 'http://demo.local:8787', pair_url: 'http://demo.local:8787/#token=DEMO-TOKEN', token: 'DEMO-TOKEN', lan: true, expires: 'when the bridge stops' };
  }
  async pairWithCode(baseUrl: string, code: string): Promise<Connection> {
    await wait(400);
    if (code.toUpperCase() === 'XXXXXX') throw new TransportError('pair_failed', 'That code does not match the one on the TV.', 401);
    return { baseUrl, token: 'demo', savedAt: Date.now(), mode: 'companion' };
  }
  async preview(): Promise<string> {
    await wait(120);
    return frameUrl;
  }
  async remote(key: Parameters<Transport['remote']>[0]) {
    return { ok: true, key, code: key, simulated: true, sent_at_ms: Date.now() };
  }
  async apps() {
    if (this.scenario === 'error') this.fail('The app list');
    await wait(250);
    return { apps: APPS, count: APPS.length, captured_at_ms: Date.now() };
  }
  async health() {
    if (this.scenario === 'error') this.fail('TV health');
    await wait(250);
    return {
      metrics: [
        { label: 'Storage', value: '9.8 of 16 GB', fraction: 0.61 },
        { label: 'Memory', value: '1.1 of 2.5 GB free', fraction: 0.56 },
        { label: 'Network', value: 'Wi-Fi · 5 GHz', fraction: null },
        { label: 'Temperature', value: '41 °C', fraction: null },
      ],
      log: { lines: 4000, anr: 0, low_memory: 1 },
      captured_at_ms: Date.now(),
    };
  }
  async cleanup() {
    await wait(300);
    return { apps: CLEANUP_APPS, eligible: CLEANUP_APPS.filter((a) => a.eligible).length, installed: 142, scanned_at_ms: Date.now(), demo: true };
  }
  async previewCleanup(packages: string[]) {
    await wait(300);
    const changes = CLEANUP_APPS.filter((app) => packages.includes(app.package)).map((app) => ({ package: app.package, name: app.name, risk: app.risk, category: app.category, before: app.state ?? 'Enabled' }));
    return { plan_id: 'demo-cleanup-plan', changes, count: changes.length, expires_in_s: 300, note: 'Demo plan. Nothing is sent to a TV.' };
  }
  async applyCleanup(): Promise<Job> {
    return this.startJob('cleanup', 'Turning apps off', () => {
      this.undo = { backup_id: 'demo-backup', device: 'demo-tv', changes: 2, created_at_ms: Date.now(), packages: ['com.sony.dtv.promos', 'com.sony.dtv.store'] };
      return { verified: true };
    });
  }
  async undoCleanup(): Promise<Job> {
    return this.startJob('cleanup-undo', 'Restoring apps', () => {
      this.undo = null;
      return { verified: true };
    });
  }
  async backups() {
    if (this.scenario === 'error') this.fail('Backups');
    return {
      items: [
        { id: 'demo-backup-1', created_at_ms: Date.now() - 86_400_000 * 2, changes: 4, packages: ['com.sony.dtv.promos', 'com.sony.dtv.analytics'], device: 'demo-tv', available: true, demo: true },
      ],
      latest_id: 'demo-backup-1',
    };
  }
  async designs() {
    if (this.scenario === 'error') {
      await wait(300);
      this.fail('The TV’s current design');
    }
    await wait(350);
    return {
      design: {
        supported: true,
        installed: true,
        launcher_version: 6,
        min_launcher_version: 5,
        active: this.active,
        built_in: CATALOG.map((item) => item.id),
        undo_available: this.previous.length > 0,
      },
      document: this.active ? catalogDocument(this.active.id ?? 'broadsheet') : null,
      catalog: CATALOG.map(catalogItem),
      demo: true,
      revision: this.mode === 'companion' ? this.revision : undefined,
      applied_path: this.mode === 'companion' ? 'app' : undefined,
      draft_revision: this.draftRevision,
    };
  }
  async designCatalog(id: string) {
    await wait(120);
    return { id, document: catalogDocument(id) };
  }
  async companionControls() {
    await wait(200);
    return {
      keys: ['up', 'down', 'left', 'right', 'ok', 'back', 'home', 'recents'] as RemoteKey[],
      apps: APPS.slice(0, 8).map((pkg) => ({ package: pkg, label: pkg.split('.').slice(-2, -1)[0].replace(/^\w/, (c) => c.toUpperCase()) })),
      permissions: { accessibility: false, write_settings: false },
      supported: { volume: false, power: false },
      note: 'Demo controls.',
    };
  }
  async launchCompanionApp(): Promise<void> {
    await wait(300);
  }
  async companionDraft() {
    return { revision: this.draftRevision, updated_at_ms: Date.now(), applied_revision: this.revision, document: this.draft };
  }
  async saveCompanionDraft(document: Record<string, unknown>) {
    this.draft = cloneDocument(document);
    this.draftRevision += 1;
    return this.companionDraft();
  }
  async deleteCompanionDraft(): Promise<void> {
    this.draft = null;
  }
  async companionSessions() {
    return {
      sessions: [
        { id: 'demo-session', label: 'Android phone', created_at_ms: Date.now() - 86_400_000, last_seen_ms: Date.now(), scopes: ['designs', 'controls'], current: true },
        { id: 'demo-other', label: 'iPhone', created_at_ms: Date.now() - 86_400_000 * 6, last_seen_ms: Date.now() - 86_400_000 * 2, scopes: ['designs', 'controls'], current: false },
      ],
      current: 'demo-session',
    };
  }
  async revokeCompanionSession(): Promise<void> {
    await wait(200);
  }
  async previewDesign(input: { design_id?: string; document?: Record<string, unknown> }) {
    await wait(700);
    const meta = input.document
      ? ((input.document.meta ?? {}) as DesignMeta)
      : catalogItem(CATALOG.find((item) => item.id === input.design_id) ?? CATALOG[0]).meta;
    const pending = { id: meta.id ?? 'custom', name: meta.name ?? 'Custom design' };
    this.pendingDesign = pending;
    return {
      plan_id: 'demo-design-plan',
      action: 'apply' as const,
      design: meta,
      summary: {
        json_bytes: input.document ? JSON.stringify(input.document).length : 3800,
        surfaces: { home: { widgets: 3, types: ['clock', 'date', 'dock'] }, screensaver: { widgets: 2, types: ['clock', 'quote'] } },
        fonts: ['Outfit', 'JetBrains Mono'],
        motion: { entrance: 'rise', ambient: 'none' },
      },
      active_before: this.active,
      screensaver_after: 'Remotif screensaver',
      expires_in_s: 300,
      note: 'Demo preview. The real bridge validates the document against the selected TV.',
    };
  }
  private pendingDesign: DesignMeta | null = null;
  async applyDesign(): Promise<Job> {
    return this.startJob('design', 'Applying design', () => {
      if (this.active) this.previous.unshift(this.active);
      this.active = this.pendingDesign;
      this.revision += 1;
      return { revision: this.revision, verified: true, path: this.mode === 'companion' ? 'app' : 'settings' };
    });
  }
  async undoDesign(): Promise<Job> {
    return this.startJob('design-undo', 'Restoring the previous design', () => {
      this.active = this.previous.shift() ?? null;
      this.revision += 1;
      return { revision: this.revision, verified: true };
    });
  }
  async clearDesign(): Promise<Job> {
    return this.startJob('design-clear', 'Showing classic Home', () => {
      if (this.active) this.previous.unshift(this.active);
      this.active = null;
      this.revision += 1;
      return { revision: this.revision, verified: true };
    });
  }
  async home() {
    await wait(300);
    return {
      installed: true,
      launcher_version_code: 6,
      layout: {
        dock: APPS.slice(0, 5),
        homeColor: '#14110D',
        backdropSource: 'solid',
        backdropColor: '#14110D',
        showQuote: true,
        quote: 'A room is a story.',
        quoteBy: 'Remotif',
        showClock: true,
        cards: [],
      },
      raw_layout: null,
      screensaver: 'Remotif screensaver',
      supported_layout: { dock: true, homeColor: true, backdropSource: true, backdropColor: true, showQuote: true, quote: true, quoteBy: true, showClock: true, cards: 3 },
      capabilities: ['dock', 'colors', 'backdrop', 'quote', 'clock', 'cards'],
      undo_available: false,
      demo: true,
    };
  }
  async previewHome(layout: Record<string, unknown>) {
    await wait(300);
    return { plan_id: 'demo-home-plan', action: 'apply' as const, layout, expires_in_s: 300, undo_available: true, note: 'Demo plan.' };
  }
  async applyHome(): Promise<Job> {
    return this.startJob('home', 'Applying Home layout', () => ({ verified: true }));
  }
  async undoHome(): Promise<Job> {
    return this.startJob('home-undo', 'Restoring Home layout', () => ({ verified: true }));
  }
  async routines() {
    await wait(250);
    return {
      animation: { window: '1.0', transition: '1.0', animator: '1.0', scale: '1.0', options: ['0.5', '0.75', '1.0', 'off'] },
      screensaver: { enabled: '1', components: 'dev.remotif.launcher/.Screensaver', remotif: true },
      animation_undo: false,
      screensaver_undo: false,
      demo: true,
    };
  }
  async previewRoutine() {
    await wait(250);
    return { plan_id: 'demo-routine-plan', before: ['Animation scale 1.0×'], after: ['Animation scale 0.5×'], expires_in_s: 300, note: 'Demo plan.' };
  }
  async applyRoutine(): Promise<Job> {
    return this.startJob('routine', 'Applying routine', () => ({ verified: true }));
  }
  async undoRoutine(): Promise<Job> {
    return this.startJob('routine-undo', 'Restoring routine', () => ({ verified: true }));
  }
  async motifModels() {
    await wait(400);
    return {
      available: true,
      paid: false,
      providers: [
        {
          id: 'ollama',
          label: 'Ollama (demo)',
          models: [
            { key: 'demo/local', name: 'Local model (demo)', connection: 'localhost', eligible: true, paid: false, declared: false, reason: '', host_tools: true },
            { key: 'demo/chat', name: 'Chat-only model (demo)', connection: 'localhost', eligible: true, paid: false, declared: false, reason: '', host_tools: false },
          ],
        },
      ],
      notices: ['Demo model list. No provider is contacted.'],
      text_only: false,
      checked_at_ms: Date.now(),
    };
  }
  async motifThreads() {
    return {
      threads: [
        { id: this.thread.id, title: this.thread.title, created_at_ms: this.thread.created_at_ms, updated_at_ms: this.thread.updated_at_ms, settled: false, messages: this.thread.messages.length, model: this.thread.model, preview: this.thread.messages[0].text },
      ],
    };
  }
  async motifNewThread() {
    return { thread: { ...this.thread, id: 'demo-new', title: 'New thread', messages: [] } };
  }
  async motifThread() {
    return { thread: this.thread };
  }
  async motifUpdateThread(_id: string, patch: { title?: string; settled?: boolean }) {
    this.thread = { ...this.thread, ...patch };
    return { thread: this.thread };
  }
  async motifSend(_id: string, text: string): Promise<Job> {
    this.thread.messages.push({ role: 'user', text, at_ms: Date.now() });
    return this.startJob('motif', 'Motif is thinking', () => {
      this.thread.messages.push({ role: 'assistant', text: 'Demo reply, no model was contacted.', at_ms: Date.now(), model: 'Local model (demo)' });
      return { reply: 'Demo reply, no model was contacted.' };
    }, 900);
  }
  async motifStop() {
    return { stopping: true };
  }
  async motifDesignEdit(): Promise<Job> {
    return this.startJob('motif-design', 'Drafting', () => ({ error: 'demo' }), 900);
  }
  async motifDesignCreate(): Promise<Job> {
    return this.startJob('motif-design', 'Drafting', () => ({ error: 'demo' }), 900);
  }
  previewStreamUrl(): string | null {
    return null;
  }
  async job(id: string): Promise<Job> {
    const job = this.jobs.get(id);
    if (!job) throw new TransportError('not_found', 'Unknown demo job.');
    return job;
  }
  subscribe(listener: (event: ServerEvent) => void): () => void {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }
  haptic(): void {}
  async copyText(): Promise<boolean> {
    return true;
  }
  async readClipboard(): Promise<string | null> {
    return null;
  }
}

export function createDemoTransport(raw: string): Transport {
  const scenario = (['bridge', 'companion', 'notv', 'connect', 'error'] as const).includes(raw as Scenario)
    ? (raw as Scenario)
    : 'bridge';
  return new DemoTransport(scenario);
}
