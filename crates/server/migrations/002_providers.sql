-- Sid account service, schema version 2: accounts that sign in with an identity provider (Google, later Microsoft)
-- and may have no password, devices that wait for the account key, and join requests (docs/federated-sign-in.md).
--
-- SQLite cannot drop NOT NULL from a column, so `accounts` is rebuilt the way SQLite's documentation says: the
-- runner turns foreign keys off around this script and checks them before it commits, and the other tables, whose
-- foreign keys name `accounts`, point at the new table once it has the old one's name.

CREATE TABLE accounts_v2 (
    id                  TEXT    PRIMARY KEY,
    -- The address shown and used for mail. A provider account has the provider's verified address, or none.
    email               TEXT    UNIQUE,
    created_at          INTEGER NOT NULL,
    verified_at         INTEGER,
    -- A password: all of these, or none (a provider account without one).
    kdf_m               INTEGER,
    kdf_t               INTEGER,
    kdf_p               INTEGER,
    auth_salt           BLOB,
    auth_hash           BLOB,
    auth_m              INTEGER,
    auth_t              INTEGER,
    auth_p              INTEGER,
    wrapped_ak          BLOB,
    -- A recovery key: all of these, or none (an account made on the website before its first device made keys).
    recovery_salt       BLOB,
    recovery_hash       BLOB,
    recovery_m          INTEGER,
    recovery_t          INTEGER,
    recovery_p          INTEGER,
    recovery_wrapped_ak BLOB,
    -- HMAC of the account id under a key derived from the account key: lets a device tell that a key it was handed
    -- is this account's. Accounts made with a password before schema 2 have none.
    ak_check            BLOB,
    used_bytes          INTEGER NOT NULL DEFAULT 0,
    quota_bytes         INTEGER,
    CHECK ((auth_hash IS NULL) = (wrapped_ak IS NULL)
       AND (auth_hash IS NULL) = (kdf_m IS NULL)
       AND (auth_hash IS NULL) = (auth_salt IS NULL)),
    CHECK ((recovery_hash IS NULL) = (recovery_wrapped_ak IS NULL)
       AND (recovery_hash IS NULL) = (recovery_salt IS NULL))
);

INSERT INTO accounts_v2 (id, email, created_at, verified_at, kdf_m, kdf_t, kdf_p,
                         auth_salt, auth_hash, auth_m, auth_t, auth_p, wrapped_ak,
                         recovery_salt, recovery_hash, recovery_m, recovery_t, recovery_p, recovery_wrapped_ak,
                         ak_check, used_bytes, quota_bytes)
SELECT id, email, created_at, verified_at, kdf_m, kdf_t, kdf_p,
       auth_salt, auth_hash, auth_m, auth_t, auth_p, wrapped_ak,
       recovery_salt, recovery_hash, recovery_m, recovery_t, recovery_p, recovery_wrapped_ak,
       NULL, used_bytes, quota_bytes
FROM accounts;

DROP TABLE accounts;
ALTER TABLE accounts_v2 RENAME TO accounts;

-- Whether a device holds the account key. Every device before schema 2 signed in with a password, so it does.
ALTER TABLE devices ADD COLUMN enrolled INTEGER NOT NULL DEFAULT 1;

-- One person at one provider. `identity_hash` is SHA-256 of the provider, its issuer and the person's subject there:
-- the server finds the account by it and never needs the subject itself.
CREATE TABLE identities (
    id            TEXT    PRIMARY KEY,
    account_id    TEXT    NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    provider      TEXT    NOT NULL,
    identity_hash BLOB    NOT NULL UNIQUE,
    email         TEXT,
    created_at    INTEGER NOT NULL
);
CREATE INDEX identities_by_account ON identities (account_id);

-- A device without the account key asks the devices that have it. The match code both show comes from both devices'
-- keys, a commitment and two nonces exchanged in turn (the asking device commits, one enrolled device gives its nonce
-- and a one-time key, the asking device reveals its nonce), so that the server, which passes everything along, can
-- neither pick keys that give the same code nor forge the answer. A grant is the account key sealed from the
-- approver's one-time key to the asking device's key; the server cannot open it.
CREATE TABLE join_requests (
    id              TEXT    PRIMARY KEY,
    account_id      TEXT    NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    device_id       TEXT    NOT NULL REFERENCES devices (id) ON DELETE CASCADE,
    public_key      BLOB    NOT NULL,
    commitment      BLOB    NOT NULL,
    approver        TEXT,
    approver_key    BLOB,
    approver_nonce  BLOB,
    requester_nonce BLOB,
    state           TEXT    NOT NULL,
    sealed          BLOB,
    key_proof       BLOB,
    answered_by     TEXT,
    created_at      INTEGER NOT NULL,
    expires_at      INTEGER NOT NULL,
    answered_at     INTEGER
);
CREATE INDEX join_requests_by_account ON join_requests (account_id, created_at);
CREATE INDEX join_requests_by_device ON join_requests (device_id);
