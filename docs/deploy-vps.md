# Running on the VPS (nginx, certbot, GitHub Actions)

`https://helpmesid.com` is one nginx site with two parts: the account and sync service for the Sid browsers (iPhone and desktop) under `/v1/` and `/healthz`, and the landing page (`web/`, a static Next.js export) on every other path. The service runs as a systemd service, certificates come from certbot, and GitHub Actions deploys both. `docs/deploy.md` is the general guide (Docker and Caddy); this page is what the VPS actually uses.

```
GitHub (push to main)
  ├─ deploy.yml       test, build the release binary (Ubuntu 24.04), upload over SSH:  ssh … binary
  └─ deploy-site.yml  build web/ (static export), upload a tar.gz over SSH:            ssh … site    (only when web/ changed)
        └─ sid-deploy@VPS ── forced command ──> sid-deploy-receive
              binary: sudo sid-deploy-install   installs /usr/local/bin/sid-server, restarts, health check, rollback
              site:   unpacks into /var/www/helpmesid.com/releases/<time>, repoints `current` in one rename
client ──443──> nginx (certbot TLS) ──/v1/*, /healthz──> 127.0.0.1:8787 sid-server (systemd, user `sid`, SQLite in /var/lib/sid)
                                    └─ everything else ─> /var/www/helpmesid.com/current   (static files)
```

The service moved here from its first address on 2026-12-15 (same VPS, same database). That site, its
certificate and its web root were removed; Google sign-in moved to new clients at the same time
(`SID_OIDC_GOOGLE_CLIENT_IDS`, `web/lib/account/google.ts`). The deploy secret `VPS_HOST` is the VPS's address, not a
host name, so renaming a site never touches it.

## Pieces on the VPS

| What | Where |
|---|---|
| Service binary | `/usr/local/bin/sid-server` (previous one: `sid-server.prev`) |
| systemd unit | `/etc/systemd/system/sid-server.service` (from `deploy/core/sid-server.service`) |
| Configuration and secrets | `/etc/sid-server.env`, mode 0600, root only. Made on the first deploy; the token seed is generated on the VPS and never leaves it |
| Data | `/var/lib/sid/sid.db`. It is embedded SQLite, so there is no database server to run. (The MongoDB, Redis and Qdrant on this machine belong to other apps; Sid does not use them) |
| Landing page | `/var/www/helpmesid.com/releases/<time>/`, with the symlink `current` pointing at the live one. The newest five are kept |
| Mac download | `/var/www/helpmesid.com/downloads/`, served at `https://helpmesid.com/downloads/`: `SID-macos-arm64.dmg`, `SID-macos-arm64.zip` (what the app updates from), `SID-windows-x86_64.zip` and `-setup.exe` (with `latest-windows.json`, what the page shows for Windows) when a release has them, `latest.json` (what the page and the app read: version, size, SHA-256, date), `SHA256SUMS` and its `.sig`. Owned by the administrator who ran `bootstrap.sh`, so a release is uploaded with `scp` and no root. Not under `releases/`, which every site deploy replaces |
| nginx site | `/etc/nginx/sites-available/helpmesid.com`: first made from `deploy/vps/nginx-helpmesid.com.conf`, then edited by certbot (port 443, redirect). It includes the routes below |
| nginx routes | `/etc/nginx/snippets/sid-browser.conf` (from `deploy/vps/nginx-browser-routes.conf`, refreshed by `bootstrap.sh`): `/v1/` and `/healthz` to the service, everything else from `current`, plus the security headers |
| Certificate | `/etc/letsencrypt/live/helpmesid.com/`, renewed by the system's `certbot.timer` |
| Deploy user | `sid-deploy`: no password, one key. Its forced command accepts only `binary` (a new service binary, installed by root through one sudo rule) or `site` (the built page, unpacked into the web root, which this user owns). It can do nothing else |

## GitHub

Environment `production` of the repository (deployments allowed from `main` only):

| Name | Kind | Holds |
|---|---|---|
| `VPS_HOST` | secret | the VPS address |
| `VPS_SSH_KEY` | secret | private key of the deploy user (a key made for this, nothing else uses it) |
| `VPS_KNOWN_HOSTS` | secret | the VPS's SSH host key, so the workflow cannot be sent to another machine |
| `VPS_USER` | variable | `sid-deploy` |

