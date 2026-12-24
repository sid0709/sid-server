# Sign in with Google, Apple and Microsoft, end-to-end encrypted

Status: phases 1 to 4 built on 13 December 2026, phase 5 (Microsoft, server and Mac) on 14 December, not deployed. The server and the website (phases 1 and 3) were deployed that day; the Mac app (phase 2, Sid 1.38–1.39) and the iPhone app (phase 4, Sid 1.40.0) are not released. The wire is `protocol.md` section 14 and the threat model `security.md` section 11; this file is the record of why. Section 4.3 changed while it was built (its end says why).

The owner's decision of 13 December: people should be able to create and use a Sid account by signing in with Google, without choosing a password, **and the content they sync must stay end-to-end encrypted**. Microsoft accounts (Outlook.com, Microsoft 365) come after Google on the same design.

Contents: 1 The idea, 2 Words, 3 What each party can and cannot do, 4 Flows, 5 Wire changes, 6 Server changes, 7 Client changes, 8 Provider setup, 9 Moving existing accounts, 10 Phases and tests, 11 Decisions taken and still open.

## 1. The idea

Signing in and holding the keys are separated.

- **Who you are** is proved by an identity provider (Google, later Microsoft) with OpenID Connect. The server learns the provider's stable id for the person and their email address. That is enough to find the account, manage it and sign a device in.
- **The account key (AK)**, which encrypts everything (protocol 3.3), never comes from the provider and never reaches the server in the clear. It is made on the first device and lives in that device's keychain. A new device gets it **from a device that already has it**: the old device seals AK to the new device's public key after the person approves the sign-in on the old device and compares a short code shown on both. With no old device at hand, the **recovery key** shown at sign-up unlocks it, as it does today.

This is the shape of iCloud Keychain, WhatsApp's encrypted backups and 1Password's device approval. A provider that is fooled or compromised can sign someone into the account, but that someone gets no keys: there is nothing on the server they can read.

The password flow of `protocol.md` stays. A password becomes one way among others to unlock AK on a new device (section 4.8).

## 2. Words

| Word | Meaning |
|---|---|
| provider | An OpenID Connect identity provider: `google`, later `microsoft`. |
| identity | One person at one provider: the pair `(iss, sub)` from a verified ID token. Never the email. |
| ID token | The provider's signed JWT naming the identity, for one of Sid's client ids. |
| AK, RK | The account key and the recovery key, as in `protocol.md` 1 and 3.3. |
| enrolled device | A device that holds AK. Only enrolled devices get the `sync` and `inbox` scopes. |
| pending device | A device signed in through a provider that does not hold AK yet. It may ask to join. |
| join request | A pending device's request for AK, with its public key, shown to the enrolled devices. |
| grant | An enrolled device's answer to a join request: AK sealed to the pending device's key. |
| match code | Six digits both devices show for a join request, which the person compares. |
| keyless account | An account made on the website: it has identities but no AK yet. Its first app device makes AK. |

## 3. What each party can and cannot do

| Party | Can | Cannot |
|---|---|---|
| The server, honest | Find the account from an identity, sign devices in, pass join requests and grants along, count and limit. | Read AK, RK, records, tabs sent, or a grant. |
| The server, hostile | Refuse service; delete the account's data; hold back a grant; sign an attacker's device in as pending. | Make a pending device enrolled without a grant from an enrolled device or the recovery key; read a grant; **swap the pending device's key without the codes differing** (4.3). |
| The provider, or someone holding the person's Google account | Sign a device in as pending, and see or manage the account on the website (list and remove devices, delete the account). | Get AK: a join still needs the person's approval on an enrolled device, or the recovery key. |
| Someone who steals the database | What `security.md` 3 lists, plus each account's identities (provider, subject, email). | Anything more: no AK, RK or password material is there for a provider account. |
| The website's code (served by the server) | Sign in with Google and manage the account. | Learn AK: the website never holds or asks for keys under this design, which is stronger than the password sign-up page of 13 December (4.7). |
| A stolen, unlocked, enrolled device | Everything the person can, until it is removed (as today). | Keep reading new data after removal **only if AK is rotated** (section 11, later). |

