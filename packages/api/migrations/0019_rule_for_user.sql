ALTER TABLE category_rules
    ADD COLUMN for_user UUID REFERENCES users(id) ON DELETE SET NULL;
