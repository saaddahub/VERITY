import type { Latency } from "./network.ts";
// Generated from the Rust types by `cargo test` (ts-rs): do not copy them here.
import type { ActionInfo } from "./generated/ActionInfo.ts";
import type { Profile } from "./generated/Profile.ts";
import type { Mode } from "./generated/Mode.ts";
import type { Metric } from "./generated/Metric.ts";
import type { Verdict } from "./generated/Verdict.ts";
import type { RunMetrics } from "./generated/RunMetrics.ts";
import type { MetricResult } from "./generated/MetricResult.ts";
import type { Outcome } from "./generated/Outcome.ts";
export type { ActionInfo, Profile, Verdict, RunMetrics, MetricResult };
export type LabMode = Mode;
export type LabMetric = Metric;
/** A finished experiment's stored result: the outcome plus when and by which version. */
export type LabOutcome = Outcome & { finished_utc?: string; version?: string };
// The app's only door to the service. Inside Tauri it calls the Rust commands;
// in a plain browser (design preview only) it serves recorded sample data.

export type Mark = "ok" | "look" | "fix" | "none";

export interface Gpu {
  name: string;
  vendor: string;
  vendor_id: number;
  dedicated_vram_bytes: number;
}
export interface Display {
  device: string;
  width: number;
  height: number;
  current_hz: number;
  max_hz: number;
}
export interface SystemInfo {
  windows: {
    major: number;
    build: number;
    ubr: number;
    display_version: string | null;
  };
  cpu: {
    model: string;
    logical: { kind: "performance" | "efficiency" | "uniform" }[];
  };
  gpus: Gpu[];
  displays: Display[];
  power: {
    ac_online: boolean | null;
    battery_present: boolean;
    charging: boolean;
    battery_percent: number | null;
  };
  power_scheme: { guid: string; name: string | null };
}
export interface HitchGroup {
  start_qpc: number;
  end_qpc: number;
  hitches: number;
  worst_ms: number;
}
export interface Summary {
  exe: string;
  pid: number;
  capture_s: number;
  warmup_excluded_s: number;
  total_frames: number;
  stats: {
    frame_count: number;
    duration_s: number;
    avg_fps: number;
    low_1pct_fps: number;
    low_01pct_fps: number;
    pacing_spread_ms: number;
    hitch_groups: HitchGroup[];
    hitch_rate_per_min: number;
    /** Seconds the game showed nothing new (minimised or in the background), left out. */
    paused_s?: number;
  };
  gpu_adapter: string | null;
  capture_gaps: { qpc: number; duration_ticks: number }[];
  overhead_cpu_pct: number;
  overhead_budget_pct: number;
}
/** Stutter count and worst frame, carried by list rows and full sessions alike. */
export interface Hitches {
  count: number;
  worst_ms: number;
}
/** A `sessions_list` row: the summary without the lists that grow with the session. */
export interface SessionRow {
  id: number;
  started_utc: string;
  frame_chunks: number;
  hitches: Hitches;
  summary: Omit<Summary, "stats" | "capture_gaps"> & {
    stats: Omit<Summary["stats"], "hitch_groups">;
  };
}
/** One session in full (`session_get`). */
export interface Session extends SessionRow {
  summary: Summary;
}
export interface Trace {
  qpc: number[];
  ms: (number | null)[];
}
export interface GpuApp {
  pid: number;
  name: string;
  gpu_pct: number;
}
export interface GameRef {
  id: number | null;
  name: string;
  exe: string;
}
export type SessionState =
  | { state: "idle"; enabled: boolean }
  | {
      state: "arming";
      enabled: boolean;
      game: GameRef;
      proc: { pid: number };
      frames?: number;
    }
  | {
      state: "active";
      enabled: boolean;
      game: GameRef;
      proc: { pid: number };
      frames?: number;
      exited_at: number | null;
    };
