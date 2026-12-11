//! Trust-boundary tests for the Opengrep adapter. `opengrep-output.json` is
//! real Opengrep 2.1.0 output, captured under the sandbox on `fixtures/repo`
//! with `fixtures/rules.yml`; `@ROOT@` stands for the repository root.

use appintel_engine::opengrep::{
    Answer, EngineStatus, FlowCandidate, Request, StepKind, TraceDrop, Unknown, check, confirm,
};
use appintel_model::{DropReason, Locator, content_sha256};
use appintel_runtime::{DataFolder, EngineRun, Sandbox};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    os::unix::process::ExitStatusExt,
    path::{Path, PathBuf},
    process::ExitStatus,
};

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");
const UNITS: [&str; 6] = [
    "tsconfig.json",
    "src/route.ts",
    "src/store.ts",
    "src/broken.ts",
    "src/.env.ts",
    "lambdas/job.ts",
];

struct Repo {
    _dir: tempfile::TempDir,
    root: PathBuf,
    manifest: BTreeMap<String, String>,
    targets: BTreeSet<String>,
}

impl Repo {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let mut manifest = BTreeMap::new();
        for unit in UNITS {
            let bytes = fs::read(Path::new(FIXTURES).join("repo").join(unit)).unwrap();
            let to = root.join(unit);
            fs::create_dir_all(to.parent().unwrap()).unwrap();
            fs::write(&to, &bytes).unwrap();
            manifest.insert(unit.to_owned(), content_sha256(&bytes));
        }
        let targets = UNITS
            .iter()
            .filter(|unit| unit.ends_with(".ts"))
            .map(|unit| unit.to_string())
            .collect();
        Self {
            _dir: dir,
            root,
            manifest,
            targets,
        }
    }

    /// The locator of `text`, found right after `before` in `path`.
    fn span(&self, path: &str, before: &str, text: &str) -> Locator {
        let source = fs::read_to_string(self.root.join(path)).unwrap();
        let start = source.find(&format!("{before}{text}")).unwrap() + before.len();
        Locator::from_source(path, &source, start..start + text.len()).unwrap()
    }

    /// The candidate the real trace answers: request JSON in the route reaches
    /// the insert in the store.
    fn candidate(&self) -> FlowCandidate {
        FlowCandidate {
            source: self.span("src/route.ts", "body = ", "await req.json()"),
            sink: self.span("src/store.ts", "insert(", "address"),
            sink_excludes: Vec::new(),
        }
    }

    fn output(&self) -> Value {
        let text = fs::read_to_string(Path::new(FIXTURES).join("opengrep-output.json")).unwrap();
        serde_json::from_str(&text.replace("@ROOT@", self.root.to_str().unwrap())).unwrap()
    }

    fn check(
        &self,
        candidates: &[FlowCandidate],
        run: EngineRun,
    ) -> appintel_engine::opengrep::Outcome {
        let rules = Path::new(FIXTURES).join("rules.yml");
        let request = Request {
            manifest: &self.manifest,
            targets: &self.targets,
            excluded: &BTreeSet::new(),
            rules: &rules,
            rule_ids: &fixture_rule_ids(),
            candidates,
        };
        check(&self.root, &request, run)
    }
}

/// The ids of the rules in `fixtures/rules.yml`.
fn fixture_rule_ids() -> BTreeSet<String> {
    BTreeSet::from(["request-json-to-insert".to_owned()])
}

fn exited(stdout: impl Into<Vec<u8>>) -> EngineRun {
    EngineRun::Exited {
        status: ExitStatus::from_raw(0),
        stdout: stdout.into(),
        stderr: Vec::new(),
    }
}

fn json(value: &Value) -> Vec<u8> {
    serde_json::to_vec(value).unwrap()
}

/// A value inside the first finding's `dataflow_trace`.
fn node<'a>(output: &'a mut Value, pointer: &str) -> &'a mut Value {
    output
        .pointer_mut(&format!("/results/0/extra/dataflow_trace{pointer}"))
        .unwrap()
}

