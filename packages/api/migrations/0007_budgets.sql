-- Standing monthly (per budget period) spending limit per top-level category.
-- One row per household + category; a missing row means "no budget".
CREATE TABLE budgets (
    household_id UUID          NOT NULL REFERENCES households(id) ON DELETE CASCADE,
    category_id  UUID          NOT NULL REFERENCES categories(id) ON DELETE CASCADE,
    amount       NUMERIC(12,2) NOT NULL CHECK (amount > 0),
    PRIMARY KEY (household_id, category_id)
);
