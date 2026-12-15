-- Personal tokens used by the iOS Shortcuts "Wallet transaction" automation
-- to post Apple Pay purchases as they happen. Only a SHA-256 hash is stored.
CREATE TABLE api_tokens (
    id           UUID        PRIMARY KEY DEFAULT uuid_generate_v4(),
    user_id      UUID        NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    name         TEXT        NOT NULL,
    token_hash   TEXT        NOT NULL UNIQUE,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    last_used_at TIMESTAMPTZ
);
CREATE INDEX idx_api_tokens_user ON api_tokens(user_id);

-- Live (Apple Pay) purchases carry source = 'wallet' until a bank import
-- confirms them; this index makes that month-end matching cheap.
CREATE INDEX idx_transactions_wallet ON transactions(household_id, amount, date)
    WHERE source = 'wallet';
