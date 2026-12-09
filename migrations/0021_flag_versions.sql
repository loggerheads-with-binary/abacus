-- 0021: every saved config version is kept, so it can be named, discussed and rolled back to.
--   flag_config_versions  one row per (flag, environment, version): the full config as saved, who saved it, and an
--                         optional human name. Written by every config write (edit, promote, approval, rollback).
--                         Versions saved before this migration are not available, except each config's current one.
--   flag_version_comments free-text notes on a version.
--   users.version_envs    environments where the user holds Version Management (may roll back). Admins hold it everywhere.
CREATE TABLE IF NOT EXISTS flag_config_versions (
    namespace  TEXT NOT NULL,
    flag_key   TEXT NOT NULL,
    env        TEXT NOT NULL,
    version    INTEGER NOT NULL,
    config     TEXT NOT NULL,
    created_by TEXT,
    created_at TEXT NOT NULL,
    name       TEXT,
    PRIMARY KEY (namespace, flag_key, env, version),
    FOREIGN KEY (namespace, flag_key) REFERENCES flags(namespace, flag_key) ON DELETE CASCADE
);
CREATE TABLE IF NOT EXISTS flag_version_comments (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    namespace  TEXT NOT NULL,
    flag_key   TEXT NOT NULL,
    env        TEXT NOT NULL,
    version    INTEGER NOT NULL,
    author     TEXT NOT NULL,
    body       TEXT NOT NULL,
    created_at TEXT NOT NULL,
    FOREIGN KEY (namespace, flag_key) REFERENCES flags(namespace, flag_key) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS flag_version_comments_v ON flag_version_comments(namespace, flag_key, env, version);
INSERT OR IGNORE INTO flag_config_versions(namespace, flag_key, env, version, config, created_by, created_at)
    SELECT namespace, flag_key, env, version, config, NULL, updated_at FROM flag_configs;
ALTER TABLE users ADD COLUMN version_envs TEXT NOT NULL DEFAULT '[]';
