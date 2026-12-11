//! Personal-data classification (spec 111, R1): a dictionary over data field
//! names, derived from the vendored fideslang 3.1.4 data categories
//! (`vendor/fideslang/NOTICE`) plus a few AppIntel aliases. A match is a
//! `personal_data_signal` claim: static observation, supported, confidence
//! capped at medium by the claim type. No match is no claim, so eligibility
//! stays unknown: a name that matches nothing is never "not personal".
//!
//! The claim type names the signal and a declared data category as
//! authoritative for "holds personal data" being true, and an approved manual
//! technical verification as the only way to establish false.

use crate::decisions::Decisions;
use crate::resolution::{Reader, question};
use appintel_model::{Cond, CondResult, Coverage, Origin};
use appintel_store::{AnswerSchema, Claim, ClaimTarget, QuestionKind, Run};
use std::{collections::BTreeMap, collections::BTreeSet, sync::LazyLock};

/// The claim type of a name match.
pub const SIGNAL: &str = "personal_data_signal";
/// A category declared per field or datastore in the declarations file.
pub const DECLARED: &str = "gdpr:data_category";
/// What a manual verification says when it establishes the negative.
const NOT_PERSONAL: &str = "holds no personal data";

const TAXONOMY: &str = include_str!("../vendor/fideslang/data_categories.csv");

/// Leaves of the taxonomy that are too common as a field name to signal
/// anything (`url`, `state`, `public`).
const TOO_GENERIC: &[&str] = &[
    "settings",
    "biometric",
    "health",
    "url",
    "organization",
    "state",
    "private",
    "public",
    "language",
    "profile",
    "imprecise",
    "precise",
    "first",
    "last",
    "record_id",
    "pseudonymous",
];

/// AppIntel's own aliases, as field-name words to a fideslang key. Compound
/// spellings in one word (`firstname`) are listed because a split would not
/// find them.
const ALIASES: &[(&str, &str)] = &[
    ("email address", "user.contact.email"),
    ("first name", "user.name.first"),
    ("firstname", "user.name.first"),
    ("given name", "user.name.first"),
    ("givenname", "user.name.first"),
    ("last name", "user.name.last"),
    ("lastname", "user.name.last"),
    ("surname", "user.name.last"),
    ("family name", "user.name.last"),
    ("familyname", "user.name.last"),
    ("full name", "user.name"),
    ("fullname", "user.name"),
    ("display name", "user.name"),
    ("displayname", "user.name"),
    ("dob", "user.demographic.date_of_birth"),
    ("birthday", "user.demographic.date_of_birth"),
    ("birthdate", "user.demographic.date_of_birth"),
    ("birth date", "user.demographic.date_of_birth"),
    ("phone", "user.contact.phone_number"),
    ("mobile", "user.contact.phone_number"),
    ("telephone", "user.contact.phone_number"),
    ("zip", "user.contact.address.postal_code"),
    ("zipcode", "user.contact.address.postal_code"),
    ("postcode", "user.contact.address.postal_code"),
    ("postal", "user.contact.address.postal_code"),
    ("ip", "user.device.ip_address"),
    ("ssn", "user.government_id.national_identification_number"),
    ("passport", "user.government_id.passport_number"),
    ("iban", "user.financial.bank_account"),
    ("card number", "user.financial.credit_card"),
    ("cardnumber", "user.financial.credit_card"),
    ("latitude", "user.location.precise"),
    ("longitude", "user.location.precise"),
    ("age", "user.demographic.age_range"),
    ("sex", "user.demographic.gender"),
    ("race", "user.demographic.race_ethnicity"),
    ("ethnicity", "user.demographic.race_ethnicity"),
    ("religion", "user.demographic.religious_belief"),
    ("avatar", "user.content.self_image"),
    ("photo", "user.content.self_image"),
    ("selfie", "user.content.self_image"),
    ("job title", "user.job_title"),
    ("jobtitle", "user.job_title"),
    ("criminal record", "user.criminal_history"),
    ("diagnosis", "user.health_and_medical"),
    ("bio", "user.demographic.profile"),
    ("workplace", "user.workplace"),
    ("facebook id", "user.social"),
    ("facebookid", "user.social"),
    ("google id", "user.social"),
    ("googleid", "user.social"),
    ("twitter id", "user.social"),
    ("twitterid", "user.social"),
    ("access token", "user.authorization.credentials"),
    ("accesstoken", "user.authorization.credentials"),
    ("refresh token", "user.authorization.credentials"),
    ("refreshtoken", "user.authorization.credentials"),
    ("id token", "user.authorization.credentials"),
    ("session token", "user.authorization.credentials"),
    ("sessiontoken", "user.authorization.credentials"),
];

