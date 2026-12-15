//! Requirement results and the five combinators (`verification.md` sections
//! 3.2 and 3.3). Pure types: nothing here is stored or serialised, except
//! the claim references results keep.

use crate::condition::Cond;
use serde::{Deserialize, Serialize};

/// A claim a result rests on, by the claim's identity: subject, predicate,
/// target (an entity key or a value, as stored) and scope.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ClaimRef {
    pub subject: String,
    pub predicate: String,
    pub target: String,
    pub scope: String,
}

/// Add `refs` to `into`, which stays sorted and without duplicates.
fn cite(into: &mut Vec<ClaimRef>, refs: impl IntoIterator<Item = ClaimRef>) {
    into.extend(refs);
    into.sort();
    into.dedup();
}

/// A result value. Neutral values (`NotApplicable`, `Exempt`) occur only
/// inside expressions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value {
    Satisfied,
    Violated,
    Unknown,
    NeedsReview,
    NotApplicable,
    Exempt,
}

impl Value {
    pub const ALL: [Value; 6] = [
        Value::Satisfied,
        Value::Violated,
        Value::Unknown,
        Value::NeedsReview,
        Value::NotApplicable,
        Value::Exempt,
    ];

    pub fn is_neutral(self) -> bool {
        matches!(self, Value::NotApplicable | Value::Exempt)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Value::Satisfied => "satisfied",
            Value::Violated => "violated",
            Value::Unknown => "unknown",
            Value::NeedsReview => "needs review",
            Value::NotApplicable => "not applicable",
            Value::Exempt => "exempt",
        }
    }
}

/// What a result or condition ranged over. `complete` is the verdict the
/// combinators use; `statement` is what renderers print; `examined` and
/// `not_examined` are the items it covered and the items known and not
/// covered, by natural key; `gaps` says why, one entry per reason.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Coverage {
    pub complete: bool,
    pub statement: String,
    pub examined: Vec<String>,
    pub not_examined: Vec<String>,
    pub gaps: Vec<Gap>,
}

/// One reason something in a result's range was not examined, with the
/// items it left unexamined, by natural key; none when the gap is a kind of
/// construct rather than an entity (`appintel-eval/1` semantics §3.4).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gap {
    pub reason: GapReason,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<String>,
}

/// Why something was not examined. The `appintel-eval/1` schema's
/// `gap_reason` enum lists the same values, and its semantics §3.4 defines
/// them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GapReason {
    FileNotParsed,
    DatastoreNotLinked,
    /// Not produced since migration 016 (#169); `appintel-eval/1` keeps it.
    LegacyIndex,
    SdkConstruction,
    SdkHandOff,
    DynamicHost,
    NoCatalogueEntry,
    StaleCatalogueEntry,
    SdkTransport,
    OtherTlsSetting,
    PrivateHost,
    IndirectLogValue,
    OtherLogSink,
    EncryptionConfiguration,
    GuardInCalledFunction,
    GuardByReference,
    OtherGuardPattern,
}

/// A gap that is a kind of construct, with no items.
impl From<GapReason> for Gap {
    fn from(reason: GapReason) -> Self {
        Gap {
            reason,
            items: vec![],
        }
    }
}

impl GapReason {
    pub const ALL: [GapReason; 17] = [
        GapReason::FileNotParsed,
        GapReason::DatastoreNotLinked,
        GapReason::LegacyIndex,
        GapReason::SdkConstruction,
        GapReason::SdkHandOff,
        GapReason::DynamicHost,
        GapReason::NoCatalogueEntry,
        GapReason::StaleCatalogueEntry,
        GapReason::SdkTransport,
        GapReason::OtherTlsSetting,
        GapReason::PrivateHost,
        GapReason::IndirectLogValue,
        GapReason::OtherLogSink,
        GapReason::EncryptionConfiguration,
        GapReason::GuardInCalledFunction,
        GapReason::GuardByReference,
        GapReason::OtherGuardPattern,
    ];
}

impl Coverage {
    /// The coverage with `items` not examined for `reason`. A reason given
    /// again adds its items to its first entry.
    pub fn with_gap(mut self, reason: GapReason, items: impl IntoIterator<Item = String>) -> Self {
        let items = items.into_iter().collect();
        self.merge_gaps(&[Gap { reason, items }]);
        self
    }

