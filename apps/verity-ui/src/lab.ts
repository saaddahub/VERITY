// The Lab screen's wording and numbers (docs/08-lab.md, "Result card").

import type {
  Experiment,
  LabMetric,
  LabMode,
  LabOutcome,
  RunMetrics,
} from "./api.ts";

export const METRIC_LABEL: Record<LabMetric, string> = {
  avg_fps: "Average FPS",
  low1pct_fps: "1% low FPS",
  low01pct_fps: "0.1% low FPS",
  hitch_rate: "Hitches per minute",
  pacing_spread: "Pacing spread (ms)",
};

const METRIC_KEY: Record<LabMetric, keyof RunMetrics> = {
  avg_fps: "avg_fps",
  low1pct_fps: "low_1pct_fps",
  low01pct_fps: "low_01pct_fps",
  hitch_rate: "hitch_rate_per_min",
  pacing_spread: "pacing_spread_ms",
};

export const MODE_LABEL: Record<LabMode, string> = {
  quick: "Quick",
  rigorous: "Rigorous",
  calibration: "Noise check",
  long_form: "Across restarts",
};

export function metricOf(m: RunMetrics, metric: LabMetric): number {
  return m[METRIC_KEY[metric]];
}

/** A relative change as a signed percent: 0.079 → "+7.9%". */
export function pct(x: number): string {
  const v = Math.round(x * 1000) / 10;
  return `${v > 0 ? "+" : v < 0 ? "−" : "±"}${Math.abs(v).toFixed(1)}%`;
}

export type Tone = "ok" | "fix" | "look" | "plain";

/** The verdict in words. "No measurable effect" is a result, not a failure. */
export function verdictText(
  a: LabOutcome["analysis"],
  mode: LabMode,
  threshold = 0.03,
): { title: string; line: string; tone: Tone } {
  const m = METRIC_LABEL[a.primary.metric];
  const [lo, hi] = a.primary.ci;
  const range = `${pct(lo)} to ${pct(hi)}`;
  if (mode === "calibration")
    return {
      title: "Noise measured",
      line: "This is how much runs vary with nothing changed. Rigorous tests of this scene plan their length from it.",
      tone: "plain",
    };
  switch (a.verdict) {
    case "improves":
      return {
        title: "It helps",
        line: `${m} changed by ${pct(a.primary.change)} (likely ${range}).`,
        tone: "ok",
      };
    case "hurts":
      return {
        title: "It makes things worse",
        line: `${m} changed by ${pct(a.primary.change)} (likely ${range}). Leave it off.`,
        tone: "fix",
      };
    case "no_measurable_effect":
      return {
        title: "No measurable effect",
        line: `Any change in ${m} is smaller than ${pct(threshold).slice(1)} on this PC, too small to be worth it.`,
        tone: "plain",
      };
    case "large_effect_likely":
      return {
        title: a.better ? "Large gain likely" : "Large loss likely",
        line: `Every block moved ${m} the same way, by ${pct(a.primary.change)} on average. Quick tests are indicative; run a rigorous one before keeping it.`,
        tone: "look",
      };
    default:
      return {
        title: "Not settled",
        line:
          a.guardrail_note ??
          (a.more_blocks
            ? `The runs disagree too much to tell (likely ${range}). About ${a.more_blocks} more blocks would likely settle it.`
            : `The runs disagree too much to tell (likely ${range}).`),
        tone: "look",
      };
  }
}

/** Evidence grade by how runs happen (docs/08-lab.md, "Protocols"). */
export function grade(kind: Experiment["protocol"]["kind"]): string {
  return kind === "benchmark" ? "Strong" : "Medium";
}

/** Each block's valid A and B value of a metric, for the paired plot. */
export function pairedValues(
  e: Pick<Experiment, "runs" | "protocol">,
): [number, number][] {
  const metric = e.protocol.plan.primary;
  const pick = (block: number, arm: "A" | "B") =>
    e.runs
      .filter((r) => r.valid && r.block === block && r.arm === arm && r.metrics)
      .at(-1)?.metrics;
  const out: [number, number][] = [];
  for (let b = 0; b < e.protocol.plan.blocks; b++) {
    const a = pick(b, "A");
    const bb = pick(b, "B");
    if (a && bb) out.push([metricOf(a, metric), metricOf(bb, metric)]);
  }
  return out;
}
