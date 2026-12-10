use super::*;
use appintel_engine::opengrep::{Coverage, EngineStatus, StepKind, TraceEvidence, TraceStep};
use appintel_store::KnowledgeStore;
use std::{fs, path::Path, time::Duration};

pub(crate) fn source(root: &Path, path: &str, text: &str) {
    let target = root.join(path);
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::write(target, text).unwrap();
}

/// A Next.js application: a route module that reaches a Prisma write through
/// a helper, a server action that posts to an external API, and a Prisma read
/// that no trigger reaches.
pub(crate) fn application(root: &Path) {
    source(
        root,
        "package.json",
        r#"{"dependencies":{"@prisma/client":"*","next":"*"}}"#,
    );
    source(
        root,
        "prisma/schema.prisma",
        "model User {\n  id Int @id\n  email String\n}\nmodel Post {\n  id Int @id\n}\n",
    );
    source(
        root,
        "lib/db.ts",
        "import { PrismaClient } from \"@prisma/client\";\nexport const prisma = new PrismaClient();\n",
    );
    source(
        root,
        "lib/users.ts",
        "import { prisma } from \"./db\";\nexport async function saveUser(email: string) {\n  return prisma.user.create({ data: { email } });\n}\n",
    );
    source(
        root,
        "lib/posts.ts",
        "import { prisma } from \"./db\";\nexport async function countPosts() {\n  return prisma.post.count();\n}\n",
    );
    source(
        root,
        "app/api/users/route.ts",
        "import { saveUser } from \"../../../lib/users\";\nimport { prisma } from \"../../../lib/db\";\n\
export async function POST(req: Request) {\n  const body = await req.json();\n  await saveUser(body.email);\n  return Response.json({});\n}\n\
export async function GET() {\n  const users = await prisma.user.findMany();\n  return Response.json(users);\n}\n",
    );
    source(
        root,
        "app/actions/subscribe.ts",
        "\"use server\";\nexport async function subscribe(email: string) {\n  const key = process.env.NEWSLETTER_KEY;\n  await fetch(\"https://api.example.test/subscribe\", { method: \"POST\", body: JSON.stringify({ email, key }) });\n}\n",
    );
}

pub(crate) struct Analysed {
    pub _platform: tempfile::TempDir,
    pub _repository: tempfile::TempDir,
    pub folder: DataFolder,
    pub run: Run,
}

pub(crate) fn analysed(build: impl FnOnce(&Path)) -> Analysed {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    build(repository.path());
    let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
    let mut store = SqliteStore::open(folder.path().unwrap()).unwrap();
    let run = analyze(
        &folder,
        &mut store,
        UNIX_EPOCH + Duration::from_secs(1765366200),
    )
    .unwrap();
    Analysed {
        _platform: platform,
        _repository: repository,
        folder,
        run,
    }
}

#[test]
fn every_stored_claim_has_evidence_whose_locator_reads_back_from_its_snapshot() {
    let analysed = analysed(application);
    let store = SqliteStore::open(analysed.folder.path().unwrap()).unwrap();
    let repository = analysed.folder.repository().to_str().unwrap();
    let run = store.latest_run(repository).unwrap().unwrap();
    assert_eq!(run, analysed.run);
    let predicates: BTreeSet<&str> = run.claims.iter().map(|c| c.predicate.as_str()).collect();
    for class in [
        "route_handler",
        "server_action",
        "orm_site",
        "env_key",
        "outbound_call",
        "call_edge",
        "import_resolution",
    ] {
        assert!(predicates.contains(class), "{class}: {predicates:?}");
    }
    let manifest = store.manifest(&run.snapshot).unwrap().unwrap();
    let mut validator = LocatorValidator::new(analysed.folder.repository(), &manifest).unwrap();
    for claim in &run.claims {
        assert!(!claim.evidence.is_empty(), "{claim:?}");
        for evidence in &claim.evidence {
            assert_eq!(evidence.source, run.snapshot);
            assert!(validator.read(&evidence.locator).is_some(), "{evidence:?}");
            assert!(claim.units.iter().any(|u| u.path == evidence.locator.path
                && Some(&u.content_hash) == manifest.get(&u.path)));
        }
    }
}

