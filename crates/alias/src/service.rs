//! What the service does with what the SMTP server receives, and the state the HTTP API shares.
//!
//! A message for an alias is checked at `RCPT` time (so a sender who is not welcome is told
//! right away, by their own server's bounce), and delivered before the `DATA` answer (so the
//! answer is the truth and no message is kept anywhere). Replies and bounces use addresses at the
//! same domain: `reply+<token>` and `bounce+<alias>.<day>.<code>`.

use std::{
    collections::{HashMap, HashSet},
    net::IpAddr,
    ops::Deref,
    path::PathBuf,
    sync::{Arc, Mutex, RwLock},
    time::{Duration, SystemTime},
};

use sid_svc::{
    http::{AuthState, TokenAuth},
    ip::AddressKeys,
    ratelimit::RateLimiter,
    secret::random_hex,
    time::unix_now,
};

use crate::{
    address::{normalize, split},
    config::Config,
    message::{self, ForwardOptions, Parsed},
    outbound::{OutMail, Outbound, SendError},
    smtp::{Handler, Peer, Reply, Transaction},
    store::{Counter, Route, Store, Target},
    tracking,
};

/// Messages bigger than this are not searched for tracking pixels (they are attachments).
const STRIP_LIMIT: usize = 8 << 20;
/// `Received` lines after which a message is taken for a loop.
const MAX_HOPS: usize = 50;
/// How far back a bounce address still works, in days.
const BOUNCE_DAYS: u64 = 7;

/// The service's rate limits, one table each.
pub struct Limits {
    pub alias: RateLimiter<String>,
    pub account: RateLimiter<String>,
    pub create: RateLimiter<String>,
    pub api: RateLimiter<String>,
    pub confirm: RateLimiter<String>,
    /// Confirmation messages to one destination, from any account (a hash of the address).
    pub confirm_target: RateLimiter<String>,
    /// Confirmation messages in all, from any account.
    pub confirm_global: RateLimiter<u8>,
    pub connect: RateLimiter<u64>,
    pub unknown: RateLimiter<u64>,
    pub web: RateLimiter<u64>,
    pub keys: AddressKeys,
    /// SMTP connections open now, by hashed client address.
    open: Mutex<HashMap<u64, usize>>,
    max_open: usize,
}

impl Limits {
    pub fn new(config: &Config) -> Self {
        let hour = Duration::from_secs(3600);
        let minute = Duration::from_secs(60);
        Self {
            alias: RateLimiter::new(config.rate_alias, hour),
            account: RateLimiter::new(config.rate_account, hour),
            create: RateLimiter::new(config.rate_create, hour),
            api: RateLimiter::new(config.rate_api, minute),
            confirm: RateLimiter::new(5, hour),
            confirm_target: RateLimiter::new(3, hour),
            confirm_global: RateLimiter::new(config.rate_confirm, hour),
            connect: RateLimiter::new(config.rate_connect, minute),
            unknown: RateLimiter::new(config.rate_unknown, hour),
            web: RateLimiter::new(60, minute),
            keys: AddressKeys::new(),
            open: Mutex::new(HashMap::new()),
            max_open: config.max_connections_per_address.max(1),
        }
    }

    /// Counts one more open connection for the client, unless it has too many already.
    fn enter(&self, key: u64) -> bool {
        let mut open = self.open.lock().unwrap_or_else(|e| e.into_inner());
        let count = open.entry(key).or_insert(0);
        if *count >= self.max_open {
            return false;
        }
        *count += 1;
        true
    }

    /// A connection of the client ended.
    fn leave(&self, key: u64) {
        let mut open = self.open.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(count) = open.get_mut(&key) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                open.remove(&key);
            }
        }
    }

    /// Forgets idle entries.
    pub fn sweep(&self) {
        self.alias.sweep();
        self.account.sweep();
        self.create.sweep();
        self.api.sweep();
        self.confirm.sweep();
        self.confirm_target.sweep();
        self.confirm_global.sweep();
        self.connect.sweep();
        self.unknown.sweep();
        self.web.sweep();
    }

    pub fn key(&self, ip: IpAddr) -> u64 {
        self.keys.key(ip)
    }
}

