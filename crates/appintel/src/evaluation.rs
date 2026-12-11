//! The pack evaluated on a run's current basis (model section 6), with the
//! results kept per basis and reused while the basis is unchanged.
//!
//! Two scopes are evaluated (`business-context.md` section 5): official
//! results on the approved context version only, and the impact scope,
//! which puts the current declarations file in place of the approved
//! version. Proposals never enter a basis.

use crate::context::{Approval, Context, Version};
use appintel_pack::{Catalogue, DEFAULT_FRESHNESS_DAYS, Date, Inputs};
use appintel_runtime::TrustedSettings;
use appintel_store::{Basis, Evaluation, EvaluationScope, KnowledgeStore, Run, SqliteStore};
use std::io;

/// Official and impact results, and whether both were reused.
pub(crate) struct Evaluated {
    pub official: Evaluation,
    pub impact: Evaluation,
    pub reused: bool,
}

/// The results on `run`'s current basis on the date `today`. The approved
/// hashes, the catalogue's path and its freshness period come from trusted
/// configuration only; an approved context version counts only while its
/// content is held, and an approved decision record only while it is found
/// unchanged and the pack allows it.
pub(crate) fn current(
    trusted: &TrustedSettings,
    store: &mut SqliteStore,
    run: &Run,
    context: &Context,
    catalogue: &Catalogue,
    today: Date,
) -> io::Result<Evaluated> {
    let freshness = trusted
        .catalogue_freshness_days
        .unwrap_or(DEFAULT_FRESHNESS_DAYS);
    // The run's own inputs, not the snapshot's: another run of the snapshot,
    // under another analysis scope, may have replaced those since. A run
    // recorded before its inputs were kept falls back to the snapshot's,
    // which may be another run's, so its results are neither kept under that
    // basis nor taken from it.
    let mut analysis_inputs = store.run_inputs(&run.id).map_err(io::Error::other)?;
    let own_inputs = !analysis_inputs.is_empty();
    if !own_inputs {
        analysis_inputs = store
            .basis_inputs(&run.snapshot)
            .map_err(io::Error::other)?;
    }
    let basis = Basis {
        snapshot: run.snapshot.clone(),
        analysis_inputs,
        approved_context_hash: None,
        scope: EvaluationScope::Official,
        approved_decision_hashes: context.decisions.hashes(),
        pack_version: appintel_pack::VERSION.into(),
        evaluation_code: env!("APPINTEL_EVALUATION_CODE").into(),
        catalogue_hash: catalogue.sha256.clone(),
        stale_catalogue_entries: catalogue.stale_entries(today, freshness),
    };
    // The structural index of the run's extractor input set. Rows from before
    // it was kept per input set (migration 013), like a borrowed input set,
    // may be another run's: erasure reach is not decided on them, and the
    // results are not kept.
    let input_set = (basis.analysis_inputs.iter())
        .find(|input| input.kind == "extractor_input_set")
        .map_or(String::new(), |input| input.version.clone());
    let legacy_index = store
        .index_is_legacy(appintel_store::IndexOf {
            snapshot: &run.snapshot,
            input_set: &input_set,
        })
        .map_err(io::Error::other)?;
    let approved = match &context.approval {
        Approval::Held(version) => Some(version),
        Approval::None | Approval::Unavailable { .. } => None,
    };
    let scope = Scope {
        run,
        catalogue,
        decisions: &context.decisions.applied,
        basis,
        input_set,
        legacy: !own_inputs || legacy_index,
    };
    let (official, official_reused) = scope.evaluate(store, approved, EvaluationScope::Official)?;
    let (impact, impact_reused) =
        scope.evaluate(store, Some(&context.proposed()), EvaluationScope::Impact)?;
    Ok(Evaluated {
        official,
        impact,
        reused: official_reused && impact_reused,
    })
}

/// What both scopes share: everything but the context version.
struct Scope<'a> {
    run: &'a Run,
    catalogue: &'a Catalogue,
    decisions: &'a appintel_pack::Decisions,
    basis: Basis,
    /// The run's extractor input set, whose structural index erasure reach
    /// reads.
    input_set: String,
    /// Whether the analysis inputs are not the run's own or its index is
    /// legacy data. Then erasure reach is not decided, and results are
    /// neither kept nor reused under the basis.
    legacy: bool,
}

