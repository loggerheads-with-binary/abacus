-- 0002: users get a display name and an email. Usernames stay unique (0001); emails are unique when set.
-- Emails are stored lowercased by the app, so the plain unique index is case-insensitive in practice.

ALTER TABLE users ADD COLUMN name TEXT;    -- free text, optional
ALTER TABLE users ADD COLUMN email TEXT;   -- optional; NULLs don't collide in a UNIQUE index

CREATE UNIQUE INDEX IF NOT EXISTS users_email_uq ON users(email);
