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

const SDKS: &str = r#"{"dependencies":{"openai":"*","@anthropic-ai/sdk":"*","stripe":"*","resend":"*","postmark":"*","@aws-sdk/client-s3":"*","nodemailer":"*","@sentry/node":"*","@sentry/nextjs":"*"}}"#;

/// The endpoint of each direct SDK call in `files`, in order of file and position.
fn direct_endpoints(files: &[(&str, &str)]) -> Vec<serde_json::Value> {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("package.json"), SDKS).unwrap();
    for (path, text) in files {
        fs::write(dir.path().join(path), text).unwrap();
    }
    let mut calls: Vec<_> = TypeScript {
        excludes: vec![],
        providers: appintel_pack::Catalogue::embedded().packages.clone(),
    }
    .extract(dir.path(), "r")
    .unwrap()
    .facts
    .into_iter()
    .filter(|f| f.attrs.get("sdk_level") == Some(&serde_json::json!("direct")))
    .map(|f| {
        (
            f.unit.path.clone(),
            f.unit.start_byte,
            f.attrs["endpoint"].clone(),
        )
    })
    .collect();
    calls.sort_by_key(|(path, at, _)| (path.clone(), *at));
    calls.into_iter().map(|(_, _, endpoint)| endpoint).collect()
}

/// Check each source, after the imports of the SDKs, against its direct calls' endpoints.
fn assert_endpoints(cases: &[(&str, serde_json::Value)]) {
    let failed: Vec<_> = cases
        .iter()
        .filter_map(|(source, expected)| {
            let source = format!(
                "import OpenAI, {{ AzureOpenAI, other }} from 'openai'; import Anthropic from '@anthropic-ai/sdk';
import Stripe from 'stripe'; import {{ Resend }} from 'resend'; import {{ ServerClient }} from 'postmark';
import {{ S3Client }} from '@aws-sdk/client-s3'; import mail from 'nodemailer'; import * as Sentry from '@sentry/node';
{source}"
            );
            let actual = serde_json::Value::from(direct_endpoints(&[("calls.ts", &source)]));
            (actual != *expected).then(|| format!("{source}\n  gave {actual}, not {expected}"))
        })
        .collect();
    assert!(failed.is_empty(), "{}", failed.join("\n\n"));
}

