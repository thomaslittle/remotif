// Shared wire types. These mirror `editor/crates/remotifd` exactly; the
// bridge's Rust structs are the source of truth.
// (Codegen is a later step; keep this file the only place the UI declares API shapes.)

export type RemoteKey =
  | 'up'
  | 'down'
  | 'left'
  | 'right'
  | 'ok'
  | 'back'
  | 'home'
  | 'recents'
  | 'menu'
  | 'volume_up'
  | 'volume_down'
  | 'mute'
  | 'play_pause'
  | 'rewind'
  | 'fast_forward'
  | 'power'
  | 'wake';

export interface AppInfo {
  name: string;
  version: string;
}

export interface ServerInfo {
  version: string;
  demo: boolean;
  lan: boolean;
  started_at: number;
  uptime_s: number;
}

export interface TvInfo {
  id: string;
  name: string;
  state: string;
  connected: boolean;
  transport: string;
}

export interface Capabilities {
  preview: boolean;
  remote: boolean;
  cleanup: boolean;
  backups: boolean;
  power: boolean;
  mirroring: boolean;
  preview_stream: boolean;
  /** Live H.264 video (scrcpy server present on the bridge) rather than stills. */
  preview_h264: boolean;
  designs: boolean;
  home: boolean;
  routines: boolean;
  motif: boolean;
  apps_install: boolean;
}

export interface PendingPlanInfo {
  id: string;
  changes: number;
  expires_in_s: number;
}

export interface UndoInfo {
  backup_id: string;
  device: string;
  changes: number;
  created_at_ms: number;
  packages: string[];
}

export interface Status {
  api_version: number;
  app: AppInfo;
  server: ServerInfo;
  tv: TvInfo | null;
  tv_error: string | null;
  capabilities: Capabilities;
  pending_plan: PendingPlanInfo | null;
  undo: UndoInfo | null;
  busy: boolean;
  last_scan_ms: number | null;
  /** Present when a phone is paired directly with the TV companion (no desktop bridge). */
  companion?: CompanionState;
}

/** Everything the TV owns: revision, where the design is stored, and what a key can do. */
export interface CompanionState {
  revision: number;
  source: string;
  path: 'settings' | 'app' | string;
  undo_available: boolean;
  draft_revision: number;
  write_settings: boolean;
  accessibility: boolean;
  session: string;
  app_served: boolean;
  keys: RemoteKey[];
  last_change?: { kind?: string; at_ms?: number } | null;
  settings_invalid?: boolean;
}

export interface CompanionSession {
  id: string;
  label: string;
  created_at_ms: number;
  last_seen_ms: number;
  scopes: string[];
  current: boolean;
}

export interface CompanionSessionsResponse {
  sessions: CompanionSession[];
  current: string;
}

export interface CompanionDraftResponse {
  revision: number;
  updated_at_ms: number;
  applied_revision: number;
  document: Record<string, unknown> | null;
}

export interface CompanionControlApp {
  package: string;
  label: string;
}

export interface CompanionControlsResponse {
  keys: RemoteKey[];
  apps: CompanionControlApp[];
  permissions: Record<string, boolean>;
  supported: Record<string, boolean>;
  note: string;
}

export interface RemoteResult {
  ok: boolean;
  key: RemoteKey;
  code: string;
  simulated: boolean;
  sent_at_ms: number;
}

export type JobState = 'running' | 'done' | 'error';

export interface Job {
  id: string;
  kind: string;
  label: string;
  state: JobState;
  message: string;
  started_at: number;
  finished_at: number | null;
  result: Record<string, unknown> | null;
  error: string | null;
}

export interface AppsResponse {
  apps: string[];
  count: number;
  captured_at_ms: number;
}

export interface HealthMetric {
  label: string;
  value: string;
  fraction: number | null;
}

export interface LogSummary {
  lines: number;
  anr: number;
  low_memory: number;
}

export interface HealthResponse {
  metrics: HealthMetric[];
  log: LogSummary | null;
  captured_at_ms: number;
}

