//! Requirement 12, transport encryption to external destinations
//! (`gdpr-pack.md` section 4.2): a path obligation over every discovered
//! path to an external host. Violated when a discovered path uses plaintext
//! transport, or when the code turns certificate verification off while a
//! path to an external host exists (#156); otherwise needs review with the
//! discovered paths and the gap. Never satisfied: path coverage is never complete in the PoC.

use crate::resolution::Reader;
use crate::{plural, public_host};
use appintel_model::{Coverage, GapReason, ReqResult, Value};
use appintel_store::ClaimTarget;
use std::collections::{BTreeMap, BTreeSet};

const LABEL: &str = "transport_encryption";

pub(crate) fn transport_encryption(reader: &Reader) -> ReqResult {
    let run = reader.run;
    let claims = reader.claims(&["external_host", "transport_scheme"]);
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
    // Verification turned off in code applies to every connection the code
    // makes, so it violates the check once a path to an external host exists.
    let tls_off: Vec<String> = reader
        .claims(&["tls_verification_disabled"])
        .into_iter()
        .flat_map(|claim| {
            let setting = match &claim.target {
                ClaimTarget::Value(text) => serde_json::from_str::<serde_json::Value>(text)
                    .ok()
                    .and_then(|key| key["setting"].as_str().map(str::to_owned))
                    .unwrap_or_default(),
                ClaimTarget::Entity(_) => String::new(),
            };
            claim.evidence.iter().filter_map(move |evidence| {
                let at = evidence.locator.as_code()?;
                Some(format!(
                    "certificate verification disabled ({setting}) at {}:{}:{}",
                    at.path, at.sl, at.sc
                ))
            })
        })
        .collect();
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
    if !tls_off.is_empty() {
        statement.push_str(&format!("; {}", tls_off.join("; ")));
        if paths.is_empty() {
            statement.push_str(", with no path to an external host found");
        }
    }
    let mut gaps = vec![
        "outbound calls without a static URL host".to_owned(),
        "transport inside SDK clients".to_owned(),
        "certificate verification settings other than rejectUnauthorized false and NODE_TLS_REJECT_UNAUTHORIZED".to_owned(),
    ];
    let mut coverage = Coverage::default()
        .with_gap(GapReason::DynamicHost, [])
        .with_gap(GapReason::SdkTransport, [])
        .with_gap(GapReason::OtherTlsSetting, []);
    if !internal.is_empty() {
        gaps.push(format!(
            "{} not counted as external",
            plural(internal.len(), "private or local host")
        ));
        coverage = coverage.with_gap(GapReason::PrivateHost, internal.into_iter().cloned());
    }
    if let Some((prose, gap)) = crate::inventory::unparsed(run) {
        gaps.push(prose);
        coverage = coverage.with_gap(gap.reason, gap.items);
    }
    statement.push_str(&format!("; not examined: {}", gaps.join(", ")));
    let value = if plaintext.is_empty() && (tls_off.is_empty() || paths.is_empty()) {
        Value::NeedsReview
    } else {
        Value::Violated
    };
    // The external hosts its discovered paths reach.
    coverage.examined = hosts
        .iter()
        .map(|host| format!("external_host:{host}"))
        .collect();
    ReqResult::check(
        LABEL,
        value,
        Coverage {
            statement,
            ..coverage
        },
    )
}
