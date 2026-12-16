import { useCallback, useEffect, useRef, useState } from "react";
import {
  processes,
  type LiveProcess,
  type MemoryPriority,
  type Priority,
  type Rule,
  type RuleItem,
  type Topology,
} from "../api.ts";
import type { Data } from "../App.tsx";
import { blank, memoryName, priorityName, ruleSummary } from "../processes.ts";
import { ServiceGate } from "./ServiceGate.tsx";
import { AdminRestart } from "../ui.tsx";

/** How often the running-apps list refreshes while the screen is visible. */
const LIVE_MS = 2000;
/** Rows shown before "Show all". */
const TOP = 25;

const reduced = () => window.matchMedia("(prefers-reduced-motion: reduce)").matches;
const clean = (e: unknown) => String(e).replace(/^Error: /, "");

export function Processes({ data }: { data: Data }) {
  const running = data.service?.state === "running";
  const [topo, setTopo] = useState<Topology | null>(null);
  const [rules, setRules] = useState<RuleItem[] | null>(null);
  const [live, setLive] = useState<LiveProcess[] | null>(null);
  const [all, setAll] = useState(false);
  const [edit, setEdit] = useState<Rule | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [message, setMessage] = useState<{ text: string; error?: boolean } | null>(null);

  const loadRules = useCallback(() => processes.rules().then(setRules), []);

  useEffect(() => {
    if (!running) return;
    processes.topology().then(setTopo, () => setTopo(null));
    loadRules().catch((e) => setMessage({ text: clean(e), error: true }));
  }, [running, loadRules]);

  // The live list only while the screen is visible: a hidden app should not poll.
  useEffect(() => {
    if (!running) return;
    const tick = () => {
      if (!document.hidden) processes.live().then((r) => setLive(r.processes), () => setLive(null));
    };
    tick();
    const t = setInterval(tick, LIVE_MS);
    return () => clearInterval(t);
  }, [running]);

  if (!running) return <ServiceGate data={data} />;

  const run = async (label: string, f: () => Promise<string | void>) => {
    setBusy(label);
    setMessage(null);
    try {
      const text = await f();
      await loadRules();
      if (text) setMessage({ text });
    } catch (e) {
      setMessage({ text: clean(e), error: true });
    } finally {
      setBusy(null);
    }
  };

  const active = rules?.filter((r) => r.rule.enabled && !r.paused) ?? [];
  const appliedNow = active.reduce((n, r) => n + r.applied, 0);
  const shown = live ? (all ? live : live.slice(0, TOP)) : [];
  const ruleFor = (name: string) => rules?.find((r) => r.rule.exe.toLowerCase() === name.toLowerCase());

  return (
    <>
      <section className="verdict" aria-labelledby="pr">
        <div>
          <h1 id="pr" aria-live="polite">
            {rules === null ? (
              "Reading your process rules…"
            ) : active.length > 0 ? (
              <>
                <span className="hl-look">{active.length}</span> {active.length === 1 ? "rule" : "rules"} on,
                changing {appliedNow} running {appliedNow === 1 ? "app" : "apps"} now.
              </>
            ) : (
              <>No process rules on.</>
            )}
          </h1>
          <p>
            A rule tells Windows where and how one app may run: which cores, its priority, efficiency mode and memory
            priority. Verity writes the old values down first and puts them back when you turn the rule off. A rule is
            not proven until the Lab measures it.
          </p>
        </div>
        <div className="actions">
          <button className="btn primary" onClick={() => setEdit(blank())} disabled={busy !== null}>
            New rule
          </button>
        </div>
      </section>

      {message && (
        <p className={message.error ? "error-text" : "hint"} role="status">
          {message.text}
        </p>
      )}
      <AdminRestart error={message?.error ? message.text : null} />

      {edit && (
        <RuleEditor
          key={`${edit.id}-${edit.exe}`}
          rule={edit}
          topo={topo}
          names={live?.filter((p) => !p.excluded).map((p) => p.name) ?? []}
          busy={busy}
          onCancel={() => setEdit(null)}
          onSave={(r) =>
            run("save", async () => {
              await processes.setRule(r);
              setEdit(null);
              return `Rule for ${r.exe} saved.`;
            })
          }
        />
      )}

      <section className="chg" aria-labelledby="rules">
        <h2 id="rules" className="section-title">
          Rules
        </h2>
        <div className="sheet">
          {rules !== null && rules.length === 0 && (
            <p className="grow-msg">No rules yet. Pick an app below, or start with New rule.</p>
          )}
          {rules?.map(({ rule: r, applied, paused }) => (
            <div className="chg-row" key={r.id}>
              <div>
                <div className="chg-name" id={`rule-${r.id}`}>
                  {r.exe}
                </div>
                <div className="chg-what">{ruleSummary(r, topo)}</div>
                <div className="chg-what">
                  {paused ? (
                    <span className="proc-paused">Paused: {paused}</span>
                  ) : r.enabled ? (
                    applied > 0 ? (
                      `Changing ${applied} running ${applied === 1 ? "copy" : "copies"} now. Not proven.`
                    ) : (
                      "Waiting for the app to start. Not proven."
                    )
                  ) : (
                    "Off."
                  )}
                </div>
              </div>
              <div className="chg-act">
                <button
                  className="chip"
                  role="switch"
                  aria-checked={r.enabled}
                  aria-labelledby={`rule-${r.id}`}
                  disabled={busy !== null}
                  onClick={() =>
                    run(`on-${r.id}`, async () => {
                      await processes.enableRule(r.id, !r.enabled);
                      return r.enabled ? `${r.exe} is back as it was.` : undefined;
                    })
                  }
                >
                  <span className={`toggle${r.enabled ? " on" : ""}`} aria-hidden="true" />
                  {r.enabled ? "On" : "Off"}
                </button>
                <button className="link" disabled={busy !== null} onClick={() => setEdit(r)} aria-label={`Edit the rule for ${r.exe}`}>
                  Edit
                </button>
                <button
                  className="link danger-link"
                  disabled={busy !== null}
                  aria-label={`Delete the rule for ${r.exe}`}
                  onClick={() =>
                    run(`del-${r.id}`, async () => {
                      await processes.deleteRule(r.id);
                      return `Rule for ${r.exe} deleted; the app is back as it was.`;
                    })
                  }
                >
                  Delete
                </button>
              </div>
            </div>
          ))}
        </div>
      </section>

      {topo && <CpuSummary topo={topo} />}

      <section className="chg" aria-labelledby="running">
        <h2 id="running" className="section-title">
          Running apps
        </h2>
        <div className="sheet">
          <div className="proc-row head colhead" aria-hidden="true">
            <span>App</span>
            <span>CPU</span>
            <span>Priority</span>
            <span />
          </div>
          {live === null && <p className="grow-msg">Reading the running apps…</p>}
          {shown.map((p) => {
            const rule = ruleFor(p.name);
            return (
              <div className="proc-row" key={p.pid}>
                <span className="proc-name">
                  {p.name}
                  {p.rule !== null && <span className="proc-badge">Rule</span>}
                </span>
                <span className="proc-num">{p.cpu_pct === null ? "…" : `${p.cpu_pct.toFixed(1)}%`}</span>
                <span className="proc-prio">{priorityName[p.priority]}</span>
                <span className="proc-act">
                  {p.excluded ? (
                    <span className="hint">Not changeable: {p.excluded}</span>
                  ) : rule ? (
                    <button className="link" disabled={busy !== null} onClick={() => setEdit(rule.rule)} aria-label={`Edit the rule for ${p.name}`}>
                      Edit rule
                    </button>
                  ) : (
                    <button className="link" disabled={busy !== null} onClick={() => setEdit(blank(p.name))} aria-label={`Make a rule for ${p.name}`}>
                      Make a rule
                    </button>
                  )}
                </span>
              </div>
            );
          })}
          {live && live.length > TOP && (
            <div className="sheet-foot">
              <span className="hint">
                {all ? `All ${live.length} apps` : `The ${TOP} busiest of ${live.length} apps`}, sorted by CPU.
              </span>
              <button className="link" onClick={() => setAll(!all)}>
                {all ? "Show fewer" : "Show all"}
              </button>
            </div>
          )}
        </div>
        <p className="hint">CPU is the share of the whole processor. Names only: Verity never reads window titles or command lines.</p>
      </section>
    </>
  );
}

