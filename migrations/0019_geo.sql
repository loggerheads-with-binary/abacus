-- 0019: shared geography for targeting. Global, not per namespace; only admins change them.
--   regions         a canonical region name (e.g. asia-south-1)
--   region_aliases  other spellings of the same place (Mumbai, BOM, Asia/Mumbai). A rule or an evaluation that uses
--                   any of them is treated as the canonical region. Names and aliases are unique ignoring case.
--   country_groups  custom groups of countries (JSON array of ISO 3166-1 alpha-2 codes). The built-in continents,
--                   AMERICAS, EU and EEA live in the server and cannot be stored here.
-- Rules (and segments) name groups in `country_groups`; see docs/targeting.
CREATE TABLE IF NOT EXISTS regions (
    name        TEXT PRIMARY KEY COLLATE NOCASE,
    description TEXT NOT NULL DEFAULT '',
    created_by  TEXT,
    created_at  TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS region_aliases (
    alias  TEXT PRIMARY KEY COLLATE NOCASE,
    region TEXT NOT NULL REFERENCES regions(name) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS region_aliases_region ON region_aliases(region);
CREATE TABLE IF NOT EXISTS country_groups (
    name        TEXT PRIMARY KEY,
    description TEXT NOT NULL DEFAULT '',
    countries   TEXT NOT NULL,
    created_by  TEXT,
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);
