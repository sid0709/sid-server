//! Registration, the account itself, verification, deletion and export, and the keys of provider accounts.

mod deletion;
mod identities;
mod key_copy;
mod keys;
mod manage;
mod register;
mod verify;

pub use deletion::{cancel as cancel_deletion, confirm as confirm_deletion, status as deletion};
pub use identities::{link, unlink};
pub use key_copy::{delete_key_copy, store_key_copy, take_key_copy};
pub use keys::{first_keys, recovery_enroll, reset_keys};
pub use manage::{announce_removal, change_password, delete, export, rotate_recovery_key, show};
pub use register::{DeviceBody, ParsedDevice, RecoveryBody, is_constraint, prelogin, register};
pub use verify::{send_verification, verify, verify_page};
