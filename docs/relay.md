# IP-protection relay

`sid-relay` (crate `crates/relay`) is a forward proxy for Sid. A signed-in person's browser sends the
traffic for the sites they chose to protect through it, and those sites see the relay's address
instead of the person's.

It is small on purpose: an authenticated HTTP proxy that does `CONNECT` tunnels and plain `http://`
forwarding, refuses to reach anything private, limits what one account can use, and keeps no record
of who went where. This page says what that does and does not protect. Read "What it protects" before
promising anything to a user.

## What it protects, and what it does not

| Who or what | What it learns |
|---|---|
| A site reached through the relay | The relay's address. Not the person's address. |
| The person's network (Wi-Fi, ISP, employer) | That the person talks to the relay, when, and how much. Not which sites: the destination is inside the TLS connection to the relay. |
| A network watcher between the relay and a site | The site, as always, and the relay's address. Not the person. |
| **The relay's operator** | **The person's address and the destination of every request while it is open, and the account while the request is handled.** |

The last row is the whole threat model of a single hop. A relay has to see where you come from to
answer you and where you go to take you there. The code does not write either down (no connection log,
no destination in any log line, a test checks this), but a user cannot verify that. They have to trust
the operator, and the operator's hosting provider, whose network logs this software cannot see or
stop. Do not describe the relay as anonymous. It hides an address from the sites; it moves the trust
to the operator.

More things it does not hide:

- **What the relay can read.** For `https://` it sees the host and port in the `CONNECT` line, the
  start of the TLS handshake inside the tunnel (which names the site again, unless the site uses
  Encrypted Client Hello) and the size and timing of the traffic. It does not see the page. For a
  plain `http://` request it sees everything, as does anyone between it and the site.
- **Names.** The relay looks names up itself, so it sees every name.
- **Who the account is.** The access token names the account. The relay reads it to apply limits and
  keeps it only in memory, but while a request is being handled, address, account and destination are
  all in one process. A changed relay could log all three, and a user cannot tell.
- **Timing and volume.** Someone who can watch both the person and the site can match the two by size
  and timing. A relay does not defeat that.
- **Everything else a browser gives away.** Cookies, logins (a site you sign in to knows who you are
  at any address), fingerprints, WebRTC (the client forces proxy-only candidates), DNS outside the
  relay (the client must send every name of a protected domain through it), IPv6 that bypasses the
  proxy rules. The relay changes one thing: the address.
- **Sites that block relays.** Many sites treat data-centre addresses as suspicious. Expect captchas
  and some refusals, and a location that is the relay's, not the person's.

## How a client uses it

The relay speaks HTTP/1.1 to its clients, over TLS (recommended, and required on any network you do
not own) or plain TCP.

### Logging in

Every request carries `Proxy-Authorization`. Two forms are accepted:

- `Bearer <access token>`: the protocol. The token is the one the account service signs (scope
  `relay`, 15 minutes, see `crates/token`).
- `Basic base64(user:token)`: the token is the password (or the user name when the password is empty).
  Chromium and the proxy relay inside Sid can log in to a proxy with Basic only, so this form is how
  they get in.

The token is checked once, when the tunnel is set up. A tunnel keeps running after its token expires
(a page that is open for an hour must not break at minute 15); `SID_RELAY_MAX_LIFETIME` bounds it.
Any failure of the login (no header, wrong scheme, not a token, forged, expired) gets the same
`407` with the same body, so an answer says nothing about why. A genuine token that is for another
service (scope `sync` and so on) gets `403 wrong_scope`.

### Requests

```
CONNECT example.com:443 HTTP/1.1
Host: example.com:443
Proxy-Authorization: Bearer v1.eyJ...
```

The answer is `HTTP/1.1 200 Connection Established` and an empty line. After it the connection is a tunnel: bytes go both ways until either side closes. Bytes that
the client sent right behind its request head are not lost.

