-- 0006: when the user last signed in (any method); NULL = never.
ALTER TABLE users ADD COLUMN last_login_at TEXT;
