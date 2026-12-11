//! Values crossing the store interface. Producers supply already materialised
//! standings and normalised statements. The store preserves each run's history.
//! The serialised form is the stored one; the JSON export (`appintel-export`)
//! writes its own projection of these types, so a field added here stays out
//! of it unless the projection adds it.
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

impl Claim {
    /// The reference a result cites this claim by.
    pub fn reference(&self) -> appintel_model::ClaimRef {
        let (ClaimTarget::Entity(target) | ClaimTarget::Value(target)) = &self.target;
        appintel_model::ClaimRef {
            subject: self.subject.clone(),
            predicate: self.predicate.clone(),
            target: target.clone(),
            scope: self.scope.clone(),
        }
    }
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

/// Something the engine asked about and could not establish, with why
/// (decision 0005 section 4, `business-context.md` section 4). Its identity
/// is the claim type asked, the subject key and the scope, never the run, so
/// the same question raised again is the same question.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct OpenQuestion {
    pub claim_type: String,
    pub subject: String,
    pub scope: String,
    /// Why it is asked, as a statement made from identifiers and declared
    /// values only.
    pub reason: String,
    pub kind: QuestionKind,
    /// What a typed answer must be.
    pub answer: AnswerSchema,
    pub ordering: QuestionOrdering,
}

impl OpenQuestion {
    /// The question's canonical key (model section 4):
    /// `question:<claim type>/<subject key>@<scope>`.
    pub fn id(&self) -> String {
        format!(
            "question:{}/{}@{}",
            self.claim_type, self.subject, self.scope
        )
    }
}

/// What raised a question.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuestionKind {
    /// An engine could not confirm a candidate flow (M2's only kind).
    UnconfirmedFlow,
    /// A documentation facet found nothing recorded.
    DocumentationGap,
    /// A claim is only proposed, so it counts as neither present nor absent
    /// (`verification.md` section 3.7).
    ProposedClaim,
    /// A condition leaf is unknown.
    UnknownLeaf,
    /// A leaf asks for a declared value and none is declared.
    MissingDeclaration,
    /// A declaration contradicts another statement or an observation; the
    /// user decides which holds (`verification.md` section 3.7).
    Contradiction,
}

/// The typed value an answer must be (`business-context.md` section 4).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AnswerSchema {
    /// One of these values.
    Enum { options: Vec<String> },
    /// The natural key of an entity of this kind.
    EntityReference { kind: String },
    /// An ISO 8601 duration, as the declarations file takes it (`P30D`).
    Period,
    /// Yes or no, with a reference that supports it.
    YesNoWithReference,
}

/// A question's risk area (`business-context.md` section 4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Risk {
    SpecialCategories,
    Transfers,
    ChildrensData,
}

/// What orders questions (`business-context.md` section 4): risk first,
/// then development impact, then blocked decisions, then the number of
/// dependent requirements.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct QuestionOrdering {
    pub risk: BTreeSet<Risk>,
    /// Planned tasks it blocks. Task analysis is M5, so none yet.
    pub development_impact: u32,
    /// Decision records waiting on its answer. None are linked yet.
    pub blocked_decisions: u32,
    /// The requirements whose results it leaves open, by id.
    pub dependent_requirements: BTreeSet<String>,
}

/// The scope of an evaluation (`business-context.md` section 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvaluationScope {
    /// The approved context version only.
    Official,
    /// The current declarations file in place of the approved version.
    Impact,
}

/// Everything one evaluation rests on (model section 6). Results are kept
/// per basis and reused while it is unchanged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Basis {
    pub snapshot: Snapshot,
    /// The input versions the snapshot's basis holds, such as extractor and
    /// engine versions (model section 6): the observations evaluated.
    pub analysis_inputs: BTreeSet<InputVersion>,
    /// The business-context version evaluated. For official results, the
    /// approved hash from trusted configuration only, and only while its
    /// content is held (`business-context.md` section 5); for the impact
    /// scope, the current declarations file's version.
    pub approved_context_hash: Option<String>,
    /// Which results these are. The two scopes can name the same context
    /// version, but only the official scope's declarations are verified,
    /// so neither scope's results stand for the other's.
    pub scope: EvaluationScope,
    /// From trusted configuration only.
    pub approved_decision_hashes: BTreeSet<String>,
    pub pack_version: String,
    /// The content hash of the code that derives the claims evaluated
    /// (declarations, erasure reach) and composes the evaluation: the
    /// CLI's sources, hashed at build time.
    pub evaluation_code: String,
    pub catalogue_hash: String,
    /// The catalogue entries stale on the evaluation date.
    pub stale_catalogue_entries: BTreeSet<String>,
}

