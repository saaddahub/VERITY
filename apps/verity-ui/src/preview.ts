// Sample data for previewing the UI in a browser, outside Tauri. The numbers are
// from real test recordings of the framegen tool on the development laptop.
// Never used inside the app.

import type {
  Experiment,
  LabRun,
  Folder,
  Game,
  JunkCategory,
  NetLive,
  LiveProcess,
  RuleItem,
  Topology,
  Health,
  ScanSummary,
  Session,
  SessionRow,
  SessionStatus,
  StorageItem,
  StoryData,
  Suggestion,
  SystemInfo,
  Trace,
} from "./api.ts";

const FREQ = 10_000_000;

function makeTrace(seconds: number, hitchAt: number[], seed: number): Trace {
  const qpc: number[] = [];
  const ms: number[] = [];
  let t = 1_580_000_000_000 + seed;
  let next = 0;
  for (let i = 0; i < seconds * 60; i++) {
    const s = i / 60;
    let f =
      16.667 + Math.sin(i * 1.7 + seed) * 0.05 + Math.cos(i * 0.31) * 0.04;
    if (next < hitchAt.length && s >= hitchAt[next]) {
      f = 66.7 + Math.sin(i) * 0.2;
      next++;
    }
    qpc.push(t);
    ms.push(f);
    t += Math.round((f / 1000) * FREQ);
  }
  return { qpc, ms };
}

const hitchSeconds = Array.from({ length: 20 }, (_, i) => 10 + i);
const traces: Record<number, Trace> = {
  4: makeTrace(35, hitchSeconds, 0),
  5: makeTrace(13, [], 7),
};

function groupsFor(trace: Trace) {
  return trace.ms.flatMap((m, i) =>
    m !== null && m > 40
      ? [
          {
            start_qpc: trace.qpc[i],
            end_qpc: trace.qpc[i] + Math.round((m / 1000) * FREQ),
            hitches: 1,
            worst_ms: m,
          },
        ]
      : [],
  );
}

const sessions: Session[] = (
  [
    {
      id: 5,
      started_utc: "2026-11-14T12:26:13Z",
      frame_chunks: 2,
      summary: {
        exe: "framegen.exe",
        pid: 15248,
        capture_s: 13.6,
        warmup_excluded_s: 5,
        total_frames: 767,
        stats: {
          frame_count: 472,
          duration_s: 7.87,
          avg_fps: 60.0,
          low_1pct_fps: 59.5,
          low_01pct_fps: 59.1,
          pacing_spread_ms: 0.08,
          hitch_groups: [],
          hitch_rate_per_min: 0,
        },
        gpu_adapter: "Intel(R) UHD Graphics",
        capture_gaps: [],
        overhead_cpu_pct: 0.181,
        overhead_budget_pct: 0.3,
      },
    },
    {
      id: 4,
      started_utc: "2026-11-14T12:25:35Z",
      frame_chunks: 4,
      summary: {
        exe: "framegen.exe",
        pid: 13672,
        capture_s: 35.7,
        warmup_excluded_s: 5,
        total_frames: 2026,
        stats: {
          frame_count: 1732,
          duration_s: 29.54,
          avg_fps: 58.63,
          low_1pct_fps: 15.0,
          low_01pct_fps: 14.97,
          pacing_spread_ms: 0.08,
          hitch_groups: groupsFor(traces[4]),
          hitch_rate_per_min: 40.6,
        },
        gpu_adapter: "Intel(R) UHD Graphics",
        capture_gaps: [],
        overhead_cpu_pct: 0.179,
        overhead_budget_pct: 0.3,
      },
    },
  ] satisfies Omit<Session, "hitches">[]
).map((s) => ({
  ...s,
  hitches: {
    count: s.summary.stats.hitch_groups.length,
    worst_ms: Math.max(
      0,
      ...s.summary.stats.hitch_groups.map((g) => g.worst_ms),
    ),
  },
}));

/** What `sessions_list` sends: no per-stutter or per-gap lists. */
function row(s: Session): SessionRow {
  const { capture_gaps: _gaps, stats, ...summary } = s.summary;
  const { hitch_groups: _groups, ...listStats } = stats;
  return { ...s, summary: { ...summary, stats: listStats } };
}

const system: SystemInfo = {
  windows: { major: 10, build: 26200, ubr: 9974, display_version: "25H2" },
  cpu: {
    model: "11th Gen Intel(R) Core(TM) i5-11400H @ 2.70GHz",
    logical: Array.from({ length: 12 }, () => ({ kind: "uniform" as const })),
  },
  gpus: [
    {
      name: "NVIDIA GeForce RTX 3050 Laptop GPU",
      vendor: "NVIDIA",
      vendor_id: 0x10de,
      dedicated_vram_bytes: 4_179_623_936,
    },
    {
      name: "Intel(R) UHD Graphics",
      vendor: "Intel",
      vendor_id: 0x8086,
      dedicated_vram_bytes: 134_217_728,
    },
  ],
  displays: [
    {
      device: "\\\\.\\DISPLAY1",
      width: 1920,
      height: 1080,
      current_hz: 144,
      max_hz: 144,
    },
  ],
  power: {
    ac_online: true,
    battery_present: true,
    charging: false,
    battery_percent: 80,
  },
  power_scheme: { guid: "6fecc5ae-f350-48a5-b669-b472cb895ccf", name: "Turbo" },
};

