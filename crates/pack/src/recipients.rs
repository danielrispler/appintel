//! The recipient inventory and the location leaf (`gdpr-pack.md` section
//! 4.1). Recipients are third parties (keyed by normalised organisation
//! name) from code or declarations, and each static external host that no
//! third party owns, as an item of unknown organisation and location.
//!
//! A recipient's location rests on three separate claims, never confused:
//! what the catalogue says the provider advertises, a static region literal
//! on the catalogue client's constructor, and a declared region. Only the
//! first two can resolve the leaf; the declared region is shown beside it.

use crate::declarations::refs;
use crate::resolution::Reader;
use crate::{Catalogue, Resolution, public_host};
use appintel_model::{
    CatalogueLocator, ClaimRef, Cond, CondResult, Coverage, EvidenceLocator, Gap, GapReason, Origin,
};
use appintel_store::{Claim, ClaimTarget, Run};
use std::collections::{BTreeMap, BTreeSet};

/// The region value of a client whose region is not a static literal.
pub const UNRESOLVED_REGION: &str = "unresolved";

/// Legal-form words dropped from the end of an organisation name.
const LEGAL_FORMS: &[&str] = &[
    "inc",
    "incorporated",
    "llc",
    "ltd",
    "limited",
    "gmbh",
    "corp",
    "corporation",
    "co",
    "ag",
    "sa",
    "bv",
    "plc",
    "ab",
    "oy",
];

/// The third party entity key for an organisation: its name lowercased,
/// split into words at every character that is not a letter or digit, with
/// trailing legal-form words dropped, so "Stripe, LLC" and "stripe" agree.
pub fn third_party_key(organisation: &str) -> String {
    let mut words: Vec<String> = organisation
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect();
    while words.len() > 1
        && words
            .last()
            .is_some_and(|word| LEGAL_FORMS.contains(&word.as_str()))
    {
        words.pop();
    }
    format!("third_party:{}", words.join(" "))
}

/// One item of the recipient inventory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recipient {
    /// `third_party:<name>`, or the external host's key for an unmapped host.
    pub key: String,
    /// The organisation as the catalogue or a declaration states it; `None`
    /// for an unmapped host.
    pub organisation: Option<String>,
    pub hosts: BTreeSet<String>,
    pub packages: BTreeSet<String>,
    /// Whether the code found it (a direct SDK call with data transfer, or
    /// a call to a mapped host).
    pub in_code: bool,
    /// Whether a declaration names it.
    pub declared: bool,
    /// The catalogue entry it maps to, from its advertised-locations claim.
    pub entry: Option<CatalogueLocator>,
    /// Static region literals on its catalogue clients' constructors;
    /// [`UNRESOLVED_REGION`] for a region read at run time.
    pub static_regions: BTreeSet<String>,
    pub declared_regions: BTreeSet<String>,
    /// The claims it was found and located from (#180).
    pub claims: Vec<ClaimRef>,
}

impl Recipient {
    fn new(key: &str) -> Recipient {
        Recipient {
            key: key.to_owned(),
            organisation: None,
            hosts: BTreeSet::new(),
            packages: BTreeSet::new(),
            in_code: false,
            declared: false,
            entry: None,
            static_regions: BTreeSet::new(),
            declared_regions: BTreeSet::new(),
            claims: Vec::new(),
        }
    }

    /// The name shown for the item: the organisation, or the host of an
    /// unmapped host.
    pub fn name(&self) -> &str {
        self.organisation
            .as_deref()
            .unwrap_or_else(|| self.key.strip_prefix("external_host:").unwrap_or(&self.key))
    }

    /// The question an item of unknown organisation raises.
    pub fn question(&self) -> Option<String> {
        self.organisation.is_none().then(|| {
            format!(
                "question: which organisation operates {}, and where does it process data?",
                self.name()
            )
        })
    }
}

