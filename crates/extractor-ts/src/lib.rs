//! Structural extraction from TypeScript source.

pub fn extract() -> std::io::Result<()> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "TypeScript extraction is not implemented",
    ))
}

#[cfg(all(test, unix))]
mod tests;

#[cfg(unix)]
mod walker;
#[cfg(unix)]
pub use walker::walk_files;
