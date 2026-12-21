-- Completed weekly checkups, so the household can see when they last did one.
CREATE TABLE weekly_checkups (
    id           UUID        PRIMARY KEY DEFAULT uuid_generate_v4(),
    household_id UUID        NOT NULL REFERENCES households(id) ON DELETE CASCADE,
    completed_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    note         TEXT
);

CREATE INDEX idx_weekly_checkups_household_completed
    ON weekly_checkups(household_id, completed_at DESC);
