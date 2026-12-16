import { useCallback, useEffect, useState } from "react";
import {
  changes,
  lab,
  type ActionInfo,
  type Experiment,
  type ExperimentRow,
  type LabMode,
  type MetricResult,
} from "../api.ts";
import type { Data } from "../App.tsx";
import {
  METRIC_LABEL,
  MODE_LABEL,
  grade,
  metricOf,
  pairedValues,
  pct,
  verdictText,
} from "../lab.ts";
import { ServiceGate } from "./ServiceGate.tsx";
import { AdminRestart } from "../ui.tsx";

const msg = (e: unknown) => String(e).replace(/^Error: /, "");
const open = (id?: number) => {
  location.hash = id === undefined ? "lab" : `lab/${id}`;
};
const when = (utc: string) =>
  new Date(utc).toLocaleString(undefined, {
    dateStyle: "medium",
    timeStyle: "short",
  });

export function Lab({ data, id }: { data: Data; id?: number }) {
  if (data.service?.state !== "running") return <ServiceGate data={data} />;
  return id === undefined ? (
    <LabHome data={data} />
  ) : (
    <ExperimentView key={id} id={id} data={data} />
  );
}

function LabHome({ data }: { data: Data }) {
  const [rows, setRows] = useState<ExperimentRow[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    lab.list().then(setRows, (e) => setError(msg(e)));
  }, []);
  const verdictWord: Record<string, string> = {
    improves: "Helps",
    hurts: "Worse",
    no_measurable_effect: "No measurable effect",
    inconclusive: "Not settled",
    large_effect_likely: "Large effect likely",
  };
  return (
    <>
      <section className="verdict" aria-labelledby="lab-h">
        <div>
          <h1 id="lab-h">Lab</h1>
          <p>
            Test one change on one game. Verity runs the game with the change
            off and on, in a random order, and tells you whether it really
            helped on this PC, or made no measurable difference.
          </p>
        </div>
      </section>
      {error && (
        <p className="error-text" role="alert">
          {error}
        </p>
      )}
      <AdminRestart error={error} />
      <NewExperiment data={data} />
      <section className="chg" aria-labelledby="lab-list">
        <h2 id="lab-list" className="section-title">
          Experiments
        </h2>
        <div className="sheet">
          {rows?.length === 0 && (
            <p className="grow-msg lab-empty">No experiments yet.</p>
          )}
          {rows?.map((r) => (
            <button
              key={r.id}
              className="chg-row lab-row"
              onClick={() => open(r.id)}
            >
              <div>
                <div className="chg-name">
                  {r.name}
                  <span className="lab-on">
                    {" "}
                    on {r.game ?? "a removed game"}
                  </span>
                </div>
                <div className="chg-what">
                  {r.mode ? MODE_LABEL[r.mode] : ""}
                  {r.scene ? ` · ${r.scene}` : ""} · {when(r.created_utc)}
                </div>
              </div>
              <span className="pill">
                {r.status === "done"
                  ? r.mode === "calibration"
                    ? "Noise measured"
                    : (verdictWord[r.verdict ?? ""] ?? "Done")
                  : r.status === "aborted"
                    ? "Stopped"
                    : "In progress"}
              </span>
            </button>
          ))}
        </div>
      </section>
    </>
  );
}

