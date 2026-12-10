//! Values crossing the store interface. Producers supply already materialised
//! standings and normalised statements. The store preserves each run's history.
use super::Snapshot;
use appintel_model::Locator;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub id: String,
    pub snapshot: Snapshot,
    pub started_at: String,
    pub analyser_fingerprint: String,
    /// Fully qualified natural key to entity kind.
    pub entities: BTreeMap<String, String>,
    pub claims: Vec<Claim>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClaimTarget {
    Entity(String),
    Value(String),
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct UnitVersion {
    pub repository: String,
    pub path: String,
    pub content_hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct InputVersion {
    pub kind: String,
    pub key: String,
    pub version: String,
}

/// M1 code evidence retains a versioned locator with its range hash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Evidence {
    pub origin: String,
    pub role: String,
    pub source: Snapshot,
    pub locator: Locator,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerificationRecord {
    pub criterion: String,
    pub version: String,
    pub method: String,
    pub result: String,
    /// Normalised statement made from identifiers and locations.
    pub established: String,
}
