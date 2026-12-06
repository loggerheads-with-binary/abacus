-- 0014: optional per-flag icon (a Tabler icon name, e.g. 'rocket'). NULL = the UI default for the flag's kind.
ALTER TABLE flags ADD COLUMN icon TEXT;
