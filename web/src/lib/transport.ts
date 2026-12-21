// The only module that talks to the bridge.
//
// A Tauri / native shell can provide another `Transport` implementation
// without touching any screen: screens consume the interface through
// `store.tsx`. Browser-only platform APIs (fetch, WebSocket, localStorage,
// clipboard, vibration, FileReader) stay in this adapter.

import type {
  ApiErrorBody,
  AppsResponse,
  BackupsResponse,
  CleanupPlanResponse,
  CleanupResponse,
  CompanionControlsResponse,
  CompanionDraftResponse,
  CompanionSessionsResponse,
  Connection,
  DesignDocumentResponse,
  DesignPreviewResponse,
  DesignsResponse,
  HealthResponse,
  HomePreviewResponse,
  HomeResponse,
  Job,
  MotifModelsResponse,
  MotifThread,
  MotifThreadResponse,
  MotifThreadsResponse,
  MotifDesignInput,
  RoutinePreviewResponse,
  RoutinesResponse,
  PairInfo,
  RemoteKey,
  RemoteResult,
  ServerEvent,
  Status,
} from './types';

const STORAGE_KEY = 'remotif.bridge.connection.v1';
const COMPANION_STORAGE_KEY = 'remotif.companion.connection.v1';

export class TransportError extends Error {
  readonly code: string;
  readonly status: number;

  constructor(code: string, message: string, status = 0) {
    super(message);
    this.name = 'TransportError';
    this.code = code;
    this.status = status;
  }
}

export function messageOf(error: unknown): string {
  if (error instanceof TransportError) return error.message;
  if (error instanceof Error && error.message) return error.message;
  return 'Something went wrong. Try again.';
}

export interface Transport {
  savedConnection(): Connection | null;
  connect(connection: Connection): Promise<Status>;
  useSaved(): Promise<Status>;
  disconnect(): void;
  status(): Promise<Status>;
  refresh(): Promise<Status>;
  pair(): Promise<PairInfo>;
  /** TV companion only: exchange the code on the TV for a scoped token. */
  pairWithCode(baseUrl: string, code: string, label: string): Promise<Connection>;
  preview(width?: number): Promise<string>;
  remote(key: RemoteKey): Promise<RemoteResult>;
  apps(): Promise<AppsResponse>;
  health(): Promise<HealthResponse>;
  cleanup(refresh?: boolean): Promise<CleanupResponse>;
  previewCleanup(packages: string[]): Promise<CleanupPlanResponse>;
  applyCleanup(planId: string): Promise<Job>;
  undoCleanup(backupId?: string): Promise<Job>;
  backups(): Promise<BackupsResponse>;
  designs(refresh?: boolean): Promise<DesignsResponse>;
  designCatalog(id: string): Promise<DesignDocumentResponse>;
  /** TV companion only: launchable apps and the keys the launcher can really send. */
  companionControls(): Promise<CompanionControlsResponse>;
  launchCompanionApp(packageName: string): Promise<void>;
  companionDraft(): Promise<CompanionDraftResponse>;
  saveCompanionDraft(document: Record<string, unknown>, baseRevision?: number): Promise<CompanionDraftResponse>;
  deleteCompanionDraft(): Promise<void>;
  companionSessions(): Promise<CompanionSessionsResponse>;
  revokeCompanionSession(id: string): Promise<void>;