#[derive(Default)]
struct BlockState {
    addresses: HashSet<String>,
    domains: HashSet<String>,
    /// `*.example.com`: the domain and everything under it.
    suffixes: Vec<String>,
}

/// Senders refused for everyone, from a file the operator keeps: one entry per line, an address
/// (`news@spam.example`), a domain (`@spam.example`), or a domain with everything under it
/// (`*.spam.example`); `#` starts a comment. Reloaded when the file changes.
pub struct Blocklist {
    path: Option<PathBuf>,
    state: RwLock<(BlockState, Option<SystemTime>)>,
}

impl Blocklist {
    pub fn new(path: Option<PathBuf>) -> Self {
        let list = Self {
            path,
            state: RwLock::new((BlockState::default(), None)),
        };
        list.reload_if_changed();
        list
    }

    pub fn parse(text: &str) -> usize {
        Self::parse_state(text).len()
    }

    fn parse_state(text: &str) -> Vec<String> {
        text.lines()
            .map(|line| {
                line.split('#')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .to_ascii_lowercase()
            })
            .filter(|line| !line.is_empty())
            .collect()
    }

    fn build(text: &str) -> BlockState {
        let mut state = BlockState::default();
        for entry in Self::parse_state(text) {
            if let Some(suffix) = entry.strip_prefix("*.") {
                state.suffixes.push(suffix.to_owned());
            } else if let Some(domain) = entry.strip_prefix('@') {
                state.domains.insert(domain.to_owned());
            } else if entry.contains('@') {
                state.addresses.insert(entry);
            } else {
                state.domains.insert(entry);
            }
        }
        state
    }

    /// Loads the file again when its modification time changed. Called at start and by a timer.
    pub fn reload_if_changed(&self) {
        let Some(path) = &self.path else { return };
        let modified = std::fs::metadata(path)
            .and_then(|meta| meta.modified())
            .ok();
        {
            let current = self.state.read().unwrap_or_else(|e| e.into_inner());
            if current.1 == modified && modified.is_some() {
                return;
            }
        }
        match std::fs::read_to_string(path) {
            Ok(text) => {
                let state = Self::build(&text);
                let entries = state.addresses.len() + state.domains.len() + state.suffixes.len();
                *self.state.write().unwrap_or_else(|e| e.into_inner()) = (state, modified);
                tracing::info!(entries, "the sender block list was loaded");
            }
            Err(error) => {
                tracing::warn!(%error, "the sender block list cannot be read, keeping the old one");
            }
        }
    }

    pub fn is_blocked(&self, sender: &str) -> bool {
        let sender = normalize(sender);
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        let domain = sender
            .rsplit_once('@')
            .map_or(sender.as_str(), |(_, domain)| domain);
        state.0.addresses.contains(&sender)
            || state.0.domains.contains(domain)
            || state.0.suffixes.iter().any(|suffix| {
                domain == suffix
                    || domain
                        .strip_suffix(suffix.as_str())
                        .is_some_and(|front| front.ends_with('.'))
            })
    }
}

pub struct Inner {
    pub config: Config,
    pub store: Store,
    pub outbound: Arc<dyn Outbound>,
    pub limits: Limits,
    pub blocklist: Blocklist,
}

/// Everything the HTTP API and the SMTP handler share. Cheap to clone.
#[derive(Clone)]
pub struct AppState {
    inner: Arc<Inner>,
}

impl Deref for AppState {
    type Target = Inner;

    fn deref(&self) -> &Inner {
        &self.inner
    }
}

impl AuthState for AppState {
    fn token_auth(&self) -> &TokenAuth {
        &self.inner.config.token_auth
    }
}

