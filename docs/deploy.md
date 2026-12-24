# Running the account service

`sid-server` is one binary: accounts, end-to-end encrypted sync and send-tab, with its data in one SQLite file. This page is how to run it. What it protects is in `security.md`; the wire format is in `protocol.md`. The other services of this repository (aliases, crash reports, relay) have their own pages and `deploy/services/`.

## 1. What you need

- A machine with a public name (for example `sync.example.com`), ports 80 and 443 open, a few hundred MB of RAM and disk for the data (the default quota is 100 MiB an account).
- Docker with Compose, or a Rust toolchain (1.96 or newer) and a reverse proxy.
- Optionally an SMTP account, to mail verification links.

## 2. Quick start (Docker)

```sh
# 1. The signing key for access tokens. Keep the seed secret; the public key goes to the other services.
docker build -f deploy/core/Dockerfile -t sid-server .
docker run --rm sid-server keygen

# 2. Configuration
cp deploy/core/env.example deploy/core/.env       # never commit .env
$EDITOR deploy/core/.env                          # SID_DOMAIN, SID_PUBLIC_URL, SID_TOKEN_SEED, ...

# 3. Run: the service and Caddy (certificates by themselves)
docker compose -f deploy/core/compose.yml --env-file deploy/core/.env up -d --build

# 4. Check
curl https://sync.example.com/healthz              # {"status":"ok"}
curl https://sync.example.com/v1/info              # the server's limits and defaults
```

Only Caddy publishes ports. The service listens on `0.0.0.0:8787` inside the compose network, with `SID_TRUST_PROXY=true` so that rate limits see the client's address (the last `X-Forwarded-For` entry, which Caddy sets). Never set `SID_TRUST_PROXY` when clients can reach the service directly: they could then pick their own address.

## 3. Without Docker

```sh
cargo build --release -p sid-server
sudo install target/release/sid-server /usr/local/bin/
sid-server keygen                                  # copy SID_TOKEN_SEED into /etc/sid-server.env (mode 0600)
sudo cp deploy/core/sid-server.service /etc/systemd/system/ && sudo systemctl enable --now sid-server
```

Put Caddy or nginx in front for TLS, using `deploy/core/Caddyfile` as the model (HSTS, no access log, no buffering of the event stream, 1.5 MB request limit).

## 4. Configuration

Everything comes from the environment. A value that is wrong stops the start with the name of the variable.

