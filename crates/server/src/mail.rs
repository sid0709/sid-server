//! Mail for address verification. The server never sends anything else.

use std::sync::{Arc, Mutex};

use crate::config::Config;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mail {
    pub to: String,
    pub subject: String,
    pub text: String,
}

#[derive(Debug, thiserror::Error)]
#[error("mail was not sent: {0}")]
pub struct MailError(pub String);

/// Sends a mail. Implementations block: the caller runs them on a blocking thread.
pub trait Mailer: Send + Sync {
    fn send(&self, mail: Mail) -> Result<(), MailError>;
}

/// Mail is off: nothing is sent.
pub struct DisabledMailer;

impl Mailer for DisabledMailer {
    fn send(&self, _mail: Mail) -> Result<(), MailError> {
        Err(MailError("no mail account is configured".into()))
    }
}

/// Keeps what would have been sent (tests).
#[derive(Default)]
pub struct MemoryMailer {
    sent: Mutex<Vec<Mail>>,
}

impl MemoryMailer {
    pub fn sent(&self) -> Vec<Mail> {
        self.sent
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}

impl Mailer for MemoryMailer {
    fn send(&self, mail: Mail) -> Result<(), MailError> {
        self.sent
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(mail);
        Ok(())
    }
}

#[cfg(feature = "smtp")]
pub struct SmtpMailer {
    transport: lettre::SmtpTransport,
    from: lettre::message::Mailbox,
}

#[cfg(feature = "smtp")]
impl SmtpMailer {
    /// `hello` is the name the server introduces itself by (EHLO): the public host name, never the machine's own.
    pub fn new(url: &str, from: &str, hello: &str) -> Result<Self, MailError> {
        use lettre::transport::smtp::extension::ClientId;
        let transport = lettre::SmtpTransport::from_url(url)
            .map_err(|error| MailError(format!("SID_SMTP_URL: {error}")))?
            .hello_name(ClientId::Domain(hello.to_owned()))
            .build();
        let from = from
            .parse()
            .map_err(|error| MailError(format!("SID_SMTP_FROM: {error}")))?;
        Ok(Self { transport, from })
    }
}

#[cfg(feature = "smtp")]
impl Mailer for SmtpMailer {
    fn send(&self, mail: Mail) -> Result<(), MailError> {
        use lettre::Transport as _;
        let to = mail
            .to
            .parse()
            .map_err(|_| MailError("recipient address".into()))?;
        let message = lettre::Message::builder()
            .from(self.from.clone())
            .to(to)
            .subject(mail.subject)
            .body(mail.text)
            .map_err(|error| MailError(error.to_string()))?;
        self.transport
            .send(&message)
            .map(|_| ())
            .map_err(|error| MailError(error.to_string()))
    }
}

/// The mailer the configuration asks for.
pub fn from_config(config: &Config) -> Result<Arc<dyn Mailer>, MailError> {
    #[cfg(feature = "smtp")]
    if let Some(smtp) = &config.smtp {
        let host = config
            .public_url
            .split_once("://")
            .map_or(config.public_url.as_str(), |(_, rest)| rest)
            .split(['/', ':'])
            .next()
            .filter(|host| !host.is_empty())
            .unwrap_or("localhost");
        return Ok(Arc::new(SmtpMailer::new(&smtp.url, &smtp.from, host)?));
    }
    #[cfg(not(feature = "smtp"))]
    if config.smtp.is_some() {
        return Err(MailError("this build has no SMTP support".into()));
    }
    Ok(Arc::new(DisabledMailer))
}

/// The text of the verification mail.
pub fn verification_mail(to: &str, link: &str) -> Mail {
    Mail {
        to: to.to_owned(),
        subject: "Confirm your email address for Sid".into(),
        text: format!(
            "Open this link to confirm your email address for your Sid account:\n\n{link}\n\n\
             The link works once and expires in 24 hours. If you did not create a Sid account, ignore this mail.\n"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_memory_mailer_keeps_what_it_is_given() {
        let mailer = MemoryMailer::default();
        mailer
            .send(verification_mail("a@b.c", "https://x/verify?token=1"))
            .unwrap();
        assert_eq!(mailer.sent().len(), 1);
        assert!(mailer.sent()[0].text.contains("https://x/verify?token=1"));
        assert!(
            DisabledMailer
                .send(verification_mail("a@b.c", "x"))
                .is_err()
        );
    }

    #[test]
    fn no_mail_account_means_no_mailer() {
        let config = Config::for_tests();
        let mailer = from_config(&config).unwrap();
        assert!(mailer.send(verification_mail("a@b.c", "x")).is_err());
    }
}