/// What a recipient address at our domain is for.
#[derive(Debug, PartialEq, Eq)]
enum Kind {
    /// `postmaster` and `abuse`.
    Operator(String),
    /// `bounce+<alias id>.<day>.<code>`
    Bounce { alias_id: String },
    /// `reply+<token>`
    Reply { token: String },
    /// Anything else: an alias.
    Alias { local: String },
}

fn temp(text: &str) -> Reply {
    Reply::new(450, text)
}

impl AppState {
    pub fn new(config: Config, store: Store, outbound: Arc<dyn Outbound>) -> Self {
        let limits = Limits::new(&config);
        let blocklist = Blocklist::new(config.blocklist.clone());
        Self {
            inner: Arc::new(Inner {
                config,
                store,
                outbound,
                limits,
                blocklist,
            }),
        }
    }

    pub fn now(&self) -> u64 {
        unix_now()
    }

    /// `local@domain` of an alias.
    pub fn address_of(&self, local: &str) -> String {
        format!("{local}@{}", self.config.domain)
    }

    /// The envelope sender of a forwarded message: a bounce address that says which alias the
    /// message was for, signed so that nobody can make one up.
    pub fn bounce_address(&self, alias_id: &str, now: u64) -> String {
        let day = format!("{:x}", now / 86_400);
        let code = self.store.vault().code("bounce", &[alias_id, &day], 5);
        format!("bounce+{alias_id}.{day}.{code}@{}", self.config.domain)
    }

    /// The alias a bounce address names, if the address is genuine and recent.
    fn check_bounce(&self, local: &str, now: u64) -> Option<String> {
        let rest = local.strip_prefix("bounce+")?;
        let mut parts = rest.split('.');
        let (alias_id, day, code) = (parts.next()?, parts.next()?, parts.next()?);
        if parts.next().is_some() || code.len() != 10 {
            return None;
        }
        let day_number = u64::from_str_radix(day, 16).ok()?;
        let today = now / 86_400;
        if day_number > today + 1 || today - day_number.min(today) > BOUNCE_DAYS {
            return None;
        }
        self.store
            .vault()
            .code_matches("bounce", &[alias_id, day], code)
            .then(|| alias_id.to_owned())
    }

    fn classify(&self, to: &str) -> Option<Kind> {
        let (local, domain) = split(to)?;
        if !domain.eq_ignore_ascii_case(&self.config.domain) {
            return None;
        }
        let local = local.to_ascii_lowercase();
        Some(match local.as_str() {
            "postmaster" | "abuse" => Kind::Operator(local),
            _ if local.starts_with("bounce+") => Kind::Bounce {
                alias_id: self.check_bounce(&local, self.now()).unwrap_or_default(),
            },
            _ if local.starts_with("reply+") => Kind::Reply {
                token: local["reply+".len()..].to_owned(),
            },
            _ => Kind::Alias { local },
        })
    }

    /// Counts a recipient that does not exist against the client's address; too many and the
    /// connection is dropped (someone is trying addresses).
    fn unknown_recipient(&self, peer: &Peer) -> Reply {
        match self.limits.unknown.check(&self.limits.key(peer.addr.ip())) {
            Ok(()) => Reply::new(550, "5.1.1 No such user here"),
            Err(_) => Reply::new(421, "4.7.0 Too many unknown recipients, goodbye"),
        }
    }

    async fn store_failed(&self, error: impl std::fmt::Display) -> Reply {
        tracing::error!(%error, "a database call failed");
        Reply::new(451, "4.3.0 Temporary problem, try again later")
    }