export interface Notice {
  id: number;
  kind: "info" | "session_end" | "ask_game";
  text: string;
  session_id?: number;
  exe?: string;
}
export interface SessionStatus {
  status: SessionState;
  notices: Notice[];
  capabilities: string[];
}
export interface Game {
  id: number;
  name: string;
  exe_path: string;
  source:
    | "steam"
    | "epic"
    | "gog"
    | "xbox"
    | "ea"
    | "ubisoft"
    | "battlenet"
    | "riot"
    | "rockstar"
    | "amazon"
    | "pc"
    | "manual";
  launcher_id: string | null;
}
export interface Cause {
  kind: string;
  subject: string;
  label: "likely" | "possible";
  k: number;
  n: number;
  lift: number;
  p: number;
  excess_share: number;
  remedy: { type: string; id: string };
  /** The same pair over this game's recent sessions. */
  pooled?: Pooled;
  /** The same pair over this PC's recent sessions, all games. */
  pooled_machine?: Pooled;
}
export interface Pooled {
  sessions: number;
  k: number;
  n: number;
  lift: number;
  p: number;
  label: "likely" | "possible" | "";
}
/** A cause that stopped coinciding with stutter (Frame Story step 7). */
export interface FixedCause {
  kind: string;
  subject: string;
  sessions_after: number;
  before_rate: number;
  after_rate: number;
  remedy: { type: string; id: string };
}
export interface StoryEvent {
  qpc: number;
  duration_ticks: number;
  kind: string;
  subject: string;
  magnitude: number;
}
export interface Story {
  hitch_groups: number;
  hitch_rate_per_min: number;
  causes: Cause[];
  unexplained: { in_game_cpu: number; in_game_gpu: number; unknown: number };
  capture_mode: string;
  caveats: string[];
  groups: {
    start_qpc: number;
    end_qpc: number;
    worst_ms: number;
    excess_ms: number;
    class: string;
  }[];
  pairs_tested: number;
  fixed: FixedCause[];
}
export interface StoryData {
  session_id: number;
  story: Story;
  events: StoryEvent[];
  events_truncated: boolean;
  qpc_freq: number;
}
/* ---------- Storage (docs/14-storage.md) ---------- */
export interface Drive {
  root: string;
  total: number;
  free: number;
}
export interface ScanSummary {
  root: string;
  counted: number;
  files: number;
  unreadable_folders: number;
  drive_total: number;
  drive_used: number;
  not_visible: number;
  seconds: number;
  cancelled: boolean;
}
export interface ScanProgress {
  dirs: number;
  files: number;
  bytes: number;
  done: boolean;
}
export interface StorageItem {
  id: number;
  name: string;
  path: string;
  is_dir: boolean;
  bytes: number;
  files: number;
  /** Newest change inside, FILETIME. */
  newest: number;
  unreadable: boolean;
  online_only: boolean;
  link: boolean;
  deletable: boolean;
}
export interface Folder {
  id: number;
  path: string;
  bytes: number;
  files: number;
  crumbs: { id: number; name: string }[];
  items: StorageItem[];
  more: { count: number; bytes: number };
}
export interface TypeGroup {
  group: string;
  bytes: number;
  files: number;
}
export interface DupGroup {
  size: number;
  wasted: number;
  items: StorageItem[];
}
export interface Suggestion {
  id: string;
  title: string;
  detail: string;
  kind: "delete" | "empty_recycle_bin";
  bytes: number;
  items: { path: string; bytes: number; modified: number; is_dir: boolean }[];
}
/** One entry of the junk catalog (crates/verity-storage/src/junk.rs). */
export interface JunkCategory {
  id: string;
  title: string;
  detail: string;
  runs: "app" | "service";
  preselected: boolean;
  /** Measuring takes minutes on some PCs. */
  slow: boolean;
}
export interface JunkResult {
  id: string;
  bytes?: number;
  error?: string;
}
export interface DeleteResult {
  deleted: string[];
  kept: { path: string; reason: string }[];
  freed: number;
}
export interface Disk {
  model: string;
  media: "SSD" | "HDD" | "SCM" | "Unknown";
  health: "Healthy" | "Warning" | "Unhealthy" | "Unknown";
  size: number;
  wear: number | null;
  temperature: number | null;
  temperature_max: number | null;
  read_errors: number | null;
  write_errors: number | null;
  power_on_hours: number | null;
}
export interface Health {
  disks: Disk[];
  volumes: {
    letter: string;
    file_system: string;
    size: number;
    free: number;
  }[];
}

/* ---------- Changes (docs/05-actions.md) ---------- */
export interface JournalRow {
  id: number;
  txn_id: string;
  action_id: string;
  scope: "session" | "persistent";
  executor: "service" | "agent";
  params: unknown;
  snapshot: unknown;
  owner: string;
  state: "pending" | "applied" | "reverted" | "revert_failed" | "superseded";
  created_utc: string;
  applied_utc: string | null;
  reverted_utc: string | null;
  error: string | null;
}
export interface StartupItem {
  name: string;
  place: "run" | "startup_folder";
  enabled: boolean;
}
export interface Plan {
  change: string | null;
  not_applicable?: string;
}
export type ApplyResult =
  | { status: "applied"; id: number }
  | { status: "needs_consent"; reason: string };

