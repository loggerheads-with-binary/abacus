-- 0016: named targeting segments, per namespace. A rule in a flag config refers to them by name (rules[].segments).
-- version is a millisecond timestamp, so the Redis cache can tell newer from older even across delete + re-create.
CREATE TABLE IF NOT EXISTS segments (
    namespace   TEXT NOT NULL REFERENCES namespaces(name),
    name        TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    definition  TEXT NOT NULL,           -- JSON: {"countries": [], "regions": [], "plans": []}
    version     INTEGER NOT NULL,
    created_by  TEXT,
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL,
    PRIMARY KEY (namespace, name)
);