    /// May a message for this alias be accepted now: sender allowed, within the rate limits.
    async fn admit(&self, target: &Target, sender: &str) -> Result<(), Reply> {
        if !sender.is_empty() {
            match self.store.is_blocked(&target.alias_id, sender).await {
                Ok(true) => {
                    let _ = self
                        .store
                        .bump(&target.alias_id, Counter::Blocked, self.now())
                        .await;
                    return Err(Reply::new(550, "5.7.1 This sender is not accepted"));
                }
                Ok(false) => {}
                Err(error) => return Err(self.store_failed(error).await),
            }
        }
        let limited = self.limits.alias.check(&target.alias_id).is_err()
            || self.limits.account.check(&target.account_id).is_err();
        if limited {
            let _ = self
                .store
                .bump(&target.alias_id, Counter::Blocked, self.now())
                .await;
            return Err(temp(
                "4.7.1 Too much mail for this address, try again later",
            ));
        }
        Ok(())
    }

    async fn check_recipient(&self, peer: &Peer, tx: &Transaction, to: &str) -> Result<(), Reply> {
        let Some(kind) = self.classify(to) else {
            return Err(self.unknown_for_other_domain(peer));
        };
        match kind {
            Kind::Operator(_) => {
                if self.config.operator_email.is_some() {
                    Ok(())
                } else {
                    Err(self.unknown_recipient(peer))
                }
            }
            Kind::Bounce { alias_id } => {
                if alias_id.is_empty() {
                    Err(self.unknown_recipient(peer))
                } else {
                    Ok(())
                }
            }
            Kind::Reply { token } => {
                if !self.config.replies {
                    return Err(self.unknown_recipient(peer));
                }
                let route = match self.store.reply_route(&token, self.now()).await {
                    Ok(route) => route,
                    Err(error) => return Err(self.store_failed(error).await),
                };
                let Some(route) = route else {
                    return Err(self.unknown_recipient(peer));
                };
                // Only the person the alias belongs to may write through it.
                if !normalize(&tx.from).eq(&normalize(&route.target.real_address)) {
                    return Err(Reply::new(
                        550,
                        "5.7.1 Not allowed to send through this address",
                    ));
                }
                if !route.active {
                    return Err(Reply::new(550, "5.2.1 This alias is switched off"));
                }
                if self.limits.alias.check(&route.target.alias_id).is_err()
                    || self.limits.account.check(&route.target.account_id).is_err()
                {
                    return Err(temp(
                        "4.7.1 Too much mail for this address, try again later",
                    ));
                }
                Ok(())
            }
            Kind::Alias { local } => {
                let route = match self.store.route(&local).await {
                    Ok(route) => route,
                    Err(error) => return Err(self.store_failed(error).await),
                };
                match route {
                    Route::Unknown | Route::Deleted => Err(self.unknown_recipient(peer)),
                    Route::Disabled { alias_id } => {
                        let _ = self
                            .store
                            .bump(&alias_id, Counter::Blocked, self.now())
                            .await;
                        Err(Reply::new(550, "5.2.1 This address is switched off"))
                    }
                    Route::Unverified { .. } => Err(temp(
                        "4.2.1 This address is not active yet, try again later",
                    )),
                    Route::Active(target) => self.admit(&target, &tx.from).await,
                }
            }
        }
    }

    fn unknown_for_other_domain(&self, peer: &Peer) -> Reply {
        // Counted like an unknown user: relaying probes come from the same kind of client.
        match self.limits.unknown.check(&self.limits.key(peer.addr.ip())) {
            Ok(()) => Reply::new(550, "5.7.1 Relaying is not allowed"),
            Err(_) => Reply::new(421, "4.7.0 Too many refused recipients, goodbye"),
        }
    }

    // ---- delivery ----------------------------------------------------------------------------

    async fn deliver(&self, peer: &Peer, tx: Transaction, body: Vec<u8>) -> Reply {
        let Some(to) = tx.rcpts.first() else {
            return Reply::new(554, "5.5.1 No recipient");
        };
        let Some(kind) = self.classify(to) else {
            return Reply::new(550, "5.7.1 Relaying is not allowed");
        };
        match kind {
            Kind::Alias { local } => self.deliver_to_alias(peer, &tx, &local, body).await,
            Kind::Reply { token } => self.deliver_reply(&tx, &token, body).await,
            Kind::Bounce { alias_id } => self.deliver_bounce(&alias_id, &body).await,
            Kind::Operator(name) => self.deliver_to_operator(peer, &name, body).await,
        }
    }

