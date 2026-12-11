//! Requirement 12's security rows through the CLI (#156): TLS verification
//! off joins the transport check, encryption at rest is declared only,
//! access control resolves guards to endpoints, and personal data in logs is
//! violated on a classified field written in a log sink's arguments. Each
//! row reaches every value it admits, and the rows that are never automatic
//! never report violated.

use super::*;
use crate::analysis::tests::source;
use crate::cli_tests::run;
use crate::context_tests::{declare, section, version};
use crate::decisions_tests::{record, record_hash};

const PACKAGE: &str = r#"{"name":"app","dependencies":{"express":"*","jsonwebtoken":"*","next":"*","@prisma/client":"*"}}"#;
const SCHEMA: &str = "datasource db {\n  provider = \"postgresql\"\n  url = env(\"DATABASE_URL\")\n}\nmodel User {\n  id Int @id\n  email String\n}\n";

fn analyse(platform: &Path, repository: &Path) -> DataFolder {
    let folder = DataFolder::open_in(platform, repository).unwrap();
    let (code, _, stderr) = run(&folder, &["analyze", "--deterministic-only"]);
    assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
    folder
}

/// A repository with the given files, analysed.
fn analysed(platform: &Path, repository: &Path, files: &[(&str, &str)]) -> DataFolder {
    source(repository, "package.json", PACKAGE);
    for (path, content) in files {
        source(repository, path, content);
    }
    analyse(platform, repository)
}

/// A row of requirement 12's technical facet, from the export.
fn row(folder: &DataFolder, label: &str) -> serde_json::Value {
    let (code, json, stderr) = run(folder, &["export"]);
    assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
    let document: serde_json::Value = serde_json::from_str(&json).unwrap();
    let requirement = (document["evaluation"]["requirements"]
        .as_array()
        .unwrap()
        .iter())
    .find(|r| r["requirement"] == "gdpr-12")
    .unwrap();
    (requirement["facets"]["technical"]["children"]
        .as_array()
        .unwrap()
        .iter())
    .find(|c| c["label"] == label)
    .unwrap_or_else(|| panic!("no row {label}"))
    .clone()
}

fn value(row: &serde_json::Value) -> &str {
    row["value"].as_str().unwrap()
}

fn statement(row: &serde_json::Value) -> &str {
    row["coverage"]["statement"].as_str().unwrap()
}

/// Whether the row's statement lists `endpoint` among the endpoints that
/// are `name` ("guarded", "unguarded" or "unresolved").
fn listed(row: &serde_json::Value, name: &str, endpoint: &str) -> bool {
    let marker = format!("; {name}: ");
    let text = statement(row);
    text.find(&marker).is_some_and(|at| {
        let rest = &text[at + marker.len()..];
        rest.split("; ")
            .next()
            .unwrap()
            .split(", ")
            .any(|e| e == endpoint)
    })
}

fn trust(folder: &DataFolder, repository: &Path, lines: &str) {
    let config = format!(
        "[repositories.\"{}\"]\n{lines}\n",
        repository.canonicalize().unwrap().display()
    );
    std::fs::write(folder.path().unwrap().join("config.toml"), config).unwrap();
}

// Transport: TLS verification turned off

#[test]
fn verification_turned_off_violates_transport_encryption_when_a_path_exists() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = analysed(
        platform.path(),
        repository.path(),
        &[(
            "client.ts",
            "import https from \"https\";\nexport function call() {\n  const agent = new https.Agent({ rejectUnauthorized: false });\n  fetch(\"https://api.example.com/orders\");\n}\n",
        )],
    );
    let transport = row(&folder, "transport_encryption");
    assert_eq!(value(&transport), "violated", "{transport:#}");
    assert!(
        statement(&transport)
            .contains("certificate verification disabled (rejectUnauthorized) at client.ts:3:"),
        "{transport:#}"
    );
}

