-- 0009: promotion pipeline rules per environment, and separate read vs edit scope in RBAC.
-- direct_writes = 0: configs in this environment change only through promotion (admins included).
-- promotes_to:   environments this one may be promoted INTO. '["*"]' = any (the old behaviour).
-- copy_from:     environments whose configs may be copied INTO this one (e.g. uat -> dev), on top of promotes_to.
ALTER TABLE environments ADD COLUMN direct_writes INTEGER NOT NULL DEFAULT 1;
ALTER TABLE environments ADD COLUMN promotes_to   TEXT    NOT NULL DEFAULT '["*"]';
ALTER TABLE environments ADD COLUMN copy_from     TEXT    NOT NULL DEFAULT '[]';
-- namespaces / environments stay the READ scope. edit_* narrow where `write` applies; '["*"]' = same as read scope.
ALTER TABLE users    ADD COLUMN edit_namespaces   TEXT NOT NULL DEFAULT '["*"]';
ALTER TABLE users    ADD COLUMN edit_environments TEXT NOT NULL DEFAULT '["*"]';
ALTER TABLE api_keys ADD COLUMN edit_namespaces   TEXT NOT NULL DEFAULT '["*"]';
ALTER TABLE api_keys ADD COLUMN edit_environments TEXT NOT NULL DEFAULT '["*"]';
