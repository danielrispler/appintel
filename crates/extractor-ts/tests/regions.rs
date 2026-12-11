//! Static region literals on catalogue clients' constructors (#151): a
//! literal is the region; a region read from the environment, a variable or
//! a template with substitutions is `unresolved`; no region setting is no
//! fact.
#![cfg(unix)]

use appintel_extractor_ts::extract;
use appintel_model::FactKey;
use std::fs;

fn regions(source: &str) -> Vec<(String, String)> {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("package.json"),
        r#"{"dependencies":{"@aws-sdk/client-s3":"*"}}"#,
    )
    .unwrap();
    fs::write(dir.path().join("store.ts"), source).unwrap();
    let extraction = extract(
        dir.path(),
        "r",
        &[],
        &appintel_pack::Catalogue::embedded().packages,
    )
    .unwrap();
    extraction
        .facts
        .into_iter()
        .filter_map(|fact| match &fact.key {
            FactKey::ClientRegion { .. } => {
                let key = serde_json::to_value(&fact.key).unwrap()["key"].take();
                Some((
                    key["package"].as_str()?.to_owned(),
                    key["region"].as_str()?.to_owned(),
                ))
            }
            _ => None,
        })
        .collect()
}

fn aws(region: &str) -> (String, String) {
    ("@aws-sdk/client-s3".into(), region.into())
}

#[test]
fn a_literal_region_on_a_catalogue_client_is_a_fact() {
    assert_eq!(
        regions(
            "import { S3Client } from '@aws-sdk/client-s3';\nexport const s3 = new S3Client({ region: 'eu-central-1' });\n"
        ),
        [aws("eu-central-1")]
    );
    assert_eq!(
        regions(
            "import { S3Client } from '@aws-sdk/client-s3';\nexport const s3 = new S3Client({ region: `eu-west-1` });\n"
        ),
        [aws("eu-west-1")]
    );
}

#[test]
fn a_region_read_at_run_time_is_unresolved() {
    for value in ["process.env.AWS_REGION", "region", "`eu-${zone}`", "''"] {
        let source = format!(
            "import {{ S3Client }} from '@aws-sdk/client-s3';\nconst region = 'eu-west-1';\nexport const s3 = new S3Client({{ region: {value} }});\n"
        );
        let found = regions(&source);
        // `region` is a static variable the value resolver may or may not
        // follow; it is never a literal fact of its own.
        assert_eq!(found, [aws("unresolved")], "{value}");
    }
}

#[test]
fn no_region_setting_is_no_fact() {
    assert!(
        regions(
            "import { S3Client } from '@aws-sdk/client-s3';\nexport const s3 = new S3Client({});\n"
        )
        .is_empty()
    );
}
