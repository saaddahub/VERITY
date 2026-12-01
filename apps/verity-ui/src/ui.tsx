import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { animate, stagger } from "animejs";
import { api, type ArtKind, type Game, type Mark } from "./api.ts";
import { markLabel, type Check } from "./checks.ts";

const reduced = () => window.matchMedia("(prefers-reduced-motion: reduce)").matches;

/** Icons are authored SVG in one 1.5px stroke. */
export type IconName = "home" | "checkup" | "sessions" | "record" | "games" | "storage" | "changes" | "security" | "refresh" | "download" | "stop" | "undo" | "close";

export function Icon({ name }: { name: IconName }) {
  const p = {
    home: "M3.5 9.5 10 4l6.5 5.5M5.5 8v7.5a1 1 0 0 0 1 1h2.5v-4.5h2v4.5h2.5a1 1 0 0 0 1-1V8",
    checkup: "M4 5h12M4 10h12M4 15h7M14 14l2 2 3-4",
    sessions: "M4 5h13M4 10h13M4 15h13",
    record: "M10 4a6 6 0 1 0 0 12a6 6 0 1 0 0-12zM10 8a2 2 0 1 0 0 4a2 2 0 1 0 0-4z",
    refresh: "M15.5 7A6 6 0 1 0 16 12M16 4v3.5h-3.5",
    download: "M10 4v9M6 9.5l4 4 4-4M4.5 16h11",
    games: "M6.5 6.5h7a4 4 0 0 1 3.9 4.8l-.6 2.8a1.9 1.9 0 0 1-3.3.8L12 13H8l-1.5 1.9a1.9 1.9 0 0 1-3.3-.8l-.6-2.8a4 4 0 0 1 3.9-4.8zM6.5 9v2.5M5.25 10.25h2.5M13 10h.01M14.5 11.5h.01",
    stop: "M6 6h8v8H6z",
    storage: "M4 11.5h12a1 1 0 0 1 1 1V15a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1v-2.5a1 1 0 0 1 1-1zM4.2 11.5 6 4.5h8l1.8 7M13.5 13.75h.01",
    undo: "M7.5 6 4 9.5 7.5 13M4.5 9.5h7a4.5 4.5 0 0 1 0 9H9",
    changes: "M4.5 10a5.5 5.5 0 1 0 1.6-3.9M4 4v3h3M10 7v3.25l2.25 1.5",
    close: "M6 6l8 8M14 6l-8 8",
    security: "M10 3.5l5.5 2v4.25c0 3.4-2.35 5.9-5.5 6.75-3.15-.85-5.5-3.35-5.5-6.75V5.5zM7.75 10l1.6 1.6 2.9-3.1",
  }[name];
  return (
    <svg width="20" height="20" viewBox="0 0 20 20" fill="none" aria-hidden="true">
      <path d={p} stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

/** Verity's mark: a checked V on a violet tile. */
export function Logo() {
  return (
    <svg width="30" height="30" viewBox="0 0 30 30" aria-label="Verity" role="img">
      <rect width="30" height="30" rx="9" fill="#8b7dff" />
      <path d="M8.5 10.5 15 21l6.5-10.5" fill="none" stroke="#0d0b1f" strokeWidth="3.2" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

/** The library game a session belongs to, matched by exe file name. */
export function gameFor(exe: string, games: Game[] | null): Game | null {
  const base = (p: string) => (p.split(/[\\/]/).pop() ?? p).toLowerCase();
  const want = base(exe);
  return games?.find((g) => base(g.exe_path) === want) ?? null;
}

const hue = (s: string) => [...s].reduce((h, c) => (h * 31 + c.charCodeAt(0)) % 360, 7);

/** A game's art: Steam's cached image when there is one, otherwise a drawn
 *  tile in a colour derived from the name, so every game still has a face. */
export function GameArt({ game, name, kind }: { game?: Game | null; name: string; kind: ArtKind }) {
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
  const h = hue(name);
  return (
    <div
      className="art drawn"
      aria-hidden="true"
      style={{ background: `radial-gradient(120% 90% at 85% 10%, hsl(${h} 72% 46%), hsl(${(h + 30) % 360} 60% 16%) 70%)` }}
    >
      <span>{name}</span>
    </div>
  );
}

/** Checks as a short list with a state dot, for side columns. */
export function CheckList({ rows }: { rows: Check[] }) {
  return (
    <ul className="clist">
      {rows.map((r) => (
        <li key={r.system}>
          <span className={`dot ${r.mark === "none" ? "" : r.mark}`} role="img" aria-label={markLabel[r.mark]} />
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
    <div className={`mark${mark === "none" ? " unchecked" : ""}`} role="img" aria-label={markLabel[mark]}>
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
          {rows.length} checks · {rows.filter((r) => r.mark === "look" || r.mark === "fix").length} need attention
        </span>
      </div>
    </div>
  );
}

export function Readings({ items }: { items: { label: string; value: string; unit?: string; word?: boolean }[] }) {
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
  new Date(utc).toLocaleString(undefined, { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" });
