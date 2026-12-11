-- Process rules (docs/12-process-rules.md). `body` is the rule as JSON,
-- validated by the service before it is stored.
CREATE TABLE rules (
    id          INTEGER PRIMARY KEY,
    enabled     INTEGER NOT NULL,
    body        TEXT NOT NULL,
    updated_utc TEXT NOT NULL
);
