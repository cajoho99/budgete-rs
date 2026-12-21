-- Manually planned upcoming payments shown on the home page alongside
-- recurring charges predicted from transaction history.
CREATE TABLE planned_payments (
    id           UUID          PRIMARY KEY DEFAULT uuid_generate_v4(),
    household_id UUID          NOT NULL REFERENCES households(id) ON DELETE CASCADE,
    description  TEXT          NOT NULL CHECK (length(trim(description)) > 0),
    amount       NUMERIC(12,2) NOT NULL CHECK (amount > 0),
    due_date     DATE          NOT NULL,
    category_id  UUID          REFERENCES categories(id) ON DELETE SET NULL,
    created_at   TIMESTAMPTZ   NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_planned_payments_household_due
    ON planned_payments(household_id, due_date);
