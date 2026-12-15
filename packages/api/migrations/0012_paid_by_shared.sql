-- Who in the household paid (whose card or account), and whether it was a
-- shared expense. Both are for showing and filtering only; nothing is settled
-- between members. NULL paid_by = unknown (e.g. imported before this existed).
ALTER TABLE transactions ADD COLUMN paid_by UUID REFERENCES users(id) ON DELETE SET NULL;
ALTER TABLE transactions ADD COLUMN shared BOOLEAN NOT NULL DEFAULT true;
CREATE INDEX idx_transactions_paid_by ON transactions(household_id, paid_by);
