//! JSON export of stored application knowledge.
//!
//! The document is the repository's latest run as stored: entities, claims
//! with their standing, evidence locators and verification records, open
//! questions and coverage, together with the requirement results on the
//! current basis (`verification.md` section 7). Evidence is locators and
//! hashes, never source text (decision 0006), so nothing the store does not
//! hold can reach an export.
//!
//! The document is written from this crate's own projection of the stored
//! run and evaluation, never from the store's types, so a field the store
//! gains stays out of `appintel-export/2` unless the projection adds it.

use appintel_model::{EvidenceLocator, Origin};
use appintel_store::{
    Basis, ClaimTarget, Coverage, InputVersion, KnowledgeStore, OpenQuestion, RiskAcceptance,
    Snapshot, UnitVersion, VerificationRecord,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Write};

pub mod eval;

/// The export format's name and version. Version 2 adds the evaluation.
pub const FORMAT: &str = "appintel-export/2";

/// The export's JSON Schema. It requires every result object's value,
/// coverage, deciding and limiting children, so a value without coverage
/// fails validation. It describes the run only as an object.
pub const SCHEMA: &str = include_str!("../schema/export.schema.json");

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Document {
    pub format: String,
    pub run: Run,
    pub evaluation: Evaluation,
}

// The projection. Each type lists the format's fields in their serialised
// order, and each conversion names every stored field, so a field added to
// a stored type fails to compile here until it is projected or left out
// (`field: _`). The leaves reused from the store (snapshot, coverage,
// questions, basis, verification records, risk acceptances) serialise as
// stored; one that gains a field gets its own projection type first.

/// A stored run (`appintel_store::Run`) as the format has it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Run {
    pub id: String,
    pub snapshot: Snapshot,
    pub started_at: String,
    pub analyser_fingerprint: String,
    pub entities: BTreeMap<String, String>,
    pub claims: Vec<Claim>,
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
pub struct Evidence {
    pub origin: Origin,
    pub role: String,
    pub source: Snapshot,
    pub locator: EvidenceLocator,
}

/// A stored evaluation (`appintel_store::Evaluation`) as the format has it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Evaluation {
    pub basis_id: String,
    pub basis: Basis,
    pub requirements: Vec<RequirementResult>,
    pub declarations: Vec<Claim>,
    pub questions: Vec<OpenQuestion>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequirementResult {
    pub requirement: String,
    pub applicability: ResultObject,
    pub facets: BTreeMap<String, ResultObject>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultObject {
    pub label: String,
    pub value: String,
    pub coverage: ResultCoverage,
    pub children: Vec<ResultChild>,
    pub decided_by: Vec<String>,
    pub limited_by: Vec<String>,
    pub contradictions: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub risk_acceptances: Vec<RiskAcceptance>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultChild {
    pub label: String,
    pub value: String,
    pub coverage: ResultCoverage,
}

/// A result's coverage as the format has it: its flag and statement. The
/// examined and not-examined lists are `appintel-eval/1`'s.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultCoverage {
    pub complete: bool,
    pub statement: String,
}

impl From<appintel_store::Run> for Run {
    fn from(run: appintel_store::Run) -> Self {
        let appintel_store::Run {
            id,
            snapshot,
            started_at,
            analyser_fingerprint,
            entities,
            claims,
            coverage,
            questions,
        } = run;
        Run {
            id,
            snapshot,
            started_at,
            analyser_fingerprint,
            entities,
            claims: claims.into_iter().map(Claim::from).collect(),
            coverage,
            questions,
        }
    }
}

impl From<appintel_store::Claim> for Claim {
    fn from(claim: appintel_store::Claim) -> Self {
        let appintel_store::Claim {
            subject,
            predicate,
            target,
            scope,
            standing,
            confidence,
            units,
            inputs,
            evidence,
            verification,
        } = claim;
        Claim {
            subject,
            predicate,
            target,
            scope,
            standing,
            confidence,
            units,
            inputs,
            evidence: evidence.into_iter().map(Evidence::from).collect(),
            verification,
        }
    }
}

impl From<appintel_store::Evidence> for Evidence {
    fn from(evidence: appintel_store::Evidence) -> Self {
        let appintel_store::Evidence {
            origin,
            role,
            source,
            locator,
        } = evidence;
        Evidence {
            origin,
            // A flow's end roles (#182) are not part of this format.
            role: match role.as_str() {
                "source" | "sink" => "supports".into(),
                _ => role,
            },
            source,
            locator,
        }
    }
}

impl From<appintel_store::Evaluation> for Evaluation {
    fn from(evaluation: appintel_store::Evaluation) -> Self {
        let appintel_store::Evaluation {
            basis_id,
            basis,
            requirements,
            declarations,
            questions,
            // The derived claims are exported only by `appintel-eval/1`.
            derived: _,
        } = evaluation;
        Evaluation {
            basis_id,
            basis,
            requirements: requirements
                .into_iter()
                .map(RequirementResult::from)
                .collect(),
            declarations: declarations.into_iter().map(Claim::from).collect(),
            questions,
        }
    }
}

impl From<appintel_store::RequirementResult> for RequirementResult {
    fn from(result: appintel_store::RequirementResult) -> Self {
        let appintel_store::RequirementResult {
            requirement,
            applicability,
            facets,
        } = result;
        RequirementResult {
            requirement,
            applicability: applicability.into(),
            facets: facets
                .into_iter()
                .map(|(facet, result)| (facet, result.into()))
                .collect(),
        }
    }
}

impl From<appintel_store::ResultObject> for ResultObject {
    fn from(result: appintel_store::ResultObject) -> Self {
        let appintel_store::ResultObject {
            label,
            value,
            coverage,
            children,
            decided_by,
            limited_by,
            contradictions,
            risk_acceptances,
            // The claim references (#180) are `appintel-eval/1`'s.
            claims: _,
        } = result;
        ResultObject {
            label,
            value,
            coverage: coverage.into(),
            children: children.into_iter().map(ResultChild::from).collect(),
            decided_by,
            limited_by,
            contradictions,
            risk_acceptances,
        }
    }
}

impl From<appintel_store::ResultChild> for ResultChild {
    fn from(child: appintel_store::ResultChild) -> Self {
        let appintel_store::ResultChild {
            label,
            value,
            coverage,
            children: _,
            claims: _,
        } = child;
        ResultChild {
            label,
            value,
            coverage: coverage.into(),
        }
    }
}

impl From<appintel_store::ResultCoverage> for ResultCoverage {
    fn from(coverage: appintel_store::ResultCoverage) -> Self {
        let appintel_store::ResultCoverage {
            complete,
            statement,
            examined: _,
            not_examined: _,
            gaps: _,
        } = coverage;
        ResultCoverage {
            complete,
            statement,
        }
    }
}

/// The latest run of `repository`, or an error that says to analyse first.
pub fn latest_run(store: &dyn KnowledgeStore, repository: &str) -> io::Result<appintel_store::Run> {
    store
        .latest_run(repository)
        .map_err(io::Error::other)?
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "no analysis recorded for this repository; run `appintel analyze --deterministic-only`",
            )
        })
}

/// Write `run` with the results evaluated on its current basis as JSON,
/// through the projection above.
pub fn export(
    run: appintel_store::Run,
    evaluation: appintel_store::Evaluation,
    output: &mut dyn Write,
) -> io::Result<()> {
    let document = Document {
        format: FORMAT.into(),
        run: run.into(),
        evaluation: evaluation.into(),
    };
    serde_json::to_writer_pretty(&mut *output, &document)?;
    writeln!(output)
}
