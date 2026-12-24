# Sid account and sync protocol, version 1

This is the contract between `sid-server` (this repository, `crates/server`) and the client library `account` (the Sid repository, `crates/account`). Both were written together; when one changes, this file changes first. `docs/security.md` explains what the design protects and what it cannot.

Contents: 1 Goals and vocabulary, 2 Conventions, 3 Keys and formats, 4 Account flows, 5 Sessions, 6 Devices, 7 Sync, 8 Send-tab, 9 Events, 10 Limits, 11 Errors, 12 What the server stores, 13 Versioning, 14 Identity providers and join requests.

## 1. Goals and vocabulary

- The server learns nothing about the content of anything synced (bookmarks, history, passwords, autofill addresses, tabs, settings, extensions). It sees sizes, times, the collection a record belongs to, and which device wrote it.
- A stolen database reveals no content. It does reveal email addresses, device names and the times and sizes of records (section 12).
- A lost password is recovered with a recovery key. A new device signs in with the email and the password only.
- Only audited RustCrypto crates do cryptography. Every parameter is written down here.

| Word | Meaning |
|---|---|
| password | What the person types. Never leaves the device. |
| master | `Argon2id(password)`. Never leaves the device. |
| `auth_key` | Derived from master, sent to the server over TLS, stored there only as `Argon2id(auth_key)`. |
| `wrap_key` | Derived from master. Never leaves the device. Wraps the account key. |
| AK | The account key: 32 random bytes made at registration. Encrypts everything. Leaves a device only wrapped. |
| RK | The recovery key: 32 random bytes shown once. |
| collection | A named list of records: `bookmarks`, `history`, ... |
| record | One item of a collection, encrypted on the client. |
| device | One installation of Sid, with an X25519 key pair. |

## 2. Conventions

- Base path `/v1`. Health check `GET /healthz` (no version). A breaking change makes `/v2`; additions to `/v1` are new fields and endpoints only, and every reader ignores fields it does not know.
- Bodies are JSON, UTF-8, `Content-Type: application/json`. Responses are JSON unless stated.
- **Binary values are base64url without padding** (RFC 4648 section 5, `A-Za-z0-9-_`), everywhere: keys, ciphertext, ids, tokens. The server rejects padding and the standard alphabet. Written `b64u(n)` for n bytes.
- Identifiers (`account_id`, `device_id`, record `id`, inbox message `id`) are 16 bytes as `b64u(16)`, 22 characters.
- Server times (`created_at`, `expires_at`, `last_seen_at`, `access_expires_at`, `time`) are Unix **seconds**. A record's `updated_at` is made by the client in Unix **milliseconds**.
- Authentication: `Authorization: Bearer <access token>`. The access token is a `crates/token` token: `v1.<payload>.<signature>`, Ed25519, 15 minutes, scopes `account`, `sync`, `inbox`, `alias`, `relay` and `join` (section 14). Claims: `sub` = account id, `dev` = device id. The account server also checks on every request that the device still exists, so removing a device takes effect at once on this server; a service that only checks the signature (aliases, relay) notices within 15 minutes.
- Errors: a non-2xx answer carries `{"error": {"code": "...", "message": "..."}}`, plus `"retry_after"` (seconds) on 429. Codes are listed in section 11 and never change meaning. `message` is for logs, not for people.
- The server never logs bodies, record ids, email addresses or client addresses. Client addresses live in memory for rate limiting only.
- Request size limits: 1 MiB (+ framing) for record batches, 64 KiB for everything else.

## 3. Keys and formats

All hashes are SHA-256, all key derivations HKDF-SHA256 (RFC 5869) with an empty salt unless stated, all symmetric encryption XChaCha20-Poly1305 (24-byte random nonce, 16-byte tag), all key agreement X25519 (RFC 7748), all password hashing Argon2id (RFC 9106, version 0x13).

### 3.1 Password to keys

```
email_norm = lowercase(trim(email))                       (Unicode lowercase)
salt       = SHA-256("sid.v1:" || email_norm)             32 bytes
pw         = NFKC(password)                               (so that macOS and Windows keyboards agree on Korean text)
master     = Argon2id(pw, salt, m = 65536 KiB, t = 3, p = 1, out = 32)
auth_key   = HKDF(master, info = "sid auth v1", 32)
wrap_key   = HKDF(master, info = "sid wrap v1", 32)
```

The Argon2 parameters are part of the account record (`kdf`: `{"alg":"argon2id","m":65536,"t":3,"p":1}`, `m` in KiB) so they can be raised. The server accepts `m` 19456..1048576, `t` 2..12, `p` 1..4 and refuses weaker ones. The client refuses to derive with parameters outside the same range (a hostile server must not be able to ask for a cheap guess or for a gigabyte on a phone).

