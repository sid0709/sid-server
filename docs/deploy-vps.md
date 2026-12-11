# Running on the VPS (nginx, certbot, GitHub Actions)

`https://browser.acornapply.com` is the account and sync service for the Sid browsers (iPhone and desktop). It runs as a systemd service behind nginx, with certificates from certbot, and is deployed by GitHub Actions. `docs/deploy.md` is the general guide (Docker and Caddy); this page is what the VPS actually uses.

```
GitHub (push to main)
  └─ deploy.yml: test, build release binary (Ubuntu 24.04), upload over SSH
        └─ sid-deploy@VPS  ── forced command ──> sid-deploy-receive ──sudo──> sid-deploy-install
                                                    installs /usr/local/bin/sid-server, restarts, health check, rollback
client ──443──> nginx (certbot TLS) ──127.0.0.1:8787──> sid-server (systemd, user `sid`, SQLite in /var/lib/sid)
```

## Pieces on the VPS

| What | Where |
|---|---|
| Service binary | `/usr/local/bin/sid-server` (previous one: `sid-server.prev`) |
| systemd unit | `/etc/systemd/system/sid-server.service` (from `deploy/core/sid-server.service`) |
| Configuration and secrets | `/etc/sid-server.env`, mode 0600, root only. Made on the first deploy; the token seed is generated on the VPS and never leaves it |
| Data | `/var/lib/sid/sid.db` |
| nginx site | `/etc/nginx/sites-available/browser.acornapply.com` (from `deploy/vps/nginx-browser.acornapply.com.conf`) |
| Certificate | `/etc/letsencrypt/live/browser.acornapply.com/`, renewed by the system's `certbot.timer` |
| Deploy user | `sid-deploy`: no password, one key, which can only upload a binary and run `/usr/local/sbin/sid-deploy-install` through sudo |

## GitHub

Environment `production` of the repository (deployments allowed from `main` only):

| Name | Kind | Holds |
|---|---|---|
| `VPS_HOST` | secret | the VPS address |
| `VPS_SSH_KEY` | secret | private key of the deploy user (a key made for this, nothing else uses it) |
| `VPS_KNOWN_HOSTS` | secret | the VPS's SSH host key, so the workflow cannot be sent to another machine |
| `VPS_USER` | variable | `sid-deploy` |

The repository is public: the workflow runs on pushes to `main` and manual runs only, never on pull requests, so a fork cannot reach these secrets.

## One-time setup (already done once)

1. DNS: an `A` record `browser.acornapply.com` to the VPS.
2. Copy `deploy/vps/` and `deploy/core/sid-server.service` to the VPS and run `sudo bash bootstrap.sh "<deploy public key>"`. It adds the users, the unit and the nginx site (and removes the site again if `nginx -t` fails; no other site is touched).
3. Certificate: `sudo certbot --nginx -d browser.acornapply.com --redirect` (certbot edits the site to add port 443).
4. The first push to `main` (or Actions > Deploy > Run workflow) installs the binary and creates `/etc/sid-server.env`.

## Day to day

```sh
sudo systemctl status sid-server           # state
sudo journalctl -u sid-server -f           # logs (no personal data in them)
curl https://browser.acornapply.com/healthz
sudo grep SID_INVITE_CODE /etc/sid-server.env      # the sign-up invite code to type in the browser
sudo sid-server backup /root/sid-backup.db         # see docs/deploy.md section 8 (use the service user's env)
```

Sign-up is open but needs the invite code (`SID_INVITE_CODE`). To close it, set `SID_REGISTRATION=closed` in `/etc/sid-server.env` and `sudo systemctl restart sid-server`. To rotate the deploy key: make a new key pair, replace the line in `/home/sid-deploy/.ssh/authorized_keys` (keep the `restrict,command=...` prefix) and update the `VPS_SSH_KEY` secret.

A failed deploy rolls back to the previous binary by itself (`sid-deploy-install` checks `/healthz` for 30 seconds).
