//! Standing, confidence and contradictions per basis (`verification.md`
//! sections 3.7 and 4). Stored claims keep only their own support; this
//! pass reads the claims of one basis, finds the contradictions among them
//! and tells each check how to read a claim. It rewrites nothing.

use appintel_model::{ClaimRef, Cond, CondResult, Origin, ReqResult, Value};
use appintel_store::{AnswerSchema, Claim, ClaimTarget, OpenQuestion, QuestionKind, Run};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
};

/// Predicates that hold one value per subject: two different values for the
/// same subject are incompatible (decision 0002, rule 5). Other predicates
/// are sets, and a different value is no contradiction.
const SINGLE_VALUED: &[&str] = &["system_name", "gdpr:scope", "gdpr:retention_period"];

/// Which kind of support a claim's side rests on (`verification.md`
/// section 3.7, step 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    /// Any static or runtime observation among the evidence.
    Technical,
    /// User declaration or documented only.
    Stated,
}

impl Side {
    fn name(self) -> &'static str {
        match self {
            Side::Technical => "technical",
            Side::Stated => "stated",
        }
    }
}

/// The sides of one contradiction. Ordered by how much they limit a result.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Kind {
    /// The technical side is used; the stated side is kept and flagged.
    StatedAgainstTechnical,
    /// Needs review for everything that depends on the claim.
    TechnicalAgainstTechnical,
    /// Unknown for everything that depends on the claim.
    StatedAgainstStated,
}

impl Kind {
    fn note(self) -> &'static str {
        match self {
            Kind::StatedAgainstTechnical => "recorded; contradicted by observation",
            Kind::TechnicalAgainstTechnical => "needs review",
            Kind::StatedAgainstStated => "unknown; question: which statement holds?",
        }
    }
}

/// A confidence level (`verification.md` section 4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Low,
    Medium,
    High,
}

impl Level {
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Low => "low",
            Level::Medium => "medium",
            Level::High => "high",
        }
    }

    fn parse(text: &str) -> Level {
        match text {
            "high" => Level::High,
            "medium" => Level::Medium,
            _ => Level::Low,
        }
    }
}

/// What a claim type says about its confidence.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct TypeRules {
    /// Two independent non-authoritative sources lift medium to high.
    pub corroborates: bool,
    /// The type's own cap.
    pub cap: Option<Level>,
}

/// The rules of the claim type named by a predicate.
pub(crate) fn type_rules(predicate: &str) -> TypeRules {
    match predicate {
        // A name match is a signal only (spec 111, R1).
        "personal_data_signal" => TypeRules {
            corroborates: false,
            cap: Some(Level::Medium),
        },
        _ => TypeRules::default(),
    }
}

#[derive(Debug)]
struct Entry {
    contradiction: String,
    kind: Kind,
    side: Side,
    /// Which statement holds, when a declaration is a side.
    question: Option<OpenQuestion>,
}

/// The scope of the questions the evaluation raises: their answers are
/// declarations (`business-context.md` section 4).
pub(crate) const DECLARATIONS: &str = "declarations";

/// A question about `claim_type` of `subject`, answered by a declaration.
/// Its ordering inputs are filled where it is collected.
pub(crate) fn question(
    claim_type: &str,
    subject: &str,
    kind: QuestionKind,
    answer: AnswerSchema,
    reason: &str,
) -> OpenQuestion {
    OpenQuestion {
        claim_type: claim_type.into(),
        subject: subject.into(),
        scope: DECLARATIONS.into(),
        reason: reason.into(),
        kind,
        answer,
        ordering: Default::default(),
    }
}

/// The contradictions among a run's claims, by claim.
#[derive(Debug, Default)]
pub struct Resolution {
    entries: BTreeMap<String, Entry>,
}

fn claim_id(claim: &Claim) -> String {
    let target = match &claim.target {
        ClaimTarget::Entity(key) | ClaimTarget::Value(key) => key,
    };
    format!(
        "{} {} {target} @{}",
        claim.subject, claim.predicate, claim.scope
    )
}