/// One dictionary entry: the words a field name must contain, in order, and
/// the category it signals.
struct Term {
    words: Vec<String>,
    category: String,
}

/// The fideslang `user.` category keys, in file order.
fn taxonomy_keys() -> impl Iterator<Item = &'static str> {
    TAXONOMY
        .lines()
        .skip(1)
        .filter_map(|line| line.split(',').next())
        .filter(|key| key.starts_with("user."))
}

static DICTIONARY: LazyLock<Vec<Term>> = LazyLock::new(|| {
    let words = |text: &str| -> Vec<String> { text.split(['_', ' ']).map(str::to_owned).collect() };
    let mut terms: Vec<Term> = Vec::new();
    for key in taxonomy_keys().filter(|key| key.split('.').count() >= 3) {
        let leaf = key.rsplit('.').next().unwrap_or_default();
        if TOO_GENERIC.contains(&leaf) {
            continue;
        }
        terms.push(Term {
            words: words(leaf),
            category: key.to_owned(),
        });
        // The same name written as one word.
        if leaf.contains('_') {
            terms.push(Term {
                words: vec![leaf.replace('_', "")],
                category: key.to_owned(),
            });
        }
    }
    for (alias, category) in ALIASES {
        terms.push(Term {
            words: words(alias),
            category: (*category).to_owned(),
        });
    }
    // The most specific term wins; the order is otherwise fixed.
    terms.sort_by(|a, b| {
        (b.words.len(), &a.category, &a.words).cmp(&(a.words.len(), &b.category, &b.words))
    });
    terms
});

/// The lower-case words of a field name: split at separators, at
/// lower-to-upper changes and before the last capital of an acronym.
fn words(name: &str) -> Vec<String> {
    let chars: Vec<char> = name.chars().collect();
    let mut words: Vec<String> = Vec::new();
    let mut current = String::new();
    for (at, &c) in chars.iter().enumerate() {
        if !c.is_alphanumeric() {
            if !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
            continue;
        }
        let previous = at.checked_sub(1).map(|p| chars[p]);
        let next = chars.get(at + 1);
        let boundary = c.is_uppercase()
            && previous.is_some_and(|p| {
                p.is_lowercase()
                    || p.is_ascii_digit()
                    || (p.is_uppercase() && next.is_some_and(|n| n.is_lowercase()))
            });
        if boundary && !current.is_empty() {
            words.push(std::mem::take(&mut current));
        }
        current.extend(c.to_lowercase());
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

/// Words that make a name describe something about a value, not hold it:
/// `emailVerified`, `emailNotifications`, `resetPasswordTokenExpiresAt`.
const ABOUT_A_VALUE: &[&str] = &[
    "verified",
    "notifications",
    "notification",
    "expires",
    "expiry",
    "at",
    "count",
    "enabled",
];

/// The fideslang category a field name signals, if any.
pub fn classify(field_name: &str) -> Option<&'static str> {
    let name = words(field_name);
    if name
        .iter()
        .any(|word| ABOUT_A_VALUE.contains(&word.as_str()))
    {
        return None;
    }
    DICTIONARY
        .iter()
        .find(|term| name.windows(term.words.len()).any(|w| w == term.words))
        .map(|term| term.category.as_str())
}

/// A data field's own name: the last segment of its path.
fn field_name(key: &str) -> &str {
    let path = key.rsplit('/').next().unwrap_or(key);
    path.rsplit('.').next().unwrap_or(path)
}

/// The signals among a run's data fields, one claim per matching field: its
/// subject is the field, its target the category, its evidence the field's
/// own definition in code.
pub fn signals(run: &Run) -> Vec<Claim> {
    let mut claims = Vec::new();
    for claim in &run.claims {
        let ClaimTarget::Entity(field) = &claim.target else {
            continue;
        };
        if claim.predicate != "data_field"
            || run.entities.get(field).map(String::as_str) != Some("data_field")
        {
            continue;
        }
        let Some(category) = classify(field_name(field)) else {
            continue;
        };
        claims.push(Claim {
            subject: field.clone(),
            predicate: SIGNAL.into(),
            target: ClaimTarget::Value(category.into()),
            scope: claim.scope.clone(),
            standing: "supported".into(),
            confidence: "medium".into(),
            units: claim.units.clone(),
            inputs: claim.inputs.clone(),
            evidence: (claim.evidence.iter())
                .filter(|e| e.origin == Origin::StaticObservation)
                .cloned()
                .collect(),
            verification: Vec::new(),
        });
    }
    claims.sort_by(|a, b| a.subject.cmp(&b.subject));
    claims.dedup_by(|a, b| a.subject == b.subject && a.target == b.target);
    claims
}

/// A field as a report shows it: without the repository.
fn short<'k>(run: &Run, key: &'k str) -> &'k str {
    let key = key.strip_prefix("data_field:").unwrap_or(key);
    key.strip_prefix(&format!("{}/", run.snapshot.repository))
        .unwrap_or(key)
}

