import { useCallback, useEffect, useState } from "react";
import { security, type ScanStatus, type SecurityStatus } from "../api.ts";
import type { Data } from "../App.tsx";
import { ago, baseName, customScan, elapsed, otherProduct, playedOn, protector, stateLabel } from "../security.ts";
import { Icon } from "../ui.tsx";
import { ServiceGate } from "./ServiceGate.tsx";

/** How often the app asks how a running scan is going. */
const SCAN_POLL_MS = 2000;

const kindLabel = { quick: "Quick scan", full: "Full scan", custom: "Scan" } as const;

export function Security({ data }: { data: Data }) {
  const [status, setStatus] = useState<SecurityStatus | null>(null);
  const [scan, setScan] = useState<ScanStatus | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [message, setMessage] = useState<{ text: string; error?: boolean } | null>(null);
  const running = data.service?.state === "running";
  const inGame = Boolean(data.session?.status && data.session.status.state !== "idle");

  const load = useCallback(async () => {
    const [s, sc] = await Promise.all([security.status(), security.scanStatus()]);
    setStatus(s);
    setScan(sc);
  }, []);

  useEffect(() => {
    if (!running) return;
    load().catch((e) => setMessage({ text: String(e), error: true }));
  }, [running, load]);

  // While a service scan runs, follow it; reload the status when it ends (last
  // scan dates change). A custom scan runs in the app and reports when done.
  useEffect(() => {
    if (scan?.state !== "running" || scan.kind === "custom") return;
    const timer = setInterval(async () => {
      const sc = await security.scanStatus().catch(() => null);
      if (!sc) return;
      setScan(sc);
      if (sc.state !== "running") void security.status().then(setStatus, () => {});
    }, SCAN_POLL_MS);
    return () => clearInterval(timer);
  }, [scan?.state, scan?.kind]);

  if (!running) return <ServiceGate data={data} />;

  const run = async (label: string, f: () => Promise<string | void>) => {
    setBusy(label);
    setMessage(null);
    try {
      const text = await f();
      if (text) setMessage({ text });
    } catch (e) {
      setMessage({ text: String(e).replace(/^Error: /, ""), error: true });
    } finally {
      setBusy(null);
    }
  };
  const start = (kind: "quick" | "full") => run(kind, async () => setScan(await security.scan(kind)));
  const update = () =>
    run("update", async () => {
      const r = await security.updateSignatures();
      setStatus(await security.status());
      return r.result === 0 ? "Definitions are up to date." : `Defender could not update (code ${r.result}).`;
    });
  const openWs = () => run("open", () => security.openWindowsSecurity());
  // shortcut: the result lives in this screen; leaving it mid-scan loses the result, not the scan.
  const scanPicked = async (directory: boolean) => {
    setMessage(null);
    const path = await security.pick(directory).catch(() => null);
    if (!path) return;
    const target = baseName(path);
    setScan(customScan(target));
    const r = await security
      .scanPath(path)
      .catch((e) => ({ error: String(e).replace(/^Error: /, "") }));
    setScan(customScan(target, r));
  };

  const on = status ? protector(status) : null;
  const other = status ? otherProduct(status) : null;
  const d = status?.defender;
  const scanning = scan?.state === "running";
  const canScan = Boolean(status?.can_scan);

  return (
    <>
      <section className="verdict" aria-labelledby="sec">
        <div>
          <h1 id="sec" aria-live="polite">
            {status === null ? (
              "Checking how this PC is protected…"
            ) : on === null ? (
              <>
                <span className="hl-fix">No antivirus</span> is protecting this PC.
              </>
            ) : !on.up_to_date ? (
              <>
                {on.name} is on, but its <span className="hl-look">definitions are out of date</span>.
              </>
            ) : (
              <>
                Protected by <span className="hl-ok">{on.name}</span>.
              </>
            )}
          </h1>
          {status && canScan && d && (
            <p className="sec-facts">
              Definitions updated {ago(d.signature_age_days)} · last quick scan {ago(d.quick_scan_days)} · last full
              scan {ago(d.full_scan_days)}
              {!d.real_time && <> · real-time protection is off</>}
            </p>
          )}
          {other && (
            <p>
              Microsoft Defender steps aside while {other.name} is on, so Verity does not offer Defender scans here.
              To scan, use {other.name}; Windows Security links to it.
            </p>
          )}
          {status && on === null && (
            <p>Turn your antivirus back on, or let Microsoft Defender take over, in Windows Security.</p>
          )}
        </div>
        <div className="actions">
          {canScan && (
            <>
              <button className="btn primary" onClick={() => start("quick")} disabled={busy !== null || scanning || inGame}>
                {kindLabel.quick}
              </button>
              <button className="btn" onClick={() => start("full")} disabled={busy !== null || scanning || inGame}>
                {kindLabel.full}
              </button>
            </>
          )}
          <button className="btn" onClick={openWs} disabled={busy !== null}>
            Open Windows Security
          </button>
        </div>
      </section>

      {inGame && canScan && <p className="hint">Scans wait until your game session ends, so they never slow a game.</p>}
      {message && (
        <p className={message.error ? "error-text" : "hint"} role="status">
          {message.text}
        </p>
      )}

      {scan && scan.state !== "idle" && scan.kind && (
        <section className="sec" aria-labelledby="scan">
          <h2 id="scan" className="section-title">
            {scan.target ? `Scan of ${scan.target}` : kindLabel[scan.kind]}
          </h2>
          <div className="sheet" role="status" aria-live="polite">
            <div className="sec-scan">
              {scan.state === "running" && (
                <span className="sec-line">
                  <span className="dot look sec-pulse" />
                  {scan.kind === "custom"
                    ? "Defender is checking it. A folder with many files can take a while."
                    : `Running for ${elapsed(scan.elapsed_s)}. You can keep using the PC; Defender works in the background.`}
                </span>
              )}
              {scan.state === "failed" && (
                <span className="error-text">
                  {scan.error ?? `Defender stopped the scan (code ${scan.result}).`}
                </span>
              )}
              {scan.state === "done" && scan.threats.length === 0 && (
                <span className="sec-line">
                  <span className="dot ok" />
                  No threats found. Took {elapsed(scan.elapsed_s)}.
                </span>
              )}
              {scan.state === "done" && scan.threats.length > 0 && (
                <span className="sec-line">
                  <span className="dot fix" />
                  Defender found {scan.threats.length} {scan.threats.length === 1 ? "threat" : "threats"}. Its own
                  words are below; Protection history has the details and the choices.
                </span>
              )}
            </div>
            {scan.threats.length > 0 && (
              <>
                <div className="sec-threat head colhead" aria-hidden="true">
                  <span>Threat</span>
                  <span>Severity</span>
                  <span>What Defender did</span>
                </div>
                {scan.threats.map((t, i) => (
                  <div className="sec-threat" key={i}>
                    <span className="sec-name">{t.name}</span>
                    <span>{t.severity}</span>
                    <span>{t.status}</span>
                  </div>
                ))}
                <div className="sec-scan">
                  <button className="btn" onClick={openWs} disabled={busy !== null}>
                    Open Protection history
                  </button>
                </div>
              </>
            )}
          </div>
        </section>
      )}

      {canScan && (
        <section className="sec" aria-labelledby="custom">
          <h2 id="custom" className="section-title">
            Scan a file or folder
          </h2>
          <div className="sheet">
            <div className="sec-scan sec-custom">
              <span>Check a download or a USB drive before you open it.</span>
              <span className="sec-buttons">
                <button className="btn" onClick={() => scanPicked(false)} disabled={busy !== null || scanning || inGame}>
                  Choose a file…
                </button>
                <button className="btn" onClick={() => scanPicked(true)} disabled={busy !== null || scanning || inGame}>
                  Choose a folder…
                </button>
              </span>
            </div>
          </div>
        </section>
      )}

      {/* `?.`: a service installed before this screen sends no game_scans. */}
      {status?.game_scans?.length ? (
        <section className="sec" aria-labelledby="play">
          <h2 id="play" className="section-title">
            Scans during play
          </h2>
          <div className="sheet">
            <div className="sec-scan">
              <span className="sec-line">
                <span className="dot look" />
                Defender scanned while you played {status.game_scans.map((s) => playedOn(s)).join(", ")}. A scan
                competes with the game for the disk and processor.
              </span>
            </div>
          </div>
          <p className="hint sec-note">
            Defender's regular scans usually run during Windows' automatic maintenance. To move them to an hour you
            don't play, open Control Panel › Security and Maintenance › Maintenance › Change maintenance settings.
            Verity does not change this for you.
          </p>
        </section>
      ) : null}

      {status && (
        <section className="sec" aria-labelledby="avs">
          <h2 id="avs" className="section-title">
            Antivirus on this PC
          </h2>
          <div className="sheet">
            <div className="sec-av head colhead" aria-hidden="true">
              <span>Product</span>
              <span>Protection</span>
              <span>Definitions</span>
            </div>
            {status.products.map((p) => (
              <div className="sec-av" key={p.name}>
                <span className="sec-name">{p.name}</span>
                <span className="sec-line">
                  <span className={`dot ${p.state === "on" ? "ok" : ""}`} />
                  {stateLabel[p.state]}
                </span>
                <span>{p.state !== "on" ? "–" : p.up_to_date ? "Up to date" : "Out of date"}</span>
              </div>
            ))}
            {canScan && (
              <div className="sec-scan">
                <button className="btn" onClick={update} disabled={busy !== null || scanning}>
                  <Icon name="refresh" />
                  {busy === "update" ? "Updating definitions…" : "Update definitions"}
                </button>
              </div>
            )}
          </div>
          {other && (
            <p className="hint sec-note">
              Windows Security has an optional "Periodic scanning" switch that lets Defender check now and then
              alongside {other.name}. Verity leaves that choice to you.
            </p>
          )}
        </section>
      )}
    </>
  );
}