The one new risk worth naming: whoever controls the person's Google account can **delete** the Sid account from the website. Deletion therefore asks for a fresh provider sign-in (one made for a nonce of the server, so in the last five minutes) and, from phase 3, a confirmation on an enrolled device (section 4.6).

## 4. Flows

### 4.1 Signing in with a provider

1. The client gets an ID token.
   - **Mac app**: the system browser, OAuth 2.0 authorization code with PKCE (RFC 7636) and a loopback redirect `http://127.0.0.1:<port>/` (RFC 8252), with Google's "Desktop app" client. The scopes are `openid email profile`. The app exchanges the code for tokens and keeps only the ID token. Google requires the desktop client's secret in that exchange; it is not secret in an installed app, and it is built in like `SID_GOOGLE_CLIENT_ID` is today (`sid/docs/google-client.md`).
   - **iPhone app**: `ASWebAuthenticationSession`, the same flow with Google's "iOS" client (no secret), redirect `com.googleusercontent.apps.<client id>:/oauth2redirect`.
   - **Website**: Google Identity Services' "Sign in with Google" button returns an ID token to the page. Only the JavaScript origin `https://helpmesid.com` is registered; there is no redirect and no secret.
2. Before it starts, the client asks the server for a nonce (`POST /v1/auth/nonce`, section 5) and passes it to the provider, which copies it into the ID token. This stops an ID token taken from elsewhere being replayed here.
3. The client sends the ID token to the server (`POST /v1/auth/provider`). The server checks it (section 6.2) and answers one of:
   - `account`: the identity belongs to an account. A device that is already enrolled with this id and public key gets its full session back. Any other device is **pending**: its session has the scopes `account` and `join` only.
   - `none`: no account has this identity. The answer carries a **sign-up ticket** that stands for the verified identity for ten minutes, once, so that creating the account (4.2) needs no second sign-in at the provider. The answer says so only to the holder of a valid ID token for that identity, so it does not tell anyone else whether an address has an account.

### 4.2 Creating an account with a provider (in the app)

1. After `none`, the device chooses the account id and makes AK and RK (32 random bytes each), the recovery wrap of AK, its own X25519 key pair and its key proof (protocol 3.6). The wrap names the account id instead of the email (`"sid-ak-recovery-v2" || 0 || account_id`), since a provider account may have no address. The device shows RK once and asks the person to keep it, as sign-up does today.
2. `POST /v1/accounts` with `identity: {ticket}` in place of `email`, `auth_key`, `kdf` and `wrapped_ak`. The account's email is the provider's verified email; it is for showing and for mail, never for finding the account.
3. The server stores the account, the identity, the recovery wrap and its verifier, and an **AK check** (`ak_check = HMAC-SHA256(HKDF(AK, info = "sid ak check v1", 32), "sid-ak-check-v1" || 0x00 || account_id)`), which lets a device that is handed a key tell whether it is the account's (4.3). The device is enrolled and gets a full session.
4. AK is in the session state the library hands the host (`SessionState`), which the host keeps in its keychain, readable only on this device ("this device only", not synced to iCloud). Signing out deletes it there.

### 4.3 Adding a device: join requests and grants

