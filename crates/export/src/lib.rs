//! JSON export of stored application knowledge.

pub fn export() -> std::io::Result<()> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "JSON export is not implemented",
    ))
}
