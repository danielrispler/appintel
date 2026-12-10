//! The pack evaluated on a run's current basis (model section 6), with the
//! results kept per basis and reused while the basis is unchanged.

use appintel_pack::{Catalogue, DEFAULT_FRESHNESS_DAYS, Date, Inputs};
use appintel_runtime::TrustedSettings;
use appintel_store::{Basis, Evaluation, KnowledgeStore, Run, SqliteStore};
use std::io;

/// The results on `run`'s current basis on the date `today`, and whether
/// they were reused. The approved hashes, the catalogue's path and its
/// freshness period come from trusted configuration only.
pub(crate) fn current(
    trusted: &TrustedSettings,
    store: &mut SqliteStore,
    run: &Run,
    catalogue: &Catalogue,
    today: Date,
) -> io::Result<(Evaluation, bool)> {
    let freshness = trusted
        .catalogue_freshness_days
        .unwrap_or(DEFAULT_FRESHNESS_DAYS);
    let basis = Basis {
        snapshot: run.snapshot.clone(),
        analysis_inputs: store
            .basis_inputs(&run.snapshot)
            .map_err(io::Error::other)?,
        approved_context_hash: trusted.approved_context_hash.clone(),
        approved_decision_hashes: trusted.approved_decision_hashes.iter().cloned().collect(),
        pack_version: appintel_pack::VERSION.into(),
        catalogue_hash: catalogue.sha256.clone(),
        stale_catalogue_entries: catalogue.stale_entries(today, freshness),
    };
    if let Some(kept) = store.evaluation(&basis).map_err(io::Error::other)? {
        return Ok((kept, true));
    }
    let requirements = appintel_pack::evaluate(&Inputs {
        run,
        catalogue,
        stale_entries: &basis.stale_catalogue_entries,
    });
    let evaluation = Evaluation {
        basis_id: basis.id(),
        basis,
        requirements,
    };
    store
        .record_evaluation(&evaluation)
        .map_err(io::Error::other)?;
    Ok((evaluation, false))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn an_entry_going_stale_re_evaluates_an_unchanged_snapshot() {
        let catalogue = Catalogue::parse(
            br#"{"packages": {}, "prefixes": {}, "entries": {"mailer": {
              "organisation": "Mailer Inc.", "legal_seat": "US", "offered_regions": [],
              "processing_locations": ["US"], "recipient_categories": [],
              "region_fixes_processing": false,
              "provenance": {"source_url": "https://mailer.example/dpa",
                "retrieved": "2026-01-10", "limitations": "None stated."},
              "status": "vendor_claim"}}}"#,
        )
        .unwrap();
        let analysed = crate::analysis::tests::analysed(|root| {
            crate::analysis::tests::source(root, "lib.ts", "export const x = 1;\n");
        });
        let mut store = SqliteStore::open(analysed.folder.path().unwrap()).unwrap();
        let mut on = |date: &str| {
            current(
                &TrustedSettings::default(),
                &mut store,
                &analysed.run,
                &catalogue,
                date.parse().unwrap(),
            )
            .unwrap()
        };
        let (fresh, _) = on("2027-01-09");
        assert!(fresh.basis.stale_catalogue_entries.is_empty());
        let (_, reused) = on("2027-01-09");
        assert!(reused);
        // 365 days after retrieval, with the same run.
        let (stale, reused) = on("2027-01-10");
        assert!(!reused);
        assert_eq!(
            stale.basis.stale_catalogue_entries,
            BTreeSet::from(["mailer".to_owned()])
        );
        assert_eq!(stale.basis.snapshot, fresh.basis.snapshot);
        assert_ne!(stale.basis_id, fresh.basis_id);
    }
}
