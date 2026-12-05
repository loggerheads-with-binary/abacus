-- 0012: email notifications. Per event on/off and CC lists, set by admins in the UI.
-- A missing row means the event default (see `EVENTS` in src/notice.rs). event = '*' holds the global CC list.
-- cc: JSON array of email addresses. Password-related events never CC anyone (enforced in code).
CREATE TABLE IF NOT EXISTS email_settings (
    event      TEXT PRIMARY KEY,
    enabled    INTEGER NOT NULL DEFAULT 1,
    cc         TEXT NOT NULL DEFAULT '[]',
    updated_at TEXT,
    updated_by TEXT
);
-- Who created / last changed each resource (users.id, NULL = unknown). Used to pick notification recipients.
ALTER TABLE namespaces   ADD COLUMN created_by TEXT;
ALTER TABLE environments ADD COLUMN created_by TEXT;
ALTER TABLE environments ADD COLUMN updated_by TEXT;
ALTER TABLE flags        ADD COLUMN created_by TEXT;
ALTER TABLE flags        ADD COLUMN updated_by TEXT;
ALTER TABLE tags         ADD COLUMN updated_by TEXT;
