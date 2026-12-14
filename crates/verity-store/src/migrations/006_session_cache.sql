-- Per-session results kept for cross-session views: Frame Story's pair
-- counts (kind 'story', docs/07-frame-story.md step 6) and Doctor's session
-- findings (kind 'doctor', docs/04-doctor.md "Verified fixes"), as JSON.
CREATE TABLE session_cache (
    session_id INTEGER NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    kind       TEXT NOT NULL,
    body       TEXT NOT NULL,
    PRIMARY KEY (session_id, kind)
);
