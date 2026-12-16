//! Third parties and the recipient inventory (#151): what becomes a
//! recipient, what stays unexamined, and the three location claims
//! (`gdpr-pack.md` section 4.1), seen through `report` and `export`.

use super::*;
use crate::analysis::tests::source;
use crate::cli_tests::run;

/// A catalogue with a store whose region fixes processing, and a mailer
/// whose provider advertises where it processes data.
pub(crate) const CATALOGUE: &str = r#"{
  "packages": {"@aws-sdk/client-s3": "cloudstore", "mailer-sdk": "mailer"},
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

const MANIFEST: &str = r#"{"dependencies":{"@aws-sdk/client-s3":"*","mailer-sdk":"*"}}"#;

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

const STORE: &str = "import { S3Client as CloudStore } from '@aws-sdk/client-s3';\n";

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
        "import Mailer from 'mailer-sdk';\nconst mailer = new Mailer();\nexport function notify(body: string) {\n  mailer.messages.create(body);\n}\n",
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
        "import Mailer from 'mailer-sdk';\nconst mailer = new Mailer();\nexport function ping() {\n  mailer.messages.create('ping');\n}\n",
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
        ("uses_package", "@aws-sdk/client-s3"),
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

/// Use the embedded provider catalogue for real SDK shapes.
fn sdk_repository(source_text: &str) -> (tempfile::TempDir, tempfile::TempDir, DataFolder) {
    let (platform, repo, folder) = repository(&[
        (
            "package.json",
            r#"{"dependencies":{"openai":"*","@aws-sdk/client-s3":"*","stripe":"*","resend":"*","nodemailer":"*","@sentry/node":"*"}}"#,
        ),
        ("calls.ts", source_text),
    ]);
    std::fs::write(folder.path().unwrap().join("config.toml"), "").unwrap();
    (platform, repo, folder)
}

#[test]
fn sea_notes_openai_override_reports_only_the_inference_host() {
    let (_p, _r, folder) = sdk_repository(
        "import OpenAI from 'openai';
         const client = new OpenAI({ baseURL: 'https://inference.example/v1' });
         export function generate(body: string) { client.chat.completions.create(body); }",
    );
    let report = analyzed_report(&folder);
    let list = recipients(&report);
    assert_eq!(list.len(), 1);
    assert!(
        list[0].contains("which organisation operates inference.example"),
        "{list:?}"
    );
    let (status, export, err) = run(&folder, &["export"]);
    assert_eq!(status, ExitCode::SUCCESS, "{err}");
    assert!(!export.contains("third_party:openai"));
}

#[test]
fn default_openai_and_initialized_resend_field_keep_their_recipients() {
    let (_p, _r, folder) = sdk_repository(
        "import OpenAI from 'openai'; import { Resend } from 'resend';
         const ai = new OpenAI();
         class Mail { client: Resend = new Resend(key); send(body: string) { this.client.emails.send(body); ai.chat.completions.create(body); } }",
    );
    let list = recipients(&analyzed_report(&folder));
    assert!(
        list.iter().any(|r| r.contains("Plus Five Five")),
        "{list:?}"
    );
    assert!(list.iter().any(|r| r.contains("OpenAI OpCo")), "{list:?}");
}

fn openai_report(options: &str) -> Vec<String> {
    let (_p, _r, folder) = sdk_repository(&format!(
        "import OpenAI from 'openai'; const client = new OpenAI({options});
         export function send(body: string) {{ client.chat.completions.create(body); }}"
    ));
    recipients(&analyzed_report(&folder))
}

#[test]
fn a_catalogue_host_on_the_same_organisation_keeps_its_package_and_host() {
    let list = openai_report("{ baseURL: 'https://eu.api.openai.com/v1' }");
    assert_eq!(list.len(), 1);
    assert!(
        list[0].contains("OpenAI OpCo") && list[0].contains("hosts: eu.api.openai.com"),
        "{list:?}"
    );
}

