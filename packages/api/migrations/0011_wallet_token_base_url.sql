-- The address the household member used when creating the key (e.g. their
-- Tailscale name), so links sent back to the phone point somewhere it can
-- reach even when a proxy rewrites the Host header.
ALTER TABLE api_tokens ADD COLUMN base_url TEXT;
