//! Structural extraction from TypeScript and JavaScript source.
//!
//! Ported from the E2 arm X prototype: Oxc parses and binds the source, the Oxc
//! resolver follows imports, and framework-API rules emit the seven fact classes.
//! The analysed repository is read, never executed, and must not contain
//! `node_modules`.

/// The extractor's version. Reused extraction results are keyed on it.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Identifies the extractor version, its SDK package rules, and the path
/// exclusions passed to `extract`. The caller keys repository inputs separately.
#[cfg(unix)]
pub fn analysis_fingerprint(excludes: &[String]) -> String {
    let inputs = serde_json::to_vec(&(
        outbound::SDK_PACKAGES,
        outbound::AWS_CLIENT_PACKAGE_PREFIX,
        outbound::SENTRY_PACKAGE_PREFIX,
        excludes,
    ))
    .expect("extractor rule and configuration inputs serialize");
    format!("{VERSION}/{}", appintel_model::content_sha256(&inputs))
}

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
mod walker;
#[cfg(unix)]
pub use walker::walk_files;

#[cfg(unix)]
mod extract;
#[cfg(unix)]
pub use extract::{CODE_EXTENSIONS, Extraction, extract};
#[cfg(unix)]
use extract::{Sink, attr_map};
