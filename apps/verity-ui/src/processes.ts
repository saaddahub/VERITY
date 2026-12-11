// Process rules for people (docs/12-process-rules.md): names and one-line summaries.

import type { LiveProcess, MemoryPriority, Rule, Topology } from "./api.ts";

export const priorityName: Record<LiveProcess["priority"], string> = {
  idle: "Idle",
  below_normal: "Below normal",
  normal: "Normal",
  above_normal: "Above normal",
  high: "High",
  realtime: "Realtime",
};
export const memoryName: Record<MemoryPriority, string> = {
  very_low: "Very low",
  low: "Low",
  medium: "Medium",
  below_normal: "Below normal",
  normal: "Normal",
};

export const blank = (exe = ""): Rule => ({
  id: 0,
  enabled: true,
  exe,
  cpu: { kind: "none" },
  priority: null,
  efficiency: null,
  memory_priority: null,
});

/** One line saying what a rule does, in the screen's words. */
export function ruleSummary(r: Rule, topo: Topology | null): string {
  const parts: string[] = [];
  if (r.cpu.kind === "cpu_sets") parts.push(`${r.cpu.ids.length} of ${topo?.logical ?? "?"} threads`);
  if (r.cpu.kind === "preset") parts.push(topo?.presets.find((p) => p.id === (r.cpu as { name: string }).name)?.name ?? r.cpu.name);
  if (r.priority) parts.push(`${priorityName[r.priority]} priority`);
  if (r.efficiency !== null) parts.push(r.efficiency ? "Efficiency mode on" : "Never slowed down");
  if (r.memory_priority) parts.push(`${memoryName[r.memory_priority]} memory priority`);
  return parts.join(" · ");
}

