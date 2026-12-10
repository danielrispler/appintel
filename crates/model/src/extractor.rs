//! The interface every extractor implements (decision 0010): it extracts
//! facts and declares what it can extract, so coverage is built from the
//! declarations and the core never branches on a language.
use crate::{Fact, ParseManifestRecord};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, io, path::Path};

/// The capabilities an extractor declares a support level for
/// (`extractors-and-language-coverage.md` section 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Capability {
    EntryPoints,
    DataModel,
    OutboundCalls,
    Sinks,
    Configuration,
    DataflowConfirmation,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "level", rename_all = "snake_case")]
pub enum SupportLevel {
    /// Framework-aware, tested on the subjects and on held-out patterns.
    Supported,
    /// Works with the named gaps.
    Partial { gaps: Vec<String> },
    /// The extractor declares no support for the capability.
    Unsupported,
}

/// A framework an extractor recognises, by package name and version range.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrameworkSupport {
    pub package: String,
    pub versions: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapabilityDeclaration {
    pub languages: Vec<String>,
    pub frameworks: Vec<FrameworkSupport>,
    /// A level for every capability; one left out is unsupported.
    pub support: BTreeMap<Capability, SupportLevel>,
}

/// Facts and the per-file parse manifest of one repository.
pub struct Extraction {
    pub facts: Vec<Fact>,
    pub manifest: Vec<ParseManifestRecord>,
}

pub trait Extractor {
    /// Its name; with its version it identifies its output.
    fn name(&self) -> &str;
    /// Bumped whenever its output changes: reused results are keyed on it.
    fn version(&self) -> &str;
    fn declaration(&self) -> CapabilityDeclaration;
    /// Extract the facts of the repository at `root`, recorded under `repository`.
    fn extract(&self, root: &Path, repository: &str) -> io::Result<Extraction>;
}
