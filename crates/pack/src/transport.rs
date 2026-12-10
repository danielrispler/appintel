//! Requirement 12, transport encryption to external destinations
//! (`gdpr-pack.md` section 4.2): a path obligation over every discovered
//! path to an external host. Violated when a discovered path uses plaintext
//! transport; otherwise needs review with the discovered paths and the gap.
//! Never satisfied: path coverage is never complete in the PoC.

use appintel_model::{Coverage, ReqResult, Value};
use appintel_store::{Claim, ClaimTarget, Run};
use std::collections::{BTreeMap, BTreeSet};

const LABEL: &str = "transport_encryption";

/// Claims at supported or better (`verification.md` section 3.7).
fn established(claim: &Claim) -> bool {
    matches!(claim.standing.as_str(), "supported" | "verified")
}

/// The host of a public external host entity. Private and local hosts are
/// keyed under their repository, so their key holds a `/`.
fn public_host(key: &str) -> Option<&str> {
    key.strip_prefix("external_host:")
        .filter(|host| !host.contains('/'))
}

fn plural(n: usize, word: &str) -> String {
    match n {
        1 => format!("1 {word}"),
        n => format!("{n} {word}s"),
    }
}

pub(crate) fn transport_encryption(run: &Run) -> ReqResult {
    let claims = run.claims.iter().filter(|claim| established(claim));
    // Calling scope and host of each discovered path; each host's schemes.
    let mut paths: BTreeSet<(&str, &str)> = BTreeSet::new();
    let mut schemes: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    let mut plaintext = Vec::new();
    let mut internal = BTreeSet::new();
    for claim in claims {
        match (claim.predicate.as_str(), &claim.target) {
            ("external_host", ClaimTarget::Entity(key)) => match public_host(key) {
                Some(host) => {
                    paths.insert((&claim.subject, host));
                }
                None => {
                    internal.insert(key);
                }
            },
            ("transport_scheme", ClaimTarget::Value(scheme)) => {
                let Some(host) = public_host(&claim.subject) else {
                    continue;
                };
                schemes.entry(host).or_default().insert(scheme);
                if scheme == "http" {
                    plaintext.extend(claim.evidence.iter().filter_map(|evidence| {
                        let at = evidence.locator.as_code()?;
                        Some(format!(
                            "plaintext http to {host} at {}:{}:{}",
                            at.path, at.sl, at.sc
                        ))
                    }));
                }
            }
            _ => {}
        }
    }
    let hosts: BTreeSet<&str> = paths.iter().map(|(_, host)| *host).collect();
    let mut statement = if paths.is_empty() {
        "0 paths to external hosts".to_owned()
    } else {
        let listed: Vec<String> = paths
            .iter()
            .map(|(scope, host)| {
                let scheme = schemes.get(host).map_or("scheme unknown".to_owned(), |s| {
                    s.iter().copied().collect::<Vec<_>>().join(", ")
                });
                format!("{scope} to {host} ({scheme})")
            })
            .collect();
        format!(
            "{} to {}: {}",
            plural(paths.len(), "path"),
            plural(hosts.len(), "external host"),
            listed.join("; ")
        )
    };
    if !plaintext.is_empty() {
        statement.push_str(&format!("; {}", plaintext.join("; ")));
    }
    let mut gaps = vec![
        "outbound calls without a static URL host".to_owned(),
        "transport inside SDK clients".to_owned(),
        "certificate verification settings".to_owned(),
    ];
    if !internal.is_empty() {
        gaps.push(format!(
            "{} not counted as external",
            plural(internal.len(), "private or local host")
        ));
    }
    let unparsed: BTreeSet<&String> = run
        .coverage
        .values()
        .flat_map(|coverage| coverage.units.get("parse_error"))
        .flatten()
        .collect();
    if !unparsed.is_empty() {
        gaps.push(format!("{} not parsed", plural(unparsed.len(), "file")));
    }
    statement.push_str(&format!("; not examined: {}", gaps.join(", ")));
    let value = if plaintext.is_empty() {
        Value::NeedsReview
    } else {
        Value::Violated
    };
    ReqResult::check(LABEL, value, Coverage::incomplete(&statement))
}
