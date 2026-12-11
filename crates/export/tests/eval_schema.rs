//! The public `appintel-eval/1` schema on its own (spec #170, seam 2): the
//! synthetic documents published beside it validate or fail as their folder
//! says, without AppIntel or the dataset.
use std::path::{Path, PathBuf};

fn published() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/evaluation/appintel-eval-1")
}

fn read(path: &Path) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap())
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn validate(document: &serde_json::Value) -> Result<(), String> {
    let mut schemas = boon::Schemas::new();
    let mut compiler = boon::Compiler::new();
    compiler
        .add_resource(
            "urn:appintel:eval:1",
            read(&published().join("schema.json")),
        )
        .unwrap();
    let index = compiler
        .compile("urn:appintel:eval:1", &mut schemas)
        .unwrap();
    schemas
        .validate(document, index)
        .map_err(|error| format!("{error:#}"))
}

/// Every fixture in `examples/<folder>`, by file name.
fn examples(folder: &str) -> Vec<(String, serde_json::Value)> {
    let mut found: Vec<_> = std::fs::read_dir(published().join("examples").join(folder))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "json"))
        .map(|path| {
            (
                path.file_name().unwrap().to_string_lossy().into_owned(),
                read(&path),
            )
        })
        .collect();
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
}

#[test]
fn every_valid_example_validates() {
    let valid = examples("valid");
    let names: Vec<&str> = valid.iter().map(|(name, _)| name.as_str()).collect();
    for expected in [
        "a-c-style-no-store-ids.json",
        "coverage-gaps.json",
        "declaration-backed-item.json",
        "not-examined-placements.json",
    ] {
        assert!(
            names.contains(&expected),
            "missing valid example {expected}"
        );
    }
    for (name, document) in &valid {
        if let Err(error) = validate(document) {
            panic!("{name} failed: {error}");
        }
    }
}

#[test]
fn the_a_c_style_example_carries_no_store_identifier() {
    let document = read(&published().join("examples/valid/a-c-style-no-store-ids.json"));
    assert!(!document.to_string().contains("store_id"));
}

#[test]
fn the_declaration_backed_item_cites_no_code_locator() {
    let document = read(&published().join("examples/valid/declaration-backed-item.json"));
    let item = &document["requirements"][0]["facets"]["documentation"]["checks"][0]["items"][0];
    let cited: Vec<&str> = item["claims"]
        .as_array()
        .unwrap()
        .iter()
        .map(|id| id.as_str().unwrap())
        .collect();
    assert!(!cited.is_empty());
    for claim in document["claims"].as_array().unwrap() {
        if cited.contains(&claim["id"].as_str().unwrap()) {
            for evidence in claim["evidence"].as_array().unwrap() {
                assert_eq!(evidence["locator"]["kind"], "declaration");
            }
        }
    }
}

/// Each invalid example fails, and fails at the place its name promises.
#[test]
fn every_invalid_example_fails_where_it_should() {
    let expected = [
        ("absolute-code-path.json", "/claims/0/evidence/1/locator"),
        ("flow-without-sink.json", "missing properties 'sink'"),
        (
            "run-metadata.json",
            "additionalProperties 'run' not allowed",
        ),
        (
            "unknown-gap-reason.json",
            "/requirements/0/facets/technical/checks/1/coverage/gaps/0/reason",
        ),
        (
            "unknown-placement-not-examined.json",
            "/inventory/0/not_examined/0",
        ),
        ("unknown-standing.json", "/claims/0/standing"),
    ];
    let invalid = examples("invalid");
    let names: Vec<&str> = invalid.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, expected.map(|(name, _)| name));
    for ((name, document), (_, location)) in invalid.iter().zip(expected) {
        let error = validate(document).expect_err(name);
        assert!(error.contains(location), "{name} failed elsewhere: {error}");
    }
}
