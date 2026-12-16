import { useCallback, useEffect, useState } from "react";
import type { Data, Page } from "../App.tsx";
import { checks, sessionName, verdict } from "../checks.ts";
import { CheckList, FrameThumb, GameArt, gameFor, hasArt, initials, when } from "../ui.tsx";
import { ServiceGate } from "./ServiceGate.tsx";
import { Trace } from "./Trace.tsx";
import { Findings } from "./Findings.tsx";
import { api, type DoctorReport, type HitchGroup, type SessionRow, type SystemInfo, type Trace as TraceData } from "../api.ts";
import type { Check } from "../checks.ts";

const tidy = (s: string) => s.replace(/\(R\)|\(TM\)/g, "").replace(/\s+/g, " ").trim();
const length = (s: number) => (s >= 3600 ? `${Math.floor(s / 3600)}h ${Math.round((s % 3600) / 60)}m` : s >= 60 ? `${Math.round(s / 60)} min` : `${s.toFixed(0)} s`);
const clock = (s: number) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`;

function ThisPc({ info }: { info: SystemInfo }) {
  const w = info.windows;
  const d = info.displays[0];
  const kinds = info.cpu.logical.map((l) => l.kind);
  const perf = kinds.filter((k) => k === "performance").length;
  const cores = perf > 0 ? `${perf} performance + ${kinds.length - perf} efficiency threads` : `${kinds.length} threads`;
  const items = [
    ["Windows", `${w.build >= 22000 ? "Windows 11" : "Windows 10"}${w.display_version ? ` ${w.display_version}` : ""}`, `build ${w.build}.${w.ubr}`],
    ["Processor", tidy(info.cpu.model).replace(/ @ .*$/, ""), cores],
    ...info.gpus.map((g) => ["Graphics", tidy(g.name), `${(g.dedicated_vram_bytes / 2 ** 30).toFixed(1)} GB own memory`]),
    ...(d ? [["Display", `${d.width} × ${d.height}`, `${d.current_hz} Hz of ${d.max_hz} Hz`]] : []),
  ];
  return (
    <section className="widget" aria-labelledby="pc-h">
      <h3 id="pc-h">This PC</h3>
      <dl className="kv">
        {items.map(([k, v, sub]) => (
          <div key={k + v}>
            <dt>{k}</dt>
            <dd>
              {v}
              <small>{sub}</small>
            </dd>
          </div>
        ))}
      </dl>
    </section>
  );
}

/** The last session's frame time, full size beside its verdict. */
function HeroTrace({ s }: { s: SessionRow }) {
  const [trace, setTrace] = useState<TraceData | null>(null);
  const [hitches, setHitches] = useState<HitchGroup[] | null>(null);
  useEffect(() => {
    let live = true;
    api.trace(s.id, s.frame_chunks).then((t) => live && setTrace(t), () => {});
    api.session(s.id).then((f) => live && setHitches(f.summary.stats.hitch_groups), () => {});
    return () => {
      live = false;
    };
  }, [s.id, s.frame_chunks]);
  return (
    <section className="hero-trace" aria-labelledby="ht">
      <h2 id="ht">
        Frame time
        <small>ms per frame · stutters in amber</small>
      </h2>
      {trace && hitches ? <Trace data={trace} hitches={hitches} /> : <div className="trace-canvas" aria-busy="true" />}
    </section>
  );
}

/** One recording as an art tile: game art, length and FPS badges, the result underneath. */
export function SessionTile({ s, data, open, current }: { s: SessionRow; data: Data; open: () => void; current?: boolean }) {
  const name = sessionName(s.summary.exe, data.games);
  const st = s.summary.stats;
  const v = verdict(s, data.games);
  return (
    <button className="tile" onClick={open} aria-current={current ? "true" : undefined} aria-label={`${name}, ${when(s.started_utc)}`}>
      <div className="thumb">
        <GameArt game={gameFor(s.summary.exe, data.games)} name={name} kind="hero" fallback={<FrameThumb id={s.id} chunks={s.frame_chunks} />} />
        {st.frame_count > 0 && (
          <span className="badge tl">
            <span className={`dot ${v.mark === "none" ? "" : v.mark}`} />
            {st.avg_fps.toFixed(0)} FPS
          </span>
        )}
        <span className="badge br">{clock(s.summary.capture_s)}</span>
      </div>
      <div className="body">
        <span className="title">{name}</span>
        <span className="sub">
          {st.frame_count > 0 ? <span>1% low {st.low_1pct_fps.toFixed(0)} FPS</span> : <span>Too short to judge</span>}
          <span>
            {s.hitches.count} {s.hitches.count === 1 ? "stutter" : "stutters"}
          </span>
          <span>{when(s.started_utc)}</span>
        </span>
      </div>
    </button>
  );
}

/** "3 sessions · 142 FPS" (the last one), or "Not played yet". */
function playedLine(exePath: string, sessions: SessionRow[]): string {
  const base = (p: string) => (p.split(/[\\/]/).pop() ?? p).toLowerCase();
  const mine = sessions.filter((s) => base(s.summary.exe) === base(exePath));
  if (mine.length === 0) return "Not played yet";
  const fps = mine[0].summary.stats.frame_count > 0 ? ` · ${mine[0].summary.stats.avg_fps.toFixed(0)} FPS` : "";
  return `${mine.length} ${mine.length === 1 ? "session" : "sessions"}${fps}`;
}

/** Doctor over this PC and the last session. An older service without
 *  Doctor falls back to the quick checks the app computes itself. */
function HomeDoctor({ lastId, rows, go }: { lastId: number | undefined; rows: Check[]; go: (p: Page) => void }) {
  const [report, setReport] = useState<DoctorReport | null>(null);
  const [error, setError] = useState<string | null>(null);
  const run = useCallback(() => {
    api.doctor(lastId).then(setReport, (e) => setError(String(e)));
  }, [lastId]);
  useEffect(run, [run]);
  if (error) {
    const attention = rows.filter((r) => r.mark === "look" || r.mark === "fix").length;
    return (
      <section className="widget" aria-labelledby="checks-h">
        <h3 id="checks-h">
          Checks
          <small>{attention === 0 ? "All clear" : `${attention} to look at`}</small>
        </h3>
        <CheckList rows={rows} />
        <p className="hint">Restart the Verity service from this version to get the full checkup.</p>
      </section>
    );
  }
  return (
    <Findings
      title="Checkup"
      findings={report?.findings ?? null}
      checked={report?.rules_checked.length ?? 0}
      onFixed={run}
      openChanges={() => go({ name: "changes" })}
    />
  );
}

export function Checkup({ data, go }: { data: Data; go: (p: Page) => void }) {
  if (data.service?.state !== "running") return <ServiceGate data={data} />;
  if (data.error) return <p className="error-text">{data.error}</p>;
  if (!data.sessions || !data.info) return <p className="hint">Reading this PC…</p>;

  const last = data.sessions[0] ?? null;
  const rows = checks(last, data.info);
  const lastName = last ? sessionName(last.summary.exe, data.games) : "";
  const v = last ? verdict(last, data.games) : null;
  const [before, after] = v ? v.headline.split(/ but /) : [];
  const games = data.games ?? [];

  return (
    <>
      {last && v ? (
        <section className={`hero${last.summary.stats.frame_count > 0 ? " with-trace" : ""}`} aria-labelledby="verdict">
          <GameArt game={gameFor(last.summary.exe, data.games)} name={lastName} kind="hero" />
          <div className="hero-copy">
            <h1 id="verdict">
              {after ? (
                <>
                  {before} but <span className={`hl-${v.mark}`}>{after}</span>
                </>
              ) : (
                v.headline
              )}
            </h1>
            {last.summary.stats.frame_count > 0 ? (
              <div className="hero-stats">
                <div>
                  <b>
                    {last.summary.stats.avg_fps.toFixed(0)}
                    <small>FPS</small>
                  </b>
                  <span>Average</span>
                </div>
                <div>
                  <b>
                    {last.summary.stats.low_1pct_fps.toFixed(0)}
                    <small>FPS</small>
                  </b>
                  <span>Slowest 1%</span>
                </div>
                <div>
                  <b>{last.hitches.count}</b>
                  <span>Stutters</span>
                </div>
              </div>
            ) : (
              <p>{v.detail}</p>
            )}
            <div className="hero-foot">
              <div className="actions">
                <button className="btn primary" onClick={() => go({ name: "sessions", id: last.id })}>
                  Open session
                </button>
                <button className="btn" onClick={() => go({ name: "record" })}>
                  Record again
                </button>
              </div>
              <span className="pill">Played {when(last.started_utc)}</span>
              <span className="pill">{length(last.summary.capture_s)}</span>
            </div>
          </div>
          {last.summary.stats.frame_count > 0 && <HeroTrace s={last} />}
        </section>
      ) : (
        <section className="hero" aria-labelledby="verdict">
          <div className="hero-copy">
            <h1 id="verdict">Play a game and Verity tells you how it ran.</h1>
            <p>Turn on Session Mode and start any game in your library, or record any app by hand. Recording never changes anything on this PC.</p>
            <div className="actions">
              <button className="btn primary" onClick={() => go({ name: "games" })}>
                Open your games
              </button>
              <button className="btn" onClick={() => go({ name: "record" })}>
                Record an app
              </button>
            </div>
          </div>
        </section>
      )}

      <div className="home-cols">
        <div className="home-main">
          <section aria-labelledby="recent-h">
            <div className="row-head">
              <h2 id="recent-h">Recent sessions</h2>
              {data.sessions.length > 0 && (
                <button className="link" onClick={() => go({ name: "sessions" })}>
                  All {data.sessions.length}
                </button>
              )}
            </div>
            {data.sessions.length > 0 ? (
              <div className="tiles">
                {data.sessions.slice(0, 8).map((s) => (
                  <SessionTile key={s.id} s={s} data={data} open={() => go({ name: "sessions", id: s.id })} />
                ))}
              </div>
            ) : (
              <p className="hint">Sessions appear here after you play with Session Mode on, or record an app.</p>
            )}
          </section>
          <section aria-labelledby="games-h">
            <div className="row-head">
              <h2 id="games-h">Your games</h2>
              <button className="link" onClick={() => go({ name: "games" })}>
                {games.length > 0 ? `All ${games.length}` : "Find games"}
              </button>
            </div>
            {games.some(hasArt) && (
              <div className="covers">
                {games.filter(hasArt).map((g) => (
                  <button key={g.id} className="cover" onClick={() => go({ name: "games" })}>
                    <GameArt game={g} name={g.name} kind="capsule" />
                    <span className="name">{g.name}</span>
                    <span className="sub">{playedLine(g.exe_path, data.sessions ?? [])}</span>
                  </button>
                ))}
              </div>
            )}
            {games.some((g) => !hasArt(g)) && (
              <ul className="gcompact slim" aria-label="Games without cover art">
                {games
                  .filter((g) => !hasArt(g))
                  .map((g) => (
                    <li key={g.id}>
                      <span className="mono" aria-hidden="true">
                        {initials(g.name)}
                      </span>
                      <span className="who">
                        <span className="name">{g.name}</span>
                        <span className="src">{playedLine(g.exe_path, data.sessions ?? [])}</span>
                      </span>
                    </li>
                  ))}
              </ul>
            )}
            {games.length === 0 && (
              <p className="hint">No games found yet. Open Games to scan your launchers or add one.</p>
            )}
          </section>

        </div>

        <aside className="home-side">
          <HomeDoctor lastId={last?.id} rows={rows} go={go} />
          <ThisPc info={data.info} />
        </aside>
      </div>
    </>
  );
}