#[test]
fn extractor_facts_enter_supported_with_their_check_recorded_and_never_verified() {
    let run = analysed(application).run;
    let route = run
        .claims
        .iter()
        .find(|c| {
            c.predicate == "route_handler"
                && c.target
                    == ClaimTarget::Value(
                        r#"{"framework":"next_app","method":"POST","path":"/api/users"}"#.into(),
                    )
        })
        .unwrap();
    assert_eq!(route.subject, "file:app/api/users/route.ts");
    assert_eq!(
        route.verification[0].established,
        "appintel-extractor-ts found route_handler {\"framework\":\"next_app\",\"method\":\"POST\",\"path\":\"/api/users\"} at app/api/users/route.ts:3:23"
    );
    let edge = run
        .claims
        .iter()
        .find(|c| {
            c.predicate == "call_edge"
                && c.subject == "file:app/api/users/route.ts"
                && c.target == ClaimTarget::Entity("symbol:lib/users.ts#saveUser".into())
        })
        .unwrap();
    assert_eq!(run.entities["symbol:lib/users.ts#saveUser"], "symbol");
    assert_eq!(edge.evidence[0].origin, "static_observation");
    for claim in &run.claims {
        assert_eq!(
            (claim.standing.as_str(), claim.confidence.as_str()),
            ("supported", "high"),
            "{claim:?}"
        );
        assert_eq!(claim.verification.len(), 1);
        assert_eq!(claim.verification[0].result, "supported");
    }
}

#[test]
fn candidates_pair_each_trigger_module_with_the_sinks_its_call_edges_reach() {
    let run = analysed(application).run;
    let route = "module:app/api/users/route.ts";
    let action = "module:app/actions/subscribe.ts";
    let expected: BTreeSet<String> = [
        format!("flow:{route}|{route}/input$|sink:module:app/api/users/route.ts/orm_site(prisma,User,read)#0"),
        format!("flow:{route}|{route}/input$|sink:module:lib/users.ts/orm_site(prisma,User,create)#0"),
        format!("flow:{action}|{action}/input$|sink:module:app/actions/subscribe.ts/outbound_call(fetch,,)#0"),
    ]
    .into();
    let asked: BTreeSet<String> = run.questions.iter().map(|q| q.subject.clone()).collect();
    assert_eq!(asked, expected);
    for question in &run.questions {
        // No verified Opengrep is installed: the engine never started.
        assert_eq!(
            (question.claim_type.as_str(), question.reason.as_str()),
            ("data_reaches", "engine_incomplete")
        );
        assert_eq!(run.entities[&question.subject], "flow");
    }
    assert!(!run.claims.iter().any(|c| c.predicate == "data_reaches"));
    let engine = &run.coverage["opengrep"];
    assert_eq!(engine.status, "not_started");
    assert!(engine.detail.contains("not verified"), "{}", engine.detail);
    assert_eq!(run.coverage["candidates"].counts["candidates"], 3);
}

#[test]
fn a_repository_without_candidates_does_not_start_the_engine() {
    let run = analysed(|root| source(root, "lib/a.ts", "export const a = 1;\n")).run;
    assert!(run.questions.is_empty());
    assert_eq!(run.coverage["opengrep"].status, "not_run");
    assert_eq!(run.coverage["opengrep"].detail, "no candidate flows");
}

fn step(kind: StepKind, path: &str, source: &str, at: &str) -> TraceStep {
    let start = source.find(at).unwrap();
    TraceStep {
        kind,
        locator: Locator::from_source(path, source, start..start + at.len()).unwrap(),
    }
}

