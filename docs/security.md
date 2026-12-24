# Security of Sid accounts, sync and send-tab

This is the threat model of `sid-server` and the client library `account`: what the design protects, against whom, and where it stops. The wire format and every cryptographic parameter are in `protocol.md`; how to run the service safely is in `deploy.md`.

## 1. What is protected

| Asset | Where it lives | Protected by |
|---|---|---|
| The content of bookmarks, history, saved passwords, autofill addresses, open tabs, settings, extensions, reading list | Encrypted on the device, stored by the server as ciphertext | The account key (AK), which the server never has |
| The account key | On each signed-in device (the platform's secure store); on the server only wrapped | The password (via Argon2id) and the recovery key; for an account made with Google, the recovery key alone, and a device gets it from another device of the person's (section 11) |
| The password | Nowhere. It never leaves the device | n/a |
| Pages sent between devices (send-tab) | Sealed to the target device's key; the server relays ciphertext for up to seven days | X25519 sealed box, plus a tag only a holder of AK can make |
| Sessions | Access token (15 minutes), refresh token (rotating) | Ed25519 signature, hashing, rotation, reuse detection |

Two goals set the design: the server learns nothing about the content of anything synced, and a stolen database reveals no content. A lost password must not mean lost data (the recovery key), and a new device must need nothing but the email and the password.

## 2. What the server sees

| The server knows | It cannot learn |
|---|---|
| The email address of each account | The password, `master`, `wrap_key`, the account key, the recovery key |
| Device names (as the person typed them) and platforms, each device's public key, when it was last seen | Anything inside a record: not a URL, a title, a user name, a password, a setting's value |
| Which collections exist, how many records each holds, their sizes (padded to a multiple of 64 bytes, so a short and a slightly longer record look alike; site icons to 4 KB, so that a size does not tell which site's icon it is), when each record was written and by which device, and that a record was deleted | Which record is which (ids are random, or a keyed hash of the natural key: equal ids over time mean "the same item changed", not what the item is) |
| When a device syncs, sends a tab or signs in; the network address of each request while it is handled | Where a sent tab leads or what it is called |
| Account storage use, the 90-day tombstone horizon, pending send-tab messages (as ciphertext) | Whether a deletion is of a bookmark or of a password: it sees the collection, though |

The server **does** hold the email addresses. A stolen database reveals who has an account and when they were active. If that matters more than the convenience of verification mail, the deployment can run with verification off and treat the address as a username, but the column remains.

## 3. What a stolen database reveals

An attacker with a copy of the database (a backup, a disk) and nothing else gets: emails, device names, public keys, ciphertext of every record, sizes and times, and for each account:

- `Argon2id(auth_key)`: a verifier (19 MiB, 2 passes, random salt). Reaching a password from it means guessing passwords and, for each guess, running the client's own derivation first (64 MiB, 3 passes, salt from the email), then HKDF, then the verifier's Argon2id. The verifier does not make guessing cheaper than the client derivation alone.
- `wrapped_ak`: AK encrypted under `wrap_key`. Guessing a password also lets the attacker try this directly, at the cost of the client derivation. **The strength of a password is the strength of the account** against an attacker holding the database. The service enforces only a minimum length (8 characters) through the client library; the person's choice does the rest.
- `recovery_wrapped_ak` and `Argon2id(recovery_auth)`: protected by a 256-bit random key. Not guessable.
- Refresh tokens and mail tokens as SHA-256 of random 256-bit values: not usable.
- For an account with end-to-end encryption off, its **key copy**: AK sealed under a key made from the token seed (`protocol.md` 14.9). The database alone does not open it.

Without a password, a recovery key or a key copy's seed, the ciphertext stays closed. With the token seed as well (`SID_TOKEN_SEED`), the attacker can sign access tokens for any account and device, and open the key copies of the accounts that keep one, and so their content: the seed belongs in the environment of the running service, not in backups (`deploy.md`). Tokens only open the API; they do not decrypt anything.

## 4. Passwords, change and recovery

- **Sign-in.** The client derives `master` (Argon2id over the NFKC-normalized password, salted by the email), then `auth_key` and `wrap_key`. Only `auth_key` is sent, over TLS. The server cannot compute `wrap_key` from it: both are independent HKDF outputs of `master`.
- **A malicious or phished server address.** `auth_key` is password-equivalent for that server only, and attackable by guessing like the verifier above. The client requires `https` (or a server on the same machine) and refuses Argon2 parameters outside 19 MiB to 1 GiB, 2 to 12 passes: a server cannot ask for a cheaper derivation than the protocol's floor.
- **Password change** re-wraps AK under a new `wrap_key` and replaces the verifier; data is not re-encrypted. All other devices are signed out. **This does not cut off someone who already had the old password and copied the account key**: AK itself is unchanged. Rotating AK would mean re-encrypting everything and is not offered; the remedy is a new account.
- **Recovery** needs the recovery key (256 random bits, shown once, with a checksum so a typo is caught before anything is sent). The server hands over `recovery_wrapped_ak` only for a matching `recovery_auth`, to a short single-use session. The client unwraps AK, takes a new password, wraps AK under it, and every older device and session is removed. The recovery key keeps working afterwards and can be replaced (`rotate_recovery_key`). **Lose the password and the recovery key together and the data cannot be read by anyone, the operator included.** That is the cost of the first goal.
- **Lock-outs.** From the fifth wrong password in a row an email is locked for 2, 4, 8 ... seconds up to 15 minutes, whether or not the account exists (so a lock does not reveal existence), and a locked email is not checked at all. Each address also has its own budget. A person who can guess an email can therefore keep it locked; the cap keeps that to a nuisance. Counters live in memory and reset when the service restarts.
- **Enumeration.** Sign-in, recovery and the key-derivation lookup answer the same for an unknown email and a wrong password, and take the same time (a dummy verification runs). **Sign-up answers `email_taken`** for an existing address; that tells whoever asks that the address is registered. It is rate limited (5 an hour per address) but cannot be hidden without a mail round-trip for every sign-up.

## 5. Sessions

Access tokens are Ed25519-signed (`crates/token`), last 15 minutes, carry scopes, and are checked against the device table on every request, so removing a device ends its sessions at once on this service. Services that only check the signature (aliases, relay) accept a removed device's token for up to 15 minutes. Refresh tokens are 32 random bytes, stored as SHA-256, rotate on every use, are bound to a device and live 90 days from their last use.

A refresh token that comes back after it was rotated means two parties hold the session. The family is revoked and the device removed, so the stolen copy's access token stops working immediately; the legitimate device has to sign in again. A short leeway (10 seconds by default) lets a client that lost the answer to its own refresh try again.

## 6. A hostile or compromised server

The server is not trusted with content. What it can still do, and what the client does about it:

| A server could | What happens |
|---|---|
| Read records | It cannot: it has only ciphertext (section 2). |
| Change a record's ciphertext | The AEAD tag fails; the client skips the record, counts it (`undecryptable`) and keeps what it has. |
| Move a record to another collection, account or id, or relabel its schema | The ciphertext is bound to all of those (AAD) and does not open. |
| Give an old version of a record a newer time so that it wins | `updated_at` is bound into the ciphertext too: the old version does not open under the new time. |
| Turn a record into a deletion, or make up a deletion | Deletions are sealed with the account key and bound to the time; a forged one does not open. A hostile server cannot make a client delete data it holds. (It can drop its own copy, which is withholding.) |
| Substitute a device's public key to read sent tabs | A device's key carries a proof made with AK; senders refuse a device without a valid proof. The server cannot make one. |
| Sign its own device in to a Google account's Sid account | The device is pending: it gets no account key and no sync scope. A key comes only from an enrolled device after the person compares codes, or from the recovery key (section 11). |
| Swap a joining device's key, or the key the grant comes from | The match code covers both devices' keys and two nonces exchanged in commit-then-reveal order, so the server must choose its keys before it can know either code: the codes differ but for a one-in-a-million chance a try, and an account may try ten times a day. |
| Forge a grant | A grant is sealed from the approver's one-time key, which the code covers; the server has neither side's secret and cannot make one the asking device opens. |
| Inject a send-tab message "from your other device" | The message carries a tag only a holder of AK can make, over the sender, recipient, id, address, title and time. A wrong tag is dropped and the message removed. |
| Replay an old send-tab message | Dropped when older than eight days; shown once per run when repeated. A replay inside the window after a restart can show a page the person did send once, nothing more. |
| **Withhold** records, a deletion or a message | **Not detectable.** A device sees only what it is given. A missing record looks like a record that does not exist. |
| **Serve an older consistent state** (restore a backup, hide recent writes) | A device that already read further notices that the sequence number went back and stops (`rollback`). **A device that has never read further, such as one that has just signed in, cannot know.** There is no signed, device-held chain of heads in this version. |
| Tell different devices different stories (fork) | Not detectable between devices. Each device sees a consistent history of its own. |
| Learn when people sync, how much, and from which network address | Yes (section 2). |
| Refuse service, or lock accounts by guessing their email | Yes, within the limits of section 4. |
| Hand out a bad client or a bad update | Out of scope here: the app's own signing and update checks apply. A malicious server operator who controls the download can do anything. |

Send-tab through the push providers (when configured) tells Apple or Google that a tab was sent to a device at a time. The push carries no content: its words are the app's own (`deploy.md` section 7).

## 7. The devices

Everything above assumes the devices are not compromised. A device that holds AK can read and write the whole account. Removing a device ends its sessions but does not take AK from it (see password change). The account key and the device's private key are stored by the host app in the platform's secure store; the library keeps them in memory in zeroizing buffers and never prints them (`Debug` of every key type shows `[redacted]`).

## 8. Hardening of the service

- Rust, `unsafe` forbidden in the workspace, parameterized SQL only (no string-built queries), strict base64url and field checks, request size limits (64 KiB, record batches 1 MiB), a limit on concurrent password hashes, per-route rate limits.
- Constant-time comparison for every secret check (`subtle`); fixed dummy verification for unknown accounts.
- Logs carry the route pattern, status and duration, never a path with ids, a query, a body, an email or an address. Rate limits are counted in memory and forgotten.
- Every answer says `Cache-Control: no-store`, `X-Content-Type-Options: nosniff` and `Referrer-Policy: no-referrer`; the one HTML page (the mailed verification link) sends a restrictive CSP and `X-Frame-Options: DENY`, and confirms with a button so a mail scanner that opens links does not confirm for the person.
- TLS and HSTS come from the reverse proxy (`deploy/core/Caddyfile`). The service itself speaks plain HTTP and should be reachable from the proxy only.
- Dependencies are the RustCrypto crates for every primitive (`argon2`, `chacha20poly1305`, `hkdf`, `hmac`, `sha2`, `x25519-dalek`, `subtle`, `zeroize`) and `ed25519-dalek` for tokens. The server checks providers' ID tokens (RS256, keys of 2048 to 8192 bits only) with `ring`, which already does its TLS and the APNs signature. There is no home-made primitive.

## 9. Not done, on purpose or for later

- Rotating the account key (re-encrypting everything) and so cutting a stolen device off the data for good.
- Signed heads or a transparency log, which would let a new device detect a rollback or a fork.
- Second factors (TOTP, passkeys) for sign-in. The password plus a device-held session is the whole of it.
- Hiding sign-up's `email_taken`.
- Moving the lock-out counters and rate limits to the database (they reset on restart; one service instance is assumed).
- A push sender for FCM (APNs sends; for FCM the trait, configuration and call site exist; `deploy.md` says what an implementation needs).
- A cross-device check that a collection was not truncated: `GET /v1/sync` gives heads, and nothing signs them.
- For provider accounts: a confirmation on an enrolled device, or 72 hours' wait without one, before the website deletes an account (`federated-sign-in.md` 4.6); a password added to a provider account later (4.8). Today a fresh sign-in at one of the account's identities deletes it.

## 10. Where each property is tested

| Property | Test |
|---|---|
| Argon2id, XChaCha20-Poly1305, X25519, HKDF, HMAC known answers | `account` unit tests (`crypto::*`) with RFC 9106 reference, draft-irtf-cfrg-xchacha, RFC 7748, RFC 5869, RFC 4231 vectors; labels cross-checked against an independent Python derivation |
| Key derivation is deterministic and the email and password both matter | `crypto::keys::tests`, `crypto::kdf::tests` (including composed and decomposed Hangul) |
| Records cannot be moved, relabeled, re-timed, deleted or revived by the server | `record::tests`, interop `a_server_that_alters_or_moves_records_is_noticed`, `a_server_cannot_delete_a_record_or_make_an_old_version_look_new` |
| Last-writer-wins, stale writes, replays, delete against edit | `store::records::tests`, `api.rs` sync tests, interop `edits_deletions_and_replays_converge_on_every_device`, `random_edits_on_three_devices_converge_to_what_last_writer_wins_says` |
| Rollback is noticed | interop `a_server_that_goes_back_in_time_is_noticed` |
| Uniform answers, lock-out | `api.rs` `wrong_passwords_and_unknown_accounts_look_the_same_and_lock`, `limits::tests` |
| Refresh rotation, reuse detection, leeway | `api.rs` `refreshing_rotates_and_a_reused_token_removes_the_device`, `a_retry_within_the_leeway_is_not_a_theft` |
| Removing a device is immediate | `api.rs` `removing_a_device_ends_its_sessions_at_once`, interop `a_removed_device_is_signed_out_at_once_and_its_tabs_disappear` |
| Password change and recovery | interop `changing_the_password_keeps_the_data_...`, `the_recovery_key_brings_back_an_account_...` |
| Send-tab seal, forged message, replay window | `crypto::sealed::tests`, interop `send_tab_reaches_one_device_and_a_forged_message_is_dropped`, `a_message_the_server_keeps_beyond_its_time_is_taken_for_a_replay` |
| The server's database holds no readable content | interop `two_devices_share_...` (the export contains none of the words) |
| Quota, clock skew, pagination, offline queue | interop `a_full_account_a_wrong_clock_...`, `many_records_travel_in_pages_and_batches`, `edits_made_offline_wait_in_the_queue_...` |
| ID tokens: signature, issuer, audience, age, nonce; one use of a nonce and a ticket | `oidc::jwt::tests`, `oidc::tests`, `oidc::memory::tests`, interop `a_device_without_the_key_may_not_sync_or_widen_its_session` |
| A pending device gets neither the key nor the sync scopes | interop `a_device_without_the_key_may_not_sync_or_widen_its_session` |
| Match code, commitment, grants only from the named approver | `crypto::join::tests`, interop `a_server_that_swaps_the_joining_key_shows_two_different_codes`, `a_grant_the_server_made_itself_does_not_open`, `a_google_account_reaches_a_second_device_through_a_join` |
| Recovery key, keyless accounts, starting over, linking, deletion with a fresh sign-in | interop `the_recovery_key_unlocks_...`, `an_account_made_on_the_website_...`, `starting_over_erases_...`, `a_password_account_links_google_...`, `deleting_needs_a_fresh_sign_in_...` |
| Schema 1 data survives the move to schema 2 | `db::tests::schema_1_data_survives_the_move_to_schema_2` |

## 11. Signing in with an identity provider

`federated-sign-in.md` has the design; `protocol.md` section 14 the wire. What it changes in this model:

- **End-to-end encryption off** (a key copy, `federated-sign-in.md` 4.12) is the one exception to what follows: a device that signs in takes the copy and reads everything, so whoever holds the person's provider account, and this server's operator, can read the content. The person chooses it, is told so, and can turn end-to-end encryption on, which drops the copy (the key itself stays the same).
- **Who can sign in is Google's to say; who holds the key is not.** An ID token, checked against Google's published keys and bound to a one-time nonce of this server, lets a device into the account as *pending*: it may manage the account (list and remove devices, link providers) and ask for the key. It gets the key only from an enrolled device whose person compared the match codes and approved, or by typing the recovery key. So whoever holds the person's Google account, Google itself, or this server's operator can sign a device in, and none of them gets the content.
- **What such a person can do without the key**: see the device list, remove devices, and ask to delete the account with a fresh Google sign-in. The deletion does not happen at once (`protocol.md` 14.5): an enrolled app device seen in the last 30 days must confirm it, its person having seen a prompt and passed Touch ID; with no such device, the account goes after 72 hours, during which any device, the website included, can keep it. A stolen Google account can therefore delete only an account whose apps have been unused for a month, and only if nobody looks at the account for three days. A password, or an app device with the key, still deletes at once.
- **The match code** is six digits made from both devices' keys, a commitment the asking device makes first, the approver's nonce and one-time key, and the asking device's nonce, revealed last. A server that sits between the devices has to choose any key it substitutes before it can know the code either device will show; a try succeeds by chance one time in a million, and each try is a new request the person sees.
- **The website** never holds the key. A sign-up there makes a keyless account; the first app device makes the keys. The website's code, which the server serves, therefore cannot leak a key or a password for such an account. Its Google button is Google's script, loaded on the account page only (the site's CSP allows `accounts.google.com/gsi/` and nothing else from outside); that page sends its origin as the referrer, which Google's check needs, and the rest of the site sends none.
- **The server stores** each identity as a hash of the provider's issuer and the person's subject there, and the address the provider verified. Losing the database tells who signed in with Google under which address, not the subject itself.
- **Accounts are never joined by address.** A provider's address is not proof of the mailbox at every provider; linking happens only from inside an account, with a fresh sign-in at the provider being linked.
- **Losing every device and the recovery key** of a provider account loses the data: nobody, the operator included, can recover it. The account can start over with new keys after a fresh sign-in, which erases what was synced.
- **Sign in with Apple** is a provider like Google (`federated-sign-in.md` 4.9), with one thing more on the server: Apple's refresh token of each Apple identity, kept only so that it can be revoked when the identity or its account goes (Apple asks it of an app that offers Sign in with Apple). The token lets its holder ask Apple for new ID tokens for Sid's app and nothing else; it gives no way into the Sid account (a new device still needs another device's yes or the recovery key) and none to the content. A stolen database holds them; revoking them all is Apple's REST call with Sid's key. Sid's Sign in with Apple key (a `.p8` on the server, mode 600) signs the client secrets of those calls; whoever holds it can trade codes and revoke tokens for Sid's app, not sign anyone in.
- **Sign in with Microsoft** is a provider like Google (`federated-sign-in.md` 4.11), open to personal accounts and to work or school accounts of any organization. Every organization's tenant can issue tokens for Sid's registration, so the issuer is checked against the tenant the token names, and the identity is the object id within that tenant: one organization cannot sign in as a person of another or as a personal account. An organization can write any address into its accounts, so a work or school address is kept only when the token says the organization owns its domain (`xms_edov`); otherwise the account has none. The Mac's access token for Microsoft Graph (`User.Read`) is used once, for the person's photo, and dropped; the server never sees it.
