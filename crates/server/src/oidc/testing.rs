//! A pretend identity provider for tests: a throwaway 2048-bit RSA key (made for this purpose with `openssl genpkey`
//! and used nowhere else) that signs ID tokens, and the key set a [`super::KeyCache`] is given to check them. On only
//! under `cfg(test)` or the `testing` feature, which the interop suite turns on; the service never has it.

use base64::{
    Engine as _,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use ring::{
    rand::SystemRandom,
    rsa::{KeyPair, PublicKeyComponents},
    signature::RSA_PKCS1_SHA256,
};

use super::keys::Jwk;

/// The key id the pretend provider's tokens name.
pub const KID: &str = "sid-test-key-1";

/// PKCS#8 of the test key, base64 in lines.
const KEY: &[&str] = &[
    "MIIEvgIBADANBgkqhkiG9w0BAQEFAASCBKgwggSkAgEAAoIBAQC7C/9L4+phrk4Vyfl/NvY2qqv2UQi2i2MsiKE47jWb1hf++OUK",
    "5ZmuIF5IBEAu0afDiA8GPxN1ehb1TkZx8ERiTf9ZbWpiUbHFF+qSlsFRL/tWlUVZARzU5GhIOc2q9N6h2tPO/9wyUUZcuk76d6Ks",
    "zCH+x7mASxnLQGkvgEgN2TABLg3W7Sn8GEnJ42Pb7JZU18ldGfI+Vr2zuaBGFJ+sxzktBkK+VAuvUXsbTIQvuvgfv9sNPpgFAq5D",
    "F/XTF+YHP64G+QC/OgXlpFI3GvYN4R01SIWiIaX2jTZsYzu+7bFoXc6+k1+3W3Lx/O/5ipIxZK45i1PIZ0BAkZgajvkbAgMBAAEC",
    "ggEAY1sQFUPPsGtiVvieaxDK4GbwSTrqIe0QlQtOeGswVsL2pB2ZrJwhcfkHm8GGRlhfgOG4+Vxv/asInu0hRkyWRpGf3eTc6bTz",
    "dPorRAqITZPrMibAW3LX2c4qBpONyA2iZN9UO1R1ptS9R2w/n5QE+TzFogx9YMSDww9H0E+X9qJJTs7llWga5VZhryTjD/fQV/Ap",
    "zQ5J8Zi6tnsBj+BTWPc/6UPN3vZIy40RvqUN7gp9GvegvjBU67Li89JCNpRDNGTH9Q2SG9pC4mugY4BZ+vGD6Sx38YLpSAqDwnnZ",
    "HN5FzxPHl1Pof14ltSWSlQ7dJL+25GiQ2LZh8uVpnhevAQKBgQD24GB5wUkhzcQj0Dl7u7KmgOxCGGNZ0tn8CZ2q+dMnte5LSKLo",
    "kBVZXvFt1Fg9R0Q/yX+uBFujkztXSQHtgQooNDvIdYZhg5I5Q2yrPqquH4VGFP3snSegWNtNtx0gfzckOu5TM7aVtZjWGDUhHsxs",
    "tMR9XxsTZvkZ8UdszfNsOwKBgQDB9Zc3ZSq4v92NvZvFcGuWWUjZkCIOZ6TJyfQDGg9DPij2H+WjZ21DMxBi2RFsVK3SJxfC+tF1",
    "myrNYeIZjTf/eVujuTw1zHan6yYDC9jeznn4SWGuLwx5X06TVouWiYUsVTj06nchsuD2EnB5+PEEuKBXLihwnK2UG2f2gLE4oQKB",
    "gQDSR8AlNRujrW6ZyqyL1g6PgFS836UQR2bhJRelIHJY6r/0ZARO7xsgKpyeHjaiy2c4pdsZUCD2LVxoNolr0XPjVsptLp2txbHx",
    "EJspKZGcCsEsNokq15l/HPB/O6+VlIZVV9TUDcJBtpJeGfR3J5KcLUUIPNAFMLqQ/FEIPkxPLQKBgE5A0J6X4XGibzfFfPhej/mb",
    "0il83lCjfjevlBRASlId3RbX7aVMkCehjYXkAASN8YctIIgY+7MQRGeSi081y5b2FoPqsyEdee3rkG2ANSJHeawzpwZIkybQzfnh",
    "2/WDTEiDpbQieKgO7HY7IEgFqO/3sTEbPVOZ0upDWGF6sIWhAoGBALeHLeEs6AhYPhc1K8XaCMFDzQ57erS2EsE9eZam6Fv7jaXA",
    "nZU9OtnO5zVW25Z4FzS577rSV1TnJcQE8Oy8QRNLargeQ2/LN5CHw/YcgJ0vDCi3T+YWip2UP8gI1S/T4fSg9J9Siq5nErtR0hQV",
    "uGJwGNG8M/qrWI0yA19czxmU",
];

fn key_pair() -> KeyPair {
    let der = STANDARD
        .decode(KEY.concat())
        .expect("the test key is base64");
    KeyPair::from_pkcs8(&der).expect("the test key is PKCS#8 RSA")
}

/// The test key's modulus and exponent, big-endian.
pub fn public_key() -> (Vec<u8>, Vec<u8>) {
    let components: PublicKeyComponents<Vec<u8>> = key_pair().public().into();
    (components.n, components.e)
}

/// The key set a provider would publish for the test key.
pub fn jwks() -> Vec<Jwk> {
    let (n, e) = public_key();
    vec![Jwk {
        kty: "RSA".into(),
        kid: Some(KID.into()),
        alg: Some("RS256".into()),
        n: Some(URL_SAFE_NO_PAD.encode(n)),
        e: Some(URL_SAFE_NO_PAD.encode(e)),
    }]
}

/// An RS256 ID token with these claims, signed with the test key.
pub fn sign(claims: &serde_json::Value) -> String {
    let header = URL_SAFE_NO_PAD.encode(format!(r#"{{"alg":"RS256","kid":"{KID}","typ":"JWT"}}"#));
    let payload = URL_SAFE_NO_PAD.encode(claims.to_string());
    let input = format!("{header}.{payload}");
    let pair = key_pair();
    let mut signature = vec![0; pair.public().modulus_len()];
    pair.sign(
        &RSA_PKCS1_SHA256,
        &SystemRandom::new(),
        input.as_bytes(),
        &mut signature,
    )
    .expect("the test key signs");
    format!("{input}.{}", URL_SAFE_NO_PAD.encode(signature))
}

/// A throwaway P-256 key, as Apple gives a Sign in with Apple key (PKCS #8 in PEM), and its public half.
pub fn apple_key() -> (super::AppleKeyConfig, Vec<u8>) {
    use ring::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair as _};
    let random = SystemRandom::new();
    let der = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &random)
        .expect("a P-256 key");
    let pair = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, der.as_ref(), &random)
        .expect("the key reads back");
    let pem = format!(
        "-----BEGIN PRIVATE KEY-----\n{}\n-----END PRIVATE KEY-----\n",
        STANDARD.encode(der.as_ref())
    );
    let config = super::AppleKeyConfig {
        team_id: "TEAM123456".into(),
        key_id: "KEY1234567".into(),
        pem: zeroize::Zeroizing::new(pem),
    };
    (config, pair.public_key().as_ref().to_vec())
}
