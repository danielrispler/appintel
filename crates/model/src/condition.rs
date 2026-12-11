//! Conditions: the four-valued type guards and exceptions are made of
//! (`verification.md` section 3.4).

/// A condition value. No neutral values; a check's result is never a condition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cond {
    True,
    False,
    Unknown,
    NeedsReview,
}

impl std::ops::Not for Cond {
    type Output = Cond;

    /// True and false swap; the undecided values are unchanged.
    fn not(self) -> Cond {
        self.negated()
    }
}

impl Cond {
    pub const ALL: [Cond; 4] = [Cond::True, Cond::False, Cond::Unknown, Cond::NeedsReview];

    /// Kleene `and` with the doubt order: unknown before needs review.
    pub fn and(self, other: Cond) -> Cond {
        use Cond::*;
        match (self, other) {
            (False, _) | (_, False) => False,
            (Unknown, _) | (_, Unknown) => Unknown,
            (NeedsReview, _) | (_, NeedsReview) => NeedsReview,
            (True, True) => True,
        }
    }

    /// Kleene `or` with the doubt order: unknown before needs review.
    pub fn or(self, other: Cond) -> Cond {
        use Cond::*;
        match (self, other) {
            (True, _) | (_, True) => True,
            (Unknown, _) | (_, Unknown) => Unknown,
            (NeedsReview, _) | (_, NeedsReview) => NeedsReview,
            (False, False) => False,
        }
    }

    fn negated(self) -> Cond {
        match self {
            Cond::True => Cond::False,
            Cond::False => Cond::True,
            other => other,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Cond::True => "true",
            Cond::False => "false",
            Cond::Unknown => "unknown",
            Cond::NeedsReview => "needs review",
        }
    }
}

/// The applicability outcome (`verification.md` section 3.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Applicability {
    Applies,
    NotApplicable,
    Exempt,
    Unknown,
    NeedsReview,
}

impl Applicability {
    pub fn as_str(self) -> &'static str {
        match self {
            Applicability::Applies => "applies",
            Applicability::NotApplicable => "not applicable",
            Applicability::Exempt => "exempt",
            Applicability::Unknown => "unknown",
            Applicability::NeedsReview => "needs review",
        }
    }
}

/// The outcome of `when(A, unless(X, .))`: `a` is the conjunction of the
/// applicability conditions, `x` the disjunction of the exceptions.
pub fn applicability(a: Cond, x: Cond) -> Applicability {
    use Applicability as O;
    match (a, x) {
        (_, Cond::True) => O::Exempt,
        (Cond::False, _) => O::NotApplicable,
        (Cond::True, Cond::False) => O::Applies,
        (Cond::NeedsReview, Cond::False)
        | (Cond::True, Cond::NeedsReview)
        | (Cond::NeedsReview, Cond::NeedsReview) => O::NeedsReview,
        (Cond::Unknown, _) | (_, Cond::Unknown) => O::Unknown,
    }
}
