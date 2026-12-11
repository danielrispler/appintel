//! Approved decision records as the evaluation applies them
//! (`verification.md` section 5). The caller admits only records whose
//! hash is in trusted configuration and that this pack allows.

use appintel_model::{Cond, CondResult, Coverage, ReqResult, Value};
use appintel_store::{ResultObject, RiskAcceptance};

/// Claim types that opt in to manual technical verification. In M3, only
/// the personal-data claim type (spec #111, "Classification authority").
pub const MANUAL_VERIFICATION_CLAIM_TYPES: &[&str] = &["personal_data_signal"];

/// The approved decision records one evaluation applies.
#[derive(Clone, Debug, Default)]
pub struct Decisions {
    pub judgements: Vec<Judgement>,
    pub risk_acceptances: Vec<Acceptance>,
    pub verifications: Vec<ManualVerification>,
}

/// A professional or legal judgement: it settles a check that needs review
/// as satisfied or violated, or a condition that needs review as true or
/// false. It never touches technical claims.
#[derive(Clone, Debug)]
pub struct Judgement {
    pub record: String,
    pub requirement: String,
    /// The check's or condition leaf's name.
    pub target: String,
    pub settles: Settled,
    pub by: String,
    pub date: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Settled {
    Satisfied,
    Violated,
    True,
    False,
}

/// A risk acceptance of one requirement's facet.
#[derive(Clone, Debug)]
pub struct Acceptance {
    pub requirement: String,
    pub facet: String,
    pub annotation: RiskAcceptance,
}

/// A manual technical verification of one claim, of a claim type in
/// [`MANUAL_VERIFICATION_CLAIM_TYPES`]: what it established about the
/// subject, how, and by whom. The claim type's checks read it.
#[derive(Clone, Debug)]
pub struct ManualVerification {
    pub record: String,
    pub claim_type: String,
    pub subject: String,
    pub established: String,
    pub method: String,
    pub by: String,
}

impl Decisions {
    /// The judgements recorded on `requirement`'s check or leaf `target`.
    fn judged(&self, requirement: &str, target: &str) -> Vec<&Judgement> {
        (self.judgements.iter())
            .filter(|j| j.requirement == requirement && j.target == target)
            .collect()
    }

    /// A check that needs review, settled by the judgements recorded on it.
    pub(crate) fn settle_check(&self, requirement: &str, result: ReqResult) -> ReqResult {
        if result.value != Value::NeedsReview {
            return result;
        }
        let judged = self.judged(requirement, &result.label);
        let value = |s: Settled| match s {
            Settled::Satisfied => Some(Value::Satisfied),
            Settled::Violated => Some(Value::Violated),
            Settled::True | Settled::False => None,
        };
        match agreed(&judged, value) {
            // The judgement settles the value; the claims read stay cited.
            Some((value, statement)) => {
                ReqResult::check(&result.label, value, Coverage::complete(&statement))
                    .citing(result.claims)
            }
            None if judged.is_empty() => result,
            None => ReqResult::check(
                &result.label,
                Value::NeedsReview,
                Coverage::complete(&disagreement(&judged)),
            ),
        }
    }

    /// A condition that needs review, settled by the judgements recorded on
    /// it.
    pub(crate) fn settle_condition(&self, requirement: &str, result: CondResult) -> CondResult {
        if result.value != Cond::NeedsReview {
            return result;
        }
        let judged = self.judged(requirement, &result.label);
        let value = |s: Settled| match s {
            Settled::True => Some(Cond::True),
            Settled::False => Some(Cond::False),
            Settled::Satisfied | Settled::Violated => None,
        };
        match agreed(&judged, value) {
            Some((value, statement)) => {
                CondResult::new(&result.label, value, Coverage::complete(&statement))
                    .citing(result.claims)
            }
            None if judged.is_empty() => result,
            None => CondResult::new(
                &result.label,
                Cond::NeedsReview,
                Coverage::complete(&disagreement(&judged)),
            ),
        }
    }

