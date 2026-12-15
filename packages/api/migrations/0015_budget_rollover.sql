-- Rollover ("sparade pengar följer med"): what is left of (or overspent on)
-- a spending budget carries into the next period. `rollover_since` is the
-- start of the period in which rollover was switched on; carried money is
-- counted from there. NULL whenever rollover is off.
ALTER TABLE budgets ADD COLUMN rollover BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE budgets ADD COLUMN rollover_since DATE;