A request with an absolute `http://` URL is forwarded once: `GET http://example.com/a HTTP/1.1`. The
relay rewrites the request line to the normal form, sets `Host` from the URL, removes hop-by-hop
headers and every `Proxy-*`, `Forwarded`, `Via`, `X-Forwarded-*`, `X-Real-IP`, `X-Client-IP`,
`True-Client-IP`, `CF-Connecting-IP` and `Client-IP` header, adds nothing, and asks the origin to close
after its answer (`Connection: close`). One request per connection, and the relay does not trust the
origin to end it: an origin that answers keep-alive and says nothing more would otherwise make a browser
(which keeps its sockets to a proxy for reuse) send its next request down the same socket, with its
proxy login and cookies and for another site, and the origin would read it. So the relay reads the
origin's answer itself:

- Its final head is rewritten: `Connection`, `Keep-Alive`, `Proxy-Connection`, `Upgrade`, every header
  that `Connection` names, and `Proxy-Authenticate` / `Proxy-Authentication-Info` (an origin must not
  make the browser ask for the relay's login) are removed, and `Connection: close` is added. The
  browser therefore does not reuse the socket.
- Interim answers (`100 Continue`, `103 Early Hints`) are passed on as they are.
- `101`, a `407` from an origin, and a head that is not HTTP, is over 16 KiB, has over 64 headers, or
  never comes, are answered with a `502`.
- Once the final head has gone to the client, the direction from the client to the origin is shut:
  what the client sends after that is read and thrown away, never forwarded, and the exchange ends
  when the client closes. Until then the request body is passed on as it comes (uploads, and what
  follows `Expect: 100-continue`). An origin that answers before it has read a whole upload therefore
  cuts the rest of the upload off, which is what an early answer means.

A request that wants `Upgrade` is refused (WebSockets reach a site with `CONNECT`).

Everything else is turned away: a request for a path on the relay itself (`400 not_a_proxy_request`),
other schemes (`405`), a head over 16 KiB (`431`), a head that never completes (`408`).

### Answers

The body of every refusal is a short code and a newline (`text/plain`); the connection is closed.

| Status | Codes | Meaning |
|---|---|---|
| 200 | | The tunnel is open (CONNECT), or the forwarded answer follows. |
| 400 | `bad_request`, `bad_host`, `bad_port`, `missing_port`, `not_a_proxy_request`, `upgrade_not_supported`, `bad_uri` | The request is not one the relay understands. |
| 403 | `wrong_scope`, `address_not_allowed`, `name_not_allowed`, `port_not_allowed`, `destination_denied`, `refused_by_egress` | A real token, a refused destination. |
| 405 | `method_not_allowed` | Not CONNECT and not an `http://` URL. |
| 407 | `proxy_authentication_required` | Login missing or not good. `Proxy-Authenticate` offers `Bearer` and `Basic`. |
| 408 | `request_timeout` | The head did not arrive in time. |
| 429 | `too_many_tunnels`, `daily_limit_reached` | An account limit. `Retry-After` says when. (A source with too many connections that have not logged in gets a bare `429`, no body.) |
| 431 | `request_header_fields_too_large` | Head over 16 KiB or over 64 headers. |
| 502 | `unreachable`, `name_not_found`, `egress_unreachable`, `egress_rejected_credentials`, `bad_origin_response`, `origin_switching_protocols`, `origin_asked_for_proxy_login`, `origin_gave_no_answer` | The destination (or the next relay) could not be reached, or its answer to a plain request cannot be passed on. |
| 503 | `relay_busy`, `egress_busy` | The relay is full: no tunnel, or no name look-up, or (bare `503`) no pre-login place left. `Retry-After`. |
| 504 | `connect_timeout` | The destination did not answer. |

### Choosing what goes through it (PAC)

The client decides which domains are protected; the relay carries what it is given. A proxy
auto-config for Chromium that sends the protected domains to the relay over TLS and everything else
directly:

```js
function FindProxyForURL(url, host) {
  var protectedDomains = ["tracker-heavy.example", "news.example.org"];
  for (var i = 0; i < protectedDomains.length; i++) {
    var d = protectedDomains[i];
    if (host === d || dnsDomainIs(host, "." + d)) {
      return "HTTPS relay.example.com:8443";   // TLS to the relay, then CONNECT inside
    }
  }
  return "DIRECT";
}
```

Chromium cannot send a `Bearer` header to a proxy. The client (written by a later agent, not part of
this repository) has two ways to log in. Both end in the Basic form above, with the current access
token as the password:

1. Through the local proxy relay Sid already has (`crates/proxy-relay` in the browser's repository):
   the PAC returns `SOCKS5 127.0.0.1:<port>`, and the local relay opens an HTTPS upstream to the Sid relay
   (`Kind::Https`, user `sid`, the access token as password). The token lasts 15 minutes; the client
   refreshes it and hands the new one to the local relay, which swaps its upstream in place. This keeps
   the token out of Chromium.
2. Through CEF's proxy credential callback (`GetAuthCredentials`), answering the relay's `407` with
   user `sid` and the token.

The relay speaks HTTP/1.1 only (ALPN `http/1.1`). Chromium offers HTTP/2 first and then falls back;
a client that offers only `h2` is refused at the TLS handshake.

## What the relay refuses to reach

A proxy that connects wherever it is told is a way into the operator's network. The rules live in
`src/target.rs` and are the most tested code in the crate.

1. **Strict spelling.** The target must be a DNS name (letters, digits, hyphens, dots; labels of 1 to
   63 characters; at most 253 in all; a name with at least one dot; the last label not all digits;
   international names only as `xn--` punycode; one trailing dot is dropped), a dotted-quad IPv4
   address written in full without leading zeros, or an IPv6 address in brackets. Every other way to
   write an address is refused as malformed, because a resolver might turn it into one behind the
   author's back: `0x7f.1`, `2130706433`, `127.1`, `0177.0.0.1`, `0x7f.0x0.0x0.0x1`, `1.2.3`.
2. **Ports.** Only `SID_RELAY_ALLOWED_PORTS` (default 80 and 443). Ports 25, 465, 587 and 2525 are never
   allowed: the relay refuses to start if they are listed. A relay that reaches mail ports is a spam
   cannon with its operator's address on it.
3. **Names that mean something only inside a network** (`localhost`, `*.localhost`, `*.local`,
   `*.internal`, `*.lan`, `*.home.arpa`, `*.localdomain`, `*.intranet`, `*.corp`, `*.home`, `*.private`,
   and any name without a dot) are refused.
4. **The look-up is done by the relay, and its answer is judged.** (The system resolver blocks its
   thread until it answers, and a timeout cannot stop that. So at most 128 look-ups run at once, each
   on its own blocking thread that holds its place until the resolver really returns; a name that
   arrives when all 128 are busy gets `503 relay_busy`.) Every address the name resolves to
   that is not globally routable is dropped, and the relay connects only to what is left, using those
   very addresses (the name is never looked up a second time, so a name that answers differently on
   the second ask gains nothing). If nothing is left the answer is `403 address_not_allowed`. An
   address written in the request goes through the same judgement.

   Refused ranges: IPv4 `0.0.0.0/8`, `10/8`, `100.64/10` (carrier-grade NAT, which holds some clouds'
   metadata at `100.100.100.200`), `127/8`, `169.254/16` (the cloud metadata service at
   `169.254.169.254`), `172.16/12`, `192.0.0.0/24`, `192.0.2.0/24`, `192.88.99.0/24`, `192.168/16`,
   `198.18/15`, `198.51.100.0/24`, `203.0.113.0/24`, the single address `168.63.129.16` (Azure's
   host agent, "WireServer", which answers on port 80 at a public address and behaves like a metadata
   service), and everything from `224.0.0.0` up (multicast, reserved, broadcast). IPv6: everything outside `2000::/3` (so `::`, `::1`, unique local `fc00::/7`
   with `fd00:ec2::254`, link-local `fe80::/10`, site-local, multicast `ff00::/8`, the old
   IPv4-compatible forms, discard-only `100::/64`), then inside it `2001::/23` (Teredo, benchmarking,
   protocol assignments), `2001:db8::/32` and `3fff::/20` (documentation). IPv4-mapped
   (`::ffff:a.b.c.d`), IPv4-translated, NAT64 `64:ff9b::/96` and 6to4 `2002::/16` addresses are
   judged by the IPv4 address inside them.
5. **The operator's denylist** (below). It judges addresses too after a look-up, and sees through
   IPv4-mapped, NAT64 and 6to4 spellings of a listed IPv4 address.

The only way to switch the address rules off is a field in the library's `Config` that tests set in
code. No environment variable or file can reach it.

When chained to an upstream relay (see "Two hops"), this hop does the spelling, port, name, literal
address and denylist checks but does not look the name up: the egress does, and judges the addresses.

## Limits

All in memory. A restart forgets them, which also means a restart gives everyone a fresh daily amount.

| Limit | Default | When it is reached |
|---|---|---|
| Open tunnels per account | 64 | `429 too_many_tunnels` |
| Open tunnels in all | 20 000 | `503 relay_busy` |
| Connections that have not logged in yet, in all | 2 000 | A bare `503`. Not counted against the tunnels. |
| ... from one source address | 32 | A bare `429`. The relay holds only a keyed hash of the address, and only while the source has such a connection open. |
| Bandwidth per account, both directions, all its tunnels together | 8 MiB/s | The tunnels slow down (they wait, nothing is dropped). |
| Bytes per account per day (24 hours from the first byte) | 20 GiB | The tunnel in use is ended; new ones get `429 daily_limit_reached`. |
| Time to send a request head (and to finish a TLS handshake) | 5 s | `408` |
| Time to look a name up | 10 s | `502 name_not_found` |
| Time to connect to the destination | 10 s | `504 connect_timeout` |
| A tunnel with no byte either way | 5 min | The tunnel is closed. |
| A tunnel's whole life | 2 h | The tunnel is closed. |

An account is the token's `sub`. A relay chained in front of this one (a peer) has no per-account limits,
only the total.

## Two hops

`SID_RELAY_UPSTREAM` turns a relay into an ingress: after its own checks it opens each connection through
another relay (the egress) with `CONNECT`, presenting a peer secret. The egress is an ordinary relay
that lists the same secret in `SID_RELAY_PEER_SECRETS`.

```
person --TLS--> ingress (tokens, limits, account) --https:// upstream--> egress (judges addresses, connects) --> site
```

The peer secret and every destination go to the egress, so the link must be TLS (`https://` upstream,
checked against the public roots). A plain upstream (`host:port` or `http://`) is accepted only when
the host is on this machine or a private network (loopback, RFC 1918, unique-local, link-local,
100.64/10 as overlay networks use, `localhost`, a name with no dot such as a container's service name,
`*.internal` and the like). Anything else stops the relay at start-up, naming `SID_RELAY_UPSTREAM`,
unless `SID_RELAY_UPSTREAM_INSECURE=true` says the owner knows that link is private and encrypted some
other way.

What each party sees, in this implementation:

| Party | Person's address | Account | Destination |
|---|---|---|---|
| Ingress | yes | yes (in memory) | yes (it sends the `CONNECT host:port` on) |
| Egress | no (only the ingress's) | no (only the peer secret) | yes |
| Site | no | no | yes |

Be honest about what this buys. It separates the egress, which can be a cheap, replaceable fleet whose
addresses sites see, from the ingress, which holds the accounts. A complaint, a seizure or a breach at
an egress host reveals destinations and an ingress address, not people. It does **not** hide the
destination from the ingress operator, and the ingress operator still knows who connects to what. If one
party runs both hops, nothing is gained against that party.

### What would make it unlinkable (not built)

Two changes, both large:

1. **Blind tokens.** Today the egress (and the ingress) learn the account from the token. With Privacy
   Pass (RFC 9576 architecture, RFC 9577 HTTP authentication scheme, RFC 9578 issuance protocols) the
   account service would act as issuer: a signed-in client asks for a batch of tokens, the issuer
   signs them *blindly* (RSA blind signatures, or a VOPRF), and the client later spends one token per
   tunnel. The relay checks the issuer's signature and remembers the spent tokens so none is used
   twice, and learns only that the holder had a valid account, not which. The issuer learns who asked
   for tokens, not where they were spent. It needs batch issuance with its own per-account budget, key
   rotation, a spent-token store in the relay and a new client.
2. **A tunnel the client builds through both hops.** The client asks the ingress for a tunnel to the
   *egress* only, runs TLS to the egress inside it, and asks the egress for the destination there. The
   ingress then sees the person and the egress and nothing else. The egress sees the ingress and the
   destination and no person. (A relay would need a mode that allows only its upstream as destination.
   That is a small addition to `proxy.rs`, and it is not built.)

Even then, an observer of both hops can match traffic by timing. And the two hops must belong to
different, non-colluding operators for any of this to mean something.

## Configuration

Everything is an environment variable. `NAME_FILE=/path` stands for `NAME` with the file's text (for
Docker and Kubernetes secrets). A value that is wrong stops the relay at start-up with a message that
names the variable and never its value.

| Variable | Default | Meaning |
|---|---|---|
| `SID_TOKEN_PUBLIC_KEY` | required | Base64 of the account service's Ed25519 public key (`sid-server keygen` prints it). |
| `SID_RELAY_BIND` | `127.0.0.1:3128` | The plain TCP proxy listener. |
| `SID_RELAY_TLS_BIND` | off | A second proxy listener with TLS, for example `0.0.0.0:8443`. Needs the next two. |
| `SID_RELAY_TLS_CERT`, `SID_RELAY_TLS_KEY` | | PEM files: the certificate chain and the private key. |
| `SID_RELAY_TLS_RELOAD` | `5m` | How often the two files are looked at for a new modification time (at least `1s`). |
| `SID_RELAY_HTTP_BIND` | `127.0.0.1:8083` | The operator listener (`/healthz`, `/metrics`, `/abuse`). |
| `SID_RELAY_METRICS_TOKEN` | unset | Bearer token for `/metrics`. Unset: only a loopback peer that came through no proxy may read it (a request with `X-Forwarded-For`, `Forwarded`, `Via` or `X-Real-IP` is refused). |
| `SID_RELAY_ALLOWED_PORTS` | `80,443` | Destination ports. Mail ports are refused at start-up. |
| `SID_RELAY_MAX_CONNS_PER_ACCOUNT` | `64` | Open tunnels per account. |
| `SID_RELAY_MAX_CONNS_TOTAL` | `20000` | Open tunnels in all. |
| `SID_RELAY_MAX_PREAUTH` | `2000` | Connections that have not logged in yet, in all. They are not counted against the tunnels. |
| `SID_RELAY_MAX_PREAUTH_PER_ADDRESS` | `32` | ... from one source address (the TCP peer: the proxy ports have no proxy in front). |
| `SID_RELAY_RATE_BPS_PER_ACCOUNT` | `8MiB` | Bytes per second per account. `0` is no limit. |
| `SID_RELAY_DAILY_BYTES_PER_ACCOUNT` | `20GiB` | Bytes per account per 24 hours. `0` is no limit. |
| `SID_RELAY_CONNECT_TIMEOUT` | `10s` | Name look-up plus connect (also the budget for the upstream). |
| `SID_RELAY_HEADER_TIMEOUT` | `5s` | The request head, and a TLS handshake. Must not be 0 (nor the connect, idle and lifetime clocks). |
| `SID_RELAY_IDLE_TIMEOUT` | `5m` | A tunnel with no byte either way. |
| `SID_RELAY_MAX_LIFETIME` | `2h` | A tunnel's whole life. |
| `SID_RELAY_DRAIN` | `30s` | After SIGTERM, how long open tunnels may run. |
| `SID_RELAY_DENYLIST` | unset | Path of the denylist file. |
| `SID_RELAY_DENYLIST_RELOAD` | `30s` | How often the denylist's modification time is looked at (at least `1s`). |
| `SID_RELAY_ABUSE_LOG` | `./data/abuse.jsonl` | Where abuse reports are appended. |
| `SID_RELAY_TRUST_PROXY_HOPS` | `0` | Reverse proxies in front of the operator listener (Caddy or HAProxy: `1`). Used for the abuse rate limit: every `X-Forwarded-For` line is joined, and the entry that many places from the right is the client. |
| `SID_RELAY_PEER_SECRETS` | unset | Comma-separated secrets (each at least 24 characters; 32 random bytes as hex) that a chained ingress presents. |
| `SID_RELAY_UPSTREAM` | unset | `host:port`, `http://host:port` or `https://host:port`: send everything through that relay. |
| `SID_RELAY_UPSTREAM_TOKEN` | unset | The peer secret to present there. |
| `SID_RELAY_UPSTREAM_INSECURE` | `false` | Allow a plain upstream on another network (see "Two hops"). |
| `SID_LOG`, `SID_LOG_FORMAT` | `info`, text | Log filter; `json` for one object per line. |

## Deployment

**Ports.** Three, each for a different audience:

- The TLS proxy port (`SID_RELAY_TLS_BIND`, for example `0.0.0.0:8443`) is the one clients use. Public.
- The plain proxy port (`SID_RELAY_BIND`, default `127.0.0.1:3128`) carries the token and every
  destination in the clear. Keep it on the loopback or a private network behind something that ends
  TLS, or switch it off in the firewall. Never expose it.
- The operator port (`SID_RELAY_HTTP_BIND`, default `127.0.0.1:8083`) is for the web server in front:
  publish `/abuse` and `/healthz` through it, never `/metrics` (or set `SID_RELAY_METRICS_TOKEN`).

**Why not 443?** Caddy (or whatever serves the Sid web sites) owns 443 on the host, and an HTTPS proxy
and a web site cannot share a port without routing by TLS server name (Caddy's layer 4 plugin can; this
repository does not assume it). Use 8443, or give the relay its own address and bind it to 443 there.
Some networks block unusual ports: a second address on 443 is the fix.

**Certificates.** The relay needs a certificate for its host name that browsers' roots trust (the
client checks it against the public roots). Two ways:

- *Caddy.* Add a site block for the relay's host name so that Caddy obtains the certificate, and mount
  Caddy's data volume read-only into the relay. The files are at
  `/data/caddy/certificates/acme-v02.api.letsencrypt.org-directory/relay.example.com/relay.example.com.crt`
  and `.key`. Point `SID_RELAY_TLS_CERT` and `SID_RELAY_TLS_KEY` at them. The relay reloads them
  within `SID_RELAY_TLS_RELOAD` of a renewal; a file that does not load leaves the old certificate
  in use. The key file must be readable by the user the relay runs as.
- *certbot.* Point at `/etc/letsencrypt/live/<name>/fullchain.pem` and `privkey.pem`.

**Sizing.** A tunnel is two sockets and two 16 KiB buffers. 20 000 tunnels are about 40 000 file
descriptors, and the pre-login budget (2 000) adds as many again: raise the limit (`ulimit -n`, or `ulimits` in compose) to at least 65 536 and the connection
cap to what the host can carry. Because the relay logs no addresses, per-address protection against
floods (connection limits, SYN cookies, DDoS filtering) belongs to the firewall and the network in
front of it.

**Running two.** State is per process (limits, daily amounts). Two relays behind a load balancer each
count separately, so an account gets each relay's allowance. Prefer one address per relay in the PAC or
accept the doubling.

## Abuse

A relay hands out a clean address to anyone with an account, so it will be reported. Plan for that
before it is public.

- **The endpoint.** `POST /abuse` (public, through the web server) takes JSON
  `{"contact": "...", "message": "...", "when": "...", "destination": "..."}`; only `message` is
  required. Bodies over 8 KiB are refused (413), five reports per address per hour (the limiter holds a
  keyed hash of the address, and only for the hour), 100 per hour in all. Each report becomes one line
  of JSON in `SID_RELAY_ABUSE_LOG` (mode 0600, capped at 16 MiB, then new reports get 503). Nothing
  about the sender is stored.
- **What the operator can do with a report.** The relay keeps no record of who connected where, so a
  report **cannot be traced to an account**. That is the price of keeping no logs, and it is a choice
  the owner should make knowingly: a service that can never name the account behind an abuse report
  has few ways to stop that account. The levers are:
  1. *The denylist.* Add the reported site (`site.example`, `*.site.example`, or its address range) to the
     file named by `SID_RELAY_DENYLIST`. The relay reads it again within `SID_RELAY_DENYLIST_RELOAD`;
     no restart. Everyone is then kept away from that site, which is what the site that reported
     wanted.
  2. *The limits.* Lower `SID_RELAY_MAX_CONNS_PER_ACCOUNT`, `SID_RELAY_RATE_BPS_PER_ACCOUNT` and
     `SID_RELAY_DAILY_BYTES_PER_ACCOUNT`, which make a flood or a scan from one account slow.
  3. *Revoking accounts at the account service,* which needs another way to learn who the abuser is.
- **A hosting provider's complaint.** Say what the service is (an authenticated forward proxy for a
  browser's privacy feature, accounts required, ports 80 and 443 only, mail ports closed, private
  ranges closed), say the denylist now blocks the reported destination, and say the operator keeps no
  connection log, so the reported time and address cannot be mapped to a person. Keep the complaint and
  your answer. If the complaints are about one kind of thing (credential stuffing, scraping), tighten the
  limits above rather than waiting for them to repeat.

