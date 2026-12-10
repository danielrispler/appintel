//! Rules key on framework APIs, never on identifiers of one analysed repository.
use std::{fs, path::Path};

/// Identifiers defined in exactly one tuning-corpus repository: server actions,
/// environment keys, ORM models and tables, and the repository names themselves.
const REPOSITORY_SPECIFIC: &[&str] = &[
    "codu",
    "seanotes",
    "getUploadUrl",
    "subscribeToNewsletter",
    "sync-feeds",
    "STRIPE_FREE_PRICE_ID",
    "STRIPE_PRO_PRICE_ID",
    "BEDROCK_MODEL_ID",
    "BEDROCK_REGION",
    "MODERATION_ENABLED",
    "EmailChangeRequest",
    "post_metadata",
    "post_votes",
    "tag_merge_suggestions",
    "user_topic_pref",
    "user_badge",
];

fn rust_sources(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn no_rule_references_a_repository_specific_identifier() {
    let mut files = vec![];
    rust_sources(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
    assert!(files.len() > 5, "extractor sources not found");
    let mut hits = vec![];
    for file in files {
        let text = fs::read_to_string(&file).unwrap();
        for name in REPOSITORY_SPECIFIC {
            if text.contains(name) {
                hits.push(format!("{} mentions {name}", file.display()));
            }
        }
    }
    assert!(hits.is_empty(), "{hits:#?}");
}
