//! Unit tests of the store, by topic.

mod accounts;
mod aliases;
mod contacts;

use super::*;
use crate::crypto::sha256;

const NOW: u64 = 1_800_000_000;

fn store() -> Store {
    Store::open_in_memory(Arc::new(Vault::new(&[3; 32])), "alias.test").unwrap()
}

async fn verified(store: &Store, account: &str, email: &str) {
    let hash = sha256(format!("token-{account}").as_bytes());
    store
        .set_pending_address(account, email, hash, NOW)
        .await
        .unwrap();
    assert_eq!(
        store.confirm_address(hash, NOW + 5).await.unwrap(),
        ConfirmOutcome::Confirmed
    );
}

fn local_of(alias: &Alias) -> String {
    alias.address.split('@').next().unwrap().to_owned()
}
