-- Splitting one purchase into parts with different categories ("Dela upp köp").
-- A part is an ordinary transaction row pointing at the purchase it came from,
-- so every total and analysis keeps working unchanged. The original row keeps
-- whatever was not split off; `split_total` remembers the original amount so a
-- split live (Apple Pay) purchase can still be matched to the bank's full row.
ALTER TABLE transactions ADD COLUMN split_of UUID REFERENCES transactions(id) ON DELETE CASCADE;
ALTER TABLE transactions ADD COLUMN split_total NUMERIC(12,2);
CREATE INDEX idx_transactions_split_of ON transactions(split_of) WHERE split_of IS NOT NULL;

-- "Utlägg" (money laid out for others): a section outside the budget whose
-- balance is what friends still owe.
ALTER TABLE categories DROP CONSTRAINT IF EXISTS categories_budget_kind_check;
ALTER TABLE categories ADD CONSTRAINT categories_budget_kind_check
    CHECK (budget_kind IN ('income', 'fixed', 'variable', 'savings', 'outlay'));