// Games the library scan found on the development laptop, plus framegen.
const games: Game[] = [
  {
    id: 5,
    name: "VALORANT",
    exe_path:
      "C:\\Riot Games\\VALORANT\\live\\ShooterGame\\Binaries\\Win64\\VALORANT-Win64-Shipping.exe",
    source: "riot",
    launcher_id: "valorant.live",
  },
  {
    id: 3,
    name: "BOMBANANA! Demo",
    exe_path:
      "C:\\Program Files (x86)\\Steam\\steamapps\\common\\BOMBANANA! Demo\\BOMBANANA.exe",
    source: "steam",
    launcher_id: "4747510",
  },
  {
    id: 4,
    name: "framegen",
    exe_path: "C:\\dev\\verity\\target\\debug\\framegen.exe",
    source: "manual",
    launcher_id: null,
  },
  {
    id: 1,
    name: "Forza Horizon 5",
    exe_path:
      "C:\\Program Files (x86)\\Steam\\steamapps\\common\\ForzaHorizon5\\ForzaHorizon5.exe",
    source: "steam",
    launcher_id: "1551360",
  },
  {
    id: 2,
    name: "RV There Yet?",
    exe_path:
      "C:\\Program Files (x86)\\Steam\\steamapps\\common\\Ride\\Ride\\Binaries\\Win64\\Ride-Win64-Shipping.exe",
    source: "steam",
    launcher_id: "3949040",
  },
];

let enabled = true;
const status = (): SessionStatus => ({
  status: { state: "idle", enabled },
  notices: [],
  capabilities: [],
});

/** Session 4's planted test: each stutter fired as a stress tool started. */
function storyFor(id: number): StoryData {
  const groups =
    sessions.find((s) => s.id === id)?.summary.stats.hitch_groups ?? [];
  const planted = id === 4;
  const events = planted
    ? groups.flatMap((g, i) => [
        {
          qpc: g.start_qpc - 400_000,
          duration_ticks: 0,
          kind: "proc_start",
          subject: "stress.exe",
          magnitude: 1,
        },
        {
          qpc: g.start_qpc - 300_000,
          duration_ticks: 2_500_000,
          kind: "cpu_burst",
          subject: "stress.exe",
          magnitude: 3.8 + (i % 3) * 0.1,
        },
      ])
    : [];
  return {
    session_id: id,
    events,
    events_truncated: false,
    qpc_freq: FREQ,
    story: {
      hitch_groups: groups.length,
      hitch_rate_per_min: planted ? 40.6 : 0,
      causes: planted
        ? [
            {
              kind: "proc_start",
              subject: "stress.exe",
              label: "likely",
              k: groups.length,
              n: groups.length,
              lift: 4.6,
              p: 1e-12,
              excess_share: 1,
              remedy: { type: "throttle", id: "background.process" },
              pooled: { sessions: 6, k: 41, n: 100, lift: 4.1, p: 1e-9, label: "likely" },
            },
            {
              kind: "cpu_burst",
              subject: "stress.exe",
              label: "likely",
              k: groups.length,
              n: groups.length,
              lift: 3.4,
              p: 1e-9,
              excess_share: 1,
              remedy: { type: "throttle", id: "background.process" },
            },
          ]
        : [],
      unexplained: { in_game_cpu: 0, in_game_gpu: 0, unknown: 0 },
      capture_mode: "standard",
      caveats: planted
        ? ["cpu_burst and gpu_other timing is sampled at 4 Hz"]
        : [],
      groups: groups.map((g) => ({
        start_qpc: g.start_qpc,
        end_qpc: g.end_qpc,
        worst_ms: g.worst_ms,
        excess_ms: g.worst_ms - 16.7,
        class: planted ? "cause" : "unknown",
      })),
      pairs_tested: planted ? 6 : 0,
      fixed: planted
        ? [
            {
              kind: "dpc",
              subject: "rtwlane.sys",
              sessions_after: 4,
              before_rate: 3.2,
              after_rate: 0.4,
              remedy: { type: "guide", id: "driver.network" },
            },
          ]
        : [],
    },
  };
}

/* Storage: the C: drive scan of the development laptop (tools/probes storage).
   Top-level folder sizes are real; file names below them are samples. */
