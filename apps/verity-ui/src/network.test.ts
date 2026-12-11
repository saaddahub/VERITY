import { test } from "node:test";
import assert from "node:assert/strict";
import type { JournalRow } from "./api.ts";
import { actionFor, compare, levelOf, nlaSet, settable } from "./network.ts";

const row = (id: number, action_id: string, params: unknown, state: JournalRow["state"] = "applied"): JournalRow => ({
  id,
  txn_id: "manual",
  action_id,
  scope: "persistent",
  executor: "service",
  params,
  snapshot: {},
  owner: "",
  state,
  created_utc: "",
  applied_utc: null,
  reverted_utc: null,
  error: null,
});

test("the level comes from Verity's open journal entries", () => {
  const rows = [
    row(1, "net.app_dscp", { exe: "game.exe", dscp: 46 }, "reverted"),
    row(2, "net.app_upload_limit", { exe: "sync.exe", kb_per_s: 300 }),
    row(3, "net.app_dscp", { exe: "voice.exe", dscp: 34 }),
    row(4, "net.app_block", { exe: "ads.exe", path: "C:\\a\\ads.exe" }),
  ];
  assert.deepEqual(levelOf(rows, "game.exe"), { level: "normal", id: null });
  assert.deepEqual(levelOf(rows, "Sync.EXE"), { level: "low", id: 2, kb_per_s: 300 });
  assert.equal(levelOf(rows, "voice.exe").level, "high");
  assert.equal(levelOf(rows, "ads.exe").level, "blocked");
  assert.equal(nlaSet(rows), false);
  assert.equal(nlaSet([row(5, "net.qos_nla", {})]), true);
});

test("each level maps to one catalog action", () => {
  assert.equal(actionFor("normal", "a.exe"), null);
  assert.deepEqual(actionFor("critical", "a.exe"), { id: "net.app_dscp", params: { exe: "a.exe", dscp: 46 } });
  assert.deepEqual(actionFor("low", "a.exe", 100), { id: "net.app_upload_limit", params: { exe: "a.exe", kb_per_s: 100 } });
  assert.deepEqual(actionFor("blocked", "a.exe"), { id: "net.app_block", params: { exe: "a.exe" } });
  assert.equal(settable("System"), false);
  assert.equal(settable("chrome.exe"), true);
});

test("the test comparison says no effect unless latency rises", () => {
  const l = (m: number | null) => ({ sent: 40, lost: 0, median_ms: m, p95_ms: m, jitter_ms: 1 });
  assert.match(compare(l(3), l(40)), /37 ms slower/);
  assert.match(compare(l(3), l(8)), /no measurable effect/);
  assert.match(compare(l(null), l(8)), /did not answer/);
});
