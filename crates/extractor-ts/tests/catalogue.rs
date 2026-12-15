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

#[test]
fn constructor_endpoints_use_each_sdks_option_and_argument_position() {
    for (pkg, import, construction, call) in [
        (
            "openai",
            "import Client from 'openai'",
            "new Client({baseURL:'https://override.example/api'})",
            "c.responses.create(body)",
        ),
        (
            "@anthropic-ai/sdk",
            "import Client from '@anthropic-ai/sdk'",
            "new Client({baseURL:'https://override.example/api'})",
            "c.messages.create(body)",
        ),
        (
            "@aws-sdk/client-s3",
            "import { S3Client } from '@aws-sdk/client-s3'",
            "new S3Client({endpoint:'https://override.example/api'})",
            "c.send(body)",
        ),
        (
            "@aws-sdk/client-ses",
            "import { SESClient } from '@aws-sdk/client-ses'",
            "new SESClient({endpoint:'https://override.example/api'})",
            "c.send(body)",
        ),
        (
            "nodemailer",
            "import smtp from 'nodemailer'",
            "smtp.createTransport({host:'override.example'})",
            "c.sendMail(body)",
        ),
        (
            "resend",
            "import { Resend } from 'resend'",
            "new Resend(key, {baseUrl:'https://override.example/api'})",
            "c.emails.send(body)",
        ),
        (
            "postmark",
            "import { ServerClient } from 'postmark'",
            "new ServerClient(key, {requestHost:'override.example'})",
            "c.sendEmail(body)",
        ),
        (
            "stripe",
            "import Stripe from 'stripe'",
            "new Stripe(key, {host:'override.example'})",
            "c.customers.create(body)",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("package.json"),
            format!(r#"{{"dependencies":{{"{pkg}":"*"}}}}"#),
        )
        .unwrap();
        fs::write(
            dir.path().join("client.ts"),
            format!("{import}; export const c = {construction};"),
        )
        .unwrap();
        fs::write(
            dir.path().join("use.ts"),
            format!("import {{ c }} from './client'; {call};"),
        )
        .unwrap();
        let facts = TypeScript {
            excludes: vec![],
            providers: appintel_pack::Catalogue::embedded().packages.clone(),
        }
        .extract(dir.path(), "r")
        .unwrap()
        .facts;
        let direct = facts
            .iter()
            .find(|f| f.attrs.get("sdk_level") == Some(&serde_json::json!("direct")))
            .unwrap();
        assert_eq!(
            direct.attrs.get("endpoint"),
            Some(&serde_json::json!({"host":"override.example"})),
            "{pkg}"
        );
    }
}

#[test]
fn a_field_without_a_unique_construction_and_an_opaque_cache_stay_unresolved() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("package.json"),
        r#"{"dependencies":{"openai":"*"}}"#,
    )
    .unwrap();
    fs::write(
        dir.path().join("field.ts"),
        "import OpenAI from 'openai';
class Service { client: OpenAI; send(body: string) { this.client.responses.create(body); } }
const cached = globalThis.client ?? new OpenAI(); cached.responses.create(body);",
    )
    .unwrap();
    let facts = TypeScript {
        excludes: vec![],
        providers: appintel_pack::Catalogue::embedded().packages.clone(),
    }
    .extract(dir.path(), "r")
    .unwrap()
    .facts;
    let calls: Vec<_> = facts
        .iter()
        .filter(|f| f.attrs.get("sdk_level") == Some(&serde_json::json!("direct")))
        .map(|f| &f.attrs["endpoint"])
        .collect();
    assert_eq!(calls, [&serde_json::json!("unresolved"); 2]);
}

#[test]
fn an_imported_cache_with_one_local_constructor_keeps_its_host() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("package.json"),
        r#"{"dependencies":{"openai":"*"}}"#,
    )
    .unwrap();
    fs::write(dir.path().join("cache.ts"),"import OpenAI from 'openai';
let client: OpenAI; export function get() { return client ??= new OpenAI({baseURL:'https://cached.example/api'}); }").unwrap();
    fs::write(
        dir.path().join("other.ts"),
        "import {get} from './cache'; get().responses.create(body);",
    )
    .unwrap();
    let facts = TypeScript {
        excludes: vec![],
        providers: appintel_pack::Catalogue::embedded().packages.clone(),
    }
    .extract(dir.path(), "r")
    .unwrap()
    .facts;
    assert!(facts.iter().any(|f| f.unit.path == "other.ts"
        && f.attrs.get("endpoint") == Some(&serde_json::json!({"host":"cached.example"}))));
}