    async fn deliver_to_alias(
        &self,
        peer: &Peer,
        tx: &Transaction,
        local: &str,
        body: Vec<u8>,
    ) -> Reply {
        let now = self.now();
        // The alias may have changed since RCPT; the answer must be true now.
        let target = match self.store.route(local).await {
            Ok(Route::Active(target)) => target,
            Ok(Route::Unverified { .. }) => {
                return temp("4.2.1 This address is not active yet, try again later");
            }
            Ok(Route::Disabled { .. }) => {
                return Reply::new(550, "5.2.1 This address is switched off");
            }
            Ok(_) => return Reply::new(550, "5.1.1 No such user here"),
            Err(error) => return self.store_failed(error).await,
        };
        let alias_address = self.address_of(&target.local);
        let strip = self.config.strip_tracking;
        let prepared = tokio::task::spawn_blocking(move || {
            let mut raw = message::normalize_newlines(body);
            if strip
                && raw.len() <= STRIP_LIMIT
                && message_may_hold_html(&raw)
                && let Some((cleaned, _)) = tracking::strip_message(&raw)
            {
                raw = cleaned;
            }
            Parsed::parse(raw)
        })
        .await;
        let Ok(Some(parsed)) = prepared else {
            return Reply::new(554, "5.6.0 The message has no readable header");
        };
        // RFC 5321 asks servers to stop a message that has been through too many hands: a person's
        // own mail rule that sends the forwarded message back to the alias would otherwise loop.
        if parsed
            .fields
            .iter()
            .filter(|field| field.name == "received")
            .count()
            > MAX_HOPS
        {
            return Reply::new(554, "5.4.6 Too many hops, this looks like a mail loop");
        }
        let reply_address = match (
            self.config.rewrite_from && self.config.replies,
            parsed.contact(),
        ) {
            (true, Some(contact)) => {
                match self
                    .store
                    .contact_token(&target.alias_id, &contact.address, now)
                    .await
                {
                    Ok(token) => Some(format!("reply+{token}@{}", self.config.domain)),
                    Err(error) => return self.store_failed(error).await,
                }
            }
            _ => None,
        };
        let received = message::received_line(
            &peer.helo,
            &peer.addr.ip().to_string(),
            &self.config.hostname,
            peer.tls,
            &random_hex(6),
            &alias_address,
            now,
        );
        let raw = message::build_forward(
            &parsed,
            &ForwardOptions {
                alias_address: &alias_address,
                reply_address: reply_address.as_deref(),
                rewrite_from: self.config.rewrite_from,
                received: &received,
                domain: &self.config.domain,
                now,
            },
        );
        let _ = tx; // The envelope sender is not passed on: a bounce address replaces it.
        let mail = OutMail {
            from: self.bounce_address(&target.alias_id, now),
            to: target.real_address.clone(),
            raw,
        };
        match self.outbound.send(mail).await {
            Ok(()) => {
                let _ = self
                    .store
                    .bump(&target.alias_id, Counter::Forwarded, now)
                    .await;
                Reply::ok("2.0.0 Message accepted")
            }
            Err(SendError::Temporary(reason)) => {
                tracing::warn!(%reason, "the outbound relay did not take a message");
                Reply::new(451, "4.3.0 Temporary problem, try again later")
            }
            Err(SendError::Permanent(reason)) => {
                tracing::warn!(%reason, "the outbound relay refused a message");
                let _ = self
                    .store
                    .bump(&target.alias_id, Counter::Blocked, now)
                    .await;
                Reply::new(554, "5.3.0 The message could not be delivered")
            }
        }
    }

