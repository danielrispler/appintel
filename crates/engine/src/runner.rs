//! The O1 runner: generate the rules, run Opengrep through the sandbox and
//! apply E1's stricter rule for endpoints that failed to parse.

use crate::opengrep::{Answer, FlowCandidate, Outcome, Request, Unknown, confirm};
use crate::rules;
use appintel_runtime::{DataFolder, Sandbox};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
};

/// Confirm candidate flows with the generated O1 ruleset. The rules file is
/// written under the data folder. Hand the result to the evidence checks.
pub fn confirm_flows(
    sandbox: &Sandbox,
    folder: &DataFolder,
    manifest: &BTreeMap<String, String>,
    targets: &BTreeSet<String>,
    excluded: &BTreeSet<String>,
    candidates: &[FlowCandidate],
) -> io::Result<Outcome> {
    let directory = folder.path()?.join("rules");
    fs::create_dir_all(&directory)?;
    // The id-grammar and shape of the rules are fixed by `rules::generate`.
    let rules_file = directory.join("o1.json");
    let ruleset = rules::generate().map_err(io::Error::other)?;
    fs::write(&rules_file, ruleset.to_string())?;
    // Only these rules may name a trace.
    let rule_ids: BTreeSet<String> = ruleset["rules"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|rule| rule["id"].as_str().map(str::to_owned))
        .collect();
    let request = Request {
        manifest,
        targets,
        excluded,
        rules: &rules_file,
        rule_ids: &rule_ids,
        candidates,
    };
    Ok(require_parsed_endpoints(
        confirm(sandbox, folder, &request),
        candidates,
    ))
}

/// E1 measured O1 with this rule: a candidate whose source or sink file failed
/// to parse is unknown, even if a trace appears to anchor there.
pub fn require_parsed_endpoints(mut outcome: Outcome, candidates: &[FlowCandidate]) -> Outcome {
    let failed = &outcome.coverage.failed;
    for (answer, candidate) in outcome.answers.iter_mut().zip(candidates) {
        if failed.contains(&candidate.source.path) || failed.contains(&candidate.sink.path) {
            *answer = Answer::Unknown(Unknown::EndpointNotAnalysed);
        }
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::opengrep::{Coverage, EngineStatus, StepKind, TraceEvidence, TraceStep};
    use appintel_model::Locator;

    fn locator(path: &str) -> Locator {
        Locator::from_source(path, "x = 1\n", 0..1).unwrap()
    }

    fn outcome(failed: &[&str]) -> Outcome {
        let step = |kind, path| TraceStep {
            kind,
            locator: locator(path),
        };
        let trace = TraceEvidence {
            rule: "o1-argument".into(),
            steps: vec![step(StepKind::Source, "a.ts"), step(StepKind::Sink, "b.ts")],
        };
        Outcome {
            answers: vec![Answer::Observed(vec![trace])],
            coverage: Coverage {
                engine: EngineStatus::Completed,
                scanned: BTreeSet::new(),
                not_scanned: BTreeSet::new(),
                interfile_omitted: BTreeSet::new(),
                interfile_omitted_unnamed: 0,
                failed: failed.iter().map(|p| p.to_string()).collect(),
                other_errors: 0,
                skipped_rules: 0,
            },
            dropped: Vec::new(),
        }
    }

    fn candidate() -> Vec<FlowCandidate> {
        vec![FlowCandidate {
            source: locator("a.ts"),
            sink: locator("b.ts"),
            sink_excludes: Vec::new(),
        }]
    }

    #[test]
    fn an_anchored_trace_stands_when_both_endpoints_parsed() {
        let kept = require_parsed_endpoints(outcome(&["c.ts"]), &candidate());
        assert!(matches!(kept.answers[0], Answer::Observed(_)));
    }

    #[test]
    fn a_failed_source_or_sink_file_makes_the_candidate_unknown() {
        for failed in ["a.ts", "b.ts"] {
            let demoted = require_parsed_endpoints(outcome(&[failed]), &candidate());
            assert_eq!(
                demoted.answers,
                [Answer::Unknown(Unknown::EndpointNotAnalysed)],
                "{failed}"
            );
        }
    }
}
