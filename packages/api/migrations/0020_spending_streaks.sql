-- "Days without spending on X" habit goals. A streak counts consecutive days
-- with no booked expense in the chosen category (or any spending when
-- category_id is NULL), starting from start_date.
CREATE TABLE spending_streaks (
    id           UUID        PRIMARY KEY DEFAULT uuid_generate_v4(),
    household_id UUID        NOT NULL REFERENCES households(id) ON DELETE CASCADE,
    category_id  UUID        REFERENCES categories(id) ON DELETE SET NULL,
    target_days  INTEGER     NOT NULL CHECK (target_days > 0),
    start_date   DATE        NOT NULL DEFAULT CURRENT_DATE,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_spending_streaks_household ON spending_streaks(household_id);