/// The record of an approved manual verification that `subject` holds no
/// personal data.
pub(crate) fn verified_not_personal<'d>(
    decisions: &'d Decisions,
    subject: &str,
) -> Option<&'d str> {
    (decisions.verifications.iter())
        .find(|v| {
            v.claim_type == SIGNAL
                && v.subject == subject
                && v.established.trim().eq_ignore_ascii_case(NOT_PERSONAL)
        })
        .map(|v| v.record.as_str())
}

/// The eligibility leaf "holds personal data" of one datastore.
///
/// Data fields are not linked to datastores, so the datastore is judged by
/// the fields of the repository. True on a declared category (of the
/// datastore or a field) or on a name signal that no approved manual
/// verification has set aside. False only when a manual verification says
/// the datastore holds none. Otherwise unknown, with a question.
pub(crate) fn holds_personal_data(
    reader: &Reader,
    decisions: &Decisions,
    datastore: &str,
) -> CondResult {
    let run = reader.run;
    let is_field = |key: &str| run.entities.get(key).map(String::as_str) == Some("data_field");
    personal_data(
        reader,
        decisions,
        "holds personal data",
        datastore,
        &|subject| subject == datastore || is_field(subject),
    )
}

/// The applicability leaf `processes_personal_data` (spec #111, R1): the
/// system's `holds personal data`. True on any declared data category or on
/// a name signal no approved manual verification has set aside; false only
/// when an approved manual verification of the system (`system:<repository>`)
/// says it holds none; otherwise unknown, with a question.
pub(crate) fn processes_personal_data(
    label: &str,
    reader: &Reader,
    decisions: &Decisions,
) -> CondResult {
    let system = crate::declarations::system(reader);
    personal_data(reader, decisions, label, &system, &|_| true)
}