#[test]
fn an_anchored_interfile_trace_becomes_evidence_with_validated_locators() {
    let repo = Repo::new();
    let outcome = repo.check(&[repo.candidate()], exited(json(&repo.output())));

    assert_eq!(outcome.coverage.engine, EngineStatus::Completed);
    assert!(outcome.dropped.is_empty(), "{:?}", outcome.dropped);
    let [Answer::Observed(traces)] = &outcome.answers[..] else {
        panic!("{:?}", outcome.answers);
    };
    let [trace] = &traces[..] else {
        panic!("{traces:?}")
    };
    assert_eq!(trace.rule, "request-json-to-insert");
    // The call site comes before the callee's nested children.
    let steps: Vec<(StepKind, &str, usize)> = trace
        .steps
        .iter()
        .map(|step| {
            (
                step.kind,
                step.locator.path.as_str(),
                step.locator.start_byte,
            )
        })
        .collect();
    assert_eq!(
        steps,
        [
            (StepKind::Source, "src/route.ts", 91),
            (StepKind::Through, "src/route.ts", 84),
            (StepKind::Through, "src/route.ts", 129),
            (StepKind::SinkInCall, "src/route.ts", 157),
            (StepKind::Parameter, "src/store.ts", 89),
            (StepKind::Sink, "src/store.ts", 126),
        ]
    );
    // Opengrep counts columns in bytes; locators count Unicode scalars, so
    // `email` after `/* café */` starts at column 20, not 21.
    assert_eq!(
        trace.steps[2].locator,
        Locator {
            path: "src/route.ts".into(),
            start_byte: 129,
            end_byte: 134,
            sl: 5,
            sc: 20,
            el: 5,
            ec: 25,
            content_sha256: content_sha256(b"email"),
        }
    );
}

#[test]
fn a_trace_that_does_not_start_and_end_in_the_candidate_spans_leaves_it_unknown() {
    let repo = Repo::new();
    let anchored = repo.candidate();
    let candidates = [
        // Starts at an intermediate node, not at the source.
        FlowCandidate {
            source: repo.span("src/route.ts", "email = ", "body.email"),
            ..anchored.clone()
        },
        // Ends at the call site, not at the sink inside the callee.
        FlowCandidate {
            sink: repo.span("src/route.ts", "await ", "save"),
            ..anchored.clone()
        },
        // The same spans in the wrong file.
        FlowCandidate {
            sink: Locator {
                path: "src/route.ts".into(),
                ..anchored.sink.clone()
            },
            ..anchored.clone()
        },
        // Ends inside a span excluded from the sink, such as a callback.
        FlowCandidate {
            sink_excludes: vec![anchored.sink.clone()],
            ..anchored.clone()
        },
        anchored,
    ];
    let outcome = repo.check(&candidates, exited(json(&repo.output())));

    for answer in &outcome.answers[..4] {
        assert_eq!(answer, &Answer::Unknown(Unknown::NoAnchoredTrace));
    }
    assert!(matches!(outcome.answers[4], Answer::Observed(_)));
}

#[test]
fn an_anchored_trace_must_begin_at_a_source_and_end_at_a_sink() {
    let repo = Repo::new();
    for (pointer, kind) in [("/0/kind", "through"), ("/3/children/1/kind", "through")] {
        let mut output = repo.output();
        *node(&mut output, pointer) = kind.into();
        let outcome = repo.check(&[repo.candidate()], exited(json(&output)));
        assert!(outcome.dropped.is_empty(), "{pointer}");
        assert_eq!(
            outcome.answers,
            [Answer::Unknown(Unknown::NoAnchoredTrace)],
            "{pointer}"
        );
    }
}

#[test]
fn a_source_in_call_is_ordered_after_its_nested_source() {
    let repo = Repo::new();
    let mut output = repo.output();
    // Reshape the real trace: the source now executes inside the call `save`,
    // which is reported with the source as its child, then the sink.
    let nodes = node(&mut output, "").as_array().unwrap().clone();
    let source = nodes[0].clone();
    let mut call = nodes[3].clone();
    call["kind"] = "source_in_call".into();
    call["children"] = Value::Array(vec![source]);
    let sink = nodes[3]["children"][1].clone();
    *node(&mut output, "") = Value::Array(vec![call, sink]);

    let outcome = repo.check(&[repo.candidate()], exited(json(&output)));
    let [Answer::Observed(traces)] = &outcome.answers[..] else {
        panic!("{:?} {:?}", outcome.answers, outcome.dropped);
    };
    let kinds: Vec<StepKind> = traces[0].steps.iter().map(|step| step.kind).collect();
    assert_eq!(
        kinds,
        [StepKind::Source, StepKind::SourceInCall, StepKind::Sink]
    );
}

const CANARY: &str = "AKIA7CANARY4C0FFEE";

