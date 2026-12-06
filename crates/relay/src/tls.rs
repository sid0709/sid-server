//! TLS for the proxy listener (so that the token and the destinations do not cross the network in
//! the clear), and TLS towards an `https://` upstream.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, RwLock},
    time::{Duration, SystemTime},
};

use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName, pem::PemObject};
use sid_svc::shutdown::Shutdown;
use tokio_rustls::{TlsAcceptor, TlsConnector};

/// The *ring* provider. rustls marks it deprecated because it has no post-quantum key exchange;
/// the proxy needs classical TLS 1.2/1.3 with X25519 and ECDHE only, and *ring* builds everywhere
/// without a C++ toolchain, which is why it is chosen over aws-lc-rs.
#[allow(deprecated)]
fn provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

/// A server configuration from a certificate chain and a key, both PEM files. The only protocol
/// offered by ALPN is HTTP/1.1.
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
    let mut config = rustls::ServerConfig::builder_with_provider(provider())
        .with_safe_default_protocol_versions()
        .map_err(|error| error.to_string())?
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .map_err(|error| format!("the certificate and key do not fit: {error}"))?;
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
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

/// Looks at the certificate and key files every `every` and loads them again when either has a
/// new modification time (a certificate renewed by Caddy or certbot is picked up without a
/// restart). A file that does not load leaves the certificate in use.
pub async fn watch(
    state: Arc<TlsState>,
    cert: PathBuf,
    key: PathBuf,
    every: Duration,
    stop: Shutdown,
) {
    // Never a busy loop, whatever was configured.
    let every = every.max(Duration::from_millis(10));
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
                tracing::info!("the TLS certificate was reloaded");
            }
            Err(error) => {
                // Try again at the next look: the two files are often replaced one after the other.
                tracing::warn!(%error, "the new TLS certificate cannot be used yet, keeping the old one");
            }
        }
    }
}

/// A client configuration for the connection to an `https://` upstream: the public web roots,
/// plus any extra roots (DER) given.
pub fn client_connector(extra_roots: &[Vec<u8>]) -> Result<TlsConnector, String> {
    let mut roots: rustls::RootCertStore = webpki_roots::TLS_SERVER_ROOTS.iter().cloned().collect();
    for der in extra_roots {
        roots
            .add(CertificateDer::from(der.clone()))
            .map_err(|error| format!("an extra root certificate is not usable: {error}"))?;
    }
    let config = rustls::ClientConfig::builder_with_provider(provider())
        .with_safe_default_protocol_versions()
        .map_err(|error| error.to_string())?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(TlsConnector::from(Arc::new(config)))
}

/// The name TLS checks the upstream's certificate against.
pub fn server_name(host: &str) -> Result<ServerName<'static>, String> {
    ServerName::try_from(host.to_owned()).map_err(|_| format!("{host} is not a name TLS can check"))
}