function NewExperiment({ data }: { data: Data }) {
  const [catalog, setCatalog] = useState<ActionInfo[]>([]);
  const [gameId, setGameId] = useState<number | null>(null);
  const [change, setChange] = useState("manual");
  const [manual, setManual] = useState("");
  const [mode, setMode] = useState<LabMode>("rigorous");
  const [protocol, setProtocol] = useState<"guided" | "benchmark">("guided");
  const [scene, setScene] = useState("");
  const [hint, setHint] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    changes.catalog().then(setCatalog, () => {});
  }, []);
  // Long-form tests changes that need a restart; the others, session changes.
  const testable = catalog.filter((a) =>
    mode === "long_form" ? a.needs_reboot : a.scope === "session",
  );
  const pick = (m: LabMode) => {
    setMode(m);
    const ok = (a: ActionInfo) =>
      m === "long_form" ? a.needs_reboot : a.scope === "session";
    if (change !== "manual" && !catalog.some((a) => a.id === change && ok(a)))
      setChange("manual");
  };
  const games = data.games ?? [];
  const game = gameId ?? games[0]?.id ?? null;
  useEffect(() => {
    if (game === null || mode !== "rigorous") return setHint(null);
    lab.plan(game, scene.trim()).then(
      (p) => setHint(p.blocks),
      () => setHint(null),
    );
  }, [game, scene, mode]);

  const create = async () => {
    if (game === null) return;
    setBusy(true);
    setError(null);
    try {
      const e = await lab.create({
        game_id: game,
        ...(change === "manual"
          ? { manual: manual.trim() }
          : { action_id: change }),
        mode,
        protocol,
        scene: scene.trim(),
      });
      open(e.id);
    } catch (e) {
      setError(msg(e));
    }
    setBusy(false);
  };

  const modes: { m: LabMode; label: string; note: string }[] = [
    {
      m: "rigorous",
      label: "Rigorous",
      note: "6 or more pairs of runs, about 30 minutes. Gives a real verdict.",
    },
    {
      m: "quick",
      label: "Quick",
      note: "3 pairs, about 15 minutes. Only spots large effects.",
    },
    {
      m: "calibration",
      label: "Noise check",
      note: "4 pairs with nothing changed. Tells later tests how long to run.",
    },
    {
      m: "long_form",
      label: "Across restarts",
      note: "For changes that need a restart, such as GPU scheduling. 6 pairs, 3 runs after each restart; you restart the PC about 12 times, whenever Verity asks. Gives a real verdict.",
    },
  ];
  return (
    <section className="chg" aria-labelledby="lab-new">
      <h2 id="lab-new" className="section-title">
        New experiment
      </h2>
      <div className="sheet lab-form">
        {games.length === 0 ? (
          <p className="hint">
            Verity has not found a game yet. Add one on the Games screen.
          </p>
        ) : (
          <>
            <label>
              <span>Game</span>
              <select
                className="proc-input"
                value={game ?? ""}
                onChange={(e) => setGameId(Number(e.target.value))}
              >
                {games.map((g) => (
                  <option key={g.id} value={g.id}>
                    {g.name}
                  </option>
                ))}
              </select>
            </label>
            <label>
              <span>Change to test</span>
              <select
                className="proc-input"
                value={change}
                onChange={(e) => setChange(e.target.value)}
              >
                <option value="manual">Something I change myself</option>
                {testable.map((a) => (
                  <option key={a.id} value={a.id}>
                    {a.title}
                  </option>
                ))}
              </select>
            </label>
            {change === "manual" && (
              <label>
                <span>What you will change</span>
                <input
                  className="proc-input"
                  placeholder="In-game overlay off"
                  maxLength={80}
                  value={manual}
                  onChange={(e) => setManual(e.target.value)}
                />
              </label>
            )}
            <div
              className="lab-field"
              role="radiogroup"
              aria-labelledby="lab-mode"
            >
              <span id="lab-mode">How thorough</span>
              <div className="seg lab-seg">
                {modes.map((x) => (
                  <label key={x.m}>
                    <input
                      type="radio"
                      name="lab-mode"
                      checked={mode === x.m}
                      onChange={() => pick(x.m)}
                    />
                    {x.label}
                  </label>
                ))}
              </div>
              <p className="hint">
                {modes.find((x) => x.m === mode)?.note}
                {mode === "rigorous" &&
                  hint !== null &&
                  ` This scene's noise check suggests ${hint} pairs.`}
              </p>
            </div>
            <div
              className="lab-field"
              role="radiogroup"
              aria-labelledby="lab-proto"
            >
              <span id="lab-proto">Each run</span>
              <div className="seg">
                <label>
                  <input
                    type="radio"
                    name="lab-proto"
                    checked={protocol === "guided"}
                    onChange={() => setProtocol("guided")}
                  />
                  I replay the same route
                </label>
                <label>
                  <input
                    type="radio"
                    name="lab-proto"
                    checked={protocol === "benchmark"}
                    onChange={() => setProtocol("benchmark")}
                  />
                  The game's benchmark
                </label>
              </div>
            </div>
            <label>
              <span>Scene (optional)</span>
              <input
                className="proc-input"
                placeholder="Market loop"
                maxLength={60}
                value={scene}
                onChange={(e) => setScene(e.target.value)}
              />
            </label>
            {error && (
              <p className="error-text" role="alert">
                {error}
              </p>
            )}
            <AdminRestart error={error} />
            <div>
              <button
                className="btn primary"
                disabled={busy || (change === "manual" && !manual.trim())}
                onClick={create}
              >
                Create experiment
              </button>
            </div>
          </>
        )}
      </div>
    </section>
  );
}