    async fn deliver_reply(&self, tx: &Transaction, token: &str, body: Vec<u8>) -> Reply {
        let now = self.now();
        let route = match self.store.reply_route(token, now).await {
            Ok(Some(route)) if route.active => route,
            Ok(_) => return Reply::new(550, "5.1.1 No such user here"),
            Err(error) => return self.store_failed(error).await,
        };
        if normalize(&tx.from) != normalize(&route.target.real_address) {
            return Reply::new(550, "5.7.1 Not allowed to send through this address");
        }
        let alias_address = self.address_of(&route.target.local);
        let to = route.contact_address.clone();
        let domain = self.config.domain.clone();
        let built = tokio::task::spawn_blocking(move || {
            Parsed::parse(message::normalize_newlines(body))
                .map(|parsed| message::build_reply(&parsed, &alias_address, &to, &domain, now))
        })
        .await;
        let Ok(Some(raw)) = built else {
            return Reply::new(554, "5.6.0 The message has no readable header");
        };
        let mail = OutMail {
            from: self.bounce_address(&route.target.alias_id, now),
            to: route.contact_address,
            raw,
        };
        match self.outbound.send(mail).await {
            Ok(()) => {
                let _ = self
                    .store
                    .bump(&route.target.alias_id, Counter::Replied, now)
                    .await;
                Reply::ok("2.0.0 Message accepted")
            }
            Err(SendError::Temporary(reason)) => {
                tracing::warn!(%reason, "the outbound relay did not take a reply");
                Reply::new(451, "4.3.0 Temporary problem, try again later")
            }
            Err(SendError::Permanent(reason)) => {
                tracing::warn!(%reason, "the outbound relay refused a reply");
                Reply::new(554, "5.3.0 The message could not be delivered")
            }
        }
    }

    /// A delivery report for a message sent from an alias. Never forwarded (it can name the real
    /// address): only counted, and an alias that keeps bouncing is switched off.
    async fn deliver_bounce(&self, alias_id: &str, report: &[u8]) -> Reply {
        // A mail provider that forwards its feedback (Amazon SES does) sends complaints to the
        // same address as bounces: an abuse report is a complaint, not a bounce.
        if is_feedback_report(report) {
            return match self
                .store
                .record_complaint_by_id(alias_id, self.config.complaint_limit)
                .await
            {
                Ok(switched_off) => {
                    tracing::warn!(switched_off, "a complaint came back to a bounce address");
                    Reply::ok("2.0.0 Report received")
                }
                Err(error) => self.store_failed(error).await,
            };
        }
        match self
            .store
            .record_bounce(alias_id, self.now(), self.config.bounce_limit)
            .await
        {
            Ok(switched_off) => {
                if switched_off {
                    tracing::warn!("an alias was switched off after repeated bounces");
                }
                Reply::ok("2.0.0 Report received")
            }
            Err(error) => self.store_failed(error).await,
        }
    }

    /// `postmaster@` and `abuse@`: handed to the operator. A complaint that names an alias (the
    /// forwarded message carried `X-Sid-Alias`) counts against that alias.
    async fn deliver_to_operator(&self, peer: &Peer, name: &str, body: Vec<u8>) -> Reply {
        let Some(operator) = self.config.operator_email.clone() else {
            return Reply::new(550, "5.1.1 No such user here");
        };
        let now = self.now();
        if name == "abuse"
            && let Some(local) = find_complaint(&body, &self.config.domain)
        {
            match self
                .store
                .record_complaint(&local, self.config.complaint_limit)
                .await
            {
                Ok(Some((_, switched_off))) => {
                    tracing::warn!(switched_off, "a complaint was recorded against an alias");
                }
                Ok(None) => {}
                Err(error) => return self.store_failed(error).await,
            }
        }
        let address = self.address_of(name);
        let Some(parsed) = Parsed::parse(message::normalize_newlines(body)) else {
            return Reply::new(554, "5.6.0 The message has no readable header");
        };
        let received = message::received_line(
            &peer.helo,
            &peer.addr.ip().to_string(),
            &self.config.hostname,
            peer.tls,
            &random_hex(6),
            &address,
            now,
        );
        let raw = message::build_forward(
            &parsed,
            &ForwardOptions {
                alias_address: &address,
                reply_address: None,
                rewrite_from: false,
                received: &received,
                domain: &self.config.domain,
                now,
            },
        );
        let mail = OutMail {
            from: self.config.notify_from.clone(),
            to: operator,
            raw,
        };
        match self.outbound.send(mail).await {
            Ok(()) => Reply::ok("2.0.0 Message accepted"),
            Err(SendError::Temporary(_)) => {
                Reply::new(451, "4.3.0 Temporary problem, try again later")
            }
            Err(SendError::Permanent(_)) => {
                Reply::new(554, "5.3.0 The message could not be delivered")
            }
        }
    }
}

