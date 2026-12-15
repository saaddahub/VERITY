import {
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { animate, stagger } from "animejs";
import { api, type ArtKind, type Game, type Mark, type Thumb } from "./api.ts";
import { markLabel, type Check } from "./checks.ts";
import { yScale } from "./traceScale.ts";

const cssVar = (name: string) =>
  getComputedStyle(document.documentElement).getPropertyValue(name).trim();

/** A session's own frame time as its picture, for games without cover art.
 *  Loads only once the tile scrolls into view; slow spikes draw in amber. */
export function FrameThumb({ id, chunks }: { id: number; chunks: number }) {
  const ref = useRef<HTMLCanvasElement>(null);
  const [thumb, setThumb] = useState<Thumb | null>(null);
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    let live = true;
    const io = new IntersectionObserver((seen) => {
      if (!seen.some((e) => e.isIntersecting)) return;
      io.disconnect();
      void api.sessionThumb(id, chunks).then((t) => live && setThumb(t));
    });
    io.observe(el);
    return () => {
      live = false;
      io.disconnect();
    };
  }, [id, chunks]);
  useEffect(() => {
    const el = ref.current;
    if (!el || !thumb) return;
    const draw = () => {
      const dpr = window.devicePixelRatio || 1;
      const w = el.clientWidth;
      const h = el.clientHeight;
      el.width = Math.round(w * dpr);
      el.height = Math.round(h * dpr);
      const g = el.getContext("2d");
      if (!g || w === 0) return;
      g.setTransform(dpr, 0, 0, dpr, 0, 0);
      const { top } = yScale(thumb.hi);
      const lows = thumb.lo
        .filter((v): v is number => v !== null)
        .sort((a, b) => a - b);
      const typical = lows[Math.floor(lows.length / 2)] ?? top;
      const pad = h * 0.2;
      const y = (ms: number) =>
        h - pad - (Math.min(ms, top) / top) * (h - pad * 1.6);
      const col = w / thumb.hi.length;
      g.lineWidth = Math.max(1.5, col * 0.55);
      g.lineCap = "round";
      thumb.hi.forEach((hi, i) => {
        const lo = thumb.lo[i];
        if (hi === null || lo === null) return;
        const x = i * col + col / 2;
        g.strokeStyle = hi > typical * 2 ? cssVar("--look") : cssVar("--ink-3");
        g.beginPath();
        g.moveTo(x, y(lo) + 1);
        g.lineTo(x, y(hi) - 1);
        g.stroke();
      });
    };
    draw();
    const ro = new ResizeObserver(draw);
    ro.observe(el);
    return () => ro.disconnect();
  }, [thumb]);
  return <canvas ref={ref} className="art thumbtrace" aria-hidden="true" />;
}

const reduced = () =>
  window.matchMedia("(prefers-reduced-motion: reduce)").matches;

/** Icons are authored SVG in one 1.5px stroke. */
export type IconName =
  | "home"
  | "checkup"
  | "sessions"
  | "record"
  | "games"
  | "storage"
  | "changes"
  | "security"
  | "processes"
  | "network"
  | "settings"
  | "lab"
  | "refresh"
  | "download"
  | "stop"
  | "undo"
  | "close";

/** The service refuses machine-wide changes from a client that is not elevated
 *  (docs/09-safety.md, 5), and says so in these words. */
export const needsAdmin = (error: string | null | undefined): boolean =>
  !!error && error.includes("needs Verity run as administrator");

/** Under an error that needs administrator rights: one button that opens
 *  Verity again with them, through the Windows prompt. */
export function AdminRestart({ error }: { error: string | null | undefined }) {
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState<string | null>(null);
  if (!needsAdmin(error)) return null;
  const restart = () => {
    setBusy(true);
    setFailed(null);
    api.restartElevated().catch((e) => {
      setBusy(false);
      setFailed(String(e).replace(/^Error: /, ""));
    });
  };
  return (
    <div className="admin-restart">
      <button className="btn" onClick={restart} disabled={busy}>
        {busy ? "Waiting for Windows…" : "Restart as administrator"}
      </button>
      {failed && (
        <p className="error-text" role="status">
          {failed}
        </p>
      )}
    </div>
  );
}