function ExperimentView({ id, data }: { id: number; data: Data }) {
  const [e, setE] = useState<Experiment | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [kept, setKept] = useState(false);
  const load = useCallback(
    () => lab.get(id).then(setE, (x) => setError(msg(x))),
    [id],
  );
  useEffect(() => {
    void load();
  }, [load]);
  // Poll once a second while a run is in progress.
  useEffect(() => {
    if (!e?.running) return;
    const t = setInterval(() => void load(), 1000);
    return () => clearInterval(t);
  }, [e?.running, load]);

  const act = async (f: () => Promise<unknown>) => {
    setBusy(true);
    setError(null);
    try {
      await f();
      await load();
    } catch (x) {
      setError(msg(x));
    }
    setBusy(false);
  };

  if (!e) {
    return error ? (
      <p className="error-text" role="alert">
        {error}
      </p>
    ) : null;
  }
  const game = data.games?.find((g) => g.id === e.game_id)?.name ?? "the game";
  const mode = e.protocol.plan.mode;
  const valid = e.runs.filter((r) => r.valid).length;
  const repeated = e.runs.filter((r) => !r.valid);

  return (
    <>
      <p className="lab-back">
        <button className="link" onClick={() => open()}>
          ← All experiments
        </button>
      </p>
      <section className="verdict" aria-labelledby="exp-h">
        <div>
          <h1 id="exp-h">
            {e.name} <span className="lab-on">on {game}</span>
          </h1>
          <p>
            {MODE_LABEL[mode]} · {e.protocol.plan.blocks} pairs of runs
            {e.protocol.scene ? ` · ${e.protocol.scene}` : ""} · {valid} of{" "}
            {e.planned_runs} runs counted
          </p>
        </div>
      </section>
      {error && (
        <p className="error-text" role="alert">
          {error}
        </p>
      )}
      <AdminRestart error={error} />

      {(e.status === "created" || e.status === "running") && (
        <NextStep e={e} busy={busy} onStart={() => act(() => lab.start(id))} />
      )}
      {e.result && (
        <Result
          e={e}
          kept={kept}
          busy={busy}
          onKeep={() =>
            act(async () => {
              await lab.keep(id);
              setKept(true);
            })
          }
        />
      )}
      {e.status === "aborted" && (
        <p className="hint">
          This experiment was stopped. The change was put back; finished runs
          are kept below.
        </p>
      )}

      <section className="chg" aria-labelledby="exp-runs">
        <h2 id="exp-runs" className="section-title">
          Runs
        </h2>
        <div className="sheet">
          {e.runs.length === 0 && (
            <p className="grow-msg lab-empty">No runs yet.</p>
          )}
          {e.runs.map((r, i) => (
            <div className="chg-row lab-run" key={i}>
              <div>
                <div className="chg-name">
                  Pair {r.block + 1}, change{" "}
                  {r.arm === "B" && mode !== "calibration" ? "on" : "off"}
                </div>
                <div className="chg-what">
                  {r.valid
                    ? `${METRIC_LABEL[e.protocol.plan.primary]}: ${r.metrics ? metricOf(r.metrics, e.protocol.plan.primary).toFixed(1) : "–"}`
                    : `Not counted: ${r.invalid_reason}. Repeated.`}
                </div>
              </div>
              <span className={r.valid ? "pill" : "pill lab-bad"}>
                {r.valid ? "Counted" : "Repeated"}
              </span>
            </div>
          ))}
        </div>
        <p className="hint">
          Order seed {e.protocol.plan.seed} · evidence{" "}
          {grade(e.protocol.kind).toLowerCase()} (
          {e.protocol.kind === "benchmark"
            ? "built-in benchmark"
            : "replayed route"}
          ) · {e.protocol.warmup_s} s warm-up, {e.protocol.measure_s} s measured
          per run
          {repeated.length > 0 && ` · ${repeated.length} repeated`}
          {e.result?.version && ` · Verity ${e.result.version}`}
        </p>
        {(e.status === "created" || e.status === "running") && !e.running && (
          <p>
            <button
              className="link"
              disabled={busy}
              onClick={() => act(() => lab.abort(id))}
            >
              Stop this experiment
            </button>
          </p>
        )}
      </section>
    </>
  );
}

