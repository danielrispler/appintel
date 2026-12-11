//! Third parties and the recipient inventory (#151): what becomes a
//! recipient, what stays unexamined, and the three location claims
//! (`gdpr-pack.md` section 4.1), seen through `report` and `export`.

use super::*;
use crate::analysis::tests::source;
use crate::cli_tests::run;

/// A catalogue with a store whose region fixes processing, and a mailer
/// whose provider advertises where it processes data.
pub(crate) const CATALOGUE: &str = r#"{
  "packages": {"cloudstore-sdk": "cloudstore", "mailer-sdk": "mailer"},
  "prefixes": {},
  "entries": {
    "cloudstore": {
      "organisation": "CloudStore, Inc.",
      "legal_seat": "US",
      "offered_regions": ["eu-central-1", "us-east-1"],
      "processing_locations": [],
      "recipient_categories": ["cloud storage"],
      "region_fixes_processing": true,
      "hosts": ["files.cloudstore.example"],
      "provenance": {
        "source_url": "https://cloudstore.example/regions",
        "retrieved": "2026-12-01",
        "limitations": "Says nothing about support access."
      },
      "status": "vendor_claim"
    },
    "mailer": {
      "organisation": "Mailer Inc.",
      "legal_seat": "US",
      "offered_regions": [],
      "processing_locations": ["US"],
      "recipient_categories": ["email delivery"],
      "region_fixes_processing": false,
      "provenance": {
        "source_url": "https://mailer.example/dpa",
        "retrieved": "2026-12-01",
        "limitations": "Advertised, not verified."
      },
      "status": "vendor_claim"
    }
  }
}"#;

const MANIFEST: &str = r#"{"dependencies":{"cloudstore-sdk":"*","mailer-sdk":"*"}}"#;

/// A repository with the catalogue trusted, and the folder.
pub(crate) fn repository(
    files: &[(&str, &str)],
) -> (tempfile::TempDir, tempfile::TempDir, DataFolder) {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    source(repository.path(), "package.json", MANIFEST);
    for (path, text) in files {
        source(repository.path(), path, text);
    }
    let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
    trust(&folder, repository.path(), "");
    (platform, repository, folder)
}

/// Trusted configuration: the catalogue and `more` settings.
pub(crate) fn trust(folder: &DataFolder, root: &Path, more: &str) {
    let catalogue = folder.path().unwrap().join("catalogue.json");
    std::fs::write(&catalogue, CATALOGUE).unwrap();
    let config = format!(
        "[repositories.\"{}\"]\nprovider_catalogue = \"{}\"\n{more}\n",
        root.canonicalize().unwrap().display(),
        catalogue.display()
    );
    std::fs::write(folder.path().unwrap().join("config.toml"), config).unwrap();
}