    /// Add what `other` ranged over: its items examined and not examined,
    /// and its gaps, each listed once.
    pub fn merge(&mut self, other: &Coverage) {
        union(&mut self.examined, &other.examined);
        union(&mut self.not_examined, &other.not_examined);
        self.merge_gaps(&other.gaps);
    }

    /// A gap's items are not examined.
    fn merge_gaps(&mut self, gaps: &[Gap]) {
        for gap in gaps {
            union(&mut self.not_examined, &gap.items);
            if !self.gaps.iter().any(|g| g.reason == gap.reason) {
                self.gaps.push(Gap {
                    reason: gap.reason,
                    items: vec![],
                });
            }
            let kept = (self.gaps.iter_mut())
                .find(|g| g.reason == gap.reason)
                .expect("added above");
            union(&mut kept.items, &gap.items);
        }
    }

    pub fn complete(statement: &str) -> Self {
        Coverage {
            complete: true,
            statement: statement.to_owned(),
            ..Coverage::default()
        }
    }

    pub fn incomplete(statement: &str) -> Self {
        Coverage {
            complete: false,
            statement: statement.to_owned(),
            ..Coverage::default()
        }
    }
}

/// A child of a node, as the node records it. Coverage stays per child.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Child {
    pub label: String,
    /// The child's value, by its display name.
    pub value: &'static str,
    pub coverage: Coverage,
    /// The child's own children, such as a check's per-item results.
    pub children: Vec<Child>,
    /// The claims the child rests on itself; its children cite their own.
    pub claims: Vec<ClaimRef>,
}

/// A value together with its coverage. The value is never available alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReqResult {
    pub label: String,
    pub value: Value,
    pub coverage: Coverage,
    /// Every child, with its own coverage.
    pub children: Vec<Child>,
    /// Indices into `children` whose values produced this value.
    pub decided_by: Vec<usize>,
    /// Indices of non-deciding children with incomplete coverage.
    pub limited_by: Vec<usize>,
    /// Claim keys of the contradictions this result rests on.
    pub contradictions: Vec<String>,
    /// The claims this result rests on itself, as the check that read them
    /// cited them; its children cite their own.
    pub claims: Vec<ClaimRef>,
}

/// A condition together with its coverage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CondResult {
    pub label: String,
    pub value: Cond,
    pub coverage: Coverage,
    pub contradictions: Vec<String>,
    /// The claims the condition rests on.
    pub claims: Vec<ClaimRef>,
}

impl ReqResult {
    /// A check's result: a leaf with no children.
    pub fn check(label: &str, value: Value, coverage: Coverage) -> Self {
        ReqResult {
            label: label.to_owned(),
            value,
            coverage,
            children: vec![],
            decided_by: vec![],
            limited_by: vec![],
            contradictions: vec![],
            claims: vec![],
        }
    }

    /// The result citing `refs` as well.
    pub fn citing(mut self, refs: impl IntoIterator<Item = ClaimRef>) -> Self {
        cite(&mut self.claims, refs);
        self
    }

    pub fn with_contradictions(mut self, keys: &[&str]) -> Self {
        self.contradictions = keys.iter().map(|k| (*k).to_owned()).collect();
        self
    }

    fn as_child(&self) -> Child {
        Child {
            label: self.label.clone(),
            value: self.value.as_str(),
            coverage: self.coverage.clone(),
            children: self.children.clone(),
            claims: self.claims.clone(),
        }
    }
}

impl CondResult {
    pub fn new(label: &str, value: Cond, coverage: Coverage) -> Self {
        CondResult {
            label: label.to_owned(),
            value,
            coverage,
            contradictions: vec![],
            claims: vec![],
        }
    }

    /// The condition citing `refs` as well.
    pub fn citing(mut self, refs: impl IntoIterator<Item = ClaimRef>) -> Self {
        cite(&mut self.claims, refs);
        self
    }

    fn as_child(&self) -> Child {
        Child {
            label: self.label.clone(),
            value: self.value.as_str(),
            coverage: self.coverage.clone(),
            children: vec![],
            claims: self.claims.clone(),
        }
    }
}

fn union(into: &mut Vec<String>, from: &[String]) {
    for key in from {
        if !into.contains(key) {
            into.push(key.clone());
        }
    }
}

