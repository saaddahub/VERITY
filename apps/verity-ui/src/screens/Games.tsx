import { useEffect, useState } from "react";
import { api, type Game, type Notice } from "../api.ts";
import type { Data, Page } from "../App.tsx";
import { GameArt, hasArt, Icon, initials } from "../ui.tsx";
import { ServiceGate } from "./ServiceGate.tsx";

const sourceName: Record<Game["source"], string> = {
  steam: "Steam",
  epic: "Epic Games",
  gog: "GOG",
  xbox: "Xbox app",
  ea: "EA app",
  ubisoft: "Ubisoft Connect",
  battlenet: "Battle.net",
  riot: "Riot Games",
  rockstar: "Rockstar Games",
  amazon: "Amazon Games",
  pc: "Found on this PC",
  manual: "Added by you",
};

const fileName = (p: string) => p.split(/[\\/]/).pop() ?? p;

export function Games({ data, go }: { data: Data; go: (p: Page) => void }) {
  const [games, setGames] = useState<Game[] | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [message, setMessage] = useState<{ text: string; error?: boolean } | null>(null);
  const [path, setPath] = useState("");

  useEffect(() => {
    if (data.service?.state === "running") api.gamesScan().then(setGames, (e) => setMessage({ text: String(e), error: true }));
  }, [data.service?.state]);

  if (data.service?.state !== "running") return <ServiceGate data={data} />;

  const run = async (label: string, f: () => Promise<void>) => {
    setBusy(label);
    setMessage(null);
    try {
      await f();
    } catch (e) {
      setMessage({ text: String(e).replace(/^Error: /, ""), error: true });
    } finally {
      setBusy(null);
    }
  };

  const st = data.session?.status;
  const enabled = st?.enabled ?? false;
  const recording = st && st.state !== "idle" ? st : null;

  let heading: React.ReactNode = "Checking Session Mode…";
  let meta = "";
  if (st?.state === "idle") {
    heading = enabled ? (
      <>Session Mode is <span className="hl-ok">on</span> and waiting for a game.</>
    ) : (
      <>Session Mode is <span className="hl-look">off</span>.</>
    );
    meta = enabled ? "Start any game in the library below and Verity records it." : "Games you start are not recorded until you turn it back on.";
  } else if (st?.state === "arming") {
    heading = <>{st.game.name} just started.</>;
    meta = "Recording counts once it has run for 10 seconds and drawn its first frames, so launchers and crashes are skipped.";
  } else if (st?.state === "active") {
    heading = st.exited_at ? <>{st.game.name} closed.</> : <>Recording {st.game.name}.</>;
    meta = st.exited_at
      ? "Saving in a few seconds, unless the game starts again."
      : `${(st.frames ?? 0).toLocaleString()} frames so far · stops when the game closes`;
  }

  const stop = () =>
    run("stop", async () => {
      await api.sessionStop();
      data.refreshSession();
    });
  const scan = () =>
    run("scan", async () => {
      const g = await api.gamesScan();
      setGames(g);
      setMessage({ text: `Found ${g.length} ${g.length === 1 ? "game" : "games"}.` });
    });
  const add = (e: React.FormEvent) => {
    e.preventDefault();
    if (!path.trim()) return;
    void run("add", async () => {
      await api.gamesAdd(path);
      setPath("");
      setGames(await api.games());
      setMessage({ text: "Added. Verity records it the next time it starts." });
    });
  };
  const remove = (g: Game) =>
    run(`remove-${g.id}`, async () => {
      await api.gamesRemove(g.id);
      setGames(await api.games());
    });

  const RemoveButton = ({ g }: { g: Game }) => (
    <button
      className="gremove"
      onClick={() => remove(g)}
      disabled={busy !== null}
      aria-label={`Remove ${g.name} from the library`}
      title="Remove from the library"
    >
      <Icon name="close" />
    </button>
  );

  return (
    <>
      <section className="verdict" aria-labelledby="gh">
        <div>
          <h1 id="gh" aria-live="polite">
            {heading}
          </h1>
          <p>
            While a game in your library runs, Verity records it, switches to Best performance (when plugged in) and
            puts background apps in efficiency mode. Both go back when the game closes; every change is on Changes.
          </p>
          {meta && <div className="meta">{meta}</div>}
        </div>
        <div className="actions">
          {recording && (
            <button className="btn" onClick={stop} disabled={busy !== null}>
              <Icon name="stop" />
              {busy === "stop" ? "Stopping…" : "Stop and save"}
            </button>
          )}
          <button className="btn" onClick={scan} disabled={busy !== null}>
            <Icon name="refresh" />
            {busy === "scan" ? "Scanning…" : "Scan for games"}
          </button>
        </div>
      </section>

      {data.asks.map((n) => (
        <Ask key={n.id} notice={n} answer={data.answerAsk} />
      ))}
      {data.session?.capabilities.map((c) => (
        <p key={c} className="error-text">
          {c}
        </p>
      ))}
      {message && (
        <p className={message.error ? "error-text" : "hint"} role="status">
          {message.text}
        </p>
      )}

      <section className="glib" aria-labelledby="lib">
        <div className="row-head">
          <h2 id="lib">
            Your games {games && <span className="count reading">{games.length}</span>}
          </h2>
        </div>
        {games === null && <p className="hint">Loading the library…</p>}
        {games?.length === 0 && (
          <p className="hint">
            No games found yet. Verity looks in Steam, Epic Games, GOG, Xbox app, EA app, Ubisoft Connect, Battle.net,
            Riot, Rockstar and Amazon Games, and for game folders anywhere on this PC (repacks and standalone installs
            included). Add one by its program file below.
          </p>
        )}
        {games && games.some(hasArt) && (
          <ul className="gcovers">
            {games.filter(hasArt).map((g) => (
              <li key={g.id} className="gcover">
                <GameArt game={g} name={g.name} kind="capsule" />
                <RemoveButton g={g} />
                <span className="name">{g.name}</span>
                <span className="src" title={g.exe_path}>
                  {sourceName[g.source]} · {fileName(g.exe_path)}
                </span>
              </li>
            ))}
          </ul>
        )}
        {games && games.some((g) => !hasArt(g)) && (
          <ul className="gcompact" aria-label="Games without cover art">
            {games
              .filter((g) => !hasArt(g))
              .map((g) => (
                <li key={g.id}>
                  <span className="mono" aria-hidden="true">
                    {initials(g.name)}
                  </span>
                  <span className="who">
                    <span className="name">{g.name}</span>
                    <span className="src" title={g.exe_path}>
                      {sourceName[g.source]} · {fileName(g.exe_path)}
                    </span>
                  </span>
                  <RemoveButton g={g} />
                </li>
              ))}
          </ul>
        )}
        <div className="panel">
          <form className="gadd" onSubmit={add}>
            <label htmlFor="gpath" className="sr">
              Full path to a game's .exe file
            </label>
            <input
              id="gpath"
              value={path}
              onChange={(e) => setPath(e.target.value)}
              placeholder="Paste the full path to a game's .exe, like D:\Games\Game\game.exe"
              spellCheck={false}
              autoComplete="off"
            />
            <button className="btn" type="submit" disabled={busy !== null || !path.trim()}>
              {busy === "add" ? "Adding…" : "Add game"}
            </button>
          </form>
        </div>
        <p className="hint">
          Past recordings are on <button className="link" onClick={() => go({ name: "sessions" })}>Sessions</button>.
          Closing the window keeps Verity in the tray so <kbd>Ctrl Alt Shift V</kbd> still works.
        </p>
      </section>
    </>
  );
}

function Ask({ notice, answer }: { notice: Notice; answer: (n: Notice, a: "game" | "not_game" | "never") => void }) {
  return (
    <section className="banner" aria-labelledby={`ask-${notice.id}`}>
      <div>
        <h2 id={`ask-${notice.id}`}>Is {notice.exe} a game?</h2>
        <p>It has been in front, drawing steady 3D work, for 10 seconds. Answer once and Verity remembers.</p>
      </div>
      <div className="actions">
        <button className="btn primary" onClick={() => answer(notice, "game")}>
          Yes, record it
        </button>
        <button className="btn" onClick={() => answer(notice, "not_game")}>
          No
        </button>
        <button className="btn" onClick={() => answer(notice, "never")}>
          Never ask
        </button>
      </div>
    </section>
  );
}
