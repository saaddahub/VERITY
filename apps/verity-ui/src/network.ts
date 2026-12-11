import type { JournalRow } from "./api.ts";

/** Per-app network levels (docs/13-network.md, "Priority levels"). */
export type Level = "critical" | "high" | "normal" | "low" | "blocked";

export const LEVELS: { id: Level; label: string; note: string }[] = [
  {
    id: "critical",
    label: "Critical",
    note: "Marks this app's uploads as urgent. Helps on Wi-Fi with QoS support; most routers ignore it.",
  },
  {
    id: "high",
    label: "High",
    note: "Marks this app's uploads as important. Helps on Wi-Fi with QoS support; most routers ignore it.",
  },
  { id: "normal", label: "Normal", note: "" },
  {
    id: "low",
    label: "Low",
    note: "Slows this app's uploads so others go first. Downloads cannot be limited without a driver.",
  },
  {
    id: "blocked",
    label: "Blocked",
    note: "This app cannot use the internet until you unblock it.",
  },
];

const DSCP: Partial<Record<Level, number>> = { critical: 46, high: 34 };
/** Upload limit used for Low until the user types another. */
export const DEFAULT_KB_PER_S = 500;

export interface Current {
  level: Level;
  /** Journal entry to undo before setting another level. */
  id: number | null;
  kb_per_s?: number;
}

const open = (r: JournalRow) => r.state === "applied" || r.state === "pending";

/** The level Verity has set for an app, from the journal. */
export function levelOf(rows: JournalRow[], exe: string): Current {
  const e = exe.toLowerCase();
  for (const r of rows) {
    const p = r.params as {
      exe?: string;
      dscp?: number;
      kb_per_s?: number;
    } | null;
    if (!open(r) || p?.exe?.toLowerCase() !== e) continue;
    if (r.action_id === "net.app_block") return { level: "blocked", id: r.id };
    if (r.action_id === "net.app_upload_limit")
      return { level: "low", id: r.id, kb_per_s: p.kb_per_s };
    if (r.action_id === "net.app_dscp")
      return { level: p.dscp === 46 ? "critical" : "high", id: r.id };
  }
  return { level: "normal", id: null };
}

/** The action for a level; null for Normal (nothing to set). */
export function actionFor(
  level: Level,
  exe: string,
  kbPerS = DEFAULT_KB_PER_S,
): { id: string; params: Record<string, unknown> } | null {
  if (level === "normal") return null;
  if (level === "blocked") return { id: "net.app_block", params: { exe } };
  if (level === "low")
    return { id: "net.app_upload_limit", params: { exe, kb_per_s: kbPerS } };
  return { id: "net.app_dscp", params: { exe, dscp: DSCP[level] } };
}

/** Whether "Do not use NLA" is already set by Verity, so tags can work. */
export const nlaSet = (rows: JournalRow[]) =>
  rows.some((r) => r.action_id === "net.qos_nla" && open(r));

/** Only real programs get a level; "System" and "Ended apps" do not. */
export const settable = (name: string) => /\.exe$/i.test(name);

export interface Latency {
  sent: number;
  lost: number;
  median_ms: number | null;
  p95_ms: number | null;
  jitter_ms: number | null;
}

/** The plain-words reading of an idle and an under-load test. */
export function compare(idle: Latency, load: Latency): string {
  if (idle.median_ms === null || load.median_ms === null)
    return "The router did not answer, so nothing can be compared.";
  const rise = load.median_ms - idle.median_ms;
  if (rise >= 20)
    return `Under load the router answered ${rise} ms slower. Setting the busy app to Low may help; test again after.`;
  return "Latency stayed about the same under load, so a level change would show no measurable effect here.";
}