#[test]
fn security_test_13_an_identifier_absent_from_its_locator_is_dropped_recorded_and_never_returned() {
    let repo = Repo::new();
    let mut output = repo.output();
    // The fake engine returns the real trace with a canary as the identifier
    // of the `email` node, and the canary in its free text too.
    *node(&mut output, "/2/content") = CANARY.into();
    output["results"][0]["extra"]["message"] = CANARY.into();
    output["results"][0]["extra"]["lines"] = CANARY.into();
    output["results"][0]["extra"]["metavars"]["$X"]["abstract_content"] = CANARY.into();
    assert!(
        !fs::read_to_string(repo.root.join("src/route.ts"))
            .unwrap()
            .contains(CANARY)
    );

    let outcome = repo.check(&[repo.candidate()], exited(json(&output)));

    assert_eq!(outcome.answers, [Answer::Unknown(Unknown::NoAnchoredTrace)]);
    let [dropped] = &outcome.dropped[..] else {
        panic!("{:?}", outcome.dropped)
    };
    assert_eq!(dropped.reason, TraceDrop::IdentifierMismatch);
    assert_eq!(dropped.rule.as_deref(), Some("request-json-to-insert"));
    // The record points at what the source really holds there.
    assert_eq!(
        dropped.at,
        Some(repo.span("src/route.ts", "const ", "email"))
    );
    assert!(!format!("{outcome:?}").contains(CANARY));
}

#[test]
fn engine_names_outside_the_declared_grammar_drop_their_trace_without_being_kept() {
    let repo = Repo::new();
    for (pointer, value, reason) in [
        (
            "/results/0/check_id",
            CANARY.to_lowercase() + "=secret",
            TraceDrop::RuleName,
        ),
        (
            "/results/0/extra/dataflow_trace/1/kind",
            CANARY.into(),
            TraceDrop::Malformed,
        ),
    ] {
        let mut output = repo.output();
        *output.pointer_mut(pointer).unwrap() = value.into();
        let outcome = repo.check(&[repo.candidate()], exited(json(&output)));
        assert_eq!(outcome.answers, [Answer::Unknown(Unknown::NoAnchoredTrace)]);
        assert_eq!(outcome.dropped.len(), 1, "{:?}", outcome.dropped);
        assert_eq!(outcome.dropped[0].reason, reason);
        assert_eq!(outcome.dropped[0].rule, None);
        let debug = format!("{outcome:?}").to_lowercase();
        assert!(!debug.contains(&CANARY.to_lowercase()), "{debug}");
    }
}

/// A rule id in the declared grammar is still not one this request asked
/// for: only the rules AppIntel generated for the scan may name a trace.
#[test]
fn a_rule_id_the_request_did_not_generate_drops_its_trace() {
    let repo = Repo::new();
    let mut output = repo.output();
    *output.pointer_mut("/results/0/check_id").unwrap() = "o1-argument".into();
    let outcome = repo.check(&[repo.candidate()], exited(json(&output)));
    assert_eq!(outcome.answers, [Answer::Unknown(Unknown::NoAnchoredTrace)]);
    assert_eq!(outcome.dropped.len(), 1, "{:?}", outcome.dropped);
    assert_eq!(outcome.dropped[0].reason, TraceDrop::RuleName);
    assert_eq!(outcome.dropped[0].rule, None);
}

#[test]
fn a_trace_node_failing_a_locator_check_drops_its_trace() {
    let repo = Repo::new();
    let outside = repo.root.parent().unwrap().join("outside.ts");
    let cases: [(&str, Value, DropReason); 5] = [
        (
            "/3/children/0/location/path",
            outside.to_str().unwrap().into(),
            DropReason::UnsafePath,
        ),
        (
            "/3/children/0/location/path",
            "../outside.ts".into(),
            DropReason::UnsafePath,
        ),
        (
            "/0/location/path",
            repo.root.join("src/missing.ts").to_str().unwrap().into(),
            DropReason::NotInManifest,
        ),
        // Offsets past the end of the file.
        (
            "/3/children/1/location/end/offset",
            5000.into(),
            DropReason::InvalidRange,
        ),
        // The byte offsets are right, but the reported byte column is not:
        // 20 is the scalar column of `email`, its byte column is 21.
        ("/2/location/start/col", 20.into(), DropReason::InvalidRange),
    ];
    for (pointer, value, reason) in cases {
        let mut output = repo.output();
        *node(&mut output, pointer) = value;
        let outcome = repo.check(&[repo.candidate()], exited(json(&output)));
        assert_eq!(
            outcome.answers,
            [Answer::Unknown(Unknown::NoAnchoredTrace)],
            "{pointer}"
        );
        assert_eq!(outcome.dropped.len(), 1, "{pointer}");
        assert_eq!(
            outcome.dropped[0].reason,
            TraceDrop::Locator(reason),
            "{pointer}"
        );
    }
}

