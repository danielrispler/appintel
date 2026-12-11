//! Decision records (`verification.md` section 5, threat model section 3):
//! judgements, risk acceptances and manual technical verifications, one per
//! YAML file in the `decisions` folder beside the declarations file.
//!
//! A record's hash is the SHA-256 of its canonical JSON after redaction, as
//! a declaration item's is, and every ingest keeps that content in the
//! store under the hash (migration 009). A record counts only while that hash is in
//! trusted configuration's `approved_decision_hashes`: an unlisted or edited
//! record changes nothing and is reported as unapproved, and a listed hash
//! that names no record is reported as missing. A record the pack does not
//! allow (a manual verification of a claim type that does not opt in, a
//! judgement on something the requirement does not have) is refused whether
//! or not it is listed. AppIntel never writes trusted configuration.

use crate::context::{SCHEMAS, canonical};
use appintel_model::content_sha256;
use appintel_pack::{
    Acceptance, Date, Judgement, MANUAL_VERIFICATION_CLAIM_TYPES, ManualVerification, Requirement,
    Settled, Tree,
};
use appintel_runtime::TrustedSettings;
use appintel_store::{KnowledgeStore, RiskAcceptance, SqliteStore};
use serde_json::Value;
use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
};

/// Why a record counts or not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Status {
    Approved,
    /// Its hash is not in trusted configuration.
    Unapproved,
    /// An approved risk acceptance past its expiry date.
    Expired,
    /// The pack does not allow it.
    Refused(String),
    /// Not a valid record; it has no hash.
    Invalid(String),
}

/// One file in the decisions folder.
#[derive(Clone, Debug)]
pub(crate) struct Record {
    pub file: String,
    /// `judgement`, `risk_acceptance` or `manual_verification`; empty when
    /// invalid.
    pub kind: String,
    /// Empty when invalid.
    pub hash: String,
    pub status: Status,
}

/// The decision records of one repository as one command sees them.
#[derive(Clone, Debug, Default)]
pub(crate) struct Decisions {
    pub folder: PathBuf,
    /// Ordered by file name.
    pub records: Vec<Record>,
    /// Approved hashes that name no record in the folder.
    pub missing: Vec<String>,
    /// What the evaluation applies: the approved records only.
    pub applied: appintel_pack::Decisions,
}

impl Decisions {
    /// The hashes of the records that count: the basis's decision hashes.
    /// Revoking one changes the basis, so every result that relied on it is
    /// re-evaluated.
    pub(crate) fn hashes(&self) -> BTreeSet<String> {
        (self.records.iter())
            .filter(|r| r.status == Status::Approved)
            .map(|r| r.hash.clone())
            .collect()
    }

    /// The hashes `approved_decision_hashes` would list to approve every
    /// record AppIntel would apply.
    pub(crate) fn approvable(&self) -> BTreeSet<String> {
        (self.records.iter())
            .filter(|r| matches!(r.status, Status::Approved | Status::Unapproved))
            .map(|r| r.hash.clone())
            .collect()
    }
}

/// Read every `*.yaml` or `*.yml` file in `folder` (none when it does not
/// exist), keep each valid record's redacted content in the store under its
/// hash, and check each against the pack and trusted configuration on the
/// date `today`.
pub(crate) fn load(
    folder: &Path,
    trusted: &TrustedSettings,
    store: &mut SqliteStore,
    repository: &str,
    today: Date,
) -> io::Result<Decisions> {
    let mut decisions = Decisions {
        folder: folder.to_owned(),
        ..Decisions::default()
    };
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            decisions.missing = trusted.approved_decision_hashes.clone();
            return Ok(decisions);
        }
        Err(error) => return Err(error),
    };
    let mut paths = Vec::new();
    for entry in entries {
        let path = entry?.path();
        let yaml = path.extension().is_some_and(|e| e == "yaml" || e == "yml");
        if yaml && fs::metadata(&path)?.is_file() {
            paths.push(path);
        }
    }
    paths.sort();
    let approved: BTreeSet<&String> = trusted.approved_decision_hashes.iter().collect();
    let mut found = BTreeSet::new();
    let mut stored = Vec::new();
    for path in paths {
        let file = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let content = match load_record(&path) {
            Ok(content) => content,
            Err(error) if error.kind() == io::ErrorKind::InvalidData => {
                let error = error
                    .to_string()
                    .replace(&path.display().to_string(), &file);
                decisions.records.push(Record {
                    file,
                    kind: String::new(),
                    hash: String::new(),
                    status: Status::Invalid(error),
                });
                continue;
            }
            Err(error) => return Err(error),
        };
        let canonical = canonical(&content);
        let hash = content_sha256(canonical.as_bytes());
        // The same record in two files applies once.
        let first = found.insert(hash.clone());
        if first {
            stored.push((hash.clone(), canonical));
        }
        let kind = text(&content["kind"]);
        let status = match refusal(&content) {
            Some(reason) => Status::Refused(reason),
            None if !approved.contains(&hash) => Status::Unapproved,
            None if expired(&content, today) => Status::Expired,
            None => {
                if first {
                    apply(&mut decisions.applied, &hash, &content);
                }
                Status::Approved
            }
        };
        decisions.records.push(Record {
            file,
            kind,
            hash,
            status,
        });
    }
    store
        .record_decision_records(repository, &stored)
        .map_err(io::Error::other)?;
    decisions.missing = (trusted.approved_decision_hashes.iter())
        .filter(|hash| !found.contains(*hash))
        .cloned()
        .collect();
    Ok(decisions)
}

