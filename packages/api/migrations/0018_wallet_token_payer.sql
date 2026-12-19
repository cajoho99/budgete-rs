-- An automation can record purchases for another member of its owner's household.
ALTER TABLE api_tokens ADD COLUMN paid_by UUID REFERENCES users(id) ON DELETE CASCADE;
