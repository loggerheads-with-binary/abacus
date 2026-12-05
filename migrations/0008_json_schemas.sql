-- 0008: named JSON Schemas that A/B (multivariate) flags can be bound to. Every variant value of a bound flag
-- must validate against the schema. Usage (for ordering the picker) is the number of flags bound to it.

CREATE TABLE IF NOT EXISTS json_schemas (
    id          TEXT PRIMARY KEY,
    name        TEXT NOT NULL UNIQUE,
    description TEXT NOT NULL DEFAULT '',
    schema      TEXT NOT NULL,     -- JSON text
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);

ALTER TABLE flags ADD COLUMN schema_id TEXT REFERENCES json_schemas(id);