#[test]
fn a_client_field_written_elsewhere_is_unresolved() {
    use serde_json::json;
    const SEND: &str = "send(body) { this.c.responses.create(body); }";
    const REMOTE: &str = "new OpenAI({ baseURL: 'https://other.example' })";
    let mut cases = vec![];
    for ty in ["", ": OpenAI"] {
        let field = format!("c{ty} = new OpenAI();");
        for class in [
            format!("class S {{ {field} constructor() {{ this.c = {REMOTE}; }} {SEND} }}"),
            format!("class S {{ {field} set(o) {{ this.c = o; }} {SEND} }}"),
            format!("class S {{ {field} set(o) {{ this['c'] = o; }} {SEND} }}"),
            format!("class S {{ {field} set(k, v) {{ this[k] = v; }} {SEND} }}"),
            format!("class S {{ {field} set(o) {{ const self = this; self.c = o; }} {SEND} }}"),
            format!("class S {{ {field} set(o) {{ Object.assign(this, o); }} {SEND} }}"),
            format!("class S {{ {field} set(c) {{ Object.assign(this, {{ c }}); }} {SEND} }}"),
            format!("class S {{ {field} set(o) {{ ({{ c: this.c }} = o); }} {SEND} }}"),
            format!("class S {{ {field} set(o) {{ [this.c = o] = []; }} {SEND} }}"),
            format!("class S {{ {field} set(all) {{ for (this.c of all) {{}} }} {SEND} }}"),
            format!("class S {{ {field} {SEND} }} function set(s: S, o) {{ s.c = o; }}"),
            format!("class S {{ {field} {SEND} }} const s = new S(); s.c = {REMOTE};"),
            format!(
                "class S {{ {field} {SEND} }} class T extends S {{ set() {{ this.c = {REMOTE}; }} }}"
            ),
            format!("class S {{ {field} {SEND} }} class T extends S {{ c = {REMOTE}; }}"),
            format!("class S {{ static c = {REMOTE}; {field} {SEND} }}"),
            format!("class S {{ {field} static c = 1; {SEND} }}"),
        ] {
            cases.push((class, json!(["unresolved"])));
        }
        cases.push((
            format!("class S {{ {field} {SEND} }} class T {{ c = 1; set() {{ this.c = 2; }} }}"),
            json!(["none"]),
        ));
        cases.push((
            format!(
                "class S {{ {field} n = 1; set(n) {{ Object.assign(this, {{ n }}); }} {SEND} }}"
            ),
            json!(["none"]),
        ));
        cases.push((
            format!(
                "class S {{ {field} #c{ty} = {REMOTE}; {SEND} hide(body) {{ this.#c.responses.create(body); }} }}"
            ),
            json!(["none", {"host": "other.example"}]),
        ));
    }
    for (fields, expected) in [
        // One constructor assignment is the construction; two are not.
        (
            format!("c: OpenAI; constructor() {{ this.c = {REMOTE}; }}"),
            json!([{"host": "other.example"}]),
        ),
        (
            format!("c: OpenAI | undefined = undefined; constructor() {{ this.c = {REMOTE}; }}"),
            json!([{"host": "other.example"}]),
        ),
        (
            format!(
                "c: OpenAI; constructor(a) {{ if (a) this.c = new OpenAI(); else this.c = {REMOTE}; }}"
            ),
            json!(["unresolved"]),
        ),
        (
            "c: OpenAI; constructor() { this.c ??= new OpenAI(); }".into(),
            json!(["unresolved"]),
        ),
        // The construction is not of the declared class.
        ("c: OpenAI = new Stripe(key);".into(), json!(["unresolved"])),
        (
            "c: OpenAI = new AzureOpenAI();".into(),
            json!(["unresolved"]),
        ),
        // A parameter property has no construction in sight.
        (
            "constructor(private c: OpenAI) {}".into(),
            json!(["unresolved"]),
        ),
        (
            "constructor(private readonly c: OpenAI = new OpenAI()) {}".into(),
            json!(["unresolved"]),
        ),
        (
            "constructor(private c = new OpenAI()) {}".into(),
            json!(["unresolved"]),
        ),
        (
            "constructor(private c: OpenAI) { this.c = new OpenAI(); }".into(),
            json!(["unresolved"]),
        ),
        // Another class's `this` is not this class.
        (
            "c: OpenAI; make() { return class { constructor() { this.c = new OpenAI(); } }; }"
                .into(),
            json!(["unresolved"]),
        ),
        ("constructor(c: OpenAI) {}".into(), json!([])),
    ] {
        cases.push((format!("class S {{ {fields} {SEND} }}"), expected));
    }
    for (holder, expected) in [
        ("", json!(["none"])),
        (
            "h.ai = new OpenAI({ baseURL: url });",
            json!(["unresolved"]),
        ),
        ("function set(x) { x.ai = other; }", json!(["unresolved"])),
        ("h.name = 1;", json!(["none"])),
    ] {
        cases.push((
            format!("const h = {{ ai: new OpenAI() }}; {holder} h.ai.responses.create(body);"),
            expected,
        ));
    }
    let cases: Vec<_> = cases.iter().map(|(s, e)| (s.as_str(), e.clone())).collect();
    assert_endpoints(&cases);

    // A write in another file counts too.
    assert_eq!(
        direct_endpoints(&[
            (
                "a.ts",
                "import OpenAI from 'openai'; export class S { c = new OpenAI(); send(body) { this.c.responses.create(body); } }",
            ),
            (
                "b.ts",
                "import { S } from './a'; class T extends S { set(o) { this.c = o; } }"
            ),
        ]),
        [json!("unresolved")]
    );
}

#[test]
fn only_a_plain_variable_with_one_write_is_a_cache_of_its_construction() {
    use serde_json::json;
    let made = "c = new OpenAI(); c.responses.create(body);";
    let cases: Vec<_> = [
        (format!("let c; {made}"), json!(["none"])),
        (format!("let c = null; {made}"), json!(["none"])),
        (format!("let c = undefined; {made}"), json!(["none"])),
        (
            format!("let {{ c }} = clients; {made}"),
            json!(["unresolved"]),
        ),
        (format!("let [c] = clients; {made}"), json!(["unresolved"])),
        (
            format!("for (let c of clients) {{ {made} }}"),
            json!(["unresolved"]),
        ),
        (
            format!("for (let c in clients) {{ {made} }}"),
            json!(["unresolved"]),
        ),
        (
            format!("for (let c; ; ) {{ {made} }}"),
            json!(["unresolved"]),
        ),
        // A variable written twice keeps its constructions alone.
        (format!("let c; c = other; {made}"), json!([])),
        (format!("let c; {made} c = other;"), json!([])),
    ]
    .into();
    let cases: Vec<_> = cases.iter().map(|(s, e)| (s.as_str(), e.clone())).collect();
    assert_endpoints(&cases);
}