1. A pending device makes a random nonce and posts `POST /v1/join` with a **commitment** to it, `SHA-256("sid-join-commit-v1" || 0 || its public key || nonce)`. There is at most one open request per device; it lives 10 minutes.
2. The server tells the enrolled devices: a `join` event on their event streams (protocol 9) and, for a device that has a push token and no stream, a push with no content and words of its own.
3. The person opens the request on one enrolled device, the **approver**. It shows the asking device's name and platform and when it asked, makes a one-time X25519 key and a nonce, and posts both (`/v1/join/{id}/nonce`). From then on only it may grant this request.
4. The asking device sees them and reveals its nonce (`/v1/join/{id}/reveal`). The approver checks the nonce against the commitment.
5. Both devices show the **match code**: six digits of `SHA-256` over the account id, the request id, both public keys and both nonces (protocol 14.3). The person compares them and approves on the approver, which asks for Touch ID, Face ID or the device password first. The sheet says plainly to deny when the codes differ.
6. The approver posts the grant, `POST /v1/join/{id}/grant`: AK sealed **from its one-time key** to the asking device's key (`info = "sid join v1"`, `aad = "sid-join-v1" || 0 || asking device id || 0 || request id`), and the asking device's key proof, which it can make because it holds AK. The server enrolls the asking device at once with that proof.
7. The asking device takes the grant only if it is sealed from the approver key its own code covered, opens it, checks AK against `ak_check`, and refreshes its session for the full scopes.
8. Denying, withdrawing, or letting the request expire leaves the device pending. Five refused or expired requests in a day stop requests for that account for a day, so a stolen Google account cannot be used to nag the person into approving.

Why the order and the one-time key (found while building phase 1). The first draft made the code from the asking device's key alone. A server that sees that key can make keys of its own until one gives the same six digits, about a million tries, seconds of work. And a server could let an honest ceremony pass and then replace the grant with a key of its own sealed to the asking device's key, which is public. Now the asking device commits before the approver gives its nonce and reveals after, so whatever keys a server puts in between must be chosen before it can know either code (Bluetooth's numeric comparison works the same way); and the grant is sealed from a key the code covers, which the server cannot make.

### 4.4 Unlocking with the recovery key

A pending device with no enrolled device at hand asks for RK, derives `recovery_auth`, and calls `POST /v1/recovery/enroll`. The server checks `recovery_auth` (same verifier and same lockout as login, protocol 3.2 and 4.3) and answers `recovery_wrapped_ak`. The device unwraps AK, checks `ak_check`, sets its key proof and is enrolled. The client then offers a new recovery key (protocol 4.5) because the old one was typed on this device.

Unlike password recovery today, this removes no other device: nothing about the sign-in changed.

### 4.5 Losing every device and the recovery key

Nobody can recover the data, the operator included: that is what end-to-end encryption means. The account itself is not lost. A pending device may **start over**: `POST /v1/account/reset-keys` makes a new AK and RK on the device, and the server deletes every record, inbox message and other device before storing the new recovery wrap and `ak_check`. The person confirms this in the app, with a sentence that says the synced data will be gone, and with a fresh provider sign-in.

### 4.6 Managing the account on the website

- "Sign in with Google" signs the website in as a pending device of platform `web` that never asks to join. Its session has the `account` scope only, lives in the tab (`sessionStorage`) and goes when the tab closes, as the password website session does today.
- It lists devices, removes devices, and links or unlinks providers (4.7).
- Deleting the account needs a sign-in at one of the account's identities made for a nonce of the server, so no older than five minutes (Google's button tokens carry no `auth_time`; the nonce is what proves the sign-in is fresh). Built in phase 1. From phase 3: when the account has an enrolled device that has been seen in the last 30 days, the server also asks that device to confirm (an event like a join request); without such a device, a waiting time of 72 hours applies, during which the person can cancel from any device. This is the one action a stolen Google account could otherwise do at once.

### 4.7 Website sign-up, and linking providers