fn established(claim: &Claim) -> bool {
    matches!(claim.standing.as_str(), "supported" | "verified")
}

fn side_of(claim: &Claim) -> Side {
    let technical = |origin: Origin| {
        matches!(
            origin,
            Origin::StaticObservation | Origin::RuntimeObservation
        )
    };
    if claim.evidence.iter().any(|e| technical(e.origin)) {
        Side::Technical
    } else {
        Side::Stated
    }
}

impl Resolution {
    /// Find the contradictions among `run`'s claims. A conflict counts only
    /// when both sides are supported or better on their own support; a
    /// proposed side is a challenge and changes nothing here.
    pub fn new(run: &Run) -> Self {
        type Group<'c> = BTreeMap<&'c str, (Side, Vec<&'c Claim>)>;
        let mut groups: BTreeMap<(&str, &str), Group> = BTreeMap::new();
        for claim in &run.claims {
            let ClaimTarget::Value(value) = &claim.target else {
                continue;
            };
            if !established(claim) || !SINGLE_VALUED.contains(&claim.predicate.as_str()) {
                continue;
            }
            let value = groups
                .entry((&claim.subject, &claim.predicate))
                .or_default()
                .entry(value)
                .or_insert((Side::Stated, vec![]));
            if side_of(claim) == Side::Technical {
                value.0 = Side::Technical;
            }
            value.1.push(claim);
        }
        // Mark every side first, so each side's confidence comes from
        // `confidence`, which applies the contradiction's cap.
        let mut resolution = Resolution::default();
        let mut found = Vec::new();
        for ((subject, predicate), values) in groups {
            if values.len() < 2 {
                continue;
            }
            let technical = values.values().filter(|v| v.0 == Side::Technical).count();
            let kind = match technical {
                0 => Kind::StatedAgainstStated,
                1 => Kind::StatedAgainstTechnical,
                _ => Kind::TechnicalAgainstTechnical,
            };
            for (side, claims) in values.values() {
                for claim in claims {
                    resolution.entries.insert(
                        claim_id(claim),
                        Entry {
                            contradiction: String::new(),
                            kind,
                            side: *side,
                            question: None,
                        },
                    );
                }
            }
            found.push((subject, predicate, values));
        }
        for (subject, predicate, values) in found {
            let sides: Vec<String> = values
                .iter()
                .map(|(value, (side, _))| format!("{value} ({})", side.name()))
                .collect();
            // The highest confidence any side keeps in this basis.
            let confidence = (values.values().flat_map(|(_, claims)| claims))
                .map(|claim| resolution.confidence(claim))
                .max()
                .unwrap_or(Level::Low);
            let contradiction = format!(
                "{predicate} of {subject}: {}; confidence {}",
                sides.join(" against "),
                confidence.as_str()
            );
            // A stated side is the user's to correct (section 3.7).
            let stated = (values.values())
                .find(|(side, _)| *side == Side::Stated)
                .and_then(|(_, claims)| claims.first());
            let question = stated.map(|claim| OpenQuestion {
                scope: claim.scope.clone(),
                ..question(
                    predicate,
                    subject,
                    QuestionKind::Contradiction,
                    AnswerSchema::Enum {
                        options: values.keys().map(|value| value.to_string()).collect(),
                    },
                    &format!("contradiction: {contradiction}; which statement holds?"),
                )
            });
            for claim in values.values().flat_map(|(_, claims)| claims) {
                let entry =
                    (resolution.entries.get_mut(&claim_id(claim))).expect("every side is marked");
                entry.contradiction = contradiction.clone();
                entry.question = question.clone();
            }
        }
        resolution
    }

    /// The contradictions found, by identity.
    pub fn contradictions(&self) -> BTreeSet<&str> {
        self.entries
            .values()
            .map(|e| e.contradiction.as_str())
            .collect()
    }

    /// The claim's standing in this basis: contradicted when it is a side of
    /// a contradiction, otherwise its own support.
    pub fn standing<'c>(&self, claim: &'c Claim) -> &'c str {
        match self.entries.contains_key(&claim_id(claim)) {
            true => "contradicted",
            false => &claim.standing,
        }
    }

    /// The claim's confidence in this basis (`verification.md` section 4):
    /// its own, then corroboration where its type opts in, then the caps,
    /// which always win: its type's, and low while it is a side of an
    /// unresolved contradiction.
    pub fn confidence(&self, claim: &Claim) -> Level {
        let rules = type_rules(&claim.predicate);
        let mut level = Level::parse(&claim.confidence);
        let sources: BTreeSet<Origin> = (claim.evidence.iter())
            .map(|e| e.origin)
            .filter(|o| matches!(o, Origin::StaticObservation | Origin::RuntimeObservation))
            .collect();
        if rules.corroborates && level == Level::Medium && sources.len() >= 2 {
            level = Level::High;
        }
        if let Some(cap) = rules.cap {
            level = level.min(cap);
        }
        if self.entries.contains_key(&claim_id(claim)) {
            level = level.min(Level::Low);
        }
        level
    }
}

