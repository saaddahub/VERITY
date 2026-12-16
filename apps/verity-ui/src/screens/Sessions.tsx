import { useCallback, useEffect, useMemo, useState } from "react";
import { api, type DoctorReport, type Session, type SessionRow, type StoryData, type SystemInfo, type Trace as TraceData } from "../api.ts";
import type { Data, Page } from "../App.tsx";
import { checks, sessionName, verdict } from "../checks.ts";
import { CheckList, FrameThumb, GameArt, gameFor, Icon, when } from "../ui.tsx";
import { ServiceGate } from "./ServiceGate.tsx";
import { Headline } from "./Headline.tsx";
import { Trace, type Lane } from "./Trace.tsx";
import { StoryPanel, kindLabel } from "./Story.tsx";
import { Findings } from "./Findings.tsx";

/** Lanes for the trace: reported causes first, then the busiest other kinds. */
/** 209 → "3.5 min", 12 → "12 s". */
const pausedText = (s: number) => (s >= 60 ? `${(s / 60).toFixed(1)} min` : `${Math.round(s)} s`);

function lanesFrom(story: StoryData | null): Lane[] {
  if (!story) return [];
  const causeKinds = new Set(story.story.causes.map((c) => c.kind));
  const byKind = new Map<string, Lane["events"]>();
  for (const e of story.events) {
    if (!kindLabel[e.kind]) continue;
    const list = byKind.get(e.kind) ?? [];
    list.push({ qpc: e.qpc, ticks: e.duration_ticks });
    byKind.set(e.kind, list);
  }
  return [...byKind.entries()]
    .sort((a, b) => Number(causeKinds.has(b[0])) - Number(causeKinds.has(a[0])) || b[1].length - a[1].length)
    .slice(0, 6)
    .map(([kind, events]) => ({ label: kindLabel[kind], cause: causeKinds.has(kind), events }));
}

export function Sessions({ data, selected, go }: { data: Data; selected?: number; go: (p: Page) => void }) {
  if (data.service?.state !== "running") return <ServiceGate data={data} />;
  if (data.error) return <p className="error-text">{data.error}</p>;
  if (!data.sessions) return <p className="hint">Loading sessions…</p>;
  if (data.sessions.length === 0) {
    return (
      <div className="panel empty">
        <h2>No recordings yet</h2>
        <p>Record a game or app and its results land here, newest first.</p>
        <button className="btn primary" onClick={() => go({ name: "record" })}>
          Record an app
        </button>
      </div>
    );
  }
  const current = data.sessions.find((s) => s.id === selected) ?? data.sessions[0];

  return (
    <div className="sessions">
      <div className="panel slist" role="list" aria-label="Recordings">
        {data.sessions.map((s) => {
          const v = verdict(s, data.games);
          const name = sessionName(s.summary.exe, data.games);
          return (
            <button
              key={s.id}
              role="listitem"
              className="srow"
              aria-current={s.id === current.id ? "true" : undefined}
              onClick={() => go({ name: "sessions", id: s.id })}
            >
              <span className="thumb" aria-hidden="true">
                <GameArt game={gameFor(s.summary.exe, data.games)} name={name} kind="hero" fallback={<FrameThumb id={s.id} chunks={s.frame_chunks} />} />
              </span>
              <span>
                <span className="name">
                  <span className={`dot ${v.mark}`} aria-hidden="true" /> {name}
                </span>
                <span className="when" style={{ display: "block" }}>
                  #{s.id} · {when(s.started_utc)}
                </span>
              </span>
              <span className="fps reading">
                {s.summary.stats.avg_fps.toFixed(1)}
                <small>{s.hitches.count} stutters</small>
              </span>
            </button>
          );
        })}
      </div>
      <Detail key={current.id} session={current} data={data} go={go} />
    </div>
  );
}

/** Doctor's session findings; quick checks if the service predates Doctor. */
function SessionDoctor({ session, info, go }: { session: SessionRow; info: SystemInfo | null; go: (p: Page) => void }) {
  const [report, setReport] = useState<DoctorReport | null>(null);
  const [error, setError] = useState<string | null>(null);
  const run = useCallback(() => {
    api.doctor(session.id).then(setReport, (e) => setError(String(e)));
  }, [session.id]);
  useEffect(run, [run]);
  if (error)
    return (
      <section className="widget" aria-labelledby="sc">
        <h3 id="sc">Checks for this recording</h3>
        <CheckList rows={checks(session, info).filter((c) => c.system === "Graphics" || c.system === "Verity itself")} />
      </section>
    );
  return (
    <Findings
      title="What held this session back"
      findings={report ? report.findings.filter((f) => f.kind === "session") : null}
      fixed={report?.verified_fixed}
      checked={report?.rules_checked.length ?? 0}
      onFixed={run}
      openChanges={() => go({ name: "changes" })}
    />
  );
}