/// The recipients found, and what was not examined.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecipientInventory {
    pub items: Vec<Recipient>,
    /// Constructions, hand-offs and dynamic hosts the analysis listed and
    /// did not count.
    pub not_examined: Vec<String>,
    /// The same, structured: each kind of unit with the files it is in.
    pub gaps: Vec<Gap>,
    /// What reading the claims met: contradictions and questions (#147).
    pub notes: Vec<String>,
}

fn declared_by_user(claim: &Claim) -> bool {
    claim
        .evidence
        .iter()
        .any(|evidence| evidence.origin == Origin::UserDeclaration)
}

const PREDICATES: [&str; 7] = [
    "organisation",
    "has_host",
    "uses_package",
    "static_region",
    "declared_region",
    "advertised_locations",
    "external_host",
];

/// The recipients of a run, including the declaration claims the caller
/// appended: third parties from code and declarations, then each static
/// external host that no third party owns. Claims are read through the
/// [`Reader`] (#147): code facts on the technical side, declarations on the
/// stated side. A declared name that is a catalogue entry's organisation or
/// alias is the same recipient as that entry's.
pub fn recipients(run: &Run, catalogue: &Catalogue) -> RecipientInventory {
    let resolution = Resolution::new(run);
    let technical = Reader::technical(run, &resolution);
    let stated = Reader::stated(run, &resolution);
    let claims: Vec<&Claim> = technical
        .claims(&PREDICATES)
        .into_iter()
        .filter(|claim| !declared_by_user(claim))
        .chain(
            stated
                .claims(&PREDICATES)
                .into_iter()
                .filter(|claim| declared_by_user(claim)),
        )
        .collect();
    let mut notes: Vec<String> = Vec::new();
    for note in [technical.notes(), stated.notes()] {
        for part in note.split("; ").filter(|part| !part.is_empty()) {
            if !notes.iter().any(|known| known == part) {
                notes.push(part.to_owned());
            }
        }
    }
    let mut parties: BTreeMap<String, Recipient> = BTreeMap::new();
    for claim in claims
        .iter()
        .filter(|claim| claim.subject.starts_with("third_party:"))
    {
        let party = parties
            .entry(claim.subject.clone())
            .or_insert_with(|| Recipient::new(&claim.subject));
        let from_user = declared_by_user(claim);
        party.claims.push(claim.reference());
        match (claim.predicate.as_str(), &claim.target) {
            ("organisation", ClaimTarget::Value(name)) => {
                party.organisation.get_or_insert_with(|| name.clone());
                party.declared |= from_user;
            }
            ("has_host", ClaimTarget::Entity(key)) => {
                party.hosts.extend(public_host(key).map(str::to_owned));
                party.in_code |= !from_user;
            }
            ("uses_package", ClaimTarget::Value(package)) => {
                party.packages.insert(package.clone());
                party.in_code = true;
            }
            ("static_region", ClaimTarget::Value(region)) => {
                party.static_regions.insert(region.clone());
            }
            ("declared_region", ClaimTarget::Value(region)) => {
                party.declared_regions.insert(region.clone());
            }
            ("advertised_locations", _) => {
                party.entry = claim
                    .evidence
                    .iter()
                    .find_map(|evidence| match &evidence.locator {
                        EvidenceLocator::Catalogue(locator) => Some(locator.clone()),
                        _ => None,
                    });
            }
            _ => {}
        }
    }
    if let Some(coverage) = run
        .coverage
        .get("recipients")
        .filter(|c| !c.detail.is_empty())
    {
        notes.push(coverage.detail.clone());
    }
    merge_declared_names(&mut parties, catalogue);
    let owned: BTreeSet<&str> = parties
        .values()
        .flat_map(|party| party.hosts.iter().map(String::as_str))
        .collect();
    let unmapped: BTreeSet<&str> = claims
        .iter()
        .filter(|claim| claim.predicate == "external_host")
        .filter_map(|claim| match &claim.target {
            ClaimTarget::Entity(key) => public_host(key),
            ClaimTarget::Value(_) => None,
        })
        .filter(|host| !owned.contains(host))
        .collect();
    let unmapped: Vec<Recipient> = unmapped
        .into_iter()
        .map(|host| {
            let key = format!("external_host:{host}");
            let mut item = Recipient::new(&key);
            item.hosts.insert(host.to_owned());
            item.in_code = true;
            item.claims = refs(
                (claims.iter().copied())
                    .filter(|claim| claim.predicate == "external_host")
                    .filter(|claim| matches!(&claim.target, ClaimTarget::Entity(k) if *k == key)),
            );
            item
        })
        .collect();
    let mut items: Vec<Recipient> = parties.into_values().collect();
    items.extend(unmapped);
    RecipientInventory {
        items,
        not_examined: not_examined(run),
        gaps: gaps(run),
        notes,
    }
}