const GB = 1024 ** 3;
const FT_DAY = 864_000_000_000;
const ftNow = (Date.now() + 11_644_473_600_000) * 10_000;
const item = (
  id: number,
  path: string,
  bytes: number,
  o: Partial<StorageItem> = {},
): StorageItem => ({
  id,
  name: path.split("\\").pop() ?? path,
  path,
  is_dir: true,
  bytes,
  files: Math.round(bytes / 400_000),
  newest: ftNow - 2 * FT_DAY,
  unreadable: false,
  online_only: false,
  link: false,
  deletable: true,
  ...o,
});
const drive = { root: "C:\\", total: 484_569_321_472, free: 109_058_310_144 };
const scan: ScanSummary = {
  root: "C:\\",
  counted: 323_290_000_000,
  files: 1_335_970,
  unreadable_folders: 144,
  drive_total: drive.total,
  drive_used: drive.total - drive.free,
  not_visible: drive.total - drive.free - 323_290_000_000,
  seconds: 14.4,
  cancelled: false,
};
const top: StorageItem[] = [
  item(1, "C:\\Users", 120.79e9, { deletable: false }),
  item(2, "C:\\Riot Games", 36.13e9),
  item(3, "C:\\Windows", 34.6e9, { deletable: false }),
  item(4, "C:\\Medal", 25.95e9),
  item(5, "C:\\ProgramData", 20.1e9, { deletable: false }),
  item(6, "C:\\Program Files", 18.18e9, { deletable: false }),
  item(7, "C:\\dev", 18.16e9),
  item(8, "C:\\Program Files (x86)", 17.44e9, { deletable: false }),
  item(9, "C:\\System Volume Information", 0, {
    unreadable: true,
    deletable: false,
    files: 0,
  }),
];
const largest: StorageItem[] = [
  item(20, "C:\\Users\\you\\Downloads\\sample-installer.iso", 5.6 * GB, {
    is_dir: false,
    files: 1,
    newest: ftNow - 120 * FT_DAY,
  }),
  item(21, "C:\\Medal\\Clips\\sample-clip-01.mp4", 3.9 * GB, {
    is_dir: false,
    files: 1,
    newest: ftNow - 40 * FT_DAY,
  }),
  item(22, "C:\\Medal\\Clips\\sample-clip-02.mp4", 2.2 * GB, {
    is_dir: false,
    files: 1,
    newest: ftNow - 9 * FT_DAY,
  }),
];
function folderFor(id: number): Folder {
  if (id === 0) {
    const shown = top.reduce((s, i) => s + i.bytes, 0);
    return {
      id: 0,
      path: "C:\\",
      bytes: scan.counted,
      files: scan.files,
      crumbs: [{ id: 0, name: "C:\\" }],
      items: top,
      more: { count: 31, bytes: scan.counted - shown },
    };
  }
  const f = top.find((i) => i.id === id) ?? top[0];
  return {
    id,
    path: f.path,
    bytes: f.bytes,
    files: f.files,
    crumbs: [
      { id: 0, name: "C:\\" },
      { id, name: f.name },
    ],
    items: [],
    more: { count: 0, bytes: 0 },
  };
}
const suggestions: Suggestion[] = [
  {
    id: "recycle_bin",
    title: "Recycle Bin",
    detail:
      "Deleted items are still taking space. Emptying it cannot be undone.",
    kind: "empty_recycle_bin",
    bytes: 3.1 * GB,
    items: [],
  },
  {
    id: "installers",
    title: "Installers in Downloads",
    detail: "Setup files are usually not needed once the app is installed.",
    kind: "delete",
    bytes: 5.6 * GB,
    items: [
      {
        path: "C:\\Users\\you\\Downloads\\sample-installer.iso",
        bytes: 5.6 * GB,
        modified: ftNow - 120 * FT_DAY,
        is_dir: false,
      },
    ],
  },
];
/* Junk sizes are the dev laptop's, from tools/probes cleanup (2026-11-24); browser is a sample. */
const MB = 1024 ** 2;
const junkSizes: Record<string, number> = {
  temp: 1.3 * MB,
  thumbnails: 164.2 * MB,
  browser: 412 * MB,
  internet: 4.4 * MB,
  shaders: 0.8 * MB,
  delivery: 16 * MB,
  error_reports: 0.8 * MB,
  memory_dumps: 0,
  minidumps: 0,
  setup_logs: 0,
  setup_temp: 0,
  upgrade_logs: 0.3 * MB,
  chkdsk: 0,
  updates: 190 * MB,
};
const junkCatalog: JunkCategory[] = [
  [
    "temp",
    "Temporary files",
    "Files apps left in your temp folder and not used for a week.",
    "app",
    true,
  ],
  [
    "thumbnails",
    "Thumbnail cache",
    "Picture previews File Explorer redraws when you next open a folder.",
    "app",
    true,
  ],
  [
    "browser",
    "Browser caches",
    "Saved copies of web pages in Chrome, Edge, Brave and Firefox. Close the browser first; open files are skipped. You stay signed in.",
    "app",
    true,
  ],
  [
    "internet",
    "Temporary internet files",
    "The older Windows web cache some apps still use.",
    "app",
    true,
  ],
  [
    "shaders",
    "DirectX shader cache",
    "Games rebuild these, so the first launch of each game can stutter for a while afterwards.",
    "app",
    false,
  ],
  [
    "delivery",
    "Delivery Optimization files",
    "Update pieces Windows keeps to share with other PCs.",
    "service",
    true,
  ],
  [
    "error_reports",
    "Error reports",
    "Crash reports already sent to, or never needed by, Microsoft.",
    "service",
    true,
  ],
  [
    "memory_dumps",
    "Crash memory dumps",
    "Large files Windows saved after a crash. Only useful to diagnose that crash.",
    "service",
    true,
  ],
  [
    "minidumps",
    "Crash minidumps",
    "Small crash records, only useful to diagnose an old crash.",
    "service",
    true,
  ],
  ["setup_logs", "Setup logs", "Logs left by Windows setup.", "service", true],
  [
    "setup_temp",
    "Temporary setup files",
    "Files installers left behind.",
    "service",
    true,
  ],
  [
    "upgrade_logs",
    "Upgrade logs",
    "Logs from past Windows upgrades.",
    "service",
    true,
  ],
  [
    "chkdsk",
    "Old disk-check fragments",
    "Pieces saved by old disk checks.",
    "service",
    true,
  ],
  [
    "updates",
    "Windows Update leftovers",
    "Old versions of updated Windows files. Afterwards, installed updates cannot be uninstalled. Checking can take a few minutes.",
    "service",
    false,
  ],
].map(([id, title, detail, runs, preselected]) => ({
  id: id as string,
  title: title as string,
  detail: detail as string,
  runs: runs as "app" | "service",
  preselected: preselected as boolean,
  slow: id === "updates",
}));
const health: Health = {
  disks: [
    {
      model: "NVMe Micron_2400_MTFDKBA512QFM",
      media: "SSD",
      health: "Healthy",
      size: 512_110_190_592,
      wear: null,
      temperature: null,
      temperature_max: null,
      read_errors: null,
      write_errors: null,
      power_on_hours: null,
    },
  ],
  volumes: [
    { letter: "C", file_system: "NTFS", size: drive.total, free: drive.free },
  ],
};

