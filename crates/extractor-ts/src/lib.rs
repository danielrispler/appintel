//! Structural extraction from TypeScript and JavaScript source.
//!
//! Ported from the E2 arm X prototype: Oxc parses and binds the source, the Oxc
//! resolver follows imports, and framework-API rules emit the seven fact classes.
//! The analysed repository is read, never executed, and must not contain
//! `node_modules`.

/// The extractor's name and version. Reused extraction results are keyed on them.
pub const NAME: &str = env!("CARGO_PKG_NAME");
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(unix)]
mod ast;
#[cfg(unix)]
mod facts;
#[cfg(unix)]
mod graph;
#[cfg(unix)]
mod index;
#[cfg(unix)]
mod modules;
#[cfg(unix)]
mod orm;
#[cfg(unix)]
mod outbound;
#[cfg(unix)]
mod routes;

#[cfg(all(test, unix))]
mod tests;

#[cfg(unix)]
mod typescript;
#[cfg(unix)]
pub use typescript::TypeScript;

#[cfg(unix)]
mod walker;
#[cfg(unix)]
pub use walker::walk_files;

#[cfg(unix)]
mod extract;
pub use appintel_model::Extraction;
#[cfg(unix)]
pub use extract::{CODE_EXTENSIONS, extract};
#[cfg(unix)]
use extract::{Sink, attr_map};
