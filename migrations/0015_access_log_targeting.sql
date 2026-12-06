-- 0015: the targeting attributes an evaluation was called with, normalized as rules match them.
--   country  ISO 3166-1 alpha-2, e.g. US (implied by region when only region was sent)
--   region   ISO 3166-2, e.g. US-CA
--   plan     plan name as sent
-- Older rows and calls that sent none are NULL.
ALTER TABLE access_log ADD COLUMN country TEXT;
ALTER TABLE access_log ADD COLUMN region  TEXT;
ALTER TABLE access_log ADD COLUMN plan    TEXT;
