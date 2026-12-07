//! Registration, the account itself, verification, deletion and export.

mod manage;
mod register;
mod verify;

pub use manage::{
    announce_removal, change_password, delete, export, reauthenticate, rotate_recovery_key, show,
};
pub use register::{
    DeviceBody, ParsedDevice, RecoveryBody, is_constraint, prelogin, register,
};
pub use verify::{send_verification, verify, verify_page};
