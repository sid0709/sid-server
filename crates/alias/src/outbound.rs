//! The way out: handing a message to the configured outbound mail server (Amazon SES, SendGrid,
//! a Postfix, any SMTP server that takes mail from this one).

use std::{future::Future, pin::Pin, sync::Arc, time::Duration};

use lettre::{
    Address, SmtpTransport, Transport as _, address::Envelope,
    transport::smtp::authentication::Credentials,
};

use crate::config::{OutConfig, OutTls};

/// A message to send.
#[derive(Clone, Debug)]
pub struct OutMail {
    /// The envelope sender (where delivery reports go); empty for the null sender.
    pub from: String,
    /// The envelope recipient.
    pub to: String,
    /// The whole message, CRLF line breaks.
    pub raw: Vec<u8>,
}

#[derive(Debug, thiserror::Error)]
pub enum SendError {
    /// Try again later: the relay is busy, unreachable or said 4xx.
    #[error("temporary failure: {0}")]
    Temporary(String),
    /// Do not try again: the relay said 5xx.
    #[error("permanent failure: {0}")]
    Permanent(String),
}

pub type SendFuture<'a> = Pin<Box<dyn Future<Output = Result<(), SendError>> + Send + 'a>>;

pub trait Outbound: Send + Sync + 'static {
    fn send(&self, mail: OutMail) -> SendFuture<'_>;
}

/// Sends through an SMTP server with `lettre` (its own thread pool, a few connections kept open).
pub struct SmtpOutbound {
    transport: Arc<SmtpTransport>,
}

impl SmtpOutbound {
    pub fn new(config: &OutConfig) -> Result<Self, String> {
        let builder = match config.tls {
            OutTls::StartTls => SmtpTransport::starttls_relay(&config.host),
            OutTls::Tls => SmtpTransport::relay(&config.host),
            OutTls::None => Ok(SmtpTransport::builder_dangerous(&config.host)),
        }
        .map_err(|error| format!("cannot set up the outbound relay: {error}"))?;
        let mut builder = builder
            .port(config.port)
            .timeout(Some(config.timeout.max(Duration::from_secs(1))));
        if let (Some(user), Some(password)) = (&config.user, &config.password) {
            builder = builder.credentials(Credentials::new(user.clone(), password.clone()));
        }
        Ok(Self {
            transport: Arc::new(builder.build()),
        })
    }
}

fn address(text: &str) -> Result<Address, SendError> {
    text.parse::<Address>()
        .map_err(|error| SendError::Permanent(format!("bad address: {error}")))
}

impl Outbound for SmtpOutbound {
    fn send(&self, mail: OutMail) -> SendFuture<'_> {
        let transport = Arc::clone(&self.transport);
        Box::pin(async move {
            let from = if mail.from.is_empty() {
                None
            } else {
                Some(address(&mail.from)?)
            };
            let envelope = Envelope::new(from, vec![address(&mail.to)?])
                .map_err(|error| SendError::Permanent(error.to_string()))?;
            let result =
                tokio::task::spawn_blocking(move || transport.send_raw(&envelope, &mail.raw))
                    .await
                    .map_err(|error| {
                        SendError::Temporary(format!("the send task failed: {error}"))
                    })?;
            match result {
                Ok(_) => Ok(()),
                // Without the relay's words: they can name the real address.
                Err(error) if error.is_permanent() => Err(SendError::Permanent(format!(
                    "the relay refused the message ({})",
                    error
                        .status()
                        .map_or_else(|| "no code".to_owned(), |code| code.to_string())
                ))),
                Err(error) => Err(SendError::Temporary(format!(
                    "the relay did not take the message ({})",
                    error
                        .status()
                        .map_or_else(|| "no reply".to_owned(), |code| code.to_string())
                ))),
            }
        })
    }
}

/// A test double: remembers what was sent, and can be told to fail.
#[derive(Default)]
pub struct Capture {
    pub sent: std::sync::Mutex<Vec<OutMail>>,
    pub fail: std::sync::Mutex<Option<bool>>,
}

impl Capture {
    pub fn sent(&self) -> Vec<OutMail> {
        self.sent.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Makes the next sends fail: `Some(true)` for a temporary failure, `Some(false)` for a
    /// permanent one, `None` to work again.
    pub fn fail_with(&self, kind: Option<bool>) {
        *self.fail.lock().unwrap_or_else(|e| e.into_inner()) = kind;
    }
}

impl Outbound for Capture {
    fn send(&self, mail: OutMail) -> SendFuture<'_> {
        Box::pin(async move {
            match *self.fail.lock().unwrap_or_else(|e| e.into_inner()) {
                Some(true) => return Err(SendError::Temporary("test".into())),
                Some(false) => return Err(SendError::Permanent("test".into())),
                None => {}
            }
            self.sent
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(mail);
            Ok(())
        })
    }
}
