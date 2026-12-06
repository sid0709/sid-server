//! TLS for the SMTP port (STARTTLS), with the certificate reloaded when its files change.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, RwLock},
    time::{Duration, SystemTime},
};

use rustls::pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject};
use sid_svc::shutdown::Shutdown;
use tokio_rustls::TlsAcceptor;

/// The *ring* provider. rustls marks it deprecated because it has no post-quantum key exchange;
/// SMTP between servers uses classical TLS 1.2/1.3, and *ring* builds everywhere without a C++
/// toolchain.
#[allow(deprecated)]
fn provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

/// A server configuration from a certificate chain and a key, both PEM files.
pub fn build_acceptor(cert: &Path, key: &Path) -> Result<TlsAcceptor, String> {
    let certs: Vec<CertificateDer<'static>> = CertificateDer::pem_file_iter(cert)
        .map_err(|error| format!("cannot read the certificate file: {error}"))?
        .collect::<Result<_, _>>()
        .map_err(|error| format!("the certificate file is not valid PEM: {error}"))?;
    if certs.is_empty() {
        return Err("the certificate file holds no certificate".into());
    }
    let key = PrivateKeyDer::from_pem_file(key)
        .map_err(|error| format!("cannot read the key file: {error}"))?;
    let config = rustls::ServerConfig::builder_with_provider(provider())
        .with_safe_default_protocol_versions()
        .map_err(|error| error.to_string())?
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .map_err(|error| format!("the certificate and key do not fit: {error}"))?;
    Ok(TlsAcceptor::from(Arc::new(config)))
}

/// The acceptor in use, replaced when the files change.
pub struct TlsState {
    acceptor: RwLock<TlsAcceptor>,
}

impl TlsState {
    pub fn new(acceptor: TlsAcceptor) -> Self {
        Self {
            acceptor: RwLock::new(acceptor),
        }
    }

    pub fn acceptor(&self) -> TlsAcceptor {
        self.acceptor
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }

    fn replace(&self, acceptor: TlsAcceptor) {
        *self
            .acceptor
            .write()
            .unwrap_or_else(|error| error.into_inner()) = acceptor;
    }
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path)
        .and_then(|meta| meta.modified())
        .ok()
}

/// Looks at the files every `every` and loads them again when either has a new modification
/// time (a certificate renewed by certbot or Caddy is picked up without a restart). A file that
/// does not load leaves the certificate in use.
pub async fn watch(
    state: Arc<TlsState>,
    cert: PathBuf,
    key: PathBuf,
    every: Duration,
    stop: Shutdown,
) {
    let mut seen = (modified(&cert), modified(&key));
    loop {
        tokio::select! {
            () = stop.wait() => return,
            () = tokio::time::sleep(every) => {}
        }
        let now = (modified(&cert), modified(&key));
        if now == seen {
            continue;
        }
        match build_acceptor(&cert, &key) {
            Ok(acceptor) => {
                state.replace(acceptor);
                seen = now;
                tracing::info!("the SMTP TLS certificate was reloaded");
            }
            Err(error) => {
                tracing::warn!(%error, "the new SMTP TLS certificate cannot be used yet, keeping the old one");
            }
        }
    }
}