/// Analyse, then write the report; its text.
fn analyzed_report(folder: &DataFolder) -> String {
    let (status, _, stderr) = run(folder, &["analyze", "--deterministic-only"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    let out = folder.path().unwrap().join("report.md");
    let (status, _, stderr) = run(folder, &["report", out.to_str().unwrap()]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    std::fs::read_to_string(out).unwrap()
}

/// The report's recipient list: the lines of its "Recipients" section,
/// without the escaping backslashes.
fn recipients(report: &str) -> Vec<String> {
    let section = report
        .split("### Recipients\n\n")
        .nth(1)
        .expect("a recipients section");
    section
        .lines()
        .take_while(|line| !line.is_empty())
        .map(|line| line.replace('\\', ""))
        .collect()
}

const STORE: &str = "import CloudStore from 'cloudstore-sdk';\n";

#[test]
fn a_construction_only_sdk_client_is_not_a_recipient_and_is_listed_as_not_examined() {
    let (_platform, _repository, folder) = repository(&[(
        "idle.ts",
        &format!("{STORE}export const store = new CloudStore({{ region: 'eu-central-1' }});\n"),
    )]);
    let report = analyzed_report(&folder);
    assert!(report.contains("No recipients were found."), "{report}");
    assert!(
        report
            .replace('\\', "")
            .contains("SDK client constructions in idle.ts"),
        "{report}"
    );
    assert!(!report.contains("CloudStore, Inc."), "{report}");
}

#[test]
fn a_direct_sdk_call_with_data_transfer_is_a_recipient_located_by_the_catalogue() {
    let (_platform, _repository, folder) = repository(&[(
        "notify.ts",
        "import Mailer from 'mailer-sdk';\nconst mailer = new Mailer('key');\nexport function notify(body: string) {\n  mailer.messages.create(body);\n}\n",
    )]);
    let report = analyzed_report(&folder);
    let list = recipients(&report);
    assert_eq!(list.len(), 1, "{report}");
    assert!(list[0].starts_with("- Mailer Inc. (in code)"), "{report}");
    assert!(list[0].contains("packages: mailer-sdk"), "{report}");
    assert!(
        list[0].contains(
            "location of Mailer Inc.: US (catalogue processing locations, a vendor claim)"
        ),
        "{report}"
    );
    // The recipient is a node of the architecture view.
    assert!(report.contains("[\"Mailer Inc.\"]"), "{report}");
    // A call whose data is static transfers nothing.
    let (_platform, _repository, folder) = repository(&[(
        "ping.ts",
        "import Mailer from 'mailer-sdk';\nconst mailer = new Mailer('key');\nexport function ping() {\n  mailer.messages.create('ping');\n}\n",
    )]);
    assert!(analyzed_report(&folder).contains("No recipients were found."));
}

#[test]
fn an_unmapped_static_host_is_an_item_of_unknown_organisation_with_a_question() {
    let (_platform, _repository, folder) = repository(&[(
        "sender.ts",
        "export async function send(body: string) {\n  await fetch('https://hooks.unknown.example/in', { method: 'POST', body });\n  await fetch(`https://${body}.example.com/x`);\n}\n",
    )]);
    let report = analyzed_report(&folder);
    let list = recipients(&report);
    assert_eq!(list.len(), 1, "{report}");
    assert!(
        list[0].starts_with("- hooks.unknown.example (in code)"),
        "{report}"
    );
    assert!(
        list[0].contains("organisation and location unknown; question: which organisation operates hooks.unknown.example"),
        "{report}"
    );
    // The host built at run time is not examined, and not dropped.
    assert!(
        report
            .replace('\\', "")
            .contains("outbound calls to a host that is not static in sender.ts"),
        "{report}"
    );
}

/// A relative path on a client with a base URL goes wherever the base URL
/// points, so it is not marked same-origin and stays unexamined.
#[test]
fn a_relative_call_on_a_client_with_a_base_url_is_a_host_left_unexamined() {
    for (file, client) in [
        (
            "instance.ts",
            "const client = axios.create({ baseURL: serviceUrl });\n\
             export async function users() {\n  return client.get('/users');\n}\n",
        ),
        (
            "config.ts",
            "export async function users() {\n  return axios.get('/users', { baseURL: serviceUrl });\n}\n",
        ),
        (
            "options.ts",
            "const opts = { baseURL: serviceUrl };\n\
             export async function users() {\n  return axios.get('/users', opts);\n}\n",
        ),
        (
            "defaults.ts",
            "axios.defaults.baseURL = serviceUrl;\n\
             export async function users() {\n  return axios.get('/users');\n}\n",
        ),
        (
            "assigned.ts",
            "Object.assign(axios.defaults, { baseURL: serviceUrl });\n\
             export async function users() {\n  return axios.get('/users');\n}\n",
        ),
        (
            "cast.ts",
            "Object.assign(axios.defaults as AxiosRequestConfig, { baseURL: serviceUrl });\n\
             export async function users() {\n  return axios.get('/users');\n}\n",
        ),
        (
            "wrapped.ts",
            "merge((<AxiosRequestConfig>axios.defaults!) satisfies object, { baseURL: serviceUrl });\n\
             export async function users() {\n  return axios.get('/users');\n}\n",
        ),
        (
            "cast-assigned.ts",
            "(axios.defaults as any) = { baseURL: serviceUrl };\n\
             export async function users() {\n  return axios.get('/users');\n}\n",
        ),
        (
            "keyed.ts",
            "axios.defaults['baseURL'] = serviceUrl;\n\
             export async function users() {\n  return axios.get('/users');\n}\n",
        ),
        (
            "rtk.ts",
            "import { createApi, fetchBaseQuery } from '@reduxjs/toolkit/query/react';\n\
             export const api = createApi({\n  baseQuery: fetchBaseQuery({ baseUrl: serviceUrl }),\n  \
             endpoints: (build) => ({ users: build.query({ query: () => '/users' }) }),\n});\n",
        ),
    ] {
        let source = format!(
            "import axios from 'axios';\nconst serviceUrl = process.env.SERVICE_URL;\n{client}"
        );
        let (_platform, _repository, folder) = repository(&[
            (
                "package.json",
                r#"{"dependencies":{"axios":"*","@reduxjs/toolkit":"*"}}"#,
            ),
            (file, &source),
        ]);
        let report = analyzed_report(&folder).replace('\\', "");
        assert!(
            report.contains(&format!(
                "outbound calls to a host that is not static in {file}"
            )),
            "{report}"
        );
    }
}

/// A request body is not the request's options: a `baseURL` in it sets no
/// base URL, so the relative call stays on the app's own origin.
#[test]
fn a_request_body_naming_a_base_url_leaves_a_relative_axios_call_same_origin() {
    let (_platform, _repository, folder) = repository(&[
        ("package.json", r#"{"dependencies":{"axios":"*"}}"#),
        (
            "local.ts",
            "import axios from 'axios';\n\
             export async function save() {\n  return axios.post('/local', { baseURL: 'payload' });\n}\n",
        ),
    ]);
    let report = analyzed_report(&folder).replace('\\', "");
    assert!(
        !report.contains("outbound calls to a host that is not static in local.ts"),
        "{report}"
    );
}

#[test]
fn a_same_origin_relative_call_is_not_a_host_left_unexamined() {
    let (_platform, _repository, folder) = repository(&[(
        "users.ts",
        "export async function users() {\n  return fetch('/api/users');\n}\n",
    )]);
    let report = analyzed_report(&folder).replace('\\', "");
    assert!(report.contains("No recipients were found."), "{report}");
    assert!(
        !report.contains("outbound calls to a host that is not static in users.ts"),
        "{report}"
    );
}

#[test]
fn a_call_to_a_host_the_catalogue_maps_makes_its_organisation_a_recipient() {
    let (_platform, _repository, folder) = repository(&[(
        "upload.ts",
        "export async function upload(body: string) {\n  await fetch('https://files.cloudstore.example/put', { method: 'PUT', body });\n}\n",
    )]);
    let report = analyzed_report(&folder);
    let list = recipients(&report);
    assert_eq!(list.len(), 1, "{report}");
    assert!(
        list[0].starts_with("- CloudStore, Inc. (in code)"),
        "{report}"
    );
    assert!(
        list[0].contains("hosts: files.cloudstore.example"),
        "{report}"
    );
    // The host is the recipient's, not an item of its own.
    assert!(
        !list[0].contains("organisation and location unknown"),
        "{report}"
    );
}

/// The store, called with program data, in a file with the region setting.
fn store(region: &str) -> String {
    format!(
        "{STORE}const store = new CloudStore({{ region: {region} }});\nexport function save(body: string) {{\n  store.put(body);\n}}\n"
    )
}

#[test]
fn a_literal_region_resolves_the_location_only_when_the_entry_says_it_fixes_processing() {
    let (_platform, _repository, folder) = repository(&[("store.ts", &store("'eu-central-1'"))]);
    let report = analyzed_report(&folder);
    let list = recipients(&report);
    assert!(
        list[0].contains("location of CloudStore, Inc.: eu-central-1 (static region literal; the catalogue says the region fixes processing)"),
        "{report}"
    );
}

#[test]
fn a_region_read_from_the_environment_leaves_the_location_unresolved() {
    let (_platform, _repository, folder) =
        repository(&[("store.ts", &store("process.env.STORE_REGION"))]);
    let report = analyzed_report(&folder);
    let list = recipients(&report);
    assert!(
        list[0].contains("location of CloudStore, Inc. unresolved: a region is read at run time"),
        "{report}"
    );
}

#[test]
fn a_declared_third_party_joins_the_inventory_and_its_region_is_shown_never_deciding() {
    let (_platform, repository, folder) =
        repository(&[("store.ts", &store("process.env.STORE_REGION"))]);
    let (status, _, stderr) = run(&folder, &["analyze", "--deterministic-only"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    let (_, output, _) = run(&folder, &["context", "status"]);
    let path = output
        .lines()
        .find_map(|line| line.strip_prefix("Declarations file:"))
        .unwrap()
        .trim()
        .to_owned();
    std::fs::create_dir_all(Path::new(&path).parent().unwrap()).unwrap();
    // CloudStore is declared under its short name and a region the code
    // does not set; Billing Co is not in the catalogue or the code.
    std::fs::write(
        &path,
        "recipients:\n  - organisation: CloudStore\n    region: us-east-1\n  - organisation: Billing Co\n    region: eu-west-1\n    hosts: [pay.billing.example]\n",
    )
    .unwrap();
    let (_, output, _) = run(&folder, &["context", "status"]);
    let hash = output
        .lines()
        .find_map(|line| line.strip_prefix("Current version:"))
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap()
        .to_owned();
    trust(
        &folder,
        repository.path(),
        &format!("approved_context_hash = \"{hash}\""),
    );
    let out = folder.path().unwrap().join("report.md");
    let (status, _, stderr) = run(&folder, &["report", out.to_str().unwrap()]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    let report = std::fs::read_to_string(out).unwrap();
    let list = recipients(&report);
    assert_eq!(list.len(), 2, "{report}");
    let billing = list
        .iter()
        .find(|line| line.starts_with("- Billing Co"))
        .unwrap();
    assert!(billing.contains("(declared)"), "{report}");
    assert!(billing.contains("hosts: pay.billing.example"), "{report}");
    // The declared region is not a location: nothing else resolves it.
    assert!(
        billing.contains("no catalogue entry; question: where does it process data?"),
        "{report}"
    );
    assert!(
        billing.contains("declared region, shown and not deciding: eu-west-1"),
        "{report}"
    );
    let store = list
        .iter()
        .find(|line| line.starts_with("- CloudStore, Inc"))
        .unwrap();
    assert!(store.contains("(in code and declared)"), "{report}");
    assert!(store.contains("a region is read at run time"), "{report}");
    assert!(
        store.contains("declared region, shown and not deciding: us-east-1"),
        "{report}"
    );
    assert!(
        !store.contains("location of CloudStore, Inc.: "),
        "{report}"
    );
}

#[test]
fn the_export_holds_third_parties_with_a_claim_per_kind_of_location_fact() {
    let (_platform, _repository, folder) = repository(&[("store.ts", &store("'eu-central-1'"))]);
    let (status, _, stderr) = run(&folder, &["analyze", "--deterministic-only"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    let (status, json, stderr) = run(&folder, &["export"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    let document: appintel_export::Document = serde_json::from_str(&json).unwrap();
    let key = "third_party:cloudstore";
    assert_eq!(
        document.run.entities.get(key).map(String::as_str),
        Some("third_party"),
        "{:?}",
        document.run.entities
    );
    let claims: Vec<(&str, String)> = document
        .run
        .claims
        .iter()
        .filter(|claim| claim.subject == key)
        .map(|claim| {
            (
                claim.predicate.as_str(),
                match &claim.target {
                    appintel_store::ClaimTarget::Entity(key)
                    | appintel_store::ClaimTarget::Value(key) => key.clone(),
                },
            )
        })
        .collect();
    for expected in [
        ("organisation", "CloudStore, Inc."),
        ("legal_seat", "US"),
        ("advertised_locations", "none advertised"),
        ("static_region", "eu-central-1"),
        ("uses_package", "cloudstore-sdk"),
    ] {
        assert!(
            claims.contains(&(expected.0, expected.1.to_owned())),
            "{expected:?} in {claims:?}"
        );
    }
    // The catalogue's statements are documented evidence, not observations.
    let advertised = document
        .run
        .claims
        .iter()
        .find(|claim| claim.subject == key && claim.predicate == "advertised_locations")
        .unwrap();
    assert!(
        advertised
            .evidence
            .iter()
            .all(|evidence| evidence.origin == appintel_model::Origin::Documented)
    );
}