/* Changes: a real catalog subset and a journal shaped like one game session
   plus one change made in the app. Sample data, not this PC. */
const changeCatalog = [
  {
    id: "power.session_overlay",
    title: "Best performance power mode while you play",
    scope: "session",
    executor: "service",
    what: "Sets the Windows power mode to Best performance for the session, only while plugged in.",
    undo: "Your power mode is put back when the game closes.",
  },
  {
    id: "services.session_pause",
    title: "Pause Windows Search indexing while you play",
    scope: "session",
    executor: "service",
    risk: "medium",
    what: "Stops the Windows Search indexer for the session and starts it again afterwards. Its startup setting is never changed.",
    downside:
      "Search in Start and File Explorer may miss files changed during the session until the indexer catches up.",
  },
  {
    id: "sched.background_ecoqos",
    title: "Efficiency mode for background apps",
    scope: "session",
    executor: "service",
    what: "Marks background apps as efficiency-class (EcoQoS), the same as Task Manager's efficiency mode.",
    undo: "Each app is put back when the game closes, unless it changed the setting itself.",
  },
  {
    id: "gpu.preference",
    title: "Run a game on the high-performance GPU",
    scope: "persistent",
    executor: "agent",
  },
  {
    id: "display.max_refresh",
    title: "Highest refresh rate for the display",
    scope: "persistent",
    executor: "agent",
  },
  {
    id: "gamemode.enable",
    title: "Turn on Game Mode",
    scope: "persistent",
    executor: "agent",
  },
  {
    id: "dx.global_settings",
    title: "Optimizations for windowed games and variable refresh rate",
    scope: "persistent",
    executor: "agent",
  },
  {
    id: "startup.disable_item",
    title: "Stop a program starting with Windows",
    scope: "persistent",
    executor: "agent",
  },
].map((a) => ({
  risk: "low",
  needs_reboot: false,
  default_enabled: false,
  what: "",
  why: "",
  downside: "",
  undo: "",
  ...a,
}));
let profile = {
  version: 1,
  capture_mode: "standard",
  actions: {
    "power.session_overlay": { enabled: true },
    "sched.background_ecoqos": { enabled: true },
    "sched.background_cpusets": { enabled: true },
    "services.session_pause": { enabled: false },
  } as Record<string, { enabled: boolean }>,
  extra_exclusions: [] as string[],
  notes: "",
};
const journalRow = (
  id: number,
  txn: string,
  action_id: string,
  state: string,
  params: object,
  executor = "service",
) => ({
  id,
  txn_id: txn,
  action_id,
  scope: executor === "service" ? "session" : "persistent",
  executor,
  params,
  snapshot: {},
  owner: "",
  state,
  created_utc: "2026-11-26T09:41:00Z",
  applied_utc: null,
  reverted_utc: null,
  error: null,
});
const journal = [
  journalRow(1, "session-1", "power.session_overlay", "reverted", {}),
  ...[
    "chrome.exe",
    "Spotify.exe",
    "OneDrive.exe",
    "steamwebhelper.exe",
    "Code.exe",
  ].map((name, i) =>
    journalRow(
      2 + i,
      "session-1",
      "sched.background_ecoqos",
      i === 1 ? "superseded" : "reverted",
      { name },
    ),
  ),
  journalRow(9, "app-1", "gamemode.enable", "applied", {}, "agent"),
];