/** Doctor (docs/04-doctor.md): `doctor.run`'s reply. */
export type Severity = "critical" | "high" | "medium" | "info";
export interface Evidence {
  name: string;
  value: number | string;
  unit: string;
}
export interface Finding {
  rule_id: string;
  kind: "static" | "session";
  severity: Severity;
  confidence: "high" | "medium" | "low";
  title: string;
  evidence: Evidence[];
  explanation: string;
  remedy: {
    kind: "action" | "guide" | "lab_suggestion" | "none";
    actions: { id: string; params: Record<string, unknown> }[];
    steps: string[];
  };
}
export interface DoctorReport {
  schema: number;
  session_id: number | null;
  rules_checked: string[];
  findings: Finding[];
  /** Session findings gone for 3 or more sessions. */
  verified_fixed: FixedFinding[];
}
export interface FixedFinding {
  rule_id: string;
  title: string;
  before: Evidence[];
  last_seen_session: number;
  sessions_since: number;
}

export type ServiceState =
  | { state: "running" }
  | { state: "stopped" }
  | { state: "missing" }
  | { state: "error"; message: string };

const inTauri =
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

async function invoke<T>(
  cmd: string,
  args?: Record<string, unknown>,
): Promise<T> {
  if (inTauri) {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<T>(cmd, args);
  }
  const { preview } = await import("./preview.ts");
  return preview<T>(cmd, args);
}

export const api = {
  isPreview: !inTauri,
  serviceStatus: () => invoke<ServiceState>("service_status"),
  serviceSetup: (install: boolean) =>
    invoke<void>("service_setup", { install }),
  restartElevated: () => invoke<void>("restart_elevated"),
  systemInfo: () => invoke<SystemInfo>("system_info"),
  gpuApps: () => invoke<GpuApp[]>("gpu_apps"),
  record: (pid: number, durationS: number | null) =>
    invoke<{ id: number }>("record", { pid, durationS }),
  sessions: () => invoke<SessionRow[]>("sessions_list"),
  session: (id: number) => invoke<Session>("session_get", { id }),
  trace: (id: number, chunks: number) =>
    invoke<Trace>("session_trace", { id, chunks }),
  exportCsv: (id: number, chunks: number) =>
    invoke<string>("export_csv", { id, chunks }),
  sessionStatus: (since: number) =>
    invoke<SessionStatus>("session_status", { since }),
  sessionEnable: (on: boolean) =>
    invoke<SessionStatus>("session_enable", { on }),
  sessionStop: () => invoke<SessionStatus>("session_stop"),
  sessionPanic: () => invoke<SessionStatus>("session_panic"),
  games: () => invoke<Game[]>("games_list"),
  gamesScan: () => invoke<Game[]>("games_scan"),
  gamesAdd: (exePath: string) =>
    invoke<{ id: number }>("games_add", { exePath }),
  gamesRemove: (id: number) => invoke<unknown>("games_remove", { id }),
  gamesAnswer: (exe: string, answer: "game" | "not_game" | "never") =>
    invoke<unknown>("games_answer", { exe, answer }),
  story: (id: number) => invoke<StoryData>("story_get", { id }),
  doctor: (sessionId?: number) =>
    invoke<DoctorReport>("doctor_run", { sessionId: sessionId ?? null }),
  storyExport: (id: number) => invoke<string>("story_export", { id }),
  coverArt,
  sessionThumb,
};

/** A session's frame time in 96 columns (fastest and slowest frame each). */
export interface Thumb {
  lo: (number | null)[];
  hi: (number | null)[];
}
const thumbCache = new Map<number, Promise<Thumb | null>>();

/** Cached per session: a recording never changes once saved. */
function sessionThumb(id: number, chunks: number): Promise<Thumb | null> {
  let hit = thumbCache.get(id);
  if (!hit) {
    hit = invoke<Thumb>("session_thumb", { id, chunks }).catch(() => null);
    thumbCache.set(id, hit);
  }
  return hit;
}

export type ArtKind = "capsule" | "hero" | "logo" | "header";
const artCache = new Map<string, Promise<string | null>>();