export function Icon({ name }: { name: IconName }) {
  const p = {
    home: "M3.5 9.5 10 4l6.5 5.5M5.5 8v7.5a1 1 0 0 0 1 1h2.5v-4.5h2v4.5h2.5a1 1 0 0 0 1-1V8",
    checkup: "M4 5h12M4 10h12M4 15h7M14 14l2 2 3-4",
    sessions: "M4 5h13M4 10h13M4 15h13",
    record:
      "M10 4a6 6 0 1 0 0 12a6 6 0 1 0 0-12zM10 8a2 2 0 1 0 0 4a2 2 0 1 0 0-4z",
    refresh: "M15.5 7A6 6 0 1 0 16 12M16 4v3.5h-3.5",
    download: "M10 4v9M6 9.5l4 4 4-4M4.5 16h11",
    games:
      "M6.5 6.5h7a4 4 0 0 1 3.9 4.8l-.6 2.8a1.9 1.9 0 0 1-3.3.8L12 13H8l-1.5 1.9a1.9 1.9 0 0 1-3.3-.8l-.6-2.8a4 4 0 0 1 3.9-4.8zM6.5 9v2.5M5.25 10.25h2.5M13 10h.01M14.5 11.5h.01",
    stop: "M6 6h8v8H6z",
    storage:
      "M4 11.5h12a1 1 0 0 1 1 1V15a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1v-2.5a1 1 0 0 1 1-1zM4.2 11.5 6 4.5h8l1.8 7M13.5 13.75h.01",
    undo: "M7.5 6 4 9.5 7.5 13M4.5 9.5h7a4.5 4.5 0 0 1 0 9H9",
    changes: "M4.5 10a5.5 5.5 0 1 0 1.6-3.9M4 4v3h3M10 7v3.25l2.25 1.5",
    close: "M6 6l8 8M14 6l-8 8",
    processes:
      "M6.5 5.5h7a1 1 0 0 1 1 1v7a1 1 0 0 1-1 1h-7a1 1 0 0 1-1-1v-7a1 1 0 0 1 1-1zM8.5 8.5h3v3h-3zM8 3v2.5M12 3v2.5M8 14.5V17M12 14.5V17M3 8h2.5M3 12h2.5M14.5 8H17M14.5 12H17",
    network: "M6 15V9M10 15V5M14 15v-4M4 17h12",
    lab: "M8 3.5h4M8.75 3.5v4.75L4.6 14.9a1 1 0 0 0 .85 1.6h9.1a1 1 0 0 0 .85-1.6L11.25 8.25V3.5M6.5 12.5h7",
    settings:
      "M4 6.5h6M14 6.5h2M4 13.5h2M10 13.5h6M12 4.5v4M8 11.5v4",
    security:
      "M10 3.5l5.5 2v4.25c0 3.4-2.35 5.9-5.5 6.75-3.15-.85-5.5-3.35-5.5-6.75V5.5zM7.75 10l1.6 1.6 2.9-3.1",
  }[name];
  return (
    <svg
      width="20"
      height="20"
      viewBox="0 0 20 20"
      fill="none"
      aria-hidden="true"
    >
      <path
        d={p}
        stroke="currentColor"
        strokeWidth="1.5"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

/** Verity's mark: the split V, white on a black tile (design/logo, small cut). */
export function Logo() {
  return (
    <svg
      width="30"
      height="30"
      viewBox="0 0 64 64"
      aria-label="Verity"
      role="img"
    >
      <rect width="64" height="64" rx="15" fill="#000000" />
      <g fill="#ffffff" transform="translate(6.6 6.4) scale(.8)">
        <path d="M7 11h15l10 40h-6z" />
        <path d="M45 11h6L39.5 51h-5.5z" />
      </g>
    </svg>
  );
}

/** Only Steam keeps cover art on this PC; other games get a compact row, never an empty poster. */
export const hasArt = (g: Game) => g.source === "steam";

/** The library game a session belongs to, matched by exe file name. */
export function gameFor(exe: string, games: Game[] | null): Game | null {
  const base = (p: string) => (p.split(/[\\/]/).pop() ?? p).toLowerCase();
  const want = base(exe);
  return games?.find((g) => base(g.exe_path) === want) ?? null;
}

/** "BOMBANANA! Demo" → "BD", "VALORANT" → "V". */
export const initials = (name: string) =>
  name
    .split(/[^\p{L}\p{N}]+/u)
    .filter(Boolean)
    .slice(0, 2)
    .map((w) => w[0].toUpperCase())
    .join("");

/** A game's art: Steam's cached image when there is one, otherwise a plain
 *  graphite tile with the game's initials, so colour only ever comes from real art. */
export function GameArt({
  game,
  name,
  kind,
  fallback,
}: {
  game?: Game | null;
  name: string;
  kind: ArtKind;
  fallback?: ReactNode;
}) {
  const appid = game?.source === "steam" ? game.launcher_id : null;
  const [url, setUrl] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    setUrl(null);
    if (appid) void api.coverArt(appid, kind).then((u) => live && setUrl(u));
    return () => {
      live = false;
    };
  }, [appid, kind]);
  if (url) {
    return (
      <div className="art">
        <img src={url} alt="" />
      </div>
    );
  }
  if (fallback) return <>{fallback}</>;
  return (
    <div className="art drawn" aria-hidden="true">
      <span>{initials(name)}</span>
    </div>
  );
}

