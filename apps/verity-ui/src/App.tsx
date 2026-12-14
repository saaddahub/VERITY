import { useCallback, useEffect, useRef, useState } from "react";
import {
  api,
  firstRun,
  type Game,
  type Notice,
  type ServiceState,
  type SessionRow,
  type SessionStatus,
  type SystemInfo,
  updates,
  type Update,
} from "./api.ts";
import { Icon, Logo, type IconName } from "./ui.tsx";
import { Checkup } from "./screens/Checkup.tsx";
import { Sessions } from "./screens/Sessions.tsx";
import { Record } from "./screens/Record.tsx";
import { Games } from "./screens/Games.tsx";
import { Storage } from "./screens/Storage.tsx";
import { Changes } from "./screens/Changes.tsx";
import { Security } from "./screens/Security.tsx";
import { Processes } from "./screens/Processes.tsx";
import { Network } from "./screens/Network.tsx";
import { Settings } from "./screens/Settings.tsx";
import { Lab } from "./screens/Lab.tsx";
import { Welcome } from "./screens/Welcome.tsx";

export type Page =
  | { name: "checkup" }
  | { name: "sessions"; id?: number }
  | { name: "record" }
  | { name: "games" }
  | { name: "storage" }
  | { name: "changes" }
  | { name: "security" }
  | { name: "processes" }
  | { name: "network" }
  | { name: "settings" }
  | { name: "lab"; id?: number }
  | { name: "welcome"; only?: "consent" };

export interface Data {
  service: ServiceState | null;
  info: SystemInfo | null;
  sessions: SessionRow[] | null;
  /** The game library, so sessions can show their game's art. */
  games: Game[] | null;
  error: string | null;
  refresh: () => void;
  session: SessionStatus | null;
  refreshSession: () => void;
  /** Unanswered "Is X a game?" questions. */
  asks: Notice[];
  answerAsk: (n: Notice, answer: "game" | "not_game" | "never") => void;
}

/** How often the app asks the service what Session Mode is doing. */
const POLL_MS = 2000;

const serviceLine: Record<
  ServiceState["state"],
  { dot: string; label: string }
> = {
  running: { dot: "ok", label: "Service running" },
  stopped: { dot: "look", label: "Service stopped" },
  missing: { dot: "fix", label: "Service not installed" },
  error: { dot: "fix", label: "Service unreachable" },
};