- **Website sign-up** makes a **keyless account**: `POST /v1/accounts` with an `identity` and no key material. The page says what comes next: open Sid on the Mac or iPhone and sign in with Google. The first app device that signs in to a keyless account makes AK and RK and enrolls itself (4.2, steps 1 and 3, through `POST /v1/account/keys`). Until then there is nothing to sync and nothing to protect.
- This replaces the password sign-up page of 13 December, which runs key code sent by the server. That page can stay for people who want a password, behind "Use email and password instead"; section 11 asks.
- **Linking** a second provider (for example Microsoft after Google) is done while signed in, with a fresh ID token from the new provider: `POST /v1/account/identities`. **Accounts are never linked by matching email addresses.** An email claim is not proof of owning a mailbox at every provider (Microsoft's `email` claim can be set by a tenant administrator), and linking by email would let one provider's account take over another's.
- An account keeps at least one way to sign in: unlinking the last provider of an account that has no password is refused.

### 4.8 Accounts with a password

Nothing changes for them. In addition:

- They can link Google, then sign in with either.
- A device signed in through Google that is pending can also unlock with the password: the client asks for it, runs prelogin and the derivation of protocol 3.1, and calls `POST /v1/sessions` as today, which returns `wrapped_ak`. So for these accounts the password is one more unlock method, beside a join and the recovery key.
- A provider account can add a password later (`POST /v1/account/password` with no old `auth_key` but a fresh ID token), for people who want to sign in somewhere a browser sign-in is awkward.

### 4.9 Sign in with Apple

Added on 13 December 2026 by the owner's decision: App Review guideline 4.8 asks an iPhone app whose account can be made with Google to offer a login that can keep the email private, and Sid's own email and password cannot. Apple is a provider like Google (4.1–4.8): an ID token for a nonce of this server, the same join requests, the same keys. What differs:

- **Who it is for.** The iPhone app first (`ASAuthorizationAppleIDProvider`, the token's audience is the app's bundle id `org.sid.browser`, listed in `SID_OIDC_APPLE_CLIENT_IDS`). The website and the Mac would need a Services ID and a web sign-in; later.
- **The address** may be a private relay (`…@privaterelay.appleid.com`). It names the account like any verified address; it is not joined to an account that has the person's real address (4.7).
- **Tokens to revoke.** Apple asks that deleting an account made with Sign in with Apple revokes its tokens (its REST API). The app sends Apple's authorization code beside the ID token (`"code"`, protocol 14.6); the server trades it for a refresh token with a client secret it signs (ES256) with Sid's Sign in with Apple key, keeps that token with the identity (`provider_tokens`, nothing else uses it), and revokes it in the background when the identity is unlinked or its account is deleted, whichever way (in the app, a confirmed deletion, a scheduled one). A newer token replaces an older one, which is revoked. Without the key (`SID_APPLE_TEAM_ID`, `SID_APPLE_KEY_ID`, `SID_APPLE_KEY_FILE`) sign-in works and nothing is traded or revoked; the key is the Account Holder's to make (Certificates, Identifiers & Profiles > Keys, Sign in with Apple, primary App ID `org.sid.browser`).
- **Deleting in the app** an account made with Apple proves the person with a fresh Sign in with Apple, whose code gives a token that is revoked with the rest.

### 4.10 Sign in with Apple's notifications

Apple tells the server when a person changes how Sid may use their Apple Account, by posting a signed notification to the endpoint registered on the App ID (Certificates, Identifiers & Profiles > Identifiers > `org.sid.browser` > Sign in with Apple > Configure > Server-to-Server Notification Endpoint): `https://helpmesid.com/v1/auth/apple/notifications` (protocol 14.7). Since 1 January 2026 Apple requires the endpoint of developers based in the Republic of Korea, and the form will not save without it.

- **Stopping or deleting.** `consent-revoked` (the person chose Stop Using Apple Account for Sid in their Apple settings) and `account-deleted` (they asked Apple to delete their Apple Account) end Apple's tokens; the server forgets the one it kept. When the account has another way in, a password or another identity, the Apple identity is unlinked, as unlinking in the app would. When Apple is its only way in, the identity stays so that the person is not locked out of their account and its end-to-end encrypted data: the address Apple gave is dropped, and signing in with Apple again (after `consent-revoked`; the subject stays the same for the team) reaches the account. Sessions are left alone: the person's devices hold the account key, and deleting the account stays the person's choice (4.6).
- **Hide My Email forwarding.** `email-enabled` and `email-disabled` are logged only: Sid's mail goes to the account's address, which the person chose and can change.
- **Replays.** The notification is checked like an ID token (Apple's keys, issuer, audience; issued at most 30 days ago, no nonce). An event older than the identity it names (with a minute's leeway) changes nothing, so an old notification cannot unlink Apple again after the person linked it anew; the rest is idempotent.

### 4.11 Sign in with Microsoft

Added on 14 December 2026 by the owner's decision ("Continue with Microsoft, completely the same as Google"): Microsoft is a provider like Google (4.1–4.8), on the server and the Mac first; the iPhone and the website follow. The owner chose personal Microsoft accounts **and** work or school accounts of any organization (Entra ID "multitenant and personal"). What differs:

- **Whose token.** One app registration serves every client; its application (client) id is the audience (`SID_OIDC_MICROSOFT_CLIENT_IDS`). A token comes from the person's own tenant: personal accounts from `9188040d-6c67-4c5b-b112-36a304b66dad`, work or school accounts from their organization's. The issuer must be that tenant's (`https://login.microsoftonline.com/{tid}/v2.0`), as Microsoft asks of apps open to every tenant; the keys are `common`'s.
- **Who the person is.** `oid` within `tid`, which is the same for all clients of the registration; `sub` is not used, since it differs between registrations.
- **The address.** Kept for personal accounts, whose address Microsoft verified, and for work or school accounts only when the token's optional claim `xms_edov` says the organization owns the address's domain: an organization can write any address into its accounts. A Microsoft account without one makes a Sid account without an address, which works like any other; accounts are never joined by address either way (4.7).
- **The Mac** signs in with Microsoft's page in a Sid tab, as with Google (OAuth 2.0 with PKCE and a loopback redirect `http://localhost:{port}/callback`, a public client: no secret), and asks for `openid email profile User.Read`. `User.Read` lets the Mac fetch the person's Microsoft photo from Microsoft Graph once, right after the sign-in, for the profile picture; the access token is dropped then, and the photo never reaches the server except inside the end-to-end encrypted settings sync.
- **Organizations** whose administrators allow users to consent only to apps of verified publishers ask an administrator to approve Sid first; personal accounts are not affected. Publisher verification (a Microsoft AI Cloud Partner Program account) removes that step.

### 4.12 Key copies: signing in without approval

Decided by the owner on 24 December 2026: signing in should be enough on a new device, as it is in other browsers, with approval from another device as the advanced choice. The server therefore may keep a copy of AK (`protocol.md` 14.9), sealed under a key made from its token seed, which is neither in the database nor in its backups.

- **With a copy** ("End-to-end encryption" off), a device that signs in takes it and syncs. Whoever can sign in can then read the content: the person, but also someone holding their provider account, and the operator of the server, who holds the seed.
- **Without one** (end-to-end encryption on), everything is as in 4.3 to 4.5: a new device needs a device that holds AK, or the recovery key, and nobody else can read the content.
- **Who turns it off.** Only the person: by answering "Yes" to sync on the device that just made the account, after it says the server will keep a copy, or with the switch in Settings on a device that holds the key. An account made before this keeps no copy until its owner turns end-to-end encryption off. Nothing uploads a copy on its own.
- **Turning it on again** drops the copy. The key stays the same: what was synced while the server held a copy was readable by it then. Making a new key and encrypting everything again is the later "Reset encryption" of section 11.

## 5. Wire changes

All are additions to `/v1` (protocol 2): new endpoints, new fields, one new scope. The full wire is `protocol.md` section 14. In short: `POST /v1/auth/nonce`, `POST /v1/auth/provider` (a session, or a sign-up ticket), `POST /v1/accounts` with `identity: {ticket}`, `POST /v1/account/keys`, the join calls (`/v1/join`, `/v1/join/{id}` with `?wait&after`, `/nonce`, `/reveal`, `/grant`, `/deny`), `POST /v1/recovery/enroll`, `POST /v1/account/reset-keys`, `POST`/`DELETE /v1/account/identities`, and `identity` as an alternative to `auth_key` wherever the person is proved again.

A pending device's access token carries `account` and `join` (the website's `account` only); `sync`, `inbox`, `alias` and `relay` need an enrolled device, at refresh and on every request. The events `join` and `join-update` (`{"id"}`) carry no content.

