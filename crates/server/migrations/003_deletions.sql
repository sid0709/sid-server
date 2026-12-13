-- Sid account service, schema version 3: deleting an account from a device that does not hold its key, proved by a
-- provider sign-in alone, waits (docs/federated-sign-in.md 4.6). With an enrolled device seen in the last 30 days, an
-- enrolled device must confirm (the request lapses after seven days otherwise); without one, the account goes after 72
-- hours. Any device of the account can cancel. One request per account.

CREATE TABLE deletion_requests (
    account_id   TEXT    PRIMARY KEY REFERENCES accounts (id) ON DELETE CASCADE,
    -- The device that asked; not a foreign key: the website's device may sign out meanwhile.
    requested_by TEXT    NOT NULL,
    requested_at INTEGER NOT NULL,
    -- When the account goes by itself (no device could confirm); none while it waits for a confirmation.
    due_at       INTEGER,
    -- When a request that waits for a confirmation lapses.
    expires_at   INTEGER NOT NULL
);
CREATE INDEX deletion_requests_by_due ON deletion_requests (due_at);
CREATE INDEX deletion_requests_by_expiry ON deletion_requests (expires_at);