/** 1-based position of a core: Windows' core ids skip numbers (0, 2, 4 on a CPU with two threads per core). */
function coreNumber(topo: Topology, core: number): number {
  return [...new Set(topo.cpus.map((c) => c.core))].indexOf(core) + 1;
}

/** What the CPU looks like, in one line plus one tile per thread. */
function CpuSummary({ topo }: { topo: Topology }) {
  const cores = [...new Set(topo.cpus.map((c) => c.core))];
  const hybrid = topo.efficiency_classes > 1;
  const top = Math.max(...topo.cpus.map((c) => c.efficiency_class));
  return (
    <section className="chg" aria-labelledby="cpu">
      <h2 id="cpu" className="section-title">
        This processor
      </h2>
      <div className="sheet proc-cpu">
        <p className="chg-what">
          {topo.cores} cores, {topo.logical} threads
          {hybrid ? ", with performance and efficiency cores" : ", all cores alike"}
          {topo.l3_domains > 1 ? `, ${topo.l3_domains} cache domains` : ", one shared cache"}.
          {topo.presets.length > 0 && ` Presets that fit it: ${topo.presets.map((p) => p.name).join(", ")}.`}
        </p>
        <ul className="core-map" aria-label="Cores and their threads">
          {cores.map((core, n) => {
            const threads = topo.cpus.filter((c) => c.core === core);
            const e = hybrid && threads[0].efficiency_class < top;
            return (
              <li key={core} className={`core${e ? " eff" : ""}`}>
                <span className="core-label">
                  Core {n + 1}
                  {hybrid && <span className="sr">{e ? ", efficiency" : ", performance"}</span>}
                </span>
                <span className="core-threads" aria-hidden="true">
                  {threads.map((t) => (
                    <span key={t.set_id} className="thread" />
                  ))}
                </span>
              </li>
            );
          })}
        </ul>
      </div>
    </section>
  );
}