/** A Steam game's cached art as an object URL, or null when Steam has none
 *  (and always in the browser preview, which has no access to Steam's cache). */
function coverArt(appid: string, kind: ArtKind): Promise<string | null> {
  const key = `${appid}/${kind}`;
  let hit = artCache.get(key);
  if (!hit) {
    hit = inTauri
      ? import("@tauri-apps/api/core")
          .then(({ invoke }) =>
            invoke<ArrayBuffer>("cover_art", { appid, kind }),
          )
          .then((buf) => URL.createObjectURL(new Blob([buf])))
          .catch(() => null)
      : Promise.resolve(null);
    artCache.set(key, hit);
  }
  return hit;
}

/** Changes: per-user actions run in the app as the user; the journal lives in the service. */
/** Which session actions run during a game session (docs/06-session-mode.md). */

export const changes = {
  /** The default profile, used by every game without its own. */
  profile: () =>
    invoke<{ profile: Profile; stored?: boolean }>("profile_get", {
      gameId: null,
    }),
  setProfile: (profile: Profile) =>
    invoke<{ profile: Profile; warnings: string[] }>("profile_set", {
      gameId: null,
      profile,
    }),
  catalog: () => invoke<ActionInfo[]>("changes_catalog"),
  list: () => invoke<JournalRow[]>("changes_list"),
  startupItems: () => invoke<StartupItem[]>("changes_startup_items"),
  plan: (id: string, params: Record<string, unknown> = {}) =>
    invoke<Plan>("changes_plan", { id, params }),
  apply: (
    id: string,
    params: Record<string, unknown> = {},
    proceedWithout = false,
  ) => invoke<ApplyResult>("changes_apply", { id, params, proceedWithout }),
  revert: (id: number) => invoke<unknown>("changes_revert", { id }),
  undoAll: () => invoke<unknown>("changes_undo_all"),
};

/** The Lab (docs/08-lab.md). Shapes follow verity-lab's serde output. */
export interface LabRun {
  block: number;
  arm: "A" | "B";
  valid: boolean;
  invalid_reason: string | null;
  metrics: RunMetrics | null;
  session_id: number | null;
}
export type LabStep =
  | { kind: "practice"; text: string }
  | {
      kind: "run";
      index: number;
      total: number;
      block: number;
      arm: "A" | "B";
      change_on: boolean;
      repeat_reason: string | null;
      text: string;
    }
  /** Long-form: Start sets the PC up for the next arm, or a restart comes first. */
  | { kind: "switch" | "restart"; text: string }
  | { kind: "done" | "aborted" | "analyzing" };
export interface Experiment {
  id: number;
  game_id: number;
  name: string;
  action_id: string;
  status: "created" | "running" | "done" | "aborted";
  created_utc: string;
  protocol: {
    plan: {
      mode: LabMode;
      blocks: number;
      seed: number;
      threshold: number;
      primary: LabMetric;
    };
    kind: "guided" | "benchmark";
    scene: string;
    warmup_s: number;
    measure_s: number;
    settle_s: number;
  };
  runs: LabRun[];
  planned_runs: number;
  step: LabStep;
  running: {
    phase: "practice" | "settling" | "warmup" | "measuring";
    elapsed_s: number;
    total_s: number;
  } | null;
  last:
    | { error: string }
    | { practice: true }
    | {
        valid: boolean;
        reason: string | null;
        metrics: RunMetrics;
        session_id: number | null;
      }
    | null;
  result: LabOutcome | null;
}
export interface ExperimentRow {
  id: number;
  game_id: number;
  game: string | null;
  name: string;
  action_id: string;
  mode: LabMode | null;
  scene: string | null;
  status: Experiment["status"];
  verdict: Verdict | null;
  created_utc: string;
}
export interface NewExperiment {
  game_id: number;
  action_id?: string;
  manual?: string;
  mode: LabMode;
  protocol: "guided" | "benchmark";
  scene: string;
}
const labCall = <T>(method: string, params: Record<string, unknown> = {}) =>
  invoke<T>("lab_call", { method, params });
