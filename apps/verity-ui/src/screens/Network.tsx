import { useCallback, useEffect, useState } from "react";
import { changes, network, type JournalRow, type NetLive } from "../api.ts";
import {
  actionFor,
  compare,
  DEFAULT_KB_PER_S,
  LEVELS,
  levelOf,
  nlaSet,
  settable,
  type Latency,
  type Level,
} from "../network.ts";
import type { Data } from "../App.tsx";
import { bytes } from "../storage.ts";
import { ServiceGate } from "./ServiceGate.tsx";
import { AdminRestart } from "../ui.tsx";

/** How often rates refresh while the screen is visible. */
const LIVE_MS = 2000;
const TOP = 25;

const rate = (bps: number) => `${bytes(Math.round(bps))}/s`;
const msg = (e: unknown) => String(e).replace(/^Error: /, "");
const ms = (v: number | null) => (v === null ? "no answer" : `${v} ms`);

export function Network({ data }: { data: Data }) {
  const running = data.service?.state === "running";
  const [live, setLive] = useState<NetLive | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [all, setAll] = useState(false);
  const [rows, setRows] = useState<JournalRow[]>([]);
  const [busy, setBusy] = useState<string | null>(null);
  const [levelError, setLevelError] = useState<string | null>(null);
  /** A High or Critical choice waiting on the "Do not use NLA" question. */
  const [ask, setAsk] = useState<{ exe: string; level: Level } | null>(null);
  const [kb, setKb] = useState<Record<string, number>>({});
  const [idle, setIdle] = useState<Latency | null>(null);
  const [load, setLoad] = useState<Latency | null>(null);
  const [testing, setTesting] = useState<"idle" | "load" | null>(null);
  const [testError, setTestError] = useState<string | null>(null);

  const refresh = useCallback(
    () => changes.list().then(setRows, () => setRows([])),
    [],
  );
  useEffect(() => {
    if (running) refresh();
  }, [running, refresh]);

  const setLevel = async (exe: string, level: Level, nla?: boolean) => {
    setBusy(exe);
    setLevelError(null);
    try {
      const cur = levelOf(rows, exe);
      if (cur.id !== null) await changes.revert(cur.id);
      if (nla) await changes.apply("net.qos_nla");
      const a = actionFor(
        level,
        exe,
        kb[exe] ?? cur.kb_per_s ?? DEFAULT_KB_PER_S,
      );
      if (a) await changes.apply(a.id, a.params);
    } catch (e) {
      setLevelError(`${exe}: ${msg(e)}`);
    }
    await refresh();
    setBusy(null);
  };

  const choose = (exe: string, level: Level) => {
    if ((level === "critical" || level === "high") && !nlaSet(rows)) {
      setAsk({ exe, level });
      return;
    }
    void setLevel(exe, level);
  };

  const runTest = async (phase: "idle" | "load") => {
    setTesting(phase);
    setTestError(null);
    try {
      const r = await network.test();
      if (phase === "idle") {
        setIdle(r);
        setLoad(null);
      } else setLoad(r);
    } catch (e) {
      setTestError(msg(e));
    }
    setTesting(null);
  };

  // The service traces the network only while this screen asks, so polling
  // stops when the window is hidden and the trace ends 30 s later.
  useEffect(() => {
    if (!running) return;
    const tick = () => {
      if (document.hidden) return;
      network.live().then(
        (r) => {
          setLive(r);
          setError(null);
        },
        (e) => setError(String(e).replace(/^Error: /, "")),
      );
    };
    tick();
    const t = setInterval(tick, LIVE_MS);
    return () => clearInterval(t);
  }, [running]);

  if (!running) return <ServiceGate data={data} />;

  const apps = live?.apps ?? [];
  const shown = all ? apps : apps.slice(0, TOP);
  const down = apps.reduce((n, a) => n + a.down_bps, 0);
  const up = apps.reduce((n, a) => n + a.up_bps, 0);
  const busiest = apps[0];

  return (
    <>
      <section className="verdict" aria-labelledby="nw">
        <div>
          <h1 id="nw">
            {live === null ? (
              "Watching the network…"
            ) : busiest && busiest.down_bps + busiest.up_bps > 1024 ? (
              <>
                <span className="hl-look">{busiest.name}</span> is using the
                network most: {rate(busiest.down_bps)} down,{" "}
                {rate(busiest.up_bps)} up.
              </>
            ) : (
              <>The network is quiet.</>
            )}
          </h1>
          <p>
            Verity counts each app's traffic from Windows' own network events,
            without a driver. It can limit and tag an app's uploads and block an
            app; without a driver no tool can slow down an app's downloads.
          </p>
        </div>
      </section>

      {live && (
        <div className="readings" aria-label="Whole PC">
          <div>
            <span className="label">Download now</span>
            <span className="v">{rate(down)}</span>
          </div>
          <div>
            <span className="label">Upload now</span>
            <span className="v">{rate(up)}</span>
          </div>
          <div>
            <span className="label">Watching for</span>
            <span className="v">
              {live.since_s}
              <span className="u">s</span>
            </span>
          </div>
        </div>
      )}

      {error && (
        <p className="error-text" role="status">
          {error}
        </p>
      )}
      <AdminRestart error={error} />

      {ask && (
        <section className="banner" aria-labelledby="nla-q">
          <div>
            <h2 id="nla-q">Allow priority tags on this PC?</h2>
            <p>
              Tags for {ask.exe} need one Windows setting ("Do not use NLA") on
              a home PC. It may need a restart to take effect. Verity can undo
              it on the Changes screen.
            </p>
          </div>
          <div className="actions">
            <button
              className="btn primary"
              onClick={() => {
                void setLevel(ask.exe, ask.level, true);
                setAsk(null);
              }}
            >
              Set it and continue
            </button>
            <button
              className="btn"
              onClick={() => {
                void setLevel(ask.exe, ask.level);
                setAsk(null);
              }}
            >
              Continue without it
            </button>
            <button className="link" onClick={() => setAsk(null)}>
              Cancel
            </button>
          </div>
        </section>
      )}

      {levelError && (
        <p className="error-text" role="status">
          {levelError}
        </p>
      )}
      <AdminRestart error={levelError} />

      <section className="chg" aria-labelledby="apps">
        <h2 id="apps" className="section-title">
          Apps using the network
        </h2>
        <div className="sheet">
          <div className="net-row head colhead" aria-hidden="true">
            <span>App</span>
            <span>Down</span>
            <span>Up</span>
            <span>Total</span>
            <span>Level</span>
          </div>
          {live !== null && apps.length === 0 && (
            <p className="grow-msg">
              No app has used the network since this screen opened.
            </p>
          )}
          {shown.map((a) => {
            const cur = levelOf(rows, a.name);
            const note = LEVELS.find((l) => l.id === cur.level)?.note;
            return (
              <div className="net-row" key={a.name}>
                <span className="proc-name">{a.name}</span>
                <span className="proc-num">
                  <span className="sr">Download </span>
                  {rate(a.down_bps)}
                </span>
                <span className="proc-num">
                  <span className="sr">Upload </span>
                  {rate(a.up_bps)}
                </span>
                <span className="proc-num net-total">
                  <span className="sr">Total since opened </span>
                  {bytes(a.down_total + a.up_total)}
                </span>
                {settable(a.name) ? (
                  <span className="net-level">
                    <select
                      className="proc-input"
                      aria-label={`Network level for ${a.name}`}
                      title={note || undefined}
                      value={cur.level}
                      disabled={busy !== null}
                      onChange={(e) => choose(a.name, e.target.value as Level)}
                    >
                      {LEVELS.map((l) => (
                        <option key={l.id} value={l.id}>
                          {l.label}
                        </option>
                      ))}
                    </select>
                    {cur.level === "low" && (
                      <input
                        className="proc-input net-kb"
                        type="number"
                        min={8}
                        max={125000}
                        aria-label={`Upload limit for ${a.name}, KB per second`}
                        title="Upload limit, KB/s. Press Enter to set."
                        defaultValue={cur.kb_per_s ?? DEFAULT_KB_PER_S}
                        disabled={busy !== null}
                        onChange={(e) =>
                          setKb({ ...kb, [a.name]: Number(e.target.value) })
                        }
                        onKeyDown={(e) => {
                          if (e.key === "Enter") void setLevel(a.name, "low");
                        }}
                      />
                    )}
                  </span>
                ) : (
                  <span className="net-level hint" aria-hidden="true">
                    ·
                  </span>
                )}
              </div>
            );
          })}
          {apps.length > TOP && (
            <div className="sheet-foot">
              <span className="hint">
                {all
                  ? `All ${apps.length} apps`
                  : `The ${TOP} busiest of ${apps.length}`}
                .
              </span>
              <button className="link" onClick={() => setAll(!all)}>
                {all ? "Show fewer" : "Show all"}
              </button>
            </div>
          )}
        </div>
        <p className="hint">
          Totals count from when this screen opened. Verity keeps app names and
          byte counts only: no addresses, ports or site names. Levels apply to
          the whole PC, so changing one needs Verity run as administrator.
          {live &&
            live.lost_events > 0 &&
            ` Windows dropped ${live.lost_events} events, so the numbers may be a little low.`}
        </p>
      </section>

      <section className="chg" aria-labelledby="ntest">
        <h2 id="ntest" className="section-title">
          Network test
        </h2>
        <div className="sheet net-test">
          <p>
            Measures how fast your router answers, first with the network quiet,
            then while something big uploads or downloads (start it yourself).
            Each step takes about 10 seconds. Verity contacts only your router.
          </p>
          <div className="actions">
            <button
              className="btn"
              disabled={testing !== null}
              onClick={() => void runTest("idle")}
            >
              {testing === "idle" ? "Measuring…" : "1. Measure while quiet"}
            </button>
            <button
              className="btn"
              disabled={testing !== null || idle === null}
              onClick={() => void runTest("load")}
            >
              {testing === "load" ? "Measuring…" : "2. Measure under load"}
            </button>
          </div>
          {testError && (
            <p className="error-text" role="status">
              {testError}
            </p>
          )}
          <AdminRestart error={testError} />
          {idle && (
            <table className="net-results">
              <thead>
                <tr>
                  <th scope="col"></th>
                  <th scope="col">Typical</th>
                  <th scope="col">Slowest 5%</th>
                  <th scope="col">Jitter</th>
                  <th scope="col">Lost</th>
                </tr>
              </thead>
              <tbody>
                {(
                  [
                    ["Quiet", idle],
                    ["Under load", load],
                  ] as const
                ).map(
                  ([label, r]) =>
                    r && (
                      <tr key={label}>
                        <th scope="row">{label}</th>
                        <td>{ms(r.median_ms)}</td>
                        <td>{ms(r.p95_ms)}</td>
                        <td>
                          {r.jitter_ms === null
                            ? "-"
                            : `${r.jitter_ms.toFixed(1)} ms`}
                        </td>
                        <td>
                          {r.lost} of {r.sent}
                        </td>
                      </tr>
                    ),
                )}
              </tbody>
            </table>
          )}
          {idle && load && <p role="status">{compare(idle, load)}</p>}
        </div>
      </section>
    </>
  );
}
