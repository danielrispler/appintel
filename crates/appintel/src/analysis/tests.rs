use super::*;
use appintel_engine::opengrep::{Coverage, EngineStatus, StepKind, TraceEvidence, TraceStep};
use appintel_model::{Framework, FunctionKey, LogLibrary, Orm, OrmOperation, Scheduler};
use appintel_store::{ClaimRef, KnowledgeStore, Projection};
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
        &[],
        Catalogue::embedded(),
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
    let repository = crate::repository::key(analysed.folder.repository()).unwrap();
    let run = store.latest_run(&repository).unwrap().unwrap();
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
            assert!(
                validator
                    .read(evidence.locator.as_code().unwrap())
                    .is_some(),
                "{evidence:?}"
            );
            assert!(
                claim
                    .units
                    .iter()
                    .any(|u| u.path == evidence.locator.as_code().unwrap().path
                        && Some(&u.content_hash) == manifest.get(&u.path))
            );
        }
    }
}

/// #152: erasure facts reach the store as claims, their evidence reading back
/// from the snapshot.
#[test]
fn erasure_facts_are_claims_whose_evidence_reads_back() {
    let analysed = analysed(|root| {
        source(
            root,
            "package.json",
            r#"{"dependencies":{"@prisma/client":"*","drizzle-orm":"*"}}"#,
        );
        source(
            root,
            "schema.prisma",
            "model Post {\n  id Int @id\n  author User @relation(fields: [id], references: [id], onDelete: Cascade)\n}\nmodel User {\n  id Int @id\n}\n",
        );
        source(
            root,
            "db.ts",
            "import { pgTable, integer } from \"drizzle-orm/pg-core\";\nconst users = pgTable(\"users\", {});\nexport const comments = pgTable(\"comments\", {\n  userId: integer(\"user_id\").references(() => users.id, { onDelete: \"cascade\" }),\n});\n",
        );
        source(
            root,
            "erase.ts",
            "import { PrismaClient } from \"@prisma/client\";\nconst prisma = new PrismaClient();\nexport async function erase(id: number) {\n  await prisma.user.delete({ where: { id } });\n}\n",
        );
    });
    let store = SqliteStore::open(analysed.folder.path().unwrap()).unwrap();
    let manifest = store.manifest(&analysed.run.snapshot).unwrap().unwrap();
    let mut validator = LocatorValidator::new(analysed.folder.repository(), &manifest).unwrap();
    let mut seen = BTreeSet::new();
    for claim in &analysed.run.claims {
        let ClaimTarget::Value(value) = &claim.target else {
            continue;
        };
        let [evidence] = claim.evidence.as_slice() else {
            continue;
        };
        let read = validator.read(evidence.locator.as_code().unwrap());
        match claim.predicate.as_str() {
            "cascade_relation" => {
                seen.insert((value.clone(), read.unwrap()));
            }
            "orm_site" if value.contains("where_fields") => {
                seen.insert((value.clone(), read.unwrap()));
            }
            _ => {}
        }
    }
    let seen: Vec<_> = seen.into_iter().collect();
    let [comments, post, erase] = seen.as_slice() else {
        panic!("{seen:?}");
    };
    assert_eq!(
        comments,
        &(
            r#"{"orm":"drizzle","container":"comments","field":"$.userId","references":"users"}"#
                .to_owned(),
            r#"onDelete: "cascade""#.to_owned()
        )
    );
    assert_eq!(
        post,
        &(
            r#"{"orm":"prisma","container":"Post","field":"$.author","references":"User"}"#
                .to_owned(),
            "onDelete: Cascade".to_owned()
        )
    );
    assert!(erase.0.contains(r#""where_fields":["$.id"]"#), "{erase:?}");
}

/// Supply test facts at the extraction boundary until the artifact parsers land.
struct FixtureFacts(Vec<Fact>);

impl Tools for FixtureFacts {
    fn extract(
        &mut self,
        _extractor: &dyn Extractor,
        _root: &Path,
        _repository: &str,
    ) -> io::Result<Extraction> {
        Ok(Extraction {
            facts: std::mem::take(&mut self.0),
            manifest: Vec::new(),
        })
    }

    fn confirm(
        &mut self,
        _manifest: &Manifest,
        _targets: &BTreeSet<String>,
        _excluded: &BTreeSet<String>,
        _candidates: &[FlowCandidate],
    ) -> io::Result<Outcome> {
        unreachable!("the fixture has no flow candidates")
    }
}

#[test]
fn artifact_locators_read_back_from_the_snapshot_and_masked_files_stay_out() {
    let compose = "services:\n  web:\n    image: nginx\n";
    let artifacts = [
        ("deploy/docker-compose.yml", compose),
        ("deploy/docker-compose.yaml", "services: {}\n"),
        ("deploy/compose.yml", "services: {}\n"),
        ("deploy/compose.yaml", "services: {}\n"),
        ("packages/web/package.json", "{}\n"),
        ("prisma/schema.prisma", "datasource db {}\n"),
        ("drizzle.config.ts", "export default {};\n"),
    ];
    let masked = ["deploy/.env.example", "deploy/private.key"];
    let (_platform, _repository, folder) = repository(|root| {
        for (path, contents) in artifacts {
            source(root, path, contents);
        }
        for path in masked {
            source(root, path, "masked fixture");
        }
    });
    let repository = crate::repository::key(folder.repository()).unwrap();
    let locator = Locator::from_source("deploy/docker-compose.yml", compose, 12..15).unwrap();
    let mut tools = FixtureFacts(vec![Fact {
        repo: repository.clone(),
        unit: locator,
        function: None,
        key: FactKey::ComposeService {
            name: "web".into(),
            image: "nginx".into(),
        },
        attrs: Default::default(),
    }]);
    let mut store = SqliteStore::open(folder.path().unwrap()).unwrap();
    analyze_with(
        &folder,
        &mut store,
        UNIX_EPOCH,
        &[],
        Catalogue::embedded(),
        &mut tools,
    )
    .unwrap();

    let run = store.latest_run(&repository).unwrap().unwrap();
    let manifest = store.manifest(&run.snapshot).unwrap().unwrap();
    for (path, contents) in artifacts {
        assert_eq!(
            manifest.get(path),
            Some(&content_sha256(contents.as_bytes())),
            "{path}"
        );
    }
    for path in masked {
        assert!(!manifest.contains_key(path), "{path}");
        assert!(run.coverage["snapshot"].units["masked"].contains(path));
    }
    let claim = run
        .claims
        .iter()
        .find(|claim| claim.predicate == "compose_service")
        .unwrap();
    let mut validator = LocatorValidator::new(folder.repository(), &manifest).unwrap();
    assert_eq!(
        validator
            .read(claim.evidence[0].locator.as_code().unwrap())
            .as_deref(),
        Some("web")
    );
    assert_eq!(claim.subject, format!("service:{repository}/web"));
    assert_eq!(run.entities[&claim.subject], "service");
    let ClaimTarget::Value(value) = &claim.target else {
        panic!(
            "expected the Compose service definition, got {:?}",
            claim.target
        );
    };
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(value).unwrap(),
        serde_json::json!({"name": "web", "image": "nginx"})
    );
}

#[test]
fn a_manifest_dependency_claim_targets_the_package_by_purl() {
    let contents = r#"{"dependencies":{"example":"1.0.0"}}"#;
    let path = "package.json";
    let (_platform, _repository, folder) = repository(|root| source(root, path, contents));
    let repository = crate::repository::key(folder.repository()).unwrap();
    let purl = "pkg:npm/example@1.0.0";
    let mut tools = FixtureFacts(vec![Fact {
        repo: repository.clone(),
        unit: Locator::from_source(path, contents, 0..contents.len()).unwrap(),
        function: None,
        key: FactKey::PackageDependency { purl: purl.into() },
        attrs: Default::default(),
    }]);
    let mut store = SqliteStore::open(folder.path().unwrap()).unwrap();
    analyze_with(
        &folder,
        &mut store,
        UNIX_EPOCH,
        &[],
        Catalogue::embedded(),
        &mut tools,
    )
    .unwrap();

    let run = store.latest_run(&repository).unwrap().unwrap();
    let claim = run
        .claims
        .iter()
        .find(|claim| claim.predicate == "package_dependency")
        .unwrap();
    assert_eq!(claim.subject, "file:package.json");
    assert_eq!(claim.target, ClaimTarget::Entity(purl.into()));
    assert_eq!(run.entities[purl], "package");
}

/// Ticket #140: the M3 fact classes, an ORM site's where-clause fields and an
/// Express registration order reach their claims, read back from the store,
/// from the kept extraction and from the export. Producers come later, so the
/// facts are supplied as an extractor would emit them.
#[test]
fn m3_facts_and_attributes_round_trip_through_the_store_the_cache_and_the_export() {
    let path = "src/server.ts";
    let text = "const app = express();\napp.use(requireAuth);\napp.get(\"/users\", list);\n\
export async function purge(id: string) {\n  await prisma.user.delete({ where: { id } });\n  logger.info(user.email);\n}\n\
const agent = new https.Agent({ rejectUnauthorized: false });\nconst s3 = new S3Client({ region: \"eu-central-1\" });\n\
cron.schedule(\"0 3 * * *\", purge);\nredis.set(\"k\", \"v\", \"EX\", 3600);\nconst posts = { authorId: references(users.id, { onDelete: \"cascade\" }) };\n";
    let (_platform, _repository, folder) = repository(|root| source(root, path, text));
    let repository = crate::repository::key(folder.repository()).unwrap();
    let at = |needle: &str| {
        let start = text.find(needle).unwrap();
        Locator::from_source(path, text, start..start + needle.len()).unwrap()
    };
    let purge = Some(FunctionKey {
        repo: repository.clone(),
        path: path.into(),
        symbol: "purge".into(),
    });
    let fact = |needle: &str,
                function: Option<FunctionKey>,
                key: FactKey,
                attrs: serde_json::Value| Fact {
        repo: repository.clone(),
        unit: at(needle),
        function,
        key,
        attrs: serde_json::from_value(attrs).unwrap(),
    };
    let registration = |order: u64| serde_json::json!({"registration":{"router":"repo:src/server.ts#app","order":order}});
    let facts = vec![
        fact(
            "app.use(requireAuth)",
            None,
            FactKey::Middleware {
                framework: Framework::Express,
                matchers: Vec::new(),
            },
            registration(0),
        ),
        fact(
            "app.get(\"/users\", list)",
            None,
            FactKey::RouteHandler {
                framework: Framework::Express,
                method: "GET".into(),
                path: "/users".into(),
            },
            registration(1),
        ),
        fact(
            "prisma.user.delete({ where: { id } })",
            purge.clone(),
            FactKey::OrmSite {
                orm: Orm::Prisma,
                model: "User".into(),
                op: OrmOperation::Delete,
            },
            serde_json::json!({"where_fields":["$.id"]}),
        ),
        fact(
            "user.email",
            purge.clone(),
            FactKey::LogFieldAccess {
                library: LogLibrary::Pino,
                operation: "info".into(),
                path: "$.email".into(),
            },
            serde_json::json!({}),
        ),
        fact(
            "rejectUnauthorized: false",
            None,
            FactKey::TlsVerificationDisabled {
                setting: "rejectUnauthorized".into(),
            },
            serde_json::json!({}),
        ),
        fact(
            "\"eu-central-1\"",
            None,
            FactKey::ClientRegion {
                package: "@aws-sdk/client-s3".into(),
                region: "eu-central-1".into(),
            },
            serde_json::json!({}),
        ),
        fact(
            "cron.schedule(\"0 3 * * *\", purge)",
            None,
            FactKey::Schedule {
                scheduler: Scheduler::NodeCron,
                expression: "0 3 * * *".into(),
                target: "repo:src/server.ts#purge".into(),
            },
            serde_json::json!({}),
        ),
        fact(
            "redis.set(\"k\", \"v\", \"EX\", 3600)",
            None,
            FactKey::ExpirySetting {
                package: "ioredis".into(),
                operation: "set".into(),
                seconds: "3600".into(),
            },
            serde_json::json!({}),
        ),
        fact(
            "onDelete: \"cascade\"",
            None,
            FactKey::CascadeRelation {
                orm: Orm::Drizzle,
                container: "posts".into(),
                field: "$.authorId".into(),
                references: "users".into(),
            },
            serde_json::json!({}),
        ),
    ];
    let mut store = SqliteStore::open(folder.path().unwrap()).unwrap();
    let first = analyze_with(
        &folder,
        &mut store,
        UNIX_EPOCH,
        &[],
        Catalogue::embedded(),
        &mut FixtureFacts(facts),
    )
    .unwrap();

    let values: Vec<(String, String, serde_json::Value)> = first
        .claims
        .iter()
        .filter_map(|claim| match &claim.target {
            ClaimTarget::Value(value) => Some((
                claim.subject.clone(),
                claim.predicate.clone(),
                serde_json::from_str(value).unwrap(),
            )),
            ClaimTarget::Entity(_) => None,
        })
        .collect();
    let file = "file:src/server.ts".to_owned();
    let function = "function:src/server.ts#purge".to_owned();
    for expected in [
        (
            file.clone(),
            "middleware",
            serde_json::json!({"framework":"express","matchers":[],
            "registration":{"router":"repo:src/server.ts#app","order":0}}),
        ),
        (
            file.clone(),
            "route_handler",
            serde_json::json!({"framework":"express","method":"GET","path":"/users",
            "registration":{"router":"repo:src/server.ts#app","order":1}}),
        ),
        (
            function.clone(),
            "orm_site",
            serde_json::json!({"orm":"prisma","model":"User","op":"delete","where_fields":["$.id"]}),
        ),
        (
            function.clone(),
            "log_field_access",
            serde_json::json!({"library":"pino","operation":"info","path":"$.email"}),
        ),
        (
            file.clone(),
            "tls_verification_disabled",
            serde_json::json!({"setting":"rejectUnauthorized"}),
        ),
        (
            file.clone(),
            "client_region",
            serde_json::json!({"package":"@aws-sdk/client-s3","region":"eu-central-1"}),
        ),
        (
            file.clone(),
            "schedule",
            serde_json::json!({"scheduler":"node_cron","expression":"0 3 * * *","target":"repo:src/server.ts#purge"}),
        ),
        (
            file.clone(),
            "expiry_setting",
            serde_json::json!({"package":"ioredis","operation":"set","seconds":"3600"}),
        ),
        (
            file.clone(),
            "cascade_relation",
            serde_json::json!({"orm":"drizzle","container":"posts","field":"$.authorId","references":"users"}),
        ),
    ] {
        let expected = (expected.0, expected.1.to_owned(), expected.2);
        assert!(
            values.contains(&expected),
            "{expected:?} not in {values:#?}"
        );
    }

    assert_eq!(
        store.latest_run(&repository).unwrap().as_ref(),
        Some(&first)
    );
    let mut json = Vec::new();
    let latest = appintel_export::latest_run(&store, &repository).unwrap();
    let trusted = Default::default();
    let context =
        crate::context::Context::load(&folder, &trusted, &mut store, &repository).unwrap();
    let evaluated = crate::evaluation::current(
        &trusted,
        &mut store,
        &latest,
        &context,
        Catalogue::embedded(),
        appintel_pack::Date::of(UNIX_EPOCH),
    )
    .unwrap();
    appintel_export::export(latest, evaluated.official, &mut json).unwrap();
    let document: appintel_export::Document = serde_json::from_slice(&json).unwrap();
    assert_eq!(document.run, appintel_export::Run::from(first.clone()));

    // The kept extraction reads back: a second run extracts nothing and
    // makes the same claims.
    let second = analyze_with(
        &folder,
        &mut store,
        UNIX_EPOCH + Duration::from_secs(1),
        &[],
        Catalogue::embedded(),
        &mut FixtureFacts(Vec::new()),
    )
    .unwrap();
    assert_eq!(second.claims, first.claims);
    assert_eq!(second.entities, first.entities);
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
    assert_eq!(route.subject, "function:app/api/users/route.ts#POST");
    assert_eq!(
        route.verification[0].established,
        "appintel-extractor-ts found route_handler {\"framework\":\"next_app\",\"method\":\"POST\",\"path\":\"/api/users\"} at app/api/users/route.ts:3:23"
    );
    let edge = run
        .claims
        .iter()
        .find(|c| {
            c.predicate == "call_edge"
                && c.subject == "function:app/api/users/route.ts#POST"
                && c.target == ClaimTarget::Entity("function:lib/users.ts#saveUser".into())
        })
        .unwrap();
    assert_eq!(run.entities["function:lib/users.ts#saveUser"], "function");
    assert_eq!(
        edge.evidence[0].origin,
        appintel_model::Origin::StaticObservation
    );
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
fn candidates_pair_each_entry_function_with_the_sinks_its_call_edges_reach() {
    let run = analysed(application).run;
    let get = "entry:app/api/users/route.ts#GET";
    let post = "entry:app/api/users/route.ts#POST";
    let action = "entry:app/actions/subscribe.ts#subscribe";
    let expected: BTreeSet<String> = [
        format!("flow:{get}|{get}/input$|sink:function:app/api/users/route.ts#GET/orm_site(prisma,User,read)#0"),
        format!("flow:{post}|{post}/input$|sink:function:lib/users.ts#saveUser/orm_site(prisma,User,create)#0"),
        format!("flow:{action}|{action}/input$|sink:function:app/actions/subscribe.ts#subscribe/outbound_call(fetch,,)#0"),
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
            sink_excludes: Vec::new(),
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
    add_flows(
        &mut run,
        &manifest,
        &candidates,
        &outcome.answers,
        &engine_inputs("rules-hash", "input-set".into()),
    );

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
    let located: Vec<&Locator> = claim
        .evidence
        .iter()
        .map(|e| e.locator.as_code().unwrap())
        .collect();
    assert_eq!(located, [&trace.steps[0].locator, &trace.steps[1].locator]);
    // The trace's ends are stored as structured roles (#182).
    let roles: Vec<&str> = claim.evidence.iter().map(|e| e.role.as_str()).collect();
    assert_eq!(roles, ["source", "sink"]);
    assert!(
        claim
            .evidence
            .iter()
            .all(|e| e.origin == appintel_model::Origin::StaticObservation)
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
    assert!(claim.inputs.contains(&InputVersion {
        kind: "engine_input_set".into(),
        key: "opengrep".into(),
        version: "input-set".into(),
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

/// Real extraction and a stand-in engine that observes every candidate it is
/// asked about, anchored at the candidate's own ends, or does not start when
/// `not_started`. Counts both calls: `extractions` counts extraction passes,
/// each of which runs every extractor once.
#[derive(Default)]
pub(crate) struct Counting {
    not_started: bool,
    extractions: usize,
    asked: Vec<Vec<FlowCandidate>>,
    /// The paths each engine call was told to keep out of its scan.
    excluded: Vec<BTreeSet<String>>,
}

impl Tools for Counting {
    fn extract(
        &mut self,
        extractor: &dyn Extractor,
        root: &Path,
        repository: &str,
    ) -> io::Result<Extraction> {
        // The TypeScript extractor runs first in every pass.
        if extractor.name() == appintel_extractor_ts::NAME {
            self.extractions += 1;
        }
        extractor.extract(root, repository)
    }

    fn confirm(
        &mut self,
        _manifest: &Manifest,
        targets: &BTreeSet<String>,
        excluded: &BTreeSet<String>,
        candidates: &[FlowCandidate],
    ) -> io::Result<Outcome> {
        self.asked.push(candidates.to_vec());
        self.excluded.push(excluded.clone());
        if self.not_started {
            return Ok(Outcome {
                answers: vec![Answer::Unknown(Unknown::EngineIncomplete); candidates.len()],
                coverage: Coverage {
                    engine: EngineStatus::NotStarted {
                        reason: "tool not verified".into(),
                    },
                    scanned: BTreeSet::new(),
                    not_scanned: targets.clone(),
                    interfile_omitted: BTreeSet::new(),
                    interfile_omitted_unnamed: 0,
                    failed: BTreeSet::new(),
                    other_errors: 0,
                    skipped_rules: 0,
                },
                dropped: Vec::new(),
            });
        }
        let observed = |c: &FlowCandidate| {
            Answer::Observed(vec![TraceEvidence {
                rule: "o1-argument".into(),
                steps: vec![
                    TraceStep {
                        kind: StepKind::Source,
                        locator: c.source.clone(),
                    },
                    TraceStep {
                        kind: StepKind::Sink,
                        locator: c.sink.clone(),
                    },
                ],
            }])
        };
        Ok(Outcome {
            answers: candidates.iter().map(observed).collect(),
            coverage: Coverage {
                engine: EngineStatus::Completed,
                scanned: targets.clone(),
                not_scanned: BTreeSet::new(),
                interfile_omitted: BTreeSet::new(),
                interfile_omitted_unnamed: 0,
                failed: BTreeSet::new(),
                other_errors: 0,
                skipped_rules: 0,
            },
            dropped: Vec::new(),
        })
    }
}

/// Analyse the folder's repository at `second` seconds past a fixed start,
/// through a freshly opened store, and count the tools' calls.
pub(crate) fn analyse_at(folder: &DataFolder, second: u64) -> (Run, Counting) {
    analyse_with(folder, second, Counting::default())
}

fn analyse_with(folder: &DataFolder, second: u64, tools: Counting) -> (Run, Counting) {
    analyse_in_scope(folder, second, tools, &[])
}

/// `analyse_with` under the trusted scope `excludes`.
fn analyse_in_scope(
    folder: &DataFolder,
    second: u64,
    mut tools: Counting,
    excludes: &[String],
) -> (Run, Counting) {
    let mut store = SqliteStore::open(folder.path().unwrap()).unwrap();
    let started = UNIX_EPOCH + Duration::from_secs(1765366200 + second);
    let run = analyze_with(
        folder,
        &mut store,
        started,
        excludes,
        Catalogue::embedded(),
        &mut tools,
    )
    .unwrap();
    (run, tools)
}

/// Two runs of one snapshot under different scopes have different inputs,
/// and the later one replaces the snapshot's basis inputs. A run evaluated
/// after that, as when two analyses run at once, is evaluated on its own
/// inputs, so neither run's results are kept under the other's basis.
#[test]
fn a_run_is_evaluated_on_its_own_inputs_after_another_run_replaced_the_snapshots() {
    let (_platform, _repository, folder) = repository(application);
    let (unscoped, _) = analyse_at(&folder, 0);
    let (scoped, _) = analyse_in_scope(
        &folder,
        1,
        Counting::default(),
        &["^lib/posts\\.ts$".to_owned()],
    );
    assert_eq!(unscoped.snapshot, scoped.snapshot);
    let evaluate = |run: &Run| {
        let mut store = SqliteStore::open(folder.path().unwrap()).unwrap();
        let trusted = Default::default();
        let context =
            crate::context::Context::load(&folder, &trusted, &mut store, &run.snapshot.repository)
                .unwrap();
        crate::evaluation::current(
            &trusted,
            &mut store,
            run,
            &context,
            Catalogue::embedded(),
            appintel_pack::Date::of(UNIX_EPOCH),
        )
        .unwrap()
    };
    let late = evaluate(&unscoped);
    let own = evaluate(&scoped);
    assert!(!own.reused);
    assert_ne!(late.official.basis_id, own.official.basis_id);
}

/// A run recorded without its own inputs (before migration 011) is evaluated
/// on its snapshot's, which another run may have replaced, so its results are
/// neither kept under that basis nor taken from it.
#[test]
fn a_run_without_its_own_inputs_is_evaluated_without_keeping_or_reusing_results() {
    let (_platform, _repository, folder) = repository(application);
    let (current, _) = analyse_at(&folder, 0);
    let mut legacy = current.clone();
    legacy.id = "run-legacy".into();
    SqliteStore::open(folder.path().unwrap())
        .unwrap()
        .record_run(&legacy)
        .unwrap();
    let evaluate = |run: &Run| {
        let mut store = SqliteStore::open(folder.path().unwrap()).unwrap();
        let trusted = Default::default();
        let context =
            crate::context::Context::load(&folder, &trusted, &mut store, &run.snapshot.repository)
                .unwrap();
        crate::evaluation::current(
            &trusted,
            &mut store,
            run,
            &context,
            Catalogue::embedded(),
            appintel_pack::Date::of(UNIX_EPOCH),
        )
        .unwrap()
    };
    let first = evaluate(&legacy);
    assert!(!first.reused);
    assert!(!evaluate(&legacy).reused);
    // The run that recorded the snapshot's inputs has the same basis, and
    // finds nothing the legacy run kept there.
    let own = evaluate(&current);
    assert_eq!(own.official.basis_id, first.official.basis_id);
    assert!(!own.reused);
    // Nor does the legacy run take the results kept for that basis.
    assert!(!evaluate(&legacy).reused);
}

/// The engine's answers depend on the files it may take evidence from, so a
/// scope change asks about every candidate again rather than reusing answers
/// whose traces may pass through a file now out of scope.
#[test]
fn a_scope_change_asks_the_engine_about_every_candidate_again() {
    let (_platform, _repository, folder) = repository(application);
    let (first, _) = analyse_at(&folder, 0);
    assert_eq!(first.coverage["opengrep"].counts["asked"], 3);

    let (second, tools) = analyse_in_scope(
        &folder,
        1,
        Counting::default(),
        &["^lib/posts\\.ts$".to_owned()],
    );
    assert_eq!(tools.asked.iter().map(Vec::len).collect::<Vec<_>>(), [3]);
    assert_eq!(second.coverage["opengrep"].counts["reused"], 0);
}

/// Excluding only a module-only helper (`.mts`), which is no scan target,
/// still changes what the engine may read: it asks again rather than reuse
/// answers whose traces may pass through the helper, and the helper is kept
/// out of its scan.
#[test]
fn excluding_only_a_module_helper_asks_the_engine_again_and_keeps_it_out_of_the_scan() {
    let (_platform, _repository, folder) = repository(|root| {
        application(root);
        source(
            root,
            "lib/bridge.mts",
            "export function pass(value) {\n  return value;\n}\n",
        );
    });
    let (first, _) = analyse_at(&folder, 0);
    assert_eq!(first.coverage["opengrep"].counts["asked"], 3);

    let (second, tools) = analyse_in_scope(
        &folder,
        1,
        Counting::default(),
        &["^lib/bridge\\.mts$".to_owned()],
    );
    assert_eq!(tools.asked.iter().map(Vec::len).collect::<Vec<_>>(), [3]);
    assert_eq!(second.coverage["opengrep"].counts["reused"], 0);
    assert_eq!(
        tools.excluded,
        [BTreeSet::from(["lib/bridge.mts".to_owned()])]
    );
}

/// Opengrep reads import `paths` from the root's tsconfig whatever the scope
/// (Ts_modules.ml in v2.1.0). With that config outside the scope, it could
/// choose which in-scope module a trace enters, so the engine is not run and
/// every candidate stays unknown, with coverage naming the config.
#[test]
fn an_out_of_scope_root_tsconfig_keeps_the_engine_from_running() {
    let (_platform, _repository, folder) = repository(|root| {
        application(root);
        source(
            root,
            "tsconfig.json",
            r#"{"compilerOptions":{"baseUrl":".","paths":{"@/*":["lib/*"]}}}"#,
        );
    });
    let (run, tools) = analyse_in_scope(
        &folder,
        0,
        Counting::default(),
        &["^tsconfig\\.json$".to_owned()],
    );
    assert!(tools.asked.is_empty(), "{:?}", tools.asked);
    let engine = &run.coverage["opengrep"];
    assert_eq!(engine.status, "not_started");
    assert!(engine.detail.contains("tsconfig.json"), "{}", engine.detail);
    assert!(
        !(run.claims.iter()).any(|c| c.predicate == FLOW_CLAIM && c.standing == "supported"),
        "{:?}",
        run.claims
    );
}

/// Every tsconfig Opengrep may read keys its answers, in scope or not and
/// hidden or not: an out-of-scope config's `exclude` still changes what it
/// scans, so editing it asks about every candidate again.
#[test]
fn editing_any_tsconfig_asks_the_engine_again() {
    for config in ["scripts/tsconfig.json", ".storybook/tsconfig.json"] {
        let (_platform, repository, folder) = repository(|root| {
            application(root);
            source(root, config, "{}\n");
        });
        let excludes = ["^scripts/".to_owned()];
        let (first, _) = analyse_in_scope(&folder, 0, Counting::default(), &excludes);
        assert_eq!(first.coverage["opengrep"].counts["asked"], 3);
        source(repository.path(), config, r#"{"exclude":["../lib"]}"#);
        let (second, tools) = analyse_in_scope(&folder, 1, Counting::default(), &excludes);
        assert_eq!(
            tools.asked.iter().map(Vec::len).collect::<Vec<_>>(),
            [3],
            "{config}"
        );
        assert_eq!(second.coverage["opengrep"].counts["reused"], 0);
    }
}

/// Opengrep follows a tsconfig symlink, which the manifest skips: what the
/// link resolves to keys its answers, so retargeting a nested config's link
/// from one existing config to another asks about every candidate again.
#[test]
fn retargeting_a_tsconfig_symlink_asks_the_engine_again() {
    let (_platform, repository, folder) = repository(|root| {
        application(root);
        source(root, "configs/open.json", "{}\n");
        source(root, "configs/narrow.json", r#"{"exclude":["users.ts"]}"#);
        std::os::unix::fs::symlink("../configs/open.json", root.join("lib/tsconfig.json")).unwrap();
    });
    let (first, _) = analyse_at(&folder, 0);
    assert_eq!(first.coverage["opengrep"].counts["asked"], 3);
    let link = repository.path().join("lib/tsconfig.json");
    fs::remove_file(&link).unwrap();
    std::os::unix::fs::symlink("../configs/narrow.json", &link).unwrap();
    let (second, tools) = analyse_at(&folder, 1);
    assert_eq!(tools.asked.iter().map(Vec::len).collect::<Vec<_>>(), [3]);
    assert_eq!(second.coverage["opengrep"].counts["reused"], 0);
}

/// A root tsconfig symlink stops the engine; the stopped run rests on an
/// engine input of its own, so the flows an earlier run confirmed on the
/// same manifest are not shown at the snapshot.
#[test]
fn a_stopped_engine_hides_the_flows_of_an_earlier_scan() {
    let (_platform, repository, folder) = repository(|root| {
        application(root);
        source(root, "configs/base.json", "{}\n");
    });
    let (first, _) = analyse_at(&folder, 0);
    let flows: BTreeSet<ClaimRef> = (first.claims.iter().enumerate())
        .filter(|(_, c)| c.predicate == FLOW_CLAIM && c.standing == "supported")
        .map(|(n, _)| ClaimRef {
            run_id: first.id.clone(),
            claim_no: n as i64,
        })
        .collect();
    assert!(!flows.is_empty());
    std::os::unix::fs::symlink("configs/base.json", repository.path().join("tsconfig.json"))
        .unwrap();
    let (second, tools) = analyse_at(&folder, 1);
    assert!(tools.asked.is_empty());
    assert_eq!(second.snapshot, first.snapshot);
    assert_eq!(second.coverage["opengrep"].status, "not_started");
    let entities: BTreeSet<&String> = first.entities.keys().collect();
    let shown = visible(&folder, &second, &entities);
    assert_eq!(
        shown.intersection(&flows).collect::<Vec<_>>(),
        Vec::<&ClaimRef>::new()
    );
}

/// Hidden paths are never analysed (the manifest skips them), so the engine
/// keeps them out of its scan too: generated `.next` output and a
/// `.storybook` config neither feed its interfile graph nor use its output
/// budget. Each hidden directory is excluded once, at its top.
#[test]
fn the_engine_keeps_hidden_paths_out_of_its_scan() {
    let (_platform, _repository, folder) = repository(|root| {
        application(root);
        source(root, ".storybook/main.ts", "export const a = 1;\n");
        source(root, ".next/server/app/page.js", "var b = 1;\n");
        source(root, ".next/server/chunks/1.js", "var c = 1;\n");
        source(root, "lib/.cache/d.ts", "export const d = 1;\n");
    });
    let (_, tools) = analyse_at(&folder, 0);
    assert_eq!(
        tools.excluded,
        [BTreeSet::from(
            [".next", ".storybook", "lib/.cache"].map(str::to_owned)
        )]
    );
}

fn repository(build: impl FnOnce(&Path)) -> (tempfile::TempDir, tempfile::TempDir, DataFolder) {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    build(repository.path());
    let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
    (platform, repository, folder)
}

#[test]
fn a_second_run_on_an_unchanged_repository_extracts_and_confirms_nothing_and_makes_the_same_claims()
{
    let (_platform, _repository, folder) = repository(application);
    let (first, tools) = analyse_at(&folder, 0);
    assert_eq!((tools.extractions, tools.asked.len()), (1, 1));
    assert_eq!(tools.asked[0].len(), 3);
    assert_eq!(
        first
            .claims
            .iter()
            .filter(|c| c.predicate == FLOW_CLAIM)
            .count(),
        3
    );

    let (second, tools) = analyse_at(&folder, 1);
    assert_eq!((tools.extractions, tools.asked.len()), (0, 0));
    assert_ne!(second.id, first.id);
    assert_eq!(second.snapshot, first.snapshot);
    assert_eq!(second.claims, first.claims);
    assert_eq!(second.entities, first.entities);
    assert_eq!(second.questions, first.questions);
}

/// #182: engine answers are kept with their trace steps' kinds, so a run
/// that reuses answers kept before flow evidence had roles gives its flows
/// source and sink roles, while the earlier run reads back as it was
/// stored, every step "supports".
#[test]
fn a_run_reusing_engine_answers_kept_before_flow_roles_records_the_roles() {
    let (_platform, _repository, folder) = repository(application);
    let (first, _) = analyse_at(&folder, 0);
    rusqlite::Connection::open(folder.path().unwrap().join("knowledge.sqlite3"))
        .unwrap()
        .execute("UPDATE evidence SET role = 'supports'", [])
        .unwrap();
    let roles = |run: &Run| -> BTreeSet<String> {
        (run.claims.iter())
            .filter(|c| c.predicate == FLOW_CLAIM)
            .flat_map(|c| c.evidence.iter().map(|e| e.role.clone()))
            .collect()
    };
    let store = SqliteStore::open(folder.path().unwrap()).unwrap();
    assert_eq!(
        roles(&store.run(&first.id).unwrap().unwrap()),
        BTreeSet::from(["supports".to_owned()])
    );

    let (second, tools) = analyse_at(&folder, 1);
    assert_eq!(tools.asked.len(), 0);
    assert_eq!(
        roles(&second),
        BTreeSet::from(["source".to_owned(), "sink".to_owned()])
    );
}

fn orm_sites(run: &Run, file: &str) -> BTreeSet<String> {
    run.claims
        .iter()
        .filter(|c| {
            c.predicate == "orm_site"
                && c.evidence
                    .iter()
                    .any(|e| e.locator.as_code().unwrap().path == file)
        })
        .map(|c| format!("{:?}", c.target))
        .collect()
}

/// The engine scans every code file and its interfile taint can pass through
/// any of them, so its read set is all of them (model section 7). An edit to a
/// file no candidate reaches still asks about every candidate again.
#[test]
fn editing_one_code_file_re_extracts_it_and_asks_the_engine_about_every_candidate_again() {
    let (_platform, repository, folder) = repository(application);
    let (first, _) = analyse_at(&folder, 0);
    source(
        repository.path(),
        "lib/posts.ts",
        "import { prisma } from \"./db\";\nexport async function removePost(id: number) {\n  return prisma.post.delete({ where: { id } });\n}\n",
    );

    let (second, tools) = analyse_at(&folder, 1);
    assert_eq!(tools.extractions, 1);
    assert_ne!(
        orm_sites(&second, "lib/posts.ts"),
        orm_sites(&first, "lib/posts.ts")
    );
    assert!(
        orm_sites(&second, "lib/posts.ts")
            .iter()
            .any(|target| target.contains(r#"\"op\":\"delete\""#)),
        "{:?}",
        orm_sites(&second, "lib/posts.ts")
    );
    let [asked] = &tools.asked[..] else {
        panic!("{:?}", tools.asked)
    };
    assert_eq!(asked.len(), 3);
    assert_eq!(second.coverage["opengrep"].counts["reused"], 0);
}

/// The Prisma schema decides which delegate-shaped calls are ORM sites, so an
/// edit to it re-extracts. Opengrep does not read it, so only a candidate with
/// new anchors goes to the engine; the rest keep their answers.
#[test]
fn editing_the_prisma_schema_re_extracts_and_asks_the_engine_only_about_new_candidates() {
    let comments = |root: &Path| {
        application(root);
        source(
            root,
            "app/api/comments/route.ts",
            "export async function GET(req: Request, ctx: any) {\n  return Response.json(await ctx.db.comment.findMany());\n}\n",
        );
    };
    let (_platform, repository, folder) = repository(comments);
    let (first, tools) = analyse_at(&folder, 0);
    let before: BTreeSet<String> = tools.asked[0]
        .iter()
        .map(|c| format!("{:?}", c.sink))
        .collect();
    source(
        repository.path(),
        "prisma/schema.prisma",
        "model User {\n  id Int @id\n  email String\n}\nmodel Post {\n  id Int @id\n}\nmodel Comment {\n  id Int @id\n}\n",
    );

    let (second, tools) = analyse_at(&folder, 1);
    assert_ne!(second.snapshot, first.snapshot);
    assert_eq!(tools.extractions, 1);
    let [asked] = &tools.asked[..] else {
        panic!("{:?}", tools.asked)
    };
    let [new] = &asked[..] else {
        panic!("{asked:?}")
    };
    assert!(!before.contains(&format!("{:?}", new.sink)));
    assert_eq!(new.sink.path, "app/api/comments/route.ts");
    let candidates = second.coverage["candidates"].counts["candidates"];
    assert_eq!(second.coverage["opengrep"].counts["reused"], candidates - 1);
}

/// A route that imports `saveUser` through the tsconfig alias `@lib/*`,
/// pointed at `target`. `lib/users.ts` writes with Prisma and `safe/users.ts`
/// does not. The route also calls `ping` directly, which reaches the Prisma
/// write with a constant, so the candidate remains even after the alias edit.
pub(crate) fn alias_repository(root: &Path, target: &str) {
    source(
        root,
        "package.json",
        r#"{"dependencies":{"@prisma/client":"*","next":"*"}}"#,
    );
    source(
        root,
        "prisma/schema.prisma",
        "model User {\n  id Int @id\n  email String\n}\n",
    );
    source(
        root,
        "tsconfig.json",
        &format!(r#"{{"compilerOptions":{{"baseUrl":".","paths":{{"@lib/*":["{target}/*"]}}}}}}"#),
    );
    source(
        root,
        "lib/db.ts",
        "import { PrismaClient } from \"@prisma/client\";\nexport const prisma = new PrismaClient();\n",
    );
    source(
        root,
        "lib/users.ts",
        "import { prisma } from \"./db\";\nexport async function saveUser(email: string) {\n  return prisma.user.create({ data: { email } });\n}\nexport function ping() { return saveUser(\"constant\"); }\n",
    );
    source(
        root,
        "safe/users.ts",
        "export async function saveUser(email: string) {\n  return null;\n}\n",
    );
    source(
        root,
        "app/api/users/route.ts",
        "import { saveUser } from \"@lib/users\";\nimport { ping } from \"../../../lib/users\";\nexport async function POST(req: Request) {\n  ping();\n  const body = await req.json();\n  await saveUser(body.email);\n  return Response.json({});\n}\n",
    );
}

/// Opengrep resolves imports through tsconfig `paths`, so a tsconfig edit
/// can change its answer even though no code file changed.
#[test]
fn editing_tsconfig_asks_the_engine_about_every_candidate_again() {
    let (_platform, repository, folder) = repository(|root| alias_repository(root, "lib"));
    let (first, _) = analyse_at(&folder, 0);
    let candidates = first.coverage["candidates"].counts["candidates"];
    assert!(candidates > 0);
    alias_repository(repository.path(), "safe");

    let (second, tools) = analyse_at(&folder, 1);
    assert_eq!(
        tools.asked.iter().map(Vec::len).collect::<Vec<_>>(),
        [candidates as usize]
    );
    assert_eq!(second.coverage["opengrep"].counts["reused"], 0);
}

/// The resolver follows a root tsconfig symlink, which the manifest skips:
/// what the link resolves to keys the extraction, so retargeting it from an
/// in-scope alias map to an excluded one re-extracts, and the alias call
/// edge the excluded map would give is not kept from the earlier run.
#[test]
fn retargeting_a_tsconfig_symlink_re_extracts_without_the_excluded_aliases() {
    let (_platform, repository, folder) = repository(|root| {
        alias_repository(root, "lib");
        // Each map lies one directory down, so its base is the root.
        let aliases = r#"{"compilerOptions":{"baseUrl":"..","paths":{"@lib/*":["lib/*"]}}}"#;
        fs::remove_file(root.join("tsconfig.json")).unwrap();
        source(root, "configs/tsconfig.json", aliases);
        source(root, "scripts/tsconfig.json", aliases);
        std::os::unix::fs::symlink("configs/tsconfig.json", root.join("tsconfig.json")).unwrap();
    });
    let excludes = ["^scripts/".to_owned()];
    let edge = |run: &Run| {
        run.claims.iter().any(|c| {
            c.subject == "function:app/api/users/route.ts#POST"
                && c.predicate == "call_edge"
                && c.target == ClaimTarget::Entity("function:lib/users.ts#saveUser".into())
        })
    };
    let (first, _) = analyse_in_scope(&folder, 0, Counting::default(), &excludes);
    assert!(edge(&first), "the in-scope alias map resolves `@lib/users`");
    let link = repository.path().join("tsconfig.json");
    fs::remove_file(&link).unwrap();
    std::os::unix::fs::symlink("scripts/tsconfig.json", &link).unwrap();
    let (second, tools) = analyse_in_scope(&folder, 1, Counting::default(), &excludes);
    assert_eq!(tools.extractions, 1);
    assert!(!edge(&second), "the excluded alias map resolves nothing");
}

#[test]
fn switching_a_directory_link_under_a_tsconfig_link_re_extracts() {
    // `tsconfig.json -> current/tsconfig.json`, where `current` is itself a
    // link: switching `current` to an excluded directory holding an
    // identical map keeps the outer link's text and content hash.
    let (_platform, repository, folder) = repository(|root| {
        alias_repository(root, "lib");
        let aliases = r#"{"compilerOptions":{"baseUrl":"..","paths":{"@lib/*":["lib/*"]}}}"#;
        fs::remove_file(root.join("tsconfig.json")).unwrap();
        source(root, "configs/tsconfig.json", aliases);
        source(root, "scripts/tsconfig.json", aliases);
        std::os::unix::fs::symlink("configs", root.join("current")).unwrap();
        std::os::unix::fs::symlink("current/tsconfig.json", root.join("tsconfig.json")).unwrap();
    });
    let excludes = ["^scripts/".to_owned()];
    let edge = |run: &Run| {
        run.claims.iter().any(|c| {
            c.subject == "function:app/api/users/route.ts#POST"
                && c.predicate == "call_edge"
                && c.target == ClaimTarget::Entity("function:lib/users.ts#saveUser".into())
        })
    };
    let (first, _) = analyse_in_scope(&folder, 0, Counting::default(), &excludes);
    assert!(edge(&first), "the in-scope alias map resolves `@lib/users`");
    let current = repository.path().join("current");
    fs::remove_file(&current).unwrap();
    std::os::unix::fs::symlink("scripts", &current).unwrap();
    let (second, tools) = analyse_in_scope(&folder, 1, Counting::default(), &excludes);
    assert_eq!(tools.extractions, 1);
    assert!(!edge(&second), "the excluded alias map resolves nothing");
}

#[test]
fn a_link_out_of_the_repository_is_recorded_without_reading_its_target() {
    let outside = tempfile::tempdir().unwrap();
    let target = outside.path().join("tsconfig.json");
    fs::write(&target, "outside content").unwrap();
    let root = tempfile::tempdir().unwrap();
    let link = root.path().join("tsconfig.json");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    let record = super::resolved_link(root.path(), &link);
    assert_eq!(record, "outside the repository");
    assert!(!record.contains(&appintel_model::content_sha256(b"outside content")));
}

#[test]
fn a_link_target_is_read_without_following_a_final_link_and_within_a_cap() {
    let root = tempfile::tempdir().unwrap();
    // A target swapped for a link after `canonicalize` is not followed.
    std::os::unix::fs::symlink("/dev/zero", root.path().join("swapped.json")).unwrap();
    assert_eq!(
        super::link_content(&root.path().join("swapped.json")),
        "unresolved"
    );
    // A large in-repository target is not read whole.
    let large = root.path().join("large.json");
    fs::write(&large, vec![b' '; (super::LINK_TARGET_LIMIT + 1) as usize]).unwrap();
    assert_eq!(super::link_content(&large), "too large");
    let small = root.path().join("small.json");
    fs::write(&small, "{}").unwrap();
    assert_eq!(
        super::link_content(&small),
        appintel_model::content_sha256(b"{}")
    );
}

/// Every relation claim the projection shows at `run`'s snapshot.
fn visible(folder: &DataFolder, run: &Run, entities: &BTreeSet<&String>) -> BTreeSet<ClaimRef> {
    let store = SqliteStore::open(folder.path().unwrap()).unwrap();
    let projection = Projection::build(&store, &run.snapshot).unwrap();
    (entities.iter())
        .flat_map(|entity| projection.neighbourhood(entity, 1).claims)
        .collect()
}

/// The run's claims between two entities, as the projection names them.
fn relations(run: &Run) -> BTreeSet<ClaimRef> {
    (run.claims.iter().enumerate())
        .filter(|(_, claim)| matches!(claim.target, ClaimTarget::Entity(_)))
        .map(|(n, _)| ClaimRef {
            run_id: run.id.clone(),
            claim_no: n as i64,
        })
        .collect()
}

/// #118: a tsconfig `paths` edit moves the `saveUser` call edge and changes the
/// engine's input set without changing any code file. Each run's claims rest
/// on the resolver and engine inputs of its own snapshot, so the projection at
/// either snapshot shows that run's claims and none of the other's.
#[test]
fn after_a_tsconfig_edit_the_projection_shows_no_claim_resting_on_the_old_inputs() {
    let (_platform, repository, folder) = repository(|root| alias_repository(root, "lib"));
    let (first, _) = analyse_at(&folder, 0);
    alias_repository(repository.path(), "safe");
    let (second, _) = analyse_at(&folder, 1);
    // The handler's edge; `ping` in lib/users.ts still calls lib's `saveUser`.
    let edge = |run: &Run, target: &str| {
        run.claims.iter().any(|c| {
            c.subject == "function:app/api/users/route.ts#POST"
                && c.predicate == "call_edge"
                && c.target == ClaimTarget::Entity(target.into())
        })
    };
    assert!(edge(&first, "function:lib/users.ts#saveUser"));
    assert!(!edge(&second, "function:lib/users.ts#saveUser"));
    // safe/users.ts#saveUser encloses no fact, so it stays a symbol entity.
    assert!(edge(&second, "symbol:safe/users.ts#saveUser"));
    assert!(second.claims.iter().any(|c| c.predicate == FLOW_CLAIM));

    let entities: BTreeSet<&String> = first
        .entities
        .keys()
        .chain(second.entities.keys())
        .collect();
    assert_eq!(visible(&folder, &second, &entities), relations(&second));
    assert_eq!(visible(&folder, &first, &entities), relations(&first));
}

#[test]
fn answers_from_an_engine_that_did_not_complete_are_asked_again() {
    let (_platform, _repository, folder) = repository(application);
    let not_started = Counting {
        not_started: true,
        ..Default::default()
    };
    let (first, _) = analyse_with(&folder, 0, not_started);
    assert_eq!(first.questions.len(), 3);

    let (second, tools) = analyse_at(&folder, 1);
    assert_eq!(tools.extractions, 0);
    assert_eq!(tools.asked.iter().map(Vec::len).collect::<Vec<_>>(), [3]);
    assert!(second.questions.is_empty());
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
    let platform = tempfile::tempdir().unwrap();
    let folder = DataFolder::open_in(platform.path(), root).unwrap();
    install_opengrep(&folder);
    let run = analysed_again(&folder);
    (platform, folder, run)
}

fn install_opengrep(folder: &DataFolder) {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    let binary = std::env::var_os("OPENGREP_BINARY").expect("OPENGREP_BINARY is set");
    let tools = folder.path().unwrap().join("tools");
    fs::DirBuilder::new().mode(0o700).create(&tools).unwrap();
    let tool = tools.join("opengrep-2.1.0");
    fs::write(&tool, fs::read(binary).unwrap()).unwrap();
    fs::set_permissions(&tool, fs::Permissions::from_mode(0o500)).unwrap();
}

/// Analyse the folder's repository again with the installed Opengrep.
fn analysed_again(folder: &DataFolder) -> Run {
    analysed_again_in_scope(folder, &[])
}

/// `analysed_again` under the trusted scope `excludes`.
fn analysed_again_in_scope(folder: &DataFolder, excludes: &[String]) -> Run {
    let mut store = SqliteStore::open(folder.path().unwrap()).unwrap();
    analyze(
        folder,
        &mut store,
        SystemTime::now(),
        excludes,
        Catalogue::embedded(),
    )
    .unwrap()
}

/// The paths a run's flow claims cite as evidence.
fn flow_evidence_paths(run: &Run) -> BTreeSet<String> {
    run.claims
        .iter()
        .filter(|c| c.predicate == FLOW_CLAIM)
        .flat_map(|c| &c.evidence)
        .map(|e| e.locator.as_code().unwrap().path.clone())
        .collect()
}

/// The trusted scope binds the engine as it binds extraction: a trace through
/// a file outside the scope is not evidence, so no flow claim cites it.
#[test]
#[ignore = "needs the real Opengrep binary in OPENGREP_BINARY"]
fn the_real_opengrep_takes_no_evidence_from_a_file_outside_the_scope() {
    let repository = tempfile::tempdir().unwrap();
    let root = repository.path();
    application(root);
    source(
        root,
        "scripts/pass.ts",
        "export function pass(value: string) {\n  const copy = value;\n  return copy;\n}\n",
    );
    source(
        root,
        "app/api/notes/route.ts",
        r#"import { prisma } from "../../../lib/db";
import { pass } from "../../../scripts/pass";
async function save(email: string) {
  await prisma.user.create({ data: { email } });
}
export async function POST(req: Request) {
  const body = await req.json();
  await save(pass(body.email));
  return Response.json({});
}
"#,
    );
    let (_platform, folder, unscoped) = analysed_with_opengrep(root);
    assert!(
        flow_evidence_paths(&unscoped).contains("scripts/pass.ts"),
        "{:?}",
        flow_evidence_paths(&unscoped)
    );

    let scoped = analysed_again_in_scope(&folder, &["^scripts/".to_owned()]);
    assert_eq!(scoped.coverage["opengrep"].status, "completed");
    assert!(
        !flow_evidence_paths(&scoped).contains("scripts/pass.ts"),
        "{:#?}",
        scoped.claims
    );
}

fn flow_results(run: &Run) -> (BTreeSet<String>, BTreeSet<String>) {
    (
        run.claims
            .iter()
            .filter(|c| c.predicate == FLOW_CLAIM)
            .map(|c| format!("{} -> {:?}", c.subject, c.target))
            .collect(),
        run.questions
            .iter()
            .map(|q| format!("{} {}", q.subject, q.reason))
            .collect(),
    )
}

/// Opengrep follows tsconfig `paths`: once the alias points at `safe/`, the
/// request body no longer reaches the Prisma write. A run that reuses the
/// first run's answers must agree with a run on a fresh store.
#[test]
#[ignore = "needs the real Opengrep binary in OPENGREP_BINARY"]
fn after_a_tsconfig_edit_the_real_opengrep_answers_as_on_a_fresh_store() {
    let repository = tempfile::tempdir().unwrap();
    let root = repository.path();
    alias_repository(root, "lib");
    let (_platform, folder, first) = analysed_with_opengrep(root);
    let (flows, _) = flow_results(&first);
    assert_eq!(flows.len(), 1, "{flows:?} {:?}", first.questions);
    alias_repository(root, "safe");

    let second = analysed_again(&folder);
    let (_fresh_platform, _, fresh) = analysed_with_opengrep(root);
    assert_eq!(second.coverage["opengrep"].counts["reused"], 0);
    assert_eq!(flow_results(&second), flow_results(&fresh));
    assert!(flow_results(&second).0.is_empty(), "{:?}", second.claims);
}

/// Needs the real Opengrep v2.1.0 binary; run with
/// `OPENGREP_BINARY=/path/to/opengrep cargo test -p appintel -- --ignored`.
#[test]
#[ignore = "needs the real Opengrep binary in OPENGREP_BINARY"]
fn the_real_opengrep_confirms_only_the_handler_whose_request_reaches_a_shared_sink() {
    let repository = tempfile::tempdir().unwrap();
    let root = repository.path();
    application(root);
    source(
        root,
        "app/api/notes/route.ts",
        r#"import { prisma } from "../../../lib/db";
async function save(email: string) {
  await prisma.user.create({ data: { email } });
}
export async function POST(req: Request) {
  const body = await req.json();
  await save(body.email);
  return Response.json({});
}
export async function PUT() {
  await save("constant");
  return Response.json({});
}
"#,
    );
    let (_platform, folder, run) = analysed_with_opengrep(root);
    assert_eq!(run.coverage["opengrep"].status, "completed");
    let flow = run
        .claims
        .iter()
        .find(|c| {
            c.predicate == FLOW_CLAIM
                && c.subject
                    .starts_with("flow:entry:app/api/notes/route.ts#POST|")
        })
        .unwrap_or_else(|| panic!("{:#?}", run.questions));
    assert_eq!(flow.standing, "supported");
    assert!(
        run.questions.iter().any(|question| {
            question
                .subject
                .starts_with("flow:entry:app/api/notes/route.ts#PUT|")
                && question
                    .subject
                    .contains("|sink:function:app/api/notes/route.ts#save/")
                && question.reason == "no_anchored_trace"
        }),
        "{:#?}",
        run.questions
    );
    let manifest = SqliteStore::open(folder.path().unwrap())
        .unwrap()
        .manifest(&run.snapshot)
        .unwrap()
        .unwrap();
    let mut validator = LocatorValidator::new(folder.repository(), &manifest).unwrap();
    for evidence in &flow.evidence {
        assert!(
            validator
                .read(evidence.locator.as_code().unwrap())
                .is_some()
        );
    }
}

/// The request body reaches `console.log` inside a `.then` callback, not the
/// Prisma read the callback is chained to, so no flow to the read is claimed.
#[test]
#[ignore = "needs the real Opengrep binary in OPENGREP_BINARY"]
fn a_sink_inside_a_chained_callback_is_not_a_flow_to_the_orm_call() {
    let repository = tempfile::tempdir().unwrap();
    let root = repository.path();
    source(
        root,
        "package.json",
        r#"{"dependencies":{"@prisma/client":"*","next":"*"}}"#,
    );
    source(
        root,
        "prisma/schema.prisma",
        "model User {\n  id Int @id\n  email String\n}\n",
    );
    source(
        root,
        "lib/db.ts",
        "import { PrismaClient } from \"@prisma/client\";\nexport const prisma = new PrismaClient();\n",
    );
    source(
        root,
        "app/api/users/route.ts",
        "import { prisma } from \"../../../lib/db\";\nexport async function POST(req: Request) {\n  const body = await req.json();\n  const users = await prisma.user.findMany().then((rows) => {\n    console.log(body.email);\n    return rows;\n  });\n  return Response.json(users.length);\n}\n",
    );
    let (_platform, _folder, run) = analysed_with_opengrep(root);
    assert_eq!(run.coverage["opengrep"].status, "completed");
    let (flows, questions) = flow_results(&run);
    assert!(flows.is_empty(), "{flows:?}");
    assert_eq!(
        questions,
        BTreeSet::from([
            "flow:entry:app/api/users/route.ts#POST|entry:app/api/users/route.ts#POST/input$|sink:function:app/api/users/route.ts#POST/orm_site(prisma,User,read)#0 no_anchored_trace".to_owned()
        ])
    );
}

/// A Drizzle repository whose `POST` route runs `query`, with the request
/// body bound to `body`.
fn drizzle_route(root: &Path, query: &str) {
    source(
        root,
        "package.json",
        r#"{"dependencies":{"drizzle-orm":"*","next":"*"}}"#,
    );
    source(
        root,
        "lib/db.ts",
        "import { drizzle } from \"drizzle-orm/node-postgres\";\nimport { pgTable, text } from \"drizzle-orm/pg-core\";\nexport const users = pgTable(\"users\", { email: text(\"email\") });\nexport const db = drizzle(process.env.DATABASE_URL!, { schema: { users } });\n",
    );
    source(
        root,
        "app/api/users/route.ts",
        &format!(
            "import {{ db, users }} from \"../../../lib/db\";\nexport async function POST(req: Request) {{\n  const body = await req.json();\n  {query}\n  return Response.json({{}});\n}}\n"
        ),
    );
}

/// A value compared by an operator in a Drizzle `where` callback is sent to
/// the database as a query parameter, as a Prisma `where: { email }` field
/// is, so it is a flow to the read.
#[test]
#[ignore = "needs the real Opengrep binary in OPENGREP_BINARY"]
fn a_value_compared_in_a_where_callback_is_a_flow_to_the_orm_call() {
    let repository = tempfile::tempdir().unwrap();
    drizzle_route(
        repository.path(),
        "await db.query.users.findFirst({ where: (u, { eq }) => eq(u.email, body.email) });",
    );
    let (_platform, _folder, run) = analysed_with_opengrep(repository.path());
    assert_eq!(run.coverage["opengrep"].status, "completed");
    let (flows, _) = flow_results(&run);
    assert_eq!(
        flows,
        BTreeSet::from([
            "flow:entry:app/api/users/route.ts#POST|entry:app/api/users/route.ts#POST/input$|sink:function:app/api/users/route.ts#POST/orm_site(drizzle,users,read)#0 -> Entity(\"sink:function:app/api/users/route.ts#POST/orm_site(drizzle,users,read)#0\")".to_owned()
        ])
    );
}

/// The request body reaches only other code in the `where` callback (a
/// helper call, not an operator), so no flow to the read is claimed.
#[test]
#[ignore = "needs the real Opengrep binary in OPENGREP_BINARY"]
fn a_value_reaching_only_other_code_in_a_callback_is_not_a_flow_to_the_orm_call() {
    let repository = tempfile::tempdir().unwrap();
    drizzle_route(
        repository.path(),
        "await db.query.users.findFirst({ where: (u, { eq }) => { audit(body.secret); return eq(u.id, 1); } });\n  await db.query.users.findFirst({ where: (u) => audit(body.secret) });",
    );
    let route = repository.path().join("app/api/users/route.ts");
    let text = fs::read_to_string(&route).unwrap();
    fs::write(
        &route,
        format!("{text}function audit(value: unknown) {{\n  return value;\n}}\n"),
    )
    .unwrap();
    let (_platform, _folder, run) = analysed_with_opengrep(repository.path());
    assert_eq!(run.coverage["opengrep"].status, "completed");
    let (flows, questions) = flow_results(&run);
    assert!(flows.is_empty(), "{flows:?}");
    assert_eq!(questions.len(), 2, "{questions:?}");
}

/// A value passed as an object field to the Drizzle call, next to a callback,
/// still reaches it.
#[test]
#[ignore = "needs the real Opengrep binary in OPENGREP_BINARY"]
fn a_value_passed_as_a_field_beside_a_callback_is_a_flow_to_the_orm_call() {
    let repository = tempfile::tempdir().unwrap();
    drizzle_route(
        repository.path(),
        "await db.insert(users).values({ email: body.email }).onConflictDoUpdate({ target: users.email, set: { email: body.email }, where: () => undefined });",
    );
    let (_platform, _folder, run) = analysed_with_opengrep(repository.path());
    assert_eq!(run.coverage["opengrep"].status, "completed");
    let (flows, _) = flow_results(&run);
    assert_eq!(flows.len(), 1, "{flows:?} {:?}", run.questions);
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
                    origin.to_string(),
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