## 6. Server changes

### 6.1 Storage

- `identities`: `id`, `account_id`, `provider`, `identity_hash` (`SHA-256("sid-identity-v1" || 0 || provider || 0 || issuer || 0 || subject)`, unique; the subject itself is not stored), `email`, `created_at`.
- `accounts`: `email` stays the address shown; `auth_verifier`, `kdf` and `wrapped_ak` become optional (absent for provider accounts without a password); new `ak_check` (optional while keyless).
- `devices`: new `enrolled` (true for every device of today).
- `join_requests`: `id`, `account_id`, `device_id`, `public_key`, `commitment`, `approver`, `approver_key`, `approver_nonce`, `requester_nonce`, `state`, `sealed`, `key_proof`, `answered_by`, times; deleted a day after they close.
- Nonces and sign-up tickets live in memory only (a restart forgets them; the client starts the sign-in again).
- The `accounts` table is rebuilt by migration 002 (SQLite cannot drop NOT NULL), the way SQLite prescribes: foreign keys off around it, checked before the commit; a test moves schema-1 data across.

### 6.2 Checking an ID token

- Signature: RS256 against the provider's published keys (Google `https://www.googleapis.com/oauth2/v3/certs`, Microsoft `https://login.microsoftonline.com/common/discovery/v2.0/keys`), fetched over TLS and cached for the time their `Cache-Control` allows, refetched once when a token names an unknown `kid`. Verification uses `ring` (RSA PKCS#1 v1.5 with SHA-256, keys of 2048 to 8192 bits only), which the server already uses for TLS and the APNs signature; the client library's cryptography stays RustCrypto only (protocol 1).
- Claims: `iss` is the provider's (`https://accounts.google.com` or `accounts.google.com`; for Microsoft the issuer template of the token's tenant), `aud` is one of Sid's client ids for that provider (`SID_OIDC_GOOGLE_CLIENT_IDS`, a list: web, iOS and desktop), `exp` is in the future and `iat` no more than 10 minutes old (with 60 seconds of clock leeway), `nonce` is one the server issued and has not seen used. For Google, `email_verified` must be true for the email to be stored; the identity itself does not depend on the email.
- Microsoft (4.11, protocol 14.8): the issuer is the tenant's own (`tid` a GUID, `iss` `https://login.microsoftonline.com/{tid}/v2.0`), the subject is `oid` within it, and `email` is kept only for personal accounts or with `xms_edov`; never trusted for linking (4.7).

