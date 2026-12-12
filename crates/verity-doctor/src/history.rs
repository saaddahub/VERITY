//! Session findings across a game's recent sessions (docs/04-doctor.md,
//! "Cross-session rules" and "Verified fixes").

use serde::{Deserialize, Serialize};

use crate::{Evidence, EvidenceValue, Finding, Report, RuleKind};

/// Recent sessions compared.
pub const HISTORY_SESSIONS: usize = 10;
/// Later sessions without the finding before it counts as fixed.
pub const FIXED_AFTER: usize = 3;

/// A session finding that stopped firing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FixedFinding {
    pub rule_id: String,
    pub title: String,
    /// The evidence the last time it fired.
    pub before: Vec<Evidence>,
    pub last_seen_session: i64,
    /// Sessions since, none with the finding.
    pub sessions_since: u64,
}

/// The session findings worth keeping for later comparison.
pub fn session_findings(report: &Report) -> Vec<Finding> {
    report
        .findings
        .iter()
        .filter(|f| f.kind == RuleKind::Session)
        .cloned()
        .collect()
}

/// `history`: (session id, its session findings) for the game's recent
/// sessions, oldest first, ending with this report's session. States how
/// often each finding recurs and lists findings that stopped firing.
pub fn apply(report: &mut Report, history: &[(i64, Vec<Finding>)]) {
    let same = |a: &Finding, b: &Finding| a.rule_id == b.rule_id && a.title == b.title;
    let total = history.len();
    if total > 1 {
        for f in report
            .findings
            .iter_mut()
            .filter(|f| f.kind == RuleKind::Session)
        {
            let seen = history
                .iter()
                .filter(|(_, fs)| fs.iter().any(|g| same(f, g)))
                .count();
            f.evidence.push(Evidence {
                name: "sessions with this finding".into(),
                value: EvidenceValue::Text(format!("{seen} of your last {total}")),
                unit: String::new(),
            });
        }
    }
    // Where each finding fired last.
    let mut last: Vec<(usize, i64, &Finding)> = Vec::new();
    for (i, (sid, fs)) in history.iter().enumerate() {
        for f in fs {
            match last.iter_mut().find(|(_, _, g)| same(f, g)) {
                Some(e) => *e = (i, *sid, f),
                None => last.push((i, *sid, f)),
            }
        }
    }
    report.verified_fixed = last
        .into_iter()
        .filter(|(i, _, _)| total - 1 - i >= FIXED_AFTER)
        .map(|(i, sid, f)| FixedFinding {
            rule_id: f.rule_id.clone(),
            title: f.title.clone(),
            before: f.evidence.clone(),
            last_seen_session: sid,
            sessions_since: (total - 1 - i) as u64,
        })
        .collect();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Confidence, Remedy, RemedyKind, Severity, SCHEMA_VERSION};

    fn f(rule: &str, v: f64) -> Finding {
        Finding {
            rule_id: rule.into(),
            kind: RuleKind::Session,
            severity: Severity::Medium,
            confidence: Confidence::High,
            title: format!("{rule} on game"),
            evidence: vec![Evidence {
                name: "share".into(),
                value: EvidenceValue::Number(v),
                unit: "%".into(),
            }],
            explanation: String::new(),
            remedy: Remedy {
                kind: RemedyKind::None,
                actions: vec![],
                steps: vec![],
            },
        }
    }

    fn report(findings: Vec<Finding>) -> Report {
        Report {
            schema: SCHEMA_VERSION,
            session_id: Some(5),
            rules_checked: vec![],
            findings,
            verified_fixed: vec![],
        }
    }

    #[test]
    fn recurrence_is_stated_and_a_finding_gone_three_sessions_is_fixed() {
        let history = vec![
            (1, vec![f("D013", 9.0), f("D020", 30.0)]),
            (2, vec![f("D020", 25.0)]),
            (3, vec![]),
            (4, vec![f("D020", 28.0)]),
            (5, vec![f("D020", 27.0)]),
        ];
        let mut r = report(history[4].1.clone());
        apply(&mut r, &history);
        assert_eq!(
            r.findings[0].evidence[1].value,
            EvidenceValue::Text("4 of your last 5".into())
        );
        assert_eq!(r.verified_fixed.len(), 1, "{:?}", r.verified_fixed);
        let x = &r.verified_fixed[0];
        assert_eq!(
            (x.rule_id.as_str(), x.last_seen_session, x.sessions_since),
            ("D013", 1, 4)
        );
        assert_eq!(x.before[0].value, EvidenceValue::Number(9.0));

        // Two sessions without it is not enough.
        let short = vec![(1, vec![f("D013", 9.0)]), (2, vec![]), (3, vec![])];
        let mut r = report(vec![]);
        apply(&mut r, &short);
        assert!(r.verified_fixed.is_empty(), "{:?}", r.verified_fixed);
    }
}