function RuleEditor(props: {
  rule: Rule;
  topo: Topology | null;
  names: string[];
  busy: string | null;
  onSave: (r: Rule) => void;
  onCancel: () => void;
}) {
  const [r, setR] = useState<Rule>(props.rule);
  const [error, setError] = useState<string | null>(null);
  const topo = props.topo;
  // Opened from the list further down: bring the editor into view and put focus in it.
  const first = useRef<HTMLInputElement>(null);
  useEffect(() => {
    first.current?.focus({ preventScroll: true });
    first.current?.closest("section")?.scrollIntoView({ block: "start", behavior: reduced() ? "auto" : "smooth" });
  }, [props.rule]);
  const cpuMode = r.cpu.kind === "preset" ? `preset:${r.cpu.name}` : r.cpu.kind;
  const chosen = r.cpu.kind === "cpu_sets" ? r.cpu.ids : [];

  const save = (e: React.FormEvent) => {
    e.preventDefault();
    if (!/^[^\\/:*?"<>|]+\.exe$/i.test(r.exe.trim())) {
      setError("Give the app's file name, like blender.exe.");
      document.getElementById("rexe")?.focus();
      return;
    }
    if (r.cpu.kind === "cpu_sets" && r.cpu.ids.length === 0) {
      setError("Choose at least one thread, or let the app use all cores.");
      return;
    }
    if (r.cpu.kind === "none" && !r.priority && r.efficiency === null && !r.memory_priority) {
      setError("This rule changes nothing yet. Choose at least one setting.");
      return;
    }
    setError(null);
    props.onSave({ ...r, exe: r.exe.trim() });
  };

  const toggleThread = (id: number) => {
    const next = chosen.includes(id) ? chosen.filter((x) => x !== id) : [...chosen, id].sort((a, b) => a - b);
    setR({ ...r, cpu: { kind: "cpu_sets", ids: next } });
  };

  return (
    <section className="panel proc-edit" aria-labelledby="redit">
      <form onSubmit={save} noValidate>
        <h2 id="redit">{props.rule.id ? `Rule for ${props.rule.exe}` : "New rule"}</h2>
        <div className="proc-fields">
          <label htmlFor="rexe">App</label>
          <div>
            <input
              id="rexe"
              ref={first}
              className="proc-input"
              value={r.exe}
              onChange={(e) => setR({ ...r, exe: e.target.value })}
              list="rnames"
              placeholder="blender.exe"
              spellCheck={false}
              autoComplete="off"
              aria-invalid={error?.startsWith("Give") || undefined}
              aria-describedby="rexe-hint"
            />
            <datalist id="rnames">
              {[...new Set(props.names)].map((n) => (
                <option key={n} value={n} />
              ))}
            </datalist>
            <p className="hint" id="rexe-hint">
              Every running copy of this file name follows the rule. Games wait until the Lab can prove a rule.
            </p>
          </div>

          <label htmlFor="rcpu">Cores</label>
          <div>
            <select
              id="rcpu"
              className="proc-input"
              value={cpuMode}
              onChange={(e) => {
                const v = e.target.value;
                setR({
                  ...r,
                  cpu: v === "none" ? { kind: "none" } : v === "cpu_sets" ? { kind: "cpu_sets", ids: chosen } : { kind: "preset", name: v.slice(7) },
                });
              }}
              aria-describedby="rcpu-hint"
            >
              <option value="none">All cores (no change)</option>
              {topo?.presets.map((p) => (
                <option key={p.id} value={`preset:${p.id}`}>
                  {p.name}
                </option>
              ))}
              <option value="cpu_sets">Choose threads</option>
            </select>
            <p className="hint" id="rcpu-hint">
              {r.cpu.kind === "preset"
                ? topo?.presets.find((p) => p.id === (r.cpu as { name: string }).name)?.what
                : "Preferred cores: Windows keeps the app there but may still use others under heavy load. Fewer cores make it slower."}
            </p>
            {r.cpu.kind === "cpu_sets" && topo && (
              <fieldset className="thread-pick">
                <legend className="sr">Threads the app may use</legend>
                {topo.cpus.map((c, i) => (
                  <label key={c.set_id} className="thread-opt">
                    <input type="checkbox" checked={chosen.includes(c.set_id)} onChange={() => toggleThread(c.set_id)} />
                    <span>
                      Core {coreNumber(topo, c.core)}
                      <span className="hint"> · thread {i + 1}</span>
                    </span>
                  </label>
                ))}
              </fieldset>
            )}
          </div>

          <label htmlFor="rprio">Priority</label>
          <div>
            <select
              id="rprio"
              className="proc-input"
              value={r.priority ?? ""}
              onChange={(e) => setR({ ...r, priority: (e.target.value || null) as Priority | null })}
              aria-describedby="rprio-hint"
            >
              <option value="">No change</option>
              <option value="idle">Idle</option>
              <option value="below_normal">Below normal</option>
              <option value="normal">Normal</option>
              <option value="above_normal">Above normal</option>
            </select>
            <p className="hint" id="rprio-hint">
              Which app Windows serves first when the CPU is busy. High and Realtime are never offered: they can freeze
              input and sound.
            </p>
          </div>

          <label htmlFor="reff">Efficiency mode</label>
          <div>
            <select
              id="reff"
              className="proc-input"
              value={r.efficiency === null ? "" : r.efficiency ? "on" : "off"}
              onChange={(e) => setR({ ...r, efficiency: e.target.value === "" ? null : e.target.value === "on" })}
              aria-describedby="reff-hint"
            >
              <option value="">No change</option>
              <option value="on">On: run slower, use less power</option>
              <option value="off">Off: never slowed down</option>
            </select>
            <p className="hint" id="reff-hint">
              The same switch as Task Manager's efficiency mode.
            </p>
          </div>

          <label htmlFor="rmem">Memory priority</label>
          <div>
            <select
              id="rmem"
              className="proc-input"
              value={r.memory_priority ?? ""}
              onChange={(e) => setR({ ...r, memory_priority: (e.target.value || null) as MemoryPriority | null })}
              aria-describedby="rmem-hint"
            >
              <option value="">No change</option>
              {(Object.keys(memoryName) as MemoryPriority[]).map((m) => (
                <option key={m} value={m}>
                  {memoryName[m]}
                </option>
              ))}
            </select>
            <p className="hint" id="rmem-hint">
              Lower means Windows takes this app's memory back first when memory runs short.
            </p>
          </div>
        </div>
        {error && (
          <p className="error-text" role="alert">
            {error}
          </p>
        )}
        <AdminRestart error={error} />
        <div className="actions">
          <button className="btn primary" type="submit" disabled={props.busy !== null}>
            {props.busy === "save" ? "Saving…" : "Save rule"}
          </button>
          <button className="btn" type="button" onClick={props.onCancel} disabled={props.busy !== null}>
            Cancel
          </button>
        </div>
        <p className="hint">Changing rules applies to the whole PC, so Verity must run as administrator.</p>
      </form>
    </section>
  );
}