Known answer: Argon2id v0x13, m = 65536, t = 2, p = 1, password `password`, salt `somesalt` gives `09316115d5cf24ed5a15a31a3ba326e5cf32edc24702987c02b6566f61913cf7` (the reference implementation's vector; the tests check it).

### 3.2 Server-side verifier

The server stores `Argon2id(auth_key, random 16-byte salt, m = 19456 KiB, t = 2, p = 1)` (the OWASP minimum, because `auth_key` is already the output of a costly derivation) and compares in constant time (`subtle`). A login for an email the server does not know performs the same work against a fixed dummy verifier, so timing does not tell.

### 3.3 Account key and its wraps

```
AK              = 32 random bytes (at registration)
wrapped_ak      = 0x01 || nonce(24) || XChaCha20-Poly1305(wrap_key,     nonce, AK, aad = "sid-ak-wrap-v1"     || 0x00 || email_norm)   73 bytes
RK              = 32 random bytes (at registration; shown once)
recovery_auth   = HKDF(RK, info = "sid recovery auth v1", 32)
recovery_wrap   = HKDF(RK, info = "sid recovery wrap v1", 32)
recovery_wrapped_ak = 0x01 || nonce(24) || XChaCha20-Poly1305(recovery_wrap, nonce, AK, aad = "sid-ak-recovery-v1" || 0x00 || email_norm)   73 bytes
```

The server stores `wrapped_ak`, `recovery_wrapped_ak` and `Argon2id(recovery_auth)` (same verifier as 3.2). It never sees AK, RK, `wrap_key` or `recovery_wrap`.

The recovery key is shown as Base32 (RFC 4648 alphabet, upper case, no padding) of `RK || check`, where `check` is the first 3 bytes of `SHA-256("sid-recovery-check" || RK)`: 35 bytes, 56 characters, written as 14 groups of 4 separated by `-`. On input case, spaces and dashes are ignored, `0` reads as `O` and `1` as `I`; a wrong check is reported as a typing error before anything is sent.

### 3.4 Derived keys (all from AK)

| Purpose | Derivation |
|---|---|
| Collection key | `HKDF(AK, info = "sid collection v1:" || collection_name, 32)` |
| Record-id key | `HKDF(AK, info = "sid record id v1", 32)` |
| Device-key proof key | `HKDF(AK, info = "sid device key v1", 32)` |
| Send-tab tag key | `HKDF(AK, info = "sid sendtab tag v1", 32)` |

### 3.5 Records

A record's `payload` is the ciphertext of its JSON plaintext:

```
plaintext_padded = JSON || 0x80 || 0x00*        padded to a multiple of 64 bytes (ISO/IEC 7816-4)
payload          = 0x01 || nonce(24) || XChaCha20-Poly1305(collection_key, nonce, plaintext_padded, aad)
aad              = "sid-rec-v2" || u16be(len(account_id)) || account_id || u16be(len(collection)) || collection
                                || u16be(len(record_id)) || record_id || u16be(schema) || u64be(updated_at) || deleted
```

`deleted` in the AAD is one byte, 0 or 1. The AAD binds the ciphertext to the account, the collection, the record id, the schema number, **the time of the write and whether it is a deletion**. A server therefore cannot move a record between collections, accounts or ids, relabel its schema, give an old version of a record a newer time (which would make last-writer-wins prefer it), turn a record into a deletion, or revive a deletion: each of those makes the ciphertext fail to open, and a client that cannot open a record skips it and leaves what it has.

A **deletion is sealed like any record**, with an empty JSON (so its padded plaintext is one block). Only a holder of the account key can make one; the server never writes a tombstone itself.

Record ids are 16 bytes. **Random** (`b64u` of 16 random bytes) for items that have no natural key (bookmarks, autofill addresses, reading list). **Keyed** for items that two devices must agree on without talking: `id = b64u(HMAC-SHA256(record_id_key, collection || 0x00 || natural_key)[..16])` (history: the page address; passwords: origin and user name; settings: the setting's name; extensions: the extension id). The server cannot invert a keyed id. In `tabs` the id is the device's own id.

### 3.6 Device keys, key proofs and sealed boxes

Each device makes an X25519 key pair at first sign-in and registers the public key. Because the server could swap a public key for its own, a device also registers a **proof**: `key_proof = HMAC-SHA256(device_proof_key, "sid-device-key-v1" || 0x00 || device_id || public_key)`. Senders refuse a target whose proof does not check; the server cannot make one without AK. A device that signs in with a password learns AK only from the answer to its sign-in, so it registers without a proof and then sets it with `PATCH /v1/devices/{id}`; the client library does both in `login`.

Send-tab messages are sealed boxes (section 8). Their wire form:

```
message = 0x01 || epk(32) || nonce(24) || XChaCha20-Poly1305(k, nonce, plaintext, aad)
k       = HKDF(ikm = X25519(esk, recipient_pk), salt = epk || recipient_pk, info = "sid sendtab v1", 32)
aad     = "sid-sendtab-v1" || 0x00 || recipient_device_id
```

## 4. Account flows

### 4.1 Prelogin: `POST /v1/accounts/prelogin`

Request `{"email"}`. Answer `200 {"kdf": {...}}`: the account's parameters, or the server's current defaults for an email it does not know (the same shape, so the answer does not tell whether the account exists, except for an account whose parameters are no longer the default; accounts are moved to the defaults at the next password change).

### 4.2 Register: `POST /v1/accounts`

```json
{
  "email": "person@example.com",
  "auth_key": "b64u(32)",
  "kdf": {"alg": "argon2id", "m": 65536, "t": 3, "p": 1},
  "wrapped_ak": "b64u(73)",
  "recovery": {"auth": "b64u(32)", "wrapped_ak": "b64u(73)"},
  "device": {"id": "b64u(16)", "name": "MacBook", "platform": "macos", "public_key": "b64u(32)", "key_proof": "b64u(32)"},
  "invite": "optional"
}
```

`platform` is one of `macos windows linux ios android other`. The device id is chosen by the client (16 random bytes). Answer `201`:

```json
{"account_id": "b64u(16)", "device_id": "b64u(16)", "session": { ... }, "email_verification": "off | sent | required"}
```

`session` is the object of section 5. `409 email_taken` if the address has an account (registration can tell; it is rate limited per address, section 10). `403 registration_closed` when the operator closed sign-up or the `invite` is wrong.

### 4.3 Login: `POST /v1/sessions`

Request `{"email", "auth_key", "device": {"id", "name", "platform", "public_key", "key_proof"?}}`. Answer `200`:

```json
{"account_id": "...", "device_id": "...", "session": { ... }, "email": "...", "kdf": {...}, "wrapped_ak": "b64u(73)", "verified": false, "new_device": true}
```

The device id may be one this client used before (same account and same public key: the record is reused and its name and last-seen time updated); any other id becomes a new device. A wrong password or an unknown email gives the same `401 invalid_credentials`; five failures for one email lock it for `2^(n-4)` seconds up to 15 minutes (`429 locked`, `Retry-After`), and each address has its own budget. A locked email is not checked at all while locked, so a lock cannot be used to test passwords.

The client unwraps `wrapped_ak` with its `wrap_key`; if that fails, the answer was not made for this password and the client treats the sign-in as failed. Then it sets the key proof (`PATCH /v1/devices/{id}`).

### 4.4 Change password: `POST /v1/account/password` (scope `account`)

```json
{"auth_key": "old", "new_auth_key": "b64u(32)", "kdf": {...}, "wrapped_ak": "b64u(73)"}
```

AK stays the same, so no data is re-encrypted; only its wrap and the verifier change. All other devices are removed (they must sign in again); the caller stays. `204`. Wrong `auth_key`: `401 invalid_credentials`, counted like a failed login.

### 4.5 Recovery

1. `POST /v1/recovery/begin` `{"email", "recovery_auth"}` gives `{"recovery_session": "b64u(32)", "wrapped_ak": "<recovery_wrapped_ak>", "expires_at"}`. Failure is a uniform `401 invalid_credentials` (a dummy verification runs for unknown emails).
2. The client derives `recovery_wrap`, unwraps AK, asks for a new password, derives new `auth_key` and `wrap_key` with the server's default parameters (`GET /v1/info`).
3. `POST /v1/recovery/complete` `{"recovery_session", "new_auth_key", "kdf", "wrapped_ak", "device": {...}}` sets the new password, removes **every** device and refresh token, registers this device and answers like a login (`session`, `account_id`, `device_id`). The recovery session lives 10 minutes and works once.

The recovery key keeps working afterwards. `POST /v1/account/recovery-key` (scope `account`, `{"auth_key", "recovery": {"auth", "wrapped_ak"}}`) replaces it with a new one; the client library offers it after every recovery.

### 4.6 Other account calls (scope `account`)

| Call | Meaning |
|---|---|
| `GET /v1/account` | `{id, email, created_at, verified, kdf, quota: {used, limit}, devices}` |
| `POST /v1/account/delete` `{"auth_key"}` | Deletes the account and everything it holds. `204`. |
| `POST /v1/account/export` `{"auth_key"}` | Everything the server holds for the account as one JSON document: account record (kdf, wrapped keys, never the verifiers), devices, every collection's ciphertext records, pending inbox messages. |
| `POST /v1/account/verification` | Sends the verification mail again (`202`; 3 an hour). |
| `POST /v1/verify` `{"token"}` (no auth) | Marks the address verified (`204`). The mail's link opens `GET /v1/verify?token=...`, a small page whose button posts it (mail scanners that open links do not verify by accident). |
| `POST /v1/sessions/revoke-others` | Removes every device but the caller's. `{"removed": n}`. |

Email verification is off by default in development (`SID_EMAIL_VERIFICATION=off`), `optional` (a mail is sent, nothing is blocked) or `required` (sync and send-tab answer `403 email_unverified` until verified).

## 5. Sessions

A `session` object, in every answer that signs a device in:

```json
{"access_token": "v1....", "access_expires_at": 1767225600, "refresh_token": "b64u(32)", "refresh_expires_at": 1774999999, "scopes": ["account", "sync", "inbox", "alias", "relay"]}
```

- `POST /v1/sessions/refresh` `{"refresh_token", "scopes"?}` gives a new `session` (`scopes`, when given, must be a subset: a component that only needs the relay asks for `["relay"]`). **The refresh token rotates on every use**: the old one stops working. Refresh tokens are 32 random bytes, stored as SHA-256, bound to their device, valid 90 days from their last use.
- **Reuse detection.** Each sign-in starts a *family* of refresh tokens. Presenting a token that was already rotated means two parties hold the family. The whole family is revoked and the device removed (`401 invalid_refresh`; the person signs in again). A short leeway (default 10 seconds, `SID_REFRESH_LEEWAY_SECONDS`, 0 = strict) lets a client that lost the answer to its own refresh try again with the same token and receive a fresh pair, so a dropped connection does not sign anyone out.
- `DELETE /v1/sessions` signs this device out: its refresh family and its device record are removed (and its `tabs` record and inbox).
- Access tokens carry scopes only; a request for a route needing a scope the token lacks is `403 forbidden`.

## 6. Devices (scope `account`)

| Call | Meaning |
|---|---|
| `GET /v1/devices` | `{"devices": [{"id", "name", "platform", "public_key", "key_proof", "created_at", "last_seen_at", "current"}]}` |
| `PATCH /v1/devices/{id}` | `{"name"?, "key_proof"?}`. Only the device itself may set its proof. |
| `DELETE /v1/devices/{id}` | Revokes the device: its refresh tokens, its inbox and its `tabs` record go; its open event streams end. `404` when the account has no such device. |
| `PUT /v1/devices/{id}/push` | `{"provider": "apns" or "fcm", "token": "..."}` registers a push token for send-tab wake-ups (section 8). `DELETE` removes it. |

Names are at most 64 characters and are shown to the person's own other devices only. `last_seen_at` moves at most once a minute.

## 7. Sync (scope `sync`)

### 7.1 Collections

`bookmarks`, `history`, `passwords`, `autofill` (addresses only, never cards), `settings` (a safe subset of preferences, one record per setting), `tabs` (open tabs of one device, replaced as a whole), `extensions` (ids and on/off only), `reading_list`, `collections` and `annotations` (these two are reserved for features that come later) and `site_icons` (the icons of bookmarked sites, one record per page or site, padded by the client to 4 KB blocks; a collection of their own, so that a client from before them never rewrites or removes one). The server accepts exactly these names (`404 unknown_collection` otherwise).

### 7.2 Record envelope

```json
{"id": "b64u(16)", "updated_at": 1767225600123, "device": "b64u(16)", "deleted": false, "schema": 1, "payload": "b64u(...)"}
```

Pulled records add `"seq"`. `device` is set by the server from the token (the client cannot claim another device); it is not authenticated and only breaks ties. `schema` is a positive number (u16) that the client increments when a collection's JSON changes; the server only stores it. A record, a deletion included, has a sealed `payload` of 41 bytes (a format byte, a nonce, a tag) to 256 KiB.

### 7.3 Order and conflicts

The server numbers every accepted write with `seq`: a monotonic counter **per account and collection** that never goes back. It keeps the newest version of each id, decided by the pair `(updated_at, device)` compared as numbers and then strings (**last writer wins**, device id breaking ties). A write whose pair is not larger than the stored one is **stale**: acknowledged, not applied, and said so. A replay of a record already stored is therefore stale and changes nothing. A tombstone is a record like any other: delete against edit is decided by `updated_at`. Because `updated_at` is part of what the ciphertext is bound to, only the device that wrote a version can have written its time. `updated_at` more than 24 hours ahead of the server's clock is refused for that record (`bad_timestamp`), so a wrong clock cannot make a record unbeatable.

### 7.4 Pull: `GET /v1/sync/{collection}?after=<seq>&limit=500[&epoch=<n>]`

```json
{"records": [...], "next": 1240, "more": false, "head": 1240, "epoch": 0, "reset": null}
```

Records are in `seq` order, at most `limit` (default and maximum 500) and at most about 4 MiB of payload; `more` says to ask again with `after = next`. `head` is the collection's newest `seq`. `epoch` counts wipes of the collection. `reset` is `null`, or:

- `"wipe"`: the collection was erased on the server (`DELETE /v1/sync`, or the account's sync data was reset) since the client's `epoch`. The answer starts again from the beginning. The client sets its cursor to the new epoch and **uploads all its own records again**.
- `"horizon"`: the client's `after` is older than the tombstones the server has already pruned (90 days), so deletions may have been missed. The answer starts again from the beginning. The client pulls everything and then treats every record it had synced before that the server no longer lists as deleted elsewhere.

### 7.5 Push: `POST /v1/sync/{collection}`

`{"records": [ ... ]}`, at most 500 records and 1 MiB. Answer:

```json
{"results": [{"id": "...", "status": "applied", "seq": 1241}, {"id": "...", "status": "stale", "seq": 1200}, {"id": "...", "status": "rejected", "error": "bad_timestamp"}], "head": 1241, "epoch": 0, "used": 123456, "quota": 104857600}
```

A stale record's `seq` is the stored one; the newer version reaches the client with its next pull. The batch is atomic as far as quota and storage go: it is all stored or the whole request fails (`413 quota_exceeded` carries `used` and `limit`). A batch that holds only deletions is always accepted, over quota too, so that a full account can make room.

The `tabs` collection accepts only the record whose id is the writing device's own id.

### 7.6 Other sync calls

- `GET /v1/sync` gives `{"collections": {"bookmarks": {"head": 12, "epoch": 0}, ...}, "usage": {"used": 0, "quota": 104857600}}`: what a device asks first.
- `DELETE /v1/sync` erases every collection of the account (bumps each epoch). `DELETE /v1/sync/{collection}` erases one.
- Tombstones are kept 90 days (server time of the write), then removed; the collection's `horizon` rises to the highest pruned `seq`.
- **Rollback.** Sequence numbers never go back, not even after a wipe. A pull whose `head` is lower than the position the client already read to (with the same `epoch` and no `reset`) means the server was restored from an older copy, or shows an older state on purpose: the client stops with a protocol error and changes nothing. A device that has never read further cannot tell; see `security.md`.
- **Open tabs of a removed device.** When a device is removed the server deletes its `tabs` record (it cannot write a sealed deletion). The other devices notice that the id is no longer in the device list and drop the record themselves; the server nudges them with a `sync` event for `tabs`.
- Quota: the sum of payload sizes plus 64 bytes a record, per account, default 100 MiB (`SID_QUOTA_BYTES`).

### 7.7 What a client does in a cycle

For each collection it syncs: pull until `more` is false (decrypt each record with its AAD; a record that fails to open is skipped and counted, never applied), decide each against the local copy by the same `(updated_at, device)` rule, hand the winners to the store, save the cursor `{seq, epoch}`; then push the local changes since the last push in batches; if anything was stale or another device wrote meanwhile, pull again (at most three rounds). Failures retry with exponential backoff (1 s doubling to 5 minutes, jittered). Local changes wait in the store's own change log, which is the offline queue.

## 8. Send-tab (scope `inbox`)

- `POST /v1/devices/{id}/inbox` `{"payload": "b64u(message)"}` puts a sealed message in a device's inbox (the target must be a device of the caller's account; `404` otherwise). At most 64 KiB, expires after 7 days, at most 100 pending per target, per-sender limit of 30 a minute (`429`). Answer `201 {"id", "seq"}`.
- `GET /v1/inbox?after=<seq>&limit=100` lists the calling device's messages: `{"messages": [{"id", "seq", "from", "created_at", "payload"}], "next", "more"}`.
- `DELETE /v1/inbox/{id}` removes a message the device has handled (`204`).
- Delivery: an `inbox` event on the event stream; if the target has registered a push token and no stream is open, the server also calls its `PushProvider` (APNs or FCM) with **no content**: for APNs, an alert in the app's own words, named by key, plus `content-available` (`deploy.md` section 7); the app then fetches and opens the message.

The sealed message (section 3.6) hides the content from the server. Its plaintext is JSON `{"v":1,"type":"tab","id":"b64u(16)","url":"https://...","title":"...","sent_at":<ms>,"from":"<sender device id>","tag":"b64u(32)"}`, with `tag = HMAC-SHA256(sendtab_tag_key, "sid-sendtab-tag-v1" || 0x00 || len-prefixed(from, recipient_device_id, id, url, title) || u64be(sent_at))`. The tag proves the sender holds AK, which a hostile server does not, so the server cannot inject messages "from your other device". A receiver drops a message with a wrong tag, an unknown `type`, a `url` that is not `http` or `https`, a `from` that is not the sender the server named, or a `sent_at` more than 8 days in the past (the server keeps messages 7 days, so an older one is a replay) or more than a day ahead of its clock; a message it has already shown (same inner `id`) is shown once while it runs.

## 9. Events (scopes `sync` or `inbox`)

`GET /v1/events` is a Server-Sent Events stream (`text/event-stream`):

```
event: ready
data: {"device":"...","heads":{"bookmarks":12,"history":30},"inbox":0}

event: sync
data: {"collection":"bookmarks","head":13}

event: inbox
data: {"id":"...","seq":5}

event: resync
data: {}
```

`ready` comes first. `sync` and `inbox` are nudges: the client pulls. `resync` says that events may have been missed (a slow reader, a restart): the client checks `GET /v1/sync` and its inbox. A comment line `: ping` is sent every 20 seconds. The stream ends after at most five minutes or when the token expires (the client reconnects with a fresh token), when the device is removed, and when the server stops. No event carries content.

Fallback for networks that break streams: `GET /v1/events/poll?wait=25&heads=bookmarks:12,history:30&inbox=0` returns `{"changed": true, "heads": {...}, "inbox": 3}` as soon as any head or the newest inbox `seq` differs from what was given, or `{"changed": false}` after `wait` seconds (at most 30).

Two kinds of event concern the account rather than its data: `join` and `join-update` (`{"id"}`, section 14.3) and `deletion` (`{}`, section 14.5). The long-poll answers `"join": true` or `"deletion": true` for them.

## 10. Limits

| What | Limit (default) |
|---|---|
| Record batch | 500 records, 1 MiB body |
| Record payload | 256 KiB |
| Pull page | 500 records, about 4 MiB |
| Inbox message | 64 KiB, 100 pending a device, 7 days |
| Account quota | 100 MiB (`SID_QUOTA_BYTES`) |
| Registration | 5 an hour per address |
| Login | 20 a minute per address; lock-out per email as in 4.3 |
| Recovery | 5 an hour per address; a wrong recovery key counts toward a lock-out per email, like a wrong password |
| Sync calls | 600 a minute per account |
| Send-tab | 30 a minute per sending device |
| Event streams | 8 per account |
| Provider sign-in | nonces 20 a minute per address; sign-ins 10 a minute per address and per identity |
| Join requests | one open per device; 10 a day per account, none more that day after 5 refused or unanswered |
| Recovery enroll | 5 an hour per address; a wrong recovery key counts toward a lock-out per account |

Limits are counted in memory and forgotten after their window; the server keeps no address longer than that.

## 11. Errors

One table; the code is stable, the message is not.

| HTTP | Code | Meaning |
|---|---|---|
| 400 | `bad_request` | Malformed JSON, wrong field, bad base64 or length |
| 400 | `bad_kdf` | Key-derivation parameters outside the allowed range |
| 400 | `bad_timestamp` | `updated_at` too far ahead of the server (per record in a push) |
| 401 | `unauthorized` | No token, bad token, expired token, or the device was removed |
| 401 | `invalid_credentials` | Wrong email or password or recovery key (the same for an unknown email) |
| 401 | `invalid_refresh` | Refresh token unknown, expired or already used (its family is revoked) |
| 401 | `invalid_identity` | An ID token was refused (signature, claims, a spent or unknown nonce), or names an identity that is not the account's |
| 401 | `invalid_ticket` | A sign-up ticket is unknown, spent or older than ten minutes |
| 403 | `forbidden` | The token lacks the scope |
| 403 | `email_unverified` | The operator requires a verified address |
| 403 | `registration_closed` | Sign-up is closed or the invite is wrong |
| 404 | `not_found` | No such device, message or route |
| 404 | `unknown_collection` | Not one of the collections in 7.1 |
| 409 | `email_taken` | Registration for an address that has an account |
| 409 | `device_exists` | The device id belongs to another account or another key |
| 409 | `device_limit` | The account has the most devices it may (50); remove one first |
| 409 | `identity_taken` | The identity belongs to another account |
| 409 | `keys_exist` / `no_keys` | The account has its keys already / has none yet (a website sign-up) |
| 409 | `has_password` / `no_password` | The call is for accounts without / with a password |
| 409 | `last_sign_in` | Unlinking would leave the account no way to sign in |
| 409 | `already_enrolled` | The device holds the account key already |
| 409 | `join_claimed` / `join_closed` | Another device is answering the join request / it was answered or ran out |
| 413 | `payload_too_large` | Body, record or message over its limit |
| 413 | `quota_exceeded` | The account would be over its quota (`used`, `limit` in the body) |
| 429 | `rate_limited` | Too many requests (`retry_after`) |
| 429 | `locked` | The email is locked after failed sign-ins (`retry_after`) |
| 500 | `internal` | A bug or a database failure; nothing was changed |
| 503 | `unavailable` | The server is shutting down or busy |

## 12. What the server stores

| Table | Holds | Readable by the operator |
|---|---|---|
| accounts | id, email (none for a provider account without a verified one), created time, verified time, KDF parameters, `Argon2id(auth_key)` with its salt, `wrapped_ak` (these four only with a password), `recovery_wrapped_ak`, `Argon2id(recovery_auth)`, `ak_check` (provider accounts), byte counters | email, times, parameters; the rest is not usable without the password or the recovery key |
| devices | id, name, platform, public key, key proof, whether it holds the account key, times, push token | all of it |
| identities | provider, `SHA-256` of the provider's issuer and the person's subject there, the address it gave, created time | the address; the subject only by guessing it |
| join_requests | the asking device and its key, commitment, approver, the approver's one-time key and both nonces, the sealed grant and key proof, state, times; kept a day after it closes | everything except the grant's contents |
| refresh_tokens | SHA-256 of each token, family, device, times | hashes only |
| records | account, collection, record id, seq, `updated_at`, writing device, deleted flag, schema, ciphertext, size, server time | everything except the contents |
| heads | per account and collection: seq, epoch, horizon | all of it |
| inbox | target device, sender device, ciphertext, times | everything except the contents |
| tokens | SHA-256 of verification and recovery tokens, expiry | hashes only |

## 13. Versioning and compatibility

`GET /v1/info` (no auth) answers `{"api": 1, "name": "sid-server", "time": <unix seconds>, "registration": "open", "email_verification": "off", "kdf": {...}, "limits": {...}, "collections": [...], "push": ["apns", "fcm"], "providers": ["google", "apple", "microsoft"]}` (the providers that are on). A client compares `api` and the schema numbers it knows: a record with a higher `schema` than the client understands is kept as it is and not applied (it is never rewritten by an older client), so an old Sid cannot damage data written by a newer one.

## 14. Identity providers and join requests

The design and its reasons are in `federated-sign-in.md`; this section is the wire. A server whose `GET /v1/info` lists no `providers` answers `404` to every call below except the join calls of password accounts linked to a provider (none exist then).

### 14.1 Signing in with a provider

1. `POST /v1/auth/nonce` (no auth) gives `{"nonce": "b64u(32)", "expires_at"}`. A nonce works once, for five minutes. The client hands it to the provider, which copies it into the ID token.
2. `POST /v1/auth/provider` (no auth) `{"provider": "google", "id_token", "nonce", "device": {"id", "name", "platform", "public_key"}}`. The server checks the token (RS256 against the provider's published keys, `iss`, `aud` one of Sid's client ids with `azp` when there are several audiences, `exp`, `iat` within ten minutes, the nonce issued here and unused) and spends the nonce. The identity is `SHA-256("sid-identity-v1" || 0 || provider || 0 || issuer || 0 || sub)`; the address is kept only when `email_verified` is true.
   - No account has the identity: `{"status": "none", "signup": "<ticket>", "email", "expires_at"}`. The ticket stands for the verified identity for ten minutes, once, so that sign-up needs no second sign-in at the provider.
   - An account has it: `{"status": "account", "account_id", "device_id", "email", "enrolled", "new_device", "keys", "password", "recovery", "ak_check", "key_copy", "session"}`. A device the account did not know is entered **without the account key** (`enrolled: false`); its session has the scopes `account` and `join` only (`account` only for platform `web`).
3. Accounts are never joined by address: an ID token whose verified address belongs to another account gets `409 email_taken` at sign-up, and the person links the provider from inside that account (14.4).

### 14.2 Accounts made with a provider

`POST /v1/accounts` with `{"identity": {"ticket"}, "device": {...}}` and, from an app, the keys made on the device:

```
account_id          = b64u(16), chosen by the client (the wraps name it)
recovery.wrapped_ak = 0x01 || nonce(24) || XChaCha20-Poly1305(recovery_wrap, nonce, AK, aad = "sid-ak-recovery-v2" || 0 || account_id)
ak_check            = HMAC-SHA256(HKDF(AK, info = "sid ak check v1", 32), "sid-ak-check-v1" || 0 || account_id)
device.key_proof    as in 3.6
```

`account_id`, `recovery`, `ak_check` and the device's `key_proof` come together or not at all. With them the device is enrolled; without them (the website, platform `web`, which may not send keys) the account is **keyless** until the first app device signs in and makes them: `POST /v1/account/keys` (scope `join`) `{"recovery", "ak_check", "key_proof"}`, `409 keys_exist` when it has them. Answer `201 {"account_id", "device_id", "session", "enrolled", "email_verification": "off"}`; a provider's verified address counts as verified.

### 14.3 Getting the key onto a device

**Join requests.** The asking device (scope `join`) and one enrolled device, the approver (scope `sync`), exchange in this order:

```
commitment = SHA-256("sid-join-commit-v1" || 0 || requester_key || requester_nonce)
code       = u32be(SHA-256("sid-join-code-v1" || 0 || account_id || 0 || request_id || 0 || requester_key || approver_key
                           || requester_nonce || approver_nonce)[..4]) mod 1 000 000, six digits
grant      = 0x01 || approver_key || nonce(24) || XChaCha20-Poly1305(k, nonce, AK, aad = "sid-join-v1" || 0 || requester_device_id || 0 || request_id)
k          = HKDF(ikm = X25519(approver_secret, requester_key), salt = approver_key || requester_key, info = "sid join v1", 32)
```

| Step | Call |
|---|---|
| Ask | `POST /v1/join` `{"commitment"}`: `201 {"id", "created_at", "expires_at"}` (ten minutes), or `200` with the device's open request. `409 already_enrolled`, `409 no_keys`. Enrolled devices get the event `join` (`{"id"}`) and, when they have no stream, a push with no content. |
| List | `GET /v1/join` (scope `sync`): `{"requests": [...]}`, the open ones. |
| Read | `GET /v1/join/{id}?wait=25&after=<stage>`: the request (`id`, `state` open/granted/denied/expired, `stage` 0 asked, 1 approver's nonce in, 2 requester's nonce in, 3 closed, `device` with its `public_key`, `commitment`, `approver`; to the asking device and the approver also `approver_key`, `approver_nonce`, `requester_nonce`; to the asking device once granted `sealed` and `key_proof`). With `wait` the answer comes once the stage is past `after`, or after at most 30 seconds. Readable by its own device with any scope, and by the account's enrolled devices. |
| Approver's nonce | `POST /v1/join/{id}/nonce` `{"nonce": b64u(32), "public_key": b64u(32)}`, the approver's one-time X25519 key. The first enrolled device to give one becomes the only one that may grant; another gets `409 join_claimed`. |
| Reveal | `POST /v1/join/{id}/reveal` `{"nonce"}`, by the asking device, only after the approver's nonce is in. |
| Grant | `POST /v1/join/{id}/grant` `{"sealed", "key_proof"}`, by the approver, only at stage 2, with `sealed` from its one-time key. The asking device is enrolled at once with that key proof. |
| Deny | `POST /v1/join/{id}/deny`, by any enrolled device, or by the asking device to withdraw. |

Every step sends `join-update` (`{"id"}`) to the account's streams. The approver checks the revealed nonce against the commitment before it shows the code, and grants only when the person says the codes match. The asking device takes a grant only for the approver key its own code covered, and checks the key against `ak_check`.

**Recovery key.** `POST /v1/recovery/enroll` (scope `join`) `{"recovery_auth"}` gives `{"wrapped_ak", "ak_check", "email"}` and enrolls the device (lock-out per account as 4.3); the device unwraps (the `v2` label for an account with `ak_check`, the email label otherwise), checks `ak_check`, and sets its key proof (6). No other device is signed out.

**Password.** A pending device of an account that has a password signs in with it (4.3) under its own device id and key; the server recognizes the device and enrolls it.

**Starting over.** `POST /v1/account/reset-keys` (scope `join`) `{"identity": {"provider", "id_token", "nonce"}, "recovery", "ak_check", "key_proof"}`, for an account without a password (`409 has_password`), with a sign-in at one of its identities: every record, message, join request and other device goes; the new keys and this device stay.

### 14.4 Identities and proofs

- `POST /v1/account/identities` (scope `account`) `{"provider", "id_token", "nonce"}` links an identity: `201`, or `200` when it is the account's already, `409 identity_taken` when it is another's. At most ten. `DELETE /v1/account/identities/{id}` unlinks; `409 last_sign_in` for the last identity of an account without a password.
- `GET /v1/account` adds `"password"`, `"keys"`, `"enrolled"` (the caller) and `"identities": [{"id", "provider", "email", "created_at"}]`; `kdf` is `null` without a password.
- Deletion, export and a new recovery key (4.4, 4.6) take `{"auth_key"}` or `{"identity": {"provider", "id_token", "nonce"}}`: the second is a sign-in at one of the account's identities for a nonce of this server, so made in the last five minutes.

### 14.6 Sign in with Apple

`"provider": "apple"` works as `"google"` does everywhere above, with ID tokens from `https://appleid.apple.com` whose audience is one of `SID_OIDC_APPLE_CLIENT_IDS`. Any identity proof (`/v1/auth/provider`, linking, deletion and the other proofs) may add `"code"`: Sign in with Apple's authorization code of the same sign-in. With Sid's Sign in with Apple key the server trades it for a refresh token (`POST https://appleid.apple.com/auth/token`), keeps it with the identity, and revokes it (`/auth/revoke`) when the identity is unlinked or the account deleted. A code that cannot be traded does not fail the sign-in. `GET /v1/info` lists `"apple"` among the providers when it is on.

### 14.7 Sign in with Apple's notifications: `POST /v1/auth/apple/notifications`

Apple's server-to-server notifications (`federated-sign-in.md` 4.10), the endpoint registered on the App ID's Sign in with Apple configuration. No session: the body is Apple's `{"payload": "<JWS>"}`, read as JSON whatever its content type. The payload is a JWS signed with Apple's ID token keys (`https://appleid.apple.com/auth/keys`); its issuer is `https://appleid.apple.com`, its audience one of `SID_OIDC_APPLE_CLIENT_IDS`, its `iat` not ahead of the clock and at most 30 days old. Its `events` claim (a JSON string, or an object) holds `type`, `sub` and `event_time` (milliseconds or seconds).

- `200` with no body once the payload has passed, whatever was done with it: an identity the server does not hold, an event of an unknown type, and an event older than the identity (it was unlinked and linked again since) change nothing.
- `consent-revoked`, `account-deleted` (or `account-delete`): the identity is unlinked when the account has a password or another identity (its token goes with it, without a call to Apple, which has already ended it). Otherwise it stays, with no address and no token, so that signing in with Apple again still reaches the account.
- `email-enabled`, `email-disabled`: logged only.
- `400 bad_request` for a body or payload that does not pass; `404` while Sign in with Apple is off. 60 a minute per address.

### 14.8 Sign in with Microsoft

`"provider": "microsoft"` works as `"google"` does everywhere above (`federated-sign-in.md` 4.11), with ID tokens of the Microsoft identity platform (v2.0) whose audience is one of `SID_OIDC_MICROSOFT_CLIENT_IDS`, signed with a key of `https://login.microsoftonline.com/common/discovery/v2.0/keys`. Sid's app registration is open to every Entra ID tenant and to personal Microsoft accounts, so the issuer is the tenant's own: `tid` must be a GUID and `iss` exactly `https://login.microsoftonline.com/{tid}/v2.0`. The identity is `SHA-256("sid-identity-v1" || 0 || "microsoft" || 0 || iss || 0 || oid)`: the person's object id within the tenant, the same for every client of one registration (`sub` differs between registrations and is not used); a token without a GUID `oid` is refused. The address is kept only for a personal account (`tid` `9188040d-6c67-4c5b-b112-36a304b66dad`) or when `xms_edov` is true (the tenant owns the domain); an organization can write any address into its accounts. No `code`. `GET /v1/info` lists `"microsoft"` among the providers when it is on.

### 14.9 Key copies

An account without end-to-end encryption keeps a copy of AK on the server, so that a new device needs only the sign-in (`federated-sign-in.md` 4.12). Only accounts with an `ak_check` (made with a provider) keep one; a password account opens its key with the password. `GET /v1/info` says `"key_copies": true` when the server offers it (`SID_KEY_COPIES`, on by default), `GET /v1/account` says `"key_copy"` (`true` or `false`; `null` when the server offers none), and the account answer of `/v1/auth/provider` says `"key_copy"`.

| Call | Meaning |
|---|---|
| `PUT /v1/account/key-copy` (scope `sync`) | `{"key": b64u(32), "ak_check": b64u(32)}`: keep this copy, in place of one kept. `400` when `ak_check` is not the account's. `204`. |
| `DELETE /v1/account/key-copy` (scope `sync`) | Drop the copy: `204`, also when there is none. |
| `POST /v1/account/key-copy/take` (scope `join`, not platform `web`) | `{"key", "ak_check", "email"}`, and the device is enrolled. `404` without a copy; ten an hour per account. The device checks the key against `ak_check` and sets its key proof (6). |

The copy is sealed with ChaCha20-Poly1305 under `HKDF-SHA256(SID_TOKEN_SEED, salt = "sid key copy v1", info = "sealing")`, bound to the account id. Starting over (14.3) drops it, as deleting the account does. A client stores a copy only when the person chooses to turn end-to-end encryption off, never on its own.

### 14.5 Deletion requests

A deletion proved only by a provider sign-in, from a device that does not hold the key (the website), does not delete at once (`federated-sign-in.md` 4.6). `POST /v1/account/delete` then answers `202` with the request:

`{"status": "confirm" | "scheduled", "requested_at", "due_at", "expires_at"}`

- `confirm`: the account has an enrolled app device (not `web`) seen in the last 30 days. One of them must confirm; the request lapses at `expires_at`, 7 days on. `due_at` is `null`.
- `scheduled`: no such device. The account is deleted at `due_at`, 72 hours on, by the server's maintenance.
- Asking again while a request is in force answers the same request.

| Call | Meaning |
|---|---|
| `GET /v1/account/deletion` (scope `account`) | The request in force, or `{"status": "none"}`. `GET /v1/account` shows it too, as `"deletion"` (`null` without one). |
| `POST /v1/account/deletion/confirm` (scope `sync`, so an enrolled app device) | Deletes the account at once: `204`, `404` without a request. |
| `POST /v1/account/deletion/cancel` (scope `account`, any device) | Keeps the account: `204`, `404` without a request. |

A request or a cancel sends the event `deletion` (9) to the account's devices, `"deletion": true` in a long-poll answer, and a push to the devices that can confirm (iPhone: the localized `ios_push_delete_title` and `ios_push_delete_body`, `"sid": "deletion"`). A deletion with `{"auth_key"}`, or from an enrolled device, still deletes at once.

`GET /v1/info` says `"invite": true` when sign-up needs an invite code (the code itself is never shown); `"registration"` stays `"open"` then.

