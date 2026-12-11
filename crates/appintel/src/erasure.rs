//! Reachability from the declared erasure trigger (requirement 9, #155): for
//! each function that holds a delete, update or raw ORM site, whether the
//! trigger reaches it over resolved calls. The pack reads claims only, so the
//! answers join the run as `gdpr:erasure_reach` claims, cited by the calls
//! they rest on. They are derived for the evaluation and kept with its
//! results (migration 014).

use appintel_model::{FunctionKey, Origin};
use appintel_pack::{REACH, Reach, deleting_functions, erasure_triggers, reach_value};
use appintel_store::{
    Claim, ClaimTarget, Evidence, IndexEntry, IndexOf, KnowledgeStore, Run, SqliteStore,
};
use std::{collections::BTreeSet, io};

fn function(run: &Run, text: &str) -> Option<FunctionKey> {
    let (path, symbol) = text.split_once('#')?;
    Some(FunctionKey {
        repo: run.snapshot.repository.clone(),
        path: path.into(),
        symbol: symbol.into(),
    })
}

/// The reach claims for `run`, whose claims include the declarations, read
/// from the structural index of `input_set`, the run's extractor input set.
/// With `legacy` (that index, or the input set, may be another run's) the
/// index is not read and every reach is [`Reach::Legacy`].
pub(crate) fn reach_claims(
    store: &SqliteStore,
    run: &Run,
    input_set: &str,
    legacy: bool,
) -> io::Result<Vec<Claim>> {
    let triggers = erasure_triggers(run);
    if triggers.is_empty() {
        return Ok(Vec::new());
    }
    let index = IndexOf {
        snapshot: &run.snapshot,
        input_set,
    };
    let sites = deleting_functions(run);
    let mut claims = Vec::new();
    for trigger in &triggers {
        let Some(from) = function(run, trigger) else {
            continue;
        };
        let defined = !legacy
            && store
                .index_symbol(index, &from.symbol)
                .map_err(io::Error::other)?
                .iter()
                .any(|entry| {
                    matches!(entry, IndexEntry::Definition { at, .. } if at.path == from.path)
                });
        for site in &sites {
            let Some(to) = function(run, site) else {
                continue;
            };
            let (reach, cited) = if legacy {
                (Reach::Legacy, Vec::new())
            } else if !defined {
                (Reach::NotFound, Vec::new())
            } else {
                let found = store
                    .reachable(index, &from, &to)
                    .map_err(io::Error::other)?;
                match found.path {
                    Some(path) => (Reach::Reachable, path),
                    None if found.unresolved.is_empty() => (Reach::Unreachable, Vec::new()),
                    None => (Reach::Undecided, found.unresolved),
                }
            };
            let role = if reach == Reach::Reachable {
                "call_path"
            } else {
                "unresolved_call"
            };
            let evidence = (cited.iter())
                .map(|entry| {
                    let (IndexEntry::Call { at, .. }
                    | IndexEntry::Definition { at, .. }
                    | IndexEntry::Import { at, .. }) = entry;
                    Evidence {
                        origin: Origin::StaticObservation,
                        role: role.into(),
                        source: run.snapshot.clone(),
                        locator: at.clone().into(),
                    }
                })
                .collect();
            claims.push(Claim {
                subject: format!("function:{site}"),
                predicate: REACH.into(),
                target: ClaimTarget::Value(reach_value(reach, trigger)),
                scope: "code".into(),
                standing: "supported".into(),
                confidence: "high".into(),
                units: BTreeSet::new(),
                inputs: BTreeSet::new(),
                evidence,
                verification: Vec::new(),
            });
        }
    }
    Ok(claims)
}