Denylist file format:

```text
# one entry per line; # starts a comment
victim.example.org        # exactly this name
*.victim.example.net      # this name and everything below it
198.51.100.0/24           # an address range, IPv4 or IPv6
2001:db8::5               # one address
```

## Operations

- **Health:** `GET /healthz` on the operator port answers `200 ok`. `sid-relay healthcheck` asks the
  relay on this machine the same thing and exits 0 or 1 (for a container `HEALTHCHECK` in an image
  without curl); it reads `SID_RELAY_HTTP_BIND` and needs no other setting.
- **Metrics:** `GET /metrics` (Prometheus text): `sid_relay_tunnels_active`,
  `sid_relay_tunnels_total{result="ok|auth|forbidden|bad_request|error|limit"}`,
  `sid_relay_bytes_total{direction="up|down"}`, `sid_relay_refused_total{reason=...}`,
  `sid_relay_abuse_reports_total`, `sid_relay_build_info`. There is no label with an address, a
  destination or an account.
- **Stopping:** SIGTERM or SIGINT. The relay stops accepting at once (a load balancer's health check on
  the plain port will fail, which is what you want), lets tunnels run for `SID_RELAY_DRAIN`, then closes
  them. The operator server and the certificate watcher stop too.
- **Restarting changes limits.** Open-tunnel counts and daily amounts are memory only; after a restart
  every account starts with a fresh day.