#[test]
fn the_environment_setting_turning_verification_off_violates_it_too() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = analysed(
        platform.path(),
        repository.path(),
        &[(
            "client.ts",
            "process.env.NODE_TLS_REJECT_UNAUTHORIZED = \"0\";\nexport function call() {\n  fetch(\"https://api.example.com/orders\");\n}\n",
        )],
    );
    let transport = row(&folder, "transport_encryption");
    assert_eq!(value(&transport), "violated", "{transport:#}");
    assert!(
        statement(&transport).contains("(NODE_TLS_REJECT_UNAUTHORIZED) at client.ts:1:"),
        "{transport:#}"
    );
}

#[test]
fn verification_turned_off_without_a_path_to_an_external_host_needs_review() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = analysed(
        platform.path(),
        repository.path(),
        &[(
            "client.ts",
            "import https from \"https\";\nexport const agent = new https.Agent({ rejectUnauthorized: false });\n",
        )],
    );
    let transport = row(&folder, "transport_encryption");
    assert_eq!(value(&transport), "needs review", "{transport:#}");
    assert!(
        statement(&transport).contains("with no path to an external host found"),
        "{transport:#}"
    );
}

// Personal data in logs

#[test]
fn a_classified_field_in_a_log_call_violates_and_others_need_review() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = analysed(
        platform.path(),
        repository.path(),
        &[(
            "log.ts",
            "export function a(user: { email: string }) {\n  console.log(\"signed up\", user.email);\n}\n",
        )],
    );
    let logs = row(&folder, "no_personal_data_in_logs");
    assert_eq!(value(&logs), "violated", "{logs:#}");
    assert!(
        statement(&logs).contains("email (user.contact.email) reaches console.log at log.ts:2:"),
        "{logs:#}"
    );
    assert_eq!(logs["coverage"]["complete"], false);

    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = analysed(
        platform.path(),
        repository.path(),
        &[(
            "log.ts",
            "export function a(order: { total: number }) {\n  console.log(\"paid\", order.total);\n}\n",
        )],
    );
    let logs = row(&folder, "no_personal_data_in_logs");
    assert_eq!(value(&logs), "needs review", "{logs:#}");
    assert!(
        statement(&logs).contains("1 field access written directly in log sink arguments"),
        "{logs:#}"
    );
}

#[test]
fn no_log_call_at_all_still_needs_review_never_satisfied() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = analysed(
        platform.path(),
        repository.path(),
        &[("lib.ts", "export const x = 1;\n")],
    );
    let logs = row(&folder, "no_personal_data_in_logs");
    assert_eq!(value(&logs), "needs review", "{logs:#}");
    assert!(statement(&logs).contains("0 field accesses"), "{logs:#}");
}

/// The owner's ruling on #165 (D3): a file outside the trusted analysis
/// scope never contributes to a requirement result, and the same file inside
/// it does. A scope change re-evaluates, so no stale result is reused.
#[test]
fn a_file_outside_the_analysis_scope_does_not_contribute_to_requirement_results() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    // In scope by default: scripts are analysed.
    let folder = analysed(
        platform.path(),
        repository.path(),
        &[
            (
                "scripts/seed.ts",
                "export function seed(user: { email: string }) {\n  console.log(\"seeded\", user.email);\n}\n",
            ),
            ("lib.ts", "export const x = 1;\n"),
        ],
    );
    let logs = row(&folder, "no_personal_data_in_logs");
    assert_eq!(value(&logs), "violated", "{logs:#}");
    assert!(statement(&logs).contains("scripts/seed.ts:2:"), "{logs:#}");

    let analyze = |extra: &[&str]| -> (String, appintel_export::Document) {
        let mut args = vec!["analyze", "--deterministic-only"];
        args.extend_from_slice(extra);
        let (code, summary, stderr) = run(&folder, &args);
        assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
        let (code, json, stderr) = run(&folder, &["export"]);
        assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
        (summary, serde_json::from_str(&json).unwrap())
    };

    // Out of scope: the same file no longer decides the row, and coverage
    // records it as not examined.
    let (summary, document) = analyze(&["--exclude", "(^|/)scripts/"]);
    assert!(!summary.contains("(reused)"), "{summary}");
    let logs = row(&folder, "no_personal_data_in_logs");
    assert_eq!(value(&logs), "needs review", "{logs:#}");
    assert!(!statement(&logs).contains("scripts/seed.ts"), "{logs:#}");
    let scope = &document.run.coverage["scope"];
    assert!(
        scope.units["not_examined"].contains("scripts/seed.ts"),
        "{scope:?}"
    );
    assert!(!scope.units["not_examined"].contains("lib.ts"), "{scope:?}");
    assert!(scope.detail.contains("(^|/)scripts/"), "{scope:?}");
    let report = platform.path().join("report.md");
    let (text, _) = crate::report_tests::report(&folder, &report);
    assert!(
        text.contains("1 path outside the analysis scope was not examined"),
        "{text}"
    );

    // Back in scope: violated again, the out-of-scope result is not reused.
    let (_, document) = analyze(&[]);
    assert!(!document.run.coverage.contains_key("scope"));
    let logs = row(&folder, "no_personal_data_in_logs");
    assert_eq!(value(&logs), "violated", "{logs:#}");
}

