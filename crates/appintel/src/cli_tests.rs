use super::*;
// The runs these tests read come from the export document.
use appintel_export::Run;
use std::collections::BTreeSet;

// SHA-256 of the fake release, computed independently with `shasum -a 256`.
const FAKE: Pin = Pin {
    name: "opengrep",
    version: "2.1.0",
    url: "http://127.0.0.1:9/unreachable",
    sha256: "745894b02effc59e56e01feb188f18578f350012d7305ac6b54027ae5a865dff",
};
// Commands other than init never download.
const OFFLINE: Pin = FAKE;

pub(crate) fn run(folder: &DataFolder, args: &[&str]) -> (ExitCode, String, String) {
    let command = Cli::parse_from(std::iter::once("appintel").chain(args.iter().copied())).command;
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let status = dispatch(command, folder, &OFFLINE, &mut stdout, &mut stderr);
    (
        status,
        String::from_utf8(stdout).unwrap(),
        String::from_utf8(stderr).unwrap(),
    )
}

#[test]
fn analysis_then_export_writes_the_recorded_run_as_json() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    crate::analysis::tests::application(repository.path());
    let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
    let (status, stdout, stderr) = run(&folder, &["analyze", "--deterministic-only"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    assert!(
        stdout.starts_with("Run run-") && stdout.contains("3 unknown; engine not_started."),
        "{stdout}"
    );
    let (status, json, stderr) = run(&folder, &["export"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    let document: appintel_export::Document = serde_json::from_str(&json).unwrap();
    assert_eq!(document.format, appintel_export::FORMAT);
    assert!(stdout.contains(&document.run.id));
    assert_eq!(document.run.questions.len(), 3);
}

fn assert_schema_fields(path: &str, source: &str, expected: &[(&str, &str)]) {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    crate::analysis::tests::source(
        repository.path(),
        "package.json",
        r#"{"dependencies":{"@prisma/client":"*","drizzle-orm":"*"}}"#,
    );
    crate::analysis::tests::source(repository.path(), path, source);
    let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
    let url = serve(b"#!/bin/sh\necho fake opengrep\n");
    let mut diagnostics = Vec::new();
    assert_eq!(
        dispatch(
            Command::Init,
            &folder,
            &Pin { url: &url, ..FAKE },
            &mut Vec::new(),
            &mut diagnostics,
        ),
        ExitCode::SUCCESS,
        "{}",
        String::from_utf8_lossy(&diagnostics),
    );
    let (status, _, stderr) = run(&folder, &["analyze", "--deterministic-only"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    let (status, json, stderr) = run(&folder, &["export"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    let document: appintel_export::Document = serde_json::from_str(&json).unwrap();
    let run = document.run;
    let field_key = |field| format!("data_field:{}/{field}", run.snapshot.repository);
    let fields: BTreeSet<_> = run
        .entities
        .iter()
        .filter(|(_, kind)| *kind == "data_field")
        .map(|(key, _)| key.clone())
        .collect();
    assert_eq!(
        fields,
        expected.iter().map(|(key, _)| field_key(key)).collect()
    );

    let manifest = BTreeMap::from([(
        path.into(),
        appintel_model::content_sha256(source.as_bytes()),
    )]);
    let mut validator =
        appintel_model::LocatorValidator::new(repository.path(), &manifest).unwrap();
    for (field, declaration) in expected {
        let key = field_key(field);
        let claims: Vec<_> = run
            .claims
            .iter()
            .filter(|claim| {
                claim.subject == key
                    || claim.target == appintel_store::ClaimTarget::Entity(key.clone())
            })
            .collect();
        let [claim] = claims.as_slice() else {
            panic!("expected one schema claim for {key}, got {claims:?}");
        };
        assert_eq!(claim.predicate, "data_field");
        assert_eq!(claim.subject, format!("file:{path}"));
        let [evidence] = claim.evidence.as_slice() else {
            panic!("expected one evidence item for {key}");
        };
        assert_eq!(evidence.locator.as_code().unwrap().path, path);
        assert_eq!(
            validator
                .read(evidence.locator.as_code().unwrap())
                .as_deref(),
            Some(*declaration)
        );
    }
}

#[test]
fn export_cites_prisma_model_fields() {
    assert_schema_fields(
        "prisma/schema.prisma",
        r#"// A schema with multiple declaration kinds.
datasource db {
  provider = "postgresql"
}
enum Role {
  MEMBER
}
model User {
  id Int @id
  // skipped String
  email String? @map("email_address")
  note String @default("a } in a string")
  @@index([email])
}
model Profile {
  id Int @id
}
"#,
        &[
            ("prisma/User/$.id", "id"),
            ("prisma/User/$.email", "email"),
            ("prisma/User/$.note", "note"),
            ("prisma/Profile/$.id", "id"),
        ],
    );
}

#[test]
fn export_cites_drizzle_table_columns() {
    assert_schema_fields(
        "db/schema.ts",
        r#"import { pgTable as table, text, integer, index } from "drizzle-orm/pg-core";

export const accounts = table("accounts", {
  id: integer().primaryKey(),
  email: text("email_address"),
  ["display.name"]: text(),
}, (columns) => ({ emailIndex: index().on(columns.email) }));

export const contacts = table("contacts", (types) => ({
  email: types.text(),
}));

function pgTable(name: string, columns: object) { return columns; }
export const fake = pgTable("fake", { secret: text() });
"#,
        &[
            ("drizzle/accounts/$.id", "id"),
            ("drizzle/accounts/$.email", "email"),
            (r#"drizzle/accounts/$["display.name"]"#, r#""display.name""#),
            ("drizzle/contacts/$.email", "email"),
        ],
    );
}

/// Decision 0010: analysis drives each extractor through the extractor
/// interface, and coverage carries one entry per extractor, under its name,
/// with the units it read and its declared support level per capability. The
/// expected levels are the declarations in
/// `extractors-and-language-coverage.md` section 3.
#[test]
fn export_lists_each_extractors_units_and_support_level_per_capability() {
    use serde_json::json;
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    crate::analysis::tests::application(repository.path());
    crate::analysis::tests::source(
        repository.path(),
        "compose.yaml",
        "services:\n  db:\n    image: postgres:16\n",
    );
    let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
    let (status, _, stderr) = run(&folder, &["analyze", "--deterministic-only"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    let (status, json, stderr) = run(&folder, &["export"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    let document: serde_json::Value = serde_json::from_str(&json).unwrap();
    let coverage = &document["run"]["coverage"];
    for (extractor, unit) in [
        ("package-json", "package.json"),
        ("docker-compose", "compose.yaml"),
    ] {
        assert_eq!(
            coverage[extractor]["units"]["parsed"],
            json!([unit]),
            "{extractor}"
        );
        assert_eq!(
            coverage[extractor]["support"]["configuration"]["level"], "partial",
            "{extractor}"
        );
        assert_eq!(coverage[extractor]["counts"]["reused"], 0, "{extractor}");
    }
    let typescript = &coverage["appintel-extractor-ts"];
    let parsed = typescript["units"]["parsed"].as_array().unwrap();
    assert!(parsed.contains(&json!("app/api/users/route.ts")));
    assert!(!parsed.contains(&json!("package.json")));
    let support = &typescript["support"];
    let levels: BTreeMap<&str, &str> = support
        .as_object()
        .expect("the extractor's coverage lists its support levels")
        .iter()
        .map(|(capability, level)| (capability.as_str(), level["level"].as_str().unwrap()))
        .collect();
    assert_eq!(
        levels,
        BTreeMap::from([
            ("entry_points", "partial"),
            ("data_model", "partial"),
            ("outbound_calls", "partial"),
            ("sinks", "partial"),
            ("configuration", "partial"),
            ("dataflow_confirmation", "unsupported"),
        ])
    );
    // A partial level names its gaps.
    for capability in [
        "entry_points",
        "data_model",
        "outbound_calls",
        "sinks",
        "configuration",
    ] {
        let gaps = support[capability]["gaps"].as_array().unwrap();
        assert!(!gaps.is_empty(), "{capability} names no gap");
    }
}

/// The structural index (model section 5, #127): analysis keeps the
/// extractor's definitions, imports and calls for the snapshot, queryable by
/// symbol, by file, callers and callees; the export carries none of it.
#[test]
fn analysis_indexes_the_snapshot_and_the_export_carries_no_index_rows() {
    use appintel_model::FunctionKey;
    use appintel_store::{IndexEntry, IndexOf, KnowledgeStore};
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    crate::analysis::tests::application(repository.path());
    crate::analysis::tests::source(
        repository.path(),
        "lib/unused.ts",
        "export function neverCalled() {\n  return 1;\n}\n",
    );
    let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
    let (status, _, stderr) = run(&folder, &["analyze", "--deterministic-only"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    let (status, json, stderr) = run(&folder, &["export"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    let document: appintel_export::Document = serde_json::from_str(&json).unwrap();
    let snapshot = &document.run.snapshot;
    let store = SqliteStore::open(folder.path().unwrap()).unwrap();
    let input_set = input_set(&store, &document.run.id);
    let index = IndexOf {
        snapshot,
        input_set: &input_set,
    };
    let function = |path: &str, symbol: &str| FunctionKey {
        repo: snapshot.repository.clone(),
        path: path.into(),
        symbol: symbol.into(),
    };
    let place = |entry: &IndexEntry| match entry {
        IndexEntry::Definition { at, .. }
        | IndexEntry::Import { at, .. }
        | IndexEntry::Call { at, .. } => format!("{}:{}", at.path, at.sl),
    };

    let defined = store.index_symbol(index, "saveUser").unwrap();
    assert!(
        matches!(&defined[..], [IndexEntry::Definition { kind, .. }] if kind == "function"),
        "{defined:?}"
    );
    assert_eq!(place(&defined[0]), "lib/users.ts:2");

    let callers = store
        .callers(index, &function("lib/users.ts", "saveUser"))
        .unwrap();
    assert!(
        matches!(&callers[..], [IndexEntry::Call { scope: Some(scope), .. }] if scope == "POST"),
        "{callers:?}"
    );
    assert_eq!(place(&callers[0]), "app/api/users/route.ts:5");

    let callees = store
        .callees(index, &function("app/api/users/route.ts", "POST"))
        .unwrap();
    assert!(
        callees.iter().any(|entry| matches!(entry,
            IndexEntry::Call { target, .. } if target == "repo:lib/users.ts#saveUser")),
        "{callees:?}"
    );

    let route = store.index_file(index, "app/api/users/route.ts").unwrap();
    assert!(
        route.iter().any(|entry| matches!(entry,
            IndexEntry::Import { scope: None, target, .. } if target == "repo:lib/users.ts#saveUser")),
        "{route:?}"
    );
    assert_eq!(
        store.index_file(index, "lib/unused.ts").unwrap().len(),
        1,
        "the unused file defines one function"
    );
    // A definition is index-only: it is no claim, entity or text of the export.
    assert!(!json.contains("neverCalled"), "{json}");
    assert!(!json.contains("definition"), "{json}");
}

/// The M1 fixture's export, with the run's id, start time and local
/// repository path replaced, as recorded when M1 merged. M2 changes to the
/// stored shape must leave it as it is until a producer changes it on
/// purpose; then rerun with `APPINTEL_BLESS=1` and review the difference.
#[test]
fn the_m1_fixture_export_is_unchanged() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    crate::analysis::tests::application(repository.path());
    let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
    let (status, _, stderr) = run(&folder, &["analyze", "--deterministic-only"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    let (status, json, stderr) = run(&folder, &["export"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    let document: appintel_export::Document = serde_json::from_str(&json).unwrap();
    let repository_key = serde_json::to_string(&document.run.snapshot.repository).unwrap();
    let mut export: serde_json::Value =
        serde_json::from_str(&json.replace(repository_key.trim_matches('"'), "@REPOSITORY@"))
            .unwrap();
    export["run"]["id"] = "@RUN@".into();
    export["run"]["started_at"] = "@STARTED@".into();
    // The basis id hashes the repository key, which names the temporary folder.
    export["evaluation"]["basis_id"] = "@BASIS@".into();
    // Both hash source code at build time, so any code change changes them.
    export["evaluation"]["basis"]["pack_version"] = "@PACK_VERSION@".into();
    export["evaluation"]["basis"]["evaluation_code"] = "@EVALUATION_CODE@".into();
    let actual = serde_json::to_string_pretty(&export).unwrap() + "\n";

    let golden =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/m1-application-export.json");
    if std::env::var_os("APPINTEL_BLESS").is_some() {
        std::fs::create_dir_all(golden.parent().unwrap()).unwrap();
        std::fs::write(&golden, &actual).unwrap();
    }
    let expected = std::fs::read_to_string(&golden).unwrap();
    assert!(
        actual == expected,
        "export changed; rerun with APPINTEL_BLESS=1 and review:\n{actual}"
    );
}

/// An export written before evidence locators had variants still reads: its
/// locators are code locators and its origins static observations.
#[test]
fn the_recorded_m1_export_reads_with_code_locators() {
    let golden =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/m1-application-export.json");
    let document: appintel_export::Document =
        serde_json::from_str(&std::fs::read_to_string(golden).unwrap()).unwrap();
    let evidence: Vec<_> = (document.run.claims.iter())
        .flat_map(|claim| &claim.evidence)
        .collect();
    assert!(!evidence.is_empty());
    for item in evidence {
        assert_eq!(item.origin, appintel_model::Origin::StaticObservation);
        assert!(item.locator.as_code().is_some(), "{item:?}");
    }
}

#[test]
fn extraction_is_reused_only_when_the_configuration_is_unchanged() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    crate::analysis::tests::source(repository.path(), "config.ts", "export const x = 1;\n");
    let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
    let url = serve(b"#!/bin/sh\necho fake opengrep\n");
    let pin = Pin { url: &url, ..FAKE };
    let mut diagnostics = Vec::new();
    assert_eq!(
        dispatch(
            Command::Init,
            &folder,
            &pin,
            &mut Vec::new(),
            &mut diagnostics
        ),
        ExitCode::SUCCESS,
        "{}",
        String::from_utf8_lossy(&diagnostics),
    );
    let analyze_and_export = |options: &[&str]| {
        let mut args = vec!["analyze", "--deterministic-only"];
        args.extend_from_slice(options);
        let (status, _, stderr) = run(&folder, &args);
        assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
        let (status, json, stderr) = run(&folder, &["export"]);
        assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
        serde_json::from_str::<appintel_export::Document>(&json)
            .unwrap()
            .run
    };

    let first = analyze_and_export(&[]);
    let unchanged = analyze_and_export(&[]);
    let changed = analyze_and_export(&["--exclude", r"^config\.ts$"]);
    let repeated = analyze_and_export(&["--exclude", r"^config\.ts$"]);
    let reused = |run: &Run| run.coverage["appintel-extractor-ts"].counts["reused"];
    assert_eq!(reused(&first), 0);
    assert_eq!(reused(&unchanged), 1);
    assert_eq!(reused(&changed), 0);
    assert_eq!(reused(&repeated), 1);
    assert!(first.coverage["appintel-extractor-ts"].units["parsed"].contains("config.ts"));
    assert!(changed.coverage["appintel-extractor-ts"].units["excluded"].contains("config.ts"));
    assert_eq!(first.snapshot.revision, changed.snapshot.revision);
    assert_ne!(first.analyser_fingerprint, changed.analyser_fingerprint);
    assert_eq!(changed.analyser_fingerprint, repeated.analyser_fingerprint);
}

/// The analysis scope binds every extractor, not only TypeScript (#165,
/// D3): an out-of-scope Compose file yields no datastore and is excluded.
#[test]
fn the_analysis_scope_binds_the_artifact_extractors_too() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    crate::analysis::tests::application(repository.path());
    crate::analysis::tests::source(
        repository.path(),
        "ops/compose.yaml",
        "services:\n  db:\n    image: postgres:16\n",
    );
    let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
    let analyze = |extra: &[&str]| {
        let mut args = vec!["analyze", "--deterministic-only"];
        args.extend_from_slice(extra);
        let (status, _, stderr) = run(&folder, &args);
        assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
        let (status, json, stderr) = run(&folder, &["export"]);
        assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
        serde_json::from_str::<appintel_export::Document>(&json)
            .unwrap()
            .run
    };
    let datastores = |run: &Run| run.entities.values().filter(|k| *k == "datastore").count();
    let inside = analyze(&[]);
    assert_eq!(datastores(&inside), 1);
    let outside = analyze(&["--exclude", "^ops/"]);
    assert_eq!(datastores(&outside), 0);
    assert!(outside.coverage["docker-compose"].units["excluded"].contains("ops/compose.yaml"));
    assert!(outside.coverage["scope"].units["not_examined"].contains("ops/compose.yaml"));
}

#[test]
fn analysis_without_the_deterministic_flag_is_refused() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
    let (status, stdout, stderr) = run(&folder, &["analyze"]);
    assert_eq!(status, ExitCode::FAILURE);
    assert!(stdout.is_empty());
    assert!(stderr.contains("use --deterministic-only"), "{stderr}");
}

#[test]
fn export_before_any_analysis_fails_without_output() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
    let (status, stdout, stderr) = run(&folder, &["export"]);
    assert_eq!(status, ExitCode::FAILURE);
    assert!(stdout.is_empty());
    assert!(
        stderr.contains("error: export: no analysis recorded"),
        "{stderr}"
    );
}

/// Secret-shaped canaries, split so no full key literal sits in the source
/// (hosting push protection rejects one); the analysed fixture gets the whole value.
const STRIPE_CANARY: &str = concat!("sk_", "live_51CanaryRoutePathAbc123XyZ9");
const GITHUB_CANARY: &str = concat!("gh", "p_CanaryUrlTemplate0123456789abcdefXYZ");

/// Security test 5: planted secrets, a key file, a `.env`, a personal-data
/// dump and a request body in code never reach the store (its cache included)
/// or an export, and the masked files appear in coverage without being read.
/// Since #122, neither does the repository's absolute path. Since #125, a
/// secret in a route path (a fact key), a secret in a URL template (an
/// attribute) and a personal value in a literal are redacted, and each
/// redaction is exported as a claim naming its kind and site, never its value.
#[test]
fn security_5_canaries_never_reach_the_store_or_an_export() {
    use appintel_store::ClaimTarget;
    use std::collections::BTreeSet;
    const CANARIES: [&str; 9] = [
        "CANARY-ENV-7f3a9c",
        "CANARY-PEM-51be02",
        "CANARY-URL-TOKEN-0d4e",
        "canary-person@example.test",
        "CANARY-DUMP-PHONE-555",
        "CANARY-LITERAL-SECRET-9a1",
        STRIPE_CANARY,
        GITHUB_CANARY,
        "jane.canary@example.org",
    ];
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let root = repository.path();
    crate::analysis::tests::application(root);
    let write = |path: &str, text: &str| crate::analysis::tests::source(root, path, text);
    write(".env", "NEWSLETTER_KEY=CANARY-ENV-7f3a9c\n");
    write(
        "src/.env.local.ts",
        "export const k = \"CANARY-ENV-7f3a9c\";\n",
    );
    write(
        "certs/server.pem",
        "-----BEGIN PRIVATE KEY-----\nCANARY-PEM-51be02\n-----END PRIVATE KEY-----\n",
    );
    write(
        "data/users.json",
        r#"[{"email":"canary-person@example.test","phone":"CANARY-DUMP-PHONE-555"}]"#,
    );
    write(
        "app/api/signup/route.ts",
        r#"const API_SECRET = "CANARY-LITERAL-SECRET-9a1";
export async function POST(req: Request) {
  const body = await req.json();
  await fetch("https://api.example.test/v1/users?token=CANARY-URL-TOKEN-0d4e", {
    method: "POST",
    headers: { authorization: API_SECRET },
    body: JSON.stringify({ email: "canary-person@example.test", name: body.name }),
  });
  return Response.json({});
}
"#,
    );
    write(
        "package.json",
        r#"{"dependencies":{"@prisma/client":"*","axios":"*","express":"*","next":"*"}}"#,
    );
    write(
        "server/hooks.ts",
        &format!(
            r#"import express from "express";
import axios from "axios";
const app = express();
app.post("/hooks/{STRIPE_CANARY}", async (req, res) => {{
  await fetch(`https://api.example.test/repos?access_token={GITHUB_CANARY}`);
  await axios.get("https://api.example.test/users/jane.canary@example.org/profile");
  res.send("ok");
}});
"#
        ),
    );
    let folder = DataFolder::open_in(platform.path(), root).unwrap();
    let (status, _, stderr) = run(&folder, &["analyze", "--deterministic-only"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    let (status, json, stderr) = run(&folder, &["export"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    // Since #177, the evaluation document too.
    let (status, eval, stderr) = run(&folder, &["export", "--format", "appintel-eval/1"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");

    let mut store = Vec::new();
    for entry in std::fs::read_dir(folder.path().unwrap()).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file() {
            store.extend(std::fs::read(path).unwrap());
        }
    }
    let store = String::from_utf8_lossy(&store);
    // Positive control: the store and the export describe the planted routes,
    // the route path with its secret replaced.
    for persisted in [&*store, &json, &eval] {
        assert!(persisted.contains("app/api/signup/route.ts"));
        assert!(persisted.contains("/hooks/<redacted:stripe-access-token>"));
    }
    // Locators and hashes only: no source text reaches the eval document.
    for source in ["API_SECRET", "JSON.stringify", "req.json()", "res.send"] {
        assert!(!eval.contains(source), "{source} exported");
    }
    let persisted = format!("{store}{json}{eval}");
    for canary in CANARIES {
        assert!(!persisted.contains(canary), "{canary} persisted");
    }
    // Repository-relative paths only: the identity is the natural key.
    for path in [root.to_path_buf(), root.canonicalize().unwrap()] {
        let path = path.to_str().unwrap();
        assert!(!persisted.contains(path), "{path} persisted");
    }
    let document: appintel_export::Document = serde_json::from_str(&json).unwrap();
    let masked = &document.run.coverage["snapshot"].units["masked"];
    for path in [".env", "src/.env.local.ts", "certs/server.pem"] {
        assert!(masked.contains(path), "{path}: {masked:?}");
    }
    assert!(document.run.coverage["opengrep"].units["not_scanned"].contains("src/.env.local.ts"));

    // Each redaction is a claim on its file: its kind and the site of the
    // fact it was found in, never the value.
    let redactions: BTreeSet<(String, String)> = document
        .run
        .claims
        .iter()
        .filter(|claim| claim.predicate == "redaction")
        .flat_map(|claim| {
            let ClaimTarget::Value(kind) = &claim.target else {
                panic!("{claim:?}")
            };
            claim.evidence.iter().map(|e| {
                (
                    kind.clone(),
                    format!(
                        "{}:{}",
                        e.locator.as_code().unwrap().path,
                        e.locator.as_code().unwrap().sl
                    ),
                )
            })
        })
        .collect();
    let expected: BTreeSet<(String, String)> = [
        (r#"{"kind":"stripe-access-token"}"#, "server/hooks.ts:4"),
        (r#"{"kind":"github-pat"}"#, "server/hooks.ts:5"),
        (r#"{"kind":"email"}"#, "server/hooks.ts:6"),
    ]
    .into_iter()
    .map(|(kind, at)| (kind.to_owned(), at.to_owned()))
    .collect();
    assert_eq!(redactions, expected);
    assert_eq!(document.run.coverage["redaction"].counts["redacted"], 3);
    assert!(
        document.run.coverage["redaction"]
            .detail
            .starts_with("best-effort"),
        "{:?}",
        document.run.coverage["redaction"]
    );
}

/// A run that reuses its kept extraction still fills the structural index:
/// the cache keeps the definitions (#127).
#[test]
fn a_reused_extraction_rebuilds_the_structural_index() {
    use appintel_store::KnowledgeStore;
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    crate::analysis::tests::application(repository.path());
    let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
    for _ in 0..2 {
        let (status, _, stderr) = run(&folder, &["analyze", "--deterministic-only"]);
        assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    }
    let (status, json, stderr) = run(&folder, &["export"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    let document: appintel_export::Document = serde_json::from_str(&json).unwrap();
    assert_eq!(
        document.run.coverage["appintel-extractor-ts"].counts["reused"],
        1
    );
    let store = SqliteStore::open(folder.path().unwrap()).unwrap();
    let input_set = input_set(&store, &document.run.id);
    let index = appintel_store::IndexOf {
        snapshot: &document.run.snapshot,
        input_set: &input_set,
    };
    assert_eq!(store.index_symbol(index, "saveUser").unwrap().len(), 1);
}

/// The structural index holds only redacted extractor output (#127, threat
/// model section 6): a secret passed as a call argument, or quoted in a URL
/// that is imported or fetched, is absent from every index entry and from the
/// store's files.
#[test]
fn secrets_in_call_arguments_and_urls_never_reach_the_structural_index() {
    use appintel_store::{IndexEntry, KnowledgeStore};
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let root = repository.path();
    let write = |path: &str, text: &str| crate::analysis::tests::source(root, path, text);
    write(
        "package.json",
        r#"{"dependencies":{"next":"*","@vendor/sdk":"*"}}"#,
    );
    write(
        "lib/pay.ts",
        "export function charge(key: string) {\n  return key;\n}\n",
    );
    write(
        "app/api/pay/route.ts",
        &format!(
            r#"import {{ charge }} from "../../../lib/pay";
import {{ refund }} from "@vendor/sdk/keys/{STRIPE_CANARY}";
export async function POST() {{
  charge("{STRIPE_CANARY}");
  await import("https://cdn.example.test/sdk.js?access_token={GITHUB_CANARY}");
  await fetch("https://api.example.test/v1/charges?key={STRIPE_CANARY}");
  return Response.json({{}});
}}
"#
        ),
    );
    let folder = DataFolder::open_in(platform.path(), root).unwrap();
    let (status, _, stderr) = run(&folder, &["analyze", "--deterministic-only"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    let (status, json, stderr) = run(&folder, &["export"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    let document: appintel_export::Document = serde_json::from_str(&json).unwrap();
    let store = SqliteStore::open(folder.path().unwrap()).unwrap();
    let input_set = input_set(&store, &document.run.id);
    let index = appintel_store::IndexOf {
        snapshot: &document.run.snapshot,
        input_set: &input_set,
    };
    let route = store.index_file(index, "app/api/pay/route.ts").unwrap();
    // Positive control: the call with the secret argument is indexed, the
    // URL import is indexed without its URL (the extractor resolves no URL),
    // and a package specifier keeps its name with the secret replaced.
    assert!(
        route.iter().any(|entry| matches!(entry,
            IndexEntry::Call { scope: Some(scope), target, at }
                if scope == "POST" && target == "repo:lib/pay.ts#charge" && at.sl == 4)),
        "{route:?}"
    );
    assert!(
        route.iter().any(|entry| matches!(entry,
            IndexEntry::Import { scope: Some(scope), target, at }
                if scope == "POST" && target == "unresolved" && at.sl == 5)),
        "{route:?}"
    );
    assert!(
        route.iter().any(|entry| matches!(entry,
            IndexEntry::Import { scope: None, target, .. }
                if target == "ext:@vendor/sdk/keys/<redacted:stripe-access-token>")),
        "{route:?}"
    );
    let mut persisted = format!("{route:?}");
    for entry in std::fs::read_dir(folder.path().unwrap()).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file() {
            persisted.push_str(&String::from_utf8_lossy(&std::fs::read(path).unwrap()));
        }
    }
    for canary in [STRIPE_CANARY, GITHUB_CANARY] {
        assert!(!persisted.contains(canary), "{canary} persisted");
    }
}

/// Personal values in a fact key are redacted only when they pass their
/// check: a card number its Luhn digit, an IBAN its mod-97 checksum.
#[test]
fn route_paths_keep_numbers_that_fail_the_personal_value_checks() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let write =
        |path: &str, text: &str| crate::analysis::tests::source(repository.path(), path, text);
    write("package.json", r#"{"dependencies":{"express":"*"}}"#);
    write(
        "server.ts",
        r#"import express from "express";
const app = express();
const ok = (req, res) => res.send("ok");
app.get("/cards/4111111111111111", ok);
app.get("/orders/4111111111111112", ok);
app.get("/iban/DE89370400440532013000", ok);
app.get("/iban/DE00370400440532013000", ok);
app.get("/call/+44-20-7946-0958", ok);
"#,
    );
    let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
    let (status, _, stderr) = run(&folder, &["analyze", "--deterministic-only"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    let (status, json, stderr) = run(&folder, &["export"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    let document: appintel_export::Document = serde_json::from_str(&json).unwrap();
    let mut paths: Vec<String> = document
        .run
        .claims
        .iter()
        .filter(|claim| claim.predicate == "route_handler")
        .map(|claim| {
            let appintel_store::ClaimTarget::Value(key) = &claim.target else {
                panic!("{claim:?}")
            };
            serde_json::from_str::<serde_json::Value>(key).unwrap()["path"]
                .as_str()
                .unwrap()
                .to_owned()
        })
        .collect();
    paths.sort();
    assert_eq!(
        paths,
        [
            "/call/<redacted:phone>",
            "/cards/<redacted:card_number>",
            "/iban/<redacted:iban>",
            "/iban/DE00370400440532013000",
            "/orders/4111111111111112",
        ]
    );
}

#[test]
fn analysis_reports_each_ignored_repository_grant_without_echoing_its_value() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    std::fs::write(
        repository.path().join(".appintel.toml"),
        r#"
egress_provider = "private-canary"
allow_unsandboxed_engine = true
approved_context_hash = "private-canary"
approved_decision_hashes = ["private-canary"]
"#,
    )
    .unwrap();
    let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
    let command = Cli::parse_from(["appintel", "analyze", "--deterministic-only"]).command;
    let mut stderr = Vec::new();
    dispatch(command, &folder, &OFFLINE, &mut Vec::new(), &mut stderr);
    let stderr = String::from_utf8(stderr).unwrap();
    for key in [
        "egress_provider",
        "allow_unsandboxed_engine",
        "approved_context_hash",
        "approved_decision_hashes",
    ] {
        assert!(
            stderr.contains(&format!("ignored repository setting {key}")),
            "{stderr}"
        );
    }
    assert!(!stderr.contains("private-canary"));
}

#[test]
fn init_from_a_subdirectory_refuses_a_store_anywhere_in_its_repository() {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir(home.path().join(".git")).unwrap();
    let nested = home.path().join("src");
    std::fs::create_dir(&nested).unwrap();
    let repository = repository_root(&nested).unwrap();
    let platform = home.path().join("Library/Application Support");
    let error = DataFolder::open_in(&platform, &repository).unwrap_err();
    assert!(error.to_string().contains("inside analysed repository"));
    assert!(!home.path().join("Library").exists());
}

/// Serve one fake release on a local port; tests never reach the real network.
fn serve(body: &'static [u8]) -> String {
    use std::io::Read;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/opengrep", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = Vec::new();
        let mut byte = [0];
        while !request.ends_with(b"\r\n\r\n") && stream.read(&mut byte).unwrap_or(0) == 1 {
            request.push(byte[0]);
        }
        let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len());
        stream.write_all(head.as_bytes()).unwrap();
        stream.write_all(body).unwrap();
    });
    url
}

#[test]
fn init_installs_pinned_opengrep_and_reports_its_verified_version() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
    let url = serve(b"#!/bin/sh\necho fake opengrep\n");
    let pin = Pin { url: &url, ..FAKE };
    let command = Cli::parse_from(["appintel", "init"]).command;
    let mut stdout = Vec::new();
    let status = dispatch(command, &folder, &pin, &mut stdout, &mut Vec::new());
    assert_eq!(status, ExitCode::SUCCESS);
    assert_eq!(
        String::from_utf8(stdout).unwrap(),
        "AppIntel data folder ready.\n\
         opengrep 2.1.0 verified (sha256 745894b02effc59e56e01feb188f18578f350012d7305ac6b54027ae5a865dff)\n"
    );
    assert!(platform.path().join("appintel/.appintel-data").is_file());
    assert!(folder.path().unwrap().join("knowledge.sqlite3").is_file());
    assert!(folder.verified_tool(&OFFLINE).is_ok());
}

#[test]
fn init_fails_when_the_download_does_not_match_its_pin() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
    let url = serve(b"#!/bin/sh\necho evil opengrep\n");
    let pin = Pin { url: &url, ..FAKE };
    let command = Cli::parse_from(["appintel", "init"]).command;
    let mut stderr = Vec::new();
    let status = dispatch(command, &folder, &pin, &mut Vec::new(), &mut stderr);
    assert_eq!(status, ExitCode::FAILURE);
    let stderr = String::from_utf8(stderr).unwrap();
    assert!(
        stderr.contains("error: init: opengrep 2.1.0 checksum mismatch"),
        "{stderr}"
    );
}

/// One exit-check run on a corpus repository through the CLI seam: `init`
/// installs the real Opengrep from a local server under the compiled pin
/// hash (so the verification is the production one), then analyze, export,
/// and a second analyze and export on the unchanged repository.
struct ExitRun {
    first: appintel_export::Document,
    second: appintel_export::Document,
    summaries: [String; 2],
    /// init, first analyze, export, second analyze.
    timings: [std::time::Duration; 4],
    evidence_records: usize,
}

/// Run the exit check on `root`, asserting that every claim has evidence
/// whose locator reads back, that the export carries no local path, and that
/// the second run reuses every extraction and engine result with identical
/// claims and questions.
fn exit_run(opengrep: &'static [u8], root: &Path) -> ExitRun {
    let platform = tempfile::tempdir().unwrap();
    let folder = DataFolder::open_in(platform.path(), root).unwrap();
    exit_run_in(&folder, opengrep, &[], &|_| ())
}

/// [`exit_run`] in `folder`, with `setup` run after `init` and before the
/// first analyze (M3 approves a declarations file there), and both analyses
/// limited to the scope `excludes` leaves. Every locator
/// reads back: the run's code and catalogue evidence, and the declaration
/// and document evidence of the evaluated declarations. The second run also
/// reuses the evaluation and gives identical results.
fn exit_run_in(
    folder: &DataFolder,
    opengrep: &'static [u8],
    excludes: &[String],
    setup: &dyn Fn(&DataFolder),
) -> ExitRun {
    use appintel_model::EvidenceLocator;
    use appintel_store::KnowledgeStore;
    use std::time::Instant;

    let root = folder.repository();
    let url = serve(opengrep);
    let pin = Pin {
        url: &url,
        ..appintel_runtime::OPENGREP
    };
    let timed = |args: &[&str], pin: &Pin| {
        let command =
            Cli::parse_from(std::iter::once("appintel").chain(args.iter().copied())).command;
        let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
        let started = Instant::now();
        let status = dispatch(command, folder, pin, &mut stdout, &mut stderr);
        let elapsed = started.elapsed();
        let stderr = String::from_utf8(stderr).unwrap();
        assert_eq!(status, ExitCode::SUCCESS, "{args:?}: {stderr}");
        (String::from_utf8(stdout).unwrap(), elapsed)
    };

    let (init, init_time) = timed(&["init"], &pin);
    assert!(init.contains("opengrep 2.1.0 verified"), "{init}");
    setup(folder);
    let mut analyze = vec!["analyze", "--deterministic-only"];
    for pattern in excludes {
        analyze.extend(["--exclude", pattern.as_str()]);
    }
    let (first_summary, first_time) = timed(&analyze, &OFFLINE);
    let (json, export_time) = timed(&["export"], &OFFLINE);
    for path in [root.to_path_buf(), root.canonicalize().unwrap()] {
        let path = path.to_str().unwrap();
        assert!(!json.contains(path), "export contains {path}");
    }
    let first: appintel_export::Document = serde_json::from_str(&json).unwrap();
    let (second_summary, second_time) = timed(&analyze, &OFFLINE);
    let second: appintel_export::Document =
        serde_json::from_str(&timed(&["export"], &OFFLINE).0).unwrap();

    // Every claim has evidence whose locator reads back.
    let run = &first.run;
    let store = SqliteStore::open(folder.path().unwrap()).unwrap();
    let manifest = store.manifest(&run.snapshot).unwrap().unwrap();
    let mut validator =
        appintel_model::LocatorValidator::new(folder.repository(), &manifest).unwrap();
    let catalogue = appintel_pack::Catalogue::embedded();
    let repository = &run.snapshot.repository;
    let mut evidence_records = 0;
    for claim in run.claims.iter().chain(&first.evaluation.declarations) {
        assert!(!claim.evidence.is_empty(), "no evidence: {claim:?}");
        let mut item = None;
        for evidence in &claim.evidence {
            let read = match &evidence.locator {
                EvidenceLocator::Code(locator) => validator.read(locator).is_some(),
                EvidenceLocator::Catalogue(locator) => catalogue.read_back(locator).is_ok(),
                EvidenceLocator::Declaration(locator) => {
                    let manifest = store
                        .context_manifest(repository, &locator.context_version)
                        .unwrap();
                    let content = store
                        .declaration_item(repository, &locator.item_hash)
                        .unwrap();
                    let text = locator.read_back(manifest.as_deref(), content.as_deref());
                    item = text
                        .ok()
                        .map(|text| serde_json::from_str::<serde_json::Value>(&text).unwrap());
                    item.is_some()
                }
                // A supplied document is found by the path its declaration
                // item records (absolute in the exit check's copy).
                EvidenceLocator::Document(locator) => {
                    let item = item.as_ref().expect("the declaration evidence comes first");
                    let bytes = std::fs::read(item["item"]["path"].as_str().unwrap()).unwrap();
                    locator.read_back(Some(&bytes)).is_ok()
                }
            };
            assert!(read, "locator does not read back: {:?}", evidence.locator);
            evidence_records += 1;
        }
    }

    // The second run reuses everything and finds the same claims.
    let count = |run: &Run, component: &str, name: &str| {
        run.coverage
            .get(component)
            .and_then(|coverage| coverage.counts.get(name).copied())
            .unwrap_or(0)
    };
    // Extractors are the components that declare support levels.
    for (component, coverage) in &second.run.coverage {
        if !coverage.support.is_empty() {
            assert_eq!(count(&second.run, component, "reused"), 1, "{component}");
        }
    }
    assert_eq!(count(&second.run, "opengrep", "asked"), 0);
    let candidates = count(&second.run, "candidates", "candidates");
    assert_eq!(count(&second.run, "opengrep", "reused"), candidates);
    assert_eq!(second.run.claims, run.claims);
    assert_eq!(second.run.questions, run.questions);
    assert!(second_summary.contains("(reused)"), "{second_summary}");
    assert_eq!(second.evaluation, first.evaluation);
    ExitRun {
        first,
        second,
        summaries: [first_summary, second_summary],
        timings: [init_time, first_time, export_time, second_time],
        evidence_records,
    }
}

/// M1 exit check on the development corpus (conditions 3 and 4, plus init and
/// export through the CLI seam). Run through `scripts/m1-exit-check.sh`, or
/// `OPENGREP_BINARY=… CODU_ROOT=… cargo test --release -p appintel m1_exit_check -- --ignored --nocapture`.
#[test]
#[ignore = "needs OPENGREP_BINARY and a codu checkout in CODU_ROOT"]
fn m1_exit_check_on_codu() {
    use std::collections::BTreeMap;

    let binary = std::env::var_os("OPENGREP_BINARY").expect("OPENGREP_BINARY is set");
    let root = std::env::var_os("CODU_ROOT").expect("CODU_ROOT is set");
    let opengrep = Box::leak(std::fs::read(binary).unwrap().into_boxed_slice());
    let ExitRun {
        first,
        second,
        summaries: [first_summary, second_summary],
        timings: [init_time, first_time, export_time, second_time],
        evidence_records,
    } = exit_run(opengrep, Path::new(&root));
    let run = &first.run;
    let mut by_type = BTreeMap::<(&str, &str), usize>::new();
    for claim in &run.claims {
        *by_type
            .entry((&claim.predicate, &claim.standing))
            .or_default() += 1;
    }
    println!(
        "[exit-check] init {init_time:?}; first analyze {first_time:?}; export {export_time:?}; second analyze {second_time:?}"
    );
    println!("[exit-check] first: {first_summary}");
    println!("[exit-check] second: {second_summary}");
    println!(
        "[exit-check] claims {} with {evidence_records} evidence records, all locators read back; claims by (predicate, standing) {by_type:?}",
        run.claims.len()
    );
    println!(
        "[exit-check] candidates {}; observed {}; unknown {}",
        run.coverage["candidates"].counts["candidates"],
        run.claims
            .iter()
            .filter(|c| c.predicate == "data_reaches")
            .count(),
        run.questions.len()
    );
    for (component, coverage) in &run.coverage {
        let units: BTreeMap<&String, usize> = coverage
            .units
            .iter()
            .map(|(status, paths)| (status, paths.len()))
            .collect();
        println!(
            "[exit-check] coverage {component}: {} {:?} units {units:?} counts {:?}",
            coverage.status, coverage.detail, coverage.counts
        );
    }
    println!(
        "[exit-check] second run coverage counts: extractor {:?}, opengrep {:?}",
        second.run.coverage["appintel-extractor-ts"].counts, second.run.coverage["opengrep"].counts
    );
}

/// The fact classes whose claims M3's five requirements read directly
/// (#110, Solution). `call_edge` and `import_resolution` reach M3 only through
/// flow candidates, and `env_key` and `redaction` not at all.
const M3_CLASSES: [&str; 12] = [
    "route_handler",
    "server_action",
    "orm_site",
    "outbound_call",
    "access_guard",
    "middleware",
    "log_sink",
    "data_field",
    "datasource",
    "compose_service",
    "workspace_package",
    "package_dependency",
];

/// Fields, sites and claims, and the fields by key field name.
type Unresolved = ([usize; 3], std::collections::BTreeMap<String, usize>);

/// `unresolved` key fields that change claims, per fact class: for every
/// claim whose value is a fact's key (the claim key `add_facts` builds), each
/// key field whose value is `unresolved`, counted once per evidence site,
/// since each site is one fact with that key. A filled field would change
/// that site's claim: its key, or a value target into an entity target.
/// Per class: fields, sites and claims, and the fields by key field name.
fn unresolved_fields(run: &Run) -> std::collections::BTreeMap<String, Unresolved> {
    let mut out = std::collections::BTreeMap::<String, Unresolved>::new();
    for claim in &run.claims {
        let appintel_store::ClaimTarget::Value(value) = &claim.target else {
            continue;
        };
        let Ok(serde_json::Value::Object(key)) = serde_json::from_str(value) else {
            continue;
        };
        let unresolved = |v: &serde_json::Value| usize::from(v == "unresolved");
        let sites = claim.evidence.len();
        let mut fields = 0;
        for (name, v) in &key {
            let n = match v {
                serde_json::Value::Array(items) => items.iter().map(unresolved).sum(),
                v => unresolved(v),
            };
            if n > 0 {
                fields += n;
                let (_, by_field) = out.entry(claim.predicate.clone()).or_default();
                *by_field.entry(name.clone()).or_default() += n * sites;
            }
        }
        if fields > 0 {
            let (counts, _) = out.entry(claim.predicate.clone()).or_default();
            counts[0] += fields * sites;
            counts[1] += sites;
            counts[2] += 1;
        }
    }
    out
}

/// M2 exit check (#135): the M1 exit run on each development-corpus
/// repository, with the report's numbers written as JSON. Run through
/// `scripts/m2-exit-check.sh`, or `OPENGREP_BINARY=… CORPUS_DIR=…
/// M2_EXIT_SUMMARY=… cargo test --release -p appintel m2_exit_check -- --ignored --nocapture`.
#[test]
#[ignore = "needs OPENGREP_BINARY, the development corpus in CORPUS_DIR and M2_EXIT_SUMMARY"]
fn m2_exit_check_on_the_development_corpus() {
    use serde_json::{Value, json};
    use std::collections::BTreeMap;

    let binary = std::env::var_os("OPENGREP_BINARY").expect("OPENGREP_BINARY is set");
    let corpus = std::env::var_os("CORPUS_DIR").expect("CORPUS_DIR is set");
    let out = std::env::var_os("M2_EXIT_SUMMARY").expect("M2_EXIT_SUMMARY is set");
    let opengrep = Box::leak(std::fs::read(binary).unwrap().into_boxed_slice());
    let mut summary = serde_json::Map::new();
    for name in ["codu", "seanotes", "skateshop", "ecom", "chadnext"] {
        let exit = exit_run(opengrep, &Path::new(&corpus).join(name));
        let run = &exit.first.run;
        let tally = |keys: &mut dyn Iterator<Item = &str>| {
            let mut counts = BTreeMap::<String, usize>::new();
            for key in keys {
                *counts.entry(key.to_owned()).or_default() += 1;
            }
            counts
        };
        let coverage: BTreeMap<&String, Value> = run
            .coverage
            .iter()
            .map(|(component, coverage)| {
                let units: BTreeMap<&String, usize> = coverage
                    .units
                    .iter()
                    .map(|(status, paths)| (status, paths.len()))
                    .collect();
                let value = json!({
                    "status": coverage.status, "detail": coverage.detail, "units": units,
                    "counts": coverage.counts, "support": coverage.support,
                });
                (component, value)
            })
            .collect();
        let second: BTreeMap<&String, &BTreeMap<String, i64>> = exit
            .second
            .run
            .coverage
            .iter()
            .map(|(component, coverage)| (component, &coverage.counts))
            .collect();
        let unresolved = unresolved_fields(run);
        let fields = |m3: bool| -> usize {
            unresolved
                .iter()
                .filter(|(class, _)| !m3 || M3_CLASSES.contains(&class.as_str()))
                .map(|(_, ([fields, ..], _))| fields)
                .sum()
        };
        let [init, first, export, second_analyze] = exit.timings.map(|t| t.as_secs_f64());
        let entry = json!({
            "repository": run.snapshot.repository,
            "timings_s": {"init": init, "first_analyze": first, "export": export, "second_analyze": second_analyze},
            "summaries": exit.summaries,
            "claims": run.claims.len(),
            "evidence_records": exit.evidence_records,
            "locators_read_back": exit.evidence_records,
            "claims_by_predicate": tally(&mut run.claims.iter().map(|c| c.predicate.as_str())),
            "claims_by_standing": tally(&mut run.claims.iter().map(|c| c.standing.as_str())),
            "entities_by_kind": tally(&mut run.entities.values().map(String::as_str)),
            "coverage": coverage,
            "second_run_counts": second,
            "second_run_identical_claims": true,
            "observed_flows": run.claims.iter().filter(|c| c.predicate == "data_reaches").count(),
            "open_questions": run.questions.len(),
            "unresolved": {
                "by_class": unresolved.iter().map(|(class, ([fields, sites, claims], by_field))| {
                    let value = json!({"fields": fields, "sites": sites, "claims": claims, "by_field": by_field});
                    (class.clone(), value)
                }).collect::<serde_json::Map<_, _>>(),
                "fields": fields(false),
                "fields_in_m3_classes": fields(true),
            },
        });
        println!("[m2-exit] {name}: {entry}");
        summary.insert(name.into(), entry);
    }
    std::fs::write(
        out,
        serde_json::to_string_pretty(&Value::Object(summary)).unwrap() + "\n",
    )
    .unwrap();
}

/// The declarations file the M3 exit check approves for codu: the reviewed
/// fixture with its notice path, relative to codu's corpus root, made
/// absolute under `root` (`docs/planning/m3-exit/codu-declarations.yaml`,
/// "HOW #165 USES THIS FILE").
fn exit_declarations(fixture: &str, root: &Path) -> String {
    let mut rewritten = 0;
    let lines: Vec<String> = fixture
        .lines()
        .map(|line| match line.strip_prefix("    path: ") {
            Some(path) => {
                rewritten += 1;
                format!("    path: \"{}\"", root.join(path).display())
            }
            None => line.to_owned(),
        })
        .collect();
    assert_eq!(rewritten, 1, "one document path in the fixture");
    lines.join("\n") + "\n"
}

/// Name `declarations` as the repository's trusted declarations file and
/// approve the version `context status` prints for it, through the lines it
/// prints: the real trusted-configuration path, nothing bypassed.
fn approve_exit_declarations(folder: &DataFolder, declarations: &Path) {
    let config = folder.path().unwrap().join("config.toml");
    let output = crate::context_tests::status(folder);
    let table = crate::context_tests::line_value(&output, "[repositories.")
        .trim_end_matches(']')
        .to_owned();
    let table = format!("[repositories.{table}]\n");
    let trusted = format!(
        "{table}declarations_file = \"{}\"\n",
        declarations.display()
    );
    std::fs::write(&config, &trusted).unwrap();
    let output = crate::context_tests::status(folder);
    assert!(
        output.contains("Declarations file: ") && output.contains(&*declarations.to_string_lossy()),
        "{output}"
    );
    let hash = crate::context_tests::line_value(&output, "approved_context_hash = ");
    std::fs::write(
        &config,
        format!("{trusted}approved_context_hash = {hash}\n"),
    )
    .unwrap();
    let output = crate::context_tests::status(folder);
    assert!(output.contains("(the current version)"), "{output}");
}

#[test]
fn the_exit_declarations_point_at_the_notice_under_the_corpus_root() {
    let fixture = include_str!("../../../docs/planning/m3-exit/codu-declarations.yaml");
    let out = exit_declarations(fixture, Path::new("/corpus/codu"));
    assert!(out.contains("    path: \"/corpus/codu/app/(app)/(tsandcs)/privacy/page.mdx\"\n"));
    assert_eq!(out.lines().count(), fixture.lines().count());
}

#[test]
fn the_exit_check_approves_its_declarations_through_trusted_configuration() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    crate::analysis::tests::application(repository.path());
    crate::analysis::tests::source(repository.path(), "notice.md", "# Notice\n\nText.\n");
    let fixture = include_str!("../../../docs/planning/m3-exit/codu-declarations.yaml")
        .replace("app/(app)/(tsandcs)/privacy/page.mdx", "notice.md");
    let declarations = platform.path().join("declarations.yaml");
    std::fs::write(
        &declarations,
        exit_declarations(&fixture, repository.path()),
    )
    .unwrap();
    let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
    approve_exit_declarations(&folder, &declarations);
    let (status, _, stderr) = run(&folder, &["analyze", "--deterministic-only"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    let (_, json, _) = run(&folder, &["export"]);
    let document: appintel_export::Document = serde_json::from_str(&json).unwrap();
    assert!(document.evaluation.basis.approved_context_hash.is_some());
    let notice = document
        .evaluation
        .declarations
        .iter()
        .find(|claim| claim.predicate == "gdpr:privacy_notice")
        .expect("the notice is declared");
    assert_eq!(notice.standing, "verified");
}

/// M3 exit check (#165): the M2 exit run on each development-corpus
/// repository within the corpus lock's scan scope (CORPUS_LOCK), codu with
/// its reviewed declarations approved, plus the report.
/// Writes each export to M3_EXIT_EXPORTS and the summary to M3_EXIT_SUMMARY;
/// `scripts/m3-exit-check.sh` scores codu's export against the fixtures. Run
/// through that script, or `OPENGREP_BINARY=… CORPUS_DIR=… CORPUS_LOCK=… CODU_DECLARATIONS=…
/// M3_EXIT_EXPORTS=… M3_EXIT_SUMMARY=… cargo test --release -p appintel
/// m3_exit_check -- --ignored --nocapture`.
#[test]
#[ignore = "needs OPENGREP_BINARY, the development corpus in CORPUS_DIR, CORPUS_LOCK, CODU_DECLARATIONS, M3_EXIT_EXPORTS and M3_EXIT_SUMMARY"]
fn m3_exit_check_on_the_development_corpus() {
    use serde_json::{Value, json};
    use std::time::Instant;

    let var = |name: &str| std::env::var_os(name).unwrap_or_else(|| panic!("{name} is set"));
    let opengrep = Box::leak(
        std::fs::read(var("OPENGREP_BINARY"))
            .unwrap()
            .into_boxed_slice(),
    );
    let corpus = PathBuf::from(var("CORPUS_DIR"));
    let fixture = std::fs::read_to_string(var("CODU_DECLARATIONS")).unwrap();
    let lock: Value =
        serde_json::from_str(&std::fs::read_to_string(var("CORPUS_LOCK")).unwrap()).unwrap();
    let exports = PathBuf::from(var("M3_EXIT_EXPORTS"));
    let mut summary = serde_json::Map::new();
    for name in ["codu", "seanotes", "skateshop", "ecom", "chadnext"] {
        let root = corpus.join(name);
        let platform = tempfile::tempdir().unwrap();
        let folder = DataFolder::open_in(platform.path(), &root).unwrap();
        let declarations = platform.path().join("codu-declarations.yaml");
        let excludes = lock_scope(&lock, name);
        let exit = if name == "codu" {
            std::fs::write(&declarations, exit_declarations(&fixture, &root)).unwrap();
            exit_run_in(&folder, opengrep, &excludes, &|folder| {
                approve_exit_declarations(folder, &declarations)
            })
        } else {
            exit_run_in(&folder, opengrep, &excludes, &|_| ())
        };
        let report = platform.path().join("report.md");
        let started = Instant::now();
        let (status, line, stderr) = run(&folder, &["report", report.to_str().unwrap()]);
        let report_time = started.elapsed().as_secs_f64();
        assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
        assert!(line.contains("reused"), "{line}");
        let text = std::fs::read_to_string(&report).unwrap();
        assert!(
            !text.contains(&*root.to_string_lossy()),
            "report contains the checkout path"
        );
        std::fs::create_dir_all(&exports).unwrap();
        std::fs::write(
            exports.join(format!("{name}.json")),
            serde_json::to_string(&exit.first).unwrap(),
        )
        .unwrap();
        std::fs::write(exports.join(format!("{name}.md")), &text).unwrap();

        let evaluation = &exit.first.evaluation;
        let results: serde_json::Map<String, Value> = evaluation
            .requirements
            .iter()
            .map(|r| {
                let facets: serde_json::Map<String, Value> = r
                    .facets
                    .iter()
                    .map(|(facet, result)| (facet.clone(), json!(result.value)))
                    .collect();
                let value = json!({"applicability": r.applicability.value, "facets": facets});
                (r.requirement.clone(), value)
            })
            .collect();
        let [init, first, export, second] = exit.timings.map(|t| t.as_secs_f64());
        let entry = json!({
            "repository": exit.first.run.snapshot.repository,
            "timings_s": {"init": init, "first_analyze": first, "export": export,
                          "second_analyze": second, "report": report_time},
            "summaries": exit.summaries,
            "claims": exit.first.run.claims.len(),
            "evidence_records": exit.evidence_records,
            "locators_read_back": exit.evidence_records,
            "approved_context_hash": evaluation.basis.approved_context_hash,
            "declaration_claims": evaluation.declarations.len(),
            "evaluation_questions": evaluation.questions.len(),
            "second_run_reused_results": true,
            "scope_excludes": excludes,
            "paths_not_examined": exit.first.run.coverage.get("scope")
                .map_or(0, |scope| scope.counts["not_examined"]),
            "results": results,
        });
        println!("[m3-exit] {name}: {entry}");
        summary.insert(name.into(), entry);
    }
    std::fs::write(
        var("M3_EXIT_SUMMARY"),
        serde_json::to_string_pretty(&Value::Object(summary)).unwrap() + "\n",
    )
    .unwrap();
}

/// The corpus lock's scan scope for repository `name`: its global excludes
/// and the repository's own (`prototypes/static-analysis/corpus.json`), the
/// scope the exit fixtures were written over.
fn lock_scope(lock: &serde_json::Value, name: &str) -> Vec<String> {
    let strings = |value: &serde_json::Value| -> Vec<String> {
        (value.as_array().into_iter().flatten())
            .map(|pattern| pattern.as_str().unwrap().to_owned())
            .collect()
    };
    let repository = (lock["repos"].as_array().unwrap().iter())
        .find(|repo| repo["name"] == name)
        .unwrap_or_else(|| panic!("{name} is in the corpus lock"));
    let mut excludes = strings(&lock["global_exclude"]);
    excludes.extend(strings(&repository["exclude"]));
    excludes
}

/// Analyse and export the repository at `root`; returns the export.
fn analyze_and_export(platform: &Path, root: &Path) -> appintel_export::Document {
    let folder = DataFolder::open_in(platform, root).unwrap();
    let (status, _, stderr) = run(&folder, &["analyze", "--deterministic-only"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    let (status, json, stderr) = run(&folder, &["export"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    for path in [root.to_path_buf(), root.canonicalize().unwrap()] {
        let path = path.to_str().unwrap();
        assert!(!json.contains(path), "export contains {path}");
    }
    serde_json::from_str(&json).unwrap()
}

#[test]
fn a_repository_with_a_remote_is_keyed_by_its_host_and_path_without_credentials() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let root = repository.path();
    crate::analysis::tests::application(root);
    crate::analysis::tests::source(
        root,
        ".git/config",
        "[core]\n\tbare = false\n[remote \"upstream\"]\n\turl = https://example.test/other/fork.git\n\
         [remote \"origin\"]\n\turl = https://deploy:CANARY-REMOTE-TOKEN@GitHub.com/Acme/Shop.git\n\
         \tfetch = +refs/heads/*:refs/remotes/origin/*\n",
    );
    let document = analyze_and_export(platform.path(), root);
    assert_eq!(document.run.snapshot.repository, "github.com/Acme/Shop");
    let json = serde_json::to_string(&document).unwrap();
    assert!(!json.contains("CANARY-REMOTE-TOKEN"));
}

#[test]
fn a_repository_without_a_remote_is_keyed_by_its_folder_name_and_a_hash_of_its_path() {
    let platform = tempfile::tempdir().unwrap();
    let parents = [tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap()];
    let keys: Vec<String> = parents
        .iter()
        .map(|parent| {
            let root = parent.path().join("shop");
            crate::analysis::tests::application(&root);
            // A git directory without a remote names no host.
            crate::analysis::tests::source(&root, ".git/config", "[core]\n\tbare = false\n");
            analyze_and_export(platform.path(), &root)
                .run
                .snapshot
                .repository
        })
        .collect();
    for key in &keys {
        let hash = key.strip_prefix("local:shop-").expect(key);
        assert!(
            hash.len() == 16 && hash.chars().all(|c| c.is_ascii_hexdigit()),
            "{key}"
        );
    }
    assert_ne!(keys[0], keys[1], "same folder name, different paths");
}

#[test]
fn a_worktree_checkout_is_keyed_by_its_main_repository_remote() {
    let platform = tempfile::tempdir().unwrap();
    let parent = tempfile::tempdir().unwrap();
    let main = parent.path().join("main");
    crate::analysis::tests::source(
        &main,
        ".git/config",
        "[remote \"origin\"]\n\turl = git@gitlab.example.test:team/shop.git\n",
    );
    crate::analysis::tests::source(&main, ".git/worktrees/feature/commondir", "../..\n");
    let worktree = parent.path().join("feature");
    crate::analysis::tests::application(&worktree);
    // Git's link back from the worktree's git directory to its checkout.
    crate::analysis::tests::source(
        &main,
        ".git/worktrees/feature/gitdir",
        &format!("{}\n", worktree.join(".git").display()),
    );
    crate::analysis::tests::source(
        &worktree,
        ".git",
        &format!(
            "gitdir: {}\n",
            main.join(".git/worktrees/feature").display()
        ),
    );
    let document = analyze_and_export(platform.path(), &worktree);
    assert_eq!(
        document.run.snapshot.repository,
        "gitlab.example.test/team/shop"
    );
}

#[test]
fn a_second_run_on_the_unchanged_repository_reuses_its_results() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let root = repository.path();
    crate::analysis::tests::application(root);
    crate::analysis::tests::source(
        root,
        ".git/config",
        "[remote \"origin\"]\n\turl = https://github.com/acme/shop\n",
    );
    let first = analyze_and_export(platform.path(), root);
    let second = analyze_and_export(platform.path(), root);
    assert_ne!(first.run.id, second.run.id);
    assert_eq!(second.run.snapshot, first.run.snapshot);
    assert_eq!(
        first.run.coverage["appintel-extractor-ts"].counts["reused"],
        0
    );
    assert_eq!(
        second.run.coverage["appintel-extractor-ts"].counts["reused"],
        1
    );
    assert_eq!(second.run.claims, first.run.claims);
}

/// An M1 store keys its records by the repository's absolute path. It is
/// refused, never migrated: M1 records predate redaction, so re-keying them
/// would carry unredacted keys into M2 exports.
#[test]
fn a_store_written_by_m1_is_refused_with_instructions() {
    use appintel_store::{KnowledgeStore, Manifest, Snapshot};

    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    crate::analysis::tests::application(repository.path());
    let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
    let m1_key = folder.repository().to_str().unwrap().to_owned();
    let mut store = SqliteStore::open(folder.path().unwrap()).unwrap();
    let snapshot = Snapshot {
        repository: m1_key.clone(),
        revision: "working:m1".into(),
    };
    store
        .write_manifest(&snapshot, &Manifest::new(), None)
        .unwrap();
    drop(store);

    for args in [
        &["analyze", "--deterministic-only"][..],
        &["export"],
        &["init"],
    ] {
        let (status, stdout, stderr) = run(&folder, args);
        assert_eq!(status, ExitCode::FAILURE, "{args:?}");
        assert!(stdout.is_empty(), "{args:?}: {stdout}");
        assert!(
            stderr.contains("written by AppIntel M1")
                && stderr.contains("knowledge.sqlite3")
                && stderr.contains("analyze again"),
            "{stderr}"
        );
        assert!(!stderr.contains(&m1_key), "{stderr}");
    }
}

#[test]
fn handlers_own_their_deletes_and_flow_candidates() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let root = repository.path();
    let path = "app/api/users/route.ts";
    let code = r#"import { PrismaClient } from "@prisma/client";
const prisma = new PrismaClient();
fetch("https://example.test/startup");
export async function DELETE(req: Request) {
    return prisma.user.delete({ where: { id: (await req.json()).id } });
}
export const POST = async (req: Request) =>
    prisma.user.delete({ where: { id: (await req.json()).id } });
"#;
    crate::analysis::tests::source(root, path, code);
    crate::analysis::tests::source(
        root,
        "package.json",
        r#"{"dependencies":{"@prisma/client":"*"}}"#,
    );
    crate::analysis::tests::source(root, "schema.prisma", "model User {\n  id Int @id\n}\n");
    let folder = DataFolder::open_in(platform.path(), root).unwrap();
    let url = serve(b"#!/bin/sh\necho fake opengrep\n");
    let pin = Pin { url: &url, ..FAKE };
    let mut stderr = Vec::new();
    let status = dispatch(Command::Init, &folder, &pin, &mut Vec::new(), &mut stderr);
    assert_eq!(
        status,
        ExitCode::SUCCESS,
        "{}",
        String::from_utf8_lossy(&stderr)
    );
    let run = analyze_and_export(platform.path(), root).run;

    for (name, line) in [("DELETE", 5), ("POST", 8)] {
        let function = format!("function:{path}#{name}");
        assert_eq!(
            run.entities.get(&function).map(String::as_str),
            Some("function")
        );
        assert!(
            run.claims
                .iter()
                .any(|claim| { claim.subject == function && claim.predicate == "route_handler" })
        );
        let deletes: Vec<_> = run
            .claims
            .iter()
            .filter(|claim| claim.subject == function && claim.predicate == "orm_site")
            .collect();
        let [delete] = deletes.as_slice() else {
            panic!("expected one ORM claim for {name}: {deletes:?}");
        };
        let appintel_store::ClaimTarget::Value(key) = &delete.target else {
            panic!("missing ORM key");
        };
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(key).unwrap()["op"],
            "delete"
        );
        let [evidence] = delete.evidence.as_slice() else {
            panic!("expected one delete site for {name}");
        };
        assert_eq!(evidence.locator.as_code().unwrap().sl, line);

        let entry = format!("entry:{path}#{name}");
        let expected =
            format!("flow:{entry}|{entry}/input$|sink:{function}/orm_site(prisma,User,delete)#0");
        assert_eq!(
            run.entities.get(&expected).map(String::as_str),
            Some("flow")
        );
    }
    assert_eq!(run.coverage["candidates"].counts["candidates"], 2);
    assert!(run.claims.iter().any(|claim| {
        claim.subject == format!("file:{path}") && claim.predicate == "outbound_call"
    }));
    for extractor in ["appintel-extractor-ts", "package-json", "docker-compose"] {
        assert_eq!(run.coverage[extractor].counts["locator_dropped"], 0);
    }
    // Package claims (#128) cite package.json and the schema's own data
    // field claims (#130) cite schema.prisma.
    for locator in run
        .claims
        .iter()
        .filter(|claim| {
            !matches!(
                claim.predicate.as_str(),
                "package_dependency" | "data_field"
            )
        })
        .flat_map(|claim| &claim.evidence)
        .map(|e| e.locator.as_code().unwrap())
    {
        assert_eq!(locator.path, path);
        assert_eq!(
            appintel_model::Locator::from_source(path, code, locator.start_byte..locator.end_byte)
                .as_ref(),
            Some(locator)
        );
    }
}

#[test]
fn express_and_wrapped_server_actions_attribute_calls_to_the_implementation() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let root = repository.path();
    let write = |path, code| crate::analysis::tests::source(root, path, code);
    write(
        "package.json",
        r#"{"dependencies":{"express":"*","nodemailer":"*"}}"#,
    );
    write(
        "server.ts",
        r#"import express from 'express';
import { list as handler } from './handlers';
const app = express();
app.get('/list', handler);
app.post('/submit', function handle(req, res) { return fetch('https://example.test/submit'); });
app.delete('/remove', function handle(req, res) { return fetch('https://example.test/remove'); });
"#,
    );
    write(
        "handlers.ts",
        r#"export function list(req, res) {
    return fetch('https://example.test/list');
}
"#,
    );
    write(
        "actions.ts",
        r#"import { createTransport } from 'nodemailer';
const mail = createTransport({});
export const subscribe = wrap(async (email: string) => {
    'use server';
    return mail.sendMail({ to: email });
});
"#,
    );
    let run = analyze_and_export(platform.path(), root).run;

    for (predicate, registration, symbol, client) in [
        ("route_handler", "server.ts", "handlers.ts#list", "fetch"),
        (
            "route_handler",
            "server.ts",
            "server.ts#<anonymous:0>",
            "fetch",
        ),
        (
            "route_handler",
            "server.ts",
            "server.ts#<anonymous:1>",
            "fetch",
        ),
        (
            "server_action",
            "actions.ts",
            "actions.ts#subscribe.<anonymous:0>",
            "sdk",
        ),
    ] {
        let function = format!("function:{symbol}");
        assert_eq!(
            run.entities.get(&function).map(String::as_str),
            Some("function")
        );
        assert!(
            run.claims.iter().any(|claim| {
                claim.subject == function
                    && claim.predicate == predicate
                    && claim.evidence[0].locator.as_code().unwrap().path == registration
            }),
            "missing {predicate} on {function}"
        );
        assert!(
            run.claims.iter().any(|claim| {
                claim.subject == function
                    && claim.predicate == "outbound_call"
                    && matches!(&claim.target, appintel_store::ClaimTarget::Value(key)
                    if serde_json::from_str::<serde_json::Value>(key).unwrap()["client"] == client)
            }),
            "missing {client} call on {function}"
        );
        assert!(
            run.entities.iter().any(|(key, kind)| {
                kind == "flow"
                    && key.starts_with(&format!("flow:entry:{symbol}|"))
                    && key.contains(&format!("|sink:{function}/outbound_call("))
            }),
            "missing flow for {function}"
        );
    }
    assert_eq!(run.coverage["candidates"].counts["candidates"], 4);
}

#[test]
fn declared_dependencies_are_packages_and_only_sdk_invocations_are_outbound_calls() {
    use appintel_store::ClaimTarget;
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let root = repository.path();
    let write = |path, code| crate::analysis::tests::source(root, path, code);
    let manifest = r#"{
  "dependencies": {
    "resend": "4.0.0",
    "@anthropic-ai/sdk": "^0.35.0",
    "@aws-sdk/client-s3": "^3.0.0",
    "lodash": "https://packages.example.test/lodash.tgz"
  }
}"#;
    let code = r#"import { Resend } from 'resend';
import Anthropic from '@anthropic-ai/sdk';
import lodash from 'lodash';
import { S3Client } from '@aws-sdk/client-s3';
const mail = new Resend();
const unused = new Anthropic();
const unusedStore = new S3Client({});
export function notify() {
    return mail.emails.send({ subject: lodash.trim(' hello ') });
}
"#;
    write("package.json", manifest);
    write("notify.ts", code);
    let folder = DataFolder::open_in(platform.path(), root).unwrap();
    let url = serve(b"#!/bin/sh\necho fake opengrep\n");
    let pin = Pin { url: &url, ..FAKE };
    let mut stderr = Vec::new();
    assert_eq!(
        dispatch(Command::Init, &folder, &pin, &mut Vec::new(), &mut stderr),
        ExitCode::SUCCESS,
        "{}",
        String::from_utf8_lossy(&stderr)
    );
    let run = analyze_and_export(platform.path(), root).run;

    assert_eq!(
        run.entities
            .iter()
            .filter(|(_, kind)| kind.as_str() == "package")
            .map(|(key, _)| key.as_str())
            .collect::<Vec<_>>(),
        [
            "pkg:npm/%40anthropic-ai/sdk",
            "pkg:npm/%40aws-sdk/client-s3",
            "pkg:npm/lodash",
            "pkg:npm/resend@4.0.0"
        ]
    );
    let dependencies: Vec<_> = run
        .claims
        .iter()
        .filter(|claim| claim.predicate == "package_dependency")
        .collect();
    assert_eq!(dependencies.len(), 4);
    // An SDK call is a call on a client created from a catalogue package. Each
    // client's construction is recorded too, as `new` at level construction,
    // called or not, and never as data transfer (#128 amendment).
    let mut outbound: Vec<_> = run
        .claims
        .iter()
        .filter(|claim| claim.predicate == "outbound_call")
        .collect();
    outbound.sort_by_key(|claim| (&claim.subject, format!("{:?}", claim.target)));
    let calls: Vec<_> = outbound
        .iter()
        .map(|claim| {
            let ClaimTarget::Value(key) = &claim.target else {
                panic!("expected an outbound call key");
            };
            let key = serde_json::from_str::<serde_json::Value>(key).unwrap();
            (claim.subject.as_str(), key, claim.evidence.len())
        })
        .collect();
    assert_eq!(
        calls,
        [
            (
                "file:notify.ts",
                serde_json::json!({"client": "sdk", "package": "@anthropic-ai/sdk", "operation": "new",
                    "sdk_level": "construction", "data_transfer": false}),
                1
            ),
            (
                "file:notify.ts",
                serde_json::json!({"client": "sdk", "package": "@aws-sdk/client-s3", "operation": "new",
                    "sdk_level": "construction", "data_transfer": false}),
                1
            ),
            (
                "file:notify.ts",
                serde_json::json!({"client": "sdk", "package": "resend", "operation": "new",
                    "sdk_level": "construction", "data_transfer": false}),
                1
            ),
            (
                "function:notify.ts#notify",
                serde_json::json!({"client": "sdk", "package": "resend", "operation": "emails.send",
                    "sdk_level": "direct", "data_transfer": true, "endpoint": "none"}),
                1
            ),
        ]
    );
    // Only the direct call with data transfer makes a third party: the
    // construction and the installed packages do not (#151).
    assert_eq!(
        (run.entities.iter())
            .filter(|(_, kind)| *kind == "third_party")
            .map(|(key, _)| key.as_str())
            .collect::<Vec<_>>(),
        ["third_party:plus five five"]
    );
    assert_eq!(run.coverage["package-json"].counts["locator_dropped"], 0);
    for claim in dependencies.into_iter().chain(outbound) {
        for evidence in &claim.evidence {
            let locator = evidence.locator.as_code().unwrap();
            let source = match locator.path.as_str() {
                "package.json" => manifest,
                "notify.ts" => code,
                path => panic!("unexpected evidence path: {path}"),
            };
            assert_eq!(
                appintel_model::Locator::from_source(
                    &locator.path,
                    source,
                    locator.start_byte..locator.end_byte,
                )
                .as_ref(),
                Some(locator)
            );
        }
    }
}

/// The outbound-call claims on `subject`, by their target value.
fn sdk_claims(run: &Run, subject: &str) -> Vec<serde_json::Value> {
    run.claims
        .iter()
        .filter(|claim| claim.predicate == "outbound_call" && claim.subject == subject)
        .map(|claim| match &claim.target {
            appintel_store::ClaimTarget::Value(key) => serde_json::from_str(key).unwrap(),
            target => panic!("expected an outbound call key: {target:?}"),
        })
        .collect()
}

#[test]
fn sdk_sites_are_recorded_by_level_and_only_usage_carries_data_transfer() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let root = repository.path();
    let write = |path, code| crate::analysis::tests::source(root, path, code);
    write(
        "package.json",
        r#"{"dependencies":{"next":"*","nodemailer":"*","@aws-sdk/client-s3":"*","@aws-sdk/s3-request-presigner":"*"}}"#,
    );
    write(
        "idle.ts",
        "import { S3Client } from '@aws-sdk/client-s3';\nexport const idle = new S3Client({});\n",
    );
    write(
        "storage.ts",
        r#"import { S3Client, PutObjectCommand, ListBucketsCommand } from '@aws-sdk/client-s3';
import { getSignedUrl } from '@aws-sdk/s3-request-presigner';
const store = new S3Client({ region: 'eu-west-1' });
export async function upload(body: string) {
    return store.send(new PutObjectCommand({ Bucket: 'notes', Key: 'note', Body: body }));
}
export async function list() {
    return store.send(new ListBucketsCommand({}));
}
export function presign() {
    return getSignedUrl(store, new PutObjectCommand({ Bucket: 'notes', Key: 'note' }));
}
"#,
    );
    write(
        "mail.ts",
        r#"import { createTransport } from 'nodemailer';
import { S3Client } from '@aws-sdk/client-s3';
const files = new S3Client({});
export const transport = createTransport({ S3: { files } });
"#,
    );
    write(
        "app/api/upload/route.ts",
        r#"import { S3Client, PutObjectCommand } from '@aws-sdk/client-s3';
export async function POST(request: Request) {
    const region = await request.text();
    const client = new S3Client({ region });
    return client.send(new PutObjectCommand({ Bucket: 'notes', Key: 'note', Body: region }));
}
"#,
    );
    let run = analyze_and_export(platform.path(), root).run;

    let s3 = |operation: &str, level: &str, data_transfer: bool| {
        let mut key = serde_json::json!({
            "client": "sdk", "package": "@aws-sdk/client-s3", "operation": operation,
            "sdk_level": level, "data_transfer": data_transfer
        });
        if level == "direct" {
            key["endpoint"] = "none".into();
        }
        key
    };
    // A call on the client carrying program data transfers it; one built
    // only from static values does not.
    assert_eq!(
        sdk_claims(&run, "function:storage.ts#upload"),
        [s3("send", "direct", true)]
    );
    assert_eq!(
        sdk_claims(&run, "function:storage.ts#list"),
        [s3("send", "direct", false)]
    );
    // A client handed to another API is used indirectly: the hand-off itself
    // sends nothing, and what the receiver does with it is not followed.
    assert_eq!(
        sdk_claims(&run, "function:storage.ts#presign"),
        [s3("getSignedUrl", "indirect", false)]
    );
    let mut mail = sdk_claims(&run, "file:mail.ts");
    mail.sort_by_key(|key| key["operation"].to_string());
    assert_eq!(
        mail,
        [
            s3("createTransport", "indirect", false),
            serde_json::json!({
                "client": "sdk", "package": "nodemailer", "operation": "createTransport",
                "sdk_level": "construction", "data_transfer": false
            }),
            s3("new", "construction", false),
        ]
    );
    assert_eq!(
        sdk_claims(&run, "file:storage.ts"),
        [s3("new", "construction", false)]
    );
    assert_eq!(
        sdk_claims(&run, "file:idle.ts"),
        [s3("new", "construction", false)]
    );

    // Nothing marks a construction or a hand-off as a recipient: neither
    // transfers data, neither is a flow sink, and no third party exists.
    let route = sdk_claims(&run, "function:app/api/upload/route.ts#POST");
    assert!(
        route.contains(&s3("new", "construction", false)),
        "{route:?}"
    );
    assert!(route.contains(&s3("send", "direct", true)), "{route:?}");
    assert_eq!(run.coverage["candidates"].counts["candidates"], 1);
    let sinks: Vec<_> = (run.entities.iter())
        .filter(|(key, kind)| *kind == "flow" && key.contains("/outbound_call("))
        .collect();
    assert!(
        sinks
            .iter()
            .all(|(key, _)| key.contains("@aws-sdk/client-s3,send)")),
        "{sinks:?}"
    );
    for claim in run.claims.iter().filter(|c| c.predicate == "outbound_call") {
        let appintel_store::ClaimTarget::Value(key) = &claim.target else {
            panic!("expected an outbound call key");
        };
        let key: serde_json::Value = serde_json::from_str(key).unwrap();
        if key["sdk_level"] != "direct" {
            assert_eq!(key["data_transfer"], false, "{key}");
        }
    }
    // The calls that carry data make the one third party; the idle,
    // hand-off and static-argument sites do not add others (#151).
    assert_eq!(
        (run.entities.iter())
            .filter(|(_, kind)| *kind == "third_party")
            .map(|(key, _)| key.as_str())
            .collect::<Vec<_>>(),
        ["third_party:amazon web services"]
    );
}

#[test]
fn package_manifests_identify_workspace_services() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let root = repository.path();
    let manifests = BTreeMap::from([
        (
            "package.json",
            r#"{"private":true,"workspaces":["packages/*"]}"#,
        ),
        (
            "packages/frontend/package.json",
            r#"{"name":"@example/frontend","devDependencies":{"typescript":"~5.0.0"}}"#,
        ),
        ("tools/worker/package.json", r#"{"name":"worker"}"#),
        // A nested package root without a name is still a service, keyed by
        // its directory (spec #110: "a directory with its own package manifest").
        (
            "lambdas/resize/package.json",
            r#"{"dependencies":{"sharp":"0.33.0"}}"#,
        ),
    ]);
    for (path, source) in &manifests {
        crate::analysis::tests::source(root, path, source);
    }
    crate::analysis::tests::source(
        root,
        "lambdas/resize/app/api/ping/route.ts",
        "export async function GET() {\n  return Response.json({});\n}\n",
    );
    let run = analyze_and_export(platform.path(), root).run;
    let repo = &run.snapshot.repository;
    let workspaces: BTreeMap<_, _> = run
        .claims
        .iter()
        .filter(|claim| claim.predicate == "workspace_package")
        .map(|claim| {
            let [evidence] = claim.evidence.as_slice() else {
                panic!("expected one manifest for {}", claim.subject);
            };
            let locator = evidence.locator.as_code().unwrap();
            assert_eq!(
                appintel_model::Locator::from_source(
                    &locator.path,
                    manifests[locator.path.as_str()],
                    locator.start_byte..locator.end_byte,
                )
                .as_ref(),
                Some(locator)
            );
            assert_eq!(run.entities[&claim.subject], "service");
            (locator.path.as_str(), claim.subject.clone())
        })
        .collect();
    assert_eq!(
        workspaces,
        BTreeMap::from([
            (
                "packages/frontend/package.json",
                format!("service:{repo}/@example/frontend")
            ),
            (
                "tools/worker/package.json",
                format!("service:{repo}/worker")
            ),
            (
                "lambdas/resize/package.json",
                format!("service:{repo}/lambdas/resize")
            ),
        ])
    );
    assert_eq!(
        run.entities
            .get(&format!("endpoint:{repo}/lambdas/resize/http/GET/api/ping"))
            .map(String::as_str),
        Some("endpoint"),
        "{:?}",
        run.entities
            .keys()
            .filter(|key| key.starts_with("endpoint:"))
            .collect::<Vec<_>>()
    );
    assert!(run.claims.iter().any(|claim| {
        claim.predicate == "package_dependency"
            && claim.evidence[0].locator.as_code().unwrap().path == "packages/frontend/package.json"
            && claim.target == appintel_store::ClaimTarget::Entity("pkg:npm/typescript".into())
    }));
    assert_eq!(run.coverage["package-json"].counts["locator_dropped"], 0);
}

/// Threat model section 11: per-file size limits apply. A package manifest
/// or Compose file over the artifact parsers' 1 MiB limit is not read: it is
/// recorded as excluded in its parser's coverage and yields no fact, while a
/// file within the limit beside it is parsed.
#[test]
fn artifact_files_over_the_size_limit_are_excluded_unread() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let root = repository.path();
    let write = |path, text: &str| crate::analysis::tests::source(root, path, text);
    let padding = " ".repeat(1 << 20);
    write(
        "big/package.json",
        &format!(r#"{{"name":"big","dependencies":{{"left-pad":"1.3.0"}}{padding}}}"#),
    );
    write(
        "big/compose.yaml",
        &format!("services:\n  db:\n    image: postgres:16\n#{padding}\n"),
    );
    write("small/package.json", r#"{"name":"small"}"#);
    write(
        "small/compose.yaml",
        "services:\n  cache:\n    image: redis:7\n",
    );
    let run = analyze_and_export(platform.path(), root).run;
    for (extractor, parsed, excluded) in [
        ("package-json", "small/package.json", "big/package.json"),
        ("docker-compose", "small/compose.yaml", "big/compose.yaml"),
    ] {
        let units = &run.coverage[extractor].units;
        assert_eq!(
            units["parsed"],
            BTreeSet::from([parsed.to_owned()]),
            "{extractor}"
        );
        assert_eq!(
            units["excluded"],
            BTreeSet::from([excluded.to_owned()]),
            "{extractor}"
        );
    }
    assert!(
        run.claims
            .iter()
            .all(|claim| claim.evidence.iter().all(|e| !e
                .locator
                .as_code()
                .unwrap()
                .path
                .starts_with("big/"))),
        "a claim cites a file over the limit"
    );
}

fn assert_architecture_locators(
    root: &Path,
    claim: &appintel_export::Claim,
    path: &str,
    source: &str,
) {
    let manifest = BTreeMap::from([(
        path.into(),
        appintel_model::content_sha256(source.as_bytes()),
    )]);
    let mut validator = appintel_model::LocatorValidator::new(root, &manifest).unwrap();
    assert!(!claim.evidence.is_empty());
    for evidence in &claim.evidence {
        assert_eq!(evidence.locator.as_code().unwrap().path, path);
        assert!(
            validator
                .read(evidence.locator.as_code().unwrap())
                .is_some(),
            "{evidence:?}"
        );
    }
}

#[test]
fn export_links_outbound_calls_to_hosts_with_only_the_transport_scheme() {
    use appintel_store::ClaimTarget;

    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let path = "sender.ts";
    let source = r#"export function send(id: string, region: string) {
  fetch(`https://user:private-password@Api.Example.COM:8443/private-path/${id}?token=private-token`);
  fetch(`https://${region}.example.com/private-path`);
  fetch("//assets.example.com/private-path");
  fetch("/local");
}
"#;
    crate::analysis::tests::source(repository.path(), path, source);
    let run = analyze_and_export(platform.path(), repository.path()).run;
    let host = "external_host:api.example.com";
    let hosts: BTreeSet<_> = run
        .entities
        .iter()
        .filter(|(_, kind)| *kind == "external_host")
        .map(|(key, _)| key.as_str())
        .collect();
    assert_eq!(
        hosts,
        BTreeSet::from([host, "external_host:assets.example.com"])
    );

    for host in hosts {
        let call = run
            .claims
            .iter()
            .find(|claim| {
                claim.predicate == "external_host"
                    && claim.subject == "function:sender.ts#send"
                    && claim.target == ClaimTarget::Entity(host.into())
            })
            .expect("the calling function names the destination host");
        assert_architecture_locators(repository.path(), call, path, source);
    }
    let schemes: Vec<_> = run
        .claims
        .iter()
        .filter(|claim| claim.predicate == "transport_scheme")
        .collect();
    let [scheme] = schemes.as_slice() else {
        panic!("expected one known scheme, got {schemes:?}")
    };
    assert_eq!(scheme.subject, host);
    assert_eq!(scheme.target, ClaimTarget::Value("https".into()));
    assert_architecture_locators(repository.path(), scheme, path, source);
    let export = serde_json::to_string(&run).unwrap();
    for fragment in ["private-password", "private-path", "private-token", "8443"] {
        assert!(!export.contains(fragment), "{fragment}");
    }
}

#[test]
fn export_distinguishes_http_and_action_endpoints_by_package_service() {
    use appintel_store::ClaimTarget;

    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let route = "export function GET() { return Response.json({}); }\n";
    let action = "\"use server\";\nexport async function save() {}\n";
    for (path, source) in [
        ("tools/worker/package.json", r#"{"name":"worker"}"#),
        ("tools/worker/app/api/status/route.ts", route),
        ("tools/worker/app/actions.ts", action),
        ("app/api/status/route.ts", route),
    ] {
        crate::analysis::tests::source(repository.path(), path, source);
    }
    let run = analyze_and_export(platform.path(), repository.path()).run;
    let repo = &run.snapshot.repository;
    assert_eq!(run.entities[&format!("service:{repo}/worker")], "service");
    for (suffix, path, symbol, source) in [
        (
            "worker/http/GET/api/status",
            "tools/worker/app/api/status/route.ts",
            "GET",
            route,
        ),
        (
            "./http/GET/api/status",
            "app/api/status/route.ts",
            "GET",
            route,
        ),
        (
            "worker/next-action/tools/worker/app/actions.ts#save",
            "tools/worker/app/actions.ts",
            "save",
            action,
        ),
    ] {
        let endpoint = format!("endpoint:{repo}/{suffix}");
        assert_eq!(
            run.entities.get(&endpoint).map(String::as_str),
            Some("endpoint"),
            "{endpoint}"
        );
        let claim = run
            .claims
            .iter()
            .find(|claim| {
                claim.predicate == "implements_endpoint"
                    && claim.subject == format!("function:{path}#{symbol}")
                    && claim.target == ClaimTarget::Entity(endpoint.clone())
            })
            .expect("the handler or action implements the endpoint");
        assert_architecture_locators(repository.path(), claim, path, source);
    }
}

#[test]
fn export_types_schema_datastores_and_scopes_fallback_keys_to_package_services() {
    use appintel_store::ClaimTarget;

    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let prisma = r#"datasource db {
  provider = "postgresql"
  url = env("DATABASE_URL")
}
"#;
    let drizzle = r#"import { defineConfig as configure } from "drizzle-kit";
export default configure({
  dialect: "sqlite",
  dbCredentials: { url: "/private/connection.sqlite" },
});
"#;
    for (path, source) in [
        ("packages/api/package.json", r#"{"name":"api"}"#),
        ("packages/api/prisma/schema.prisma", prisma),
        ("packages/worker/package.json", r#"{"name":"worker"}"#),
        ("packages/worker/prisma/schema.prisma", prisma),
        ("packages/worker/drizzle.config.ts", drizzle),
    ] {
        crate::analysis::tests::source(repository.path(), path, source);
    }

    let run = analyze_and_export(platform.path(), repository.path()).run;
    let repo = &run.snapshot.repository;
    for (key, path, source) in [
        (
            format!("datastore:{repo}/api@{repo}/env:DATABASE_URL"),
            "packages/api/prisma/schema.prisma",
            prisma,
        ),
        (
            format!("datastore:{repo}/worker@{repo}/env:DATABASE_URL"),
            "packages/worker/prisma/schema.prisma",
            prisma,
        ),
        (
            format!(
                "datastore:{repo}/worker@{repo}/definition:packages/worker/drizzle.config.ts#default"
            ),
            "packages/worker/drizzle.config.ts",
            drizzle,
        ),
    ] {
        assert_eq!(
            run.entities.get(&key).map(String::as_str),
            Some("datastore"),
            "{key}"
        );
        let binding = run
            .claims
            .iter()
            .find(|claim| {
                claim.predicate == "datasource"
                    && claim.subject == format!("file:{path}")
                    && claim.target == ClaimTarget::Entity(key.clone())
            })
            .expect("the configuration declares the datastore");
        assert_architecture_locators(repository.path(), binding, path, source);
        let kind = run
            .claims
            .iter()
            .find(|claim| claim.subject == key && claim.predicate == "datastore_type")
            .expect("the datastore is typed");
        assert_eq!(kind.target, ClaimTarget::Value("relational".into()));
        assert_architecture_locators(repository.path(), kind, path, source);
    }
    assert!(
        !serde_json::to_string(&run)
            .unwrap()
            .contains("/private/connection.sqlite")
    );
}

#[test]
fn export_cites_compose_services_ports_and_datastore_images() {
    use appintel_store::ClaimTarget;
    use serde_json::json;

    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let path = "deploy/docker-compose.yml";
    let compose = r#"# café
services:
  web:
    build: .
    ports:
      - "127.0.0.1:8080:80/tcp"
      - target: 443
        published: "8443"
        protocol: tcp
  db:
    image: docker.io/library/postgres:16
    ports: [5432]
  cache: {image: 'redis:7'}
  unrelated: {image: 'example/postgres:16'}
"#;
    crate::analysis::tests::source(repository.path(), path, compose);
    let root = repository.path();
    let folder = DataFolder::open_in(platform.path(), root).unwrap();
    let url = serve(b"#!/bin/sh\necho fake opengrep\n");
    let mut diagnostics = Vec::new();
    assert_eq!(
        dispatch(
            Command::Init,
            &folder,
            &Pin { url: &url, ..FAKE },
            &mut Vec::new(),
            &mut diagnostics,
        ),
        ExitCode::SUCCESS,
        "{}",
        String::from_utf8_lossy(&diagnostics),
    );
    crate::analysis::tests::source(root, "broken/compose.yaml", "services: [\n");
    crate::analysis::tests::source(
        root,
        "prisma/schema.prisma",
        r#"
datasource db {
  provider = "mongodb"
  url = env("MONGODB_URL")
}
"#,
    );
    crate::analysis::tests::source(
        root,
        "app/api/status/route.ts",
        r#"
export async function GET() {
    return fetch("https://status.example.com/check");
}
"#,
    );
    let run = analyze_and_export(platform.path(), root).run;
    let repo = &run.snapshot.repository;
    let service = |name| format!("service:{repo}/{name}");
    for (name, image) in [
        ("web", ""),
        ("db", "docker.io/library/postgres:16"),
        ("cache", "redis:7"),
        ("unrelated", "example/postgres:16"),
    ] {
        let key = service(name);
        assert_eq!(
            run.entities.get(&key).map(String::as_str),
            Some("service"),
            "{key}"
        );
        let claim = run
            .claims
            .iter()
            .find(|claim| claim.subject == key && claim.predicate == "compose_service")
            .unwrap();
        let ClaimTarget::Value(value) = &claim.target else {
            panic!("{claim:?}")
        };
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(value).unwrap(),
            json!({"name":name,"image":image})
        );
        assert_architecture_locators(repository.path(), claim, path, compose);
    }
    let mut ports = Vec::new();
    for claim in run
        .claims
        .iter()
        .filter(|claim| claim.predicate == "compose_port")
    {
        let ClaimTarget::Value(value) = &claim.target else {
            panic!("{claim:?}")
        };
        assert_architecture_locators(repository.path(), claim, path, compose);
        ports.push((
            claim.subject.clone(),
            serde_json::from_str::<serde_json::Value>(value).unwrap(),
        ));
    }
    let expected_ports = [
        (
            service("web"),
            json!({"target":80,"published":8080,"host_ip":"127.0.0.1","protocol":"tcp"}),
        ),
        (
            service("web"),
            json!({"target":443,"published":8443,"protocol":"tcp"}),
        ),
        (service("db"), json!({"target":5432,"protocol":"tcp"})),
    ];
    assert_eq!(ports.len(), expected_ports.len());
    assert!(
        expected_ports.iter().all(|port| ports.contains(port)),
        "{ports:?}"
    );

    for (name, kind) in [("db", "relational"), ("cache", "key_value")] {
        let key = format!("datastore:{repo}/{name}@{repo}/definition:{path}#{name}");
        assert_eq!(
            run.entities.get(&key).map(String::as_str),
            Some("datastore"),
            "{key}"
        );
        for (subject, predicate, target) in [
            (
                service(name),
                "compose_datastore",
                ClaimTarget::Entity(key.clone()),
            ),
            (key, "datastore_type", ClaimTarget::Value(kind.into())),
        ] {
            let claim = run
                .claims
                .iter()
                .find(|claim| {
                    claim.subject == subject
                        && claim.predicate == predicate
                        && claim.target == target
                })
                .expect("the Compose image identifies a typed datastore");
            assert_architecture_locators(repository.path(), claim, path, compose);
        }
    }
    let prisma = format!("datastore:{repo}/.@{repo}/env:MONGODB_URL");
    assert_eq!(run.entities[&prisma], "datastore");
    assert!(run.claims.iter().any(|claim| claim.subject == prisma
        && claim.predicate == "datastore_type"
        && claim.target == ClaimTarget::Value("document".into())));
    assert_eq!(
        run.entities
            .values()
            .filter(|kind| *kind == "datastore")
            .count(),
        3
    );
    assert_eq!(
        run.entities[&format!("endpoint:{repo}/./http/GET/api/status")],
        "endpoint"
    );
    assert_eq!(
        run.entities["external_host:status.example.com"],
        "external_host"
    );
    assert!(
        run.claims
            .iter()
            .any(|claim| claim.subject == "external_host:status.example.com"
                && claim.predicate == "transport_scheme"
                && claim.target == ClaimTarget::Value("https".into()))
    );
    assert_eq!(run.coverage["docker-compose"].counts["locator_dropped"], 0);
    assert!(run.coverage["docker-compose"].units["parse_error"].contains("broken/compose.yaml"));
}

/// The (subject, key) of every claim with `predicate`, with each piece of its
/// evidence checked to read back from the source file it names.
fn keyed_claims(run: &Run, root: &Path, predicate: &str) -> Vec<(String, serde_json::Value)> {
    run.claims
        .iter()
        .filter(|claim| claim.predicate == predicate)
        .map(|claim| {
            for locator in claim.evidence.iter().map(|e| e.locator.as_code().unwrap()) {
                let source = std::fs::read_to_string(root.join(&locator.path)).unwrap();
                assert_eq!(
                    appintel_model::Locator::from_source(
                        &locator.path,
                        &source,
                        locator.start_byte..locator.end_byte
                    )
                    .as_ref(),
                    Some(locator)
                );
            }
            let appintel_store::ClaimTarget::Value(key) = &claim.target else {
                panic!("{predicate} claim without a key");
            };
            (claim.subject.clone(), serde_json::from_str(key).unwrap())
        })
        .collect()
}

/// Guard patterns from the tuning repositories (`extractors-and-language-coverage.md` §3):
/// next-auth v5's `auth()` from `NextAuth(...)`, express-jwt and jsonwebtoken's
/// `verify`. A handler without one has no guard claim.
#[test]
fn a_guarded_handler_has_an_access_guard_and_an_unguarded_one_has_none() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let root = repository.path();
    let write = |path, code| crate::analysis::tests::source(root, path, code);
    write(
        "package.json",
        r#"{"dependencies":{"next":"*","next-auth":"*","express-jwt":"*","jsonwebtoken":"*"}}"#,
    );
    write(
        "auth.ts",
        r#"import NextAuth from "next-auth";
export const { handlers, auth, signIn } = NextAuth({ providers: [] });
"#,
    );
    write(
        "app/api/notes/route.ts",
        r#"import { auth } from "../../../auth";
export async function GET() {
    const session = await auth();
    return Response.json({ user: session?.user });
}
"#,
    );
    write(
        "app/api/health/route.ts",
        r#"export async function GET() {
    return Response.json({ ok: true });
}
"#,
    );
    write(
        "lib/security.ts",
        r#"import expressJwt from "express-jwt";
import jwt from "jsonwebtoken";
export const isAuthorized = () => expressJwt({ secret: "public" });
export function check(token: string) {
    return jwt.verify(token, "public");
}
export function issue(user: object) {
    return jwt.sign(user, "private");
}
"#,
    );
    let run = analyze_and_export(platform.path(), root).run;
    let mut guards = keyed_claims(&run, root, "access_guard");
    guards.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        guards,
        [
            (
                "function:app/api/notes/route.ts#GET".to_owned(),
                serde_json::json!({"package":"next-auth","operation":"auth"})
            ),
            (
                "function:lib/security.ts#check".to_owned(),
                serde_json::json!({"package":"jsonwebtoken","operation":"verify"})
            ),
            (
                "function:lib/security.ts#isAuthorized".to_owned(),
                serde_json::json!({"package":"express-jwt","operation":"default"})
            ),
        ]
    );
}

/// Next.js middleware sits beside the `app` directory, at the project root
/// or in `src`; its `config.matcher` names the routes it runs on.
#[test]
fn nextjs_middleware_is_recorded_with_its_route_matchers() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let root = repository.path();
    let write = |path, code| crate::analysis::tests::source(root, path, code);
    write(
        "web/package.json",
        r#"{"dependencies":{"next":"*","next-auth":"*"}}"#,
    );
    write(
        "web/src/app/dashboard/route.ts",
        "export async function GET() {\n    return Response.json({});\n}\n",
    );
    write(
        "web/src/middleware.ts",
        r#"import { NextResponse, NextRequest } from "next/server";
export async function middleware(request: NextRequest) {
    return NextResponse.next();
}
export const config = {
    matcher: ["/dashboard/:path*", "/admin"],
};
"#,
    );
    write(
        "web/src/lib/middleware.ts",
        "export function middleware() {\n    return 1;\n}\n",
    );
    let run = analyze_and_export(platform.path(), root).run;
    assert_eq!(
        keyed_claims(&run, root, "middleware"),
        [(
            "function:web/src/middleware.ts#middleware".to_owned(),
            serde_json::json!({"framework":"next_app","matchers":["/dashboard/:path*","/admin"]})
        )]
    );
}

/// `console`, pino and OpenTelemetry span and log attribute calls are sinks
/// on the function that makes them.
#[test]
fn log_and_telemetry_calls_are_sinks_on_their_function() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let root = repository.path();
    let write = |path, code| crate::analysis::tests::source(root, path, code);
    write(
        "package.json",
        r#"{"dependencies":{"pino":"*","@opentelemetry/api":"*","@opentelemetry/api-logs":"*"}}"#,
    );
    write(
        "lib/audit.ts",
        r#"import pino from "pino";
import { trace } from "@opentelemetry/api";
import { logs } from "@opentelemetry/api-logs";
const logger = pino();
const tracer = trace.getTracer("audit");
const otelLogger = logs.getLogger("audit");
export function consoleSink(email: string) {
    console.error("failed for", email);
}
export function pinoSink(email: string) {
    logger.info({ email }, "signed up");
}
export function activeSpanSink(email: string) {
    trace.getActiveSpan()?.setAttribute("user.email", email);
}
export function startedSpanSink(email: string) {
    const span = tracer.startSpan("signup");
    span.setAttributes({ "user.email": email });
    span.end();
}
export function otelLogSink(email: string) {
    otelLogger.emit({ body: "signed up", attributes: { email } });
}
export function notASink(list: string[]) {
    list.push("x");
    logger.child;
}
"#,
    );
    let run = analyze_and_export(platform.path(), root).run;
    let mut sinks = keyed_claims(&run, root, "log_sink");
    sinks.sort_by(|a, b| a.0.cmp(&b.0));
    let expected: Vec<_> = [
        ("activeSpanSink", "opentelemetry", "setAttribute"),
        ("consoleSink", "console", "error"),
        ("otelLogSink", "opentelemetry", "emit"),
        ("pinoSink", "pino", "info"),
        ("startedSpanSink", "opentelemetry", "setAttributes"),
    ]
    .into_iter()
    .map(|(function, library, operation)| {
        (
            format!("function:lib/audit.ts#{function}"),
            serde_json::json!({"library": library, "operation": operation}),
        )
    })
    .collect();
    assert_eq!(sinks, expected);
}

/// The export's text and document after `analyze`, checked against the
/// export's JSON Schema.
fn evaluated_export(platform: &Path, root: &Path) -> (String, serde_json::Value) {
    let folder = DataFolder::open_in(platform, root).unwrap();
    let (status, _, stderr) = run(&folder, &["analyze", "--deterministic-only"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    let (status, json, stderr) = run(&folder, &["export"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    let document: serde_json::Value = serde_json::from_str(&json).unwrap();
    let schema: serde_json::Value = serde_json::from_str(appintel_export::SCHEMA).unwrap();
    let mut schemas = boon::Schemas::new();
    let mut compiler = boon::Compiler::new();
    compiler
        .add_resource("urn:appintel:export", schema)
        .unwrap();
    let index = compiler
        .compile("urn:appintel:export", &mut schemas)
        .unwrap();
    if let Err(error) = schemas.validate(&document, index) {
        panic!("the export breaks its schema: {error}");
    }
    (json, document)
}

/// Requirement 12's result on the export's basis.
fn requirement_12(document: &serde_json::Value) -> &serde_json::Value {
    document["evaluation"]["requirements"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["requirement"] == "gdpr-12")
        .expect("requirement 12 is evaluated")
}

/// The transport encryption row of requirement 12's technical facet, which
/// also holds rows whose checks are not implemented yet.
fn transport_encryption_row(document: &serde_json::Value) -> &serde_json::Value {
    requirement_12(document)["facets"]["technical"]["children"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["label"] == "transport_encryption")
        .expect("the transport row is a child of the technical facet")
}

#[test]
fn a_plaintext_http_call_to_an_external_host_violates_transport_encryption() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    crate::analysis::tests::source(
        repository.path(),
        "sender.ts",
        r#"export function send() {
  fetch("https://pay.example.com/charge");
  fetch("http://api.example.com/orders");
}
"#,
    );
    let (_, document) = evaluated_export(platform.path(), repository.path());
    let result = requirement_12(&document);
    let technical = &result["facets"]["technical"];
    assert_eq!(technical["value"], "violated", "{technical:#}");
    assert_eq!(technical["coverage"]["complete"], false);
    let statement = technical["coverage"]["statement"].as_str().unwrap();
    assert!(
        statement.contains("plaintext http to api.example.com at sender.ts:3:3"),
        "{statement}"
    );
    // Applicability is unknown until scope and personal data are known; the
    // result is still computed (verification section 3.1).
    assert_eq!(result["applicability"]["value"], "unknown");
}

#[test]
fn only_https_calls_leave_transport_encryption_needing_review_with_the_paths_found() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    crate::analysis::tests::source(
        repository.path(),
        "sender.ts",
        r#"export function send(region: string) {
  fetch("https://api.example.com/orders");
  fetch(`https://${region}.example.com/orders`);
  fetch("http://localhost:3000/health");
}
"#,
    );
    let (_, document) = evaluated_export(platform.path(), repository.path());
    let technical = transport_encryption_row(&document);
    assert_eq!(technical["value"], "needs review", "{technical:#}");
    assert_eq!(technical["coverage"]["complete"], false);
    let statement = technical["coverage"]["statement"].as_str().unwrap();
    assert!(
        statement.contains(
            "1 path to 1 external host: function:sender.ts#send to api.example.com (https)"
        ),
        "{statement}"
    );
    assert!(statement.contains("not examined:"), "{statement}");
    assert!(!statement.contains("localhost"), "{statement}");
}

#[test]
fn no_outbound_call_leaves_transport_encryption_needing_review_never_satisfied() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    crate::analysis::tests::source(repository.path(), "lib.ts", "export const x = 1;\n");
    let (_, document) = evaluated_export(platform.path(), repository.path());
    let technical = transport_encryption_row(&document);
    assert_eq!(technical["value"], "needs review", "{technical:#}");
    assert!(
        technical["coverage"]["statement"]
            .as_str()
            .unwrap()
            .contains("0 paths to external hosts"),
        "{technical:#}"
    );
}

/// Security test 5's canaries in a plaintext URL reach neither the stored
/// results nor the export, while the violation is still found.
#[test]
fn redaction_canaries_never_reach_a_result() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    crate::analysis::tests::source(
        repository.path(),
        "sender.ts",
        r#"export function send() {
  fetch("http://canary-user:CANARY-PASSWORD-7f3a@api.example.com/CANARY-PATH-91c2?token=CANARY-URL-TOKEN-0d4e");
}
"#,
    );
    let (json, document) = evaluated_export(platform.path(), repository.path());
    assert_eq!(
        requirement_12(&document)["facets"]["technical"]["value"],
        "violated"
    );
    for canary in ["CANARY", "canary-user"] {
        assert!(!json.contains(canary), "the export carries {canary}");
    }
}

#[test]
fn a_second_analysis_of_an_unchanged_repository_reuses_its_results() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    crate::analysis::tests::source(
        repository.path(),
        "sender.ts",
        "export function send() {\n  fetch(\"http://api.example.com/orders\");\n}\n",
    );
    let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
    let (status, first, stderr) = run(&folder, &["analyze", "--deterministic-only"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    let (status, second, stderr) = run(&folder, &["analyze", "--deterministic-only"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    assert!(
        first.contains("Evaluated 5 requirements on basis ") && first.contains("(evaluated)"),
        "{first}"
    );
    assert!(second.contains("(reused)"), "{second}");
    let basis = |out: &str| {
        out.split("on basis ")
            .nth(1)
            .and_then(|rest| rest.split(' ').next())
            .map(str::to_owned)
    };
    assert_eq!(basis(&first), basis(&second));
    // An approved decision record is a new basis. (An approved hash whose
    // context or record is not found is not: #145, #146.)
    use crate::decisions_tests::{JUDGEMENT, record, record_hash};
    record(&folder, "judgement.yaml", JUDGEMENT);
    let config = format!(
        "[repositories.\"{}\"]\napproved_decision_hashes = [\"{}\"]\n",
        repository.path().canonicalize().unwrap().display(),
        record_hash(&folder, "judgement.yaml")
    );
    std::fs::write(folder.path().unwrap().join("config.toml"), config).unwrap();
    let (status, third, stderr) = run(&folder, &["analyze", "--deterministic-only"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    assert!(third.contains("(evaluated)"), "{third}");
    assert_ne!(basis(&third), basis(&first));
}

/// Retention mechanisms (#154): `vercel.json` crons target a route path,
/// `node-cron` and `cron` schedules target their handler's call-edge target.
#[test]
fn schedules_are_recorded_with_their_handler_and_every_locator_reads_back() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let root = repository.path();
    let write = |path, code| crate::analysis::tests::source(root, path, code);
    write(
        "package.json",
        r#"{"dependencies":{"next":"*","node-cron":"*","cron":"*"}}"#,
    );
    write(
        "vercel.json",
        r#"{
  "crons": [
    { "path": "/api/cron/cleanup", "schedule": "0 3 * * *" },
    { "path": "/api/cron/digest?kind=weekly", "schedule": "0 8 * * 1" }
  ]
}
"#,
    );
    write(
        "jobs/cleanup.ts",
        r#"export async function purgeOldUsers() {}
"#,
    );
    write(
        "jobs/index.ts",
        r#"import cron from "node-cron";
import { CronJob } from "cron";
import { purgeOldUsers } from "./cleanup";
export function start(expression: string) {
    cron.schedule("0 2 * * *", purgeOldUsers);
    cron.schedule("*/5 * * * *", () => {});
    cron.schedule(expression, purgeOldUsers);
    new CronJob("0 4 * * *", purgeOldUsers);
    CronJob.from({ cronTime: "0 5 * * *", onTick: purgeOldUsers });
    cron.validate("0 1 * * *");
}
"#,
    );
    let run = analyze_and_export(platform.path(), root).run;
    let mut schedules: Vec<_> = keyed_claims(&run, root, "schedule")
        .into_iter()
        .map(|(_, key)| key.to_string())
        .collect();
    schedules.sort();
    let expected = |scheduler: &str, expression: &str, target: &str| {
        serde_json::json!({"scheduler": scheduler, "expression": expression, "target": target})
            .to_string()
    };
    let mut expected = vec![
        expected("vercel_cron", "0 3 * * *", "/api/cron/cleanup"),
        expected("vercel_cron", "0 8 * * 1", "/api/cron/digest?kind=weekly"),
        expected(
            "node_cron",
            "0 2 * * *",
            "repo:jobs/cleanup.ts#purgeOldUsers",
        ),
        expected(
            "node_cron",
            "*/5 * * * *",
            "repo:jobs/index.ts#start.<anonymous:0>",
        ),
        expected(
            "node_cron",
            "unresolved",
            "repo:jobs/cleanup.ts#purgeOldUsers",
        ),
        expected("cron", "0 4 * * *", "repo:jobs/cleanup.ts#purgeOldUsers"),
        expected("cron", "0 5 * * *", "repo:jobs/cleanup.ts#purgeOldUsers"),
    ];
    expected.sort();
    assert_eq!(schedules, expected);
}

/// Redis expiries (#154): ioredis `set(.., "EX", n)`, node-redis
/// `set(.., { EX: n })` and `expire(key, n)`.
#[test]
fn redis_expiry_arguments_are_recorded_and_every_locator_reads_back() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let root = repository.path();
    let write = |path, code| crate::analysis::tests::source(root, path, code);
    write(
        "package.json",
        r#"{"dependencies":{"ioredis":"*","redis":"*"}}"#,
    );
    write(
        "lib/cache.ts",
        r#"import Redis from "ioredis";
import { createClient } from "redis";
const redis = new Redis();
const client = createClient();
export async function remember(key: string, value: string, ttl: number) {
    await redis.set(key, value, "EX", 3600);
    await redis.set(key, value, "EX", ttl);
    await redis.expire(key, 60);
    await client.set(key, value, { EX: 120 });
    await client.expire(key, ttl);
    await redis.set(key, value);
    await redis.get(key);
}
"#,
    );
    let run = analyze_and_export(platform.path(), root).run;
    let mut found: Vec<_> = keyed_claims(&run, root, "expiry_setting")
        .into_iter()
        .map(|(_, key)| key.to_string())
        .collect();
    found.sort();
    let one = |package: &str, operation: &str, seconds: &str| {
        serde_json::json!({"package": package, "operation": operation, "seconds": seconds})
            .to_string()
    };
    let mut expected = vec![
        one("ioredis", "set", "3600"),
        one("ioredis", "set", "unresolved"),
        one("ioredis", "expire", "60"),
        one("redis", "set", "120"),
        one("redis", "expire", "unresolved"),
    ];
    expected.sort();
    assert_eq!(found, expected);
}

/// TLS verification turned off in code: `rejectUnauthorized: false` and the
/// `NODE_TLS_REJECT_UNAUTHORIZED` variable set to `0`. Other values do not count.
#[test]
fn tls_verification_turned_off_in_code_is_recorded() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let root = repository.path();
    let write = |path, code| crate::analysis::tests::source(root, path, code);
    write("package.json", r#"{"dependencies":{}}"#);
    write(
        "lib/tls.ts",
        r#"import https from "https";
export const agent = new https.Agent({ rejectUnauthorized: false });
export const strict = new https.Agent({ rejectUnauthorized: true });
export function relax() {
    process.env.NODE_TLS_REJECT_UNAUTHORIZED = "0";
}
export function relaxBracket() {
    process.env["NODE_TLS_REJECT_UNAUTHORIZED"] = 0;
}
export function keep() {
    process.env.NODE_TLS_REJECT_UNAUTHORIZED = "1";
    process.env.OTHER = "0";
    const unrelated = { NODE_TLS_REJECT_UNAUTHORIZED: "0" };
}
"#,
    );
    let run = analyze_and_export(platform.path(), root).run;
    let mut found = keyed_claims(&run, root, "tls_verification_disabled");
    found.sort_by(|a, b| a.0.cmp(&b.0));
    let setting = |s: &str| serde_json::json!({ "setting": s });
    assert_eq!(
        found,
        [
            ("file:lib/tls.ts".to_owned(), setting("rejectUnauthorized")),
            (
                "function:lib/tls.ts#relax".to_owned(),
                setting("NODE_TLS_REJECT_UNAUTHORIZED")
            ),
            (
                "function:lib/tls.ts#relaxBracket".to_owned(),
                setting("NODE_TLS_REJECT_UNAUTHORIZED")
            ),
        ]
    );
}

/// A field accessed directly in a log sink's arguments (itself, in an object
/// literal, a template or a concatenation) is recorded with the sink. A value
/// copied to a variable first, and an environment read, are not.
#[test]
fn data_field_accesses_in_log_sink_arguments_are_recorded() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let root = repository.path();
    let write = |path, code| crate::analysis::tests::source(root, path, code);
    write("package.json", r#"{"dependencies":{"pino":"*"}}"#);
    write(
        "lib/log.ts",
        r#"import pino from "pino";
const logger = pino();
export function direct(user: any) {
    logger.info(user.email);
}
export function nested(user: any) {
    logger.warn({ to: user.email, id: 1 }, "sent " + user.name);
}
export function template(user: any) {
    console.log(`hi ${user.phone}`);
}
export function copied(user: any) {
    const email = user.email;
    logger.info(email);
}
export function environment() {
    console.log(process.env.NODE_ENV);
}
export function notASink(user: any) {
    return [user.email].join(",");
}
"#,
    );
    let run = analyze_and_export(platform.path(), root).run;
    let mut found = keyed_claims(&run, root, "log_field_access");
    found.sort_by(|a, b| (&a.0, a.1.to_string()).cmp(&(&b.0, b.1.to_string())));
    let access = |function: &str, library: &str, operation: &str, path: &str| {
        (
            format!("function:lib/log.ts#{function}"),
            serde_json::json!({"library": library, "operation": operation, "path": path}),
        )
    };
    assert_eq!(
        found,
        [
            access("direct", "pino", "info", "$.email"),
            access("nested", "pino", "warn", "$.email"),
            access("nested", "pino", "warn", "$.name"),
            access("template", "console", "log", "$.phone"),
        ]
    );
}

/// Express `use` registrations and routes carry their router and 0-based
/// order among that router's registrations, in source order; a guard counts
/// for a route only when its order is lower on the same router. `use` calls
/// that only mount a router are not middleware.
#[test]
fn express_registrations_carry_their_router_and_order() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let root = repository.path();
    let write = |path, code| crate::analysis::tests::source(root, path, code);
    write(
        "package.json",
        r#"{"dependencies":{"express":"*","express-jwt":"*"}}"#,
    );
    write(
        "server.ts",
        r#"import express from "express";
import { expressjwt } from "express-jwt";
const app = express();
const router = express.Router();
app.get("/early", handler);
app.use(expressjwt({ secret: "s", algorithms: ["HS256"] }));
app.get("/late", handler);
app.use("/api", router);
app.use("/admin", requireAuth);
router.use(requireAuth);
router.get("/x", handler);
function handler(req: any, res: any) {
    res.send("ok");
}
function requireAuth(req: any, res: any, next: any) {
    next();
}
"#,
    );
    let run = analyze_and_export(platform.path(), root).run;
    let order = |value: &serde_json::Value| value["registration"]["order"].as_u64().unwrap();
    let keys = |predicate: &str| {
        let mut keys: Vec<_> = keyed_claims(&run, root, predicate)
            .into_iter()
            .map(|(_, key)| key)
            .collect();
        keys.sort_by_key(|key| (key["registration"]["router"].to_string(), order(key)));
        keys
    };
    let registration = |router: &str, order: u64| serde_json::json!({"router": format!("repo:server.ts#{router}"), "order": order});
    let route = |path: &str, router: &str, order: u64| {
        serde_json::json!({"framework":"express","method":"GET","path":path,
            "registration": registration(router, order)})
    };
    assert_eq!(
        keys("route_handler"),
        [
            route("/early", "app", 0),
            route("/late", "app", 2),
            route("/api/x", "router", 1),
        ]
    );
    let middleware = |matchers: &[&str], router: &str, order: u64| {
        serde_json::json!({"framework":"express","matchers":matchers,
            "registration": registration(router, order)})
    };
    assert_eq!(
        keys("middleware"),
        [
            middleware(&[], "app", 1),
            middleware(&["/admin"], "app", 4),
            middleware(&[], "router", 0),
        ]
    );
    assert_eq!(
        keys("access_guard"),
        [
            serde_json::json!({"package":"express-jwt","operation":"expressjwt",
            "registration": registration("app", 1)})
        ]
    );
}

/// A catalogue in the pack's format that maps `mailer-sdk` to one entry,
/// retrieved on 2000-01-01.
const MAILER_CATALOGUE: &str = r#"{
  "packages": {"mailer-sdk": "mailer"},
  "prefixes": {},
  "entries": {
    "mailer": {
      "organisation": "Mailer Inc.",
      "legal_seat": "US",
      "offered_regions": [],
      "processing_locations": ["US"],
      "recipient_categories": ["email delivery"],
      "region_fixes_processing": false,
      "provenance": {
        "source_url": "https://mailer.example/dpa",
        "retrieved": "2000-01-01",
        "limitations": "Names no sub-processors."
      },
      "status": "vendor_claim"
    }
  }
}"#;

/// A repository that calls a `mailer-sdk` client, its data folder, and the
/// path of a catalogue file outside the repository.
fn mailer_repository() -> (
    tempfile::TempDir,
    tempfile::TempDir,
    DataFolder,
    std::path::PathBuf,
) {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let write = |path, text| crate::analysis::tests::source(repository.path(), path, text);
    write("package.json", r#"{"dependencies":{"mailer-sdk":"*"}}"#);
    write(
        "send.ts",
        "import Mailer from \"mailer-sdk\";\nconst mailer = new Mailer();\nexport function send(body: string) {\n  mailer.messages.create(body);\n}\n",
    );
    let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
    let catalogue = folder.path().unwrap().join("catalogue.json");
    std::fs::write(&catalogue, MAILER_CATALOGUE).unwrap();
    (platform, repository, folder, catalogue)
}

/// Writes the repository's table in the trusted `config.toml`.
fn trust(folder: &DataFolder, settings: &str) {
    let config = format!(
        "[repositories.\"{}\"]\n{settings}",
        folder.repository().canonicalize().unwrap().display()
    );
    std::fs::write(folder.path().unwrap().join("config.toml"), config).unwrap();
}

/// `analyze` then `export`: analyze's output and diagnostics, and the
/// exported document.
fn analyze_then_export(folder: &DataFolder) -> (String, String, appintel_export::Document) {
    let (status, output, stderr) = run(folder, &["analyze", "--deterministic-only"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    let (status, json, export_stderr) = run(folder, &["export"]);
    assert_eq!(status, ExitCode::SUCCESS, "{export_stderr}");
    (output, stderr, serde_json::from_str(&json).unwrap())
}

fn mailer_sdk_calls(document: &appintel_export::Document) -> usize {
    document
        .run
        .claims
        .iter()
        .filter(|claim| {
            claim.predicate == "outbound_call"
                && matches!(&claim.target, appintel_store::ClaimTarget::Value(key) if key.contains("\"mailer-sdk\""))
        })
        .count()
}

#[test]
fn the_trusted_catalogue_replaces_the_embedded_one_and_a_repository_path_is_ignored() {
    let (_platform, repository, folder, catalogue) = mailer_repository();
    std::fs::write(
        repository.path().join(".appintel.toml"),
        format!("provider_catalogue = \"{}\"\n", catalogue.display()),
    )
    .unwrap();
    let (_, stderr, document) = analyze_then_export(&folder);
    assert!(
        stderr.contains("ignored repository setting provider_catalogue"),
        "{stderr}"
    );
    assert_eq!(mailer_sdk_calls(&document), 0);
    assert_eq!(
        document.evaluation.basis.catalogue_hash,
        appintel_pack::Catalogue::embedded().sha256
    );

    // Changing the catalogue re-extracts and re-evaluates.
    trust(
        &folder,
        &format!("provider_catalogue = \"{}\"\n", catalogue.display()),
    );
    let (output, _, document) = analyze_then_export(&folder);
    assert!(output.contains("(evaluated)"), "{output}");
    assert_eq!(
        document.run.coverage["appintel-extractor-ts"].counts["reused"],
        0
    );
    assert_eq!(mailer_sdk_calls(&document), 2);
    assert_eq!(
        document.evaluation.basis.catalogue_hash,
        appintel_model::content_sha256(MAILER_CATALOGUE.as_bytes())
    );
    // An unchanged catalogue reuses both.
    let (output, _, document) = analyze_then_export(&folder);
    assert!(output.contains("(reused)"), "{output}");
    assert_eq!(
        document.run.coverage["appintel-extractor-ts"].counts["reused"],
        1
    );
}

#[test]
fn an_invalid_trusted_catalogue_fails_the_analysis() {
    let (_platform, _repository, folder, catalogue) = mailer_repository();
    std::fs::write(&catalogue, "{").unwrap();
    trust(
        &folder,
        &format!("provider_catalogue = \"{}\"\n", catalogue.display()),
    );
    let (status, _, stderr) = run(&folder, &["analyze", "--deterministic-only"]);
    assert_eq!(status, ExitCode::FAILURE);
    assert!(stderr.contains("provider catalogue"), "{stderr}");
}

#[test]
fn changing_the_freshness_period_re_evaluates_with_the_stale_entries_in_the_basis() {
    let (_platform, _repository, folder, catalogue) = mailer_repository();
    let path = format!("provider_catalogue = \"{}\"\n", catalogue.display());
    // Fresh: the period is longer than any date this test runs on.
    trust(
        &folder,
        &format!("{path}catalogue_freshness_days = 4000000000\n"),
    );
    let (_, _, fresh) = analyze_then_export(&folder);
    assert!(fresh.evaluation.basis.stale_catalogue_entries.is_empty());
    // The default period (365 days) makes the 2000-01-01 entry stale.
    trust(&folder, &path);
    let (output, _, stale) = analyze_then_export(&folder);
    assert!(output.contains("(evaluated)"), "{output}");
    assert_eq!(
        stale.evaluation.basis.stale_catalogue_entries,
        BTreeSet::from(["mailer".to_owned()])
    );
    assert_eq!(fresh.run.snapshot, stale.run.snapshot);
    assert_ne!(fresh.evaluation.basis_id, stale.evaluation.basis_id);
}

/// #161: a question keeps its identity across runs. A second analysis after
/// an edit is a new run on a new snapshot, and raises the same questions, by
/// identity, each with its kind and typed answer schema.
#[test]
fn the_same_question_keeps_its_identity_across_two_runs() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let write = |text| crate::analysis::tests::source(repository.path(), "lib.ts", text);
    write("export const x = 1;\n");
    let (_, first) = evaluated_export(platform.path(), repository.path());
    write("export const x = 2;\n");
    let (_, second) = evaluated_export(platform.path(), repository.path());
    assert_ne!(first["run"]["id"], second["run"]["id"]);
    assert_ne!(
        first["evaluation"]["basis_id"],
        second["evaluation"]["basis_id"]
    );
    let questions = |document: &serde_json::Value| -> Vec<appintel_store::OpenQuestion> {
        serde_json::from_value(document["evaluation"]["questions"].clone()).unwrap()
    };
    let ids =
        |document| -> BTreeSet<String> { questions(document).iter().map(|q| q.id()).collect() };
    let repository_key = first["run"]["snapshot"]["repository"].as_str().unwrap();
    let scope = format!("question:gdpr:scope/system:{repository_key}@declarations");
    assert!(ids(&first).contains(&scope), "{:#?}", ids(&first));
    assert_eq!(ids(&first), ids(&second));
    let scope = questions(&second)
        .into_iter()
        .find(|q| q.id() == scope)
        .unwrap();
    assert_eq!(scope.kind, appintel_store::QuestionKind::MissingDeclaration);
    assert_eq!(
        scope.answer,
        appintel_store::AnswerSchema::YesNoWithReference
    );
}

/// The extractor input set the run's structural index is kept under.
fn input_set(store: &SqliteStore, run: &str) -> String {
    store
        .run_inputs(run)
        .unwrap()
        .into_iter()
        .find(|input| input.kind == "extractor_input_set")
        .expect("the run records its extractor input set")
        .version
}
