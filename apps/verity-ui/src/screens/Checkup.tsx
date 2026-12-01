import type { Data, Page } from "../App.tsx";
import { appName, checks, verdict } from "../checks.ts";
import { CheckList, GameArt, gameFor, when } from "../ui.tsx";
import { ServiceGate } from "./ServiceGate.tsx";
import type { SessionRow, SystemInfo } from "../api.ts";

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

/** One recording as an art tile: game art, length and FPS badges, the result underneath. */
export function SessionTile({ s, data, open, current }: { s: SessionRow; data: Data; open: () => void; current?: boolean }) {
  const name = appName(s.summary.exe);
  const st = s.summary.stats;
  const v = verdict(s);
  return (
    <button className="tile" onClick={open} aria-current={current ? "true" : undefined} aria-label={`${name}, ${when(s.started_utc)}`}>
      <div className="thumb">
        <GameArt game={gameFor(s.summary.exe, data.games)} name={name} kind="hero" />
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

export function Checkup({ data, go }: { data: Data; go: (p: Page) => void }) {
  if (data.service?.state !== "running") return <ServiceGate data={data} />;
  if (data.error) return <p className="error-text">{data.error}</p>;
  if (!data.sessions || !data.info) return <p className="hint">Reading this PC…</p>;

  const last = data.sessions[0] ?? null;
  const rows = checks(last, data.info);
  const lastName = last ? appName(last.summary.exe) : "";
  const v = last ? verdict(last) : null;
  const [before, after] = v ? v.headline.split(/ but /) : [];
  const games = data.games ?? [];
  const attention = rows.filter((r) => r.mark === "look" || r.mark === "fix").length;

  return (
    <>
      {last && v ? (
        <section className="hero" aria-labelledby="verdict">
          <GameArt game={gameFor(last.summary.exe, data.games)} name={lastName} kind="hero" />
          <div className="hero-copy">
            <div className="hero-meta">
              <span className="pill">Last session</span>
              <span className="pill">{when(last.started_utc)}</span>
              <span className="pill">{length(last.summary.capture_s)}</span>
            </div>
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
            <div className="actions">
              <button className="btn primary" onClick={() => go({ name: "sessions", id: last.id })}>
                Open session
              </button>
              <button className="btn" onClick={() => go({ name: "record" })}>
                Record again
              </button>
            </div>
          </div>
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
          <section aria-labelledby="games-h">
            <div className="row-head">
              <h2 id="games-h">Your games</h2>
              <button className="link" onClick={() => go({ name: "games" })}>
                {games.length > 0 ? `All ${games.length}` : "Find games"}
              </button>
            </div>
            {games.length > 0 ? (
              <div className="covers">
                {games.map((g) => (
                  <button key={g.id} className="cover" onClick={() => go({ name: "games" })}>
                    <GameArt game={g} name={g.name} kind="capsule" />
                    <span className="name">{g.name}</span>
                  </button>
                ))}
              </div>
            ) : (
              <p className="hint">No games found yet. Open Games to scan your launchers or add one.</p>
            )}
          </section>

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
        </div>

        <aside className="home-side">
          <section className="widget" aria-labelledby="checks-h">
            <h3 id="checks-h">
              Checks
              <small>{attention === 0 ? "All clear" : `${attention} to look at`}</small>
            </h3>
            <CheckList rows={rows} />
          </section>
          <ThisPc info={data.info} />
        </aside>
      </div>
    </>
  );
}