// Encryption at rest

fn prisma_only(platform: &Path, repository: &Path, schema: &str) -> DataFolder {
    analysed(platform, repository, &[("prisma/schema.prisma", schema)])
}

#[test]
fn encryption_at_rest_needs_review_without_datastores_and_is_unknown_when_undeclared() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = analysed(
        platform.path(),
        repository.path(),
        &[("lib.ts", "export const x = 1;\n")],
    );
    let rest = row(&folder, "encryption_at_rest");
    assert_eq!(value(&rest), "needs review", "{rest:#}");
    assert!(
        statement(&rest).contains("datastores found: 0 items"),
        "{rest:#}"
    );

    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = prisma_only(platform.path(), repository.path(), SCHEMA);
    let rest = row(&folder, "encryption_at_rest");
    assert_eq!(value(&rest), "unknown", "{rest:#}");
    assert!(
        statement(&rest).contains("declared measures only"),
        "{rest:#}"
    );
}

#[test]
fn a_declared_measure_satisfies_encryption_at_rest_once_approved() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = prisma_only(platform.path(), repository.path(), SCHEMA);
    declare(
        &folder,
        "encryption_at_rest:\n  - datastore: app\n    measure: provider default disk encryption\n",
    );
    // A declaration counts only once approved.
    assert_eq!(value(&row(&folder, "encryption_at_rest")), "unknown");

    trust(
        &folder,
        repository.path(),
        &format!("approved_context_hash = \"{}\"", version(&folder)),
    );
    let rest = row(&folder, "encryption_at_rest");
    assert_eq!(value(&rest), "satisfied", "{rest:#}");
}

#[test]
fn a_datastore_verified_to_hold_no_personal_data_is_not_applicable_never_violated() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = prisma_only(
        platform.path(),
        repository.path(),
        &SCHEMA.replace("  email String\n", "  title String\n"),
    );
    let (_, json, _) = run(&folder, &["export"]);
    let document: serde_json::Value = serde_json::from_str(&json).unwrap();
    let datastore = (document["run"]["entities"].as_object().unwrap().iter())
        .find(|(_, kind)| *kind == "datastore")
        .unwrap()
        .0
        .clone();
    assert_eq!(value(&row(&folder, "encryption_at_rest")), "unknown");
    record(
        &folder,
        "store.yaml",
        &format!(
            "kind: manual_verification\nclaim_type: personal_data_signal\nsubject: \"{datastore}\"\n\
             established: holds no personal data\nmethod: read the schema\n\
             by: Dana Reviewer\ndate: 2026-12-11\n\
             rationale: The store holds product titles only.\nevidence: [prisma/schema.prisma]\n"
        ),
    );
    let hash = record_hash(&folder, "store.yaml");
    trust(
        &folder,
        repository.path(),
        &format!("approved_decision_hashes = [\"{hash}\"]"),
    );
    let rest = row(&folder, "encryption_at_rest");
    assert_eq!(value(&rest), "not applicable", "{rest:#}");
}