#[derive(Default)]
struct Seen {
    /// Contradiction identity to its kind.
    contradictions: BTreeMap<String, Kind>,
    proposed: BTreeSet<String>,
    /// The questions the reading met (proposed claims, contradictions), by
    /// identity.
    met: BTreeMap<String, OpenQuestion>,
    /// The questions the check or leaf asked, by identity.
    asked: BTreeMap<String, OpenQuestion>,
    /// The claims the reading returned, which a leaf rests on (#180).
    used: BTreeSet<ClaimRef>,
}

impl Seen {
    fn worst(&self) -> Option<Kind> {
        self.contradictions.values().max().copied()
    }
}

/// How a check or leaf reads the claims of a basis: the side it takes
/// (technical facets and factual leaves, or documentation and declaration
/// leaves) and a record of what it met.
pub(crate) struct Reader<'a> {
    pub run: &'a Run,
    resolution: &'a Resolution,
    audience: Side,
    seen: RefCell<Seen>,
}

impl<'a> Reader<'a> {
    pub fn technical(run: &'a Run, resolution: &'a Resolution) -> Self {
        Self::new(run, resolution, Side::Technical)
    }

    pub fn stated(run: &'a Run, resolution: &'a Resolution) -> Self {
        Self::new(run, resolution, Side::Stated)
    }

    fn new(run: &'a Run, resolution: &'a Resolution, audience: Side) -> Self {
        Reader {
            run,
            resolution,
            audience,
            seen: RefCell::default(),
        }
    }