  previewDesign(input: {
    design_id?: string;
    document?: Record<string, unknown>;
    base_revision?: number;
  }): Promise<DesignPreviewResponse>;
  applyDesign(planId: string, baseRevision?: number): Promise<Job>;
  undoDesign(baseRevision?: number): Promise<Job>;
  clearDesign(baseRevision?: number): Promise<Job>;
  home(refresh?: boolean): Promise<HomeResponse>;
  previewHome(layout: Record<string, unknown>): Promise<HomePreviewResponse>;
  applyHome(planId: string): Promise<Job>;
  undoHome(): Promise<Job>;
  routines(refresh?: boolean): Promise<RoutinesResponse>;
  previewRoutine(change: { animation_scale?: string; screensaver_enabled?: boolean }): Promise<RoutinePreviewResponse>;
  applyRoutine(planId: string): Promise<Job>;
  undoRoutine(kind: 'animation' | 'screensaver'): Promise<Job>;
  motifModels(paid?: boolean, refresh?: boolean): Promise<MotifModelsResponse>;
  motifThreads(): Promise<MotifThreadsResponse>;
  motifNewThread(title?: string): Promise<MotifThreadResponse>;
  motifThread(id: string): Promise<MotifThreadResponse>;
  motifUpdateThread(id: string, patch: { title?: string; settled?: boolean }): Promise<MotifThreadResponse>;
  motifSend(id: string, text: string, modelKey: string, allowPaid?: boolean): Promise<Job>;
  motifStop(id: string): Promise<{ stopping: boolean; message?: string }>;
  motifDesignEdit(input: MotifDesignInput): Promise<Job>;
  motifDesignCreate(input: MotifDesignInput): Promise<Job>;
  previewStreamUrl(width?: number, fps?: number, codec?: 'h264' | 'jpeg'): string | null;
  job(id: string): Promise<Job>;
  subscribe(listener: (event: ServerEvent) => void): () => void;
  haptic(pattern?: number | number[]): void;
  copyText(text: string): Promise<boolean>;
  readClipboard(): Promise<string | null>;
}

let devOverride: Transport | null = null;

/** DEV ONLY: main.tsx installs the in-browser demo transport for `?demo=…`. Stripped from builds. */
export function installDevTransport(transport: Transport): void {
  if (import.meta.env.DEV) devOverride = transport;
}

export function createTransport(): Transport {
  if (import.meta.env.DEV && devOverride) return devOverride;
  return new RoutedTransport() as unknown as Transport;
}

