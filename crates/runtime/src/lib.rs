//! Environment management and sandboxed process execution.

mod config;
mod data_folder;
mod tools;

pub use config::{Configuration, TrustedSettings};
pub use data_folder::DataFolder;
pub use tools::{OPENGREP, Pin};
