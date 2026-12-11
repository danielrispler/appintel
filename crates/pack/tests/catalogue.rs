//! The provider catalogue: its format, the trusted replacement, staleness and
//! locator read-back (`gdpr-pack.md` section 4.1).

use appintel_model::{CatalogueLocator, DropReason, content_sha256};
use appintel_pack::{Catalogue, DEFAULT_FRESHNESS_DAYS, Date, Status};
use std::collections::BTreeSet;

const MAILER: &str = r#"{
  "packages": {"mailer-sdk": "mailer"},
  "prefixes": {"@mailer/": "mailer"},
  "entries": {
    "mailer": {
      "organisation": "Mailer Inc.",
      "legal_seat": "US",
      "offered_regions": ["us", "eu"],
      "processing_locations": ["US"],
      "recipient_categories": ["email delivery"],
      "region_fixes_processing": false,
      "hosts": ["api.mailer.example"],
      "provenance": {
        "source_url": "https://mailer.example/subprocessors",
        "retrieved": "2026-01-10",
        "limitations": "Does not name sub-processors."
      },
      "status": "vendor_claim"
    },
    "pager": {
      "organisation": "Pager GmbH",
      "legal_seat": "DE",
      "offered_regions": [],
      "processing_locations": ["DE"],
      "recipient_categories": ["notifications"],
      "region_fixes_processing": true,
      "provenance": {
        "source_url": "https://pager.example/dpa",
        "retrieved": "2026-06-01",
        "limitations": "Region list only."
      },
      "review_by": "2026-09-01",
      "status": "vendor_claim"
    }
  }
}"#;

fn date(text: &str) -> Date {
    text.parse().unwrap()
}

#[test]
fn an_entry_carries_its_facts_and_provenance_as_a_vendor_claim() {
    let catalogue = Catalogue::parse(MAILER.as_bytes()).unwrap();
    assert_eq!(catalogue.sha256, content_sha256(MAILER.as_bytes()));
    assert_eq!(catalogue.packages.provider("mailer-sdk"), Some("mailer"));
    assert_eq!(catalogue.packages.provider("@mailer/node"), Some("mailer"));
    assert_eq!(catalogue.packages.provider("stripe"), None);
    let mailer = &catalogue.entries["mailer"];
    assert_eq!(mailer.organisation, "Mailer Inc.");
    assert_eq!(mailer.legal_seat, "US");
    assert_eq!(mailer.offered_regions, ["us", "eu"]);
    assert_eq!(mailer.processing_locations, ["US"]);
    assert_eq!(mailer.recipient_categories, ["email delivery"]);
    assert!(!mailer.region_fixes_processing);
    assert_eq!(mailer.hosts, ["api.mailer.example"]);
    assert_eq!(
        mailer.provenance.source_url,
        "https://mailer.example/subprocessors"
    );
    assert_eq!(mailer.provenance.retrieved, date("2026-01-10"));
    assert_eq!(
        mailer.provenance.limitations,
        "Does not name sub-processors."
    );
    assert_eq!(mailer.review_by, None);
    assert_eq!(mailer.status.as_str(), "vendor claim");
    assert_eq!(
        catalogue.entries["pager"].review_by,
        Some(date("2026-09-01"))
    );
}

#[test]
fn an_entry_without_provenance_or_vendor_claim_marking_is_refused() {
    let without_provenance = MAILER.replacen(
        r#""provenance": {
        "source_url": "https://mailer.example/subprocessors",
        "retrieved": "2026-01-10",
        "limitations": "Does not name sub-processors."
      },"#,
        "",
        1,
    );
    assert!(Catalogue::parse(without_provenance.as_bytes()).is_err());
    let observed = MAILER.replacen("\"vendor_claim\"", "\"observed\"", 1);
    assert!(Catalogue::parse(observed.as_bytes()).is_err());
    let bad_date = MAILER.replacen("2026-01-10", "2026-02-30", 1);
    assert!(Catalogue::parse(bad_date.as_bytes()).is_err());
    let unknown_field = MAILER.replacen("\"legal_seat\"", "\"seat\"", 1);
    assert!(Catalogue::parse(unknown_field.as_bytes()).is_err());
}

#[test]
fn an_entry_goes_stale_after_the_freshness_period_or_at_its_review_date() {
    let catalogue = Catalogue::parse(MAILER.as_bytes()).unwrap();
    let stale =
        |on: &str, days: u32| -> BTreeSet<String> { catalogue.stale_entries(date(on), days) };
    assert_eq!(DEFAULT_FRESHNESS_DAYS, 365);
    let both = BTreeSet::from(["mailer".into(), "pager".into()]);
    // Pager's review date comes before its freshness period ends.
    assert!(stale("2026-08-31", 365).is_empty());
    assert_eq!(stale("2026-09-01", 365), BTreeSet::from(["pager".into()]));
    // Mailer was retrieved on 2026-01-10: 365 days later is 2027-01-10.
    assert_eq!(stale("2027-01-09", 365), BTreeSet::from(["pager".into()]));
    assert_eq!(stale("2027-01-10", 365), both);
    // A shorter period makes it stale sooner.
    assert!(stale("2026-02-08", 30).is_empty());
    assert_eq!(stale("2026-02-09", 30), BTreeSet::from(["mailer".into()]));
}