export interface CleanupApp {
  package: string;
  name: string;
  risk: string;
  category: string;
  state: string | null;
  enabled: number | null;
  eligible: boolean;
  blocked: string | null;
}

export interface CleanupResponse {
  apps: CleanupApp[];
  eligible: number;
  installed: number;
  scanned_at_ms: number;
  demo: boolean;
}

export interface PlanChange {
  package: string;
  name: string;
  risk: string;
  category: string;
  before: string;
}

export interface CleanupPlanResponse {
  plan_id: string;
  changes: PlanChange[];
  count: number;
  expires_in_s: number;
  note: string;
}

export interface BackupItem {
  id: string;
  created_at_ms: number;
  changes: number;
  packages: string[];
  device: string;
  available: boolean;
  demo: boolean;
}

export interface BackupsResponse {
  items: BackupItem[];
  latest_id: string | null;
}

export interface PairInfo {
  base_url: string;
  pair_url: string;
  token: string;
  lan: boolean;
  expires: string;
  /** The TV companion never returns a token here; the code is on the TV screen. */
  code_on?: string;
}

export interface ServerEvent {
  type: 'hello' | 'status' | 'job' | 'remote' | 'motif' | 'motif-design' | 'design';
  status?: Status;
  job?: Job;
  key?: string;
  at_ms?: number;
  server_time_ms?: number;
  thread_id?: string;
  delta?: string;
  message?: string;
  reply?: string;
  done?: boolean;
  error?: boolean;
  mode?: 'edit' | 'create';
  revision?: number;
}

export interface Connection {
  baseUrl: string;
  token: string;
  savedAt: number;
  /**
   * `bridge` talks to remotifd on the computer; `companion` talks straight to the TV's
   * launcher. Defaults to `bridge` for links made before the companion existed.
   */
  mode?: 'bridge' | 'companion';
}

export interface ApiErrorBody {
  error?: {
    code?: string;
    message?: string;
  };
}

export type ThemeChoice = 'system' | 'light' | 'dark';

export type Screen =
  | 'home'
  | 'remote'
  | 'cleanup'
  | 'library'
  | 'settings'
  | 'designs'
  | 'home-layout'
  | 'routines'
  | 'motif'
  | 'design-editor'
  | 'more';

// ---- Designs ---------------------------------------------------------------

export interface DesignVisual {
  background: string;
  text: string;
  muted: string;
  accent: string;
  fonts: string[];
  widgets: string[];
  screensaver: boolean;
  ambient?: string | null;
  entrance?: string | null;
}

export interface DesignMeta {
  id?: string;
  name?: string;
  designer?: string;
  version?: number;
  inspiration?: string;
  description?: string;
}

export interface DesignCatalogItem {
  id: string;
  meta: DesignMeta;
  visual: DesignVisual;
}

export interface DesignDiscovery {
  supported: boolean;
  installed: boolean;
  launcher_version: number;
  min_launcher_version: number;
  active: DesignMeta | null;
  built_in: string[];
  undo_available: boolean;
}

export interface DesignsResponse {
  design: DesignDiscovery;
  document: Record<string, unknown> | null;
  document_omitted?: boolean;
  catalog: DesignCatalogItem[];
  next_step?: string;
  demo: boolean;
  /** The TV companion's applied revision and storage path. */
  revision?: number;
  applied_source?: string;
  applied_path?: 'settings' | 'app' | string;
  draft_revision?: number;
  conflict?: boolean;
  settings_invalid?: boolean;
}

export interface DesignDocumentResponse {
  id: string;
  document: Record<string, unknown>;
}

export interface DesignPreviewResponse {
  plan_id: string;
  action: 'apply' | 'clear' | 'undo';
  design: DesignMeta | null;
  summary: {
    json_bytes?: number;
    surfaces?: Record<string, { widgets: number; types: string[] }>;
    fonts?: string[];
    motion?: { entrance?: string; focus?: string; ambient?: string };
    sources?: string[];
  };
  active_before: DesignMeta | null;
  screensaver_after: string | null;
  expires_in_s: number;
  note: string;
}