/** One URL shape for both adapters: pair links, a bare host, or a full bridge URL. */
export function normalizeBase(raw: string): string {
  let value = raw.trim();
  if (!value) throw new TransportError('invalid_url', 'Enter the address shown by Remotif or the TV.');
  if (!/^https?:\/\//i.test(value)) value = `http://${value}`;
  let url: URL;
  try {
    url = new URL(value);
  } catch {
    throw new TransportError('invalid_url', 'That address is not a valid URL.');
  }
  if (url.protocol !== 'http:' && url.protocol !== 'https:') {
    throw new TransportError('invalid_url', 'The address must start with http or https.');
  }
  const path = url.pathname.replace(/\/+$/, '');
  return `${url.protocol}//${url.host}${path}`;
}

/** Accepts a pair link, a bridge URL, or a bare token. */
export function parsePairInput(
  input: string,
  tokenInput = '',
): { baseUrl: string; token: string } {
  const value = input.trim();
  let token = tokenInput.trim();
  let address = value;
  if (!address) throw new TransportError('invalid_url', 'Paste the pair link from Remotif.');
  const hashAt = address.indexOf('#token=');
  const queryAt = address.indexOf('?token=');
  if (hashAt >= 0) {
    token = decodeURIComponent(address.slice(hashAt + 7));
    address = address.slice(0, hashAt);
  } else if (queryAt >= 0) {
    const rest = address.slice(queryAt + 7);
    token = decodeURIComponent(rest.split('&')[0]);
    address = address.slice(0, queryAt);
  }
  // A bare token is accepted so the address field can stay untouched.
  if (!/^https?:\/\//i.test(address) && !address.includes('/') && !address.includes(':')) {
    token = token || address;
    throw new TransportError('invalid_url', 'Enter the bridge address shown by Remotif.');
  }
  if (!token) throw new TransportError('invalid_token', 'Enter the pairing token.');
  if (!/^[A-Za-z0-9._!-]{4,64}$/.test(token)) {
    throw new TransportError('invalid_token', 'That pairing token does not look valid.');
  }
  return { baseUrl: normalizeBase(address), token };
}

/** Picks the adapter from the saved/constructed connection: TV companion or desktop bridge. */
class RoutedTransport {
  bridge = new HttpTransport('bridge');
  companion = new HttpTransport('companion');
  active: Transport = this.bridge;

  constructor() {
    // Everything except the four connection methods goes to whichever adapter is active.
    return new Proxy(this, {
      get(target, property, receiver) {
        if (property in target) return Reflect.get(target, property, receiver);
        const value = (target.active as unknown as Record<string | symbol, unknown>)[property];
        return typeof value === 'function' ? value.bind(target.active) : value;
      },
    }) as unknown as RoutedTransport;
  }

  savedConnection(): Connection | null {
    const bridge = this.bridge.savedConnection();
    const companion = this.companion.savedConnection();
    if (!bridge) return companion;
    if (!companion) return bridge;
    return companion.savedAt >= bridge.savedAt ? companion : bridge;
  }

  async connect(connection: Connection): Promise<Status> {
    const mode = connection.mode ?? 'bridge';
    if (mode === 'companion') {
      this.bridge.disconnect();
      this.active = this.companion;
    } else {
      this.companion.disconnect();
      this.active = this.bridge;
    }
    return this.active.connect({ ...connection, mode });
  }

  /** Pairing always happens on the TV adapter, then that adapter becomes active. */
  async pairWithCode(baseUrl: string, code: string, label: string): Promise<Connection> {
    const connection = await this.companion.pairWithCode(baseUrl, code, label);
    this.active = this.companion;
    return connection;
  }

  async useSaved(): Promise<Status> {
    const saved = this.savedConnection();
    if (!saved) throw new TransportError('not_connected', 'No saved connection.');
    return this.connect(saved);
  }

  disconnect(): void {
    this.bridge.disconnect();
    this.companion.disconnect();
    this.active = this.bridge;
  }
}

class HttpTransport implements Transport {
  private readonly mode: 'bridge' | 'companion';
  private readonly storageKey: string;
  private connection: Connection | null = null;
  private socket: WebSocket | null = null;
  private reconnectTimer: number | null = null;
  private reconnectAttempt = 0;
  private listeners = new Set<(event: ServerEvent) => void>();
  private closedByUser = false;
  private jobs = new Map<string, Job>();

  constructor(mode: 'bridge' | 'companion' = 'bridge') {
    this.mode = mode;
    this.storageKey = mode === 'companion' ? COMPANION_STORAGE_KEY : STORAGE_KEY;
  }

  private get companion(): boolean {
    return this.mode === 'companion';
  }

  private unsupported(what: string): never {
    throw new TransportError(
      'unsupported',
      `${what} needs the Remotif desktop bridge. This phone is paired directly with the TV.`,
    );
  }

  savedConnection(): Connection | null {
    try {
      const raw = localStorage.getItem(this.storageKey);
      if (!raw) return null;
      const parsed = JSON.parse(raw) as Partial<Connection>;
      if (
        typeof parsed.baseUrl !== 'string' ||
        typeof parsed.token !== 'string' ||
        !parsed.baseUrl ||
        !parsed.token
      ) {
        return null;
      }
      return {
        baseUrl: normalizeBase(parsed.baseUrl),
        token: parsed.token,
        savedAt: typeof parsed.savedAt === 'number' ? parsed.savedAt : Date.now(),
        mode: this.mode,
      };
    } catch {
      return null;
    }
  }

  async connect(connection: Connection): Promise<Status> {
    const next: Connection = {
      baseUrl: normalizeBase(connection.baseUrl),
      token: connection.token.trim(),
      savedAt: Date.now(),
      mode: this.mode,
    };
    this.closedByUser = false;
    this.connection = next;
    try {
      const status = await this.status();
      try {
        localStorage.setItem(this.storageKey, JSON.stringify(next));
      } catch {
        // Private mode: the session still works until this tab closes.
      }
      this.openSocket();
      return status;
    } catch (error) {
      this.connection = null;
      throw error;
    }
  }

  async useSaved(): Promise<Status> {
    const saved = this.savedConnection();
    if (!saved) throw new TransportError('not_connected', 'No saved connection.');
    this.connection = saved;
    this.closedByUser = false;
    const status = await this.status();
    this.openSocket();
    return status;
  }

  disconnect(): void {
    this.closedByUser = true;
    this.connection = null;
    this.jobs.clear();
    this.clearTimers();
    try {
      this.socket?.close();
    } catch {
      // Already closed.
    }
    this.socket = null;
    try {
      localStorage.removeItem(this.storageKey);
    } catch {
      // Nothing to clear.
    }
  }

  status(): Promise<Status> {
    return this.request<Status>('/api/v1/status', { timeoutMs: 9000 });
  }

  refresh(): Promise<Status> {
    if (this.companion) return this.status();
    return this.request<Status>('/api/v1/tv/refresh', {
      method: 'POST',
      body: {},
      timeoutMs: 20000,
    });
  }

  pair(): Promise<PairInfo> {
    return this.request<PairInfo>('/api/v1/pair');
  }

  async pairWithCode(baseUrl: string, code: string, label: string): Promise<Connection> {
    if (!this.companion) {
      throw new TransportError('unsupported', 'Pick “TV direct” to pair with the TV companion.');
    }
    const base = normalizeBase(baseUrl);
    const controller = new AbortController();
    const timeout = window.setTimeout(() => controller.abort(), 12000);
    let response: Response;
    try {
      response = await fetch(`${base}/api/v1/pair`, {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ code, label }),
        signal: controller.signal,
        cache: 'no-store',
      });
    } catch {
      throw new TransportError(
        'unreachable',
        'Could not reach the TV. Check the address, that the companion is on, and that both devices share the Wi-Fi.',
      );
    } finally {
      window.clearTimeout(timeout);
    }
    const text = await response.text();
    let body: { token?: string; error?: { code?: string; message?: string } } = {};
    try {
      body = text ? (JSON.parse(text) as typeof body) : {};
    } catch {
      // Fall through with the status message.
    }
    if (!response.ok || !body.token) {
      throw new TransportError(
        body.error?.code ?? 'pair_failed',
        body.error?.message ??
          (response.status === 401
            ? 'That code does not match the one on the TV.'
            : `The TV answered ${response.status}.`),
        response.status,
      );
    }
    return { baseUrl: base, token: body.token, savedAt: Date.now(), mode: 'companion' };
  }

  async preview(width = 960): Promise<string> {
    const response = await this.raw(`/api/v1/preview?w=${width}&t=${Date.now()}`, {
      timeoutMs: 15000,
    });
    const blob = await response.blob();
    return await blobAsDataUrl(blob);
  }

  remote(key: RemoteKey): Promise<RemoteResult> {
    return this.request<RemoteResult>('/api/v1/remote', {
      method: 'POST',
      body: { key },
      timeoutMs: 9000,
    });
  }

  apps(): Promise<AppsResponse> {
    return this.request<AppsResponse>('/api/v1/apps', { timeoutMs: 60000 });
  }

  health(): Promise<HealthResponse> {
    return this.request<HealthResponse>('/api/v1/health', { timeoutMs: 60000 });
  }

  cleanup(refresh = false): Promise<CleanupResponse> {
    if (this.companion) this.unsupported('Clean up');
    return this.request<CleanupResponse>(
      `/api/v1/cleanup${refresh ? '?refresh=true' : ''}`,
      { timeoutMs: 180000 },
    );
  }

  previewCleanup(packages: string[]): Promise<CleanupPlanResponse> {
    if (this.companion) this.unsupported('Clean up');
    return this.request<CleanupPlanResponse>('/api/v1/cleanup/preview', {
      method: 'POST',
      body: { packages },
      timeoutMs: 60000,
    });
  }

  applyCleanup(planId: string): Promise<Job> {
    if (this.companion) this.unsupported('Clean up');
    return this.request<Job>('/api/v1/cleanup/apply', {
      method: 'POST',
      body: { plan_id: planId },
      timeoutMs: 30000,
    });
  }

  undoCleanup(backupId?: string): Promise<Job> {
    if (this.companion) this.unsupported('Clean up');
    return this.request<Job>('/api/v1/cleanup/undo', {
      method: 'POST',
      body: backupId ? { backup_id: backupId } : {},
      timeoutMs: 30000,
    });
  }

  backups(): Promise<BackupsResponse> {
    if (this.companion) this.unsupported('Cleanup backups');
    return this.request<BackupsResponse>('/api/v1/backups', { timeoutMs: 20000 });
  }

  designs(refresh = false): Promise<DesignsResponse> {
    return this.request<DesignsResponse>(
      `/api/v1/designs${refresh ? '?refresh=true' : ''}`,
      { timeoutMs: 60000 },
    );
  }

  designCatalog(id: string): Promise<DesignDocumentResponse> {
    return this.request<DesignDocumentResponse>(
      `/api/v1/designs/catalog/${encodeURIComponent(id)}`,
      { timeoutMs: 30000 },
    );
  }

  companionControls(): Promise<CompanionControlsResponse> {
    if (!this.companion) this.unsupported('Everyday controls');
    return this.request<CompanionControlsResponse>('/api/v1/controls', { timeoutMs: 20000 });
  }

  async launchCompanionApp(packageName: string): Promise<void> {
    if (!this.companion) this.unsupported('Opening an app');
    await this.request('/api/v1/apps/launch', {
      method: 'POST',
      body: { package: packageName },
      timeoutMs: 15000,
    });
  }

  companionDraft(): Promise<CompanionDraftResponse> {
    if (!this.companion) this.unsupported('A draft on the TV');
    return this.request<CompanionDraftResponse>('/api/v1/designs/draft', { timeoutMs: 20000 });
  }

  saveCompanionDraft(
    document: Record<string, unknown>,
    baseRevision?: number,
  ): Promise<CompanionDraftResponse> {
    if (!this.companion) this.unsupported('A draft on the TV');
    return this.request<CompanionDraftResponse>('/api/v1/designs/draft', {
      method: 'PUT',
      body: baseRevision === undefined ? { document } : { document, base_revision: baseRevision },
      timeoutMs: 20000,
    });
  }

  companionSessions(): Promise<CompanionSessionsResponse> {
    if (!this.companion) this.unsupported('Paired phones');
    return this.request<CompanionSessionsResponse>('/api/v1/sessions', { timeoutMs: 20000 });
  }

  async deleteCompanionDraft(): Promise<void> {
    if (!this.companion) this.unsupported('A draft on the TV');
    await this.request('/api/v1/designs/draft', { method: 'DELETE', timeoutMs: 15000 });
  }

  async revokeCompanionSession(id: string): Promise<void> {
    if (!this.companion) this.unsupported('Paired phones');
    await this.request(`/api/v1/sessions/${encodeURIComponent(id)}`, {
      method: 'DELETE',
      timeoutMs: 20000,
    });
  }

  previewDesign(input: {
    design_id?: string;
    document?: Record<string, unknown>;
    base_revision?: number;
  }): Promise<DesignPreviewResponse> {
    return this.request<DesignPreviewResponse>('/api/v1/designs/preview', {
      method: 'POST',
      body: input,
      timeoutMs: 90000,
    });
  }

  applyDesign(planId: string, baseRevision?: number): Promise<Job> {
    return this.rememberJob(
      this.request<Job>('/api/v1/designs/apply', {
        method: 'POST',
        body: baseRevision === undefined ? { plan_id: planId } : { plan_id: planId, base_revision: baseRevision },
        timeoutMs: 30000,
      }),
    );
  }

  undoDesign(baseRevision?: number): Promise<Job> {
    return this.rememberJob(
      this.request<Job>('/api/v1/designs/undo', {
        method: 'POST',
        body: baseRevision === undefined ? {} : { base_revision: baseRevision },
        timeoutMs: 30000,
      }),
    );
  }

  clearDesign(baseRevision?: number): Promise<Job> {
    return this.rememberJob(
      this.request<Job>('/api/v1/designs/clear', {
        method: 'POST',
        body: baseRevision === undefined ? {} : { base_revision: baseRevision },
        timeoutMs: 30000,
      }),
    );
  }

  home(refresh = false): Promise<HomeResponse> {
    if (this.companion) this.unsupported('Live Home layout');
    return this.request<HomeResponse>(`/api/v1/home${refresh ? '?refresh=true' : ''}`, {
      timeoutMs: 60000,
    });
  }

  previewHome(layout: Record<string, unknown>): Promise<HomePreviewResponse> {
    if (this.companion) this.unsupported('Live Home layout');
    return this.request<HomePreviewResponse>('/api/v1/home/preview', {
      method: 'POST',
      body: { layout },
      timeoutMs: 90000,
    });
  }

  applyHome(planId: string): Promise<Job> {
    if (this.companion) this.unsupported('Live Home layout');
    return this.request<Job>('/api/v1/home/apply', {
      method: 'POST',
      body: { plan_id: planId },
      timeoutMs: 30000,
    });
  }

  undoHome(): Promise<Job> {
    if (this.companion) this.unsupported('Live Home layout');
    return this.request<Job>('/api/v1/home/undo', { method: 'POST', body: {}, timeoutMs: 30000 });
  }

  routines(refresh = false): Promise<RoutinesResponse> {
    if (this.companion) this.unsupported('Routines');
    return this.request<RoutinesResponse>(`/api/v1/routines${refresh ? '?refresh=true' : ''}`, {
      timeoutMs: 60000,
    });
  }

  previewRoutine(change: {
    animation_scale?: string;
    screensaver_enabled?: boolean;
  }): Promise<RoutinePreviewResponse> {
    if (this.companion) this.unsupported('Routines');
    return this.request<RoutinePreviewResponse>('/api/v1/routines/preview', {
      method: 'POST',
      body: change,
      timeoutMs: 60000,
    });
  }

  applyRoutine(planId: string): Promise<Job> {
    if (this.companion) this.unsupported('Routines');
    return this.request<Job>('/api/v1/routines/apply', {
      method: 'POST',
      body: { plan_id: planId },
      timeoutMs: 30000,
    });
  }

  undoRoutine(kind: 'animation' | 'screensaver'): Promise<Job> {
    if (this.companion) this.unsupported('Routines');
    return this.request<Job>('/api/v1/routines/undo', {
      method: 'POST',
      body: { kind },
      timeoutMs: 30000,
    });
  }

  motifModels(paid = false, refresh = false): Promise<MotifModelsResponse> {
    if (this.companion) this.unsupported('Motif');
    const query = `?paid=${paid ? 'true' : 'false'}${refresh ? '&refresh=true' : ''}`;
    return this.request<MotifModelsResponse>(`/api/v1/motif/models${query}`, {
      timeoutMs: 180000,
    });
  }

  motifThreads(): Promise<MotifThreadsResponse> {
    if (this.companion) this.unsupported('Motif');
    return this.request<MotifThreadsResponse>('/api/v1/motif/threads', { timeoutMs: 20000 });
  }

  motifNewThread(title?: string): Promise<MotifThreadResponse> {
    if (this.companion) this.unsupported('Motif');
    return this.request<MotifThreadResponse>('/api/v1/motif/threads', {
      method: 'POST',
      body: title ? { title } : {},
      timeoutMs: 20000,
    });
  }

  motifThread(id: string): Promise<MotifThreadResponse> {
    if (this.companion) this.unsupported('Motif');
    return this.request<MotifThreadResponse>(
      `/api/v1/motif/threads/${encodeURIComponent(id)}`,
      { timeoutMs: 20000 },
    );
  }

  motifUpdateThread(
    id: string,
    patch: { title?: string; settled?: boolean },
  ): Promise<MotifThreadResponse> {
    if (this.companion) this.unsupported('Motif');
    return this.request<MotifThreadResponse>(
      `/api/v1/motif/threads/${encodeURIComponent(id)}`,
      { method: 'PATCH', body: patch, timeoutMs: 20000 },
    );
  }

  motifSend(id: string, text: string, modelKey: string, allowPaid = false): Promise<Job> {
    if (this.companion) this.unsupported('Motif');
    return this.request<Job>(`/api/v1/motif/threads/${encodeURIComponent(id)}/messages`, {
      method: 'POST',
      body: { text, model_key: modelKey, allow_paid: allowPaid },
      timeoutMs: 30000,
    });
  }

  motifStop(id: string): Promise<{ stopping: boolean; message?: string }> {
    if (this.companion) this.unsupported('Motif');
    return this.request<{ stopping: boolean; message?: string }>(
      `/api/v1/motif/threads/${encodeURIComponent(id)}/stop`,
      { method: 'POST', body: {}, timeoutMs: 20000 },
    );
  }

  motifDesignEdit(input: MotifDesignInput): Promise<Job> {
    if (this.companion) this.unsupported('Motif');
    return this.request<Job>('/api/v1/motif/designs/edit', {
      method: 'POST',
      body: input,
      timeoutMs: 30000,
    });
  }

  motifDesignCreate(input: MotifDesignInput): Promise<Job> {
    if (this.companion) this.unsupported('Motif');
    return this.request<Job>('/api/v1/motif/designs/create', {
      method: 'POST',
      body: input,
      timeoutMs: 30000,
    });
  }

  previewStreamUrl(width = 720, fps = 12, codec: 'h264' | 'jpeg' = 'jpeg'): string | null {
    if (!this.connection || this.companion) return null;
    const base = this.connection.baseUrl.replace(/^http/i, 'ws');
    return `${base}/api/v1/preview/stream?w=${width}&fps=${fps}&codec=${codec}&token=${encodeURIComponent(
      this.connection.token,
    )}`;
  }

  job(id: string): Promise<Job> {
    const local = this.jobs.get(id);
    if (this.companion) {
      if (local) return Promise.resolve(local);
      return Promise.reject(new TransportError('not_found', 'That TV job is no longer known.'));
    }
    return this.request<Job>(`/api/v1/jobs/${encodeURIComponent(id)}`, { timeoutMs: 10000 });
  }

  subscribe(listener: (event: ServerEvent) => void): () => void {
    this.listeners.add(listener);
    if (!this.socket && this.connection) this.openSocket();
    return () => {
      this.listeners.delete(listener);
    };
  }

  haptic(pattern: number | number[] = 12): void {
    try {
      navigator.vibrate?.(pattern);
    } catch {
      // Vibration is optional.
    }
  }

  async copyText(text: string): Promise<boolean> {
    try {
      await navigator.clipboard.writeText(text);
      return true;
    } catch {
      return false;
    }
  }

  async readClipboard(): Promise<string | null> {
    try {
      return await navigator.clipboard.readText();
    } catch {
      return null;
    }
  }

  private async rememberJob(pending: Promise<Job>): Promise<Job> {
    const job = await pending;
    if (job?.id) this.jobs.set(job.id, job);
    return job;
  }

  private requireConnection(): Connection {
    if (!this.connection) {
      throw new TransportError('not_connected', 'Connect to the Remotif bridge first.');
    }
    return this.connection;
  }

  private async request<T>(
    path: string,
    options: { method?: string; body?: unknown; timeoutMs?: number } = {},
  ): Promise<T> {
    const response = await this.raw(path, options);
    const text = await response.text();
    if (!text) return undefined as T;
    try {
      return JSON.parse(text) as T;
    } catch {
      throw new TransportError('bad_response', 'The bridge sent an unexpected response.');
    }
  }

  private async raw(
    path: string,
    options: { method?: string; body?: unknown; timeoutMs?: number } = {},
  ): Promise<Response> {
    const connection = this.requireConnection();
    const controller = new AbortController();
    const timeout = window.setTimeout(() => controller.abort(), options.timeoutMs ?? 20000);
    try {
      const headers: Record<string, string> = {
        'x-remotif-token': connection.token,
      };
      if (options.body !== undefined) headers['content-type'] = 'application/json';
      const response = await fetch(`${connection.baseUrl}${path}`, {
        method: options.method ?? 'GET',
        headers,
        body: options.body === undefined ? undefined : JSON.stringify(options.body),
        signal: controller.signal,
        cache: 'no-store',
      });
      if (!response.ok) {
        let code = response.status === 401 ? 'unauthorized' : 'request_failed';
        let message =
          response.status === 401
            ? this.companion
              ? 'This phone is no longer paired with the TV. Enter the code shown on the TV.'
              : 'The pairing token was rejected. Check the token shown by Remotif.'
            : `The ${this.companion ? 'TV' : 'bridge'} answered ${response.status}.`;
        try {
          const body = (await response.json()) as ApiErrorBody;
          if (body.error?.code) code = body.error.code;
          if (body.error?.message) message = body.error.message;
        } catch {
          // Keep the status-based message.
        }
        throw new TransportError(code, message, response.status);
      }
      return response;
    } catch (error) {
      if (error instanceof TransportError) throw error;
      if (error instanceof DOMException && error.name === 'AbortError') {
        throw new TransportError(
          'timeout',
          this.companion
            ? 'The TV did not answer in time. Check that the companion is still on and both devices share the Wi-Fi.'
            : 'The bridge did not answer in time. Check that the computer is still running Remotif.',
        );
      }
      throw new TransportError(
        'unreachable',
        this.companion
          ? 'Could not reach the TV. Check the address shown on the TV and that both devices are on the same network.'
          : 'Could not reach the bridge. Check the address and that both devices are on the same network.',
      );
    } finally {
      window.clearTimeout(timeout);
    }
  }

  private openSocket(): void {
    if (!this.connection || this.closedByUser) return;
    this.clearSocket();
    const base = this.connection.baseUrl.replace(/^http/i, 'ws');
    const url = `${base}/api/v1/events?token=${encodeURIComponent(this.connection.token)}`;
    let socket: WebSocket;
    try {
      socket = new WebSocket(url);
    } catch {
      this.scheduleReconnect();
      return;
    }
    this.socket = socket;
    socket.onopen = () => {
      this.reconnectAttempt = 0;
    };
    socket.onmessage = (message) => {
      try {
        const event = JSON.parse(String(message.data)) as ServerEvent;
        if (!event || typeof event.type !== 'string') return;
        for (const listener of this.listeners) listener(event);
      } catch {
        // Ignore malformed events.
      }
    };
    socket.onclose = () => {
      if (this.socket === socket) this.socket = null;
      if (!this.closedByUser && this.connection) this.scheduleReconnect();
    };
    socket.onerror = () => {
      // `onclose` handles reconnection.
    };
  }

  private scheduleReconnect(): void {
    if (this.reconnectTimer !== null) return;
    const delay = Math.min(12000, 700 * 2 ** this.reconnectAttempt);
    this.reconnectAttempt += 1;
    this.reconnectTimer = window.setTimeout(() => {
      this.reconnectTimer = null;
      this.openSocket();
    }, delay);
  }

  private clearSocket(): void {
    if (this.reconnectTimer !== null) {
      window.clearTimeout(this.reconnectTimer);
      this.reconnectTimer = null;
    }
    if (this.socket) {
      const socket = this.socket;
      this.socket = null;
      try {
        socket.close();
      } catch {
        // Already closed.
      }
    }
  }

  private clearTimers(): void {
    if (this.reconnectTimer !== null) {
      window.clearTimeout(this.reconnectTimer);
      this.reconnectTimer = null;
    }
  }
}

function blobAsDataUrl(blob: Blob): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result));
    reader.onerror = () => reject(new TransportError('preview', 'The preview could not be read.'));
    reader.readAsDataURL(blob);
  });
}