// `?security=defender` previews a PC where Defender is the active antivirus.
const defenderActive =
  typeof location !== "undefined" &&
  location.search.includes("security=defender");
const securityStatus = defenderActive
  ? {
      products: [
        { name: "Microsoft Defender Antivirus", state: "on", up_to_date: true },
      ],
      can_scan: true,
      defender: {
        mode: "Normal",
        real_time: true,
        signature_age_days: 0,
        quick_scan_days: 2,
        full_scan_days: 41,
      },
      game_scans: [],
    }
  : {
      products: [
        { name: "Bitdefender Antivirus", state: "on", up_to_date: true },
        {
          name: "Microsoft Defender Antivirus",
          state: "off",
          up_to_date: true,
        },
      ],
      can_scan: false,
      defender: {
        mode: "Not running",
        real_time: false,
        signature_age_days: null,
        quick_scan_days: null,
        full_scan_days: null,
      },
      game_scans: [
        {
          session_id: 4,
          started_utc: "2026-11-28T21:14:00Z",
          game: "Forza Horizon 5",
        },
      ],
    };
const scanDone = {
  state: "done",
  kind: "quick",
  elapsed_s: 312,
  result: 0,
  error: null,
  threats: [
    {
      name: "Virus:DOS/EICAR_Test_File",
      severity: "Severe",
      status: "Quarantined",
    },
  ],
};

/** The same shrinking the app's session_thumb does, so the preview draws real shapes. */
function thumbOf(ms: (number | null)[], cols = 96) {
  const lo: (number | null)[] = new Array(cols).fill(null);
  const hi: (number | null)[] = new Array(cols).fill(null);
  const total = ms.reduce<number>((a, m) => a + (m ?? 0), 0);
  let t = 0;
  for (const m of ms) {
    if (m === null) continue;
    const c = Math.min(cols - 1, Math.floor((t / total) * cols));
    lo[c] = lo[c] === null ? m : Math.min(lo[c] as number, m);
    hi[c] = hi[c] === null ? m : Math.max(hi[c] as number, m);
    t += m;
  }
  return { lo, hi };
}

/* Process rules on the dev laptop's layout: 6 cores, 12 threads, one L3. */
const topology: Topology = {
  logical: 12,
  cores: 6,
  efficiency_classes: 1,
  l3_domains: 1,
  presets: [
    {
      id: "one_thread_per_core",
      name: "One thread per core",
      what: "The first thread of each core, so no two of its threads share a core.",
      set_ids: [256, 258, 260, 262, 264, 266],
    },
  ],
  cpus: Array.from({ length: 12 }, (_, i) => ({
    set_id: 256 + i,
    group: 0,
    index: i,
    core: Math.floor(i / 2),
    llc: 0,
    efficiency_class: 0,
  })),
};
let rules: RuleItem[] = [
  {
    rule: {
      id: 1,
      enabled: true,
      exe: "blender.exe",
      cpu: { kind: "cpu_sets", ids: [264, 265, 266, 267] },
      priority: "below_normal",
      efficiency: null,
      memory_priority: null,
    },
    applied: 1,
    paused: null,
  },
  {
    rule: {
      id: 2,
      enabled: true,
      exe: "framegen.exe",
      cpu: { kind: "none" },
      priority: "above_normal",
      efficiency: null,
      memory_priority: null,
    },
    applied: 0,
    paused:
      "This is a game. Rules on games wait until the Lab can prove them; Verity opens no handle to it.",
  },
];
function liveProcs(): LiveProcess[] {
  const j = () => Math.round(Math.random() * 20) / 10;
  const p = (
    pid: number,
    name: string,
    cpu: number,
    o: Partial<LiveProcess> = {},
  ): LiveProcess => ({
    pid,
    name,
    cpu_pct: Math.max(0, Math.round((cpu + j()) * 10) / 10),
    priority: "normal",
    rule: null,
    cpu_sets: null,
    excluded: null,
    ...o,
  });
  return [
    p(14820, "blender.exe", 31.4, {
      priority: "below_normal",
      rule: 1,
      cpu_sets: [264, 265, 266, 267],
    }),
    p(9804, "chrome.exe", 6.2),
    p(1180, "dwm.exe", 2.9, {
      priority: "high",
      excluded: "a core part of Windows",
    }),
    p(7712, "Code.exe", 1.8),
    p(4620, "MsMpEng.exe", 1.1, { excluded: "a Windows service process" }),
    p(10412, "Discord.exe", 0.6),
    p(6028, "explorer.exe", 0.3),
    p(3316, "OneDrive.exe", 0.1, { priority: "below_normal" }),
  ];
}

const netStarted = Date.now();
function netLive(): NetLive {
  const since = Math.max(1, Math.round((Date.now() - netStarted) / 1000));
  const wob = (v: number) => Math.round(v * (0.8 + Math.random() * 0.4));
  const app = (name: string, up: number, down: number) => ({
    name,
    up_bps: wob(up),
    down_bps: wob(down),
    up_total: up * since,
    down_total: down * since,
  });
  return {
    apps: [
      app("steam.exe", 42_000, 6_800_000),
      app("chrome.exe", 18_000, 410_000),
      app("Discord.exe", 31_000, 52_000),
      app("OneDrive.exe", 120_000, 4_000),
      app("svchost.exe", 2_100, 9_500),
      app("System", 600, 1_200),
    ],
    since_s: since,
    lost_events: 0,
  };
}