// Access control on endpoints

const EXPRESS_HEAD: &str = "import express from \"express\";\nimport jwt from \"jsonwebtoken\";\nimport { PrismaClient } from \"@prisma/client\";\nconst prisma = new PrismaClient();\nconst app = express();\n";

fn express(platform: &Path, repository: &Path, routes: &str) -> DataFolder {
    analysed(
        platform,
        repository,
        &[
            ("prisma/schema.prisma", SCHEMA),
            ("server.ts", &format!("{EXPRESS_HEAD}{routes}")),
        ],
    )
}

const GUARDED_IN_HANDLER: &str = "app.get(\"/me\", async (req, res) => { jwt.verify(\"t\", \"s\"); res.json(await prisma.user.findMany()); });\n";
const USE_GUARD: &str = "app.use(\"/admin\", (req, res, next) => { jwt.verify(req.headers.authorization, \"s\"); next(); });\n";
const ADMIN_ROUTE: &str =
    "app.get(\"/admin/users\", async (req, res) => { res.json(await prisma.user.findMany()); });\n";
const SIGNUP: &str = "app.post(\"/signup\", async (req, res) => { res.json(await prisma.user.create({ data: {} })); });\n";
const HEALTH: &str = "app.get(\"/health\", (req, res) => res.send(\"ok\"));\n";

#[test]
fn every_endpoint_guarded_satisfies_even_when_eligibility_is_unknown() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let routes = format!("{USE_GUARD}{ADMIN_ROUTE}{GUARDED_IN_HANDLER}");
    let folder = express(platform.path(), repository.path(), &routes);
    let access = row(&folder, "access_control_on_endpoints");
    assert_eq!(value(&access), "satisfied", "{access:#}");
    assert!(
        statement(&access).contains("2 guarded, 0 unguarded, 0 unresolved"),
        "{access:#}"
    );

    // A guard in a handler satisfies it though the handler's use of personal
    // data was never resolved.
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = express(
        platform.path(),
        repository.path(),
        "app.get(\"/ping\", (req, res) => { jwt.verify(\"t\", \"s\"); res.send(\"ok\"); });\n",
    );
    let access = row(&folder, "access_control_on_endpoints");
    assert_eq!(value(&access), "satisfied", "{access:#}");
    assert!(listed(&access, "guarded", "GET /ping"), "{access:#}");
}

#[test]
fn an_unguarded_endpoint_confirmed_to_handle_personal_data_needs_review_never_violated() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let routes = format!("{USE_GUARD}{ADMIN_ROUTE}{SIGNUP}");
    let folder = express(platform.path(), repository.path(), &routes);
    let access = row(&folder, "access_control_on_endpoints");
    assert_eq!(value(&access), "needs review", "{access:#}");
    assert!(listed(&access, "unguarded", "POST /signup"), "{access:#}");
    assert!(listed(&access, "guarded", "GET /admin/users"), "{access:#}");
    assert!(
        statement(&access).contains(
            "over the 2 confirmed to handle personal data: 1 guarded, 1 unguarded, 0 unresolved"
        ),
        "{access:#}"
    );
}

#[test]
fn an_unguarded_endpoint_whose_handling_is_unresolved_is_unknown() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let routes = format!("{HEALTH}{USE_GUARD}{ADMIN_ROUTE}");
    let folder = express(platform.path(), repository.path(), &routes);
    let access = row(&folder, "access_control_on_endpoints");
    assert_eq!(value(&access), "unknown", "{access:#}");
    assert!(listed(&access, "unguarded", "GET /health"), "{access:#}");
    assert!(listed(&access, "guarded", "GET /admin/users"), "{access:#}");
}

