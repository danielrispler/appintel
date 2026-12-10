//! Structural extraction from TypeScript and JavaScript source.
//!
//! Ported from the E2 arm X prototype: Oxc parses and binds the source, the Oxc
//! resolver follows imports, and framework-API rules emit the seven fact classes.
//! The analysed repository is read, never executed, and must not contain
//! `node_modules`.

/// The extractor's name and version. Reused extraction results are keyed on them.
pub const NAME: &str = env!("CARGO_PKG_NAME");
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Identifies the extractor version, its SDK package rules, and the path
/// exclusions passed to `extract`. The caller keys repository inputs separately.
#[cfg(unix)]
pub fn analysis_fingerprint(excludes: &[String]) -> String {
    let inputs = serde_json::to_vec(&(catalogue::PACKAGE_LIST, excludes))
        .expect("extractor rule and configuration inputs serialize");
    format!("{VERSION}/{}", appintel_model::content_sha256(&inputs))
}

#[cfg(unix)]
mod access;
#[cfg(unix)]
mod ast;
#[cfg(unix)]
mod catalogue;
/// The embedded package-to-provider catalogue, whose hash enters a basis.
#[cfg(unix)]
pub const PROVIDER_CATALOGUE: &str = catalogue::PACKAGE_LIST;
#[cfg(unix)]
mod compose;
#[cfg(unix)]
pub use compose::{Compose, is_compose_file};
#[cfg(unix)]
mod datastore;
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
mod package_manifest;
#[cfg(unix)]
pub use package_manifest::PackageManifest;
#[cfg(unix)]
mod prisma;
#[cfg(unix)]
mod retention;
#[cfg(unix)]
mod routes;
#[cfg(unix)]
mod tls;

#[cfg(all(test, unix))]
mod tests;

#[cfg(unix)]
mod typescript;
#[cfg(unix)]
pub use typescript::TypeScript;

#[cfg(unix)]
mod walker;
#[cfg(unix)]
pub use walker::{is_hidden, walk_files};

#[cfg(unix)]
mod extract;
pub use appintel_model::Extraction;
#[cfg(unix)]
pub use extract::{CODE_EXTENSIONS, extract};
#[cfg(unix)]
use extract::{Sink, attr_map};