#[test]
fn two_clients_in_one_function_keep_each_owners_own_evidence() {
    let (_p, _r, folder) = sdk_repository(
        "import OpenAI from 'openai';
const a = new OpenAI(); const b = new OpenAI({ baseURL: 'https://api.stripe.com/v1', region: 'wrong-region' });
export function send(body: string) {
  a.chat.completions.create(body);
  b.chat.completions.create(body);
}",
    );
    let list = recipients(&analyzed_report(&folder));
    assert_eq!(list.len(), 2, "{list:?}");
    let (status, export, err) = run(&folder, &["export"]);
    assert_eq!(status, ExitCode::SUCCESS, "{err}");
    let document: appintel_export::Document = serde_json::from_str(&export).unwrap();
    for (party, line) in [("third_party:openai opco", 4), ("third_party:stripe", 5)] {
        let claims = &document.run.claims;
        let usage = claims
            .iter()
            .find(|c| c.subject == party && c.predicate == "uses_package")
            .unwrap();
        assert_eq!(
            usage
                .evidence
                .iter()
                .map(|e| e.locator.as_code().unwrap().sl)
                .collect::<Vec<_>>(),
            [line]
        );
        assert!(
            !claims
                .iter()
                .any(|c| c.subject == party && c.predicate == "static_region")
        );
    }
}

#[test]
fn a_private_sdk_host_is_listed_with_its_file() {
    let (_p, _r, folder) = sdk_repository(
        "import OpenAI from 'openai'; const c = new OpenAI({ baseURL: 'http://127.0.0.1/v1' }); c.responses.create(input);",
    );
    let report = analyzed_report(&folder).replace('\\', "");
    assert!(
        report.contains("No recipients were found.")
            && report.contains("private or local endpoint in calls.ts")
    );
}

#[test]
fn an_unreadable_endpoint_names_the_file_and_asks_where_the_call_goes() {
    for options in [
        "{baseURL: process.env.URL}",
        "{baseURL: undefined}",
        "{baseURL: flag ? a : b}",
        "{...opts}",
        "opts",
    ] {
        let (_p, _r, folder) = sdk_repository(&format!(
            "import OpenAI from 'openai'; const c = new OpenAI({options}); c.responses.create(input);"
        ));
        let report = analyzed_report(&folder).replace('\\', "");
        assert!(
            report.contains("No recipients were found.")
                && report.contains("which endpoint receives the data?")
                && report.contains("in calls.ts"),
            "{options}"
        );
    }
}

#[test]
fn sea_notes_s3_field_reports_the_spaces_host_without_aws_location_or_transfer_claims() {
    let (_p, _r, folder) = sdk_repository(
        "import { S3Client, PutObjectCommand } from '@aws-sdk/client-s3';
         class Store { private client: S3Client | null = null;
           constructor() { this.client = new S3Client({endpoint:'https://spaces.example/path', region:'us-east-1'}); }
           upload(body: string) { this.client!.send(new PutObjectCommand({ Body: body })); } }",
    );
    let report = analyzed_report(&folder);
    assert!(
        recipients(&report)
            .iter()
            .any(|r| r.contains("which organisation operates spaces.example"))
    );
    let (status, export, err) = run(&folder, &["export"]);
    assert_eq!(status, ExitCode::SUCCESS, "{err}");
    assert!(!export.contains("third_party:amazon web services"));
}

#[test]
fn sdk_endpoint_evidence_and_outputs_keep_only_the_host() {
    let code = "import OpenAI from 'openai';
export function send(body: string) {
    return new OpenAI({baseURL:'https://canaryuser:canarypass@remote.example/canarypath?q=canaryquery'}).responses.create(body);
}";
    let (_p, _r, folder) = sdk_repository(code);
    let report = analyzed_report(&folder);
    let (status, export, err) = run(&folder, &["export"]);
    assert_eq!(status, ExitCode::SUCCESS, "{err}");
    assert!(
        recipients(&report)
            .iter()
            .any(|r| r.contains("remote.example"))
    );
    let secrets = ["canaryuser", "canarypass", "canarypath", "canaryquery"];
    assert_absent(&folder, "calls.ts", code, &secrets, &[report, export, err]);
}

