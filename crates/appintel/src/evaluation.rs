//! The pack evaluated on a run's current basis (model section 6), with the
//! results kept per basis and reused while the basis is unchanged.

use appintel_model::content_sha256;
use appintel_runtime::TrustedSettings;
use appintel_store::{Basis, Evaluation, KnowledgeStore, Run, SqliteStore};
use std::{collections::BTreeSet, io};

/// The results on `run`'s current basis, and whether they were reused.
/// The approved hashes come from trusted configuration only.
pub(crate) fn current(
    trusted: &TrustedSettings,
    store: &mut SqliteStore,
    run: &Run,
) -> io::Result<(Evaluation, bool)> {
    let basis = Basis {
        snapshot: run.snapshot.clone(),
        analysis_inputs: store
            .basis_inputs(&run.snapshot)
            .map_err(io::Error::other)?,
        approved_context_hash: trusted.approved_context_hash.clone(),
        approved_decision_hashes: trusted.approved_decision_hashes.iter().cloned().collect(),
        pack_version: appintel_pack::VERSION.into(),
        catalogue_hash: content_sha256(appintel_extractor_ts::PROVIDER_CATALOGUE.as_bytes()),
        // The catalogue carries no retrieval dates yet (#149).
        stale_catalogue_entries: BTreeSet::new(),
    };
    if let Some(kept) = store.evaluation(&basis).map_err(io::Error::other)? {
        return Ok((kept, true));
    }
    let evaluation = Evaluation {
        basis_id: basis.id(),
        basis,
        requirements: appintel_pack::evaluate(run),
    };
    store
        .record_evaluation(&evaluation)
        .map_err(io::Error::other)?;
    Ok((evaluation, false))
}