fn message_may_hold_html(raw: &[u8]) -> bool {
    let header_end = raw
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .unwrap_or(raw.len());
    let headers = String::from_utf8_lossy(&raw[..header_end]).to_ascii_lowercase();
    match headers.find("content-type:") {
        None => true,
        Some(at) => {
            let line: String = headers[at..].lines().take(3).collect();
            line.contains("html") || line.contains("multipart")
        }
    }
}

/// Whether the message is an abuse report (RFC 5965, `multipart/report; report-type=feedback-report`).
fn is_feedback_report(raw: &[u8]) -> bool {
    let end = raw
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .unwrap_or(raw.len())
        .min(16 * 1024);
    let headers = String::from_utf8_lossy(&raw[..end]).to_ascii_lowercase();
    // Unfold: the parameter may sit on a continuation line.
    let headers = headers.replace("\r\n ", " ").replace("\r\n\t", " ");
    headers
        .lines()
        .filter(|line| line.starts_with("content-type:"))
        .any(|line| {
            line.contains("multipart/report")
                && (line.contains("report-type=feedback-report")
                    || line.contains("report-type=\"feedback-report\""))
        })
}

/// The local part of the alias a complaint report names: the first `X-Sid-Alias: <address>` line
/// at our domain in the first 2 MiB of the report.
pub fn find_complaint(report: &[u8], domain: &str) -> Option<String> {
    let report = &report[..report.len().min(2 << 20)];
    for line in report.split(|byte| *byte == b'\n') {
        let line = String::from_utf8_lossy(line);
        let line = line.trim();
        let Some(value) = line
            .get(.."x-sid-alias:".len())
            .filter(|head| head.eq_ignore_ascii_case("x-sid-alias:"))
            .map(|_| line["x-sid-alias:".len()..].trim())
        else {
            continue;
        };
        let value = value.trim_matches(|c| c == '<' || c == '>');
        if let Some((local, host)) = split(value)
            && host.eq_ignore_ascii_case(domain)
        {
            return Some(local.to_ascii_lowercase());
        }
    }
    None
}

impl Handler for AppState {
    async fn connect(&self, peer: &Peer) -> Result<(), Reply> {
        let key = self.limits.key(peer.addr.ip());
        if self.limits.connect.check(&key).is_err() {
            return Err(Reply::new(
                421,
                "4.7.0 Too many connections from your address, try later",
            ));
        }
        if !self.limits.enter(key) {
            return Err(Reply::new(
                421,
                "4.7.0 Too many open connections from your address, try later",
            ));
        }
        Ok(())
    }

    fn disconnect(&self, peer: &Peer) {
        self.limits.leave(self.limits.key(peer.addr.ip()));
    }

    async fn mail(&self, _peer: &Peer, from: &str, _size: Option<u64>) -> Result<(), Reply> {
        if !from.is_empty() && self.blocklist.is_blocked(from) {
            return Err(Reply::new(550, "5.7.1 This sender is not accepted"));
        }
        Ok(())
    }

    async fn rcpt(&self, peer: &Peer, tx: &Transaction, to: &str) -> Result<(), Reply> {
        self.check_recipient(peer, tx, to).await
    }