function Detail({ session, data, go }: { session: SessionRow; data: Data; go: (p: Page) => void }) {
  const info: SystemInfo | null = data.info;
  const [full, setFull] = useState<Session | null>(null);
  const [trace, setTrace] = useState<TraceData | null>(null);
  const [traceError, setTraceError] = useState<string | null>(null);
  const [exported, setExported] = useState<string | null>(null);
  const [exporting, setExporting] = useState(false);
  const [story, setStory] = useState<StoryData | null>(null);
  const [storyError, setStoryError] = useState<string | null>(null);
  const lanes = useMemo(() => lanesFrom(story), [story]);
  const s = session.summary;
  const st = s.stats;
  const gaps = full?.summary.capture_gaps.length ?? 0;

  useEffect(() => {
    // The list row has no per-stutter detail; the trace needs the full session.
    api.session(session.id).then(setFull, (e) => setTraceError(String(e)));
    api.trace(session.id, session.frame_chunks).then(setTrace, (e) => setTraceError(String(e)));
    api.story(session.id).then(setStory, (e) => setStoryError(String(e)));
  }, [session.id, session.frame_chunks]);

  const exportCsv = async () => {
    setExporting(true);
    try {
      setExported(`Saved to ${await api.exportCsv(session.id, session.frame_chunks)}`);
    } catch (e) {
      setExported(`Couldn't save the file: ${String(e)}`);
    } finally {
      setExporting(false);
    }
  };

  return (
    <div className="session-detail">
      <section className="hero short" aria-labelledby="sv">
        <GameArt game={gameFor(s.exe, data.games)} name={sessionName(s.exe, data.games)} kind="hero" />
        <div className="hero-copy">
          <Headline id="sv" v={verdict(session, data.games)} />
          {st.frame_count > 0 && (
            <div className="hero-stats">
              <div>
                <b>
                  {st.avg_fps.toFixed(1)}
                  <small>FPS</small>
                </b>
                <span>Average</span>
              </div>
              <div>
                <b>
                  {st.low_1pct_fps.toFixed(1)}
                  <small>FPS</small>
                </b>
                <span>Slowest 1%</span>
              </div>
              <div>
                <b>
                  {st.low_01pct_fps.toFixed(1)}
                  <small>FPS</small>
                </b>
                <span>Slowest 0.1%</span>
              </div>
              <div>
                <b>
                  {session.hitches.count}
                  {session.hitches.count > 0 && <small>{st.hitch_rate_per_min.toFixed(1)}/min</small>}
                </b>
                <span>Stutters</span>
              </div>
            </div>
          )}
          <div className="hero-foot">
            <div className="actions">
              <button className="btn" onClick={exportCsv} disabled={exporting}>
                <Icon name="download" />
                {exporting ? "Saving…" : "Export CSV"}
              </button>
            </div>
            <span className="pill">{when(session.started_utc)}</span>
            <span className="pill">{s.capture_s.toFixed(1)} s recorded</span>
            <span className="pill">first {s.warmup_excluded_s.toFixed(0)} s left out</span>
            {(s.stats.paused_s ?? 0) >= 1 && (
              <span className="pill" title="The game showed nothing new, usually because it was minimised or in the background. Left out of every number.">
                paused {pausedText(s.stats.paused_s ?? 0)}, left out
              </span>
            )}
          </div>
        </div>
      </section>
      {exported && (
        <p className="hint" role="status">
          {exported}
        </p>
      )}

      <section className="panel trace-panel" aria-labelledby="th">
        <div className="trace-head">
          <h2 id="th">Frame time</h2>
          <div className="legend">
            <span>
              <i /> milliseconds per frame
            </span>
            <span>
              <i className="h" /> stutter
            </span>
          </div>
        </div>
        {trace && full ? (
          <Trace data={trace} hitches={full.summary.stats.hitch_groups} lanes={lanes} freq={story?.qpc_freq} />
        ) : traceError ? (
          <p className="error-text">Couldn't load the frames: {traceError}</p>
        ) : (
          <div className="trace-canvas" aria-busy="true" />
        )}
        <p className="trace-foot">
          {s.total_frames.toLocaleString()} frames · pacing spread {st.pacing_spread_ms.toFixed(2)} ms · {st.duration_s.toFixed(1)} s counted
          {gaps > 0 && ` · ${gaps} short ${gaps === 1 ? "gap" : "gaps"} in the recording, not counted as stutter`}
          {` · measuring used ${s.overhead_cpu_pct.toFixed(2)}% CPU`}
        </p>
      </section>

      {st.frame_count > 0 && <StoryPanel data={story} error={storyError} />}

      <SessionDoctor session={session} info={info} go={go} />
    </div>
  );
}