The repository is public. The two deploy workflows run on pushes to `main` and manual runs only, and `ci.yml` (which runs on pull requests) never sees these secrets, so a fork cannot reach them.

## The pipeline

```
pull request into main           push to main (service changed)            push to main (web/ changed)
  ci.yml                           deploy.yml                                deploy-site.yml
   rust: fmt, clippy, tests,        checks   = ci.yml, the same jobs          build: typecheck, build, tar.gz
         smoke test of the binary   build    = release binary + smoke test    deploy: upload, swap `current`,
   web: typecheck, build            deploy   = that exact binary to the VPS           check the page
   scripts: shellcheck, actionlint           installer restarts, health check,
                                             rolls back on failure; then the public check
```

- One set of checks: a pull request and `main` pass through the same `ci.yml`, and the compiler is pinned in `rust-toolchain.toml`, so a new Rust release cannot turn CI red by itself. To upgrade Rust, change that file and `rust-version` in `Cargo.toml` together, in their own change.
- Built once: the binary that passed the smoke test (started with throwaway settings, answers `/healthz`, stops on SIGTERM) is the one that is uploaded; nothing is rebuilt for production.
- Rollback of the service: automatic when `/healthz` does not come up after the restart (the installer puts `sid-server.prev` back). Later, to go back to an older commit, run Actions > Deploy > Run workflow on that commit, or on the VPS: `sudo cp -p /usr/local/bin/sid-server.prev /usr/local/bin/sid-server && sudo systemctl restart sid-server` (only the one previous binary is kept).
- `audit.yml` checks the Rust and npm dependencies for known vulnerabilities every Monday and fails visibly; it does not block deploys. Dependabot opens weekly pull requests for Cargo, npm and the pinned actions; each one runs `ci.yml`.
- Actions are pinned to a commit (the version is in the trailing comment); Dependabot keeps them current.
- Recommended repository settings: protect `main` so that it needs the `CI` checks to pass (Settings > Branches). A direct push to `main` still deploys after the same checks, but only a pull request shows them before the merge.

## One-time setup (already done once)

