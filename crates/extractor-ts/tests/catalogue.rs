//! SDK recognition follows the loaded catalogue's package list, and the
//! analysis fingerprint covers it.
#![cfg(unix)]

use appintel_extractor_ts::TypeScript;
use appintel_model::{Extractor, FactKey, KeyField, ProviderPackages};
use std::fs;

fn packages(entries: &[(&str, &str)]) -> ProviderPackages {
    ProviderPackages {
        packages: entries
            .iter()
            .map(|(package, provider)| (package.to_string(), provider.to_string()))
            .collect(),
        prefixes: Default::default(),
    }
}

/// The SDK operations extracted from a call on a `mailer-sdk` client.
fn sdk_operations(providers: ProviderPackages) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("package.json"),
        r#"{"dependencies":{"mailer-sdk":"*"}}"#,
    )
    .unwrap();
    fs::write(
        dir.path().join("send.ts"),
        r#"import Mailer from "mailer-sdk";
const mailer = new Mailer("key");
export function send(body: string) {
  mailer.messages.create(body);
}
"#,
    )
    .unwrap();
    let typescript = TypeScript {
        excludes: vec![],
        providers,
    };
    typescript
        .extract(dir.path(), "r")
        .unwrap()
        .facts
        .into_iter()
        .filter_map(|fact| match fact.key {
            FactKey::OutboundCall {
                package, operation, ..
            } if package == KeyField::from("mailer-sdk") => operation.value().map(str::to_owned),
            _ => None,
        })
        .collect()
}

#[test]
fn a_package_the_loaded_catalogue_lists_is_recognised_as_an_sdk() {
    assert_eq!(
        sdk_operations(packages(&[("mailer-sdk", "mailer")])),
        ["new", "messages.create"]
    );
    assert!(sdk_operations(packages(&[])).is_empty());
}

#[test]
fn the_fingerprint_covers_the_package_list() {
    let fingerprint = |providers| {
        TypeScript {
            excludes: vec![],
            providers,
        }
        .fingerprint()
    };
    let mailer = fingerprint(packages(&[("mailer-sdk", "mailer")]));
    assert_eq!(mailer, fingerprint(packages(&[("mailer-sdk", "mailer")])));
    assert_ne!(mailer, fingerprint(packages(&[("mailer-sdk", "other")])));
    assert_ne!(mailer, fingerprint(packages(&[])));
}