### 6.3 Configuration

`SID_OIDC_GOOGLE_CLIENT_IDS`, `SID_OIDC_APPLE_CLIENT_IDS` and `SID_OIDC_MICROSOFT_CLIENT_IDS` (each comma-separated). With none set, the provider endpoints answer `404` and `/v1/info` lists no providers, so a server without them behaves as today. `/v1/info` gains `"providers": ["google"]`, which the apps and the website read to show the buttons. The server needs **no client secret**: it only checks ID tokens.

### 6.4 Limits

Nonces: 20 a minute per address. Provider sign-ins: 10 a minute per address and per identity. Join requests: one open per device, ten a day per account, and the stop of 4.3 step 7. Recovery enroll: the login lockout of protocol 4.3.

## 7. Client changes

- **`account` crate** (Sid repository; built in phase 1, Sid 1.37.0): `Account::provider_nonce`, `Account::sign_in_with_provider` (a `Signup` or a `PendingDevice`), `Signup::create`; on `PendingDevice`: `make_keys`, `request_join`, `wait_for_join`, `finish_join`, `withdraw_join`, `unlock_with_recovery_key`, `unlock_with_password`, `start_over`, `sign_out`; on `Account`: `join_requests`, `begin_approval`, `approval_code`, `grant_join`, `deny_join`, `link_identity`, `unlink_identity`, and `Reauth` for deletion, export and a new recovery key; `crypto::join` with the commitment, the match code, grants and `ak_check`. AK stays in `SessionState`, which the host keeps in its keychain (no separate key store was needed). The OAuth part (PKCE, loopback, exchange) lives in each app, not in the crate.
- **Mac app**: Settings > Sid Account shows "Continue with Google" first, "Use email and password" under it. A pending device shows "Approve on your other device", with its match code, and "Use recovery key instead". An enrolled device that receives a join request shows a sheet over the front window with the device's name, its platform, the match code, Approve (Touch ID) and Deny.
- **iPhone app**: the same, with `ASWebAuthenticationSession`; a join request arrives as a notification that opens the approval sheet.
- **Website**: the Google button on `/account/` for sign-in and for keyless sign-up, the management page as now, and the deletion rules of 4.6. The page's CSP (`deploy/vps/nginx-browser-routes.conf`) gains Google's sign-in origins: `script-src https://accounts.google.com/gsi/client`, `frame-src https://accounts.google.com/gsi/`, `connect-src https://accounts.google.com/gsi/`, `style-src https://accounts.google.com/gsi/style`. Changing the CSP needs the owner's `sudo` on the VPS, as before.