/** First run (docs/10-ui.md): done, and the Session Mode consent answer. */
export const firstRun = {
  get: () => labCall<{ done: boolean; consent: string | null }>("firstrun.get"),
  consent: (accept: boolean) =>
    labCall<SessionStatus>("firstrun.consent", { accept }),
  finish: () => labCall<{ done: boolean }>("firstrun.finish"),
};
export const lab = {
  list: () => labCall<ExperimentRow[]>("lab.list"),
  get: (id: number) => labCall<Experiment>("lab.get", { id }),
  create: (e: NewExperiment) => labCall<Experiment>("lab.new", { ...e }),
  start: (id: number) =>
    labCall<{ started: boolean; practice: boolean }>("lab.start", { id }),
  abort: (id: number) => labCall<Experiment>("lab.abort", { id }),
  keep: (id: number) => labCall<{ kept: string }>("lab.keep", { id }),
  plan: (game_id: number, scene: string) =>
    labCall<{ calibration_id: number | null; blocks: number | null }>(
      "lab.plan",
      { game_id, scene },
    ),
};

/** The Settings screen's app-side parts; the rest goes through the service. */
export interface SettingsFile {
  verity_settings: 1;
  profile: Profile;
  rules: Rule[];
}
/** A newer signed release of Verity. */
export interface Update {
  version: string;
  notes: string | null;
}
const AUTO_UPDATE = "verity.autoUpdate";
/** Updates come from GitHub Releases, checked by the app only and only when
 * the user asks or has turned on the check at start (docs/09-safety.md, 3). */
export const updates = {
  check: (): Promise<Update | null> =>
    inTauri ? invoke<Update | null>("update_check") : Promise.resolve(null),
  /** Closes Verity and runs the signed installer. */
  install: () => invoke<void>("update_install"),
  auto: () => localStorage.getItem(AUTO_UPDATE) === "1",
  setAuto: (on: boolean) => localStorage.setItem(AUTO_UPDATE, on ? "1" : "0"),
};

export const settings = {
  startup: () => invoke<boolean>("startup_get"),
  setStartup: (on: boolean) => invoke<boolean>("startup_set", { on }),
  /** Writes Downloads\verity-settings.json and returns its path. */
  exportFile: () => invoke<string>("settings_export"),
  readFile: (path: string) => invoke<SettingsFile>("settings_read", { path }),
  /** Asks the user for a settings file; null when they cancel. */
  pickFile: async (): Promise<string | null> => {
    if (!inTauri) return "D:\\Downloads\\verity-settings.json";
    const { open } = await import("@tauri-apps/plugin-dialog");
    return open({
      multiple: false,
      filters: [{ name: "Verity settings", extensions: ["json"] }],
    });
  },
};

/** Process rules (docs/12-process-rules.md). */
export type Priority = "idle" | "below_normal" | "normal" | "above_normal";
export type MemoryPriority =
  "very_low" | "low" | "medium" | "below_normal" | "normal";
export type RuleCpu =
  | { kind: "none" }
  | { kind: "cpu_sets"; ids: number[] }
  | { kind: "preset"; name: string };
export interface Rule {
  id: number;
  enabled: boolean;
  exe: string;
  cpu: RuleCpu;
  priority: Priority | null;
  efficiency: boolean | null;
  memory_priority: MemoryPriority | null;
}
export interface RuleItem {
  rule: Rule;
  /** Running processes the rule changed now. */
  applied: number;
  paused: string | null;
}
export interface LogicalCpu {
  set_id: number;
  group: number;
  index: number;
  core: number;
  llc: number;
  efficiency_class: number;
}
export interface CpuPreset {
  id: string;
  name: string;
  what: string;
  set_ids: number[];
}
export interface Topology {
  logical: number;
  cores: number;
  efficiency_classes: number;
  l3_domains: number;
  presets: CpuPreset[];
  cpus: LogicalCpu[];
}
export interface LiveProcess {
  pid: number;
  name: string;
  cpu_pct: number | null;
  priority: Priority | "high" | "realtime";
  rule: number | null;
  cpu_sets: number[] | null;
  excluded: string | null;
}

export const processes = {
  topology: () => invoke<Topology>("topology_get"),
  live: () =>
    invoke<{ processes: LiveProcess[]; logical: number }>("processes_live"),
  rules: () => invoke<RuleItem[]>("rules_list"),
  setRule: (rule: Rule) => invoke<{ id: number }>("rules_set", { rule }),
  enableRule: (id: number, on: boolean) =>
    invoke<RuleItem[]>("rules_enable", { id, on }),
  deleteRule: (id: number) => invoke<RuleItem[]>("rules_delete", { id }),
};

