//! Environment management and sandboxed process execution.

mod config;
mod data_folder;

pub use config::{Configuration, TrustedSettings};
pub use data_folder::DataFolder;
