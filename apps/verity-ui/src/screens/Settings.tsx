import { useEffect, useState } from "react";
import {
  api,
  changes,
  processes,
  settings,
  updates,
  type Profile,
  type Update,
} from "../api.ts";
import type { Data } from "../App.tsx";
import { ServiceGate } from "./ServiceGate.tsx";

type Where = "game" | "excl" | "app" | "update";
const msg = (e: unknown) => String(e).replace(/^Error: /, "");
/** Same check the service makes, so the user hears it before saving. */
const validExe = (s: string) =>
  /\.exe$/i.test(s) && !/[\\/:]/.test(s) && s.length <= 260;

function Switch(props: {
  id: string;
  on: boolean;
  disabled?: boolean;
  onChange: (on: boolean) => void;
}) {
  return (
    <button
      className="chip"
      role="switch"
      aria-checked={props.on}
      aria-labelledby={props.id}
      disabled={props.disabled}
      onClick={() => props.onChange(!props.on)}
    >
      <span className={`toggle${props.on ? " on" : ""}`} aria-hidden="true" />
      {props.on ? "On" : "Off"}
    </button>
  );
}

export function Settings({ data }: { data: Data }) {
  const running = data.service?.state === "running";
  const [profile, setProfile] = useState<Profile | null>(null);
  const [startup, setStartup] = useState<boolean | null>(null);
  const [busy, setBusy] = useState(false);
  /** The last result, shown under the section it came from. */
  const [said, setSaid] = useState<{
    at: Where;
    text: string;
    error: boolean;
  } | null>(null);
  const setError = (text: string, at: Where = "game") =>
    setSaid({ at, text, error: true });
  const [newExe, setNewExe] = useState("");
  const [autoUpdate, setAutoUpdate] = useState(updates.auto);
  const [update, setUpdate] = useState<Update | null>(null);

  useEffect(() => {
    settings.startup().then(setStartup, () => setStartup(null));
  }, []);
  useEffect(() => {
    if (running)
      changes.profile().then(
        (r) => setProfile(r.profile),
        (e) => setError(msg(e)),
      );
  }, [running]);

  if (!running) return <ServiceGate data={data} />;

  const run = async (at: Where, f: () => Promise<string | void>) => {
    setBusy(true);
    setSaid(null);
    try {
      const n = await f();
      if (n) setSaid({ at, text: n, error: false });
    } catch (e) {
      setError(msg(e), at);
    }
    setBusy(false);
  };

  const saveProfile = (p: Profile, at: Where) =>
    run(at, async () => {
      const r = await changes.setProfile(p);
      setProfile(r.profile);
      return r.warnings.join(" ") || undefined;
    });

  const status = (at: Where) =>
    said?.at === at && (
      <p
        className={said.error ? "error-text" : "hint"}
        role={said.error ? "alert" : "status"}
      >
        {said.text}
      </p>
    );

  const sessionOn = data.session?.status.enabled ?? false;

  const importFile = () =>
    run("app", async () => {
      const path = await settings.pickFile();
      if (!path) return;
      const file = await settings.readFile(path);
      const r = await changes.setProfile(file.profile);
      setProfile(r.profile);
      // One rule per program: update the one already here, else add it.
      const here = await processes.rules().catch(() => []);
      const failed: string[] = [];
      for (const rule of file.rules ?? []) {
        const same = here.find(
          (h) => h.rule.exe.toLowerCase() === rule.exe.toLowerCase(),
        );
        try {
          await processes.setRule({ ...rule, id: same?.rule.id ?? 0 });
        } catch (e) {
          failed.push(`${rule.exe} (${msg(e)})`);
        }
      }
      const rules = file.rules?.length ?? 0;
      return [
        `Session settings imported${rules ? `, ${rules - failed.length} of ${rules} process rules` : ""}.`,
        failed.length ? `Not imported: ${failed.join("; ")}.` : "",
        ...r.warnings,
      ]
        .filter(Boolean)
        .join(" ");
    });

  const addExclusion = () => {
    if (!profile) return;
    const exe = newExe.trim();
    if (!validExe(exe)) {
      setError("Type a program file name like obs64.exe.", "excl");
      return;
    }
    if (
      profile.extra_exclusions.some(
        (x) => x.toLowerCase() === exe.toLowerCase(),
      )
    ) {
      setNewExe("");
      return;
    }
    setNewExe("");
    void saveProfile(
      {
        ...profile,
        extra_exclusions: [...profile.extra_exclusions, exe],
      },
      "excl",
    );
  };

  return (
    <>
      <section className="verdict" aria-labelledby="st">
        <div>
          <h1 id="st">Settings</h1>
          <p>
            Everything here is saved on this PC. To use the same settings on
            another PC, export them to a file and import it there.
          </p>
        </div>
      </section>

      <section className="chg" aria-labelledby="st-game">
        <h2 id="st-game" className="section-title">
          Game sessions
        </h2>
        <div className="sheet">
          <div className="chg-row">
            <div>
              <div className="chg-name" id="st-session">
                Session Mode
              </div>
              <div className="chg-what">
                Records every game you play and makes the changes chosen on the
                Changes screen while it runs, then puts them back.{" "}
                <a href="#welcome/consent">What it changes</a>
              </div>
            </div>
            <div className="chg-act">
              <Switch
                id="st-session"
                on={sessionOn}
                disabled={busy}
                onChange={(on) =>
                  run("game", async () => {
                    await api.sessionEnable(on);
                    data.refreshSession();
                  })
                }
              />
            </div>
          </div>
          <div className="chg-row">
            <div>
              <div className="chg-name" id="st-detail">
                Recording detail
              </div>
              <div className="chg-what">
                {profile?.capture_mode === "light"
                  ? "Light: frame times only. The lowest overhead, but Frame Story cannot explain stutters."
                  : "Standard: frame times plus what the PC was doing, so Frame Story can explain each stutter."}
              </div>
            </div>
            <div className="chg-act">
              <div
                className="seg"
                role="radiogroup"
                aria-labelledby="st-detail"
              >
                {(["standard", "light"] as const).map((m) => (
                  <label key={m}>
                    <input
                      type="radio"
                      name="detail"
                      checked={
                        (profile?.capture_mode === "light"
                          ? "light"
                          : "standard") === m
                      }
                      disabled={!profile || busy}
                      onChange={() =>
                        profile &&
                        void saveProfile(
                          { ...profile, capture_mode: m },
                          "game",
                        )
                      }
                    />
                    {m === "light" ? "Light" : "Standard"}
                  </label>
                ))}
              </div>
            </div>
          </div>
        </div>
        {status("game")}
      </section>

      <section className="chg" aria-labelledby="st-excl">
        <h2 id="st-excl" className="section-title">
          Programs Verity never touches
        </h2>
        <p className="hint">
          Session Mode leaves these alone, for example streaming, recording or
          voice chat apps. Verity already skips Windows itself, audio and the
          game.
        </p>
        <div className="sheet set-excl">
          {profile?.extra_exclusions.length === 0 && (
            <p className="grow-msg">No programs added.</p>
          )}
          {profile?.extra_exclusions.map((x) => (
            <div className="chg-row" key={x}>
              <span className="proc-name">{x}</span>
              <div className="chg-act">
                <button
                  className="link"
                  disabled={busy}
                  onClick={() =>
                    void saveProfile(
                      {
                        ...profile,
                        extra_exclusions: profile.extra_exclusions.filter(
                          (y) => y !== x,
                        ),
                      },
                      "excl",
                    )
                  }
                >
                  Remove <span className="sr">{x}</span>
                </button>
              </div>
            </div>
          ))}
          <form
            className="chg-row"
            onSubmit={(e) => {
              e.preventDefault();
              addExclusion();
            }}
          >
            <input
              className="proc-input"
              aria-label="Program file name"
              placeholder="obs64.exe"
              value={newExe}
              disabled={!profile || busy}
              onChange={(e) => setNewExe(e.target.value)}
            />
            <div className="chg-act">
              <button className="btn" disabled={!newExe.trim() || busy}>
                Add
              </button>
            </div>
          </form>
        </div>
        {status("excl")}
      </section>

      <section className="chg" aria-labelledby="st-app">
        <h2 id="st-app" className="section-title">
          App
        </h2>
        <div className="sheet">
          <div className="chg-row">
            <div>
              <div className="chg-name" id="st-startup">
                Start with Windows
              </div>
              <div className="chg-what">
                Verity starts in the tray when you sign in, so Session Mode and
                the undo hotkey are ready. The window stays closed until you
                open it.
              </div>
            </div>
            <div className="chg-act">
              {startup === null ? (
                <span className="hint">Unavailable</span>
              ) : (
                <Switch
                  id="st-startup"
                  on={startup}
                  disabled={busy}
                  onChange={(on) =>
                    run("app", async () =>
                      setStartup(await settings.setStartup(on)),
                    )
                  }
                />
              )}
            </div>
          </div>
          <div className="chg-row">
            <div>
              <div className="chg-name" id="st-update">
                Check for updates when Verity starts
              </div>
              <div className="chg-what">
                Off by default. When on, or when you click Check now, Verity
                asks GitHub for a newer signed release. Nothing about this PC is
                sent.
              </div>
              {status("update")}
            </div>
            <div className="chg-act">
              <Switch
                id="st-update"
                on={autoUpdate}
                disabled={busy}
                onChange={(on) => {
                  updates.setAuto(on);
                  setAutoUpdate(on);
                }}
              />
              {update ? (
                <button
                  className="btn"
                  disabled={busy}
                  onClick={() => run("update", () => updates.install())}
                >
                  Install {update.version}
                </button>
              ) : (
                <button
                  className="btn"
                  disabled={busy}
                  onClick={() =>
                    run("update", async () => {
                      const u = await updates.check();
                      setUpdate(u);
                      return u
                        ? `Verity ${u.version} is available.`
                        : "Verity is up to date.";
                    })
                  }
                >
                  Check now
                </button>
              )}
            </div>
          </div>
          <div className="chg-row">
            <div>
              <div className="chg-name">Settings file</div>
              <div className="chg-what">
                Session settings, the programs list and process rules. Rules
                made for this PC's cores may not fit another PC; Verity says
                which ones it skipped.
              </div>
            </div>
            <div className="chg-act">
              <button
                className="btn"
                disabled={busy}
                onClick={() =>
                  run(
                    "app",
                    async () => `Saved to ${await settings.exportFile()}.`,
                  )
                }
              >
                Export
              </button>
              <button className="btn" disabled={busy} onClick={importFile}>
                Import…
              </button>
            </div>
          </div>
        </div>
        {status("app")}
      </section>

      <section className="chg" aria-labelledby="st-about">
        <h2 id="st-about" className="section-title">
          About
        </h2>
        <div className="sheet set-about">
          <dl>
            <dt>Version</dt>
            <dd>0.1.0</dd>
            <dt>Undo hotkey</dt>
            <dd>
              <kbd>Ctrl</kbd> <kbd>Alt</kbd> <kbd>Shift</kbd> <kbd>V</kbd> puts
              back every session change at once
            </dd>
            <dt>Data</dt>
            <dd>
              Kept on this PC in <code>%ProgramData%\Verity</code>. Verity sends
              none of it anywhere.
            </dd>
          </dl>
        </div>
      </section>
    </>
  );
}
