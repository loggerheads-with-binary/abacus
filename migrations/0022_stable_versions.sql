-- 0022: flag versions become stable tags shared by every environment of a flag.
--   flag_versions      one row per distinct config a flag has ever had. `version` is numbered per flag (not per
--                      environment) and a config that already has a number is never given another one, so
--                      "version 5" means the same config in dev, uat and prod. Names and comments belong to it.
--   flag_env_versions  which environments have been on which version, and when it was last applied there. A version
--                      can be present in several environments; environments may have different version sets.
--   flag_configs       `version` is now the stable tag of the environment's current config. `rev` counts writes to
--                      the row (what `version` used to be) and orders cache writes and concurrent updates.
-- Replaces 0021's per-environment flag_config_versions: its numbers are renumbered, equal configs sharing one.
-- Pending approvals made before this migration hold the old numbers and fail with a version conflict: request again.
CREATE TABLE IF NOT EXISTS flag_versions (
    namespace  TEXT NOT NULL,
    flag_key   TEXT NOT NULL,
    version    INTEGER NOT NULL,
    config     TEXT NOT NULL,
    created_by TEXT,
    created_at TEXT NOT NULL,
    name       TEXT,
    PRIMARY KEY (namespace, flag_key, version),
    FOREIGN KEY (namespace, flag_key) REFERENCES flags(namespace, flag_key) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS flag_versions_config ON flag_versions(namespace, flag_key, config);
CREATE TABLE IF NOT EXISTS flag_env_versions (
    namespace  TEXT NOT NULL,
    flag_key   TEXT NOT NULL,
    env        TEXT NOT NULL,
    version    INTEGER NOT NULL,
    applied_by TEXT,
    applied_at TEXT NOT NULL,
    PRIMARY KEY (namespace, flag_key, env, version),
    FOREIGN KEY (namespace, flag_key) REFERENCES flags(namespace, flag_key) ON DELETE CASCADE
);
ALTER TABLE flag_configs ADD COLUMN rev INTEGER NOT NULL DEFAULT 1;

INSERT INTO flag_versions(namespace, flag_key, version, config, created_by, created_at, name)
SELECT namespace, flag_key,
       ROW_NUMBER() OVER (PARTITION BY namespace, flag_key ORDER BY first_at, first_v),
       config,
       (SELECT x.created_by FROM flag_config_versions x WHERE x.namespace = g.namespace AND x.flag_key = g.flag_key AND x.config = g.config ORDER BY x.created_at, x.version LIMIT 1),
       first_at, name
FROM (SELECT namespace, flag_key, config, MIN(created_at) AS first_at, MIN(version) AS first_v, MAX(name) AS name
      FROM flag_config_versions GROUP BY namespace, flag_key, config) g;

INSERT OR REPLACE INTO flag_env_versions(namespace, flag_key, env, version, applied_by, applied_at)
SELECT o.namespace, o.flag_key, o.env, n.version, o.created_by, o.created_at
FROM flag_config_versions o
JOIN flag_versions n ON n.namespace = o.namespace AND n.flag_key = o.flag_key AND n.config = o.config
ORDER BY o.created_at;

UPDATE flag_configs SET rev = version;
UPDATE flag_configs SET version = COALESCE((SELECT n.version FROM flag_versions n
    WHERE n.namespace = flag_configs.namespace AND n.flag_key = flag_configs.flag_key AND n.config = flag_configs.config), version);

UPDATE flag_version_comments SET version = COALESCE((
    SELECT n.version FROM flag_config_versions o
    JOIN flag_versions n ON n.namespace = o.namespace AND n.flag_key = o.flag_key AND n.config = o.config
    WHERE o.namespace = flag_version_comments.namespace AND o.flag_key = flag_version_comments.flag_key
      AND o.env = flag_version_comments.env AND o.version = flag_version_comments.version), version);
DROP TABLE flag_config_versions;
