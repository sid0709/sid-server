//! Delivering a message at `DATA` time: to an alias, as a reply, or on to the operator.

use sid_svc::secret::random_hex;

use crate::{
    address::normalize,
    message::{self, ForwardOptions, Parsed},
    outbound::{OutMail, SendError},
    smtp::{Peer, Reply, Transaction},
    store::{Counter, Route},
    tracking,
};

use super::{AppState, Kind, temp};

/// Messages bigger than this are not searched for tracking pixels (they are attachments).
const STRIP_LIMIT: usize = 8 << 20;
/// `Received` lines after which a message is taken for a loop.
const MAX_HOPS: usize = 50;

impl AppState {
    // ---- delivery ----------------------------------------------------------------------------

    pub(super) async fn deliver(&self, peer: &Peer, tx: Transaction, body: Vec<u8>) -> Reply {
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
}

pub(super) fn message_may_hold_html(raw: &[u8]) -> bool {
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