#[test]
fn engine_answers_become_supported_flows_or_open_questions_never_verified() {
    let route = "export async function POST(req) { const b = await req.json(); await db.user.create({ data: b }); }";
    let path = "app/r/route.ts";
    let whole = Locator::from_source(path, route, 0..route.len()).unwrap();
    let candidate = |n: usize| Candidate {
        flow: format!("flow:{n}"),
        destination: format!("sink:{n}"),
        request: FlowCandidate {
            source: whole.clone(),
            sink: whole.clone(),
        },
    };
    let candidates: Vec<Candidate> = (0..4).map(candidate).collect();
    let trace = TraceEvidence {
        rule: "o1-property".into(),
        steps: vec![
            step(StepKind::Source, path, route, "await req.json()"),
            step(StepKind::Sink, path, route, "{ data: b }"),
        ],
    };
    let outcome = Outcome {
        answers: vec![
            Answer::Observed(vec![trace.clone()]),
            Answer::Unknown(Unknown::EngineIncomplete),
            Answer::Unknown(Unknown::EndpointNotAnalysed),
            Answer::Unknown(Unknown::NoAnchoredTrace),
        ],
        coverage: Coverage {
            engine: EngineStatus::Completed,
            scanned: BTreeSet::from([path.to_owned()]),
            not_scanned: BTreeSet::new(),
            interfile_omitted: BTreeSet::new(),
            interfile_omitted_unnamed: 0,
            failed: BTreeSet::new(),
            other_errors: 0,
            skipped_rules: 0,
        },
        dropped: Vec::new(),
    };
    let snapshot = Snapshot {
        repository: "/r".into(),
        revision: "working:x".into(),
    };
    let manifest = Manifest::from([(path.to_owned(), "file-hash".to_owned())]);
    let mut run = Run {
        id: "r".into(),
        snapshot,
        started_at: String::new(),
        analyser_fingerprint: String::new(),
        entities: BTreeMap::new(),
        claims: Vec::new(),
        coverage: BTreeMap::new(),
        questions: BTreeSet::new(),
    };
    add_flows(&mut run, &manifest, &candidates, &outcome, "rules-hash");

    let [claim] = &run.claims[..] else {
        panic!("{:?}", run.claims)
    };
    assert_eq!(
        (claim.subject.as_str(), claim.predicate.as_str()),
        ("flow:0", "data_reaches")
    );
    assert_eq!(claim.target, ClaimTarget::Entity("sink:0".into()));
    assert_eq!(
        (claim.standing.as_str(), claim.confidence.as_str()),
        ("supported", "medium")
    );
    let located: Vec<&Locator> = claim.evidence.iter().map(|e| &e.locator).collect();
    assert_eq!(located, [&trace.steps[0].locator, &trace.steps[1].locator]);
    assert!(
        claim
            .evidence
            .iter()
            .all(|e| e.origin == "static_observation")
    );
    assert_eq!(
        claim.verification[0].established,
        "opengrep 2.1.0 rule o1-property traced app/r/route.ts:1:45 to app/r/route.ts:1:84 in 2 steps"
    );
    assert!(claim.inputs.contains(&InputVersion {
        kind: "rules".into(),
        key: "o1".into(),
        version: "rules-hash".into(),
    }));
    let reasons: Vec<(&str, &str)> = run
        .questions
        .iter()
        .map(|q| (q.subject.as_str(), q.reason.as_str()))
        .collect();
    assert_eq!(
        reasons,
        [
            ("flow:1", "engine_incomplete"),
            ("flow:2", "endpoint_not_analysed"),
            ("flow:3", "no_anchored_trace"),
        ]
    );
    for n in 0..4 {
        assert_eq!(run.entities[&format!("flow:{n}")], "flow");
        assert_eq!(run.entities[&format!("sink:{n}")], "sink_site");
    }
}

#[test]
fn start_times_are_utc_rfc3339_with_milliseconds() {
    assert_eq!(rfc3339(UNIX_EPOCH), "1970-01-01T00:00:00.000Z");
    assert_eq!(
        rfc3339(UNIX_EPOCH + Duration::from_millis(951_782_400_250)),
        "2000-02-29T00:00:00.250Z"
    );
    assert_eq!(
        rfc3339(UNIX_EPOCH + Duration::from_secs(1765366200)),
        "2025-12-10T11:30:00.000Z"
    );
}

