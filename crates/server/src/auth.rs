//! Passwords, sessions and the extractors that authenticate a request.

use std::net::{IpAddr, SocketAddr};

use argon2::{Algorithm, Argon2, Params, Version};
use axum::{
    extract::{ConnectInfo, FromRequestParts},
    http::{HeaderMap, header::AUTHORIZATION, request::Parts},
};
use rusqlite::Transaction;
use serde::Serialize;
use sid_token::{Claims, bearer, scope};
use subtle::ConstantTimeEq;

use crate::{
    error::{ApiError, ApiResult},
    state::AppState,
    store::{
        accounts::Verifier,
        devices::{self, DeviceRow},
        tokens,
    },
    util::{encode, random_bytes, sha256},
};

/// The parameters of the server-side verifier: the OWASP minimum, because `auth_key` is already the output of a
/// slow derivation on the client.
pub const VERIFIER_PARAMS: (u32, u32, u32) = (19_456, 2, 1);

/// The scopes of a device that holds the account key.
pub const ENROLLED_SCOPES: [&str; 5] = [
    scope::ACCOUNT,
    scope::SYNC,
    scope::INBOX,
    scope::ALIAS,
    scope::RELAY,
];

/// Every scope a session may carry.
pub const ALL_SCOPES: [&str; 6] = [
    scope::ACCOUNT,
    scope::SYNC,
    scope::INBOX,
    scope::ALIAS,
    scope::RELAY,
    scope::JOIN,
];

/// What a device may hold: everything once it holds the account key; before that, managing the account and (an app,
/// not the website, which never holds keys) getting the key (`docs/federated-sign-in.md` 5).
pub fn allowed_scopes(device: &DeviceRow) -> Vec<String> {
    let scopes: &[&str] = if device.enrolled {
        &ENROLLED_SCOPES
    } else if device.platform == "web" {
        &[scope::ACCOUNT]
    } else {
        &[scope::ACCOUNT, scope::JOIN]
    };
    scopes.iter().map(|scope| (*scope).to_owned()).collect()
}

fn argon2id(secret: &[u8], salt: &[u8], (m, t, p): (u32, u32, u32)) -> Option<[u8; 32]> {
    let params = Params::new(m, t, p, Some(32)).ok()?;
    let mut out = [0u8; 32];
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(secret, salt, &mut out)
        .ok()?;
    Some(out)
}

/// What an unknown email is checked against: a verifier of random bytes with the real parameters, so that the time
/// taken is the same as for a real account.
pub fn dummy_verifier() -> Verifier {
    let salt = random_bytes::<16>();
    Verifier {
        salt: salt.to_vec(),
        hash: random_bytes::<32>().to_vec(),
        m: VERIFIER_PARAMS.0,
        t: VERIFIER_PARAMS.1,
        p: VERIFIER_PARAMS.2,
    }
}

/// A new verifier for `secret` with a random salt. Runs on a blocking thread, at most a few at a time.
pub async fn hash_secret(state: &AppState, secret: Vec<u8>) -> ApiResult<Verifier> {
    let _permit = state
        .hashing
        .acquire()
        .await
        .map_err(|_| ApiError::unavailable())?;
    tokio::task::spawn_blocking(move || {
        let salt = random_bytes::<16>();
        let hash = argon2id(&secret, &salt, VERIFIER_PARAMS)
            .ok_or_else(|| ApiError::internal("password hashing failed"))?;
        Ok(Verifier {
            salt: salt.to_vec(),
            hash: hash.to_vec(),
            m: VERIFIER_PARAMS.0,
            t: VERIFIER_PARAMS.1,
            p: VERIFIER_PARAMS.2,
        })
    })
    .await
    .map_err(|_| ApiError::internal("password hashing failed"))?
}

/// Whether `secret` is what `verifier` was made from, compared in constant time.
pub async fn verify_secret(
    state: &AppState,
    secret: Vec<u8>,
    verifier: Verifier,
) -> ApiResult<bool> {
    let _permit = state
        .hashing
        .acquire()
        .await
        .map_err(|_| ApiError::unavailable())?;
    tokio::task::spawn_blocking(move || {
        let computed = argon2id(
            &secret,
            &verifier.salt,
            (verifier.m, verifier.t, verifier.p),
        )
        .ok_or_else(|| ApiError::internal("password hashing failed"))?;
        Ok(bool::from(computed.as_slice().ct_eq(&verifier.hash)))
    })
    .await
    .map_err(|_| ApiError::internal("password hashing failed"))?
}

/// The `session` object of every sign-in answer.
#[derive(Debug, Serialize)]
pub struct SessionJson {
    pub access_token: String,
    pub access_expires_at: u64,
    pub refresh_token: String,
    pub refresh_expires_at: u64,
    pub scopes: Vec<String>,
}

