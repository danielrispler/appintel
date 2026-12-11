//! Structural extraction from TypeScript and JavaScript source.
//!
//! Ported from the E2 arm X prototype: Oxc parses and binds the source, the Oxc
//! resolver follows imports, and framework-API rules emit the seven fact classes.
//! The analysed repository is read, never executed, and must not contain
//! `node_modules`.

/// The extractor's name and version. Reused extraction results are keyed on them.
pub const NAME: &str = env!("CARGO_PKG_NAME");
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Identifies the extractor version, the catalogue package list it
/// recognises SDK clients by, and the path exclusions passed to `extract`.
/// The caller keys repository inputs separately.
#[cfg(unix)]
pub fn analysis_fingerprint(excludes: &[String], providers: &ProviderPackages) -> String {
    let inputs = serde_json::to_vec(&(providers, excludes))
        .expect("extractor rule and configuration inputs serialize");
    format!("{VERSION}/{}", appintel_model::content_sha256(&inputs))
}

/// A trusted analysis scope: the repository-relative paths that match one of
/// its patterns are out of scope. A pattern that cannot be evaluated on a
/// path puts it out of scope.
#[cfg(unix)]
#[derive(Clone, Default)]
pub struct Scope(Vec<fancy_regex::Regex>);

#[cfg(unix)]
impl Scope {
    pub fn new(excludes: &[String]) -> std::io::Result<Self> {
        excludes
            .iter()
            .map(|e| {
                fancy_regex::Regex::new(e).map_err(|e| {
                    std::io::Error::new(std::io::ErrorKind::InvalidInput, e.to_string())
                })
            })
            .collect::<Result<Vec<_>, _>>()
            .map(Scope)
    }

    /// Whether `path` is out of scope.
    pub fn excludes(&self, path: &str) -> bool {
        self.0.iter().any(|re| re.is_match(path).unwrap_or(true))
    }
}

#[cfg(unix)]
mod access;
#[cfg(unix)]
mod ast;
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
pub use walker::{is_hidden, walk_files, walk_files_and_links};

#[cfg(unix)]
mod extract;
pub use appintel_model::{Extraction, ProviderPackages};
#[cfg(unix)]
pub use extract::{CODE_EXTENSIONS, extract};
#[cfg(unix)]
use extract::{Sink, attr_map};