#[test]
fn a_guard_registered_after_a_route_or_for_another_path_does_not_guard_it() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    // `/before` precedes the use call; `/other` is outside its matcher.
    let routes = format!(
        "app.get(\"/before/admin\", async (req, res) => {{ res.json(await prisma.user.findMany()); }});\n{USE_GUARD}\
         app.get(\"/other\", async (req, res) => {{ res.json(await prisma.user.findMany()); }});\n{ADMIN_ROUTE}"
    );
    let folder = express(platform.path(), repository.path(), &routes);
    let access = row(&folder, "access_control_on_endpoints");
    assert!(
        listed(&access, "unguarded", "GET /before/admin"),
        "{access:#}"
    );
    assert!(listed(&access, "unguarded", "GET /other"), "{access:#}");
    assert!(listed(&access, "guarded", "GET /admin/users"), "{access:#}");
    assert!(
        statement(&access).contains("over all 3 endpoints: 1 guarded, 2 unguarded, 0 unresolved"),
        "{access:#}"
    );
}

#[test]
fn a_route_on_a_router_that_is_not_bound_to_a_variable_is_unresolved() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let routes = "express().get(\"/signup\", async (req, res) => { res.json(await prisma.user.findMany()); });\n";
    let folder = express(platform.path(), repository.path(), routes);
    let access = row(&folder, "access_control_on_endpoints");
    assert!(
        statement(&access).contains("over all 1 endpoint: 0 guarded, 0 unguarded, 1 unresolved"),
        "{access:#}"
    );
    assert!(listed(&access, "unresolved", "GET /signup"), "{access:#}");
    assert_eq!(value(&access), "unknown", "{access:#}");
}

#[test]
fn a_guard_under_a_non_literal_path_never_guards_a_route_after_it() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let routes = format!(
        "const prefixVar = process.env.PREFIX;\napp.use(prefixVar, (req, res, next) => {{ jwt.verify(\"t\", \"s\"); next(); }});\n{SIGNUP}"
    );
    let folder = express(platform.path(), repository.path(), &routes);
    let access = row(&folder, "access_control_on_endpoints");
    assert_eq!(value(&access), "unknown", "{access:#}");
    assert!(listed(&access, "unresolved", "POST /signup"), "{access:#}");
    assert!(!listed(&access, "guarded", "POST /signup"), "{access:#}");
}

const NEXT_MIDDLEWARE: &str = "import jwt from \"jsonwebtoken\";\nexport default function middleware(req: unknown) {\n  return jwt.verify(\"x\", \"s\");\n}\n";

fn next_app(platform: &Path, repository: &Path, config: &str) -> DataFolder {
    analysed(
        platform,
        repository,
        &[
            ("middleware.ts", &format!("{NEXT_MIDDLEWARE}{config}")),
            (
                "app/dashboard/route.ts",
                "export async function GET() { return Response.json({}); }\n",
            ),
            (
                "app/api/public/route.ts",
                "export async function GET() { return Response.json({}); }\n",
            ),
        ],
    )
}

#[test]
fn a_next_matcher_that_excludes_an_endpoint_does_not_guard_it() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = next_app(
        platform.path(),
        repository.path(),
        "export const config = { matcher: [\"/dashboard/:path*\"] };\n",
    );
    let access = row(&folder, "access_control_on_endpoints");
    assert!(listed(&access, "guarded", "GET /dashboard"), "{access:#}");
    assert!(
        listed(&access, "unguarded", "GET /api/public"),
        "{access:#}"
    );
    assert_eq!(value(&access), "unknown", "{access:#}");
    assert!(
        statement(&access).contains("over all 2 endpoints: 1 guarded, 1 unguarded, 0 unresolved"),
        "{access:#}"
    );

    // A negative lookahead keeps the guard off what it names.
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = next_app(
        platform.path(),
        repository.path(),
        "export const config = { matcher: [\"/((?!api|_next).*)\"] };\n",
    );
    let access = row(&folder, "access_control_on_endpoints");
    assert!(listed(&access, "guarded", "GET /dashboard"), "{access:#}");
    assert!(
        listed(&access, "unguarded", "GET /api/public"),
        "{access:#}"
    );
    assert_eq!(value(&access), "unknown", "{access:#}");
}