/** Checks as a short list with a state dot, for side columns. */
export function CheckList({ rows }: { rows: Check[] }) {
  return (
    <ul className="clist">
      {rows.map((r) => (
        <li key={r.system}>
          <span
            className={`dot ${r.mark === "none" ? "" : r.mark}`}
            role="img"
            aria-label={markLabel[r.mark]}
          />
          <b>
            {r.system}
            <span>{r.reading}</span>
          </b>
          <p>{r.note}</p>
        </li>
      ))}
    </ul>
  );
}

/** The three-position inspection mark. Its final state is plain CSS, so the
 *  sheet reads correctly even if the animation never runs. */
export function MarkCells({ mark }: { mark: Mark }) {
  const cells: Mark[] = ["ok", "look", "fix"];
  return (
    <div
      className={`mark${mark === "none" ? " unchecked" : ""}`}
      role="img"
      aria-label={markLabel[mark]}
    >
      {cells.map((c) => (
        <span key={c} className={c === mark ? `on ${c}` : undefined}>
          <i data-fill={c === mark ? "" : undefined} />
          <em>{c === "ok" ? "OK" : c === "look" ? "Look" : "Fix"}</em>
        </span>
      ))}
    </div>
  );
}

/** The signature: the inspection sheet, whose marks tick into place row by row. */
export function Sheet({ rows, foot }: { rows: Check[]; foot: string }) {
  const ref = useRef<HTMLDivElement>(null);
  const key = rows.map((r) => r.system + r.mark).join("|");
  useLayoutEffect(() => {
    if (!ref.current || reduced()) return;
    const fills = ref.current.querySelectorAll("[data-fill]");
    const anim = animate(fills, {
      opacity: { from: 0 },
      scaleX: { from: 0.2 },
      duration: 520,
      delay: stagger(90, { start: 140 }),
      ease: "out(4)",
    });
    return () => {
      anim.revert();
    };
  }, [key]);
  return (
    <div className="sheet" ref={ref}>
      <div className="sheet-row head colhead" aria-hidden="true">
        <span>System</span>
        <span>Reading</span>
        <span>Limit</span>
        <span>Check</span>
        <span>Note</span>
      </div>
      {rows.map((r) => (
        <div className="sheet-row" key={r.system}>
          <span className="sys">{r.system}</span>
          <span className="rd">{r.reading}</span>
          <span className="lim">{r.limit}</span>
          <MarkCells mark={r.mark} />
          <span className="note">{r.note}</span>
        </div>
      ))}
      <div className="sheet-foot">
        <span>{foot}</span>
        <span className="count">
          {rows.length} checks ·{" "}
          {rows.filter((r) => r.mark === "look" || r.mark === "fix").length}{" "}
          need attention
        </span>
      </div>
    </div>
  );
}

export function Readings({
  items,
}: {
  items: { label: string; value: string; unit?: string; word?: boolean }[];
}) {
  return (
    <dl className="readings" style={{ margin: 0 }}>
      {items.map((i) => (
        <div key={i.label}>
          <dt className="label">{i.label}</dt>
          <dd style={{ margin: 0 }}>
            {i.word ? (
              <span className="word">{i.value}</span>
            ) : (
              <span className="v reading">
                {i.value}
                {i.unit && <span className="u">{i.unit}</span>}
              </span>
            )}
          </dd>
        </div>
      ))}
    </dl>
  );
}

export const when = (utc: string) =>
  new Date(utc).toLocaleString(undefined, {
    day: "numeric",
    month: "short",
    hour: "2-digit",
    minute: "2-digit",
  });