    /// Annotate a violated, unknown or needs-review facet with the risk
    /// acceptances recorded on it. The value never changes.
    pub(crate) fn annotate(&self, requirement: &str, facet: &str, object: &mut ResultObject) {
        if !matches!(
            object.value.as_str(),
            "violated" | "unknown" | "needs review"
        ) {
            return;
        }
        object.risk_acceptances = (self.risk_acceptances.iter())
            .filter(|a| a.requirement == requirement && a.facet == facet)
            .map(|a| a.annotation.clone())
            .collect();
    }
}

/// The value every judgement gives, with the statement that names them as
/// the user's; `None` when there is none, they disagree or one names a value
/// of the other type.
fn agreed<T: PartialEq + Copy>(
    judged: &[&Judgement],
    value: impl Fn(Settled) -> Option<T>,
) -> Option<(T, String)> {
    let first = value(judged.first()?.settles)?;
    if judged.iter().any(|j| value(j.settles) != Some(first)) {
        return None;
    }
    let by: Vec<String> = (judged.iter())
        .map(|j| format!("{}, {}, record {}", j.by, j.date, j.record))
        .collect();
    Some((first, format!("by the user's judgement: {}", by.join("; "))))
}

fn disagreement(judged: &[&Judgement]) -> String {
    let records: Vec<&str> = judged.iter().map(|j| j.record.as_str()).collect();
    format!(
        "needs review: the recorded judgements disagree (records {})",
        records.join(", ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn judgement(record: &str, target: &str, settles: Settled) -> Judgement {
        Judgement {
            record: record.into(),
            requirement: "gdpr-9".into(),
            target: target.into(),
            settles,
            by: "Dana".into(),
            date: "2026-12-11".into(),
        }
    }

    fn decisions(judgements: Vec<Judgement>) -> Decisions {
        Decisions {
            judgements,
            ..Decisions::default()
        }
    }

    #[test]
    fn a_judgement_settles_only_what_needs_review() {
        let review = |label: &str| {
            ReqResult::check(
                label,
                Value::NeedsReview,
                Coverage::complete("needs review"),
            )
        };
        let judged = decisions(vec![judgement("a", "c", Settled::Violated)]);
        let settled = judged.settle_check("gdpr-9", review("c"));
        assert_eq!(settled.value, Value::Violated);
        assert!(
            (settled.coverage.statement).starts_with("by the user's judgement: Dana"),
            "{settled:?}"
        );
        // Another requirement's check, or a check decided otherwise, stays.
        assert_eq!(judged.settle_check("gdpr-12", review("c")), review("c"));
        let unknown = ReqResult::check("c", Value::Unknown, Coverage::incomplete("x"));
        assert_eq!(judged.settle_check("gdpr-9", unknown.clone()), unknown);
        // A check is never settled as true or false.
        let typed = decisions(vec![judgement("a", "c", Settled::True)]);
        assert_eq!(
            typed.settle_check("gdpr-9", review("c")).value,
            Value::NeedsReview
        );
    }

    #[test]
    fn a_judgement_settles_a_condition_that_needs_review_as_true_or_false() {
        let review = CondResult::new("leaf", Cond::NeedsReview, Coverage::complete("x"));
        let judged = decisions(vec![judgement("a", "leaf", Settled::False)]);
        assert_eq!(
            judged.settle_condition("gdpr-9", review.clone()).value,
            Cond::False
        );
        let typed = decisions(vec![judgement("a", "leaf", Settled::Satisfied)]);
        assert_eq!(
            typed.settle_condition("gdpr-9", review.clone()).value,
            Cond::NeedsReview
        );
    }

    #[test]
    fn disagreeing_judgements_leave_the_check_needing_review() {
        let judged = decisions(vec![
            judgement("a", "c", Settled::Satisfied),
            judgement("b", "c", Settled::Violated),
        ]);
        let result = judged.settle_check(
            "gdpr-9",
            ReqResult::check("c", Value::NeedsReview, Coverage::complete("x")),
        );
        assert_eq!(result.value, Value::NeedsReview);
        assert!(
            result.coverage.statement.contains("records a, b"),
            "{result:?}"
        );
    }
}
