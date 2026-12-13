//! Wakes the devices that wait on the event stream (protocol 9). Nothing here carries content: an event only says
//! that something changed.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use tokio::sync::broadcast;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// A collection has a new head.
    Sync { collection: String, head: u64 },
    /// A message arrived in a device's inbox.
    Inbox {
        device: String,
        id: String,
        seq: u64,
    },
    /// A device was removed: its streams end.
    DeviceRemoved { device: String },
    /// The account was deleted: every stream ends.
    AccountDeleted,
    /// A device without the account key asks for it: the enrolled devices are told.
    Join { id: String },
    /// A join request moved on (a nonce was given or revealed, or it was answered): whoever waits on it is told.
    JoinUpdate { id: String },
    /// A deletion of the account was asked for or cancelled: the enrolled devices look.
    Deletion,
}

struct Entry {
    tx: broadcast::Sender<Event>,
    streams: usize,
    online: HashMap<String, usize>,
}

#[derive(Default)]
pub struct Hub {
    accounts: Mutex<HashMap<String, Entry>>,
}

/// A stream's place at the hub. Dropping it frees the place.
pub struct Subscription {
    pub events: broadcast::Receiver<Event>,
    _guard: Guard,
}

struct Guard {
    hub: Arc<Hub>,
    account: String,
    device: String,
}

impl Drop for Guard {
    fn drop(&mut self) {
        let mut accounts = self
            .hub
            .accounts
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(entry) = accounts.get_mut(&self.account) {
            entry.streams = entry.streams.saturating_sub(1);
            if let Some(count) = entry.online.get_mut(&self.device) {
                *count = count.saturating_sub(1);
                if *count == 0 {
                    entry.online.remove(&self.device);
                }
            }
            if entry.streams == 0 {
                accounts.remove(&self.account);
            }
        }
    }
}

impl Hub {
    /// Tells every stream of the account. Nobody listening is not an error.
    pub fn publish(&self, account: &str, event: Event) {
        let accounts = self
            .accounts
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(entry) = accounts.get(account) {
            let _ = entry.tx.send(event);
        }
    }

    /// A place on the account's stream, or none when it already has `max_streams`.
    pub fn subscribe(
        self: &Arc<Self>,
        account: &str,
        device: &str,
        max_streams: usize,
    ) -> Option<Subscription> {
        let mut accounts = self
            .accounts
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let entry = accounts.entry(account.to_owned()).or_insert_with(|| Entry {
            tx: broadcast::channel(64).0,
            streams: 0,
            online: HashMap::new(),
        });
        if entry.streams >= max_streams {
            return None;
        }
        entry.streams += 1;
        *entry.online.entry(device.to_owned()).or_default() += 1;
        Some(Subscription {
            events: entry.tx.subscribe(),
            _guard: Guard {
                hub: Arc::clone(self),
                account: account.to_owned(),
                device: device.to_owned(),
            },
        })
    }

    /// Whether the device has a stream open right now (so a push notification is not needed).
    pub fn is_online(&self, account: &str, device: &str) -> bool {
        let accounts = self
            .accounts
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        accounts
            .get(account)
            .is_some_and(|entry| entry.online.contains_key(device))
    }

    /// Streams open across all accounts (for the metrics line).
    pub fn open_streams(&self) -> usize {
        let accounts = self
            .accounts
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        accounts.values().map(|entry| entry.streams).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn events_reach_every_stream_of_the_account_only() {
        let hub = Arc::new(Hub::default());
        let mut first = hub.subscribe("a", "d1", 8).unwrap();
        let mut second = hub.subscribe("a", "d2", 8).unwrap();
        let mut other = hub.subscribe("b", "d3", 8).unwrap();
        hub.publish(
            "a",
            Event::Sync {
                collection: "bookmarks".into(),
                head: 4,
            },
        );
        let expected = Event::Sync {
            collection: "bookmarks".into(),
            head: 4,
        };
        assert_eq!(first.events.recv().await.unwrap(), expected);
        assert_eq!(second.events.recv().await.unwrap(), expected);
        assert!(other.events.try_recv().is_err());
        assert!(hub.is_online("a", "d1"));
        assert!(!hub.is_online("a", "d9"));
        assert_eq!(hub.open_streams(), 3);
    }

    #[tokio::test]
    async fn streams_are_limited_and_freed_on_drop() {
        let hub = Arc::new(Hub::default());
        let one = hub.subscribe("a", "d1", 2).unwrap();
        let two = hub.subscribe("a", "d1", 2).unwrap();
        assert!(hub.subscribe("a", "d2", 2).is_none());
        drop(one);
        assert!(hub.is_online("a", "d1"));
        let three = hub.subscribe("a", "d2", 2).unwrap();
        drop(two);
        assert!(!hub.is_online("a", "d1"));
        drop(three);
        assert_eq!(hub.open_streams(), 0);
        hub.publish("a", Event::AccountDeleted);
    }
}
