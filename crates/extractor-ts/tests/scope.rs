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