const PHASE: Record<string, string> = {
  practice: "Practice run, not counted",
  settling: "Letting the change settle. Switch to the game now",
  warmup: "Warm-up, not counted",
  measuring: "Measuring",
};

function NextStep(props: {
  e: Experiment;
  busy: boolean;
  onStart: () => void;
}) {
  const { e } = props;
  const last = e.last;
  return (
    <section className="banner lab-step" aria-live="polite">
      {e.running ? (
        <div>
          <p className="lab-step-text">{PHASE[e.running.phase]}…</p>
          <div
            className="lab-progress"
            role="progressbar"
            aria-label="Run progress"
            aria-valuemin={0}
            aria-valuemax={Math.round(e.running.total_s)}
            aria-valuenow={Math.round(
              Math.min(e.running.elapsed_s, e.running.total_s),
            )}
          >
            <i
              style={{
                width: `${Math.min(100, (100 * e.running.elapsed_s) / e.running.total_s)}%`,
              }}
            />
          </div>
          <p className="hint">
            Keep the game in front until the run ends. Plugging in or pulling
            the charger, or switching away, means the run is repeated.
          </p>
        </div>
      ) : (
        <div>
          {last && "error" in last && (
            <p className="error-text" role="alert">
              {last.error}
            </p>
          )}
          {last && "valid" in last && (
            <p className={last.valid ? "hint" : "error-text"}>
              {last.valid
                ? "Last run counted."
                : `Last run not counted: ${last.reason}. It will be repeated.`}
            </p>
          )}
          {e.step.kind === "run" &&
            e.step.repeat_reason &&
            !(last && "valid" in last) && (
              <p className="hint">
                Repeating a run that was not counted: {e.step.repeat_reason}.
              </p>
            )}
          <p className="lab-step-text">
            {"text" in e.step ? e.step.text : "Working out the result…"}
          </p>
          {"text" in e.step && e.step.kind !== "restart" && (
            <button
              className="btn primary"
              disabled={props.busy}
              onClick={props.onStart}
            >
              Start
            </button>
          )}
        </div>
      )}
    </section>
  );
}