1. DNS: `A` records `helpmesid.com` and `www.helpmesid.com` to the VPS (no `AAAA`: the VPS has no IPv6 address in use).
2. Copy `deploy/vps/` and `deploy/core/sid-server.service` to the VPS and run `sudo bash bootstrap.sh "<deploy public key>"`. It adds the users, the web root, the unit and the nginx site (and puts the site's files back if `nginx -t` fails; no other site is touched). Run it again without the key whenever the scripts or the routes change: it never overwrites a site that certbot has edited, and moves an older site that proxied every path to the service over to the routes snippet.
3. Certificate: `sudo certbot --nginx -d helpmesid.com -d www.helpmesid.com --redirect` (certbot edits the site to add port 443).
4. The first push to `main` (or Actions > Deploy > Run workflow) installs the binary and creates `/etc/sid-server.env`; Actions > Deploy site publishes the page.

## The landing page

`web/` is a Next.js app exported as plain files (`output: "export"`), so no Node process runs on the VPS. `deploy-site.yml` runs when `web/` changes on `main`: `npm ci`, `npm run typecheck`, `npm run build`, a tar.gz of `web/out`, then `ssh sid-deploy@VPS site < site.tar.gz`. The forced command unpacks the archive as a new `releases/<time>/` and renames the `current` symlink onto it, so a visitor gets the old page or the new one, never a mix. To roll back, point `current` at an older release:

```sh
cd /var/www/helpmesid.com && sudo -u sid-deploy ln -sfn releases/<older> current.next && sudo -u sid-deploy mv -Tf current.next current
```

Locally: `cd web && npm ci && npm run dev`. The sync card says "not reachable" until something answers `/v1/info` on the same origin; on the VPS the service does.

## The Mac download and automatic updates

The download button of the page points at `/downloads/SID-macos-arm64.dmg`, and the page reads `/downloads/latest.json` to show the version, size and checksum of what is there. **The same folder is the feed of the app's own updater** (Sid 1.153.0 and later): every five hours a running Sid reads `latest.json`, and when its `version` is newer than the build's it downloads `SID-macos-arm64.zip`, `SHA256SUMS` and `SHA256SUMS.sig` from this folder (the names are fixed; the app takes no address from the feed), checks the signature against the release key built into it, and puts the new copy in place when the person quits Sid. Sid on Windows does the same with `SID-windows-x86_64.zip`, which `SHA256SUMS` lists when the release was made with the Windows files (sid's docs/release.md, "The Windows files"). So a release is published by uploading it, nothing else.

A release is published by one command in the `sid` repository, `packaging/release-mac.sh` (sid's docs/release.md): it builds, signs and notarizes the app, copies it with its changelog into `mac-releases/<version>/` here (git-ignored), and runs **`deploy/release/publish-mac.sh <version>`**, which:

1. checks that this checkout is on `main`, has no changed or new files, is not behind `origin/main` and is ahead of it only by its own release commits, that the VPS takes the upload (`deploy/vps/upload-release.sh --check`), that the files match their `SHA256SUMS`, and that the changelog is one the website can draw (`deploy/release/check_changelog.py`);
2. puts the changelog in `web/content/changelog.json` and commits that file alone (`release: Sid X.Y.Z for the Mac`);
3. tags the commit `mac-vX.Y.Z` (never moved or made twice; sid-server's own version stays the one in `Cargo.toml`);
4. uploads the release with `deploy/vps/upload-release.sh mac-releases/<version> <version>`;
5. pushes `main` and the tag, so `deploy-site.yml` builds the site with the new changelog and puts it on the VPS.

A step that an earlier run finished is skipped, so a release that stopped is run again from sid. `publish-mac.sh <version> --changelog-only` publishes a corrected changelog without a tag or an upload; `--check` runs the checks of step 1 that need no files. To upload by hand:

```sh
deploy/vps/upload-release.sh <dist folder, e.g. ../sid/target/dist/2.0.0> 2.0.0
deploy/vps/upload-release.sh --check      # only log in and see that the folder takes files
```

It checks the files against `SHA256SUMS`, uploads the zip and the dmg (and the Windows files `SHA256SUMS` lists) under a temporary name, checks them again on the server, renames them (a file the server already holds with the right SHA-256 is not sent again), uploads the checksums and the signature, and uploads `latest.json` **last**, because that file is what tells running copies that a version exists: they must find every file it points at. (The same by hand: `scp` each file to `/var/www/helpmesid.com/downloads/`, `latest.json` at the end.)

`latest.json` is `{"version": "1.153.0", "file": "SID-macos-arm64.dmg", "size": 398008002, "sha256": "…", "date": "2026-12-19", "notarized": true}`; the updater reads only `version`. A bad release is taken back by uploading the previous one's files and `latest.json` (a copy cannot go to an older version by itself: a running Sid updates only to a newer one, and Settings > About can go back to the copy it kept). The folder is made by `bootstrap.sh` (run it again after pulling a change of the routes: `sudo bash bootstrap.sh`).

## The changelog

`web/app/changelog/` and the home page's "What's new" are drawn from `web/content/changelog.json` when the site is built. People write Sid's changelog in the `sid` repository (`changelog.json` there; sid's docs/changelog.md is the guide), and `deploy/release/publish-mac.sh` puts the published copy here with each release, each release's date added. Change the words in `sid`, not here: the next publish replaces this file.

- `web/lib/changelog.ts` reads and checks the file; a file without the expected shape stops the build, so the live page keeps the last good changelog. `deploy/release/check_changelog.py` checks the same shape before the file is committed.
- A change's `body` and a release's `summary` are markdown, drawn by `web/components/changelog/Markdown.tsx`: paragraphs, lists, bold, italic, inline code and links. Anything else keeps its words and loses its markup, and raw HTML is never drawn.
- The history starts at Sid 2.0.0; until the first release the page says that the notes begin with the next release.

## Day to day

```sh
sudo systemctl status sid-server           # state
sudo journalctl -u sid-server -f           # logs (no personal data in them)
curl https://helpmesid.com/healthz
sudo grep SID_INVITE_CODE /etc/sid-server.env      # the sign-up invite code to type in the browser
```

Sign-up is open but needs the invite code (`SID_INVITE_CODE`). To close it, set `SID_REGISTRATION=closed` in `/etc/sid-server.env` and `sudo systemctl restart sid-server`. To rotate the deploy key: make a new key pair, replace the line in `/home/sid-deploy/.ssh/authorized_keys` (keep the `restrict,command=...` prefix) and update the `VPS_SSH_KEY` secret.

A failed binary deploy rolls back to the previous binary by itself (`sid-deploy-install` checks `/healthz` for 30 seconds).

## Backups

Nothing is scheduled yet. The database is the only state (docs/deploy.md section 8 says what a backup holds and how to restore). `deploy/core/backup.sh` is written for the Docker setup; on this machine the consistent copy is made by `sid-server backup <file>`, run as user `sid` with the service's environment, because the database path (`SID_DATABASE_URL`) and the token seed come from the unit and from `/etc/sid-server.env`.

## Crash reports

`sid-crash` (docs/crash.md) receives the crash reports a person agreed to send from Sid. Its pieces are ready in this
repository and go live in three steps, each one an administrator's choice; until then nothing of it runs and Sid's
uploads stay off (a Mac build has no ingest address until it is built with one).

| What | Where |
|---|---|
| Service binary | `/usr/local/bin/sid-crash` (previous one: `sid-crash.prev`) |
| systemd unit | `/etc/systemd/system/sid-crash.service` (from `deploy/vps/sid-crash.service`), user `sid-crash` |
| Settings | `/etc/sid-crash.env`, mode 0600, root only: the Mac build's public ingest key (`SID_CRASH_INGEST_KEYS=macos:…`) and the admin token, made on the VPS by the first crash deploy |
| Data | `/var/lib/sid-crash` (mode 0700): `crash.db` and the dumps, kept 90 days |
| Public route | `POST https://helpmesid.com/crash/submit` only (nginx, `deploy/vps/nginx-browser-routes.conf`); `/admin` answers on the loopback alone |

1. **The VPS.** Copy `deploy/vps` and `deploy/core` to the VPS and run `sudo bash bootstrap.sh` again: it adds the user
   `sid-crash`, the unit, the new `crash` command of the deploy key and the `/crash/submit` route, and reloads nginx
   only if the whole configuration tests clean. Until the service runs, an upload there gets 502 and Sid tries later.
2. **The deploy.** Set the repository variable `SID_CRASH_DEPLOY` to `on` (Settings → Secrets and variables →
   Actions → Variables) and run the Deploy workflow (Actions → Deploy → Run workflow on `main`). It builds `sid-crash`
   with `sid-server` and uploads it with `ssh … crash`; `sid-deploy-install crash` installs it, writes
   `/etc/sid-crash.env` the first time and checks `/healthz` for 30 seconds, putting the previous binary back if it
   does not come up. Later pushes to `main` deploy it the same way while the variable says `on`.
3. **The Mac build.** Read the key: `sudo grep SID_CRASH_INGEST_KEYS /etc/sid-crash.env` (the part after `macos:`). The
   Mac that builds releases sets `SID_CRASH_URL=https://helpmesid.com/crash/submit` and `SID_CRASH_KEY=<that key>` in
   the environment of `packaging/release-mac.sh` (sid's docs/release.md). Builds made from then on ask the person after
   a crash, as Settings → Privacy says; builds made before stay without uploads.

Checks and the reports:

```sh
sudo systemctl status sid-crash
sudo journalctl -u sid-crash -f            # events and counts; never an address or a dump
# 401: it answers, and refuses a key it does not know. A POST with no key and no form gets 415 instead, and each
# address has 10 tries an hour (then 429), so check sparingly.
curl -s -o /dev/null -w '%{http_code}\n' -X POST -H 'X-Sid-Key: not-a-real-key-0000' https://helpmesid.com/crash/submit
# The admin page, through a tunnel from your own computer (the token is SID_CRASH_ADMIN_TOKEN in the file):
ssh -L 8082:127.0.0.1:8082 <you>@<VPS address>
#   then open http://127.0.0.1:8082/admin with "Authorization: Bearer <token>" (docs/crash.md, "The admin")
```

A dump can hold memory of the pages a person had open, private windows included (docs/crash.md): it is personal data
on this machine, readable only through the admin token, and deleted after 90 days.