fn build(
    label: &str,
    value: Value,
    children: Vec<Child>,
    decided_by: Vec<usize>,
    contradictions: Vec<String>,
) -> ReqResult {
    let limited_by = (0..children.len())
        .filter(|i| !decided_by.contains(i) && !children[*i].coverage.complete)
        .collect();
    let complete = children.iter().all(|c| c.coverage.complete);
    let statement = children
        .iter()
        .map(|c| c.coverage.statement.as_str())
        .collect::<Vec<_>>()
        .join("; ");
    // A node ranged over what its children ranged over.
    let mut coverage = Coverage {
        complete,
        statement,
        ..Coverage::default()
    };
    for child in &children {
        coverage.merge(&child.coverage);
    }
    ReqResult {
        label: label.to_owned(),
        value,
        coverage,
        children,
        decided_by,
        limited_by,
        contradictions,
        claims: vec![],
    }
}

/// `order` ranks the four non-neutral values, strongest first.
fn aggregate(label: &str, kids: &[ReqResult], order: [Value; 4]) -> ReqResult {
    let children: Vec<Child> = kids.iter().map(ReqResult::as_child).collect();
    let mut contradictions = Vec::new();
    for k in kids {
        union(&mut contradictions, &k.contradictions);
    }
    let live: Vec<usize> = (0..kids.len())
        .filter(|i| !kids[*i].value.is_neutral())
        .collect();
    if live.is_empty() {
        let exempt: Vec<usize> = (0..kids.len())
            .filter(|i| kids[*i].value == Value::Exempt)
            .collect();
        let (value, decided) = if exempt.is_empty() {
            (Value::NotApplicable, (0..kids.len()).collect())
        } else {
            (Value::Exempt, exempt)
        };
        return build(label, value, children, decided, contradictions);
    }
    let value = order
        .into_iter()
        .find(|v| live.iter().any(|i| kids[*i].value == *v))
        .expect("a non-neutral value is one of the four ranked values");
    // At the weakest rank (satisfied for all_of, violated for any_of) every
    // live child holds that value, so the two formulations coincide.
    let decided = live
        .into_iter()
        .filter(|i| kids[*i].value == value)
        .collect();
    build(label, value, children, decided, contradictions)
}

/// `all_of`: violated, unknown, needs review, satisfied.
pub fn all_of(label: &str, kids: &[ReqResult]) -> ReqResult {
    use Value::*;
    aggregate(label, kids, [Violated, Unknown, NeedsReview, Satisfied])
}

/// `any_of`: satisfied, unknown, needs review, violated.
pub fn any_of(label: &str, kids: &[ReqResult]) -> ReqResult {
    use Value::*;
    aggregate(label, kids, [Satisfied, Unknown, NeedsReview, Violated])
}

/// A body value under an undecided (unknown or needs review) guard.
fn under_doubt(guard: Cond, body: Value) -> Value {
    match (guard, body) {
        (_, Value::Satisfied) => Value::Satisfied,
        (_, Value::NotApplicable) => Value::NotApplicable,
        (_, Value::Exempt) => Value::Exempt,
        (_, Value::Unknown) => Value::Unknown,
        (Cond::NeedsReview, Value::Violated | Value::NeedsReview) => Value::NeedsReview,
        (_, Value::Violated | Value::NeedsReview) => Value::Unknown,
    }
}

/// The value of `when(c, body)`.
pub fn when_value(c: Cond, body: Value) -> Value {
    match c {
        Cond::True => body,
        Cond::False if body == Value::Exempt => Value::Exempt,
        Cond::False => Value::NotApplicable,
        doubt => under_doubt(doubt, body),
    }
}

/// The value of `unless(e, body)`.
pub fn unless_value(e: Cond, body: Value) -> Value {
    match e {
        Cond::True => Value::Exempt,
        Cond::False => body,
        doubt => under_doubt(doubt, body),
    }
}

fn guarded(label: &str, value: Value, guard: &CondResult, body: &ReqResult) -> ReqResult {
    let mut contradictions = guard.contradictions.clone();
    union(&mut contradictions, &body.contradictions);
    build(
        label,
        value,
        vec![guard.as_child(), body.as_child()],
        vec![0, 1],
        contradictions,
    )
}

/// `when(c, body)`; the guard and the body both decide.
pub fn when(label: &str, c: &CondResult, body: &ReqResult) -> ReqResult {
    guarded(label, when_value(c.value, body.value), c, body)
}

/// `unless(e, body)`; the exception and the body both decide.
pub fn unless(label: &str, e: &CondResult, body: &ReqResult) -> ReqResult {
    guarded(label, unless_value(e.value, body.value), e, body)
}
