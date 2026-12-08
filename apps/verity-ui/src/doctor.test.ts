import { test } from "node:test";
import assert from "node:assert/strict";
import { evidenceText, findingMark, fixable } from "./doctor.ts";
import type { ActionInfo, Finding } from "./api.ts";

const info = (id: string, executor: "agent" | "service"): ActionInfo => ({
  id, title: id, scope: "persistent", executor, risk: "low", needs_reboot: false, default_enabled: false,
  what: "", why: "", downside: "", undo: "",
});
const catalog = [info("gamemode.enable", "agent"), info("startup.disable_item", "agent"), info("power.session_overlay", "service")];
const finding = (actions: Finding["remedy"]["actions"]): Finding => ({
  rule_id: "D000", kind: "static", severity: "medium", confidence: "high", title: "t", evidence: [], explanation: "",
  remedy: { kind: "action", actions, steps: [] },
});

test("severity maps to the three state colours", () => {
  assert.equal(findingMark("critical"), "fix");
  assert.equal(findingMark("high"), "fix");
  assert.equal(findingMark("medium"), "look");
  assert.equal(findingMark("info"), "none");
});

test("evidence reads naturally", () => {
  assert.equal(evidenceText({ name: "background CPU", value: 6.04, unit: "% of CPU" }), "background CPU: 6% of CPU");
  assert.equal(evidenceText({ name: "free", value: 1234.5, unit: "GB" }, false), "1,234.5 GB");
  assert.equal(evidenceText({ name: "Game Mode", value: "off", unit: "" }), "off");
});

test("remedies split by who can make them", () => {
  const f = finding([
    { id: "gamemode.enable", params: {} },
    { id: "power.session_overlay", params: {} },
    { id: "startup.disable_item", params: {} },
    { id: "unknown.action", params: {} },
  ]);
  const r = fixable(f, catalog);
  assert.deepEqual(r.now.map((a) => a.id), ["gamemode.enable"]);
  assert.deepEqual(r.sessionMode.map((a) => a.id), ["power.session_overlay"]);
  assert.equal(r.pick, true);
  // A startup item with its name is applied directly; no catalog, nothing.
  assert.equal(fixable(finding([{ id: "startup.disable_item", params: { name: "x" } }]), catalog).now.length, 1);
  assert.equal(fixable(f, []).now.length, 0);
});