/// Whether `subject` holds personal data, judged by the repository's data
/// fields: `declared_on` says whose declared categories count.
fn personal_data(
    reader: &Reader,
    decisions: &Decisions,
    label: &str,
    subject: &str,
    declared_on: &dyn Fn(&str) -> bool,
) -> CondResult {
    let run = reader.run;
    let verified_not_personal = |subject: &str| verified_not_personal(decisions, subject);

    // The claims each list rests on, cited by the leaf that uses it.
    let mut declared_claims: Vec<&Claim> = Vec::new();
    let declared: BTreeMap<&str, &str> = reader
        .claims(&[DECLARED])
        .into_iter()
        .filter(|claim| {
            (claim.evidence.iter()).any(|evidence| evidence.origin == Origin::UserDeclaration)
        })
        .filter(|claim| declared_on(&claim.subject))
        .filter_map(|claim| match &claim.target {
            ClaimTarget::Value(category) => {
                declared_claims.push(claim);
                Some((claim.subject.as_str(), category.as_str()))
            }
            ClaimTarget::Entity(_) => None,
        })
        .collect();
    let mut by_signal: BTreeMap<&str, &str> = BTreeMap::new();
    let mut signal_claims: Vec<&Claim> = Vec::new();
    let mut set_aside: BTreeSet<&str> = BTreeSet::new();
    for claim in reader.claims(&[SIGNAL]) {
        let ClaimTarget::Value(category) = &claim.target else {
            continue;
        };
        match verified_not_personal(&claim.subject) {
            Some(_) => {
                set_aside.insert(claim.subject.as_str());
            }
            None => {
                by_signal.insert(claim.subject.as_str(), category.as_str());
                signal_claims.push(claim);
            }
        }
    }
    let list = |fields: &BTreeMap<&str, &str>| -> String {
        fields
            .iter()
            .map(|(subject, category)| format!("{} ({category})", short(run, subject)))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let aside = match set_aside.is_empty() {
        true => String::new(),
        false => format!(
            "; verified by hand to hold no personal data: {}",
            set_aside
                .iter()
                .map(|subject| short(run, subject))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    };

    // The data fields it was judged by, examined whatever the outcome.
    let fields: Vec<String> = (run.entities.iter())
        .filter(|(_, kind)| *kind == "data_field")
        .map(|(key, _)| key.clone())
        .collect();
    let over = |coverage: Coverage| Coverage {
        examined: fields.clone(),
        ..coverage
    };
    if !declared.is_empty() {
        return CondResult::new(
            label,
            Cond::True,
            over(Coverage::complete(&format!(
                "declared data categories: {}{aside}",
                list(&declared)
            ))),
        )
        .citing(declared_claims.iter().map(|c| c.reference()));
    }
    if !by_signal.is_empty() {
        return CondResult::new(
            label,
            Cond::True,
            over(Coverage::complete(&format!(
                "by name signal, at most medium confidence: {}{aside}",
                list(&by_signal)
            ))),
        )
        .citing(signal_claims.iter().map(|c| c.reference()));
    }
    if verified_not_personal(subject).is_some() {
        return CondResult::new(
            label,
            Cond::False,
            Coverage::complete("verified by hand to hold no personal data"),
        );
    }
    reader.ask(question(
        DECLARED,
        subject,
        QuestionKind::MissingDeclaration,
        AnswerSchema::YesNoWithReference,
        &format!("does {subject} hold personal data? Declare a category, or verify it by hand"),
    ));
    CondResult::new(
        label,
        Cond::Unknown,
        over(Coverage::incomplete(&format!(
            "no data category declared and no name signal among {} data fields{aside}; \
             question: does it hold personal data? Declare a category, or verify it by hand",
            fields.len()
        ))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn the_taxonomy_is_the_pinned_one_and_every_alias_names_a_category_in_it() {
        let keys: BTreeSet<&str> = taxonomy_keys().collect();
        assert!(keys.contains("user.contact.email"));
        for (alias, category) in ALIASES {
            assert!(keys.contains(category), "{alias}: {category}");
        }
        let notice = include_str!("../vendor/fideslang/NOTICE");
        assert!(notice.contains("7c27b5a5cfc8a46a299506fdf116383432813518"));
        assert!(notice.contains("3.1.4") && notice.contains("CC BY 4.0"));
        let hash = appintel_model::content_sha256(TAXONOMY.as_bytes());
        assert!(notice.contains(&hash), "the notice names the file's hash");
    }

    #[test]
    fn names_are_split_and_matched_by_words_most_specific_first() {
        assert_eq!(classify("email"), Some("user.contact.email"));
        assert_eq!(classify("billingEmail"), Some("user.contact.email"));
        assert_eq!(classify("EMAIL_ADDRESS"), Some("user.contact.email"));
        assert_eq!(classify("ipAddress"), Some("user.device.ip_address"));
        assert_eq!(classify("firstName"), Some("user.name.first"));
        assert_eq!(
            classify("dateOfBirth"),
            Some("user.demographic.date_of_birth")
        );
        assert_eq!(
            classify("date_of_birth"),
            Some("user.demographic.date_of_birth")
        );
        assert_eq!(classify("HTTPServerIP"), Some("user.device.ip_address"));
        assert_eq!(
            classify("refresh_token"),
            Some("user.authorization.credentials")
        );
        for about in [
            "emailVerified",
            "emailNotifications",
            "resetPasswordTokenExpiresAt",
        ] {
            assert_eq!(classify(about), None, "{about}");
        }
    }

    #[test]
    fn a_name_that_matches_nothing_has_no_category() {
        for name in [
            "id",
            "title",
            "status",
            "url",
            "isPublic",
            "state",
            "createdAt",
            "",
        ] {
            assert_eq!(classify(name), None, "{name}");
        }
    }
}
