//! The pack evaluated on a run's current basis (model section 6), with the
//! results kept per basis and reused while the basis is unchanged.
//!
//! Two scopes are evaluated (`business-context.md` section 5): official
//! results on the approved context version only, and the impact scope,
//! which puts the current declarations file in place of the approved
//! version. Proposals never enter a basis.

use crate::context::{Approval, Context, Version};
use appintel_model::content_sha256;
use appintel_runtime::TrustedSettings;
use appintel_store::{Basis, Evaluation, KnowledgeStore, Run, SqliteStore};
use std::{collections::BTreeSet, io};

/// Official and impact results, and whether both were reused.
pub(crate) struct Evaluated {
    pub official: Evaluation,
    pub impact: Evaluation,
    pub reused: bool,
}

/// The results on `run`'s current basis. The approved hashes come from
/// trusted configuration only; an approved context version counts only
/// while its content is held.
pub(crate) fn current(
    trusted: &TrustedSettings,
    store: &mut SqliteStore,
    run: &Run,
    context: &Context,
) -> io::Result<Evaluated> {
    let basis = Basis {
        snapshot: run.snapshot.clone(),
        analysis_inputs: store
            .basis_inputs(&run.snapshot)
            .map_err(io::Error::other)?,
        approved_context_hash: None,
        approved_decision_hashes: trusted.approved_decision_hashes.iter().cloned().collect(),
        pack_version: appintel_pack::VERSION.into(),
        catalogue_hash: content_sha256(appintel_extractor_ts::PROVIDER_CATALOGUE.as_bytes()),
        // The catalogue carries no retrieval dates yet (#149).
        stale_catalogue_entries: BTreeSet::new(),
    };
    let approved = match &context.approval {
        Approval::Held(version) => Some(version),
        Approval::None | Approval::Unavailable { .. } => None,
    };
    let (official, official_reused) = evaluate(store, run, basis.clone(), approved, true)?;
    let (impact, impact_reused) = evaluate(store, run, basis, Some(&context.proposed()), false)?;
    Ok(Evaluated {
        official,
        impact,
        reused: official_reused && impact_reused,
    })
}

/// Evaluate, or reuse, the results on `basis` with `version`'s declarations.
fn evaluate(
    store: &mut SqliteStore,
    run: &Run,
    mut basis: Basis,
    version: Option<&Version>,
    confirmed: bool,
) -> io::Result<(Evaluation, bool)> {
    basis.approved_context_hash = version.map(|version| version.hash.clone());
    if let Some(kept) = store.evaluation(&basis).map_err(io::Error::other)? {
        return Ok((kept, true));
    }
    let declarations = version
        .map(|version| crate::context::claims(version, run, confirmed))
        .unwrap_or_default();
    let mut evaluated = run.clone();
    evaluated.claims.extend(declarations.iter().cloned());
    let evaluation = Evaluation {
        basis_id: basis.id(),
        basis,
        requirements: appintel_pack::evaluate(&evaluated),
        declarations,
    };
    store
        .record_evaluation(&evaluation)
        .map_err(io::Error::other)?;
    Ok((evaluation, false))
}
