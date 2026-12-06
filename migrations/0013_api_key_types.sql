-- 0013: API key types.
--   kind                 user | service | client | generator | access. Existing keys become 'service'.
--                        user      acts as its creator: permissions are read from the user on every call.
--                        client    browser/app key: evaluates one flag at a time, only flags carrying one of `tags`.
--                        generator only mints short-lived 'access' keys (POST /v1/access-tokens).
--                        access    minted by a generator (parent_id), copies its scope, dies with it.
--   expires_at           same format as created_at; NULL = never expires.
--   default_namespace / default_environment  used by /v1/evaluate when the request names none.
--   tags                 JSON array; client keys only.
--   allowed_ips          JSON array of addresses / CIDRs; empty = any address.
ALTER TABLE api_keys ADD COLUMN kind                TEXT NOT NULL DEFAULT 'service';
ALTER TABLE api_keys ADD COLUMN expires_at          TEXT;
ALTER TABLE api_keys ADD COLUMN default_namespace   TEXT;
ALTER TABLE api_keys ADD COLUMN default_environment TEXT;
ALTER TABLE api_keys ADD COLUMN tags                TEXT NOT NULL DEFAULT '[]';
ALTER TABLE api_keys ADD COLUMN allowed_ips         TEXT NOT NULL DEFAULT '[]';
ALTER TABLE api_keys ADD COLUMN parent_id           TEXT;
CREATE INDEX IF NOT EXISTS api_keys_parent ON api_keys(parent_id);