/* Lab samples: one finished rigorous experiment, one waiting for its next run. */
const labRun = (
  block: number,
  arm: "A" | "B",
  low: number,
  valid = true,
): LabRun => ({
  block,
  arm,
  valid,
  invalid_reason: valid ? null : "the charger was plugged in or pulled out",
  metrics: {
    avg_fps: low * 1.42,
    low_1pct_fps: low,
    low_01pct_fps: low * 0.8,
    hitch_rate_per_min: 1.4,
    pacing_spread_ms: 2.1,
  },
  session_id: null,
});
const labPairs: [number, number][] = [
  [98.2, 106.1],
  [101.4, 108.9],
  [97.0, 104.2],
  [99.8, 109.3],
  [100.6, 107.0],
  [96.9, 105.5],
];
const labDiffs = labPairs.map(([a, b]) => (b - a) / a);
const labMean = labDiffs.reduce((s, d) => s + d, 0) / labDiffs.length;
const labDone: Experiment = {
  id: 2,
  game_id: 1,
  name: "Background apps on efficiency cores",
  action_id: "sched.background_cpusets",
  status: "done",
  created_utc: "2026-12-10T19:02:11Z",
  protocol: {
    plan: {
      mode: "rigorous",
      blocks: 6,
      seed: 9081726354,
      threshold: 0.03,
      primary: "low1pct_fps",
    },
    kind: "guided",
    scene: "Market loop",
    warmup_s: 30,
    measure_s: 90,
    settle_s: 10,
  },
  runs: [
    ...labPairs.flatMap(([a, b], i) => [labRun(i, "A", a), labRun(i, "B", b)]),
    labRun(3, "B", 90, false),
  ],
  planned_runs: 12,
  step: { kind: "done" },
  running: null,
  last: null,
  result: {
    analysis: {
      verdict: "improves",
      better: null,
      primary: {
        metric: "low1pct_fps",
        a_mean: 98.98,
        b_mean: 106.83,
        diffs: labDiffs,
        change: labMean,
        ci: [labMean - 0.011, labMean + 0.011],
        p: 0.031,
        higher_is_better: true,
      },
      guardrails: [
        {
          metric: "avg_fps",
          a_mean: 140.6,
          b_mean: 141.2,
          diffs: [],
          change: 0.004,
          ci: [-0.006, 0.014],
          p: 0.56,
          higher_is_better: true,
        },
        {
          metric: "hitch_rate",
          a_mean: 1.5,
          b_mean: 1.2,
          diffs: [],
          change: -0.2,
          ci: [-0.45, 0.05],
          p: 0.16,
          higher_is_better: false,
        },
      ],
      blocks: 6,
      more_blocks: null,
      guardrail_note: null,
    },
    noise: null,
    finished_utc: "2026-12-10T19:41:55Z",
    version: "0.1.0",
  },
};
const labActive: Experiment = {
  ...labDone,
  id: 3,
  name: "In-game overlay off",
  action_id: "manual",
  status: "running",
  created_utc: "2026-12-11T18:20:00Z",
  protocol: {
    ...labDone.protocol,
    plan: { ...labDone.protocol.plan, mode: "quick", blocks: 3 },
  },
  runs: [labRun(0, "B", 101), labRun(0, "A", 99)],
  planned_runs: 6,
  step: {
    kind: "run",
    index: 3,
    total: 6,
    block: 2,
    arm: "A",
    change_on: false,
    repeat_reason: null,
    text: "Run 3 of 6. Turn your change off (back to how it was). Press Start, switch to the game within 10 seconds and play your route.",
  },
  last: {
    valid: true,
    reason: null,
    metrics: labRun(0, "A", 99).metrics!,
    session_id: null,
  },
  result: null,
};
let labStarted: number | null = null;
function labPreview(args?: Record<string, unknown>): unknown {
  const method = String(args?.method);
  const params = (args?.params ?? {}) as Record<string, unknown>;
  const row = (e: Experiment) => ({
    id: e.id,
    game_id: e.game_id,
    game: games.find((g) => g.id === e.game_id)?.name ?? null,
    name: e.name,
    action_id: e.action_id,
    mode: e.protocol.plan.mode,
    scene: e.protocol.scene,
    status: e.status,
    verdict: e.result?.analysis.verdict ?? null,
    created_utc: e.created_utc,
  });
  if (method === "firstrun.get")
    return { done: !location.hash.startsWith("#welcome"), consent: null };
  if (method === "firstrun.consent")
    return { status: { state: "idle", enabled: params.accept }, notices: [] };
  if (method === "firstrun.finish") return { done: true };
  if (method === "lab.list") return [labActive, labDone].map(row);
  if (method === "lab.plan") return { calibration_id: null, blocks: null };
  if (method === "lab.start") {
    labStarted = Date.now();
    return { started: true, practice: false };
  }
  if (method === "lab.keep") return { kept: labDone.action_id };
  if (method === "lab.new")
    return {
      ...labActive,
      id: 4,
      status: "created",
      runs: [],
      step: {
        kind: "practice",
        text: "Practice run: press Start, switch to the game and play your route. It is not counted; it warms up the game and you.",
      },
    };
  if (Number(params.id) === 3) {
    const elapsed = labStarted ? (Date.now() - labStarted) / 1000 : null;
    if (elapsed !== null && elapsed < 130)
      return {
        ...labActive,
        running: {
          phase:
            elapsed < 10 ? "settling" : elapsed < 40 ? "warmup" : "measuring",
          elapsed_s: elapsed,
          total_s: 130,
        },
      };
    return labActive;
  }
  return labDone;
}

