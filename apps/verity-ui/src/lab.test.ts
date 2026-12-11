import { test } from "node:test";
import assert from "node:assert/strict";
import { pairedValues, pct, verdictText } from "./lab.ts";
import type { LabOutcome, LabRun } from "./api.ts";

const analysis = (
  verdict: LabOutcome["analysis"]["verdict"],
): LabOutcome["analysis"] => ({
  verdict,
  better: null,
  primary: {
    metric: "low1pct_fps",
    a_mean: 100,
    b_mean: 108,
    diffs: [],
    change: 0.08,
    ci: [0.05, 0.11],
    p: 0.03,
    higher_is_better: true,
  },
  guardrails: [],
  blocks: 6,
  more_blocks: 4,
  guardrail_note: null,
});

test("percent formatting is signed", () => {
  assert.equal(pct(0.079), "+7.9%");
  assert.equal(pct(-0.031), "−3.1%");
  assert.equal(pct(0), "±0.0%");
});

test("verdict wording", () => {
  assert.equal(verdictText(analysis("improves"), "rigorous").tone, "ok");
  assert.match(verdictText(analysis("improves"), "rigorous").line, /\+8\.0%/);
  assert.equal(
    verdictText(analysis("no_measurable_effect"), "rigorous").title,
    "No measurable effect",
  );
  assert.match(
    verdictText(analysis("inconclusive"), "rigorous").line,
    /4 more blocks/,
  );
  assert.equal(
    verdictText(analysis("inconclusive"), "calibration").title,
    "Noise measured",
  );
});

test("paired values use the last valid run of each arm", () => {
  const run = (
    block: number,
    arm: "A" | "B",
    v: number,
    valid = true,
  ): LabRun => ({
    block,
    arm,
    valid,
    invalid_reason: null,
    metrics: {
      avg_fps: 0,
      low_1pct_fps: v,
      low_01pct_fps: 0,
      hitch_rate_per_min: 0,
      pacing_spread_ms: 0,
    },
    session_id: null,
  });
  const pairs = pairedValues({
    protocol: {
      plan: {
        mode: "quick",
        blocks: 2,
        seed: 1,
        threshold: 0.03,
        primary: "low1pct_fps",
      },
      kind: "guided",
      scene: "",
      warmup_s: 30,
      measure_s: 90,
      settle_s: 10,
    },
    runs: [
      run(0, "A", 100),
      run(0, "B", 50, false),
      run(0, "B", 110),
      run(1, "A", 99),
    ],
  });
  assert.deepEqual(pairs, [[100, 110]]);
});
