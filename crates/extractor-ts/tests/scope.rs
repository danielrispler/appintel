//! The trusted analysis scope (`--exclude`): an out-of-scope file is not an
//! input to extraction, so it can neither emit facts nor shape the facts of
//! in-scope files.
#![cfg(unix)]

use appintel_extractor_ts::TypeScript;
use appintel_model::{Extraction, Extractor, Fact, FactKey, KeyField, ProviderPackages};
use std::{fs, path::Path};

fn source(root: &Path, path: &str, text: &str) {
    let target = root.join(path);
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::write(target, text).unwrap();
}

fn extracted(root: &Path, excludes: &[&str]) -> Extraction {
    TypeScript {
        excludes: excludes.iter().map(|e| e.to_string()).collect(),
        providers: ProviderPackages {
            packages: [("mailer-sdk".to_owned(), "mailer".to_owned())].into(),
            prefixes: Default::default(),
        },
    }
    .extract(root, "r")
    .unwrap()
}

/// In scope: a call on a `mailer-sdk` client and a delegate-shaped Prisma
/// read on an untyped receiver. Out of scope (`scripts/`): the package
/// manifest that declares `mailer-sdk`, the Prisma schema that declares
/// `User`, and a `vercel.json` with a cron.
fn repository(root: &Path) {
    source(root, "package.json", r#"{"name":"app"}"#);
    source(
        root,
        "app/send.ts",
        r#"import Mailer from "mailer-sdk";
const mailer = new Mailer("key");
export function send(body: string, db: any) {
  mailer.messages.create(body);
  return db.user.findMany();
}
"#,
    );
    source(
        root,
        "scripts/package.json",
        r#"{"dependencies":{"mailer-sdk":"*"}}"#,
    );
    source(
        root,
        "scripts/schema.prisma",
        "model User {\n  id Int @id\n}\n",
    );
    source(
        root,
        "scripts/vercel.json",
        r#"{"crons":[{"path":"/api/purge","schedule":"0 0 * * *"}]}"#,
    );
}

fn sdk_operations(facts: &[Fact]) -> Vec<String> {
    facts
        .iter()
        .filter_map(|fact| match &fact.key {
            FactKey::OutboundCall {
                package, operation, ..
            } if *package == KeyField::from("mailer-sdk") => operation.value().map(str::to_owned),
            _ => None,
        })
        .collect()
}

fn orm_models(facts: &[Fact]) -> Vec<String> {
    facts
        .iter()
        .filter_map(|fact| match &fact.key {
            FactKey::OrmSite { model, .. } => model.value().map(str::to_owned),
            _ => None,
        })
        .collect()
}

#[test]
fn out_of_scope_files_are_not_extraction_inputs() {
    let dir = tempfile::tempdir().unwrap();
    repository(dir.path());
    // Without a scope, the files under `scripts/` shape the in-scope facts.
    let unscoped = extracted(dir.path(), &[]);
    assert_eq!(sdk_operations(&unscoped.facts), ["new", "messages.create"]);
    assert_eq!(orm_models(&unscoped.facts), ["User"]);

    let scoped = extracted(dir.path(), &["^scripts/"]);
    assert!(
        sdk_operations(&scoped.facts).is_empty(),
        "{:?}",
        scoped.facts
    );
    assert!(orm_models(&scoped.facts).is_empty(), "{:?}", scoped.facts);
    let cited: Vec<&str> = scoped
        .facts
        .iter()
        .map(|fact| fact.unit.path.as_str())
        .filter(|path| path.starts_with("scripts/"))
        .collect();
    assert!(cited.is_empty(), "{cited:?}");
}

/// Whether an import in `path` resolves to a symbol of the module `module`.
fn imports_from(facts: &[Fact], path: &str, module: &str) -> bool {
    facts
        .iter()
        .filter(|fact| fact.unit.path == path)
        .any(|fact| {
            matches!(&fact.key, FactKey::ImportResolution { target }
            if target.value().is_some_and(|t| t.contains(&format!(":{module}#"))))
        })
}

/// The module resolver reads no out-of-scope file either: an excluded
/// tsconfig's `paths` cannot choose which in-scope module an import names,
/// and an excluded package manifest's `exports` cannot either.
#[test]
fn the_module_resolver_reads_no_out_of_scope_config() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    source(root, "package.json", r#"{"name":"app"}"#);
    source(
        root,
        "tsconfig.json",
        r#"{"compilerOptions":{"baseUrl":".","paths":{"@/*":["b/*"]}}}"#,
    );
    source(root, "a/erase.ts", "export function erase() {}\n");
    source(root, "b/erase.ts", "export function erase() {}\n");
    source(
        root,
        "app/route.ts",
        "import { erase } from \"@/erase\";\nexport function POST() {\n  erase();\n}\n",
    );
    source(
        root,
        "packages/kit/package.json",
        r#"{"name":"kit","exports":{"./erase":"./b.ts"}}"#,
    );
    source(root, "packages/kit/a.ts", "export function erase() {}\n");
    source(root, "packages/kit/b.ts", "export function erase() {}\n");
    source(
        root,
        "packages/kit/use.ts",
        "import { erase } from \"kit/erase\";\nexport function run() {\n  erase();\n}\n",
    );

    let unscoped = extracted(root, &[]);
    assert!(
        imports_from(&unscoped.facts, "app/route.ts", "b/erase.ts"),
        "{:?}",
        unscoped.facts
    );
    assert!(imports_from(
        &unscoped.facts,
        "packages/kit/use.ts",
        "packages/kit/b.ts"
    ));

    let scoped = extracted(
        root,
        &["^tsconfig\\.json$", "^packages/kit/package\\.json$"],
    );
    assert!(
        !imports_from(&scoped.facts, "app/route.ts", "b/erase.ts"),
        "{:?}",
        scoped.facts
    );
    assert!(!imports_from(
        &scoped.facts,
        "packages/kit/use.ts",
        "packages/kit/b.ts"
    ));
}

/// An app whose route imports `@/erase`, with `a/erase.ts` and `b/erase.ts`
/// both in scope: a config mapping `@/*` to `b/*` chooses `b`.
fn aliased_app(root: &Path) {
    source(root, "package.json", r#"{"name":"app"}"#);
    source(root, "a/erase.ts", "export function erase() {}\n");
    source(root, "b/erase.ts", "export function erase() {}\n");
    source(
        root,
        "app/route.ts",
        "import { erase } from \"@/erase\";\nexport function POST() {\n  erase();\n}\n",
    );
}

/// The scope binds the file a path names, not the path: a root tsconfig
/// that is a symlink to an excluded one supplies no alias.
#[test]
fn a_symlinked_config_is_bound_by_the_scope_of_its_target() {
    let dir = tempfile::tempdir().unwrap();
    // Canonical, as the analysed repository's root is.
    let root = &dir.path().canonicalize().unwrap();
    aliased_app(root);
    source(
        root,
        "scripts/tsconfig.json",
        r#"{"compilerOptions":{"baseUrl":"..","paths":{"@/*":["b/*"]}}}"#,
    );
    std::os::unix::fs::symlink("scripts/tsconfig.json", root.join("tsconfig.json")).unwrap();
    let unscoped = extracted(root, &[]);
    assert!(
        imports_from(&unscoped.facts, "app/route.ts", "b/erase.ts"),
        "{:?}",
        unscoped.facts
    );
    let scoped = extracted(root, &["^scripts/"]);
    assert!(
        !imports_from(&scoped.facts, "app/route.ts", "b/erase.ts"),
        "{:?}",
        scoped.facts
    );
}

/// A config the checkout's tsconfig extends from outside the checkout is
/// not read: it is outside every analysis scope.
#[test]
fn a_config_extended_from_outside_the_checkout_supplies_no_alias() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap().join("repo");
    aliased_app(&root);
    source(
        dir.path(),
        "shared/tsconfig.base.json",
        r#"{"compilerOptions":{"baseUrl":"../repo","paths":{"@/*":["b/*"]}}}"#,
    );
    source(
        &root,
        "tsconfig.json",
        r#"{"extends":"../shared/tsconfig.base.json"}"#,
    );
    let extracted = extracted(&root, &[]);
    assert!(
        !imports_from(&extracted.facts, "app/route.ts", "b/erase.ts"),
        "{:?}",
        extracted.facts
    );
}
