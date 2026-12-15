//! Third parties (model section 1, `gdpr-pack.md` section 4.1), from code.
//!
//! A third party is produced only from a direct SDK call that transfers data
//! (never a construction, a hand-off or an installed package), or from a
//! non-SDK outbound call to a static host the catalogue maps. It is keyed by
//! its normalised organisation name and linked to its hosts and packages.
//! The catalogue's statements and a static region literal on its clients'
//! constructors are separate claims on it. What was not counted (SDK
//! constructions, hand-offs, hosts that are not static) is listed in the
//! run's `recipients` coverage, and the recipient inventory in the pack
//! reads all of it back.

use super::{SCOPE, coverage};
use appintel_model::{Client, EntityKind, EvidenceLocator, Fact, FactKey, Origin};
use appintel_pack::{Catalogue, Entry, third_party_key};
use appintel_store::{Claim, ClaimTarget, Evidence, Run, VerificationRecord};
use std::collections::{BTreeMap, BTreeSet};

/// A claim under construction: its sites merge when it repeats.
type Key = (String, &'static str, bool, String);

/// Claims `subject predicate target` merged over their sources.
#[derive(Default)]
struct Claims(BTreeMap<Key, Claim>);

impl Claims {
    fn add(&mut self, subject: &str, predicate: &'static str, target: ClaimTarget, from: &Claim) {
        let (entity, text) = match &target {
            ClaimTarget::Entity(key) => (true, key.clone()),
            ClaimTarget::Value(value) => (false, value.clone()),
        };
        match self.0.entry((subject.to_owned(), predicate, entity, text)) {
            std::collections::btree_map::Entry::Vacant(slot) => {
                slot.insert(Claim {
                    subject: subject.to_owned(),
                    predicate: predicate.into(),
                    target,
                    ..from.clone()
                });
            }
            std::collections::btree_map::Entry::Occupied(mut slot) => {
                let claim = slot.get_mut();
                claim.units.extend(from.units.iter().cloned());
                claim.inputs.extend(from.inputs.iter().cloned());
                claim.evidence.extend(from.evidence.iter().cloned());
            }
        }
    }
}

/// The provider's catalogue entry, with its id.
fn entry<'a>(catalogue: &'a Catalogue, package: &str) -> Option<(&'a str, &'a Entry)> {
    let provider = catalogue.packages.provider(package)?;
    let (id, entry) = catalogue.entries.get_key_value(provider)?;
    Some((id, entry))
}

fn host_entry<'a>(catalogue: &'a Catalogue, host: &str) -> Option<(&'a str, &'a Entry)> {
    catalogue
        .entries
        .iter()
        .find(|(_, entry)| {
            entry
                .hosts
                .iter()
                .any(|owned| owned.eq_ignore_ascii_case(host))
        })
        .map(|(id, entry)| (id.as_str(), entry))
}

