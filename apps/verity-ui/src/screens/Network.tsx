import { useEffect, useState } from "react";
import { network, type NetLive } from "../api.ts";
import type { Data } from "../App.tsx";
import { bytes } from "../storage.ts";
import { ServiceGate } from "./ServiceGate.tsx";

/** How often rates refresh while the screen is visible. */
const LIVE_MS = 2000;
const TOP = 25;

const rate = (bps: number) => `${bytes(Math.round(bps))}/s`;

export function Network({ data }: { data: Data }) {
  const running = data.service?.state === "running";
  const [live, setLive] = useState<NetLive | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [all, setAll] = useState(false);

  // The service traces the network only while this screen asks, so polling
  // stops when the window is hidden and the trace ends 30 s later.
  useEffect(() => {
    if (!running) return;
    const tick = () => {
      if (document.hidden) return;
      network.live().then(
        (r) => {
          setLive(r);
          setError(null);
        },
        (e) => setError(String(e).replace(/^Error: /, "")),
      );
    };
    tick();
    const t = setInterval(tick, LIVE_MS);
    return () => clearInterval(t);
  }, [running]);

  if (!running) return <ServiceGate data={data} />;

  const apps = live?.apps ?? [];
  const shown = all ? apps : apps.slice(0, TOP);
  const down = apps.reduce((n, a) => n + a.down_bps, 0);
  const up = apps.reduce((n, a) => n + a.up_bps, 0);
  const busiest = apps[0];

  return (
    <>
      <section className="verdict" aria-labelledby="nw">
        <div>
          <h1 id="nw">
            {live === null ? (
              "Watching the network…"
            ) : busiest && busiest.down_bps + busiest.up_bps > 1024 ? (
              <>
                <span className="hl-look">{busiest.name}</span> is using the
                network most: {rate(busiest.down_bps)} down,{" "}
                {rate(busiest.up_bps)} up.
              </>
            ) : (
              <>The network is quiet.</>
            )}
          </h1>
          <p>
            Verity counts each app's traffic from Windows' own network events,
            without a driver. Without a driver no tool can slow down an app's
            downloads; upload limits and priority tags for uploads are what
            Windows allows, and they come next.
          </p>
        </div>
      </section>

      {live && (
        <div className="readings" aria-label="Whole PC">
          <div>
            <span className="label">Download now</span>
            <span className="v">{rate(down)}</span>
          </div>
          <div>
            <span className="label">Upload now</span>
            <span className="v">{rate(up)}</span>
          </div>
          <div>
            <span className="label">Watching for</span>
            <span className="v">
              {live.since_s}
              <span className="u">s</span>
            </span>
          </div>
        </div>
      )}

      {error && (
        <p className="error-text" role="status">
          {error}
        </p>
      )}

      <section className="chg" aria-labelledby="apps">
        <h2 id="apps" className="section-title">
          Apps using the network
        </h2>
        <div className="sheet">
          <div className="net-row head colhead" aria-hidden="true">
            <span>App</span>
            <span>Down</span>
            <span>Up</span>
            <span>Total</span>
          </div>
          {live !== null && apps.length === 0 && (
            <p className="grow-msg">
              No app has used the network since this screen opened.
            </p>
          )}
          {shown.map((a) => (
            <div className="net-row" key={a.name}>
              <span className="proc-name">{a.name}</span>
              <span className="proc-num">
                <span className="sr">Download </span>
                {rate(a.down_bps)}
              </span>
              <span className="proc-num">
                <span className="sr">Upload </span>
                {rate(a.up_bps)}
              </span>
              <span className="proc-num net-total">
                <span className="sr">Total since opened </span>
                {bytes(a.down_total + a.up_total)}
              </span>
            </div>
          ))}
          {apps.length > TOP && (
            <div className="sheet-foot">
              <span className="hint">
                {all
                  ? `All ${apps.length} apps`
                  : `The ${TOP} busiest of ${apps.length}`}
                .
              </span>
              <button className="link" onClick={() => setAll(!all)}>
                {all ? "Show fewer" : "Show all"}
              </button>
            </div>
          )}
        </div>
        <p className="hint">
          Totals count from when this screen opened. Verity keeps app names and
          byte counts only: no addresses, ports or site names.
          {live &&
            live.lost_events > 0 &&
            ` Windows dropped ${live.lost_events} events, so the numbers may be a little low.`}
        </p>
      </section>
    </>
  );
}
