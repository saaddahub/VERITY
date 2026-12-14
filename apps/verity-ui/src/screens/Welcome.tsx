import { useEffect, useState } from "react";
import {
  api,
  changes,
  firstRun,
  type ActionInfo,
  type DoctorReport,
  type Game,
  type Profile,
} from "../api.ts";
import type { Data } from "../App.tsx";

/** First run (docs/10-ui.md): the loop, a real scan, the Session Mode
 *  consent, then "play something". `only` shows just the consent step, as
 *  reached from Settings. */
export function Welcome({ data, only }: { data: Data; only?: "consent" }) {
  const [step, setStep] = useState(only === "consent" ? 3 : 1);
  // Keyboard and screen-reader users land on the new step's heading.
  useEffect(() => {
    document.querySelector<HTMLElement>(".welcome h1")?.focus();
  }, [step]);
  const finish = async () => {
    await firstRun.finish().catch(() => {});
    location.hash = "checkup";
  };
  return (
    <div className="welcome">
      {!only && (
        <ol className="welcome-steps" aria-label="Getting started">
          {["How Verity works", "Scan this PC", "Session Mode", "Play"].map(
            (s, i) => (
              <li key={s} aria-current={step === i + 1 ? "step" : undefined}>
                {s}
              </li>
            ),
          )}
        </ol>
      )}
      {step === 1 && <Loop onNext={() => setStep(2)} />}
      {step === 2 && <Scan onNext={() => setStep(3)} />}
      {step === 3 && (
        <Consent
          data={data}
          standalone={only === "consent"}
          onNext={() => (only ? (location.hash = "settings") : setStep(4))}
        />
      )}
      {step === 4 && <Play onDone={finish} />}
    </div>
  );
}

function Loop({ onNext }: { onNext: () => void }) {
  const parts = [
    [
      "Measure",
      "Verity records how smoothly each game runs: every frame, and what the PC was doing.",
    ],
    [
      "Find",
      "Doctor reads those recordings and names what holds this PC back, with the numbers behind it.",
    ],
    [
      "Fix, only while you play",
      "Session Mode makes a few changes when a game starts and puts every one back when it closes.",
    ],
    [
      "Prove",
      "The Lab runs a change off and on and tells you if it really helped, or made no measurable difference.",
    ],
  ];
  return (
    <section className="verdict" aria-labelledby="w1">
      <div>
        <h1 id="w1" tabIndex={-1}>
          Measure first. Change second. Prove every change.
        </h1>
        <dl className="welcome-loop">
          {parts.map(([t, d]) => (
            <div key={t}>
              <dt>{t}</dt>
              <dd>{d}</dd>
            </div>
          ))}
        </dl>
        <p>
          Verity never touches a game's files or memory, and everything it
          changes can be undone from the Changes screen.
        </p>
        <button className="btn primary" onClick={onNext}>
          Scan this PC
        </button>
      </div>
    </section>
  );
}

function Scan({ onNext }: { onNext: () => void }) {
  const [games, setGames] = useState<Game[] | null>(null);
  const [report, setReport] = useState<DoctorReport | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    api.gamesScan().then(setGames, (e) => setError(String(e)));
    api.doctor().then(setReport, (e) => setError(String(e)));
  }, []);
  const findings = report?.findings.slice(0, 3) ?? [];
  return (
    <section
      className="verdict"
      aria-labelledby="w2"
      aria-busy={!games || !report}
    >
      <div>
        <h1 id="w2" tabIndex={-1}>
          This PC
        </h1>
        {error && (
          <p className="error-text" role="alert">
            {error}
          </p>
        )}
        <h2 className="section-title">Games</h2>
        <p>
          {games === null
            ? "Looking through Steam, Epic, GOG, Xbox and EA…"
            : games.length === 0
              ? "No games found yet. Verity also notices games the first time you play them."
              : `${games.length} found: ${games
                  .slice(0, 6)
                  .map((g) => g.name)
                  .join(", ")}${games.length > 6 ? ", and more" : ""}`}
        </p>
        <h2 className="section-title">First checks</h2>
        {report === null ? (
          <p>Checking power, graphics and Windows settings…</p>
        ) : findings.length === 0 ? (
          <p>Nothing to fix in the settings Verity can check without a game.</p>
        ) : (
          <ul className="welcome-list">
            {findings.map((f) => (
              <li key={f.rule_id}>{f.title}</li>
            ))}
          </ul>
        )}
        <button
          className="btn primary"
          disabled={!games || !report}
          onClick={onNext}
        >
          Continue
        </button>
      </div>
    </section>
  );
}

function Consent(props: {
  data: Data;
  standalone: boolean;
  onNext: () => void;
}) {
  const [catalog, setCatalog] = useState<ActionInfo[]>([]);
  const [profile, setProfile] = useState<Profile | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    changes.catalog().then(setCatalog, (e) => setError(String(e)));
    changes.profile().then(
      (r) => setProfile(r.profile),
      (e) => setError(String(e)),
    );
  }, []);
  const on = catalog.filter(
    (a) => a.scope === "session" && profile?.actions[a.id]?.enabled,
  );
  const answer = async (accept: boolean) => {
    setBusy(true);
    setError(null);
    try {
      await firstRun.consent(accept);
      props.data.refreshSession();
      props.onNext();
    } catch (e) {
      setError(String(e));
    }
    setBusy(false);
  };
  const enabled = props.data.session?.status.enabled ?? false;
  return (
    <section className="verdict" aria-labelledby="w3">
      <div>
        <h1 id="w3" tabIndex={-1}>
          Session Mode
        </h1>
        <p>
          When a game starts, Verity records it and makes these changes. When
          the game closes, it puts every one back. Ctrl+Alt+Shift+V puts them
          back at once, any time.
        </p>
        <div className="sheet welcome-actions">
          {profile === null ? (
            <p className="hint">Loading…</p>
          ) : on.length === 0 ? (
            <p className="hint">
              No changes are on: Session Mode only records.
            </p>
          ) : (
            on.map((a) => (
              <div className="chg-row" key={a.id}>
                <div>
                  <div className="chg-name">{a.title}</div>
                  <div className="chg-what">{a.what}</div>
                </div>
                <div className="chg-what">Undo: {a.undo}</div>
              </div>
            ))
          )}
        </div>
        <p>
          You can turn each one off on the Changes screen, and Session Mode
          itself in Settings.
        </p>
        {error && (
          <p className="error-text" role="alert">
            {error}
          </p>
        )}
        <div className="welcome-buttons">
          <button
            className="btn primary"
            disabled={busy || !profile}
            onClick={() => answer(true)}
          >
            {props.standalone && enabled
              ? "Keep Session Mode on"
              : "Turn on Session Mode"}
          </button>
          <button className="btn" disabled={busy} onClick={() => answer(false)}>
            {props.standalone && enabled ? "Turn it off" : "Not now"}
          </button>
        </div>
      </div>
    </section>
  );
}

function Play({ onDone }: { onDone: () => void }) {
  return (
    <section className="verdict" aria-labelledby="w4">
      <div>
        <h1 id="w4" tabIndex={-1}>
          Now play something
        </h1>
        <p>
          Start any game and play for a few minutes. Your first session shows up
          on Home with how smoothly it ran and what Doctor found. Verity keeps
          running in the tray when you close this window.
        </p>
        <button className="btn primary" onClick={onDone}>
          Go to Home
        </button>
      </div>
    </section>
  );
}