    async fn data(&self, peer: &Peer, tx: Transaction, body: Vec<u8>) -> Reply {
        self.deliver(peer, tx, body).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_block_list_matches_addresses_domains_and_whole_trees() {
        let state = Blocklist::build(
            "# comment\nnews@spam.example\n@bad.example\n*.tracker.example # all below\n\nWorse.Example\n",
        );
        let list = Blocklist {
            path: None,
            state: RwLock::new((state, None)),
        };
        for blocked in [
            "News@Spam.example",
            "x@bad.example",
            "a@tracker.example",
            "a@mail.tracker.example",
            "a@deep.mail.tracker.example",
            "a@worse.example",
        ] {
            assert!(list.is_blocked(blocked), "{blocked}");
        }
        for fine in [
            "other@spam.example",
            "a@sub.bad.example",
            "a@nottracker.example",
            "a@tracker.example.org",
            "a@good.example",
        ] {
            assert!(!list.is_blocked(fine), "{fine}");
        }
    }

    #[test]
    fn the_block_list_file_is_reloaded_when_it_changes() {
        let dir = std::env::temp_dir().join(format!("sid-alias-block-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("blocklist.txt");
        std::fs::write(&path, "@a.example\n").unwrap();
        let list = Blocklist::new(Some(path.clone()));
        assert!(list.is_blocked("x@a.example") && !list.is_blocked("x@b.example"));
        std::thread::sleep(Duration::from_millis(1100));
        std::fs::write(&path, "@b.example\n").unwrap();
        list.reload_if_changed();
        assert!(!list.is_blocked("x@a.example") && list.is_blocked("x@b.example"));
        // A missing file keeps what was loaded.
        std::fs::remove_file(&path).unwrap();
        list.reload_if_changed();
        assert!(list.is_blocked("x@b.example"));
        std::fs::remove_dir_all(dir).unwrap();
        assert_eq!(Blocklist::parse("a\n#b\n\nc # d\n"), 2);
    }

    #[test]
    fn complaints_name_the_alias_in_a_report() {
        let report = b"Content-Type: multipart/report\r\n\r\n--b\r\n\r\nX-Sid-Alias: <Calm-Otter-abc234@alias.test>\r\nSubject: spam\r\n--b--\r\n";
        assert_eq!(
            find_complaint(report, "alias.test").as_deref(),
            Some("calm-otter-abc234")
        );
        assert_eq!(find_complaint(report, "other.test"), None);
        assert_eq!(
            find_complaint(b"x-sid-alias: not an address\r\n", "alias.test"),
            None
        );
        assert_eq!(find_complaint(b"", "alias.test"), None);
    }

    #[test]
    fn abuse_reports_are_told_from_other_mail() {
        let arf = b"From: fbl@provider.example\r\nContent-Type: multipart/report; boundary=x;\r\n report-type=feedback-report\r\n\r\nbody";
        assert!(is_feedback_report(arf));
        assert!(is_feedback_report(
            b"Content-Type: Multipart/Report; report-type=\"feedback-report\"\r\n\r\n"
        ));
        assert!(!is_feedback_report(
            b"Content-Type: multipart/report; report-type=delivery-status\r\n\r\n"
        ));
        assert!(!is_feedback_report(
            b"Subject: report-type=feedback-report\r\n\r\nbody"
        ));
        assert!(!is_feedback_report(b""));
    }

    #[test]
    fn html_may_hide_in_messages_without_a_content_type_or_with_html_or_multipart() {
        assert!(message_may_hold_html(b"Subject: x\r\n\r\nbody"));
        assert!(message_may_hold_html(
            b"Content-Type: text/html\r\n\r\nbody"
        ));
        assert!(message_may_hold_html(
            b"Content-Type: multipart/mixed; boundary=x\r\n\r\n"
        ));
        assert!(!message_may_hold_html(
            b"Content-Type: text/plain\r\n\r\nbody <img>"
        ));
    }
}
