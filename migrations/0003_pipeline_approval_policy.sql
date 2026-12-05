-- 0003: environments form an ordered pipeline with optional colours and an approval policy;
-- approvals record a reason and one row per decision, so several approvers can be required.

ALTER TABLE environments ADD COLUMN position INTEGER NOT NULL DEFAULT 0;            -- pipeline order, 0 first
ALTER TABLE environments ADD COLUMN color TEXT;                                      -- '#rrggbb', NULL = automatic
ALTER TABLE environments ADD COLUMN required_approvals INTEGER NOT NULL DEFAULT 0;   -- distinct approvers needed to promote INTO it; 0 = none

-- keep the existing environments in the order they were created
UPDATE environments SET position = (
    SELECT COUNT(*) FROM environments e2
    WHERE e2.created_at < environments.created_at OR (e2.created_at = environments.created_at AND e2.name < environments.name)
);

ALTER TABLE approvals ADD COLUMN reason   TEXT NOT NULL DEFAULT '';   -- why the requester wants it
ALTER TABLE approvals ADD COLUMN required INTEGER NOT NULL DEFAULT 1; -- approvals needed, fixed when requested

CREATE TABLE IF NOT EXISTS approval_decisions (
    approval_id TEXT NOT NULL REFERENCES approvals(id),
    decided_by  TEXT NOT NULL,                                        -- actor, e.g. user:alice; one decision per actor per request
    decision    TEXT NOT NULL CHECK (decision IN ('approve', 'reject', 'cancel')),
    reason      TEXT NOT NULL,
    created_at  TEXT NOT NULL,
    PRIMARY KEY (approval_id, decided_by)
);