    /// The claims of these predicates that the reader may use (section 3.7):
    /// supported or verified ones, except the side a stated-against-technical
    /// contradiction sets aside. A proposed claim is neither present nor
    /// absent: it is left out and noted as a question. Withdrawn is ignored.
    pub fn claims(&self, predicates: &[&str]) -> Vec<&'a Claim> {
        let mut seen = self.seen.borrow_mut();
        let mut used: Vec<&Claim> = Vec::new();
        for claim in &self.run.claims {
            if !predicates.contains(&claim.predicate.as_str()) {
                continue;
            }
            match claim.standing.as_str() {
                "proposed" => {
                    seen.proposed.insert(claim_id(claim));
                    let question = OpenQuestion {
                        scope: claim.scope.clone(),
                        ..question(
                            &claim.predicate,
                            &claim.subject,
                            QuestionKind::ProposedClaim,
                            AnswerSchema::YesNoWithReference,
                            &format!("proposed, not established: {}", claim_id(claim)),
                        )
                    };
                    seen.met.entry(question.id()).or_insert(question);
                }
                "supported" | "verified" => {
                    let Some(entry) = self.resolution.entries.get(&claim_id(claim)) else {
                        used.push(claim);
                        continue;
                    };
                    seen.contradictions
                        .insert(entry.contradiction.clone(), entry.kind);
                    if let Some(question) = &entry.question {
                        seen.met.entry(question.id()).or_insert(question.clone());
                    }
                    if entry.kind != Kind::StatedAgainstTechnical || entry.side == self.audience {
                        used.push(claim);
                    }
                }
                _ => {}
            }
        }
        seen.used.extend(used.iter().map(|claim| claim.reference()));
        used
    }

    /// The claims that name `key`, as subject or target entity, that the
    /// reader may use: the claims that found an inventory item. Only for
    /// citing: unlike [`Reader::claims`], it notes nothing, so it changes
    /// no value and raises no question.
    pub fn naming(&self, key: &str) -> Vec<&'a Claim> {
        (self.run.claims.iter())
            .filter(|claim| {
                claim.subject == key || matches!(&claim.target, ClaimTarget::Entity(e) if e == key)
            })
            .filter(|claim| established(claim))
            .filter(
                |claim| match self.resolution.entries.get(&claim_id(claim)) {
                    Some(entry) => {
                        entry.kind != Kind::StatedAgainstTechnical || entry.side == self.audience
                    }
                    None => true,
                },
            )
            .collect()
    }

    /// The claims every reading so far returned.
    pub fn used(&self) -> Vec<ClaimRef> {
        self.seen.borrow().used.iter().cloned().collect()
    }

    /// Raise a question. It replaces one the reading met with the same
    /// identity, since the check knows better what the answer must be.
    pub fn ask(&self, question: OpenQuestion) {
        self.seen.borrow_mut().asked.insert(question.id(), question);
    }

    /// The questions asked and met, one per identity.
    pub fn questions(&self) -> Vec<OpenQuestion> {
        let seen = self.seen.borrow();
        let mut questions = seen.asked.clone();
        for (id, question) in &seen.met {
            questions.entry(id.clone()).or_insert(question.clone());
        }
        questions.into_values().collect()
    }

    /// The text a reading adds to a coverage statement.
    pub(crate) fn notes(&self) -> String {
        let seen = self.seen.borrow();
        let mut text = String::new();
        for (contradiction, kind) in &seen.contradictions {
            text.push_str(&format!(
                "; contradiction: {contradiction} ({})",
                kind.note()
            ));
        }
        if !seen.proposed.is_empty() {
            let ids: Vec<&str> = seen.proposed.iter().map(String::as_str).collect();
            text.push_str(&format!(
                "; question: proposed, not established, so neither present nor absent: {}",
                ids.join(", ")
            ));
        }
        text
    }

    fn add_contradictions(&self, into: &mut Vec<String>) {
        for key in self.seen.borrow().contradictions.keys() {
            if !into.contains(key) {
                into.push(key.clone());
            }
        }
    }

    /// A check's result with what the reading met: the contradictions it
    /// rests on, a value that follows them, and the questions. A check with
    /// no items rests on every claim it read; items cite their own.
    pub fn settle(&self, mut result: ReqResult) -> ReqResult {
        if result.children.is_empty() {
            result = result.citing(self.used());
        }
        if !result.value.is_neutral() {
            match self.seen.borrow().worst() {
                Some(Kind::StatedAgainstStated) => result.value = Value::Unknown,
                Some(Kind::TechnicalAgainstTechnical) if result.value != Value::Unknown => {
                    result.value = Value::NeedsReview
                }
                _ => {}
            }
        }
        result.coverage.statement.push_str(&self.notes());
        self.add_contradictions(&mut result.contradictions);
        result
    }

    /// A condition leaf's result with what the reading met. It rests on
    /// every claim it read.
    pub fn settle_condition(&self, mut result: CondResult) -> CondResult {
        result = result.citing(self.used());
        let seen = self.seen.borrow();
        let proposed = !seen.proposed.is_empty();
        result.value = match (seen.worst(), result.value) {
            (Some(Kind::StatedAgainstStated), _) => Cond::Unknown,
            (Some(Kind::TechnicalAgainstTechnical), Cond::True | Cond::False) => Cond::NeedsReview,
            // Nothing established, but something proposed: not absent.
            (_, Cond::False) if proposed => Cond::Unknown,
            (_, value) => value,
        };
        drop(seen);
        result.coverage.statement.push_str(&self.notes());
        self.add_contradictions(&mut result.contradictions);
        result
    }
}