/// None of `secrets` is in `texts`, in a file of the data folder, or in the
/// evidence the latest run cites in `path`, whose text is `code`.
fn assert_absent(folder: &DataFolder, path: &str, code: &str, secrets: &[&str], texts: &[String]) {
    let store = appintel_store::SqliteStore::open(folder.path().unwrap()).unwrap();
    let repository = crate::repository::key(folder.repository()).unwrap();
    let latest = store.latest_run(&repository).unwrap().unwrap();
    for secret in secrets {
        for text in texts {
            assert!(!text.contains(secret), "{secret}: {text}");
        }
        for file in std::fs::read_dir(folder.path().unwrap()).unwrap().flatten() {
            if file.file_type().unwrap().is_file() {
                let bytes = std::fs::read(file.path()).unwrap();
                let held = (bytes.windows(secret.len())).any(|w| w == secret.as_bytes());
                assert!(!held, "{secret} in {:?}", file.file_name());
            }
        }
        for claim in &latest.claims {
            for loc in (claim.evidence.iter())
                .filter_map(|e| e.locator.as_code())
                .filter(|l| l.path == path)
            {
                let text = &code[loc.start_byte..loc.end_byte];
                assert!(!text.contains(secret), "{}: {text}", claim.predicate);
            }
        }
    }
}

/// #202: an unescaped delimiter in credentials ends the authority inside
/// them, and the piece before it read as the host of an ordinary call.
#[test]
fn a_malformed_url_in_an_ordinary_call_leaves_its_credentials_nowhere() {
    let code = "import axios from 'axios';
import { createApi, fetchBaseQuery } from '@reduxjs/toolkit/query/react';
export async function POST(request: Request) {
  const body = await request.json();
  await fetch('https://canaryuser#x:canarypass@h.example/a', { method: 'POST', body });
  await fetch(`//canaryuser?x:canarypass@h.example/${body.id}`);
  await axios.post('https://canaryuser:12/canarypass@h.example', body);
  await axios.create().post('https://canary.user/x:canarypass@h.example', body);
  await fetch('https://unpkg.com/react@18/x.js');
}
export const based = createApi({
  baseQuery: fetchBaseQuery({ baseUrl: 'https://canaryuser/canarypass@h.example' }),
  endpoints: (build) => ({ list: build.query({ query: () => 'items' }) }),
});
export const absolute = createApi({
  baseQuery: fetchBaseQuery({ baseUrl: '/api' }),
  endpoints: (build) => ({
    list: build.query({ query: () => 'https://canaryuser/canarypass@h.example' }),
    escaped: build.query({ query: () => `https://canaryuser/canarypass\\x40h.example` }),
  }),
});
";
    let path = "app/api/send/route.ts";
    let (_p, _r, folder) = repository(&[
        (
            "package.json",
            r#"{"dependencies":{"axios":"*","@reduxjs/toolkit":"*"}}"#,
        ),
        (path, code),
    ]);
    let mut texts = Vec::new();
    for args in [
        &["analyze", "--deterministic-only"][..],
        &["export"],
        &["export", "--format", "appintel-eval/1"],
        &["questions"],
        &["context", "status"],
    ] {
        let (status, out, err) = run(&folder, args);
        assert_eq!(status, ExitCode::SUCCESS, "{args:?}: {err}");
        texts.extend([out, err]);
    }
    let report = analyzed_report(&folder);
    assert!(
        report.replace('\\', "").contains(&format!(
            "outbound calls to a host that is not static in {path}"
        )) && report.contains("unpkg.com"),
        "{report}"
    );
    texts.push(report);
    let secrets = ["canaryuser", "canary.user", "canarypass"];
    assert_absent(&folder, path, code, &secrets, &texts);
}

#[test]
fn a_provider_specific_export_cannot_name_the_packages_organisation() {
    let (_p, _r, folder) = sdk_repository(
        "import { AzureOpenAI as Azure } from 'openai'; const c = new Azure(); c.responses.create(body);",
    );
    assert!(analyzed_report(&folder).contains("No recipients were found."));
}

