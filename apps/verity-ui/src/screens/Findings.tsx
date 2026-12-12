import { useEffect, useState } from "react";
import { changes, type ActionInfo, type Evidence, type Finding, type FixedFinding, type Severity } from "../api.ts";
import { findingMark, evidenceText, fixable } from "../doctor.ts";

const severityLabel: Record<Severity, string> = {
  critical: "Critical",
  high: "High impact",
  medium: "Worth fixing",
  info: "For your information",
};

type FixState = { busy: boolean; note: string | null; consent: string | null };

/** One finding: title and its headline number, opening to the evidence, why
 *  it matters and what to do. App-side fixes apply here and can be undone. */
function Row({ f, catalog, onFixed, openChanges }: { f: Finding; catalog: ActionInfo[]; onFixed: () => void; openChanges: () => void }) {
  const [open, setOpen] = useState(false);
  const [fix, setFix] = useState<FixState>({ busy: false, note: null, consent: null });
  const mark = findingMark(f.severity);
  const head: Evidence | undefined = f.evidence.find((e) => typeof e.value === "number") ?? f.evidence[0];
  const { now, sessionMode, pick } = fixable(f, catalog);
  const id = `f-${f.rule_id}`;

  const apply = async (proceedWithout = false) => {
    setFix({ busy: true, note: null, consent: null });
    try {
      for (const a of now) {
        const r = await changes.apply(a.id, a.params, proceedWithout);
        if (r.status === "needs_consent") {
          setFix({ busy: false, note: null, consent: r.reason });
          return;
        }
      }
      setFix({ busy: false, note: "Done. You can undo it on the Changes screen.", consent: null });
      onFixed();
    } catch (e) {
      setFix({ busy: false, note: `Couldn't make the change: ${String(e)}`, consent: null });
    }
  };

  return (
    <li className="finding">
      <span className={`dot ${mark}`} role="img" aria-label={severityLabel[f.severity]} />
      <button className="finding-head" aria-expanded={open} aria-controls={open ? id : undefined} onClick={() => setOpen(!open)}>
        <b>{f.title}</b>
        <span className="finding-num">
          {severityLabel[f.severity]}
          {head && ` · ${evidenceText(head)}`}
        </span>
      </button>
      {open && (
        <div className="finding-body" id={id}>
          <dl className="finding-ev">
            {f.evidence.map((e) => (
              <div key={e.name}>
                <dt>{e.name}</dt>
                <dd>{evidenceText(e, false)}</dd>
              </div>
            ))}
          </dl>
          <p>{f.explanation}</p>
          {f.remedy.steps.length > 0 && (
            <ul className="finding-steps">
              {f.remedy.steps.map((s) => (
                <li key={s}>{s}</li>
              ))}
            </ul>
          )}
          {sessionMode.length > 0 && <p className="hint">Session Mode makes this change while you play and puts it back afterwards.</p>}
          <div className="actions">
            {now.length > 0 && (
              <button className="btn primary" disabled={fix.busy} onClick={() => apply()}>
                {fix.busy ? "Changing…" : now.length > 1 ? `Fix all ${now.length}` : "Fix it"}
              </button>
            )}
            {pick && (
              <button className="btn" onClick={openChanges}>
                Choose on Changes
              </button>
            )}
          </div>
          {fix.consent && (
            <div className="finding-consent" role="alert">
              <p>{fix.consent}</p>
              <button className="btn" onClick={() => apply(true)}>
                Continue without a restore point
              </button>
            </div>
          )}
          <p className="hint finding-status" role="status">
            {fix.note}
          </p>
          <p className="finding-meta">
            {f.rule_id} · {f.confidence} confidence
          </p>
        </div>
      )}
    </li>
  );
}

/** Doctor's findings as a widget: most severe first, at most five shown until
 *  "Show all" (docs/04-doctor.md, "Ordering and presentation"). */
export function Findings({
  findings,
  fixed,
  checked,
  title,
  error,
  onFixed,
  openChanges,
}: {
  findings: Finding[] | null;
  /** Session findings gone since (docs/04-doctor.md, "Verified fixes"). */
  fixed?: FixedFinding[];
  checked: number;
  title: string;
  error?: string | null;
  onFixed: () => void;
  openChanges: () => void;
}) {
  const [catalog, setCatalog] = useState<ActionInfo[]>([]);
  const [all, setAll] = useState(false);
  useEffect(() => {
    changes.catalog().then(setCatalog, () => {});
  }, []);
  const shown = findings ? (all ? findings : findings.slice(0, 5)) : [];
  const attention = findings?.filter((f) => f.severity !== "info").length ?? 0;
  return (
    <section className="widget" aria-labelledby="doctor-h" aria-busy={findings === null && !error}>
      <h3 id="doctor-h">
        {title}
        <small>
          {error ? "Unavailable" : findings === null ? "Checking…" : attention === 0 ? `All clear · ${checked} checks` : `${attention} to look at`}
        </small>
      </h3>
      {error && <p className="error-text">{error}</p>}
      {findings && findings.length === 0 && <p className="hint">Nothing slowing this PC down was found.</p>}
      {shown.length > 0 && (
        <ul className="clist findings">
          {shown.map((f) => (
            <Row key={f.rule_id} f={f} catalog={catalog} onFixed={onFixed} openChanges={openChanges} />
          ))}
        </ul>
      )}
      {findings && findings.length > 5 && (
        <button className="link" onClick={() => setAll(!all)}>
          {all ? "Show fewer" : `Show all ${findings.length}`}
        </button>
      )}
      {fixed && fixed.length > 0 && (
        <details className="vfixed">
          <summary>Verified fixed · {fixed.length}</summary>
          <ul>
            {fixed.map((x) => (
              <li key={x.rule_id + x.title}>
                {x.title}: not found in the {x.sessions_since} sessions since.
                {x.before.length > 0 && <> Before: {x.before.map((e) => evidenceText(e)).join(", ")}.</>}
              </li>
            ))}
          </ul>
        </details>
      )}
    </section>
  );
}
