-- Each refresh token records the session of the access token minted beside
-- it, so a person's UI session revoking a token can be held to its own
-- family. Nullable with no default, so this is a catalog-only change. Same
-- DDL as schema/oauth_refresh_tokens.sql.
ALTER TABLE oauth_refresh_tokens
    ADD COLUMN IF NOT EXISTS session_id TEXT;