export async function preview<T>(
  cmd: string,
  args?: Record<string, unknown>,
): Promise<T> {
  await new Promise((r) => setTimeout(r, 120));
  const id = Number(args?.id);
  const answers: Record<string, unknown> = {
    service_status: { state: "running" },
    system_info: system,
    sessions_list: sessions.map(row),
    session_get: sessions.find((s) => s.id === id),
    session_trace: traces[id],
    session_thumb: traces[id] && thumbOf(traces[id].ms),
    gpu_apps: [
      { pid: 21260, name: "framegen.exe", gpu_pct: 35.1 },
      { pid: 9804, name: "chrome.exe", gpu_pct: 4.2 },
    ],
    export_csv: `C:\\Users\\you\\Downloads\\verity-session-${id}.csv`,
    games_list: games,
    games_scan: games,
    story_export: `C:\\Users\\you\\Downloads\\verity-frame-story-${id}.html`,
    storage_drives: [drive],
    storage_scan: scan,
    storage_largest: largest,
    storage_types: [
      { group: "Game data", bytes: 61.2e9, files: 18_402 },
      { group: "System and app data", bytes: 58.7e9, files: 612_330 },
      { group: "Videos", bytes: 44.9e9, files: 312 },
      { group: "Programs and installers", bytes: 31.0e9, files: 9_840 },
      { group: "Other", bytes: 127.5e9, files: 695_086 },
    ],
    storage_duplicates: [],
    storage_suggestions: suggestions,
    storage_health: health,
    security_status: securityStatus,
    scan_path: { result: 0, threats: [], elapsed_s: 3 },
    scan_status: defenderActive
      ? scanDone
      : {
          state: "idle",
          kind: null,
          elapsed_s: null,
          result: null,
          error: null,
          threats: [],
        },
    changes_catalog: changeCatalog,
    changes_list: journal,
    changes_startup_items: [
      { name: "Steam", place: "run", enabled: true },
      { name: "Discord", place: "run", enabled: true },
      { name: "OneDrive", place: "run", enabled: false },
      { name: "Ollama.lnk", place: "startup_folder", enabled: true },
    ],
  };
  if (cmd === "net_live") return netLive() as T;
  if (cmd === "lab_call") return labPreview(args) as T;
  if (cmd === "startup_get") return false as T;
  if (cmd === "startup_set") return Boolean(args?.on) as T;
  if (cmd === "settings_export")
    return "C:\\Users\\you\\Downloads\\verity-settings.json" as T;
  if (cmd === "net_test")
    return { sent: 40, lost: 0, median_ms: 3, p95_ms: 6, jitter_ms: 1.2 } as T;
  if (cmd === "topology_get") return topology as T;
  if (cmd === "processes_live")
    return { processes: liveProcs(), logical: 12 } as T;
  if (cmd === "rules_list") return rules as T;
  if (cmd === "rules_enable") {
    rules = rules.map((r) =>
      r.rule.id === id
        ? {
            ...r,
            rule: { ...r.rule, enabled: Boolean(args?.on) },
            applied: args?.on ? 1 : 0,
          }
        : r,
    );
    return rules as T;
  }
  if (cmd === "rules_delete") {
    rules = rules.filter((r) => r.rule.id !== id);
    return rules as T;
  }
  if (cmd === "rules_set") {
    const r = args?.rule as RuleItem["rule"];
    const next = {
      ...r,
      id: r.id || Math.max(0, ...rules.map((x) => x.rule.id)) + 1,
    };
    rules = [
      ...rules.filter((x) => x.rule.id !== next.id),
      { rule: next, applied: next.enabled ? 1 : 0, paused: null },
    ];
    return { id: next.id } as T;
  }
  if (cmd === "profile_get" || cmd === "profile_set") {
    if (cmd === "profile_set") profile = args?.profile as typeof profile;
    return { profile, warnings: [] } as T;
  }
  if (cmd === "changes_plan") {
    const plans: Record<string, unknown> = {
      "gamemode.enable": {
        change: null,
        not_applicable: "Game Mode is already on",
      },
      "display.max_refresh": {
        change: "\\\\.\\DISPLAY1: 60 Hz -> 144 Hz at 1920x1080",
      },
    };
    return (plans[String(args?.id)] ?? { change: "sample change" }) as T;
  }
  if (["changes_apply", "changes_revert", "changes_undo_all"].includes(cmd))
    throw new Error("Not available in the design preview.");
  if (cmd === "storage_children") return folderFor(id) as T;
  if (cmd === "storage_junk_catalog") return junkCatalog as T;
  if (cmd === "storage_junk_measure")
    return (args?.ids as string[]).map((i) => ({
      id: i,
      bytes: junkSizes[i] ?? 0,
    })) as T;
  if (
    [
      "storage_delete",
      "storage_empty_recycle_bin",
      "storage_optimize",
      "storage_junk_clean",
    ].includes(cmd)
  )
    throw new Error("Not available in the design preview.");
  if (cmd === "story_get") return storyFor(id) as T;
  if (cmd === "doctor_run")
    return doctorFor(args?.sessionId as number | null) as T;
  if (cmd === "session_enable") enabled = Boolean(args?.on);
  if (cmd === "session_panic") enabled = false;
  if (
    [
      "session_status",
      "session_enable",
      "session_stop",
      "session_panic",
    ].includes(cmd)
  )
    return status() as T;
  if (["scan_start", "signatures_update", "security_open"].includes(cmd))
    throw new Error("Not available in the design preview.");
  if (
    [
      "record",
      "service_setup",
      "restart_elevated",
      "games_add",
      "games_remove",
      "games_answer",
    ].includes(cmd)
  )
    throw new Error("Not available in the design preview.");
  return answers[cmd] as T;
}