## 8. Provider setup

### 8.1 Google (one Google Cloud project, three clients)

| Client type | For | Values |
|---|---|---|
| Web application | The website | Authorized JavaScript origins `https://helpmesid.com` and `https://www.helpmesid.com`; no redirect URI. Client `673092162433-7lrs9peglpfp95gkb0c8hmh94s4vcssi` (made 15 December in a new Google Cloud project, when the site moved to helpmesid.com; its file `client_secret_web.json` is in sid-server's `secrets/`, which git ignores). |
| iOS | The iPhone app | Bundle id `org.sid.browser`, team `MKYG9C684S`. Client `673092162433-50qjrbek69mjannkdheq4vnebghaqcd5` (15 December). |
| Desktop app | The Mac app | A new client, separate from the Gmail and Calendar one (`sid/docs/google-client.md`). Client `673092162433-ekjm8lu7grpv61pfjodq4vadkcno7nru` (15 December; `secrets/client_secret_desktop.json`, its secret goes only into Mac builds). |

The OAuth consent screen: app name Sid, support email `sid@helpmesid.com`, home page `https://helpmesid.com`, privacy policy `https://helpmesid.com/privacy/`, terms `https://helpmesid.com/terms/`, authorized domain `helpmesid.com`, scopes `openid`, `email`, `profile` only. These are not sensitive scopes, so publishing the app needs Google's brand check and no security assessment (unlike the Gmail scope of the other client).

Only client ids go into Sid's configuration and the server's; the web client's secret is not used anywhere. The desktop client's secret goes into the release runner's `.env` and is built into the Mac app (7, and 4.1).

### 8.2 Microsoft (one app registration)

One app registration in Microsoft Entra (portal.azure.com > Microsoft Entra ID > App registrations > New registration): name Sid; supported account types "Accounts in any organizational directory (Any Microsoft Entra ID tenant - Multitenant) and personal Microsoft accounts"; platform "Mobile and desktop applications" with the custom redirect URI `http://localhost/callback` for the Mac (Microsoft ignores the port of a localhost redirect); no client secret; API permissions `openid`, `email`, `profile` and Microsoft Graph `User.Read` (delegated, the default); Token configuration: optional ID token claims `email` and `xms_edov`. Branding: name Sid, home page `https://helpmesid.com`, terms and privacy as for Google (8.1). Later: "Single-page application" `https://helpmesid.com/account/` for the website and `msauth.org.sid.browser://auth` for the iPhone, in the same registration. The application (client) id goes into the server's `SID_OIDC_MICROSOFT_CLIENT_IDS` and the Mac's build (`SID_SIGNIN_MICROSOFT_CLIENT_ID`); it is not secret.

## 9. Moving existing accounts

None has to move. Every account and device of today keeps working: every existing device is enrolled, every existing account has a password. Linking Google is offered in Settings > Sid Account and on the website. The database migration only adds tables and columns, with defaults that describe today's accounts.

## 10. Phases and tests

1. **Server and crate** (built 13 December: 9 interop stories in `interop/tests/providers.rs` and unit tests for every part; not deployed): storage, ID token checks against a test provider whose keys the tests make, provider sign-in, keyless accounts, join requests and grants, recovery enroll, reset, linking, the `join` scope. Interop tests in `interop/` beside `story.rs`: create with a provider and sync; second device joins and reads the first device's bookmarks; a server that swaps the joining key makes the codes differ; a pending device cannot sync; recovery enroll; a keyless account finished by the first app device; delete with a stale sign-in is refused.
2. **Mac app** (built 13 December, Sid 1.38.0; not released): Settings > Sid Account with Continue with Google (the system browser, PKCE, loopback, a sign-in client of its own: `SID_SIGNIN_GOOGLE_CLIENT_ID/SECRET`, `sid/docs/google-client.md`), the sign-up offered, the waiting state with the code and the other ways to the key, and other devices' requests as native prompts (the request, then the code, then Touch ID). The session state, AK in it, stays in the keychain store the app had. Unit tests cover the authorization address, the token answer, the page in both languages and that a page can never grant a request; the flows themselves were tried in the interop suite of phase 1, and by hand they need the sign-in client and a deployed server.
3. **Website** (built 13 December, Sid 1.39.0; not deployed): the Google button on `/account/` (Google Identity Services, a fresh server nonce every four minutes and after each try), keyless sign-up with the invite field when the server needs one, the management page with the sign-in methods (link and unlink Google) and the deletion rules of 4.6, the password form behind "Use an email and password instead", the CSP change, and `<meta name="referrer" content="strict-origin">` on that page alone, since the site's `no-referrer` would hide the origin Google checks. The server's deletion requests (`protocol.md` 14.5) with 4 interop stories in `interop/tests/deletion.rs`; the Mac app's prompt (Keep account / Not now / Delete account, then Touch ID) and its Settings row. Decisions 1 and 2 of section 11 were taken as recommended.
4. **iPhone app** (built 13 December, Sid 1.40.0; not released): Continue with Google in Settings > Sid Account through `ASWebAuthenticationSession` with Sid's iOS client (`SID_GOOGLE_IOS_CLIENT_ID`, the client's own scheme, PKCE; the exchange is in `crates/mobile-bridge`, so it is tested in Rust), the sign-up offer, the waiting state with the code and the other ways to the key, and sheets over the browser for another device's request and for a deletion asked for on the website, each confirmed with Face ID. The account's `join` and `deletion` events and coming to the foreground check for them; a push (`ios_push_join_*`, `ios_push_delete_*`) says so while the app is closed, once APNs is configured. An account made with Google is deleted in the app after a fresh Google sign-in. The session state, AK in it, stays in the Keychain item the app had. Not yet in the app: starting over with new keys (the Mac has it).
5. **Microsoft** (built 14 December, 4.11): the provider in the server (`oidc/microsoft.rs`, unit tests, 3 interop stories in `interop/tests/microsoft.rs`) and the Mac's Continue with Microsoft beside Continue with Google, with the account's photo as the profile picture; the iPhone and the website next.

