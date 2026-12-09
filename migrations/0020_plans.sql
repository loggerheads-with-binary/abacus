-- 0020: the plan names targeting can use. Global; only admins change them.
-- Rules and segments still match whatever plan string the caller sends; this list is what the UI offers,
-- and a plan that no config or segment names can be deleted. Seeded with the plans earlier versions offered.
CREATE TABLE IF NOT EXISTS plans (
    name        TEXT PRIMARY KEY,
    description TEXT NOT NULL DEFAULT '',
    created_by  TEXT,
    created_at  TEXT NOT NULL
);
INSERT OR IGNORE INTO plans(name, created_at) VALUES
    ('free', datetime('now')), ('trial', datetime('now')), ('starter', datetime('now')), ('pro', datetime('now')),
    ('team', datetime('now')), ('business', datetime('now')), ('enterprise', datetime('now'));