#[test]
fn a_malformed_url_stores_no_part_of_its_credentials() {
    use serde_json::json;
    let cases: Vec<_> = [
        "smtp://canaryuser#x:pw@mail.example",
        "smtp://canaryuser?x:pw@mail.example",
        "smtps://canaryuser:12/34@mail.example",
        "smtp://canaryuser/rest@mail.example",
    ]
    .map(|url| format!("mail.createTransport('{url}').sendMail(body);"))
    .into_iter()
    .chain(
        [
            "https://canaryuser#x:pw@host.example",
            "https://canaryuser?x:pw@host.example",
            "https://canaryuser:12/34@host.example",
            "https://canaryuser/rest@host.example",
        ]
        .map(|url| format!("new OpenAI({{ baseURL: '{url}' }}).responses.create(body);")),
    )
    .collect();
    let cases: Vec<_> = cases
        .iter()
        .map(|s| (s.as_str(), json!(["unresolved"])))
        .collect();
    assert_endpoints(&cases);
}

/// The external hosts of the ordinary outbound calls in `source`.
fn ordinary_hosts(source: &str) -> Vec<Option<String>> {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("package.json"),
        r#"{"dependencies":{"axios":"*","@reduxjs/toolkit":"*"}}"#,
    )
    .unwrap();
    fs::write(dir.path().join("calls.ts"), source).unwrap();
    let typescript = TypeScript {
        excludes: vec![],
        providers: packages(&[]),
    };
    (typescript.extract(dir.path(), "r").unwrap().facts.iter())
        .filter(|fact| matches!(fact.key, FactKey::OutboundCall { .. }))
        .map(|fact| {
            let host = fact.attrs.get("external_host")?;
            Some(host.as_str().unwrap().to_owned())
        })
        .collect()
}

#[test]
fn an_ordinary_call_stores_no_host_that_may_be_credentials() {
    for url in [
        "https://canaryuser#x:pw@h.example",
        "https://canaryuser?x:pw@h.example",
        "https://canaryuser:12/34@h.example",
        "https://canaryuser/rest@h.example",
        "//canaryuser#x:pw@h.example",
        "//canaryuser?x:pw@h.example",
        "//canaryuser:12/34@h.example",
        "//canaryuser/rest@h.example",
        // A dotted piece: the user name, or the password after its own `@`.
        "https://canary.user#x:pw@h.example",
        "https://canary.user/x:pw@h.example/pkg@18",
        "https://canary.user?x:pw@10.0.0.1",
        "https://canary.user?x:pw@[::1]/a",
        "https://canary.user:12/34@h.example",
        "https://user:p@canary.word/rest@h.example",
        "https://user@canary.word/rest@h.example",
        // An escaped `@`.
        r"https://canaryuser#x:pw\x40h.example",
        r"https://canary.user#x:pw\u0040h.example",
    ] {
        for call in [
            format!("fetch('{url}');"),
            format!("fetch(`{url}/${{id}}`);"),
        ] {
            assert_eq!(ordinary_hosts(&call), [None], "{call}");
        }
    }
}

#[test]
fn an_at_sign_after_the_authority_keeps_a_real_host() {
    for (url, host) in [
        ("https://unpkg.com/react@18/x.js", "unpkg.com"),
        (
            "https://api.example.com/?email=a@b.example",
            "api.example.com",
        ),
        ("https://api.example.com/@scope/pkg", "api.example.com"),
        ("https://user:pw@api.example.com/a", "api.example.com"),
        ("//unpkg.com/react@18/x.js", "unpkg.com"),
        (
            "https://fonts.googleapis.com/css2?family=Inter:wght@400;700",
            "fonts.googleapis.com",
        ),
        ("https://esm.sh/npm:react@18.2.0", "esm.sh"),
        ("http://localhost:3000/a", "localhost"),
    ] {
        assert_eq!(
            ordinary_hosts(&format!("fetch('{url}');")),
            [Some(host.to_owned())],
            "{url}"
        );
    }
}

