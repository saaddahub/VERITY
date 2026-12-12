//! Session events, session-to-game links and capture bounds (M4/M5).

use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use verity_core::telemetry::SysEvent;

use crate::{Store, StoreError};

/// Capture bounds of a stored session, for Frame Story.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionBounds {
    pub started_qpc: u64,
    pub ended_qpc: u64,
    pub qpc_freq: u64,
    pub game_id: Option<i64>,
}

/// A game session during which Defender scanned (Frame Story `scan` event).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ScanSession {
    pub session_id: i64,
    pub started_utc: String,
    pub game: Option<String>,
}

/// Writes a session's events inside the caller's transaction.
pub(crate) fn insert(
    tx: &rusqlite::Transaction,
    id: i64,
    events: &[SysEvent],
) -> Result<(), StoreError> {
    let mut stmt = tx.prepare(
        "INSERT INTO events (session_id, qpc, duration_ticks, kind, subject, magnitude)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?;
    for e in events {
        stmt.execute(params![
            id,
            e.qpc as i64,
            e.duration_ticks as i64,
            e.kind,
            e.subject,
            e.magnitude
        ])?;
    }
    Ok(())
}

impl Store {
    /// Every event of a session, in time order (capture gaps included).
    pub fn events(&self, id: i64) -> Result<Vec<SysEvent>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT qpc, duration_ticks, kind, ifnull(subject, ''), ifnull(magnitude, 0)
             FROM events WHERE session_id = ?1 ORDER BY qpc, id",
        )?;
        let rows = stmt
            .query_map([id], |r| {
                Ok(SysEvent {
                    qpc: r.get::<_, i64>(0)? as u64,
                    duration_ticks: r.get::<_, i64>(1)? as u64,
                    kind: r.get(2)?,
                    subject: r.get(3)?,
                    magnitude: r.get(4)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn bounds(&self, id: i64) -> Result<SessionBounds, StoreError> {
        self.conn
            .query_row(
                "SELECT started_qpc, ifnull(ended_qpc, started_qpc), qpc_freq, game_id
                 FROM sessions WHERE id = ?1",
                [id],
                |r| {
                    Ok(SessionBounds {
                        started_qpc: r.get::<_, i64>(0)? as u64,
                        ended_qpc: r.get::<_, i64>(1)? as u64,
                        qpc_freq: r.get::<_, i64>(2)? as u64,
                        game_id: r.get(3)?,
                    })
                },
            )
            .optional()?
            .ok_or_else(|| StoreError::NotFound(format!("session {id}")))
    }

    /// Every module a game was seen loading in its recorded sessions (kernel
    /// image-load events, kind `module`), sorted; empty if never watched.
    pub fn game_modules(&self, game_id: i64) -> Result<Vec<String>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT DISTINCT e.subject FROM events e JOIN sessions s ON s.id = e.session_id
             WHERE s.game_id = ?1 AND e.kind = 'module' ORDER BY e.subject",
        )?;
        let rows = stmt
            .query_map([game_id], |r| r.get(0))?
            .collect::<Result<Vec<String>, _>>()?;
        Ok(rows)
    }

    /// Keeps a JSON result of `kind` ("story", "doctor") for a session,
    /// replacing any.
    pub fn put_session_cache(
        &self,
        session_id: i64,
        kind: &str,
        body: &str,
    ) -> Result<(), StoreError> {
        self.conn.execute(
            "INSERT OR REPLACE INTO session_cache (session_id, kind, body) VALUES (?1, ?2, ?3)",
            params![session_id, kind, body],
        )?;
        Ok(())
    }

    /// Kept results of `kind` for up to `limit` sessions up to and including
    /// `session_id`, oldest first, as (session id, JSON): of game `game_id`,
    /// or of every game when None.
    pub fn session_cache_before(
        &self,
        session_id: i64,
        kind: &str,
        game_id: Option<i64>,
        limit: usize,
    ) -> Result<Vec<(i64, String)>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT c.session_id, c.body FROM session_cache c JOIN sessions s ON s.id = c.session_id
             WHERE c.session_id <= ?1 AND c.kind = ?2 AND (?3 IS NULL OR s.game_id = ?3)
             ORDER BY c.session_id DESC LIMIT ?4",
        )?;
        let mut rows = stmt
            .query_map(params![session_id, kind, game_id, limit as i64], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })?
            .collect::<Result<Vec<(i64, String)>, _>>()?;
        rows.reverse();
        Ok(rows)
    }

    /// Sessions of the last `days` days during which Defender scanned, newest first.
    pub fn scan_sessions(&self, days: u64) -> Result<Vec<ScanSession>, StoreError> {
        let since = crate::format_utc(crate::unix_now().saturating_sub(days * 86_400));
        let mut stmt = self.conn.prepare(
            "SELECT s.id, s.started_utc, g.name FROM sessions s
             LEFT JOIN games g ON g.id = s.game_id
             WHERE s.started_utc >= ?1
               AND EXISTS (SELECT 1 FROM events e WHERE e.session_id = s.id AND e.kind = 'scan')
             ORDER BY s.started_utc DESC, s.id DESC LIMIT 5",
        )?;
        let rows = stmt
            .query_map([since], |r| {
                Ok(ScanSession {
                    session_id: r.get(0)?,
                    started_utc: r.get(1)?,
                    game: r.get(2)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// All frames of a session, chunk by chunk.
    pub fn all_frames(&self, id: i64) -> Result<Vec<verity_core::metrics::Frame>, StoreError> {
        let chunks: u32 = self.conn.query_row(
            "SELECT COUNT(*) FROM frame_chunks WHERE session_id = ?1",
            [id],
            |r| r.get(0),
        )?;
        let mut out = Vec::new();
        for seq in 0..chunks {
            out.extend(self.frames(id, seq)?);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_links_and_bounds() {
        let mut s = Store::open_in_memory().unwrap();
        let game = s
            .add_game(&crate::NewGame {
                name: "G",
                exe_path: r"C:\g.exe",
                source: "manual",
                launcher_id: None,
            })
            .unwrap();
        let ev = |q: u64, k: &str| SysEvent {
            qpc: q,
            duration_ticks: 5,
            kind: k.into(),
            subject: "a.sys".into(),
            magnitude: 1.5,
        };
        let summary: verity_core::telemetry::SessionSummary =
            serde_json::from_value(serde_json::json!({
                "exe": "g.exe", "pid": 1, "capture_mode": "standard", "capture_s": 80.0,
                "warmup_excluded_s": 5.0, "total_frames": 0,
                "stats": { "frame_count": 0, "duration_s": 0.0, "avg_fps": 0.0,
                    "low_1pct_fps": 0.0, "low_01pct_fps": 0.0, "pacing_spread_ms": 0.0,
                    "hitch_groups": [], "hitch_rate_per_min": 0.0 },
                "gpu_adapter": null, "capture_gaps": [], "unparsed_rows": 0, "samples": 0,
                "overhead_cpu_pct": 0.0, "overhead_budget_pct": 1.0
            }))
            .unwrap();
        let new = crate::NewSession {
            pid: 1,
            started_qpc: 100,
            ended_qpc: 900,
            qpc_freq: 10,
            started_utc: "x",
            summary: &summary,
            frames: &[],
            series: &[],
            gaps: &[],
            process_start_filetime: 1234,
            game_id: Some(game),
            profile_json: Some("{}"),
            events: &[ev(300, "dpc"), ev(200, "disk_io"), ev(400, "module")],
        };
        let id = s.insert_session(&new).unwrap();
        assert_eq!(s.game_modules(game).unwrap(), ["a.sys"]);
        assert!(s.game_modules(game + 1).unwrap().is_empty());
        let back = s.events(id).unwrap();
        assert_eq!(
            back,
            [ev(200, "disk_io"), ev(300, "dpc"), ev(400, "module")]
        );
        assert!(s.events(id + 1).unwrap().is_empty());

        let b = s.bounds(id).unwrap();
        assert_eq!(
            b,
            SessionBounds {
                started_qpc: 100,
                ended_qpc: 900,
                qpc_freq: 10,
                game_id: Some(game)
            }
        );
        let start: i64 = s
            .conn
            .query_row(
                "SELECT process_start_filetime FROM sessions WHERE id = ?1",
                [id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(start, 1234);
        assert!(matches!(s.bounds(99), Err(StoreError::NotFound(_))));
        assert!(s.all_frames(id).unwrap().is_empty());

        assert!(s.scan_sessions(30).unwrap().is_empty());
        let now = crate::utc_now();
        let scanned = s
            .insert_session(&crate::NewSession {
                started_utc: &now,
                events: &[ev(400, "scan")],
                ..new
            })
            .unwrap();
        assert_eq!(
            s.scan_sessions(30).unwrap(),
            [ScanSession {
                session_id: scanned,
                started_utc: now,
                game: Some("G".into()),
            }]
        );

        // Cached results: oldest first, bounded, by kind, by game or across all.
        let other = s
            .insert_session(&crate::NewSession {
                game_id: None,
                ..new
            })
            .unwrap();
        for (sid, j) in [(id, "a"), (scanned, "b"), (other, "c")] {
            s.put_session_cache(sid, "story", j).unwrap();
        }
        s.put_session_cache(id, "story", "a2").unwrap();
        s.put_session_cache(id, "doctor", "d").unwrap();
        let bodies = |v: Vec<(i64, String)>| v.into_iter().map(|(_, b)| b).collect::<Vec<_>>();
        assert_eq!(
            bodies(
                s.session_cache_before(other, "story", Some(game), 20)
                    .unwrap()
            ),
            ["a2", "b"]
        );
        assert_eq!(
            bodies(s.session_cache_before(other, "story", None, 2).unwrap()),
            ["b", "c"]
        );
        assert_eq!(
            s.session_cache_before(id, "doctor", None, 20).unwrap(),
            [(id, "d".to_string())]
        );
    }
}