| Variable | Default | Meaning |
|---|---|---|
| `SID_TOKEN_SEED` | none, required | Base64 of 32 bytes: the Ed25519 seed that signs access tokens. Made by `sid-server keygen`. Also seals the key copies (`SID_KEY_COPIES`): changing it leaves them unreadable, and new devices then need approval. |
| `SID_KEY_COPIES` | on | Whether an account may keep a copy of its key on the server, so that a new device needs only the sign-in (end-to-end encryption off, `protocol.md` 14.9). |
| `SID_BIND` | `127.0.0.1:8787` | Address and port to listen on. |
| `SID_DATABASE_URL` | `sqlite://sid.db` | `sqlite:///absolute/path.db`, `sqlite://relative.db`, a bare path, or `sqlite::memory:` (tests only). |
| `SID_PUBLIC_URL` | `http://localhost:8787` | The address people reach it by; used in mailed links. |
| `SID_REGISTRATION` | `open` | `open` or `closed`. |
| `SID_INVITE_CODE` | none | When set, sign-up needs it (a private beta). |
| `SID_OIDC_APPLE_CLIENT_IDS` | none | Sign in with Apple (`federated-sign-in.md` 4.9): the audiences whose ID tokens count, comma-separated: the iPhone app's bundle id `org.sid.browser`. Unset, `apple` is off. The App ID's Sign in with Apple configuration names `https://<this host>/v1/auth/apple/notifications` as its server-to-server notification endpoint (`federated-sign-in.md` 4.10). |
| `SID_APPLE_TEAM_ID`, `SID_APPLE_KEY_ID`, `SID_APPLE_KEY_FILE` | none | Sid's Sign in with Apple key: the team id, the key's id, and the path of the `AuthKey_<id>.p8` Apple gave (readable by the service's user, mode 600). All three or none. With them the server trades Apple's codes for refresh tokens and revokes them when an account goes, as Apple asks of an app that offers Sign in with Apple. |
| `SID_OIDC_GOOGLE_CLIENT_IDS` | none | Sign in with Google (`federated-sign-in.md`): the client ids whose ID tokens count, comma-separated (the website's web client, Sid's desktop sign-in client, the iPhone app's iOS client). Unset, the provider calls answer `404` and `/v1/info` lists no providers. The server needs no client secret. |
| `SID_QUOTA_BYTES` | `104857600` | Synced bytes per account (payloads plus 64 bytes a record). |
| `SID_EMAIL_VERIFICATION` | `off` | `off`, `optional` (a mail is sent, nothing blocked) or `required` (sync and send-tab wait for a verified address). The last two need SMTP. |
| `SID_SMTP_URL`, `SID_SMTP_FROM` | none | `smtps://user:pass@host:465` (TLS) or `smtp://user:pass@host:587?tls=required` (STARTTLS); the `From` address. A plain connection to another host is refused at start. |
| `SID_TRUST_PROXY` | `false` | Read the client address from `X-Forwarded-For` (see section 2). |
| `SID_ACCESS_TTL_SECONDS` | `900` | Access token lifetime. |
| `SID_REFRESH_TTL_DAYS` | `90` | Refresh token lifetime, from its last use. |
| `SID_REFRESH_LEEWAY_SECONDS` | `10` | How long a rotated refresh token may be tried again before it counts as stolen. `0` is strict. |
| `SID_KDF_MEMORY_KIB`, `SID_KDF_PASSES`, `SID_KDF_LANES` | `65536`, `3`, `1` | Argon2id parameters handed to new accounts and password changes. Allowed: 19456 to 1048576 KiB, 2 to 12 passes, 1 to 4 lanes. Existing accounts keep theirs until their next password change. |
| `SID_TOMBSTONE_DAYS` | `90` | How long deletions are kept. A device away for longer reconciles on its return. |
| `SID_INBOX_TTL_DAYS` | `7` | How long a send-tab message waits. |
| `SID_MAX_STREAMS_PER_ACCOUNT` | `8` | Open event streams (and long polls) per account. |
| `SID_MAX_DEVICES_PER_ACCOUNT` | `50` | Devices per account. |
| `SID_HASH_CONCURRENCY` | `4` | Password hashes at once (each takes 19 MiB). |
| `SID_LOG` | `info` | A `tracing` filter: `info`, `debug`, `sid_server=debug,warn`. |
| `SID_LOG_FORMAT` | text | `json` for one JSON object a line. |
| `SID_APNS_KEY_FILE`, `SID_APNS_KEY_ID`, `SID_APNS_TEAM_ID`, `SID_APNS_TOPIC` | none | Apple push (see section 7). |
| `SID_FCM_CREDENTIALS_FILE` | none | Google push (see section 7). |

Commands: `sid-server` (serve), `keygen`, `backup <file>`, `check` (read the configuration and open the database), `healthcheck [addr]`, `version`.

## 5. Keys

`sid-server keygen` prints `SID_TOKEN_SEED` (secret) and `SID_TOKEN_PUBLIC_KEY` (not secret). The other services (`crates/alias`, `crates/relay`) verify access tokens with the public key only; they never need the seed.

To rotate the key: run `keygen` again, put the new seed in the environment, restart, and give every other service the new public key. Access tokens made with the old seed stop working at once (clients refresh and carry on, since refresh tokens do not depend on the seed). Do this when the seed may have leaked: with it, anyone can sign tokens that open the API, though not decrypt anything.

## 6. Email verification

Off is fine for a private deployment. For a public one, `required` stops throwaway sign-ups from using storage. Use an SMTP account whose domain has SPF and DKIM set up, a `From` address on that domain, and test with a real address. The mail holds one link (24 hours, single use) to `SID_PUBLIC_URL`; the page behind it shows a button, because mail scanners follow links. The service sends nothing else: no marketing, no notices.

## 7. Push notifications for send-tab

Send-tab works without push: devices that have the browser open hear about a message at once (event stream), others find it at the next sync. Push tells a device that is not running. The code has the interface (`PushProvider`), per-device push tokens (`PUT /v1/devices/{id}/push`, `DELETE` to take one back), the call when a message arrives for a device that has no open stream, and the configuration above.

**Apple (APNs) sends** (`crates/server/src/push/apns.rs`). Set all four `SID_APNS_*` settings:

- `SID_APNS_KEY_FILE`: the `.p8` file of an APNs key (Apple Developer > Certificates, Identifiers & Profiles > Keys > +, with "Apple Push Notifications service (APNs)" checked; Apple lets it be downloaded once). One key serves every app of the team, in the sandbox and in production. It is a secret: keep it readable by the service only, outside the repository and the image (mount it). An App Store Connect API key is a different kind of key and does not work here.
- `SID_APNS_KEY_ID`: the key's ten-character id; `SID_APNS_TEAM_ID`: the team that owns the key and the app (Sid's: `MKYG9C684S`).
- `SID_APNS_TOPIC`: the iPhone app's bundle id (Sid's: `org.sid.browser`).

