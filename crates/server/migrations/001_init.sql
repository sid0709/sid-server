-- Sid account service, schema version 1.
-- Portable SQL: no SQLite-only functions, integers for times (Unix seconds unless a column says milliseconds),
-- blobs for every byte string. Moving to PostgreSQL later means the same tables with BYTEA and BIGINT.

CREATE TABLE accounts (
    id                  TEXT    PRIMARY KEY,
    email               TEXT    NOT NULL UNIQUE,
    created_at          INTEGER NOT NULL,
    verified_at         INTEGER,
    kdf_m               INTEGER NOT NULL,
    kdf_t               INTEGER NOT NULL,
    kdf_p               INTEGER NOT NULL,
    auth_salt           BLOB    NOT NULL,
    auth_hash           BLOB    NOT NULL,
    auth_m              INTEGER NOT NULL,
    auth_t              INTEGER NOT NULL,
    auth_p              INTEGER NOT NULL,
    wrapped_ak          BLOB    NOT NULL,
    recovery_salt       BLOB    NOT NULL,
    recovery_hash       BLOB    NOT NULL,
    recovery_m          INTEGER NOT NULL,
    recovery_t          INTEGER NOT NULL,
    recovery_p          INTEGER NOT NULL,
    recovery_wrapped_ak BLOB    NOT NULL,
    used_bytes          INTEGER NOT NULL DEFAULT 0,
    quota_bytes         INTEGER
);

CREATE TABLE devices (
    id            TEXT    PRIMARY KEY,
    account_id    TEXT    NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    name          TEXT    NOT NULL,
    platform      TEXT    NOT NULL,
    public_key    BLOB    NOT NULL,
    key_proof     BLOB,
    created_at    INTEGER NOT NULL,
    last_seen_at  INTEGER NOT NULL,
    push_provider TEXT,
    push_token    TEXT,
    UNIQUE (account_id, public_key)
);
CREATE INDEX devices_by_account ON devices (account_id);

CREATE TABLE refresh_tokens (
    token_hash BLOB    PRIMARY KEY,
    family     TEXT    NOT NULL,
    device_id  TEXT    NOT NULL REFERENCES devices (id) ON DELETE CASCADE,
    account_id TEXT    NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL,
    used_at    INTEGER
);
CREATE INDEX refresh_by_family ON refresh_tokens (family);
CREATE INDEX refresh_by_device ON refresh_tokens (device_id);
CREATE INDEX refresh_by_expiry ON refresh_tokens (expires_at);

CREATE TABLE heads (
    account_id TEXT    NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    collection TEXT    NOT NULL,
    seq        INTEGER NOT NULL DEFAULT 0,
    epoch      INTEGER NOT NULL DEFAULT 0,
    horizon    INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (account_id, collection)
);

CREATE TABLE records (
    account_id  TEXT    NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    collection  TEXT    NOT NULL,
    id          TEXT    NOT NULL,
    seq         INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL,
    device      TEXT    NOT NULL,
    deleted     INTEGER NOT NULL,
    schema      INTEGER NOT NULL,
    payload     BLOB    NOT NULL,
    size        INTEGER NOT NULL,
    server_time INTEGER NOT NULL,
    PRIMARY KEY (account_id, collection, id)
);
CREATE UNIQUE INDEX records_by_seq ON records (account_id, collection, seq);
CREATE INDEX records_by_tombstone ON records (deleted, server_time);

CREATE TABLE inbox (
    seq         INTEGER PRIMARY KEY AUTOINCREMENT,
    id          TEXT    NOT NULL UNIQUE,
    account_id  TEXT    NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    device_id   TEXT    NOT NULL REFERENCES devices (id) ON DELETE CASCADE,
    from_device TEXT    NOT NULL,
    payload     BLOB    NOT NULL,
    created_at  INTEGER NOT NULL,
    expires_at  INTEGER NOT NULL
);
CREATE INDEX inbox_by_device ON inbox (device_id, seq);
CREATE INDEX inbox_by_expiry ON inbox (expires_at);

-- One-time tokens sent by mail or handed out in the recovery flow; only their SHA-256 is stored.
CREATE TABLE action_tokens (
    token_hash BLOB    PRIMARY KEY,
    account_id TEXT    NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    purpose    TEXT    NOT NULL,
    expires_at INTEGER NOT NULL
);
CREATE INDEX action_tokens_by_expiry ON action_tokens (expires_at);
