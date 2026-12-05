-- 0007: who called, from where, and what came of it.
--   outcome     ok = served a variant; unknown_flag = an authorized caller asked for a flag that does not exist;
--               kind_mismatch = the caller asked for the wrong kind of flag (boolean vs A/B). Non-ok rows carry
--               variant '', value 'null', reason = outcome, version 0.
--   key_name    API key name (NULL for dashboard users)
--   client_name the caller's X-Client-Name header: tells apart services that share one key
--   ip          the caller's address (see ABACUS_TRUSTED_PROXY_HOPS)
--   tags        JSON array, e.g. ["test"] for calls made from the dashboard's Try it

ALTER TABLE access_log ADD COLUMN outcome     TEXT NOT NULL DEFAULT 'ok';
ALTER TABLE access_log ADD COLUMN key_name    TEXT;
ALTER TABLE access_log ADD COLUMN client_name TEXT;
ALTER TABLE access_log ADD COLUMN ip          TEXT;
ALTER TABLE access_log ADD COLUMN tags        TEXT NOT NULL DEFAULT '[]';

UPDATE access_log SET key_name = substr(actor, 5) WHERE actor LIKE 'key:%';

CREATE INDEX IF NOT EXISTS access_log_outcome ON access_log(outcome, namespace, flag, id);
