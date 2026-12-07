-- 0018: which API key made the call.
--   key_id   api_keys.id of the key (for minted access keys: the access key, not its generator). NULL for dashboard users and older rows.
--            No foreign key: the log outlives deleted keys.
ALTER TABLE access_log ADD COLUMN key_id TEXT;
CREATE INDEX IF NOT EXISTS access_log_key ON access_log(key_id, ts);
