import { test } from "node:test";
import assert from "node:assert/strict";
import type { Topology } from "./api.ts";
import { blank, ruleSummary } from "./processes.ts";

const topo: Topology = {
  logical: 12,
  cores: 6,
  efficiency_classes: 1,
  l3_domains: 1,
  presets: [{ id: "one_thread_per_core", name: "One thread per core", what: "", set_ids: [256] }],
  cpus: [],
};

test("a rule reads as what it changes", () => {
  const r = { ...blank("a.exe"), cpu: { kind: "cpu_sets" as const, ids: [256, 257] }, priority: "below_normal" as const };
  assert.equal(ruleSummary(r, topo), "2 of 12 threads · Below normal priority");
  const p = { ...blank("a.exe"), cpu: { kind: "preset" as const, name: "one_thread_per_core" }, efficiency: false, memory_priority: "low" as const };
  assert.equal(ruleSummary(p, topo), "One thread per core · Never slowed down · Low memory priority");
  assert.equal(ruleSummary(blank("a.exe"), null), "");
});
