//! Frame Story for a stored session, computed on demand (`story.get`,
//! `story.export`) and at session end.

use std::sync::Mutex;

use verity_core::metrics::{counted_frames, summarize, Frame, Thresholds};
use verity_core::telemetry::{SessionSummary, SysEvent};
use verity_store::{SessionBounds, Store, StoreError};
use verity_story::analyze::CANDIDATE_KINDS;
use verity_story::pool::{SessionStats, POOL_SESSIONS};
use verity_story::{analyze, Input, Interval, Story};

pub struct StoryOut {
    pub story: Story,
    pub frames: Vec<Frame>,
    /// Candidate events only: what the timeline lanes show.
    pub events: Vec<SysEvent>,
    pub bounds: SessionBounds,
    pub summary: SessionSummary,
    pub started_utc: String,
}

pub fn for_session(store: &Store, id: i64) -> Result<StoryOut, verity_store::StoreError> {
    let row = store.get(id)?;
    let bounds = store.bounds(id)?;
    let frames = store.all_frames(id)?;
    let all = store.events(id)?;
    let excluded: Vec<Interval> = excluded(&all)
        .into_iter()
        .map(|(start, end)| Interval { start, end })
        .collect();
    let caveats: Vec<String> = all
        .iter()
        .filter(|e| e.kind == "caveat")
        .map(|e| e.subject.clone())
        .collect();
    let events: Vec<SysEvent> = all
        .into_iter()
        .filter(|e| CANDIDATE_KINDS.contains(&e.kind.as_str()))
        .collect();
    let mut story = analyze(&Input {
        frames: &frames,
        qpc_freq: bounds.qpc_freq,
        capture_start: bounds.started_qpc,
        capture_end: bounds.ended_qpc,
        excluded: &excluded,
        events: &events,
        capture_mode: &row.summary.capture_mode,
        thresholds: &Thresholds::default(),
    });
    story.caveats.extend(caveats);
    pool(store, id, bounds.game_id, &mut story)?;
    Ok(StoryOut {
        story,
        frames,
        events,
        bounds,
        summary: row.summary,
        started_utc: row.started_utc,
    })
}

/// The `[start, end)` periods a session's game was not in front.
pub fn background(events: &[SysEvent]) -> Vec<(u64, u64)> {
    spans(events, "background")
}

/// Background periods and capture gaps: left out of every frame number.
fn excluded(events: &[SysEvent]) -> Vec<(u64, u64)> {
    let mut out = background(events);
    out.extend(spans(events, "capture_gap"));
    out
}

fn spans(events: &[SysEvent], kind: &str) -> Vec<(u64, u64)> {
    events
        .iter()
        .filter(|e| e.kind == kind)
        .map(|e| (e.qpc, e.qpc + e.duration_ticks))
        .collect()
}

/// Settings key: the counting rules the stored summaries follow. "2" leaves
/// pauses and background time out (2026-12-15, docs/notes/decisions.md).
const STATS_RULES: (&str, &str) = ("stats_rules", "2");

/// Recounts every stored session once after the counting rules change, so old
/// sessions read like new ones. Oldest first, so each refreshed story pools
/// against refreshed ones; the store is locked per session, not throughout.
pub fn recount_all(store: &Mutex<Store>) {
    let lock = || store.lock().unwrap_or_else(|e| e.into_inner());
    if lock().setting(STATS_RULES.0).ok().flatten().as_deref() == Some(STATS_RULES.1) {
        return;
    }
    let ids: Vec<i64> = match lock().list() {
        Ok(rows) => rows.iter().rev().map(|r| r.id).collect(),
        Err(e) => return tracing::warn!("recount: listing sessions failed: {e}"),
    };
    for &id in &ids {
        if let Err(e) = recount(&mut lock(), id) {
            tracing::warn!("recount: session {id}: {e}");
        }
    }
    match lock().set_setting(STATS_RULES.0, STATS_RULES.1) {
        Ok(()) => tracing::info!("recounted {} sessions", ids.len()),
        Err(e) => tracing::warn!("recount: saving the rules version failed: {e}"),
    }
}

fn recount(store: &mut Store, id: i64) -> Result<(), StoreError> {
    let mut row = store.get(id)?;
    let b = store.bounds(id)?;
    let frames = store.all_frames(id)?;
    // The session's own warm-up: a Lab run may use a longer one.
    let t = Thresholds {
        warmup_s: row.summary.warmup_excluded_s,
        ..Thresholds::default()
    };
    let counted = counted_frames(
        &frames,
        b.started_qpc,
        b.qpc_freq,
        &excluded(&store.events(id)?),
        &t,
    );
    row.summary.stats = summarize(&counted, b.qpc_freq, &t);
    store.set_summary(id, &row.summary)?;
    // Refreshes this session's cached story for the pools.
    for_session(store, id).map(drop)
}

/// Caches this session's pair counts, then adds what recent sessions show
/// (docs/07-frame-story.md, steps 6 and 7).
// shortcut: sessions recorded before M8 join the pool only once their story
// is opened; backfill them at service start if pools look thin.
fn pool(
    store: &Store,
    id: i64,
    game_id: Option<i64>,
    story: &mut Story,
) -> Result<(), verity_store::StoreError> {
    let own = serde_json::to_string(&SessionStats::of(story))
        .map_err(|e| verity_store::StoreError::Codec(e.to_string()))?;
    store.put_session_cache(id, "story", &own)?;
    let load = |game: Option<i64>| -> Result<Vec<SessionStats>, verity_store::StoreError> {
        Ok(store
            .session_cache_before(id, "story", game, POOL_SESSIONS)?
            .iter()
            .filter_map(|(_, j)| serde_json::from_str(j).ok())
            .collect())
    };
    let machine = load(None)?;
    let game = match game_id {
        Some(g) => load(Some(g))?,
        None => Vec::new(),
    };
    verity_story::pool::apply(story, &game, &machine);
    Ok(())
}

/// The shareable HTML report.
pub fn html(out: &StoryOut) -> String {
    verity_story::html::render(&verity_story::html::Report {
        exe: &out.summary.exe,
        started_utc: &out.started_utc,
        avg_fps: out.summary.stats.avg_fps,
        low_1pct_fps: out.summary.stats.low_1pct_fps,
        story: &out.story,
        frames: &out.frames,
        events: &out.events,
        qpc_freq: out.bounds.qpc_freq,
        capture_start: out.bounds.started_qpc,
        capture_end: out.bounds.ended_qpc,
    })
}