#[test]
fn later_and_request_overrides_invalidate_only_the_affected_client_or_call() {
    for (setup, request) in [
        ("changed.baseURL = url;", "changed.responses.create(body);"),
        ("", "changed.responses.create(body, {baseURL: url});"),
        ("", "changed.responses.create(body, options);"),
    ] {
        let (_p, _r, folder) = sdk_repository(&format!(
            "import OpenAI from 'openai';
const changed = new OpenAI(); const other = new OpenAI();
{setup}
{request}
other.responses.create(body);"
        ));
        let report = analyzed_report(&folder).replace('\\', "");
        assert!(
            report.contains("which endpoint receives the data?"),
            "{setup} {request}"
        );
        let (_, json, _) = run(&folder, &["export"]);
        let doc: appintel_export::Document = serde_json::from_str(&json).unwrap();
        let claim = doc
            .run
            .claims
            .iter()
            .find(|c| c.predicate == "uses_package")
            .unwrap();
        assert_eq!(
            claim
                .evidence
                .iter()
                .map(|e| e.locator.as_code().unwrap().sl)
                .collect::<Vec<_>>(),
            [5]
        );
    }
}

/// A run an older extractor wrote may hold credentials as a host (#202), or a
/// provider named from the package alone (#197). No view uses it.
#[test]
fn a_run_from_an_older_extractor_is_not_used_until_analysed_again() {
    let (_p, _r, folder) = sdk_repository("fetch('https://old.example/a');");
    for version in ["0.1.25", "0.1.26", "unreadable"] {
        analyzed_report(&folder);
        // The store as that extractor left it.
        let db =
            rusqlite::Connection::open(folder.path().unwrap().join("knowledge.sqlite3")).unwrap();
        let changed = db
            .execute(
                "UPDATE run_input SET input_version = ?1 || '/0' WHERE kind = 'extractor' AND input_key = ?2",
                [version, appintel_extractor_ts::NAME],
            )
            .unwrap();
        assert!(changed > 0);
        drop(db);
        let output = folder.path().unwrap().join("old-report.md");
        for args in [
            &["export"][..],
            &["export", "--format", "appintel-eval/1"],
            &["report", output.to_str().unwrap()],
            &["questions"],
        ] {
            let (status, out, err) = run(&folder, args);
            assert_eq!(status, ExitCode::FAILURE, "{version} {args:?}");
            assert!(err.contains("analyze --deterministic-only"), "{err}");
            assert!(!format!("{out}{err}").contains("old.example"), "{args:?}");
        }
        assert!(!output.exists());
        let (status, out, err) = run(&folder, &["context", "status"]);
        assert_eq!(status, ExitCode::SUCCESS, "{err}");
        assert!(out.contains("Not evaluated: "), "{out}");
    }
    assert!(analyzed_report(&folder).contains("old.example"));
}

#[test]
fn the_inventory_identifies_unresolved_operations_and_its_deployment_limit() {
    let (_p, _r, folder) = sdk_repository(
        "import OpenAI from 'openai'; const c = new OpenAI(options);
c.responses.create(body);
c.files.create(body);",
    );
    let report = analyzed_report(&folder).replace('\\', "");
    assert!(
        report.contains("openai.responses.create at calls.ts:2")
            && report.contains("openai.files.create at calls.ts:3")
    );
    assert!(report.contains("only in the deployment environment"));
}

#[test]
fn a_request_override_does_not_lend_its_region_to_another_client() {
    let (_p, _r, folder) = sdk_repository(
        "import { S3Client } from '@aws-sdk/client-s3';
const changed = new S3Client({region:'wrong-region'}); const plain = new S3Client();
changed.send(body, { endpoint: other }); plain.send(body);",
    );
    analyzed_report(&folder);
    let (_, json, _) = run(&folder, &["export"]);
    let doc: appintel_export::Document = serde_json::from_str(&json).unwrap();
    assert!(
        !doc.run
            .claims
            .iter()
            .any(|c| c.predicate == "static_region")
    );
}