#[test]
fn a_catalogue_locator_reads_back_from_the_loaded_catalogue_only() {
    let catalogue = Catalogue::parse(MAILER.as_bytes()).unwrap();
    let locator = catalogue.locator("mailer").unwrap();
    assert_eq!(
        locator,
        CatalogueLocator {
            catalogue_sha256: content_sha256(MAILER.as_bytes()),
            entry_id: "mailer".into(),
        }
    );
    assert_eq!(
        catalogue.read_back(&locator).unwrap().organisation,
        "Mailer Inc."
    );
    assert!(catalogue.locator("absent").is_none());
    let absent = CatalogueLocator {
        entry_id: "absent".into(),
        ..locator.clone()
    };
    assert_eq!(
        catalogue.read_back(&absent).unwrap_err(),
        DropReason::NotInManifest
    );
    // The embedded catalogue never stands in for the one the locator names.
    assert_eq!(
        Catalogue::embedded().read_back(&locator).unwrap_err(),
        DropReason::HashMismatch
    );
}

#[test]
fn the_trusted_path_replaces_the_embedded_catalogue() {
    let embedded = Catalogue::embedded();
    assert_eq!(embedded.packages.provider("stripe"), Some("stripe"));
    assert_eq!(Catalogue::load(None).unwrap().sha256, embedded.sha256);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("catalogue.json");
    std::fs::write(&path, MAILER).unwrap();
    let loaded = Catalogue::load(Some(&path)).unwrap();
    assert_eq!(loaded.sha256, content_sha256(MAILER.as_bytes()));
    assert_eq!(loaded.packages.provider("stripe"), None);
    std::fs::write(&path, "{").unwrap();
    assert!(Catalogue::load(Some(&path)).is_err());
    assert!(Catalogue::load(Some(&dir.path().join("missing.json"))).is_err());
}

/// The development set (codu, sea-notes, skateshop, ecom, chadnext) imports
/// these catalogue providers; no other provider has an entry (#150).
#[test]
fn the_embedded_catalogue_holds_the_development_providers_only() {
    let catalogue = Catalogue::embedded();
    let ids: Vec<&str> = catalogue.entries.keys().map(String::as_str).collect();
    assert_eq!(ids, ["aws", "openai", "resend", "sentry", "stripe"]);
    for (id, entry) in &catalogue.entries {
        assert_eq!(entry.status, Status::VendorClaim, "{id}");
        assert_eq!(entry.provenance.retrieved, date("2026-12-11"), "{id}");
        assert!(entry.provenance.source_url.starts_with("https://"), "{id}");
        assert!(!entry.provenance.limitations.is_empty(), "{id}");
        assert!(!entry.recipient_categories.is_empty(), "{id}");
    }
    assert_eq!(
        catalogue.entries["sentry"].hosts,
        ["us.sentry.io", "de.sentry.io"]
    );
    assert!(!catalogue.entries["sentry"].region_fixes_processing);
}

#[test]
fn a_result_resting_on_a_stale_entry_needs_review() {
    use appintel_model::{Coverage, ReqResult, Value};
    use appintel_pack::needs_review_when_stale;
    let stale = BTreeSet::from(["pager".to_owned()]);
    let located = |value| {
        ReqResult::check(
            "location resolved",
            value,
            Coverage::complete("1 recipient"),
        )
    };
    // A fresh entry leaves the result as it is.
    assert_eq!(
        needs_review_when_stale(located(Value::Satisfied), &["mailer"], &stale),
        located(Value::Satisfied)
    );
    for value in [Value::Satisfied, Value::Violated, Value::NotApplicable] {
        let result = needs_review_when_stale(located(value), &["mailer", "pager"], &stale);
        assert_eq!(result.value, Value::NeedsReview);
        assert!(!result.coverage.complete);
        assert_eq!(
            result.coverage.statement,
            "1 recipient; stale catalogue entry: pager"
        );
        assert_eq!(
            result.coverage.gaps,
            [appintel_model::GapReason::StaleCatalogueEntry.into()]
        );
    }
    // Unknown is not made more certain.
    assert_eq!(
        needs_review_when_stale(located(Value::Unknown), &["pager"], &stale).value,
        Value::Unknown
    );
}

#[test]
fn a_stale_entry_keeps_the_items_the_result_examined() {
    use appintel_model::{Coverage, ReqResult, Value};
    use appintel_pack::needs_review_when_stale;
    let stale = BTreeSet::from(["pager".to_owned()]);
    let mut coverage = Coverage::complete("1 recipient");
    coverage.examined = vec!["third_party:pager".into()];
    coverage.not_examined = vec!["file:repo/a.ts".into()];
    let result = ReqResult::check("location resolved", Value::Satisfied, coverage);
    let result = needs_review_when_stale(result, &["pager"], &stale);
    assert_eq!(result.coverage.examined, ["third_party:pager"]);
    assert_eq!(result.coverage.not_examined, ["file:repo/a.ts"]);
}
