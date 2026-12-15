-- Savings goals ("sparmål"). Progress is computed from transactions: money
-- sorted into the linked category (or its subcategories), or tagged with the
-- linked project, from `start_date` onward. A goal links to at most one.
CREATE TABLE savings_goals (
    id            UUID          PRIMARY KEY DEFAULT uuid_generate_v4(),
    household_id  UUID          NOT NULL REFERENCES households(id) ON DELETE CASCADE,
    name          TEXT          NOT NULL CHECK (length(trim(name)) > 0),
    target_amount NUMERIC(12,2) NOT NULL CHECK (target_amount > 0),
    target_date   DATE,
    category_id   UUID          REFERENCES categories(id) ON DELETE SET NULL,
    group_id      UUID          REFERENCES groups(id) ON DELETE SET NULL,
    start_date    DATE          NOT NULL DEFAULT CURRENT_DATE,
    created_at    TIMESTAMPTZ   NOT NULL DEFAULT NOW(),
    CHECK (category_id IS NULL OR group_id IS NULL)
);
CREATE INDEX idx_savings_goals_household ON savings_goals(household_id);