#[test]
fn the_commonjs_openai_constructor_uses_its_static_override() {
    let (_p, _r, folder) = sdk_repository(
        "const OpenAI = require('openai'); const ai = new OpenAI({baseURL:'https://inference.example/v1'}); ai.responses.create(body);",
    );
    assert!(
        recipients(&analyzed_report(&folder))
            .iter()
            .any(|r| r.contains("which organisation operates inference.example"))
    );
}

#[test]
fn local_numeric_addresses_never_become_public_recipients() {
    for host in ["127.1", "[::ffff:127.0.0.1]", "0.0.0.0"] {
        let (_p, _r, folder) = sdk_repository(&format!(
            "import OpenAI from 'openai'; const c = new OpenAI({{baseURL:'http://{host}/api'}}); c.responses.create(body);"
        ));
        let report = analyzed_report(&folder).replace('\\', "");
        assert!(
            report.contains("private or local endpoint in calls.ts"),
            "{host}"
        );
    }
}

#[test]
fn assigning_options_or_using_a_per_request_url_does_not_name_the_package_owner() {
    for call in [
        "Object.assign(client, {baseURL: other}); client.responses.create(body);",
        "client.post('https://other.example/send', {body});",
    ] {
        let (_p, _r, folder) = sdk_repository(&format!(
            "import OpenAI from 'openai'; const client = new OpenAI(); {call}"
        ));
        let report = analyzed_report(&folder).replace('\\', "");
        assert!(
            report.contains("No recipients were found.")
                && report.contains("which endpoint receives the data?"),
            "{call}"
        );
    }
}

#[test]
fn a_static_region_counts_only_for_a_client_on_its_own_organisations_endpoint() {
    for (client, counted) in [
        (
            "{region:'eu-central-1'}); store.send(body, callback);",
            true,
        ),
        (
            "{region:'eu-central-1', endpoint:'https://files.cloudstore.example'}); store.send(body);",
            true,
        ),
        (
            "{region:'eu-central-1', endpoint:'https://other.example'}); store.send(body);",
            false,
        ),
        (
            "{region:'eu-central-1'}); store.config.endpoint = url; store.send(body);",
            false,
        ),
    ] {
        let (_p, _r, folder) = repository(&[(
            "store.ts",
            &format!("{STORE}new CloudStore().send(body); const store = new CloudStore({client}"),
        )]);
        analyzed_report(&folder);
        let (status, json, err) = run(&folder, &["export"]);
        assert_eq!(status, ExitCode::SUCCESS, "{err}");
        let doc: appintel_export::Document = serde_json::from_str(&json).unwrap();
        assert_eq!(
            (doc.run.claims.iter()).any(|c| c.predicate == "static_region"),
            counted,
            "{client}"
        );
    }
}

#[test]
fn a_module_level_capture_goes_where_init_sends_it() {
    for (init, expected) in [
        (
            "{dsn: 'https://canarykey@logs.example/1'}",
            "which organisation operates logs.example",
        ),
        (
            "{dsn: 'https://canarykey@de.sentry.io/1'}",
            "Functional Software",
        ),
        (
            "{dsn: process.env.DSN}",
            "@sentry/node.captureException at calls.ts:2",
        ),
    ] {
        let (_p, _r, folder) = sdk_repository(&format!(
            "import * as Sentry from '@sentry/node'; Sentry.init({init});\nSentry.captureException(error);"
        ));
        let report = analyzed_report(&folder).replace('\\', "");
        assert!(report.contains(expected), "{init}: {report}");
        assert!(!report.contains("canarykey"));
    }
}

#[test]
fn a_call_on_a_parameter_property_is_listed_without_a_recipient() {
    let (_p, _r, folder) = sdk_repository(
        "import OpenAI from 'openai'; class S { constructor(private c: OpenAI) {}
send(body: string) { this.c.responses.create(body); } }",
    );
    let report = analyzed_report(&folder).replace('\\', "");
    assert!(
        report.contains("No recipients were found.")
            && report.contains("openai.responses.create at calls.ts:2"),
        "{report}"
    );
}