#[test]
fn every_ordinary_client_checks_the_host_it_reads() {
    for call in [
        "fetch('URL');",
        "fetch(`URL/${id}`);",
        "import axios from 'axios'; axios('URL');",
        "import axios from 'axios'; axios.get('URL');",
        "import axios from 'axios'; axios.request({ url: 'URL' });",
        "import axios from 'axios'; const api = axios.create(); api.post('URL', body);",
        "import { createApi, fetchBaseQuery } from '@reduxjs/toolkit/query/react';
         createApi({ baseQuery: fetchBaseQuery({ baseUrl: 'URL' }),
           endpoints: (build) => ({ list: build.query({ query: () => 'items' }) }) });",
    ] {
        let hosts = |url| ordinary_hosts(&call.replace("URL", url));
        assert_eq!(
            hosts("https://api.example.com/v@1"),
            [Some("api.example.com".to_owned())],
            "{call}"
        );
        assert_eq!(hosts("https://canaryuser#x:pw@h.example"), [None], "{call}");
    }
}

#[test]
fn a_later_argument_is_an_override_only_where_the_sdk_takes_one() {
    use serde_json::json;
    let none = || json!(["none"]);
    let unresolved = || json!(["unresolved"]);
    assert_endpoints(&[
        ("new Stripe(key).subscriptions.update(id, params);", none()),
        ("new Stripe(key).customers.create(params, options);", none()),
        ("new Stripe(key).customers.create(...args);", none()),
        (
            "new Stripe(key).customers.create(params, { host: h });",
            unresolved(),
        ),
        ("new Resend(key).emails.send(payload, options);", none()),
        ("new S3Client({}).send(cmd, callback);", none()),
        ("new ServerClient(key).sendEmail(x, cb);", none()),
        ("mail.createTransport({}).sendMail(x, cb);", none()),
        (
            "new OpenAI().responses.create(body, options);",
            unresolved(),
        ),
        (
            "new OpenAI().responses.create(body, { ...options });",
            unresolved(),
        ),
        (
            "new OpenAI().responses.create(body, { [k]: v });",
            unresolved(),
        ),
        ("new OpenAI().responses.create(...args);", unresolved()),
        (
            "new OpenAI().responses.create(body, { timeout: 1 });",
            none(),
        ),
        (
            "new Anthropic().messages.create(body, options);",
            unresolved(),
        ),
        // The first argument is payload, unless it names a redirect.
        (
            "new OpenAI().responses.create({ baseURL: u });",
            unresolved(),
        ),
        (
            "new OpenAI().batches.create({ endpoint: '/v1/chat/completions', input_file_id: f });",
            none(),
        ),
        (
            "new Anthropic().messages.create({ config: c, profile: p });",
            none(),
        ),
        // Only the client's own `delete` takes a path.
        ("new OpenAI().files.delete(id);", none()),
        ("new OpenAI().delete(id);", unresolved()),
        // Options assigned onto the client are not request arguments.
        (
            "const s = new Stripe(key); Object.assign(s, o); s.customers.create(p);",
            unresolved(),
        ),
        (
            "const s = new Stripe(key); Object.assign(s, { tag: 1 }); s.customers.create(p);",
            none(),
        ),
        (
            "const s = new OpenAI(); s[k] = u; s.responses.create(p);",
            unresolved(),
        ),
        (
            "const s = new OpenAI(); s.tag = u; s.responses.create(p);",
            none(),
        ),
        (
            "const s = new OpenAI(); ({ u: s.baseURL } = o); s.responses.create(p);",
            unresolved(),
        ),
    ]);
}