/// Analyse `root` with the real pinned Opengrep from `OPENGREP_BINARY`,
/// installed as `ensure_tool` would leave it, in a temporary data folder.
fn analysed_with_opengrep(root: &Path) -> (tempfile::TempDir, DataFolder, Run) {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    let binary = std::env::var_os("OPENGREP_BINARY").expect("OPENGREP_BINARY is set");
    let platform = tempfile::tempdir().unwrap();
    let folder = DataFolder::open_in(platform.path(), root).unwrap();
    let tools = folder.path().unwrap().join("tools");
    fs::DirBuilder::new().mode(0o700).create(&tools).unwrap();
    let tool = tools.join("opengrep-2.1.0");
    fs::write(&tool, fs::read(binary).unwrap()).unwrap();
    fs::set_permissions(&tool, fs::Permissions::from_mode(0o500)).unwrap();
    let mut store = SqliteStore::open(folder.path().unwrap()).unwrap();
    let run = analyze(&folder, &mut store, SystemTime::now()).unwrap();
    (platform, folder, run)
}

/// Needs the real Opengrep v2.1.0 binary; run with
/// `OPENGREP_BINARY=/path/to/opengrep cargo test -p appintel -- --ignored`.
#[test]
#[ignore = "needs the real Opengrep binary in OPENGREP_BINARY"]
fn the_real_opengrep_observes_request_json_reaching_a_prisma_write() {
    let repository = tempfile::tempdir().unwrap();
    let root = repository.path();
    application(root);
    source(
        root,
        "app/api/notes/route.ts",
        "import { prisma } from \"../../../lib/db\";\nexport async function POST(req: Request) {\n  const body = await req.json();\n  await prisma.user.create({ data: { email: body.email } });\n  return Response.json({});\n}\n",
    );
    let (_platform, folder, run) = analysed_with_opengrep(root);
    assert_eq!(run.coverage["opengrep"].status, "completed");
    let flow = run
        .claims
        .iter()
        .find(|c| {
            c.predicate == FLOW_CLAIM
                && c.subject.starts_with("flow:module:app/api/notes/route.ts|")
        })
        .unwrap_or_else(|| panic!("{:#?}", run.questions));
    assert_eq!(flow.standing, "supported");
    let manifest = SqliteStore::open(folder.path().unwrap())
        .unwrap()
        .manifest(&run.snapshot)
        .unwrap()
        .unwrap();
    let mut validator = LocatorValidator::new(folder.repository(), &manifest).unwrap();
    for evidence in &flow.evidence {
        assert!(validator.read(&evidence.locator).is_some());
    }
}

/// Development-corpus run; reports counts only. Run with
/// `OPENGREP_BINARY=… CODU_ROOT=… cargo test -p appintel codu -- --ignored --nocapture`.
#[test]
#[ignore = "needs OPENGREP_BINARY and a codu checkout in CODU_ROOT"]
fn codu_counts() {
    let root = std::env::var_os("CODU_ROOT").expect("CODU_ROOT is set");
    let started = std::time::Instant::now();
    let (_platform, _folder, run) = analysed_with_opengrep(Path::new(&root));
    let mut claims = BTreeMap::<(String, String, String), usize>::new();
    for claim in &run.claims {
        for origin in claim
            .evidence
            .iter()
            .map(|e| &e.origin)
            .collect::<BTreeSet<_>>()
        {
            *claims
                .entry((
                    claim.predicate.clone(),
                    origin.clone(),
                    claim.standing.clone(),
                ))
                .or_default() += 1;
        }
    }
    let mut questions = BTreeMap::<&str, usize>::new();
    for question in &run.questions {
        *questions.entry(&question.reason).or_default() += 1;
    }
    println!("elapsed: {:?}", started.elapsed());
    println!("claims by (predicate, origin, standing): {claims:#?}");
    println!("open questions by reason: {questions:#?}");
    for (component, coverage) in &run.coverage {
        let units: BTreeMap<&String, usize> = coverage
            .units
            .iter()
            .map(|(status, paths)| (status, paths.len()))
            .collect();
        println!(
            "coverage {component}: {} {:?} units {units:?} counts {:?}",
            coverage.status, coverage.detail, coverage.counts
        );
    }
}
