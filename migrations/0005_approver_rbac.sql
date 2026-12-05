-- 0005: approvals are tagged to named people. An environment lists who may decide promotions into it
-- (`approvers`, usernames); each of them also needs the RBAC `can_approve` flag, so approve access can be
-- revoked globally in one place. Fail-closed: no list = nobody can approve.

ALTER TABLE users ADD COLUMN can_approve INTEGER NOT NULL DEFAULT 0;
ALTER TABLE environments ADD COLUMN approvers TEXT NOT NULL DEFAULT '[]';   -- JSON array of usernames

-- keep existing admins able to approve once they are named on an environment
UPDATE users SET can_approve = 1 WHERE role IN ('admin', 'super_admin');