function Result(props: {
  e: Experiment;
  kept: boolean;
  busy: boolean;
  onKeep: () => void;
}) {
  const { e } = props;
  const out = e.result!;
  const a = out.analysis;
  const mode = e.protocol.plan.mode;
  const v = verdictText(a, mode, e.protocol.plan.threshold);
  const canKeep = a.verdict === "improves" && e.action_id !== "manual";
  return (
    <section className="chg" aria-labelledby="exp-result">
      <h2 id="exp-result" className="section-title">
        Result
      </h2>
      <div className="sheet lab-result">
        <div className="lab-verdict">
          <p className={`lab-verdict-title tone-${v.tone}`}>{v.title}</p>
          <p>{v.line}</p>
          {canKeep && (
            <p>
              {props.kept ? (
                <span className="hint" role="status">
                  {mode === "long_form"
                    ? "Kept: the setting stays. Restart the PC for it to take effect; undo it on the Changes screen."
                    : "Kept: Session Mode now makes this change for this game."}
                </span>
              ) : (
                <button
                  className="btn primary"
                  disabled={props.busy}
                  onClick={props.onKeep}
                >
                  Keep for this game
                </button>
              )}
            </p>
          )}
          {a.verdict === "improves" && e.action_id === "manual" && (
            <p className="hint">
              Verity cannot make this change itself; keep it set in the game.
            </p>
          )}
        </div>
        {mode === "calibration" && out.noise ? (
          <table className="lab-table">
            <caption className="sr">Run-to-run variation</caption>
            <thead>
              <tr>
                <th scope="col">Metric</th>
                <th scope="col">Varies by</th>
              </tr>
            </thead>
            <tbody>
              {Object.entries(out.noise.cv).map(([m, cv]) => (
                <tr key={m}>
                  <th scope="row">
                    {METRIC_LABEL[m as keyof typeof METRIC_LABEL]}
                  </th>
                  <td>±{((cv ?? 0) * 100).toFixed(1)}%</td>
                </tr>
              ))}
            </tbody>
          </table>
        ) : (
          <div className="lab-split">
            <table className="lab-table">
              <caption className="sr">Change off against change on</caption>
              <thead>
                <tr>
                  <th scope="col">Metric</th>
                  <th scope="col">Off</th>
                  <th scope="col">On</th>
                  <th scope="col">Change (likely range)</th>
                  <th scope="col">p</th>
                </tr>
              </thead>
              <tbody>
                <MetricRow r={a.primary} primary />
                {a.guardrails.map((g) => (
                  <MetricRow key={g.metric} r={g} />
                ))}
              </tbody>
            </table>
            <PairedPlot
              pairs={pairedValues(e)}
              label={METRIC_LABEL[e.protocol.plan.primary]}
              higherIsBetter={a.primary.higher_is_better}
            />
          </div>
        )}
        <p className="hint lab-foot">
          Finished {out.finished_utc ? when(out.finished_utc) : ""}. Nothing is
          kept automatically; a change that did not help stays off and Doctor
          stops suggesting it for this game.
        </p>
      </div>
    </section>
  );
}

function MetricRow({ r, primary }: { r: MetricResult; primary?: boolean }) {
  return (
    <tr>
      <th scope="row">
        {METRIC_LABEL[r.metric]}
        {primary && <span className="lab-primary"> primary</span>}
      </th>
      <td>{r.a_mean.toFixed(1)}</td>
      <td>{r.b_mean.toFixed(1)}</td>
      <td>
        {pct(r.change)} ({pct(r.ci[0])} to {pct(r.ci[1])})
      </td>
      <td>{r.p < 0.001 ? "<0.001" : r.p.toFixed(3)}</td>
    </tr>
  );
}

/** One line per pair, from change off (left) to change on (right). */
function PairedPlot(props: {
  pairs: [number, number][];
  label: string;
  higherIsBetter: boolean;
}) {
  const { pairs, label } = props;
  if (pairs.length === 0) return null;
  const all = pairs.flat();
  const lo = Math.min(...all);
  const hi = Math.max(...all);
  const pad = (hi - lo) * 0.1 || 1;
  const y = (v: number) =>
    14 + (1 - (v - lo + pad) / (hi - lo + 2 * pad)) * 132;
  return (
    <figure className="lab-plot">
      <svg
        viewBox="0 0 200 170"
        role="img"
        aria-label={`${label} for each pair, change off to change on`}
      >
        <text x="40" y="166" textAnchor="middle">
          Off
        </text>
        <text x="160" y="166" textAnchor="middle">
          On
        </text>
        {pairs.map(([a, b], i) => (
          <g
            key={i}
            className={
              a === b ? "" : b > a === props.higherIsBetter ? "better" : "worse"
            }
          >
            <line x1="40" y1={y(a)} x2="160" y2={y(b)} />
            <circle cx="40" cy={y(a)} r="3" />
            <circle cx="160" cy={y(b)} r="3" />
          </g>
        ))}
      </svg>
      <figcaption>{label}, each pair of runs</figcaption>
    </figure>
  );
}