#[test]
fn constructor_options_that_replace_the_transport_are_unresolved() {
    use serde_json::json;
    let none = || json!(["none"]);
    let unresolved = || json!(["unresolved"]);
    assert_endpoints(&[
        (
            "new OpenAI({ fetch: f }).responses.create(b);",
            unresolved(),
        ),
        (
            "new OpenAI({ provider: p }).responses.create(b);",
            unresolved(),
        ),
        (
            "new OpenAI({ baseURL: 'https://a.example', baseURL: 'https://b.example' }).responses.create(b);",
            unresolved(),
        ),
        ("new OpenAI({}, extra).responses.create(b);", unresolved()),
        ("new OpenAI.Unknown().responses.create(b);", unresolved()),
        (
            "new Anthropic({ config: c }).messages.create(b);",
            unresolved(),
        ),
        (
            "new Anthropic({ profile: 'eu' }).messages.create(b);",
            unresolved(),
        ),
        ("new Anthropic({ apiKey: k }).messages.create(b);", none()),
        (
            "mail.createTransport({ service: 'x' }).sendMail(b);",
            unresolved(),
        ),
        (
            "new Sentry.NodeClient({ tunnel: t }).captureException(e);",
            unresolved(),
        ),
        (
            "new Sentry.NodeClient({ transport: t }).captureException(e);",
            unresolved(),
        ),
        (
            "new Stripe(k, { httpClient: c }).customers.create(b);",
            unresolved(),
        ),
        (
            "new Stripe(k, { httpClient: Stripe.createFetchHttpClient() }).customers.create(b);",
            none(),
        ),
        (
            "new Stripe(k, { httpClient: Stripe.createNodeHttpClient() }).customers.create(b);",
            none(),
        ),
        (
            "new Stripe(k, { httpClient: Stripe.createNodeHttpClient(agent) }).customers.create(b);",
            unresolved(),
        ),
        (
            "new Stripe(k, { httpClient: mine.createFetchHttpClient() }).customers.create(b);",
            unresolved(),
        ),
        (
            "new Stripe(k, { httpClient: Stripe.createFetchHttpClient(), host: 'h.example' }).customers.create(b);",
            json!([{"host": "h.example"}]),
        ),
        (
            "new S3Client({ requestHandler: { requestTimeout: 1 } }).send(c);",
            none(),
        ),
        (
            "new S3Client({ requestHandler: new Handler() }).send(c);",
            unresolved(),
        ),
        (
            "new S3Client({ requestHandler: { handle } }).send(c);",
            unresolved(),
        ),
        (
            "new S3Client({ requestHandler: { ...h } }).send(c);",
            unresolved(),
        ),
    ]);
}

#[test]
fn module_level_sentry_reads_the_endpoint_of_the_repositorys_init_calls() {
    use serde_json::json;
    let capture = "Sentry.captureException(e);";
    let dsn = |host: &str| format!("Sentry.init({{ dsn: 'https://key@{host}/1' }});");
    let cases: Vec<_> = [
        (String::new(), json!(["unresolved"])),
        (
            "Sentry.init({ debug: true });".into(),
            json!(["unresolved"]),
        ),
        (dsn("a.example"), json!([{"host": "a.example"}])),
        (
            dsn("a.example") + &dsn("a.example"),
            json!([{"host": "a.example"}]),
        ),
        (dsn("a.example") + &dsn("b.example"), json!(["unresolved"])),
        (dsn("a.example") + "Sentry.init({});", json!(["unresolved"])),
        (
            "Sentry.init({ dsn: process.env.DSN });".into(),
            json!(["unresolved"]),
        ),
        ("Sentry.init(options);".into(), json!(["unresolved"])),
    ]
    .map(|(init, expected)| (format!("{init} {capture}"), expected))
    .into();
    let cases: Vec<_> = cases.iter().map(|(s, e)| (s.as_str(), e.clone())).collect();
    assert_endpoints(&cases);
    // The calls are read across files and Sentry packages.
    assert_eq!(
        direct_endpoints(&[
            (
                "a.ts",
                "import { captureException } from '@sentry/nextjs'; captureException(e);"
            ),
            (
                "z.ts",
                "import { init } from '@sentry/node'; init({ dsn: 'https://key@a.example/1' });"
            ),
        ]),
        [json!({"host": "a.example"})]
    );
}

/// A parameter property's default value has no name of its own.
#[test]
fn a_parameter_property_gives_no_empty_symbol() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("a.ts"),
        "class A { constructor(private fn = (x) => { fetch(u + x) }, private made = make()) { fn(1); made(); } }",
    )
    .unwrap();
    let facts = TypeScript {
        excludes: vec![],
        providers: packages(&[]),
    }
    .extract(dir.path(), "r")
    .unwrap()
    .facts;
    let fetched = (facts.iter())
        .find(|f| matches!(f.key, FactKey::OutboundCall { .. }))
        .unwrap();
    assert_eq!(
        fetched.function.as_ref().unwrap().symbol,
        "A.constructor.<anonymous:1>"
    );
    let edges: Vec<_> = (facts.iter())
        .filter_map(|f| match &f.key {
            FactKey::CallEdge { target } => Some(target.value()),
            _ => None,
        })
        .collect();
    assert!(!edges.is_empty());
    assert!(
        edges.iter().flatten().all(|target| !target.ends_with('#')),
        "{edges:?}"
    );
}
