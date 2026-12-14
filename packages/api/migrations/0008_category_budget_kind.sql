-- Which budget section a top-level category belongs to, mirroring a classic
-- household budget sheet. NULL means "not chosen yet" (the app infers one).
ALTER TABLE categories ADD COLUMN budget_kind TEXT
    CHECK (budget_kind IN ('income', 'fixed', 'variable', 'savings'));