impl Scope<'_> {
    /// Evaluate, or reuse, the results with `version`'s declarations. Only
    /// the official scope's declarations are confirmed.
    fn evaluate(
        &self,
        store: &mut SqliteStore,
        version: Option<&Version>,
        scope: EvaluationScope,
    ) -> io::Result<(Evaluation, bool)> {
        let mut basis = self.basis.clone();
        basis.approved_context_hash = version.map(|version| version.hash.clone());
        basis.scope = scope;
        let confirmed = scope == EvaluationScope::Official;
        if !self.legacy
            && let Some(kept) = store.evaluation(&basis).map_err(io::Error::other)?
        {
            return Ok((kept, true));
        }
        let declarations = version
            .map(|version| crate::context::claims(version, self.run, confirmed))
            .unwrap_or_default();
        let mut run = self.run.clone();
        run.claims.extend(declarations.iter().cloned());
        // The structural index of the run's own extraction, which holds its
        // analysis scope; every extractor shares the one input set.
        let mut derived = crate::erasure::reach_claims(store, &run, &self.input_set, self.legacy)?;
        run.claims.extend(derived.iter().cloned());
        let mut results = appintel_pack::evaluate(&Inputs {
            run: &run,
            catalogue: self.catalogue,
            stale_entries: &basis.stale_catalogue_entries,
            decisions: self.decisions,
        });
        if self.legacy {
            undecided(&mut results.requirements);
        }
        // Kept with the results, so an export cites the claims they rest on.
        derived.append(&mut results.signals);
        let evaluation = Evaluation {
            basis_id: basis.id(),
            basis,
            requirements: results.requirements,
            declarations,
            questions: results.questions,
            derived,
        };
        if !self.legacy {
            store
                .record_evaluation(&evaluation)
                .map_err(io::Error::other)?;
        }
        Ok((evaluation, false))
    }
}

/// What a result's coverage says when it rests on legacy data.
const LEGACY: &str = "legacy data; re-analyze";

/// Legacy data decides no result: every satisfied or violated facet value,
/// and the value of every child at any depth, needs review, with incomplete
/// coverage naming [`LEGACY`].
fn undecided(requirements: &mut [appintel_store::RequirementResult]) {
    fn cap(value: &mut String, coverage: &mut appintel_store::ResultCoverage) {
        if value == "satisfied" || value == "violated" {
            *value = "needs review".into();
            coverage.complete = false;
            if !coverage.statement.contains(LEGACY) {
                if !coverage.statement.is_empty() {
                    coverage.statement.push_str("; ");
                }
                coverage.statement.push_str(LEGACY);
            }
            let legacy = appintel_model::GapReason::LegacyIndex;
            if !coverage.gaps.iter().any(|gap| gap.reason == legacy) {
                coverage.gaps.push(legacy.into());
            }
        }
    }
    fn cap_all(children: &mut [appintel_store::ResultChild]) {
        for child in children {
            cap(&mut child.value, &mut child.coverage);
            cap_all(&mut child.children);
        }
    }
    for object in requirements.iter_mut().flat_map(|r| r.facets.values_mut()) {
        cap(&mut object.value, &mut object.coverage);
        cap_all(&mut object.children);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::evaluation_sources::{EVALUATION_EXTENSIONS, EVALUATION_SOURCES};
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
        let trusted = TrustedSettings::default();
        let context = Context::load(
            &analysed.folder,
            &trusted,
            &mut store,
            &analysed.run.snapshot.repository,
        )
        .unwrap();
        let mut on = |date: &str| {
            let evaluated = current(
                &trusted,
                &mut store,
                &analysed.run,
                &context,
                &catalogue,
                date.parse().unwrap(),
            )
            .unwrap();
            (evaluated.official, evaluated.reused)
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

    #[test]
    fn the_basis_names_the_code_that_derives_the_claims_it_evaluates() {
        // Declarations, erasure reach and the evaluation itself are this
        // crate's code: a change to it must re-evaluate an unchanged basis.
        for needed in ["src", "schema"] {
            assert!(EVALUATION_SOURCES.contains(&needed), "{needed}");
        }
        let analysed = crate::analysis::tests::analysed(|root| {
            crate::analysis::tests::source(root, "lib.ts", "export const x = 1;\n");
        });
        let mut store = SqliteStore::open(analysed.folder.path().unwrap()).unwrap();
        let trusted = TrustedSettings::default();
        let context = Context::load(
            &analysed.folder,
            &trusted,
            &mut store,
            &analysed.run.snapshot.repository,
        )
        .unwrap();
        let evaluated = current(
            &trusted,
            &mut store,
            &analysed.run,
            &context,
            Catalogue::embedded(),
            "2026-12-11".parse().unwrap(),
        )
        .unwrap();
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let hash = appintel_model::sources_sha256(root, EVALUATION_SOURCES, EVALUATION_EXTENSIONS)
            .unwrap();
        for evaluation in [&evaluated.official, &evaluated.impact] {
            assert_eq!(evaluation.basis.evaluation_code, hash[..12]);
        }
    }
}