/// A declared third party named by a catalogue entry's organisation or alias
/// (for example the brand "Resend" for its legal entity) is that entry's
/// recipient: it merges into the entry's party, or takes the entry's key and
/// locator when the code found none.
fn merge_declared_names(parties: &mut BTreeMap<String, Recipient>, catalogue: &Catalogue) {
    let declared: Vec<String> = parties
        .values()
        .filter(|party| party.entry.is_none() && party.declared)
        .map(|party| party.key.clone())
        .collect();
    for key in declared {
        let Some((id, entry)) = catalogue.entries.iter().find(|(_, entry)| {
            std::iter::once(&entry.organisation)
                .chain(&entry.aliases)
                .any(|name| third_party_key(name) == key)
        }) else {
            continue;
        };
        let target = third_party_key(&entry.organisation);
        let Some(mut declared) = parties.remove(&key) else {
            continue;
        };
        let party = parties.entry(target.clone()).or_insert_with(|| {
            let mut party = Recipient::new(&target);
            party.organisation = Some(entry.organisation.clone());
            party.entry = catalogue.locator(id);
            party
        });
        party.declared = true;
        party.hosts.append(&mut declared.hosts);
        party
            .declared_regions
            .append(&mut declared.declared_regions);
        party.claims.append(&mut declared.claims);
    }
}

/// What the analysis listed under its `recipients` coverage: the files with
/// SDK client constructions, hand-offs, outbound calls whose host is not
/// static, and direct SDK calls with an unresolved endpoint, to a private or
/// local endpoint, or to a package without a catalogue entry.
/// The recipient analysis's units it listed and did not count.
const NOT_EXAMINED: [(&str, &str, GapReason); 6] = [
    (
        "construction",
        "SDK client constructions",
        GapReason::SdkConstruction,
    ),
    (
        "hand_off",
        "SDK clients handed to other code",
        GapReason::SdkHandOff,
    ),
    (
        "dynamic_host",
        "outbound calls to a host that is not static",
        GapReason::DynamicHost,
    ),
    (
        "unresolved_endpoint",
        "SDK calls with an unresolved endpoint (which endpoint receives the data?)",
        GapReason::DynamicHost,
    ),
    (
        "private_endpoint",
        "SDK calls to a private or local endpoint",
        GapReason::PrivateHost,
    ),
    (
        "no_entry",
        "SDK calls to a package with no catalogue entry",
        GapReason::NoCatalogueEntry,
    ),
];

fn not_examined(run: &Run) -> Vec<String> {
    let Some(coverage) = run.coverage.get("recipients") else {
        return Vec::new();
    };
    NOT_EXAMINED
        .iter()
        .filter_map(|(unit, label, _)| {
            let files = coverage
                .units
                .get(*unit)
                .filter(|files| !files.is_empty())?;
            let files = files.iter().cloned().collect::<Vec<_>>().join(", ");
            let mut line = format!("{label} in {files}");
            if let Some(calls) = coverage.units.get(&format!("{unit}_sites")) {
                line.push_str(&format!(
                    " ({})",
                    calls.iter().cloned().collect::<Vec<_>>().join(", ")
                ));
            }
            Some(line)
        })
        .collect()
}