Each phase is a separate branch and change; the server phase deploys first and is harmless alone (no providers configured means no change). What the owner tries by hand at each phase is listed with it when it lands.

## 11. Decisions taken and still open

Taken on 13 December: Google first, Microsoft next; end-to-end encryption stays; new devices get AK from an enrolled device or the recovery key; match codes are compared on both devices.

Taken on 13 December with phase 3, as recommended: the password sign-up stays on the website behind "Use an email and password instead"; a deletion from the website with Google alone waits for an enrolled device's confirmation, or 72 hours without one.

Taken on 14 December: Microsoft for personal and work or school accounts; server and Mac first.

Taken on 24 December: the server may keep a copy of the account key so that a new device signs in without approval (4.12); end-to-end encryption with approval is the advanced setting. Sections 1 and 3 describe accounts with it on.

Open, with the recommendation first:

3. **Rotating AK after a device is removed** (so a stolen device cannot read anything synced later): a later feature, "Reset encryption", that re-encrypts every record under a new AK on one enrolled device. Recommended for later; it does not block this design.
4. **Passkeys as an unlock method** (WebAuthn PRF wrapping AK, so a new Apple device could unlock with the person's passkey instead of an approval): later, after the Mac's passkey entitlement (`sid/docs/passkeys.md`).