/** Per-app network use (docs/13-network.md). Rates in bytes per second. */
export interface NetApp {
  name: string;
  up_bps: number;
  down_bps: number;
  up_total: number;
  down_total: number;
}
export interface NetLive {
  apps: NetApp[];
  since_s: number;
  lost_events: number;
}
export const network = {
  live: () => invoke<NetLive>("net_live"),
  /** Router latency over about 10 s. */
  test: () => invoke<Latency>("net_test"),
};

export interface AvProduct {
  name: string;
  state: "on" | "off" | "snoozed" | "expired" | "unknown";
  up_to_date: boolean;
}

export interface SecurityStatus {
  products: AvProduct[];
  /** Defender is the active antivirus, so Verity can start its scans. */
  can_scan: boolean;
  defender: {
    mode: string;
    real_time: boolean;
    signature_age_days: number | null;
    quick_scan_days: number | null;
    full_scan_days: number | null;
  } | null;
  /** Game sessions of the last 30 days during which Defender scanned (Frame Story). */
  game_scans: {
    session_id: number;
    started_utc: string;
    game: string | null;
  }[];
}

export interface Threat {
  name: string;
  severity: string;
  /** Defender's own word for what it did. */
  status: string;
}

export interface ScanStatus {
  state: "idle" | "running" | "done" | "failed";
  kind: "quick" | "full" | "custom" | null;
  /** A custom scan's file or folder name, for display only. */
  target?: string;
  elapsed_s: number | null;
  result: number | null;
  error: string | null;
  threats: Threat[];
}

/** Protection status and Defender scans, through the service (docs/15-malware-scan.md). */
export const security = {
  status: () => invoke<SecurityStatus>("security_status"),
  scan: (kind: "quick" | "full") => invoke<ScanStatus>("scan_start", { kind }),
  scanStatus: () => invoke<ScanStatus>("scan_status"),
  updateSignatures: () => invoke<{ result: number }>("signatures_update"),
  openWindowsSecurity: () => invoke<void>("security_open"),
  /** Asks the user for a file or folder; null when they cancel. */
  pick: async (directory: boolean): Promise<string | null> => {
    if (!inTauri)
      return directory ? "D:\\Downloads" : "D:\\Downloads\\setup.exe";
    const { open } = await import("@tauri-apps/plugin-dialog");
    return open({
      directory,
      multiple: false,
      title: directory ? "Folder to scan" : "File to scan",
    });
  },
  /** Scans a picked file or folder in the app, never through the service. */
  scanPath: (path: string) => invoke<CustomScan>("scan_path", { path }),
};

export interface CustomScan {
  result: number;
  threats: Threat[];
  elapsed_s: number;
}

/** Listens to a Tauri event; in the browser preview nothing is ever sent. */
async function listen<T>(
  event: string,
  cb: (payload: T) => void,
): Promise<() => void> {
  if (!inTauri) return () => {};
  const { listen } = await import("@tauri-apps/api/event");
  return listen<T>(event, (e) => cb(e.payload));
}

/** Storage runs in the app under the user's account; only health asks the service. */
export const storage = {
  drives: () => invoke<Drive[]>("storage_drives"),
  scan: (root: string) => invoke<ScanSummary>("storage_scan", { root }),
  cancel: () => invoke<void>("storage_cancel"),
  children: (id: number) => invoke<Folder>("storage_children", { id }),
  largest: () => invoke<StorageItem[]>("storage_largest"),
  types: () => invoke<TypeGroup[]>("storage_types"),
  duplicates: () => invoke<DupGroup[]>("storage_duplicates"),
  suggestions: () => invoke<Suggestion[]>("storage_suggestions"),
  remove: (paths: string[]) =>
    invoke<DeleteResult>("storage_delete", { paths }),
  emptyRecycleBin: () => invoke<void>("storage_empty_recycle_bin"),
  junkCatalog: () => invoke<JunkCategory[]>("storage_junk_catalog"),
  junkMeasure: (ids: string[]) =>
    invoke<JunkResult[]>("storage_junk_measure", { ids }),
  junkClean: (ids: string[]) =>
    invoke<JunkResult[]>("storage_junk_clean", { ids }),
  health: () => invoke<Health>("storage_health"),
  optimize: (drive: string) =>
    invoke<{ drive: string; result: number }>("storage_optimize", { drive }),
  onProgress: (cb: (p: ScanProgress) => void) =>
    listen<ScanProgress>("storage-progress", cb),
  onDupesProgress: (cb: (p: { done: number; total: number }) => void) =>
    listen("storage-dupes-progress", cb),
};
