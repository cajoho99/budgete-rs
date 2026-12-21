-- Household-specific choice of which categories to show in the overview's
-- "left to spend" strip.
CREATE TABLE overview_settings (
    household_id UUID PRIMARY KEY REFERENCES households(id) ON DELETE CASCADE,
    category_ids UUID[] NOT NULL DEFAULT '{}'
);