The key is read at start: a missing file or a key that is not a P-256 PKCS#8 PEM is logged (`APNs is configured but cannot start`) and push for Apple devices stays off; `GET /v1/info` lists `apns` only when the sender runs. Each wake-up is one HTTP/2 request to `api.push.apple.com` with an ES256 provider token (kept 40 minutes). A token that Apple answers `BadDeviceToken` there (a development build's) is tried once on `api.sandbox.push.apple.com` and goes there first afterwards. The log says `push wake-up sent` or why not (`Unregistered`, ...), never the token.

What it sends: an alert whose words are the app's own, named by key (`title-loc-key: ios_push_title`, `loc-key: ios_push_body`: "Tab received", "A tab was sent to this device. Open it in Sid."), `content-available: 1`, `thread-id`, the collapse id `sid-inbox` (several tabs show as one notification) and `"sid": "inbox"`, kept by Apple for 24 hours. **No content of the message**: the app fetches its inbox and opens the tab itself, and when iOS wakes it in time it replaces the alert with one that names the page. Apple learns that a tab was sent to a device at a time, and nothing else.

**Google (FCM) is still a stub** (it logs a line without the token and sends nothing). It needs a service account, an OAuth2 token for the HTTP v1 API, and a data message with no content.

## 8. Backups

The database is the only state. `deploy/core/backup.sh` makes a consistent copy while the service runs (`sid-server backup`, SQLite's `VACUUM INTO`; requests wait for the second or so it takes), keeps the last N days and can encrypt with `age`. Run it daily from cron or a timer. A backup holds emails, device names, wrapped keys and ciphertext of every record; it holds nothing readable and no secret of the service (the token seed is in the environment, not in the file). Treat it like the database all the same.

Restore: stop the service, put the file at `/data/sid.db` in the volume (or the path of `SID_DATABASE_URL`), then run `sqlite3 sid.db "UPDATE heads SET epoch = epoch + 1"` and start it. Devices that had read further than the restored backup would otherwise stop syncing, because a server whose numbering went back looks like a rollback attack (`security.md`). The new epoch tells every device that the server's copy was replaced: each reads what the backup holds and uploads again whatever it has that the backup lacks. Practise a restore once.

## 9. Upgrades

Migrations run when the service starts and only go forward. Back up first, build the new image, restart. A client of an older version keeps working while the API is `/v1` (changes are additions only); a record of a newer schema is left alone by an older client.

## 10. Day to day

- **Logs** are one line a request: route pattern, status, milliseconds. They hold no path with ids, no query, no body, no email, no address. Alerts worth having: the service not answering `/healthz`, a rise in `5xx`, disk space.
- **Per-account quota**: `sqlite3 sid.db "UPDATE accounts SET quota_bytes = 524288000 WHERE email = 'kim@example.com'"` (bytes; `NULL` follows `SID_QUOTA_BYTES`).
- **Delete an account** the person cannot reach: `sqlite3 sid.db "DELETE FROM accounts WHERE email = '...'"` (everything else follows by cascade). The person's own way is `POST /v1/account/delete` with the password.
- **Clock**: keep the host's clock right (NTP). Access tokens and the 90-day tombstone horizon depend on it.
- **Limits and lock-outs** are counted in memory; a restart clears them.
- **The service has no timeouts of its own for slow clients**: keep it behind the proxy (Caddy has them), and do not publish its port.
- **One instance.** SQLite takes one writer, and the rate limits and event streams live in the process. For more than that, move `store/` to PostgreSQL (the SQL is portable on purpose) and put the event hub behind a shared bus. A single machine handles a large number of ordinary accounts: sync traffic is a few small requests a minute per device.

## 11. Before going public

- [ ] `SID_PUBLIC_URL` and the DNS name match; HTTPS works; `curl -I` shows `Strict-Transport-Security`.
- [ ] `SID_TOKEN_SEED` is only in the environment of the service; the repository, the image and the backups do not hold it.
- [ ] `SID_TRUST_PROXY=true` only behind the proxy; the service port is not published.
- [ ] A backup ran and a restore was tried.
- [ ] Verification mail arrives (if it is on) and a registration, sign-in on a second device, sync, send-tab, password change and recovery were tried against this deployment with the browser.
- [ ] A privacy notice says what section 2 of `security.md` says: addresses, device names, sizes and times are kept; content is not readable; accounts can be deleted and exported by their owners.
