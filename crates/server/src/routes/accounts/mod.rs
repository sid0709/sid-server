//! Registration, the account itself, verification, deletion and export, and the keys of provider accounts.

mod identities;
mod keys;
mod manage;
mod register;
mod verify;

pub use identities::{link, unlink};
pub use keys::{first_keys, recovery_enroll, reset_keys};
pub use manage::{announce_removal, change_password, delete, export, rotate_recovery_key, show};
pub use register::{DeviceBody, ParsedDevice, RecoveryBody, is_constraint, prelogin, register};
pub use verify::{send_verification, verify, verify_page};
