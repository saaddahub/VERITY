//! Frame Story across sessions (docs/07-frame-story.md, steps 6 and 7):
//! pooled counts per `(kind, subject)` over recent sessions, and causes that
//! stopped coinciding with stutter ("verified fixed").

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::analyze::{remedy, Remedy};
use crate::stats::{binomial_upper_tail, holm};
use crate::Story;

/// Sessions pooled, newest last.
pub const POOL_SESSIONS: usize = 20;
/// Later sessions without the cause before it counts as fixed.
pub const FIXED_AFTER: usize = 3;

/// One tested pair in one session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PairStat {
    pub kind: String,
    pub subject: String,
    pub k: u64,
    pub n: u64,
    /// Hitch groups expected to overlap by chance (`n × p0`).
    pub expected: f64,
    /// "likely", "possible" or "" in that session.
    pub label: String,
}

/// What pooling needs from one stored session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionStats {
    pub hitch_groups: u64,
    /// Eligible minutes.
    pub minutes: f64,
    pub pairs: Vec<PairStat>,
}

impl SessionStats {
    pub fn of(story: &Story) -> Self {
        Self {
            hitch_groups: story.hitch_groups,
            minutes: if story.hitch_rate_per_min > 0.0 {
                story.hitch_groups as f64 / story.hitch_rate_per_min
            } else {
                0.0
            },
            pairs: story.pairs.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pooled {
    /// Sessions in which the pair occurred.
    pub sessions: u64,
    pub k: u64,
    pub n: u64,
    pub lift: f64,
    /// Holm-adjusted over the pooled pairs.
    pub p: f64,
    /// "likely", "possible" or "" over the pool.
    pub label: String,
}

/// A cause that no longer coincides with stutter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fixed {
    pub kind: String,
    pub subject: String,
    /// Sessions since it last coincided.
    pub sessions_after: u64,
    /// Hitch groups per minute in the sessions where it coincided.
    pub before_rate: f64,
    /// Hitch groups per minute in the sessions since.
    pub after_rate: f64,
    pub remedy: Remedy,
}

/// Step 4's labels, shared by one session and the pool.
pub fn label(k: u64, lift: f64, p: f64) -> Option<&'static str> {
    if k >= 3 && lift >= 3.0 && p < 0.01 {
        Some("likely")
    } else if k >= 2 && lift >= 2.0 && p < 0.05 {
        Some("possible")
    } else {
        None
    }
}

/// Pooled statistics per pair. A session's `p0` differs from another's, so
/// the pool tests `K` of `N` against the mean rate `E / N`.
pub fn pooled(sessions: &[SessionStats]) -> BTreeMap<(String, String), Pooled> {
    let mut sums: BTreeMap<(String, String), (u64, u64, u64, f64)> = BTreeMap::new();
    for s in sessions {
        for x in &s.pairs {
            let e = sums.entry((x.kind.clone(), x.subject.clone())).or_default();
            e.0 += 1;
            e.1 += x.k;
            e.2 += x.n;
            e.3 += x.expected;
        }
    }
    let raw: Vec<f64> = sums
        .values()
        .map(|&(_, k, n, e)| {
            if n > 0 {
                binomial_upper_tail(k, n, (e / n as f64).min(1.0))
            } else {
                1.0
            }
        })
        .collect();
    let adjusted = holm(&raw);
    sums.into_iter()
        .zip(adjusted)
        .map(|((key, (sessions, k, n, e)), p)| {
            let lift = if e > 0.0 { k as f64 / e } else { 0.0 };
            let pooled = Pooled {
                sessions,
                k,
                n,
                lift,
                p,
                label: label(k, lift, p).unwrap_or_default().into(),
            };
            (key, pooled)
        })
        .collect()
}

/// Adds pooled evidence to `story`'s causes, promotes a possible cause the
/// pool calls likely, and lists causes fixed since. `game` and `machine` are
/// recent sessions, oldest first, each ending with this one.
pub fn apply(story: &mut Story, game: &[SessionStats], machine: &[SessionStats]) {
    let by_game = pooled(game);
    let by_machine = pooled(machine);
    let more_than_one = |p: Option<&Pooled>| p.filter(|p| p.sessions > 1).cloned();
    for c in &mut story.causes {
        let key = (c.kind.clone(), c.subject.clone());
        c.pooled = more_than_one(by_game.get(&key));
        c.pooled_machine = more_than_one(by_machine.get(&key));
        let pooled_likely = [&c.pooled, &c.pooled_machine]
            .iter()
            .any(|p| p.as_ref().is_some_and(|p| p.label == "likely"));
        if c.label == "possible" && pooled_likely {
            c.label = "likely".into();
        }
    }
    story.fixed = fixed(game);
}

/// Pairs that coincided in an earlier session and in none of the
/// `FIXED_AFTER` or more sessions since.
pub fn fixed(sessions: &[SessionStats]) -> Vec<Fixed> {
    let mut last: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    for (i, s) in sessions.iter().enumerate() {
        for x in s.pairs.iter().filter(|x| !x.label.is_empty()) {
            last.insert((&x.kind, &x.subject), i);
        }
    }
    let rate = |v: &mut dyn Iterator<Item = &SessionStats>| {
        let (g, m) = v.fold((0u64, 0.0), |(g, m), s| (g + s.hitch_groups, m + s.minutes));
        if m > 0.0 {
            g as f64 / m
        } else {
            0.0
        }
    };
    last.into_iter()
        .filter(|&(_, i)| sessions.len() - 1 - i >= FIXED_AFTER)
        .map(|((kind, subject), i)| {
            let coincided = |s: &SessionStats| {
                s.pairs
                    .iter()
                    .any(|x| x.kind == kind && x.subject == subject && !x.label.is_empty())
            };
            Fixed {
                kind: kind.into(),
                subject: subject.into(),
                sessions_after: (sessions.len() - 1 - i) as u64,
                before_rate: rate(&mut sessions[..=i].iter().filter(|s| coincided(s))),
                after_rate: rate(&mut sessions[i + 1..].iter()),
                remedy: remedy(kind, subject),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(subject: &str, k: u64, n: u64, expected: f64, label: &str) -> PairStat {
        PairStat {
            kind: "dpc".into(),
            subject: subject.into(),
            k,
            n,
            expected,
            label: label.into(),
        }
    }

    fn session(groups: u64, pairs: Vec<PairStat>) -> SessionStats {
        SessionStats {
            hitch_groups: groups,
            minutes: 10.0,
            pairs,
        }
    }

    #[test]
    fn pooling_sums_counts_and_finds_what_one_session_cannot() {
        // 2 of 10 each time, 0.5 expected: weak alone, strong over 4 sessions.
        let s: Vec<_> = (0..4)
            .map(|_| session(10, vec![pair("nvlddmkm.sys", 2, 10, 0.5, "")]))
            .collect();
        let p = &pooled(&s)[&("dpc".to_string(), "nvlddmkm.sys".to_string())];
        assert_eq!((p.sessions, p.k, p.n), (4, 8, 40));
        assert!((p.lift - 4.0).abs() < 1e-9);
        assert_eq!(p.label, "likely", "{p:?}");
        // A pair at chance level stays unlabeled however much is pooled.
        let c: Vec<_> = (0..20)
            .map(|_| session(10, vec![pair("tcpip.sys", 2, 10, 2.0, "")]))
            .collect();
        assert_eq!(pooled(&c)[&("dpc".into(), "tcpip.sys".into())].label, "");
    }

    #[test]
    fn a_cause_absent_for_three_sessions_is_fixed_with_rates() {
        let mut s = vec![
            session(20, vec![pair("a.sys", 5, 20, 0.5, "likely")]),
            session(4, vec![pair("a.sys", 0, 4, 0.5, "")]),
            session(4, vec![]),
        ];
        assert!(fixed(&s).is_empty(), "only two sessions since");
        s.push(session(2, vec![]));
        let f = fixed(&s);
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].sessions_after, 3);
        assert!((f[0].before_rate - 2.0).abs() < 1e-9);
        assert!((f[0].after_rate - 10.0 / 30.0).abs() < 1e-9);
        // Coinciding again resets it.
        s.push(session(9, vec![pair("a.sys", 3, 9, 0.5, "possible")]));
        assert!(fixed(&s).is_empty());
    }
}