/// Each kind of unit with the files holding it, as file keys.
fn gaps(run: &Run) -> Vec<Gap> {
    let Some(coverage) = run.coverage.get("recipients") else {
        return Vec::new();
    };
    (NOT_EXAMINED.iter())
        .filter_map(|(unit, _, reason)| {
            let files = coverage
                .units
                .get(*unit)
                .filter(|files| !files.is_empty())?;
            Some(Gap {
                reason: *reason,
                items: files.iter().map(|path| format!("file:{path}")).collect(),
            })
        })
        .collect()
}

/// A recipient's location: what the leaf resolved to, or why not, and the
/// declared region shown beside it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Location {
    /// Where it processes data; `None` while unresolved.
    pub resolved: Option<BTreeSet<String>>,
    /// The catalogue entry the result rests on, for staleness.
    pub entry_id: Option<String>,
    pub declared: BTreeSet<String>,
    /// How it resolved, or why not and the question.
    pub statement: String,
}

impl Location {
    /// The leaf as a condition: true when resolved, otherwise unknown.
    pub fn leaf(&self, label: &str) -> CondResult {
        let value = if self.resolved.is_some() {
            Cond::True
        } else {
            Cond::Unknown
        };
        CondResult::new(label, value, Coverage::complete(&self.statement))
    }
}

/// The location leaf (`gdpr-pack.md` section 4.1): resolved only from the
/// catalogue's processing locations, or from a static region literal whose
/// catalogue entry says the region fixes processing. A region read at run
/// time leaves it unresolved. A declared region is shown, never deciding.
pub fn location(recipient: &Recipient, catalogue: &Catalogue) -> Location {
    let declared = recipient.declared_regions.clone();
    let join = |set: &BTreeSet<String>| set.iter().cloned().collect::<Vec<_>>().join(", ");
    let shown = if declared.is_empty() {
        String::new()
    } else {
        format!(
            "; declared region, shown and not deciding: {}",
            join(&declared)
        )
    };
    let unresolved = |why: &str, entry_id: Option<String>| Location {
        resolved: None,
        entry_id,
        declared: declared.clone(),
        statement: format!(
            "location of {} unresolved: {why}; question: where does it process data?{shown}",
            recipient.name()
        ),
    };
    let Some(locator) = &recipient.entry else {
        return unresolved("no catalogue entry", None);
    };
    let id = Some(locator.entry_id.clone());
    let Ok(entry) = catalogue.read_back(locator) else {
        return unresolved("its catalogue entry is not in the loaded catalogue", id);
    };
    let (resolved, how) = if entry.region_fixes_processing {
        if recipient.static_regions.is_empty() {
            return unresolved("its region is not set by a static literal", id);
        }
        if recipient.static_regions.contains(UNRESOLVED_REGION) {
            return unresolved("a region is read at run time", id);
        }
        (
            recipient.static_regions.clone(),
            "static region literal; the catalogue says the region fixes processing",
        )
    } else if entry.processing_locations.is_empty() {
        return unresolved("the catalogue states no processing location", id);
    } else {
        (
            entry.processing_locations.iter().cloned().collect(),
            "catalogue processing locations, a vendor claim",
        )
    };
    Location {
        statement: format!(
            "location of {}: {} ({how}){shown}",
            recipient.name(),
            join(&resolved)
        ),
        resolved: Some(resolved),
        entry_id: id,
        declared,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn organisations_are_keyed_by_normalised_name() {
        for name in ["Stripe, LLC", "stripe", " STRIPE  Inc. "] {
            assert_eq!(third_party_key(name), "third_party:stripe", "{name}");
        }
        assert_eq!(
            third_party_key("Amazon Web Services, Inc."),
            "third_party:amazon web services"
        );
        // A name that is only a legal form keeps it.
        assert_eq!(third_party_key("Inc."), "third_party:inc");
    }
}