#[test]
fn a_changed_unit_drops_the_traces_that_cite_it() {
    let repo = Repo::new();
    fs::write(
        repo.root.join("src/store.ts"),
        fs::read_to_string(repo.root.join("src/store.ts")).unwrap() + "// edited\n",
    )
    .unwrap();
    let outcome = repo.check(&[repo.candidate()], exited(json(&repo.output())));
    assert_eq!(outcome.answers, [Answer::Unknown(Unknown::NoAnchoredTrace)]);
    assert_eq!(
        outcome.dropped[0].reason,
        TraceDrop::Locator(DropReason::HashMismatch)
    );
}

#[test]
fn omitted_masked_and_unparsed_files_appear_in_coverage() {
    let repo = Repo::new();
    let in_omitted_file = FlowCandidate {
        source: repo.span("lambdas/job.ts", "data = ", "await req.json()"),
        sink: repo.span("lambdas/job.ts", "insert(", "data"),
        sink_excludes: Vec::new(),
    };
    let outcome = repo.check(
        &[repo.candidate(), in_omitted_file],
        exited(json(&repo.output())),
    );

    let set = |paths: &[&str]| {
        paths
            .iter()
            .map(|path| path.to_string())
            .collect::<BTreeSet<_>>()
    };
    let coverage = &outcome.coverage;
    assert_eq!(
        coverage.scanned,
        set(&[
            "lambdas/job.ts",
            "src/broken.ts",
            "src/route.ts",
            "src/store.ts"
        ])
    );
    // Opengrep skips the masked file silently; the manifest still names it.
    assert_eq!(coverage.not_scanned, set(&["src/.env.ts"]));
    assert_eq!(coverage.interfile_omitted, set(&["lambdas/job.ts"]));
    assert_eq!(coverage.interfile_omitted_unnamed, 0);
    assert_eq!(coverage.failed, set(&["src/broken.ts"]));
    assert_eq!(coverage.other_errors, 0);
    assert!(matches!(outcome.answers[0], Answer::Observed(_)));
    assert_eq!(
        outcome.answers[1],
        Answer::Unknown(Unknown::EndpointNotAnalysed)
    );
}

#[test]
fn omitted_files_that_opengrep_counts_but_does_not_name_are_counted() {
    let repo = Repo::new();
    let mut output = repo.output();
    let message = output["errors"][0]["message"].as_str().unwrap().to_owned();
    let root = repo.root.to_str().unwrap();
    output["errors"][0]["message"] = message
        .replace("1 TypeScript target", "3 TypeScript targets")
        .replace(
            &format!("{root}/lambdas/job.ts"),
            &format!("{root}/lambdas/job.ts, /etc/{CANARY}.ts"),
        )
        .into();
    let outcome = repo.check(&[], exited(json(&output)));
    assert_eq!(outcome.coverage.interfile_omitted.len(), 1);
    assert_eq!(outcome.coverage.interfile_omitted_unnamed, 2);
    assert!(!format!("{outcome:?}").contains(CANARY));
}

#[test]
fn a_malformed_finding_is_dropped_and_the_others_are_kept() {
    let repo = Repo::new();
    let mut output = repo.output();
    let good = output["results"][0].clone();
    let mut bad = good.clone();
    bad["extra"]["dataflow_trace"][0]
        .as_object_mut()
        .unwrap()
        .remove("location");
    output["results"] = Value::Array(vec![bad, good]);
    let outcome = repo.check(&[repo.candidate()], exited(json(&output)));
    assert!(matches!(outcome.answers[0], Answer::Observed(_)));
    assert_eq!(outcome.dropped.len(), 1);
    assert_eq!(outcome.dropped[0].reason, TraceDrop::Malformed);
}

