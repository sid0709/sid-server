# Email aliases (`sid-alias`)

An alias is an address at the service's own domain, such as `calm-otter-k7p2xq@alias.example.com`, that forwards to a person's real address. A site that gets the alias learns nothing about the person, and the alias can be switched off the day the site starts sending junk. The person can also answer a message *through* the alias, so the real address does not leak in a reply either.

`sid-alias` is one binary with two doors:

- an **HTTP API** (behind Caddy) that the browser calls with an access token (scope `alias`) from the account service: set and confirm the real address, make, list, switch off and delete aliases, read their counters;
- an **SMTP server** (port 25, with STARTTLS) that receives the mail for the alias domain, checks it, and hands it on through an outbound mail service you configure (Amazon SES, SendGrid, a Postfix of your own: anything that takes SMTP).

Its own SQLite database holds the aliases and the real addresses (encrypted). No message is ever written to disk. This page is for the operator and for the agent who writes the browser's side.

## 1. What happens to a message

```
sender's mail server                 sid-alias                          outbound relay        real mailbox
        |   MAIL / RCPT alias@dom       |                                      |                    |
        |------------------------------>| alias known, on, address confirmed,  |                    |
        |                               | sender allowed, within the limits?   |                    |
        |   250 (or 450 / 550 now)      |                                      |                    |
        |<------------------------------|                                      |                    |
        |   DATA ... .                  |                                      |                    |
        |------------------------------>| rewrite headers, drop tracking pixels|                    |
        |                               |------------------------------------->| to the real address|
        |   250 only after the relay    |                                      |------------------->|
        |<------------------------------| took it                              |                    |
```

- **Refused early.** An unknown, deleted or switched-off alias, a blocked sender or a rate limit that is used up is refused at `MAIL` or `RCPT` time, and a message whose declared `SIZE` is over 25 MiB at `MAIL` (a message that turns out bigger is refused after the data with `552`), so the sender's own server tells its user. An alias whose owner has not yet confirmed a real address gets a temporary refusal (`450`): the sender's server tries again, and the mail is not lost if the person confirms within a day or two.
- **One recipient per message.** A second `RCPT` in one transaction gets `452 4.5.3`; a correct sending server sends the others as separate messages. This is what lets the answer to `DATA` be the truth for that one recipient.
- **No queue.** The `250` after `DATA` is sent only after the outbound relay has taken the message. If the relay is down or slow the sender gets `451` and keeps the message in its own queue, which is built for it. So nothing waits on this server's disk, and a stolen disk holds no mail.
- **Counters.** `forwarded` goes up when the relay took a message, `blocked` when a message for a known alias was refused (switched off, blocked sender, over a limit, refused by the relay for good), `replied` when the person answered through the alias.

### What the forwarded message looks like

With the default settings (`SID_ALIAS_REWRITE_FROM=true`):

