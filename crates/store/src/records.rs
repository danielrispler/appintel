//! Values crossing the store interface. Producers supply already materialised
//! standings and normalised statements. The store preserves each run's history.
//! The serialised form is the JSON export's (`appintel-export`).
use super::Snapshot;
use appintel_model::{Capability, EvidenceLocator, Locator, Origin, SupportLevel};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Run {
    pub id: String,
    pub snapshot: Snapshot,
    pub started_at: String,
    pub analyser_fingerprint: String,
    /// Fully qualified natural key to entity kind.
    pub entities: BTreeMap<String, String>,
    pub claims: Vec<Claim>,
    /// Component name to what it examined.
    pub coverage: BTreeMap<String, Coverage>,
    pub questions: BTreeSet<OpenQuestion>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Claim {
    pub subject: String,
    pub predicate: String,
    pub target: ClaimTarget,
    pub scope: String,
    pub standing: String,
    pub confidence: String,
    pub units: BTreeSet<UnitVersion>,
    pub inputs: BTreeSet<InputVersion>,
    pub evidence: Vec<Evidence>,
    pub verification: Vec<VerificationRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClaimTarget {
    Entity(String),
    Value(String),
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct UnitVersion {
    pub repository: String,
    pub path: String,
    pub content_hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct InputVersion {
    pub kind: String,
    pub key: String,
    pub version: String,
}

/// One evidence item: its origin and a locator, never a copy of what the
/// locator points at. Code evidence keeps its versioned range and hash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Evidence {
    pub origin: Origin,
    pub role: String,
    pub source: Snapshot,
    pub locator: EvidenceLocator,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerificationRecord {
    pub criterion: String,
    pub version: String,
    pub method: String,
    pub result: String,
    /// Normalised statement made from identifiers and locations.
    pub established: String,
}

/// What one component examined in a run. Paths and counts only: never
/// repository content or engine text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Coverage {
    pub status: String,
    /// The component's own reason for its status, or empty.
    pub detail: String,
    /// Unit status, such as `not_scanned`, to repository-relative paths.
    pub units: BTreeMap<String, BTreeSet<String>>,
    pub counts: BTreeMap<String, i64>,
    /// An extractor's declared support level per capability (decision 0010);
    /// empty for other components.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub support: BTreeMap<Capability, SupportLevel>,
}

/// A claim the run asked about and could not establish, with why.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct OpenQuestion {
    pub claim_type: String,
    pub subject: String,
    pub scope: String,
    pub reason: String,
}

/// One entry of a snapshot's structural index (model section 5): the
/// extractor's output after redaction, kept for queries. It has no standing
/// and is never a claim, so it has no serialised form in the export.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IndexEntry {
    /// A declaration, by its dotted symbol path inside its file and its kind,
    /// such as `function`, `method`, `class` or `variable`.
    Definition {
        symbol: String,
        kind: String,
        at: Locator,
    },
    /// An import, by the extractor's target key (`repo:<path>#<symbol>`,
    /// `repo:<path>`, `ext:<package>` or `unresolved`), made in the function
    /// `scope` names, or at module level.
    Import {
        scope: Option<String>,
        target: String,
        at: Locator,
    },
    /// A call, by the extractor's target key (`repo:<path>#<symbol>`,
    /// `ext:<package>#<name>` or `unresolved`), made in the function `scope`
    /// names, or at module level.
    Call {
        scope: Option<String>,
        target: String,
        at: Locator,
    },
}