#[test]
fn alternate_clients_and_mail_transports_keep_only_confirmed_destinations() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("package.json"),r#"{"dependencies":{"nodemailer":"*","openai":"*","@sentry/node":"*","@sentry/browser":"*","twilio":"*","@sendgrid/mail":"*","custom":"*"}}"#).unwrap();
    fs::write(dir.path().join("clients.ts"),"import {AzureOpenAI} from 'openai';
import mail from 'nodemailer'; import {NodeClient} from '@sentry/node'; import {BrowserClient} from '@sentry/browser';
import twilio from 'twilio'; import sg from '@sendgrid/mail'; import Custom from 'custom';
new AzureOpenAI({endpoint:'https://azure.example/api'}).responses.create(body);
mail.createTransport('smtps://u:p@mail.example/folder').sendMail(body);
new NodeClient({dsn:'https://u@logs.example/1'}).captureException(err);
new BrowserClient({dsn:'https://u@browser.example/2'}).captureMessage(message);
twilio(sid, token, {httpClient: transport}).messages.create(body);
sg.send(body);
new Custom({region:'eu'}).send(body);").unwrap();
    let mut providers = appintel_pack::Catalogue::embedded().packages.clone();
    providers.packages.insert("custom".into(), "custom".into());
    let facts = TypeScript {
        excludes: vec![],
        providers,
    }
    .extract(dir.path(), "r")
    .unwrap()
    .facts;
    let endpoints: Vec<_> = facts
        .iter()
        .filter(|f| f.attrs.get("sdk_level") == Some(&serde_json::json!("direct")))
        .map(|f| f.attrs["endpoint"].clone())
        .collect();
    assert_eq!(endpoints, serde_json::json!([{"host":"azure.example"},{"host":"mail.example"},{"host":"logs.example"},{"host":"browser.example"},"unresolved","unresolved","unresolved"]).as_array().unwrap().clone());
}

#[test]
fn a_namespace_qualified_client_field_resolves_its_own_constructor() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("package.json"),
        r#"{"dependencies":{"@aws-sdk/client-s3":"*"}}"#,
    )
    .unwrap();
    fs::write(dir.path().join("store.ts"),"import * as AWS from '@aws-sdk/client-s3';
class Store { client: AWS.S3Client; constructor() { this.client = new AWS.S3Client({endpoint:'https://bucket.example'}); } put(body: string) { this.client.send(body); } }").unwrap();
    let facts = TypeScript {
        excludes: vec![],
        providers: appintel_pack::Catalogue::embedded().packages.clone(),
    }
    .extract(dir.path(), "r")
    .unwrap()
    .facts;
    assert!(facts.iter().any(|f| f.attrs.get("endpoint")==Some(&serde_json::json!({"host":"bucket.example"}))));
}

#[test]
fn a_reconfigured_client_keeps_the_transfer_visible_with_an_unresolved_endpoint() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("package.json"),
        r#"{"dependencies":{"postmark":"*","openai":"*"}}"#,
    )
    .unwrap();
    fs::write(
        dir.path().join("client.ts"),
        "import OpenAI from 'openai'; import {ServerClient} from 'postmark';
const mail = new ServerClient(token); mail.setClientOptions(options); mail.sendEmail(body);
const ai = new OpenAI(); const routed = ai.withOptions(options); routed.responses.create(body);",
    )
    .unwrap();
    let facts = TypeScript {
        excludes: vec![],
        providers: appintel_pack::Catalogue::embedded().packages.clone(),
    }
    .extract(dir.path(), "r")
    .unwrap()
    .facts;
    for op in ["sendEmail", "responses.create"] {
        assert!(facts.iter().any(|f| matches!(&f.key, FactKey::OutboundCall {operation,..} if operation.value()==Some(op)) && f.attrs.get("endpoint")==Some(&serde_json::json!("unresolved"))), "{op}");
    }
}