/// Add the run's third parties, their claims and the `recipients` coverage.
pub(super) fn add(run: &mut Run, facts: &[Fact], catalogue: &Catalogue) {
    let mut found = Claims::default();
    // Catalogue entries that produced a third party, by entity key.
    let mut mapped: BTreeMap<String, &str> = BTreeMap::new();
    let mut units: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut sdk_calls = false;
    let sources = run.claims.clone();
    for claim in &sources {
        match (claim.predicate.as_str(), &claim.target) {
            ("outbound_call", ClaimTarget::Value(key)) => {
                let Ok(key) = serde_json::from_str::<serde_json::Value>(key) else {
                    continue;
                };
                if key["client"] != "sdk" || key["sdk_level"] != "direct" {
                    continue;
                }
                if key["data_transfer"] != true {
                    continue;
                }
                let package = key["package"].as_str().unwrap_or_default();
                sdk_calls = true;
                let endpoint = &key["endpoint"];
                let (owner, gap) = if endpoint == "none" {
                    (entry(catalogue, package), Some("no_entry"))
                } else if let Some(host) = endpoint["host"].as_str() {
                    if run.entities.contains_key(&format!("external_host:{host}")) {
                        (host_entry(catalogue, host), None)
                    } else {
                        (None, Some("private_endpoint"))
                    }
                } else {
                    (None, Some("unresolved_endpoint"))
                };
                match owner {
                    Some((id, entry)) => {
                        let party = third_party_key(&entry.organisation);
                        mapped.insert(party.clone(), id);
                        found.add(
                            &party,
                            "uses_package",
                            ClaimTarget::Value(package.to_owned()),
                            claim,
                        );
                    }
                    None => {
                        if let Some(gap) = gap {
                            for at in claim.evidence.iter().filter_map(|e| e.locator.as_code()) {
                                units.entry(gap.into()).or_default().insert(at.path.clone());
                                let op = key["operation"].as_str().unwrap_or("unresolved");
                                units
                                    .entry(format!("{gap}_sites"))
                                    .or_default()
                                    .insert(format!("{package}.{op} at {}:{}", at.path, at.sl));
                            }
                        }
                    }
                }
            }
            ("external_host", ClaimTarget::Entity(host)) => {
                let Some(name) = host
                    .strip_prefix("external_host:")
                    .filter(|name| !name.contains('/'))
                else {
                    continue;
                };
                let owner = host_entry(catalogue, name);
                if let Some((id, entry)) = owner {
                    let party = third_party_key(&entry.organisation);
                    mapped.insert(party.clone(), id);
                    found.add(&party, "has_host", ClaimTarget::Entity(host.clone()), claim);
                }
            }
            ("client_region", ClaimTarget::Value(key)) => {
                let Ok(key) = serde_json::from_str::<serde_json::Value>(key) else {
                    continue;
                };
                let region = key["region"].as_str().unwrap_or_default();
                if let Some((id, entry)) = entry(catalogue, key["package"].as_str().unwrap_or(""))
                    && (key["endpoint"] == "none"
                        || key["endpoint"]["host"].as_str().is_some_and(|host| {
                            run.entities.contains_key(&format!("external_host:{host}"))
                                && host_entry(catalogue, host).is_some_and(|(_, owner)| {
                                    owner.organisation == entry.organisation
                                })
                        }))
                {
                    let party = third_party_key(&entry.organisation);
                    mapped.insert(party.clone(), id);
                    found.add(
                        &party,
                        "static_region",
                        ClaimTarget::Value(region.to_owned()),
                        claim,
                    );
                }
            }
            _ => {}
        }
    }
    // A region literal alone makes no recipient: only a call or a host does.
    let recipients: BTreeSet<String> = found
        .0
        .keys()
        .filter(|(_, predicate, _, _)| matches!(*predicate, "uses_package" | "has_host"))
        .map(|(subject, _, _, _)| subject.clone())
        .collect();
    let mut claims: Vec<Claim> = found
        .0
        .into_values()
        .filter(|claim| recipients.contains(claim.subject.as_str()))
        .collect();
    for party in &recipients {
        let id = mapped[party];
        let entry = &catalogue.entries[id];
        let locator = catalogue
            .locator(id)
            .expect("the entry is in the catalogue");
        let documented = |predicate: &str, value: String| Claim {
            subject: party.clone(),
            predicate: predicate.to_owned(),
            target: ClaimTarget::Value(value.clone()),
            scope: SCOPE.into(),
            standing: "supported".into(),
            confidence: "medium".into(),
            units: BTreeSet::new(),
            inputs: BTreeSet::new(),
            evidence: vec![Evidence {
                origin: Origin::Documented,
                role: "supports".into(),
                source: run.snapshot.clone(),
                locator: EvidenceLocator::Catalogue(locator.clone()),
            }],
            verification: vec![VerificationRecord {
                criterion: "catalogue-entry".into(),
                version: "1".into(),
                method: format!("provider catalogue {}", catalogue.sha256),
                result: "supported".into(),
                established: format!(
                    "catalogue entry {id} states {predicate}: {value} (vendor claim)"
                ),
            }],
        };
        let advertised = &entry.processing_locations;
        claims.push(documented("organisation", entry.organisation.clone()));
        claims.push(documented("legal_seat", entry.legal_seat.clone()));
        claims.push(documented(
            "advertised_locations",
            if advertised.is_empty() {
                "none advertised".to_owned()
            } else {
                advertised.join(", ")
            },
        ));
        run.entities
            .insert(party.clone(), EntityKind::ThirdParty.as_str().into());
    }
    run.claims.extend(claims);

    // What was not counted: constructions, hand-offs and dynamic hosts.
    for fact in facts {
        let FactKey::OutboundCall {
            client, package, ..
        } = &fact.key
        else {
            continue;
        };
        let unit = match (client, fact.attrs.get("sdk_level").and_then(|l| l.as_str())) {
            (Client::Sdk, Some("construction")) => "construction",
            (Client::Sdk, Some("indirect")) => "hand_off",
            (Client::Sdk, _) => continue,
            _ if package.value() == Some("@trpc/client") => continue,
            _ if fact.attrs.contains_key("external_host") => continue,
            _ if fact.attrs.contains_key("same_origin") => continue,
            _ => "dynamic_host",
        };
        units
            .entry(unit.to_owned())
            .or_default()
            .insert(fact.unit.path.clone());
    }
    if sdk_calls || !units.is_empty() {
        let counts = [("third_parties".to_owned(), recipients.len() as i64)].into();
        run.coverage.insert(
            "recipients".into(),
            coverage("completed", "An endpoint set only in the deployment environment by the SDK is not visible in code.", units, counts),
        );
    }
}