// ---- Live Home -------------------------------------------------------------

export interface HomeResponse {
  installed: boolean;
  launcher_version_code: number;
  layout: HomeLayout | null;
  raw_layout: string | null;
  screensaver: string | null;
  supported_layout: Record<string, unknown>;
  capabilities: string[];
  undo_available: boolean;
  demo: boolean;
}

export interface HomeLayout {
  dock?: string[];
  homeColor?: string;
  backdropSource?: string;
  backdropColor?: string;
  showQuote?: boolean;
  quote?: string;
  quoteBy?: string;
  showClock?: boolean;
  weather?: {
    enabled: boolean;
    latitude: number;
    longitude: number;
    place: string;
    units: 'celsius' | 'fahrenheit';
  };
  cards?: Array<{
    id: string;
    title: string;
    text: string;
    background?: string;
    color?: string;
  }>;
}

export interface HomePreviewResponse {
  plan_id: string;
  action: 'apply' | 'undo';
  layout: HomeLayout;
  expires_in_s: number;
  undo_available: boolean;
  note: string;
}

// ---- Routines --------------------------------------------------------------

export interface RoutinesResponse {
  animation: {
    window: string | null;
    transition: string | null;
    animator: string | null;
    scale: string | null;
    options: string[];
  };
  screensaver: {
    enabled: string | null;
    components: string | null;
    remotif: boolean;
  };
  animation_undo: boolean;
  screensaver_undo: boolean;
  demo: boolean;
}

export interface RoutinePreviewResponse {
  plan_id: string;
  before: string[];
  after: string[];
  expires_in_s: number;
  note: string;
}

// ---- Motif -----------------------------------------------------------------

export interface MotifModel {
  key: string;
  name: string;
  connection: string | null;
  eligible: boolean;
  paid: boolean;
  declared: boolean;
  reason: string;
  host_tools: boolean;
}

export interface MotifProvider {
  id: string;
  label: string;
  models: MotifModel[];
}

export interface MotifModelsResponse {
  available: boolean;
  paid: boolean;
  providers: MotifProvider[];
  notices: string[];
  text_only: boolean;
  checked_at_ms: number;
}

export interface MotifMessage {
  role: 'user' | 'assistant';
  text: string;
  at_ms: number;
  model?: string | null;
}

export interface MotifThread {
  id: string;
  title: string;
  created_at_ms: number;
  updated_at_ms: number;
  settled: boolean;
  model?: { key: string; name: string; provider: string } | null;
  messages: MotifMessage[];
}

export interface MotifThreadSummary {
  id: string;
  title: string;
  created_at_ms: number;
  updated_at_ms: number;
  settled: boolean;
  messages: number;
  model?: { key: string; name: string; provider: string } | null;
  preview?: string | null;
}

export interface MotifThreadsResponse {
  threads: MotifThreadSummary[];
}

export interface MotifThreadResponse {
  thread: MotifThread;
}

// ---- Motif design authoring -------------------------------------------------

export type MotifDesignMode = 'edit' | 'create';

export interface MotifDesignInput {
  text: string;
  model_key: string;
  allow_paid?: boolean;
}

/** The validated job result of `POST /motif/designs/{edit,create}`. */
export interface MotifDesignResult {
  mode: MotifDesignMode;
  plan_id: string;
  action: 'apply' | 'clear' | 'undo';
  design: DesignMeta | null;
  summary: DesignPreviewResponse['summary'];
  active_before: DesignMeta | null;
  screensaver_after: string | null;
  expires_in_s: number;
  note: string;
  /** The generated document, already validated against the TV. */
  document: Record<string, unknown>;
  validated: boolean;
  /** Present for a create: the new id/name to save in Designs. */
  created_id?: string;
  created_name?: string;
}

