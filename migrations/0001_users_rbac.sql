-- 0001: users, sessions, passkeys, approvals. Applied externally, after init.sql.

-- API keys can now be minted by users and inherit their approval constraints.
ALTER TABLE api_keys ADD COLUMN approval_envs TEXT NOT NULL DEFAULT '[]';   -- JSON array
ALTER TABLE api_keys ADD COLUMN created_by TEXT;                            -- users.id, NULL for keys inserted by hand

CREATE TABLE IF NOT EXISTS users (
    id                   TEXT PRIMARY KEY,                       -- uuid; also the WebAuthn user handle
    username             TEXT NOT NULL UNIQUE,
    password_hash        TEXT,                                   -- argon2id; NULL = passkey-only login
    role                 TEXT NOT NULL CHECK (role IN ('user', 'admin', 'super_admin')),
    -- Only used when role = 'user'. admin / super_admin always have every permission.
    namespaces           TEXT NOT NULL DEFAULT '[]',             -- JSON array of names or ["*"]
    environments         TEXT NOT NULL DEFAULT '[]',
    access               TEXT NOT NULL DEFAULT 'read' CHECK (access IN ('read', 'write')),
    approval_envs        TEXT NOT NULL DEFAULT '[]',             -- promotions INTO these envs need another user's approval
    add_users            INTEGER NOT NULL DEFAULT 0,
    delete_users         INTEGER NOT NULL DEFAULT 0,
    must_change_password INTEGER NOT NULL DEFAULT 0,
    created_by           TEXT,
    created_at           TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS passkeys (
    id           TEXT PRIMARY KEY,
    user_id      TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    cred_id      TEXT NOT NULL UNIQUE,                           -- WebAuthn credential id (base64url)
    name         TEXT NOT NULL,
    credential   TEXT NOT NULL,                                  -- JSON: webauthn-rs Passkey
    created_at   TEXT NOT NULL,
    last_used_at TEXT
);
CREATE INDEX IF NOT EXISTS passkeys_user ON passkeys(user_id);

CREATE TABLE IF NOT EXISTS sessions (
    token_hash TEXT PRIMARY KEY,                                 -- sha256 of the bearer token
    user_id    TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    created_at TEXT NOT NULL,
    expires_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS sessions_user ON sessions(user_id);

-- Short-lived, single-use WebAuthn ceremony state.
CREATE TABLE IF NOT EXISTS auth_challenges (
    id         TEXT PRIMARY KEY,
    user_id    TEXT NOT NULL,
    kind       TEXT NOT NULL CHECK (kind IN ('register', 'login')),
    state      TEXT NOT NULL,
    expires_at TEXT NOT NULL
);

-- A promotion held for review. payload = JSON [{flag, expected_version, config}] captured at request time.
CREATE TABLE IF NOT EXISTS approvals (
    id                TEXT PRIMARY KEY,
    namespace         TEXT NOT NULL,
    from_env          TEXT NOT NULL,
    to_env            TEXT NOT NULL,
    payload           TEXT NOT NULL,
    requested_by      TEXT NOT NULL,                             -- actor, e.g. user:alice / key:ci
    requested_by_user TEXT,                                      -- users.id of the human behind it (key creator for keys)
    status            TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'approved', 'rejected', 'cancelled')),
    decided_by        TEXT,
    decided_at        TEXT,
    note              TEXT,
    created_at        TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS approvals_status ON approvals(status, namespace);

-- Super admin: the initial setup user. Default login admin / admin, forced to change on first use.
INSERT OR IGNORE INTO users(id, username, password_hash, role, namespaces, environments, access, add_users, delete_users, must_change_password, created_at)
VALUES ('3c1dbec0-51f9-41be-acda-7eaa569ec11e', 'admin',
        '$argon2id$v=19$m=19456,t=2,p=1$hb8w8jx/dbNcyKGGWHE30w$2Xwd5Xctv96sTrI3Q+u489Zecm+8EZpxTflBLbWFNAs',
        'super_admin', '["*"]', '["*"]', 'write', 1, 1, 1, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'));