- **Logs** carry events and counts: start, certificate reloaded, denylist loaded (entry count), errors
  of the process itself. They never carry an address, a destination, an account, a token or a report's
  text. `crates/relay/tests/logs.rs` runs every kind of request with all log levels on and fails if
  any of those shows up.

## Known limits

- HTTP/1.1 to clients and to the next relay. No HTTP/2 proxying, no UDP, no QUIC or HTTP/3 (Chromium
  does not use QUIC through an HTTP proxy), no MASQUE (`CONNECT-UDP`).
- WebSockets and other long streams work (they are plain tunnels) up to `SID_RELAY_MAX_LIFETIME`.
- Plain `http://` is one request per connection, enforced by the relay (see "Requests"): the request's
  body is not parsed for its length, so the client-to-origin direction is simply shut when the
  answer's head goes out. A client that half-closes its side after the answer has begun gets the rest of
  the answer cut off; browsers never do.
- The login is checked at set-up only; a revoked account keeps its open tunnels until they end
  (at most `SID_RELAY_MAX_LIFETIME`).
- No per-address protection against floods beyond the pre-login limit (see Sizing), no accounting that
  could attribute abuse.
- The abuse inbox is small and can be filled: a determined sender with about twenty addresses uses up
  the hourly allowance of 100, and the log stops at 16 MiB. Watch `sid_relay_abuse_reports_total` and the
  size of the file; do not treat an empty inbox as a quiet week.
- A relay whose `SID_RELAY_UPSTREAM` points back at itself (or at a relay that points at it) is not
  detected; each hop just spends a tunnel and a connection until the limits are reached.
- Names are resolved with the host's resolver. If that resolver is not the one you want users to depend
  on (for example one that filters), run the relay with the resolver you do want.
