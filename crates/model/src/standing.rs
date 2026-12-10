//! A claim's standing, derived from its evidence and checks (decision 0002).

/// How well a claim is established. Never "unknown": an unknown is an open
/// question or a requirement result (decision 0002 rule 7).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Standing {
    Proposed,
    Supported,
    Verified,
    Contradicted,
    Withdrawn,
}

impl Standing {
    /// The stored name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Proposed => "proposed",
            Self::Supported => "supported",
            Self::Verified => "verified",
            Self::Contradicted => "contradicted",
            Self::Withdrawn => "withdrawn",
        }
    }
}

/// What a standing is derived from. The producer states the facts; the rule
/// order of decision 0002 (as amended by 0014) is applied here only.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StandingBasis {
    /// Withdrawn by its source or a person.
    pub withdrawn: bool,
    /// An incompatible claim (same subject, overlapping scope) is supported or
    /// better on its own support.
    pub incompatible_supported: bool,
    /// The claim type's verification criteria passed by a method that is not
    /// AI. False when the claim type declares no criteria.
    pub criteria_passed_without_ai: bool,
    /// A non-AI check confirmed that cited evidence exists and is relevant.
    /// A deterministic observation is its own check (overview section 5).
    pub evidence_checked_without_ai: bool,
}

impl StandingBasis {
    /// The first rule that holds decides: withdrawn, contradicted, verified,
    /// supported, proposed. A claim is contradicted only when it is itself
    /// supported or better without the contradiction.
    pub fn standing(self) -> Standing {
        if self.withdrawn {
            return Standing::Withdrawn;
        }
        let own = if self.criteria_passed_without_ai {
            Standing::Verified
        } else if self.evidence_checked_without_ai {
            Standing::Supported
        } else {
            Standing::Proposed
        };
        if self.incompatible_supported && own != Standing::Proposed {
            Standing::Contradicted
        } else {
            own
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standing_follows_decision_0002_rule_order_over_every_combination() {
        use Standing::*;
        // (withdrawn, incompatible supported, criteria passed without AI,
        //  evidence checked without AI) -> standing, written out from the
        // decision rather than computed.
        let table = [
            ((false, false, false, false), Proposed),
            ((false, false, false, true), Supported),
            ((false, false, true, false), Verified),
            ((false, false, true, true), Verified),
            // A proposed incompatible claim is a challenge, not a contradiction.
            ((false, true, false, false), Proposed),
            ((false, true, false, true), Contradicted),
            ((false, true, true, false), Contradicted),
            ((false, true, true, true), Contradicted),
            ((true, false, false, false), Withdrawn),
            ((true, false, false, true), Withdrawn),
            ((true, false, true, false), Withdrawn),
            ((true, false, true, true), Withdrawn),
            ((true, true, false, false), Withdrawn),
            ((true, true, false, true), Withdrawn),
            ((true, true, true, false), Withdrawn),
            ((true, true, true, true), Withdrawn),
        ];
        for ((withdrawn, incompatible, criteria, checked), expected) in table {
            let basis = StandingBasis {
                withdrawn,
                incompatible_supported: incompatible,
                criteria_passed_without_ai: criteria,
                evidence_checked_without_ai: checked,
            };
            assert_eq!(basis.standing(), expected, "{basis:?}");
        }
    }

    #[test]
    fn stored_names_match_the_store_schema() {
        let names: Vec<_> = [
            Standing::Proposed,
            Standing::Supported,
            Standing::Verified,
            Standing::Contradicted,
            Standing::Withdrawn,
        ]
        .map(Standing::as_str)
        .into();
        assert_eq!(
            names,
            [
                "proposed",
                "supported",
                "verified",
                "contradicted",
                "withdrawn"
            ]
        );
    }
}
