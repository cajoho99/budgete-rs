-- Each budget period (month) now has its own budget per category.
-- Existing budgets are moved to the current calendar month.
ALTER TABLE budgets ADD COLUMN period_start DATE;

UPDATE budgets
SET period_start = date_trunc('month', CURRENT_DATE)::date
WHERE period_start IS NULL;

ALTER TABLE budgets ALTER COLUMN period_start SET NOT NULL;

ALTER TABLE budgets DROP CONSTRAINT IF EXISTS budgets_pkey;
ALTER TABLE budgets ADD PRIMARY KEY (household_id, category_id, period_start);

CREATE INDEX idx_budgets_household_period
    ON budgets(household_id, period_start);