/// The record as JSON, validated, then redacted: the hash covers exactly
/// the content applied. Text that is only white space is refused here too,
/// whatever the schema validator takes for white space: a record must say
/// who decided, why and on what evidence.
fn load_record(path: &Path) -> io::Result<Value> {
    let mut content = crate::context::load(path, SCHEMAS.decision, "decision record")?
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "decision record vanished"))?;
    appintel_redact::redactor().redact_json(&mut content);
    if crate::context::holds_blank_text(&content) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "decision record: a text field is blank",
        ));
    }
    Ok(content)
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

/// A risk acceptance past its expiry date no longer annotates.
fn expired(content: &Value, today: Date) -> bool {
    content["kind"] == "risk_acceptance"
        && content["expires"]
            .as_str()
            .and_then(|expires| expires.parse::<Date>().ok())
            .is_none_or(|expires| expires < today)
}

/// Why the pack does not allow a valid record, if it does not.
fn refusal(content: &Value) -> Option<String> {
    let kind = content["kind"].as_str().unwrap_or_default();
    if kind == "manual_verification" {
        let claim_type = text(&content["claim_type"]);
        return (!MANUAL_VERIFICATION_CLAIM_TYPES.contains(&claim_type.as_str())).then(|| {
            format!(
                "manual technical verification of claim type {claim_type}, which does not \
                 opt in to it (opting in: {})",
                MANUAL_VERIFICATION_CLAIM_TYPES.join(", ")
            )
        });
    }
    let id = text(&content["requirement"]);
    let Some(requirement) = appintel_pack::requirements().iter().find(|r| r.id == id) else {
        return Some(format!("the pack has no requirement {id}"));
    };
    if !requirement.human_decisions.iter().any(|d| d == kind) {
        return Some(format!(
            "requirement {id} allows no {}",
            kind.replace('_', " ")
        ));
    }
    if kind == "risk_acceptance" {
        let facet = text(&content["facet"]);
        return (!requirement.facets.contains_key(&facet))
            .then(|| format!("requirement {id} has no {facet} facet"));
    }
    let settles_check = matches!(content["value"].as_str(), Some("satisfied" | "violated"));
    match (content["check"].as_str(), content["condition"].as_str()) {
        (Some(check), _) if !requirement.checks.contains_key(check) => {
            Some(format!("requirement {id} has no check {check}"))
        }
        (Some(_), _) if !settles_check => {
            Some("a check is settled as satisfied or violated".into())
        }
        (_, Some(condition)) if !conditions(requirement).contains(condition) => {
            Some(format!("requirement {id} has no condition {condition}"))
        }
        (_, Some(_)) if settles_check => Some("a condition is settled as true or false".into()),
        _ => None,
    }
}

/// The condition leaves a requirement uses: its applicability conditions
/// and exceptions, and the guards and exceptions in its facet trees.
fn conditions(requirement: &Requirement) -> BTreeSet<&str> {
    fn walk<'r>(tree: &'r Tree, into: &mut BTreeSet<&'r str>) {
        match tree {
            Tree::Check(_) => {}
            Tree::AllOf(kids) | Tree::AnyOf(kids) => kids.iter().for_each(|k| walk(k, into)),
            Tree::When { condition, body } => {
                into.insert(condition);
                walk(body, into);
            }
            Tree::Unless { exception, body } => {
                into.insert(exception);
                walk(body, into);
            }
        }
    }
    let applicability = &requirement.applicability;
    let mut names: BTreeSet<&str> = (applicability.conditions.iter())
        .chain(&applicability.exceptions)
        .map(String::as_str)
        .collect();
    for tree in requirement.facets.values() {
        walk(tree, &mut names);
    }
    names
}

/// Add an approved, allowed record to what the evaluation applies.
fn apply(applied: &mut appintel_pack::Decisions, hash: &str, content: &Value) {
    let record = hash.to_owned();
    match content["kind"].as_str() {
        Some("judgement") => applied.judgements.push(Judgement {
            record,
            requirement: text(&content["requirement"]),
            target: text(&content["check"]) + &text(&content["condition"]),
            settles: match &content["value"] {
                Value::String(value) if value == "satisfied" => Settled::Satisfied,
                Value::String(_) => Settled::Violated,
                Value::Bool(true) => Settled::True,
                _ => Settled::False,
            },
            by: text(&content["by"]),
            date: text(&content["date"]),
        }),
        Some("risk_acceptance") => applied.risk_acceptances.push(Acceptance {
            requirement: text(&content["requirement"]),
            facet: text(&content["facet"]),
            annotation: RiskAcceptance {
                record,
                owner: text(&content["owner"]),
                expires: text(&content["expires"]),
                rationale: text(&content["rationale"]),
            },
        }),
        _ => applied.verifications.push(ManualVerification {
            record,
            claim_type: text(&content["claim_type"]),
            subject: text(&content["subject"]),
            established: text(&content["established"]),
            method: text(&content["method"]),
            by: text(&content["by"]),
        }),
    }
}
