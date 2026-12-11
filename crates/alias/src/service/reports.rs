//! Delivery reports and mail for the operator: bounces, abuse reports and complaints.

use sid_svc::secret::random_hex;

use crate::{
    address::split,
    message::{self, ForwardOptions, Parsed},
    outbound::{OutMail, SendError},
    smtp::{Peer, Reply},
};

use super::AppState;

impl AppState {
    /// A delivery report for a message sent from an alias. Never forwarded (it can name the real
    /// address): only counted, and an alias that keeps bouncing is switched off.
    pub(super) async fn deliver_bounce(&self, alias_id: &str, report: &[u8]) -> Reply {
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
    pub(super) async fn deliver_to_operator(
        &self,
        peer: &Peer,
        name: &str,
        body: Vec<u8>,
    ) -> Reply {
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

/// Whether the message is an abuse report (RFC 5965, `multipart/report; report-type=feedback-report`).
pub(super) fn is_feedback_report(raw: &[u8]) -> bool {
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
