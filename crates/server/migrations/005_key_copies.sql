-- Sid account service, schema version 5: the copy of the account key kept for an account without end-to-end
-- encryption (docs/federated-sign-in.md 4.12), sealed under a key that is not in the database. One per account.

CREATE TABLE key_copies (
    account_id TEXT    PRIMARY KEY REFERENCES accounts (id) ON DELETE CASCADE,
    sealed     BLOB    NOT NULL,
    stored_at  INTEGER NOT NULL
);