/// A fresh refresh token and access token for a device, inside the caller's transaction.
pub fn issue_session(
    tx: &Transaction<'_>,
    state: &AppState,
    account: &str,
    device: &str,
    family: &str,
    scopes: &[String],
    now: u64,
) -> ApiResult<SessionJson> {
    let refresh = random_bytes::<32>();
    let refresh_expires_at = now + state.config.refresh_ttl_seconds;
    tokens::insert_refresh(
        tx,
        &sha256(&refresh),
        family,
        device,
        account,
        now,
        refresh_expires_at,
    )?;
    Ok(SessionJson {
        access_token: access_token(state, account, device, scopes, now),
        access_expires_at: now + state.config.access_ttl_seconds,
        refresh_token: encode(refresh),
        refresh_expires_at,
        scopes: scopes.to_vec(),
    })
}

pub fn access_token(
    state: &AppState,
    account: &str,
    device: &str,
    scopes: &[String],
    now: u64,
) -> String {
    state.signer.sign(&Claims {
        sub: account.to_owned(),
        dev: device.to_owned(),
        scp: scopes.to_vec(),
        iat: now,
        exp: now + state.config.access_ttl_seconds,
    })
}

pub fn default_scopes() -> Vec<String> {
    ENROLLED_SCOPES
        .iter()
        .map(|scope| (*scope).to_owned())
        .collect()
}

/// The account and device a request's access token names. The device must still exist: removing it ends its
/// sessions at once. The scopes are the token's, cut to what the device may hold now.
#[derive(Clone, Debug)]
pub struct Auth {
    pub account_id: String,
    pub device_id: String,
    pub scopes: Vec<String>,
    pub expires_at: u64,
    /// Whether the device holds the account key.
    pub enrolled: bool,
}

impl Auth {
    pub fn require(&self, scope: &str) -> ApiResult<()> {
        if self.scopes.iter().any(|have| have == scope) {
            Ok(())
        } else {
            Err(ApiError::forbidden())
        }
    }
}

impl FromRequestParts<AppState> for Auth {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let header = parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .ok_or_else(ApiError::unauthorized)?;
        let token = bearer(header).ok_or_else(ApiError::unauthorized)?;
        let now = state.clock.now();
        let claims = state
            .verifier
            .verify(token, now)
            .map_err(|_| ApiError::unauthorized())?;
        let (account, device) = (claims.sub.clone(), claims.dev.clone());
        let row = state
            .db
            .run(move |conn| match devices::get(conn, &device)? {
                Some(row) if row.account_id == account => {
                    devices::touch(conn, &device, now)?;
                    Ok(row)
                }
                _ => Err(ApiError::unauthorized()),
            })
            .await?;
        let allowed = allowed_scopes(&row);
        Ok(Self {
            account_id: claims.sub,
            device_id: claims.dev,
            scopes: claims
                .scp
                .into_iter()
                .filter(|scope| allowed.contains(scope))
                .collect(),
            expires_at: claims.exp,
            enrolled: row.enrolled,
        })
    }
}

/// The address a request came from, for rate limits only (IPv6 is cut to its /64).
#[derive(Clone, Debug)]
pub struct ClientAddr(pub String);

fn network_of(address: IpAddr) -> String {
    match address {
        IpAddr::V4(v4) => v4.to_string(),
        IpAddr::V6(v6) => {
            let segments = v6.segments();
            format!(
                "{:x}:{:x}:{:x}:{:x}::/64",
                segments[0], segments[1], segments[2], segments[3]
            )
        }
    }
}

fn forwarded(headers: &HeaderMap) -> Option<IpAddr> {
    // The proxy in front appends the address it saw; the last entry is the one to trust.
    headers
        .get("x-forwarded-for")?
        .to_str()
        .ok()?
        .rsplit(',')
        .next()?
        .trim()
        .parse()
        .ok()
}

impl FromRequestParts<AppState> for ClientAddr {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        if state.config.trust_proxy
            && let Some(address) = forwarded(&parts.headers)
        {
            return Ok(Self(network_of(address)));
        }
        let peer = parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map(|ConnectInfo(address)| network_of(address.ip()));
        Ok(Self(peer.unwrap_or_else(|| "local".into())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_cut_to_their_network() {
        assert_eq!(network_of("203.0.113.9".parse().unwrap()), "203.0.113.9");
        assert_eq!(
            network_of("2001:db8:1:2:aaaa:bbbb:cccc:dddd".parse().unwrap()),
            "2001:db8:1:2::/64"
        );
    }

    #[test]
    fn the_last_forwarded_address_is_the_trusted_one() {
        let mut headers = HeaderMap::new();
        headers.insert("x-forwarded-for", "1.2.3.4, 10.0.0.1".parse().unwrap());
        assert_eq!(forwarded(&headers), Some("10.0.0.1".parse().unwrap()));
        headers.insert("x-forwarded-for", "garbage".parse().unwrap());
        assert_eq!(forwarded(&headers), None);
        assert_eq!(forwarded(&HeaderMap::new()), None);
    }

    #[test]
    fn argon2_is_deterministic_for_one_salt() {
        let one = argon2id(b"secret", b"0123456789abcdef", (19_456, 2, 1)).unwrap();
        let two = argon2id(b"secret", b"0123456789abcdef", (19_456, 2, 1)).unwrap();
        let other = argon2id(b"secret", b"0123456789abcdeg", (19_456, 2, 1)).unwrap();
        assert_eq!(one, two);
        assert_ne!(one, other);
    }
}
