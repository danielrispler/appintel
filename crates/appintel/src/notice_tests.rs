//! Requirement 6 through the CLI (#159): the documentation row with and
//! without a supplied privacy notice, and the technical rows' questions, one
//! per recipient, which are never violated.

use super::*;
use crate::cli_tests::run;
use crate::context_tests::{approve, declared_shop, section, version};
use crate::report_tests::{report, shop};

/// The questions of the official evaluation, as the export holds them.
fn questions(folder: &DataFolder) -> Vec<serde_json::Value> {
    let (status, json, stderr) = run(folder, &["export"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    let document: serde_json::Value = serde_json::from_str(&json).unwrap();
    document["evaluation"]["questions"]
        .as_array()
        .unwrap()
        .clone()
}

/// The subjects of the questions about `claim_type`.
fn asked(questions: &[serde_json::Value], claim_type: &str) -> Vec<String> {
    let mut subjects: Vec<String> = questions
        .iter()
        .filter(|question| question["claim_type"] == claim_type)
        .map(|question| question["subject"].as_str().unwrap().to_owned())
        .collect();
    subjects.sort();
    subjects
}

/// The shop's two recipients: its two unmapped hosts.
const RECIPIENTS: [&str; 2] = [
    "external_host:api.example.com",
    "external_host:pay.example.com",
];

/// The line of a report section that gives a facet's value.
fn facet<'r>(section: &'r str, name: &str) -> &'r str {
    let marker = format!("- **{name}**:");
    section
        .lines()
        .find(|line| line.starts_with(&marker))
        .unwrap_or_else(|| panic!("no {name} facet in {section}"))
}

#[test]
fn without_a_notice_the_documentation_row_is_unknown_and_each_recipient_is_asked() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    shop(repository.path());
    let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
    let (status, _, stderr) = run(&folder, &["analyze", "--deterministic-only"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    let out = platform.path().join("report.md");
    let (text, _) = report(&folder, &out);
    let gdpr6 = section(&text, "## gdpr\\-6");
    assert!(
        facet(gdpr6, "documentation").contains("unknown, by privacy\\_notice\\_supplied"),
        "{gdpr6}"
    );
    let technical = facet(gdpr6, "technical");
    assert!(
        technical.contains("unknown") && !technical.contains("violated"),
        "{technical}"
    );

    let asked_now = questions(&folder);
    assert_eq!(asked(&asked_now, "gdpr:privacy_notice").len(), 1);
    assert_eq!(asked(&asked_now, "gdpr:notice_names_recipient"), RECIPIENTS);
    assert_eq!(asked(&asked_now, "gdpr:notice_states_transfer"), RECIPIENTS);
}

#[test]
fn a_supplied_notice_satisfies_the_documentation_row_and_the_technical_rows_still_ask() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = declared_shop(platform.path(), repository.path());
    let approved = version(&folder);
    approve(&folder, repository.path(), &approved);
    let out = platform.path().join("report.md");
    let (text, _) = report(&folder, &out);
    let gdpr6 = section(&text, "## gdpr\\-6");
    assert!(
        facet(gdpr6, "documentation").contains("satisfied, by privacy\\_notice\\_supplied"),
        "{gdpr6}"
    );
    let technical = facet(gdpr6, "technical");
    assert!(
        technical.contains("unknown") && !technical.contains("violated"),
        "{technical}"
    );

    let asked_now = questions(&folder);
    assert!(asked(&asked_now, "gdpr:privacy_notice").is_empty());
    assert_eq!(asked(&asked_now, "gdpr:notice_names_recipient"), RECIPIENTS);
    assert_eq!(asked(&asked_now, "gdpr:notice_states_transfer"), RECIPIENTS);
}
