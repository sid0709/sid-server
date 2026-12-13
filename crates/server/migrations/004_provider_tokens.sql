-- Tokens a provider gave for an identity, kept only to revoke them when the identity or its account goes: Sign in with
-- Apple's refresh token (Apple asks that deleting an account made with it revokes its tokens). The token is not used
-- for anything else. docs/federated-sign-in.md 4.9.
CREATE TABLE provider_tokens (
    identity_id TEXT PRIMARY KEY REFERENCES identities(id) ON DELETE CASCADE,
    account_id  TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    provider    TEXT NOT NULL,
    client_id   TEXT NOT NULL,
    token       TEXT NOT NULL,
    created_at  INTEGER NOT NULL
);
CREATE INDEX provider_tokens_account ON provider_tokens(account_id);