#[test]
fn malformed_output_yields_no_evidence_and_is_recorded_in_coverage() {
    let repo = Repo::new();
    let real = json(&repo.output());
    let deep = format!(
        "{{\"results\":[{{\"check_id\":\"r\",\"extra\":{{\"dataflow_trace\":{}{}}}}}]}}",
        "[{\"children\":".repeat(200),
        "[]}]".repeat(200)
    );
    for stdout in [
        real[..real.len() / 2].to_vec(),
        b"not json".to_vec(),
        b"[]".to_vec(),
        deep.into_bytes(),
    ] {
        let outcome = repo.check(&[repo.candidate()], exited(stdout));
        assert_eq!(outcome.coverage.engine, EngineStatus::MalformedOutput);
        assert_eq!(
            outcome.answers,
            [Answer::Unknown(Unknown::EngineIncomplete)]
        );
    }
}

#[test]
fn an_incomplete_engine_run_yields_no_evidence_and_records_why() {
    let repo = Repo::new();
    let real = json(&repo.output());
    let cases = [
        (
            EngineRun::OutputCapped {
                stdout: real.clone(),
                stderr: Vec::new(),
            },
            EngineStatus::OutputCapped,
        ),
        (
            EngineRun::TimedOut {
                stdout: real.clone(),
                stderr: Vec::new(),
            },
            EngineStatus::TimedOut,
        ),
        (
            EngineRun::Exited {
                status: ExitStatus::from_raw(2 << 8),
                stdout: real.clone(),
                stderr: Vec::new(),
            },
            EngineStatus::Failed { exit_code: Some(2) },
        ),
        (
            EngineRun::NotStarted {
                reason: "sandbox unavailable: probe".into(),
            },
            EngineStatus::NotStarted {
                reason: "sandbox unavailable: probe".into(),
            },
        ),
    ];
    for (run, status) in cases {
        let outcome = repo.check(&[repo.candidate()], run);
        assert_eq!(outcome.coverage.engine, status);
        assert_eq!(
            outcome.answers,
            [Answer::Unknown(Unknown::EngineIncomplete)]
        );
        assert!(outcome.coverage.scanned.is_empty());
    }
}

#[test]
fn without_a_verified_opengrep_nothing_starts_and_coverage_records_why() {
    let platform = tempfile::tempdir().unwrap();
    let repo = Repo::new();
    let folder = DataFolder::open_in(platform.path(), &repo.root).unwrap();
    let sandbox = Sandbox::new(&folder);
    let rules = Path::new(FIXTURES).join("rules.yml");
    let candidates = [repo.candidate()];
    let request = Request {
        manifest: &repo.manifest,
        targets: &repo.targets,
        excluded: &BTreeSet::new(),
        rules: &rules,
        rule_ids: &fixture_rule_ids(),
        candidates: &candidates,
    };
    let outcome = confirm(&sandbox, &folder, &request);
    let EngineStatus::NotStarted { reason } = &outcome.coverage.engine else {
        panic!("{:?}", outcome.coverage.engine)
    };
    assert!(reason.contains("opengrep 2.1.0 not verified"), "{reason}");
    assert_eq!(
        outcome.answers,
        [Answer::Unknown(Unknown::EngineIncomplete)]
    );
}

/// Needs the real Opengrep v2.1.0 binary; run with
/// `OPENGREP_BINARY=/path/to/opengrep cargo test -- --ignored`.
#[test]
#[ignore = "needs the real Opengrep binary in OPENGREP_BINARY"]
fn the_real_opengrep_under_the_sandbox_confirms_the_fixture_flow() {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    let binary = std::env::var_os("OPENGREP_BINARY").expect("OPENGREP_BINARY is set");
    let platform = tempfile::tempdir().unwrap();
    let repo = Repo::new();
    let folder = DataFolder::open_in(platform.path(), &repo.root).unwrap();
    // Install the binary as `ensure_tool` would leave it, without the network.
    let tools = folder.path().unwrap().join("tools");
    fs::DirBuilder::new().mode(0o700).create(&tools).unwrap();
    let tool = tools.join("opengrep-2.1.0");
    fs::write(&tool, fs::read(binary).unwrap()).unwrap();
    fs::set_permissions(&tool, fs::Permissions::from_mode(0o500)).unwrap();

    let sandbox = Sandbox::new(&folder);
    let rules = Path::new(FIXTURES).join("rules.yml");
    let candidates = [repo.candidate()];
    let request = Request {
        manifest: &repo.manifest,
        targets: &repo.targets,
        excluded: &BTreeSet::new(),
        rules: &rules,
        rule_ids: &fixture_rule_ids(),
        candidates: &candidates,
    };
    let outcome = confirm(&sandbox, &folder, &request);
    assert_eq!(outcome.coverage.engine, EngineStatus::Completed);
    assert!(outcome.dropped.is_empty(), "{:?}", outcome.dropped);
    assert!(
        matches!(&outcome.answers[..], [Answer::Observed(traces)] if traces.len() == 1),
        "{:?}",
        outcome.answers
    );
    assert!(outcome.coverage.not_scanned.contains("src/.env.ts"));
    assert!(
        outcome
            .coverage
            .interfile_omitted
            .contains("lambdas/job.ts")
    );
    assert!(outcome.coverage.failed.contains("src/broken.ts"));
}

