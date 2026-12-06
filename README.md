# sid-server

The services behind Sid's account features. Sid works without any of them; each feature appears in the browser only when a server address is set (Settings > Account).

| Service | Crate | What it does | Docs |
|---|---|---|---|
| Accounts, sync, send-tab | `crates/server` (binary `sid-server`) | Sign-up and sign-in, end-to-end encrypted sync (bookmarks, history, passwords, tabs, settings), tabs sent between devices | `docs/protocol.md`, `docs/security.md`, `docs/deploy.md` |
| Access tokens | `crates/token` | The token the account service signs and every other service checks | below |
| Email aliases | `crates/alias` | Aliases that forward to the real address | `docs/alias.md` |
| Crash reports | `crates/crash` | Receives crash reports (minidumps) from Sid, with consent | `docs/crash.md` |
| IP-protection relay | `crates/relay` | An authenticated forward proxy | `docs/relay.md` |

## How the services fit

The account service (`sid-server`) signs short-lived access tokens (Ed25519, see `crates/token`). The other services never see passwords: they check a token against the account service's public key (`SID_TOKEN_PUBLIC_KEY`) and its scope (`alias`, `relay`, ...). Crash reports need no token, because Sid crashes when nobody is signed in too.

The Sid client library for the account service lives in the browser's repository (`crates/account`); both ends were written together so the protocol cannot drift. The protocol is written down in `docs/protocol.md`.

## Rules for this repository

- `unsafe` code is forbidden (workspace lint).
- No secrets in the repository: seeds, keys and passwords come from the environment. Tests make their own.
- Logs carry no personal data: no email addresses, no IP addresses beyond a rate-limit window, no destinations, no record contents.
- Every service has unit tests and an integration test against an in-process server.
- `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings` stay clean.

## Layout

```
crates/token      access tokens (shared)
crates/server     accounts, sync, send-tab
crates/alias      email aliases
crates/crash      crash-report ingest
crates/relay      IP-protection relay
docs/             protocol, security and operations
deploy/core       deployment of the account service (Dockerfile, compose, Caddyfile, backup, systemd unit)
deploy/services   deployment of the other services
interop/          the Sid client library against the real service (its own workspace, needs ../sid)
```

## Building, testing, running

```sh
cargo test --workspace                                   # unit and HTTP tests of every service
cargo clippy --workspace --all-targets -- -D warnings

# The client library from the Sid repository against the real service, end to end (needs ../sid next to this repository):
cargo test --manifest-path interop/Cargo.toml

cargo run -p sid-server -- keygen                        # a new SID_TOKEN_SEED and its public key
SID_TOKEN_SEED=... cargo run -p sid-server               # serves on 127.0.0.1:8787
```

The account service is documented in `docs/protocol.md` (the wire format, which the client library follows), `docs/security.md` (the threat model) and `docs/deploy.md` (running it).
