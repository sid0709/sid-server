//! Checking a recipient at `RCPT` time: what the address is for and whether it may receive mail.

use crate::{
    address::{normalize, split},
    smtp::{Peer, Reply, Transaction},
    store::{Counter, Route, Target},
};

use super::{AppState, Kind, temp};

/// How far back a bounce address still works, in days.
const BOUNCE_DAYS: u64 = 7;

impl AppState {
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

    pub(super) fn classify(&self, to: &str) -> Option<Kind> {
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

    pub(super) async fn store_failed(&self, error: impl std::fmt::Display) -> Reply {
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

    pub(super) async fn check_recipient(
        &self,
        peer: &Peer,
        tx: &Transaction,
        to: &str,
    ) -> Result<(), Reply> {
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
}