/// Needs the real Opengrep v2.1.0 binary, as above. A path outside the
/// trusted scope is not scanned at all, so it neither feeds a trace nor uses
/// the engine's output budget: the store the flow ends in is left unscanned
/// and the flow unknown.
#[test]
#[ignore = "needs the real Opengrep binary in OPENGREP_BINARY"]
fn the_real_opengrep_does_not_scan_an_excluded_path() {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    let binary = std::env::var_os("OPENGREP_BINARY").expect("OPENGREP_BINARY is set");
    let platform = tempfile::tempdir().unwrap();
    let repo = Repo::new();
    let folder = DataFolder::open_in(platform.path(), &repo.root).unwrap();
    let tools = folder.path().unwrap().join("tools");
    fs::DirBuilder::new().mode(0o700).create(&tools).unwrap();
    let tool = tools.join("opengrep-2.1.0");
    fs::write(&tool, fs::read(binary).unwrap()).unwrap();
    fs::set_permissions(&tool, fs::Permissions::from_mode(0o500)).unwrap();

    let sandbox = Sandbox::new(&folder);
    let rules = Path::new(FIXTURES).join("rules.yml");
    let candidates = [repo.candidate()];
    let excluded = BTreeSet::from(["src/store.ts".to_owned()]);
    let request = Request {
        manifest: &repo.manifest,
        targets: &repo.targets,
        excluded: &excluded,
        rules: &rules,
        rule_ids: &fixture_rule_ids(),
        candidates: &candidates,
    };
    let outcome = confirm(&sandbox, &folder, &request);
    assert_eq!(outcome.coverage.engine, EngineStatus::Completed);
    assert!(outcome.coverage.not_scanned.contains("src/store.ts"));
    assert!(outcome.coverage.scanned.contains("src/route.ts"));
    assert_eq!(
        outcome.answers,
        [Answer::Unknown(Unknown::EndpointNotAnalysed)]
    );
}

/// Needs the real Opengrep v2.1.0 binary, as above. An excluded directory
/// (a hidden one, such as `.next`, is excluded at its top) keeps every file
/// under it out of the scan.
#[test]
#[ignore = "needs the real Opengrep binary in OPENGREP_BINARY"]
fn the_real_opengrep_does_not_scan_under_an_excluded_directory() {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    let binary = std::env::var_os("OPENGREP_BINARY").expect("OPENGREP_BINARY is set");
    let platform = tempfile::tempdir().unwrap();
    let repo = Repo::new();
    let folder = DataFolder::open_in(platform.path(), &repo.root).unwrap();
    let tools = folder.path().unwrap().join("tools");
    fs::DirBuilder::new().mode(0o700).create(&tools).unwrap();
    let tool = tools.join("opengrep-2.1.0");
    fs::write(&tool, fs::read(binary).unwrap()).unwrap();
    fs::set_permissions(&tool, fs::Permissions::from_mode(0o500)).unwrap();

    let sandbox = Sandbox::new(&folder);
    let rules = Path::new(FIXTURES).join("rules.yml");
    let candidates = [repo.candidate()];
    let excluded = BTreeSet::from(["src".to_owned()]);
    let request = Request {
        manifest: &repo.manifest,
        targets: &repo.targets,
        excluded: &excluded,
        rules: &rules,
        rule_ids: &fixture_rule_ids(),
        candidates: &candidates,
    };
    let outcome = confirm(&sandbox, &folder, &request);
    assert_eq!(outcome.coverage.engine, EngineStatus::Completed);
    for path in ["src/route.ts", "src/store.ts", "src/broken.ts"] {
        assert!(outcome.coverage.not_scanned.contains(path), "{path}");
    }
    assert_eq!(
        outcome.answers,
        [Answer::Unknown(Unknown::EndpointNotAnalysed)]
    );
}
