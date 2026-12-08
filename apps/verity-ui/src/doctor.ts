// Rendering helpers for Doctor findings (docs/04-doctor.md). The rules run in
// the service; this file only decides how a finding reads and what its
// remedy can do from the app.

import type { ActionInfo, Evidence, Finding, Mark, Severity } from "./api.ts";

export const findingMark = (s: Severity): Mark => (s === "critical" || s === "high" ? "fix" : s === "medium" ? "look" : "none");

/** "6 % of CPU" reads as "6% of CPU"; `withName` prefixes the evidence name. */
export function evidenceText(e: Evidence, withName = true): string {
  const v = typeof e.value === "number" ? e.value.toLocaleString("en", { maximumFractionDigits: 1 }) : e.value;
  const unit = e.unit ? (e.unit.startsWith("%") ? e.unit : ` ${e.unit}`) : "";
  return withName && typeof e.value === "number" ? `${e.name}: ${v}${unit}` : `${v}${unit}`;
}

type Ref = Finding["remedy"]["actions"][number];

/** Splits a remedy's actions: app-side ones the app can apply now, ones
 *  Session Mode makes while you play, and whether the user must pick items
 *  first (startup programs) on the Changes screen. */
export function fixable(f: Finding, catalog: ActionInfo[]): { now: Ref[]; sessionMode: Ref[]; pick: boolean } {
  const executor = (id: string) => catalog.find((a) => a.id === id)?.executor;
  const needsPick = (a: Ref) => a.id === "startup.disable_item" && Object.keys(a.params).length === 0;
  const acts = f.remedy.actions;
  return {
    now: acts.filter((a) => executor(a.id) === "agent" && !needsPick(a)),
    sessionMode: acts.filter((a) => executor(a.id) === "service"),
    pick: acts.some(needsPick),
  };
}