#[test]
fn next_middleware_without_a_matcher_guards_every_route_and_an_unknown_matcher_is_unresolved() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = next_app(platform.path(), repository.path(), "");
    let access = row(&folder, "access_control_on_endpoints");
    assert_eq!(value(&access), "satisfied", "{access:#}");
    assert!(
        statement(&access).contains("2 guarded, 0 unguarded, 0 unresolved"),
        "{access:#}"
    );

    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = next_app(
        platform.path(),
        repository.path(),
        "const route = process.env.ROUTE;\nexport const config = { matcher: [route] };\n",
    );
    let access = row(&folder, "access_control_on_endpoints");
    assert!(
        statement(&access).contains("0 guarded, 0 unguarded, 2 unresolved"),
        "{access:#}"
    );
}

#[test]
fn a_middleware_without_a_guard_guards_nothing() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = analysed(
        platform.path(),
        repository.path(),
        &[
            (
                "middleware.ts",
                "export default function middleware(req: unknown) { return req; }\n",
            ),
            (
                "app/dashboard/route.ts",
                "export async function GET() { return Response.json({}); }\n",
            ),
        ],
    );
    let access = row(&folder, "access_control_on_endpoints");
    assert!(
        statement(&access).contains("0 guarded, 1 unguarded, 0 unresolved"),
        "{access:#}"
    );
}

#[test]
fn a_manual_verification_makes_an_unguarded_endpoint_not_applicable() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = express(platform.path(), repository.path(), HEALTH);
    let (_, json, _) = run(&folder, &["export"]);
    let endpoint = json
        .split('"')
        .find(|text| text.starts_with("endpoint:") && text.ends_with("/health"))
        .unwrap()
        .to_owned();
    record(
        &folder,
        "health.yaml",
        &format!(
            "kind: manual_verification\nclaim_type: personal_data_signal\nsubject: \"{endpoint}\"\n\
             established: holds no personal data\nmethod: read the handler\n\
             by: Dana Reviewer\ndate: 2026-12-11\n\
             rationale: A static liveness probe.\nevidence: [server.ts]\n"
        ),
    );
    assert_eq!(
        value(&row(&folder, "access_control_on_endpoints")),
        "unknown"
    );
    let hash = record_hash(&folder, "health.yaml");
    trust(
        &folder,
        repository.path(),
        &format!("approved_decision_hashes = [\"{hash}\"]"),
    );
    let access = row(&folder, "access_control_on_endpoints");
    assert_eq!(value(&access), "not applicable", "{access:#}");
}

#[test]
fn the_report_shows_the_access_control_counts() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let routes = format!("{USE_GUARD}{ADMIN_ROUTE}{SIGNUP}{HEALTH}");
    let folder = express(platform.path(), repository.path(), &routes);
    let (report, _) = crate::report_tests::report(&folder, &platform.path().join("report.md"));
    let gdpr12 = section(&report, "## gdpr\\-12").replace('\\', "");
    assert!(
        gdpr12.contains("over all 3 endpoints: 1 guarded, 2 unguarded, 0 unresolved"),
        "{gdpr12}"
    );
    assert!(
        gdpr12.contains(
            "over the 2 confirmed to handle personal data: 1 guarded, 1 unguarded, 0 unresolved"
        ),
        "{gdpr12}"
    );
}

#[test]
fn no_row_that_is_never_automatic_reports_violated() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let routes = format!("{SIGNUP}{HEALTH}");
    let folder = express(platform.path(), repository.path(), &routes);
    for label in ["encryption_at_rest", "access_control_on_endpoints"] {
        assert_ne!(value(&row(&folder, label)), "violated", "{label}");
    }
}