- `From` becomes `"Ann Sender (ann@sender.example)" <reply+3f9c...@alias.example.com>`: the sender's name and real address stay visible in the name, and the sending address is ours. That passes DMARC (the outbound relay signs for our domain), which is what keeps strict senders' mail (banks, shops) from landing in spam. It also makes **Reply** go to us.
- A sender's own `Reply-To`, `DKIM-Signature`, `Authentication-Results`, `Received-SPF`, `ARC-*`, `Return-Path` and `Delivered-To` are removed: they would claim things that are no longer true after the rewrite. A forged `X-Sid-Alias` is removed too.
- Added: `X-Sid-Alias: <the alias>` (the address that was written to; the real address is never in the message) and a `Received` line (with the sending server's address, as any mail server adds it).
- A missing `Date` or `Message-ID` is added. Line breaks are made CRLF everywhere, so that every program after this one agrees where a line and the end of the message are.
- The **envelope** sender is a signed bounce address, `bounce+<alias id>.<day>.<code>@alias.example.com`. The outbound relay's delivery reports go there (see 4).

With `SID_ALIAS_REWRITE_FROM=false` the message keeps its `From`, `Reply-To` and signatures (so the sender's DKIM stays valid while the body is untouched) and only gets the added headers. Replies then go to the sender directly, from the person's own address: this mode exists for operators who want the message untouched, and is not the default for that reason. With `SID_ALIAS_REPLIES=false` (and rewriting on) the sender is still shown in the name but `Reply-To` names them, with the same consequence.

### Replying through the alias

Each correspondent of an alias gets one reply address, `reply+<24 hex characters>@alias.example.com`, remembered (the correspondent's address is stored encrypted) so that a thread keeps its address. The person presses Reply, writes, and sends from their own mail program to that address. This server then:

1. checks that the **envelope sender is the account's confirmed real address** (anyone else gets `550 5.7.1`);
2. builds a *new* message from an allow-list of headers (`Subject`, `In-Reply-To`, `References`, `MIME-Version` and the `Content-*` fields) and the body, with `From: <the alias>`, `To: <the correspondent>`, a new `Date` (UTC: the person's time zone does not leak) and a new `Message-ID`. The person's `Received` lines, `X-Mailer`, `X-Originating-IP`, own `Message-ID`, signatures and address are dropped;
3. sends it through the outbound relay with a bounce envelope.

What this does not protect: the **body** (a signature that says who the person is, a quoted earlier mail), attachments' own metadata, and the fact that the correspondent can see the alias. And the sender check is the envelope address only: this server does not verify SPF or DKIM of the incoming reply. Someone who both knows the 96-bit reply address and spoofs the person's address can send as the alias. Reply addresses are never shown to anyone but the person (they are in the `From` of the message that went to the person's own mailbox), so this needs a leak on the person's side; verifying the reply with SPF/DKIM (the `mail-auth` crate) would close it and is not built.

### Tracking pixels

With `SID_ALIAS_STRIP_TRACKING=true` (default) the HTML parts of a message (up to 8 MiB) lose `<img>` tags that are one pixel (or zero) in size, hidden by their style, or on the open-tracking paths of common mailing services (Mailchimp, SendGrid, Mandrill, HubSpot and a few more). Nothing else changes: a message without such an image is returned byte for byte, and a message that has one is rebuilt only in that part (a quoted-printable part is re-sent as base64). Removing a pixel makes the sender's DKIM signature invalid, which does not matter after the `From` rewrite. Not done: link tracking (redirect links), CSS-based tracking, remote images that are not pixels. Say so in the client's wording: "removes tracking pixels", not "blocks tracking".

## 2. Privacy: what is stored, what is seen

| Where | What | How long |
|---|---|---|
| Database, accounts | The account id (the token's `sub`: opaque), the real address **encrypted**, when it was confirmed, an address waiting for confirmation (encrypted) and the hash of its link token | the real address until the person changes it or deletes the account; a waiting address 24 hours |
| Database, aliases | The alias's local part, an **encrypted** label, on/off, times, the counters (forwarded, blocked, replied, bounced, complaints) | until deleted; after deleting, the address alone stays reserved with no owner, no label, no counters of use that point to a person |
| Database, correspondents | For replies: who wrote to which alias, the address **encrypted**, a keyed hash to find it again, a reply token | 365 days since last use, or until the alias or account is deleted; at most 1000 per alias |
| Database, block lists | The senders a person blocked for an alias, encrypted | until removed or the alias is deleted |
| Memory only | The message, from `DATA` to the relay's answer; rate-limit counters keyed by a keyed hash of the address (the key is made at start and lost at stop) | seconds; one hour |
| Logs | Events and counts: a start, a reload, "a database call failed". **Never** an address, a sender, a subject, a destination or a label | |
| The outbound relay | The message in full and the real address: it must be trusted as much as the person's own mail provider | their policy |

Encryption: one master key (`SID_ALIAS_KEY`, 32 random bytes as base64) gives two keys by HMAC-SHA256. One seals values with XChaCha20-Poly1305 (a random 24-byte nonce, the purpose and the owner as associated data, so a value cannot be moved to another column or account); the other makes keyed hashes and the check codes in bounce addresses. A **stolen database file** shows the aliases (their addresses are public anyway), their counters and times, opaque account ids, and ciphertext. With the **key as well** the real addresses, labels and correspondents are readable: keep the key where the database is not (a secret store, a file mounted from another place), and back it up separately. Losing it loses the addresses (people confirm again); rotating it needs a re-encryption tool that is not built (the sealed format starts with a version byte for that day).

The SQLite file is created with mode 0600 and `secure_delete` on, so deleted rows are overwritten.

What the operator can learn by watching the process live: the senders and sizes of messages in transit, and the real addresses in memory. The no-log promise is a promise of this code, not something a user can check; say so plainly in the browser's wording.

## 3. The HTTP API

Everything under `/v1` needs `Authorization: Bearer <access token with scope alias>` from the account service (the account is the token's `sub`). Errors are `{"error":{"code":"...","message":"..."}}`; a rate limit answers `429` with `Retry-After`. Bodies over 16 KiB get `413`. The server holds one row per account, made by its first request.

| Method and path | Body | Answer |
|---|---|---|
| `GET /v1/address` | | `{"state":"none"\|"pending"\|"verified","verified":"m***@example.org","pending":null,"domain":"alias.example.com"}` |
| `PUT /v1/address` | `{"email":"me@example.org"}` | `202` and the same shape. A confirmation message goes to that address. A verified address keeps working until the new one is confirmed. `400 invalid_address`, `400 address_loop` (an address at the alias domain), `400 address_refused` (the relay refused it), `502 mail_unavailable`, `429` (5 per hour) |
| `POST /v1/address/resend` | | `202`; `409 nothing_pending` |
| `GET /v1/aliases` | | `{"domain":"...","limit":50,"address":{...as above},"aliases":[{"id","address","label","enabled","created_at","forwarded","blocked","replied","last_forwarded_at"}]}` |
| `POST /v1/aliases` | `{"label":"Shopping"}` (optional) | `201` and the alias. `409 alias_limit`, `400 invalid_label` (64 characters, no control characters), `429` |
| `GET /v1/aliases/{id}` | | the alias; `404 no_such_alias` |
| `PATCH /v1/aliases/{id}` | `{"enabled":false,"label":"..."}` (either) | the alias |
| `DELETE /v1/aliases/{id}` | | `204`. The address stays reserved and answers "no such user" from then on |
| `GET /v1/aliases/{id}/blocks` | | `[{"id":1,"pattern":"news@spam.example"},{"id":2,"pattern":"@spam.example"}]` |
| `POST /v1/aliases/{id}/blocks` | `{"sender":"news@spam.example"}` or `{"sender":"@spam.example"}` | `201`; `409 block_limit` (100) |
| `DELETE /v1/aliases/{id}/blocks/{block}` | | `204` |
| `DELETE /v1/account` | | `204`: the real address, labels, correspondents and block lists go; the alias addresses stay reserved, ownerless. The browser calls it before it deletes the account at the account service |
| `GET /healthz` | | `ok` (no token) |

**Confirming the address.** The message goes to the address the person typed; its link is `https://<api host>/confirm?token=...`. Opening the link shows a page with a button; **pressing the button** confirms. (A mail scanner that opens every link does not confirm anything.) The link works once, for 24 hours. Until an address is confirmed, mail for the person's aliases gets a temporary refusal. The page is English and Korean, with no scripts, a strict content-security policy and no referrer.

The client polls `GET /v1/address` (every few seconds, only while its confirmation dialog is open) until `state` is `verified`. It never needs the full address back: it typed it.

**Limits per account** (all configurable, see 6): 50 aliases, 30 new aliases an hour, 120 requests a minute, 5 confirmation messages an hour. Per alias 60 messages an hour; per account 300.

**The operator's endpoints** need `Authorization: Bearer <SID_ALIAS_ADMIN_TOKEN>` and answer `404` when no admin token is set. They are not published through Caddy by `deploy/services/Caddyfile`: reach them from the host, over the compose network or an SSH tunnel.

| Method and path | Use |
|---|---|
| `GET /admin/stats` | Totals: accounts, aliases, forwarded, blocked, replied, bounced, complaints. No personal data |
| `POST /admin/complaints` `{"alias":"calm-otter-k7p2xq@alias.example.com"}` | Count a complaint against an alias; it is switched off at `SID_ALIAS_COMPLAINT_LIMIT` (default 1). Use it from the glue that turns your mail provider's complaint notifications (Amazon SES sends them as SNS messages) into calls |
| `POST /admin/accounts/{id}/disabled` `{"disabled":true}` | Stop all forwarding for an abusive account (and `false` to resume). `404` for an unknown account |

## 4. Abuse, bounces and complaints

- **Rate limits.** Per alias and per account per hour (a refused message gets `450 4.7.1` and counts as `blocked`), per account for creating aliases and for API calls, per client address for SMTP connections (30 a minute). The limiters hold a keyed hash of the address in memory and forget it after two windows.
- **Mail loops.** A message with more than 50 `Received` lines is refused with `554 5.4.6` (a person's own mail rule that sends the forwarded message back to the alias would otherwise go round until a rate limit stops it).
- **Confirmation messages** are the one kind of mail this service starts itself, so they are limited three ways: 5 an hour per account, 3 an hour to any one destination address (from all accounts together: nobody can be bothered from many accounts), and `SID_ALIAS_RATE_CONFIRM` (300) an hour in all. The message holds only the link and says to ignore it.
- **Slow and idle clients.** A command line must arrive within 120 seconds *in all* (a byte every 100 seconds does not keep a connection busy), a `DATA` within 10 minutes, a session ends after 1000 commands, and one client address may have 20 connections open (`SID_ALIAS_MAX_CONNECTIONS_PER_ADDRESS`). A place is still a place: a botnet of many addresses can hold the 200 connection slots, which is a job for a firewall or a mail filter in front.
- **Trying addresses.** Every refused recipient (unknown alias, a domain that is not ours) counts against the client's address; after 20 an hour the connection gets `421` and is closed. A client that makes 10 protocol mistakes in a session is dropped.
- **Block lists.** The person's own, per alias (`/v1/aliases/{id}/blocks`: an address or a whole domain, checked at `RCPT` time). The operator's: a text file (`SID_ALIAS_BLOCKLIST`) of `user@host`, `@host` (exactly that domain) and `*.host` (the domain and everything under it), one per line, `#` for comments, read again within 30 seconds of a change. A sender on it is refused at `MAIL FROM`.
- **Bounces.** The outbound relay reports failures, after it accepted a message, to the envelope sender, which is `bounce+...@alias.example.com`. The code in the address proves we made it and carries the day: addresses older than 7 days are refused. A report is **counted, never forwarded**: it can name the real address (`550 <real@...> user unknown`), and a forwarder that passes reports on tells the sender who the person is. An alias with `SID_ALIAS_BOUNCE_LIMIT` (5) bounces in a day is switched off, which protects your sending reputation when the real address has died. No bounce message is ever *sent* by this service (no backscatter): a refusal is an SMTP answer to the sender's own server.
- **Complaints.** Four ways in: (1) a feedback-loop report mailed to `abuse@alias.example.com` (Yahoo/Outlook-style ARF reports include the forwarded message's headers, so its `X-Sid-Alias` line names the alias; set `SID_ALIAS_OPERATOR_EMAIL` so that `abuse@` and `postmaster@` exist; the report is also passed on to the operator); (2) an abuse report (`multipart/report; report-type=feedback-report`) that comes back to a `bounce+...@` address, which is where Amazon SES sends complaints when feedback forwarding is on: it counts as a complaint, not as a bounce; (3) `POST /admin/complaints`; (4) the person switches the alias off or blocks the sender. The default is to switch an alias off at the first complaint, because a complaint about an alias with a forwarding provider behind it is a complaint about your domain.
- **Operator controls.** Disable an account; shrink the limits; the block list; `abuse@` and `postmaster@` reach a human.

Not built: SPF, DKIM and DMARC *verification* of incoming mail (so a spoofed sender is forwarded as it claims to be: the display name shows its claimed address, nothing marks it as unverified); a spam filter; greylisting; blocking by IP reputation lists. Put a filter in front (rspamd, a cloud inbound filter) if the volume grows. Not built either: several real addresses per account, catch-all, custom domains, IDN and SMTPUTF8 addresses.

## 5. DNS, mail hosting and deliverability

Receiving needs only an MX record and port 25. Sending is the outbound relay's business, and its DNS is what deliverability depends on. For an alias domain `alias.example.com`, a mail host `mx.alias.example.com`, and Amazon SES as the relay:

| Record | Value | What for |
|---|---|---|
| `mx.alias.example.com` `A` / `AAAA` | the server's addresses | the mail host |
| `alias.example.com` `MX` | `10 mx.alias.example.com.` | senders find the server |
| `alias.example.com` `TXT` | `v=spf1 include:amazonses.com -all` | SPF for mail sent through SES. If you set a custom MAIL FROM domain in SES, it needs its own `MX` (to SES's feedback host) and `TXT` |
| three `CNAME`s from SES ("Easy DKIM") | `xxxx._domainkey.alias.example.com` → `xxxx.dkim.amazonses.com` | DKIM: SES signs with `d=alias.example.com`, which aligns with the rewritten `From` |
| `_dmarc.alias.example.com` `TXT` | `v=DMARC1; p=quarantine; rua=mailto:dmarc@example.org` (start with `p=none` and read the reports) | DMARC |
| reverse DNS (`PTR`) of the mail host's address | `mx.alias.example.com` | needed only if you send **from this server** (a Postfix of your own). With SES or SendGrid the provider's addresses are what recipients see |
| `_mta-sts.alias.example.com` `TXT` + policy file, `_smtp._tls.alias.example.com` `TXT` | optional | MTA-STS and TLS reporting: lets senders insist on TLS to your host |

With SES: verify the **domain** (so `From: ...@alias.example.com` is allowed) and ask for **production access** (the sandbox only sends to verified addresses); keep "email feedback forwarding" on (the default, when no SNS topic takes bounces and complaints) so reports reach `bounce+...@` and `abuse@`, or set up SNS and a small glue to `POST /admin/complaints`. SES's own bounce and complaint rates matter: above about 5% bounces or 0.1% complaints it pauses an account. With SendGrid: authenticate the domain (the same CNAMEs idea) and use an API key as `SID_ALIAS_OUT_PASSWORD` with user `apikey`.

Notes that decide whether mail arrives:
- **Port 25.** Most clouds let *inbound* 25 through but block *outbound* 25 (AWS, Google Cloud, Azure, Oracle). This service never needs outbound 25: it sends to the relay on 587 or 465. Check that your host does not block inbound 25 either, and that no other mail server uses it.
- **TLS.** Give the server a certificate for the mail host (`SID_ALIAS_SMTP_TLS_CERT` and `_KEY`, PEM; reloaded within 5 minutes of a renewal): senders that offer TLS use it, and `STARTTLS` is refused if anything follows the command in the same packet (the plaintext-injection attack).
- **Reputation.** A new domain and a new address are cold. Start with the people who use it, keep complaints near zero (hence the one-complaint default), and read the DMARC reports. Do not put the alias domain on a mailing list sending newsletters at volume.
- **The recipient's provider** sees mail from your outbound relay's addresses, signed for your domain, from a `From` at your domain: that is a legitimate forwarder's profile.

## 6. Running it

```sh
cargo build --release -p sid-alias
SID_ALIAS_DOMAIN=alias.example.com SID_ALIAS_PUBLIC_URL=https://alias-api.example.com ... sid-alias
sid-alias --healthcheck           # exit 0 when the HTTP side answers on loopback
```

With Docker, `deploy/services/` runs the three small services behind Caddy (`docker compose -f deploy/services/compose.yml --env-file deploy/services/.env up -d --build`; see `deploy/services/env.example`). Alias specifics there: the SMTP port is published as `25:2525`; the container reads the mail host's certificate from Caddy's data volume (Caddy gets it because the Caddyfile has a block for the mail host), so the first start may need a minute and the container restarts until the files exist; `/admin` is not routed through Caddy.

Stopping (SIGTERM) refuses new connections, tells open SMTP sessions `421 4.3.2`, lets requests in flight finish for up to 30 seconds and leaves.

**Settings** (all environment variables; any `SID_ALIAS_X` may be given as `SID_ALIAS_X_FILE=/path` to read a secret from a file):

| Variable | Default | Meaning |
|---|---|---|
| `SID_ALIAS_DOMAIN` | required | The domain aliases live at |
| `SID_ALIAS_PUBLIC_URL` | required | Where the HTTP API is reached from outside; confirmation links start with it |
| `SID_ALIAS_KEY` | required | Master key, 32 random bytes as base64 (`openssl rand -base64 32`) |
| `SID_TOKEN_PUBLIC_KEY` | required | The account service's token public key (`sid-server keygen`) |
| `SID_ALIAS_OUT_HOST` | required | The outbound relay |
| `SID_ALIAS_OUT_PORT` | `587` (`465` with `tls`, `25` with `none`) | |
| `SID_ALIAS_OUT_TLS` | `starttls` | `starttls`, `tls` (from the first byte) or `none` (a relay on your own network only) |
| `SID_ALIAS_OUT_USER`, `SID_ALIAS_OUT_PASSWORD` | none | Login to the relay |
| `SID_ALIAS_OUT_TIMEOUT` | `60s` | |
| `SID_ALIAS_HTTP_BIND` | `127.0.0.1:8081` | The API |
| `SID_ALIAS_SMTP_BIND` | `127.0.0.1:2525` | The mail port (`0.0.0.0:25` on a host; compose maps 25 to 2525) |
| `SID_ALIAS_DATA_DIR` | `./data` | Holds `alias.db` |
| `SID_ALIAS_HOSTNAME` | the domain | The name in the SMTP greeting and in `Received` lines: the mail host |
| `SID_ALIAS_SMTP_TLS_CERT`, `SID_ALIAS_SMTP_TLS_KEY` | none | PEM files; set both to offer `STARTTLS`. A file that cannot be read stops the start |
| `SID_ALIAS_NOTIFY_FROM` | `no-reply@<domain>` | Sender of confirmation messages (must be allowed at the relay) |
| `SID_ALIAS_OPERATOR_EMAIL` | none | Where `postmaster@` and `abuse@` go; without it those addresses are refused |
| `SID_ALIAS_ADMIN_TOKEN` | none | 24+ characters; turns the `/admin` endpoints on |
| `SID_ALIAS_MAX_MESSAGE` | `25MiB` | |
| `SID_ALIAS_MAX_ALIASES` | `50` | Live aliases per account |
| `SID_ALIAS_RATE_ALIAS`, `_RATE_ACCOUNT` | `60`, `300` | Messages per hour |
| `SID_ALIAS_RATE_CREATE`, `_RATE_API` | `30` an hour, `120` a minute | Per account |
| `SID_ALIAS_RATE_CONNECT`, `_RATE_UNKNOWN` | `30` a minute, `20` an hour | Per client address: connections, refused recipients |
| `SID_ALIAS_MAX_CONNECTIONS_PER_ADDRESS` | `20` | SMTP connections one client address may have open at once |
| `SID_ALIAS_RATE_CONFIRM` | `300` | Confirmation messages an hour, all accounts together |
| `SID_ALIAS_TRUST_PROXY_HOPS` | `0` | Reverse proxies in front of the HTTP API (Caddy: `1`) |
| `SID_ALIAS_MAX_CONNECTIONS` | `200` | Open SMTP connections; a message is held in memory while it is received, so at most 16 are received at once |
| `SID_ALIAS_IDLE_TIMEOUT`, `_DATA_TIMEOUT` | `120s`, `600s` | A silent SMTP client; one whole `DATA` |
| `SID_ALIAS_REWRITE_FROM`, `_REPLIES`, `_STRIP_TRACKING` | `true` | See section 1 |
| `SID_ALIAS_BLOCKLIST` | none | The operator's sender block list |
| `SID_ALIAS_COMPLAINT_LIMIT`, `_BOUNCE_LIMIT` | `1`, `5` | Switch an alias off after this many complaints, or bounces in a day |
| `SID_LOG`, `SID_LOG_FORMAT` | `info`, text | `json` for one object a line |

A wrong value stops the start with the variable's name (never its value).

**Backups.** The database (`data/alias.db`, with `-wal` and `-shm`) and the key. Back them up separately. Without the database people make aliases again; without the key the stored addresses cannot be read.

## 7. What the browser does with it (for the client agent)

1. Get an access token with scope `alias` from the account service (the same session as sync). Refresh it as for sync; this service checks signature, expiry and scope only.
2. `GET /v1/aliases`. If `address.state` is `none`, ask for the person's real address (explain it is used to forward, stored encrypted, and that the confirmation message comes from `no-reply@<domain>`), `PUT /v1/address`, show "Check your mail", poll `GET /v1/address` while the dialog is open, and offer **Send again** (`/resend`).
3. On a sign-up form: `POST /v1/aliases` with the site's name as the label, fill the address, remember nothing locally except the id (the list is the source of truth; show counters from it).
4. Settings > Privacy > Email aliases: the list with label, address (copy), switch, counters (forwarded, blocked, last mail), delete (ask first: "mail to this address will bounce"), the sender block list per alias.
5. Before the account is deleted: `DELETE /v1/account`.
6. Words for the person (English; Korean in the browser's own tables): "Aliases forward to your real address. Tracking pixels are removed from the mail. Replies go back through the alias." Do **not** claim that mail is private from the outbound relay, from the server's operator while it passes through, or from the recipient's provider.
7. Treat every non-2xx as "try later" except `409 alias_limit` and `400` family, which have a message to show.

## 8. Limits of what was checked

- The whole path is covered by tests that run the service in process on real sockets: an SMTP client plays the sending server, a recording relay (and, in one test, a second SMTP server driven through the real `lettre` sender) takes the mail. They cover the confirmation flow, forwarding, refusals at `RCPT`, limits, replies and the leak check, bounces, complaints, block lists, tracking pixels in plain, quoted-printable and base64 parts, header injection, smuggling-shaped data, STARTTLS and its injection case, shutdown.
- Never run against Amazon SES, SendGrid, Gmail, Outlook or a real MX/DNS, nor from a real browser. DKIM alignment, SES feedback forwarding and ARF reports are described from the providers' documentation. Test with a throwaway domain before pointing real people at it (send to a Gmail and an Outlook address, check `Authentication-Results` in the received headers, use a mail-test service for score).
- Mail with unusual structure (nested `message/rfc822`, S/MIME, PGP/MIME) is forwarded; only plain HTML parts are touched by pixel removal, and signed messages are not detected: a signed message loses its pixel only when it has one, and then its signature breaks (it is already invalid after the `From` rewrite).
- Windows and Linux: the service is portable Rust; only macOS was built here.
