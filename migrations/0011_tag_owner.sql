-- 0011: who created a tag (users.id). Only the creator and admins may recolour it. NULL = seeded or unknown: admins only.
ALTER TABLE tags ADD COLUMN created_by TEXT;