export function App() {
  const [page, setPageState] = useState<Page>({ name: "checkup" });
  // The page lives in the URL hash (#sessions/4, #record) so screens can be linked.
  useEffect(() => {
    const read = () => {
      const [name, id] = location.hash.slice(1).split("/");
      if (name === "sessions")
        setPageState({ name, id: id ? Number(id) : undefined });
      else if (name === "record") setPageState({ name });
      else if (name === "games") setPageState({ name });
      else if (name === "storage") setPageState({ name });
      else if (name === "changes") setPageState({ name });
      else if (name === "security") setPageState({ name });
      else if (name === "processes") setPageState({ name });
      else if (name === "network") setPageState({ name });
      else if (name === "settings") setPageState({ name });
      else if (name === "lab")
        setPageState({ name, id: id ? Number(id) : undefined });
      else if (name === "welcome")
        setPageState({ name, only: id === "consent" ? id : undefined });
      else setPageState({ name: "checkup" });
    };
    read();
    addEventListener("hashchange", read);
    return () => removeEventListener("hashchange", read);
  }, []);
  const setPage = (p: Page) => {
    location.hash =
      p.name === "sessions" && p.id !== undefined ? `sessions/${p.id}` : p.name;
  };
  const [service, setService] = useState<ServiceState | null>(null);
  const [update, setUpdate] = useState<Update | null>(null);
  useEffect(() => {
    if (updates.auto()) updates.check().then(setUpdate, () => {});
  }, []);
  const [info, setInfo] = useState<SystemInfo | null>(null);
  const [sessions, setSessions] = useState<SessionRow[] | null>(null);
  const [games, setGames] = useState<Game[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    const status = await api.serviceStatus();
    setService(status);
    if (status.state !== "running") return;
    try {
      // A fresh scan, not the stored list: games installed or removed since show up now.
      const [i, s, g] = await Promise.all([
        api.systemInfo(),
        api.sessions(),
        api.gamesScan(),
      ]);
      setInfo(i);
      setSessions(s);
      setGames(g);
      setError(null);
    } catch (e) {
      setError(String(e));
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  // Session Mode: poll status and collect notices newer than the last one seen.
  const [session, setSession] = useState<SessionStatus | null>(null);
  const [asks, setAsks] = useState<Notice[]>([]);
  const [toasts, setToasts] = useState<Notice[]>([]);
  const lastNotice = useRef<number | null>(null);
  const pollSession = useCallback(async () => {
    try {
      if (lastNotice.current === null) {
        // First poll: older notices are history, except unanswered questions.
        const all = await api.sessionStatus(0);
        setSession(all);
        lastNotice.current = all.notices.reduce((m, n) => Math.max(m, n.id), 0);
        setAsks(all.notices.filter((n) => n.kind === "ask_game"));
        return;
      }
      const st = await api.sessionStatus(lastNotice.current);
      setSession(st);
      if (st.notices.length === 0) return;
      lastNotice.current = st.notices.reduce(
        (m, n) => Math.max(m, n.id),
        lastNotice.current,
      );
      setAsks((a) => [
        ...a,
        ...st.notices.filter((n) => n.kind === "ask_game"),
      ]);
      setToasts((t) => [...t, ...st.notices].slice(-4));
      if (st.notices.some((n) => n.kind === "session_end")) void refresh();
    } catch {
      setSession(null);
    }
  }, [refresh]);
  useEffect(() => {
    if (service?.state !== "running") return;
    // No polling while minimised: a background app should not wake every 2 s.
    const tick = () => {
      if (!document.hidden) void pollSession();
    };
    const onShow = () => {
      if (!document.hidden) void pollSession();
    };
    tick();
    const timer = setInterval(tick, POLL_MS);
    document.addEventListener("visibilitychange", onShow);
    return () => {
      clearInterval(timer);
      document.removeEventListener("visibilitychange", onShow);
    };
  }, [service?.state, pollSession]);
  // First run (docs/10-ui.md): until it is finished, the app opens on it.
  useEffect(() => {
    if (service?.state !== "running") return;
    firstRun.get().then(
      (r) => {
        if (!r.done && !location.hash.startsWith("#welcome"))
          location.hash = "welcome";
      },
      () => {},
    );
  }, [service?.state]);
  const answerAsk = (n: Notice, answer: "game" | "not_game" | "never") => {
    setAsks((a) => a.filter((x) => x.id !== n.id));
    setToasts((t) => t.filter((x) => x.id !== n.id));
    if (n.exe) void api.gamesAnswer(n.exe, answer);
  };
  const dismissToast = useCallback(
    (id: number) => setToasts((t) => t.filter((x) => x.id !== id)),
    [],
  );

  const data: Data = {
    service,
    info,
    sessions,
    games,
    error,
    refresh,
    session,
    refreshSession: () => void pollSession(),
    asks,
    answerAsk,
  };
  const nav: { page: Page["name"]; label: string; icon: IconName }[] = [
    { page: "checkup", label: "Home", icon: "home" },
    { page: "games", label: "Games", icon: "games" },
    { page: "sessions", label: "Sessions", icon: "sessions" },
    { page: "record", label: "Record", icon: "record" },
    { page: "storage", label: "Storage", icon: "storage" },
    { page: "security", label: "Security", icon: "security" },
    { page: "processes", label: "Processes", icon: "processes" },
    { page: "network", label: "Network", icon: "network" },
    { page: "changes", label: "Changes", icon: "changes" },
    { page: "lab", label: "Lab", icon: "lab" },
    { page: "settings", label: "Settings", icon: "settings" },
  ];
  const live =
    session?.status && session.status.state !== "idle" ? session.status : null;
  const line = service ? serviceLine[service.state] : null;

  return (
    <div className="shell">
      <nav className="rail" aria-label="Main">
        <div className="brand">
          <Logo />
        </div>
        {nav.map((n) => (
          <button
            key={n.page}
            className={n.page === "settings" ? "nav nav-end" : "nav"}
            aria-current={page.name === n.page ? "page" : undefined}
            aria-label={n.label}
            onClick={() => setPage({ name: n.page } as Page)}
          >
            <Icon name={n.icon} />
            <span className="tip" aria-hidden="true">
              {n.label}
            </span>
          </button>
        ))}
      </nav>
      <StatusBar
        service={service}
        line={line}
        session={session}
        live={live}
        update={update}
        refreshSession={() => void pollSession()}
      />
      <main className="work">
        <div className="work-inner">
          {page.name === "checkup" && <Checkup data={data} go={setPage} />}
          {page.name === "sessions" && (
            <Sessions data={data} selected={page.id} go={setPage} />
          )}
          {page.name === "record" && <Record data={data} go={setPage} />}
          {page.name === "games" && <Games data={data} go={setPage} />}
          {page.name === "storage" && <Storage data={data} />}
          {page.name === "changes" && <Changes data={data} />}
          {page.name === "security" && <Security data={data} />}
          {page.name === "processes" && <Processes data={data} />}
          {page.name === "network" && <Network data={data} />}
          {page.name === "settings" && <Settings data={data} />}
          {page.name === "lab" && <Lab data={data} id={page.id} />}
          {page.name === "welcome" && <Welcome data={data} only={page.only} />}
        </div>
      </main>
      <Toasts
        items={toasts}
        dismiss={dismissToast}
        open={(n) => {
          dismissToast(n.id);
          setPage(
            n.kind === "ask_game"
              ? { name: "games" }
              : { name: "sessions", id: n.session_id },
          );
        }}
      />
    </div>
  );
}

type Live = Extract<SessionStatus["status"], { state: "arming" | "active" }>;

/** The always-visible status strip: what Session Mode is doing, its switch,
 *  the panic undo with its hotkey, and the service. */
function StatusBar({
  service,
  line,
  session,
  live,
  update,
  refreshSession,
}: {
  service: ServiceState | null;
  line: { dot: string; label: string } | null;
  session: SessionStatus | null;
  live: Live | null;
  update: Update | null;
  refreshSession: () => void;
}) {
  const [busy, setBusy] = useState(false);
  const enabled = session?.status.enabled ?? false;
  const run = async (f: () => Promise<unknown>) => {
    setBusy(true);
    try {
      await f();
      refreshSession();
    } finally {
      setBusy(false);
    }
  };
  const ready = service?.state === "running" && session !== null;
  return (
    <header className="topbar" aria-label="Status">
      <span
        className={`chip${live ? " live" : ""}`}
        role="status"
        aria-live="polite"
      >
        {live ? <span className="dot rec" /> : <Icon name="games" />}
        {live ? (
          <span>
            {live.state === "active" ? "Recording" : "Starting"}{" "}
            <b>{live.game.name}</b>
          </span>
        ) : enabled ? (
          "Waiting for a game"
        ) : (
          "Not watching for games"
        )}
      </span>
      <button
        className="chip"
        role="switch"
        aria-checked={enabled}
        disabled={!ready || busy}
        onClick={() => void run(() => api.sessionEnable(!enabled))}
      >
        <span className={`toggle${enabled ? " on" : ""}`} aria-hidden="true" />
        Session Mode
      </button>
      <button
        className="chip danger"
        disabled={!ready || busy}
        onClick={() => void run(() => api.sessionPanic())}
        title="Ends any session, puts back every change and turns Session Mode off"
      >
        <Icon name="undo" />
        Undo all
        <span className="kbd">Ctrl Alt Shift V</span>
      </button>
      <span className="grow" />
      {update && (
        <a className="chip" href="#settings">
          <span className="dot ok" />
          Verity {update.version} is ready to install
        </a>
      )}
      <span className="chip" role="status">
        <span className={`dot ${line?.dot ?? ""}`} />
        {line?.label ?? "Checking service…"}
        {api.isPreview && <span className="kbd">Preview data</span>}
      </span>
    </header>
  );
}

/** Session start and end notices, bottom right. They leave by themselves after a while. */
function Toasts({
  items,
  dismiss,
  open,
}: {
  items: Notice[];
  dismiss: (id: number) => void;
  open: (n: Notice) => void;
}) {
  useEffect(() => {
    if (items.length === 0) return;
    const oldest = items[0];
    const timer = setTimeout(
      () => dismiss(oldest.id),
      oldest.kind === "info" ? 6000 : 12000,
    );
    return () => clearTimeout(timer);
  }, [items, dismiss]);
  return (
    <div className="toasts" role="status" aria-live="polite">
      {items.map((n) => (
        <div key={n.id} className={`toast ${n.kind}`}>
          <p>
            {n.kind === "ask_game"
              ? `Is ${n.exe} a game? Answer on the Games page.`
              : n.text}
          </p>
          {(n.kind === "session_end" && n.session_id !== undefined) ||
          n.kind === "ask_game" ? (
            <button className="link" onClick={() => open(n)}>
              {n.kind === "ask_game" ? "Answer" : "Open session"}
            </button>
          ) : null}
          <button
            className="toast-x"
            onClick={() => dismiss(n.id)}
            aria-label="Dismiss"
          >
            <Icon name="close" />
          </button>
        </div>
      ))}
    </div>
  );
}