/* Doctor findings as the dev laptop reported them (tools/probes doctor, 2026-12-08). */
function doctorFor(sessionId: number | null) {
  const ev = (name: string, value: number | string, unit = "") => ({
    name,
    value,
    unit,
  });
  const statics = [
    {
      rule_id: "D012",
      kind: "static",
      severity: "medium",
      confidence: "high",
      title: "The power mode limits performance while plugged in",
      evidence: [ev("power mode while plugged in", "Balanced")],
      explanation:
        "Windows is set to favour power saving even on the charger, so the CPU boosts later and less. Best performance mode during play removes that limit; Verity puts your mode back afterwards.",
      remedy: {
        kind: "action",
        actions: [{ id: "power.session_overlay", params: {} }],
        steps: [],
      },
    },
    {
      rule_id: "D040",
      kind: "static",
      severity: "medium",
      confidence: "high",
      title: "Game Mode is off",
      evidence: [ev("Game Mode", "off")],
      explanation:
        "Game Mode stops Windows Update from installing drivers and showing restart prompts during play. It is on by default in Windows and costs nothing to leave on.",
      remedy: {
        kind: "action",
        actions: [{ id: "gamemode.enable", params: {} }],
        steps: [],
      },
    },
    {
      rule_id: "D002",
      kind: "static",
      severity: "medium",
      confidence: "low",
      title: "Games have no graphics preference on a two-GPU laptop",
      evidence: [
        ev("games without a preference", 3),
        ev("games", "BOMBANANA.exe, framegen.exe, Ride-Win64-Shipping.exe"),
        ev("integrated GPU", "Intel(R) UHD Graphics"),
        ev("discrete GPU", "NVIDIA GeForce RTX 3050 Laptop GPU"),
      ],
      explanation:
        "On a machine with two GPUs, Windows or the driver decides which one a game uses. The driver usually picks right, but a per-game setting makes it certain.",
      remedy: {
        kind: "action",
        actions: [
          {
            id: "gpu.preference",
            params: { exe: "C:\Games\Ride\Ride-Win64-Shipping.exe" },
          },
        ],
        steps: [],
      },
    },
  ];
  const session =
    sessionId === null
      ? []
      : [
          {
            rule_id: "D051",
            kind: "session",
            severity: "medium",
            confidence: "high",
            title: "VALORANT is limited by the CPU",
            evidence: [
              ev("time CPU-bound", 96.9, "%"),
              ev("seconds judged", 1466, "s"),
            ],
            explanation:
              "The graphics card waited on the CPU for much of the session, so CPU time is what matters. Background programs and power limits cost the most here.",
            remedy: {
              kind: "action",
              actions: [{ id: "sched.background_ecoqos", params: {} }],
              steps: [
                "Check the findings on background programs and CPU limits first",
                "Lower CPU-heavy settings: view distance, crowd density, physics",
              ],
            },
          },
        ];
  return {
    schema: 1,
    session_id: sessionId,
    rules_checked:
      sessionId === null
        ? ["D002", "D003", "D010", "D012", "D024", "D025", "D026", "D040"]
        : Array.from({ length: 15 }, (_, i) => `D${i}`),
    findings: [...session, ...statics],
    verified_fixed:
      sessionId === null
        ? []
        : [
            {
              rule_id: "D013",
              title: "framegen was slowed by CPU throttling",
              before: [{ name: "time throttled", value: 9, unit: "%" }],
              last_seen_session: 1,
              sessions_since: 4,
            },
          ],
  };
}
