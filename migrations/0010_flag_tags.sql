-- 0010: free-form tags on flags. A tag has an optional colour ('#rrggbb', NULL = automatic in the UI).
CREATE TABLE IF NOT EXISTS tags (
    name  TEXT PRIMARY KEY,
    color TEXT
);
CREATE TABLE IF NOT EXISTS flag_tags (
    namespace TEXT NOT NULL,
    flag_key  TEXT NOT NULL,
    tag       TEXT NOT NULL REFERENCES tags(name),
    PRIMARY KEY (namespace, flag_key, tag),
    FOREIGN KEY (namespace, flag_key) REFERENCES flags(namespace, flag_key) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS flag_tags_tag ON flag_tags(tag);
INSERT OR IGNORE INTO tags(name, color) VALUES
    ('release',     '#228be6'),
    ('kill-switch', '#e03131'),
    ('backend',     '#7048e8'),
    ('frontend',    '#12b886');
