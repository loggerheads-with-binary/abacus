-- 0004: one row per successful POST /v1/evaluate, written in the background in batches.
-- Pruning is up to you, e.g.:  DELETE FROM access_log WHERE ts < strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-30 days');

CREATE TABLE IF NOT EXISTS access_log (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    ts         TEXT    NOT NULL,   -- RFC 3339, UTC, milliseconds: 2026-12-03T09:30:00.123Z
    namespace  TEXT    NOT NULL,
    flag       TEXT    NOT NULL,
    env        TEXT    NOT NULL,
    event_id   TEXT,               -- the caller's correlation id, if it sent one
    subject_id TEXT,               -- sha256-prefix of the subject by default; see ABACUS_ACCESS_LOG_SUBJECTS
    attempt    INTEGER,
    variant    TEXT    NOT NULL,   -- variant key served
    value      TEXT    NOT NULL,   -- that variant's value, as JSON text
    reason     TEXT    NOT NULL,   -- why: static, percentage, override, disabled, ...
    version    INTEGER NOT NULL,   -- config version that was served
    actor      TEXT    NOT NULL    -- who called: key:<name> or user:<name>
);

CREATE INDEX IF NOT EXISTS access_log_scope ON access_log(namespace, flag, env, id);
CREATE INDEX IF NOT EXISTS access_log_event ON access_log(event_id);
