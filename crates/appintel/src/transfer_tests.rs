//! Requirement 13, international transfers (#158): the technical row's
//! transfer status per recipient and the documentation row's recorded basis,
//! seen through `export` (`gdpr-pack.md` sections 4.1 and 4.2).

use super::*;
use crate::analysis::tests::source;
use crate::cli_tests::run;
use crate::context_tests::{declarations_path, version};

/// One provider per case: inside the EEA; outside, covered by an adequacy
/// decision with no condition on the recipient (New Zealand); outside, where
/// the decision turns on a fact nothing establishes (the United States); and
/// outside with no decision (India).
fn catalogue() -> String {
    let entry = |organisation: &str, locations: &str| {
        format!(
            r#"{{
      "organisation": "{organisation}",
      "legal_seat": "XX",
      "offered_regions": [],
      "processing_locations": [{locations}],
      "recipient_categories": ["test"],
      "region_fixes_processing": false,
      "provenance": {{
        "source_url": "https://provider.example/dpa",
        "retrieved": "2026-12-01",
        "limitations": "Advertised, not verified."
      }},
      "status": "vendor_claim"
    }}"#
        )
    };
    format!(
        r#"{{
  "packages": {{"eu-sdk": "eu", "nz-sdk": "nz", "us-sdk": "us", "in-sdk": "in"}},
  "prefixes": {{}},
  "entries": {{
    "eu": {},
    "nz": {},
    "us": {},
    "in": {}
  }}
}}"#,
        entry("Euro Mail GmbH", "\"DE\""),
        entry("Kiwi Mail Ltd", "\"NZ\""),
        entry("Yankee Mail Inc.", "\"US\""),
        entry("Indus Mail Pvt", "\"IN\""),
    )
}

const MANIFEST: &str = r#"{"dependencies":{"eu-sdk":"*","nz-sdk":"*","us-sdk":"*","in-sdk":"*"}}"#;

/// A call to each provider with program data.
fn calls() -> String {
    let mut text = String::new();
    for (name, package) in [
        ("Eu", "eu-sdk"),
        ("Nz", "nz-sdk"),
        ("Us", "us-sdk"),
        ("In", "in-sdk"),
    ] {
        text.push_str(&format!(
            "import {name} from '{package}';\nconst c{name} = new {name}('key');\nexport function send{name}(body: string) {{\n  c{name}.messages.create(body);\n}}\n"
        ));
    }
    text
}

pub(crate) fn fixture(more: &str) -> (tempfile::TempDir, tempfile::TempDir, DataFolder) {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    source(repository.path(), "package.json", MANIFEST);
    source(repository.path(), "send.ts", &calls());
    let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
    let catalogue_path = folder.path().unwrap().join("catalogue.json");
    std::fs::write(&catalogue_path, catalogue()).unwrap();
    std::fs::write(
        folder.path().unwrap().join("config.toml"),
        format!(
            "[repositories.\"{}\"]\nprovider_catalogue = \"{}\"\n{more}\n",
            repository.path().canonicalize().unwrap().display(),
            catalogue_path.display()
        ),
    )
    .unwrap();
    (platform, repository, folder)
}