impl Basis {
    /// The basis's identity: the hash of its canonical JSON.
    pub fn id(&self) -> String {
        appintel_model::content_sha256(
            serde_json::to_string(self)
                .expect("a basis serialises")
                .as_bytes(),
        )
    }
}

/// What a result ranged over (`verification.md` section 3.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultCoverage {
    pub complete: bool,
    pub statement: String,
    /// The items examined and the items known and not examined, by natural
    /// key (spec #170). A result stored before them reads with none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub examined: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub not_examined: Vec<String>,
    /// Why, one entry per reason (spec #170). A result stored before them
    /// reads with none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gaps: Vec<appintel_model::Gap>,
}

/// A combinator node's child, with its own coverage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultChild {
    pub label: String,
    pub value: String,
    pub coverage: ResultCoverage,
    /// The child's own children, such as a check's per-item results inside
    /// an `all_of` facet. Results stored before M0 have none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<ResultChild>,
    /// The claims the child rests on itself (#180); its children cite their
    /// own. Results stored before them read with none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub claims: Vec<appintel_model::ClaimRef>,
}

/// A result object (`verification.md` section 7): a value never without
/// its coverage. `decided_by` and `limited_by` name children by label.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultObject {
    pub label: String,
    pub value: String,
    pub coverage: ResultCoverage,
    pub children: Vec<ResultChild>,
    pub decided_by: Vec<String>,
    pub limited_by: Vec<String>,
    pub contradictions: Vec<String>,
    /// Approved risk acceptances annotating this result. They never change
    /// its value (`verification.md` section 5).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub risk_acceptances: Vec<RiskAcceptance>,
    /// The claims the result rests on itself (#180); its children cite
    /// their own. Results stored before them read with none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub claims: Vec<appintel_model::ClaimRef>,
}

/// A risk acceptance's annotation on a violated, unknown or needs-review
/// result: its owner, expiry and rationale, and the record's hash. Its
/// scope is the result it annotates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RiskAcceptance {
    pub record: String,
    pub owner: String,
    pub expires: String,
    pub rationale: String,
}

impl From<&appintel_model::Coverage> for ResultCoverage {
    fn from(coverage: &appintel_model::Coverage) -> Self {
        ResultCoverage {
            complete: coverage.complete,
            statement: coverage.statement.clone(),
            examined: coverage.examined.clone(),
            not_examined: coverage.not_examined.clone(),
            gaps: coverage.gaps.clone(),
        }
    }
}

impl From<&appintel_model::Child> for ResultChild {
    fn from(child: &appintel_model::Child) -> Self {
        ResultChild {
            label: child.label.clone(),
            value: child.value.into(),
            coverage: (&child.coverage).into(),
            children: child.children.iter().map(ResultChild::from).collect(),
            claims: child.claims.clone(),
        }
    }
}

impl From<&appintel_model::ReqResult> for ResultObject {
    fn from(result: &appintel_model::ReqResult) -> Self {
        let labels = |indices: &[usize]| {
            indices
                .iter()
                .map(|&i| result.children[i].label.clone())
                .collect()
        };
        ResultObject {
            label: result.label.clone(),
            value: result.value.as_str().into(),
            coverage: (&result.coverage).into(),
            children: result.children.iter().map(ResultChild::from).collect(),
            decided_by: labels(&result.decided_by),
            limited_by: labels(&result.limited_by),
            contradictions: result.contradictions.clone(),
            risk_acceptances: Vec::new(),
            claims: result.claims.clone(),
        }
    }
}

/// One requirement's applicability and facet results on one basis.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequirementResult {
    pub requirement: String,
    pub applicability: ResultObject,
    /// Facet name (technical, documentation, legal) to its result. No value
    /// combines the facets.
    pub facets: BTreeMap<String, ResultObject>,
}

/// The results of evaluating the pack on one basis.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Evaluation {
    pub basis_id: String,
    pub basis: Basis,
    pub requirements: Vec<RequirementResult>,
    /// The claims of the business-context version the basis evaluated, each
    /// with its declaration evidence (`business-context.md` section 2).
    pub declarations: Vec<Claim>,
    /// The questions the evaluation raised, one per identity.
    pub questions: Vec<OpenQuestion>,
    /// The claims the evaluation derived and its results rest on: the
    /// personal-data name signals and erasure reach (migration 014). An
    /// evaluation kept before them is not read back, so it is evaluated
    /// again.
    pub derived: Vec<Claim>,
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
