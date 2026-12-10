use crate::{
    Sink,
    ast::*,
    graph::{Graph, Origin, U},
    routes::Route,
};
use appintel_model::{Client, FactKey};
use serde_json::{Value, json};

pub(crate) const SDK_PACKAGES: [&str; 8] = [
    "stripe",
    "resend",
    "nodemailer",
    "openai",
    "@anthropic-ai/sdk",
    "postmark",
    "@sendgrid/mail",
    "twilio",
];
pub(crate) const AWS_CLIENT_PACKAGE_PREFIX: &str = "@aws-sdk/client-";
pub(crate) const SENTRY_PACKAGE_PREFIX: &str = "@sentry/";

fn template(file: &File, n: &N) -> Option<String> {
    match kind(unwrap(n)) {
        "Literal" => unwrap(n)["value"].as_str().map(str::to_owned),
        "TemplateLiteral" => file
            .text
            .get(start(unwrap(n)) + 1..end(unwrap(n)) - 1)
            .map(str::to_owned),
        _ => None,
    }
}
fn method(obj: &N, default: &str) -> String {
    let v = field(obj, "method");
    if v.is_null() {
        default.into()
    } else {
        v["value"]
            .as_str()
            .map(str::to_uppercase)
            .unwrap_or_else(|| U.into())
    }
}
fn matches_path(path: &str, url: &str) -> bool {
    let trim = |s: &str| {
        s.trim_matches('/')
            .split('/')
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let a = trim(path);
    let b = trim(url.split(['?', '#']).next().unwrap_or(url));
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(p, s)| p == &s || (p.starts_with(':') && !s.is_empty()))
}
fn attrs(g: &Graph, routes: &[Route], verb: &str, url: Option<String>) -> N {
    let mut dest = json!(U);
    if let Some(s) = &url {
        if s.starts_with('/') && !s.starts_with("//") {
            let mut candidates = routes
                .iter()
                .filter(|r| (verb == r.method || r.method == "ALL") && matches_path(&r.path, s));
            if let Some(r) = candidates.next()
                && candidates.next().is_none()
            {
                dest = g.files[r.f].file.span(r.unit)
            }
        } else if (s.starts_with("https://") || s.starts_with("http://"))
            && !s.split('/').nth(2).unwrap_or("").contains("${")
        {
            dest = json!("external")
        }
    }
    json!({"method":verb,"url_template":url.unwrap_or(U.into()),"target_route":dest})
}
fn sdk(pkg: &str) -> bool {
    SDK_PACKAGES.contains(&pkg) || pkg.starts_with(AWS_CLIENT_PACKAGE_PREFIX)
}
fn rtk_base<'a>(g: &Graph<'a>, f: usize, call: &'a N) -> Option<(usize, &'a N)> {
    let ix = &g.files[f];
    let mut p = ix.parent(call);
    let mut builder = false;
    while let Some(n) = p {
        if kind(n) == "Property" && name(&n["key"]) == "endpoints" {
            let id = &n["value"]["params"][0];
            let receiver = &call["callee"]["object"];
            builder = kind(id) == "Identifier"
                && ix.file.bindings.get(&start(receiver)) == Some(&start(id));
        }
        if builder && kind(n) == "CallExpression" {
            let base = match g.value(f, &n["callee"]) {
                Origin::Ext(pkg, name)
                    if pkg.starts_with("@reduxjs/toolkit/query") && name == "createApi" =>
                {
                    Some((f, n))
                }
                Origin::Product {
                    pkg,
                    factory,
                    member,
                    file,
                    site,
                } if pkg.starts_with("@reduxjs/toolkit/query")
                    && factory == "createApi"
                    && member == "injectEndpoints" =>
                {
                    g.files[file].call_at(site).map(|x| (file, x))
                }
                _ => None,
            };
            if let Some((i, base)) = base {
                let v = field(&base["arguments"][0], "baseQuery");
                if let Origin::Product {
                    pkg,
                    factory,
                    file,
                    site,
                    ..
                } = g.value(i, v)
                    && pkg.starts_with("@reduxjs/toolkit/query")
                    && factory == "fetchBaseQuery"
                {
                    let init = g.files[file].call_at(site)?;
                    return Some((file, field(&init["arguments"][0], "baseUrl")));
                }
            }
        }
        p = ix.parent(n);
    }
    None
}
fn endpoints<'a>(n: &'a N, urls: &mut Vec<(&'a N, &'a N)>) {
    let n = unwrap(n);
    match kind(n) {
        "ArrowFunctionExpression" | "FunctionExpression" => endpoints(&n["body"], urls),
        "BlockStatement" => children(n, |s| endpoints(s, urls)),
        "ReturnStatement" => endpoints(&n["argument"], urls),
        "ObjectExpression" => {
            let url = field(n, "url");
            if !url.is_null() {
                urls.push((url, n))
            }
        }
        "Literal" | "TemplateLiteral" => urls.push((n, &N::Null)),
        _ => {}
    }
}
pub fn outbound<'a>(g: &Graph<'a>, f: usize, c: &'a N, routes: &[Route], out: &mut Sink) {
    let ix = &g.files[f];
    let callee = &c["callee"];
    let first = &c["arguments"][0];
    let o = g.value(f, callee);
    let mut emit = |unit: &N, client: Client, pkg: &str, op: &str, attrs: N| {
        let Value::Object(attrs) = attrs else { return };
        out.fact(
            ix.file,
            unit,
            FactKey::OutboundCall {
                client,
                package: pkg.into(),
                operation: op.into(),
            },
            attrs,
        )
    };
    match o {
        Origin::Global(n)
            if matches!(n.as_str(), "fetch" | "globalThis.fetch" | "window.fetch") =>
        {
            emit(
                callee,
                Client::Fetch,
                "",
                "",
                attrs(
                    g,
                    routes,
                    &method(&c["arguments"][1], "GET"),
                    template(ix.file, first),
                ),
            )
        }
        Origin::Ext(ref pkg, ref n) if pkg == "axios" => {
            let op = n.strip_prefix("default.").unwrap_or(n);
            if matches!(
                op,
                "default"
                    | "request"
                    | "get"
                    | "put"
                    | "delete"
                    | "patch"
                    | "head"
                    | "post"
                    | "options"
            ) {
                let (url, verb) = if matches!(op, "default" | "request") {
                    (
                        if kind(first) == "ObjectExpression" {
                            field(first, "url")
                        } else {
                            first
                        },
                        method(first, "GET"),
                    )
                } else {
                    (first, op.to_uppercase())
                };
                emit(
                    callee,
                    Client::Axios,
                    "axios",
                    if op == "default" { "" } else { op },
                    attrs(g, routes, &verb, template(ix.file, url)),
                )
            }
        }
        Origin::Product {
            ref pkg,
            ref factory,
            ref member,
            ..
        } if pkg == "axios"
            && factory.ends_with("create")
            && matches!(
                member.as_str(),
                "request" | "get" | "put" | "delete" | "patch" | "head" | "post" | "options"
            ) =>
        {
            let (url, verb) = if member == "request" {
                (field(first, "url"), method(first, "GET"))
            } else {
                (first, member.to_uppercase())
            };
            emit(
                callee,
                Client::Axios,
                "axios",
                member,
                attrs(g, routes, &verb, template(ix.file, url)),
            )
        }
        Origin::Ext(ref pkg, ref n)
            if sdk(pkg)
                && kind(c) == "NewExpression"
                && (!pkg.starts_with("@aws-sdk/") || n.ends_with("Client")) =>
        {
            emit(
                callee,
                Client::Sdk,
                pkg,
                "new",
                json!({"target_route":"external"}),
            )
        }
        Origin::Ext(ref pkg, ref n)
            if (pkg.starts_with(SENTRY_PACKAGE_PREFIX)
                && matches!(
                    n.as_str(),
                    "captureException" | "captureMessage" | "captureEvent" | "captureFeedback"
                ))
                || (pkg == "@sendgrid/mail" && n.ends_with(".send")) =>
        {
            emit(
                callee,
                Client::Sdk,
                pkg,
                n.strip_prefix("default.").unwrap_or(n),
                json!({"target_route":"external"}),
            )
        }
        Origin::Product {
            ref pkg,
            ref factory,
            ref member,
            ..
        } if sdk(pkg)
            && !member.is_empty()
            && (!pkg.starts_with("@aws-sdk/") || member == "send")
            && (pkg != "nodemailer"
                || (factory.ends_with("createTransport") && member == "sendMail")) =>
        {
            emit(
                callee,
                Client::Sdk,
                pkg,
                member,
                json!({"target_route":"external"}),
            )
        }
        Origin::Product {
            ref pkg,
            ref factory,
            ref member,
            ..
        } if pkg.starts_with("@trpc/")
            && matches!(
                factory.as_str(),
                "createTRPCClient" | "createTRPCProxyClient" | "createTRPCReact" | "createTRPCNext"
            )
            && member.contains('.')
            && matches!(
                prop(callee),
                "useQuery"
                    | "useMutation"
                    | "useInfiniteQuery"
                    | "useSuspenseQuery"
                    | "query"
                    | "mutate"
                    | "subscribe"
            ) =>
        {
            emit(
                &callee["object"],
                Client::Fetch,
                "@trpc/client",
                "trpc",
                json!({"target_route":U,"method":U,"url_template":U}),
            )
        }
        Origin::Unknown
            if matches!(prop(callee), "sendMail")
                || (prop(callee) == "create"
                    && prop(&callee["object"]) == "sessions"
                    && prop(&callee["object"]["object"]) == "checkout")
                || (prop(callee) == "send" && prop(&callee["object"]) == "emails") =>
        {
            let op = match prop(callee) {
                "create" => "checkout.sessions.create",
                "send" => "emails.send",
                other => other,
            };
            emit(callee, Client::Sdk, U, op, json!({"target_route":U}))
        }
        _ => {}
    }
    if matches!(prop(callee), "query" | "mutation" | "infiniteQuery")
        && let Some((i, base)) = rtk_base(g, f, c)
    {
        let query = field(first, "query");
        let mut urls = vec![];
        endpoints(query, &mut urls);
        for (url, obj) in urls {
            let url_text = template(ix.file, url).map(|u| {
                if u.contains("://") {
                    return u;
                }
                if !base.is_null()
                    && let Some(s) = template(g.files[i].file, base)
                {
                    format!("{}/{}", s.trim_end_matches('/'), u.trim_start_matches('/'))
                } else {
                    u
                }
            });
            emit(
                url,
                Client::Fetch,
                "@reduxjs/toolkit",
                "rtk-query",
                attrs(g, routes, &method(obj, "GET"), url_text),
            );
        }
    }
}