/// Requirement 13's facet object after `analyze`.
fn facet(folder: &DataFolder, name: &str) -> serde_json::Value {
    let (status, _, stderr) = run(folder, &["analyze", "--deterministic-only"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    let (status, json, stderr) = run(folder, &["export"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    let document: serde_json::Value = serde_json::from_str(&json).unwrap();
    document["evaluation"]["requirements"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["requirement"] == "gdpr-13")
        .expect("requirement 13 is evaluated")["facets"][name]
        .clone()
}

/// The child of a facet whose label is the recipient `key`.
fn child<'a>(facet: &'a serde_json::Value, key: &str) -> &'a serde_json::Value {
    facet["children"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["label"].as_str().is_some_and(|l| l.ends_with(key)))
        .unwrap_or_else(|| panic!("no child {key} in {facet:#}"))
}

fn statement(value: &serde_json::Value) -> &str {
    value["coverage"]["statement"].as_str().unwrap()
}

#[test]
fn the_technical_row_establishes_each_recipients_transfer_status_and_is_never_violated() {
    let (_platform, _repository, folder) = fixture("");
    let technical = facet(&folder, "technical");
    // The United States decision turns on a fact nothing establishes, so
    // that recipient is unknown; the row is unknown, not violated.
    assert_eq!(technical["value"], "unknown", "{technical:#}");
    let text = statement(&technical);
    assert!(
        text.contains("4 items") && text.contains("3 outside the EEA"),
        "{text}"
    );
    assert!(text.contains("1 covered by adequacy"), "{text}");
    assert!(text.contains("1 not established"), "{text}");
    let eu = child(&technical, "euro mail");
    assert_eq!(eu["value"], "satisfied");
    assert!(statement(eu).contains("DE: in the EEA"), "{eu:#}");
    let nz = child(&technical, "kiwi mail");
    assert_eq!(nz["value"], "satisfied");
    assert!(
        statement(nz).contains("outside the EEA, covered by Implementing Decision"),
        "{nz:#}"
    );
    let us = child(&technical, "yankee mail");
    assert_eq!(us["value"], "unknown");
    assert!(
        statement(us).contains("recipient is included in the Data Privacy Framework List")
            && statement(us).contains("question:"),
        "{us:#}"
    );
    let india = child(&technical, "indus mail pvt");
    assert_eq!(india["value"], "satisfied");
    assert!(
        statement(india).contains("no adequacy decision for IN"),
        "{india:#}"
    );
}

#[test]
fn the_documentation_row_asks_a_basis_only_where_adequacy_does_not_cover() {
    let (_platform, _repository, folder) = fixture("");
    let documentation = facet(&folder, "documentation");
    // Nothing recorded: the recipient outside without coverage is unknown
    // with a question, never violated; the one whose condition is unknown
    // is unknown too.
    assert_eq!(documentation["value"], "unknown", "{documentation:#}");
    let text = statement(&documentation);
    assert!(
        text.contains("1 outside the EEA and not covered by adequacy; 1 of unknown eligibility"),
        "{text}"
    );
    let india = child(&documentation, "indus mail pvt");
    assert_eq!(india["value"], "unknown");
    assert!(statement(india).contains("question:"), "{india:#}");
    assert_eq!(
        child(&documentation, "euro mail")["value"],
        "not applicable"
    );
    assert_eq!(
        child(&documentation, "kiwi mail")["value"],
        "not applicable"
    );
    assert_eq!(child(&documentation, "yankee mail")["value"], "unknown");
}

/// Declare a basis for two recipients and for one that is not found, and
/// approve the version.
fn declare_bases(folder: &DataFolder) {
    let path = declarations_path(folder);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        "transfers:\n  - recipient: Indus Mail Pvt\n    mechanism: art46_safeguard\n  - recipient: Yankee Mail Inc.\n    mechanism: art49_1_derogation\n  - recipient: Nobody Ltd\n    mechanism: art47_bcr\n",
    )
    .unwrap();
    let hash = version(folder);
    let config = std::fs::read_to_string(folder.path().unwrap().join("config.toml")).unwrap();
    std::fs::write(
        folder.path().unwrap().join("config.toml"),
        format!("{config}approved_context_hash = \"{hash}\"\n"),
    )
    .unwrap();
}

#[test]
fn a_recorded_basis_satisfies_the_row_even_where_eligibility_is_unknown() {
    let (_platform, _repository, folder) = fixture("");
    // A first run ingests nothing; the declarations are read on analysis.
    let (status, _, stderr) = run(&folder, &["analyze", "--deterministic-only"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    declare_bases(&folder);
    let documentation = facet(&folder, "documentation");
    assert_eq!(documentation["value"], "satisfied", "{documentation:#}");
    let india = child(&documentation, "indus mail pvt");
    assert_eq!(india["value"], "satisfied");
    assert!(
        statement(india).contains("recorded: Art. 46 safeguard"),
        "{india:#}"
    );
    // The United States decision's condition is unknown, and a basis is
    // recorded anyway: satisfied.
    let us = child(&documentation, "yankee mail");
    assert_eq!(us["value"], "satisfied", "{us:#}");
    assert!(
        statement(&documentation).contains("matching no recipient found: third_party:nobody"),
        "{documentation:#}"
    );
}

#[test]
fn a_declared_absence_of_transfers_does_not_suppress_the_requirement() {
    let (_platform, _repository, folder) = fixture("");
    let path = declarations_path(&folder);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "scope:\n  applies: true\n  note: no transfers\n").unwrap();
    let (status, _, stderr) = run(&folder, &["analyze", "--deterministic-only"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    let technical = facet(&folder, "technical");
    assert_eq!(technical["value"], "unknown", "{technical:#}");
    assert_eq!(child(&technical, "indus mail pvt")["value"], "satisfied");
}

#[test]
fn a_declared_recipient_fact_meets_the_adequacy_condition_only_through_the_approved_context() {
    let (_platform, _repository, folder) = fixture("");
    let (status, _, stderr) = run(&folder, &["analyze", "--deterministic-only"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    let path = declarations_path(&folder);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        "recipients:\n  - organisation: Yankee Mail Inc.\n    adequacy_condition_met: true\n",
    )
    .unwrap();
    // Declared but not approved: the official results still ask.
    let technical = facet(&folder, "technical");
    assert_eq!(child(&technical, "yankee mail")["value"], "unknown");
    let hash = version(&folder);
    let config = std::fs::read_to_string(folder.path().unwrap().join("config.toml")).unwrap();
    std::fs::write(
        folder.path().unwrap().join("config.toml"),
        format!("{config}approved_context_hash = \"{hash}\"\n"),
    )
    .unwrap();
    let technical = facet(&folder, "technical");
    let us = child(&technical, "yankee mail");
    assert_eq!(us["value"], "satisfied", "{us:#}");
    assert!(
        statement(us).contains("covered by Implementing Decision (EU) 2023/1795")
            && statement(us)
                .contains("declared: the recipient is included in the Data Privacy Framework List"),
        "{us:#}"
    );
    assert!(
        statement(&technical).contains("2 covered by adequacy"),
        "{technical:#}"
    );
    // Covered by adequacy: the documentation row needs no basis for it.
    let documentation = facet(&folder, "documentation");
    assert_eq!(
        child(&documentation, "yankee mail")["value"],
        "not applicable"
    );
}
