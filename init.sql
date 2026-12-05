-- abacus: initial schema. Applied externally (sqlite3 / turso / sqld); the application never runs DDL.
-- Later changes go in migrations/ as numbered files, e.g. migrations/0001_add_something.sql.

CREATE TABLE IF NOT EXISTS namespaces (
    name       TEXT PRIMARY KEY,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS environments (
    name       TEXT PRIMARY KEY,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS flags (
    namespace   TEXT NOT NULL REFERENCES namespaces(name),
    flag_key    TEXT NOT NULL,
    kind        TEXT NOT NULL CHECK (kind IN ('boolean', 'multivariate')),
    description TEXT NOT NULL DEFAULT '',
    variants    TEXT NOT NULL,              -- JSON: [{"key": "...", "value": ...}]
    created_at  TEXT NOT NULL,
    PRIMARY KEY (namespace, flag_key)
);

-- One row per (flag, environment): the promotable unit.
CREATE TABLE IF NOT EXISTS flag_configs (
    namespace  TEXT NOT NULL,
    flag_key   TEXT NOT NULL,
    env        TEXT NOT NULL REFERENCES environments(name),
    version    INTEGER NOT NULL,            -- bumped on every write; used for optimistic concurrency
    config     TEXT NOT NULL,               -- JSON: EnvConfig (enabled, off_variant, salt, strategy, overrides)
    updated_at TEXT NOT NULL,
    PRIMARY KEY (namespace, flag_key, env),
    FOREIGN KEY (namespace, flag_key) REFERENCES flags(namespace, flag_key) ON DELETE CASCADE
);

-- Tokens are never stored, only their sha256 hex. Example:
--   INSERT INTO api_keys(id, name, key_hash, role, namespaces, environments, created_at)
--   VALUES ('k1', 'checkout-service', '<sha256 hex of token>', 'read', '["default"]', '["prod"]', datetime('now'));
-- role: read = evaluate + view, write = also change flags/configs/promote, admin = also create namespaces/environments, read audit.
-- namespaces / environments: JSON arrays of names, or ["*"] for all.
CREATE TABLE IF NOT EXISTS api_keys (
    id           TEXT PRIMARY KEY,
    name         TEXT NOT NULL,
    key_hash     TEXT NOT NULL UNIQUE,
    role         TEXT NOT NULL CHECK (role IN ('read', 'write', 'admin')),
    namespaces   TEXT NOT NULL,
    environments TEXT NOT NULL DEFAULT '["*"]',
    created_at   TEXT NOT NULL,
    revoked      INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS audit_log (
    id        INTEGER PRIMARY KEY AUTOINCREMENT,
    ts        TEXT NOT NULL,
    actor     TEXT NOT NULL,
    action    TEXT NOT NULL,
    namespace TEXT,
    flag      TEXT,
    env       TEXT,
    old_value TEXT,
    new_value TEXT
);
CREATE INDEX IF NOT EXISTS audit_log_ns ON audit_log(namespace, id);

INSERT OR IGNORE INTO namespaces(name, created_at) VALUES ('default', datetime('now'));
