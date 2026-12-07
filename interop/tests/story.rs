//! The client library against the real service: everything a person does with an account, end to end.

use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, atomic::AtomicBool, mpsc},
    time::Duration,
};

use account::{
    Account, Collection, Error, ErrorKind, PlainRecord, SyncEngine, SyncStore,
    events::ServerEvent,
    schema::{
        BookmarkKind, BookmarkRecord, HistoryRecord, PasswordRecord, RecordIds, RemoteTab, Schema,
        SettingRecord, TabsRecord,
    },
    sync::MemoryStore,
};
use sid_interop::TestServer;

#[path = "story/accounts.rs"]
mod accounts;
#[path = "story/devices.rs"]
mod devices;
#[path = "story/integrity.rs"]
mod integrity;
#[path = "story/offline.rs"]
mod offline;
#[path = "story/send_tab.rs"]
mod send_tab;
#[path = "story/support.rs"]
mod support;

use support::*;
