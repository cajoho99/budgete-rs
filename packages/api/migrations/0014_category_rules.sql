-- Auto-categorization rules: "always sort purchases whose description
-- contains <pattern> as <category>". Matching is a case-insensitive substring
-- match; when several rules match, the longest pattern wins.
CREATE TABLE category_rules (
    id           UUID        PRIMARY KEY DEFAULT uuid_generate_v4(),
    household_id UUID        NOT NULL REFERENCES households(id) ON DELETE CASCADE,
    pattern      TEXT        NOT NULL CHECK (length(trim(pattern)) > 0),
    category_id  UUID        NOT NULL REFERENCES categories(id) ON DELETE CASCADE,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE UNIQUE INDEX category_rules_unique_pattern
    ON category_rules(household_id, lower(pattern));
