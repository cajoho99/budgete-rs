-- "Who is it for?" replaces the shared/personal switch: NULL = shared by the
-- household, otherwise the member it was for (e.g. one person's hobby). Who
-- *paid* (paid_by) is a separate question and stays as it is.
ALTER TABLE transactions ADD COLUMN for_user UUID REFERENCES users(id) ON DELETE SET NULL;

-- Purchases marked personal so far were, as far as we know, for whoever paid.
UPDATE transactions SET for_user = paid_by WHERE shared = false AND paid_by IS NOT NULL;

ALTER TABLE transactions DROP COLUMN shared;
